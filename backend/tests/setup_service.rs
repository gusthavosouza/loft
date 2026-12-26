//! The background service setup.sh installs on a Mac: the launchd file it writes, and what it says about one an older
//! setup.sh wrote. setup.sh runs in a checkout and a home of the test's own, with stand-ins for the programs it calls:
//! above all launchctl, so no test touches the service of the machine's own Loft.
#![cfg(unix)]

#[path = "../src/testdir.rs"]
#[allow(dead_code)]
mod testdir;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The line about a service without the key.
const LIMITED: &str = "reinstalling it removes the limit";
const KEY: &str = "<key>ProcessType</key><string>Interactive</string>";

struct Mac {
    dir: testdir::TempDir,
}

impl Mac {
    fn new() -> Self {
        let mac = Mac { dir: testdir::TempDir::new("setup-service") };
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let checkout = mac.checkout();
        for d in ["scripts", ".loft", "frontend/node_modules", "ios/LoftKit", "backend/target/release"] {
            std::fs::create_dir_all(checkout.join(d)).unwrap();
        }
        std::fs::copy(repo.join("setup.sh"), checkout.join("setup.sh")).unwrap();
        for f in std::fs::read_dir(repo.join("scripts")).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "sh")) {
            std::fs::copy(&f, checkout.join("scripts").join(f.file_name().unwrap())).unwrap();
        }
        // An install with its data and projects folder, so the service's question is the first one.
        std::fs::write(checkout.join(".loft/loft.db"), "").unwrap();
        std::fs::write(checkout.join(".loft/settings.json"), format!("{{\n  \"projects_dir\": \"{}\"\n}}\n", mac.dir.display())).unwrap();
        for (name, script) in [
            ("uname", "echo Darwin"),
            // No service is loaded, and what setup.sh asks of launchd is written down.
            ("launchctl", "echo \"$@\" >> \"$HOME/launchctl.log\"; [ \"$1\" != print ]"),
            // Nothing on the port until Loft is asked whether it's up.
            ("curl", "case \"$*\" in */api/info*) exit 0 ;; *) exit 7 ;; esac"),
            ("node", "echo v22.0.0"),
            ("cargo", "echo 'cargo 1.90.0'"),
            ("git", "echo 'git version 2.50.0'"),
            ("claude", "echo '{\"loggedIn\": true}'"),
            ("gh", "exit 0"),
            ("pnpm", "exit 0"),
            ("npm", "exit 0"),
            ("corepack", "exit 0"),
            ("swift", "exit 0"),
            ("security", "exit 1"),
            ("defaults", "exit 1"),
            ("xcrun", "exit 1"),
            ("tailscale", "exit 1"),
        ] {
            mac.program(&mac.dir.join("bin").join(name), script);
        }
        mac.program(&checkout.join("backend/target/release/loft"), "exit 0");
        mac
    }

    fn program(&self, path: &Path, script: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Written by a child, as src/fake_program.rs does and for its reason: "Text file busy" on Linux.
        let out = Command::new("/bin/sh").args(["-c", "printf '#!/bin/sh\\n%s\\n' \"$2\" > \"$1\" && chmod 755 \"$1\"", "sh"]).arg(path).arg(script).output().unwrap();
        assert!(out.status.success(), "{}: {}", path.display(), String::from_utf8_lossy(&out.stderr));
    }

    fn checkout(&self) -> PathBuf {
        self.dir.join("loft")
    }

    fn home(&self) -> PathBuf {
        self.dir.join("home")
    }

    fn path(&self) -> String {
        format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", self.dir.join("bin").display())
    }

    fn plist(&self) -> PathBuf {
        self.home().join("Library/LaunchAgents/dev.loft.plist")
    }

    fn service(&self) -> String {
        std::fs::read_to_string(self.plist()).unwrap()
    }

    fn write_service(&self, text: &str) {
        std::fs::create_dir_all(self.plist().parent().unwrap()).unwrap();
        std::fs::write(self.plist(), text).unwrap();
    }

    fn bash(&self) -> Command {
        std::fs::create_dir_all(self.home()).unwrap();
        let mut c = Command::new("bash");
        c.current_dir(self.checkout()).env_clear().env("HOME", self.home()).env("PATH", self.path()).env("TMPDIR", &*self.dir).env("LOFT_PORT", "7499");
        c
    }

    /// Runs setup.sh with `answers` on its stdin, and gives back what it said.
    fn setup(&self, answers: &str) -> String {
        let which = self.bash().args(["-c", "command -v launchctl"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&which.stdout).trim(), self.dir.join("bin/launchctl").to_str().unwrap(), "the machine's own launchctl would run");
        let mut child = self.bash().arg("setup.sh").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(answers.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "setup.sh failed:\n{text}");
        text
    }

    /// Installs the service, then takes the key out of its file, as an older setup.sh left it.
    fn install_without_the_key(&self) -> String {
        self.setup("y\n");
        let old: String = self.service().lines().filter(|l| !l.contains("ProcessType")).map(|l| format!("{l}\n")).collect();
        self.write_service(&old);
        old
    }
}

