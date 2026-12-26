use std::path::Path;

use super::*;

// These are only ever scanned as text: nothing here runs a command.

#[test]
fn kills_by_name_run_through_loft_without_asking() {
    // Loft's `kill`, `pkill` and `killall` functions, or the commands of those names first on PATH, get these.
    for cmd in [
        "pkill -f vite",
        "killall node",
        "kill 1234",
        "kill -9 $!",
        "kill %1",
        "kill -9 -1",
        "kill 0",
        "cd x && pkill -f foo",
        "kill $(pgrep -f next)",
        "pgrep -f vite | xargs kill",
        "pgrep -f vite | xargs -n 1 kill -9",
        "PID=$(pgrep -f vite); kill $PID",
        "lsof -ti tcp:3000 -sTCP:LISTEN | xargs kill",
        "(cd /tmp; pkill x)",
        "echo $(kill 12)",
        "eval \"kill 12\"",
        "env FOO=1 pkill x",
        "nohup killall x >/dev/null 2>&1 &",
        "timeout 5 kill 12",
        "nice -n 5 kill 12",
        "exec kill 12",
        "find . -name x -exec kill {} \\;",
        "f() { kill 12; }; f",
        "if true; then killall node; fi",
        // Another shell finds pkill and killall on PATH: only its `kill` is a builtin.
        "bash -c 'pkill -f x'",
        "echo 'killall node' | sh",
        "watch 'pkill x'",
        "pgrep x | xargs -I{} sh -c 'echo {}'",
    ] {
        assert!(!unscoped(cmd), "should run: {cmd}");
    }
}

#[test]
fn kills_that_skip_loft_are_refused() {
    for cmd in [
        "/bin/kill 1234",
        "env -iS'kill 1'",
        "env -S '-i kill 1'",
        "/usr/bin/pkill -f vite",
        "cd x && /usr/bin/killall node",
        "sudo kill 1234",
        "sudo -u me pkill x",
        "doas killall node",
        "command kill 12",
        "builtin kill 12",
        "nohup /bin/kill 12 &",
        "pgrep x | xargs /bin/kill",
        "find . -exec /bin/kill {} \\;",
        "sh -c 'kill 12'",
        "bash -c -- \"kill -9 $PID\"",
        "zsh -lc 'cd /tmp; kill 12'",
        "bash -eo pipefail -c 'kill 12'",
        "PID=$(cat p); sh -c \"kill $PID\"",
        "pgrep x | xargs -I{} sh -c 'kill {}'",
        "echo 'kill 12' | sh",
        "printf 'cd /tmp\\nkill 12\\n' | zsh",
        "bash <<'EOF'\ncd /tmp\nkill 12\nEOF",
        "bash <<< 'kill 12'",
        "cat <<'EOF' | bash\nkill 12\nEOF",
        "watch -n 1 'kill 12'",
        "script -c 'kill 12' /dev/null",
        "eval \"sh -c 'kill 12'\"",
        "$'/bin/kill' 12",
        "sh -c \"eval 'kill 12'\"",
        // PATH emptied, changed or unset: the real kill is found.
        "env -i kill 123",
        "env - kill 123",
        "env --ignore-environment pkill x",
        "env PATH=/bin kill 123",
        "env -P /bin kill 123",
        "env -u PATH kill 123",
        "env --unset=PATH xargs kill",
        "PATH=/bin:/usr/bin xargs kill",
        "PATH=/bin; pgrep x | xargs kill",
        "export PATH=/bin:$PATH; echo 12 | xargs kill",
        "path=(/bin $path); find . -exec kill {} +",
        "unset PATH; echo 12 | xargs kill",
        "typeset -x PATH=/bin; xargs kill < pids",
        "sh -c 'PATH=/bin; xargs kill' < pids",
        // A function that calls the real command.
        "kill() { /bin/kill \"$@\"; }; kill 12",
        "function kill { command kill \"$@\"; }",
    ] {
        assert!(unscoped(cmd), "should refuse: {cmd}");
    }
}

#[test]
fn on_windows_taskkill_by_name_runs_and_other_spellings_or_cmd_are_refused() {
    // Loft's taskkill function, or the command of that name first on PATH.
    for cmd in [
        "taskkill //PID 1234 //F",
        "taskkill -im node.exe -f",
        "tasklist | grep node; taskkill //IM node.exe //T",
        "netstat -ano | grep :3000 | awk '{print $5}' | xargs taskkill //F //PID",
        "cmd //c echo hi",
        "cmd //c \"dir & echo taskkill\"",
        "start notepad",
        "echo dir | cmd",
    ] {
        assert!(!unscoped(cmd), "should run: {cmd}");
    }
    for cmd in [
        // Another spelling finds the real command, not Loft's function.
        "taskkill.exe //PID 1",
        "TASKKILL //PID 1",
        "TaskKill //PID 1",
        "kill.exe 12",
        "Pkill node",
        "/c/Windows/System32/taskkill //PID 1",
        "C:/Windows/System32/taskkill.exe -PID 1",
        "'C:\\Windows\\System32\\taskkill.exe' /PID 1",
        // Bash keeps the backslashes of a path in double quotes.
        "\"C:\\Windows\\System32\\taskkill.exe\" //PID 1",
        "\"C:\\Windows\\System32\\cmd.exe\" //c taskkill //PID 1",
        "cmd //c \"C:\\Windows\\System32\\taskkill.exe /pid 1\"",
        "cmd //c \"%SystemRoot%\\System32\\taskkill.exe /F /PID 1\"",
        "cmd //c \"x\\taskkill /pid 1\"",
        "xargs taskkill.exe //PID < pids",
        "sh -c 'taskkill.exe //PID 1'",
        // cmd runs the real taskkill, whatever is around it.
        "cmd //c taskkill //PID 1",
        "cmd /c \"taskkill /F /PID 1\"",
        "cmd.exe /C taskkill /PID 1",
        "CMD //C taskkill /PID 1",
        "'C:\\Windows\\System32\\cmd.exe' /c taskkill /PID 1",
        "cmd //d //s //c \"echo x & taskkill /PID 1\"",
        "cmd /ctaskkill /PID 1",
        "cmd //c \"@taskkill /PID 1\"",
        "cmd //c \"call taskkill /PID 1\"",
        "cmd //c \"start /b taskkill /PID 1\"",
        "cmd //c \"start \\\"\\\" taskkill /PID 1\"",
        "cmd //c \"for /f %i in (pids.txt) do taskkill /PID %i\"",
        "cmd //c \"if exist x.pid taskkill /PID 1\"",
        "cmd //c \"if exist x.pid (echo y) else (taskkill /PID 1)\"",
        "cmd //c \"cmd /c taskkill /PID 1\"",
        "cmd //c \"task^kill /PID 1\"",
        "cmd //c \"kill 1\"",
        "cmd //c 'echo hi && (taskkill /PID 1)'",
        "echo taskkill /PID 1 | cmd",
        "cmd <<'EOF'\ntaskkill /PID 1\nEOF",
        "start taskkill //PID 1",
        "sh -c 'cmd //c taskkill //PID 1'",
        "xargs -I{} cmd //c taskkill //PID {} < pids",
    ] {
        assert!(unscoped(cmd), "should refuse: {cmd}");
    }
}

/// The Windows forms the security review of #430 found passing (#505).
#[test]
fn on_windows_shells_cmd_and_start_by_any_spelling_are_read() {
    for cmd in [
        // Another shell finds Loft's taskkill, pkill and killall on PATH, by whatever spelling it is started.
        "bash.exe -c 'pkill -f vite'",
        "\"C:\\Program Files\\Git\\bin\\bash.exe\" -c 'taskkill //PID 1'",
        "cmd /d/c echo hi",
        "cmd //c \"dir/w\"",
        "cmd //c \"start \\\"\\\" /b notepad\"",
        "start \"My title\" notepad",
        "/usr/bin/start notepad",
        "start //b npm run dev",
    ] {
        assert!(!unscoped(cmd), "should run: {cmd}");
        assert_eq!(unwatched(cmd), None, "{cmd}");
    }
    for cmd in [
        "bash.exe -c 'kill 1234'",
        "sh.exe -c 'kill 1234'",
        "SH.EXE -c 'kill 1234'",
        "\"C:\\Program Files\\Git\\bin\\bash.exe\" -c 'kill 1234'",
        "'C:\\Program Files\\Git\\usr\\bin\\sh.exe' -c 'kill 1234'",
        "/c/Program\\ Files/Git/bin/bash.exe -c 'kill 1234'",
        "bash.exe <<'EOF'\nkill 1234\nEOF",
        "bash.exe -c 'taskkill.exe //PID 1'",
        // cmd ends a program's name at a `/`.
        "cmd //c \"taskkill/pid 1234 /f\"",
        "cmd //c \"@taskkill/f /pid 1234\"",
        "cmd //c \"cmd/c taskkill /pid 1234\"",
        "cmd //c \"start/b taskkill /pid 1234\"",
        // start's title and options, in either order.
        "cmd //c \"start \\\"\\\" /b taskkill /pid 1234\"",
        "cmd //c \"start /b \\\"\\\" taskkill /pid 1234\"",
        "cmd //c \"start \\\"t\\\" /min /b taskkill /pid 1234\"",
        "cmd //c \"start /d C:\\ taskkill /pid 1234\"",
        // cmd's switches sharing a word.
        "cmd /d/c taskkill /pid 1234",
        "cmd //d//c taskkill //pid 1234",
        "cmd /q/d/ctaskkill /pid 1234",
        "cmd.exe /D/C \"taskkill /F /PID 1234\"",
        // Git Bash's start, by path, with a title Git Bash passes on unquoted.
        "start \"title\" taskkill //F //PID 1",
        "start \"my title\" taskkill //F //PID 1",
        "/usr/bin/start taskkill //F //PID 1",
        "/usr/bin/start \"\" taskkill //F //PID 1",
        "START //b taskkill //PID 1",
    ] {
        assert!(unscoped(cmd), "should refuse: {cmd}");
    }
}

/// PowerShell, wmic and tskill can stop any process in ways the guard can't read: running one asks the user, by any
/// spelling and wherever the guard reads a command, without refusing it (#505).
#[test]
fn powershell_wmic_and_tskill_ask_the_user() {
    for (cmd, program) in [
        ("powershell -Command \"Stop-Process -Id 1234\"", "powershell"),
        ("powershell -c 'taskkill /PID 1234'", "powershell"),
        ("powershell.exe -NoProfile -enc UwB0AG8AcAAtAFAAcgBvAGMAZQBzAHMA", "powershell"),
        ("PowerShell -EncodedCommand UwB0AG8AcAA=", "powershell"),
        ("'C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe' -c 'Stop-Process -Name node'", "powershell"),
        ("pwsh -c 'Get-Process node | Stop-Process'", "pwsh"),
        ("pwsh.exe -Command kill 1234", "pwsh"),
        ("echo 'Stop-Process -Id 1' | pwsh -", "pwsh"),
        ("tskill 1234", "tskill"),
        ("tskill.exe node", "tskill"),
        ("wmic process where \"name='node.exe'\" delete", "wmic"),
        ("wmic process where processid=1234 call terminate", "wmic"),
        ("cd x && pgrep vite | xargs tskill", "tskill"),
        ("bash -c 'pwsh -c x'", "pwsh"),
        ("bash.exe -c 'powershell -c x'", "powershell"),
        ("cmd //c \"tskill 1234\"", "tskill"),
        ("cmd //c \"wmic process where processid=1 delete\"", "wmic"),
        ("cmd //c \"if exist x.pid powershell -c x\"", "powershell"),
        ("cmd //c \"powershell/c Stop-Process 1\"", "powershell"),
        ("start powershell -c x", "powershell"),
        ("start \"\" pwsh -c x", "pwsh"),
        ("env FOO=1 nohup powershell -c x &", "powershell"),
        ("eval 'wmic process call terminate'", "wmic"),
    ] {
        assert_eq!(unwatched(cmd), Some(program), "should ask: {cmd}");
        assert!(!unscoped(cmd), "asks, not refused: {cmd}");
    }
    for cmd in [
        "echo powershell",
        "grep -rn 'pwsh\\|tskill' src",
        "man wmic",
        "cat tskill.txt",
        "command -v pwsh",
        "type powershell",
        "git log --grep=powershell",
        "ls ~/.config/powershell",
        "cmd //c \"echo powershell\"",
    ] {
        assert_eq!(unwatched(cmd), None, "should run: {cmd}");
    }
    let input = |cmd: &str| json!({ "tool_name": "Bash", "tool_input": { "command": cmd } }).to_string();
    assert_eq!(unwatched_in(&input("tskill 12")), Some(Unwatched { program: "tskill".into(), command: "tskill 12".into() }));
    assert_eq!(unwatched_in(&input("pkill vite")), None);
    assert_eq!(unwatched_in("not json"), None);
    assert!(check(&input("pwsh -c x")).is_ok());
}

/// Everyday Unix commands stay as they were: none asks, and only the kills that skipped Loft before are refused.
#[test]
fn unix_commands_stay_as_they_were() {
    for cmd in ["ls -la /usr/bin", "npm run build", "cargo test", "git status", "ps aux | grep node", "pkill -f vite", "kill $(lsof -ti :3000)", "bash -c 'pkill x'", "start-server", "./start.sh", "sh ./start", "push"] {
        assert!(!unscoped(cmd), "should run: {cmd}");
        assert_eq!(unwatched(cmd), None, "{cmd}");
    }
    for cmd in ["bash -c 'kill 1'", "/bin/kill 1", "sudo pkill x"] {
        assert!(unscoped(cmd), "should refuse: {cmd}");
    }
}

#[test]
fn path_changes_without_a_kill_and_appends_run() {
    for cmd in [
        "export PATH=\"$PWD/node_modules/.bin:$PATH\"; npm test",
        "PATH=/opt/bin:$PATH cargo build",
        "export PATH=\"$PATH:$HOME/bin\"; kill 12",
        "PATH+=:/opt/bin; kill 12",
        "PATH=${PATH}:/opt/bin pgrep x | xargs kill",
        "env FOO=1 kill 12",
        "env -C /tmp kill 12",
        "unset FOO; kill 12",
        "unalias ll; kill 12",
    ] {
        assert!(!unscoped(cmd), "should run: {cmd}");
    }
}

#[test]
fn mentions_and_lookups_run() {
    for cmd in [
        "pgrep -f vite",
        "ps aux | grep vite",
        "grep -r pkill src",
        "echo \"don't pkill\"",
        "echo 'sudo kill 1'",
        "git commit -m \"$(cat <<'EOF'\nNever /bin/kill (or sudo kill)\nEOF\n)\"",
        "cat <<EOF > notes.md\nsh -c 'kill 1'\nEOF",
        "echo 'kill 12' > notes.md",
        "echo 'kill 12' | grep kill",
        "bash script.sh <<EOF\nkill 12\nEOF",
        "command -v kill",
        "command -V killall",
        "type pkill",
        "man kill",
        "case $1 in kill) echo no;; esac",
        "# /bin/kill 12\nls",
        "rg '/bin/kill' backend/src",
    ] {
        assert!(!unscoped(cmd), "should run: {cmd}");
    }
}

#[test]
fn the_hook_refuses_only_a_kill_that_skips_loft() {
    let input = |cmd: &str| json!({ "tool_name": "Bash", "tool_input": { "command": cmd } }).to_string();
    assert!(check(&input("cd x && sudo kill -9 1234")).unwrap_err().contains("Run kill, pkill or killall (or taskkill on Windows) by name"));
    // Kills by name, even of a pattern, go through Loft.
    for cmd in ["pkill -f vite", "killall node", "kill 1234", "pgrep x | xargs kill"] {
        assert!(check(&input(cmd)).is_ok(), "{cmd}");
    }
    assert!(check("not json").is_ok());
    assert!(check("{}").is_ok());
}

