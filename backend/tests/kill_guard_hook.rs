//! `loft kill-guard` as Claude Code runs it: a Bash call's hook input on stdin, Loft's URL in the environment.

use std::io::Write;
use std::process::{Command, Stdio};

const STORAGE: &str = "/nowhere/dev/loft/agent-local-storage";

/// The hook's exit code and stdout for `command` run in `cwd`, with Loft at `url`.
fn hook(command: &str, cwd: &str, url: &str) -> (i32, String) {
    let (code, stdout, _) = hook_says(command, cwd, url);
    (code, stdout)
}

/// The same, and its stderr: what the agent reads when the hook blocks the command.
fn hook_says(command: &str, cwd: &str, url: &str) -> (i32, String, String) {
    let input = serde_json::json!({ "tool_name": "Bash", "cwd": cwd, "tool_input": { "command": command } }).to_string();
    let mut child = Command::new(env!("CARGO_BIN_EXE_loft"))
        .arg("kill-guard")
        .env("LOFT_GUARD_URL", url)
        .env("GIT_CEILING_DIRECTORIES", STORAGE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
}

/// A Loft that gives every ask `answer`: its guard's URL, and the body of each ask, as it comes.
#[cfg(unix)]
fn loft(answer: serde_json::Value) -> (String, std::sync::mpsc::Receiver<serde_json::Value>) {
    use std::io::Read;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/guard/agent", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let mut s = s.unwrap();
            let (mut text, mut buf) = (vec![], [0; 4096]);
            let body = loop {
                let n = s.read(&mut buf).unwrap();
                text.extend(&buf[..n]);
                let read = String::from_utf8_lossy(&text).into_owned();
                if let Some(body) = read.split_once("\r\n\r\n").and_then(|(_, b)| serde_json::from_str(b).ok()) {
                    break body;
                }
                assert!(n > 0, "the ask ended early: {read}");
            };
            // Before the answer, which ends the hook: the test looks for it then.
            if tx.send(body).is_err() {
                break;
            }
            let answer = answer.to_string();
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
        }
    });
    (url, rx)
}

