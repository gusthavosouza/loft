//! The one place tests make temp folders: removed when dropped, even when the test panics.
//! The tests in `tests/` include this file on its own, so it uses nothing else of the crate.
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};

pub struct TempDir(PathBuf);

impl TempDir {
    /// A new empty `loft-<name>-<uuid>` folder in the system temp folder.
    pub fn new(name: &str) -> Self {
        enough_open_files();
        let dir = std::env::temp_dir().join(format!("loft-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl std::ops::Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What this test's thread holds until it ends: what runs as it ends, then its folders.
struct Kept {
    ends: Vec<Box<dyn FnOnce()>>,
    dirs: Vec<TempDir>,
}

impl Drop for Kept {
    /// The ends run first, while the folders are still there; the folders go after.
    fn drop(&mut self) {
        for end in self.ends.drain(..) {
            end();
        }
    }
}

thread_local! { static KEPT: RefCell<Kept> = const { RefCell::new(Kept { ends: Vec::new(), dirs: Vec::new() }) }; }

/// A folder that lives until this test's thread ends, for helpers that return a state or path with nothing to hold a guard.
pub fn for_this_test(name: &str) -> PathBuf {
    let dir = TempDir::new(name);
    let path = dir.0.clone();
    KEPT.with(|k| k.borrow_mut().dirs.push(dir));
    path
}

/// Runs `end` once this test's thread ends, whether the test passed or panicked, before its folders go: for helpers
/// that start something (a process) a test may leave running. It must not panic.
pub fn on_end(end: impl FnOnce() + 'static) {
    KEPT.with(|k| k.borrow_mut().ends.push(Box::new(end)));
}

/// The open files the whole suite may need at once, with room to spare.
#[cfg(unix)]
const ENOUGH: libc::rlim_t = 8192;

/// Raises this process's limit of open files, once: where it starts at macOS's default of 256, the suite's tests at
/// once, each with its runtimes and pipes, go past it. As far as the hard limit lets it.
fn enough_open_files() {
    #[cfg(unix)]
    {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| unsafe {
            let mut limit = std::mem::zeroed::<libc::rlimit>();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0 && limit.rlim_cur < ENOUGH {
                limit.rlim_cur = ENOUGH.min(limit.rlim_max);
                libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
            }
        });
    }
}

static PROCESS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static EXIT_HOOK: Once = Once::new();

extern "C" fn remove_process_dirs() {
    for d in PROCESS.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A folder shared by every test in the process (set up once), removed when the process exits.
pub fn for_this_process(name: &str) -> PathBuf {
    let dir = TempDir::new(name);
    let path = dir.0.clone();
    std::mem::forget(dir);
    PROCESS.lock().unwrap().push(path.clone());
    EXIT_HOOK.call_once(|| unsafe {
        libc::atexit(remove_process_dirs);
    });
    path
}

/// The `-c` settings for the git a test runs in its own repos: without them `git commit`, `merge` and `fetch` leave
/// `git maintenance` running in the background, which makes and removes files in the repo while the test reads it.
pub const NO_MAINTENANCE: [&str; 4] = ["-c", "maintenance.auto=false", "-c", "gc.auto=0"];

/// The template of every repo a test makes: git's folders without its 14 sample hooks, which each of the suite's
/// hundreds of repos would write to disk.
pub fn git_template() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = for_this_process("git-template");
        for d in ["hooks", "info"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        dir
    })
}

/// Dates the file or folder `p` to `t`.
pub fn set_modified(p: &Path, t: std::time::SystemTime) {
    try_set_modified(p, t).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
}

/// [`set_modified`], for a file or folder listed a moment ago: one that is gone by now is skipped.
pub fn set_modified_if_there(p: &Path, t: std::time::SystemTime) {
    match try_set_modified(p, t) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        r => r.unwrap_or_else(|e| panic!("{}: {e}", p.display())),
    }
}

/// Windows needs a handle that may write attributes (a folder's too), which a read-only one isn't.
fn try_set_modified(p: &Path, t: std::time::SystemTime) -> std::io::Result<()> {
    #[cfg(unix)]
    let f = std::fs::File::open(p)?;
    #[cfg(windows)]
    let f = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};
        std::fs::OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(p)?
    };
    f.set_modified(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panicking_test_still_removes_its_folder() {
        let path = std::thread::spawn(|| {
            let dir = for_this_test("panics");
            let path = dir.clone();
            std::fs::write(dir.join("f"), "x").unwrap();
            std::panic::resume_unwind(Box::new(path));
        })
        .join()
        .unwrap_err()
        .downcast::<PathBuf>()
        .unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn what_runs_as_a_test_ends_runs_even_when_it_panics_and_before_its_folders_go() {
        let (dir, seen) = *std::thread::spawn(|| {
            let dir = for_this_test("ends");
            let seen = std::sync::Arc::new(Mutex::new(None));
            let (d, s) = (dir.clone(), seen.clone());
            on_end(move || *s.lock().unwrap() = Some(d.exists()));
            std::panic::resume_unwind(Box::new((dir, seen)));
        })
        .join()
        .unwrap_err()
        .downcast::<(PathBuf, std::sync::Arc<Mutex<Option<bool>>>)>()
        .unwrap();
        assert_eq!(*seen.lock().unwrap(), Some(true), "it ran, with the folder still there");
        assert!(!dir.exists());
    }

    /// A use behind `#[cfg(windows)]` would only fail to build there.
    #[test]
    fn this_file_uses_nothing_else_of_the_crate_on_any_system() {
        // A Windows checkout may have CRLF.
        let text = include_str!("testdir.rs").replace("\r\n", "\n");
        let code = text.split_once("\n#[cfg(test)]\n").unwrap().0;
        assert!(!code.contains("crate::"), "tests/ can't build it");
    }

    #[test]
    fn a_dropped_guard_removes_its_folder() {
        let dir = TempDir::new("guard");
        let path = dir.to_path_buf();
        assert!(path.exists());
        drop(dir);
        assert!(!path.exists());
    }

    /// Only fails where the limit starts low, as at macOS's default (256).
    #[cfg(unix)]
    #[test]
    fn a_test_folder_raises_a_low_limit_of_open_files() {
        let _dir = TempDir::new("open-files");
        let mut limit = unsafe { std::mem::zeroed::<libc::rlimit>() };
        assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) }, 0);
        assert!(limit.rlim_cur >= ENOUGH.min(limit.rlim_max), "{} open files at most", limit.rlim_cur);
    }
}
