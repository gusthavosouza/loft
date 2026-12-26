//! The one place tests write the programs they run (a fake `claude`, `gh`, `xcrun`, git hooks).
use std::path::Path;

/// Writes a program a test runs: `text` in the file `path`, executable (a script's `#!` line or a `.cmd` file's
/// extension says what runs it). Every test that writes a program and runs it writes it here.
///
/// On Unix a child process writes the file, so this process never has it open for writing. If it did, a child another
/// test's thread forks meanwhile would hold a copy of the descriptor until its exec, and until then running the program
/// fails on Linux with "Text file busy" (rust-lang/rust#114554).
pub fn write(path: &Path, text: impl AsRef<str>) {
    #[cfg(unix)]
    {
        // The text goes as an argument (128 KB at most on Linux).
        let out = crate::sys::command("/bin/sh").args(["-c", "printf %s \"$2\" > \"$1\"", "sh"]).arg(path).arg(text.as_ref()).output().unwrap();
        assert!(out.status.success(), "{}: {}", path.display(), String::from_utf8_lossy(&out.stderr));
    }
    #[cfg(not(unix))]
    std::fs::write(path, text.as_ref()).unwrap();
    crate::owner_only::executable(path).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On Linux, `std::fs::write` in place of `write` fails here with "Text file busy".
    #[cfg(unix)]
    #[test]
    fn a_program_runs_right_after_it_is_written_while_other_threads_fork() {
        use std::sync::atomic::{AtomicBool, Ordering};
        /// Ends the threads that fork, also when the test panics: the scope waits for them.
        struct Done<'a>(&'a AtomicBool);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let dir = crate::testdir::for_this_test("fake-program");
        let done = AtomicBool::new(false);
        // What's written comes out as it is, whatever `printf` or the shell would read in it.
        let text = "#!/bin/sh\n# 100% \\n $HOME `x` \"é\"\necho \"ran $1\"\n\n";
        std::thread::scope(|s| {
            let _done = Done(&done);
            for _ in 0..4 {
                s.spawn(|| {
                    while !done.load(Ordering::Relaxed) {
                        crate::sys::command("/bin/sh").args(["-c", ":"]).status().unwrap();
                    }
                });
            }
            for n in 0..200 {
                // A new file each time, and one written over.
                let path = dir.join(if n % 2 == 0 { format!("fake-{n}") } else { "fake".into() });
                write(&path, text);
                assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
                let out = crate::sys::command(&path).arg(n.to_string()).output().unwrap_or_else(|e| panic!("run {n}: {e}"));
                assert_eq!(String::from_utf8_lossy(&out.stdout), format!("ran {n}\n"));
            }
        });
    }
}