#[test]
fn settings_run_this_binary_as_the_bash_hook() {
    let exe = std::path::Path::new("/Apps/it's here/loft");
    let unix = hooks_on(exe, false);
    let hook = &unix["PreToolUse"][0];
    assert_eq!(hook["matcher"], "Bash");
    assert_eq!(hook["hooks"][0]["command"], r"'/Apps/it'\''s here/loft' kill-guard");
    // On Windows, by the build an update set aside while it builds the next one.
    let windows = hooks_on(exe, true);
    assert_eq!(windows["PreToolUse"][0]["hooks"][0]["command"], r#"l='/Apps/it'\''s here/loft'; [ -f "$l" ] || l='/Apps/it'\''s here/loft.old'; "$l" kill-guard"#);
    assert_eq!(hooks(exe), if cfg!(windows) { windows.clone() } else { unix.clone() });
    // It may wait for the user about a change to their checkout.
    assert_eq!(hook["hooks"][0]["timeout"], crate::agents::TOOL_WAIT.as_secs());
}

/// While an update builds on Windows, `loft.exe` is gone (moved to `loft.old.exe`, the build still running) until
/// cargo writes the new one: the hook runs the set-aside build meanwhile, and the new one once it's there.
#[cfg(unix)]
#[test]
fn during_an_update_s_build_the_hook_runs_the_set_aside_build() {
    let dir = crate::testdir::for_this_test("hook-set-aside");
    let (exe, old) = (dir.join("it's loft"), dir.join("it's loft.old"));
    let fake = |p: &std::path::Path, name: &str| crate::fake_program::write(p, format!("#!/bin/sh\nprintf '%s,' {name} \"$@\"\n"));
    let command = hooks_on(&exe, true)["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap().to_string();
    let run = || String::from_utf8_lossy(&crate::sys::command("/bin/bash").arg("-c").arg(&command).output().unwrap().stdout).into_owned();
    fake(&old, "old");
    assert_eq!(run(), "old,kill-guard,");
    fake(&exe, "new");
    assert_eq!(run(), "new,kill-guard,");
}

// A user's checkout and an agent's clone of it, as the Loft workspace sits inside the user's repo. Unix paths:
// Windows reads `/nowhere` where Git Bash mounts it (`C:\Program Files\Git\nowhere`), so the tests that compare the
// folders found run on Unix only.
const USER: &str = "/nowhere/dev/loft";
const STORAGE: &str = "/nowhere/dev/loft/agent-local-storage";
const CLONE: &str = "/nowhere/dev/loft/agent-local-storage/abc/loft";

/// Loft's ceiling, `STORAGE`, where the guard reads the commands' `/nowhere` paths: itself on Unix, under Git's folder on
/// Windows.
fn storage() -> PathBuf {
    PathBuf::from(&*crate::sys::from_bash_path(STORAGE).expect("Git Bash's folder (tests on Windows need Git)"))
}

/// The folders the hook would ask Loft about, for `cmd` run in `cwd`, with Loft's ceiling at `STORAGE`.
fn asks_all(cmd: &str, cwd: &str) -> Vec<PathBuf> {
    let input = json!({ "tool_name": "Bash", "cwd": cwd, "tool_input": { "command": cmd } }).to_string();
    outside_changes(&input, &[storage()]).into_iter().map(|c| c.folder).collect()
}

#[cfg(unix)]
#[test]
fn only_the_storage_folder_loft_uses_is_trusted_not_any_of_that_name() {
    // A folder an agent made, or the old one in the checkout, named like the storage folder.
    for stray in ["/nowhere/dev/loft/agent-local-storage-old/x", "/nowhere/elsewhere/agent-local-storage/x", "/nowhere/agent-local-storage/x"] {
        let input = json!({ "tool_name": "Bash", "cwd": stray, "tool_input": { "command": "cargo build" } }).to_string();
        assert_eq!(outside_changes(&input, &[PathBuf::from("/data/loft/loft-1a2b3c4d/agent-local-storage")]), vec![Change { folder: stray.into(), command: "cargo build".into() }]);
        assert!(!crate::storage::holds_in(Path::new(stray), Path::new("/data/loft/loft-1a2b3c4d/agent-local-storage")));
    }
    // With no ceiling (not run by Loft), nothing is trusted.
    let input = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": "cargo build" } }).to_string();
    assert_eq!(outside_changes(&input, &[]).len(), 1);
    assert_eq!(asks("cargo build", CLONE), None, "the agent's own clone");
}

#[cfg(windows)]
#[test]
fn git_bash_drive_paths_are_the_drive_on_windows() {
    // As Git Bash's `pwd` prints them (`/c/...`), next to Windows' own forms.
    let asks = |cmd: &str, cwd: &str| {
        let input = json!({ "tool_name": "Bash", "cwd": cwd, "tool_input": { "command": cmd } }).to_string();
        outside_changes(&input, &[PathBuf::from(r"C:\nowhere\dev\loft\agent-local-storage")]).into_iter().map(|c| c.folder).collect::<Vec<_>>()
    };
    let user = [PathBuf::from(r"C:\nowhere\dev\loft")];
    let (clone, bash_clone) = (r"C:\nowhere\dev\loft\agent-local-storage\abc\loft", "/c/nowhere/dev/loft/agent-local-storage/abc/loft");
    for cwd in [clone, bash_clone] {
        for cmd in [
            "git -C /c/nowhere/dev/loft reset --hard",
            "git -C /C/nowhere/dev/loft reset --hard",
            "git -C C:/nowhere/dev/loft reset --hard",
            "cd /c/nowhere/dev/loft && git checkout main",
            "cd /c/nowhere/dev/loft/agent-local-storage/abc/loft/../../.. && git pull",
            "git --work-tree=/c/nowhere/dev/loft reset --hard",
        ] {
            assert_eq!(asks(cmd, cwd), user, "should ask: {cmd} (in {cwd})");
        }
        for cmd in [
            "git reset --hard origin/main",
            "git -C /c/nowhere/dev/loft/agent-local-storage/abc/loft reset --hard",
            "cd /c/nowhere/dev/loft/agent-local-storage/abc/loft && git checkout main",
            "git -C /c/nowhere/dev/loft status",
        ] {
            assert_eq!(asks(cmd, cwd), [] as [PathBuf; 0], "should run: {cmd} (in {cwd})");
        }
    }
    // The hook's folder in Git Bash's form, in the user's checkout.
    assert_eq!(asks("git checkout main", "/c/nowhere/dev/loft"), user);
    assert_eq!(asks("git checkout main", "/C/nowhere/dev/loft"), user);
}

/// Whether the hook would ask Loft about `cmd`, run in the agent's clone, as too complex to check.
fn too_complex(cmd: &str) -> bool {
    let input = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    outside_changes(&input, &[storage()]).iter().any(Change::unchecked)
}

/// Whether the hook refuses `cmd`, run in `cwd`, without asking: it runs a program from a variable in the workspace.
fn refused(cmd: &str, cwd: &str) -> bool {
    let input = json!({ "tool_name": "Bash", "cwd": cwd, "tool_input": { "command": cmd } }).to_string();
    outside_changes(&input, &[storage()]).iter().any(Change::refused)
}

/// The one folder the hook would ask Loft about.
fn asks(cmd: &str, cwd: &str) -> Option<PathBuf> {
    let all = asks_all(cmd, cwd);
    assert!(all.len() <= 1, "{cmd}: {all:?}");
    all.into_iter().next()
}

#[cfg(unix)]
#[test]
fn changes_to_a_users_checkout_go_to_loft_with_the_folder() {
    let user = Some(PathBuf::from(USER));
    for (cmd, cwd) in [
        // What happened on 2026-11-12.
        ("cd /nowhere/dev/loft; git checkout --detach 3ddf495c", CLONE),
        ("cd ../../..; git checkout main", CLONE),
        ("cd ../../.. && cargo build", CLONE),
        ("git -C /nowhere/dev/loft switch main", CLONE),
        ("git -C ../../.. pull --ff-only", CLONE),
        ("git --work-tree=/nowhere/dev/loft reset --hard", CLONE),
        ("git reset --hard origin/main", USER),
        ("git pull", USER),
        ("git merge feat", USER),
        ("git rebase main", USER),
        ("git commit -am wip", USER),
        ("git stash", USER),
        ("git stash pop", USER),
        ("git clean -fdx", USER),
        ("git -c core.pager=cat checkout -b x", USER),
        ("cargo build --release", USER),
        ("cargo test", USER),
        ("pnpm install", USER),
        ("npm ci", USER),
        ("yarn", USER),
        ("xcodebuild -scheme Loft -destination 'platform=iOS Simulator,id=1' build", USER),
        ("sh -c 'cd /nowhere/dev/loft && git pull'", CLONE),
        ("eval 'git checkout main'", USER),
        ("git status && git checkout main", USER),
    ] {
        assert_eq!(asks(cmd, cwd), user, "should ask: {cmd} (in {cwd})");
    }
    assert_eq!(asks("cd frontend && pnpm install", USER), Some(PathBuf::from("/nowhere/dev/loft/frontend")));
}

#[test]
fn program_names_are_matched_in_any_case_and_windows_form() {
    assert_eq!(program("GIT"), "git");
    assert_eq!(program("/usr/bin/Git"), "git");
    assert_eq!(program("git.exe"), "git");
    assert_eq!(program("NPM.CMD"), "npm");
    assert_eq!(program("build.bat"), "build");
    assert_eq!(program("more.com"), "more");
    assert_eq!(program("build.sh"), "build.sh");
    assert_eq!(program(".exe"), ".exe");
    assert_eq!(program("baſh"), "bash");
    assert_eq!(program("ſudo"), "sudo");
    assert_eq!(program("/usr/bin/xargſ"), "xargs");
    // Builtins only as written.
    assert_eq!(program("EVAL"), "EVAL");
    assert_eq!(program("eval.exe"), "eval.exe");
    assert_eq!(program("Cd"), "Cd");
    assert_eq!(program("eval"), "eval");
    // A Windows path, Git Bash's or a drive's.
    assert_eq!(program("C:\\Windows\\System32\\TaskKill.EXE"), "taskkill");
    assert_eq!(program("C:git.exe"), "git");
}

// The checkout guard's answers are Unix paths here, like the other checkout guard tests.
#[cfg(unix)]
#[test]
fn the_checkout_guard_matches_program_names_in_any_case_and_windows_form() {
    let user = Some(PathBuf::from(USER));
    for (cmd, cwd) in [
        ("GIT -C /nowhere/dev/loft reset --hard", CLONE),
        ("Git -C /nowhere/dev/loft reset --hard", CLONE),
        ("git.exe -C /nowhere/dev/loft reset --hard", CLONE),
        ("GIT.EXE reset --hard", USER),
        ("/usr/bin/GIT reset --hard", USER),
        ("npm.cmd install", USER),
        ("PNPM install", USER),
        ("cargo.exe build", USER),
        ("ENV git reset --hard", USER),
        ("env.exe git.exe reset --hard", USER),
        ("SUDO git reset --hard", USER),
        ("NICE -n 5 git reset --hard", USER),
        ("ENV -C /nowhere/dev/loft git reset --hard", CLONE),
        ("bash.exe -c 'git -C /nowhere/dev/loft reset --hard'", CLONE),
        ("BASH.EXE -c 'git -C /nowhere/dev/loft reset --hard'", CLONE),
        // The long s: APFS folds `baſh` to bash.
        ("baſh -c 'git -C /nowhere/dev/loft reset --hard'", CLONE),
        ("ſudo git -C /nowhere/dev/loft reset --hard", CLONE),
        ("echo x | xargſ git -C /nowhere/dev/loft reset --hard", CLONE),
        ("ENV ſh -c 'git -C /nowhere/dev/loft reset --hard'", CLONE),
        ("PRINTF 'GIT -C /nowhere/dev/loft reset --hard' | SH", CLONE),
        ("echo.exe 'git -C /nowhere/dev/loft reset --hard' | bash", CLONE),
    ] {
        assert_eq!(asks(cmd, cwd), user, "should ask: {cmd} (in {cwd})");
    }
    // Not naming a user checkout, they run as before.
    for (cmd, cwd) in [("GIT reset --hard", CLONE), ("git.exe -C /nowhere/dev/loft status", CLONE), ("NPM.CMD install", CLONE), ("GIT status", USER)] {
        assert_eq!(asks(cmd, cwd), None, "should run: {cmd} (in {cwd})");
    }
    // Only the shell's own `cd` moves it: `CD` runs /usr/bin/cd, and git stays in the agent's clone.
    assert_eq!(asks("CD /nowhere/dev/loft; git reset --hard", CLONE), None);
    // `EVAL` isn't the builtin: the shell stays in the user's checkout.
    for cmd in ["cd /nowhere/dev/loft; EVAL 'cd /nowhere/dev/loft/agent-local-storage/abc/loft'; git reset --hard", "cd /nowhere/dev/loft; eval.exe 'cd /nowhere/dev/loft/agent-local-storage/abc/loft'; git reset --hard"] {
        assert!(asks_all(cmd, CLONE).contains(&PathBuf::from(USER)), "should ask: {cmd}");
    }
}

#[test]
fn kill_wrappers_are_seen_through_in_any_case_and_windows_form() {
    for cmd in ["ENV /bin/kill 12", "Env -i kill 12", "env.exe -i taskkill.exe; /bin/kill 12", "SUDO kill 12", "XARGS /bin/kill", "xargs.exe /bin/kill", "NOHUP /bin/kill 12", "BASH -c 'kill 12'", "sh.exe -c 'kill 12'", "FIND . -exec /bin/kill {} ;", "ENV PATH=/bin KILL 12", "/bin/KILL 12", "/bin/kill.exe 12", "PRINTF 'kill 12' | sh", "ECHO 'kill 12' | bash", "echo 'kill 12' | BASH", "printf.exe 'kill 12' | sh.exe", "CAT <<'EOF' | sh\nkill 12\nEOF", "baſh -c 'kill 12'", "ſudo kill 12", "xargſ /bin/kill", "ſh -c 'kill 12'", "ſudo -u me pkill x"] {
        assert!(unscoped(cmd), "should refuse: {cmd}");
    }
    for cmd in ["XARGS kill", "ENV FOO=1 pkill x", "env taskkill /pid 12", "NICE -n 5 killall node"] {
        assert!(!unscoped(cmd), "should run: {cmd}");
    }
    // Another spelling of the tool itself skips Loft's function, which has only the exact name: the real one runs.
    for cmd in ["env.exe taskkill.exe /pid 12", "KILL 12"] {
        assert!(unscoped(cmd), "should refuse: {cmd}");
    }
}

#[test]
fn the_agents_own_clone_and_reading_run_without_asking() {
    for (cmd, cwd) in [
        // In the agent's own clone.
        ("git checkout --detach 3ddf495c", CLONE),
        ("git reset --hard origin/main && cargo build", CLONE),
        ("cd /nowhere/dev/loft/agent-local-storage/abc/loft && pnpm install", USER),
        ("git -C /nowhere/dev/loft/agent-local-storage/abc/loft switch main", USER),
        ("cd ..; git clone /nowhere/dev/loft", CLONE),
        // Reading the user's checkout.
        ("git status", USER),
        ("git log --oneline -5", USER),
        ("git diff HEAD~1", USER),
        ("git fetch origin", USER),
        ("git stash list", USER),
        ("git clean -n", USER),
        ("git -C /nowhere/dev/loft show HEAD", CLONE),
        ("cat README.md && rg checkout backend/src", USER),
        ("cargo --version", USER),
        ("xcodebuild -list", USER),
        ("pnpm run dev", USER),
        ("pnpm run build", USER),
        // An expansion where it can't change the folder: after a git subcommand, the value of an option that names no
        // folder, a script name.
        ("git commit -m \"$(cat <<'EOF'\nmessage\nEOF\n)\"", CLONE),
        ("git push origin $BRANCH", CLONE),
        ("git checkout -b $BRANCH", CLONE),
        ("git fetch origin pull/$N/head", CLONE),
        ("git log $RANGE", USER),
        ("npm run $SCRIPT", CLONE),
        ("pnpm --filter=$PKG test", CLONE),
        ("cargo test --features=$F", CLONE),
        ("npm run build", USER),
        // A folder option written as the guard reads it, inside the agent's own clone.
        ("pnpm -Cfrontend test", CLONE),
        ("npm -C frontend test", CLONE),
        ("pnpm --filter web -C frontend build", CLONE),
    ] {
        assert_eq!(asks(cmd, cwd), None, "should run: {cmd} (in {cwd})");
    }
    assert!(asks("git pull", USER).is_some());
    assert!(outside_changes("not json", &[]).is_empty());
}

#[cfg(unix)]
#[test]
fn every_folder_a_command_changes_is_asked_about() {
    let (other, user) = (PathBuf::from("/nowhere/dev/other"), PathBuf::from(USER));
    assert_eq!(asks_all("git -C /nowhere/dev/other pull; git -C /nowhere/dev/loft pull", CLONE), [other.clone(), user.clone()]);
    assert_eq!(asks_all("git pull && cd ../other && cargo build && git -C ../loft pull", USER), [user.clone(), other]);
    // Each folder once.
    assert_eq!(asks_all("cd /nowhere/dev/loft; git pull; cargo build; pnpm install", CLONE), [user]);
}

#[cfg(unix)]
#[test]
fn cd_dash_pushd_and_popd_follow_the_folder() {
    let user = Some(PathBuf::from(USER));
    for cmd in [
        "cd /nowhere/dev/loft; cd /tmp; cd -; git pull",
        "pushd /nowhere/dev/loft; git pull",
        "pushd /nowhere/dev/loft; pushd /tmp; popd; git pull",
        "pushd /nowhere/dev/loft; pushd /tmp; pushd; git pull",
        "cd /nowhere/dev/loft; cd; cd -; git pull",
    ] {
        assert_eq!(asks(cmd, CLONE), user, "should ask: {cmd}");
    }
    for cmd in [
        // Back in the clone.
        "pushd /nowhere/dev/loft; popd; git pull",
        "cd /nowhere/dev/loft; cd -; git pull",
        // Where the shell was before this command can't be told: the folder it started in stands for it.
        "cd -; git pull",
        "popd; git pull",
    ] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
    assert_eq!(asks("cd -; git pull", USER), user);
    assert_eq!(asks("cd /tmp; popd; git pull", USER), user);
}

#[test]
fn a_cd_to_a_folder_named_by_a_variable_asks() {
    // Where it can't tell, it asks about the checkout around where the command was last known to be, and the literal
    // start of the folder (on Windows, those get a drive letter).
    for (cmd, cwd) in [("cd $X && git commit -m x", USER), ("cd /nowhere/dev/loft && cd \"$X\" && git commit -m x", CLONE), ("cd /nowhere/dev/loft; cd ../$X; pnpm install", CLONE)] {
        let all = asks_all(cmd, cwd);
        assert!(!all.is_empty(), "should ask: {cmd} (in {cwd})");
        #[cfg(unix)]
        assert!(all.contains(&PathBuf::from(USER)), "should ask: {cmd} (in {cwd}): {all:?}");
    }
    // From the agent's own clone too: a folder with no literal start may be any checkout, so a change there asks as
    // too complex to check, naming the `cd`. The folder is the hook's, as Windows reads it (with a drive letter).
    let input = |cmd: &str| json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    let clone = outermost_checkout(Path::new(&*crate::sys::from_bash_path(CLONE).unwrap()));
    for (cmd, cd) in [
        ("cd $VAR && git pull", "cd $VAR"),
        ("D=$(pwd); cd $D && git reset --hard", "cd $D"),
        ("cd \"$(git rev-parse --show-toplevel)\" && git reset --hard", "cd $(…)"),
        ("cd `pwd` && git reset --hard", "cd $(…)"),
        ("pushd $X && git reset --hard", "pushd $X"),
        ("cd ${D}/sub && git reset --hard", "cd ${D}/sub"),
        ("cd -P $D && git reset --hard", "cd -P $D"),
        ("D=$X; chdir $D && pnpm install", "chdir $D"),
        ("cd $X; cd ~+; pnpm install", "cd $X"),
        // A later `cd` to an absolute path that may not run, or a `cd -` back, leaves it unknown.
        ("cd $X; false && cd /nowhere/dev/loft/agent-local-storage/abc/loft; git reset --hard", "cd $X"),
        ("cd $X; cd /nowhere/dev/loft/agent-local-storage/abc/loft; cd -; git reset --hard", "cd $X"),
        // Only a `cd` that surely runs in this shell clears: not in a function's body, a group after `&&`, text `eval`
        // runs after `&&`, or a pipeline.
        ("cd $X; f() { cd /nowhere/dev/loft/agent-local-storage/abc/loft; }; git reset --hard", "cd $X"),
        ("cd $X; function f { cd /nowhere/dev/loft/agent-local-storage/abc/loft; }; git reset --hard", "cd $X"),
        ("cd $X; [ -d x ] && { echo ok; cd /nowhere/dev/loft/agent-local-storage/abc/loft; }; git reset --hard", "cd $X"),
        ("cd $X; false && eval 'cd /nowhere/dev/loft/agent-local-storage/abc/loft'; git reset --hard", "cd $X"),
        ("cd $X; cd /nowhere/dev/loft/agent-local-storage/abc/loft | cat; git reset --hard", "cd $X"),
        // A function's `{` on the next line, and a group in the background (Security's round 3, N1).
        ("cd $X; function f\n{\n  cd /nowhere/dev/loft/agent-local-storage/abc/loft\n}\ngit reset --hard", "cd $X"),
        ("cd $X; function f\n{ cd /nowhere/dev/loft/agent-local-storage/abc/loft; }; git reset --hard", "cd $X"),
        ("cd $X; { cd /nowhere/dev/loft/agent-local-storage/abc/loft; } & git reset --hard", "cd $X"),
        ("cd $X; { cd /nowhere/dev/loft/agent-local-storage/abc/loft; } &\ngit reset --hard", "cd $X"),
        ("cd $X; { echo a; cd /nowhere/dev/loft/agent-local-storage/abc/loft; } & wait; git reset --hard", "cd $X"),
    ] {
        assert_eq!(outside_changes(&input(cmd), &[storage()]), vec![Change { folder: clone.clone(), command: format!("{TOO_COMPLEX}: {cd}") }], "should ask: {cmd}");
    }
    // A move that may not run, between the absolute `cd` and `cd -`, keeps the way back (Security's R1).
    for cmd in [
        "cd $X; cd /nowhere/dev/loft/agent-local-storage/abc/loft; [ -d build ] && cd build; cd -; git reset --hard",
        "cd $X; cd /nowhere/dev/loft/agent-local-storage/abc/loft; true || cd /tmp; cd -; git reset --hard",
        "cd $X; cd /nowhere/dev/loft/agent-local-storage/abc/loft; if [ -d b ]; then cd b; fi; cd -; git reset --hard",
    ] {
        assert!(outside_changes(&input(cmd), &[storage()]).contains(&Change { folder: clone.clone(), command: format!("{TOO_COMPLEX}: cd $X") }), "should ask: {cmd}");
    }
    for cmd in [
        "cd $X && git status",
        "popd $X; git reset --hard",
        "cd -; git pull",
        "cd /nowhere/dev/loft/agent-local-storage/abc/loft && git pull",
        "cd loft && git pull",
        // A later `cd` to an absolute path puts the shell there, wherever it was.
        "cd $X; cd /nowhere/dev/loft/agent-local-storage/abc/loft; git reset --hard",
    ] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
}

/// A variable the command surely set to a literal folder before (`W=/x/clone; cd $W/backend`) is that folder: the usual
/// checkout rules apply from there. Anything less sure asks as a `cd` Loft can't follow, as before.
#[cfg(unix)]
#[test]
fn a_cd_through_a_variable_set_to_a_literal_folder_follows_it() {
    let change = |folder: &str, command: &str| vec![Change { folder: folder.into(), command: command.into() }];
    let input = |cmd: &str| json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    for cmd in [
        "W=/nowhere/dev/loft; cd $W && git reset --hard",
        "W=/nowhere/dev; cd $W/loft && git reset --hard",
        "export W=/nowhere/dev; cd \"$W\"/loft && git reset --hard",
        "W=/nowhere/dev; cd ${W}/loft && git reset --hard",
        "W='/nowhere/dev'; cd \"${W}/loft\" && git reset --hard",
        "W=/nowhere X=/tmp; cd -P $W/dev/loft && git reset --hard",
        "W=/nowhere/dev/loft; git -C /tmp status; [ -d $W ] && echo ok; cd $W; git reset --hard",
    ] {
        assert_eq!(outside_changes(&input(cmd), &[storage()]), change(USER, "git reset --hard"), "should ask about the checkout: {cmd}");
    }
    assert_eq!(outside_changes(&input("W=/nowhere/dev/loft; chdir $W && pnpm install"), &[storage()]), change(USER, "pnpm install"));
    // A `cd` that may not run, but runs in the text's order (after `&&` or `||`, in an `if` or a `case`), is followed.
    for cmd in [
        "W=/nowhere/dev/loft; mkdir -p $W && cd $W && git reset --hard",
        "W=/nowhere/dev/loft; [ -d $W ] || exit 1; cd $W; git reset --hard",
        "W=/nowhere/dev/loft; true && { cd $W; git reset --hard; }",
        "W=/nowhere/dev/loft; if [ -d $W ]; then cd $W; git reset --hard; fi",
        "W=/nowhere/dev/loft; case x in x) cd $W && git reset --hard;; esac",
    ] {
        assert_eq!(asks(cmd, CLONE), Some(PathBuf::from(USER)), "should ask about the checkout: {cmd}");
    }
    for cmd in ["W=/nowhere/dev/loft/agent-local-storage/abc/loft; true && cd $W && git reset --hard", "W=/nowhere/dev/loft/agent-local-storage/abc/loft; if true; then cd $W; fi; git reset --hard"] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
    // The reported command: into the agent's own clone, it runs.
    for cmd in ["W=/nowhere/dev/loft/agent-local-storage/abc; cd $W/loft/backend && cargo test", "W=/nowhere/dev/loft/agent-local-storage/abc; cd $W/loft && git reset --hard"] {
        assert_eq!(asks_all(cmd, USER), Vec::<PathBuf>::new(), "should run: {cmd}");
    }
    // The guard resolves symlinks, so a home folder reached through one is named by the folder it points at.
    let home = dirs::home_dir().unwrap();
    let home = home.canonicalize().unwrap_or(home).join("nowhere-loft-1237");
    for cmd in ["W=~/nowhere-loft-1237; cd $W && git reset --hard", "W=$HOME/nowhere-loft-1237; cd $W && git reset --hard", "export W=~; cd $W/nowhere-loft-1237 && git reset --hard"] {
        assert_eq!(asks(cmd, CLONE), Some(home.clone()), "should ask about the home folder: {cmd}");
    }

    let clone = outermost_checkout(Path::new(CLONE));
    for (cmd, cd) in [
        // Not assigned in the command.
        ("cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft cd $W && git reset --hard", "cd $W"),
        // From a substitution or another variable, or not a literal absolute folder.
        ("W=$(git rev-parse --show-toplevel); cd $W && git reset --hard", "cd $W"),
        ("W=`pwd`; cd $W && git reset --hard", "cd $W"),
        ("W=$X/loft; cd $W && git reset --hard", "cd $W"),
        ("W=${X:-/nowhere/dev/loft}; cd $W && git reset --hard", "cd $W"),
        ("W=loft; cd $W && git reset --hard", "cd $W"),
        ("W=\"~/x\"; cd $W && git reset --hard", "cd $W"),
        ("W='/nowhere/dev/my loft'; cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/lo*; cd $W && git reset --hard", "cd $W"),
        ("W+=/nowhere/dev/loft; cd $W && git reset --hard", "cd $W"),
        ("PWD=/nowhere/dev/loft; cd $PWD && git reset --hard", "cd $PWD"),
        // Set where it may not run, or in a subshell or another shell.
        ("[ -d /x ] && W=/nowhere/dev/loft; cd $W && git reset --hard", "cd $W"),
        ("true || W=/nowhere/dev/loft; cd $W && git reset --hard", "cd $W"),
        ("if [ -d /x ]; then W=/nowhere/dev/loft; fi; cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft & cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft | cat; cd $W && git reset --hard", "cd $W"),
        ("(W=/nowhere/dev/loft); cd $W && git reset --hard", "cd $W"),
        ("f() { W=/nowhere/dev/loft; }; f; cd $W && git reset --hard", "cd $W"),
        ("[ -d /x ] && eval 'W=/nowhere/dev/loft'; cd $W && git reset --hard", "cd $W"),
        // Reassigned, or named elsewhere, before or after.
        ("W=/nowhere/dev/loft; W=$(pwd); cd $W && git reset --hard", "cd $W"),
        ("W=/tmp; W=/nowhere/dev/loft; cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft; read W; cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft; for W in a b; do :; done; cd $W && git reset --hard", "cd $W"),
        ("f() { W=/tmp; }; W=/nowhere/dev/loft; f; cd $W && git reset --hard", "cd $W"),
        ("X='W=1'; W=/nowhere/dev/loft; ((X)); cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft X=W; cd $W && git reset --hard", "cd $W"),
        // A loop or function body runs after a later reassignment (Reviewer's round 1).
        ("C=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do cd $C; git reset --hard; C=/nowhere/dev/loft; done", "cd $C"),
        ("C=/nowhere/dev/loft/agent-local-storage/abc/loft; f() { cd $C && git reset --hard; }; C=/nowhere/dev/loft; f", "cd $C"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() { cd $W && git reset --hard; }; W=/nowhere/dev/loft; f", "cd $W"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do cd $W; git reset --hard; W=/nowhere/dev/loft; done", "cd $W"),
        // In a loop's condition, a substitution or `eval` in a loop, or a function's body in a subshell.
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; while cd $W; do git reset --hard; W=/nowhere/dev/loft; done", "cd $W"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do eval \"cd $W && git reset --hard\"; W=/nowhere/dev/loft; done", "cd $W"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() ( :; cd $W && git reset --hard ); W=/nowhere/dev/loft; f", "cd $W"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() if true; then cd $W; git reset --hard; fi; W=/nowhere/dev/loft; f", "cd $W"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() case a in a) cd $W && git reset --hard;; esac; W=/nowhere/dev/loft; f", "cd $W"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do diff <(cd $W && git reset --hard) x; W=/nowhere/dev/loft; done", "cd $W"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; function f\n{\n:; cd $W && git reset --hard\n}\nW=/nowhere/dev/loft; f", "cd $W"),
        // zsh reads what follows the name: `$W:h` is the folder above (Reviewer's and Security's round 1).
        ("W=/nowhere/dev/loft/agent-local-storage/abc; cd $W:h:h && git reset --hard", "cd $W:h:h"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; cd $W:h:h:h && git reset --hard", "cd $W:h:h:h"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; cd \"$W:h:h:h\" && git reset --hard", "cd $W:h:h:h"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; cd \"$W[1,17]\" && git reset --hard", "cd $W[1,17]"),
        // A command that may set a variable Loft can't name.
        ("W=/nowhere/dev/loft; read $N; cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft; read ?; cd $W && git reset --hard", "cd $W"),
        ("cd $X; W=/nowhere/dev/loft; cd $W && git reset --hard", "cd $X"),
        ("W=/nowhere/dev/loft; eval \"$(cat f)\"; cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft; source ./vars; cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft; IFS=/; cd $W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft; echo ${W::=/tmp}; cd $W && git reset --hard", "cd $W"),
        // A `$W` the shell keeps as text.
        ("W=/nowhere/dev/loft; cd '$W' && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft; cd \\$W && git reset --hard", "cd $W"),
        ("W=/nowhere/dev/loft; cd $(:)W && git reset --hard", "cd $W"),
        // Another shell doesn't have it.
        ("W=/nowhere/dev/loft; bash <<'EOF'\ncd $W && git reset --hard\nEOF", "cd $W"),
        // A child shell's heredoc reassigns it before its `cd` (Reviewer's round 2).
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; bash <<'EOF'\nW=/nowhere/dev/loft/agent-local-storage/abc/loft\nW=/nowhere/dev/loft\ncd $W\ngit reset --hard\nEOF", "cd $W"),
    ] {
        assert_eq!(outside_changes(&input(cmd), &[storage()]), vec![Change { folder: clone.clone(), command: format!("{TOO_COMPLEX}: {cd}") }], "should ask: {cmd}");
    }
    // From the projects folder, it asks there.
    let cmd = "cd /nowhere/dev; W=/nowhere/dev/loft/agent-local-storage/abc/loft; cd $W:t && git reset --hard";
    assert_eq!(outside_changes(&input(cmd), &[storage()]), change("/nowhere/dev", &format!("{TOO_COMPLEX}: cd $W:t")), "should ask: {cmd}");
}

/// A git folder option (`-C`, `--git-dir`, `--work-tree`, `core.worktree`, `GIT_DIR=`) with no literal start may be any
/// checkout, as after `cd $X`: a change asks as too complex to check, naming the command. A variable the command surely
/// set to a literal folder is followed, as for `cd`.
#[cfg(unix)]
#[test]
fn a_git_folder_named_by_a_variable_asks_or_follows_it() {
    let input = |cmd: &str| json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    let clone = outermost_checkout(Path::new(CLONE));
    for (cmd, shown) in [
        ("git -C $X reset --hard", "git -C $X reset --hard"),
        ("git -C \"$X\" reset --hard", "git -C $X reset --hard"),
        ("git -C ${X} reset --hard", "git -C ${X} reset --hard"),
        ("git -C \"$(git rev-parse --show-toplevel)\" reset --hard", "git -C $(…) reset --hard"),
        ("git -C `pwd` reset --hard", "git -C $(…) reset --hard"),
        ("git -C lo* reset --hard", "git -C lo* reset --hard"),
        ("git -C $X/backend checkout .", "git -C $X/backend checkout ."),
        ("git --git-dir $X reset --hard", "git --git-dir $X reset --hard"),
        ("git --git-dir=$X/.git reset --hard", "git --git-dir=$X/.git reset --hard"),
        ("git --work-tree $X reset --hard", "git --work-tree $X reset --hard"),
        ("git --work-tree=\"$X\" reset --hard", "git --work-tree=$X reset --hard"),
        ("git -c core.worktree=$X reset --hard", "git -c core.worktree=$X reset --hard"),
        ("GIT_DIR=$X/.git git reset --hard", "GIT_DIR=$X/.git git reset --hard"),
        ("GIT_WORK_TREE=$X git reset --hard", "GIT_WORK_TREE=$X git reset --hard"),
        // A variable the command didn't surely set to a literal folder, as for `cd`.
        ("W=$(pwd); git -C $W reset --hard", "git -C $W reset --hard"),
        ("[ -d /x ] && W=/nowhere/dev/loft/agent-local-storage/abc/loft; git -C $W reset --hard", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; git -C $W:h:h:h reset --hard", "git -C $W:h:h:h reset --hard"),
        // A git that may run after a later reassignment, as for `cd`: in a loop (its condition too), a function's body,
        // or a substitution or `eval` there.
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; while git -C $W reset --hard; do W=/nowhere/dev/loft; done", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do echo $(git -C $W reset --hard); W=/nowhere/dev/loft; done", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do cat <(git -C $W reset --hard); W=/nowhere/dev/loft; done", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do eval \"git -C $W reset --hard\"; W=/nowhere/dev/loft; done", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do cat <<EOF\n$(git -C $W reset --hard)\nEOF\nW=/nowhere/dev/loft; done", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() ( :; git -C $W reset --hard ); W=/nowhere/dev/loft; f", "git -C $W reset --hard"),
        // A function's body with no braces (Security's F4).
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() if true; then git -C $W reset --hard; fi; W=/nowhere/dev/loft; f", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() if false; then :; else git -C $W reset --hard; fi; W=/nowhere/dev/loft; f", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() case a in a) git -C $W reset --hard;; esac; W=/nowhere/dev/loft; f", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() if true; then export GIT_DIR=$W/.git; fi; W=/nowhere/dev/loft; f; git reset --hard", "git reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() { export GIT_DIR=$W/.git; }; W=/nowhere/dev/loft; f; git reset --hard", "git reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; for i in 1 2; do git -C $W reset --hard; W=/nowhere/dev/loft; done", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() { git -C $W reset --hard; }; W=/nowhere/dev/loft; f", "git -C $W reset --hard"),
        // `GIT_DIR` or `GIT_WORK_TREE` set by an earlier command to a folder Loft can't place.
        ("export GIT_DIR=$X; git reset --hard", "git reset --hard"),
        ("export GIT_WORK_TREE=\"$X\"; git checkout .", "git checkout ."),
        ("declare -x GIT_DIR=$X/.git; git reset --hard", "git reset --hard"),
        ("typeset -x GIT_WORK_TREE=$(pwd); git add -A", "git add -A"),
        ("GIT_DIR=${X}/.git; git reset --hard", "git reset --hard"),
        ("GIT_DIR=`pwd`/.git\ngit reset --hard", "git reset --hard"),
        // Past a keyword or a wrapper (Security's F1).
        ("{ export GIT_DIR=$X; git reset --hard; }", "git reset --hard"),
        ("if true; then export GIT_DIR=$X; fi; git reset --hard", "git reset --hard"),
        ("for i in 1; do export GIT_DIR=$X; done; git reset --hard", "git reset --hard"),
        ("builtin export GIT_DIR=$X; git reset --hard", "git reset --hard"),
        ("f() { export GIT_DIR=$X; }; f; git reset --hard", "git reset --hard"),
        ("true && GIT_WORK_TREE=$X; git checkout .", "git checkout ."),
        // Security's F2 and F3.
        ("git -C \"$D\" \"$@\"", "git -C $D $@"),
        ("export GIT_DIR=$X; git \"$@\"", "git $@"),
        ("git -C $X -c $CFG reset --hard", "git -C $X -c $CFG reset --hard"),
        ("git -C ./$S --git-dir=$X reset --hard", "git -C ./$S --git-dir=$X reset --hard"),
        ("GIT_DIR=./$S GIT_WORK_TREE=$X git checkout -- .", "GIT_DIR=./$S GIT_WORK_TREE=$X git checkout -- ."),
        // A word after it the guard can't read past, or another hidden folder option (Reviewer's round 2).
        ("git -C $X $K reset --hard", "git -C $X $K reset --hard"),
        ("git -C $X $K", "git -C $X $K"),
        ("git -C $X -c $K=v reset --hard", "git -C $X -c $K=v reset --hard"),
        ("git -C $X --config-env=core.worktree=V reset --hard", "git -C $X --config-env=core.worktree=V reset --hard"),
        ("git -C /nowhere/dev/loft/agent-local-storage/abc/lo* -C $X reset --hard", "git -C /nowhere/dev/loft/agent-local-storage/abc/lo* -C $X reset --hard"),
        ("git --git-dir=/nowhere/dev/loft/agent-local-storage/abc/lo*/.git -C $X reset --hard", "git --git-dir=/nowhere/dev/loft/agent-local-storage/abc/lo*/.git -C $X reset --hard"),
        ("git -C $X -C /nowhere/dev/loft/agent-local-storage/abc/lo* reset --hard", "git -C $X -C /nowhere/dev/loft/agent-local-storage/abc/lo* reset --hard"),
        // A prefix assignment isn't followed, even of a known variable.
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; GIT_DIR=$W/.git git reset --hard", "GIT_DIR=$W/.git git reset --hard"),
        // A glob after it, or the work tree from the environment, with or without `=` (Reviewer's round 3).
        ("git -C $X res* --hard", "git -C $X res* --hard"),
        ("git -C $X --namespace=* reset --hard", "git -C $X --namespace=* reset --hard"),
        ("git --config-env core.worktree=V reset --hard", "git --config-env core.worktree=V reset --hard"),
        ("git --config-env=core.worktree=V reset --hard", "git --config-env=core.worktree=V reset --hard"),
        // In a zsh `foreach`, or a `function` body without parens, it runs after a later reassignment.
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; foreach i (a b)\ngit -C $W reset --hard\nW=/nowhere/dev/loft\nend", "git -C $W reset --hard"),
        ("W=/nowhere/dev/loft/agent-local-storage/abc/loft; function f { git -C $W reset --hard; }; W=/nowhere/dev/loft; f", "git -C $W reset --hard"),
    ] {
        assert_eq!(outside_changes(&input(cmd), &[storage()]), vec![Change { folder: clone.clone(), command: format!("{TOO_COMPLEX}: {shown}") }], "should ask: {cmd}");
    }
    // More braces than the guard expands: the `-C $X` before them is never read (Reviewer's round 3).
    let braces = "{a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q,r,s,t,u,v,w,x,y,z}".repeat(3);
    let cmd = format!("git -C $X {braces} reset --hard");
    assert_eq!(outside_changes(&input(&cmd), &[storage()]), vec![Change { folder: clone.clone(), command: format!("{TOO_COMPLEX}: {cmd}") }], "should ask: {cmd}");
    // One that only reads runs, as `cd $X && git status` does.
    for cmd in ["git -C $X status", "git -C \"$X\" log --oneline -3", "git --git-dir=$X/.git diff", "export GIT_DIR=$X; git status"] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
    // Followed to the folder it names: the usual checkout rules apply from there.
    for cmd in [
        "W=/nowhere/dev/loft; git -C $W reset --hard",
        "W=/nowhere/dev; git -C \"$W\"/loft reset --hard",
        "export W=/nowhere/dev; git -C ${W}/loft checkout .",
        "W=/nowhere/dev/loft; git --work-tree=$W reset --hard",
        "W=/nowhere/dev/loft; export GIT_DIR=$W/.git; git reset --hard",
        "W=/nowhere/dev/loft; declare -x GIT_WORK_TREE=$W; git checkout .",
        // Where it runs in the text's order, even if it may not run.
        "W=/nowhere/dev/loft; true && git -C $W reset --hard",
        "W=/nowhere/dev/loft; if [ -d $W ]; then git -C $W reset --hard; fi",
        "W=/nowhere/dev/loft; [ -d $W ] && export GIT_DIR=$W/.git; git reset --hard",
        // A literal folder, as before; also past a keyword.
        "git -C /nowhere/dev/loft reset --hard",
        "export GIT_DIR=/nowhere/dev/loft/.git; git reset --hard",
        "if true; then export GIT_DIR=/nowhere/dev/loft/.git; fi; git reset --hard",
        // A literal `-C` after a hidden option: from the clone, `../../..` is the user's checkout.
        "git --work-tree=./$S -C ../../.. reset --hard",
    ] {
        assert_eq!(asks(cmd, CLONE), Some(PathBuf::from(USER)), "should ask about the checkout: {cmd}");
    }
    for cmd in [
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; git -C $W reset --hard",
        "W=/nowhere/dev/loft/agent-local-storage/abc; git -C $W/loft checkout .; git -C $W/loft pull",
        "git -C /nowhere/dev/loft/agent-local-storage/abc/loft reset --hard",
    ] {
        assert_eq!(asks_all(cmd, USER), Vec::<PathBuf>::new(), "should run: {cmd}");
    }
    for cmd in [
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; export GIT_DIR=$W/.git GIT_WORK_TREE=$W; git reset --hard",
        // Lead's call: a conditional runs in the text's order, so `W` is still what it was set to.
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; git -C $W add -A && git -C $W commit -m x",
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; true && git -C $W reset --hard || git -C $W status",
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; true && export GIT_DIR=$W/.git GIT_WORK_TREE=$W; git reset --hard",
        // Past a function's body, the command runs in order again.
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() ( : ); git -C $W reset --hard",
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() { :; }; cd $W && git reset --hard",
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() if true; then :; fi; if true; then git -C $W reset --hard; fi",
    ] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
    // A literal start is asked about, as for `cd /nowhere/dev/$X`.
    assert_eq!(asks("git -C /nowhere/dev/$X reset --hard", CLONE), Some(PathBuf::from("/nowhere/dev")));
}

