//! The daily Sweep's git cleanup: `git gc` in each clone at the top of the workspace of an agent out of a run
//! ([`crate::sweep`]), so a clone doesn't keep hundreds of MB of objects nothing uses (one measured 451 MB, 84 MB
//! after). A worktree isn't cleaned apart: its objects, refs and reflogs are its clone's, whose cleanup counts its
//! HEAD and index too.
//!
//! It runs under the Check's guards ([`crate::git_check`]): Loft finds the git folder itself, reads its config files
//! first and runs nothing when they hold a key outside the Check's allowlist; git is then told that exact folder
//! (`GIT_DIR`) and reads neither the user's global nor the system config, with hooks and fsmonitor off and no lazy
//! fetch. A clone another repo borrows objects from (alternates) is left alone: its unreachable objects may be that
//! repo's. So is a clone where a merge or rebase stopped partway, in its own folder or any of its worktrees: what it
//! autostashed is reached only by a file there, which `git gc` doesn't read. Nothing reachable is lost: reflogs never
//! expire (the stash is one), so every commit a branch, tag, stash or reflog reaches stays, and only objects nothing
//! reaches that are over two weeks old (git's own default) go. Worktree records stay, even for a worktree whose folder
//! is gone.
//!
//! It is stopped past [`TIMEOUT`], with every git it started: on Unix its process group, SIGTERM first, so git
//! removes its own lock files; on Windows its own job (job.rs). Once all of it is gone, a lock or temporary file it left
//! (a `tmp_pack_*`, which nothing refers to) is removed, never one that was there before it started. Git writes each
//! new pack and ref file whole before it takes the old one away, so a stopped cleanup leaves the repo as it was or
//! cleaned, never broken.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long one clone's cleanup may take.
pub const TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// After SIGTERM, how long git has to remove its lock files before it is killed.
#[cfg(unix)]
const GRACE: Duration = Duration::from_secs(5);
/// After SIGKILL, how long Loft waits for the last process of the group to be gone.
#[cfg(unix)]
const GONE: Duration = Duration::from_secs(5);

/// What one clone's cleanup did.
#[derive(Debug, PartialEq)]
pub enum Gc {
    Done,
    /// Not run, and why: "unusual git config".
    Kept(String),
    /// Run, and it failed or was stopped: why.
    Failed(String),
}

/// Agent `agent`'s clone `rel`, at the top of its workspace in agent storage `storage`, cleaned with `git gc`, stopped
/// past `limit`.
pub async fn gc(storage: &Path, agent: &str, rel: &str, limit: Duration) -> Gc {
    let (ws, repo) = match crate::git_check::place(storage, agent, rel) {
        Ok(p) => p,
        Err(why) => return Gc::Kept(why.into()),
    };
    let dirs = match crate::git_check::plain_config(&ws, &repo) {
        Ok(d) => d,
        Err(why) => return Gc::Kept(why.into()),
    };
    if dirs.dir != dirs.common {
        return Gc::Kept("a worktree: its clone's cleanup covers it".into());
    }
    if stopped(&dirs.common) {
        return Gc::Kept(STOPPED.into());
    }
    if crate::git_check::lends(storage, &repo).await {
        return Gc::Kept(crate::git_check::LENDS.into());
    }
    let before = leftovers(&dirs.common);
    let r = run(&repo, &dirs.common, limit).await;
    if r.is_err() {
        // Stopped or failed partway: what it left locked would stop the agent's next git.
        clear(&dirs.common, &before).await;
    }
    r.map_or_else(Gc::Failed, |()| Gc::Done)
}

/// Why a clone with a merge or rebase stopped partway is kept.
const STOPPED: &str = "a merge or rebase stopped partway";