#[test]
fn the_service_runs_as_interactive_and_the_rest_of_its_file_stays() {
    let mac = Mac::new();
    let said = mac.setup("y\n");
    assert!(said.contains("✓ installed"), "{said}");
    assert!(!said.contains(LIMITED), "there was no service yet:\n{said}");
    // setup.sh reads its folder with pwd, past the links a Mac's temporary folder is behind.
    let (service, home, checkout) = (mac.service(), mac.home(), mac.checkout().canonicalize().unwrap());
    let (home, checkout) = (home.display(), checkout.display());
    for line in [
        KEY.to_string(),
        "<key>Label</key><string>dev.loft</string>".into(),
        format!("<key>ProgramArguments</key><array><string>{checkout}/backend/target/release/loft</string></array>"),
        format!("<key>WorkingDirectory</key><string>{checkout}/backend</string>"),
        format!("<key>PATH</key><string>{}</string>", mac.path()),
        "<key>LOFT_PORT</key><string>7499</string>".into(),
        "<key>RunAtLoad</key><true/>".into(),
        "<key>KeepAlive</key><true/>".into(),
        format!("<key>StandardOutPath</key><string>{home}/Library/Logs/loft.log</string>"),
        format!("<key>StandardErrorPath</key><string>{home}/Library/Logs/loft.log</string>"),
    ] {
        assert_eq!(service.lines().filter(|l| l.trim() == line).count(), 1, "{line} in:\n{service}");
    }
    let asked = std::fs::read_to_string(mac.home().join("launchctl.log")).unwrap();
    assert!(asked.lines().any(|l| l.starts_with("bootstrap gui/") && l.ends_with("/Library/LaunchAgents/dev.loft.plist")), "{asked}");
    if cfg!(target_os = "macos") {
        let lint = Command::new("/usr/bin/plutil").arg("-lint").arg(mac.plist()).output().unwrap();
        assert!(lint.status.success(), "{}", String::from_utf8_lossy(&lint.stdout));
    }
}

#[test]
fn a_service_without_the_key_is_told_in_one_line_and_reinstalling_writes_it() {
    let mac = Mac::new();
    let old = mac.install_without_the_key();
    assert!(!old.contains("ProcessType"));

    // Left as it is: said, and nothing written.
    let said = mac.setup("n\n");
    assert_eq!(said.lines().filter(|l| l.contains(LIMITED) && l.contains("CPU and disk")).count(), 1, "{said}");
    assert!(said.contains("installed, left as is"), "{said}");
    assert_eq!(mac.service(), old);

    // Enter reinstalls.
    let said = mac.setup("\n");
    assert_eq!(said.matches(LIMITED).count(), 1, "{said}");
    assert!(mac.service().contains(KEY), "{}", mac.service());
    assert!(!mac.setup("n\n").contains(LIMITED), "it has the key now");
}

#[test]
fn a_service_with_the_key_isnt_told_whatever_its_files_layout() {
    let mac = Mac::new();
    mac.setup("y\n");
    assert!(!mac.setup("n\n").contains(LIMITED));
    // As plutil and Xcode write it: the value on its own line.
    let spread = mac.service().replace(KEY, "<key>ProcessType</key>\n\t<string>Interactive</string>");
    assert!(!spread.contains(KEY));
    mac.write_service(&spread);
    let said = mac.setup("n\n");
    assert!(said.contains("installed, left as is") && !said.contains(LIMITED), "{said}");
}