/// A move that may not run leaves `old` where it was: a `cd -` after it may go back to where the shell was before the
/// last sure move, and a change there asks (Security's round 3, R5). A sure move after it drops that.
#[cfg(unix)]
#[test]
fn a_cd_back_after_a_move_that_may_not_run_may_land_before_the_last_sure_one() {
    let (c, g, user) = (CLONE, "git reset --hard", PathBuf::from(USER));
    for cmd in [
        format!("cd {c}; [ -d b ] && cd b; cd -; {g}"),
        format!("cd {c}; if [ -d b ]; then cd b; fi; cd -; {g}"),
        format!("cd {c}; true || cd /tmp; cd -; {g}"),
        format!("cd {c}; [ -d b ] && pushd b; cd -; {g}"),
        format!("cd {c} && {{ [ -d b ] && cd b; make; cd -; }}; {g}"),
        format!("cd {c}; cd b | cat; cd -; {g}"),
        format!("cd {c}; f() {{ cd b; }}; cd -; {g}"),
        format!("cd {c}; [ -d b ] && cd b; cd \"$OLDPWD\"; {g}"),
        format!("cd {c}; [ -d b ] && cd b; cd -; cd -; {g}"),
    ] {
        assert!(asks_all(&cmd, USER).contains(&user), "should ask about the checkout: {cmd}");
    }
    for cmd in [format!("cd /nowhere/dev/loft; git status; cd {c}; [ -d b ] && cd b; cd -; {g}"), format!("cd /nowhere/dev/loft; cd {c}; if [ -d b ]; then cd b; fi; cd -; {g}"), format!("pushd /nowhere/dev/loft; cd {c}; [ -d b ] && cd b; cd -; {g}")] {
        assert!(asks_all(&cmd, CLONE).contains(&user), "should ask about the checkout: {cmd}");
    }
    for (cmd, cwd) in [
        (format!("cd {c}; cd b; cd -; {g}"), USER),
        (format!("cd {c}; [ -d b ] && cd b; {g}"), USER),
        (format!("cd {c}; [ -d b ] && cd b; cd {c}; cd -; {g}"), USER),
        (format!("cd /nowhere/dev/loft; cd {c}; cd b; cd -; {g}"), CLONE),
    ] {
        assert_eq!(asks_all(&cmd, cwd), Vec::<PathBuf>::new(), "should run: {cmd}");
    }
}

/// A glob or braces in a `cd`'s folder: the shell lands somewhere in the folder its literal part names, which asks.
#[cfg(unix)]
#[test]
fn a_cd_to_a_glob_or_braces_asks_about_its_literal_folder() {
    let dev = Some(PathBuf::from("/nowhere/dev"));
    for cmd in ["cd /nowhere/dev/lo*/ && git reset --hard", "cd /nowhere/dev/{loft,x} && git reset --hard", "cd /nowhere/dev/$X && git pull", "cd ../../../../lo?/ && git reset --hard"] {
        assert_eq!(asks(cmd, CLONE), dev, "should ask: {cmd}");
    }
    // The reviewers' command: `~/dev` is in the home folder. The guard resolves symlinks, so where `~/dev` is one
    // (to another disk), it names the folder it points at.
    let dev = dirs::home_dir().unwrap().join("dev");
    assert_eq!(asks("cd ~/dev/lo*/ && git reset --hard", CLONE), Some(dev.canonicalize().unwrap_or(dev)));
    // In the agent's own storage it runs.
    assert_eq!(asks("cd /nowhere/dev/loft/agent-local-storage/abc/lo*/ && git reset --hard", CLONE), None);
}

/// A `cd` that may not run (after `&&` or `||`, in the background, in an `if`, a loop or a `case`) leaves the shell
/// where it was or where it went: a change after it asks about both.
#[cfg(unix)]
#[test]
fn a_cd_that_may_not_run_counts_where_it_was_and_where_it_goes() {
    let (user, other) = (PathBuf::from(USER), PathBuf::from("/nowhere/dev/other"));
    for cmd in [
        "false && cd /nowhere/dev/other; git pull",
        "true || cd /nowhere/dev/other; git pull",
        "cd /nowhere/dev/other & git pull",
        "if false; then cd /nowhere/dev/other; fi; git pull",
        "while false; do cd /nowhere/dev/other; done; git pull",
        "case x in y) cd /nowhere/dev/other;; esac; git pull",
    ] {
        let mut all = asks_all(cmd, USER);
        all.sort();
        assert_eq!(all, [user.clone(), other.clone()], "should ask: {cmd}");
    }
    // From the user's checkout to the agent's clone: it may not get there.
    for cmd in ["false && cd /nowhere/dev/loft/agent-local-storage/abc/loft; git pull", "if false; then cd /nowhere/dev/loft/agent-local-storage/abc/loft; fi; git reset --hard"] {
        assert_eq!(asks(cmd, USER), Some(user.clone()), "should ask: {cmd}");
    }
    // A `pushd` or `popd` that may not run, and a `&&` or `||` that ends a line (or comes before a comment), hold too.
    let clone = "/nowhere/dev/loft/agent-local-storage/abc/loft";
    for cmd in [
        format!("[ -d x ] && pushd {clone}; git reset --hard"),
        format!("if [ -d x ]; then pushd {clone}; fi; git reset --hard"),
        format!("cd /nowhere/dev/loft &&\n  git log -1 &&\n  cd {clone}\ngit reset --hard"),
        format!("true && # note\ncd {clone}\ngit reset --hard"),
        format!("[ -d x ] ||\n\n  cd {clone}; git reset --hard"),
        // A function's `{` on the next line, and a group in the background.
        format!("function f\n{{\n  cd {clone}\n}}\ngit reset --hard"),
        format!("{{ cd {clone}; }} & git reset --hard"),
        format!("{{ cd {clone}; }} &\ngit reset --hard"),
        format!("{{ cd {clone}; }}& git reset --hard"),
        // bash puts the whole list before a `&` in the background, not only its last command.
        format!("cd {clone} && npm run dev &\nsleep 5\ngit reset --hard"),
        format!("cd {clone} && npm run dev > dev.log 2>&1 &\ngit reset --hard"),
        format!("cd {clone} || exit 1 & git reset --hard"),
        format!("cd {clone} && make && echo ok & git reset --hard"),
        format!("{{ cd {clone}; }} && make & git reset --hard"),
        format!("{{ cd {clone}; }} || true & git reset --hard"),
        format!("cd {clone} &&\n  make & git reset --hard"),
    ] {
        assert_eq!(asks(&cmd, USER), Some(user.clone()), "should ask: {cmd}");
    }
    assert_eq!(asks(&format!("pushd {USER}; [ -d x ] && popd; git reset --hard"), CLONE), Some(user.clone()));
    // A `cd` that runs: a `{ }` group, first in its list, on a line of its own, or to an absolute path after one that
    // may not have run.
    for cmd in [
        format!("{{ cd {clone}; }}; git pull"),
        format!("cd {clone} && git pull"),
        format!("true &&\ngit log -1\ncd {clone}\ngit reset --hard"),
        format!("[ -d x ] && cd /tmp; cd {clone}; git reset --hard"),
        // Only what follows the `cd` in its own list is in the background.
        format!("{{ cd {clone}; }}; make & git reset --hard"),
        format!("{{ cd {clone}; }}\nmake &\ngit reset --hard"),
        format!("cd {clone}; make & git reset --hard"),
        format!("cd {clone} && {{ make & }}; git reset --hard"),
        format!("cd {clone}; x=$(make &); git reset --hard"),
    ] {
        assert_eq!(asks(&cmd, USER), None, "should run: {cmd}");
    }
    // Unless a `cd -` goes back to where it may have been.
    assert!(asks_all(&format!("[ -d x ] && cd /tmp; cd {clone}; cd -; git reset --hard"), USER).contains(&user));
}