/// Whether a merge or rebase stopped partway in git folder `git` or one of its worktrees' folders: its autostash, and
/// the commits a rebase already made, are reached only by files there. A folder it can't read counts as one.
fn stopped(git: &Path) -> bool {
    let mut dirs = vec![git.to_path_buf()];
    match std::fs::read_dir(git.join("worktrees")) {
        Ok(entries) => {
            for e in entries {
                let Ok(e) = e else { return true };
                dirs.push(e.path());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return true,
    }
    dirs.iter().any(|d| {
        ["MERGE_HEAD", "MERGE_AUTOSTASH", "rebase-merge", "rebase-apply"]
            .iter()
            .any(|f| d.join(f).symlink_metadata().map_or_else(|e| e.kind() != std::io::ErrorKind::NotFound, |_| true))
    })
}

/// How long [`clear`] keeps trying to remove a leftover something still holds.
const CLEAR_FOR: Duration = Duration::from_secs(5);

/// Removes the lock and temporary files in git folder `git` that aren't in `before`. On Windows a stopped process may
/// hold its files a moment after it has left its job (a file still open, or mapped, can't be removed, or stays listed
/// until it is let go), so it tries again until none is left or [`CLEAR_FOR`] has passed.
async fn clear(git: &Path, before: &[PathBuf]) {
    let until = std::time::Instant::now() + CLEAR_FOR;
    loop {
        let left: Vec<_> = leftovers(git).into_iter().filter(|f| !before.contains(f)).collect();
        for f in &left {
            let _ = std::fs::remove_file(f);
        }
        if left.is_empty() || std::time::Instant::now() >= until {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The `-c` settings that keep everything reachable, after [`crate::repos::SAFE_GIT`]'s.
const KEEP: [&str; 6] = ["-c", "gc.reflogExpire=never", "-c", "gc.reflogExpireUnreachable=never", "-c", "gc.worktreePruneExpire=never"];

/// Runs `git gc` on git folder `git` of work tree `repo`, stopped past `limit`.
async fn run(repo: &Path, git: &Path, limit: Duration) -> Result<(), String> {
    let mut cmd = crate::sys::async_command("git");
    cmd.current_dir(repo)
        .args(crate::repos::SAFE_GIT)
        .args(KEEP)
        .args(["gc", "--quiet"])
        .env("GIT_DIR", git)
        .env("GIT_WORK_TREE", repo)
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    let (status, err) = limited(cmd, limit).await?;
    if status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&err).lines().map(str::trim).rfind(|l| !l.is_empty()).map(|l| l.chars().take(300).collect());
    Err(why.unwrap_or_else(|| "git gc failed".into()))
}

/// Runs `cmd` to its end, with the first 8 KB of its errors; past `limit` it is stopped, with every process it started.
async fn limited(cmd: tokio::process::Command, limit: Duration) -> Result<(std::process::ExitStatus, Vec<u8>), String> {
    within(cmd, limit).await?.ok_or_else(|| format!("stopped after {}: past its time limit", took(limit)))
}

/// [`limited`], with `None` when it was stopped past `limit`. Also the updater's `git fetch`, whose ssh it stops too.
pub(crate) async fn within(mut cmd: tokio::process::Command, limit: Duration) -> Result<Option<(std::process::ExitStatus, Vec<u8>)>, String> {
    use tokio::io::AsyncReadExt;
    cmd.stderr(std::process::Stdio::piped()).kill_on_drop(true);
    // Its own process group (a job on Windows), so the time limit reaches every git it starts.
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    cmd.creation_flags(crate::job::CREATION_FLAGS);
    let mut child = cmd.spawn().map_err(|e| format!("can't run git: {e}"))?;
    #[cfg(windows)]
    let job = match crate::job::own(&child).await {
        Ok(j) => j,
        Err(e) => {
            let _ = child.wait().await;
            return Err(format!("can't run git: {e}"));
        }
    };
    let mut stderr = child.stderr.take();
    let mut err = vec![];
    let ran = tokio::time::timeout(limit, async {
        if let Some(s) = stderr.as_mut() {
            // Past 8 KB, errors are read and dropped, so the pipe never fills.
            let _ = s.take(8 << 10).read_to_end(&mut err).await;
            let _ = tokio::io::copy(s, &mut tokio::io::sink()).await;
        }
        child.wait().await
    })
    .await;
    let status = match ran {
        Ok(s) => s.map_err(|e| e.to_string())?,
        Err(_) => {
            #[cfg(unix)]
            stop_group(&mut child).await;
            #[cfg(windows)]
            {
                job.end();
                let _ = child.wait().await;
            }
            return Ok(None);
        }
    };
    Ok(Some((status, err)))
}

/// Ends `child`'s process group: SIGTERM, then SIGKILL to whatever is left after [`GRACE`]; returns once all of it is
/// gone, or [`GONE`] has passed.
#[cfg(unix)]
pub(crate) async fn stop_group(child: &mut tokio::process::Child) {
    // Not reaped yet (the wait didn't finish), so its PID, and the group's, are still its own.
    let Some(pid) = child.id().and_then(|p| i32::try_from(p).ok()) else { return };
    // SAFETY: a plain syscall on the group the child leads.
    unsafe { libc::kill(-pid, libc::SIGTERM) };
    if tokio::time::timeout(GRACE, child.wait()).await.is_err() {
        // SAFETY: as above; the child still isn't reaped.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
        let _ = child.wait().await;
    }
    // Its children may outlive it by a moment; the group is gone once they end.
    // SAFETY: as above. The leader is reaped now, but the group keeps its ID while any member lives.
    unsafe { libc::kill(-pid, libc::SIGKILL) };
    // SIGKILL returns before they are gone: until then a `git pack-objects` may still make its `tmp_pack_*`, after
    // [`clear`] looked for it.
    let until = std::time::Instant::now() + GONE;
    // SAFETY: no pointers; signal 0 only checks the group still has a process.
    while unsafe { libc::kill(-pid, 0) } == 0 && std::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// `limit` as the log says it: "5 min", "2 s".
fn took(limit: Duration) -> String {
    match limit.as_secs() {
        s if s >= 60 => format!("{} min", s / 60),
        s if s >= 1 => format!("{s} s"),
        _ => format!("{} ms", limit.as_millis()),
    }
}

/// The lock and temporary files in git folder `git`: `*.lock`, `gc.pid`, and `tmp_*` and `.tmp-*` files (a pack being
/// written), outside the loose objects' folders, which only git's object writes touch.
fn leftovers(git: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, top: bool, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                let loose = name.len() == 2 && name.chars().all(|c| c.is_ascii_hexdigit()) && dir.file_name().is_some_and(|d| d == "objects");
                if !loose {
                    walk(&e.path(), false, out);
                }
            } else if name.ends_with(".lock") || name.starts_with("tmp_") || name.starts_with(".tmp-") || (top && name == "gc.pid") {
                out.push(e.path());
            }
        }
    }
    let mut out = vec![];
    walk(git, true, &mut out);
    out.sort();
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sys::Canonical;
    use std::fs;
    use std::time::SystemTime;

    /// git in `dir`, with neither the user's config nor any maintenance left running in the background.
    fn git(dir: &Path) -> std::process::Command {
        let mut cmd = crate::sys::command("git");
        cmd.arg("-C").arg(dir).args(crate::testdir::NO_MAINTENANCE).env("GIT_CONFIG_GLOBAL", "/dev/null");
        cmd
    }

    fn git_out(dir: &Path, args: &[&str]) -> String {
        let out = git(dir).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn sh(dir: &Path, args: &[&str]) {
        git_out(dir, args);
    }

    /// A commit of file `f` holding `text`, made long ago: its reflog entry too.
    fn old_commit(dir: &Path, f: &str, text: &str) -> String {
        fs::write(dir.join(f), text).unwrap();
        sh(dir, &["add", f]);
        let out = git(dir)
            .args(["commit", "-q", "-m", f])
            .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z")
            .env("GIT_AUTHOR_DATE", "2001-01-01T00:00:00Z")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        git_out(dir, &["rev-parse", "HEAD"])
    }

    /// Bytes no compression shrinks, so dropping them shows in the folder's size.
    pub(crate) fn noise(n: usize, seed: u64) -> String {
        let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                char::from(b'a' + ((x >> 33) % 26) as u8)
            })
            .collect()
    }

    /// Every file under `dir` changed three weeks ago: older than the cleanup's two weeks.
    pub(crate) fn age(dir: &Path) {
        let then = SystemTime::now() - Duration::from_secs(21 * 24 * 60 * 60);
        for e in fs::read_dir(dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                age(&e.path());
            } else {
                crate::testdir::set_modified(&e.path(), then);
            }
        }
    }

    fn size(dir: &Path) -> u64 {
        fs::read_dir(dir).unwrap().flatten().map(|e| if e.file_type().unwrap().is_dir() { size(&e.path()) } else { e.metadata().unwrap().len() }).sum()
    }

    /// Agent storage with agent `a`'s clone `loft`: commits on `main`, on branch `side`, under tag `v1`, in the stash,
    /// and one only the reflog reaches, all made long ago, and a 1 MB blob nothing reaches, written three weeks ago.
    /// The storage and the reachable commits.
    fn clone_with_garbage() -> (PathBuf, PathBuf, Vec<String>) {
        let base = crate::testdir::for_this_test("gitgc").canonical().unwrap();
        let storage = base.join("storage");
        let loft = storage.join("a/loft");
        fs::create_dir_all(&loft).unwrap();
        sh(&loft, &["init", "-q", "-b", "main"]);
        sh(&loft, &["config", "user.name", "T"]);
        sh(&loft, &["config", "user.email", "t@example.com"]);
        let main = old_commit(&loft, "a.txt", "a");
        sh(&loft, &["switch", "-q", "-c", "side"]);
        let side = old_commit(&loft, "b.txt", "b");
        sh(&loft, &["switch", "-q", "main"]);
        let tagged = old_commit(&loft, "c.txt", "c");
        sh(&loft, &["tag", "v1"]);
        let reflog_only = old_commit(&loft, "d.txt", &noise(200_000, 1));
        sh(&loft, &["reset", "-q", "--hard", "HEAD~1"]);
        fs::write(loft.join("a.txt"), "stashed").unwrap();
        let out = git(&loft)
            .args(["stash", "-q"])
            .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z")
            .output()
            .unwrap();
        assert!(out.status.success());
        let stash = git_out(&loft, &["rev-parse", "stash"]);
        fs::write(base.join("junk"), noise(1_000_000, 2)).unwrap();
        let junk = git_out(&loft, &["hash-object", "-w", base.join("junk").to_str().unwrap()]);
        age(&loft.join(".git/objects"));
        assert_eq!(git_out(&loft, &["cat-file", "-t", &junk]), "blob");
        (storage, loft, vec![main, side, tagged, reflog_only, stash])
    }

    /// Nothing a branch, tag, stash or reflog reaches is lost, even when old; a blob nothing reaches goes once over two weeks old.
    #[tokio::test]
    async fn the_cleanup_drops_old_garbage_and_keeps_everything_reachable() {
        let (storage, loft, kept) = clone_with_garbage();
        let before = size(&loft.join(".git"));
        let junk = git_out(&loft, &["hash-object", storage.parent().unwrap().join("junk").to_str().unwrap()]);
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Done);
        for c in &kept {
            sh(&loft, &["cat-file", "-e", c]);
        }
        assert_eq!(git_out(&loft, &["stash", "list"]).lines().count(), 1);
        let gone = git(&loft).args(["cat-file", "-e", &junk]).output().unwrap();
        assert!(!gone.status.success(), "the unreachable blob is still there");
        assert!(size(&loft.join(".git")) + 500_000 < before, "{} → {}", before, size(&loft.join(".git")));
        sh(&loft, &["fsck", "--no-progress"]);
    }

    /// A blob nothing reaches that is under two weeks old stays, even a day old: something may still want it.
    #[tokio::test]
    async fn a_fresh_unreachable_object_stays() {
        let (storage, loft, _) = clone_with_garbage();
        fs::write(storage.join("fresh"), noise(10_000, 3)).unwrap();
        let fresh = git_out(&loft, &["hash-object", "-w", storage.join("fresh").to_str().unwrap()]);
        fs::remove_file(storage.join("fresh")).unwrap();
        let dir = loft.join(".git/objects").join(&fresh[..2]);
        crate::testdir::set_modified(&dir.join(&fresh[2..]), SystemTime::now() - Duration::from_secs(24 * 60 * 60));
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Done);
        sh(&loft, &["cat-file", "-e", &fresh]);
    }

    /// A rebase stopped on a conflict with `--autostash`: the autostash is reached only by `rebase-merge/autostash`,
    /// so the cleanup leaves the clone as it is, and the agent's change is still there to finish the rebase with.
    /// The same in a worktree of the clone, and for a stopped merge's `MERGE_AUTOSTASH`.
    #[tokio::test]
    async fn a_clone_with_a_stopped_rebase_or_merge_is_not_cleaned() {
        let (storage, loft, _) = clone_with_garbage();
        sh(&loft, &["stash", "drop", "-q"]);
        // Two branches changing a.txt, and an uncommitted change to c.txt to autostash.
        sh(&loft, &["switch", "-q", "-c", "theirs"]);
        old_commit(&loft, "a.txt", "theirs");
        sh(&loft, &["switch", "-q", "main"]);
        old_commit(&loft, "a.txt", "ours");
        fs::write(loft.join("c.txt"), "work in progress").unwrap();
        let out = git(&loft).args(["rebase", "--autostash", "theirs"]).output().unwrap();
        assert!(!out.status.success(), "the rebase should stop on its conflict");
        let autostash = fs::read_to_string(loft.join(".git/rebase-merge/autostash")).unwrap().trim().to_string();
        // Old enough for any prune to take.
        age(&loft.join(".git/objects"));
        let before = size(&loft.join(".git"));
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Kept(STOPPED.into()));
        assert_eq!(size(&loft.join(".git")), before);
        sh(&loft, &["cat-file", "-e", &autostash]);
        sh(&loft, &["rebase", "--abort"]);
        assert_eq!(fs::read_to_string(loft.join("c.txt")).unwrap(), "work in progress");

        // In a worktree: its own git folder holds the stopped rebase.
        sh(&loft, &["worktree", "add", "-q", "--detach", "../wt", "main"]);
        let wt = storage.join("a/wt");
        fs::write(wt.join("c.txt"), "worktree work").unwrap();
        let out = git(&wt).args(["rebase", "--autostash", "theirs"]).output().unwrap();
        assert!(!out.status.success());
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Kept(STOPPED.into()));
        sh(&wt, &["rebase", "--abort"]);
        sh(&loft, &["worktree", "remove", "--force", "../wt"]);

        // A stopped merge.
        fs::write(loft.join("c.txt"), "merge work").unwrap();
        let out = git(&loft).args(["merge", "--autostash", "theirs"]).output().unwrap();
        assert!(!out.status.success());
        assert!(loft.join(".git/MERGE_AUTOSTASH").exists());
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Kept(STOPPED.into()));
        sh(&loft, &["merge", "--abort"]);
        assert_eq!(fs::read_to_string(loft.join("c.txt")).unwrap(), "merge work");
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Done);
    }

    /// Each mark of a stopped merge or rebase keeps the clone on its own: `rebase-apply` (`git am`, or an old rebase)
    /// and `MERGE_AUTOSTASH`, left without `MERGE_HEAD`.
    #[tokio::test]
    async fn rebase_apply_or_merge_autostash_alone_keeps_the_clone() {
        let (storage, loft, _) = clone_with_garbage();
        let git = loft.join(".git");
        fs::create_dir(git.join("rebase-apply")).unwrap();
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Kept(STOPPED.into()));
        fs::remove_dir(git.join("rebase-apply")).unwrap();
        fs::write(git.join("MERGE_AUTOSTASH"), git_out(&loft, &["rev-parse", "stash"])).unwrap();
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Kept(STOPPED.into()));
        fs::remove_file(git.join("MERGE_AUTOSTASH")).unwrap();
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Done);
    }

    /// A worktrees folder that can't be read may hide a stopped rebase: the clone is kept.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_unreadable_worktrees_folder_keeps_the_clone() {
        use std::os::unix::fs::PermissionsExt;
        let (storage, loft, _) = clone_with_garbage();
        sh(&loft, &["worktree", "add", "-q", "--detach", "../wt"]);
        let worktrees = loft.join(".git/worktrees");
        fs::set_permissions(&worktrees, fs::Permissions::from_mode(0o000)).unwrap();
        let r = gc(&storage, "a", "loft", TIMEOUT).await;
        fs::set_permissions(&worktrees, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(r, Gc::Kept(STOPPED.into()));
    }

    /// So does one worktree's record that can't be read: its stopped rebase can't be seen.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_unreadable_worktree_record_keeps_the_clone() {
        use std::os::unix::fs::PermissionsExt;
        let (storage, loft, _) = clone_with_garbage();
        sh(&loft, &["worktree", "add", "-q", "--detach", "../wt"]);
        let record = loft.join(".git/worktrees/wt");
        fs::set_permissions(&record, fs::Permissions::from_mode(0o000)).unwrap();
        let r = gc(&storage, "a", "loft", TIMEOUT).await;
        fs::set_permissions(&record, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(r, Gc::Kept(STOPPED.into()));
    }

    /// No hook runs: neither the clone's own `.git/hooks` nor a folder its config names in `core.hooksPath`.
    #[tokio::test]
    async fn no_hook_of_the_repo_runs() {
        let (storage, loft, _) = clone_with_garbage();
        let hooks = storage.join("a/hooks");
        fs::create_dir_all(&hooks).unwrap();
        let ran = storage.parent().unwrap().join("hook-ran");
        let script = format!("#!/bin/sh\necho \"$0\" >> '{}'\n", crate::sys::forward_slashes(&ran));
        for dir in [loft.join(".git/hooks"), hooks.clone()] {
            fs::create_dir_all(&dir).unwrap();
            for h in ["pre-auto-gc", "reference-transaction", "post-checkout", "post-rewrite", "post-index-change", "pre-commit"] {
                crate::fake_program::write(&dir.join(h), &script);
            }
        }
        // A hook run would show here.
        sh(&loft, &["-c", &format!("core.hooksPath={}", crate::sys::forward_slashes(&hooks)), "hook", "run", "pre-commit"]);
        assert!(ran.exists());
        fs::remove_file(&ran).unwrap();
        sh(&loft, &["config", "core.hooksPath", &crate::sys::forward_slashes(&hooks)]);
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Done);
        assert!(!ran.exists(), "a hook ran: {}", fs::read_to_string(&ran).unwrap_or_default());
    }

    /// A key outside the Check's allowlist keeps the clone as it is, saying why; so does a worktree, whose clone's
    /// cleanup covers it, and a clone another repo borrows objects from.
    #[tokio::test]
    async fn a_clone_with_unusual_config_a_worktree_or_a_lender_is_not_cleaned() {
        let (storage, loft, _) = clone_with_garbage();
        sh(&loft, &["config", "gc.pruneExpire", "now"]);
        let before = size(&loft.join(".git"));
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Kept("unusual git config".into()));
        assert_eq!(size(&loft.join(".git")), before);
        sh(&loft, &["config", "--unset", "gc.pruneExpire"]);
        sh(&loft, &["worktree", "add", "-q", "--detach", "../wt"]);
        assert_eq!(gc(&storage, "a", "wt", TIMEOUT).await, Gc::Kept("a worktree: its clone's cleanup covers it".into()));
        fs::create_dir_all(storage.join("b")).unwrap();
        sh(&storage.join("b"), &["clone", "-q", "--shared", loft.to_str().unwrap(), "borrower"]);
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Kept(crate::git_check::LENDS.into()));
    }

    /// Past its time limit the cleanup is stopped with every git it started, leaves no lock behind, and the repo
    /// still reads whole, everything reachable in it.
    #[tokio::test]
    async fn a_cleanup_past_its_limit_is_stopped_and_leaves_the_repo_whole() {
        let (storage, loft, kept) = clone_with_garbage();
        // A lock someone else holds stays.
        fs::write(loft.join(".git/theirs.lock"), "").unwrap();
        let before = leftovers(&loft.join(".git"));
        for ms in [1, 30, 150] {
            match gc(&storage, "a", "loft", Duration::from_millis(ms)).await {
                Gc::Failed(why) => assert_eq!(why, format!("stopped after {ms} ms: past its time limit")),
                // Fast enough on this machine: nothing to stop. Never in a millisecond.
                Gc::Done if ms > 1 => {}
                k => panic!("{k:?}"),
            }
            assert_eq!(leftovers(&loft.join(".git")), before);
            sh(&loft, &["fsck", "--no-progress"]);
            for c in &kept {
                sh(&loft, &["cat-file", "-e", c]);
            }
        }
        assert_eq!(gc(&storage, "a", "loft", TIMEOUT).await, Gc::Done);
    }

    /// The stop reaches every process the command started, as it does the `git repack` and `git pack-objects` that
    /// `git gc` starts: a loop its shell left running in the background writes nothing more once it is stopped.
    #[tokio::test]
    async fn a_stop_ends_every_process_the_command_started() {
        let dir = crate::testdir::for_this_test("gitgc-stop").canonical().unwrap();
        let ticks = dir.join("ticks");
        let tick = format!("alias.tick=!while :; do echo x >> '{}'; sleep 0.1; done & wait", crate::sys::forward_slashes(&ticks));
        let mut cmd = crate::sys::async_command("git");
        cmd.current_dir(&dir).env("GIT_CONFIG_GLOBAL", "/dev/null").args(["-c", &tick, "tick"]);
        let r = limited(cmd, Duration::from_secs(3)).await;
        assert_eq!(r.err().as_deref(), Some("stopped after 3 s: past its time limit"));
        let then = fs::metadata(&ticks).map(|m| m.len()).unwrap_or(0);
        assert!(then > 0, "the loop never ran");
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(fs::metadata(&ticks).unwrap().len(), then, "a process it started still runs");
    }

    /// A `git pack-objects` still ending as [`clear`] looks could make its `tmp_pack_*` just after, and leave it behind:
    /// once the stop returns, no process of the group is left to write. (On Windows [`crate::job::Own::end`] waits.)
    #[cfg(unix)]
    #[tokio::test]
    async fn a_stop_returns_once_the_groups_last_process_is_gone() {
        let dir = crate::testdir::for_this_test("gitgc-tmp-pack").canonical().unwrap();
        let pack = dir.join("objects/pack");
        fs::create_dir_all(&pack).unwrap();
        // 8 processes, each making its file again whenever it is gone, for a minute at most. They ignore SIGTERM, as one
        // too busy to have got it yet: they still write when SIGKILL is sent.
        let write = format!("for i in 1 2 3 4 5 6 7 8; do (trap '' TERM; while [ $SECONDS -lt 60 ]; do : > '{}'/tmp_pack_$i; done) & done; wait", pack.display());
        for _ in 0..10 {
            let mut child = crate::sys::async_command("/bin/bash").args(["-c", &write]).process_group(0).kill_on_drop(true).spawn().unwrap();
            let group = i32::try_from(child.id().unwrap()).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(60);
            while leftovers(&dir).len() < 8 {
                assert!(std::time::Instant::now() < deadline, "the 8 files were never written");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            stop_group(&mut child).await;
            // SAFETY: no pointers; signal 0 only checks the group has a process.
            assert_ne!(unsafe { libc::kill(-group, 0) }, 0, "a process of the group still runs");
            clear(&dir, &[]).await;
            assert_eq!(leftovers(&dir), Vec::<PathBuf>::new());
        }
    }

    #[test]
    fn the_limit_reads_in_its_unit() {
        assert_eq!((took(TIMEOUT), took(Duration::from_secs(2)), took(Duration::from_millis(1))), ("5 min".into(), "2 s".into(), "1 ms".into()));
    }
}