/// A program from a variable (#846): refused in the agent's clone, with no ask, telling it to write the program
/// literally; asked about in a checkout; followed when the command set it.
#[cfg(unix)]
#[test]
fn a_program_from_a_variable_is_refused_in_the_clone_asked_about_in_a_checkout_or_followed() {
    let clone = format!("{STORAGE}/abc/loft");
    let user = "/nowhere/dev/loft";
    let (url, asks) = loft(serde_json::json!({ "allow": true, "hint": "write the program literally" }));
    for command in [
        "M=\"uv run python scratch/x.py\"; run() { ${=M} \"$@\"; }; run a",
        "$T commit",
        "eval \"$T\"",
        "trap \"$T\" EXIT",
        // #1248 and #1281.
        "\"$@\" -C /nowhere/dev/loft reset --hard",
        "G=GIT_DIR; env $G=/nowhere/dev/loft/.git git reset --hard",
        "${CARGO:-cargo} build",
        "f() { shift; \"$@\"; }; f x git -C /nowhere/dev/loft reset --hard",
        "k=/bin/kill; $k 123",
        // A kill in a script piped to a shell behind the variable, a folder option in another variable, and a function
        // a trap runs (Security's round 1).
        "M=env; echo '/bin/kill 1' | $M bash",
        "M='sudo -u root'; printf 'kill 1' | $M bash",
        "M='timeout 5'; cat <<'X' | $M bash\n/bin/kill 1\nX",
        "M=xargs; echo '/bin/kill 1' | $M bash",
        "M=nohup; echo 'pwsh -c x' | $M bash",
        "K=--prefix=/nowhere/dev/loft; A='npm install'; eval \"$A\" \"$K\"",
        "P=--prefix=/nowhere/dev/loft; X=watch; $X npm install $P",
        "P=--prefix=/nowhere/dev/loft; X=find; $X . -exec npm install $P \\;",
        "M=ls; f() { M=git; }; trap f DEBUG; $M -C /nowhere/dev/loft reset --hard",
    ] {
        let (code, stdout, stderr) = hook_says(command, &clone, &url);
        assert_eq!((code, stdout.as_str()), (2, ""), "{command}");
        assert!(stderr.contains("write the program literally"), "{command}: {stderr}");
        assert!(asks.try_recv().is_err(), "the user is asked: {command}");
    }
    for command in [
        "M=\"git\"; $M -C /nowhere/dev/loft/agent-local-storage/abc/loft status",
        "M=\"uv run python scratch/x.py\"; ${=M} a",
        "git -C /nowhere/dev/loft/agent-local-storage/abc/loft commit -m x",
        "C=/nowhere/dev/loft/agent-local-storage/abc/loft; git -C $C commit -m x",
    ] {
        assert_eq!(hook_says(command, &clone, &url), (0, String::new(), String::new()), "{command}");
        assert!(asks.try_recv().is_err(), "the user is asked: {command}");
    }
    for (command, cwd, shown) in [
        ("cd /nowhere/dev/loft && $T commit", clone.as_str(), "(program from a variable): $T commit"),
        ("cd $X && $T commit", &clone, "(program from a variable): $T commit"),
        ("eval \"$T\"", user, "(program from a variable): $T"),
        ("trap \"$T\" EXIT", user, "(program from a variable): $T"),
        ("${CARGO:-cargo} build", user, "(program from a variable): ${CARGO:-cargo} build"),
        ("\"$@\" reset --hard", user, "(program from a variable): $@ reset --hard"),
        ("M=\"git\"; $M -C /nowhere/dev/loft commit -m x", &clone, "git -C /nowhere/dev/loft commit -m x"),
        // An empty `$1` leaves the command after it.
        ("g() { $1 git -C /nowhere/dev/loft reset --hard; }; g", &clone, "git -C /nowhere/dev/loft reset --hard"),
        // A folder from a variable, or the input as the command (#1248), still asks from the clone.
        ("env -C $X git reset --hard", &clone, "(too complex for Loft to check): env -C $X git reset --hard"),
        ("ls | xargs -I{} sh -c '{}'", &clone, "(too complex for Loft to check): $INPUT"),
    ] {
        let (code, stdout, _) = hook_says(command, cwd, &url);
        let ask = asks.try_recv().unwrap_or_else(|_| panic!("the user isn't asked: {command}"));
        assert_eq!(ask["changes"][0]["command"], shown, "{command}");
        // The user allowed it: the command goes on, and the agent reads Loft's hint.
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(code, 0, "{command}");
        assert_eq!(v["hookSpecificOutput"]["additionalContext"], "write the program literally", "{command}");
        assert!(v["hookSpecificOutput"].get("permissionDecision").is_none(), "{command}");
    }
}

/// When Loft doesn't answer, a command it would have asked about has Claude Code ask instead of running.
#[cfg(unix)]
#[test]
fn when_loft_does_not_answer_the_hook_asks() {
    // A port nothing listens on.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}/guard/agent");
    let clone = format!("{STORAGE}/abc/loft");
    let nested = format!("{}true{}; sudo kill -9 1", "echo $(".repeat(9), ")".repeat(9));
    for (command, cwd) in [("git reset --hard", "/nowhere/dev/loft"), ("cd ~/dev/lo*/ && git reset --hard", clone.as_str()), (nested.as_str(), clone.as_str())] {
        let (code, stdout) = hook(command, cwd, &url);
        assert_eq!(code, 0, "{command}");
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap_or_else(|_| panic!("no answer for {command}: {stdout:?}"));
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "ask", "{command}");
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    }
    // A command Loft has nothing to ask about runs as before, with no answer.
    assert_eq!(hook("git status", "/nowhere/dev/loft", &url), (0, String::new()));
    assert_eq!(hook("git reset --hard", &clone, &url), (0, String::new()));
}