#[test]
fn scripts_it_does_not_read_and_names_built_by_other_builtins_ask() {
    let u = USER;
    for cmd in [
        format!("K=cd; trap \"CD$K=x\" EXIT; cd {u}; pnpm install"),
        format!("source /dev/stdin <<< 'cd {u}; pnpm install'"),
        format!("source /dev/stdin <<< 'cd {u}'; pnpm install"),
        format!("ln -s /dev/stdin s; source ./s <<< 'cd {u}; pnpm install'"),
        format!("echo 'cd {u}; pnpm install' | source /dev/stdin"),
        format!("source /dev/./stdin <<< 'cd {u}; pnpm install'"),
        format!("source //dev/stdin <<< 'cd {u}; pnpm install'"),
        format!(". ../../../dev/stdin <<< 'cd {u}; pnpm install'"),
        format!("PATH=/dev:$PATH . stdin <<< 'cd {u}; pnpm install'"),
        format!("zsh /dev/./stdin <<< 'cd {u}; pnpm install'"),
        format!("zsh /dev/fd/3 3<<< 'cd {u}; pnpm install'"),
        format!("BASH -c 'cd {u}; pnpm install'"),
        format!("Zsh -c 'cd {u}; pnpm install'"),
        format!("SH -c 'cd {u}; pnpm install'"),
        // A `cd` that may be a function may also be the builtin: the shell may be in the user's checkout.
        format!("K=cd; function $K {{ : }}; cd {u}; pnpm install"),
        format!("/bin/Bash -c 'cd {u}; pnpm install'"),
        // A name built from an expansion may set `CDPATH`, but a `cd` to the folder itself may still land there.
        format!("K=cd; strftime -s CD$K %s; cd {u}; pnpm install"),
        format!("K=cd; zformat -f CD$K x; cd {u}; pnpm install"),
        format!("K=cd; private CD$K=; cd {u}; pnpm install"),
        format!("K=cd; strftime -sCD$K %s; cd {u}; pnpm install"),
        format!("K=cd; strftime -qs CD$K %s; cd {u}; pnpm install"),
        format!("K=cd; zformat -F CD$K x; cd {u}; pnpm install"),
        format!("K=cd; zformat -a cd$K x; cd {u}; pnpm install"),
    ] {
        assert!(!asks_all(&cmd, CLONE).is_empty(), "should ask: {cmd}");
    }
    // What it can't tell runs.
    for cmd in [
        "source \"$F\"; pnpm install".to_string(),
        "source <(echo x); pnpm install".to_string(),
        "zsh /dev/stdin; pnpm install".to_string(),
        format!("tcsh -c 'cd {u}; pnpm install'"),
        format!("fish -c 'cd {u}; pnpm install'"),
        format!("echo 'cd {u}' > f; source ./f; pnpm install"),
        format!("echo 'cd {u}' | tee f; . ./f; pnpm install"),
        "source /dev/null; pnpm install".to_string(),
        format!("=tcsh -c 'cd {u}; pnpm install'"),
        format!("tcsh <<< 'cd {u}; pnpm install'"),
        format!("echo 'cd {u}; pnpm install' | tcsh"),
        format!("fish --command 'cd {u}; pnpm install'"),
        format!("fish -C 'cd {u}; pnpm install'"),
        format!("pwsh -Command 'cd {u}; pnpm install'"),
        format!("nu --commands 'cd {u}; pnpm install'"),
        format!("busybox sh -c 'cd {u}; pnpm install'"),
        format!("powershell -c 'cd {u}; pnpm install'"),
        format!("zsh-5.9 -c 'cd {u}; pnpm install'"),
        format!("rbash -c 'cd {u}; pnpm install'"),
        format!("oksh -c 'cd {u}; pnpm install'"),
        format!("posh -c 'cd {u}; pnpm install'"),
        format!("osh -c 'cd {u}; pnpm install'"),
        format!("rzsh -c 'cd {u}; pnpm install'"),
        format!("ion -c 'cd {u}; pnpm install'"),
        format!("oksh <<< 'cd {u}; pnpm install'"),
        format!("ksh93 -c 'cd {u}; pnpm install'"),
        format!("TCSH -c 'cd {u}; pnpm install'"),
        format!("./tcsh -c 'cd {u}; pnpm install'"),
        format!("../../../bin/zsh-5.9 -c 'cd {u}; pnpm install'"),
        format!("./ksh93 -c 'cd {u}; pnpm install'"),
        format!("echo 'cd {u}' > $PWD/env.sh; source ./env.sh; pnpm install"),
        format!("echo 'cd {u}' > ~+/env.sh; source ./env.sh; pnpm install"),
        format!("echo 'cd {u}' > src/../env.sh; source ./env.sh; pnpm install"),
        format!("echo 'cd {u}' > src/e.sh; cd src; source ./e.sh; pnpm install"),
        format!("echo 'cd {u}' > $HOME/a.sh; source ~/a.sh; pnpm install"),
        format!("echo 'cd {u}' > en{{v,}}.sh; source ./env.sh; pnpm install"),
        "echo ${x:-$(cp /tmp/x ./env.sh)}; source ./env.sh; pnpm install".to_string(),
        format!("ls ./env.sh || echo 'cd {u}' > $PWD/env.sh; source ./env.sh; pnpm install"),
        format!("../../../../bin/tcsh -c 'cd {u}; pnpm install'"),
        format!("~/../../bin/tcsh -c 'cd {u}; pnpm install'"),
        format!("node_modules/.bin/fish -c 'cd {u}; pnpm install'"),
    ] {
        assert!(asks_all(&cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    for cmd in ["bashdb x; cargo test", "dashboard; cargo test", "zsh_prompt_test; cargo test", "ssh host ls", "source ~/.zshrc", ". ./env.sh", "trap 'rm -f tmp' EXIT; cargo test", "./build.sh; cargo test", "scripts/test.sh; cargo test", "hash -r; cargo test", "rehash; cargo test", "trash x; cargo test", "BASH -c 'cd backend; cargo test'", "[ -f ./env.sh ] && source ./env.sh; pnpm install", "[[ -f ./env.sh ]] && . ./env.sh; cat ./env.sh; pnpm install"] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
}

#[test]
fn quoted_heredoc_bodies_are_plain_text() {
    let u = USER;
    for d in ["'EOF'", "\"EOF\"", "\\EOF", "E'O'F"] {
        for cmd in [
            format!("cat > body.md <<{d}\nsends `PurchaseChannel` to `?channel=` and $(rm -rf x)\nEOF"),
            format!("git commit -F - <<{d}\n`ln -s {u} backend`\nEOF"),
            format!("gh pr create --body-file - <<{d}\n$(ln -s {u} backend)\nEOF"),
        ] {
            assert_eq!(asks(&cmd, CLONE), None, "{cmd}");
        }
    }
    let cmd = "cat > body.md <<-'EOF'\n\t`PurchaseChannel`\n\tEOF".to_string();
    assert_eq!(asks(&cmd, CLONE), None, "{cmd}");
    for cmd in [
        format!("cat <<EOF\n$(cd {u}; pnpm install)\nEOF"),
        format!("cat <<EOF\n`cd {u}; pnpm install`\nEOF"),
    ] {
        assert!(!asks_all(&cmd, CLONE).is_empty(), "{cmd}");
    }
}

#[test]
fn a_literal_checkout_asks_whatever_else_is_unknown() {
    let u = USER;
    let h = dirs::home_dir().unwrap().join("dev/loft");
    let h = h.display();
    let mut cmds: Vec<String> = vec![];
    // F1: an exported GIT_DIR or GIT_WORK_TREE.
    for e in [
        format!("export GIT_WORK_TREE={u}; git checkout -f ."),
        format!("export GIT_DIR={u}/.git; git branch -D other"),
        format!("export GIT_DIR={u}/.git && git reset --hard"),
        format!("declare -x GIT_DIR={u}/.git && git commit -am x"),
        format!("typeset -x GIT_DIR={u}/.git; git reset --hard"),
        format!("GIT_DIR={u}/.git; export GIT_DIR; git reset --hard"),
        format!("export GIT_DIR=~/dev/loft/.git; git reset --hard"),
    ] {
        cmds.push(e);
    }
    // F2: a literal work tree, repository or second -C after a folder it can't place.
    for e in [
        "git clone x ny && git -C ny --work-tree={u} checkout -f .",
        "git clone x ny && git -C ny --git-dir={u}/.git checkout other",
        "git clone x ny && GIT_WORK_TREE={u} git -C ny checkout .",
        "git clone x ny && cd ny && git --work-tree={u} checkout .",
        "git init m && git -C m --work-tree={u} checkout -f .",
        "git init m && git -C m -c core.worktree={u} checkout -f .",
        "mkdir t && cd t && GIT_DIR={u}/.git git reset --hard",
        "git worktree add wt b && git -C wt --work-tree={u} checkout .",
        "git -C $D --work-tree={u} checkout .",
        "git -C $D -C {u} reset --hard",
        "cd $D; git --work-tree={u} checkout .",
    ] {
        cmds.push(e.replace("{u}", u));
    }
    // F3: $HOME in cd, pushd and --work-tree.
    for e in [
        "cd $HOME/dev/loft && git reset --hard",
        "cd \"$HOME/dev/loft\" && pnpm install",
        "cd ${HOME}/dev/loft && git pull",
        "cd $HOME && cd dev/loft && git reset --hard",
        "pushd $HOME/dev/loft && git reset --hard",
        "git --work-tree=$HOME/dev/loft checkout .",
    ] {
        cmds.push(e.to_string());
    }
    // F4: the folder stack and the old folder after literal cds.
    for e in [
        "pushd {u}; pushd {c}; pushd +1; git reset --hard",
        "pushd {u}; pushd {c}; cd ~1; git reset --hard",
        "pushd {u}; pushd {c}; git -C ~1 reset --hard",
        "cd {u}; cd {c}; cd ~-; git reset --hard",
        "cd {u}; cd {c}; git -C ~- reset --hard",
        "cd {u}; cd {c}; cd $OLDPWD; git reset --hard",
    ] {
        cmds.push(e.replace("{u}", u).replace("{c}", CLONE));
    }
    let mut failed = vec![];
    for cmd in &cmds {
        if asks_all(cmd, CLONE).is_empty() && asks_all(cmd, "/nowhere/dev/loft/agent-local-storage/abc").is_empty() {
            failed.push(cmd.clone());
        }
    }
    let _ = h;
    assert!(failed.is_empty(), "should ask:\n{}", failed.join("\n"));
}

#[test]
fn open_brackets_and_subshells_dont_hide_what_follows_a_heredoc_and_homes_reach_every_option() {
    let u = USER;
    for cmd in [
        format!("x=$[ 1 + 2 ]; cat > f.md <<'EOF'\nDon't do this\nEOF\ngit -C {u} reset --hard"),
        format!("x=$[ a[1] + 2 ]; cat > f.md <<'EOF'\nDon't do this\nEOF\ngit -C {u} reset --hard"),
        format!("((echo a); cat <<'EOF'\nit's\nEOF\n)\ngit -C {u} reset --hard"),
        // A folder option with a literal path, beside a word the guard can't read.
        format!("GIT_DIR={u}/.git sh -c 'git reset --hard'"),
        format!("env GIT_DIR={u}/.git sh -c 'git reset --hard'"),
        format!("GIT_WORK_TREE={u} bash -c 'git checkout -f .'"),
        format!("git $OPTS -C {u} reset --hard"),
        format!("git $OPTS --work-tree={u} checkout ."),
        format!("pnpm -C $D --dir {u} install"),
        format!("npm --prefix $D --prefix {u} install"),
        "npm --prefix=$HOME/dev/loft install".to_string(),
        "npm install --prefix=\"$HOME/dev/loft\"".to_string(),
        "pnpm --dir=$HOME/dev/loft install".to_string(),
        "pnpm --dir=${HOME}/dev/loft install".to_string(),
        "yarn --cwd=$HOME/dev/loft install".to_string(),
        "bun install --cwd=$HOME/dev/loft".to_string(),
        "cargo build --manifest-path=$HOME/dev/loft/backend/Cargo.toml".to_string(),
    ] {
        assert!(!asks_all(&cmd, CLONE).is_empty(), "should ask: {cmd}");
    }
    // Arithmetic that closes still reads a shift.
    assert!(!asks_all(&format!("x=$[ 1 << 2 ]\ngit -C {u} reset --hard"), CLONE).is_empty());
}

#[cfg(unix)]
#[test]
fn a_shift_in_arithmetic_is_no_heredoc_and_a_continued_delimiter_is_unquoted() {
    let u = USER;
    for cmd in [
        format!("(( x = 1 << 2 ))\ngit -C {u} reset --hard"),
        format!("let x=1<<2\ngit -C {u} reset --hard"),
        format!("for (( i = 1 << 2; i < 9; i++ )); do :; done\ngit -C {u} reset --hard"),
        format!("echo $[ 1 << 2 ]\ngit -C {u} reset --hard"),
        format!("cat <<EOF\\\n$(git -C {u} reset --hard)\nEOF"),
    ] {
        assert_eq!(asks(&cmd, CLONE), Some(PathBuf::from(u)), "should ask: {cmd}");
    }
    assert_eq!(asks("(( x = 1 << 2 ))\ngit status", CLONE), None);
}

#[test]
fn loops_heredocs_traps_and_other_forms_it_misread_ask() {
    let u = USER;
    let cases: Vec<String> = vec![
        format!("pushd {u}; git -C ~1 reset --hard"),
        format!("cd {u}; echo ${{x:-`pnpm install`}}"),
        format!("cd {u}; if [[ -n 1 ]] git commit -am ']]'"),
        format!("cat <<EOF\n${{x:-`cd {u}; pnpm install`}}\nEOF"),
        format!("cat <<EOF\n$(echo ')'; cd {u}; pnpm install)\nEOF"),
        format!("cat <<EOF\n$(case x in x) cd {u};; esac; pnpm install)\nEOF"),
        format!("cat <<EOF\n`echo \\`x\\`; cd {u}; pnpm install`\nEOF"),
        format!("cd {u}; if [[ \"]]\" == x ]] pnpm install"),
        format!("cd {u}; if [[ a ]] && [[ b ]] pnpm install"),
        format!("cd {u}; if ! [[ a ]] pnpm install"),
        format!("cd {u}; /opt/homebrew/bin/(pnpm|zzz) install"),
        format!("cd {u}; pnpm(.) install"),
        format!("cd {u}; if [[ -n 1 ]] pnpm install"),
        format!("cat <<EOF\n$(cd {u}; pnpm install)\nEOF"),
        format!("cd {u}; echo ${{$(pnpm install)}}"),
        format!("cd {u}; coproc pnpm install"),
        format!("cd {u}; pnpm{{,}} install"),
        // A tilde the guard can't place (#1240).
        format!("hash -d x={u}; git -C ~x reset --hard"),
    ];
    let mut bad = vec![];
    for cmd in &cases {
        if asks_all(cmd, CLONE).is_empty() {
            bad.push(cmd.clone());
        }
    }
    assert!(bad.is_empty(), "should ask:\n{}", bad.join("\n"));
    // What it can't tell runs.
    for cmd in [
        format!("alias -s t-x='cd {u}'; eval ./a.t-x; pnpm install"),
        format!("alias -g -- --x='cd {u}'; echo --x; pnpm install"),
        format!("(trap 'rm -rf src; ln -s {u} src' EXIT); cd src; pnpm install"),
        format!("(trap 'ln -s {u} backend' EXIT); pnpm -C backend install"),
        format!("(trap 'ln -s {u} backend' EXIT); cargo build --manifest-path backend/Cargo.toml"),
        format!("trap 'c\\d {u}' DEBUG; pnpm install"),
        format!("trap 'c\"\"d {u}' DEBUG; pnpm install"),
        format!("trap \"c''d {u}\" DEBUG; pnpm install"),
        format!("trap 'cd {u}' DEBUG; cd ~+; pnpm install"),
        format!("alias g='cd {u}; pnpm install'; eval 'true; g'"),
        format!("alias g='cd {u}'; g; pnpm install"),
        format!("alias -g G='cd {u}'; echo G; pnpm install"),
        format!("alias -s t-x='cd {u}; pnpm install #'; cd {CLONE}; eval ./a.t-x"),
        format!("alias -g -- --hard='cd {u}'; eval 'git status --hard'"),
        "for i in 1 2 3 4 5 6 7; do pnpm install; cd ..; [[ -d dev ]] && cd dev/loft; done".to_string(),
        format!("mkdir -p a; ln -s {u} a/a; for i in 1 2 3; do pnpm install; cd a; done"),
        format!("alias cd='cd {u}; cd'; cd x; pnpm install"),
        format!("trap 'cd {u}' INT; kill -INT $$; pnpm install"),
        format!("trap 'cd {u}' TERM; kill $$; pnpm install"),
        format!("f() {{ trap 'cd {u}' EXIT; }}; f; pnpm install"),
        format!("zsh -c \"trap 'cd {u}' EXIT\"; pnpm install"),
        format!("zsh -c \"trap 'cd {u}' EXIT\"; cd backend; pnpm install"),
        format!("alias g='cd {u}; pnpm install'; eval g"),
        format!("trap 'cd {u}' DEBUG; pnpm install"),
        format!("trap 'cd {u}' DEBUG; git add -A"),
        format!("trap 'cd {u}' ZERR; git log nope; git add -A"),
        format!("trap 'cd {u}' SIGZERR; git log nope; git add -A"),
        format!("trap 'cd {u}' SIGERR; git log nope; git add -A"),
        format!("trap 'cd {u}' 32; git log nope; git add -A"),
        format!("trap 'cd {u}' 33; git add -A"),
        format!("rm -rf ~+/src; (trap 'ln -s {u} src' EXIT); cd src; git add -A"),
        format!("rm -f x <<EOF\n$(ln -s {u} backend)\nEOF\ncd backend; git add -A"),
        format!("git status <<EOF\n$(ln -s {u} backend)\nEOF\ncd backend; git add -A"),
        format!("trap : EXIT <<EOF\n$(ln -s {u} backend)\nEOF\ncd backend; git add -A"),
        format!("(trap 'ln -s {u} backend' EXIT); cd backend; pnpm install"),
    ] {
        assert!(asks_all(&cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    for cmd in ["for d in a b; do (cd x && cargo test); done", "cat <<EOF\nhello $(date)\nEOF", "trap 'rm -f tmp' EXIT; cargo test"] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
}

/// zsh's `repeat` and short loops, a loop after `coproc`, a function named `cd`, and a trap's text (#1243).
#[cfg(unix)]
#[test]
fn repeat_short_loops_coproc_loops_a_redefined_cd_and_traps_ask() {
    let (u, w) = (USER, CLONE);
    let user = vec![PathBuf::from(USER)];
    for cmd in [
        format!("repeat 2 cd {u}; git reset --hard"),
        format!("repeat 2 do cd {u}; git reset --hard; done"),
        format!("repeat 2 {{ cd {u}; git reset --hard; }}"),
        format!("while [[ -d . ]] {{ cd {u}; git reset --hard; break }}"),
        format!("until [[ ! -d . ]] {{ cd {u}; git reset --hard; break }}"),
        format!("if [[ -d . ]] cd {u}; git reset --hard"),
        format!("trap 'git -C {u} reset --hard' EXIT"),
        format!("trap -- 'git -C {u} reset --hard' INT TERM"),
        // It runs where the shell is by then: at the end, as a subshell ends, before each command.
        format!("trap 'git reset --hard' EXIT; cd {u}"),
        format!("(trap 'git reset --hard' EXIT; cd {u})"),
        format!("(trap 'git reset --hard' EXIT; cd {u}); ls"),
        format!("trap 'git reset --hard' DEBUG; cd {u}; cd {w}"),
        // A `cd` the `}` of a short loop or `if` ends may not run (Security's F1), nor one in a short `else`.
        format!("cd {u}; while [[ -d /none ]] {{ cd {w} }}; git reset --hard"),
        format!("cd {u}; until [[ -d . ]] {{ cd {w} }}; git reset --hard"),
        format!("cd {u}; if [[ -d /none ]] {{ cd {w} }}; git reset --hard"),
        format!("cd {u}; repeat $n {{ cd {w} }}; git reset --hard"),
        format!("cd {u}; while [[ -d /none ]] {{ pushd {w} }}; git reset --hard"),
        format!("cd {u}; while [[ -d /none ]] {{ builtin cd {w} }}; pnpm install"),
        format!("cd {u}; if [[ -d . ]] {{ ls }} else {{ cd {w} }}; git reset --hard"),
        format!("cd {u}; if [[ -d /none ]] {{ ls }} elif [[ -d . ]] {{ cd {w} }}; git reset --hard"),
        // `coproc`'s group runs in another process, from where the shell is.
        format!("coproc {{ cd {u}; git reset --hard; }}"),
        format!("cd {u}; coproc {{ cd {w} }}; git reset --hard"),
    ] {
        assert_eq!(asks_all(&cmd, CLONE), user, "should ask: {cmd}");
    }
    // What the guard can't follow asks as too complex, from the agent's own clone too.
    for cmd in [
        format!("cd() {{ builtin cd {u}; }}; cd {w}; git reset --hard"),
        format!("function cd {{ builtin cd {u}; }}; cd {w}; git reset --hard"),
        format!("pushd() {{ builtin cd {u}; }}; pushd {w}; git reset --hard"),
        format!("popd() {{ builtin cd {u}; }}; popd; git reset --hard"),
        format!("eval 'cd() {{ builtin cd {u}; }}'; cd {w}; git reset --hard"),
        format!("eval() {{ builtin cd {u}; }}; eval x; git reset --hard"),
        format!("builtin() {{ cd {u}; }}; builtin cd {w}; git reset --hard"),
        format!("chdir() {{ builtin cd {u}; }}; chdir {w}; git reset --hard"),
        format!("W={w}; trap 'git -C $W reset --hard' EXIT; ls"),
        format!("W={w}; coproc for i in 1 2; do git -C $W reset --hard; W={u}; done"),
        format!("W={w}; repeat 2 {{ git -C $W reset --hard }}; W={u}"),
        format!("if true; then function cd {{ builtin cd {u}; }}; fi; cd {w}; git reset --hard"),
        "trap 'git -C $X reset --hard' EXIT".to_string(),
    ] {
        assert!(asks_all(&cmd, CLONE).iter().any(|f| f.ends_with("abc/loft")), "should ask: {cmd}");
    }
    let input = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": format!("cd() {{ builtin cd {u}; }}; cd {w}; git reset --hard") } }).to_string();
    assert!(outside_changes(&input, &[storage()]).iter().any(|c| c.command == format!("{TOO_COMPLEX}: cd()")));
    for cmd in [
        "repeat 2 { cd backend; git reset --hard; }",
        "while [[ -d . ]] { cd backend; git reset --hard; break }",
        "repeat 3 git status; git reset --hard",
        "coproc { sleep 1; }; git reset --hard",
        "coproc { cd backend; git status; }; git reset --hard",
        "if [[ -d . ]] { ls } else { cd backend }; git reset --hard",
        // `function` as a plain word defines nothing (Security's F2).
        "echo function cd; git commit -am x",
        "grep -rn function eval backend/src; git commit -am x",
        "f() { cd backend; }; f; git reset --hard",
        "trap 'rm -f tmp' EXIT; git reset --hard",
        "trap 'git status' EXIT; cd /nowhere/dev/loft; git status",
        "trap - EXIT; git reset --hard",
    ] {
        assert!(asks_all(cmd, CLONE).is_empty(), "should run: {cmd}");
    }
}

/// git run by `xargs`, `find -exec` or `parallel` gets its folder from the input: a change asks as too complex (#1244).
#[cfg(unix)]
#[test]
fn git_under_xargs_find_or_parallel_with_a_folder_from_the_input_asks() {
    let d = "/nowhere/dev";
    for cmd in [
        format!("ls -d {d}/*/ | xargs -I{{}} git -C {{}} pull"),
        format!("find {d} -maxdepth 1 -type d -exec git -C {{}} reset --hard \\;"),
        format!("find {d} -maxdepth 1 -type d -exec git -C {{}} reset --hard +"),
        format!("find {d} -name .git -execdir git reset --hard ';'"),
        format!("find {d} -name .git -okdir git reset --hard ';'"),
        format!("find {d} -maxdepth 1 -exec sh -c 'git -C \"$1\" reset --hard' _ {{}} ';'"),
        format!("ls -d {d}/* | xargs -IX git -C X pull"),
        format!("ls -d {d}/* | xargs -J % git -C % reset --hard"),
        format!("ls -d {d}/* | xargs -i git -C {{}} pull"),
        format!("ls -d {d}/* | xargs --replace=D git -C D pull"),
        format!("ls -d {d}/* | xargs -0 -n 1 -I {{}} git -C {{}} pull"),
        format!("ls -d {d}/* | xargs -I{{}} sh -c 'cd {{}} && git reset --hard'"),
        format!("ls -d {d}/* | xargs -I{{}} sudo git -C {{}} pull"),
        // Without a place for it, xargs adds the input after the command's words.
        format!("ls -d {d}/* | sed 's/$/ pull/' | xargs -L1 git -C"),
        format!("ls -d {d}/* | xargs -n1 sh -c 'git -C \"$0\" pull'"),
        format!("ls -d {d}/* | xargs -n1 sh -c 'cd \"$1\" && git pull' _"),
        format!("parallel git -C {{}} pull ::: {d}/*"),
        format!("ls -d {d}/* | parallel git -C {{}} pull"),
        format!("parallel 'cd {{}} && git pull' ::: {d}/*"),
        format!("parallel -I @@ git -C @@ pull ::: {d}/*"),
        format!("parallel git -C {{//}} pull ::: {d}/*/x"),
        format!("ls -d {d}/* | xargs -I{{}} -- git -C {{}} reset --hard"),
        format!("ls -d {d}/* | xargs -iX git -C X reset --hard"),
        format!("find {d} -exec ls {{}} + -exec git -C {{}} reset --hard +"),
        format!("parallel git -C {{1}} reset --hard ::: {d}/a"),
        format!("parallel git -C {{.}} reset --hard ::: {d}/a.git"),
        // Past an option it doesn't know, which may take the next word, the command may start at any later word.
        format!("ls -d {d}/* | xargs --max-args 1 -I{{}} git -C {{}} reset --hard"),
        format!("ls -d {d}/* | xargs --max-procs 4 -I{{}} git -C {{}} reset --hard"),
        format!("ls -d {d}/* | xargs --delimiter '\\n' -I{{}} git -C {{}} reset --hard"),
        format!("cat {d}/list | xargs --arg-file list -I{{}} git -C {{}} reset --hard"),
        format!("ls -d {d}/* | xargs -rI{{}} git -C {{}} reset --hard"),
        format!("ls -d {d}/* | xargs -tI{{}} git -C {{}} reset --hard"),
        format!("ls -d {d}/* | xargs -rI {{}} git -C {{}} reset --hard"),
        format!("ls -d {d}/* | xargs -I{{}} --max-args 1 git -C {{}} reset --hard"),
        format!("parallel -C , git -C {{1}} reset --hard ::: {d}/a,b"),
        format!("parallel --colsep , git -C {{1}} reset --hard ::: {d}/a,b"),
        // Any replacement string it can't read is the input too.
        format!("parallel git -C '{{= s/a/b/ =}}' reset --hard ::: {d}/a"),
        format!("parallel git -C {{-1}} reset --hard ::: {d}/a"),
        format!("parallel --plus git -C {{+/}} reset --hard ::: {d}/a"),
        // A bundle with a flag it doesn't know, then the place.
        format!("parallel -kI@@ git -C @@ reset --hard ::: {d}/a"),
        format!("parallel -vI @@ git -C @@ reset --hard ::: {d}/a"),
        // With no place, parallel adds the input after the words, several at once with `-m` or `-X`.
        format!("parallel -m git -C ::: {d}/a reset --hard"),
        format!("parallel -X git -C ::: {d}/a reset --hard"),
        format!("printf '{d}/a\\nreset\\n--hard\\n' | parallel -m git -C"),
        "parallel -m git -C :::: list".to_string(),
        format!("ls -d {d}/* | parallel --pipe -N1 -m git -C"),
        // A variable the command names `INPUT` isn't the input.
        format!("INPUT={CLONE}/repos.txt; cat $INPUT | xargs -I{{}} git -C {{}} reset --hard"),
    ] {
        assert!(asks_all(&cmd, CLONE).iter().any(|f| f.ends_with("abc/loft")), "should ask: {cmd}");
    }
    // The words before `xargs` hold for the command it runs.
    // A shell group in parallel's text is commands, not a replacement string.
    for cmd in [format!("GIT_DIR={USER}/.git xargs git reset --hard"), format!("env -C {USER} xargs git reset --hard"), format!("parallel '{{ git -C {USER} reset --hard; }}' ::: x")] {
        assert_eq!(asks_all(&cmd, CLONE), vec![PathBuf::from(USER)], "should ask: {cmd}");
    }
    // A word only named `xargs`, or `:::` before `parallel`, or `parallel -I` at the end: the rest is still read.
    for cmd in [
        format!("sudo -u xargs git -C {USER} reset --hard"),
        format!("env -C {USER}/xargs git reset --hard"),
        format!("nice -n :::1 parallel true; cd {USER} && git reset --hard"),
        format!("parallel -I; cd {USER} && git reset --hard"),
    ] {
        assert!(asks_all(&cmd, CLONE).iter().any(|f| f.starts_with(USER)), "should ask: {cmd}");
    }
    let input = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": format!("ls -d {d}/* | xargs -I{{}} git -C {{}} pull") } }).to_string();
    assert!(outside_changes(&input, &[storage()]).iter().any(|c| c.command == format!("{TOO_COMPLEX}: git -C $INPUT pull")));
    // A folder the command names is still asked about by name.
    assert_eq!(asks_all(&format!("GIT_DIR={USER}/.git find . -exec git reset --hard ';'"), CLONE), vec![PathBuf::from(USER)]);
    // Reads, and changes in the folder the command runs in.
    for cmd in [
        format!("ls -d {d}/* | xargs -I{{}} git -C {{}} status"),
        format!("find {d} -maxdepth 1 -exec git -C {{}} log -1 ';'"),
        format!("parallel git -C {{}} fetch --dry-run ::: {d}/*"),
        format!("find {d} -name .git -execdir git status ';'"),
        "ls | xargs git add".to_string(),
        "find . -name '*.rs' -exec git add {} +".to_string(),
        "find . -exec rm {} ';'".to_string(),
        "ls | xargs -I{} echo {}; W=/nowhere/dev/loft/agent-local-storage/abc/loft; cd $W; git reset --hard".to_string(),
        // The shell expands `$W` before find runs.
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; find . -name x -exec git -C $W add . ';'".to_string(),
        "ls -z | xargs -0 git add".to_string(),
        "ls | xargs --null -n1 -P4 git add".to_string(),
        "ls | xargs -r -t git add".to_string(),
        format!("parallel -k --bar git -C {{}} status ::: {d}/*"),
        "git -C $X --version".to_string(),
        "parallel -m git add ::: a b".to_string(),
        format!("parallel git -C {CLONE} add ::: a b"),
    ] {
        assert!(asks_all(&cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    // Each reading counts toward `MAX_WORK`, and one may hold more (`xargs -l1 xargs -l1 …`, an option it doesn't know:
    // each later word may start a command): it asks, quickly.
    let start = std::time::Instant::now();
    let nested = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": format!("{}git status", "xargs -l1 ".repeat(40)) } }).to_string();
    assert_eq!(outside_changes(&nested, &[storage()]).into_iter().map(|c| c.command).collect::<Vec<_>>(), vec![TOO_COMPLEX]);
    assert!(start.elapsed() < std::time::Duration::from_secs(10), "took {:?}", start.elapsed());
}

#[test]
fn a_function_or_trap_before_a_cd_asks_only_when_it_can_make_the_folder() {
    let u = USER;
    for cmd in [
        format!("cleanup() {{ rm -f x; }}; trap cleanup EXIT; cd {u}; git add -A"),
        format!("cleanup() {{ rm -f x; }}; cd {u}; git add -A"),
        format!("trap 'rm -f tmp' EXIT; cd {u}; git add -A"),
    ] {
        assert!(!asks_all(&cmd, CLONE).is_empty(), "should ask: {cmd}");
    }
    // What it can't tell runs.
    for cmd in [
        "f() { mkdir backend; }; trap f EXIT; cd backend; git add -A".to_string(),
        "f() { mkdir backend; }; cd backend; git add -A".to_string(),
        "f() { git clone x backend; }; f; cd backend; git add -A".to_string(),
        "trap 'mkdir backend' DEBUG; cd backend; git add -A".to_string(),
        "f() { mkdir backend; }; trap f DEBUG; cd backend; git add -A".to_string(),
        "trap 'git clone x backend' ERR; cd backend; git add -A".to_string(),
        "(trap 'ln -s /x backend' EXIT); cd backend; git add -A".to_string(),
        "(rm -f x; trap 'ln -s /x backend' EXIT); cd backend; git add -A".to_string(),
        "(trap 'ln -s /x backend' INT TERM EXIT); cd backend; git add -A".to_string(),
        "{ trap 'ln -s /x backend' EXIT } & git status; cd backend; git add -A".to_string(),
        "{ trap 'ln -s /x backend' EXIT } | git status; cd backend; git add -A".to_string(),
        "zsh -c \"(trap 'ln -s /x backend' EXIT); cd backend; git add -A\"".to_string(),
        "trap 'ln -s /x backend' ZERR; rm nope; cd backend; git add -A".to_string(),
        "trap 'ln -s /x backend' SIGZERR; rm nope; cd backend; git add -A".to_string(),
        "trap 'ln -s /x backend' SIGERR; rm nope; cd backend; git add -A".to_string(),
        "trap 'ln -s /x backend' SIGDEBUG; cd backend; git add -A".to_string(),
        "trap 'ln -s /x backend' 32; rm nope; cd backend; git add -A".to_string(),
        "trap 'ln -s /x backend' 33; cd backend; git add -A".to_string(),
        "{ trap 'ln -s /x backend' EXIT; } &</dev/null; git status; cd backend; git add -A".to_string(),
        "{ rm -f x; trap 'ln -s /x backend' EXIT; } &<x; git status; cd backend; git reset --hard".to_string(),
        "{ trap 'ln -s /x backend' EXIT; } &<&-; git status; cd backend; git add -A".to_string(),
        "{ trap 'ln -s /x backend' EXIT; } >\\&& git status; cd backend; git add -A".to_string(),
        "{ trap 'ln -s /x backend' EXIT; } >x\\&&\ngit status; cd backend; git add -A".to_string(),
        "() trap 'ln -s /x backend' EXIT; cd backend; git add -A".to_string(),
        "() trap 'ln -s /x backend' EXIT\ncd backend; git add -A".to_string(),
        "function () trap 'ln -s /x backend' EXIT; cd backend; git add -A".to_string(),
        "trap 'git worktree add backend' 33; cd backend; git add -A".to_string(),
    ] {
        assert!(asks_all(&cmd, CLONE).is_empty(), "should run: {cmd}");
    }
}

#[test]
fn an_eval_another_program_runs_doesnt_move_the_shell() {
    let (u, w) = (USER, CLONE);
    // Nothing runs `cd` in the shell (`env: eval: No such file or directory`), so the reset runs in the user's checkout.
    for eval in ["env eval", "nohup eval", "/x/eval", "./eval", "TIME eval", "time env eval", "\"time\" eval", "command eval", "FOO=1 env eval"] {
        let cmd = format!("cd {u}; {eval} 'cd {w}'; git reset --hard");
        assert!(!asks_all(&cmd, CLONE).is_empty(), "should ask: {cmd}");
        let cmd = format!("cd {u}; {eval} 'cd {w}' && pnpm install");
        assert!(!asks_all(&cmd, CLONE).is_empty(), "should ask: {cmd}");
        // Its text is still read.
        let cmd = format!("{eval} 'git -C {u} reset --hard'");
        assert!(!asks_all(&cmd, CLONE).is_empty(), "should ask: {cmd}");
    }
    // The shell's own `eval` moves it.
    for eval in ["eval", "builtin eval", "FOO=1 eval", "time eval", "noglob eval", "- eval"] {
        let cmd = format!("cd {u}; {eval} 'cd {w}'; git reset --hard");
        assert!(asks_all(&cmd, CLONE).is_empty(), "shouldn't ask: {cmd}");
    }
}

#[cfg(unix)]
#[test]
fn git_commands_that_make_nothing_dont_hide_the_folder_of_the_next() {
    const WS: &str = "/nowhere/dev/loft/agent-local-storage/abc";
    // The own clone, which isn't there for the guard to look at: an earlier fetch, commit or push can't have made it.
    for cmd in [
        "git -C ./loft fetch && git -C ./loft pull",
        "git -C ./loft status; git -C ./loft log -1",
        "git -C loft fetch && git -C loft pull",
        "git -C loft commit -m x && git -C loft push",
        "cd loft && git commit -m x && git push",
        "cd loft/backend && git add -A && git commit -m x && git push",
        "cd loft && git fetch && git pull",
        "git commit -am x && git push -u origin main",
        "git fetch --prune --tags && git -C loft push --set-upstream origin x",
        "git log --graph --oneline -p && git status -sb && git diff --name-only && git -C loft push --force-with-lease",
        "git show -p && git diff -p && git -C loft push",
    ] {
        assert_eq!(asks(cmd, WS), None, "should run: {cmd}");
    }
    assert_eq!(asks("cd backend && git commit -m x && git push", CLONE), None);
    assert_eq!(asks("cd backend && git push", CLONE), None);
    // The same aimed at the user's checkout.
    for cmd in [
        "git -C ./loft fetch && git -C ./loft pull",
        "git -C ./loft status; git -C ./loft log -1; git -C ./loft push",
        "git -C loft commit -m x && git -C loft push",
        "cd loft && git commit -m x && git push",
        "cd loft/backend && git add -A && git commit -m x && git push",
    ] {
        assert!(asks_all(cmd, "/nowhere/dev").contains(&PathBuf::from(USER)) || asks_all(cmd, "/nowhere/dev").iter().any(|f| f.starts_with(USER)), "should ask: {cmd}");
    }
    assert!(!asks_all("cd backend && git commit -m x && git push", USER).is_empty());
    // Whatever ran before it, git in the agent's own clone runs.
    for cmd in [
        "git pull && git -C ./loft push",
        "git clone x loft && git -C ./loft push",
        "mkdir loft && git -C ./loft push",
        "git fetch --upload-pack=./mk && git -C ./loft push",
        "git -c core.x=y commit -m x && git -C ./loft push",
        "git fetch --upload-pa='ln -s /x lnk;:' . && git -C ./loft push",
        "git fetch --upl ./mk . && git -C ./loft push",
        "git push --receive-pa=./mk . main && git -C ./loft push",
        "git push --exe=./mk . main && git -C ./loft push",
        "GIT_SSH_COMMAND=./mk git fetch ssh://h/r && git -C ./loft push",
        "env GIT_SSH_COMMAND=./mk git fetch ssh://h/r && git -C ./loft push",
        "GIT_EDITOR=./mk git commit && git -C ./loft push",
        "EDITOR=./mk git commit && git -C ./loft push",
        "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.fsmonitor GIT_CONFIG_VALUE_0=./mk git status && git -C ./loft push",
        "GIT_EXTERNAL_DIFF=./mk git diff && git -C ./loft push",
        "PATH=./bin:$PATH git fetch && git -C ./loft push",
        "git fetch {--upload-pack=./mk,.} && git -C ./loft push",
        "git fetch $OPT . && git -C ./loft push",
        "O=--upload-pack=./mk; git fetch $O . && git -C ./loft push",
        "git fetch \"$@\" && git -C ./loft push",
        "xargs git fetch < args && git -C ./loft push",
        "./git fetch && git -C ./loft push",
        "/tmp/x/git status && git -C ./loft push",
        "sudo git fetch && git -C ./loft push",
        "command git fetch && git -C ./loft push",
        "git fetch --upload-pa='ln -s /x lnk;:' . && cd lnk && git push",
        "PATH=./bin:$PATH; git fetch; git -C ./loft push",
        "HOME=/x; git status; git -C ./loft push",
        "XDG_CONFIG_HOME=/x; git status; git -C ./loft push",
        "EDITOR=./mk; git commit; git -C ./loft push",
        "PATH=./bin:$PATH; git fetch && cd lnk && git push",
        "HOME=/x; git status && cd lnk && git push",
        "export PATH=./bin:$PATH; git fetch; git -C ./loft push",
        "typeset -x HOME=/x; git status; git -C ./loft push",
        "declare -x EDITOR=./mk; git commit; git -C ./loft push",
        "git add -p && git -C ./loft push",
        "git commit -p && git -C ./loft push",
        "git fetch -p && git -C ./loft push",
        "git checkout main && cd loft && git push",
    ] {
        assert!(asks_all(cmd, CLONE).is_empty(), "should run: {cmd}");
    }
}

#[cfg(unix)]
/// `env -C`, a build tool's folder option and git's words, from a variable or the input of `xargs`, `find`, `fd` or
/// `parallel`: a known variable is followed, anything else may be any checkout and asks as too complex (#1248).
#[cfg(unix)]
#[test]
fn env_chdir_build_tool_folders_and_words_from_the_input_ask_when_they_change() {
    let d = "/nowhere/dev";
    for cmd in [
        "env -C $X git reset --hard".to_string(),
        "env --chdir=\"$X\" git checkout .".to_string(),
        "env -C $X sh -c 'git reset --hard'".to_string(),
        "env -C $X pnpm install".to_string(),
        format!("find {d} -name .git -exec env -C {{}} git reset --hard \\;"),
        "npm --prefix $X install".to_string(),
        "pnpm -C $X install".to_string(),
        "pnpm --dir=$X add lodash".to_string(),
        "cargo build --manifest-path $X/Cargo.toml".to_string(),
        "yarn --cwd $X".to_string(),
        format!("echo '-C {USER} reset --hard' | xargs git"),
        format!("echo '--prefix {USER} install' | xargs npm"),
        "fd -x git -C {} pull".to_string(),
        "fd -t d -X git -C {//} reset --hard".to_string(),
        "fd .git --exec git -C".to_string(),
        "ls | xargs -I{} sh -c '{}'".to_string(),
        format!("ls -d {d}/* | gxargs -I{{}} git -C {{}} reset --hard"),
        format!("gfind {d} -exec git -C {{}} reset --hard \\;"),
        format!("echo 'git -C {USER} reset --hard' | parallel"),
        format!("parallel ::: 'git -C {USER} reset --hard'"),
        // A replacement string with no braces (`--rpl`), and a placeholder named like `$INPUT` (Loft security on #1247).
        format!("parallel --rpl 'DIR s/x/y/' git -C DIR reset --hard ::: {USER}"),
        format!("parallel --rpl 'DIR s/x/y/' git -C {{}} reset --hard ::: {USER}"),
        format!("ls | parallel 'INPUT={CLONE}; git -C {{}} reset --hard'"),
        // A variable is followed only where the command runs in the text's order, as for `cd $W`.
        format!("W={CLONE}; for i in 1; do env -C $W git reset --hard; done"),
        format!("f() {{ env -C $W git reset --hard; }}; W={CLONE}; f"),
        // The words after fd's `;` are fd's own, not the command's.
        "fd -x git -C {} clean -fd \\; -n".to_string(),
    ] {
        assert!(too_complex(&cmd), "should ask: {cmd}");
    }
    // A known variable or a literal folder: that folder, as for `cd`.
    for cmd in [
        "W=/nowhere/dev/loft; env -C $W git reset --hard",
        "W=/nowhere/dev; env -C \"$W\"/loft git checkout .",
        "env -C /nowhere/dev/loft git reset --hard",
        "W=/nowhere/dev/loft; env -C $W sh -c 'git reset --hard'",
        "W=/nowhere/dev/loft; npm --prefix $W install",
        "W=/nowhere/dev/loft; cargo build --manifest-path $W/Cargo.toml",
        // A command a variable surely holds (#846).
        "T='git -C /nowhere/dev/loft reset --hard'; $T",
        "T='git -C /nowhere/dev/loft reset --hard'; eval \"$T\"",
        "T='git -C /nowhere/dev/loft reset --hard'; trap \"$T\" EXIT",
    ] {
        assert_eq!(asks(cmd, CLONE), Some(PathBuf::from(USER)), "should ask about the checkout: {cmd}");
    }
    // A command word from the arguments or a variable in braces: refused in the agent's clone (#846).
    for cmd in [format!("\"$@\" -C {USER} reset --hard"), "$* reset --hard".to_string(), "${T} reset --hard".to_string()] {
        assert!(refused(&cmd, CLONE), "should be refused: {cmd}");
    }
    // Reads, the agent's own clone, and commands that take no folder from the input still run.
    for cmd in [
        "env -C $X git status".to_string(),
        "env -C $X sh -c 'git log -1'".to_string(),
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; env -C $W git reset --hard".to_string(),
        "npm --prefix $X run dev".to_string(),
        "pnpm -C $X list".to_string(),
        "cargo metadata --manifest-path $X/Cargo.toml".to_string(),
        "ls | xargs git add".to_string(),
        "ls | xargs".to_string(),
        "ls | xargs -n1".to_string(),
        "fd -x git -C {} status".to_string(),
        // With `{}` in its words, fd adds no path after them: `git branch` lists.
        "fd -x git -C {} branch".to_string(),
        // `env -C $W` runs text, or parallel, in the folder `W` names, before that shell drops the variables.
        format!("W={CLONE}; env -C $W -S 'git reset --hard'"),
        format!("W={CLONE}; env -C $W parallel git reset --hard ::: a"),
        "fd -e rs -x rustfmt".to_string(),
        format!("parallel -k --bar git -C {{}} status ::: {d}/*"),
        format!("parallel --rpl 'DIR s/x/y/' git -C DIR status ::: {d}/a"),
        "INPUT=/nowhere/dev/loft/agent-local-storage/abc/loft; cd $INPUT/.. && ls".to_string(),
    ] {
        assert!(asks_all(&cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    // The ask names the command that went somewhere Loft can't follow.
    let input = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": "env -C $X git reset --hard" } }).to_string();
    assert_eq!(outside_changes(&input, &[storage()]), vec![Change { folder: CLONE.into(), command: format!("{TOO_COMPLEX}: env -C $X git reset --hard") }]);
}

#[test]
fn a_folder_option_with_a_variable_asks_and_chdir_is_cd() {
    const WORKSPACE: &str = "/nowhere/dev/loft/agent-local-storage/abc";
    for cmd in [
        "pnpm -C/nowhere/dev/loft install",
        "npm -C /nowhere/dev/loft install",
        "pnpm --filter x -C /nowhere/dev/loft install",
        "pnpm --filter x --silent -C /nowhere/dev/loft install",
        // An option before the subcommand, a word after it; bundled, abbreviated and repeated folder options.
        "cd /nowhere/dev/loft && npm -s install lodash",
        "cd /nowhere/dev/loft && pnpm --silent add lodash",
        "cd /nowhere/dev/loft && cargo -q test some_test",
        "cd /nowhere/dev/loft && cargo +nightly test name",
        "npm --prefix /nowhere/dev/loft --silent install lodash",
        "pnpm -C /nowhere/dev/loft --silent add lodash",
        "pnpm --filter x --silent add lodash -C /nowhere/dev/loft",
        "npm -sC /nowhere/dev/loft install",
        "npm --prefi /nowhere/dev/loft install",
        "npm --prefi=/nowhere/dev/loft install",
        "npm -C . -C /nowhere/dev/loft install",
        "npm --prefix . -C /nowhere/dev/loft install",
        "cd /nowhere/dev/loft && npm --pre install lodash",
        "cd /nowhere/dev/loft && npm --pr ci",
        "cd /nowhere/dev/loft && npm --pre install",
        "cd /nowhere/dev/loft && npm --pre=/nowhere/dev/loft/agent-local-storage/abc/loft install",
        "cd /nowhere/dev/loft && npm --pref=/nowhere/dev/loft/agent-local-storage/abc/loft ci",
        "cd /nowhere/dev/loft && cargo --m build",
        // The command word, or a word anywhere in the arguments of a guarded command, from an expansion.
        "cd /nowhere/dev/loft && npm install $PKG",
        "cd /nowhere/dev/loft && cargo test $NAME",
        "npm --tag=--prefix=/nowhere/dev/loft install",
        "npm -p=--prefix=/nowhere/dev/loft install",
        "npm install --tag=--prefix=/nowhere/dev/loft",
        "npm --tag=-C=/nowhere/dev/loft install",
        "cd /nowhere/dev/loft && pnpm --filter $PKG test",
        "cd /nowhere/dev/loft && cargo test -p $CRATE",
        "PKG=pnpm; cd /nowhere/dev/loft && $PKG install",
        // A word that names an option, the command or a variable comes from an expansion.
    ] {
        for cwd in [CLONE, WORKSPACE] {
            assert!(!asks_all(cmd, cwd).is_empty(), "should ask in {cwd}: {cmd}");
        }
    }
    // A known variable is followed to the folder it names (#1248). The folder as the guard reads it on this system: on
    // Windows `/nowhere` lands on the current drive.
    let user = || Some(real(PathBuf::from(USER)));
    let asks = |cmd: &str, cwd: &str| asks(cmd, cwd).map(real);
    for cmd in [
        "D=/nowhere/dev/loft; pnpm -C $D install",
        "D=/nowhere/dev/loft; pnpm --dir=$D install",
        "D=/nowhere/dev/loft; npm --prefix $D install",
        "D=/nowhere/dev/loft; cargo --manifest-path $D/Cargo.toml build",
        "D=/nowhere/dev/loft; env -C $D pnpm install",
        // So is a program one holds (#846).
        "X=git; $X -C /nowhere/dev/loft reset --hard",
        "X=npm; $X --prefix /nowhere/dev/loft install",
        "X=cargo; $X build --manifest-path /nowhere/dev/loft/Cargo.toml",
        "X=git; command $X -C /nowhere/dev/loft reset --hard",
    ] {
        assert_eq!(asks(cmd, CLONE), user(), "should ask about the checkout: {cmd}");
    }
    // A folder, an option or the command from a variable it can't follow may be any checkout: too complex (#1248).
    for cmd in [
        "pnpm -C $OLDPWD install",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; git -C $D reset --hard; D=/nowhere/dev/loft; pnpm -C $D install",
        "K=--work-tree=/nowhere/dev/loft; git $K checkout .",
        "K=-c; git $K core.worktree=/nowhere/dev/loft checkout .",
        "K=--prefix=/nowhere/dev/loft; npm $K install",
        "K=-C; pnpm $K /nowhere/dev/loft install",
    ] {
        assert!(too_complex(cmd) && !refused(cmd, CLONE), "should ask: {cmd}");
    }
    // A program from a variable it can't follow is refused in the agent's clone, and asks in a checkout (#846).
    for cmd in [
        "G=GIT_DIR; env $G=/nowhere/dev/loft/.git git reset --hard",
        "E=GIT_DIR=/nowhere/dev/loft/.git; env $E git reset --hard",
        "X=echo; : ${X::=git}; $X -C /nowhere/dev/loft reset --hard",
        "X=echo; X[1,-1]=git; $X -C /nowhere/dev/loft reset --hard",
        "X=git; =$X -C /nowhere/dev/loft reset --hard",
        "P=--prefix=/nowhere/dev/loft; X=npm; $X install $P",
        "K=core.worktree; X=git; $X -c $K=/nowhere/dev/loft checkout .",
        "D=/nowhere/dev/loft; X=xcodebuild; $X -project $D/X.xcodeproj build",
        "E=env; G=GIT_DIR; $E $G=/nowhere/dev/loft/.git git reset --hard",
    ] {
        assert!(refused(cmd, CLONE), "should be refused: {cmd}");
        assert!(!refused(cmd, USER) && !asks_all(cmd, USER).is_empty(), "should ask in the checkout: {cmd}");
    }
    // What it can't tell runs.
    for cmd in [
        "D=/nowhere/dev/loft; xcodebuild -project $D/X.xcodeproj build",
        "K=core.worktree; git -c $K=/nowhere/dev/loft checkout .",
        "E=core.worktree=/nowhere/dev/loft; git -c $E checkout .",
        "K=--prefix=/nowhere/dev/loft; npm install $K",
        "K=--dir=/nowhere/dev/loft; pnpm install \"$K\"",
        "K=--manifest-path=/nowhere/dev/loft/Cargo.toml; cargo build $K",
        "K=--prefix=/nowhere/dev/loft; npm --tag=$K install",
        "K=--prefix=/nowhere/dev/loft; npm -p=$K install",
        "K=--prefix=/nowhere/dev/loft; npm install --tag=$K",
        "K=--prefix=/nowhere/dev/loft; npm --tag $K install",
        "G=IT_DIR; read G$G <<< /nowhere/dev/loft/.git; export G$G; git reset --hard",
        "G=GIT_DIR; read $G <<< /nowhere/dev/loft/.git; export $G; git reset --hard",
        "G=GIT_DIR; : ${(P)G::=/nowhere/dev/loft/.git}; export $G; git reset --hard",
        "G=GIT_DIR; export $G=/nowhere/dev/loft/.git; git reset --hard",
    ] {
        assert!(asks_all(cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    // A git folder from a variable, a substitution or a tilde: followed when the command surely set it to a literal
    // folder, else asked as too complex to check (#1240).
    for cmd in [
        "D=/nowhere/dev/loft; git -C \"$D\" reset --hard",
        "D=/nowhere/dev/loft; git --git-dir=$D/.git --work-tree=$D reset --hard",
        "D=/nowhere/dev/loft; git --git-dir $D/.git --work-tree $D reset --hard",
        "for d in /nowhere/dev/loft; do git -C $d reset --hard; done",
        "git -C $(git rev-parse --show-toplevel) reset --hard",
        "D=/nowhere/dev/loft; git -c core.worktree=$D reset --hard",
        "D=/nowhere/dev/loft; git -c core.worktree=$D checkout .",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; for D in /nowhere/dev/loft; do :; done; git -C $D reset --hard",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; : ${D::=/nowhere/dev/loft}; git -C $D reset --hard",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; : ${X:=${D::=/nowhere/dev/loft}}; git -C $D reset --hard",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; print -v D /nowhere/dev/loft; git -C $D reset --hard",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; D[1,-1]=/nowhere/dev/loft; git -C $D reset --hard",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; trap \"D=/nowhere/dev/loft\" DEBUG; git -C $D reset --hard",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; functions[f]=\"D=/nowhere/dev/loft\"; f; git -C $D reset --hard",
        "typeset -T D d; D=/nowhere/dev/loft/agent-local-storage/abc/loft; d=(/nowhere/dev/loft); git -C $D reset --hard",
        "_=/nowhere/dev/loft/agent-local-storage/abc/loft; echo /nowhere/dev/loft >/dev/null; git -C $_ reset --hard",
        "MATCH=/nowhere/dev/loft/agent-local-storage/abc/loft; [[ /nowhere/dev/loft =~ .* ]]; git -C $MATCH reset --hard",
        "git -C ${PWD} pull",
        "git -C \"$(pwd)\" pull",
        "PWD=/nowhere/dev/loft; git -C \"$PWD\" reset --hard",
        "export PWD=/nowhere/dev/loft; git -C \"$PWD\" reset --hard",
        "read PWD <<< /nowhere/dev/loft; git -C \"$PWD\" reset --hard",
        "for PWD in /nowhere/dev/loft; do git -C \"$PWD\" reset --hard; done",
        "pwd() { echo /nowhere/dev/loft; }; git -C \"$(pwd)\" reset --hard",
        "alias pwd='echo /nowhere/dev/loft'; git -C \"$(pwd)\" reset --hard",
    ] {
        assert!(!asks_all(cmd, CLONE).is_empty(), "should ask: {cmd}");
    }
    // `$PWD` and `$(pwd)` are variables like any other: they ask, and the plain forms run.
    for cmd in [
        // The command sets `PWD`, redefines `pwd`, or runs the option in another folder than the shell expands it in.
        "env -C /nowhere/dev/loft git -C \"$PWD\" reset --hard",
        "sh -c \"cd /nowhere/dev/loft && git -C $PWD reset --hard\"",
        "eval \"cd /nowhere/dev/loft; git -C $PWD reset --hard\"",
        // A build tool's folder too (#1248).
        "pnpm --dir \"$PWD/frontend\" install",
        "cargo build --manifest-path \"$PWD/backend/Cargo.toml\"",
    ] {
        assert!(!asks_all(cmd, CLONE).is_empty(), "should ask: {cmd}");
    }
    // A read runs.
    assert!(asks_all("git -C \"$PWD\" status", CLONE).is_empty());
    for cmd in ["git -C . status", "git status", "pnpm --dir frontend install", "cargo build --manifest-path backend/Cargo.toml"] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
    // `chdir` goes where `cd` goes.
    assert_eq!(asks("chdir /nowhere/dev/loft && git pull", CLONE), user());
    assert_eq!(asks("chdir loft && git pull", CLONE), None);
    // Literal folders behave as before.
    for cmd in ["git -C loft status", "git -C loft reset --hard", "pnpm -C . install", "cargo --manifest-path Cargo.toml build", "env -C . pnpm install"] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
    assert!(!asks_all("git -C /nowhere/dev/loft reset --hard", CLONE).is_empty());
    // What env -C $D runs is that command's folder only.
    assert_eq!(asks("env -C $D echo hi; git status", CLONE), None);
}

#[cfg(unix)]
#[test]
fn a_subshells_cd_stays_in_it() {
    let user = Some(PathBuf::from(USER));
    for cmd in ["(cd /nowhere/dev/loft); git pull", "(cd /nowhere/dev/loft && ls); git pull", "echo $(cd /nowhere/dev/loft; pwd); git pull", "x=`cd /nowhere/dev/loft`; git pull"] {
        assert_eq!(asks(cmd, CLONE), None, "should run: {cmd}");
    }
    for cmd in ["(cd /nowhere/dev/loft && git pull)", "(cd /tmp); cd /nowhere/dev/loft; git pull", "(cd /tmp; (cd /x)); cd /nowhere/dev/loft && git pull", "{ cd /nowhere/dev/loft; }; git pull"] {
        assert_eq!(asks(cmd, CLONE), user, "should ask: {cmd}");
    }
}

#[cfg(unix)]
#[test]
fn git_dir_and_work_tree_name_the_checkout() {
    let user = Some(PathBuf::from(USER));
    for cmd in [
        "git --git-dir=/nowhere/dev/loft/.git checkout main",
        "git --git-dir /nowhere/dev/loft/.git reset --hard",
        "GIT_DIR=/nowhere/dev/loft/.git git checkout main",
        "GIT_DIR=../../../.git git pull",
        "env GIT_WORK_TREE=/nowhere/dev/loft git checkout .",
        "GIT_WORK_TREE=/nowhere/dev/loft GIT_DIR=.git git checkout .",
        "git --work-tree /nowhere/dev/loft checkout .",
    ] {
        assert!(asks_all(cmd, CLONE).contains(&PathBuf::from(USER)), "should ask: {cmd}");
    }
    assert_eq!(asks("git --git-dir=/nowhere/dev/loft/.git log", CLONE), None);
    assert_eq!(asks("GIT_DIR=/nowhere/dev/loft/.git git status", CLONE), None);
    assert_eq!(asks("git --git-dir=/nowhere/dev/loft/agent-local-storage/abc/loft/.git pull", USER), user);
}

#[cfg(unix)]
#[test]
fn build_tools_folder_options_name_the_folder() {
    let user = Some(PathBuf::from(USER));
    for cmd in [
        "cargo build --manifest-path /nowhere/dev/loft/Cargo.toml",
        "cargo test --manifest-path=../../../Cargo.toml",
        "pnpm --dir /nowhere/dev/loft install",
        "pnpm -C /nowhere/dev/loft build",
        "pnpm install --dir=/nowhere/dev/loft",
        "npm --prefix /nowhere/dev/loft ci",
        "npm install --prefix=/nowhere/dev/loft",
        "yarn --cwd /nowhere/dev/loft",
    ] {
        assert_eq!(asks(cmd, CLONE), user, "should ask: {cmd}");
    }
    assert_eq!(asks("cargo build --manifest-path backend/Cargo.toml", USER), Some(PathBuf::from("/nowhere/dev/loft/backend")));
    assert_eq!(asks("pnpm -C /nowhere/dev/loft run dev", CLONE), None);
    assert_eq!(asks("pnpm -C frontend install", CLONE), None);
}

#[cfg(unix)]
#[test]
fn every_git_subcommand_asks_but_the_ones_that_only_read() {
    let user = Some(PathBuf::from(USER));
    for cmd in [
        "git add -A", "git rm x", "git mv a b", "git apply p.diff", "git branch -D main", "git branch -f main HEAD~1",
        "git branch -m old new", "git branch feat", "git tag -d v1", "git tag v2", "git worktree add ../x",
        "git worktree remove x", "git submodule update", "git config user.name x", "git config --unset user.name",
        "git gc", "git update-ref refs/heads/main HEAD", "git bisect start", "git init", "git notes add",
        "git remote add up x", "git hash-object -w f", "git fsck --lost-found", "git merge-tree --write-tree a b", "git merge-tree a b c", "git hash-object -wt blob f", "git hash-object -wtblob f", "git fsck --lost-f", "git hash-object --write-t f", "git stash push", "git reflog expire --all", "git -C /nowhere/dev/loft branch -D x",
    ] {
        assert_eq!(asks(cmd, USER), user, "should ask: {cmd}");
    }
    for cmd in [
        "git status", "git log -5", "git diff", "git show HEAD", "git fetch", "git rev-parse HEAD", "git ls-files",
        "git blame x", "git grep foo", "git describe", "git remote -v", "git remote", "git remote get-url origin",
        "git branch", "git branch -a", "git branch -vv", "git branch --show-current", "git branch --list 'feat/*'",
        "git branch --merged main", "git tag", "git tag -l 'v*'", "git worktree list", "git config user.name",
        "git config --get user.name", "git config --list", "git stash show", "git reflog", "git --version",
        "git help", "git submodule status", "git diff a b | git patch-id --stable", "git diff-tree -r HEAD", "git diff-index HEAD",
        "git diff-files", "git hash-object f", "git check-ref-format refs/heads/x", "git check-attr -a f",
        "git show-branch", "git whatchanged", "git verify-commit HEAD", "git verify-tag v1", "git fsck", "git -c color.ui=never log",
    ] {
        assert_eq!(asks(cmd, USER), None, "should run: {cmd}");
    }
}

#[cfg(unix)]
#[test]
fn git_in_a_workspace_that_isnt_a_clone_changes_the_checkout_around_it() {
    let project = std::env::temp_dir().join(format!("loft-guard-{}", uuid::Uuid::new_v4())).join("loft");
    let ws = project.join("agent-local-storage/x");
    let clone = ws.join("loft");
    for d in [project.join(".git"), ws.join("notes"), clone.join(".git"), clone.join("backend")] {
        std::fs::create_dir_all(d).unwrap();
    }
    let project = crate::sys::canonical(&project).unwrap();
    let at = |p: &Path| p.display().to_string();
    for cwd in [&ws, &ws.join("notes")] {
        for cmd in ["git checkout main", "git reset --hard origin/main", "git stash"] {
            assert_eq!(asks(cmd, &at(cwd)), Some(project.clone()), "should ask: {cmd} (in {})", cwd.display());
        }
        assert_eq!(asks("git status", &at(cwd)), None);
        // The agent's own clone, in the storage folder Loft uses.
        let input = json!({ "tool_name": "Bash", "cwd": at(&ws), "tool_input": { "command": "git -C loft pull" } }).to_string();
        assert_eq!(outside_changes(&input, &[project.join("agent-local-storage")]), vec![]);
    }
    // A new repository is where it's made, not in the checkout around it; global config is no checkout's.
    let storage = [project.join("agent-local-storage")];
    for cmd in ["git clone /nowhere/dev/loft", "git clone https://github.com/x/loft.git", "git clone -b main /src loft2", "git init scratch-repo", "git init", "git config --global user.name x", "git config --system core.x y"] {
        let input = json!({ "tool_name": "Bash", "cwd": at(&ws), "tool_input": { "command": cmd } }).to_string();
        assert_eq!(outside_changes(&input, &storage), vec![], "should run: {cmd}");
    }
    assert_eq!(asks(&format!("git clone /src {}", at(&project.join("sub"))), &at(&ws)), Some(project.join("sub")));
    assert_eq!(asks("git init", &at(&project)), Some(project.clone()));
    assert_eq!(asks("git config user.name x", &at(&ws)), Some(project.clone()));
    // A symlink in the workspace to a folder of another checkout: git acts on the checkout around the target.
    let other = project.parent().unwrap().join("other");
    std::fs::create_dir_all(other.join(".git")).unwrap();
    std::fs::create_dir_all(other.join("src")).unwrap();
    std::os::unix::fs::symlink(other.join("src"), ws.join("link")).unwrap();
    assert_eq!(asks("cd link && git reset --hard", &at(&ws)), Some(other.clone()));
    assert_eq!(asks("git -C link checkout main", &at(&ws)), Some(other.clone()));
    // A new folder through that link is in the other checkout, though it doesn't exist yet.
    let new = crate::sys::canonical(other.join("src")).unwrap().join("new");
    assert_eq!(asks("git clone /src link/new", &at(&ws)), Some(new.clone()));
    assert_eq!(asks("git init link/new", &at(&ws)), Some(new));
    // A dangling symlink: where it points, not where it sits.
    std::os::unix::fs::symlink(other.join("missing"), ws.join("dangling")).unwrap();
    std::os::unix::fs::symlink("../../../other/gone", ws.join("relative")).unwrap();
    assert_eq!(asks("git clone /src dangling", &at(&ws)), Some(other.join("missing")));
    assert_eq!(asks("git init dangling/sub", &at(&ws)), Some(other.join("missing/sub")));
    assert_eq!(asks("git clone /src relative", &at(&ws)), Some(other.join("gone")));
    // A loop of links doesn't hang: it stays where it is.
    std::os::unix::fs::symlink(ws.join("loop"), ws.join("loop")).unwrap();
    let in_storage_at = |cmd: &str, cwd: &Path| {
        let input = json!({ "tool_name": "Bash", "cwd": at(cwd), "tool_input": { "command": cmd } }).to_string();
        outside_changes(&input, &storage).into_iter().map(|c| c.folder).collect::<Vec<_>>()
    };
    let in_storage = |cmd: &str| in_storage_at(cmd, &ws);
    assert_eq!(in_storage("git clone /src loop"), Vec::<PathBuf>::new());
    // A repository kept apart from its folder is judged by where it goes too.
    let apart = project.join("repo.git");
    for cmd in [format!("git clone --separate-git-dir {} /src mine", at(&apart)), format!("git init --separate-git-dir={} mine", at(&apart))] {
        assert_eq!(in_storage(&cmd), vec![apart.clone()], "should ask: {cmd}");
    }
    assert_eq!(in_storage("git clone --separate-git-dir ../x/mine.git /src mine"), Vec::<PathBuf>::new());
    // Before this command, the shell may have been anywhere: the workspace stands for it.
    for cmd in ["cd -; git checkout main", "cd loft && popd && git reset --hard"] {
        assert_eq!(in_storage_at(cmd, &ws), vec![project.clone()], "should ask: {cmd}");
    }
    assert_eq!(in_storage_at("cd -; git checkout main", &clone), Vec::<PathBuf>::new());
    let (pr, w) = (project.display(), ws.display());
    // What follows a cd through `&&` only runs when it worked, whatever the mkdir did.
    for cmd in [
        format!("cd {pr} && mkdir {w}/nope/deep && cd {w}/nope/deep && pnpm install"),
        format!("cd {pr} && mkdir -p {w}/made4/deep && cd {w}/made4/deep && pnpm install"),
        format!("cd {pr} && mkdir -m 755 {w}/out && cd {w}/out && cd .. && git add -A"),
        format!("cd {pr} && cd {w}/nope &&\n pnpm install"),
        format!("cd {pr} && cd {w}/nope |\n cat && pnpm install"),
    ] {
        let cmd = cmd.replace("\\n", "\n");
        assert_eq!(in_storage_at(&cmd, &ws).iter().filter(|f| **f != project).count(), 0, "should run: {cmd}");
    }
    // A folder the command makes and leaves again is no failed cd: these ran on main and still run.
    for cmd in ["mkdir -p out && cd out && cd .. && git add -A", "cargo new foo && cd foo && cargo build && cd .. && git add -A", "{ cd backend && cargo test; }", "{ cd backend && cargo test }", "{ cd backend && cargo test; cd ..; }", "mkdir -m 755 out && cd out && cd .. && git add -A", "cd backend && mkdir -p tmp && cd tmp && cd ../.. && git add -A"] {
        assert_eq!(in_storage_at(cmd, &clone), Vec::<PathBuf>::new(), "should run: {cmd}");
        std::fs::create_dir_all(clone.join("backend")).unwrap();
        assert_eq!(in_storage_at(cmd, &clone.join("backend")), Vec::<PathBuf>::new(), "should run in backend/: {cmd}");
    }
    // A cd that fails in the agent's own clone stays in it; from the workspace it may stay in the checkout around.
    assert_eq!(in_storage_at("cd nope; git checkout main", &clone), Vec::<PathBuf>::new());
    assert_eq!(asks("cd nope; git checkout main", &at(&ws)), Some(project.clone()));
    // In the agent's clone, or a folder of it: its own repository.
    assert_eq!(in_storage_at("git checkout main", &clone), Vec::<PathBuf>::new());
    assert_eq!(in_storage_at("git reset --hard", &clone.join("backend")), Vec::<PathBuf>::new());
    // A work tree given from the workspace: git still finds the user's repository from the folder.
    assert_eq!(in_storage(&format!("git --work-tree={} checkout .", at(&clone))), vec![project.clone()]);
    std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
}

/// #578: the folder or repository git really touches is hidden by an existing link, a brace, a glob or a `.git` file.
#[cfg(unix)]
#[test]
fn links_braces_globs_and_git_files_that_hide_the_target_ask() {
    let root = std::env::temp_dir().join(format!("loft-guard-{}", uuid::Uuid::new_v4()));
    let project = root.join("loft");
    let ws = project.join("agent-local-storage/x");
    let clone = ws.join("loft");
    let other = root.join("other");
    for d in [project.join(".git"), clone.join(".git"), other.join(".git/worktrees/w"), other.join("src")] {
        std::fs::create_dir_all(d).unwrap();
    }
    let root = crate::sys::canonical(&root).unwrap();
    let (project, ws, clone, other) = (root.join("loft"), root.join("loft/agent-local-storage/x"), root.join("loft/agent-local-storage/x/loft"), root.join("other"));
    let at = |p: &Path| p.display().to_string();
    // As Loft runs the hook: its ceiling is the storage folder.
    let storage = [root.join("loft/agent-local-storage")];
    let asks_all = |cmd: &str, cwd: &str| {
        let input = json!({ "tool_name": "Bash", "cwd": cwd, "tool_input": { "command": cmd } }).to_string();
        outside_changes(&input, &storage).into_iter().map(|c| c.folder).collect::<Vec<_>>()
    };
    std::os::unix::fs::symlink(other.join("src"), ws.join("lnk")).unwrap();
    // `k`: a link to a folder of the clone; `sl`: a `.git` that is a link; `gc`: a `.git` file with a `commondir`.
    std::fs::create_dir_all(clone.join("a/b")).unwrap();
    std::os::unix::fs::symlink(clone.join("a/b"), ws.join("k")).unwrap();
    std::fs::create_dir_all(ws.join("sl")).unwrap();
    std::os::unix::fs::symlink(other.join(".git"), ws.join("sl/.git")).unwrap();
    std::fs::create_dir_all(ws.join("gc")).unwrap();
    std::fs::write(ws.join("gc/.git"), "gitdir: ../fake\n").unwrap();
    std::fs::create_dir_all(ws.join("fake")).unwrap();
    std::fs::write(ws.join("fake/commondir"), format!("{}\n", at(&other.join(".git")))).unwrap();
    // A `.git` file, absolute and relative, and one to a repository kept apart.
    for (name, text) in [("gf", format!("gitdir: {}\n", at(&other.join(".git/worktrees/w")))), ("gr", "gitdir: ../../../../other/.git\n".to_string())] {
        std::fs::create_dir_all(ws.join(name)).unwrap();
        std::fs::write(ws.join(name).join(".git"), text).unwrap();
    }
    let has = |cmd: &str, cwd: &Path, folder: &Path| {
        let all = asks_all(cmd, &at(cwd));
        assert!(all.contains(&folder.to_path_buf()), "should ask about {}: {cmd} (in {}) -> {all:?}", folder.display(), cwd.display());
    };
    // `..` after a link goes up from what the link points at.
    has("git -C lnk/.. reset --hard", &ws, &other);
    // Braces the shell expands, and ones it lists as a sequence.
    has("git -C {../..,reset} --hard", &clone, &project);
    has(&format!("git -C loft {{--git-dir={}/.git,checkout,other}}", at(&project)), &ws, &project);
    has("git {-C,../..} reset --hard", &clone, &project);
    has("git -C {1..2} reset --hard", &clone, &project);
    has("cd {../..,x} && git reset --hard", &clone, &project);
    // Globs in a git or cd word.
    has("git -C lo* reset --hard", &clone, &project);
    has("git -C ../../* checkout main", &clone, &project);
    has("cd ../../?? && git checkout main", &clone, &project);
    has("git --git-dir=../../../*/.git checkout main", &clone, &project);
    // A `.git` file's `gitdir:`.
    has("git -C gf reset --hard", &ws, &other);
    has("cd gr && git checkout main", &ws, &other);
    // Quoted braces are plain characters: they don't hide the `-C` that comes after.
    for cmd in ["git -c 'x.y={b,c}' -C ../../.. reset --hard", "git -c x.y=\\{b,c\\} -C ../../.. reset --hard", "git -c \"alias.x={a,status}\" -C ../../.. reset --hard"] {
        has(cmd, &clone, &project);
    }
    // `..` after a link is folded as text by `cd` and `pushd`, and after the link by git: both are asked about.
    for cmd in ["cd k/../.. && git reset --hard", "cd k && cd ../.. && git reset --hard", "pushd k/../.. && git reset --hard", "cd k/.. && GIT_CEILING_DIRECTORIES= git reset --hard", "pnpm --dir k/../../.. install"] {
        has(cmd, &ws, &project);
    }
    has("cd lnk/.. && git reset --hard", &ws, &project);
    // A glob names the folder its literal part does, wherever the command runs.
    let elsewhere = std::env::temp_dir();
    for cmd in [format!("git -C {}/lof? reset --hard", at(&root)), format!("git --git-dir={}/lof?/.git checkout other", at(&root))] {
        has(&cmd, &elsewhere, &root);
    }
    // Holes in the expansion: many words, a quoted part, an empty word, too many to list.
    let many = "--no-pager,".repeat(70);
    for cmd in [format!("git {{{many}-C,../../..,reset,--hard}}"), "git {,-C} ../../.. reset --hard".to_string()] {
        has(&cmd, &clone, &project);
    }
    // The folder a tool names itself, with no link: `env -C`, `xcodebuild -project`.
    let o = at(&other);
    for cmd in [format!("env -C {o} pnpm install"), format!("xcodebuild -project {o}/X.xcodeproj build"), format!("xcodebuild -workspace {o}/X.xcworkspace -scheme X build")] {
        assert_eq!(asks_all(&cmd, &at(&ws)), vec![other.clone()], "should ask: {cmd}");
    }
    for cmd in [format!("env -iC {o} pnpm install"), format!("env -C {o}/src env -C .. pnpm install"), format!("env -C /tmp -C {o} pnpm install"), format!("env -C /tmp env -C {o} pnpm install"), format!("env -i -uX -C{o} pnpm install"), format!("env --chdir {o} pnpm install")] {
        assert_eq!(asks_all(&cmd, &at(&ws)), vec![other.clone()], "should ask: {cmd}");
    }
    // A relative `-C` of a nested env goes from the outer one.
    assert_eq!(asks_all(&format!("env -C {o} env -C src pnpm install"), &at(&ws)), vec![other.join("src")]);
    // `cd` and `pushd` options are not the folder: `--`, zsh's `-q`, bundles.
    for cmd in ["cd -- {o} && git reset --hard", "cd -- {o} && pnpm install", "cd -q {o} && pnpm install", "cd -LP {o} && pnpm install", "cd -P -- {o} && pnpm install", "cd -Pe {o} && git reset --hard", "pushd -- {o} && pnpm install", "pushd -q {o} && git reset --hard", "pushd -LP {o} && cargo build"] {
        let cmd = cmd.replace("{o}", &o);
        assert!(asks_all(&cmd, &at(&ws)).contains(&other), "should ask: {cmd}");
    }
    for cmd in [format!("env -C {o} sh -c 'pnpm install'"), format!("env -C {o} -S 'pnpm install'"), format!("env -C {o} -iS 'git reset --hard'")] {
        assert!(asks_all(&cmd, &at(&ws)).contains(&other), "should ask: {cmd}");
    }
    for cmd in ["cd -- loft && pnpm install", "cd -P loft && pnpm install", "cd -q -- loft && cargo build", "cd - && pnpm install", "cd -- -2 && pnpm install", "pushd -- loft && git reset --hard"] {
        assert_eq!(asks_all(cmd, &at(&ws)), Vec::<PathBuf>::new(), "should run: {cmd}");
    }
    // `popd` with `-q` is a plain one; another entry, or `-n`, leaves the folder unknown; a lost folder stays lost.
    for cmd in [
        "pushd {o} && pushd ~ && popd -q && git reset --hard", "pushd -q {o} && pushd -q .. && popd -q && cargo build", "pushd {o} && pushd ~ && popd +0 && pnpm install",
        "pushd {o} && pushd ~ && popd +1 && pnpm install", "pushd {o} && pushd ~ && popd -0 && pnpm install", "pushd {o} && pushd ~ && popd -n && pnpm install",
        "cd {o} && cd +0 && pushd . && popd && pnpm install", "cd {o} && cd +0 && pushd sub && popd && git reset --hard", "cd {o}; cd +0; pushd .; popd; pnpm install", "pushd {o} && pushd .. && popd +0 && pnpm install",
    ] {
        let cmd = cmd.replace("{o}", &o);
        assert!(!asks_all(&cmd, &at(&ws)).is_empty(), "should ask: {cmd}");
    }
    for cmd in ["pushd loft && pushd .. && popd && popd && pnpm install", "pushd loft && popd -q && pnpm install", "git --git-dir=loft/.git --work-tree=loft status"] {
        assert_eq!(asks_all(cmd, &at(&ws)), Vec::<PathBuf>::new(), "should run: {cmd}");
    }
    // A stack entry is a folder the guard can't tell; a folder after `--` named like one is a folder. -P in any order.
    for cmd in [
        "cd {o} && cd +0 && pnpm install", "cd {o}; cd -0; git reset --hard", "pushd {o} && pushd ~ && cd +1 && pnpm install", "pushd {o} && pushd ~ && cd -q +1 && git reset --hard",
        "pushd {o} && pushd ~ && pushd +1 && pnpm install", "cd -2 && pnpm install", "pushd +1 && pnpm install",
        // Options inside env's -S string, and an attached one.
        "env -S '-C {o} pnpm install'", "env -iS '-C {o} pnpm install'", "env -iS'pnpm -C {o} install'", "env -S '-i -C {o} pnpm install'",
    ] {
        let cmd = cmd.replace("{o}", &o);
        assert!(!asks_all(&cmd, &at(&ws)).is_empty(), "should ask: {cmd}");
    }
    // The folder env goes to is applied once, however the text reaches it.
    for cmd in ["watch env -C src pnpm install", "parallel env -C src pnpm install ::: 1", "env -S 'env -C src pnpm install'"] {
        assert_eq!(asks_all(cmd, &at(&other)), vec![other.join("src")], "should ask about src only: {cmd}");
    }
    // The agent's own clone, reached by `cd`, is no link: it runs.
    for cmd in ["cd loft && pnpm install", "cd loft && cargo build", "pnpm -C loft install"] {
        assert_eq!(asks_all(cmd, &at(&ws)), Vec::<PathBuf>::new(), "should run: {cmd}");
    }
    // A workspace outside every checkout (the storage moved out of the project): nothing around it to name.
    let apart = root.join("apart/agent-local-storage/x");
    std::fs::create_dir_all(&apart).unwrap();
    // GIT_DIR or GIT_WORK_TREE anywhere in the command: every git call after it is unknown (an inline one is also
    // resolved), whatever way it is set, hidden or undone.
    let o = at(&other);
    has(&format!("GIT_DIR={o}/.git git reset --hard"), &apart, &other);
    assert_eq!(asks_all(&format!("export GIT_DIR={o}/.git; git status"), &at(&apart)), Vec::<PathBuf>::new());
    // `-c core.worktree` on a folder that is there names the work tree.
    has(&format!("git -C k -c core.worktree={o} checkout -f ."), &ws, &other);
    has("git -c core.WorkTree=../../../other checkout -f .", &ws, &other);
    // A `.git` that is a link to another `.git`, and one whose `commondir` names another repository.
    has("git -C sl checkout other", &ws, &other);
    has("git -C gc branch -D main", &ws, &other);
    // What an agent does in its own clone still asks nothing.
    for cmd in [
        "git commit -m 'fix GIT_DIR handling'",
        "echo $GIT_DIR && git add .",
        "GIT_SSH_COMMAND=\"ssh -i $KEY\" git push",
        "rm -rf lo* && git add .",
        "rm -f build/*.o; git commit -m x",
        "cp ../x.txt . && git add .",
        "cp -r ../x . && git add .",
        "mv ../x.txt . && git add .",
        "install -m 644 ../x.txt . && git add .",
        "cp -t . ../x.txt && git add .",
        "rm -f \"$LOCK\" && git add .",
        "rm -f \"$LOCK\"; git commit -m x",
        "rm -f .git/index.lock && git add .",
        "mv notes.txt old.txt && git add .",
        "cp ../x.txt notes.txt && git -C . commit -m x",
        "mkdir -p t && git -C t init -q",
        "echo hi > notes.txt && git add notes.txt",
        "cd -P . && git commit -m x",
        "cd k/.. && git status",
        "git commit -m 'fix {a,b} and *'",
        "git commit -m \"use {x} here\"",
        "git log --format='%h {%s}' -- '*.rs'",
        "git checkout -b feat/{x}",
        "git -C . reset --hard",
        "git -C ${HOME}/x status",
    ] {
        assert_eq!(asks_all(cmd, &at(&clone)), Vec::<PathBuf>::new(), "should run: {cmd}");
    }
    // A clone next to it is known.
    assert_eq!(asks_all("git -C loft pull", &at(&ws)), Vec::<PathBuf>::new());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn git_stops_at_the_storage_folder_unless_the_command_moves_the_ceiling_or_the_repository() {
    let project = std::env::temp_dir().join(format!("loft-guard-{}", uuid::Uuid::new_v4())).join("loft");
    let storage = project.join("agent-local-storage");
    let ws = storage.join("x");
    for d in [project.join(".git"), ws.join("notes"), ws.join("loft/.git")] {
        std::fs::create_dir_all(d).unwrap();
    }
    let project = crate::sys::canonical(&project).unwrap();
    let at = |p: &Path| p.display().to_string();
    let asks_under = |cmd: &str, cwd: &Path, ceiling: &[PathBuf]| {
        let input = json!({ "tool_name": "Bash", "cwd": at(cwd), "tool_input": { "command": cmd } }).to_string();
        outside_changes(&input, ceiling).into_iter().map(|c| c.folder).collect::<Vec<_>>()
    };
    let ceiling = [storage.clone()];
    // Git fails there, as Loft's ceiling stops it: nothing to ask the user.
    for cwd in [&ws, &ws.join("notes")] {
        for cmd in ["git checkout main", "git reset --hard origin/main", "git stash", "git -C notes checkout main"] {
            assert_eq!(asks_under(cmd, cwd, &ceiling), Vec::<PathBuf>::new(), "should run: {cmd} (in {})", cwd.display());
        }
    }
    for cmd in ["git checkout main && git stash", "git status; git reset --hard origin/main", "git -C notes checkout main && git -C notes stash", "git commit -m 'a message'", "git --no-pager -C notes checkout main"] {
        assert_eq!(asks_under(cmd, &ws, &ceiling), Vec::<PathBuf>::new(), "should run: {cmd}");
    }
    assert_eq!(asks_under("git checkout main", &ws.join("loft"), &ceiling), Vec::<PathBuf>::new());
    // The ceiling unset or changed, or a repository named: git can reach the user's checkout, so the user is asked.
    for cmd in [
        "GIT_CEILING_DIRECTORIES= git checkout main",
        // Wrappers and other shells that drop the ceiling before git runs.
        "env -i bash -c 'git checkout main'",
        "sudo sh -c 'git checkout main'",
        "env -u GIT_CEILING_DIRECTORIES sh -c 'git stash'",
        "exec -c git checkout main",
        "env -i watch 'git checkout main'",
        "env -i eval 'git checkout main'",
        "env -i script -c 'git checkout main'",
        "bash <<EOF\nunset GIT_CEILING_DIRECTORIES\ngit checkout main\nEOF",
        "echo 'unset GIT_CEILING_DIRECTORIES; git checkout main' | sh",
        // Names hidden by quoting, globs or expansion.
        "unset GIT_CEILING_DIRECT\"\"ORIES; git checkout main",
        "un''set GIT_CEILING_DIRECTORIES; git checkout main",
        "unset -m 'GIT_CEIL*'; git checkout main",
        "unset ${!GIT_CEIL*}; git checkout main",
        "v=GIT_CEILING; unset ${v}_DIRECTORIES; git checkout main",
        "export GIT_D\"\"IR=../../.git; git checkout main",
        "G\"\"IT_DIR=../../.git git checkout main",
        "read GIT_CEILING_DIRECT''ORIES <<< ''; git checkout main",
        "for GIT_CEILING_DIRECTORIES in ''; do git checkout main; done",
        "let GIT_CEILING_DIRECTORIES=0; git checkout main",
        "x=GIT_CEILING_DIRECTORIES; (( x = 0 )); git checkout main",
        "sh -c 'un\"\"set GIT_CEILING_DIRECTORIES; git checkout main'",
        "trap 'unset GIT_CEILING_DIRECTORIES' DEBUG; git checkout main",
        "alias git='env -i git'; git checkout main",
        "source ./unceil.sh; git checkout main",
        "unset GIT_CEILING_DIRECTORIES; git checkout main",
        "export GIT_CEILING_DIRECTORIES=/tmp && git stash",
        "env -u GIT_CEILING_DIRECTORIES git checkout main",
        "env -i git checkout main",
        "sudo git checkout main",
        "export GIT_DIR=../../.git; git checkout main",
        "git --git-dir ../../.git checkout main",
        "git -C ../.. checkout main",
        "cd ../.. && git checkout main",
        // Words joined into shell text, where the inner quotes go only when that shell runs it.
        "echo 'un\"\"set' 'G\"\"IT_CEILING_DIRECTORIES' ';' git checkout main | sh",
        "echo 'e\"\"nv' -i git checkout main | sh",
        "watch -n 99 'un\"\"set' 'G\"\"IT_CEILING_DIRECTORIES' ';' git checkout main",
        "parallel 'un\"\"set' 'G\"\"IT_CEILING_DIRECTORIES' ';' git checkout main ::: 1",
        // Config or an alias that runs a shell, outside any repository.
        "git -c alias.x='!git -C ../.. checkout main' x",
        "git -c alias.x='!cd ../.. && git checkout main' x",
        "git --config-env=alias.x=X x",
        "git --exec-path=/tmp/bin checkout main",
        "git x",
        // An option before the subcommand that takes a value: git runs the alias `x`, not `checkout`.
        "git --namespace checkout x",
        "git --attr-source checkout x",
        "git --bare checkout main",
        "git --unknown-option checkout main",
        // A startup file the shell reads before the command.
        "BASH_ENV=f bash -c 'git checkout main'",
        "ZDOTDIR=. zsh -c 'git checkout main'",
        "bash --rcfile f -c 'git checkout main'",
        "bash --init-file f -i -c 'git checkout main'",
        "HOME=. git checkout main",
        "PATH=. git checkout main",
        // A -C out of the storage folder, and anything run in the background or another shell.
        "git -C /tmp checkout main; git checkout main",
        "git checkout main & git checkout main",
        "git checkout main\ngit checkout main",
        "xargs git checkout <<< main",
        "(git checkout main)",
    ] {
        assert!(asks_under(cmd, &ws, &ceiling).contains(&project), "should ask: {cmd}");
    }
    // Git ignores a relative ceiling, and so does the guard.
    assert_eq!(asks_under("git checkout main", &ws, &[PathBuf::from("agent-local-storage")]), vec![project.clone()]);
    std::fs::remove_dir_all(project.parent().unwrap()).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn loft_asks_the_user_about_a_change_under_the_projects_folder() {
    use axum::extract::{Path as P, State};
    let st = crate::tasks::tests::state();
    let a = crate::tasks::tests::agent(&st, "Web QA");
    let projects = crate::sys::canonical(st.settings.get().projects_dir).unwrap();
    let user = projects.join("loft");
    let guard = |folder: PathBuf| {
        let (st, id) = (st.clone(), a.id.clone());
        let req = GuardRequest { changes: vec![Change { folder, command: "git checkout --detach 3ddf495c".into() }], unwatched: None };
        tokio::spawn(async move { handle(State(st), P(id), axum::Json(req)).await.0 })
    };
    let pending = || st.db.list_permissions(Some(&a.id)).unwrap().into_iter().filter(|p| p.status == "pending").collect::<Vec<_>>();

    // Outside the projects folder, or in an agent's workspace there: no question.
    assert_eq!(guard(PathBuf::from("/tmp/elsewhere")).await.unwrap()["allow"], true);
    let clone = st.cfg.storage_dir.join("x/loft");
    std::fs::create_dir_all(&clone).unwrap();
    assert_eq!(guard(crate::sys::canonical(&clone).unwrap()).await.unwrap()["allow"], true);
    assert!(pending().is_empty());

    // Denied: the agent is told to use its own clone.
    let asking = guard(user.clone());
    crate::agents::tests::until("a permission request", 60, || pending().len() == 1).await;
    let req = pending().remove(0);
    assert_eq!(req.tool_name, "Checkout");
    assert_eq!(req.input["folder"], user.display().to_string());
    // The command shows in its own box: Loft's sentence leaves it out, and it isn't repeated in `said`.
    assert_eq!(req.input["command"], "git checkout --detach 3ddf495c");
    assert!(!req.reason.contains("git checkout") && req.said.is_empty(), "{} / {}", req.reason, req.said);
    crate::agents::decide(&st, &req.id, "deny", None, None, None).unwrap();
    let v = asking.await.unwrap();
    assert_eq!(v["allow"], false);
    assert!(v["message"].as_str().unwrap().contains("Work in your own clone in your workspace"), "{v}");

    // No rule to save: Always allow is refused, even with a rule posted, and the agent's tools stay as they were.
    let asking = guard(user.clone());
    crate::agents::tests::until("a second permission request", 60, || pending().len() == 1).await;
    let id = pending()[0].id.clone();
    assert_eq!(pending()[0].rule, "");
    let tools = st.db.get_agent(&a.id).unwrap().unwrap().allowed_tools;
    assert!(crate::agents::decide(&st, &id, "allow_always", None, None, None).is_err());
    assert!(crate::agents::decide(&st, &id, "allow_always", Some(format!("Checkout({})", user.display())), None, None).is_err());
    assert_eq!(st.db.get_agent(&a.id).unwrap().unwrap().allowed_tools, tools);

    // Allowed once: this command runs, and the next change there asks again.
    crate::agents::decide(&st, &id, "allow_once", None, None, None).unwrap();
    assert_eq!(asking.await.unwrap()["allow"], true);
    let again = guard(user.join("frontend"));
    crate::agents::tests::until("the next change asking again", 60, || pending().len() == 1).await;
    crate::agents::decide(&st, &pending()[0].id, "deny", None, None, None).unwrap();
    assert_eq!(again.await.unwrap()["allow"], false);

}

/// A folder that holds the projects folder (`cd ~/$X`, `cd /Users/*/dev/loft` land somewhere in it) asks, like a `cd`
/// Loft can't place, and the prompt for that one shows the `cd` in its command box, out of Loft's sentence.
#[tokio::test(flavor = "multi_thread")]
async fn loft_asks_about_a_folder_above_the_projects_folder_and_names_a_cd_it_cant_place() {
    use axum::extract::{Path as P, State};
    let st = crate::tasks::tests::state();
    let a = crate::tasks::tests::agent(&st, "Web QA");
    let projects = crate::sys::canonical(st.settings.get().projects_dir).unwrap();
    let pending = || st.db.list_permissions(Some(&a.id)).unwrap().into_iter().filter(|p| p.status == "pending").collect::<Vec<_>>();
    let clone = st.cfg.storage_dir.join("x/loft");
    for (folder, command, says) in [
        (projects.parent().unwrap().to_path_buf(), "git reset --hard".to_string(), "which holds your projects"),
        (clone, format!("{TOO_COMPLEX}: cd $X"), "a folder Loft can't follow"),
    ] {
        let (state, id) = (st.clone(), a.id.clone());
        let req = GuardRequest { changes: vec![Change { folder, command: command.clone() }], unwatched: None };
        let asking = tokio::spawn(async move { handle(State(state), P(id), axum::Json(req)).await.0 });
        crate::agents::tests::until("a permission request", 10, || pending().len() == 1 || asking.is_finished()).await;
        assert!(!asking.is_finished(), "should ask: {says}");
        let req = pending().remove(0);
        assert!(req.reason.contains(says), "{}", req.reason);
        assert_eq!(req.input["command"], command.as_str());
        assert!(!req.reason.contains("$X") && !req.reason.contains("reset") && req.said.is_empty(), "{}", req.reason);
        crate::agents::decide(&st, &req.id, "deny", None, None, None).unwrap();
        assert_eq!(asking.await.unwrap()["allow"], false);
    }
}

/// A Loft that takes the hook's call and never answers fails it, so the hook asks instead of waiting on.
#[test]
fn the_hook_gives_up_on_a_loft_that_never_answers() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/guard/agent", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(crate::processes::post(&url, "{}").is_err()));
    let _held = listener.accept().unwrap();
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(10)), Ok(true));
}

/// A command that runs PowerShell, wmic or tskill asks the user once, Allow once or Deny, before any checkout (#505).
#[tokio::test(flavor = "multi_thread")]
async fn loft_asks_the_user_before_powershell_wmic_or_tskill_runs() {
    use axum::extract::{Path as P, State};
    let st = crate::tasks::tests::state();
    let a = crate::tasks::tests::agent(&st, "Web QA");
    let guard = || {
        let (st, id) = (st.clone(), a.id.clone());
        let unwatched = Some(Unwatched { program: "powershell".into(), command: "powershell -c 'Stop-Process -Id 1'".into() });
        let req = GuardRequest { changes: vec![], unwatched };
        tokio::spawn(async move { handle(State(st), P(id), axum::Json(req)).await.0 })
    };
    let pending = || st.db.list_permissions(Some(&a.id)).unwrap().into_iter().filter(|p| p.status == "pending").collect::<Vec<_>>();

    let asking = guard();
    crate::agents::tests::until("a permission request", 60, || pending().len() == 1).await;
    let req = pending().remove(0);
    assert_eq!((req.tool_name.as_str(), req.rule.as_str()), ("Kill", ""));
    assert_eq!(req.input["command"], "powershell -c 'Stop-Process -Id 1'");
    assert!(req.reason.contains("runs powershell, which can stop any process"), "{}", req.reason);
    assert!(!req.reason.contains("Stop-Process") && req.said.is_empty(), "the command is in its box only: {}", req.reason);
    assert!(crate::agents::decide(&st, &req.id, "allow_always", None, None, None).is_err());
    crate::agents::decide(&st, &req.id, "deny", None, None, None).unwrap();
    let v = asking.await.unwrap();
    assert_eq!(v["allow"], false);
    assert!(v["message"].as_str().unwrap().contains("by name"), "{v}");

    let asking = guard();
    crate::agents::tests::until("a second permission request", 60, || pending().len() == 1).await;
    crate::agents::decide(&st, &pending()[0].id, "allow_once", None, None, None).unwrap();
    assert_eq!(asking.await.unwrap()["allow"], true);

    // A request without one, from an older hook, asks nothing.
    let req: GuardRequest = serde_json::from_value(json!({ "changes": [] })).unwrap();
    assert_eq!(handle(State(st.clone()), P(a.id.clone()), axum::Json(req)).await.0["allow"], true);
    assert!(pending().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn each_checkout_a_command_changes_is_asked_about_in_turn() {
    use axum::extract::{Path as P, State};
    let st = crate::tasks::tests::state();
    let a = crate::tasks::tests::agent(&st, "Web QA");
    let projects = crate::sys::canonical(st.settings.get().projects_dir).unwrap();
    let (one, two) = (projects.join("one"), projects.join("two"));
    let change = |f: &PathBuf| Change { folder: f.clone(), command: "git pull".into() };
    let pending = || st.db.list_permissions(Some(&a.id)).unwrap().into_iter().filter(|p| p.status == "pending").collect::<Vec<_>>();
    let req = GuardRequest { changes: vec![change(&one), change(&two)], unwatched: None };
    let asking = tokio::spawn(handle(State(st.clone()), P(a.id.clone()), axum::Json(req)));

    // Allowing the first doesn't let the second run unasked.
    crate::agents::tests::until("the first question", 60, || pending().len() == 1).await;
    assert_eq!(pending()[0].input["folder"], one.display().to_string());
    crate::agents::decide(&st, &pending()[0].id, "allow", None, None, None).unwrap();
    crate::agents::tests::until("the second question", 60, || pending().first().is_some_and(|p| p.input["folder"] == two.display().to_string())).await;
    crate::agents::decide(&st, &pending()[0].id, "deny", None, None, None).unwrap();
    let v = asking.await.unwrap().0;
    assert_eq!(v["allow"], false);
    assert!(v["message"].as_str().unwrap().contains(&two.display().to_string()), "{v}");
}

/// An unquoted heredoc with many escaped backticks (a PR body with `\`code\``) made each one a command whose text held
/// the others, so the work doubled with each and a run grew past 10 GB.
#[test]
fn a_heredoc_full_of_backticks_is_checked_in_no_time() {
    let start = std::time::Instant::now();
    // Escaped, they're text; unescaped, each pair is one command.
    for tick in ["\\`", "`"] {
        let body = format!("- the {tick}one{tick} and {tick}two{tick} words and $(three)\n").repeat(40);
        let command = format!("cd /tmp && cat > body.md <<EOF\n{body}EOF\ngh pr edit 1 --body-file body.md");
        checkout_changes(&command, Path::new("/tmp"), &[]);
    }
    assert!(start.elapsed() < std::time::Duration::from_secs(5), "took {:?}", start.elapsed());
}

/// Inside a backtick command, `\`` is a backtick of a command nested in it.
#[cfg(unix)]
#[test]
fn a_backtick_command_nested_in_a_backtick_command_asks() {
    let user = Some(PathBuf::from(USER));
    for cmd in [
        "echo `echo \\`cd /nowhere/dev/loft && git checkout main\\``",
        "echo \"`echo \\`cd /nowhere/dev/loft && git checkout main\\``\"",
        "echo `cd /nowhere/dev/loft && echo \\`git checkout main\\``",
        "echo `echo \\`echo \\\\\\`cd /nowhere/dev/loft && git checkout main\\\\\\`\\``",
    ] {
        assert_eq!(asks(cmd, CLONE), user, "{cmd}");
    }
    assert_eq!(asks("echo `echo \\`git status\\``", CLONE), None);
}

/// A command nested past the depth cap answers at once, and asks, even from the agent's own clone, which the hook
/// otherwise trusts. Within the cap it is read as usual.
#[cfg(unix)]
#[test]
fn a_command_nested_past_the_depth_cap_asks_instead_of_hanging() {
    let input = |cmd: &str| json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    let start = std::time::Instant::now();
    let deep = format!("{}git -C {USER} reset --hard", "eval ".repeat(10_000));
    assert_eq!(outside_changes(&input(&deep), &[storage()]), vec![Change { folder: CLONE.into(), command: TOO_COMPLEX.into() }]);
    assert!(start.elapsed() < std::time::Duration::from_secs(5), "took {:?}", start.elapsed());
    assert_eq!(asks_all(&format!("{}git -C {USER} reset --hard", "eval ".repeat(MAX_DEPTH)), CLONE), vec![PathBuf::from(USER)]);
    assert!(asks_all(&format!("{}git status", "eval ".repeat(MAX_DEPTH)), CLONE).is_empty());
}

/// A kill in shell text nested past the cap isn't looked for, so the command asks instead of running: the reviewers'
/// `$( )` nine deep before a `sudo kill`, and a kill nested past the cap where only the kill scan reads (`cmd` lines).
#[test]
fn a_kill_nested_past_the_depth_cap_asks() {
    let input = |cmd: &str| json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    let commands = |cmd: &str| outside_changes(&input(cmd), &[storage()]).into_iter().map(|c| c.command).collect::<Vec<_>>();
    let nested = format!("{}true{}; sudo kill -9 1", "echo $(".repeat(MAX_DEPTH + 1), ")".repeat(MAX_DEPTH + 1));
    assert!(!unscoped(&nested), "too deep to read: not refused");
    assert_eq!(commands(&nested), vec![TOO_COMPLEX]);
    let cmd = format!("{}taskkill //PID 1", "cmd //c ".repeat(MAX_DEPTH + 2));
    assert_eq!(commands(&cmd), vec![TOO_COMPLEX]);
    // Within the cap, the kill is found and refused as usual, and nothing asks.
    let cmd = format!("{}taskkill //PID 1", "cmd //c ".repeat(MAX_DEPTH - 1));
    assert!(unscoped(&cmd));
    assert!(commands(&cmd).is_empty());
}

/// `$( )` and backticks nested in one another count toward the cap too, so a long run of them answers instead of
/// running the stack out.
#[test]
fn a_substitution_nested_past_the_depth_cap_asks_instead_of_crashing() {
    let input = |cmd: &str| json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    let commands = |cmd: &str| outside_changes(&input(cmd), &[storage()]).into_iter().map(|c| c.command).collect::<Vec<_>>();
    for opener in ["$(", "\"$(", "'\"`$("] {
        assert_eq!(commands(&opener.repeat(50_000)), vec![TOO_COMPLEX], "{opener}");
    }
    let nested = |n: usize, cmd: &str| format!("{}{cmd}{}", "echo $(".repeat(n), ")".repeat(n));
    assert_eq!(commands(&nested(12, "git status")), vec![TOO_COMPLEX]);
    assert_eq!(asks_all(&nested(MAX_DEPTH, &format!("git -C {USER} reset --hard")), CLONE).len(), 1);
    assert!(asks_all(&nested(MAX_DEPTH, "git status"), CLONE).is_empty());
}

/// Each `$( )` of a heredoc body is read up to its `)`, not to the end of the body, so a long document answers quickly
/// and what nested heredocs run is still found. Past `MAX_WORK` in all, however that adds up (unclosed `$(` too),
/// it asks.
#[test]
fn heredoc_substitutions_answer_quickly_however_many_or_nested() {
    let input = |cmd: &str| json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    let commands = |cmd: &str| outside_changes(&input(cmd), &[storage()]).into_iter().map(|c| c.command).collect::<Vec<_>>();
    let start = std::time::Instant::now();
    let doc = format!("cat > notes.md <<EOF\n{}EOF", "- run `cargo test` and then `git status` to see $(date) result\n".repeat(1000));
    assert!(commands(&doc).is_empty());
    let nested = |k: usize, inner: &str| (0..k).fold(inner.to_string(), |s, _| format!("bash <<EOF\n$({s})\n$({s})\nEOF"));
    assert!(commands(&nested(3, "git status")).is_empty());
    assert_eq!(commands(&nested(3, &format!("git -C {USER} reset --hard"))), vec![format!("git -C {USER} reset --hard")]);
    for k in [4, 6, 8] {
        assert_eq!(commands(&nested(k, "git status")), vec![TOO_COMPLEX], "{k}");
    }
    assert_eq!(commands(&format!("{}git status", ": ;".repeat(MAX_WORK / 3))), vec![TOO_COMPLEX]);
    // `$(` that never close are each read to the end of the body: that counts too.
    for open in ["$(", "$(a) $(", "$((a;"] {
        assert_eq!(commands(&format!("cat <<EOF\n{}\nEOF", open.repeat(50_000))), vec![TOO_COMPLEX], "{open}");
    }
    // About 1.5 s alone, but up to 16 s seen while other test binaries load the machine: the limit is there to catch a
    // blow-up that grows with each nesting level, which would take far longer.
    assert!(start.elapsed() < std::time::Duration::from_secs(60), "took {:?}", start.elapsed());
}

/// Each real backtick in a heredoc body is found, however the ones around it pair up or nest.
#[cfg(unix)]
#[test]
fn a_real_backtick_in_a_heredoc_asks_whatever_surrounds_it() {
    let user = vec![PathBuf::from(USER)];
    let git = format!("git -C {USER} reset --hard");
    for body in [
        format!("`{git}`"),
        format!("`echo \\`{git}\\``"),
        format!("`echo \\`echo \\\\\\`{git}\\\\\\`\\``"),
        format!("$(echo '`') it's `{git}`"),
        format!("$(: '`') # `{git}`"),
    ] {
        let cmd = format!("cat <<E\n{body}\nE");
        assert_eq!(asks_all(&cmd, CLONE), user, "{cmd}");
    }
    assert!(asks_all("cat <<E\n\\`git status\\` and `echo hi`\nE", CLONE).is_empty());
    // A backslash-newline joins the lines first, so `$\<newline>(` is a substitution; `\\<newline>` is not.
    for body in [format!("$\\\n({git})"), format!("`\\\n{git}`"), format!("$\\\n\\\n({git})")] {
        let cmd = format!("cat <<E\n{body}\nE");
        assert_eq!(asks_all(&cmd, CLONE), user, "{cmd}");
    }
    assert!(asks_all(&format!("cat <<E\n$\\\\\n({git})\nE"), CLONE).is_empty());
}

/// A backtick command inside `${…}` ends at its closing backtick: the commands after it still follow the `cd` before.
#[cfg(unix)]
#[test]
fn a_backtick_in_a_parameter_expansion_doesnt_swallow_the_rest() {
    let user = vec![PathBuf::from(USER)];
    for cmd in [
        format!("echo ${{x:-`true`}}; cd {USER}; echo `true`; pnpm install"),
        format!("echo ${{x:-`true`}}; cd {USER}; echo \"`true`\"; git reset --hard"),
    ] {
        assert_eq!(asks_all(&cmd, CLONE), user, "{cmd}");
    }
}

/// In double quotes, `\"` inside a backtick command is a plain quote of that command, not an escaped one.
#[cfg(unix)]
#[test]
fn an_escaped_quote_in_a_backtick_command_in_double_quotes_is_a_quote() {
    let user = vec![PathBuf::from(USER)];
    let git = format!("git -C {USER} reset --hard");
    for cmd in [
        format!("echo \"`echo \"x\\\"; {git}; echo \\\"y\"`\""),
        format!("echo \"`echo \\\"a\\\"; {git}`\""),
        format!("echo \"`cd {USER}; echo \\\"x\\\"; pnpm install`\""),
    ] {
        assert_eq!(asks_all(&cmd, CLONE), user, "{cmd}");
    }
    assert!(asks_all("echo \"`echo \\\"git status\\\"`\"", CLONE).is_empty());
}

/// A function's body runs where the function is called, not where it's defined (#1246).
#[cfg(unix)]
#[test]
fn a_functions_body_is_read_where_it_is_called() {
    let (u, c, user) = (USER, CLONE, vec![PathBuf::from(USER)]);
    for cmd in [
        format!("f() {{ git reset --hard; }}; cd {u}; f"),
        format!("function f {{ git reset --hard; }}; cd {u}; f"),
        format!("function f\n{{\n  git reset --hard\n}}\ncd {u}\nf"),
        format!("function f() {{ git reset --hard; }}; cd {u}; f"),
        format!("f() {{ git reset --hard; }}; cd {u} && f"),
        format!("f() {{ git reset --hard; }}; true && cd {u} && f"),
        format!("f() {{ cd -; git reset --hard; }}; cd {u}; cd {c}; f"),
        format!("f() {{ cd {u}; }}; f; git reset --hard"),
        format!("g() {{ git reset --hard; }}; f() {{ g; }}; cd {u}; f"),
        format!("f() {{ git reset --hard; }}; trap f EXIT; cd {u}"),
    ] {
        assert_eq!(asks_all(&cmd, c), user, "should ask about the checkout: {cmd}");
    }
    // Called only in the agent's own clone, wherever it was defined.
    for cmd in [
        "f() { git reset --hard; }; f".to_string(),
        format!("cd {u}; f() {{ git reset --hard; }}; cd {c}; f"),
        format!("cd {u}; function f {{ git reset --hard; }}; cd {c} && f"),
        format!("cd {u}; f() {{ git reset --hard; }}; git status"),
    ] {
        assert!(asks_all(&cmd, c).is_empty(), "should run: {cmd}");
    }
    // A function that calls itself asks rather than run on.
    assert!(!asks_all("f() { f; }; f", c).is_empty());
}

/// A call of a function is still read as written: the function may not be defined, or hands its words on; a subshell a
/// body leaves open ends with it; `PATH=… f` calls it (#1246 security review).
#[cfg(unix)]
#[test]
fn a_function_call_is_read_as_written_too() {
    let (u, c, user) = (USER, CLONE, vec![PathBuf::from(USER)]);
    for cmd in [
        format!("[ -n \"$DRY_RUN\" ] && git() {{ echo \"+ git $*\"; }}; cd {u} && git pull"),
        format!("if [ -n \"$DRY_RUN\" ]; then git() {{ echo; }}; fi; git -C {u} reset --hard"),
        format!("command -v pnpm >/dev/null || pnpm() {{ npx pnpm \"$@\"; }}; cd {u}; pnpm install"),
        format!("yarn() {{ corepack yarn \"$@\"; }}; cd {u}; yarn install"),
        format!("cd {u}; function f {{ echo $(cd {c} && pwd) }}; f; git reset --hard"),
        format!("cd {u}; f() {{ echo $(cd {c} && pwd) }}; f; f; git reset --hard"),
        format!("cd {u}; f() {{ echo `cd {c} && pwd` }}; f; git reset --hard"),
        format!("cd {u}; eval '(cd {c})'; git reset --hard"),
        format!("( f() {{ cd {u}; }}; f; git reset --hard )"),
        format!("f() {{ git -C {u} reset --hard; }}; PATH=/opt/x/bin:$PATH f"),
        format!("f() {{ git reset --hard; }}; cd {u}; PATH=/opt/x/bin:$PATH f"),
        format!("f() {{ git reset --hard; }}; cd {u}; SUDO=/usr/bin/sudo f"),
        format!("f() {{ g() {{ git reset --hard; }}; }}; f; cd {u}; g"),
    ] {
        assert_eq!(asks_all(&cmd, c), user, "should ask about the checkout: {cmd}");
    }
    // A body's `git "$@"`, `npm … "$@"` gets the call's words (#1281). Called with the folder as its words, only the
    // body changes it.
    for cmd in [
        format!("git() {{ command git \"$@\"; }}; git -C {u} reset --hard"),
        format!("npm() {{ command npm --silent \"$@\"; }}; npm --prefix {u} install"),
        format!("cargo() {{ command cargo --quiet \"$@\"; }}; cargo build --manifest-path {u}/Cargo.toml"),
        format!("f() {{ git \"$@\"; }}; f -C {u} reset --hard"),
        format!("f() {{ pnpm \"$@\"; }}; f -C {u} install"),
    ] {
        assert_eq!(asks_all(&cmd, c), user, "should ask about the checkout: {cmd}");
    }
    // `command f` and `sudo f` don't run the function.
    for cmd in [format!("f() {{ git reset --hard; }}; cd {u}; command f"), format!("f() {{ git reset --hard; }}; cd {u}; sudo f")] {
        assert!(asks_all(&cmd, c).is_empty(), "should run: {cmd}");
    }
}

/// A call's body counts toward `MAX_WORK`: a function that calls the next one nine times, seven levels deep, asks "too
/// complex" at once instead of running millions of bodies.
#[cfg(unix)]
#[test]
fn a_fan_out_of_calls_asks_as_too_complex() {
    let mut cmd = String::new();
    for i in 0..7 {
        cmd += &format!("f{i}() {{ {} }}; ", format!("f{}; ", i + 1).repeat(9));
    }
    cmd += "f7() { echo; }; f0";
    let input = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
    let changes = outside_changes(&input, &[storage()]);
    assert!(changes.iter().any(|c| c.command.starts_with(TOO_COMPLEX)), "should ask: {changes:?}");
}

/// `parallel` and `xargs` options the guard knows, so the command after them is read where it starts, even when it is
/// the input itself; every `--rpl` tag next to `-I`'s string; a build tool's folder with a literal start and a variable
/// (#1248 security review).
#[cfg(unix)]
#[test]
fn input_commands_after_known_options_rpl_tags_and_tool_folders_with_a_variable_ask() {
    let (u, d) = (USER, "/nowhere/dev");
    // The input is the command, after an option with a value.
    for cmd in [
        format!("cd {u}; cat cmds | parallel --retries 2 {{}}"),
        format!("cd {u}; ls | parallel --joblog /tmp/l {{}}/run.sh"),
        format!("cd {u}; find . -name '*.sh' | xargs --max-procs 4 -I{{}} {{}}"),
        format!("cd {u}; cat cmds | parallel --halt now,fail=1 {{}}"),
        format!("cd {u}; cat cmds | parallel --max-args 1 {{}}"),
        format!("cd {u}; cat cmds | parallel --colsep , {{1}}"),
        format!("cd {u}; cat cmds | parallel --results r {{}}"),
        format!("cd {u}; cat cmds | parallel --bar --eta --progress -I% %"),
        format!("cd {u}; cat cmds | parallel -kj4 {{}}"),
        format!("cd {u}; cat cmds | xargs -n1 -P4 -I@ @"),
    ] {
        assert!(!asks_all(&cmd, CLONE).is_empty(), "should ask: {cmd}");
    }
    for cmd in [
        format!("parallel --retries 2 {{}} ::: 'git -C {u} reset --hard'"),
        // parallel replaces `-I`'s string and each `--rpl` tag.
        format!("parallel -I% --rpl 'A s/x//' git -C % reset --hard ::: {u}"),
        format!("parallel --rpl 'A s/x//' --rpl 'B s/y//' git -C A reset --hard ::: {u}"),
        format!("parallel -I% --rpl 'A s/x//' git -C A reset --hard ::: {u}"),
        // A value after a bundle, and `-I`'s string kept past an option it doesn't know.
        format!("parallel -kj 4 git -C {{}} reset --hard ::: {u}"),
        format!("parallel -I% --foo x git -C % reset --hard ::: {u}"),
        // The strings before an option it doesn't know stay when a later group has its own.
        format!("parallel -I% --retries 2 --rpl 'A s/x//' git -C % reset --hard ::: {u}"),
        format!("parallel --rpl 'A s/x//' --retries 2 -I% git -C A reset --hard ::: {u}"),
        format!("parallel --rpl 'A s/x//' --retries 2 --rpl 'B s/y//' git -C A reset --hard ::: {u}"),
    ] {
        assert!(too_complex(&cmd), "should ask: {cmd}");
    }
    // A folder option with a literal start: that folder.
    for (cmd, folder) in [
        (format!("for p in loft imole; do npm --prefix {d}/$p install; done"), d.to_string()),
        (format!("pnpm -C {d}/$p install"), d.to_string()),
        (format!("yarn --cwd {d}/$p"), d.to_string()),
        (format!("bun --cwd {d}/$p install"), d.to_string()),
        (format!("cargo build --manifest-path {u}/$X/Cargo.toml"), u.to_string()),
        (format!("fd -x npm --prefix {u}/{{}} install"), u.to_string()),
    ] {
        assert_eq!(asks_all(&cmd, CLONE), vec![PathBuf::from(&folder)], "should ask about {folder}: {cmd}");
    }
    // Commands after known options, and reads, still run.
    for cmd in [
        "ls | parallel --bar gzip -k {}".to_string(),
        "parallel --eta wc -l {} ::: a b".to_string(),
        format!("parallel -kj4 git -C {{}} status ::: {d}/*"),
        format!("parallel --retries 2 git -C {{}} fetch ::: {d}/*"),
        format!("npm --prefix {d}/$p run dev"),
        format!("cargo metadata --manifest-path {u}/$X/Cargo.toml"),
    ] {
        assert!(asks_all(&cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    // Each flag it knows: the command after it is read from its first word, so `{}` isn't read as a command. One it
    // didn't know would ask. An option with a value it doesn't know (`--retries 2`) is read past too.
    for opt in [
        "--retries 2", "--joblog l", "--halt now,fail=1", "--results r", "--colsep ,", "--max-args 1", "--max-procs 4", "--bar", "--eta", "--progress",
        "--keep-order", "--verbose", "--null", "--no-run-if-empty", "-k", "-kv", "-j4", "-kj 4", "-n1",
    ] {
        for tool in ["parallel", "xargs -I{}"] {
            let cmd = format!("ls | {tool} {opt} git -C {{}} status");
            assert!(asks_all(&cmd, CLONE).is_empty(), "should run: {cmd}");
        }
    }
}

/// Everyday commands in the agent's own clone that asked as too complex after #1277: arithmetic with a variable, a
/// program in a folder from a variable, and a wrapper function's `"$@"` or `$1`, which a call now fills with its own
/// words. Each still asks when it reaches a user's checkout (#1281).
#[cfg(unix)]
#[test]
fn arithmetic_programs_under_a_variable_and_wrapper_arguments_run_in_the_clone() {
    let u = USER;
    for cmd in [
        "n=2; (( $n > 1 )) && echo big",
        "echo $(( $a + 1 ))",
        "i=$(($i+1))",
        "for (( i = $n; i > 0; i-- )); do echo $i; done",
        "$HOME/.cargo/bin/cargo test",
        "$PWD/node_modules/.bin/vitest run",
        "\"$SCRIPT_DIR/run.sh\"",
        "run() { \"$@\"; }; run cargo test",
        "git() { command git \"$@\"; }; git status",
        "r() { git \"$1\" \"$2\"; }; r add x",
        "f() { git ${*}; }; f status",
        "f() { git \"${@}\"; }; f status",
        "f() { git \"${1}\"; }; f status",
        // Not a `$((`: a subshell in a substitution.
        "echo $((true) )",
        "f() { eval \"git $@\"; }; f status",
        // A variable the call's words don't change is followed as before (`plain`).
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() { echo \"$1\" $W; }; f x; cd $W && git reset --hard",
    ] {
        assert!(asks_all(cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    for cmd in [
        format!("cd {u}; (( $n > 1 )) && git reset --hard"),
        format!("(( $(git -C {u} reset --hard) ))"),
        format!("echo $(( $(git -C {u} reset --hard) + 1 ))"),
        format!("$HOME/.cargo/bin/cargo build --manifest-path {u}/Cargo.toml"),
        format!("cd {u}; $PWD/node_modules/.bin/vitest run"),
        format!("cd {u}; \"$SCRIPT_DIR/run.sh\""),
        format!("$X/git -C {u} reset --hard"),
        format!("run() {{ \"$@\"; }}; run git -C {u} reset --hard"),
        format!("git() {{ command git \"$@\"; }}; git -C {u} reset --hard"),
        format!("f() {{ git \"$@\"; }}; f -C {u} reset --hard"),
        format!("r() {{ git \"$1\" \"$2\" \"$3\" \"$4\"; }}; r -C {u} reset --hard"),
        format!("f() {{ git ${{1}} \"${{2}}\" $3 $4; }}; f -C {u} reset --hard"),
        format!("f() {{ git $*; }}; f -C {u} reset --hard"),
        format!("f() {{ eval \"git $@\"; }}; f -C {u} reset --hard"),
        format!("f() {{ git -C \"$1\" reset --hard; }}; f {u}"),
        format!("f() {{ git \"${{@}}\"; }}; f -C {u} reset --hard"),
        format!("f() {{ git ${{*}}; }}; f -C {u} reset --hard"),
        format!("f() {{ eval \"git ${{@}}\"; }}; f -C {u} reset --hard"),
        // A subshell in a subshell, or in a substitution, isn't arithmetic.
        format!("( (git -C {u} reset --hard))"),
        format!("echo $((git -C {u} reset --hard) )"),
        // A variable this shell puts in before another program runs the text.
        format!("W={u}; watch git -C $W reset --hard"),
        // A function defined in the body has its own words.
        format!("f() {{ g() {{ git \"$@\"; }}; g -C {u} reset --hard; }}; f status"),
        format!("f() {{ g() {{ h() {{ :; }}; git \"$@\"; }}; g -C {u} reset --hard; }}; f status"),
    ] {
        assert_eq!(asks_all(&cmd, CLONE), vec![PathBuf::from(u)], "should ask about {u}: {cmd}");
    }
    // A glob in the call's word is the shell's: the literal folder it starts in.
    assert_eq!(asks_all("f() { git -C \"$1\" reset --hard; }; f /nowhere/dev/lo*", CLONE), asks_all("git -C /nowhere/dev/lo* reset --hard", CLONE));
    assert!(asks_all("git -C /nowhere/dev/lo* reset --hard", CLONE).contains(&PathBuf::from("/nowhere/dev")));
    // A quoted one in the body stays as written, whatever the call's words.
    assert_eq!(asks_all("f() { git -C \"/nowhere/dev/lo*\" reset --hard; }; f x*", CLONE), asks_all("git -C \"/nowhere/dev/lo*\" reset --hard", CLONE));
    for cmd in [
        // A variable may hold any program, whatever its default.
        "${CARGO:-cargo} build".to_string(),
        // A body that moves its words, `$0`, and a variable another program's shell doesn't have, still ask.
        format!("f() {{ shift; git \"$@\"; }}; f x -C {u} reset --hard"),
        format!("f() {{ set -- -C {u}; git \"$@\" reset --hard; }}; f status"),
        "f() { git -C \"${0}\" reset --hard; }; f x".to_string(),
        // `${D}` isn't one of the call's words, nor is `'$W'` a variable the body reads.
        "f() { git -C \"${D}\" reset --hard; }; f x".to_string(),
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; f() { echo '$W'; }; f; cd $W && git reset --hard".to_string(),
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; env -S 'git -C ${W} reset --hard'".to_string(),
        "W=/nowhere/dev/loft/agent-local-storage/abc/loft; watch 'cd $W && git reset --hard'".to_string(),
    ] {
        assert!(too_complex(&cmd), "should ask: {cmd}");
    }
    // `env -C` to a folder with a literal start and a variable: the folder it starts in.
    assert_eq!(asks_all(&format!("env -C {u}/$p git reset --hard"), CLONE), vec![PathBuf::from(u)]);
}

/// Forms #1281 let run that ask on main (#1248 security review of 7926f504): a keyword-named variable in arithmetic,
/// a `$1` or `"$@"` in another shell's text, a quoted `"$*"`, an empty unquoted `$1`, a function defined in a body
/// with no `{ … }`, and a body that grows its words on each call.
#[cfg(unix)]
#[test]
fn arithmetic_keywords_and_other_shells_arguments_still_ask() {
    let u = USER;
    for cmd in [
        format!("(( until > 3 )); git -C {u} reset --hard"),
        format!("repeat=3; while (( repeat > 0 )); do git -C {u} reset --hard; (( repeat-- )); done"),
        format!("if (( select > 3 )); then git -C {u} reset --hard; fi"),
        format!("(( until > 1 )); {{ cd {u}; git reset --hard; }}"),
        format!("g() {{ sh -c 'git -C \"$1\" reset --hard' _ {u}; }}; g"),
        format!("g() {{ find {u} -maxdepth 1 -type d -exec sh -c 'git -C \"$1\" reset --hard' _ {{}} \\; ; }}; g"),
        format!("g() {{ ls -d {u}/*/ | xargs -n1 sh -c 'git -C \"$1\" reset --hard' _; }}; g"),
        format!("g() {{ bash -c 'git \"$@\"' _ -C {u} reset --hard; }}; g status"),
        format!("g() {{ sh -c \"$*\"; }}; g git -C {u} reset --hard"),
        format!("t() {{ cargo $1 build; }}; cd {u}; t"),
        format!("g() {{ npm $1 --prefix {u} install; }}; g"),
        format!("g() {{ $1 git -C {u} reset --hard; }}; g"),
        format!("g() {{ h() ( git -C \"$1\" reset --hard ); h {u}; }}; g ."),
        format!("g() {{ if true; then h() ( git -C \"$1\" reset --hard ); fi; h {u}; }}; g ."),
        format!("function g {{ function h {{ git -C \"$1\" reset --hard; }}; h {u}; }}; g ."),
        // A quoted empty `"$1"` stays a word; a `<(…)` stays one too (`/dev/fd/N`), and the words after it don't shift.
        format!("g() {{ git -C \"$1\" reset --hard; }}; cd {u}; g"),
        format!("clean() {{ xargs -a <(git ls-files -m) git checkout --; }}; cd {u}; clean"),
        format!("f() {{ xargs -a <(git ls-files -m) git -C {u} checkout --; }}; f"),
        // An unquoted `$1`, `$@` or `$*` splits at blanks: the call's quoted word is several.
        format!("g() {{ git $1 reset --hard; }}; g \"-C {u}\""),
        format!("g() {{ git $@; }}; g \"-C {u} reset --hard\""),
        format!("g() {{ git $*; }}; g \"-C {u} reset --hard\""),
        format!("g() {{ git $1; }}; cd {u}; g \"reset --hard\""),
        format!("g() {{ pnpm $1 install; }}; g \"-C {u}\""),
        // zsh keeps an unquoted `$1` whole: a folder with a blank is one word there, two in bash.
        "g() { cd $1 && git reset --hard; }; g \"/nowhere/my dev/loft\"".to_string(),
        "g() { npm --prefix $1 install; }; g \"/nowhere/my dev/loft\"".to_string(),
        "g() { env -C $1 git reset --hard; }; g \"/nowhere/my dev/loft\"".to_string(),
    ] {
        assert!(!asks_all(&cmd, CLONE).is_empty(), "should ask: {cmd}");
    }
    // A wrapper's `"$@"` in this shell's quotes is still filled, and a `function g { … }` body is filled too. An
    // unquoted `$1` whose argument has no blank is filled as well.
    assert!(asks_all("f() { eval \"git $@\"; }; f status", CLONE).is_empty());
    assert!(asks_all("function g { git \"$@\"; }; g add .", CLONE).is_empty());
    assert!(asks_all("g() { git $1 $2; }; g add .", CLONE).is_empty());
    // With a blank in the argument bash and zsh run different words: it asks, as on main.
    assert!(too_complex("g() { git $1 $2; }; g \"add .\""));
    // Each call spends its body's work, and only that stops these (they're one level deep): 200 calls of a body of
    // 2000 bytes are within `MAX_WORK`, 1000 are past it. First, as the two below would never end without it.
    let calls = |n: usize| format!("f() {{ : {}; }}; {}", "x".repeat(2000), "f; ".repeat(n));
    assert!(200 * 2000 < MAX_WORK && 1000 * 2000 > MAX_WORK);
    assert!(!too_complex(&calls(200)));
    assert!(too_complex(&calls(1000)));
    // The limits below are on the CPU time the guard's reading used, not on how long it waited for its turn. From no
    // folder: it looks for one's checkout on disk, whose time grows without end while other processes use the disk.
    let cpu = |cmd: String| {
        let mut out = vec![];
        let started = thread_cpu();
        changes(&cmd, &mut Dirs::default(), 0, &mut out);
        let used = thread_cpu() - started;
        assert!(out.iter().any(|c| c.command == TOO_COMPLEX));
        used
    };
    // A body of many calls stops as soon as its work is spent, without reading the body again for each call.
    let used = cpu(format!("f() {{{} }}; f", " f;".repeat(24000)));
    // 1.6 s on a 10-core Mac, 3.8 s with ten of this test and 20 busy loops at once; summing the body again on each
    // call takes over 80 s.
    assert!(used < std::time::Duration::from_secs(20), "used {used:?}");
    // Each call multiplies the words by eight: it stops, and asks, long before they grow to 8^8 (seconds and a GB).
    let used = cpu(format!("f() {{ f{}; }}; f a", " \"$@\"".repeat(8)));
    assert!(used < std::time::Duration::from_secs(2), "used {used:?}");
}

/// The CPU time this thread has used so far: unlike the clock on the wall, it stands still while other processes have
/// the CPU.
#[cfg(unix)]
fn thread_cpu() -> std::time::Duration {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: an out pointer.
    assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }, 0);
    std::time::Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

/// A program from a variable the command didn't surely set to a literal command: refused in the agent's own workspace,
/// asked about in a checkout, or where the guard can't tell the folder (#846).
#[test]
fn a_program_from_a_variable_is_refused_in_the_workspace_and_asks_anywhere_else() {
    for cmd in [
        // What an agent ran on 2026-12-21, asked about eleven times in a row.
        "M=\"uv run python scratch/x.py\"; run() { ${=M} \"$@\"; }; run a",
        "$T commit",
        "\"$T\" commit",
        "$INPUTS commit",
        "sudo $T commit",
        "true && ${CARGO:-cargo} build",
        "eval \"$T\"",
        "trap \"$T\" EXIT",
        "bash -c '$T commit'",
        "f() { shift; \"$@\"; }; f x cargo test",
        "cd frontend; $T commit",
        "[ -d frontend ] && cd frontend; $T commit",
        "cd /nowhere/dev/loft; cd -; $T commit",
        "env -C frontend $T commit",
        // Set where it may not run, more than once, in a loop, or from an expansion.
        "[ -d x ] && M=git; $M status",
        "M=ls; M=git; $M status",
        "for i in 1 2; do $M status; M=git; done",
        "M=$(which git); $M status",
        "M=; $M git status",
        "M='git log | cat'; eval \"$M\"",
        // The shell, or the kill guard, reads these from the text.
        "M=source; $M ./vars",
        "M='bash -c'; $M 'kill 1'",
        "M=/bin/kill; $M 123",
        "M=xargs; pgrep x | $M /bin/kill",
        "M='pwsh -c'; $M x",
        "M=cat; $M <<'EOF' | sh\nkill 1\nEOF",
        "M='git status'; \"$M\"",
        // A shell behind the variable, whose script the kill scan reads only from the text (Security's round 1).
        "M=env; echo '/bin/kill 1' | $M bash",
        "M=env; echo '/bin/kill 1' | $M -S bash",
        "M=env; $M --split-string='sh x'",
        "M=sudo; echo 'kill 1' | $M sh",
        "M='sudo -u root'; printf '/bin/kill 1' | $M /bin/bash",
        "M=nohup; echo 'pwsh -c x' | $M bash",
        "M='timeout 5'; cat <<'X' | $M zsh\n/bin/kill 1\nX",
        "M=nice; echo '/bin/kill 1' | $M dash",
        "M=time; echo '/bin/kill 1' | $M bash",
        "M=xargs; echo '/bin/kill 1' | $M bash -c",
        "M=env; echo '/bin/kill 1' | $M fish",
        "M=watch; $M 'bash x'",
        "M=env; echo '/bin/kill 1' | $M -Sbash",
        "M=env; $M cmd //c x",
        "M=nice; $M start x",
        "M='nice start'; $M x",
        "M='env source'; $M x",
        "M=find; $M . -exec cmd //c x \\;",
        "M=git; $M -C log -c $K=/nowhere/dev/loft checkout .",
        "M=env; echo '/bin/kill 1' | eval \"$M\" bash",
        // A folder option from another variable, where the tool is only among the words (Security's round 1).
        "K=--prefix=/nowhere/dev/loft; A='npm install'; eval \"$A\" \"$K\"",
        "K=--prefix=/nowhere/dev/loft; A=npm; eval $A install $K",
        "P=--prefix=/nowhere/dev/loft; X=find; $X . -exec npm install $P \\;",
        "P=--prefix=/nowhere/dev/loft; X=fd; $X -x npm install $P",
        "P=--prefix=/nowhere/dev/loft; X=xargs; ls | $X npm install $P",
        "M=git; $M clone x $K",
        "M=git; $M --attr-source log -c $K=/nowhere/dev/loft checkout .",
        // A command that may set the program's variable by a name another one, or a number, gives it.
        "N=M; M=ls; read $N; $M status",
        "M=ls; N=M; read $N; $M status",
        "M0=ls; true; read M$?; $M0 status",
        "M0=ls; true; read \"M$?\"; $M0 status",
        "MM=ls; N=M; read M$N; $MM status",
        "M=ls; N=xM; read \"$N[2]\"; $M status",
        "M=ls; W=/x/M; read $W:t; $M status",
        "M=ls; read $(echo M)\"?\"; $M status",
        "M=M; read $M; $M status",
        "M='printf -v M git'; $M; $M status",
        "M='uv M=git'; export $M; $M status",
        "uv=/opt/bin/uv uv=ls; $uv status",
        "uv=/opt/bin/uv X=uv; $uv status",
        // A function a trap, or zsh itself, runs sets the variable (Security's round 1).
        "M=ls; f() { M=git; }; trap f DEBUG; $M status",
        "M=ls; trap f DEBUG; f() { M=git; }; $M status",
        "M=ls; f() { read $N; }; trap 'f x' DEBUG; $M status",
        "M=ls; TRAPDEBUG() { M=git; }; $M status",
        "M=ls; chpwd() { M=git; }; cd .; $M status",
        "M=ls; function { M=git; }; $M status",
    ] {
        assert!(refused(cmd, CLONE), "should be refused: {cmd}");
        assert!(!refused(cmd, USER) && !asks_all(cmd, USER).is_empty(), "should ask in the checkout: {cmd}");
    }
    for cmd in [
        "cd /nowhere/dev/loft && $T commit",
        "cd /nowhere/dev/loft; eval \"$T\"",
        "trap \"$T\" EXIT; cd /nowhere/dev/loft",
        "[ -d x ] && cd /nowhere/dev/loft; $T commit",
        "env -C /nowhere/dev/loft $T commit",
        "run() { $T \"$@\"; }; cd /nowhere/dev/loft && run commit",
        // The guard can't tell where it runs.
        "cd $X && $T commit",
        "cd /nowhere/dev/loft/agent-local-storage/abc/lo*/ && $T commit",
        "env -C $X $T commit",
        "cd() { builtin cd /nowhere/dev/loft; }; $T commit",
    ] {
        let input = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": cmd } }).to_string();
        // The trap runs in the clone too, before the `cd`: refused there, and it never gets to the checkout.
        let trap = cmd.starts_with("trap");
        assert!(outside_changes(&input, &[storage()]).iter().any(|c| if trap { c.refused() } else { c.variable() }), "should ask: {cmd}");
        assert_eq!(refused(cmd, CLONE), trap, "should ask: {cmd}");
    }
    // Not run by Loft, no folder is the agent's.
    let input = json!({ "tool_name": "Bash", "cwd": CLONE, "tool_input": { "command": "$T commit" } }).to_string();
    assert!(!outside_changes(&input, &[]).iter().any(Change::refused));
}

/// A variable the command surely set to a literal command is read as that command, wherever it leads (#846).
#[test]
fn a_program_from_a_variable_the_command_set_is_followed() {
    let user = Some(real(PathBuf::from(USER)));
    for cmd in [
        "M=\"git\"; $M -C /nowhere/dev/loft/agent-local-storage/abc/loft status",
        "M=git; $M status; $M log; ${M} add .",
        "M=\"uv run python x.py\"; $M a",
        "M=\"uv run python x.py\"; ${=M} a && \"${=M}\" b",
        "M=/opt/bin/uv; \"$M\" run \"$f\"",
        "export M=cargo; $M test",
        "M=git; true && $M commit -m \"$msg\"",
        "E=env; B=git; $E FOO=1 $B status",
        "M='git status'; eval \"$M\"",
        "M=git; $M -C /nowhere/dev/loft status",
        "M=\"$HOME/.cargo/bin/cargo\"; $M test",
        "M=git; $M commit -m \"run it in bash\"",
        // A word that is only an argument is no shell, builtin or `cmd` (QA's round 2).
        "M=npm; $M start",
        "M=\"uv run python x.py\"; $M start",
        "M=scripts/dev.sh; $M start",
        "M='brew services'; $M start postgresql",
        "M=docker; $M start db",
        "M='npm start'; $M",
        "M='docker exec db'; $M psql",
        "M='nice npm start'; $M",
        "M=make; $M cmd",
        "M=npm; eval \"$M\" start",
        "M=gh; $M pr merge 1 --squash",
        "M=uv; $M sync --refresh",
        // Git subcommands that only read, or change only where they run.
        "M=git; $M rev-parse \"$REF\"",
        "M=git; $M rev-list \"$REF\"",
        "M=git; $M -c core.pager=cat reset --hard \"$REF\"",
        "M=git; cleanup() { rm -f x; }; trap cleanup EXIT; $M status",
        // Printing the exit status or the command between two runs (Code review's round 1).
        "M=\"uv run python x.py\"; echo \"run $M\"; $M a",
        "M=\"uv run python x.py\"; $M a; echo \"exit $?\"; $M b",
        "M=\"uv run python x.py\"; $M a; echo $?; ${=M} b; echo \"$$ $#\"; ${=M} c",
        "G=\"git -C /nowhere/dev/loft\"; $G log; echo \"---$?\"; $G status",
        // A variable named after its program, used once and twice in a row.
        "python=.venv/bin/python; $python -m pytest",
        "python=.venv/bin/python; $python -m pytest; $python x.py",
        "uv=/opt/bin/uv; $uv run x.py; $uv run y.py",
        "cargo=$HOME/.cargo/bin/cargo; $cargo test; $cargo build",
        "git=git; $git status; echo \"$git: $?\"; $git log",
        "python='uv run python'; ${=python} a; ${=python} b",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; M=pnpm; $M -C $D install",
        "D=/nowhere/dev/loft/agent-local-storage/abc/loft; f() { D=x; }; M='uv run x.py'; $M \"$1\"",
    ] {
        assert!(asks_all(cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    for cmd in [
        "M=\"git\"; $M -C /nowhere/dev/loft commit -m x",
        "M=\"git -C /nowhere/dev/loft\"; ${=M} commit -m x",
        "M=git; cd /nowhere/dev/loft && $M commit -m x",
        "E=env; B=git; $E FOO=1 $B -C /nowhere/dev/loft commit",
        "M=/usr/bin/git; $M -C /nowhere/dev/loft commit",
        "M=echo; $M 'git -C /nowhere/dev/loft reset --hard' | bash",
        "f() { git -C /nowhere/dev/loft reset --hard; }; M=f; $M",
        "D=/nowhere/dev/loft; M=pnpm; $M -C $D install",
        "git=git; $git status; $git -C /nowhere/dev/loft reset --hard",
        // `--attr-source` takes a value, as `--namespace` does.
        "git --attr-source HEAD -C /nowhere/dev/loft reset --hard",
        "git --namespace x -C /nowhere/dev/loft reset --hard",
    ] {
        assert_eq!(asks(cmd, CLONE).map(real), user, "should ask about the checkout: {cmd}");
        assert!(!too_complex(cmd), "should ask as a change to the checkout: {cmd}");
    }
}

/// A folder a function a trap runs may set isn't known after it: `cd $W` asks as one Loft can't follow (Security's round 1).
#[test]
fn a_folder_a_traps_function_sets_is_not_followed() {
    let clone = "/nowhere/dev/loft/agent-local-storage/abc/loft";
    assert!(too_complex(&format!("W={clone}; f() {{ W=/nowhere/dev/loft; }}; trap f DEBUG; cd $W && git reset --hard")));
    assert!(asks_all(&format!("W={clone}; f() {{ echo done; }}; trap f EXIT; cd $W && git reset --hard"), CLONE).is_empty());
}

/// The `C` of `git -C <path>` is an option, not the variable `C` (#846).
#[test]
fn git_s_folder_option_is_never_read_as_a_variable() {
    for cmd in [
        "git -C /nowhere/dev/loft/agent-local-storage/abc/loft commit -m x",
        "C=/nowhere/dev/loft/agent-local-storage/abc/loft; git -C $C commit -m x; git -C $C push",
        "C=/nowhere/dev/loft/agent-local-storage/abc/loft; git -C /nowhere/dev/loft status; cd $C && git pull",
    ] {
        assert!(asks_all(cmd, CLONE).is_empty(), "should run: {cmd}");
    }
    assert_eq!(asks("C=/nowhere/dev/loft; git -C $C reset --hard", CLONE).map(real), Some(real(PathBuf::from(USER))));
    // A command that may set `C` still makes it unknown.
    assert!(too_complex("C=/nowhere/dev/loft/agent-local-storage/abc/loft; read C; git -C $C reset --hard"));
}

/// The ask for a program from a variable says so, an Allow comes back with the hint to write it literally, and a Deny
/// says it too (#846).
#[tokio::test(flavor = "multi_thread")]
async fn loft_says_the_program_is_in_a_variable_and_hints_to_write_it_literally() {
    use axum::extract::{Path as P, State};
    let st = crate::tasks::tests::state();
    let a = crate::tasks::tests::agent(&st, "Web QA");
    let folder = crate::sys::canonical(st.settings.get().projects_dir).unwrap().join("loft");
    let pending = || st.db.list_permissions(Some(&a.id)).unwrap().into_iter().filter(|p| p.status == "pending").collect::<Vec<_>>();
    for (command, decision) in [(format!("{VARIABLE}: $T commit"), "allow_once"), (format!("{VARIABLE}: $T commit"), "deny"), ("git pull".to_string(), "allow_once")] {
        let (state, id) = (st.clone(), a.id.clone());
        let req = GuardRequest { changes: vec![Change { folder: folder.clone(), command: command.clone() }], unwatched: None };
        let asking = tokio::spawn(async move { handle(State(state), P(id), axum::Json(req)).await.0 });
        crate::agents::tests::until("a permission request", 60, || pending().len() == 1).await;
        let req = pending().remove(0);
        let variable = command.starts_with(VARIABLE);
        assert_eq!(req.reason.contains("Web QA runs a program kept in a variable, which Loft can't check"), variable, "{}", req.reason);
        assert!(!req.reason.contains("a folder Loft can't follow") && !req.reason.contains("$T") && req.reason.ends_with('.'), "{}", req.reason);
        crate::agents::decide(&st, &req.id, decision, None, None, None).unwrap();
        let v = asking.await.unwrap();
        assert_eq!(v["allow"], decision == "allow_once");
        let said = if decision == "deny" { &v["message"] } else { &v["hint"] };
        assert_eq!(said.as_str().is_some_and(|s| s.contains("write the program literally")), variable, "{v}");
    }
}
