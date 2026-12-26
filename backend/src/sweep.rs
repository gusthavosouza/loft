//! Workspace disk space: Settings' Clean, and the daily sweep.
//!
//! Clean (one agent) and Clean all list each workspace's top-level items (`GET /api/workspaces/clean/preview`)
//! and remove the ones the user ticks (`POST /api/workspaces/clean`). The listing runs the git check
//! ([`crate::git_check`]) on every clone and worktree: one with nothing uncommitted, unpushed or stashed can be
//! ticked and removed whole, a main clone too (the agent clones the project again on its next run); any other
//! stays locked with the reason, and the check runs again just before it goes. `notes/` and `uploads/` start
//! unticked. A main clone opens up to its own folders, one level at a time (`GET /api/workspaces/clean/folders`),
//! so the user can remove just `backend/target`; `.git` on its own never goes. A working agent's items can't be
//! removed, and each path is checked again just before it goes.
//!
//! The sweep deletes rebuildable build output (the table of `RULES`: Rust, Node, TypeScript, .NET, Gradle, Pods, Flutter,
//! Python and the like, each only beside its marker file) whose newest file is as old as Settings → Disk says (3 days by
//! default, `build_output_days`), so idle workspaces don't fill the disk. Outside clones (at a workspace's top, in
//! `notes/`, in `scratch/`) no project file sits beside it, so there build output counts only by the file its tool
//! leaves in it (`SIGNED`: a `target` with Cargo's `CACHEDIR.TAG`, a `.venv` with its `pyvenv.cfg`), with the same days.
//! An agent that works often never leaves its `.cargo-build/` that old, so there its profiles' `incremental` caches go
//! once together they pass 6 GB, and once the rest of it passes 8 GB the profiles' `deps` files no build wrote for a day
//! go, oldest first, until it's under (cargo keeps every old build's set there, and rebuilds what it still needs). Those
//! of builds for another target, a folder deeper, count and go too ([`profiles`]). At the end of
//! a ticket the Build cache rows of `RULES` (`*/incremental`, `.next/cache`…) go from reviewers' workspaces whatever
//! their age ([`drops_build_cache`]); a Dev keeps its. It
//! runs once a day, before Loft restarts into an update, on a workspace whose agent was deleted with its
//! files kept, and in the workspace of each agent that worked on a ticket once the Delivery ends it ([`ticket_ended`]),
//! and skips agents in a run. A process an idle agent left running (a dev server) doesn't keep its
//! build output: the idle timeout (4 h by default) stops such processes long before output is a day old.
//! The daily sweep also removes Loft's own `loft.old.exe` an update set aside on Windows, if it was still in use
//! when the new Loft started ([`crate::updater`]).
//!
//! Agents keep debug and test output in `scratch/<ticket>/` and reports in `notes/`. A `scratch/` entry is Disposable
//! (ADR 0013): it goes without the git check, whatever it holds, git repos with unpushed commits included. Its name
//! ties it to a ticket when it starts with a number (`589`, `589r2`, `589b`). When the Delivery closes ticket `n`, the
//! Sweep at its end removes `scratch/<n>…` from the workspace of each agent that worked on it, once out of its run,
//! whatever its age and without asking GitHub; a Change round removes nothing. Otherwise the sweep removes
//! `scratch/<n>…` once issue or PR `<n>` of the agent's main project is closed or merged and the folder has been
//! unchanged for a day; a `scratch/` entry with no number, one for a number GitHub doesn't know, and any when GitHub can't be reached, goes
//! after `TEST_IDLE` unchanged. Only what deleting it would break outside it keeps one: a repo elsewhere that borrows
//! its git objects, or a worktree outside it of a repo in it ([`scratch_breaks`]); Clean then lists it unticked with
//! that warning. Test output stray in `notes/` (`.xcresult`, `.logarchive`, `.ips`, `*.log`, `*.txt` over 10 MB)
//! goes after `TEST_IDLE` too; Clean lists all of those ticked. Reports and images in `notes/` are never swept.
//!
//! `notes/` and `scratch/` together are measured when Loft starts, after each sweep or clean ([`measure_notes`]) and
//! for one agent when its run ends ([`run_left`]): agents only write there in their runs. An agent's past Settings →
//! Disk's warning (500 MB by default, `notes_warn_mb`) shows in Needs you and stands out in Clean, until it is back
//! under; a warning dismissed then shows again the next time it passes. Nothing is removed for it.
//!
//! A clone or worktree at the top of a workspace whose newest file is as old as Settings → Disk's clone days say (7 by
//! default, `idle_clone_days`) goes whole when Check ([`crate::git_check`]), asked just before, says it is safe, as in
//! Clean: anything uncommitted, unpushed, stashed or tagged only locally keeps it, with Check's reason in the log. Its
//! agent clones the project again on its next ticket. Worktrees go first, so their base clone can follow in the same run:
//! a worktree's Check looks only at its own files, so a clean one goes, and its clone stays while a branch it left (or
//! the stash) isn't pushed.
//! `notes/`, `uploads/` and `scratch/` entries aren't taken for clones.
//!
//! The daily sweep then cleans up git (`git gc`, [`crate::git_gc`]) in every clone left at the top of the workspace of
//! an agent out of a run, under the Check's guards and a time limit, losing nothing a branch, tag, stash or reflog
//! reaches; a worktree is its clone's to clean. Its log has a line per clone with what it freed or why it failed, and
//! a skip with why for a clone it won't touch (unusual git config, or another repo borrows its objects). Last, it
//! erases the data of each agent's Simulator device unused for the clone days ([`crate::simulator::erase_unused`]):
//! the device stays, and the user's own devices are never touched. Then it deletes the sessions of each agent's
//! transcripts ([`crate::sessions`]) untouched for Settings → Disk's transcript days (14 by default,
//! `transcript_days`), but the agent's current session, whatever its age; an agent in a run keeps all of its.
//!
//! Xcode's DerivedData entries made from a workspace's projects ([`crate::derived_data`]) follow build output's days, and
//! go whatever their age once their project is gone: after the idle clones, so a clone's entries go in the same run.
//! Clean lists each under its agent, and deleting a clone in Clean deletes its entries. Every other entry, the user's
//! own projects' included, is never touched.
//!
//! On the Mac, Clean also lists each agent's Simulator device ([`crate::simulator::clean_devices`]), under its agent,
//! unticked, with the size simctl reports, and locked while the agent works. Deleting its row erases the device's data
//! (`simctl erase`, after a shutdown when booted): the device stays. The user's own devices are never listed, and off
//! the Mac neither Clean nor the clean runs simctl.
//!
//! Clean lists each agent's transcripts in one row ("transcripts"), with the sessions it has but its current one and
//! their size, unticked, and locked while the agent works. Deleting the row deletes those sessions, read again just
//! before; the current one, read then too, stays. Only the transcripts of this Loft's agents' workspaces are listed.
//!
//! Spec mockups ([`crate::design`]) live outside the workspaces, in Loft's storage. The daily sweep removes the folder of
//! every spec that is closed (or no Delivery names), and Clean all lists each folder, owned by no agent: ticked when
//! its spec is closed, locked with the reason ("spec #40 in progress") while it is open, and checked again just
//! before it goes.
//!
//! Loft CI's checkouts ([`crate::loft_ci`]) live outside the workspaces too, in Loft's data folder. They are Disposable:
//! Clean all lists each as Loft's row with its size, ticked unless a Delivery of its project is under way, and locked
//! while a CI run uses it. A sweep of all agents removes one with no Delivery of its project under way and no CI run
//! using it, never one during a Delivery, and the CI runs' logs that ended over 7 days ago. Each CI run's CI output is a
//! row too, ticked unless its ticket is open, and goes in the same sweep once it isn't.
//! A symlink planted in Loft CI's folder is never followed: nothing it leads to is listed or deleted.
//!
//! Neither follows a symlink or removes anything outside the agent's own workspace in `agent-local-storage/`,
//! so Loft's own checkout stays; on Windows a junction counts as a symlink, and a file in use is left, with the rest
//! of its folder removed, for the next run. Each run writes a log of what it removed, skipped and why, and the last one
//! stays readable (`GET /api/workspaces/log`).

use std::collections::HashMap;
#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::state::AppState;
use crate::sys::Canonical;

/// Build output whose newest file is this old goes in the sweep: Settings → Disk's days.
pub fn idle(s: &crate::settings::Settings) -> Duration {
    Duration::from_secs(u64::from(s.build_output_days.max(1)) * 24 * 60 * 60)
}

/// A clone or worktree no file in has changed for this long goes in the sweep when Check says it is safe:
/// Settings → Disk's days.
pub fn clone_idle(s: &crate::settings::Settings) -> Duration {
    Duration::from_secs(u64::from(s.idle_clone_days.max(1)) * 24 * 60 * 60)
}

/// `idle` in whole days, as the reasons say it: "1 day", "3 days".
fn days(idle: Duration) -> String {
    days_text(idle.as_secs() / (24 * 60 * 60))
}

/// `n` days as Loft says it: "1 day", "3 days".
pub fn days_text(n: u64) -> String {
    match n {
        1 => "1 day".into(),
        n => format!("{n} days"),
    }
}
/// How deep in a workspace clones are looked for (`<workspace>/a/b/<clone>`).
const DEPTH: usize = 3;
/// How often the day's sweep runs.
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// How long after Loft starts the first daily sweep runs.
const FIRST_SWEEP: Duration = Duration::from_secs(10 * 60);
/// How long a measured size is reused: Settings and the delete dialog reload often, and a walk is slow.
const SIZE_FOR: Duration = Duration::from_secs(60);
/// The last run's log, in Loft's data folder next to its database: outside the agents' workspaces, not out of
/// their reach (they run as the same Mac user).
const LOG_FILE: &str = "clean-log.json";
/// Scratch entries with no closed ticket, and test output in `notes/`, go once unchanged this long.
const TEST_IDLE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// A `*.txt` in `notes/` this big is test output, not a report.
const BIG_TXT: u64 = 10_000_000;
/// Past this, a young `.cargo-build/`'s `incremental` caches ([`profiles`]) go. A Dev of a project of Loft's size keeps
/// 4.5 GB there (rustc keeps the last two sessions of each of its four builds), and must find it on its next ticket.
const INCREMENTAL_CAP: u64 = 6_000_000_000;
/// Past this, not counting those caches, a young `.cargo-build/`'s old `deps` files go until it's under.
const DEPS_CAP: u64 = 8_000_000_000;
/// A `deps/` file no build wrote for this long is old.
const DEPS_OLD: Duration = Duration::from_secs(24 * 60 * 60);

#[cfg(test)]
thread_local!(static FAKE_CAP: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) });
#[cfg(test)]
thread_local!(static FAKE_DEPS_CAP: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) });

fn deps_cap() -> u64 {
    #[cfg(test)]
    if let Some(c) = FAKE_DEPS_CAP.with(|c| c.get()) {
        return c;
    }
    DEPS_CAP
}

fn incremental_cap() -> u64 {
    #[cfg(test)]
    if let Some(c) = FAKE_CAP.with(|c| c.get()) {
        return c;
    }
    INCREMENTAL_CAP
}

/// A build folder the sweep would remove.
#[derive(Clone, Debug, Serialize)]
pub struct Folder {
    pub agent: String,
    pub path: PathBuf,
    /// Inside the agent's workspace, like `loft/backend/target`.
    pub rel: String,
    pub bytes: u64,
    /// Its newest file's change, what the age rule goes by.
    pub changed: DateTime<Local>,
    /// The shell command equivalent to its removal; Loft removes by path.
    pub command: String,
    /// When not empty, only these files in it go (and what each frees), not the folder.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<(PathBuf, u64)>,
    /// What [`apply`] reads again just before it removes the folder.
    #[serde(skip)]
    pub again: Again,
}

/// The rules a folder was planned by that [`apply`] checks again just before removing it, as planning did: the plan
/// is minutes old by then, and an agent may have written in it or a ticket reopened meanwhile.
#[derive(Clone, Copy, Debug, Default)]
pub struct Again {
    /// It goes only when its newest change, read now by this, is that old.
    /// The walk fails on anything it can't read: the folder then stays.
    pub idle: Option<(Duration, ChangedNow)>,
    /// A `scratch/<n>` entry: it stays while ticket `n` is open, goes a day after it closed, and 7 days after its
    /// last change when GitHub can't say.
    pub ticket: Option<u64>,
}

/// A walk, now, of when a folder last changed.
type ChangedNow = fn(&Path) -> std::io::Result<SystemTime>;

/// What a run leaves, and why.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Skip {
    pub agent: String,
    /// Inside the agent's workspace; empty for the whole workspace.
    pub rel: String,
    pub reason: String,
}

/// What the sweep would remove and what it would skip.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Plan {
    pub folders: Vec<Folder>,
    pub skipped: Vec<Skip>,
}

/// One thing Clean lists: a workspace's top-level item, or a folder inside a main clone.
#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub agent: String,
    pub path: PathBuf,
    /// Inside the agent's workspace, like `loft` or `loft/backend/target`.
    pub rel: String,
    pub name: String,
    /// "clone", "worktree", "build" (build output), "folder", "file", "symlink", "mockups" (a spec's mockups,
    /// whose `agent` is empty), "derived" (an entry of Xcode's DerivedData an agent's build made, outside its workspace)
    /// "device" (the agent's Simulator device, on the Mac: deleting it erases its data, and `path` is its folder),
    /// "transcripts" (the agent's sessions but its current one: `path` is its transcripts folder, which stays) or
    /// "other_loft" (another Loft's data folder on this machine, whose `agent` is empty: Clean all only, never ticked)
    /// or "loft_ci" (Loft CI's checkout of a project) or "ci_output" (the files a CI run kept), whose `agent` is empty:
    /// Clean all only, [`loft_ci_item`].
    pub kind: &'static str,
    pub bytes: u64,
    /// Its newest file's change.
    pub changed: DateTime<Local>,
    /// The shell command equivalent to its removal; Loft removes by path. Empty for `.git`, which never goes.
    pub command: String,
    /// Why it starts unticked, like "main clone of loft"; empty otherwise.
    pub label: String,
    /// Said under it, like what keeping a main clone costs; empty otherwise.
    pub note: String,
    /// What removing it risks, like "may contain unpushed work"; empty otherwise.
    pub warning: String,
    pub ticked: bool,
    /// Why it can't be ticked ("Working", "symlink", "git history: never deleted"); empty when it can.
    pub blocked: String,
    /// It opens up to its own folders (`GET /api/workspaces/clean/folders`).
    pub opens: bool,
    /// Locked until the client asks `POST /api/workspaces/clean/check` and it says safe. A client that doesn't
    /// leaves it locked.
    pub to_check: bool,
    /// Locked because the git check couldn't tell (state "unknown", like "Can't confirm 1 commit is pushed"), not
    /// because it found work to lose.
    pub doubt: bool,
    /// What the git check that locks it found deleting it would lose, for Clean's Delete anyway; None when no
    /// check locks it.
    pub loses: Option<crate::git_check::Loses>,
    /// The category of Settings → Disk it is in ([`category`]), which Clean filters by; empty for none.
    pub category: &'static str,
    /// A top-level folder with git repos in it: locked until the git check clears it.
    #[serde(skip)]
    holds_repos: bool,
}

/// `GET /api/workspaces/clean/preview` and `.../folders`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Listing {
    pub items: Vec<Item>,
    /// When the oldest size shown was measured (Clean's preview).
    pub measured_at: Option<DateTime<Local>>,
    /// Old sizes are being measured again: the preview asked again then shows the new ones.
    pub measuring: bool,
}

/// One removal: the folder and what it freed, or why it failed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Line {
    pub agent: String,
    pub path: PathBuf,
    pub rel: String,
    pub bytes: u64,
    pub error: Option<String>,
    #[serde(default)]
    pub command: String,
    /// What was done to `rel` when it isn't a removal of `path`, like "Shut down Simulator device" or "Deleted 21
    /// sessions from" (transcripts); empty for a removal.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub done: String,
    /// A Delete anyway from Clean: what it lost ("4 commits (fix/x, main), 1 stash"), or, with `error`, empty
    /// when it was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anyway: Option<String>,
}

/// A run's log: each removal as it happens, what was skipped, and the totals.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Log {
    pub at: Option<DateTime<Local>>,
    /// "Clean", "Clean all", "Daily sweep" or "Sweep before update".
    pub what: String,
    /// What to call it: "Cleaning Loft Tester…" while running, then "Cleaned Loft Tester", "Cleaned all agents"
    /// or "Daily sweep". Empty in a log saved before titles.
    #[serde(default)]
    pub title: String,
    pub running: bool,
    /// When it finished; None while it runs, and in a log saved before this.
    #[serde(default)]
    pub ended_at: Option<DateTime<Local>>,
    /// A sweep's, not a clean the user started: each has its own live log.
    #[serde(default)]
    pub sweep: bool,
    pub lines: Vec<Line>,
    pub skipped: Vec<Skip>,
    pub freed_bytes: u64,
    pub removed: usize,
    pub failed: usize,
    /// The tickets whose end it sweeps for; empty for any other run. Saved with it, never sent to clients.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tickets: Vec<Ended>,
}

/// A ticket that ended, as the Sweeps of its agents' workspaces carry it ([`ticket_ended`]).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ended {
    /// What tells it from every other ticket: `owner/repo#7`, or a local plan's Loft issue id.
    pub id: String,
    /// What the log calls it: `#7`, `owner/repo#7`, or a local plan's `"its title"`.
    pub tag: String,
}

/// By `id` alone: two projects can each have a `#7`.
impl PartialEq for Ended {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Log {
    /// This Sweep's log as Settings shows it: with what `before`, an earlier Sweep at the end of one of the same tickets,
    /// did in the workspaces of their other agents. It started when this Sweep did, so it counts as the last run's.
    fn after(&self, before: &Log) -> Log {
        let mut l = self.clone();
        l.tickets = before.tickets.clone();
        add_tickets(&mut l.tickets, &self.tickets);
        l.what = at_ticket_end(&l.tickets);
        l.title = if l.running { format!("{}…", l.what) } else { l.what.clone() };
        l.lines = [&before.lines[..], &self.lines].concat();
        // An agent swept twice skips the same things twice: said once.
        let new = self.skipped.iter().filter(|s| !before.skipped.contains(s));
        l.skipped = before.skipped.iter().chain(new).cloned().collect();
        l.freed_bytes += before.freed_bytes;
        l.removed += before.removed;
        l.failed += before.failed;
        l
    }

    /// Adds a removal, its path and `rel` on one line whatever the folder's name.
    fn push(&mut self, mut l: Line) {
        // Gone anyway: a sweep and a clean running side by side both had it, and the other removed it first.
        if l.error.is_some() && l.done.is_empty() && l.path.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            self.skipped.push(skip(&l.agent, &l.rel, "already removed"));
            return;
        }
        (l.path, l.rel) = (one_line(&l.path.to_string_lossy()).into(), one_line(&l.rel));
        if l.error.is_some() {
            self.failed += 1;
        } else if l.done != GC_DONE {
            self.removed += 1;
        }
        // A removal or trim that stopped partway freed what it removed before.
        self.freed_bytes += l.bytes;
        self.lines.push(l);
    }
}

/// Under this much free disk, Needs you says the disk is almost full.
pub const LOW_DISK: u64 = 20_000_000_000;
/// It keeps saying so until this much more is free: builds move free space by GBs, and an item that comes back is new.
pub const LOW_DISK_MARGIN: u64 = 2_000_000_000;

#[cfg(test)]
thread_local!(pub(crate) static FAKE_FREE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) });

/// Bytes free on the disk that holds `path` (or its nearest existing parent).
pub fn free_bytes(path: &Path) -> Option<u64> {
    #[cfg(test)]
    if let Some(f) = FAKE_FREE.with(|f| f.get()) {
        return Some(f);
    }
    #[cfg(unix)]
    {
        let dir = path.ancestors().find(|p| p.exists())?;
        let c = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
    }
    #[cfg(windows)]
    {
        let dir = path.ancestors().find(|p| p.exists())?;
        let wide = crate::sys::wide(dir.as_os_str());
        let mut free = 0u64;
        // SAFETY: a NUL-terminated path and an out pointer; the other two totals aren't asked for.
        let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(free)
    }
}

/// `GET /api/workspaces`: every agent's workspace size, whether it is busy (in a run, so Clean can't remove its
/// items), how many processes it left running and what its `notes/` + `scratch/` take as last measured, the disk's
/// free space, the size past which `notes/` + `scratch/` gets a warning, and what Loft keeps on disk by category
/// (`loft`, [`LoftDisk`]) with the total past which it gets one. The sizes are the last measured
/// (`measured_at`, the oldest's time): one walk of agent-local-storage the first time, then again in the background
/// once old (`measuring`).
pub async fn sizes(axum::extract::State(state): axum::extract::State<AppState>) -> crate::api::ApiResult<serde_json::Value> {
    let agents = state.db.list_agents()?;
    let storage = state.cfg.storage_dir.clone();
    let (running, notes): (Vec<String>, HashMap<String, u64>) = {
        let rt = state.rt.lock().unwrap();
        (rt.running.keys().cloned().collect(), rt.notes_bytes.clone())
    };
    let notes_warn = notes_warn(&state.settings.get());
    let dirs: Vec<(String, String)> = agents.iter().map(|a| (a.id.clone(), a.name.clone())).collect();
    let (dir, cache) = (state.settings.dir().to_path_buf(), crate::sccache::cache_dir(state.settings.dir()));
    let ((rows, free, sccache), shown) = tokio::task::spawn_blocking(move || {
        load_sizes(&dir);
        let ids: Vec<String> = dirs.iter().map(|(id, _)| id.clone()).collect();
        let live = crate::processes::live_processes(&storage, &ids);
        let root = storage.canonical().unwrap_or_else(|_| storage.clone());
        let r = shown(|| {
            measure_settings(&root);
            let rows: Vec<_> = dirs
                .into_iter()
                .map(|(id, name)| {
                    let busy = running.contains(&id);
                    let left = if busy { 0 } else { live.get(&id).map_or(0, Vec::len) };
                    let notes = notes.get(&id).copied().unwrap_or(0);
                    serde_json::json!({ "id": id, "name": name, "bytes": size(&root.join(&id)), "busy": busy, "processes": left, "notes_bytes": notes })
                })
                .collect();
            let sccache = serde_json::json!({ "installed": crate::sccache::installed().is_some(), "bytes": size(&cache), "limit_bytes": crate::sccache::LIMIT_BYTES });
            (rows, free_bytes(&storage), sccache)
        });
        save_sizes(&dir);
        r
    })
    .await
    .map_err(|e| crate::api::ApiError(axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let loft = total(&state).await;
    remeasure(&state, shown.stale);
    let measured_at = shown.oldest.map(DateTime::<Local>::from);
    let loft_warn = loft_warn(&state.settings.get());
    Ok(axum::Json(serde_json::json!({ "agents": rows, "free_bytes": free, "low_disk_bytes": LOW_DISK, "notes_warn_bytes": notes_warn, "loft": loft, "loft_warn_bytes": loft_warn, "sccache": sccache, "measured_at": measured_at, "measuring": MEASURING.load(Ordering::Relaxed) })))
}

/// Each agent's projects by id, main first.
pub(crate) fn projects(state: &AppState) -> HashMap<String, Vec<String>> {
    let agents = state.db.list_agents().unwrap_or_default();
    agents.into_iter().map(|a| (a.id, if a.projects.is_empty() { vec![a.project].into_iter().filter(|p| !p.is_empty()).collect() } else { a.projects })).collect()
}

/// Whether an agent is in a run. Asked again before each removal. What an idle agent left running doesn't lock
/// it: Clean lists those processes and the user can stop them.
fn busy_check(state: &AppState) -> impl Fn(&str) -> bool + '_ {
    move |id: &str| state.rt.lock().unwrap().running.contains_key(id)
}

#[derive(Deserialize)]
pub struct PreviewOpts {
    agent: Option<String>,
    /// `defer=1`: the client checks each clone itself (`POST /clean/check`), so the listing doesn't wait for git.
    defer: Option<String>,
}

/// `GET /api/workspaces/clean/preview[?agent=<id>]`: what Clean on that agent, or Clean all, lists, with the sizes last
/// measured: those of Disk's walk of agent-local-storage, measured again in the background once old.
pub async fn preview(axum::extract::State(state): axum::extract::State<AppState>, axum::extract::Query(q): axum::extract::Query<PreviewOpts>) -> axum::Json<Listing> {
    // An agent is a folder name: never a path, which would have the walk below measure any folder on the disk. And one
    // that exists, spelled as it is: another spelling would walk its folder again on a disk that ignores case.
    let unknown = |id: &str| !crate::api::is_plain_id(id) || !matches!(state.db.get_agent(id), Ok(Some(_)));
    if q.agent.as_deref().is_some_and(unknown) {
        return axum::Json(Listing::default());
    }
    let st = state.clone();
    let defer = q.defer.as_deref() == Some("1");
    let all = q.agent.is_none();
    let agent = q.agent.clone();
    let mine = q.agent.clone();
    let devices = crate::simulator::clean_devices(&state, q.agent.as_deref()).await;
    let (items, mut seen) = tokio::task::spawn_blocking(move || {
        load_sizes(st.settings.dir());
        let projects = projects(&st);
        let of = |id: &str| projects.get(id).cloned().unwrap_or_default();
        shown(|| {
            // One walk measures every item listed, in parallel.
            if let Ok(root) = st.cfg.storage_dir.canonical() {
                measure_settings(&q.agent.as_deref().map_or(root.clone(), |id| root.join(id)));
            }
            listing(&st.cfg.storage_dir, q.agent.as_deref(), &of, &busy_check(&st))
        })
    })
    .await
    .unwrap_or_default();
    let mut items = ticketed(&state, git_checked(&state, items, defer).await).await;
    let (st, only) = (state.clone(), agent);
    let (derived, s) = tokio::task::spawn_blocking(move || shown(|| derived_root(&st).map(|dir| derived_items(&dir, &st.cfg.storage_dir, only.as_deref(), &busy_check(&st))).unwrap_or_default())).await.unwrap_or_default();
    items.extend(derived);
    seen.add(s);
    let busy = busy_check(&state);
    items.extend(devices.iter().map(|(d, a)| device_item(d, a, busy(a))));
    let (st, only) = (state.clone(), mine);
    let transcripts = tokio::task::spawn_blocking(move || {
        let ids: Vec<String> = st.db.list_agents().unwrap_or_default().into_iter().map(|a| a.id).filter(|id| only.as_ref().is_none_or(|o| o == id)).collect();
        ids.iter().filter_map(|id| transcripts_item(&st, id, busy_check(&st)(id))).collect::<Vec<_>>()
    });
    items.extend(transcripts.await.unwrap_or_default());
    if all {
        let leftovers = crate::design::leftovers(&state).await;
        let (mockups, s) = tokio::task::spawn_blocking(move || shown(|| leftovers.into_iter().map(mockups_item).collect::<Vec<_>>())).await.unwrap_or_default();
        items.extend(mockups);
        seen.add(s);
        // Other Lofts' data, beside this Loft's: Clean all only, as no agent owns it.
        let found = lofts(&state);
        let (others, s) = tokio::task::spawn_blocking(move || shown(|| found.map(|(l, mine)| other_lofts(&l, &mine).into_iter().map(other_loft_item).collect::<Vec<_>>()).unwrap_or_default())).await.unwrap_or_default();
        items.extend(others);
        seen.add(s);
        let st = state.clone();
        let (checkouts, s) = tokio::task::spawn_blocking(move || shown(|| crate::loft_ci::clean_items(&st).into_iter().map(loft_ci_item).collect::<Vec<_>>())).await.unwrap_or_default();
        items.extend(checkouts);
        seen.add(s);
    }
    for i in &mut items {
        i.category = category(i);
    }
    let dir = state.settings.dir().to_path_buf();
    let _ = tokio::task::spawn_blocking(move || save_sizes(&dir)).await;
    remeasure(&state, seen.stale);
    axum::Json(Listing { items, measured_at: seen.oldest.map(DateTime::<Local>::from), measuring: MEASURING.load(Ordering::Relaxed) })
}

/// Xcode's DerivedData folder, when the Sweep and Clean may remove its entries ([`crate::derived_data::root`]): away
/// from the home folder, the projects folder, Loft's checkout and the agents' storage.
fn derived_root(st: &AppState) -> Option<PathBuf> {
    let home = dirs::home_dir();
    let real = |p: &Path| p.canonical().unwrap_or_else(|_| p.to_path_buf());
    let projects = [st.settings.boot().projects_dir.clone(), st.settings.get().projects_dir];
    // A projects folder that holds the home folder holds Xcode's folder by design: only the home rule applies then.
    let projects = projects.iter().filter(|p| !home.as_deref().is_some_and(|h| crate::sys::within(&real(h), &real(p))));
    let kept: Vec<&Path> = projects.map(PathBuf::as_path).chain([st.cfg.root.as_path(), st.cfg.storage_dir.as_path()]).collect();
    crate::derived_data::root(st.cfg.derived_data.as_deref()?, home.as_deref(), &kept)
}

/// What Clean shows for the DerivedData entries agents' builds made (or only `only`'s) in `dir`, from [`derived_root`]:
/// ticked, owned by their agent, locked while it works.
fn derived_items(dir: &Path, storage: &Path, only: Option<&str>, busy: &dyn Fn(&str) -> bool) -> Vec<Item> {
    let entries = crate::derived_data::entries(dir, storage).into_iter().filter(|e| only.is_none_or(|o| o == e.agent));
    entries
        .map(|e| {
            let mut i = item(&e.agent, e.rel(), e.path.clone());
            (i.kind, i.note) = ("derived", format!("Xcode's build data of {}", e.project));
            if busy(&e.agent) {
                (i.blocked, i.ticked) = ("Working".into(), false);
            }
            i
        })
        .collect()
}

/// What Clean shows for an agent's Simulator device `d` (from [`crate::simulator::clean_devices`]): unticked, its size
/// as simctl reports it, and locked while its agent works. Deleting it erases its data; the device stays.
fn device_item(d: &serde_json::Value, agent: &str, busy: bool) -> Item {
    let name = d["name"].as_str().unwrap_or_default().to_string();
    Item {
        agent: agent.into(),
        path: crate::simulator::device_path(d),
        rel: name.clone(),
        name,
        kind: "device",
        bytes: crate::simulator::device_bytes(d),
        changed: crate::simulator::device_changed(d).unwrap_or_else(Local::now),
        command: crate::simulator::erase_command(d),
        label: String::new(),
        note: "Erases its data; the device stays.".into(),
        warning: String::new(),
        ticked: false,
        blocked: if busy { "Working".into() } else { String::new() },
        opens: false,
        to_check: false,
        doubt: false,
        loses: None,
        category: "",
        holds_repos: false,
    }
}

/// Erases into `log` the agent's Simulator device at `path` the user ticked in Clean (of `only`, or all), unless
/// `devices`, read again now, doesn't make it an agent's, or its agent started working.
fn clean_device(st: &AppState, rt: &tokio::runtime::Handle, path: &Path, devices: &[(serde_json::Value, String)], only: Option<&str>, busy: &dyn Fn(&str) -> bool, log: &mut Log) {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match devices.iter().find(|(d, _)| crate::simulator::device_path(d) == path) {
        None => log.skipped.push(skip("", &name, "not an agent's Simulator device")),
        Some((d, a)) if only.is_some_and(|o| o != a) => log.skipped.push(skip(a, d["name"].as_str().unwrap_or_default(), "another agent's")),
        Some((d, a)) => {
            // A run waits for the mark to go, so its device isn't erased under it.
            let _removing = Removing::mark(a);
            if busy(a) {
                let rel = d["name"].as_str().unwrap_or_default().to_string();
                let line = Line { agent: a.clone(), path: path.to_path_buf(), rel, bytes: 0, error: Some("agent started working".into()), command: crate::simulator::erase_command(d), done: crate::simulator::ERASED.into(), anyway: None };
                log.push(line);
            } else if let Some(l) = rt.block_on(crate::simulator::erase(st, d, a)) {
                log.push(l);
            }
        }
    }
}

/// Agent `id`'s current session: the one its next message resumes, which the Sweep and Clean never delete.
fn current_session(st: &AppState, id: &str) -> Option<String> {
    st.db.get_agent(id).ok().flatten().and_then(|a| a.session_id)
}

/// The shell command equivalent to deleting `sessions` from transcripts folder `dir`.
fn transcripts_command(dir: &Path, sessions: &[crate::sessions::Stored]) -> String {
    let names: Vec<String> = sessions.iter().flat_map(|s| crate::sessions::files(dir, &s.id)).filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
    format!("cd {} && rm -rf {}", quoted(dir), names.join(" "))
}

/// `n` sessions, as Clean and the log say it.
fn sessions_text(n: usize) -> String {
    format!("{n} session{}", if n == 1 { "" } else { "s" })
}

/// What Clean shows for agent `id`'s transcripts: one row with the sessions but its current one, unticked, and locked
/// while it works; None when it has no other session. Blocking.
fn transcripts_item(st: &AppState, id: &str, busy: bool) -> Option<Item> {
    let dir = crate::sessions::of_agent(st, id);
    let current = current_session(st, id);
    let sessions = crate::sessions::stored(&dir, current.as_deref());
    let changed = sessions.iter().map(|s| s.changed).max()?;
    Some(Item {
        agent: id.into(),
        command: transcripts_command(&dir, &sessions),
        path: dir,
        rel: "transcripts".into(),
        name: "transcripts".into(),
        kind: "transcripts",
        bytes: sessions.iter().map(|s| s.bytes).sum(),
        changed: changed.into(),
        label: String::new(),
        note: format!("{}{}", sessions_text(sessions.len()), if current.is_some() { " · the current one stays" } else { "" }),
        warning: String::new(),
        ticked: false,
        blocked: if busy { "Working".into() } else { String::new() },
        opens: false,
        to_check: false,
        doubt: false,
        loses: None,
        category: "",
        holds_repos: false,
    })
}

/// Deletes into `log` agent `id`'s sessions `pick` chooses among those its transcripts hold but its current one,
/// both read now, unless it is working; adds nothing when `pick` chooses none. Blocking.
fn delete_transcripts(st: &AppState, id: &str, busy: &dyn Fn(&str) -> bool, pick: &dyn Fn(&crate::sessions::Stored) -> bool, log: &mut Log) {
    // A run waits for the mark to go, so its session isn't deleted under it, nor does it change meanwhile.
    let _removing = Removing::mark(id);
    let dir = crate::sessions::of_agent(st, id);
    let sessions: Vec<_> = crate::sessions::stored(&dir, current_session(st, id).as_deref()).into_iter().filter(|s| pick(s)).collect();
    if sessions.is_empty() {
        return;
    }
    let command = transcripts_command(&dir, &sessions);
    let line = |done: String, bytes: u64, error: Option<String>| Line { agent: id.into(), path: dir.clone(), rel: "transcripts".into(), bytes, error, command: command.clone(), done, anyway: None };
    if busy(id) {
        log.push(line(format!("Deleted 0 of {} from", sessions_text(sessions.len())), 0, Some("agent started working".into())));
        return;
    }
    let (mut gone, mut freed, mut error) = (0, 0, None);
    for s in &sessions {
        match crate::sessions::delete(&dir, &s.id) {
            Ok(()) => (gone, freed) = (gone + 1, freed + s.bytes),
            Err(e) => error = error.or(Some(e)),
        }
    }
    let done = if error.is_none() { format!("Deleted {} from", sessions_text(gone)) } else { format!("Deleted {gone} of {} from", sessions_text(sessions.len())) };
    log.push(line(done, freed, error));
}

/// Deletes into `log`, showing it after each agent, the sessions of each agent's transcripts no file of has changed
/// for `idle` as of `now`, but its current one; an agent in a run keeps all of its.
fn sweep_transcripts(st: &AppState, busy: &dyn Fn(&str) -> bool, now: SystemTime, idle: Duration, log: &mut Log, show: &dyn Fn(&Log)) {
    let old = |s: &crate::sessions::Stored| now.duration_since(s.changed).unwrap_or_default() >= idle;
    let mut ids: Vec<String> = st.db.list_agents().unwrap_or_default().into_iter().map(|a| a.id).collect();
    ids.sort();
    for id in ids {
        let dir = crate::sessions::of_agent(st, &id);
        let n = crate::sessions::stored(&dir, current_session(st, &id).as_deref()).iter().filter(|s| old(s)).count();
        if n == 0 {
            continue;
        }
        if busy(&id) {
            log.skipped.push(skip(&id, "transcripts", "agent is working"));
        } else {
            delete_transcripts(st, &id, busy, &old, log);
        }
        show(log);
    }
}

/// Removes into `log` a DerivedData entry of `dir` the user ticked in Clean (of `only`, or all), unless `entries`, read
/// again now, doesn't make it an agent's or its agent started working.
fn clean_derived(dir: &Path, path: PathBuf, entries: &[crate::derived_data::Entry], only: Option<&str>, busy: &dyn Fn(&str) -> bool, log: &mut Log) {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match entries.iter().find(|e| e.path == path) {
        None => log.skipped.push(skip("", &format!("DerivedData/{name}"), "not an agent's Xcode build data")),
        Some(e) if only.is_some_and(|o| o != e.agent) => log.skipped.push(skip(&e.agent, &e.rel(), "another agent's")),
        Some(e) => remove_derived(dir, e, busy, log),
    }
}

/// Removes a DerivedData entry an agent's build made into `log`, unless its agent is working now.
fn remove_derived(dir: &Path, e: &crate::derived_data::Entry, busy: &dyn Fn(&str) -> bool, log: &mut Log) {
    let (bytes, command) = (size(&e.path), rm_command(&e.path));
    let removing = Removing::mark(&e.agent);
    let (error, bytes) = if busy(&e.agent) { (Some("agent started working".into()), 0) } else { removed(remove(dir, &e.path), &e.path, bytes) };
    drop(removing);
    log.push(Line { agent: e.agent.clone(), path: e.path.clone(), rel: e.rel(), bytes, error, command, done: String::new(), anyway: None });
}

/// Removes into `log` the DerivedData entries of `dir` ([`derived_root`]) agents' builds made from clone `clone` of
/// agent `id`, which Clean just removed: they go with it.
fn derived_of_clone(dir: Option<&Path>, storage: &Path, id: &str, clone: &str, busy: &dyn Fn(&str) -> bool, log: &mut Log) {
    let Some(dir) = dir else { return };
    for e in crate::derived_data::entries(dir, storage).iter().filter(|e| e.agent == id && e.clone_name() == clone) {
        remove_derived(dir, e, busy, log);
    }
}

/// Removes into `log` the DerivedData entries of `dir` ([`derived_root`]) agents' builds made (or only `only`'s) whose
/// newest file is `idle` old as
/// of `now`, and whatever their age those whose clone is gone (removed, by this run too), unless their
/// agent is `busy`.
fn sweep_derived(dir: Option<&Path>, storage: &Path, only: Option<&str>, busy: &dyn Fn(&str) -> bool, now: SystemTime, idle: Duration, log: &mut Log, show: &dyn Fn(&Log)) {
    let Some(dir) = dir else { return };
    for e in crate::derived_data::entries(dir, storage).iter().filter(|e| only.is_none_or(|o| o == e.agent)) {
        if busy(&e.agent) {
            log.skipped.push(skip(&e.agent, &e.rel(), "agent is working"));
            continue;
        }
        // Its clone, not its project: a project the clone's current commit lacks is still the clone's.
        let gone = storage.join(&e.agent).join(e.clone_name()).symlink_metadata().is_err();
        let (_, changed) = measure(&e.path);
        if !gone && now.duration_since(changed).unwrap_or_default() < idle {
            log.skipped.push(skip(&e.agent, &e.rel(), &format!("younger than {}", days(idle))));
            continue;
        }
        remove_derived(dir, e, busy, log);
        show(log);
    }
}

/// What a git cleanup line says it did: "Cleaned up git in loft (367 MB)".
const GC_DONE: &str = "Cleaned up git in";

/// Cleans up git (`gc`, agent and clone name: [`crate::git_gc::gc`]) in every clone at the top of the workspace of an
/// agent out of a run, with one line in `log` each saying what it freed, or why it failed; a clone `gc` won't touch is
/// skipped with why. A worktree is its clone's to clean, and `notes/`, `uploads/` and `scratch/` hold no clone.
fn gc_clones(root: &Path, busy: &dyn Fn(&str) -> bool, gc: &dyn Fn(&str, &str) -> crate::git_gc::Gc, log: &mut Log, show: &dyn Fn(&Log)) {
    let mut ids: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().to_string()).collect();
    ids.sort();
    for id in ids.iter().filter(|id| !id.starts_with('.') && !id.contains(char::is_control)) {
        let mut clones: Vec<(String, PathBuf)> = subdirs(&root.join(id)).filter(|(name, dir)| !["notes", "uploads", "scratch"].contains(&name.as_str()) && dir.join(".git").symlink_metadata().is_ok_and(|m| m.is_dir())).collect();
        clones.sort();
        for (name, dir) in clones {
            // A run waits for the mark to go, so git isn't cleaned under it.
            let _removing = Removing::mark(id);
            if busy(id) {
                break;
            }
            let git = dir.join(".git");
            let before = du(&git).0;
            let error = match gc(id, &name) {
                crate::git_gc::Gc::Kept(why) => {
                    log.skipped.push(skip(id, &name, &format!("no git cleanup: {why}")));
                    show(log);
                    continue;
                }
                crate::git_gc::Gc::Failed(why) => Some(why),
                crate::git_gc::Gc::Done => None,
            };
            let bytes = before.saturating_sub(du(&git).0);
            log.push(Line { agent: id.clone(), command: format!("git -C {} gc", quoted(&dir)), path: dir, rel: name, bytes, error, done: GC_DONE.into(), anyway: None });
            show(log);
        }
    }
}

/// What Clean all shows for a spec mockups folder: ticked when its spec is closed, locked while it is open.
fn mockups_item(l: crate::design::Leftover) -> Item {
    let mut i = item("", format!("spec-mockups/{}", l.name), l.path);
    i.kind = "mockups";
    match l.kept {
        Some(why) => (i.blocked, i.ticked) = (why, false),
        None => (i.label, i.ticked) = (l.why, i.blocked.is_empty()),
    }
    i
}

/// Removes a spec mockups folder the user ticked in Clean all, or the sweep found left over, into `log`, unless
/// `leftovers`, read again now, keeps it.
fn clean_mockups(st: &AppState, path: PathBuf, leftovers: &[crate::design::Leftover], log: &mut Log) {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let rel = format!("spec-mockups/{name}");
    match leftovers.iter().find(|l| l.path == path) {
        None => log.skipped.push(skip("", &rel, "gone")),
        Some(crate::design::Leftover { kept: Some(why), .. }) => log.skipped.push(skip("", &rel, &format!("kept: {why}"))),
        Some(_) => {
            let bytes = size(&path);
            let command = rm_command(&path);
            let (error, bytes) = removed(crate::design::remove_folder(st, &path), &path, bytes);
            log.push(Line { agent: String::new(), path, rel, bytes, error, command, done: String::new(), anyway: None });
        }
    }
}

/// Removes the spec mockups folders `planned` found left over at the sweep's start, into `log`, showing it after
/// each; `now` reads them again first, once, as a spec may have reopened since.
fn sweep_mockups(st: &AppState, planned: &[crate::design::Leftover], now: impl FnOnce() -> Vec<crate::design::Leftover>, log: &mut Log, show: &dyn Fn(&Log)) {
    let now = if planned.iter().any(|l| l.kept.is_none()) { now() } else { vec![] };
    for l in planned {
        match &l.kept {
            Some(why) => log.skipped.push(skip("", &format!("spec-mockups/{}", l.name), why)),
            None => clean_mockups(st, l.path.clone(), &now, log),
        }
        show(log);
    }
}

/// What Clean says under another Loft's data folder.
const OTHER_LOFT_NOTE: &str = "Another Loft's data. It may still be in use and hold work.";
/// Why Clean all locks, and won't delete, another Loft's data folder whose Loft is running ([`crate::storage::in_use`]).
const IN_USE: &str = "in use by a running Loft";

/// The folder holding each Loft's data folder ([`crate::state::Config::lofts`]) and this Loft's own in it, both at their
/// real paths; None when this Loft's workspaces aren't in it (an older checkout's), so nothing beside them is another
/// Loft's.
fn lofts(st: &AppState) -> Option<(PathBuf, PathBuf)> {
    let lofts = st.cfg.lofts.as_deref()?.canonical().ok()?;
    let mine = st.cfg.storage_dir.canonical().ok()?.parent()?.to_path_buf();
    (mine.parent() == Some(lofts.as_path())).then_some((lofts, mine))
}

/// Why `path` isn't another Loft's data folder in `lofts`, beside this Loft's `mine`: one is a real folder right in
/// `lofts`, spelled as on disk, that holds a storage folder ([`crate::storage::NAME`]) and whose Loft isn't running
/// ([`IN_USE`]); never `mine`, the embedding models nor a symlink, which isn't followed.
fn not_other_loft(lofts: &Path, mine: &Path, path: &Path) -> Option<&'static str> {
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    if path.parent() != Some(lofts) || name.starts_with('.') || name.contains(char::is_control) {
        return Some("not another Loft's data");
    }
    let Ok(m) = path.symlink_metadata() else { return Some("no longer there") };
    if m.is_symlink() {
        return Some("symlink");
    }
    // A disk that ignores case finds `MODELS` and this Loft's folder spelled otherwise: compared as on disk.
    if path.canonical().ok().as_deref() != Some(path) {
        return Some("not the name on disk");
    }
    if path == mine {
        return Some("this Loft's data: never deleted");
    }
    if name == "models" {
        return Some("the embedding models: never deleted");
    }
    if !m.is_dir() || !path.join(crate::storage::NAME).symlink_metadata().is_ok_and(|s| s.is_dir()) {
        return Some("not another Loft's data");
    }
    if crate::storage::in_use(path) {
        return Some(IN_USE);
    }
    None
}

/// The data folders of the other Lofts on this machine, in `lofts` beside this Loft's `mine` ([`not_other_loft`]),
/// running ones too.
fn other_lofts(lofts: &Path, mine: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(lofts).into_iter().flatten().flatten().map(|e| e.path());
    let mut found: Vec<PathBuf> = entries.filter(|p| matches!(not_other_loft(lofts, mine, p), None | Some(IN_USE))).collect();
    found.sort();
    found
}

/// What Clean all shows for another Loft's data folder: owned by no agent, never ticked, with the warning that it may
/// still be in use; locked when its Loft is running. Blocking.
fn other_loft_item(path: PathBuf) -> Item {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let blocked = if crate::storage::in_use(&path) { IN_USE.into() } else { String::new() };
    let mut i = item("", name, path);
    (i.kind, i.note, i.warning, i.ticked, i.blocked) = ("other_loft", OTHER_LOFT_NOTE.into(), String::new(), false, blocked);
    i
}

/// Removes into `log` another Loft's data folder the user ticked in Clean all, unless, read again now, it isn't one.
/// The Sweep never does: a Loft can't know whether another one still uses its data. Blocking.
fn clean_other_loft(lofts: &Path, mine: &Path, path: PathBuf, log: &mut Log) {
    let rel = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(why) = not_other_loft(lofts, mine, &path) {
        log.skipped.push(skip("", &rel, why));
        return;
    }
    let (bytes, command) = (size(&path), rm_command(&path));
    let (error, bytes) = removed(remove(lofts, &path), &path, bytes);
    log.push(Line { agent: String::new(), path, rel, bytes, error, command, done: String::new(), anyway: None });
}

/// What Clean all shows for Loft CI's checkout of a project, or a CI run's CI output: owned by no agent, Disposable (ADR
/// 0013), so ticked unless a Delivery of its project is under way (the next CI run would only make it again), or the
/// ticket whose run it is is open; locked while a CI run uses it. Blocking.
fn loft_ci_item(l: crate::loft_ci::Listed) -> Item {
    let mut i = item("", crate::loft_ci::rel(&l.path), l.path.clone());
    let of = l.project.as_deref().map_or_else(|| "a project this Loft no longer has".to_string(), |p| p.to_string());
    i.warning = String::new();
    if l.path.parent().is_some_and(|p| p.ends_with("outputs")) {
        i.kind = "ci_output";
        i.name = format!("CI output of {of}");
        let of = l.run.map(|r| format!(" of commit {}", r.sha.chars().take(7).collect::<String>())).unwrap_or_default();
        i.note = format!("The files the CI run{of} built, kept for the reviewers. Once deleted, they build the app themselves.");
    } else {
        i.kind = "loft_ci";
        i.name = format!("Loft CI checkout of {of}");
        i.note = "Loft CI's own clone, where it runs the CI recipe. The next CI run makes it again.".into();
    }
    match (l.blocked, l.used_by) {
        (Some(why), _) => (i.blocked, i.ticked) = (why, false),
        (None, Some(what)) => (i.label, i.ticked) = (what, false),
        (None, None) => i.ticked = true,
    }
    i
}

/// Removes into `log` Loft CI's checkout, or a CI run's CI output, the user ticked in Clean all, unless a CI run uses it
/// now. Blocking.
fn clean_loft_ci(st: &AppState, rt: &tokio::runtime::Handle, path: PathBuf, log: &mut Log) {
    let rel = crate::loft_ci::rel(&path);
    let (bytes, command) = (size(&path), rm_command(&path));
    match rt.block_on(crate::loft_ci::remove_listed(st, &path, false)) {
        Ok(()) => log.push(Line { agent: String::new(), path, rel, bytes, error: None, command, done: String::new(), anyway: None }),
        Err(why) => log.skipped.push(skip("", &rel, &format!("kept: {why}"))),
    }
}

/// `items` with the git check run on each clone and worktree of an agent that isn't working, and on each top-level
/// folder that holds git repos: a safe one can be ticked, any other is locked with what the check found. With `defer`,
/// a clone or worktree isn't checked here, as there may be dozens and a check takes seconds: it comes back locked
/// ("Checking git…", `to_check`) for a client that asks `POST /api/workspaces/clean/check` for each and unlocks it
/// when safe. Any other client leaves it locked.
async fn git_checked(state: &AppState, items: Vec<Item>, defer: bool) -> Vec<Item> {
    let projects = projects(state);
    let storage = state.cfg.storage_dir.clone();
    let gate = std::sync::Arc::new(tokio::sync::Semaphore::new(crate::git_check::CHECKS_AT_ONCE));
    let mut set = tokio::task::JoinSet::new();
    let mut items = items;
    for (n, i) in items.iter_mut().enumerate() {
        let holding = i.holds_repos.then(|| i.rel.clone());
        if holding.is_none() && (!matches!(i.kind, "clone" | "worktree") || !i.blocked.is_empty()) {
            continue;
        }
        if defer && holding.is_none() {
            (i.blocked, i.ticked, i.to_check) = ("Checking git…".into(), false, true);
            continue;
        }
        let (storage, agent, name, projects, gate) = (storage.clone(), i.agent.clone(), i.name.clone(), projects.get(&i.agent).cloned().unwrap_or_default(), gate.clone());
        set.spawn(async move {
            let _turn = gate.acquire().await;
            let c = match holding.as_deref() {
                Some(rel) => crate::git_check::folder(&storage, &agent, rel).await,
                None => crate::git_check::run(&storage, &agent, &name, &projects).await,
            };
            (n, c)
        });
    }
    while let Some(Ok((n, c))) = set.join_next().await {
        let i = &mut items[n];
        i.warning.clear();
        if i.holds_repos && c.state == "safe" {
            (i.blocked, i.note, i.ticked) = (String::new(), c.lines.join(" · "), true);
        } else if c.state == "safe" {
            (i.label, i.note) = (String::new(), c.lines.join(" · "));
        } else {
            (i.blocked, i.note, i.ticked, i.loses, i.doubt) = (c.lines.join(" · "), String::new(), false, Some(c.loses), c.state == "unknown");
        }
    }
    items
}

#[derive(Deserialize)]
pub struct FoldersOpts {
    agent: String,
    rel: String,
}

/// `GET /api/workspaces/clean/folders?agent=<id>&rel=<loft/backend>`: the folders inside a main clone's `rel`.
pub async fn folders(axum::extract::State(state): axum::extract::State<AppState>, axum::extract::Query(q): axum::extract::Query<FoldersOpts>) -> crate::api::ApiResult<Listing> {
    let r = tokio::task::spawn_blocking(move || {
        let projects = projects(&state).remove(&q.agent).unwrap_or_default();
        let busy = busy_check(&state)(&q.agent);
        inside(&state.cfg.storage_dir, &q.agent, &q.rel, &projects, busy)
    })
    .await
    .unwrap_or_else(|_| Err("can't list it".into()));
    r.map(|items| axum::Json(Listing { items, ..Default::default() })).map_err(|e| crate::api::ApiError(axum::http::StatusCode::BAD_REQUEST, e))
}

#[derive(Deserialize)]
pub struct CleanBody {
    agent: Option<String>,
    /// The listed items the user ticked.
    paths: Vec<PathBuf>,
    /// The items the user chose to delete anyway, each with what its confirmation listed.
    #[serde(default)]
    anyway: Vec<Anyway>,
}

#[derive(Deserialize)]
pub struct Anyway {
    path: PathBuf,
    loses: crate::git_check::Loses,
}

/// `POST /api/workspaces/clean`: removes the items the user ticked in Clean (`agent`) or Clean all, each checked
/// again against the workspace as it is now, and answers the log.
pub async fn clean(axum::extract::State(state): axum::extract::State<AppState>, axum::Json(b): axum::Json<CleanBody>) -> axum::Json<Log> {
    let names: HashMap<String, String> = state.db.list_agents().unwrap_or_default().into_iter().map(|a| (a.id, a.name)).collect();
    let (what, running, done) = match &b.agent {
        Some(id) => {
            let n = names.get(id).cloned().unwrap_or_else(|| format!("deleted agent {}", id.chars().take(8).collect::<String>()));
            ("Clean", format!("Cleaning {n}…"), format!("Cleaned {n}"))
        }
        None => ("Clean all", "Cleaning all agents…".into(), "Cleaned all agents".into()),
    };
    let st = state.clone();
    let rt = tokio::runtime::Handle::current();
    let log = tokio::task::spawn_blocking(move || {
        load_sizes(st.settings.dir());
        // Not RUNNING: a sweep can take hours, and the user's clean doesn't wait for it. Each removal is checked
        // again just before it, so the two removing side by side only ever remove what each would alone. Held here,
        // where the work runs: a client that goes away drops the request, not the clean.
        let _one = CLEANING.blocking_lock();
        let storage = &st.cfg.storage_dir;
        let root = storage.canonical().unwrap_or_default();
        let projects = projects(&st);
        let mains = |id: &str| main_clones(&root.join(id), projects.get(id).map(Vec::as_slice).unwrap_or_default());
        let busy = busy_check(&st);
        let mut log = Log { at: Some(Local::now()), what: what.into(), title: running, running: true, ..Default::default() };
        show(&st, &log);
        // Saved as running too: after a restart in the middle, it reads as stopped, not as the run before.
        save(&st, &log);
        // Spec mockups, read once, if any was ticked: Clean all lists them, Clean of one agent doesn't.
        let mut leftovers: Option<Vec<crate::design::Leftover>> = None;
        let derived = derived_root(&st);
        // The agents' DerivedData entries, read once, if any was ticked, and again after a clone took its own.
        let mut entries: Option<Vec<crate::derived_data::Entry>> = None;
        // The agents' Simulator devices, listed once, if any was ticked.
        let mut devices: Option<Vec<(serde_json::Value, String)>> = None;
        // Each agent's transcripts folder, and the agent: only those of this Loft's agents can be deleted from.
        let transcripts: HashMap<PathBuf, String> = names.keys().map(|id| (crate::sessions::of_agent(&st, id), id.clone())).collect();
        // Where the Lofts' data folders are: a path right in it is another Loft's, or refused.
        let lofts = lofts(&st);
        for path in b.paths {
            if let Some((lofts, mine)) = lofts.as_ref().filter(|(l, _)| path.parent() == Some(l.as_path())) {
                if b.agent.is_some() {
                    log.skipped.push(skip("", &path.file_name().unwrap_or_default().to_string_lossy(), "not in this agent's workspace"));
                } else {
                    clean_other_loft(lofts, mine, path, &mut log);
                }
                show(&st, &log);
                continue;
            }
            if let Some(id) = transcripts.get(&path) {
                if b.agent.as_ref().is_some_and(|a| a != id) {
                    log.skipped.push(skip(id, "transcripts", "another agent's"));
                } else {
                    delete_transcripts(&st, id, &busy, &|_| true, &mut log);
                }
                show(&st, &log);
                continue;
            }
            if crate::simulator::may_be_agent_device(&st, &path) {
                let d = devices.get_or_insert_with(|| rt.block_on(crate::simulator::clean_devices(&st, None)));
                clean_device(&st, &rt, &path, d, b.agent.as_deref(), &busy, &mut log);
                show(&st, &log);
                continue;
            }
            if let Some(dir) = derived.as_deref().filter(|d| crate::derived_data::is_entry(Some(d), &path)) {
                // One that went with its clone, ticked too, already has its line.
                if log.lines.iter().any(|l| l.path == path) {
                    continue;
                }
                let e = entries.get_or_insert_with(|| crate::derived_data::entries(dir, storage));
                clean_derived(dir, path, e, b.agent.as_deref(), &busy, &mut log);
                show(&st, &log);
                continue;
            }
            if crate::loft_ci::is_listed(&st, &path) {
                if b.agent.is_some() {
                    log.skipped.push(skip("", &crate::loft_ci::rel(&path), "not in this agent's workspace"));
                } else {
                    clean_loft_ci(&st, &rt, path, &mut log);
                }
                show(&st, &log);
                continue;
            }
            if crate::design::is_mockups(&st, &path) {
                if b.agent.is_some() {
                    log.skipped.push(skip("", &format!("spec-mockups/{}", path.file_name().unwrap_or_default().to_string_lossy()), "not in this agent's workspace"));
                } else {
                    let l = leftovers.get_or_insert_with(|| rt.block_on(crate::design::leftovers(&st)));
                    clean_mockups(&st, path, l, &mut log);
                }
                show(&st, &log);
                continue;
            }
            match check(&root, &path, &mains) {
                Err(reason) => {
                    let (agent, rel) = split(&root, &path);
                    log.skipped.push(skip(&agent, &rel, reason));
                }
                Ok((id, _)) if b.agent.as_ref().is_some_and(|a| *a != id) => log.skipped.push(skip(&id, "", "another agent's")),
                Ok((id, rel)) => {
                    // A clone, or a top-level folder with repos in it, goes only when the git check, run again now,
                    // says it is safe. A scratch entry is Disposable: no git check, whatever it holds.
                    let scratch = rel.strip_prefix("scratch/").is_some_and(|e| !e.contains('/'));
                    let c = if scratch {
                        None
                    } else if !rel.contains('/') && path.join(".git").symlink_metadata().is_ok() {
                        Some(rt.block_on(crate::git_check::run(storage, &id, &rel, projects.get(&id).map(Vec::as_slice).unwrap_or_default())))
                    } else if !rel.contains('/') && holds_git(&path) {
                        Some(rt.block_on(crate::git_check::folder(storage, &id, &rel)))
                    } else if holds_git(&path) {
                        // A build folder ticked inside a clone (`loft/.venv`), checked as the sweep checks it.
                        Some(rt.block_on(crate::git_check::build_folder(storage, &path, &rel)))
                    } else {
                        None
                    };
                    // Delete anyway: it goes only when the check finds nothing the user's confirmation didn't list.
                    let mut anyway = None;
                    if let Some(c) = c.filter(|c| c.state != "safe") {
                        let Some(a) = b.anyway.iter().find(|a| a.path == path) else {
                            log.skipped.push(skip(&id, &rel, &format!("kept: {}", c.lines.join(" · "))));
                            show(&st, &log);
                            continue;
                        };
                        let new = c.loses.news(&a.loses);
                        if !new.is_empty() {
                            let error = format!("the Check now finds {}, which you didn't confirm. Look at it in Clean and delete anyway again.", new.found());
                            log.push(Line { agent: id.clone(), command: String::new(), path, rel, bytes: 0, error: Some(error), done: String::new(), anyway: Some(String::new()) });
                            show(&st, &log);
                            continue;
                        }
                        anyway = Some(c.loses.lost());
                    }
                    let clone = !rel.contains('/') && path.join(".git").symlink_metadata().is_ok();
                    let bytes = size(&path);
                    let command = rm_command(&path);
                    let removing = Removing::mark(&id);
                    let (error, bytes) = if busy(&id) { (Some("agent started working".into()), 0) } else { removed(remove_item(&root, &path), &path, bytes) };
                    drop(removing);
                    // A clone's DerivedData entries go with it.
                    let clone = clone && error.is_none();
                    log.push(Line { agent: id.clone(), path, rel: rel.clone(), bytes, error, command, done: String::new(), anyway });
                    if clone {
                        derived_of_clone(derived.as_deref(), storage, &id, &rel, &busy, &mut log);
                        entries = None;
                    }
                }
            }
            show(&st, &log);
        }
        log.running = false;
        log.ended_at = Some(Local::now());
        log.title = done;
        show(&st, &log);
        save(&st, &log);
        measure_notes(&st);
        forget_removed(&st, &log);
        log
    })
    .await
    .unwrap_or_default();
    ended_removing(&state);
    axum::Json(log)
}

/// Takes what `log` removed out of the measured sizes, and saves them. Blocking.
fn forget_removed(state: &AppState, log: &Log) {
    for l in log.lines.iter().filter(|l| l.error.is_none()) {
        forget(&l.path, l.bytes);
    }
    save_sizes(state.settings.dir());
}

/// The log Settings shows, live.
fn show(st: &AppState, log: &Log) {
    st.rt.lock().unwrap().clean = log.clone();
}

/// A sweep's log, live, in its own slot: the user's clean and a sweep running side by side keep their own.
fn show_sweep(st: &AppState, log: Log) {
    st.rt.lock().unwrap().sweep = log;
}

fn save(st: &AppState, log: &Log) {
    // Through a file of its own and a rename: two runs ending at once can't leave a broken log.
    let tmp = st.settings.dir().join(format!("{LOG_FILE}.{}.tmp", if log.sweep { "sweep" } else { "clean" }));
    if let Err(e) = serde_json::to_vec(log).map_err(std::io::Error::other).and_then(|b| std::fs::write(&tmp, b)).and_then(|()| std::fs::rename(&tmp, st.settings.dir().join(LOG_FILE))) {
        tracing::warn!("sweep: can't save the log: {e}");
    }
    // Where it was kept before, which agents can write.
    let _ = std::fs::remove_file(st.cfg.storage_dir.join(".clean-log.json"));
}

#[derive(Default, Deserialize)]
pub struct LogOpts {
    /// `sweep=true`: the sweep's log; `false`: the user's clean's. Without: the user's clean while it runs, else the
    /// one that started last.
    sweep: Option<bool>,
}

/// `GET /api/workspaces/log`: the running or last run's log, kept across restarts.
pub async fn log(axum::extract::State(state): axum::extract::State<AppState>, axum::extract::Query(q): axum::extract::Query<LogOpts>) -> axum::Json<Log> {
    let (clean, sweep) = {
        let rt = state.rt.lock().unwrap();
        (rt.clean.clone(), rt.sweep.clone())
    };
    // Going on is the lock held, not the flag: a run that panicked leaves its flag set.
    let (cleaning, sweeping) = (CLEANING.try_lock().is_err(), RUNNING.try_lock().is_err());
    let mut l = match q.sweep {
        Some(true) => sweep,
        Some(false) => clean,
        // A run going on first: a finished clean newer than a sweep still running doesn't hide it.
        None if clean.running && cleaning => clean,
        None if sweep.running && sweeping => sweep,
        None if clean.at >= sweep.at => clean,
        None => sweep,
    };
    if l.at.is_none() {
        let saved = saved_log(&state).await;
        if q.sweep.is_none_or(|s| s == saved.sweep) {
            l = saved;
        }
    }
    // Says running, but no sweep or clean is: Loft restarted in the middle of it, or it panicked.
    let busy = if l.sweep { sweeping } else { cleaning };
    if l.running && !busy {
        l.running = false;
        l.title = format!("{} stopped", l.what);
    }
    l.tickets.clear();
    axum::Json(l)
}

/// The log saved last, a clean's or a sweep's.
async fn saved_log(state: &AppState) -> Log {
    let file = state.settings.dir().join(LOG_FILE);
    tokio::fs::read(file).await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The last sweep's log, read back after a restart, when it is of the end of one of `tickets`: the Sweep about to run
/// for them goes on with it ([`Log::after`]). None when that Sweep starts a new log.
async fn goes_on(state: &AppState, tickets: &[Ended]) -> Option<Log> {
    let mut last = state.rt.lock().unwrap().sweep.clone();
    if last.at.is_none() {
        last = saved_log(state).await;
    }
    last.tickets.iter().any(|t| tickets.contains(t)).then_some(last)
}

/// One sweep at a time.
/// When both are taken (an update's restart), RUNNING first, then CLEANING: the long wait, for a sweep, holds
/// nothing, so the user's cleans go on meanwhile; nothing that holds CLEANING waits for RUNNING.
pub static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// One clean at a time, alongside a sweep. An update's restart waits for it (updater.rs).
pub static CLEANING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Removes the build output untouched for Settings → Disk's days from every workspace but those of agents in a run,
/// or just from `only`'s, and the clones and worktrees untouched for its clone days that Check finds safe; without
/// `only`, the mockups of closed specs too. At the end of tickets (`ticket_end`, those the Delivery
/// closed), the Build cache of the agents whose role [`drops_build_cache`] goes too, whatever its age, and so do those
/// tickets' `scratch/` entries. The daily one ([`DAILY`], of all agents) also cleans up git in the clones, erases
/// unused Simulator devices and deletes agents' sessions untouched for the transcript days ([`sweep_transcripts`]). With
/// `what`, the run's log is the one Settings shows, live and saved; without, it is only returned. At the end of tickets
/// Settings shows it with the last sweep's log, when that one was for one of them ([`goes_on`]); what is returned is
/// always this run's alone.
pub async fn run(state: &AppState, what: Option<&str>, only: Option<&str>, ticket_end: Option<&[Ended]>) -> Log {
    let _one = RUNNING.lock().await;
    let (idle, clone_idle) = (idle(&state.settings.get()), clone_idle(&state.settings.get()));
    let transcripts_idle = Duration::from_secs(u64::from(state.settings.get().transcript_days.max(1)) * 24 * 60 * 60);
    let reviewers: Vec<String> = match ticket_end {
        Some(_) => state.db.list_agents().unwrap_or_default().into_iter().filter(|a| drops_build_cache(&a.role)).map(|a| a.id).collect(),
        None => vec![],
    };
    let tickets = ticket_end.unwrap_or_default().to_vec();
    let ended: Vec<u64> = tickets.iter().filter_map(|t| tag_number(&t.tag)).collect();
    // Read with RUNNING held: no other sweep replaces it before this one shows its own.
    let before = goes_on(state, &tickets).await;
    // Spec mockups belong to no workspace: a sweep of them all removes the closed specs'.
    let leftovers = if only.is_none() { crate::design::leftovers(state).await } else { vec![] };
    let (st, only, what) = (state.clone(), only.map(str::to_string), what.unwrap_or_default().to_string());
    let rt = tokio::runtime::Handle::current();
    let log = tokio::task::spawn_blocking(move || {
        load_sizes(st.settings.dir());
        let _anew = Anew::start();
        let storage = &st.cfg.storage_dir;
        // Asked again before each removal, so a run that starts mid-sweep keeps its build output.
        let busy = busy_check(&st);
        let p = plan(storage, only.as_deref(), &busy, SystemTime::now(), idle, &|id| reviewers.iter().any(|r| r == id));
        let mut p = untracked(&rt, p);
        let repos = std::cell::RefCell::new(HashMap::new());
        let ticket_of = |id: &str, n: u64| {
            let repo = repos.borrow_mut().entry(id.to_string()).or_insert_with(|| rt.block_on(main_repo(&st, id))).clone();
            repo.map_or(Ticket::Unknown, |r| rt.block_on(ticket(&st, &r, n)))
        };
        let projects = projects(&st);
        plan_scratch(storage, only.as_deref(), &busy, SystemTime::now(), &ticket_of, &ended, &mut p);
        plan_clones(storage, only.as_deref(), &busy, SystemTime::now(), clone_idle, &mut p);
        let clone_git = |id: &str, rel: &str| rt.block_on(crate::git_check::for_sweep(storage, id, rel, projects.get(id).map(Vec::as_slice).unwrap_or_default()));
        let what = what.as_str();
        let mut log = Log { at: Some(Local::now()), what: what.into(), title: format!("{what}…"), running: true, sweep: true, skipped: p.skipped, tickets, ..Default::default() };
        let shown = |log: &Log| before.as_ref().map_or_else(|| log.clone(), |b| log.after(b));
        let show = |log: &Log| {
            if !what.is_empty() {
                show_sweep(&st, shown(log));
            }
        };
        show(&log);
        // Saved as running too: after a restart in the middle, it reads as stopped, not as the run before.
        if !what.is_empty() {
            save(&st, &shown(&log));
        }
        let root = storage.canonical().unwrap_or_default();
        let build_git = |path: &Path, rel: &str| rt.block_on(crate::git_check::build_folder(&root, path, rel));
        apply(&root, p.folders, &busy, SystemTime::now(), &ticket_of, &build_git, &clone_git, &mut log, &show);
        // After the idle clones: one that went needs no cleanup.
        if what == DAILY && only.is_none() {
            let git_gc = |id: &str, rel: &str| rt.block_on(crate::git_gc::gc(&root, id, rel, crate::git_gc::TIMEOUT));
            gc_clones(&root, &busy, &git_gc, &mut log, &show);
            // Agents' Simulator devices unused for the clone days: their data is Disposable.
            for l in rt.block_on(crate::simulator::erase_unused(&st, clone_idle, chrono::Utc::now())) {
                log.push(l);
                show(&log);
            }
            sweep_transcripts(&st, &busy, SystemTime::now(), transcripts_idle, &mut log, &show);
        }
        // After the clones: a removed clone's entries go with it.
        sweep_derived(derived_root(&st).as_deref(), storage, only.as_deref(), &busy, SystemTime::now(), idle, &mut log, &show);
        sweep_mockups(&st, &leftovers, || rt.block_on(crate::design::leftovers(&st)), &mut log, &show);
        // Loft CI's checkouts no Delivery uses (never one during a Delivery), the CI outputs no open ticket has, and its CI
        // runs' logs over a week old.
        if only.is_none() {
            let (lines, skipped) = rt.block_on(crate::loft_ci::sweep(&st, chrono::Utc::now()));
            log.skipped.extend(skipped);
            for l in lines {
                log.push(l);
                show(&log);
            }
        }
        log.running = false;
        log.ended_at = Some(Local::now());
        log.title = what.into();
        show(&log);
        if !what.is_empty() {
            save(&st, &shown(&log));
        }
        measure_notes(&st);
        forget_removed(&st, &log);
        log
    })
    .await
    .unwrap_or_default();
    tracing::info!("sweep freed {} bytes in {} folders, {} failed", log.freed_bytes, log.removed, log.failed);
    ended_removing(state);
    log
}

/// Saves `lines` as a run of its own (`what`, like "Simulator cleanup"), the log Settings shows, after any clean in
/// progress: it goes in the clean's slot and file, so it waits for that clean's lock, not a sweep's.
pub async fn record(state: &AppState, what: &'static str, lines: Vec<Line>) {
    let _one = CLEANING.lock().await;
    let mut log = Log { at: Some(Local::now()), ended_at: Some(Local::now()), what: what.into(), title: what.into(), ..Default::default() };
    for l in lines {
        log.push(l);
    }
    show(state, &log);
    save(state, &log);
}

/// The day's sweep, the first `FIRST_SWEEP` after Loft starts: not while the runs Loft resumes are starting.
pub async fn scheduler(state: AppState) {
    let mut tick = daily();
    loop {
        tick.tick().await;
        crate::updater::sweep_set_aside();
        run(&state, Some(DAILY), None, None).await;
    }
}

/// The daily sweep's log name: only it cleans up git in the clones ([`gc_clones`]).
pub const DAILY: &str = "Daily sweep";

/// The day's sweep's ticks, the first `FIRST_SWEEP` from now.
fn daily() -> tokio::time::Interval {
    tokio::time::interval_at(tokio::time::Instant::now() + FIRST_SWEEP, EVERY)
}

/// Bytes past which `notes/` + `scratch/` gets Needs you's warning: Settings → Disk's megabytes.
pub fn notes_warn(s: &crate::settings::Settings) -> u64 {
    u64::from(s.notes_warn_mb) * 1_000_000
}

/// Bytes past which Loft's total gets Needs you's warning: Settings → Disk's gigabytes.
pub fn loft_warn(s: &crate::settings::Settings) -> u64 {
    u64::from(s.loft_warn_gb) * 1_000_000_000
}

/// Settings → Disk's categories of what Loft keeps on disk, in the order a tie keeps: the agents' Simulator devices
/// (the Mac only), clones and worktrees, `scratch/`, transcripts, the embedding models, other Lofts' data, Xcode's
/// DerivedData of agents' builds (the Mac only), build output, Loft CI's checkouts and CI outputs, and `notes/` with `uploads/`.
pub const CATEGORIES: [&str; 10] = ["devices", "clones", "scratch", "transcripts", "models", "other_lofts", "derived", "build", "loft_ci", "notes"];

/// What Loft keeps on disk: each category's bytes, biggest first, which add up to `total_bytes`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LoftDisk {
    pub total_bytes: u64,
    pub categories: Vec<Category>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Category {
    pub key: &'static str,
    pub bytes: u64,
}

/// A category's name, as Settings → Disk and Needs you say it.
pub fn category_name(key: &str) -> &'static str {
    match key {
        "devices" => "Simulator devices",
        "clones" => "Clones",
        "scratch" => "scratch/",
        "transcripts" => "Transcripts",
        "models" => "Models",
        "other_lofts" => "Other Lofts' data",
        "derived" => "DerivedData",
        "build" => "Build output",
        "loft_ci" => "Loft CI",
        "notes" => "notes/ and uploads",
        _ => "",
    }
}

/// The category of Settings → Disk Clean's row `i` is in, which Clean filters by (`?category=`): "" for a spec's
/// mockups and for a file or folder at a workspace's top that is none of these (`.cargo`). A folder holding repos is a
/// clone's; build output below a workspace's top is build output, but in `notes/` or `scratch/` it is theirs.
pub(crate) fn category(i: &Item) -> &'static str {
    match i.kind {
        "device" => "devices",
        "transcripts" => "transcripts",
        "derived" => "derived",
        "other_loft" => "other_lofts",
        "loft_ci" | "ci_output" => "loft_ci",
        "mockups" => "",
        _ if i.rel.starts_with("scratch/") => "scratch",
        "clone" | "worktree" => "clones",
        _ if i.rel == "notes" || i.rel.starts_with("notes/") || i.rel == "uploads" => "notes",
        "build" => "build",
        "folder" if i.holds_repos => "clones",
        _ => "",
    }
}

/// Of a row Clean all lists below a workspace's top (build output in a folder, test output in `notes/`), the
/// top-level row of the same workspace it is in, whose size counts it already; None for any other row.
fn counted_in<'a>(items: &'a [Item], i: &Item) -> Option<&'a Item> {
    let in_workspace = matches!(i.kind, "clone" | "worktree" | "build" | "folder" | "file" | "symlink");
    if !in_workspace || i.rel.starts_with("scratch/") {
        return None;
    }
    let (top, _) = i.rel.split_once('/')?;
    items.iter().find(|p| p.agent == i.agent && p.rel == top)
}

/// Loft's total by category from what Clean all lists (`items`) and the embedding models' `models` bytes: a row below
/// a workspace's top moves its bytes out of its top-level row's category into its own, so nothing counts twice. The
/// Simulator devices' category is there only with `devices`, DerivedData's only with `derived`: on the Mac.
pub(crate) fn totals(items: &[Item], models: u64, devices: bool, derived: bool) -> LoftDisk {
    let on = |k: &str| (devices || k != "devices") && (derived || k != "derived");
    let mut by: Vec<(&'static str, u64)> = CATEGORIES.into_iter().filter(|k| on(k)).map(|k| (k, 0)).collect();
    let mut add = |key: &str, bytes: i128| {
        if let Some((_, b)) = by.iter_mut().find(|(k, _)| *k == key) {
            *b = (*b as i128 + bytes).max(0) as u64;
        }
    };
    add("models", i128::from(models));
    for i in items {
        let key = category(i);
        match counted_in(items, i) {
            None => add(key, i128::from(i.bytes)),
            Some(top) if category(top) == key => {}
            Some(top) => {
                add(category(top), -i128::from(i.bytes));
                add(key, i128::from(i.bytes));
            }
        }
    }
    // Biggest first; a tie keeps CATEGORIES' order (a stable sort).
    by.sort_by_key(|c| std::cmp::Reverse(c.1));
    LoftDisk { total_bytes: by.iter().map(|(_, b)| b).sum(), categories: by.into_iter().map(|(key, bytes)| Category { key, bytes }).collect() }
}

/// What Loft keeps on disk now, by category: everything Clean all lists (without the git check or GitHub, which don't
/// change a size) and the embedding models, each with its last measure ([`shown`]).
async fn loft_disk(state: &AppState) -> (LoftDisk, Shown) {
    let devices = crate::simulator::clean_devices(state, None).await;
    let st = state.clone();
    tokio::task::spawn_blocking(move || {
        load_sizes(st.settings.dir());
        let projects = projects(&st);
        let of = |id: &str| projects.get(id).cloned().unwrap_or_default();
        // Who works changes what can be ticked, never a size.
        let idle = |_: &str| false;
        shown(|| {
            let mut items = listing(&st.cfg.storage_dir, None, &of, &idle);
            if let Some(dir) = derived_root(&st) {
                items.extend(derived_items(&dir, &st.cfg.storage_dir, None, &idle));
            }
            items.extend(devices.iter().map(|(d, a)| device_item(d, a, false)));
            items.extend(st.db.list_agents().unwrap_or_default().iter().filter_map(|a| transcripts_item(&st, &a.id, false)));
            if let Some((l, mine)) = lofts(&st) {
                items.extend(other_lofts(&l, &mine).into_iter().map(other_loft_item));
            }
            items.extend(crate::loft_ci::clean_items(&st).into_iter().map(loft_ci_item));
            let models = st.cfg.lofts.as_ref().map_or(0, |l| size(&l.join("models")));
            totals(&items, models, st.cfg.simulator, st.cfg.derived_data.is_some())
        })
    })
    .await
    .unwrap_or_default()
}

/// Keeps `d` for Needs you; back under the warning, a dismissed `loft_big` is forgotten, so when the total passes it
/// again, it shows again.
fn keep_total(state: &AppState, d: LoftDisk) {
    if d.total_bytes <= loft_warn(&state.settings.get()) {
        let _ = state.db.undismiss_needs_you(crate::needs_you::LOFT_BIG);
    }
    state.rt.lock().unwrap().loft_disk = Some(d);
}

/// After a clean or a sweep: the total kept is older than what it removed, so `GET /api/workspaces` waits for a new one
/// ([`total`]); one is measured now.
fn ended_removing(state: &AppState) {
    state.rt.lock().unwrap().removals += 1;
    tokio::spawn(measure_total(state.clone()));
}

/// Measures Loft's total by category into the runtime state Needs you's warning reads: when Loft starts and after each
/// sweep or clean, and in the background each time `GET /api/workspaces` answers. Old sizes are measured again in the
/// background.
pub async fn measure_total(state: AppState) {
    let removals = state.rt.lock().unwrap().removals;
    let (d, seen) = loft_disk(&state).await;
    keep_total(&state, d);
    {
        let mut rt = state.rt.lock().unwrap();
        rt.total_after = rt.total_after.max(removals);
    }
    let dir = state.settings.dir().to_path_buf();
    let _ = tokio::task::spawn_blocking(move || save_sizes(&dir)).await;
    remeasure(&state, seen.stale);
}

/// `GET /api/workspaces`' total: the last measured ([`measure_total`]), measured again in the background, so the page
/// doesn't wait on Clean's listing. It waits for a measure only before the first one ends and after a clean or a sweep
/// ended since the last one began: the page reloads right after one, and would show what it removed.
async fn total(state: &AppState) -> LoftDisk {
    let last = {
        let mut rt = state.rt.lock().unwrap();
        let fresh = rt.total_after >= rt.removals;
        let last = rt.loft_disk.clone().filter(|_| fresh);
        if last.is_some() && !rt.totaling {
            rt.totaling = true;
            // Made before the task, so a task dropped before it runs frees the slot too.
            let done = Totaling(state.clone());
            tokio::spawn(async move {
                let st = done.0.clone();
                let _done = done;
                measure_total(st).await;
            });
        }
        last
    };
    if let Some(d) = last {
        return d;
    }
    measure_total(state.clone()).await;
    state.rt.lock().unwrap().loft_disk.clone().unwrap_or_default()
}

/// Frees the one slot `GET /api/workspaces` measures Loft's total again in ([`total`]) when dropped: after the measure,
/// a panic, or a task never run.
struct Totaling(AppState);

impl Drop for Totaling {
    fn drop(&mut self) {
        self.0.rt.lock().unwrap_or_else(|e| e.into_inner()).totaling = false;
    }
}

/// Measures what `notes/` and `scratch/` take together in each agent's workspace, symlinks not followed, into the
/// runtime state Needs you's warning and `GET /api/workspaces` read. Blocking.
pub fn measure_notes(state: &AppState) {
    let agents = state.db.list_agents().unwrap_or_default();
    let sizes: HashMap<String, u64> = agents
        .into_iter()
        .map(|a| {
            let bytes = notes_size(state, &a.id);
            (a.id, bytes)
        })
        .collect();
    for (id, bytes) in &sizes {
        under_warning(state, id, *bytes);
    }
    state.rt.lock().unwrap().notes_bytes = sizes;
}

/// Measures agent `id`'s `notes/` + `scratch/` alone, like [`measure_notes`]. Blocking.
pub fn measure_notes_of(state: &AppState, id: &str) {
    let bytes = notes_size(state, id);
    under_warning(state, id, bytes);
    state.rt.lock().unwrap().notes_bytes.insert(id.to_string(), bytes);
}

fn notes_size(state: &AppState, id: &str) -> u64 {
    let ws = crate::agents::workspace(state, id);
    du(&ws.join("notes")).0 + du(&ws.join("scratch")).0
}

/// Back under the warning, an agent's dismissed `notes_big` is forgotten: when it passes again, it shows again.
fn under_warning(state: &AppState, id: &str, bytes: u64) {
    if bytes <= notes_warn(&state.settings.get()) {
        let _ = state.db.undismiss_needs_you(&format!("notes_big:{id}"));
    }
}

/// Agent `id`'s run ended: its `notes/` + `scratch/` are measured again, and the Sweeps that waited for it run.
pub fn run_left(state: &AppState, id: &str) {
    let (st, id) = (state.clone(), id.to_string());
    tokio::task::spawn_blocking(move || measure_notes_of(&st, &id));
    tokio::spawn(sweep_queued(state.clone()));
}

/// `ticket` ended: queues a Sweep of each of `agents`' workspaces, as at the end of a ticket (`run`'s
/// `ticket_end`), one per agent however many tickets end before it runs. Each runs once its agent is out of a run,
/// so it never removes anything in the middle of its work.
pub fn ticket_ended(state: &AppState, ticket: Ended, agents: &[String]) {
    {
        let mut rt = state.rt.lock().unwrap();
        for a in agents.iter().filter(|a| !a.is_empty()) {
            queue(&mut rt.sweep_queue, a, std::slice::from_ref(&ticket));
        }
    }
    if let Ok(h) = tokio::runtime::Handle::try_current() {
        h.spawn(sweep_queued(state.clone()));
    }
}

/// The number of the ticket `tag` names (`#7`, `owner/repo#7`), whose `scratch/` entries its Sweep removes; None
/// for a local plan's ticket (`"its title"`), which has no number.
fn tag_number(tag: &str) -> Option<u64> {
    if tag.starts_with('"') {
        return None;
    }
    tag.rsplit_once('#')?.1.parse().ok()
}

/// Adds `tickets` to agent `id`'s queued Sweep, or queues one.
fn queue(q: &mut Vec<(String, Vec<Ended>)>, id: &str, tickets: &[Ended]) {
    let i = q.iter().position(|(a, _)| a == id).unwrap_or_else(|| {
        q.push((id.to_string(), vec![]));
        q.len() - 1
    });
    add_tickets(&mut q[i].1, tickets);
}

/// Adds to `to` those of `tickets` it doesn't have.
fn add_tickets(to: &mut Vec<Ended>, tickets: &[Ended]) {
    for t in tickets {
        if !to.contains(t) {
            to.push(t.clone());
        }
    }
}

/// What the log of a Sweep at the end of `tickets` is called.
fn at_ticket_end(tickets: &[Ended]) -> String {
    format!("Sweep at ticket end {}", tickets.iter().map(|t| t.tag.as_str()).collect::<Vec<_>>().join(", "))
}

/// Runs the queued Sweeps of agents out of a run, one after the other. One whose agent started a run before its
/// sweep looked goes back in the queue, for the end of that run.
pub async fn sweep_queued(state: AppState) {
    loop {
        let next = {
            let mut g = state.rt.lock().unwrap();
            let rt = &mut *g;
            let i = rt.sweep_queue.iter().position(|(id, _)| !rt.running.contains_key(id));
            i.map(|i| rt.sweep_queue.remove(i))
        };
        let Some((id, tickets)) = next else { return };
        // This Sweep's own log, not the one Settings shows: an earlier Sweep's lines there never queue the agent again.
        let log = run(&state, Some(&at_ticket_end(&tickets)), Some(&id), Some(&tickets)).await;
        // A run that started after the plan left the rest too: the ended tickets' scratch waits for its end.
        let started = log.lines.iter().any(|l| l.agent == id && l.error.as_deref() == Some("agent started working"));
        if started || log.skipped.iter().any(|s| s.agent == id && s.rel.is_empty() && s.reason == "agent is working") {
            queue(&mut state.rt.lock().unwrap().sweep_queue, &id, &tickets);
        }
    }
}

/// The workspaces' top-level items in `storage` (or only `only`'s), for Clean: biggest first within each.
pub fn listing(storage: &Path, only: Option<&str>, projects: &dyn Fn(&str) -> Vec<String>, busy: &dyn Fn(&str) -> bool) -> Vec<Item> {
    let Ok(root) = storage.canonical() else { return vec![] };
    let mut out = vec![];
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        // `.agent-files` and the like are Loft's; a symlinked workspace leads outside; no agent's id has a
        // control character, and one would break the `# <agent>` line of Copy commands.
        if id.starts_with('.') || id.contains(char::is_control) || only.is_some_and(|o| o != id) || !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let ws = root.join(&id);
        let projects = projects(&id);
        let mains = main_clones(&ws, &projects);
        let working = busy(&id);
        let mut items: Vec<Item> = std::fs::read_dir(&ws)
            .into_iter()
            .flatten()
            .flatten()
            // A real `scratch/` is listed by its entries.
            .filter(|e| !(e.file_name() == "scratch" && e.file_type().is_ok_and(|t| t.is_dir())))
            .map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let mut i = item(&id, name.clone(), e.path());
                let dir = i.kind == "folder";
                if let Some(project) = mains.get(&name) {
                    (i.label, i.warning, i.ticked, i.opens) = (format!("main clone of {project}"), String::new(), false, true);
                } else if projects.is_empty() && matches!(i.kind, "clone" | "worktree") {
                    // Any of them may be its working copy.
                    (i.label, i.ticked) = ("agent has no project: can't tell its main clone".into(), false);
                } else if dir && name == "notes" {
                    (i.label, i.ticked) = ("reports and notes".into(), false);
                } else if dir && name == "uploads" {
                    (i.label, i.ticked) = ("chat attachments".into(), false);
                }
                if working {
                    (i.blocked, i.ticked) = ("Working".into(), false);
                } else if dir && holds_git(&e.path()) {
                    // A plain folder with repos in it (`projects/demo/.git`) goes only once each is checked.
                    (i.blocked, i.ticked, i.holds_repos) = ("Holds a git clone: not checked".into(), false, true);
                }
                i
            })
            .collect();
        for e in real_dir(&ws.join("scratch")).then(|| std::fs::read_dir(ws.join("scratch"))).into_iter().flatten().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let mut i = item(&id, format!("scratch/{name}"), e.path());
            i.name = i.rel.clone();
            i.label = match ticket_number(&name) {
                Some(n) => format!("#{n}"),
                None => "debug output".into(),
            };
            i.warning.clear();
            // Disposable: an entry that is a repo is listed as a folder, which nothing sends to the git check.
            if matches!(i.kind, "clone" | "worktree") {
                i.kind = "folder";
            }
            if working {
                (i.blocked, i.ticked) = ("Working".into(), false);
            } else if let Some(why) = (i.kind != "symlink").then(|| scratch_breaks(&root, &e.path())).flatten() {
                // Disposable all the same: it can be ticked, but not by default.
                (i.warning, i.ticked) = (format!("deleting it breaks this: {why}"), false);
            }
            items.push(i);
        }
        // Build output found by its signature below the top: a top-level folder and a scratch entry are listed whole.
        let signed = signed_in(&ws, &mut vec![]).into_iter().filter(|b| b.parent() != Some(ws.as_path()) && b.strip_prefix(ws.join("scratch")).is_err());
        for path in signed {
            let rel = crate::sys::forward_slashes(path.strip_prefix(&ws).unwrap_or(&path));
            let mut i = item(&id, rel, path);
            i.name = i.rel.clone();
            (i.label, i.ticked) = ("build output".into(), true);
            if working {
                (i.blocked, i.ticked) = ("Working".into(), false);
            }
            items.push(i);
        }
        for path in test_output_in(&ws.join("notes")) {
            let rel = crate::sys::forward_slashes(path.strip_prefix(&ws).unwrap_or(&path));
            let mut i = item(&id, rel, path);
            i.name = i.rel.clone();
            (i.label, i.ticked) = ("test output".into(), true);
            if working {
                (i.blocked, i.ticked) = ("Working".into(), false);
            }
            items.push(i);
        }
        items.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
        out.extend(items);
    }
    out
}

/// Whether `path` is a real folder, not a symlink to one.
fn real_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
}

/// What GitHub says about an issue or PR.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ticket {
    Open,
    Closed,
    Merged,
    /// GitHub has no such number.
    Unknown,
    /// GitHub didn't answer (a rate limit, an outage): no verdict.
    Unreachable,
}

impl Ticket {
    fn done(self) -> bool {
        matches!(self, Ticket::Closed | Ticket::Merged)
    }
}

/// The ticket `n` a `scratch/` entry belongs to: the number its name starts with (`589`, `589r2`, `589b`).
fn ticket_number(name: &str) -> Option<u64> {
    let digits = name.bytes().take_while(u8::is_ascii_digit).count();
    name[..digits].parse().ok()
}

/// Issue or PR `n` of `repo` (`owner/repo`) on GitHub.
async fn ticket(state: &AppState, repo: &str, n: u64) -> Ticket {
    let v = match crate::github::get(state, &format!("/repos/{repo}/issues/{n}")).await {
        Ok(v) => v,
        Err(e) if crate::github::is_gone(&e) => return Ticket::Unknown,
        Err(_) => return Ticket::Unreachable,
    };
    match v["state"].as_str() {
        Some("open") => Ticket::Open,
        Some("closed") if v["pull_request"]["merged_at"].is_string() => Ticket::Merged,
        Some("closed") => Ticket::Closed,
        _ => Ticket::Unknown,
    }
}

/// The GitHub repo of an agent's main project.
async fn main_repo(state: &AppState, agent: &str) -> Option<String> {
    let project = projects(state).remove(agent)?.into_iter().next()?;
    crate::repos::github_repo(state, &project).await.ok()
}

/// `items` with each `scratch/` row of ticket `n` saying what GitHub says about `#n`: ticked once it is closed or
/// merged, or when GitHub doesn't know the number (it goes after 7 days), unticked while it is open. One whose deletion
/// would break something outside it ([`scratch_breaks`]) stays unticked, with its warning.
async fn ticketed(state: &AppState, mut items: Vec<Item>) -> Vec<Item> {
    let mut repos: HashMap<String, Option<String>> = HashMap::new();
    for i in items.iter_mut() {
        let Some(n) = i.rel.strip_prefix("scratch/").and_then(ticket_number) else { continue };
        if !i.blocked.is_empty() {
            continue;
        }
        if !repos.contains_key(&i.agent) {
            repos.insert(i.agent.clone(), main_repo(state, &i.agent).await);
        }
        let t = match &repos[&i.agent] {
            Some(repo) => ticket(state, repo, n).await,
            None => Ticket::Unknown,
        };
        let (label, ticked) = match t {
            Ticket::Open => (format!("#{n} open"), false),
            Ticket::Closed => (format!("#{n} closed"), true),
            Ticket::Merged => (format!("#{n} merged"), true),
            Ticket::Unknown => (format!("#{n}: no ticket found, goes after 7 days"), true),
            Ticket::Unreachable => (format!("#{n}: couldn't check GitHub, goes after 7 days"), true),
        };
        (i.label, i.ticked) = (label, ticked && i.warning.is_empty());
    }
    items
}

/// Whether `path` is test output Clean lists ticked and the sweep removes when old: a `.xcresult`, `.logarchive` or
/// `.ips`, a `.log` (Maestro's `maestro.log` too), or a `.txt` over 10 MB. Other folders, reports (`.md`, `.html`,
/// `.json`) and images are not: a folder is never taken for its name, as it may hold a report.
fn is_test_output(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let Ok(m) = path.symlink_metadata() else { return false };
    if m.is_symlink() {
        return false;
    }
    let ends = |s: &str| name.ends_with(s);
    if ends(".xcresult") || ends(".logarchive") || ends(".ips") {
        return true;
    }
    m.is_file() && (ends(".log") || (ends(".txt") && m.len() > BIG_TXT))
}

const WORKTREE_OUTSIDE: &str = "a repo in it has a worktree outside";

/// What deleting `scratch/` entry `path` would break outside it, in agent storage `root`: a worktree outside it of a
/// repo in it, or a repo elsewhere that borrows git objects from it ([`borrowed`]). None when it holds no git repo, or
/// none that anything outside uses: what is in the repos themselves never keeps it. Blocking.
fn scratch_breaks(root: &Path, path: &Path) -> Option<&'static str> {
    if !holds_git(path) {
        return None;
    }
    if worktree_outside(path) {
        return Some(WORKTREE_OUTSIDE);
    }
    borrowed(&lent(root), path).then_some(BORROWED)
}

/// Whether `path` is or holds, at any depth, a `.git`: a clone, which only Clean's git check may clear. Symlinks
/// aren't followed.
fn holds_git(path: &Path) -> bool {
    if path.file_name().is_some_and(|n| n == ".git") || path.join(".git").symlink_metadata().is_ok() || crate::git_check::is_bare(path) {
        return true;
    }
    std::fs::read_dir(path).into_iter().flatten().flatten().any(|e| e.file_type().is_ok_and(|t| t.is_dir()) && holds_git(&e.path()))
}

/// Whether a repo in `entry` has a worktree that isn't inside `entry`, or one it can't place: removing the entry
/// would cut that worktree off from its commits.
fn worktree_outside(entry: &Path) -> bool {
    let Ok(entry) = entry.canonical() else { return true };
    fn walk(dir: &Path, entry: &Path) -> bool {
        let bare = crate::git_check::is_bare(dir);
        let git = if bare { dir.to_path_buf() } else { dir.join(".git") };
        if (bare || real_dir(&git)) && work_tree_outside(&git, entry, bare) {
            return true;
        }
        if real_dir(&git) {
            let Some(wts) = worktrees(&git) else { return true };
            if wts.iter().any(|(tree, dir)| !tree.canonical().is_ok_and(|t| t.starts_with(entry)) || worktree_config_outside(dir, entry)) {
                return true;
            }
        }
        !bare && std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| e.file_name() != ".git" && real_dir(&e.path()) && walk(&e.path(), entry))
    }
    walk(&entry, &entry)
}

/// The linked worktrees of git folder `git`, each as (the `.git` of its work tree, its folder under `worktrees/`):
/// the work tree as its `gitdir` file names it, resolved from that folder, as git may write it relative. None when
/// one can't be read. Check and the sweep both ask this.
pub(crate) fn worktrees(git: &Path) -> Option<Vec<(PathBuf, PathBuf)>> {
    let mut out = vec![];
    for wt in std::fs::read_dir(git.join("worktrees")).into_iter().flatten() {
        let dir = wt.ok()?.path();
        let Ok(Some(to)) = crate::git_check::read_small(&dir.join("gitdir")) else { return None };
        out.push((dir.join(to.trim()), dir));
    }
    Some(out)
}

const BORROWED: &str = "a repo outside it uses its git objects (alternates)";

/// Whether a repo elsewhere in agent storage borrows git objects from inside `entry`: `lent` (see [`lent`]) names a
/// folder in `entry`, or one `entry` is in (all of agent storage, for an alternates file it can't read), for a repo
/// that isn't in it. Removing `entry` would leave that repo without them.
pub(crate) fn borrowed(lent: &[(PathBuf, PathBuf)], entry: &Path) -> bool {
    lent.iter().any(|(repo, to)| (to.starts_with(entry) || entry.starts_with(to)) && !repo.starts_with(entry))
}

/// The last [`lent`], reused for `SIZE_FOR`: Clean checks each clone on its own, and the walk takes seconds.
static LENT: Mutex<Option<(std::time::Instant, PathBuf, Lent)>> = Mutex::new(None);
/// Each (repo, folder it borrows objects from).
type Lent = Vec<(PathBuf, PathBuf)>;

/// Each (repo, folder it borrows objects from) in agent storage `root`, as its `objects/info/alternates` names them:
/// every repo in a workspace, at any depth. A linked worktree's (a `.git` file) are its base clone's. An alternates
/// file that can't be read lends from all of `root`. Blocking.
pub(crate) fn lent(root: &Path) -> Lent {
    let mut last = LENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, r, l)) = last.as_ref()
        && r == root
        && at.elapsed() < SIZE_FOR
    {
        return l.clone();
    }
    // Stamped before the walk, which takes seconds on real storage: a borrower made meanwhile may be missed.
    let at = std::time::Instant::now();
    let l = walk_lent(root);
    *last = Some((at, root.to_path_buf(), l.clone()));
    l
}

fn walk_lent(root: &Path) -> Lent {
    let repos = subdirs(root).flat_map(|(_, ws)| crate::git_check::repos_under(&ws, usize::MAX).unwrap_or_default());
    let mut out = vec![];
    for repo in repos {
        let git = if crate::git_check::is_bare(&repo) { repo.clone() } else { repo.join(".git") };
        if !real_dir(&git) {
            continue;
        }
        let objects = git.join("objects");
        match crate::git_check::read_small(&objects.join("info/alternates")) {
            Ok(None) => {}
            Ok(Some(text)) => out.extend(text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| objects.join(l).canonical().ok()).map(|to| (repo.clone(), to))),
            Err(_) => out.push((repo.clone(), root.to_path_buf())),
        }
    }
    out
}

/// Whether git folder `dir` serves a work tree that isn't inside `entry`: its `core.worktree` is outside, or, for a
/// bare-looking one (no `.git` of its own), it isn't `bare = true` and names none. A separate git dir (`git init
/// --separate-git-dir`) is named only by its work tree's `.git` file, which may be anywhere: it counts as outside.
/// A `.git` folder naming none serves its own folder. A config it can't read (a FIFO, too big) counts as outside.
fn work_tree_outside(dir: &Path, entry: &Path, bare_looking: bool) -> bool {
    if worktree_config_outside(dir, entry) {
        return true;
    }
    let text = match crate::git_check::read_small(&dir.join("config")) {
        Ok(Some(text)) => text,
        Ok(None) => return bare_looking,
        Err(_) => return true,
    };
    if includes(&text) {
        return true;
    }
    match core_of(&text) {
        (_, Some(t)) => !dir.join(t).canonical().is_ok_and(|t| t.starts_with(entry)),
        (bare, None) => bare_looking && !bare,
    }
}

/// Whether git folder `dir` (a repo's, or a linked worktree's under `worktrees/`) sets in its `config.worktree`, git's
/// config per worktree (`extensions.worktreeConfig`), a `core.worktree` that isn't inside `entry`. One it can't read
/// counts as outside.
fn worktree_config_outside(dir: &Path, entry: &Path) -> bool {
    match crate::git_check::read_small(&dir.join("config.worktree")) {
        Ok(None) => false,
        Ok(Some(text)) => includes(&text) || core_of(&text).1.is_some_and(|t| !dir.join(t).canonical().is_ok_and(|t| t.starts_with(entry))),
        Err(_) => true,
    }
}

/// Whether a git config includes another file (`[include]`, `[includeIf …]`), which may set `core.worktree`: its work
/// tree may then be anywhere.
fn includes(text: &str) -> bool {
    text.lines().filter_map(|l| l.trim().strip_prefix('[')).any(|h| {
        let section: String = h.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        section.eq_ignore_ascii_case("include") || section.eq_ignore_ascii_case("includeif")
    })
}

/// A git config's `core.bare` and `core.worktree`, as far as a plain read finds them (includes aren't followed: see
/// [`includes`]).
fn core_of(text: &str) -> (bool, Option<String>) {
    let (mut core, mut bare, mut tree) = (false, false, None);
    for mut l in text.lines().map(str::trim) {
        // A key may follow its section on the same line: `[core] worktree = x`.
        if let Some(rest) = l.strip_prefix('[') {
            let (section, after) = rest.split_once(']').unwrap_or((rest, ""));
            core = section.trim().eq_ignore_ascii_case("core");
            l = after.trim();
        }
        if let Some((k, v)) = l.split_once('=').filter(|_| core) {
            let v = v.trim().trim_matches('"');
            match k.trim().to_ascii_lowercase().as_str() {
                "bare" => bare = matches!(v.to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1"),
                "worktree" => tree = Some(v.to_string()),
                _ => {}
            }
        }
    }
    (bare, tree)
}

/// When `path` last changed: its newest file's mtime or ctime, whichever is later. A copy that kept old mtimes
/// (`cp -p`, `tar x`) still has a ctime of the day it arrived.
fn changed_of(path: &Path) -> SystemTime {
    measure(path).1.max(ctime(path))
}

/// [`changed_of`], walked now: [`measure`] answers what the sweep measured when it planned.
fn changed_now(path: &Path) -> std::io::Result<SystemTime> {
    newest_read(path, true)
}

/// `path`'s newest file's change (its own, with no files in it), walked now.
fn newest_now(path: &Path) -> std::io::Result<SystemTime> {
    newest_read(path, false)
}

/// The newest mtime of `path`'s files (its own, with no files in it), and with `ctimes` the newest ctime of anything
/// in it too, symlinks not followed. Unlike [`du`], an entry it can't read, or that went while it looked, is an
/// error: it is the last look before a removal. Its entries are walked [`WALKERS`] at a time.
fn newest_read(path: &Path, ctimes: bool) -> std::io::Result<SystemTime> {
    fn walk(path: &Path, ctimes: bool) -> std::io::Result<Option<SystemTime>> {
        let m = path.symlink_metadata()?;
        let own = ctimes.then(|| crate::sys::ctime(&m));
        if !m.is_dir() {
            return Ok(own.max(Some(m.modified()?)));
        }
        std::fs::read_dir(path)?.try_fold(own, |t, e| Ok(t.max(walk(&e?.path(), ctimes)?)))
    }
    let m = path.symlink_metadata()?;
    if !m.is_dir() {
        return Ok(walk(path, ctimes)?.unwrap_or(SystemTime::UNIX_EPOCH));
    }
    let entries: Vec<PathBuf> = std::fs::read_dir(path)?.map(|e| e.map(|e| e.path())).collect::<std::io::Result<_>>()?;
    let newest = in_parallel(&entries, |e| walk(e, ctimes)).into_iter().try_fold(None, |t, n| n.map(|n| t.max(n)))?;
    // The folder's own ctime is never older than its mtime.
    match newest {
        _ if ctimes => Ok(newest.max(Some(crate::sys::ctime(&m))).unwrap_or(SystemTime::UNIX_EPOCH)),
        Some(t) => Ok(t),
        None => m.modified(),
    }
}

/// The newest ctime in `path`.
fn ctime(path: &Path) -> SystemTime {
    let Ok(m) = path.symlink_metadata() else { return SystemTime::UNIX_EPOCH };
    let own = crate::sys::ctime(&m);
    if !m.is_dir() {
        return own;
    }
    std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| ctime(&e.path())).fold(own, SystemTime::max)
}

/// The test output in a workspace's `notes/`, at most four folders down; a match isn't opened.
fn test_output_in(notes: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if is_test_output(&path) {
                out.push(path);
            } else if depth > 0 && e.file_type().is_ok_and(|t| t.is_dir()) && !path.join(".git").exists() {
                walk(&path, depth - 1, out);
            }
        }
    }
    let mut out = vec![];
    if notes.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        walk(notes, 3, &mut out);
    }
    out
}

/// Adds to `p` what the sweep removes from `scratch/` and `notes/` as of `now`: a `scratch/` entry of ticket `n`
/// (its name starts with `n`) whatever its age when `n` is one of the tickets the Delivery just closed (`ended`), with
/// no word from GitHub, or else a day after `ticket` says `n` is closed or merged, other `scratch/` entries (and those of
/// an unknown `n`) and test output in `notes/` once unchanged for `TEST_IDLE`. A `scratch/` entry is Disposable: what
/// its repos hold never keeps it, only what deleting it would break outside it ([`scratch_breaks`]). Workspaces of
/// agents `busy` names are skipped.
fn plan_scratch(storage: &Path, only: Option<&str>, busy: &dyn Fn(&str) -> bool, now: SystemTime, ticket: &dyn Fn(&str, u64) -> Ticket, ended: &[u64], p: &mut Plan) {
    let Ok(root) = storage.canonical() else { return };
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        if id.starts_with('.') || id.contains(char::is_control) || only.is_some_and(|o| o != id) || !e.file_type().is_ok_and(|t| t.is_dir()) || busy(&id) {
            continue;
        }
        let ws = e.path();
        let rel = |path: &Path| crate::sys::forward_slashes(path.strip_prefix(&ws).unwrap_or(path));
        let go = |path: PathBuf, changed: SystemTime, again: Again, p: &mut Plan| {
            // A scratch entry that is build output by its signature is already planned.
            if p.folders.iter().any(|f| f.path == path) {
                return;
            }
            // Its build output found by signature goes with it: one line, its bytes counted once.
            p.folders.retain(|f| !f.path.starts_with(&path));
            folder(&root, &id, &rel(&path), path, changed, again, p);
        };
        let old = |path: PathBuf, ticket: Option<u64>, p: &mut Plan| {
            let changed = changed_of(&path);
            if now.duration_since(changed).unwrap_or_default() >= TEST_IDLE {
                go(path, changed, Again { idle: Some((TEST_IDLE, changed_now)), ticket }, p);
            } else {
                p.skipped.push(skip(&id, &rel(&path), "younger than 7 days"));
            }
        };
        let scratch = ws.join("scratch");
        for (name, path) in real_dir(&scratch).then(|| std::fs::read_dir(&scratch)).into_iter().flatten().flatten().flatten().map(|e| (e.file_name().to_string_lossy().to_string(), e.path())) {
            if path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
                p.skipped.push(skip(&id, &rel(&path), "symlink"));
                continue;
            }
            if let Some(why) = scratch_breaks(&root, &path) {
                p.skipped.push(skip(&id, &rel(&path), why));
                continue;
            }
            // The Delivery closed it: it goes now, its age and GitHub not asked.
            if ticket_number(&name).is_some_and(|n| ended.contains(&n)) {
                let changed = changed_of(&path);
                go(path, changed, Again::default(), p);
                continue;
            }
            match ticket_number(&name).map(|n| (n, ticket(&id, n))) {
                Some((n, Ticket::Open)) => p.skipped.push(skip(&id, &rel(&path), &format!("#{n} is open"))),
                // A day unchanged too: the number may belong to another project's ticket.
                Some((n, t)) if t.done() => {
                    let changed = changed_of(&path);
                    if now.duration_since(changed).unwrap_or_default() < Duration::from_secs(24 * 60 * 60) {
                        p.skipped.push(skip(&id, &rel(&path), "younger than 1 day"));
                    } else {
                        go(path, changed, Again { idle: Some((Duration::from_secs(24 * 60 * 60), changed_now)), ticket: Some(n) }, p);
                    }
                }
                Some((n, _)) => old(path, Some(n), p),
                None => old(path, None, p),
            }
        }
        for path in test_output_in(&ws.join("notes")) {
            old(path, None, p);
        }
    }
}

/// Adds to `p` the clones and worktrees at the top of each workspace (or only `only`'s) whose newest file is `idle` old
/// as of `now`, worktrees first so their base clone can follow in the same run; [`apply`] deletes each only when Check,
/// asked just before, says it is safe. Workspaces of agents `busy` names, `notes/`, `uploads/` and `scratch/` are
/// left: `scratch/` entries go by their own rules.
fn plan_clones(storage: &Path, only: Option<&str>, busy: &dyn Fn(&str) -> bool, now: SystemTime, idle: Duration, p: &mut Plan) {
    let Ok(root) = storage.canonical() else { return };
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        if id.starts_with('.') || id.contains(char::is_control) || only.is_some_and(|o| o != id) || !e.file_type().is_ok_and(|t| t.is_dir()) || busy(&id) {
            continue;
        }
        let mut found: Vec<(bool, String, PathBuf, SystemTime)> = vec![];
        for (name, dir) in subdirs(&e.path()) {
            let Ok(git) = dir.join(".git").symlink_metadata() else { continue };
            if ["notes", "uploads", "scratch"].contains(&name.as_str()) {
                continue;
            }
            let (_, changed) = measure(&dir);
            if now.duration_since(changed).unwrap_or_default() >= idle {
                found.push((git.is_dir(), name, dir, changed));
            } else {
                p.skipped.push(skip(&id, &name, &format!("younger than {}", days(idle))));
            }
        }
        found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        for (_, name, dir, changed) in found {
            folder(&root, &id, &name, dir, changed, Again { idle: Some((idle, newest_now)), ticket: None }, p);
        }
    }
}

/// Whether a planned folder is a whole clone or worktree, which goes only when Check says it is safe.
fn is_clone(f: &Folder) -> bool {
    f.files.is_empty() && !f.rel.contains('/') && f.path.join(".git").symlink_metadata().is_ok()
}

/// The folders in `rel` inside one of agent `id`'s main clones, all unticked, biggest first.
fn inside(storage: &Path, id: &str, rel: &str, projects: &[String], busy: bool) -> Result<Vec<Item>, String> {
    // Before any path is made from them: on Windows `\\host\share` would replace the storage folder and open a share.
    if !crate::api::is_plain_id(id) || crate::sys::remote_or_device(rel) {
        return Err("not in a workspace".into());
    }
    let root = storage.canonical().map_err(|e| e.to_string())?;
    let dir = root.join(id).join(rel);
    let mains = main_clones(&root.join(id), projects);
    if !mains.contains_key(rel.split('/').next().unwrap_or_default()) {
        return Err("not inside a main clone".into());
    }
    check(&root, &dir, &|_| mains.clone())?;
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("not a folder".into());
    }
    let mut items: Vec<Item> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink()))
        .map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let mut i = item(id, format!("{rel}/{name}"), e.path());
            (i.ticked, i.warning, i.opens) = (false, String::new(), i.blocked.is_empty());
            if name == ".git" {
                (i.blocked, i.opens, i.command) = ("git history: never deleted".into(), false, String::new());
            } else if busy {
                i.blocked = "Working".into();
            }
            i
        })
        .collect();
    items.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    Ok(items)
}

/// What Clean shows for `path`, ticked unless it is a symlink.
fn item(agent: &str, rel: String, path: PathBuf) -> Item {
    let meta = path.symlink_metadata().ok();
    let link = meta.as_ref().is_some_and(|m| m.is_symlink());
    let kind = match &meta {
        _ if link => "symlink",
        Some(m) if m.is_dir() => match path.join(".git").symlink_metadata() {
            Ok(g) if g.is_dir() => "clone",
            Ok(_) => "worktree",
            Err(_) if is_build(&path, true) || is_signed(&path) => "build",
            Err(_) => "folder",
        },
        _ => "file",
    };
    let (bytes, changed) = if link { (0, meta.and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH)) } else { measure(&path) };
    let warning = if matches!(kind, "clone" | "worktree") { "may contain unpushed work" } else { "" };
    Item {
        agent: agent.into(),
        name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        command: rm_command(&path),
        path,
        rel,
        kind,
        bytes,
        changed: changed.into(),
        label: String::new(),
        note: String::new(),
        warning: warning.into(),
        ticked: !link,
        blocked: if link { "symlink".into() } else { String::new() },
        opens: false,
        to_check: false,
        doubt: false,
        loses: None,
        category: "",
        holds_repos: false,
    }
}

/// The main clone of each of `projects` in `ws`, as folder name → project: a clone whose `.git/config` (read as a
/// file, no git run) names a remote of that project. Of several, the one named after the project.
pub(crate) fn main_clones(ws: &Path, projects: &[String]) -> HashMap<String, String> {
    // A local origin on Windows may be written with backslashes (`C:\dev\loft`).
    let last = |p: &str| p.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default().to_string();
    let mut found: Vec<(String, String)> = vec![];
    for (name, dir) in subdirs(ws) {
        let Ok(Some(config)) = crate::git_check::read_small(&dir.join(".git/config")) else { continue };
        let urls = config.lines().filter_map(|l| l.trim().strip_prefix("url")?.trim().strip_prefix('=').map(str::trim));
        let repos: Vec<String> = urls.map(|u| last(u.trim_end_matches(['/', '\\']).trim_end_matches(".git")).rsplit(':').next().unwrap_or_default().to_string()).collect();
        if let Some(p) = projects.iter().find(|p| repos.contains(&last(p))) {
            found.push((name, p.clone()));
        }
    }
    let named = |p: &str| found.iter().any(|(d, q)| q == p && *d == last(p));
    found.iter().filter(|(d, p)| !named(p) || *d == last(p)).cloned().collect()
}

/// Whether Clean may remove `path`, as the workspace is now: a top-level item of an agent's workspace, an entry of
/// its `scratch/`, test output in its `notes/`, or a folder inside a main clone, never `.git` and never through a symlink. Its agent and `rel`.
fn check(root: &Path, path: &Path, mains: &dyn Fn(&str) -> HashMap<String, String>) -> Result<(String, String), &'static str> {
    let rest = path.strip_prefix(root).map_err(|_| "outside agent-local-storage")?;
    let parts = rest
        .components()
        .map(|c| match c {
            Component::Normal(s) => s.to_str().ok_or("not a plain path"),
            _ => Err("not a plain path"),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if parts.len() < 2 || parts[0].starts_with('.') || parts[0].contains(char::is_control) {
        return Err("not in a workspace");
    }
    let mut p = root.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        p.push(part);
        let m = p.symlink_metadata().map_err(|_| "no longer there")?;
        if m.is_symlink() {
            return Err("symlink");
        }
        if i + 1 < parts.len() && !m.is_dir() {
            return Err("no longer there");
        }
    }
    // APFS finds a name whatever its case or Unicode form (`.GIT` is `.git`, `LOFT` is `loft`), so the names
    // below are compared only once the path is spelled as it is on disk.
    if p.canonical().ok().as_deref() != Some(p.as_path()) {
        return Err("not the name on disk");
    }
    if parts.contains(&".git") {
        return Err("git history: never deleted");
    }
    let main = mains(parts[0]).contains_key(parts[1]);
    // Nothing inside a clone of `scratch/` or `notes/` goes by path, a log included.
    if !main && parts.len() > 2 && (2..parts.len()).any(|k| root.join(parts[..k].join("/")).join(".git").symlink_metadata().is_ok()) {
        return Err("inside a git clone");
    }
    match (parts.len(), main) {
        (2, _) => Ok(()),
        (_, true) if p.is_dir() => Ok(()),
        (_, true) => Err("not a folder"),
        (3, false) if parts[1] == "scratch" => Ok(()),
        (_, false) if parts[1] == "notes" && is_test_output(&p) => Ok(()),
        (_, false) => Err("not inside a main clone"),
    }?;
    Ok((parts[0].into(), parts[1..].join("/")))
}

/// The agent and `rel` a path names, for the log, whatever it is.
fn split(root: &Path, path: &Path) -> (String, String) {
    let rest = crate::sys::forward_slashes(path.strip_prefix(root).unwrap_or(path));
    let (a, r) = rest.split_once('/').unwrap_or((&rest, ""));
    (a.into(), r.into())
}

/// Removes a checked item: a folder and all in it (symlinks inside, not what they point at), or a file.
fn remove_item(root: &Path, path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() || m.is_file() => remove_under(root, path),
        _ => Err("no longer there".into()),
    }
}

/// What a sweep of the workspaces in `storage` (or only `only`'s) would remove as of `now`: build output whose
/// newest file is `idle` old, in workspaces of agents `busy` doesn't name, and all the Build cache of the agents
/// `cache` names.
pub fn plan(storage: &Path, only: Option<&str>, busy: &dyn Fn(&str) -> bool, now: SystemTime, idle: Duration, cache: &dyn Fn(&str) -> bool) -> Plan {
    let mut p = Plan::default();
    let Ok(root) = storage.canonical() else { return p };
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        // `.agent-files` and the like are Loft's; no agent's id has a control character.
        if id.starts_with('.') || id.contains(char::is_control) || only.is_some_and(|o| o != id) {
            continue;
        }
        let Ok(t) = e.file_type() else { continue };
        if t.is_symlink() {
            // It leads outside.
            p.skipped.push(skip(&id, "", "symlink"));
        } else if t.is_dir() && busy(&id) {
            p.skipped.push(skip(&id, "", "agent is working"));
        } else if t.is_dir() {
            workspace(&root, &id, &e.path(), now, idle, cache(&id), &mut p);
        }
    }
    p
}

/// The plan without the folders in a clone that git tracks any file in, or can't say, and those holding a git repo
/// the git check doesn't find safe: they are skipped. Some teams commit `Pods/` or `bin/`.
fn untracked(rt: &tokio::runtime::Handle, mut p: Plan) -> Plan {
    let folders = std::mem::take(&mut p.folders);
    for f in folders {
        // The clone or worktree it's in: the nearest folder above it with a `.git`, inside the workspace.
        let ws = f.path.ancestors().nth(f.rel.split('/').count()).unwrap_or(&f.path).to_path_buf();
        let repo = f.path.ancestors().skip(1).take_while(|a| a.starts_with(&ws)).find(|a| a.join(".git").symlink_metadata().is_ok());
        if needs_ignored(&f.path, f.path.is_dir()) {
            let why = match repo.map(|r| rt.block_on(crate::git_check::ignores(&ws, r, &f.path))) {
                Some(Some(true)) => None,
                None | Some(Some(false)) => Some("git doesn't ignore it"),
                Some(None) => Some("git can't say whether it ignores it"),
            };
            if let Some(why) = why {
                p.skipped.push(skip(&f.agent, &f.rel, why));
                continue;
            }
        }
        match repo.map(|r| rt.block_on(crate::git_check::tracks(&ws, r, &f.path))) {
            Some(Some(true)) => p.skipped.push(skip(&f.agent, &f.rel, "tracked by git")),
            Some(None) => p.skipped.push(skip(&f.agent, &f.rel, "git can't say whether it tracks it")),
            // A git checkout in it (`.venv/src/<pkg>`) goes only when the git check finds nothing to lose there.
            None | Some(Some(false)) if holds_git(&f.path) => {
                let c = rt.block_on(crate::git_check::build_folder(ws.parent().unwrap_or(&ws), &f.path, &f.rel));
                if c.state == "safe" {
                    p.folders.push(f);
                } else {
                    p.skipped.push(skip(&f.agent, &f.rel, &format!("kept: {}", c.lines.join(" · "))));
                }
            }
            None | Some(Some(false)) => p.folders.push(f),
        }
    }
    p
}

/// Whether `path` is `<workspace id>/scratch/<entry>`.
fn in_scratch(id: &str, path: &Path) -> bool {
    path.parent().is_some_and(|s| s.file_name().is_some_and(|n| n == "scratch") && s.parent().and_then(Path::file_name).is_some_and(|n| n == id))
}

/// Why the sweep keeps planned folder `f` after all, asked again just before it goes: a `scratch/` entry whose
/// deletion would now break something outside it ([`scratch_breaks`]: the borrowers come from [`lent`]'s walk, reused
/// for a minute, so one made in the last minute can be missed: a fresh walk per folder takes 13-16 s on real storage);
/// a build folder with git repos in it (`.venv/src/<pkg>`) when `build_git` (folder, rel) doesn't find them safe. None
/// when it still goes.
fn git_kept(root: &Path, f: &Folder, build_git: &dyn Fn(&Path, &str) -> crate::git_check::GitCheck) -> Option<String> {
    if in_scratch(&f.agent, &f.path) {
        return scratch_breaks(root, &f.path).map(String::from);
    }
    if !holds_git(&f.path) {
        return None;
    }
    let c = build_git(&f.path, &f.rel);
    (c.state != "safe").then(|| format!("kept: {}", c.lines.join(" · ")))
}

fn skip(agent: &str, rel: &str, reason: &str) -> Skip {
    Skip { agent: one_line(agent), rel: one_line(rel), reason: reason.into() }
}

/// `s` with its control characters (a newline in a folder name) written as escapes, so it stays on one line.
fn one_line(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\n' => "\\n".into(),
            '\r' => "\\r".into(),
            '\t' => "\\t".into(),
            c if c.is_control() && (c as u32) < 0x80 => format!("\\x{:02x}", c as u32),
            c if c.is_control() => format!("\\u{:04x}", c as u32),
            c => c.to_string(),
        })
        .collect()
}

/// Plans `ws`'s build output older than `idle`, and with `cache` all its Build cache.
fn workspace(root: &Path, id: &str, ws: &Path, now: SystemTime, idle: Duration, cache: bool, p: &mut Plan) {
    let rel = |path: &Path| crate::sys::forward_slashes(path.strip_prefix(ws).unwrap_or(path));
    let mut clones = vec![];
    find_clones(ws, DEPTH, &mut clones);
    let shared = ws.join(".cargo-build");
    let shared_dir = shared.symlink_metadata().is_ok_and(|m| m.is_dir());
    let mut builds = vec![];
    for clone in clones {
        let mut links = vec![];
        walk(&clone, &mut builds, &mut links);
        p.skipped.extend(links.iter().map(|l| skip(id, &rel(l), "symlink")));
    }
    if shared_dir {
        builds.push(shared.clone());
    }
    // Outside the clones, only by its signature, and only by age.
    let mut links = vec![];
    for b in signed_in(ws, &mut links) {
        let (_, changed) = measure(&b);
        if now.duration_since(changed).unwrap_or_default() >= idle {
            folder(root, id, &rel(&b), b, changed, Again { idle: Some((idle, newest_now)), ticket: None }, p);
        } else {
            p.skipped.push(skip(id, &rel(&b), &format!("younger than {}", days(idle))));
        }
    }
    p.skipped.extend(links.iter().map(|l| skip(id, &rel(l), "symlink")));
    for b in builds {
        let (_, changed) = measure(&b);
        if now.duration_since(changed).unwrap_or_default() >= idle {
            folder(root, id, &rel(&b), b, changed, Again { idle: Some((idle, newest_now)), ticket: None }, p);
            continue;
        }
        let caches = if cache { caches_in(&b) } else { vec![] };
        if caches.contains(&b) {
            folder(root, id, &rel(&b), b, changed, Again::default(), p);
            continue;
        }
        p.skipped.push(skip(id, &rel(&b), &format!("younger than {}", days(idle))));
        // An agent that works often keeps it young, so its incremental caches are capped instead.
        if shared_dir && b == shared {
            let caches: Vec<_> = profiles(&b).iter().map(|p| p.join("incremental")).filter(|d| real_dir(d)).collect();
            let cached = caches.iter().map(|d| size(d)).sum::<u64>();
            // Without the caches, kept or not: one kept never costs the compiled dependencies.
            let total = size(&b).saturating_sub(cached);
            if cache || cached > incremental_cap() {
                for d in caches {
                    let (_, changed) = measure(&d);
                    folder(root, id, &rel(&d), d, changed, Again::default(), p);
                }
            }
            if total > deps_cap() {
                trim_deps(root, id, &b, total, now, p, &rel);
            }
        }
        // With the workspace's `.cargo-build/` holding the build, what a Cargo `target/` still has besides
        // binaries (`<profile>/deps`, `incremental` and `build`) is left over from before, and goes whatever its age.
        if shared_dir && b.file_name().is_some_and(|n| n == "target") {
            for (_, profile) in subdirs(&b) {
                for (name, dir) in subdirs(&profile) {
                    if ["deps", "incremental", "build"].contains(&name.as_str()) {
                        let (_, changed) = measure(&dir);
                        folder(root, id, &rel(&dir), dir, changed, Again::default(), p);
                    }
                }
            }
        }
        // The rest of a young build folder stays: only its Build cache goes.
        for c in caches {
            if !p.folders.iter().any(|f| c.starts_with(&f.path)) {
                let (_, changed) = measure(&c);
                folder(root, id, &rel(&c), c, changed, Again::default(), p);
            }
        }
    }
}

/// Adds `path` to the plan when it is a real directory inside `root`.
fn folder(root: &Path, id: &str, rel: &str, path: PathBuf, changed: SystemTime, again: Again, p: &mut Plan) {
    if !path.canonical().is_ok_and(|c| crate::sys::within(&c, root)) {
        p.skipped.push(skip(id, rel, "outside agent-local-storage"));
        return;
    }
    let bytes = size(&path);
    let command = rm_command(&path);
    p.folders.push(Folder { agent: id.into(), path, rel: rel.into(), bytes, changed: changed.into(), command, files: vec![], again });
}

/// The profile folders in `.cargo-build/` folder `shared`: those right in it (`debug`), and those in a target's folder,
/// where a build with `--target` puts them (`x86_64-pc-windows-msvc/debug`).
fn profiles(shared: &Path) -> Vec<PathBuf> {
    let is_profile = |d: &Path| ["incremental", "deps", "build"].iter().any(|n| real_dir(&d.join(n)));
    let (mut out, others): (Vec<_>, Vec<_>) = subdirs(shared).map(|(_, d)| d).partition(|d| is_profile(d));
    out.extend(others.iter().flat_map(|target| subdirs(target)).map(|(_, d)| d).filter(|d| is_profile(d)));
    out
}

/// Plans the removal of `shared`'s `deps` files ([`profiles`]) no build wrote for `DEPS_OLD`, oldest first, until the
/// `total` it measures is under the cap: one folder per `deps/`, only those files in it.
fn trim_deps(root: &Path, id: &str, shared: &Path, mut total: u64, now: SystemTime, p: &mut Plan, rel: &dyn Fn(&Path) -> String) {
    let mut old = vec![];
    for deps in profiles(shared).iter().map(|p| p.join("deps")).filter(|d| real_dir(d)) {
        for e in std::fs::read_dir(&deps).into_iter().flatten().flatten() {
            let Ok(s) = crate::sys::stat(&e.path()) else { continue };
            let Some(t) = s.modified else { continue };
            // A file with another link frees nothing (cargo links each binary into its profile too), so it stays.
            if s.file && s.links == 1 && now.duration_since(t).unwrap_or_default() >= DEPS_OLD {
                old.push((t, deps.clone(), e.path(), s.bytes));
            }
        }
    }
    old.sort_by_key(|o| o.0);
    let mut by_dir: Vec<Folder> = vec![];
    let mut last = None;
    for (t, deps, file, bytes) in old {
        // Files as old as the last one taken go too, so the logged `find ! -newer` removes exactly these.
        if total <= deps_cap() && last != Some(t) {
            break;
        }
        (total, last) = (total.saturating_sub(bytes), Some(t));
        let f = match by_dir.iter_mut().find(|f| f.path == deps) {
            Some(f) => f,
            None => {
                by_dir.push(Folder { agent: id.into(), rel: rel(&deps), path: deps, bytes: 0, changed: t.into(), command: String::new(), files: vec![], again: Again::default() });
                by_dir.last_mut().unwrap()
            }
        };
        f.bytes += bytes;
        f.changed = t.into();
        f.command = format!("find {} -maxdepth 1 -type f -links 1 ! -newer {} -delete", quoted(&f.path), quoted(&file));
        f.files.push((file, bytes));
    }
    for f in by_dir {
        if f.path.canonical().is_ok_and(|c| crate::sys::within(&c, root)) {
            p.folders.push(f);
        } else {
            p.skipped.push(skip(id, &f.rel, "outside agent-local-storage"));
        }
    }
}

/// `rm -rf <path>`, quoted for the shell when it needs to be, and on one line: control characters are written
/// as escapes inside `$'…'`.
pub(crate) fn rm_command(path: &Path) -> String {
    format!("rm -rf {}", quoted(path))
}

/// `path` quoted for the shell when it needs to be, on one line.
fn quoted(path: &Path) -> String {
    // Git Bash takes `C:/…` as it is.
    let p = crate::sys::forward_slashes(path);
    if p.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+@".contains(c)) {
        p
    } else if p.chars().any(char::is_control) {
        format!("$'{}'", one_line(&p.replace('\\', "\\\\").replace('\'', "\\'")))
    } else {
        format!("'{}'", p.replace('\'', "'\\''"))
    }
}

/// Removes the folders (or only their planned files) into `log`, showing it after each; an agent that started
/// working keeps its, a `scratch/` entry or a build folder with git repos in it goes only when [`git_kept`], with
/// `build_git`, asked just before, still finds nothing to lose, and a clone or worktree only when `clone_git` (agent, its name), Check asked
/// just before, says it is safe. Clones are checked [`crate::git_check::CHECKS_AT_ONCE`] at a time, worktrees apart
/// from base clones: a base clone is checked only once the worktrees planned before it are gone. A folder's age and
/// ticket are read again before it goes ([`kept_now`]), as of `now` and by `ticket`: after its git check, and before
/// `busy` is asked a last time.
#[allow(clippy::too_many_arguments)]
fn apply(root: &Path, folders: Vec<Folder>, busy: &dyn Fn(&str) -> bool, now: SystemTime, ticket: &dyn Fn(&str, u64) -> Ticket, build_git: &dyn Fn(&Path, &str) -> crate::git_check::GitCheck, clone_git: &(dyn Fn(&str, &str) -> crate::git_check::GitCheck + Sync), log: &mut Log, show: &dyn Fn(&Log)) {
    let base = |f: &Folder| f.path.join(".git").symlink_metadata().is_ok_and(|m| m.is_dir());
    let mut checks: HashMap<PathBuf, crate::git_check::GitCheck> = HashMap::new();
    // A clone whose check gave no answer (it panicked) stays, saying so.
    let not_checked = || crate::git_check::GitCheck { state: "unknown", lines: vec!["not checked".into()], loses: Default::default() };
    for (n, f) in folders.iter().enumerate() {
        let f = f.clone();
        let (error, bytes, done) = if !f.files.is_empty() {
            let (e, b) = trim(root, &f, busy);
            (e, b, "Trimmed old build files in".into())
        } else if busy(&f.agent) {
            (Some("agent started working".into()), 0, String::new())
        } else if is_clone(&f) {
            if !checks.contains_key(&f.path) {
                // A batch stops at an agent that is working: one that ends later would get a check of its own while
                // the clones behind it waited on answers from before then.
                checks.clear();
                let batch: Vec<&Folder> = folders[n..].iter().take_while(|g| is_clone(g) && base(g) == base(&f) && !busy(&g.agent)).take(crate::git_check::CHECKS_AT_ONCE).collect();
                let found: Vec<_> = std::thread::scope(|s| batch.iter().map(|g| s.spawn(|| clone_git(&g.agent, &g.rel))).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap_or_else(|_| not_checked())).collect());
                checks.extend(batch.iter().map(|g| g.path.clone()).zip(found));
            }
            let c = checks.remove(&f.path).unwrap_or_else(not_checked);
            if c.state != "safe" {
                log.skipped.push(skip(&f.agent, &f.rel, &format!("kept: {}", c.lines.join(" · "))));
                show(log);
                continue;
            }
            // After its git check, which takes seconds: a write meanwhile keeps it.
            if let Some(why) = kept_now(&f, now, ticket) {
                log.skipped.push(skip(&f.agent, &f.rel, &why));
                show(log);
                continue;
            }
            // Measured now: the build output in it may have gone earlier in this run. Before the mark, so a run that
            // starts meanwhile doesn't wait on the measuring.
            let bytes = du(&f.path).0;
            let _removing = Removing::mark(&f.agent);
            if busy(&f.agent) {
                (Some("agent started working".into()), 0, String::new())
            } else {
                let (e, b) = removed(remove(root, &f.path), &f.path, bytes);
                (e, b, String::new())
            }
        } else if let Some(why) = git_kept(root, &f, build_git).or_else(|| kept_now(&f, now, ticket)) {
            log.skipped.push(skip(&f.agent, &f.rel, &why));
            show(log);
            continue;
        } else {
            let _removing = Removing::mark(&f.agent);
            // Asked again: the re-check may have waited on GitHub.
            if busy(&f.agent) {
                (Some("agent started working".into()), 0, String::new())
            } else {
                let (e, b) = removed(remove(root, &f.path), &f.path, f.bytes);
                (e, b, String::new())
            }
        };
        log.push(Line { agent: f.agent, path: f.path, rel: f.rel, bytes, error, command: f.command, done, anyway: None });
        show(log);
    }
}

/// Why planned folder `f` stays after all, its age (as of `now`) and its ticket read again as planning read them;
/// None when it still goes.
fn kept_now(f: &Folder, now: SystemTime, ticket: &dyn Fn(&str, u64) -> Ticket) -> Option<String> {
    let mut idle = f.again.idle;
    if let Some(n) = f.again.ticket {
        let limit = match ticket(&f.agent, n) {
            Ticket::Open => return Some(format!("#{n} is open")),
            t if t.done() => Duration::from_secs(24 * 60 * 60),
            _ => TEST_IDLE,
        };
        idle = idle.map(|(_, changed)| (limit, changed));
    }
    let (idle, changed) = idle?;
    match changed(&f.path) {
        Ok(t) => (now.duration_since(t).unwrap_or_default() < idle).then(|| format!("younger than {}", days(idle))),
        Err(e) => Some(format!("couldn't read it: {e}")),
    }
}

/// A removal's error and what it freed of `bytes`: all of it, or what went before it stopped (on Windows, all but
/// the files in use).
fn removed(r: Result<(), String>, path: &Path, bytes: u64) -> (Option<String>, u64) {
    match r {
        Ok(()) => (None, bytes),
        Err(e) if path.symlink_metadata().is_ok() => (Some(e), bytes.saturating_sub(du(path).0)),
        Err(e) => (Some(e), 0),
    }
}

/// Removes a trim's files one by one, asking `busy` before each, and skips one already gone. Stops when the
/// agent starts a run; a file that can't be removed (in use on Windows) is left for the next run and the others
/// still go. Says why it stopped or what it left, and answers what it freed either way.
fn trim(root: &Path, f: &Folder, busy: &dyn Fn(&str) -> bool) -> (Option<String>, u64) {
    let (mut freed, mut left) = (0, None);
    for (file, bytes) in &f.files {
        let _removing = Removing::mark(&f.agent);
        if busy(&f.agent) {
            return (Some("agent started working".into()), freed);
        }
        match remove_under(root, file) {
            Ok(()) => freed += bytes,
            Err(_) if file.symlink_metadata().is_err() => {}
            Err(e) => {
                left.get_or_insert(e);
            }
        }
    }
    (left, freed)
}

/// Agent `id` marked as having a removal under way, until dropped. Taken before `busy` is asked a last time: a run
/// that starts after that answer counts as running first and then waits for the mark to go, so either the removal
/// sees the run or the run waits for the removal.
pub(crate) struct Removing(String);

impl Removing {
    pub(crate) fn mark(id: &str) -> Self {
        REMOVING.lock().unwrap_or_else(|e| e.into_inner()).push(id.into());
        Removing(id.into())
    }
}

impl Drop for Removing {
    fn drop(&mut self) {
        let mut r = REMOVING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = r.iter().position(|a| *a == self.0) {
            r.swap_remove(i);
        }
    }
}

/// Waits until no removal is under way for agent `id`. A run calls it as it starts, once it counts as running.
pub async fn removals_done(id: &str) {
    while REMOVING.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|a| a == id) {
        tokio::time::sleep(REMOVAL_POLL).await;
    }
}

/// Real (not symlinked) directories, never a dotfile one.
fn subdirs(dir: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        (e.file_type().ok()?.is_dir() && !name.starts_with('.')).then(|| (name, e.path()))
    })
}

/// The git clones in `dir`, down to `depth` levels, nested ones included.
fn find_clones(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if dir.join(".git").symlink_metadata().is_ok() {
        out.push(dir.to_path_buf());
    }
    if depth == 0 {
        return;
    }
    for (_, path) in subdirs(dir) {
        if !is_build(&path, true) {
            find_clones(&path, depth - 1, out);
        }
    }
}

/// One kind of build output: a `folder` (a name, or a path like `ios/build`, where a `*` stands for any one folder:
/// `target/*/incremental`; a last name with a `*`, like `*.tsbuildinfo`, names files instead, never a folder) and the
/// `markers` that must sit
/// beside it, in the folder's parent (a `*` matches any run of characters: `*.csproj`, `requirements*.txt`). A folder is build output
/// only when one marker is there, so a `build/` or `bin/` that is somebody's real files stays. No markers means
/// the name never holds anything but rebuildable files.
struct Rule {
    folder: &'static str,
    markers: &'static [&'static str],
    /// A name people also give their own folders (`dist`, `build`, `bin`, `obj`): the sweep takes it only when git
    /// ignores it, so an untracked one nobody ignored, which Check calls uncommitted, stays.
    ignored_only: bool,
    /// Build cache: it only speeds up the next build (Rust's `incremental`, `.next/cache`). A reviewer's goes in the
    /// Sweep at the end of a ticket whatever its age. Its folder may sit inside another rule's (`target/*/incremental`).
    cache: bool,
}

const fn rule(folder: &'static str, markers: &'static [&'static str]) -> Rule {
    Rule { folder, markers, ignored_only: false, cache: false }
}

const fn generic(folder: &'static str, markers: &'static [&'static str]) -> Rule {
    Rule { folder, markers, ignored_only: true, cache: false }
}

const fn cache(folder: &'static str, markers: &'static [&'static str]) -> Rule {
    Rule { folder, markers, ignored_only: false, cache: true }
}

const GRADLE: &[&str] = &["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"];
const DOTNET: &[&str] = &["*.csproj", "*.fsproj", "*.vbproj"];
const PYTHON: &[&str] = &["pyproject.toml", "requirements*.txt", "setup.py", "setup.cfg", "Pipfile"];

/// Everything the sweep and Clean's preview count as build output. To teach them a new stack, add a row here and
/// a case to `every_rule_is_swept_beside_its_marker_and_kept_without_it`; see docs/sweep-rules.md.
const RULES: &[Rule] = &[
    // Rust
    rule("target", &["Cargo.toml"]),
    rule(".cargo-build", &[]),
    cache("target/*/incremental", &["Cargo.toml"]),
    cache(".cargo-build/*/incremental", &[]),
    // Node, Next.js, Nuxt, Expo
    rule("node_modules", &[]),
    cache("node_modules/.cache", &[]),
    rule(".next", &["package.json"]),
    cache(".next/cache", &["package.json"]),
    // Turborepo, Nx
    cache(".turbo", &["package.json"]),
    cache(".nx/cache", &["nx.json"]),
    generic("dist", &["package.json"]),
    // TypeScript's incremental build state, a file
    rule("*.tsbuildinfo", &[]),
    rule(".nuxt", &["package.json"]),
    rule(".expo", &["app.json", "package.json"]),
    // .NET
    generic("bin", DOTNET),
    generic("obj", DOTNET),
    // Java (Maven)
    rule("target", &["pom.xml"]),
    // Gradle: Java, Kotlin, Android (also React Native's and Flutter's android/)
    generic("build", GRADLE),
    rule(".gradle", GRADLE),
    rule(".cxx", GRADLE),
    // iOS: CocoaPods, Carthage, Xcode, Swift
    rule("Pods", &["Podfile"]),
    rule("Carthage/Build", &["Cartfile"]),
    rule("DerivedData", &[]),
    rule("ios/build", &[]),
    rule(".build", &[]),
    // Flutter
    generic("build", &["pubspec.yaml"]),
    rule(".dart_tool", &["pubspec.yaml"]),
    // Python
    rule(".venv", PYTHON),
    rule("__pycache__", &[]),
    rule(".pytest_cache", &[]),
    rule(".mypy_cache", &[]),
    rule(".ruff_cache", &[]),
];

/// Build output outside clones (at a workspace's top, in `notes/`, in `scratch/`), where no project file sits beside
/// it to prove what it is: a `folder` with the `file` its tool leaves in it, and when `tag`, that file starts with the
/// Cache Directory Tagging signature ([`CACHEDIR_TAG`]).
struct Signed {
    folder: &'static str,
    file: &'static str,
    tag: bool,
}

/// How a `CACHEDIR.TAG` starts (https://bford.info/cachedir/): Cargo, pytest, mypy and Ruff write it.
const CACHEDIR_TAG: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

const fn tagged(folder: &'static str) -> Signed {
    Signed { folder, file: "CACHEDIR.TAG", tag: true }
}

/// Everything the sweep and Clean count as build output outside clones; see docs/sweep-rules.md#outside-clones.
const SIGNED: &[Signed] = &[
    // Rust
    tagged("target"),
    // Python
    Signed { folder: ".venv", file: "pyvenv.cfg", tag: false },
    Signed { folder: "venv", file: "pyvenv.cfg", tag: false },
    tagged(".pytest_cache"),
    tagged(".mypy_cache"),
    tagged(".ruff_cache"),
    // Node (npm 7 and later)
    Signed { folder: "node_modules", file: ".package-lock.json", tag: false },
];

/// How far below a workspace's top signed build output is looked for (`scratch/12/demo/target`).
const SIGNED_DEPTH: usize = 4;

/// Whether `path` is a real folder that [`SIGNED`] makes build output: its name, and its tool's file in it.
fn is_signed(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy()) else { return false };
    real_dir(path)
        && SIGNED.iter().any(|s| {
            let file = path.join(s.file);
            s.folder == name && file.symlink_metadata().is_ok_and(|m| m.is_file()) && (!s.tag || std::fs::read(&file).is_ok_and(|b| b.starts_with(CACHEDIR_TAG)))
        })
}

/// The signed build folders in workspace `ws` outside its clones ([`SIGNED`]), down to `SIGNED_DEPTH`, and in `links`
/// the symlinks named like one: never followed. A match isn't opened; neither are clones (their own rules apply),
/// `.git`, `.cargo-build` (its own rules), `uploads/` (chat attachments) or a `node_modules` without a signature.
fn signed_in(ws: &Path, links: &mut Vec<PathBuf>) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, top: bool, out: &mut Vec<PathBuf>, links: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let path = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() {
                if SIGNED.iter().any(|s| s.folder == name) {
                    links.push(path);
                }
                continue;
            }
            if !t.is_dir() || name == ".git" || (top && [".cargo-build", "uploads"].contains(&name.as_str())) {
                continue;
            }
            if is_signed(&path) {
                out.push(path);
            } else if depth > 0 && name != "node_modules" && path.join(".git").symlink_metadata().is_err() {
                walk(&path, depth - 1, false, out, links);
            }
        }
    }
    let mut out = vec![];
    walk(ws, SIGNED_DEPTH, true, &mut out, links);
    out
}

impl Rule {
    /// Whether `path` is the folder (`dir`) or the file this rule names, with a marker beside it. A plain name is
    /// only ever a folder, so a file called `dist` or `target` is somebody's file.
    fn matches(&self, path: &Path, dir: bool) -> bool {
        let parts: Vec<&str> = self.folder.split('/').collect();
        if parts.last().is_some_and(|p| p.contains('*')) == dir {
            return false;
        }
        let Some(base) = path.ancestors().nth(parts.len()) else { return false };
        ends_with(path, &parts) && (self.markers.is_empty() || self.markers.iter().any(|m| has_marker(base, m)))
    }
}

/// Whether `path`'s last names match `parts`, each a [`glob`].
fn ends_with(path: &Path, parts: &[&str]) -> bool {
    let mut names = path.components().rev();
    parts.iter().rev().all(|p| names.next().is_some_and(|c| glob(p, &c.as_os_str().to_string_lossy())))
}

/// The Build cache in build folder `b`: `b` itself when it is one (`.turbo`), or the folders a cache rule names
/// inside it (`target/*/incremental` in a `target/`).
fn caches_in(b: &Path) -> Vec<PathBuf> {
    // Real folders, dot ones too (`node_modules/.cache`).
    let dirs = |d: &Path, part: &str| -> Vec<PathBuf> {
        let entries = std::fs::read_dir(d).into_iter().flatten().flatten();
        entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && glob(part, &e.file_name().to_string_lossy())).map(|e| e.path()).collect()
    };
    let mut out = vec![];
    for r in RULES.iter().filter(|r| r.cache) {
        let parts: Vec<&str> = r.folder.split('/').collect();
        for k in (1..=parts.len()).filter(|&k| ends_with(b, &parts[..k])) {
            let mut found = vec![b.to_path_buf()];
            for part in &parts[k..] {
                found = found.iter().flat_map(|d| dirs(d, part)).collect();
            }
            for f in found {
                if r.matches(&f, true) && !out.contains(&f) {
                    out.push(f);
                }
            }
        }
    }
    out
}

/// Whether an agent with `role` loses its Build cache at the end of each ticket, and builds Rust with no incremental
/// cache at all: Code reviewer, QA and Security build each PR a few times, so a cache isn't worth its disk.
pub fn drops_build_cache(role: &str) -> bool {
    matches!(role, "code_reviewer" | "qa" | "security")
}

/// Whether `name` matches `pattern`, whose one `*` matches any run of characters.
fn glob(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((start, end)) => name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end),
        None => name == pattern,
    }
}

fn has_marker(dir: &Path, marker: &str) -> bool {
    if marker.contains('*') {
        std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| glob(marker, &e.file_name().to_string_lossy()))
    } else {
        dir.join(marker).exists()
    }
}

/// Whether `path`, a folder (`dir`) or a file, is build output.
pub(crate) fn is_build(path: &Path, dir: bool) -> bool {
    RULES.iter().any(|r| r.matches(path, dir))
}

/// Whether `path`, build output, is so only by a rule that also needs git to ignore it.
fn needs_ignored(path: &Path, dir: bool) -> bool {
    let (generic, other): (Vec<&Rule>, Vec<&Rule>) = RULES.iter().filter(|r| r.matches(path, dir)).partition(|r| r.ignored_only);
    !generic.is_empty() && other.is_empty()
}

/// Collects the clone's build folders (and build files, like `*.tsbuildinfo`) and the symlinked ones it leaves,
/// stopping at nested clones.
fn walk(dir: &Path, builds: &mut Vec<PathBuf>, links: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // Not followed: a symlink's own metadata.
        let Ok(meta) = e.metadata() else { continue };
        let path = e.path();
        // A symlink is judged as a folder: one named like a build folder is reported, never followed.
        let build = is_build(&path, !meta.is_file());
        if meta.is_symlink() && build {
            links.push(path.clone());
        }
        if meta.is_file() && build {
            builds.push(path);
            continue;
        }
        if !meta.is_dir() || name == ".git" {
            continue;
        }
        if build {
            builds.push(path);
        } else if path.join(".git").symlink_metadata().is_err() {
            walk(&path, builds, links);
        }
    }
}

/// Removes `path` when it is still a real directory inside `root`.
fn remove(root: &Path, path: &Path) -> Result<(), String> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_dir() || m.is_file()) {
        return Err("no longer there".into());
    }
    if !path.canonical().is_ok_and(|p| crate::sys::within(&p, root)) {
        return Err("outside agent-local-storage".into());
    }
    remove_under(root, path)
}

/// Removes `path`, a file or a folder and all in it, through folder handles opened from `root` down, none of
/// them through a symlink: a folder on the way swapped for a symlink after the checks fails the removal instead
/// of leading it outside `root`. Symlinks inside go, not what they point at.
#[cfg(unix)]
pub(crate) fn remove_under(root: &Path, path: &Path) -> Result<(), String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let rest = path.strip_prefix(root).map_err(|_| "outside agent-local-storage")?;
    let names = rest
        .components()
        .map(|c| match c {
            Component::Normal(s) => CString::new(s.as_bytes()).map_err(|_| "not a plain path"),
            _ => Err("not a plain path"),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (last, parents) = names.split_last().ok_or("not in a workspace")?;
    let root = CString::new(root.as_os_str().as_bytes()).map_err(|_| "not a plain path")?;
    let mut dir = open_dir(libc::AT_FDCWD, &root)?;
    for n in parents {
        dir = open_dir(dir.as_raw_fd(), n)?;
    }
    remove_at(&dir, last, device(&dir)?)
}

/// The device the folder `dir` is on.
#[cfg(unix)]
fn device(dir: &OwnedFd) -> Result<libc::dev_t, String> {
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: valid fd and out pointer.
    if unsafe { libc::fstat(dir.as_raw_fd(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(st.st_dev)
}

/// On Windows, each folder from `root` down is held open without delete sharing, so it can't be renamed or swapped
/// for a junction or symlink while the removal works below it, and nothing is opened through a link: a link inside
/// goes, not what it points at. A file in use is left with the rest removed, and tried again on the next run; a
/// read-only one (git's objects) goes.
#[cfg(windows)]
pub(crate) fn remove_under(root: &Path, path: &Path) -> Result<(), String> {
    let rest = path.strip_prefix(root).map_err(|_| "outside agent-local-storage")?;
    let names = rest
        .components()
        .map(|c| match c {
            Component::Normal(s) => Ok(s),
            _ => Err("not a plain path"),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (last, parents) = names.split_last().ok_or("not in a workspace")?;
    let mut dir = root.to_path_buf();
    let mut held = vec![win::hold(&dir)?];
    for n in parents {
        dir.push(n);
        held.push(win::hold(&dir)?);
    }
    let mut left = win::Left::default();
    win::remove(&dir.join(last), &mut left);
    drop(held);
    left.result()
}

/// Windows' file handles for the sweep: folders held, files' link counts, removals that skip what's in use.
#[cfg(windows)]
mod win {
    use std::fs::File;
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use std::path::Path;
    use windows_sys::Win32::Foundation::{ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED, HANDLE};
    use windows_sys::Win32::Storage::FileSystem as fs;

    /// What a removal left: how many entries, and the first one with its error.
    #[derive(Default)]
    pub struct Left {
        count: usize,
        first: Option<String>,
    }

    impl Left {
        fn add(&mut self, path: &Path, e: std::io::Error) {
            self.count += 1;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.first.get_or_insert_with(|| format!("{name}: {e}"));
        }

        /// Ok when nothing was left; otherwise what, for the log.
        pub fn result(self) -> Result<(), String> {
            match self.first {
                None => Ok(()),
                Some(f) if self.count == 1 => Err(format!("left for the next run: {f}")),
                Some(f) => Err(format!("{} left for the next run, like {f}", self.count)),
            }
        }
    }

    /// `path` as itself, never what a link points at.
    fn open(path: &Path, access: u32, share: u32) -> std::io::Result<File> {
        std::fs::OpenOptions::new()
            .access_mode(access | fs::SYNCHRONIZE)
            .share_mode(share)
            .custom_flags(fs::FILE_FLAG_OPEN_REPARSE_POINT | fs::FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
    }

    fn is_folder(attrs: u32) -> bool {
        attrs & fs::FILE_ATTRIBUTE_DIRECTORY != 0 && attrs & fs::FILE_ATTRIBUTE_REPARSE_POINT == 0
    }

    /// The real folder `dir`, held open so that until the handle closes nobody can rename it, remove it or put a
    /// link in its place (reading its list counts for sharing; a process's working folder doesn't stop it).
    pub fn hold(dir: &Path) -> Result<File, String> {
        let f = open(dir, fs::FILE_LIST_DIRECTORY | fs::FILE_READ_ATTRIBUTES, fs::FILE_SHARE_READ | fs::FILE_SHARE_WRITE).map_err(|e| e.to_string())?;
        match crate::sys::file_info(f.as_raw_handle()) {
            Some(i) if is_folder(i.dwFileAttributes) => Ok(f),
            Some(_) => Err("symlink".into()),
            None => Err(std::io::Error::last_os_error().to_string()),
        }
    }

    /// Removes `path`, a folder with all in it or anything else as it is, going on past what can't be removed.
    /// The handle it's removed through also holds a folder while its entries go.
    pub fn remove(path: &Path, left: &mut Left) {
        let access = fs::DELETE | fs::FILE_READ_ATTRIBUTES | fs::FILE_WRITE_ATTRIBUTES;
        let f = match open(path, access, fs::FILE_SHARE_READ | fs::FILE_SHARE_WRITE) {
            Ok(f) => f,
            Err(e) => return left.add(path, e),
        };
        let Some(info) = crate::sys::file_info(f.as_raw_handle()) else { return left.add(path, std::io::Error::last_os_error()) };
        if is_folder(info.dwFileAttributes) {
            let before = left.count;
            match std::fs::read_dir(path).and_then(|d| d.map(|e| e.map(|e| e.path())).collect::<Result<Vec<_>, _>>()) {
                Ok(entries) => entries.iter().for_each(|e| remove(e, left)),
                Err(e) => left.add(path, e),
            }
            if left.count > before {
                return;
            }
        }
        if let Err(e) = delete(&f, info.dwFileAttributes) {
            left.add(path, e);
        }
    }

    /// Marks an open file or empty folder for deletion. POSIX deletion takes the name away now, even while another
    /// process has the file open (sharing deletion), so its folder can go next, and it ignores the read-only
    /// attribute; where it isn't supported (FAT), the attribute is cleared and the name goes when the handle closes.
    fn delete(f: &File, attrs: u32) -> std::io::Result<()> {
        let h = f.as_raw_handle() as HANDLE;
        let set = |class, info: *const std::ffi::c_void, size: usize| {
            // SAFETY: an open handle and `size` bytes of the info `class` names.
            unsafe { fs::SetFileInformationByHandle(h, class, info, size as u32) != 0 }
        };
        let flags = fs::FILE_DISPOSITION_FLAG_DELETE | fs::FILE_DISPOSITION_FLAG_POSIX_SEMANTICS | fs::FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE;
        let ex = fs::FILE_DISPOSITION_INFO_EX { Flags: flags };
        if set(fs::FileDispositionInfoEx, (&raw const ex).cast(), size_of_val(&ex)) {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if !matches!(e.raw_os_error().map(|c| c as u32), Some(ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION)) {
            return Err(e);
        }
        if attrs & fs::FILE_ATTRIBUTE_READONLY != 0 {
            let rest = attrs & !fs::FILE_ATTRIBUTE_READONLY;
            // Zero times stay as they are; zero attributes would too, so a file with none left is "normal".
            let mut basic: fs::FILE_BASIC_INFO = unsafe { std::mem::zeroed() };
            basic.FileAttributes = if rest == 0 { fs::FILE_ATTRIBUTE_NORMAL } else { rest };
            if !set(fs::FileBasicInfo, (&raw const basic).cast(), size_of_val(&basic)) {
                return Err(std::io::Error::last_os_error());
            }
        }
        let old = fs::FILE_DISPOSITION_INFO { DeleteFile: true };
        if set(fs::FileDispositionInfo, (&raw const old).cast(), size_of_val(&old)) { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    }
}

/// The folder `name` in `dir`, opened without following a symlink.
#[cfg(unix)]
fn open_dir(dir: libc::c_int, name: &std::ffi::CStr) -> Result<OwnedFd, String> {
    // SAFETY: a valid C string; the fd is owned from here on.
    let fd = unsafe { libc::openat(dir, name.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Removes `name` in `dir`, on device `dev`: a folder with all in it, or anything else as it is. A folder on another
/// device (a mount point) isn't entered: the removal fails there, the rest of what it could remove gone.
#[cfg(unix)]
fn remove_at(dir: &OwnedFd, name: &std::ffi::CStr, dev: libc::dev_t) -> Result<(), String> {
    let last = || Err(std::io::Error::last_os_error().to_string());
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: valid fd, C string and out pointer.
    if unsafe { libc::fstatat(dir.as_raw_fd(), name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
        return last();
    }
    if st.st_mode & libc::S_IFMT == libc::S_IFDIR {
        if st.st_dev != dev {
            return Err("a mount point: not removed".into());
        }
        let sub = open_dir(dir.as_raw_fd(), name)?;
        for n in entries(&sub)? {
            // Gone already: a sweep and a clean removing overlapping folders side by side.
            match remove_at(&sub, &n, dev) {
                Err(_) if !there(&sub, &n) => {}
                r => r?,
            }
        }
    }
    let flags = if st.st_mode & libc::S_IFMT == libc::S_IFDIR { libc::AT_REMOVEDIR } else { 0 };
    // SAFETY: valid fd and C string.
    if unsafe { libc::unlinkat(dir.as_raw_fd(), name.as_ptr(), flags) } != 0 {
        return last();
    }
    Ok(())
}

/// Whether `name` is in `dir`, symlinks not followed.
#[cfg(unix)]
fn there(dir: &OwnedFd, name: &std::ffi::CStr) -> bool {
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: valid fd, C string and out pointer.
    unsafe { libc::fstatat(dir.as_raw_fd(), name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) == 0 }
}

/// The names in an open folder, but `.` and `..`.
#[cfg(unix)]
fn entries(dir: &OwnedFd) -> Result<Vec<std::ffi::CString>, String> {
    // SAFETY: `fdopendir` takes its own copy of the fd, closed by `closedir`.
    let d = unsafe { libc::fdopendir(libc::dup(dir.as_raw_fd())) };
    if d.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let mut out = Vec::new();
    loop {
        // SAFETY: `d` is open until `closedir` below.
        let e = unsafe { libc::readdir(d) };
        if e.is_null() {
            break;
        }
        let n = unsafe { std::ffi::CStr::from_ptr((*e).d_name.as_ptr()) };
        if n.to_bytes() != b"." && n.to_bytes() != b".." {
            out.push(n.to_owned());
        }
    }
    unsafe { libc::closedir(d) };
    Ok(out)
}

/// A measure of a path: when it was taken, how big, and the newest file's change.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Measured {
    at: SystemTime,
    bytes: u64,
    newest: SystemTime,
}
/// Measured sizes, by path, kept across restarts in [`SIZES_FILE`] ([`load_sizes`], [`save_sizes`]).
static SIZES: Mutex<Option<HashMap<PathBuf, Measured>>> = Mutex::new(None);
/// Whether a size was measured since they were last saved.
static UNSAVED: AtomicBool = AtomicBool::new(false);
/// Whether the saved sizes were read ([`load_sizes`]).
static LOADED: AtomicBool = AtomicBool::new(false);
/// How many removals [`forget`] took out of the measured sizes.
static REMOVALS: AtomicU64 = AtomicU64::new(0);
/// The last removals, by their number, with the bytes they freed: a walk that started before one in it doesn't keep
/// what it measured, which may count the removed folder, and the saved sizes, read after, take them into account.
static REMOVED: Mutex<Vec<(u64, PathBuf, u64)>> = Mutex::new(Vec::new());
/// How many removals [`REMOVED`] keeps.
const REMOVED_KEPT: usize = 256;
/// One save at a time: each writes the same temporary file.
static SAVING: Mutex<()> = Mutex::new(());
/// The agents a removal is under way for, once per removal: a run that starts meanwhile waits for its agent's to
/// end ([`removals_done`]).
static REMOVING: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// How often a run that starts during a removal in its workspace asks again whether it has ended.
const REMOVAL_POLL: Duration = Duration::from_millis(100);
/// Whether sizes Settings showed old are being measured again ([`remeasure`]).
static MEASURING: AtomicBool = AtomicBool::new(false);
/// The measured sizes, in Loft's data folder: Settings shows them at once after a restart.
const SIZES_FILE: &str = "sizes.json";
/// Past this age, a size Settings showed is measured again in the background.
const STALE_AFTER: Duration = Duration::from_secs(5 * 60);
/// A size measured longer ago than this isn't saved.
const KEEP_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// How many levels of folders under a measured folder keep their own sizes too: one walk of agent-local-storage
/// measures each workspace for Disk and the clones, build folders and scratch entries Clean lists
/// (`<workspace>/<clone>/frontend/node_modules`).
const KEEP_LEVELS: usize = 4;
/// How many of a measured folder's entries, and of each of theirs, are walked at once.
const WALKERS: usize = 6;

/// Reads the saved sizes once ([`read_sizes`]).
fn load_sizes(dir: &Path) {
    if LOADED.swap(true, Ordering::Relaxed) {
        return;
    }
    read_sizes(dir);
}

/// Reads the sizes saved in `dir`, keeping any measured since Loft started over them. A path gone since isn't read,
/// and a folder that held what was removed since Loft started reads without its bytes.
fn read_sizes(dir: &Path) {
    let mut saved = saved_sizes(dir);
    saved.retain(|p, _| p.symlink_metadata().is_ok());
    let mut s = SIZES.lock().unwrap();
    for (_, gone, bytes) in REMOVED.lock().unwrap().iter() {
        saved.retain(|p, _| !p.starts_with(gone));
        for a in gone.ancestors().skip(1) {
            if let Some(m) = saved.get_mut(a) {
                m.bytes = m.bytes.saturating_sub(*bytes);
            }
        }
    }
    let s = s.get_or_insert_default();
    for (p, m) in saved {
        s.entry(p).or_insert(m);
    }
}

/// The sizes saved in `dir`; none when the file is missing or unreadable. A row measured in the future, or with a
/// time past what `SystemTime` holds, is left out: it would pass for a measure taken in a sweep. So is one past
/// the year 9999: Clean shows the newest file's change as a local date, and Windows' `SystemTime` ends in 30828.
fn saved_sizes(dir: &Path) -> HashMap<PathBuf, Measured> {
    const LAST: u64 = 253_402_300_799;
    let time = |secs: u64| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(secs)).filter(|_| secs <= LAST);
    let now = SystemTime::now();
    let saved: HashMap<PathBuf, (u64, u64, u64)> = std::fs::read(dir.join(SIZES_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    saved
        .into_iter()
        .filter_map(|(p, (at, bytes, newest))| Some((p, Measured { at: time(at).filter(|&t| t <= now)?, bytes, newest: time(newest)? })))
        .collect()
}

/// Saves the sizes measured in the last week, when any was measured since the last save.
fn save_sizes(dir: &Path) {
    if !UNSAVED.swap(false, Ordering::Relaxed) {
        return;
    }
    let secs = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let saved: HashMap<String, (u64, u64, u64)> = SIZES
        .lock()
        .unwrap()
        .iter()
        .flatten()
        .filter(|(p, m)| p.to_str().is_some() && age(m) < KEEP_FOR)
        .map(|(p, m)| (p.to_string_lossy().into_owned(), (secs(m.at), m.bytes, secs(m.newest))))
        .collect();
    // Written whole, then renamed over the old file: a save cut short or one beside it leaves a readable file.
    let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = dir.join(format!("{SIZES_FILE}.tmp"));
    let written = serde_json::to_vec(&saved).map_err(std::io::Error::other).and_then(|b| std::fs::write(&tmp, b)).and_then(|()| std::fs::rename(&tmp, dir.join(SIZES_FILE)));
    if let Err(e) = written {
        tracing::warn!("sweep: can't save the sizes: {e}");
    }
}

/// What a page showed from the measured sizes: when the oldest it used was measured, and those to measure again.
#[derive(Default)]
struct Shown {
    oldest: Option<SystemTime>,
    stale: Vec<PathBuf>,
}

impl Shown {
    fn add(&mut self, other: Shown) {
        self.oldest = self.oldest.into_iter().chain(other.oldest).min();
        self.stale.extend(other.stale);
    }
}

thread_local! {
    /// Set while [`shown`] runs on this thread.
    static SHOWN: std::cell::RefCell<Option<Shown>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// When the [`Anew`] on this thread started.
    static ANEW: std::cell::Cell<Option<SystemTime>> = const { std::cell::Cell::new(None) };
}

/// While it lives, each size on its thread is measured anew, once: a sweep never goes by a measure taken before it
/// started, which can miss a file written since.
struct Anew;

impl Anew {
    fn start() -> Anew {
        ANEW.set(Some(SystemTime::now()));
        Anew
    }
}

impl Drop for Anew {
    fn drop(&mut self) {
        ANEW.set(None);
    }
}

/// Runs `f` with each size it asks for answered at once with the last measure, whatever its age, and says which
/// were old. Only what was never measured is walked. Blocking.
fn shown<T>(f: impl FnOnce() -> T) -> (T, Shown) {
    /// Ends the mode even if `f` panics: a sweep on this thread later must measure.
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            SHOWN.set(None);
        }
    }
    let _end = End;
    SHOWN.set(Some(Shown::default()));
    let t = f();
    (t, SHOWN.take().unwrap_or_default())
}

/// Settings' walks, one at a time: Clean asks for Disk's sizes and its listing at once, and the second then uses the
/// first's walk instead of walking too.
static WALK: Mutex<()> = Mutex::new(());

/// [`measure`] of a folder Settings shows the sizes in, waiting for any other such walk first. Blocking.
fn measure_settings(path: &Path) {
    let _one = WALK.lock().unwrap_or_else(|e| e.into_inner());
    measure(path);
}

/// Measures `stale` again in the background, a folder before what's in it (its walk measures them too), then saves
/// the sizes. One at a time: Settings reads [`MEASURING`] until it's done.
fn remeasure(state: &AppState, mut stale: Vec<PathBuf>) {
    if stale.is_empty() || MEASURING.swap(true, Ordering::Relaxed) {
        return;
    }
    let dir = state.settings.dir().to_path_buf();
    tokio::task::spawn_blocking(move || {
        /// Clears [`MEASURING`] even if a walk panics.
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                MEASURING.store(false, Ordering::Relaxed);
            }
        }
        let _done = Done;
        stale.sort();
        stale.dedup();
        for p in stale {
            let old = SIZES.lock().unwrap().as_ref().and_then(|s| s.get(&p)).map(age);
            if old.is_none_or(|a| a >= STALE_AFTER) {
                measure_now(&p);
            }
        }
        save_sizes(&dir);
    });
}

/// Takes `path`, just removed, and what was in it out of the measured sizes, and the `bytes` it freed off the
/// folders it was in: a removal doesn't walk them again.
fn forget(path: &Path, bytes: u64) {
    let path = &key(path);
    let mut s = SIZES.lock().unwrap();
    let n = REMOVALS.fetch_add(1, Ordering::Relaxed) + 1;
    let mut removed = REMOVED.lock().unwrap();
    removed.push((n, path.clone(), bytes));
    if removed.len() > REMOVED_KEPT {
        removed.remove(0);
    }
    drop(removed);
    let Some(s) = s.as_mut() else { return };
    s.retain(|p, _| !p.starts_with(path));
    for a in path.ancestors().skip(1) {
        if let Some(m) = s.get_mut(a) {
            m.bytes = m.bytes.saturating_sub(bytes);
        }
    }
    UNSAVED.store(true, Ordering::Relaxed);
}

/// Disk space removing `path` gives back, as `du` measures it (the same measure as a sweep's freed bytes),
/// measured at most once a minute; 0 when it doesn't exist. Blocking.
pub fn size(path: &Path) -> u64 {
    measure(path).0
}

/// Disk space `path` takes and its newest file's change (its own, with no files in it), measured at most once
/// a minute, or the last measure whatever its age inside [`shown`]. Blocking.
fn measure(path: &Path) -> (u64, SystemTime) {
    let path = &key(path);
    let last = SIZES.lock().unwrap().get_or_insert_default().get(path).copied();
    if let Some(m) = last {
        let age = age(&m);
        let shown = SHOWN.with_borrow_mut(|s| {
            let Some(s) = s.as_mut() else { return false };
            s.oldest = Some(s.oldest.map_or(m.at, |o| o.min(m.at)));
            if age >= STALE_AFTER {
                s.stale.push(path.to_path_buf());
            }
            true
        });
        // In a sweep, only a measure taken since it started, and not after now: a clock set back makes it old.
        let fresh = ANEW.get().map_or(age < SIZE_FOR, |since| m.at >= since && m.at <= SystemTime::now());
        if shown || fresh {
            return (m.bytes, m.newest);
        }
    }
    measure_now(path)
}

/// Walks `path` now and keeps its measure, and its folders' [`KEEP_LEVELS`] down, unless something was removed
/// meanwhile. Blocking.
fn measure_now(path: &Path) -> (u64, SystemTime) {
    let path = &key(path);
    let (at, removals) = (SystemTime::now(), REMOVALS.load(Ordering::Relaxed));
    let mut kept = vec![];
    let (n, newest) = du_keeping(path, &mut kept);
    let t = newest.or_else(|| path.symlink_metadata().ok()?.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH);
    // No measure kept of a path that isn't there: asking after made-up ones would only grow the sizes.
    if path.symlink_metadata().is_ok() {
        keep(path, removals, Measured { at, bytes: n, newest: t }, kept);
    }
    (n, t)
}

/// Keeps a walk of `path` started when [`REMOVALS`] was `removals`: `m` for it, `kept` for its folders. Not when
/// something in it, or around it, was removed since: the walk may have counted it.
fn keep(path: &Path, removals: u64, m: Measured, kept: Vec<(PathBuf, u64, SystemTime)>) {
    let mut s = SIZES.lock().unwrap();
    let removed = REMOVED.lock().unwrap();
    // More removals than it keeps came since: any of them may be one.
    let forgotten = removed.first().is_some_and(|(n, _, _)| *n > removals + 1);
    if forgotten || removed.iter().any(|(n, p, _)| *n > removals && (p.starts_with(path) || path.starts_with(p))) {
        return;
    }
    drop(removed);
    let s = s.get_or_insert_default();
    for (p, bytes, newest) in kept {
        s.insert(p, Measured { at: m.at, bytes, newest });
    }
    s.insert(path.to_path_buf(), m);
    UNSAVED.store(true, Ordering::Relaxed);
}

/// How long ago `m` was measured; a clock set back since makes it old, not new.
fn age(m: &Measured) -> Duration {
    m.at.elapsed().unwrap_or(Duration::MAX)
}

/// `path` as the measured sizes know it: its folder's real path, so `/var` and `/private/var`, or a symlinked
/// storage folder, are one. Its last part stays as it is: a symlink is measured, not followed.
fn key(path: &Path) -> PathBuf {
    match (path.parent().and_then(|d| d.canonical().ok()), path.file_name()) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => path.canonical().unwrap_or_else(|_| path.to_path_buf()),
    }
}

/// Hard-linked files by (device, inode): links seen, links it has, size.
type Links = HashMap<(u64, u64), (u64, u64, u64)>;

/// The size of the files in `links` whose every link was seen.
fn whole(links: &Links) -> u64 {
    links.values().filter(|&&(seen, nlink, _)| seen >= nlink).map(|&(_, _, b)| b).sum()
}

/// Disk space removing `path` gives back and its newest file's change, symlinks not followed. A file with hard
/// links (cargo links its outputs) counts once, and only when all its links are inside `path`.
fn du(path: &Path) -> (u64, Option<SystemTime>) {
    du_keeping(path, &mut vec![])
}

/// [`du`], with `path`'s folders [`KEEP_LEVELS`] down in `kept` with their own measure. Its entries, and theirs,
/// are walked [`WALKERS`] at a time: one workspace can hold half the files.
fn du_keeping(path: &Path, kept: &mut Vec<(PathBuf, u64, SystemTime)>) -> (u64, Option<SystemTime>) {
    let (n, newest, links) = du_kept(path, KEEP_LEVELS + 1, true, kept);
    (n + whole(&links), newest)
}

/// `du` of `path` but its hard-linked files, which it answers apart; each folder under it down to `depth` goes in
/// `kept`, and `path` too unless it's the `top` one.
fn du_kept(path: &Path, depth: usize, top: bool, kept: &mut Vec<(PathBuf, u64, SystemTime)>) -> (u64, Option<SystemTime>, Links) {
    let mut links = Links::new();
    let Some(s) = crate::sys::stat(path).ok().filter(|s| depth > 0 && s.dir) else {
        let (n, newest) = du_in(path, &mut links);
        return (n, newest, links);
    };
    let entries: Vec<PathBuf> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
    let walk = |e: &PathBuf| {
        let mut k = vec![];
        let (n, newest, l) = du_kept(e, depth - 1, false, &mut k);
        (n, newest, l, k)
    };
    let parts = if depth >= KEEP_LEVELS { in_parallel(&entries, walk) } else { entries.iter().map(walk).collect() };
    let (mut n, mut newest) = (s.bytes, None);
    for (b, t, l, k) in parts {
        (n, newest) = (n + b, newest.max(t));
        kept.extend(k);
        for (id, (seen, nlink, bytes)) in l {
            links.entry(id).or_insert((0, nlink, bytes)).0 += seen;
        }
    }
    if !top {
        kept.push((path.to_path_buf(), n + whole(&links), newest.or(s.modified).unwrap_or(SystemTime::UNIX_EPOCH)));
    }
    (n, newest, links)
}

/// `f` of each of `items`, in their order, [`WALKERS`] at a time.
fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|s| {
        let walkers: Vec<_> = (0..WALKERS.min(items.len()))
            .map(|_| {
                s.spawn(|| {
                    let mut out = vec![];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break };
                        out.push((i, f(item)));
                    }
                    out
                })
            })
            .collect();
        // A walker that panicked panics here: a measure missing its share is never kept.
        walkers.into_iter().flat_map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// `du` of `path`, leaving each file with hard links in `links` by (device, inode): links seen, links it has, size.
/// Each entry is looked at once, which on Windows is one open of it.
fn du_in(path: &Path, links: &mut Links) -> (u64, Option<SystemTime>) {
    let Ok(s) = crate::sys::stat(path) else { return (0, None) };
    if !s.dir {
        if let (nlink @ 2.., Some(id)) = (s.links, s.id) {
            links.entry(id).or_insert((0, nlink, s.bytes)).0 += 1;
            return (0, s.modified);
        }
        return (s.bytes, s.modified);
    }
    std::fs::read_dir(path).into_iter().flatten().flatten().fold((s.bytes, None), |(n, newest), e| {
        let (b, t) = du_in(&e.path(), links);
        (n + b, newest.max(t))
    })
}

#[cfg(test)]
// Some of these use symlinks, file modes or shell commands, which are Unix only.
#[cfg_attr(not(unix), allow(dead_code, unused_imports))]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;

    /// Settings' default days, what the plan tests sweep by.
    const IDLE: Duration = Duration::from_secs(3 * 24 * 60 * 60);

    fn temp() -> PathBuf {
        let d = crate::testdir::for_this_test("sweep");
        fs::create_dir_all(&d).unwrap();
        d.canonical().unwrap()
    }

    fn file(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }

    fn git(dir: &Path, args: &[&str]) {
        fs::create_dir_all(dir).unwrap();
        let out = crate::sys::command("git").arg("-C").arg(dir).args(crate::testdir::NO_MAINTENANCE).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    /// A clone with Rust, web and iOS build output.
    fn clone(dir: &Path) {
        git(dir, &["init", "-q"]);
        for f in ["Cargo.toml", "src/main.rs", "ios/App/App.swift", "frontend/package.json"] {
            file(&dir.join(f));
        }
        for f in ["target/debug/app", "frontend/node_modules/vite/index.js", "ios/build/App.app/App", "ios/DerivedData/x", "Pkg/.build/x"] {
            file(&dir.join(f));
        }
    }

    /// A clone of `remote`, as `.git/config` names it.
    fn clone_of(dir: &Path, remote: &str) {
        clone(dir);
        fs::write(dir.join(".git/config"), format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {remote}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n")).unwrap();
    }

    /// On Unix a backslash is a plain character, so this workspace is a real folder: listing it shows the id is
    /// used before it is checked, which on Windows replaces the storage folder and opens the share.
    #[cfg(unix)]
    #[allow(clippy::join_absolute_paths, reason = "a plain name on Unix")]
    #[test]
    fn a_main_clone_is_never_listed_for_an_agent_id_that_isnt_plain() {
        let storage = temp();
        let share = r"\\host\share";
        clone_of(&storage.join(share).join("loft"), "https://github.com/o/loft.git");
        clone_of(&storage.join("a").join("loft"), "https://github.com/o/loft.git");
        let projects = ["loft".to_string()];
        assert!(inside(&storage, "a", "loft", &projects, false).is_ok());
        assert_eq!(inside(&storage, share, "loft", &projects, false).err().as_deref(), Some("not in a workspace"));
    }

    fn later() -> SystemTime {
        SystemTime::now() + Duration::from_secs(4 * 24 * 60 * 60)
    }

    /// Plans and removes everything, as the daily sweep does.
    fn sweep(storage: &Path, only: Option<&str>, busy: &dyn Fn(&str) -> bool, now: SystemTime, idle: Duration) -> Log {
        sweep_with(storage, only, busy, now, idle, &|_| false)
    }

    /// `sweep`, with all the Build cache of the agents `cache` names going, as at the end of a ticket for reviewers.
    fn sweep_with(storage: &Path, only: Option<&str>, busy: &dyn Fn(&str) -> bool, now: SystemTime, idle: Duration, cache: &dyn Fn(&str) -> bool) -> Log {
        let _anew = Anew::start();
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let p = untracked(rt.handle(), plan(storage, only, busy, now, idle, cache));
        let mut log = Log { skipped: p.skipped, ..Default::default() };
        let root = storage.canonical().unwrap();
        apply(&root, p.folders, busy, now, &no_ticket, &build_of(&root), &no_clone, &mut log, &|_| {});
        log
    }

    /// The sweep's git check of a build folder with git repos in it, on a runtime of its own.
    fn build_of(root: &Path) -> impl Fn(&Path, &str) -> crate::git_check::GitCheck + '_ {
        move |path, rel| std::thread::scope(|s| s.spawn(|| tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(crate::git_check::build_folder(root, path, rel))).join().unwrap())
    }

    /// The git check of a build folder, for a sweep that plans none with git repos in it.
    fn no_build(path: &Path, rel: &str) -> crate::git_check::GitCheck {
        unreachable!("no check of the build folder {rel} ({})", path.display())
    }

    /// Check, for a sweep that plans no whole clone.
    fn no_clone(id: &str, rel: &str) -> crate::git_check::GitCheck {
        unreachable!("no check of the clone {id}/{rel}")
    }

    /// A ticket's state, for a sweep with no `scratch/<n>` entry.
    fn no_ticket(id: &str, n: u64) -> Ticket {
        unreachable!("no ticket asked about for {id}/scratch/{n}")
    }

    impl Log {
        fn removed_paths(&self) -> Vec<PathBuf> {
            self.lines.iter().filter(|l| l.error.is_none()).map(|l| l.path.clone()).collect()
        }
    }

    /// One case per rule and marker: (folder, marker beside it, `None` for a rule with no marker). To teach the
    /// sweep a new stack, add its row to `RULES` and a case here (docs/sweep-rules.md).
    const CASES: &[(&str, Option<&str>)] = &[
        ("target", Some("Cargo.toml")),
        (".cargo-build", None),
        ("target/*/incremental", Some("Cargo.toml")),
        (".cargo-build/*/incremental", None),
        ("node_modules", None),
        ("node_modules/.cache", None),
        (".next", Some("package.json")),
        (".next/cache", Some("package.json")),
        (".turbo", Some("package.json")),
        (".nx/cache", Some("nx.json")),
        ("dist", Some("package.json")),
        ("*.tsbuildinfo", None),
        (".nuxt", Some("package.json")),
        (".expo", Some("app.json")),
        (".expo", Some("package.json")),
        ("bin", Some("App.csproj")),
        ("bin", Some("App.fsproj")),
        ("bin", Some("App.vbproj")),
        ("obj", Some("App.csproj")),
        ("target", Some("pom.xml")),
        ("build", Some("build.gradle")),
        ("build", Some("build.gradle.kts")),
        ("build", Some("settings.gradle")),
        ("build", Some("settings.gradle.kts")),
        (".gradle", Some("build.gradle")),
        (".cxx", Some("build.gradle")),
        ("Pods", Some("Podfile")),
        ("Carthage/Build", Some("Cartfile")),
        ("DerivedData", None),
        ("ios/build", None),
        (".build", None),
        ("build", Some("pubspec.yaml")),
        (".dart_tool", Some("pubspec.yaml")),
        (".venv", Some("pyproject.toml")),
        (".venv", Some("requirements.txt")),
        (".venv", Some("requirements-dev.txt")),
        (".venv", Some("setup.py")),
        (".venv", Some("setup.cfg")),
        (".venv", Some("Pipfile")),
        ("__pycache__", None),
        (".pytest_cache", None),
        (".mypy_cache", None),
        (".ruff_cache", None),
    ];

    /// `folder` as a path in a clone: a `*` file name is `web/tsconfig…`, a `*` folder is `debug`.
    fn case_path(folder: &str) -> String {
        match folder.rsplit('/').next().is_some_and(|n| n.contains('*')) {
            true => folder.replace('*', "web/tsconfig"),
            false => folder.replace('*', "debug"),
        }
    }

    /// A clone holding `folder` (with a file in it; a file of that name for a `*` rule, in `web/`) and, beside it,
    /// `marker`; whether a sweep removes the folder, or the build folder it is in (`.next` for `.next/cache`).
    fn swept(folder: &str, marker: Option<&str>) -> bool {
        let storage = temp();
        let clone = storage.join("agent/app");
        git(&clone, &["init", "-q"]);
        file(&clone.join("src/Program.cs"));
        let folder = &case_path(folder);
        if folder.contains("web/") {
            file(&clone.join(folder));
        } else {
            file(&clone.join(folder).join("out.bin"));
        }
        if let Some(m) = marker {
            let base = clone.join(folder).ancestors().nth(folder.split('/').count()).unwrap().to_path_buf();
            file(&base.join(m));
        }
        // As the stack's own .gitignore has it: `dist`, `build`, `bin` and `obj` go only when git ignores them.
        fs::write(clone.join(".gitignore"), format!("/{folder}\n")).unwrap();
        let log = sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(clone.join("src/Program.cs").exists(), "source files stay");
        log.removed_paths().iter().any(|p| clone.join(folder).starts_with(p))
    }

    /// Each Build cache rule's folder, built today in a clone beside its marker, with a fresh file next to it in the
    /// build folder it is in (or in the clone): what a sweep at the end of a ticket removes when `reviewer`.
    fn cache_swept(folder: &str, marker: Option<&str>, reviewer: bool) -> Vec<String> {
        let storage = temp();
        let clone = storage.join("agent/app");
        git(&clone, &["init", "-q"]);
        let folder = case_path(folder);
        file(&clone.join(&folder).join("cache.bin"));
        file(&clone.join(&folder).parent().unwrap().join("kept.bin"));
        if let Some(m) = marker {
            file(&clone.join(&folder).ancestors().nth(folder.split('/').count()).unwrap().join(m));
        }
        fs::write(clone.join(".gitignore"), format!("/{folder}\n")).unwrap();
        let log = sweep_with(&storage, None, &|_| false, SystemTime::now(), IDLE, &|id| reviewer && id == "agent");
        assert!(clone.join(&folder).parent().unwrap().join("kept.bin").exists(), "{folder}: the rest of the build output stays");
        log.lines.iter().filter(|l| l.error.is_none()).map(|l| l.rel.clone()).collect()
    }

    #[test]
    fn at_the_end_of_a_ticket_a_reviewer_s_build_cache_goes_whatever_its_age_and_a_dev_s_stays() {
        let caches: Vec<_> = CASES.iter().filter(|(f, _)| RULES.iter().any(|r| r.cache && r.folder == *f)).collect();
        assert_eq!(caches.len(), 6);
        for (folder, marker) in caches {
            assert_eq!(cache_swept(folder, *marker, true), [format!("app/{}", case_path(folder))], "{folder}");
            assert!(cache_swept(folder, *marker, false).is_empty(), "{folder}: a dev's stays");
        }
    }

    #[test]
    fn a_reviewer_s_young_deps_and_node_modules_stay_and_old_build_output_goes_once() {
        let storage = temp();
        let ws = storage.join("qa");
        clone(&ws.join("loft"));
        cargo_build(&ws);
        file(&ws.join("loft/frontend/node_modules/.cache/vite/x"));
        file(&ws.join("loft/frontend/.next/cache/webpack/x"));
        file(&ws.join("loft/frontend/.next/server/page.js"));
        let l = sweep_with(&storage, None, &|_| false, SystemTime::now(), IDLE, &|_| true);
        let mut rels: Vec<_> = l.lines.iter().filter(|x| x.error.is_none()).map(|x| x.rel.as_str()).collect();
        rels.sort();
        assert_eq!(rels, [".cargo-build/debug/incremental", ".cargo-build/release/incremental", ".cargo-build/x86_64-pc-windows-msvc/debug/incremental", "loft/frontend/.next/cache", "loft/frontend/node_modules/.cache"]);
        for kept in [".cargo-build/debug/deps/libx.rlib", ".cargo-build/x86_64-pc-windows-msvc/debug/deps/libz.rlib", "loft/frontend/node_modules/vite/index.js", "loft/frontend/.next/server/page.js", "loft/target/debug/app"] {
            assert!(ws.join(kept).exists(), "{kept} removed");
        }

        // Old enough, a build folder goes whole, its cache with it, logged once.
        file(&ws.join("loft/frontend/.next/cache/webpack/x"));
        let l = sweep_with(&storage, None, &|_| false, later(), IDLE, &|_| true);
        assert!(l.lines.iter().any(|x| x.rel == "loft/frontend/.next"), "{:?}", l.lines);
        assert!(l.lines.iter().all(|x| x.error.is_none() && !x.rel.ends_with("/cache")), "{:?}", l.lines);
    }

    #[test]
    fn every_rule_is_swept_beside_its_marker_and_kept_without_it() {
        for rule in RULES {
            assert!(CASES.iter().any(|(f, _)| *f == rule.folder), "{} has no case in CASES", rule.folder);
        }
        for (folder, marker) in CASES {
            assert!(swept(folder, *marker), "{folder} beside {marker:?} should be swept");
            if marker.is_some() {
                assert!(!swept(folder, None), "{folder} with no marker should stay");
            }
        }
    }

    /// A clone with a stale `Pods/` beside its `Podfile`.
    fn pods_clone() -> (PathBuf, PathBuf) {
        let storage = temp();
        let clone = storage.join("agent/app");
        git(&clone, &["init", "-q"]);
        file(&clone.join("Podfile"));
        file(&clone.join("Pods/Lib/lib.m"));
        (storage, clone)
    }

    #[test]
    fn a_folder_git_tracks_is_kept_and_logged_and_the_same_folder_untracked_goes() {
        let (storage, clone) = pods_clone();
        git(&clone, &["add", "Podfile", "Pods"]);
        let log = sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(clone.join("Pods/Lib/lib.m").exists());
        assert!(log.skipped.contains(&skip("agent", "app/Pods", "tracked by git")), "{:?}", log.skipped);

        let (storage, clone) = pods_clone();
        git(&clone, &["add", "Podfile"]);
        let log = sweep(&storage, None, &|_| false, later(), IDLE);
        assert_eq!(log.removed_paths(), [clone.join("Pods")]);
    }

    #[test]
    fn a_build_file_git_tracks_is_kept() {
        let storage = temp();
        let clone = storage.join("agent/app");
        git(&clone, &["init", "-q"]);
        file(&clone.join("web/tsconfig.tsbuildinfo"));
        file(&clone.join("web/old.tsbuildinfo"));
        git(&clone, &["add", "web/tsconfig.tsbuildinfo"]);
        let log = sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(clone.join("web/tsconfig.tsbuildinfo").exists());
        assert!(log.skipped.contains(&skip("agent", "app/web/tsconfig.tsbuildinfo", "tracked by git")), "{:?}", log.skipped);
        assert_eq!(log.removed_paths(), [clone.join("web/old.tsbuildinfo")]);
    }

    #[test]
    fn a_file_named_like_a_folder_rule_is_kept() {
        // A cache inside another rule's folder (`.next/cache`) goes with that folder.
        let inside_another = |f: &str| CASES.iter().any(|(g, _)| f.starts_with(&format!("{g}/")));
        for (folder, marker) in CASES.iter().filter(|(f, _)| !f.contains('*') && !inside_another(f)) {
            let storage = temp();
            let clone = storage.join("agent/app");
            git(&clone, &["init", "-q"]);
            file(&clone.join(folder));
            if let Some(m) = marker {
                file(&clone.join(folder).ancestors().nth(folder.split('/').count()).unwrap().join(m));
            }
            let log = sweep(&storage, None, &|_| false, later(), IDLE);
            assert!(clone.join(folder).is_file(), "a file named {folder} beside {marker:?} should stay");
            assert!(log.removed_paths().is_empty(), "{folder}: {:?}", log.removed_paths());
        }
        // And a folder named like a file rule is somebody's folder.
        let storage = temp();
        let clone = storage.join("agent/app");
        git(&clone, &["init", "-q"]);
        file(&clone.join("web/old.tsbuildinfo/notes.txt"));
        sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(clone.join("web/old.tsbuildinfo/notes.txt").exists());
    }

    #[test]
    fn a_folder_in_a_clone_git_can_t_be_asked_about_is_kept() {
        let (storage, clone) = pods_clone();
        // A config key outside Check's allowlist: git isn't run.
        git(&clone, &["config", "filter.x.clean", "cat"]);
        let log = sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(clone.join("Pods/Lib/lib.m").exists());
        assert!(log.skipped.contains(&skip("agent", "app/Pods", "git can't say whether it tracks it")), "{:?}", log.skipped);
    }

    #[test]
    fn a_bare_build_dist_or_bin_with_no_marker_is_never_swept() {
        for folder in ["build", "dist", "bin", "obj", "out", "target"] {
            assert!(!swept(folder, None), "{folder}");
        }
        // The wrong stack's marker doesn't count.
        assert!(!swept("bin", Some("Cargo.toml")));
        assert!(!swept("build", Some("package.json")));
    }

    #[test]
    fn an_untracked_dist_goes_only_when_git_ignores_it() {
        for ignored in [false, true] {
            let storage = temp();
            let clone = storage.join("agent/app");
            git(&clone, &["init", "-q"]);
            file(&clone.join("web/package.json"));
            file(&clone.join("web/dist/index.html"));
            if ignored {
                fs::write(clone.join(".gitignore"), "dist/\n").unwrap();
            }
            let log = sweep(&storage, None, &|_| false, later(), IDLE);
            assert_eq!(clone.join("web/dist/index.html").exists(), !ignored, "ignored: {ignored}: {:?}", log.skipped);
            assert_eq!(log.skipped.contains(&skip("agent", "app/web/dist", "git doesn't ignore it")), !ignored, "{:?}", log.skipped);
        }
        // Outside any repo nothing ignores it.
        let storage = temp();
        file(&storage.join("agent/web/package.json"));
        file(&storage.join("agent/web/dist/index.html"));
        sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(storage.join("agent/web/dist/index.html").exists());
    }

    #[test]
    fn a_dotnet_projects_stale_bin_and_obj_are_planned_and_go_with_the_sweep() {
        let storage = temp();
        let ws = storage.join("agent");
        for f in ["Api/Api.csproj", "Api/Program.cs", "Api/bin/Debug/Api.dll", "Api/obj/project.assets.json", ".gitignore"] {
            file(&ws.join("app").join(f));
        }
        fs::write(ws.join("app/.gitignore"), "bin/\nobj/\n").unwrap();
        git(&ws.join("app"), &["init", "-q"]);
        let planned = plan(&storage, None, &|_| false, later(), IDLE, &|_| false);
        let rels: Vec<&str> = planned.folders.iter().map(|f| f.rel.as_str()).collect();
        assert!(rels.contains(&"app/Api/bin") && rels.contains(&"app/Api/obj"), "{rels:?}");
        let log = sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(!ws.join("app/Api/bin").exists() && !ws.join("app/Api/obj").exists());
        assert!(ws.join("app/Api/Program.cs").exists() && ws.join("app/Api/Api.csproj").exists());
        assert!(log.removed_paths().len() >= 2);
    }

    async fn preview_of(st: &AppState, agent: Option<&str>) -> Vec<Item> {
        let q = agent.map(|a| format!("/?agent={a}")).unwrap_or("/".into());
        let axum::Json(l) = preview(axum::extract::State(st.clone()), axum::extract::Query::try_from_uri(&q.parse().unwrap()).unwrap()).await;
        l.items
    }

    /// What `POST /api/workspaces/clean/check` answers for `rel` of the agent.
    async fn checked(st: &AppState, agent: &str, rel: &str) -> crate::git_check::GitCheck {
        let projects = projects(st).remove(agent).unwrap_or_default();
        crate::git_check::run(&st.cfg.storage_dir, agent, rel, &projects).await
    }

    async fn folders_of(st: &AppState, agent: &str, rel: &str) -> Result<Vec<Item>, axum::http::StatusCode> {
        let q: axum::http::Uri = format!("/?agent={agent}&rel={rel}").parse().unwrap();
        folders(axum::extract::State(st.clone()), axum::extract::Query::try_from_uri(&q).unwrap()).await.map(|j| j.0.items).map_err(|e| e.0)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_top_level_folder_holding_a_repo_goes_only_when_each_repo_in_it_is_safe() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Holder");
        let ws = crate::agents::workspace(&st, &a.id);
        let demo = ws.join("projects/demo");
        git(&demo, &["init", "-q"]);
        file(&demo.join("a.txt"));
        git(&demo, &["add", "a.txt"]);
        git(&demo, &["-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "-m", "a"]);
        git(&ws.join("empty/repo"), &["init", "-q"]);

        let items = preview_of(&st, Some(&a.id)).await;
        let by = |rel: &str| items.iter().find(|i| i.rel == rel).unwrap_or_else(|| panic!("no {rel}: {items:?}")).clone();
        let projects = by("projects");
        assert!(!projects.ticked && projects.blocked.starts_with("demo: "), "{projects:?}");
        let empty = by("empty");
        assert!(empty.ticked && empty.blocked.is_empty(), "{empty:?}");

        let log = clean_paths(&st, Some(&a.id), vec![projects.path.clone(), empty.path.clone()]).await;
        assert!(demo.join("a.txt").exists(), "{:?}", log.lines);
        assert!(log.skipped.iter().any(|s| s.rel == "projects" && s.reason.starts_with("kept: demo: ")), "{:?}", log.skipped);
        assert_eq!(removed_rels(&log), ["empty"]);
    }

    /// A build folder ticked by hand inside a clone goes only when the repos in it are safe, as in the sweep.
    #[tokio::test(flavor = "multi_thread")]
    async fn clean_checks_the_repos_in_a_build_folder_ticked_in_a_clone() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Venv");
        let a = st.db.update_agent(&a.id, |a| (a.project, a.projects) = ("loft".into(), vec!["loft".into()])).unwrap().unwrap();
        let ws = crate::agents::workspace(&st, &a.id);
        let repo = ws.join("loft");
        clone_of(&repo, "/Users/me/dev/loft");
        file(&repo.join("pyproject.toml"));
        let pkg = repo.join(".venv/src/pkg");
        git(&pkg, &["init", "-q", "-b", "main"]);
        git(&pkg, &["-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "--allow-empty", "-m", "a"]);
        let log = clean_paths(&st, Some(&a.id), vec![repo.join(".venv").canonical().unwrap()]).await;
        assert!(pkg.exists(), "{:?}", log.lines);
        assert_eq!(log.skipped, [skip(&a.id, "loft/.venv", "kept: src/pkg: 1 commit not pushed (main)")]);
    }

    async fn clean_paths(st: &AppState, agent: Option<&str>, paths: Vec<PathBuf>) -> Log {
        clean_anyway(st, agent, paths, vec![]).await
    }

    async fn clean_anyway(st: &AppState, agent: Option<&str>, paths: Vec<PathBuf>, anyway: Vec<Anyway>) -> Log {
        let axum::Json(l) = clean(axum::extract::State(st.clone()), axum::Json(CleanBody { agent: agent.map(Into::into), paths, anyway })).await;
        l
    }

    /// An agent named `name` working in `loft`, its workspace with a main clone of loft, an older second clone of
    /// it, a worktree, notes, uploads, `.cargo-build/`, a log file and scratch.
    fn workspace_with_everything(st: &AppState, name: &str) -> (crate::db::Agent, PathBuf) {
        let a = crate::tasks::tests::agent(st, name);
        let a = st.db.update_agent(&a.id, |a| (a.project, a.projects) = ("loft".into(), vec!["loft".into()])).unwrap().unwrap();
        let ws = crate::agents::workspace(st, &a.id);
        clone_of(&ws.join("loft"), "/Users/me/dev/loft");
        clone_of(&ws.join("loft-old"), "git@github.com:me/loft.git");
        file(&ws.join("wt/src/main.rs"));
        fs::write(ws.join("wt/.git"), "gitdir: ../loft/.git/worktrees/wt\n").unwrap();
        file(&ws.join("notes/plan.md"));
        file(&ws.join("uploads/1.png"));
        file(&ws.join(".cargo-build/debug/deps/x.rlib"));
        fs::write(ws.join("dev.log"), vec![b'x'; 5000]).unwrap();
        file(&ws.join("scratch/out.json"));
        (a, ws.canonical().unwrap())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_lists_a_workspace_s_top_level_items_with_kind_size_change_and_command() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        age_by(&ws.join("scratch"), Duration::from_secs(5 * 60 * 60));
        let items = preview_of(&st, Some(&a.id)).await;
        let by = |n: &str| items.iter().find(|i| i.name == n).unwrap_or_else(|| panic!("{n} not listed: {items:?}"));
        let mut names: Vec<_> = items.iter().map(|i| i.name.as_str()).collect();
        names.sort();
        assert_eq!(names, [".cargo-build", "dev.log", "loft", "loft-old", "notes", "scratch/out.json", "uploads", "wt"]);
        // Kinds, and the main clone found from .git/config: of two clones of loft, the one named after it.
        let kinds: Vec<_> = ["loft", "loft-old", "wt", "notes", "dev.log"].iter().map(|n| by(n).kind).collect();
        assert_eq!(kinds, ["clone", "clone", "worktree", "folder", "file"]);
        let main = by("loft");
        assert_eq!((main.label.as_str(), main.ticked, main.opens, main.blocked.as_str()), ("main clone of loft", false, true, "Uncommitted changes (6 files)"));
        assert!(main.warning.is_empty() && main.note.is_empty());
        assert_eq!((by("notes").label.as_str(), by("notes").ticked), ("reports and notes", false));
        assert_eq!((by("uploads").label.as_str(), by("uploads").ticked), ("chat attachments", false));
        // Everything else starts ticked; the git check locks the other clones and the worktree.
        for n in [".cargo-build", "dev.log"] {
            assert!(by(n).ticked && by(n).label.is_empty() && by(n).blocked.is_empty() && !by(n).opens, "{:?}", by(n));
        }
        // `scratch/` is listed by its entries.
        assert_eq!(by("scratch/out.json").label, "debug output");
        assert_eq!((by("loft-old").ticked, by("loft-old").blocked.as_str()), (false, "Uncommitted changes (6 files)"));
        assert_eq!((by("wt").ticked, by("wt").blocked.as_str()), (false, "Can't check: not a git repo"));
        // Size, last change (the newest file), path and command.
        let log = by("dev.log");
        assert!(log.bytes >= 5000 && log.path == ws.join("dev.log") && log.rel == "dev.log", "{log:?}");
        assert_eq!(log.command, rm_command(&ws.join("dev.log")));
        let age = Local::now() - by("scratch/out.json").changed;
        assert!(age.num_minutes() > 4 * 60 && age.num_minutes() < 6 * 60, "{age}");
        // Biggest first.
        assert!(items.windows(2).all(|w| w[0].bytes >= w[1].bytes));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_with_no_project_starts_with_all_its_clones_unticked() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Dineout Security");
        let a = st.db.update_agent(&a.id, |a| (a.project, a.projects) = (String::new(), vec![])).unwrap().unwrap();
        let ws = crate::agents::workspace(&st, &a.id);
        clone_of(&ws.join("api"), "git@github.com:dineout/api.git");
        clone_of(&ws.join("api-old"), "git@github.com:dineout/api.git");
        file(&ws.join("wt1895/src/x.cs"));
        fs::write(ws.join("wt1895/.git"), "gitdir: ../api/.git/worktrees/wt1895\n").unwrap();
        file(&ws.join("scratch/out.json"));
        let ws = ws.canonical().unwrap();

        let items = preview_of(&st, Some(&a.id)).await;
        let by = |n: &str| items.iter().find(|i| i.name == n).unwrap();
        for n in ["api", "api-old", "wt1895"] {
            let i = by(n);
            assert_eq!((i.label.as_str(), i.ticked, i.blocked.as_str(), i.opens), ("agent has no project: can't tell its main clone", false, i.blocked.as_str(), false), "{i:?}");
            assert!(!i.blocked.is_empty(), "{i:?}");
        }
        assert!(by("scratch/out.json").ticked);
        // Its changes aren't pushed: it stays, and the log says why.
        let l = clean_paths(&st, Some(&a.id), vec![ws.join("api-old")]).await;
        assert_eq!((l.removed, l.skipped.len()), (0, 1), "{l:?}");
        assert!(ws.join("api-old/src/main.rs").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn only_ticked_items_go_and_kept_ones_stay() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        let items = preview_of(&st, Some(&a.id)).await;
        let ticked: Vec<_> = items.iter().filter(|i| i.ticked).map(|i| i.path.clone()).collect();
        let l = clean_paths(&st, Some(&a.id), ticked).await;
        assert_eq!((l.removed, l.failed, l.running), (3, 0, false), "{:?}", l);
        for gone in [".cargo-build", "dev.log", "scratch/out.json"] {
            assert!(!ws.join(gone).exists(), "{gone} stays");
        }
        for kept in ["loft-old/src/main.rs", "wt/src/main.rs", "loft/src/main.rs", "loft/target/debug/app", "notes/plan.md", "uploads/1.png"] {
            assert!(ws.join(kept).exists(), "{kept} removed");
        }
        assert!(l.freed_bytes >= 5000);
        assert!(l.lines.iter().any(|x| x.rel == "dev.log" && x.command == rm_command(&ws.join("dev.log"))));
        // Unticked items can be ticked: notes goes when asked.
        let l = clean_paths(&st, Some(&a.id), vec![ws.join("notes")]).await;
        assert_eq!(l.removed, 1);
        assert!(!ws.join("notes").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_main_clone_opens_level_by_level_and_removing_backend_target_keeps_the_rest() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        file(&ws.join("loft/backend/target/debug/loft"));
        file(&ws.join("loft/backend/src/main.rs"));

        let top = folders_of(&st, &a.id, "loft").await.unwrap();
        let git = top.iter().find(|i| i.name == ".git").unwrap();
        assert_eq!((git.blocked.as_str(), git.ticked, git.opens, git.command.as_str()), ("git history: never deleted", false, false, ""));
        let backend = top.iter().find(|i| i.name == "backend").unwrap();
        assert_eq!((backend.rel.as_str(), backend.ticked, backend.opens), ("loft/backend", false, true));
        assert!(top.iter().all(|i| !i.ticked && i.kind != "file"), "{top:?}");
        let inner = folders_of(&st, &a.id, "loft/backend").await.unwrap();
        let target = inner.iter().find(|i| i.name == "target").unwrap();
        assert!(target.bytes > 0 && target.command == rm_command(&ws.join("loft/backend/target")));

        // Only a main clone opens.
        for rel in ["notes", "loft-old", "loft/.git", "../x", "loft/../notes"] {
            assert_eq!(folders_of(&st, &a.id, rel).await.err(), Some(axum::http::StatusCode::BAD_REQUEST), "{rel} opened");
        }

        let l = clean_paths(&st, Some(&a.id), vec![target.path.clone(), ws.join("loft"), ws.join("loft/.git"), ws.join("loft/.git/HEAD")]).await;
        assert_eq!(l.removed, 1, "{l:?}");
        assert!(!ws.join("loft/backend/target").exists());
        for kept in ["loft/backend/src/main.rs", "loft/.git/HEAD", "loft/target/debug/app", "loft/src/main.rs"] {
            assert!(ws.join(kept).exists(), "{kept} removed");
        }
        let reasons: Vec<_> = l.skipped.iter().map(|s| (s.rel.as_str(), s.reason.as_str())).collect();
        assert_eq!(reasons, [("loft", "kept: Uncommitted changes (7 files)"), ("loft/.git", "git history: never deleted"), ("loft/.git/HEAD", "git history: never deleted")]);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn clean_refuses_paths_outside_the_workspace_through_symlinks_or_of_another_agent() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        let (b, other) = workspace_with_everything(&st, "Other");
        let outside = temp().join("keep");
        file(&outside.join("x"));
        std::os::unix::fs::symlink(&outside, ws.join("link")).unwrap();
        file(&ws.join("loft/real/target/x"));
        std::os::unix::fs::symlink(ws.join("loft/real"), ws.join("loft/linked")).unwrap();

        let items = preview_of(&st, Some(&a.id)).await;
        let link = items.iter().find(|i| i.name == "link").unwrap();
        assert_eq!((link.kind, link.blocked.as_str(), link.ticked), ("symlink", "symlink", false));

        let paths = vec![ws.join("link"), ws.join("link/x"), ws.join("loft/linked/target"), outside.clone(), ws.join("scratch/../notes"), other.join("scratch"), ws.clone()];
        let l = clean_paths(&st, Some(&a.id), paths).await;
        assert_eq!(l.removed, 0, "{l:?}");
        assert!(outside.join("x").exists() && ws.join("loft/real/target/x").exists() && ws.join("notes/plan.md").exists() && other.join("scratch").exists());
        let reasons: Vec<_> = l.skipped.iter().map(|s| s.reason.as_str()).collect();
        assert_eq!(reasons, ["symlink", "symlink", "symlink", "outside agent-local-storage", "not a plain path", "another agent's", "not in a workspace"]);
        // Clean all takes any agent's.
        let l = clean_paths(&st, None, vec![other.join("scratch")]).await;
        assert_eq!((l.removed, l.lines[0].agent.as_str()), (1, b.id.as_str()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_path_spelled_unlike_the_disk_is_refused_whatever_its_case_or_unicode_form() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        let nfc = "caf\u{e9}";
        file(&ws.join(nfc).join("x"));
        let root = ws.parent().unwrap().to_path_buf();
        let upper = root.join(a.id.to_uppercase());
        let paths = vec![ws.join("loft/.GIT"), ws.join("loft/.Git/objects"), ws.join("LOFT"), ws.join("Loft/frontend"), ws.join("cafe\u{301}"), upper.join("loft"), upper.join("scratch")];
        // Clean on the agent, and Clean all while it runs: the uppercase id names it too on APFS.
        let l = clean_paths(&st, Some(&a.id), paths.clone()).await;
        assert_eq!(l.removed, 0, "{l:?}");
        st.rt.lock().unwrap().running.insert(a.id.clone(), Default::default());
        let l = clean_paths(&st, None, paths).await;
        assert_eq!(l.removed, 0, "{l:?}");
        st.rt.lock().unwrap().running.remove(&a.id);
        for kept in ["loft/.git/HEAD", "loft/src/main.rs", "loft/frontend/node_modules/vite/index.js", "scratch/out.json", "loft-old/src/main.rs"] {
            assert!(ws.join(kept).exists(), "{kept} removed");
        }
        assert!(ws.join(nfc).join("x").exists());
        for rel in ["loft/.GIT", "LOFT", "Loft/frontend"] {
            assert_eq!(folders_of(&st, &a.id, rel).await.err(), Some(axum::http::StatusCode::BAD_REQUEST), "{rel} opened");
        }
        assert_eq!(folders_of(&st, &a.id.to_uppercase(), "loft").await.err(), Some(axum::http::StatusCode::BAD_REQUEST));
        // The on-disk spelling still goes.
        let l = clean_paths(&st, Some(&a.id), vec![ws.join(nfc)]).await;
        assert_eq!(l.removed, 1, "{l:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_working_agent_s_items_cant_be_ticked_and_are_checked_again_at_removal() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        let idle = preview_of(&st, Some(&a.id)).await;
        st.rt.lock().unwrap().running.insert(a.id.clone(), Default::default());
        let items = preview_of(&st, None).await;
        assert!(items.iter().filter(|i| i.agent == a.id).all(|i| i.blocked == "Working" && !i.ticked), "{items:?}");
        assert!(folders_of(&st, &a.id, "loft").await.unwrap().iter().all(|i| !i.blocked.is_empty()));
        // A clean confirmed from before it started leaves its items.
        let l = clean_paths(&st, Some(&a.id), idle.iter().filter(|i| i.ticked).map(|i| i.path.clone()).collect()).await;
        assert_eq!((l.removed, l.failed), (0, 3));
        assert!(l.lines.iter().all(|x| x.error.as_deref() == Some("agent started working") && x.bytes == 0));
        assert!(ws.join("scratch").exists() && ws.join("wt").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_sweep_at_the_end_of_a_ticket_takes_the_build_cache_of_code_reviewer_qa_and_security_only() {
        let st = crate::tasks::tests::state();
        let ws: Vec<(&str, PathBuf)> = ["code_reviewer", "qa", "security", "dev", "designer"]
            .into_iter()
            .map(|role| {
                let a = crate::tasks::tests::agent(&st, role);
                st.db.update_agent(&a.id, |a| a.role = role.into()).unwrap();
                let ws = crate::agents::workspace(&st, &a.id);
                cargo_build(&ws);
                (role, ws)
            })
            .collect();
        let cached = |ws: &Path| ws.join(".cargo-build/debug/incremental").exists();

        run(&st, None, None, None).await;
        assert!(ws.iter().all(|(_, ws)| cached(ws)), "the daily sweep keeps a young cache");

        run(&st, None, None, Some(&[])).await;
        for (role, ws) in &ws {
            assert_eq!(cached(ws), !drops_build_cache(role), "{role}");
            assert_eq!(ws.join(".cargo-build/x86_64-pc-windows-msvc/debug/incremental").exists(), !drops_build_cache(role), "{role}'s for another target");
            assert!(ws.join(".cargo-build/debug/deps/libx.rlib").exists(), "{role}'s deps stay");
        }
        assert_eq!(ws.iter().filter(|(r, _)| drops_build_cache(r)).count(), 3);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_sweep_at_a_ticket_s_end_waits_for_each_agent_s_run_and_runs_once_for_tickets_ending_back_to_back() {
        let st = crate::tasks::tests::state();
        let agent = |role: &str| {
            let a = crate::tasks::tests::agent(&st, role);
            st.db.update_agent(&a.id, |a| a.role = role.into()).unwrap();
            let ws = crate::agents::workspace(&st, &a.id);
            cargo_build(&ws);
            (a.id, ws)
        };
        let ((qa, qa_ws), (sec, sec_ws), (_, other_ws)) = (agent("qa"), agent("security"), agent("code_reviewer"));
        let cached = |ws: &Path| ws.join(".cargo-build/debug/incremental").exists();
        let working = |id: &str| st.rt.lock().unwrap().running.insert(id.to_string(), std::sync::Arc::new(tokio::sync::Notify::new()));
        working(&qa);
        working(&sec);

        ticket_ended(&st, ended("#5"), &[qa.clone(), sec.clone()]);
        ticket_ended(&st, ended("#6"), &[sec.clone(), qa.clone()]);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(cached(&qa_ws) && cached(&sec_ws), "nothing goes while they work");
        let two = vec![ended("#5"), ended("#6")];
        assert_eq!(st.rt.lock().unwrap().sweep_queue, vec![(qa.clone(), two.clone()), (sec.clone(), two.clone())], "one sweep each");

        // Security's run ends: its sweep runs right after, once, for both tickets.
        st.rt.lock().unwrap().running.remove(&sec);
        run_left(&st, &sec);
        let start = Instant::now();
        while cached(&sec_ws) && start.elapsed() < Duration::from_secs(10) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!cached(&sec_ws), "swept once out of its run");
        let _one = RUNNING.lock().await;
        let axum::Json(l) = log(axum::extract::State(st.clone()), Default::default()).await;
        assert_eq!(l.what, "Sweep at ticket end #5, #6");
        assert!(l.lines.iter().all(|line| line.agent == sec), "{l:?}");
        assert!(cached(&qa_ws), "QA still works");
        assert!(cached(&other_ws), "not one of the tickets' agents");
        assert_eq!(st.rt.lock().unwrap().sweep_queue, vec![(qa.clone(), two)]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_scratch_of_a_ticket_the_delivery_closes_goes_once_its_agents_are_out_of_their_run_whatever_its_age() {
        let st = crate::tasks::tests::state();
        let (dev, dev_ws, fake) = scratch_agent(&st, "Dev");
        let qa = crate::tasks::tests::agent(&st, "QA");
        let qa = st.db.update_agent(&qa.id, |a| (a.project, a.projects) = ("loft".into(), vec!["loft".into()])).unwrap().unwrap();
        let qa_ws = crate::agents::workspace(&st, &qa.id);
        // #413 is open on GitHub: the Delivery, not GitHub, says the ticket is done. Written a moment ago.
        for ws in [&dev_ws, &qa_ws] {
            file(&ws.join("scratch/413/out.log"));
            fs::write(ws.join("scratch/413/big.bin"), vec![1u8; 64 * 1024]).unwrap();
            file(&ws.join("scratch/413r2/out.log"));
        }
        // Other tickets' scratch: #412 merged on GitHub with no Delivery closing it, #41 shares a prefix, and a loose one.
        for rel in ["scratch/412/out.log", "scratch/41/out.log", "scratch/4130/out.log", "scratch/foo/out.log"] {
            file(&dev_ws.join(rel));
        }
        let running = |id: &str| st.rt.lock().unwrap().running.insert(id.to_string(), std::sync::Arc::new(tokio::sync::Notify::new()));
        running(&dev.id);
        running(&qa.id);

        ticket_ended(&st, ended("octo/loft#413"), &[dev.id.clone(), qa.id.clone()]);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(dev_ws.join("scratch/413").exists() && qa_ws.join("scratch/413").exists(), "nothing goes while they work");

        // The Dev's run ends: its scratch of #413 goes, QA's waits for QA's run.
        st.rt.lock().unwrap().running.remove(&dev.id);
        run_left(&st, &dev.id);
        let start = Instant::now();
        while dev_ws.join("scratch/413r2").exists() && start.elapsed() < Duration::from_secs(10) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!dev_ws.join("scratch/413").exists() && !dev_ws.join("scratch/413r2").exists());
        for rel in ["scratch/412", "scratch/41", "scratch/4130", "scratch/foo"] {
            assert!(dev_ws.join(rel).exists(), "{rel} keeps its own rules");
        }
        assert!(qa_ws.join("scratch/413").exists() && qa_ws.join("scratch/413r2").exists(), "QA still works");
        assert!(!fake.seen("/repos/octo/loft/issues/").iter().any(|s| s.path == "/repos/octo/loft/issues/413"), "GitHub isn't asked about #413");
        {
            let _one = RUNNING.lock().await;
            let axum::Json(l) = log(axum::extract::State(st.clone()), Default::default()).await;
            assert_eq!(l.what, "Sweep at ticket end octo/loft#413");
            assert_eq!(removed_rels(&l), ["scratch/413", "scratch/413r2"]);
            let line = l.lines.iter().find(|x| x.rel == "scratch/413").unwrap();
            assert!(line.bytes >= 64 * 1024 && line.agent == dev.id, "{line:?}");
            assert!(l.skipped.contains(&skip(&dev.id, "scratch/412", "younger than 1 day")), "{:?}", l.skipped);
        }

        st.rt.lock().unwrap().running.remove(&qa.id);
        run_left(&st, &qa.id);
        let start = Instant::now();
        while qa_ws.join("scratch/413r2").exists() && start.elapsed() < Duration::from_secs(10) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!qa_ws.join("scratch/413").exists() && !qa_ws.join("scratch/413r2").exists(), "QA's goes after its run");
        assert!(st.rt.lock().unwrap().sweep_queue.is_empty());
    }

    /// Ticket `tag` of the project octo/loft, ended.
    fn ended(tag: &str) -> Ended {
        Ended { id: format!("octo/loft{}", &tag[tag.find('#').unwrap()..]), tag: tag.into() }
    }

    /// An agent whose workspace holds a `scratch/<n>` of 1000 bytes for each of `tickets`.
    fn worked_on(st: &AppState, name: &str, tickets: &[u64]) -> String {
        let a = crate::tasks::tests::agent(st, name);
        for n in tickets {
            let dir = crate::agents::workspace(st, &a.id).join(format!("scratch/{n}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("out.log"), vec![1u8; 1000]).unwrap();
        }
        a.id
    }

    async fn sweep_log(st: &AppState) -> Log {
        log(axum::extract::State(st.clone()), axum::extract::Query(LogOpts { sweep: Some(true) })).await.0
    }

    /// Queues the Sweeps of `ticket`'s end and runs those whose agent is out of a run.
    async fn end(st: &AppState, ticket: Ended, agents: &[&String]) {
        for a in agents {
            queue(&mut st.rt.lock().unwrap().sweep_queue, a, std::slice::from_ref(&ticket));
        }
        tokio::time::timeout(Duration::from_secs(300), sweep_queued(st.clone())).await.expect("an agent goes back in the queue for ever");
    }

    /// Each line's agent and folder.
    fn removals(l: &Log) -> Vec<(&str, &str)> {
        l.lines.iter().map(|x| (x.agent.as_str(), x.rel.as_str())).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_sweeps_at_a_ticket_s_end_share_one_log_with_every_agent_s_lines_after_a_restart_too() {
        let st = crate::tasks::tests::state();
        let (dev, qa) = (worked_on(&st, "Dev", &[7]), worked_on(&st, "QA", &[7]));
        // A skip of the Dev's stays in it.
        fs::create_dir_all(crate::agents::workspace(&st, &dev).join("scratch/notes")).unwrap();
        end(&st, ended("#7"), &[&dev, &qa]).await;

        let l = sweep_log(&st).await;
        assert_eq!((l.what.as_str(), l.title.as_str(), l.running), ("Sweep at ticket end #7", "Sweep at ticket end #7", false));
        assert_eq!(removals(&l), [(dev.as_str(), "scratch/7"), (qa.as_str(), "scratch/7")]);
        assert_eq!((l.removed, l.failed, l.freed_bytes), (2, 0, l.lines.iter().map(|x| x.bytes).sum()));
        assert!(l.lines.iter().all(|x| x.bytes >= 1000), "{:?}", l.lines);
        assert!(l.skipped.iter().any(|s| s.agent == dev && s.rel == "scratch/notes"), "{:?}", l.skipped);
        assert!(serde_json::to_value(&l).unwrap().get("tickets").is_none(), "clients get the log they always got");

        // A restart forgets the log in memory.
        st.rt.lock().unwrap().sweep = Default::default();
        let saved = sweep_log(&st).await;
        assert_eq!(serde_json::to_value(&saved).unwrap(), serde_json::to_value(&l).unwrap());

        // The next Sweep of that ticket goes on with the saved one.
        let sec = worked_on(&st, "Security", &[7]);
        end(&st, ended("#7"), &[&sec]).await;
        let l = sweep_log(&st).await;
        assert_eq!((removals(&l).len(), l.removed, removals(&l)[2]), (3, 3, (sec.as_str(), "scratch/7")));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_in_a_run_at_a_ticket_s_end_joins_its_log_later_and_the_user_s_clean_between_keeps_its_own() {
        let st = crate::tasks::tests::state();
        let (dev, qa) = (worked_on(&st, "Dev", &[7]), worked_on(&st, "QA", &[7, 8]));
        st.rt.lock().unwrap().running.insert(qa.clone(), Default::default());
        end(&st, ended("#7"), &[&dev, &qa]).await;
        assert_eq!(removals(&sweep_log(&st).await), [(dev.as_str(), "scratch/7")]);
        // Another ticket of QA's ends meanwhile.
        end(&st, ended("#8"), &[&qa]).await;

        let ws = crate::agents::workspace(&st, &dev).canonical().unwrap();
        file(&ws.join("dev.log"));
        clean_paths(&st, Some(&dev), vec![ws.join("dev.log")]).await;

        st.rt.lock().unwrap().running.remove(&qa);
        sweep_queued(st.clone()).await;
        let l = sweep_log(&st).await;
        assert_eq!(l.what, "Sweep at ticket end #7, #8");
        let mut of_qa = removals(&l)[1..].to_vec();
        of_qa.sort();
        assert_eq!((removals(&l)[0], of_qa), ((dev.as_str(), "scratch/7"), vec![(qa.as_str(), "scratch/7"), (qa.as_str(), "scratch/8")]));
        assert_eq!(l.removed, 3);
        let clean = log(axum::extract::State(st.clone()), axum::extract::Query(LogOpts { sweep: Some(false) })).await.0;
        assert_eq!((clean.what.as_str(), removals(&clean)), ("Clean", vec![(dev.as_str(), "dev.log")]));
        // The one that ran last is the Sweep.
        assert_eq!(log(axum::extract::State(st.clone()), Default::default()).await.0.what, l.what);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_log_of_two_tickets_keeps_both_when_a_later_sweep_is_of_one() {
        let st = crate::tasks::tests::state();
        let (dev, qa, sec) = (worked_on(&st, "Dev", &[7, 8]), worked_on(&st, "QA", &[8]), worked_on(&st, "Security", &[7]));
        // Both end while the Dev is in a run: one Sweep of its workspace covers them.
        st.rt.lock().unwrap().running.insert(dev.clone(), Default::default());
        end(&st, ended("#7"), &[&dev]).await;
        end(&st, ended("#8"), &[&dev]).await;
        st.rt.lock().unwrap().running.remove(&dev);
        sweep_queued(st.clone()).await;
        assert_eq!(sweep_log(&st).await.title, "Sweep at ticket end #7, #8");

        end(&st, ended("#8"), &[&qa]).await;
        let l = sweep_log(&st).await;
        assert_eq!((l.what.as_str(), l.title.as_str()), ("Sweep at ticket end #7, #8", "Sweep at ticket end #7, #8"));
        assert_eq!((l.lines.len(), removals(&l)[2]), (3, (qa.as_str(), "scratch/8")));

        // QA's Sweep wasn't of #7, but the log still is.
        end(&st, ended("#7"), &[&sec]).await;
        let l = sweep_log(&st).await;
        assert_eq!(l.title, "Sweep at ticket end #7, #8");
        assert_eq!((l.removed, removals(&l)[2..].to_vec()), (4, vec![(qa.as_str(), "scratch/8"), (sec.as_str(), "scratch/7")]));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_swept_twice_for_a_ticket_has_each_skip_once_in_its_log() {
        let st = crate::tasks::tests::state();
        let dev = worked_on(&st, "Dev", &[7]);
        let scratch = crate::agents::workspace(&st, &dev).join("scratch");
        fs::create_dir_all(scratch.join("notes")).unwrap();
        end(&st, ended("#7"), &[&dev]).await;
        // It writes there again, and the ticket ends again.
        file(&scratch.join("7/out.log"));
        fs::create_dir_all(scratch.join("more")).unwrap();
        end(&st, ended("#7"), &[&dev]).await;

        let l = sweep_log(&st).await;
        assert_eq!(removals(&l), [(dev.as_str(), "scratch/7"); 2], "swept twice");
        let skips = |rel: &str| l.skipped.iter().filter(|s| s.agent == dev && s.rel == rel).count();
        assert_eq!((skips("scratch/notes"), skips("scratch/more")), (1, 1), "{:?}", l.skipped);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_daily_sweep_or_one_of_another_ticket_starts_a_new_log() {
        let st = crate::tasks::tests::state();
        let agents: Vec<String> = ["Dev", "QA", "Other"].iter().map(|n| worked_on(&st, n, &[7, 8])).collect();
        let (dev, qa, other) = (&agents[0], &agents[1], &agents[2]);
        end(&st, ended("#7"), &[dev]).await;
        end(&st, ended("#8"), &[qa]).await;
        let l = sweep_log(&st).await;
        assert_eq!((l.what.as_str(), removals(&l)), ("Sweep at ticket end #8", vec![(qa.as_str(), "scratch/8")]));
        // Another project's #8.
        end(&st, Ended { id: "octo/kiln#8".into(), tag: "#8".into() }, &[other]).await;
        assert_eq!(removals(&sweep_log(&st).await), [(other.as_str(), "scratch/8")]);

        run(&st, Some(DAILY), None, None).await;
        let l = sweep_log(&st).await;
        assert_eq!((l.what.as_str(), l.lines.len()), (DAILY, 0));
        // The daily one came between: #8's log is over.
        end(&st, ended("#8"), &[dev]).await;
        let l = sweep_log(&st).await;
        assert_eq!((l.what.as_str(), removals(&l), l.removed), ("Sweep at ticket end #8", vec![(dev.as_str(), "scratch/8")], 1));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_old_line_or_skip_in_a_ticket_end_s_log_doesn_t_queue_its_agent_again() {
        let st = crate::tasks::tests::state();
        let qa = worked_on(&st, "QA", &[7]);
        // Its first Sweep stopped when it started a run.
        let mut before = Log { at: Some(Local::now()), what: "Sweep at ticket end #7".into(), sweep: true, tickets: vec![ended("#7")], skipped: vec![skip(&qa, "", "agent is working")], ..Default::default() };
        let path = crate::agents::workspace(&st, &qa).join("scratch/7");
        before.push(Line { agent: qa.clone(), path, rel: "scratch/7".into(), bytes: 0, error: Some("agent started working".into()), command: String::new(), done: String::new(), anyway: None });
        show_sweep(&st, before);

        end(&st, ended("#7"), &[&qa]).await;
        assert!(st.rt.lock().unwrap().sweep_queue.is_empty());
        let l = sweep_log(&st).await;
        assert_eq!(l.lines.iter().map(|x| x.error.as_deref()).collect::<Vec<_>>(), [Some("agent started working"), None], "swept once");
        assert_eq!((l.removed, l.failed), (1, 1));
        assert_eq!(l.skipped, [skip(&qa, "", "agent is working")]);
    }

    #[test]
    fn a_ticket_s_tag_gives_the_number_its_scratch_goes_by() {
        assert_eq!(tag_number("#7"), Some(7));
        assert_eq!(tag_number("octo/loft#589"), Some(589));
        assert_eq!(tag_number("\"Fix #12 in the list\""), None, "a local plan's ticket has no number");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_log_says_what_happened_in_the_past_tense_with_the_agent_s_name() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        let l = clean_paths(&st, Some(&a.id), vec![ws.join("scratch")]).await;
        assert_eq!((l.what.as_str(), l.title.as_str()), ("Clean", "Cleaned Loft Tester"));
        let l = clean_paths(&st, None, vec![]).await;
        assert_eq!((l.what.as_str(), l.title.as_str()), ("Clean all", "Cleaned all agents"));
        let l = run(&st, Some("Daily sweep"), None, None).await;
        assert_eq!(l.title, "Daily sweep");
        assert!(l.ended_at.is_some_and(|e| Some(e) >= l.at), "{:?}", (l.at, l.ended_at));
        // A log saved before titles still reads.
        let old: Log = serde_json::from_str(r#"{"at":null,"what":"Clean","running":false,"lines":[],"skipped":[],"freed_bytes":0,"removed":0,"failed":0}"#).unwrap();
        assert!(old.title.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn settings_lists_workspace_sizes_and_free_disk_and_they_refresh_after_a_clean() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Worker");
        let axum::Json(v) = sizes(axum::extract::State(st.clone())).await.unwrap();
        let row = |v: &serde_json::Value| v["agents"].as_array().unwrap().iter().find(|r| r["id"] == a.id.as_str()).unwrap().clone();
        let before = row(&v)["bytes"].as_u64().unwrap();
        assert!(before >= 5000, "{}", row(&v));
        assert_eq!(row(&v)["busy"], false);
        assert!(v["free_bytes"].as_u64().unwrap() > 0);
        assert_eq!(v["sccache"]["limit_bytes"], 10u64 << 30);
        assert!(v["sccache"]["installed"].is_boolean() && v["sccache"]["bytes"].is_u64(), "{}", v["sccache"]);
        let r = clean_paths(&st, Some(&a.id), vec![ws.join("dev.log")]).await;
        let axum::Json(v) = sizes(axum::extract::State(st.clone())).await.unwrap();
        assert_eq!(row(&v)["bytes"].as_u64().unwrap(), before - r.freed_bytes, "sizes weren't refreshed");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_last_run_s_log_stays_readable_after_a_restart_the_daily_sweep_s_too() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Idle");
        let ws = crate::agents::workspace(&st, &a.id);
        clone(&ws.join("loft"));
        age(&ws);
        let axum::Json(empty) = log(axum::extract::State(st.clone()), Default::default()).await;
        assert!(empty.at.is_none());

        run(&st, Some("Daily sweep"), None, None).await;
        let axum::Json(l) = log(axum::extract::State(st.clone()), Default::default()).await;
        assert_eq!((l.what.as_str(), l.removed, l.running), ("Daily sweep", 5, false));
        let target = ws.canonical().unwrap().join("loft/target");
        assert!(l.lines.iter().any(|x| x.path == target && x.bytes > 0 && x.error.is_none()), "{:?}", l.lines);

        // A restart forgets the in-memory log; the saved one is read back.
        {
            let mut rt = st.rt.lock().unwrap();
            (rt.clean, rt.sweep) = Default::default();
        }
        let axum::Json(saved) = log(axum::extract::State(st.clone()), Default::default()).await;
        assert_eq!((saved.what.as_str(), saved.removed, saved.freed_bytes), ("Daily sweep", 5, l.freed_bytes));
        // The 5 removals, and the clone's git cleanup.
        assert_eq!(saved.lines.len(), 6);
        assert_eq!(saved.lines.last().map(|x| (x.rel.as_str(), x.done.as_str())), Some(("loft", GC_DONE)));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_running_sweep_doesn_t_block_the_user_s_clean_nor_hide_its_log() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        // A daily sweep in progress: it holds the lock and shows its log.
        let sweeping = RUNNING.lock().await;
        let sweep = Log { at: Some(Local::now()), what: "Daily sweep".into(), title: "Daily sweep…".into(), running: true, sweep: true, ..Default::default() };
        show_sweep(&st, sweep.clone());
        let l = tokio::time::timeout(Duration::from_secs(30), clean_paths(&st, Some(&a.id), vec![ws.join("scratch")])).await.expect("the clean waited for the sweep");
        assert_eq!((l.removed, l.running), (1, false));
        assert!(!ws.join("scratch").exists());
        // The sweep's next step doesn't replace the clean's log: each has its own. By default it's the sweep, still
        // running, not the finished clean.
        show_sweep(&st, Log { removed: 3, ..sweep.clone() });
        let get = |sweep| log(axum::extract::State(st.clone()), axum::extract::Query(LogOpts { sweep }));
        let (clean, latest, swept) = (get(Some(false)).await.0, get(None).await.0, get(Some(true)).await.0);
        assert_eq!((clean.what.as_str(), clean.removed, clean.sweep), ("Clean", 1, false));
        assert_eq!(latest.what, "Daily sweep");
        assert_eq!((swept.what.as_str(), swept.removed, swept.running), ("Daily sweep", 3, true));
        drop(sweeping);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_removed_while_the_other_run_removes_a_folder_inside_it_still_goes_whole() {
        // The sweep takes <clone>/target while Clean takes <clone>: whichever gets to a file first removes it.
        for _ in 0..3 {
            let st = crate::tasks::tests::state();
            std::fs::create_dir_all(&st.cfg.storage_dir).unwrap();
            let root = st.cfg.storage_dir.canonical().unwrap();
            let clone = root.join("a/loft");
            for d in 0..20 {
                let dir = clone.join(format!("target/d{d}"));
                std::fs::create_dir_all(&dir).unwrap();
                for f in 0..50 {
                    std::fs::write(dir.join(format!("f{f}")), "").unwrap();
                }
            }
            std::fs::create_dir_all(clone.join("src")).unwrap();
            let (r1, c1) = (root.clone(), clone.join("target"));
            let inner = std::thread::spawn(move || remove_item(&r1, &c1));
            let outer = remove_item(&root, &clone);
            let inner = inner.join().unwrap();
            assert!(!clone.exists(), "left half removed: outer {outer:?}, inner {inner:?}");
            assert!(outer.is_ok(), "{outer:?}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_clean_whose_request_goes_away_keeps_its_lock_and_never_reads_as_stopped() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        let big = ws.join("scratch/big");
        for d in 0..40 {
            std::fs::create_dir_all(big.join(format!("d{d}"))).unwrap();
            for f in 0..100 {
                std::fs::write(big.join(format!("d{d}/f{f}")), "").unwrap();
            }
        }
        let request = tokio::spawn(clean_paths_owned(st.clone(), a.id.clone(), vec![ws.join("scratch")]));
        let start = Instant::now();
        while !st.rt.lock().unwrap().clean.running && start.elapsed() < Duration::from_secs(10) {
            tokio::task::yield_now().await;
        }
        // The client goes away: axum drops the request's future.
        request.abort();
        loop {
            let l = log(axum::extract::State(st.clone()), axum::extract::Query(LogOpts { sweep: Some(false) })).await.0;
            assert!(!l.title.ends_with("stopped"), "{}", l.title);
            if !l.running {
                assert_eq!(l.title, "Cleaned Loft Tester");
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(60));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(!ws.join("scratch").exists());
    }

    async fn clean_paths_owned(st: AppState, agent: String, paths: Vec<PathBuf>) -> Log {
        clean_paths(&st, Some(&agent), paths).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn without_a_kind_the_log_is_the_run_going_on_even_beside_a_newer_finished_clean() {
        let st = crate::tasks::tests::state();
        let sweep = Log { at: Some(Local::now() - chrono::Duration::minutes(5)), what: "Daily sweep".into(), running: true, sweep: true, ..Default::default() };
        let clean = Log { at: Some(Local::now()), ended_at: Some(Local::now()), what: "Clean".into(), ..Default::default() };
        {
            let mut rt = st.rt.lock().unwrap();
            (rt.sweep, rt.clean) = (sweep, clean.clone());
        }
        let held = RUNNING.lock().await;
        assert_eq!(log(axum::extract::State(st.clone()), Default::default()).await.0.what, "Daily sweep");
        drop(held);
        // A sweep that panicked leaves its flag set but its lock free: the newer clean shows, not "Daily sweep stopped".
        // Other tests sweep at the same time: wait for a moment when none does.
        let start = Instant::now();
        let mut what = log(axum::extract::State(st.clone()), Default::default()).await.0.what;
        while what != "Clean" && start.elapsed() < Duration::from_secs(60) {
            tokio::time::sleep(Duration::from_millis(50)).await;
            what = log(axum::extract::State(st.clone()), Default::default()).await.0.what;
        }
        assert_eq!(what, "Clean");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_recorded_run_waits_for_the_user_s_clean_not_for_a_sweep() {
        let st = crate::tasks::tests::state();
        let cleaning = Log { at: Some(Local::now()), what: "Clean".into(), title: "Cleaning all agents…".into(), running: true, ..Default::default() };
        st.rt.lock().unwrap().clean = cleaning;
        let held = CLEANING.lock().await;
        let st2 = st.clone();
        let rec = tokio::spawn(async move { record(&st2, "Simulator cleanup", vec![]).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!rec.is_finished(), "replaced the log of a clean in progress");
        assert_eq!(st.rt.lock().unwrap().clean.what, "Clean");
        drop(held);
        tokio::time::timeout(Duration::from_secs(30), rec).await.unwrap().unwrap();
        assert_eq!(st.rt.lock().unwrap().clean.what, "Simulator cleanup");
        // A sweep going on doesn't hold it up.
        let sweeping = RUNNING.lock().await;
        tokio::time::timeout(Duration::from_secs(30), record(&st, "Idle processes", vec![])).await.expect("waited for the sweep");
        drop(sweeping);
    }

    #[test]
    fn a_removal_the_other_run_got_to_first_is_skipped_as_already_removed_not_failed() {
        let st = crate::tasks::tests::state();
        let gone = st.cfg.storage_dir.join("target");
        let mut log = Log::default();
        log.push(Line { agent: "a".into(), path: gone.clone(), rel: "target".into(), bytes: 0, error: Some("no longer there".into()), command: String::new(), done: String::new(), anyway: None });
        assert_eq!((log.failed, log.removed, log.lines.len()), (0, 0, 0));
        assert_eq!((log.skipped[0].rel.as_str(), log.skipped[0].reason.as_str()), ("target", "already removed"));
        // One Loft can't even look at (a parent it may not read) isn't known to be gone: a failure.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = st.cfg.storage_dir.join("locked");
            std::fs::create_dir_all(locked.join("target")).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
            log.push(Line { agent: "a".into(), path: locked.join("target"), rel: "locked/target".into(), bytes: 0, error: Some("Permission denied".into()), command: String::new(), done: String::new(), anyway: None });
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!((log.failed, log.skipped.len()), (1, 1), "{:?}", log.skipped);
            log = Log { skipped: log.skipped, ..Default::default() };
        }
        // One still there that couldn't be removed is a failure.
        std::fs::create_dir_all(&gone).unwrap();
        log.push(Line { agent: "a".into(), path: gone, rel: "target".into(), bytes: 0, error: Some("Permission denied".into()), command: String::new(), done: String::new(), anyway: None });
        assert_eq!(log.failed, 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_log_left_running_with_nothing_running_reads_as_stopped() {
        let st = crate::tasks::tests::state();
        let _sweep = RUNNING.lock().await;
        let _one = CLEANING.lock().await;
        // Saved by a Loft that restarted mid-sweep.
        std::fs::create_dir_all(st.settings.dir()).unwrap();
        fs::write(st.settings.dir().join(LOG_FILE), r#"{"at":null,"what":"Daily sweep","title":"Daily sweep…","running":true,"lines":[],"skipped":[],"freed_bytes":0,"removed":0,"failed":0}"#).unwrap();
        // While a sweep is really running, it still reads as running.
        let axum::Json(l) = log(axum::extract::State(st.clone()), Default::default()).await;
        assert!(l.running);
        drop(_sweep);
        drop(_one);
        // Other tests sweep and clean at the same time: wait for a moment when none does.
        let start = Instant::now();
        let mut l = log(axum::extract::State(st.clone()), Default::default()).await.0;
        while l.running && start.elapsed() < Duration::from_secs(60) {
            tokio::time::sleep(Duration::from_millis(50)).await;
            l = log(axum::extract::State(st.clone()), Default::default()).await.0;
        }
        assert_eq!((l.running, l.title.as_str()), (false, "Daily sweep stopped"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_log_is_kept_in_loft_s_data_folder_outside_the_agents_workspaces() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        // One left where it used to be, which an agent could have written.
        fs::write(st.cfg.storage_dir.join(".clean-log.json"), r#"{"what":"forged","running":false,"lines":[],"skipped":[],"freed_bytes":0,"removed":0,"failed":0}"#).unwrap();
        clean_paths(&st, Some(&a.id), vec![ws.join("scratch")]).await;
        let saved = st.settings.dir().join(LOG_FILE);
        assert!(saved.exists() && !saved.starts_with(&st.cfg.storage_dir));
        assert!(!st.cfg.storage_dir.join(".clean-log.json").exists());
        {
            let mut rt = st.rt.lock().unwrap();
            (rt.clean, rt.sweep) = Default::default();
        }
        let axum::Json(l) = log(axum::extract::State(st.clone()), Default::default()).await;
        assert_eq!((l.what.as_str(), l.removed), ("Clean", 1));
    }

    // Windows names can't hold a newline.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_name_with_a_newline_stays_on_one_line_in_the_log_and_in_copy_commands() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        let name = "x\nrm -rf ~\t\u{7}";
        file(&ws.join(name).join("f"));
        let escaped = format!("{}/x\\nrm -rf ~\\t\\x07", ws.display());

        let items = preview_of(&st, Some(&a.id)).await;
        let i = items.iter().find(|i| i.name == name).unwrap();
        assert_eq!(i.command, format!("rm -rf $'{escaped}'"));

        let l = clean_paths(&st, Some(&a.id), vec![ws.join(name), ws.join("gone\nrm -rf ~")]).await;
        assert_eq!(l.removed, 1, "{l:?}");
        let line = &l.lines[0];
        assert_eq!((line.rel.as_str(), line.path.to_string_lossy().as_ref(), line.command.as_str()), ("x\\nrm -rf ~\\t\\x07", escaped.as_str(), format!("rm -rf $'{escaped}'").as_str()));
        assert_eq!((l.skipped[0].rel.as_str(), l.skipped[0].reason.as_str()), ("gone\\nrm -rf ~", "no longer there"));
        assert!(l.lines.iter().map(|x| format!("{}{}{}", x.rel, x.path.display(), x.command)).chain(l.skipped.iter().map(|x| x.rel.clone())).all(|t| !t.contains('\n')));
        assert_eq!(rm_command(Path::new("/w/it's\n\\x")), r"rm -rf $'/w/it\'s\n\\x'");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_workspace_folder_with_a_newline_in_its_name_is_neither_listed_swept_nor_cleaned() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Loft Tester");
        let root = ws.parent().unwrap().to_path_buf();
        let odd = root.join("\nrm -r ~");
        clone(&odd.join("app"));
        file(&odd.join("scratch/x"));
        age(&odd);

        let items = preview_of(&st, None).await;
        assert!(items.iter().all(|i| i.agent == a.id), "{items:?}");
        let p = plan(&root, None, &|_| false, later(), IDLE, &|_| false);
        assert!(p.folders.iter().all(|f| f.agent == a.id) && p.skipped.iter().all(|s| !s.agent.contains('\n')), "{p:?}");
        let l = clean_paths(&st, None, vec![odd.join("scratch"), odd.join("app/target")]).await;
        assert_eq!(l.removed, 0, "{l:?}");
        assert!(l.skipped.iter().all(|s| s.reason == "not in a workspace" && !s.agent.contains('\n')), "{l:?}");
        assert!(odd.join("scratch/x").exists() && odd.join("app/target/debug/app").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_swapped_for_a_symlink_after_the_checks_leads_nowhere_outside() {
        let root = temp();
        let storage = root.join("agent-local-storage");
        let outside = root.join("outside");
        clone(&outside);
        file(&outside.join("scratch/keep"));
        let ws = storage.join("a");
        clone(&ws.join("app"));
        file(&ws.join("scratch/x"));
        let p = plan(&storage, None, &|_| false, later(), IDLE, &|_| false);
        assert!(p.folders.iter().any(|f| f.rel == "app/target"));

        // Between the checks and the removal, the clone and `scratch` become symlinks to folders outside.
        fs::rename(ws.join("app"), root.join("app-moved")).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("app")).unwrap();
        fs::remove_dir_all(ws.join("scratch")).unwrap();
        std::os::unix::fs::symlink(outside.join("scratch"), ws.join("scratch")).unwrap();
        let storage = storage.canonical().unwrap();
        let mut lines = vec![];
        for f in p.folders {
            lines.push(remove_under(&storage, &f.path));
        }
        assert!(lines.iter().all(Result::is_err), "{lines:?}");
        assert!(remove_item(&storage, &storage.join("a/scratch/keep")).is_err());
        assert!(remove_under(&storage, &storage.join("a/scratch/keep")).is_err());
        for kept in ["target/debug/app", "frontend/node_modules/vite/index.js", "ios/build/App.app/App", "scratch/keep"] {
            assert!(outside.join(kept).exists(), "{kept} outside was removed");
        }
        // A real folder still goes, with the symlinks inside it but not what they point at.
        std::os::unix::fs::symlink(&outside, ws.join("app-moved-link")).unwrap();
        file(&storage.join("a/real/deep/er/f"));
        std::os::unix::fs::symlink(&outside, storage.join("a/real/deep/out")).unwrap();
        remove_under(&storage, &storage.join("a/real")).unwrap();
        assert!(!storage.join("a/real").exists() && outside.join("scratch/keep").exists());
    }

    #[test]
    fn needs_you_says_disk_almost_full_under_20_gb_free() {
        let st = crate::tasks::tests::state();
        let items = |st: &AppState| crate::needs_you::snapshot(st).unwrap()["items"].as_array().unwrap().iter().filter(|i| i["type"] == "disk_low").cloned().collect::<Vec<_>>();
        FAKE_FREE.with(|f| f.set(Some(19_000_000_000)));
        let low = items(&st);
        FAKE_FREE.with(|f| f.set(Some(23_000_000_000)));
        let ok = items(&st);
        FAKE_FREE.with(|f| f.set(None));
        assert_eq!(low.len(), 1);
        assert_eq!(low[0]["title"], "Disk almost full");
        assert!(ok.is_empty());
    }

    #[test]
    fn disk_almost_full_stays_until_2_gb_over_the_line() {
        let st = crate::tasks::tests::state();
        let shown = |free: u64| {
            FAKE_FREE.with(|f| f.set(Some(free)));
            crate::needs_you::snapshot(&st).unwrap()["items"].as_array().unwrap().iter().any(|i| i["type"] == "disk_low")
        };
        let seen = [21_000_000_000, 19_000_000_000, 21_000_000_000, 21_900_000_000, 22_100_000_000, 21_000_000_000, 19_900_000_000].map(shown);
        FAKE_FREE.with(|f| f.set(None));
        assert_eq!(seen, [false, true, true, true, false, false, true]);
    }

    #[test]
    fn an_idle_clone_loses_its_build_output_and_keeps_source_git_and_notes() {
        let storage = temp();
        let ws = storage.join("a");
        clone(&ws.join("loft"));
        file(&ws.join("notes/plan.md"));
        file(&ws.join(".cargo-build/debug/deps/x"));
        // A folder named `target` that isn't Cargo's, and a non-git folder's node_modules.
        file(&ws.join("loft/docs/target/keep.md"));
        file(&ws.join("scratch/node_modules/keep.js"));

        let r = sweep(&storage, None, &|_| false, later(), IDLE);

        for gone in ["loft/target", "loft/frontend/node_modules", "loft/ios/build", "loft/ios/DerivedData", "loft/Pkg/.build", ".cargo-build"] {
            assert!(!ws.join(gone).exists(), "{gone} stays");
            assert!(r.removed_paths().contains(&ws.join(gone)), "{gone} not reported");
        }
        for kept in ["loft/.git/HEAD", "loft/Cargo.toml", "loft/src/main.rs", "loft/ios/App/App.swift", "loft/docs/target/keep.md", "notes/plan.md", "scratch/node_modules/keep.js"] {
            assert!(ws.join(kept).exists(), "{kept} removed");
        }
        assert_eq!(r.removed, 6);
        assert!(r.freed_bytes > 0);
    }

    /// `.cargo-build/` as Cargo leaves it: each profile's deps and incremental cache, freshly built, one of them for
    /// another target.
    fn cargo_build(ws: &Path) {
        let windows = ["x86_64-pc-windows-msvc/debug/deps/libz.rlib", "x86_64-pc-windows-msvc/debug/incremental/z-1/s-1/dep-graph.bin"];
        for f in ["debug/deps/libx.rlib", "debug/incremental/x-1/s-1/dep-graph.bin", "release/deps/liby.rlib", "release/incremental/y-1/query-cache.bin"].into_iter().chain(windows) {
            fs::create_dir_all(ws.join(".cargo-build").join(f).parent().unwrap()).unwrap();
            fs::write(ws.join(".cargo-build").join(f), vec![0u8; 64 * 1024]).unwrap();
        }
    }

    #[test]
    fn over_the_cap_a_working_agent_s_incremental_caches_go_and_deps_stay() {
        let storage = temp();
        cargo_build(&storage.join("a"));
        // 6 GB, scaled down: the three caches take about 192 KB on disk, and pass it only with the other target's.
        FAKE_CAP.with(|c| c.set(Some(180_000)));

        let l = sweep(&storage, None, &|_| false, SystemTime::now(), IDLE);

        let shared = storage.join("a/.cargo-build");
        let windows = shared.join("x86_64-pc-windows-msvc/debug");
        assert!(!shared.join("debug/incremental").exists() && !shared.join("release/incremental").exists() && !windows.join("incremental").exists());
        assert!(shared.join("debug/deps/libx.rlib").exists() && shared.join("release/deps/liby.rlib").exists() && windows.join("deps/libz.rlib").exists());
        let mut rels: Vec<_> = l.lines.iter().map(|x| (x.rel.as_str(), x.error.is_none() && x.bytes > 0)).collect();
        rels.sort();
        let gone = [".cargo-build/debug/incremental", ".cargo-build/release/incremental", ".cargo-build/x86_64-pc-windows-msvc/debug/incremental"];
        assert_eq!(rels, gone.map(|g| (g, true)), "the log shows them");
        assert!(l.skipped.contains(&skip("a", ".cargo-build", "younger than 3 days")));
        FAKE_CAP.with(|c| c.set(None));
    }

    #[test]
    fn under_the_cap_or_while_the_agent_runs_the_incremental_caches_stay() {
        let storage = temp();
        cargo_build(&storage.join("a"));
        cargo_build(&storage.join("running"));
        FAKE_CAP.with(|c| c.set(Some(100_000)));
        let l = sweep(&storage, None, &|id| id == "running", SystemTime::now(), IDLE);
        assert!(storage.join("running/.cargo-build/debug/incremental/x-1/s-1/dep-graph.bin").exists(), "removed during a run");
        assert!(l.removed_paths().iter().all(|p| !p.starts_with(storage.join("running"))));

        // Just enough for the caches of both levels.
        cargo_build(&storage.join("b"));
        let shared = storage.join("b/.cargo-build");
        let caches = ["debug/incremental", "release/incremental", "x86_64-pc-windows-msvc/debug/incremental"].map(|c| shared.join(c));
        FAKE_CAP.with(|c| c.set(Some(caches.iter().map(|d| du(d).0).sum())));
        let l = sweep(&storage, Some("b"), &|_| false, SystemTime::now(), IDLE);
        assert_eq!(l.lines.len(), 0, "{:?}", l.lines);
        assert!(caches.iter().all(|c| c.exists()));
        FAKE_CAP.with(|c| c.set(None));
    }

    /// A Dev's `.cargo-build/` in a project of Loft's size, in 1:10,000: `cached` MB of incremental cache, `windows` MB
    /// of it for another target, and 5 GB of dependencies compiled 3 days ago. What a sweep under the real caps leaves
    /// of (the cache, the other target's, the dependencies).
    fn dev_build_left(cached: usize, windows: usize) -> (bool, bool, bool) {
        let storage = temp();
        let shared = storage.join("dev/.cargo-build");
        let cache = shared.join("debug/incremental/loft-1/s-1/query-cache.bin");
        let other = shared.join("x86_64-pc-windows-msvc/debug/incremental/loft-1/s-1/query-cache.bin");
        let deps = shared.join("debug/deps/libdep.rlib");
        for (f, mb) in [(&cache, cached), (&other, windows), (&deps, 5_000)] {
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, vec![1u8; mb * 100]).unwrap();
        }
        crate::testdir::set_modified(&deps, SystemTime::now() - Duration::from_secs(72 * 3600));
        FAKE_CAP.with(|c| c.set(Some(INCREMENTAL_CAP / 10_000)));
        FAKE_DEPS_CAP.with(|c| c.set(Some(DEPS_CAP / 10_000)));
        sweep(&storage, None, &|_| false, SystemTime::now(), IDLE);
        FAKE_CAP.with(|c| c.set(None));
        FAKE_DEPS_CAP.with(|c| c.set(None));
        (cache.exists(), other.exists(), deps.exists())
    }

    #[test]
    fn a_dev_s_build_cache_the_size_of_loft_s_stays_with_its_dependencies_and_one_over_the_cap_goes() {
        assert_eq!(dev_build_left(4_500, 500), (true, true, true), "4.5 GB, as measured on Loft's own repo, and a Windows check's");
        assert_eq!(dev_build_left(6_500, 0), (false, false, true), "over 6 GB");
        // 8.5 GB with the dependencies: no target's cache counts against them, kept or not.
        assert_eq!(dev_build_left(2_000, 3_500), (true, true, true), "under 6 GB together");
        assert_eq!(dev_build_left(3_000, 3_500), (false, false, true), "over 6 GB together");
    }

    /// A young `.cargo-build/` whose `debug/deps` holds four 64 KB files written 3, 2 and 1.5 days ago and now.
    fn deps_by_age(ws: &Path) -> PathBuf {
        let deps = ws.join(".cargo-build/debug/deps");
        fs::create_dir_all(&deps).unwrap();
        for (name, hours) in [("a.o", 72), ("b.o", 48), ("c.o", 36), ("d.o", 0)] {
            fs::write(deps.join(name), vec![0u8; 64 * 1024]).unwrap();
            crate::testdir::set_modified(&deps.join(name), SystemTime::now() - Duration::from_secs(hours * 3600));
        }
        deps
    }

    #[test]
    fn over_the_cap_a_working_agent_s_oldest_deps_files_go_until_it_s_under_and_newer_ones_stay() {
        let storage = temp();
        let deps = deps_by_age(&storage.join("a"));
        // 8 GB, scaled down: under it once two of the files go.
        let (total, _) = du(&storage.join("a/.cargo-build"));
        FAKE_DEPS_CAP.with(|c| c.set(Some(total - 100_000)));

        let l = sweep(&storage, None, &|_| false, SystemTime::now(), IDLE);
        FAKE_DEPS_CAP.with(|c| c.set(None));

        let left: Vec<bool> = ["a.o", "b.o", "c.o", "d.o"].iter().map(|f| deps.join(f).exists()).collect();
        assert_eq!(left, [false, false, true, true], "oldest first, only until under the cap");
        let [line] = &l.lines[..] else { panic!("{:?}", l.lines) };
        assert_eq!((line.rel.as_str(), line.done.as_str(), line.error.as_deref()), (".cargo-build/debug/deps", "Trimmed old build files in", None));
        assert!(line.bytes >= 2 * 64 * 1024, "the log shows what it freed: {}", line.bytes);
    }

    #[test]
    fn over_the_cap_the_oldest_deps_files_go_first_whichever_target_they_were_built_for() {
        let storage = temp();
        let deps = deps_by_age(&storage.join("a"));
        let windows = storage.join("a/.cargo-build/x86_64-pc-windows-msvc/debug/deps");
        fs::create_dir_all(&windows).unwrap();
        for (name, hours) in [("x.o", 60), ("y.o", 40), ("z.o", 0)] {
            fs::write(windows.join(name), vec![0u8; 64 * 1024]).unwrap();
            crate::testdir::set_modified(&windows.join(name), SystemTime::now() - Duration::from_secs(hours * 3600));
        }
        // Under it once three of the files go: a.o (72 h), x.o (60 h) and b.o (48 h).
        let (total, _) = du(&storage.join("a/.cargo-build"));
        FAKE_DEPS_CAP.with(|c| c.set(Some(total - 170_000)));

        let l = sweep(&storage, None, &|_| false, SystemTime::now(), IDLE);
        FAKE_DEPS_CAP.with(|c| c.set(None));

        let left = |dir: &Path, names: &[&str]| names.iter().map(|f| dir.join(f).exists()).collect::<Vec<_>>();
        assert_eq!(left(&deps, &["a.o", "b.o", "c.o", "d.o"]), [false, false, true, true]);
        assert_eq!(left(&windows, &["x.o", "y.o", "z.o"]), [false, true, true]);
        let mut rels: Vec<_> = l.lines.iter().map(|x| (x.rel.as_str(), x.error.is_none())).collect();
        rels.sort();
        assert_eq!(rels, [(".cargo-build/debug/deps", true), (".cargo-build/x86_64-pc-windows-msvc/debug/deps", true)]);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_in_place_of_a_target_s_folder_or_of_its_profile_is_not_followed() {
        use std::os::unix::fs::symlink;
        let storage = temp();
        let shared = storage.join("a/.cargo-build");
        let deps = deps_by_age(&storage.join("a"));
        // Someone else's build, with old deps and caches at both levels.
        let elsewhere = storage.join("elsewhere/.cargo-build");
        cargo_build(&storage.join("elsewhere"));
        deps_by_age(&storage.join("elsewhere"));
        let files = |d: &Path| crate::sys::command("find").arg(d).output().unwrap().stdout;
        let before = files(&elsewhere);
        symlink(&elsewhere, shared.join("x86_64-pc-windows-msvc")).unwrap();
        fs::create_dir_all(shared.join("x86_64-unknown-linux-gnu")).unwrap();
        symlink(elsewhere.join("debug"), shared.join("x86_64-unknown-linux-gnu/debug")).unwrap();

        // Everything is over the caps, in a reviewer's workspace.
        FAKE_CAP.with(|c| c.set(Some(0)));
        FAKE_DEPS_CAP.with(|c| c.set(Some(0)));
        let l = sweep_with(&storage, Some("a"), &|_| false, SystemTime::now(), IDLE, &|_| true);
        FAKE_CAP.with(|c| c.set(None));
        FAKE_DEPS_CAP.with(|c| c.set(None));

        assert_eq!(files(&elsewhere), before);
        let tried: Vec<_> = l.lines.iter().map(|x| (x.rel.as_str(), x.error.as_deref())).collect();
        assert_eq!(tried, [(".cargo-build/debug/deps", None)], "only its own, and nothing else even tried");
        assert!(!deps.join("a.o").exists());
    }

    /// The trim `plan` makes for `a`'s `.cargo-build`, with a cap two files under its size.
    fn deps_plan(storage: &Path) -> Plan {
        let _anew = Anew::start();
        let (total, _) = du(&storage.join("a/.cargo-build"));
        FAKE_DEPS_CAP.with(|c| c.set(Some(total - 100_000)));
        let p = plan(storage, Some("a"), &|_| false, SystemTime::now(), IDLE, &|_| false);
        FAKE_DEPS_CAP.with(|c| c.set(None));
        p
    }

    #[cfg(unix)]
    #[test]
    fn the_logged_command_removes_exactly_the_planned_files() {
        let storage = temp();
        let deps = deps_by_age(&storage.join("a"));
        let p = deps_plan(&storage);
        let [f] = &p.folders[..] else { panic!("{:?}", p.folders) };
        let out = crate::sys::command("sh").args(["-c", &f.command]).output().unwrap();
        assert!(out.status.success(), "{}: {}", f.command, String::from_utf8_lossy(&out.stderr));
        let left: Vec<bool> = ["a.o", "b.o", "c.o", "d.o"].iter().map(|n| deps.join(n).exists()).collect();
        assert_eq!(left, [false, false, true, true], "{}", f.command);
    }

    #[cfg(unix)]
    #[test]
    fn a_deps_file_with_another_link_or_a_symlinked_deps_stays() {
        let storage = temp();
        let deps = deps_by_age(&storage.join("a"));
        // The binary cargo links into its profile: removing it from deps frees nothing.
        fs::hard_link(deps.join("a.o"), storage.join("a/.cargo-build/debug/loft")).unwrap();
        // A `deps` that leads elsewhere.
        let elsewhere = deps_by_age(&storage.join("elsewhere"));
        std::os::unix::fs::symlink(&elsewhere, storage.join("a/.cargo-build/release")).unwrap();
        fs::create_dir_all(storage.join("a/.cargo-build/test")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, storage.join("a/.cargo-build/test/deps")).unwrap();

        let p = deps_plan(&storage);
        let planned: Vec<_> = p.folders.iter().flat_map(|f| f.files.iter().map(|(p, _)| p.clone())).collect();
        assert_eq!(planned, [deps.join("b.o"), deps.join("c.o")], "linked a.o is passed over");
    }

    #[cfg(unix)]
    #[test]
    fn a_trim_asks_before_each_file_skips_one_already_gone_and_counts_what_went() {
        let storage = temp();
        let deps = deps_by_age(&storage.join("a"));
        let p = deps_plan(&storage);
        fs::remove_file(deps.join("a.o")).unwrap();
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders.clone(), &|_| false, SystemTime::now(), &no_ticket, &no_build, &no_clone, &mut log, &|_| {});
        assert_eq!((log.removed, log.failed, log.lines[0].bytes > 0), (1, 0, true), "{:?}", log.lines);

        let deps = deps_by_age(&storage.join("a"));
        let p = deps_plan(&storage);
        // The agent starts a run after the first file.
        let asked = std::cell::Cell::new(0);
        let busy = |_: &str| {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &busy, SystemTime::now(), &no_ticket, &no_build, &no_clone, &mut log, &|_| {});
        assert!(!deps.join("a.o").exists() && deps.join("b.o").exists());
        assert_eq!(log.lines[0].error.as_deref(), Some("agent started working"));
        assert_eq!(log.freed_bytes, fs::metadata(deps.join("b.o")).unwrap().blocks() * 512, "the first file's freed bytes count");
    }

    #[test]
    fn while_the_agent_runs_or_under_the_cap_its_deps_files_stay() {
        let storage = temp();
        let deps = deps_by_age(&storage.join("running"));
        deps_by_age(&storage.join("b"));
        FAKE_DEPS_CAP.with(|c| c.set(Some(1)));
        let l = sweep(&storage, Some("running"), &|id| id == "running", SystemTime::now(), IDLE);
        assert!(deps.join("a.o").exists() && l.lines.is_empty(), "removed during a run");

        FAKE_DEPS_CAP.with(|c| c.set(Some(10_000_000)));
        let l = sweep(&storage, Some("b"), &|_| false, SystemTime::now(), IDLE);
        FAKE_DEPS_CAP.with(|c| c.set(None));
        assert!(storage.join("b/.cargo-build/debug/deps/a.o").exists() && l.lines.is_empty(), "{:?}", l.lines);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_and_its_hard_link_measure_as_one_file_counted_only_where_its_last_link_goes() {
        let storage = temp();
        let ws = storage.join("a/.cargo-build/debug");
        fs::create_dir_all(ws.join("deps")).unwrap();
        fs::write(ws.join("deps/loft-1a2b"), vec![0u8; 256 * 1024]).unwrap();
        fs::hard_link(ws.join("deps/loft-1a2b"), ws.join("loft")).unwrap();
        let one = fs::metadata(ws.join("loft")).unwrap().blocks() * 512;
        let blocks = |d: &str| fs::metadata(storage.join(d)).unwrap().blocks() * 512;

        let total = du(&storage.join("a/.cargo-build")).0;
        assert_eq!(total, one + blocks("a/.cargo-build") + blocks("a/.cargo-build/debug") + blocks("a/.cargo-build/debug/deps"), "counted once");
        assert_eq!(du(&ws.join("deps")).0, blocks("a/.cargo-build/debug/deps"), "removing deps alone frees nothing of it");
        let r = sweep(&storage, None, &|_| false, later(), IDLE);
        assert_eq!((r.removed, r.freed_bytes), (1, total), "the whole .cargo-build frees it once");
    }

    #[test]
    fn the_sweep_goes_by_the_newest_file_inside_each_build_folder() {
        let storage = temp();
        let ws = storage.join("a");
        clone(&ws.join("loft"));
        file(&ws.join(".cargo-build/debug/deps/x.rlib"));
        file(&ws.join("loft/frontend/node_modules/fresh/index.js"));
        age(&ws);
        // Source and git changed just now, and the folders themselves were touched (a listing, a lock file):
        // none of that is a build.
        file(&ws.join("loft/src/main.rs"));
        file(&ws.join("loft/.git/FETCH_HEAD"));
        for d in [".cargo-build", "loft/target", "loft"] {
            crate::testdir::set_modified(&ws.join(d), SystemTime::now());
        }
        // But a file written just now inside node_modules keeps it.
        file(&ws.join("loft/frontend/node_modules/fresh/index.js"));

        let r = sweep(&storage, None, &|_| false, SystemTime::now(), IDLE);
        for gone in [".cargo-build", "loft/target", "loft/ios/build"] {
            assert!(!ws.join(gone).exists(), "{gone} stays: {:?}", r.skipped);
        }
        assert!(ws.join("loft/frontend/node_modules/fresh/index.js").exists());
        assert!(r.skipped.contains(&skip("a", "loft/frontend/node_modules", "younger than 3 days")), "{:?}", r.skipped);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn build_output_goes_after_settings_days_and_the_reason_it_stays_names_them() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Idle");
        let ws = crate::agents::workspace(&st, &a.id);
        clone(&ws.join("loft"));
        age_by(&ws, Duration::from_secs(2 * 24 * 60 * 60));
        assert_eq!(idle(&st.settings.get()), IDLE, "with nothing saved, 3 days as before");

        let l = run(&st, None, Some(&a.id), None).await;
        assert_eq!(l.removed, 0, "{:?}", l.lines);
        assert!(l.skipped.contains(&skip(&a.id, "loft/target", "younger than 3 days")), "{:?}", l.skipped);
        assert!(ws.join("loft/target/debug/app").exists());

        let mut s = st.settings.get();
        s.build_output_days = 1;
        st.settings.save(s).unwrap();
        file(&ws.join("loft/frontend/node_modules/fresh/index.js"));
        let l = run(&st, None, Some(&a.id), None).await;
        for gone in ["loft/target", "loft/ios/build", "loft/Pkg/.build"] {
            assert!(!ws.join(gone).exists(), "{gone} stays: {:?}", l.skipped);
        }
        assert!(ws.join("loft/frontend/node_modules/fresh/index.js").exists());
        assert!(l.skipped.contains(&skip(&a.id, "loft/frontend/node_modules", "younger than 1 day")), "{:?}", l.skipped);
    }

    /// A folder `dir` its tool signed: `file` in it with `text`, and a build file.
    fn signed(dir: &Path, file: &str, text: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(file), text).unwrap();
        fs::write(dir.join("built.bin"), vec![0u8; 4096]).unwrap();
    }

    const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n";

    #[cfg(unix)]
    #[test]
    fn outside_clones_build_output_goes_by_its_signature_and_its_age_and_the_same_name_without_one_stays() {
        let storage = temp();
        let ws = storage.join("a");
        signed(&ws.join("notes/rust-demo/target"), "CACHEDIR.TAG", TAG);
        signed(&ws.join(".venv"), "pyvenv.cfg", "home = /usr/bin\n");
        signed(&ws.join("scratch/7/py/.pytest_cache"), "CACHEDIR.TAG", TAG);
        // Same names, no signature: somebody's files.
        file(&ws.join("notes/target/report.md"));
        signed(&ws.join("notes/fake/target"), "CACHEDIR.TAG", "not a cache tag");
        signed(&ws.join("uploads/target"), "CACHEDIR.TAG", TAG);
        // Never followed.
        signed(&storage.join(".outside/venv"), "pyvenv.cfg", "home = /usr/bin\n");
        std::os::unix::fs::symlink(storage.join(".outside/venv"), ws.join("notes/venv")).unwrap();
        // An agent in a run.
        signed(&storage.join("b/.venv"), "pyvenv.cfg", "home = /usr/bin\n");
        let busy = |id: &str| id == "b";

        let young = sweep(&storage, None, &busy, SystemTime::now(), IDLE);
        assert!(young.lines.is_empty(), "{:?}", young.lines);
        for rel in ["notes/rust-demo/target", ".venv", "scratch/7/py/.pytest_cache"] {
            assert!(young.skipped.contains(&skip("a", rel, "younger than 3 days")), "{rel}: {:?}", young.skipped);
        }

        let l = sweep(&storage, None, &busy, later(), IDLE);
        let mut gone: Vec<String> = l.lines.iter().filter(|l| l.error.is_none()).map(|l| l.rel.clone()).collect();
        gone.sort();
        assert_eq!(gone, [".venv", "notes/rust-demo/target", "scratch/7/py/.pytest_cache"], "{:?}", l.skipped);
        assert!(ws.join("notes/rust-demo").exists() && ws.join("scratch/7/py").exists(), "only the build folder");
        for kept in ["notes/target/report.md", "notes/fake/target/built.bin", "uploads/target/built.bin"] {
            assert!(ws.join(kept).exists(), "{kept}");
        }
        assert!(l.skipped.contains(&skip("a", "notes/venv", "symlink")), "{:?}", l.skipped);
        assert!(storage.join(".outside/venv/built.bin").exists());
        assert!(l.skipped.contains(&skip("b", "", "agent is working")));
        assert!(storage.join("b/.venv/built.bin").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_scratch_entry_that_goes_takes_its_signed_build_output_in_one_line() {
        let storage = temp();
        let ws = storage.join("a");
        signed(&ws.join("scratch/debug-py/py/.pytest_cache"), "CACHEDIR.TAG", TAG);
        fs::write(ws.join("scratch/debug-py/run.log"), vec![b'x'; 8192]).unwrap();
        let bytes = du(&ws.join("scratch/debug-py")).0;
        // Past TEST_IDLE: the entry goes, and its signed cache is past the build output days too.
        let now = SystemTime::now() + TEST_IDLE + Duration::from_secs(60);
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let _anew = Anew::start();
        let mut p = untracked(rt.handle(), plan(&storage, None, &|_| false, now, IDLE, &|_| false));
        assert_eq!(p.folders.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["scratch/debug-py/py/.pytest_cache"]);
        plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Unknown, &[], &mut p);
        assert_eq!(p.folders.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(), ["scratch/debug-py"], "the entry takes its cache");
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| false, now, &|_, _| Ticket::Unknown, &no_build, &no_clone, &mut log, &|_| {});
        assert_eq!((log.lines.len(), log.removed, log.failed), (1, 1, 0), "{:?}", log.lines);
        assert_eq!(log.freed_bytes, bytes);
        assert!(!ws.join("scratch/debug-py").exists());
    }

    #[test]
    fn a_folder_written_in_after_the_plan_is_kept_as_younger() {
        let storage = temp();
        let ws = storage.join("a");
        clone(&ws.join("loft"));
        age_by(&ws, Duration::from_secs(4 * 24 * 60 * 60));
        let p = plan(&storage, None, &|_| false, SystemTime::now(), IDLE, &|_| false);
        assert!(p.folders.iter().any(|f| f.rel == "loft/target"), "{:?}", p.skipped);
        // An agent builds while the sweep is still on other folders.
        file(&ws.join("loft/target/fresh.o"));
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| false, SystemTime::now(), &no_ticket, &no_build, &no_clone, &mut log, &|_| {});
        assert!(log.skipped.contains(&skip("a", "loft/target", "younger than 3 days")), "{:?}", log.skipped);
        assert!(ws.join("loft/target/fresh.o").exists());
    }

    #[test]
    fn a_clone_written_in_during_its_git_check_is_kept_as_younger() {
        let storage = temp().join("storage");
        let ws = storage.join("a");
        file(&ws.join("c1/.git/HEAD"));
        age_by(&ws, WEEK_AND_A_DAY);
        let mut p = Plan::default();
        plan_clones(&storage, None, &|_| false, SystemTime::now(), Duration::from_secs(7 * 24 * 60 * 60), &mut p);
        let check = |_: &str, _: &str| {
            file(&ws.join("c1/fresh.txt"));
            crate::git_check::GitCheck { state: "safe", lines: vec![], loses: Default::default() }
        };
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| false, SystemTime::now(), &no_ticket, &no_build, &check, &mut log, &|_| {});
        assert_eq!(log.skipped, [skip("a", "c1", "younger than 7 days")]);
        assert!(ws.join("c1/fresh.txt").exists());
    }

    #[test]
    fn a_scratch_entry_whose_agent_starts_working_during_its_ticket_lookup_is_kept() {
        let storage = temp();
        let ws = storage.join("a");
        file(&ws.join("scratch/412/run.log"));
        let now = SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60);
        let mut p = Plan::default();
        plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Merged, &[], &mut p);
        let started = std::cell::Cell::new(false);
        let ticket = |_: &str, _: u64| {
            started.set(true);
            Ticket::Merged
        };
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| started.get(), now, &ticket, &no_build, &no_clone, &mut log, &|_| {});
        assert_eq!(log.lines[0].error.as_deref(), Some("agent started working"));
        assert!(ws.join("scratch/412/run.log").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_the_re_check_can_t_read_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let storage = temp();
        let ws = storage.join("a");
        clone(&ws.join("loft"));
        file(&ws.join("loft/target/debug/old.o"));
        age_by(&ws, Duration::from_secs(4 * 24 * 60 * 60));
        let p = plan(&storage, None, &|_| false, SystemTime::now(), IDLE, &|_| false);
        assert!(p.folders.iter().any(|f| f.rel == "loft/target"), "{:?}", p.skipped);
        let debug = ws.join("loft/target/debug");
        fs::set_permissions(&debug, fs::Permissions::from_mode(0o000)).unwrap();
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| false, SystemTime::now(), &no_ticket, &no_build, &no_clone, &mut log, &|_| {});
        fs::set_permissions(&debug, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(log.skipped.iter().any(|s| s.rel == "loft/target" && s.reason.starts_with("couldn't read it")), "{:?}", log.skipped);
        assert!(debug.join("old.o").exists());
    }

    #[test]
    fn a_scratch_entry_whose_ticket_reopened_after_the_plan_is_kept() {
        let storage = temp();
        let ws = storage.join("a");
        file(&ws.join("scratch/412/run.log"));
        let now = SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60);
        let mut p = Plan::default();
        plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Merged, &[], &mut p);
        assert_eq!(planned(&p), ["scratch/412"]);
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders.clone(), &|_| false, now, &|_, _| Ticket::Open, &no_build, &no_clone, &mut log, &|_| {});
        assert_eq!(log.skipped, [skip("a", "scratch/412", "#412 is open")]);
        assert!(ws.join("scratch/412/run.log").exists());
        // Still closed: it goes as planned.
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| false, now, &|_, _| Ticket::Merged, &no_build, &no_clone, &mut log, &|_| {});
        assert_eq!(removed_rels(&log), ["scratch/412"]);
    }

    #[cfg(unix)]
    #[test]
    fn clean_lists_build_output_outside_clones_as_build_output() {
        let storage = temp();
        let ws = storage.join("a");
        signed(&ws.join("notes/rust-demo/target"), "CACHEDIR.TAG", TAG);
        signed(&ws.join(".venv"), "pyvenv.cfg", "home = /usr/bin\n");
        file(&ws.join("notes/report.md"));
        let items = listing(&storage, None, &|_| vec![], &|_| false);
        let find = |rel: &str| items.iter().find(|i| i.rel == rel).unwrap_or_else(|| panic!("{rel}: {items:?}"));
        let t = find("notes/rust-demo/target");
        assert_eq!((t.kind, t.label.as_str(), t.ticked), ("build", "build output", true));
        let v = find(".venv");
        assert_eq!((v.kind, v.ticked), ("build", true));
        assert!(!find("notes").ticked, "reports stay unticked");
    }

    /// Dates everything in `dir` 4 days back.
    fn age(dir: &Path) {
        age_by(dir, Duration::from_secs(4 * 24 * 60 * 60));
    }

    /// Dates everything in `dir`, and `dir`, `by` back. What something else removes meanwhile is skipped.
    fn age_by(dir: &Path, by: Duration) {
        fn inside(dir: &Path, then: SystemTime) {
            let entries = match fs::read_dir(dir) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                r => r.unwrap(),
            };
            for e in entries.flatten() {
                match e.file_type() {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    t => {
                        if t.unwrap().is_dir() {
                            inside(&e.path(), then);
                        }
                    }
                }
                crate::testdir::set_modified_if_there(&e.path(), then);
            }
        }
        let then = SystemTime::now() - by;
        inside(dir, then);
        crate::testdir::set_modified(dir, then);
    }

    /// As git's own background maintenance does with its lock: a file and a folder come and go while a tree is aged.
    /// Unix only: on Windows a file being removed can't be opened, which isn't "not found".
    #[cfg(unix)]
    #[test]
    fn ageing_a_tree_skips_what_is_removed_meanwhile() {
        let dir = temp();
        file(&dir.join("repo/kept"));
        let (lock, folder) = (dir.join("repo/maintenance.lock"), dir.join("repo/pack"));
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    fs::write(&lock, "").unwrap();
                    fs::create_dir(&folder).unwrap();
                    fs::remove_file(&lock).unwrap();
                    fs::remove_dir(&folder).unwrap();
                }
            });
            let aged = std::panic::catch_unwind(|| (0..2000).for_each(|_| age_by(&dir, Duration::from_secs(60 * 60))));
            done.store(true, std::sync::atomic::Ordering::Relaxed);
            aged.unwrap();
        });
        assert!(fs::metadata(dir.join("repo/kept")).unwrap().modified().unwrap().elapsed().unwrap() >= Duration::from_secs(60 * 60));
    }

    /// An agent whose main project is octo/loft, a fake GitHub that knows #412 (merged PR), #413 (open), #414 (closed
    /// issue) and #415 (500), and its workspace. Any other number is a 404.
    fn scratch_agent(st: &AppState, name: &str) -> (crate::db::Agent, PathBuf, std::sync::Arc<crate::github::tests::Fake>) {
        let project = st.settings.boot().projects_dir.join("loft");
        fs::create_dir_all(&project).unwrap();
        git(&project, &["init", "-q"]);
        git(&project, &["remote", "add", "origin", "git@github.com:octo/loft.git"]);
        let fake = crate::github::tests::own_fake(st);
        fake.route("GET", "/repos/octo/loft/issues/412", 200, serde_json::json!({ "state": "closed", "pull_request": { "merged_at": "2026-11-01T00:00:00Z" } }));
        fake.route("GET", "/repos/octo/loft/issues/413", 200, serde_json::json!({ "state": "open" }));
        fake.route("GET", "/repos/octo/loft/issues/414", 200, serde_json::json!({ "state": "closed", "pull_request": { "merged_at": null } }));
        fake.route("GET", "/repos/octo/loft/issues/415", 500, serde_json::json!({ "message": "boom" }));
        let a = crate::tasks::tests::agent(st, name);
        let a = st.db.update_agent(&a.id, |a| (a.project, a.projects) = ("loft".into(), vec!["loft".into()])).unwrap().unwrap();
        let ws = crate::agents::workspace(st, &a.id);
        fs::create_dir_all(&ws).unwrap();
        (a, ws.canonical().unwrap(), fake)
    }

    fn removed_rels(l: &Log) -> Vec<String> {
        let mut v: Vec<_> = l.lines.iter().filter(|x| x.error.is_none()).map(|x| x.rel.clone()).collect();
        v.sort();
        v
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_ticket_s_scratch_goes_when_it_is_closed_or_merged_and_the_rest_after_7_days() {
        let st = crate::tasks::tests::state();
        let (a, ws, fake) = scratch_agent(&st, "Scratcher");
        for n in ["412", "413", "414", "415", "999", "foo"] {
            file(&ws.join(format!("scratch/{n}/out.log")));
        }
        file(&ws.join("scratch/loose.txt"));

        let l = run(&st, None, None, None).await;
        // Fresh folders stay, even for a closed ticket (it may be another project's number).
        assert!(l.lines.is_empty(), "{:?}", l.lines);
        assert!(l.skipped.contains(&skip(&a.id, "scratch/413", "#413 is open")));
        assert!(l.skipped.contains(&skip(&a.id, "scratch/412", "younger than 1 day")));
        for n in ["412", "413", "414", "415", "999", "foo"] {
            assert!(ws.join("scratch").join(n).exists(), "{n}");
        }
        assert!(fake.seen("/repos/octo/loft/issues/412").len() == 1);

        // Two days unchanged: the closed and merged go. The mtime and ctime both count, so the files are aged by
        // moving `now` on, not their mtime.
        let mut p = Plan::default();
        let later = SystemTime::now() + Duration::from_secs(2 * 24 * 3600);
        plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, later, &ticket_of, &[], &mut p);
        assert_eq!(planned(&p), ["scratch/412", "scratch/414"]);

        // A week unchanged: all but the open ticket's.
        let mut p = Plan::default();
        let week = SystemTime::now() + Duration::from_secs(8 * 24 * 3600);
        plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, week, &ticket_of, &[], &mut p);
        assert_eq!(planned(&p), ["scratch/412", "scratch/414", "scratch/415", "scratch/999", "scratch/foo", "scratch/loose.txt"]);
    }

    fn ticket_of(_: &str, n: u64) -> Ticket {
        match n {
            412 => Ticket::Merged,
            413 => Ticket::Open,
            414 => Ticket::Closed,
            415 => Ticket::Unreachable,
            _ => Ticket::Unknown,
        }
    }

    fn planned(p: &Plan) -> Vec<String> {
        let mut v: Vec<_> = p.folders.iter().map(|f| f.rel.clone()).collect();
        v.sort();
        v
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_output_in_notes_goes_after_7_days_and_reports_and_images_stay() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Tester");
        let out = ["a.xcresult/Info.plist", "logs.logarchive/x", "qa/crash.ips", "runs/1/maestro.log", "dev.log"];
        // A folder named for Maestro, or next to a maestro.log, may hold a report: only the log goes.
        let keep = ["report.md", "page.html", "data.json", "shot.png", "small.txt", "qa/notes.md", "runs/1/report.md", "runs/1/shot.png", "maestro-findings/audit.md", "maestro-run/commands.json"];
        for f in out.iter().chain(&keep) {
            file(&ws.join("notes").join(f));
        }
        fs::File::create(ws.join("notes/big.txt")).unwrap().set_len(BIG_TXT + 1).unwrap();
        file(&ws.join("notes/new.log"));

        let mut p = Plan::default();
        plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, SystemTime::now() + Duration::from_secs(8 * 24 * 3600), &ticket_of, &[], &mut p);
        let mut want: Vec<String> = ["a.xcresult", "big.txt", "dev.log", "logs.logarchive", "new.log", "qa/crash.ips", "runs/1/maestro.log"].iter().map(|f| format!("notes/{f}")).collect();
        want.sort();
        assert_eq!(planned(&p), want);
        let mut p = Plan::default();
        plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, SystemTime::now(), &ticket_of, &[], &mut p);
        assert!(p.folders.is_empty(), "young test output stays: {:?}", p.folders);
        // Run for real: nothing is removed, and no report is ever.
        run(&st, None, None, None).await;
        for f in keep {
            assert!(ws.join("notes").join(f).exists(), "{f}");
        }
        let _ = a;
    }

    // One of the repos has a `.git` symlink: Unix only.
    #[cfg(unix)]
    /// Scratch entries holding git repos in `ws`, as test Lofts and benchmarks leave them: work committed and not
    /// pushed, uncommitted or stashed, a bare repo, a remote `remote` names, a `.git` symlink. Every entry's name.
    fn scratch_repos(ws: &Path, remote: &str) -> Vec<&'static str> {
        let s = ws.join("scratch");
        let config = |dir: &Path| {
            for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
                git(dir, &["config", kv[0], kv[1]]);
            }
        };
        let committed = |dir: &Path| {
            git(dir, &["init", "-q", "-b", "main"]);
            config(dir);
            commit_in(dir, "a.txt");
        };
        // A test Loft's fake project: `git init`, a made-up remote, no commit.
        git(&s.join("412/projects/demo"), &["init", "-q", "-b", "main"]);
        git(&s.join("412/projects/demo"), &["remote", "add", "origin", remote]);
        file(&s.join("412/out.log"));
        // A commit for an open ticket, its remote the one `remote` names.
        committed(&s.join("413/repo"));
        git(&s.join("413/repo"), &["remote", "add", "origin", remote]);
        git(&s.join("no-remote"), &["init", "-q"]);
        committed(&s.join("deep/a/b/c/d/repo"));
        // Everything committed and pushed to a remote outside agent storage.
        let outside = temp().join("remote.git");
        git(&outside, &["init", "-q", "--bare", "-b", "main"]);
        git(&s.join("pushed"), &["clone", "-q", outside.to_str().unwrap(), "repo"]);
        config(&s.join("pushed/repo"));
        file(&s.join("plain/out.log"));
        git(&s.join("dirty/projects/demo"), &["init", "-q", "-b", "main"]);
        file(&s.join("dirty/projects/demo/new.txt"));
        committed(&s.join("unpushed/repo"));
        git(&s.join("unpushed/repo"), &["remote", "add", "origin", remote]);
        committed(&s.join("stashed/repo"));
        fs::write(s.join("stashed/repo/a.txt"), "changed").unwrap();
        git(&s.join("stashed/repo"), &["stash", "-q"]);
        committed(&s.join("self"));
        git(&s.join("bare/seed.git"), &["init", "-q", "--bare", "-b", "main"]);
        git(&s.join("self"), &["push", "-q", s.join("bare/seed.git").to_str().unwrap(), "main"]);
        // A worktree of a clone outside the folder, and a `.git` symlink.
        committed(&ws.join("base"));
        fs::create_dir_all(s.join("away")).unwrap();
        git(&ws.join("base"), &["worktree", "add", "-q", "--detach", s.join("away/wt").to_str().unwrap()]);
        git(&s.join("linked/real"), &["init", "-q"]);
        fs::create_dir_all(s.join("linked/repo")).unwrap();
        std::os::unix::fs::symlink(s.join("linked/real/.git"), s.join("linked/repo/.git")).unwrap();
        vec!["412", "413", "away", "bare", "deep", "dirty", "linked", "no-remote", "plain", "pushed", "self", "stashed", "unpushed"]
    }

    /// A remote that never answers, and how many times anything connected to it: git asking it (`git ls-remote`,
    /// a fetch) shows as a connection.
    fn silent_remote() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://127.0.0.1:{}/demo.git", l.local_addr().unwrap().port());
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = hits.clone();
        std::thread::spawn(move || {
            let mut held = vec![];
            for c in l.incoming().flatten() {
                seen.fetch_add(1, Ordering::SeqCst);
                held.push(c);
            }
        });
        (url, hits)
    }

    // One of the repos has a `.git` symlink: Unix only.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn clean_lists_every_scratch_entry_unlocked_whatever_its_repos_hold_and_deletes_it_with_no_check() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Cloner");
        let (remote, hits) = silent_remote();
        let entries = scratch_repos(&ws, &remote);
        git(&ws.join("notes/clone"), &["init", "-q"]);
        file(&ws.join("notes/clone/dev.log"));

        let items = preview_of(&st, Some(&a.id)).await;
        let by = |n: &str| items.iter().find(|i| i.rel == format!("scratch/{n}")).unwrap_or_else(|| panic!("no {n}")).clone();
        // None locked, nothing to check: ticked by its ticket, an open one's unticked.
        for n in &entries {
            let i = by(n);
            assert!(i.blocked.is_empty() && i.warning.is_empty() && !i.to_check, "{n}: {i:?}");
            assert_eq!(i.ticked, *n != "413", "{n}: {i:?}");
        }
        assert_eq!(by("412").label, "#412 merged");
        assert_eq!(by("413").label, "#413 open");
        assert_eq!(by("unpushed").label, "debug output");
        assert!(!items.iter().any(|i| i.rel.starts_with("notes/clone/")), "a clone in notes isn't opened");
        // A log inside a clone in notes/ can't be removed by path.
        let log = clean_paths(&st, Some(&a.id), vec![ws.join("notes/clone/dev.log")]).await;
        assert!(log.lines.iter().all(|l| l.error.is_some()) && ws.join("notes/clone/dev.log").exists(), "{:?}", log.lines);

        // Ticked, the open ticket's too: all go, with no check, though their remote never answers.
        file(&ws.join("scratch/no-remote/new.txt"));
        let paths = entries.iter().map(|n| ws.join("scratch").join(n)).collect();
        let log = tokio::time::timeout(Duration::from_secs(30), clean_paths(&st, Some(&a.id), paths)).await.expect("the clean waited on a remote");
        let want: Vec<String> = entries.iter().map(|n| format!("scratch/{n}")).collect();
        assert_eq!(removed_rels(&log), want, "{:?}", log.skipped);
        assert!(log.skipped.is_empty(), "{:?}", log.skipped);
        assert_eq!(hits.load(Ordering::SeqCst), 0, "no git asked the remote");
        assert!(!ws.join("scratch/unpushed").exists() && ws.join("base/a.txt").exists() && reads(&ws.join("base")));
    }

    // One of the repos has a `.git` symlink: Unix only.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_sweep_removes_scratch_repos_by_the_usual_rules_whatever_they_hold() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Sweeper");
        let (remote, hits) = silent_remote();
        let entries = scratch_repos(&ws, &remote);
        let plan_at = |now: SystemTime| {
            let mut p = Plan::default();
            plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, now, &ticket_of, &[], &mut p);
            p
        };
        // Fresh: #412 is merged, but a day unchanged has to pass.
        let p = plan_at(SystemTime::now());
        assert!(p.folders.is_empty(), "{:?}", p.folders);
        assert!(p.skipped.contains(&skip(&a.id, "scratch/412", "younger than 1 day")));
        // Two days on: #412 goes.
        assert_eq!(planned(&plan_at(SystemTime::now() + Duration::from_secs(2 * 24 * 3600))), ["scratch/412"]);
        // A week on: every one but the open ticket's, whatever its repos hold.
        let p = plan_at(SystemTime::now() + Duration::from_secs(8 * 24 * 3600));
        let want: Vec<String> = entries.iter().filter(|n| **n != "413").map(|n| format!("scratch/{n}")).collect();
        assert_eq!(planned(&p), want, "{:?}", p.skipped);
        assert_eq!(p.skipped, [skip(&a.id, "scratch/413", "#413 is open")]);
        // A commit made since the plan doesn't keep it either.
        let demo = ws.join("scratch/412/projects/demo");
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&demo, &["config", kv[0], kv[1]]);
        }
        commit_in(&demo, "a.txt");
        let mut log = Log::default();
        apply(&st.cfg.storage_dir.canonical().unwrap(), p.folders, &|_| false, SystemTime::now() + Duration::from_secs(8 * 24 * 3600), &ticket_of, &no_build, &no_clone, &mut log, &|_| {});
        assert_eq!(removed_rels(&log), want, "{:?}", log.skipped);
        assert!(log.skipped.is_empty(), "{:?}", log.skipped);
        assert_eq!(hits.load(Ordering::SeqCst), 0, "no git asked the remote");
        assert!(ws.join("scratch/413/repo/a.txt").exists() && reads(&ws.join("base")));
    }

    /// `scratch/<n>` as #326 left it: a clone on a detached HEAD with untracked build output, one whose origin is a
    /// clone in the same workspace with a commit not pushed, and a Cargo `target` 4 days old.
    fn benchmark_scratch(ws: &Path, n: u64) -> PathBuf {
        let s = ws.join(format!("scratch/{n}"));
        let config = |dir: &Path| {
            for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
                git(dir, &["config", kv[0], kv[1]]);
            }
        };
        let base = ws.join(format!("pra-{n}"));
        git(&base, &["init", "-q", "-b", "main"]);
        config(&base);
        commit_in(&base, "a.txt");
        git(&s, &["clone", "-q", base.to_str().unwrap(), "local"]);
        config(&s.join("local"));
        commit_in(&s.join("local"), "b.txt");
        git(&s.join("local"), &["checkout", "-q", "--detach"]);
        file(&s.join("local/.cargo-build/out.o"));
        file(&s.join("bench/target/debug/x.o"));
        fs::write(s.join("bench/target/CACHEDIR.TAG"), TAG).unwrap();
        s
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_ticks_a_closed_ticket_s_scratch_with_unpushed_clones_and_not_an_open_one_s() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Bench");
        for n in [413, 414] {
            benchmark_scratch(&ws, n);
        }
        let items = preview_of(&st, Some(&a.id)).await;
        let row = |rel: &str| items.iter().find(|i| i.rel == rel).unwrap();
        let closed = row("scratch/414");
        assert!(closed.ticked && closed.blocked.is_empty() && closed.label == "#414 closed", "{closed:?}");
        let open = row("scratch/413");
        assert!(!open.ticked && open.blocked.is_empty() && open.label == "#413 open", "{open:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_leaves_unticked_with_a_warning_a_scratch_whose_repo_has_a_worktree_outside() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Keeper");
        for n in [412, 414] {
            benchmark_scratch(&ws, n);
        }
        let outside = ws.join("wt-out");
        git(&ws.join("scratch/412/local"), &["worktree", "add", "-q", "-b", "feature", outside.to_str().unwrap()]);
        let items = preview_of(&st, Some(&a.id)).await;
        let row = |rel: &str| items.iter().find(|i| i.rel == rel).unwrap().clone();
        // Not locked: the user may still tick it.
        let kept = row("scratch/412");
        assert!(!kept.ticked && kept.blocked.is_empty() && kept.warning == format!("deleting it breaks this: {WORKTREE_OUTSIDE}"), "{kept:?}");
        let other = row("scratch/414");
        assert!(other.ticked && other.warning.is_empty(), "{other:?}");
    }

    /// `scratch/<n>/seed.git`, a bare repo with a commit not on any remote.
    fn bare_scratch(ws: &Path, n: u64) -> PathBuf {
        let seed = ws.join(format!("scratch/{n}/seed.git"));
        git(&seed, &["init", "-q", "--bare", "-b", "main"]);
        let from = ws.join(format!("pra-{n}"));
        git(&from, &["init", "-q", "-b", "main"]);
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&from, &["config", kv[0], kv[1]]);
        }
        commit_in(&from, "a.txt");
        git(&from, &["push", "-q", seed.to_str().unwrap(), "main"]);
        seed
    }

    #[test]
    fn a_closed_ticket_s_scratch_with_a_bare_repo_goes_after_a_day_unless_it_has_a_worktree_outside() {
        let storage = temp();
        let ws = storage.join("a");
        let seed = bare_scratch(&ws, 330);
        let at = |now: SystemTime| {
            let mut p = Plan::default();
            plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Closed, &[], &mut p);
            p
        };
        let reason = |p: &Plan| p.skipped.iter().find(|k| k.rel == "scratch/330").map(|k| k.reason.clone()).unwrap_or_default();
        // Two days on: it goes on the 1-day rule, its commit on no remote.
        assert_eq!(planned(&at(SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60))), ["scratch/330"]);
        // A worktree of it outside the folder keeps it.
        git(&seed, &["worktree", "add", "-q", "-b", "feature", ws.join("wt-out").to_str().unwrap()]);
        let p = at(SystemTime::now() + WEEK_AND_A_DAY);
        assert!(p.folders.is_empty() && reason(&p) == WORKTREE_OUTSIDE, "{}", reason(&p));
    }

    #[cfg(unix)]
    #[test]
    fn a_closed_ticket_s_scratch_keeps_a_bare_repo_with_no_config_and_a_separate_git_dir_whose_tree_is_outside() {
        let storage = temp();
        let ws = storage.join("a");
        let at = |now: SystemTime| {
            let mut p = Plan::default();
            plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Closed, &[], &mut p);
            p
        };
        let move_out = |seed: &Path, f: &str, n: u64| {
            let to = ws.join(format!("shared-{n}-{f}"));
            fs::rename(seed.join(f), &to).unwrap();
            std::os::unix::fs::symlink(&to, seed.join(f)).unwrap();
        };
        // Shared objects, a symlinked HEAD or refs, and no config: each still a bare repo.
        move_out(&bare_scratch(&ws, 331), "objects", 331);
        move_out(&bare_scratch(&ws, 332), "HEAD", 332);
        move_out(&bare_scratch(&ws, 333), "refs", 333);
        fs::remove_file(bare_scratch(&ws, 334).join("config")).unwrap();
        // A git dir in scratch whose work tree, with a commit of its own, is outside.
        let tree = ws.join("tree-335");
        fs::create_dir_all(ws.join("scratch/335")).unwrap();
        git(&ws, &["init", "-q", "--separate-git-dir", ws.join("scratch/335/gd").to_str().unwrap(), tree.to_str().unwrap()]);
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&tree, &["config", kv[0], kv[1]]);
        }
        commit_in(&tree, "a.txt");
        let reason = |p: &Plan, n: u64| p.skipped.iter().find(|k| k.rel == format!("scratch/{n}")).map(|k| k.reason.clone()).unwrap_or_default();
        // Two days on: the shared-objects, HEAD and refs ones go; the one with no config and the separate git dir stay,
        // their work tree maybe outside.
        let p = at(SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60));
        assert_eq!(planned(&p), ["scratch/331", "scratch/332", "scratch/333"], "{:?}", p.skipped);
        for n in [334, 335] {
            assert!(reason(&p, n) == WORKTREE_OUTSIDE, "{n}: {}", reason(&p, n));
        }
        // A git dir whose core.worktree is inside the entry is no worktree outside.
        let gd = ws.join("scratch/335/gd");
        git(&gd, &["config", "core.worktree", ws.join("scratch/335").to_str().unwrap()]);
        assert!(!worktree_outside(&ws.join("scratch/335")));
    }

    #[cfg(unix)]
    #[test]
    fn a_closed_ticket_s_scratch_keeps_a_clone_whose_core_worktree_is_outside_and_a_fifo_for_its_config_or_gitdir_stalls_nothing() {
        let storage = temp();
        let ws = storage.join("a");
        let s = benchmark_scratch(&ws, 336);
        // The sweep's plan, in a thread of its own: a read that blocks shows as no answer.
        let plan_now = |storage: &Path| {
            let (tx, rx) = std::sync::mpsc::channel();
            let storage = storage.to_path_buf();
            std::thread::spawn(move || {
                let mut p = Plan::default();
                plan_scratch(&storage, None, &|_| false, SystemTime::now() + WEEK_AND_A_DAY, &|_, _| Ticket::Closed, &[], &mut p);
                tx.send(p)
            });
            rx.recv_timeout(Duration::from_secs(30)).expect("the sweep's plan stalled")
        };
        let reason = |p: &Plan| p.skipped.iter().find(|k| k.rel == "scratch/336").map(|k| k.reason.clone()).unwrap_or_default();
        let local = s.join("local");
        // Its work tree inside the entry, relative to its git folder or absolute: it goes.
        for inside in ["..", local.to_str().unwrap()] {
            git(&local, &["config", "core.worktree", inside]);
            assert!(!worktree_outside(&s), "{inside}");
            assert_eq!(planned(&plan_now(&storage)), ["scratch/336"], "{inside}");
        }
        // Its work tree outside: kept, and the sweep says why.
        fs::create_dir_all(ws.join("tree-336")).unwrap();
        git(&local, &["config", "core.worktree", ws.join("tree-336").to_str().unwrap()]);
        assert!(worktree_outside(&s));
        let p = plan_now(&storage);
        assert!(p.folders.is_empty() && reason(&p) == WORKTREE_OUTSIDE, "{:?}", p.skipped);
        git(&local, &["config", "--unset", "core.worktree"]);
        // The same with the key on its section's line, as git reads it too.
        let config = fs::read_to_string(local.join(".git/config")).unwrap();
        fs::write(local.join(".git/config"), format!("{config}[core] worktree = {}\n", ws.join("tree-336").display())).unwrap();
        let top = crate::sys::command("git").arg("-C").arg(&local).args(["rev-parse", "--show-toplevel"]).output().unwrap().stdout;
        assert_eq!(String::from_utf8_lossy(&top).trim(), ws.join("tree-336").canonical().unwrap().to_str().unwrap(), "git reads it so");
        assert!(worktree_outside(&s));
        fs::write(local.join(".git/config"), config).unwrap();
        // A FIFO for a worktree's gitdir, then for the config: read as outside, without hanging.
        git(&local, &["worktree", "add", "-q", "-b", "inside", s.join("wt").to_str().unwrap()]);
        assert_eq!(planned(&plan_now(&storage)), ["scratch/336"]);
        for f in [".git/worktrees/wt/gitdir", ".git/config"] {
            fs::remove_file(local.join(f)).unwrap();
            assert!(crate::sys::command("mkfifo").arg(local.join(f)).status().unwrap().success());
            let p = plan_now(&storage);
            assert!(p.folders.is_empty() && reason(&p) == WORKTREE_OUTSIDE, "{f}: {:?}", p.skipped);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_closed_ticket_s_scratch_keeps_a_clone_whose_config_worktree_sets_its_work_tree_outside() {
        let storage = temp();
        let ws = storage.join("a");
        let s = benchmark_scratch(&ws, 337);
        let local = s.join("local");
        let now = SystemTime::now() + WEEK_AND_A_DAY;
        let at = || {
            let mut p = Plan::default();
            plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Closed, &[], &mut p);
            p
        };
        let reason = |p: &Plan| p.skipped.iter().find(|k| k.rel == "scratch/337").map(|k| k.reason.clone()).unwrap_or_default();
        let kept = |p: &Plan| p.folders.is_empty() && reason(p) == WORKTREE_OUTSIDE;
        let tree = ws.join("tree-337");
        fs::create_dir_all(&tree).unwrap();
        // Per-worktree config on, with a linked worktree inside the entry: it goes.
        git(&local, &["config", "extensions.worktreeConfig", "true"]);
        git(&local, &["worktree", "add", "-q", "-b", "inside", s.join("wt").to_str().unwrap()]);
        git(&s.join("wt"), &["config", "--worktree", "core.sparseCheckout", "false"]);
        assert_eq!(planned(&at()), ["scratch/337"]);
        // The linked worktree's config.worktree sets a work tree outside: kept.
        git(&s.join("wt"), &["config", "--worktree", "core.worktree", tree.to_str().unwrap()]);
        assert!(local.join(".git/worktrees/wt/config.worktree").exists());
        let p = at();
        assert!(kept(&p), "{:?}", p.skipped);
        git(&s.join("wt"), &["config", "--worktree", "--unset", "core.worktree"]);
        assert_eq!(planned(&at()), ["scratch/337"]);
        // The clone's own config.worktree does: kept.
        git(&local, &["config", "--worktree", "core.worktree", tree.to_str().unwrap()]);
        assert!(local.join(".git/config.worktree").exists() && !fs::read_to_string(local.join(".git/config")).unwrap().contains("tree-337"));
        let p = at();
        assert!(kept(&p), "{:?}", p.skipped);
        // A FIFO for it: read as outside, without hanging.
        fs::remove_file(local.join(".git/config.worktree")).unwrap();
        assert!(crate::sys::command("mkfifo").arg(local.join(".git/config.worktree")).status().unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        let entry = s.clone();
        std::thread::spawn(move || tx.send(worktree_outside(&entry)));
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)), Ok(true), "the sweep stalled");
    }

    #[cfg(unix)]
    #[test]
    fn a_fifo_for_a_top_level_clone_s_config_stalls_neither_clean_nor_the_sweep() {
        let storage = temp();
        let ws = storage.join("a");
        git(&ws.join("loft"), &["init", "-q"]);
        git(&ws.join("loft"), &["remote", "add", "origin", "https://github.com/o/loft.git"]);
        assert_eq!(main_clones(&ws, &["o/loft".into()]).get("loft").map(String::as_str), Some("o/loft"));
        fs::remove_file(ws.join("loft/.git/config")).unwrap();
        assert!(crate::sys::command("mkfifo").arg(ws.join("loft/.git/config")).status().unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(listing(&storage, None, &|_| vec!["o/loft".into()], &|_| false).len()));
        assert!(rx.recv_timeout(Duration::from_secs(30)).is_ok(), "Clean's list stalled");
        assert!(main_clones(&ws, &["o/loft".into()]).is_empty());
    }

    #[test]
    fn a_closed_ticket_s_scratch_goes_after_a_day_with_its_unpushed_clones_and_its_build_output_in_one_line() {
        let storage = temp();
        let ws = storage.join("a");
        let s = benchmark_scratch(&ws, 326);
        age_by(&ws, Duration::from_secs(4 * 24 * 60 * 60));
        let closed = |_: &str, _: u64| Ticket::Closed;
        let plan_at = |now: SystemTime| {
            let mut p = plan(&storage, None, &|_| false, now, IDLE, &|_| false);
            plan_scratch(&storage, None, &|_| false, now, &closed, &[], &mut p);
            p
        };
        // Under a day untouched by ctime: only its build output goes, on the 3 build days by mtime.
        let p = plan_at(SystemTime::now());
        assert_eq!(planned(&p), ["scratch/326/bench/target", "scratch/326/local/.cargo-build"], "{:?}", p.skipped);
        assert!(p.skipped.contains(&skip("a", "scratch/326", "younger than 1 day")), "{:?}", p.skipped);
        // Two days on: all of it, its build output in the same line, though no repo in it is pushed.
        let later = SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60);
        let p = plan_at(later);
        assert_eq!(planned(&p), ["scratch/326"]);
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| false, later, &closed, &no_build, &no_clone, &mut log, &|_| {});
        assert_eq!(removed_rels(&log), ["scratch/326"], "{:?}", log.skipped);
        assert!(!s.exists() && ws.join("pra-326/a.txt").exists());
    }

    #[test]
    fn a_scratch_entry_whose_repo_has_a_worktree_outside_stays_and_one_inside_goes_with_it() {
        let storage = temp();
        let ws = storage.join("a");
        let s = benchmark_scratch(&ws, 326);
        let now = SystemTime::now() + WEEK_AND_A_DAY;
        let at = || {
            let mut p = Plan::default();
            plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Closed, &[], &mut p);
            p
        };
        let reason = |p: &Plan| p.skipped.iter().find(|k| k.rel == "scratch/326").map(|k| k.reason.clone()).unwrap_or_default();
        // A worktree of its clone inside the entry goes with it.
        git(&s.join("local"), &["worktree", "add", "-q", "-b", "inside", s.join("wt").to_str().unwrap()]);
        assert_eq!(planned(&at()), ["scratch/326"]);
        // A worktree outside the entry with a commit of its own: kept, whatever GitHub says.
        let outside = ws.join("wt-out");
        git(&s.join("local"), &["worktree", "add", "-q", "-b", "feature", outside.to_str().unwrap()]);
        commit_in(&outside, "c.txt");
        let p = at();
        assert!(p.folders.is_empty() && reason(&p) == WORKTREE_OUTSIDE, "{:?}", p.skipped);
        assert!(worktree_outside(&s) && !worktree_outside(&ws.join("pra-326")));
    }

    #[test]
    fn a_closed_ticket_s_scratch_with_clones_stays_while_it_is_open_or_its_agent_works_or_it_reopens_and_goes_on_7_days_when_github_can_t_say() {
        let storage = temp();
        let ws = storage.join("a");
        let s = benchmark_scratch(&ws, 326);
        // A week and a day on: ctimes are today's.
        let now = SystemTime::now() + WEEK_AND_A_DAY;
        let at = |busy: &dyn Fn(&str) -> bool, t: Ticket| {
            let mut p = Plan::default();
            plan_scratch(&storage, None, busy, now, &|_, _| t, &[], &mut p);
            p
        };
        // Open: kept, and its build output is left to the build rule.
        assert!(at(&|_| false, Ticket::Open).skipped.contains(&skip("a", "scratch/326", "#326 is open")));
        // A working agent's: not looked at.
        let p = at(&|_| true, Ticket::Closed);
        assert!(p.folders.is_empty() && p.skipped.is_empty(), "{:?}", p.skipped);
        // GitHub can't say: it goes on the 7 days, its unpushed clones too, and stays before them.
        assert_eq!(planned(&at(&|_| false, Ticket::Unreachable)), ["scratch/326"]);
        let two_days = SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60);
        let mut p = Plan::default();
        plan_scratch(&storage, None, &|_| false, two_days, &|_, _| Ticket::Unreachable, &[], &mut p);
        assert!(p.folders.is_empty() && p.skipped.contains(&skip("a", "scratch/326", "younger than 7 days")), "{:?}", p.skipped);

        // Closed when planned, then reopened when removed: kept. Not known when removed: the 7 days apply.
        let mut early = Plan::default();
        plan_scratch(&storage, None, &|_| false, two_days, &|_, _| Ticket::Closed, &[], &mut early);
        assert_eq!(planned(&early), ["scratch/326"]);
        for (t, why) in [(Ticket::Open, "#326 is open"), (Ticket::Unreachable, "younger than 7 days")] {
            let mut log = Log::default();
            apply(&storage.canonical().unwrap(), early.folders.clone(), &|_| false, two_days, &|_, _| t, &no_build, &no_clone, &mut log, &|_| {});
            assert_eq!(log.skipped, [skip("a", "scratch/326", why)]);
        }
        let p = at(&|_| false, Ticket::Closed);
        // Its agent starts working before the removal: kept.
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| true, now, &|_, _| Ticket::Closed, &no_build, &no_clone, &mut log, &|_| {});
        assert_eq!(log.lines[0].error.as_deref(), Some("agent started working"));
        assert!(s.join("local/b.txt").exists());
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_symlinked_scratch_is_not_read_and_copied_old_files_are_not_old() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Linker");
        let elsewhere = ws.join("other");
        file(&elsewhere.join("412/out.log"));
        std::os::unix::fs::symlink(&elsewhere, ws.join("scratch")).unwrap();
        let mut p = Plan::default();
        plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, SystemTime::now() + Duration::from_secs(30 * 24 * 3600), &ticket_of, &[], &mut p);
        assert!(p.folders.is_empty() && p.skipped.is_empty(), "{:?}", p.folders);
        let items = preview_of(&st, Some(&a.id)).await;
        assert!(!items.iter().any(|i| i.rel.starts_with("scratch/")), "{:?}", items.iter().map(|i| &i.rel).collect::<Vec<_>>());

        // A file copied with a week-old mtime arrived today: its ctime says so.
        fs::remove_file(ws.join("scratch")).unwrap();
        file(&ws.join("scratch/misc/out.log"));
        age_by(&ws.join("scratch/misc"), Duration::from_secs(8 * 24 * 3600));
        let mut p = Plan::default();
        plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, SystemTime::now(), &ticket_of, &[], &mut p);
        assert!(p.folders.is_empty(), "{:?}", p.folders);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_rate_limited_ticket_reads_as_couldn_t_check_not_no_ticket() {
        let st = crate::tasks::tests::state();
        let (a, ws, fake) = scratch_agent(&st, "Limited");
        fake.route("GET", "/repos/octo/loft/issues/416", 429, serde_json::json!({ "message": "rate limit" }));
        file(&ws.join("scratch/416/out.log"));
        file(&ws.join("scratch/999/out.log"));
        let items = preview_of(&st, Some(&a.id)).await;
        let by = |rel: &str| items.iter().find(|i| i.rel == rel).unwrap().label.clone();
        assert_eq!(by("scratch/416"), "#416: couldn't check GitHub, goes after 7 days");
        assert_eq!(by("scratch/999"), "#999: no ticket found, goes after 7 days");
    }

    #[test]
    fn a_scratch_entry_s_ticket_is_the_number_its_name_starts_with() {
        for (name, n) in [("589", Some(589)), ("589r2", Some(589)), ("589b", Some(589)), ("589-bench", Some(589)), ("r2-589", None), ("foo", None), ("", None)] {
            assert_eq!(ticket_number(name), n, "{name}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scratch_entries_named_after_a_ticket_follow_it_in_clean_and_the_sweep() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Rounds");
        for n in ["412r2", "412b", "413b", "r2-412"] {
            file(&ws.join(format!("scratch/{n}/out.log")));
        }
        let items = preview_of(&st, Some(&a.id)).await;
        let by = |rel: &str| items.iter().find(|i| i.rel == rel).map(|i| (i.label.clone(), i.ticked)).unwrap_or_else(|| panic!("no {rel}"));
        assert_eq!(by("scratch/412r2"), ("#412 merged".into(), true));
        assert_eq!(by("scratch/412b"), ("#412 merged".into(), true));
        assert_eq!(by("scratch/413b"), ("#413 open".into(), false));
        assert_eq!(by("scratch/r2-412"), ("debug output".into(), true));
        // Two days on: #412's go on the 1-day rule, #413's stays, the one with no number waits for its 7 days.
        let mut p = Plan::default();
        plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, SystemTime::now() + Duration::from_secs(2 * 24 * 3600), &ticket_of, &[], &mut p);
        assert_eq!(planned(&p), ["scratch/412b", "scratch/412r2"]);
        assert!(p.skipped.contains(&skip(&a.id, "scratch/413b", "#413 is open")), "{:?}", p.skipped);
        assert!(p.skipped.contains(&skip(&a.id, "scratch/r2-412", "younger than 7 days")), "{:?}", p.skipped);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_in_a_run_keeps_its_scratch_repos_locked_in_clean_and_out_of_the_sweep() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Running");
        let repo = ws.join("scratch/412/repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&repo, &["config", kv[0], kv[1]]);
        }
        commit_in(&repo, "a.txt");
        let idle = preview_of(&st, Some(&a.id)).await;
        assert!(idle.iter().any(|i| i.rel == "scratch/412" && i.ticked && i.blocked.is_empty()), "{idle:?}");
        st.rt.lock().unwrap().running.insert(a.id.clone(), Default::default());
        let items = preview_of(&st, Some(&a.id)).await;
        let row = items.iter().find(|i| i.rel == "scratch/412").unwrap();
        assert!(row.blocked == "Working" && !row.ticked, "{row:?}");
        let l = clean_paths(&st, Some(&a.id), vec![ws.join("scratch/412")]).await;
        assert_eq!(l.lines[0].error.as_deref(), Some("agent started working"));
        let mut p = Plan::default();
        plan_scratch(&st.cfg.storage_dir, None, &|id| id == a.id, SystemTime::now() + WEEK_AND_A_DAY, &ticket_of, &[], &mut p);
        assert!(p.folders.is_empty(), "{:?}", p.folders);
        let l = run(&st, None, Some(&a.id), None).await;
        assert!(l.lines.is_empty() && repo.join("a.txt").exists(), "{:?}", l.lines);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_symlink_in_scratch_is_never_followed_nor_removed() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Linked");
        let outside = temp().join("work");
        git(&outside.join("repo"), &["init", "-q"]);
        file(&outside.join("repo/keep.txt"));
        file(&ws.join("scratch/412/out.log"));
        std::os::unix::fs::symlink(&outside, ws.join("scratch/412-link")).unwrap();
        let items = preview_of(&st, Some(&a.id)).await;
        let row = items.iter().find(|i| i.rel == "scratch/412-link").unwrap();
        assert!(row.kind == "symlink" && row.blocked == "symlink" && !row.ticked && row.warning.is_empty(), "{row:?}");
        let l = clean_paths(&st, Some(&a.id), vec![ws.join("scratch/412-link")]).await;
        assert!(l.lines.is_empty() && l.skipped == [skip(&a.id, "scratch/412-link", "symlink")], "{:?}", l);
        let mut p = Plan::default();
        plan_scratch(&st.cfg.storage_dir, Some(&a.id), &|_| false, SystemTime::now() + WEEK_AND_A_DAY, &ticket_of, &[], &mut p);
        assert_eq!(planned(&p), ["scratch/412"]);
        assert!(p.skipped.contains(&skip(&a.id, "scratch/412-link", "symlink")), "{:?}", p.skipped);
        assert!(ws.join("scratch/412-link").symlink_metadata().is_ok() && outside.join("repo/keep.txt").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_in_a_run_keeps_its_scratch_and_test_output() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Busy");
        file(&ws.join("scratch/412/out.log"));
        file(&ws.join("notes/old.log"));
        age_by(&ws.join("notes"), Duration::from_secs(8 * 24 * 3600));
        let mut p = Plan::default();
        plan_scratch(&st.cfg.storage_dir, None, &|id| id == a.id, SystemTime::now() + Duration::from_secs(8 * 24 * 3600), &|_, _| Ticket::Merged, &[], &mut p);
        assert!(p.folders.is_empty());
        plan_scratch(&st.cfg.storage_dir, None, &|_| false, SystemTime::now() + Duration::from_secs(8 * 24 * 3600), &|_, _| Ticket::Merged, &[], &mut p);
        assert_eq!(p.folders.len(), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_lists_scratch_by_ticket_and_test_output_ticked_and_removes_only_those_in_notes() {
        let st = crate::tasks::tests::state();
        let (a, ws, _fake) = scratch_agent(&st, "Cleaner");
        for n in ["412", "413", "999"] {
            file(&ws.join(format!("scratch/{n}/out.log")));
        }
        file(&ws.join("scratch/foo/out.log"));
        file(&ws.join("notes/report.md"));
        file(&ws.join("notes/qa/run.xcresult/Info.plist"));
        file(&ws.join("notes/qa/summary.md"));

        let items = preview_of(&st, Some(&a.id)).await;
        let by = |rel: &str| items.iter().find(|i| i.rel == rel).unwrap_or_else(|| panic!("{rel} not listed: {:?}", items.iter().map(|i| &i.rel).collect::<Vec<_>>()));
        assert!(!items.iter().any(|i| i.rel == "scratch"), "scratch is listed by its entries");
        assert_eq!((by("scratch/412").label.as_str(), by("scratch/412").ticked), ("#412 merged", true));
        assert_eq!((by("scratch/413").label.as_str(), by("scratch/413").ticked), ("#413 open", false));
        assert_eq!(by("scratch/999").label, "#999: no ticket found, goes after 7 days");
        assert_eq!((by("scratch/foo").label.as_str(), by("scratch/foo").ticked), ("debug output", true));
        assert_eq!((by("notes/qa/run.xcresult").label.as_str(), by("notes/qa/run.xcresult").ticked), ("test output", true));
        assert_eq!((by("notes").label.as_str(), by("notes").ticked), ("reports and notes", false));
        assert!(!items.iter().any(|i| i.rel.ends_with(".md")), "reports are never listed");

        // A report inside notes can't be removed by path; test output and scratch can.
        let log = clean_paths(&st, Some(&a.id), vec![ws.join("notes/qa/summary.md"), ws.join("notes/qa/run.xcresult"), ws.join("scratch/412")]).await;
        assert_eq!(removed_rels(&log), ["notes/qa/run.xcresult", "scratch/412"], "{:?}", log.lines);
        assert!(log.skipped.iter().any(|s| s.rel == "notes/qa/summary.md"));
        assert!(ws.join("notes/qa/summary.md").exists() && !ws.join("scratch/412").exists());
    }

    #[test]
    fn a_running_agent_s_workspace_and_a_fresh_clone_are_skipped() {
        let storage = temp();
        clone(&storage.join("running/loft"));
        clone(&storage.join("idle/old"));
        age(&storage.join("running"));
        age(&storage.join("idle/old"));
        clone(&storage.join("idle/fresh"));

        let r = sweep(&storage, None, &|id| id == "running", SystemTime::now(), IDLE);

        assert!(!storage.join("idle/old/target").exists(), "an idle clone keeps its build output");
        assert!(storage.join("idle/fresh/target").exists(), "a fresh clone lost its build output");
        assert!(storage.join("running/loft/target").exists(), "a running agent's build output was removed");
        assert!(r.removed_paths().iter().all(|p| p.starts_with(storage.join("idle/old"))), "{:?}", r.lines);
    }

    #[test]
    fn a_run_that_starts_mid_sweep_keeps_its_build_output() {
        let storage = temp();
        clone(&storage.join("a/loft"));
        clone(&storage.join("a/homebase"));
        // Idle when the sweep reaches the workspace, running by the time it reaches a clone.
        let asked = std::cell::Cell::new(0);
        let busy = |_: &str| {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };
        let r = sweep(&storage, None, &busy, later(), IDLE);
        assert_eq!(r.removed, 0, "{:?}", r.lines);
        assert!(storage.join("a/loft/target").exists());
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_in_a_run_is_skipped_but_one_with_only_a_leftover_process_is_not() {
        use std::os::unix::process::CommandExt;
        let st = crate::tasks::tests::state();
        let (server, idle) = (crate::tasks::tests::agent(&st, "Server"), crate::tasks::tests::agent(&st, "Idle"));
        for a in [&server, &idle] {
            let ws = crate::agents::workspace(&st, &a.id);
            clone(&ws.join("loft"));
            age(&ws);
        }
        // A detached dev server: a process in a session of its own, recorded as the agent's.
        let mut cmd = crate::sys::command("/bin/sleep");
        cmd.arg("60");
        unsafe { cmd.pre_exec(|| if libc::setsid() == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) }) };
        let mut dev = cmd.spawn().unwrap();
        crate::processes::record(&st.cfg.storage_dir, &server.id, dev.id()).unwrap();

        // In a run, its dev server is its own.
        st.rt.lock().unwrap().running.insert(server.id.clone(), Default::default());
        run(&st, None, None, None).await;
        assert!(crate::agents::workspace(&st, &server.id).join("loft/target").exists(), "an agent in a run lost its build output");
        assert!(!crate::agents::workspace(&st, &idle.id).join("loft/target").exists());

        // Out of the run, a leftover server doesn't lock it.
        st.rt.lock().unwrap().running.remove(&server.id);
        run(&st, None, None, None).await;
        let _ = dev.kill();
        let _ = dev.wait();
        assert!(!crate::agents::workspace(&st, &server.id).join("loft/target").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn one_agent_s_sweep_leaves_the_last_log_alone() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Gone");
        let ws = crate::agents::workspace(&st, &a.id);
        clone(&ws.join("loft"));
        age(&ws);
        let one = run(&st, None, Some(&a.id), None).await;
        assert!(one.removed > 0);
        assert!(st.rt.lock().unwrap().sweep.at.is_none(), "the last log is a deleted agent's");
        run(&st, Some("Daily sweep"), None, None).await;
        assert!(st.rt.lock().unwrap().sweep.at.is_some());
    }

    #[test]
    fn sizes_are_disk_blocks_like_the_freed_bytes() {
        let storage = temp();
        clone(&storage.join("a/loft"));
        let (before, _) = du(&storage.join("a/loft/target"));
        let r = sweep(&storage, None, &|_| false, later(), IDLE);
        let line = r.lines.iter().find(|l| l.path.ends_with("loft/target")).unwrap();
        assert_eq!(line.bytes, before);
        // NTFS keeps a file this small in its file table, with no cluster of its own.
        #[cfg(unix)]
        assert!(before >= 4096, "a 1-byte file takes a block: {before}");
    }

    fn kept(path: &Path) -> Option<Measured> {
        SIZES.lock().unwrap().as_ref()?.get(path).copied()
    }

    /// Makes `path`'s measure, and its folders', `age` old.
    fn make_old(path: &Path, age: Duration) {
        for m in SIZES.lock().unwrap().iter_mut().flatten().filter(|(p, _)| p.starts_with(path)).map(|(_, m)| m) {
            m.at = SystemTime::now() - age;
        }
    }

    #[test]
    fn one_walk_of_a_folder_keeps_its_folders_measures_as_their_own_walks_would() {
        let storage = temp();
        clone(&storage.join("a/loft"));
        file(&storage.join("a/scratch/x/y"));
        let (total, _) = measure_now(&storage);
        assert_eq!(total, du(&storage).0);
        for rel in ["a", "a/loft", "a/loft/target", "a/loft/frontend/node_modules", "a/scratch/x"] {
            assert_eq!(kept(&storage.join(rel)).map(|m| m.bytes), Some(du(&storage.join(rel)).0), "{rel}");
        }
        assert_eq!(kept(&storage.join("a/loft/frontend/node_modules/vite")), None, "deeper than KEEP_LEVELS");
        assert_eq!(kept(&storage.join("a/loft/frontend/node_modules/vite/index.js")), None, "files aren't kept");
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_kept_from_a_walk_counts_a_hard_link_only_when_all_its_links_are_in_it() {
        let storage = temp();
        file(&storage.join("a/deps/x"));
        fs::create_dir_all(storage.join("a/bin")).unwrap();
        fs::hard_link(storage.join("a/deps/x"), storage.join("a/bin/x")).unwrap();
        measure_now(&storage);
        assert_eq!(kept(&storage.join("a/deps")).unwrap().bytes, du(&storage.join("a/deps")).0);
        assert_eq!(kept(&storage.join("a")).unwrap().bytes, du(&storage.join("a")).0);
        assert!(kept(&storage.join("a")).unwrap().bytes > kept(&storage.join("a/deps")).unwrap().bytes + kept(&storage.join("a/bin")).unwrap().bytes, "both links inside a: counted there only");
    }

    #[test]
    fn settings_shows_the_last_measure_whatever_its_age_and_only_old_ones_are_measured_again() {
        let storage = temp();
        file(&storage.join("a/x"));
        measure_now(&storage);
        let before = kept(&storage.join("a")).unwrap();
        file(&storage.join("a/more/y"));

        // Just measured: shown as is, nothing to measure again.
        let (n, seen) = shown(|| size(&storage.join("a")));
        assert_eq!((n, seen.oldest, seen.stale.len()), (before.bytes, Some(before.at), 0));

        // An hour old: still shown at once, and listed to measure again.
        make_old(&storage, Duration::from_secs(3600));
        let (n, seen) = shown(|| size(&storage.join("a")));
        assert_eq!(n, before.bytes);
        assert_eq!(seen.stale, [storage.join("a")]);
        assert!(seen.oldest.unwrap().elapsed().unwrap() >= Duration::from_secs(3600));

        // Outside Settings (a sweep, a removal) an old measure is never used.
        assert!(size(&storage.join("a")) > before.bytes);
        assert!(kept(&storage.join("a")).unwrap().at.elapsed().unwrap() < SIZE_FOR);
    }

    #[test]
    fn a_sweep_measures_anew_what_was_measured_before_it_started() {
        let storage = temp();
        file(&storage.join("a/x"));
        let before = measure_now(&storage).0;
        file(&storage.join("a/more/y"));
        assert_eq!(size(&storage.join("a")), kept(&storage.join("a")).unwrap().bytes, "outside a sweep, a minute's reuse");
        let _anew = Anew::start();
        assert!(size(&storage) > before, "in a sweep, measured again");
        assert_eq!(size(&storage), kept(&storage).unwrap().bytes);
    }

    #[test]
    fn a_sweep_measures_anew_what_was_measured_in_the_future() {
        let storage = temp();
        file(&storage.join("a/x"));
        let _anew = Anew::start();
        let ahead = Measured { at: SystemTime::now() + Duration::from_secs(3600), bytes: 1, newest: SystemTime::UNIX_EPOCH };
        SIZES.lock().unwrap().get_or_insert_default().insert(key(&storage.join("a")), ahead);
        assert_eq!(size(&storage.join("a")), du(&storage.join("a")).0, "a clock set back, or a crafted file: walked again");
    }

    #[test]
    fn shown_ends_when_its_work_panics() {
        let _ = std::panic::catch_unwind(|| shown(|| panic!("walk failed")));
        assert!(SHOWN.with_borrow(Option::is_none), "a sweep on this thread measures again");
    }

    #[test]
    fn a_removal_takes_its_bytes_off_the_folders_it_was_in_without_walking_them() {
        let storage = temp();
        clone(&storage.join("a/loft"));
        measure_now(&storage);
        let (ws, target) = (kept(&storage.join("a")).unwrap(), kept(&storage.join("a/loft/target")).unwrap());
        fs::remove_dir_all(storage.join("a/loft/target")).unwrap();
        forget(&storage.join("a/loft/target"), target.bytes);
        assert_eq!(kept(&storage.join("a/loft/target")), None);
        assert_eq!(kept(&storage.join("a/loft/target/debug")), None, "what was in it goes too");
        let after = kept(&storage.join("a")).unwrap();
        assert_eq!((after.bytes, after.at), (ws.bytes - target.bytes, ws.at), "the same measure, less what went");
        assert_eq!(after.bytes, du(&storage.join("a")).0);
    }

    #[test]
    fn sizes_last_across_a_restart_and_a_week_old_one_isnt_saved() {
        let (storage, data) = (temp(), temp().join("data"));
        fs::create_dir_all(&data).unwrap();
        file(&storage.join("a/x"));
        file(&storage.join("b/x"));
        measure_now(&storage.join("a"));
        measure_now(&storage.join("b"));
        let a = kept(&storage.join("a")).unwrap();
        make_old(&storage.join("b"), KEEP_FOR);
        UNSAVED.store(true, Ordering::Relaxed);
        save_sizes(&data);

        // What a restart reads back.
        let back = saved_sizes(&data);
        let a_back = back[&storage.join("a")];
        assert_eq!(a_back.bytes, a.bytes);
        assert_eq!(a_back.at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs(), a.at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs());
        assert!(!back.contains_key(&storage.join("b")));
        assert!(saved_sizes(&storage).is_empty(), "no file: none");
    }

    #[test]
    fn a_walk_that_started_before_a_removal_isnt_kept() {
        let storage = temp();
        file(&storage.join("a/loft/target/x"));
        measure_now(&storage);
        let (before, removals) = (kept(&storage.join("a")).unwrap(), REMOVALS.load(Ordering::Relaxed));
        // The walk counted target/; the removal lands before it keeps its measure.
        let mut walked = vec![];
        let (n, _) = du_keeping(&storage, &mut walked);
        let target = kept(&storage.join("a/loft/target")).unwrap().bytes;
        fs::remove_dir_all(storage.join("a/loft/target")).unwrap();
        forget(&storage.join("a/loft/target"), target);
        keep(&storage, removals, Measured { at: SystemTime::now(), bytes: n, newest: SystemTime::now() }, walked);
        assert_eq!(kept(&storage.join("a/loft/target")), None, "the removed folder doesn't come back");
        assert_eq!(kept(&storage.join("a")).unwrap().bytes, before.bytes - target);

        // A removal somewhere else doesn't drop a walk of `b`.
        file(&storage.join("b/x"));
        let removals = REMOVALS.load(Ordering::Relaxed);
        let mut walked = vec![];
        let (n, _) = du_keeping(&storage.join("b"), &mut walked);
        forget(&storage.join("a/loft"), 0);
        keep(&storage.join("b"), removals, Measured { at: SystemTime::now(), bytes: n, newest: SystemTime::now() }, walked);
        assert_eq!(kept(&storage.join("b")).map(|m| m.bytes), Some(n));
    }

    #[test]
    fn sizes_are_saved_whole_and_a_save_beside_another_leaves_a_readable_file() {
        let (storage, data) = (temp(), temp().join("data"));
        fs::create_dir_all(&data).unwrap();
        for n in 0..50 {
            file(&storage.join(format!("w{n}/x")));
        }
        measure_now(&storage);
        std::thread::scope(|t| {
            for _ in 0..8 {
                t.spawn(|| {
                    UNSAVED.store(true, Ordering::Relaxed);
                    save_sizes(&data);
                });
            }
        });
        assert!(saved_sizes(&data).contains_key(&storage.join("w49")));
        assert!(!data.join(format!("{SIZES_FILE}.tmp")).exists(), "renamed, not left beside it");
        // Never written in place: a reader sees the old file or the new one, whole.
        #[cfg(unix)]
        {
            let inode = || fs::metadata(data.join(SIZES_FILE)).unwrap().ino();
            let before = inode();
            UNSAVED.store(true, Ordering::Relaxed);
            save_sizes(&data);
            assert_ne!(inode(), before, "a new file renamed over the old one");
        }
    }

    #[test]
    fn the_saved_sizes_are_read_even_when_a_size_was_measured_first() {
        let (storage, data) = (temp(), temp().join("data"));
        fs::create_dir_all(&data).unwrap();
        file(&storage.join("saved/x"));
        file(&storage.join("new/x"));
        let m = Measured { at: SystemTime::now(), bytes: 42, newest: SystemTime::now() };
        let saved = HashMap::from([(storage.join("saved").to_string_lossy().into_owned(), (m.at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs(), 42u64, 0u64))]);
        fs::write(data.join(SIZES_FILE), serde_json::to_vec(&saved).unwrap()).unwrap();
        // As at a restart: something measures before Settings reads the file.
        let new = size(&storage.join("new"));
        read_sizes(&data);
        assert_eq!(kept(&storage.join("saved")).map(|m| m.bytes), Some(42));
        assert_eq!(kept(&storage.join("new")).map(|m| m.bytes), Some(new), "what was measured since stays");
    }

    #[test]
    fn saved_sizes_read_after_a_removal_leave_it_out() {
        let (storage, data) = (temp(), temp().join("data"));
        fs::create_dir_all(&data).unwrap();
        file(&storage.join("a/target/x"));
        file(&storage.join("a/old/x"));
        let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
        let row = |rel: &str, bytes: u64| (storage.join(rel).to_string_lossy().into_owned(), (secs, bytes, 0u64));
        let saved = HashMap::from([row("a", 1000), row("a/target", 600), row("a/old", 300), row("a/gone", 50)]);
        fs::write(data.join(SIZES_FILE), serde_json::to_vec(&saved).unwrap()).unwrap();
        // Before Settings reads the file: a clean removes target/, and a/gone went while Loft was stopped.
        fs::remove_dir_all(storage.join("a/target")).unwrap();
        forget(&storage.join("a/target"), 600);
        read_sizes(&data);
        assert_eq!(kept(&storage.join("a/target")), None, "removed: not read back");
        assert_eq!(kept(&storage.join("a/gone")), None, "gone: not read");
        assert_eq!(kept(&storage.join("a")).map(|m| m.bytes), Some(400), "the folder reads without what was removed");
        assert_eq!(kept(&storage.join("a/old")).map(|m| m.bytes), Some(300));
    }

    #[test]
    fn saved_sizes_leave_out_a_row_from_the_future_or_past_what_a_time_holds() {
        let data = temp();
        let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
        let saved = HashMap::from([("/now", (secs, 1u64, 0u64)), ("/ahead", (secs + 3600, 1, 0)), ("/huge", (u64::MAX, 1, 0)), ("/huge-newest", (secs, 1, u64::MAX)), ("/past-a-date", (secs, 1, 10u64.pow(13))), ("/last-utc-second", (secs, 1, 8_210_266_876_799)), ("/past-windows", (secs, 1, 10u64.pow(12)))]);
        fs::write(data.join(SIZES_FILE), serde_json::to_vec(&saved).unwrap()).unwrap();
        let read = saved_sizes(&data);
        assert_eq!(read.keys().collect::<Vec<_>>(), [Path::new("/now")], "no panic, and only the row measured by now");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_of_an_unknown_agent_keeps_no_measure_of_its_folder() {
        let st = crate::tasks::tests::state();
        fs::create_dir_all(&st.cfg.storage_dir).unwrap();
        assert!(preview_of(&st, Some("nobody-here")).await.is_empty());
        let missing = key(&st.cfg.storage_dir.join("nobody-here"));
        assert!(SIZES.lock().unwrap().as_ref().is_none_or(|s| !s.keys().any(|p| p.starts_with(&missing))), "no row for a folder that isn't there");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_of_an_agent_spelled_in_another_case_lists_and_measures_nothing() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Other Case");
        let other = a.id.to_uppercase();
        assert_ne!(other, a.id, "the id has a letter");
        assert!(preview_of(&st, Some(&other)).await.is_empty());
        let spelled = ws.parent().unwrap().join(&other);
        assert!(SIZES.lock().unwrap().as_ref().is_none_or(|s| !s.keys().any(|p| p.starts_with(&spelled))), "no row under that spelling");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_still_lists_with_a_saved_newest_change_past_what_a_date_holds() {
        let st = crate::tasks::tests::state();
        let (a, ws) = workspace_with_everything(&st, "Far Future");
        let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
        let row = |p: PathBuf| (p.to_string_lossy().into_owned(), (secs, 1u64, 10u64.pow(13)));
        let saved = HashMap::from([row(ws.clone()), row(ws.join("notes")), row(ws.join("dev.log"))]);
        fs::write(st.settings.dir().join(SIZES_FILE), serde_json::to_vec(&saved).unwrap()).unwrap();
        read_sizes(st.settings.dir());
        let items = preview_of(&st, Some(&a.id)).await;
        assert!(items.iter().any(|i| i.name == "notes") && items.iter().any(|i| i.name == "dev.log"), "{items:?}");
    }

    #[test]
    fn a_walker_that_panics_fails_the_whole_walk() {
        let n: Vec<u32> = (0..20).collect();
        let r = std::panic::catch_unwind(|| in_parallel(&n, |&x| if x == 13 { panic!("unreadable") } else { x }));
        assert!(r.is_err(), "no measure without that walker's share");
    }

    #[cfg(unix)]
    #[test]
    fn a_path_through_a_symlinked_folder_is_the_same_measure_and_a_symlink_itself_isnt_followed() {
        let storage = temp();
        file(&storage.join("real/a/x"));
        std::os::unix::fs::symlink(storage.join("real"), storage.join("link")).unwrap();
        measure_now(&storage.join("real/a"));
        assert_eq!(key(&storage.join("link/a")), storage.join("real/a"));
        assert!(kept(&key(&storage.join("link/a"))).is_some());
        assert_eq!(key(&storage.join("link")), storage.join("link"), "the link itself, not its target");
    }

    #[test]
    fn a_measure_from_the_future_is_old() {
        let later = SystemTime::now() + Duration::from_secs(3600);
        assert_eq!(super::age(&Measured { at: later, bytes: 0, newest: later }), Duration::MAX);
    }

    #[test]
    fn in_parallel_answers_in_order() {
        let n: Vec<u32> = (0..100).collect();
        assert_eq!(in_parallel(&n, |x| x * 2), n.iter().map(|x| x * 2).collect::<Vec<_>>());
        assert!(in_parallel(&[] as &[u32], |x| *x).is_empty());
    }

    #[test]
    fn with_cargo_build_a_fresh_clone_s_duplicate_cargo_output_goes_and_its_binary_stays() {
        let storage = temp();
        let ws = storage.join("a");
        clone(&ws.join("loft"));
        for f in ["target/debug/deps/x.rlib", "target/debug/incremental/x", "target/debug/build/x", "target/release/deps/y.rlib"] {
            file(&ws.join("loft").join(f));
        }
        file(&ws.join(".cargo-build/debug/deps/x.rlib"));

        // Built just now: only the duplicates go.
        let p = plan(&storage, None, &|_| false, SystemTime::now(), IDLE, &|_| false);
        let mut rels: Vec<_> = p.folders.iter().map(|f| f.rel.as_str()).collect();
        rels.sort();
        assert_eq!(rels, ["loft/target/debug/build", "loft/target/debug/deps", "loft/target/debug/incremental", "loft/target/release/deps"]);
        let r = sweep(&storage, None, &|_| false, SystemTime::now(), IDLE);
        assert_eq!(r.removed, 4);
        assert!(ws.join("loft/target/debug/app").exists(), "the binary stays");
        assert!(!ws.join("loft/target/debug/deps").exists());
        assert!(ws.join(".cargo-build/debug/deps/x.rlib").exists(), "the shared build stays while it's in use");
        assert!(ws.join("loft/frontend/node_modules/vite/index.js").exists(), "fresh build output stays");
    }

    #[test]
    fn without_cargo_build_a_fresh_clone_keeps_its_cargo_output() {
        let storage = temp();
        let ws = storage.join("a");
        clone(&ws.join("loft"));
        file(&ws.join("loft/target/debug/deps/x.rlib"));
        assert!(plan(&storage, None, &|_| false, SystemTime::now(), IDLE, &|_| false).folders.is_empty());
    }

    #[test]
    fn each_folder_carries_its_equivalent_command() {
        let storage = temp();
        clone(&storage.join("a/loft"));
        let p = plan(&storage, None, &|_| false, later(), IDLE, &|_| false);
        let f = p.folders.iter().find(|f| f.rel == "loft/target").unwrap();
        assert!(f.path.is_absolute());
        assert_eq!(f.command, rm_command(&f.path));
        #[cfg(unix)]
        assert_eq!(f.command, format!("rm -rf {}", f.path.display()));
        assert_eq!(rm_command(Path::new("/w/it's here/target")), r"rm -rf '/w/it'\''s here/target'");
    }

    #[test]
    fn one_workspace_alone_is_swept_when_named() {
        let storage = temp();
        clone(&storage.join("a/loft"));
        clone(&storage.join("b/loft"));
        sweep(&storage, Some("a"), &|_| false, later(), IDLE);
        assert!(!storage.join("a/loft/target").exists());
        assert!(storage.join("b/loft/target").exists());
    }

    #[test]
    fn clean_lists_every_agents_items_with_their_type() {
        let storage = temp();
        clone(&storage.join("a/loft"));
        file(&storage.join("a/node_modules/x/index.js"));
        file(&storage.join("a/notes.md"));
        clone(&storage.join("b/loft"));
        let items = listing(&storage, None, &|_| vec![], &|id| id == "b");
        let kind = |agent: &str, name: &str| items.iter().find(|i| i.agent == agent && i.name == name).map(|i| i.kind);
        assert_eq!(kind("a", "loft"), Some("clone"));
        assert_eq!(kind("a", "node_modules"), Some("build"));
        assert_eq!(kind("a", "notes.md"), Some("file"));
        assert!(items.iter().filter(|i| i.agent == "b").all(|i| i.blocked == "Working"), "a Working agent's rows are locked");
        assert!(items.iter().filter(|i| i.agent == "a").all(|i| i.blocked.is_empty() || i.blocked == "symlink"));
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_followed_and_nothing_outside_the_agents_folder_is_touched() {
        let root = temp();
        let storage = root.join("agent-local-storage");
        // Loft's own checkout, next to the agents' folder, and another folder outside it.
        let loft = root.join("loft");
        clone(&loft);
        let outside = root.join("outside");
        file(&outside.join("lib/index.js"));

        let ws = storage.join("a");
        clone(&ws.join("app"));
        std::os::unix::fs::symlink(&loft, ws.join("loft")).unwrap();
        fs::create_dir_all(ws.join("app/web")).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("app/web/node_modules")).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("app/target/linked")).unwrap();
        // A whole workspace that is a symlink to Loft's checkout.
        std::os::unix::fs::symlink(&loft, storage.join("b")).unwrap();

        let r = sweep(&storage, None, &|_| false, later(), IDLE);

        assert!(!ws.join("app/target").exists(), "the real target/ is removed");
        assert!(ws.join("app/web/node_modules").symlink_metadata().is_ok(), "a symlinked node_modules is left alone");
        for kept in ["target/debug/app", "frontend/node_modules/vite/index.js", "ios/build/App.app/App"] {
            assert!(loft.join(kept).exists(), "Loft's checkout lost {kept}");
        }
        assert!(outside.join("lib/index.js").exists(), "a symlink target was removed");
        assert!(r.removed_paths().iter().all(|p| p.starts_with(&storage)), "{:?}", r.lines);
        assert!(r.skipped.contains(&skip("a", "app/web/node_modules", "symlink")), "{:?}", r.skipped);
        assert!(r.skipped.contains(&skip("b", "", "symlink")), "{:?}", r.skipped);
        // Nor does Clean list a symlinked workspace.
        assert!(listing(&storage, None, &|_| vec![], &|_| false).iter().all(|i| i.agent == "a"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn deleting_an_agent_but_keeping_its_files_sweeps_its_workspace() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Gone");
        let ws = crate::agents::workspace(&st, &a.id);
        clone(&ws.join("loft"));
        age(&ws);

        let uri: axum::http::Uri = "/?purge_files=false".parse().unwrap();
        let opts = axum::extract::Query::try_from_uri(&uri).unwrap();
        let _ = crate::api::delete_agent(axum::extract::State(st.clone()), axum::extract::Path(a.id.clone()), opts).await.ok().unwrap();

        // The sweep is the task it spawned: waits for it to end, however long it queues behind other tests' sweeps.
        let ended = async {
            while tokio::runtime::Handle::current().metrics().num_alive_tasks() > 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(60), ended).await.expect("the sweep task never ended");
        assert!(!ws.join("loft/target").exists(), "the kept workspace's build output stays");
        assert!(ws.join("loft/src/main.rs").exists());
    }

    /// An idle agent of project loft with a workspace, and `origin`: a bare `loft.git` holding main, pushed.
    fn pushed_workspace(st: &AppState) -> (crate::db::Agent, PathBuf, PathBuf) {
        let a = crate::tasks::tests::agent(st, "Git Tester");
        let a = st.db.update_agent(&a.id, |a| (a.project, a.projects) = ("loft".into(), vec!["loft".into()])).unwrap().unwrap();
        let ws = crate::agents::workspace(st, &a.id);
        fs::create_dir_all(&ws).unwrap();
        let ws = ws.canonical().unwrap();
        let origin = temp().join("loft.git");
        git(&origin, &["init", "-q", "--bare", "-b", "main"]);
        let seed = temp().join("seed");
        git(&temp(), &["clone", "-q", origin.to_str().unwrap(), seed.to_str().unwrap()]);
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&seed, &["config", kv[0], kv[1]]);
        }
        git(&seed, &["switch", "-q", "-c", "main"]);
        file(&seed.join("a.txt"));
        git(&seed, &["add", "a.txt"]);
        git(&seed, &["commit", "-q", "-m", "a"]);
        git(&seed, &["push", "-q", "-u", "origin", "main"]);
        (a, ws, origin)
    }

    /// A clone of `origin` named `name` in `ws`, everything pushed.
    fn pushed_clone(ws: &Path, origin: &Path, name: &str) -> PathBuf {
        let dir = ws.join(name);
        git(ws, &["clone", "-q", origin.to_str().unwrap(), name]);
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&dir, &["config", kv[0], kv[1]]);
        }
        dir
    }

    fn commit_in(dir: &Path, f: &str) {
        file(&dir.join(f));
        git(dir, &["add", f]);
        git(dir, &["commit", "-q", "-m", f]);
    }

    const WEEK_AND_A_DAY: Duration = Duration::from_secs(8 * 24 * 60 * 60);

    // The GitHub remote is a local folder named like its url (`/…/github.com/octo/r.git`): a Unix path.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn an_idle_clone_and_its_worktree_with_everything_on_github_go_with_the_sweep() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let remote = temp().join("github.com/octo/sweepidle.git");
        git(remote.parent().unwrap(), &["clone", "-q", "--bare", origin.to_str().unwrap(), "sweepidle.git"]);
        crate::git_check::FAKE_GITHUB.lock().unwrap().push(("octo/sweepidle".into(), Some(remote.clone())));
        let loft = pushed_clone(&ws, &remote, "loft");
        // A branch whose pull request was merged and its branch deleted: only GitHub can tell it is pushed.
        git(&loft, &["switch", "-q", "-c", "feat"]);
        commit_in(&loft, "f.txt");
        git(&loft, &["push", "-q", "origin", "feat:refs/pull/1/head"]);
        git(&loft, &["switch", "-q", "main"]);
        git(&loft, &["worktree", "add", "-q", "--detach", "../wt", "main"]);
        file(&ws.join("notes/report.md"));
        age_by(&ws, WEEK_AND_A_DAY);
        // Its Xcode DerivedData entry, built from just now: it goes with the clone.
        let dd = crate::derived_data::tests::entry(st.cfg.derived_data.as_ref().unwrap(), "Loft-aaaaaaaaaaaaaaaaaaaaaaaaaaaa", &loft.join("ios/Loft.xcodeproj"));

        let l = run(&st, Some("Daily sweep"), Some(&a.id), None).await;
        assert_eq!(removed_rels(&l), ["DerivedData/Loft-aaaaaaaaaaaaaaaaaaaaaaaaaaaa", "loft", "wt"], "{:?}", l.skipped);
        assert_eq!(l.lines.iter().map(|x| x.rel.as_str()).collect::<Vec<_>>(), ["wt", "loft", "DerivedData/Loft-aaaaaaaaaaaaaaaaaaaaaaaaaaaa"], "the worktree first, so its base clone can follow");
        assert!(!dd.exists());
        assert!(l.lines.iter().all(|x| x.bytes > 0 && x.command.starts_with("rm -rf ")), "{:?}", l.lines);
        assert!(!loft.exists() && !ws.join("wt").exists());
        assert!(ws.join("notes/report.md").exists());
    }

    #[test]
    fn clones_are_checked_a_few_at_a_time_and_a_base_clone_after_its_worktrees_go() {
        let storage = temp().join("storage");
        let ws = storage.join("a");
        let worktrees = ["w1", "w2", "w3", "w4", "w5"];
        for n in worktrees {
            file(&ws.join(n).join("x.txt"));
            fs::write(ws.join(n).join(".git"), "gitdir: ../base/.git/worktrees/x").unwrap();
        }
        file(&ws.join("base/.git/HEAD"));
        age_by(&ws, WEEK_AND_A_DAY);
        let mut p = Plan::default();
        plan_clones(&storage, None, &|_| false, SystemTime::now(), Duration::from_secs(7 * 24 * 60 * 60), &mut p);
        let (now, most) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
        let check = |_: &str, rel: &str| {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(100));
            now.fetch_sub(1, Ordering::SeqCst);
            // As Check says: a base clone with worktrees isn't safe.
            let safe = rel != "base" || worktrees.iter().all(|w| !ws.join(w).exists());
            crate::git_check::GitCheck { state: if safe { "safe" } else { "unsafe" }, lines: vec![], loses: Default::default() }
        };
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| false, SystemTime::now(), &no_ticket, &no_build, &check, &mut log, &|_| {});
        assert_eq!(most.into_inner(), crate::git_check::CHECKS_AT_ONCE);
        assert_eq!(log.lines.iter().map(|l| l.rel.as_str()).collect::<Vec<_>>(), ["w1", "w2", "w3", "w4", "w5", "base"], "{:?}", log.skipped);
    }

    #[test]
    fn a_clone_is_not_removed_on_a_check_made_before_a_working_agent_s_clones() {
        let storage = temp().join("storage");
        for c in ["p/c1", "q/c1", "q/c2", "q/c3", "q/c4", "r/c1"] {
            file(&storage.join(c).join(".git/HEAD"));
        }
        age_by(&storage, WEEK_AND_A_DAY);
        let mut p = Plan::default();
        for id in ["p", "q", "r"] {
            plan_clones(&storage, Some(id), &|_| false, SystemTime::now(), Duration::from_secs(7 * 24 * 60 * 60), &mut p);
        }
        let commit = storage.join("r/c1/new-commit");
        // q works until p's clone is gone; r commits while q's clones are checked.
        let busy = |id: &str| id == "q" && storage.join("p/c1").exists();
        let check = |id: &str, _: &str| {
            if id == "q" {
                file(&commit);
                // Old enough that only the check can keep it, not its age.
                age_by(&storage.join("r/c1"), WEEK_AND_A_DAY);
            }
            let safe = id != "r" || !commit.exists();
            crate::git_check::GitCheck { state: if safe { "safe" } else { "unsafe" }, lines: vec![], loses: Default::default() }
        };
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &busy, SystemTime::now(), &no_ticket, &no_build, &check, &mut log, &|_| {});
        assert!(commit.exists(), "{:?}", log.lines);
        assert_eq!(log.skipped, [skip("r", "c1", "kept: ")]);
    }

    /// The agent is marked as removing before the last ask and until the clone is gone: a run that starts after
    /// that ask waits for the mark to go.
    #[test]
    fn an_agent_is_marked_while_its_clone_is_removed() {
        let storage = temp().join("storage");
        let id = "marked-while-removing";
        file(&storage.join(id).join("c1/.git/HEAD"));
        age_by(&storage, WEEK_AND_A_DAY);
        let mut p = Plan::default();
        plan_clones(&storage, None, &|_| false, SystemTime::now(), Duration::from_secs(7 * 24 * 60 * 60), &mut p);
        let marked = || REMOVING.lock().unwrap().iter().any(|a| a == id);
        let asked = std::cell::RefCell::new(vec![]);
        let busy = |_: &str| {
            asked.borrow_mut().push(marked());
            false
        };
        let check = |_: &str, _: &str| crate::git_check::GitCheck { state: "safe", lines: vec![], loses: Default::default() };
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &busy, SystemTime::now(), &no_ticket, &no_build, &check, &mut log, &|_| {});
        assert!(!storage.join(id).join("c1").exists(), "{:?}", log.skipped);
        assert_eq!(asked.borrow().last(), Some(&true), "the last ask came before the mark");
        assert!(!marked(), "the mark outlived the removal");
    }

    /// The git cleanup runs in each clone at the top of a workspace of an agent out of a run, with a line each
    /// saying what it freed or why it failed, and a skip with why for one it won't touch; never in a worktree (its
    /// clone's), `notes/`, `uploads/` or `scratch/`, nor in a working agent's clones. It counts as no removal.
    #[test]
    fn the_git_cleanup_logs_each_clone_and_leaves_working_agents_alone() {
        let storage = temp().join("storage");
        for c in ["a/c1", "a/c2", "a/c3", "a/notes", "a/uploads", "a/scratch", "b/c1"] {
            file(&storage.join(c).join(".git/HEAD"));
        }
        // A worktree: its `.git` is a file.
        file(&storage.join("a/wt/.git"));
        let root = storage.canonical().unwrap();
        let asked = std::cell::RefCell::new(vec![]);
        let gc = |id: &str, rel: &str| {
            asked.borrow_mut().push(format!("{id}/{rel}"));
            match rel {
                "c1" => {
                    fs::remove_file(root.join(id).join(rel).join(".git/HEAD")).unwrap();
                    crate::git_gc::Gc::Done
                }
                "c2" => crate::git_gc::Gc::Kept("unusual git config".into()),
                _ => crate::git_gc::Gc::Failed("stopped after 5 min: past its time limit".into()),
            }
        };
        let mut log = Log::default();
        gc_clones(&root, &|id| id == "b", &gc, &mut log, &|_| {});
        assert_eq!(*asked.borrow(), ["a/c1", "a/c2", "a/c3"]);
        let lines: Vec<_> = log.lines.iter().map(|l| (l.rel.as_str(), l.done.as_str(), l.bytes > 0, l.error.as_deref())).collect();
        assert_eq!(lines, [("c1", GC_DONE, true, None), ("c3", GC_DONE, false, Some("stopped after 5 min: past its time limit"))]);
        assert_eq!(log.skipped, [skip("a", "c2", "no git cleanup: unusual git config")]);
        assert_eq!((log.removed, log.failed, log.freed_bytes), (0, 1, log.lines[0].bytes));
        assert_eq!(log.lines[0].command, format!("git -C {} gc", quoted(&root.join("a").join("c1"))));
        assert!(storage.join("b/c1/.git/HEAD").exists());
    }

    /// The daily sweep cleans up git in an agent's clone, losing nothing reachable, and leaves a working agent's
    /// clone as it is; a sweep of one agent, or at a ticket's end, doesn't clean up git.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_daily_sweep_cleans_up_git_in_idle_agents_clones_only() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let b = crate::tasks::tests::agent(&st, "Busy Tester");
        let wb = crate::agents::workspace(&st, &b.id);
        let junk = temp().join("junk");
        fs::write(&junk, crate::git_gc::tests::noise(500_000, 7)).unwrap();
        let out = |dir: &Path, args: &[&str]| {
            let o = crate::sys::command("git").arg("-C").arg(dir).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
            (o.status.success(), String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        let mut clones = vec![];
        for w in [&ws, &wb] {
            git(w, &["clone", "-q", origin.to_str().unwrap(), "loft"]);
            let loft = w.join("loft");
            let head = out(&loft, &["rev-parse", "HEAD"]).1;
            let blob = out(&loft, &["hash-object", "-w", junk.to_str().unwrap()]).1;
            crate::git_gc::tests::age(&loft.join(".git/objects"));
            clones.push((loft, head, blob));
        }
        st.rt.lock().unwrap().running.insert(b.id.clone(), Default::default());

        let l = run(&st, Some("Sweep at ticket end #1"), Some(&a.id), Some(&[ended("#1")])).await;
        assert!(l.lines.iter().all(|x| x.done != GC_DONE), "{:?}", l.lines);
        let l = run(&st, Some(DAILY), None, None).await;
        let gcs: Vec<_> = l.lines.iter().filter(|x| x.done == GC_DONE).collect();
        assert_eq!(gcs.iter().map(|x| (x.agent.as_str(), x.rel.as_str(), x.error.as_deref())).collect::<Vec<_>>(), [(a.id.as_str(), "loft", None)]);
        assert!(gcs[0].bytes > 100_000, "{:?}", gcs[0]);
        let (loft, head, blob) = &clones[0];
        assert!(out(loft, &["cat-file", "-e", head]).0);
        assert!(!out(loft, &["cat-file", "-e", blob]).0, "the unreachable blob is still there");
        assert!(out(loft, &["fsck", "--no-progress"]).0);
        // The working agent's clone keeps even its garbage.
        let (loft, _, blob) = &clones[1];
        assert!(out(loft, &["cat-file", "-e", blob]).0);
        st.rt.lock().unwrap().running.remove(&b.id);
    }

    /// The first daily sweep isn't due the moment Loft starts.
    #[tokio::test]
    async fn the_first_daily_sweep_waits_after_loft_starts() {
        assert!(tokio::time::timeout(Duration::from_secs(1), daily().tick()).await.is_err());
    }

    #[test]
    fn a_clone_whose_check_gives_no_answer_is_kept_as_not_checked() {
        let storage = temp().join("storage");
        file(&storage.join("a/c1/.git/HEAD"));
        age_by(&storage, WEEK_AND_A_DAY);
        let mut p = Plan::default();
        plan_clones(&storage, None, &|_| false, SystemTime::now(), Duration::from_secs(7 * 24 * 60 * 60), &mut p);
        let check = |_: &str, _: &str| -> crate::git_check::GitCheck { panic!("the check failed") };
        let mut log = Log::default();
        apply(&storage.canonical().unwrap(), p.folders, &|_| false, SystemTime::now(), &no_ticket, &no_build, &check, &mut log, &|_| {});
        assert_eq!(log.skipped, [skip("a", "c1", "kept: not checked")]);
        assert!(storage.join("a/c1").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_idle_clone_with_work_to_lose_stays_with_check_s_reason() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let committed = pushed_clone(&ws, &origin, "committed");
        commit_in(&committed, "b.txt");
        let changed = pushed_clone(&ws, &origin, "changed");
        file(&changed.join("new.txt"));
        let stashed = pushed_clone(&ws, &origin, "stashed");
        fs::write(stashed.join("a.txt"), "changed").unwrap();
        git(&stashed, &["stash", "-q"]);
        let tagged = pushed_clone(&ws, &origin, "tagged");
        git(&tagged, &["tag", "v1"]);
        let safe = pushed_clone(&ws, &origin, "safe");
        age_by(&ws, WEEK_AND_A_DAY);

        let l = run(&st, None, Some(&a.id), None).await;
        assert_eq!(removed_rels(&l), ["safe"], "{:?}", l.skipped);
        assert!(!safe.exists());
        for (rel, why) in [("committed", "1 commit not pushed (main)"), ("changed", "Uncommitted changes (1 file)"), ("stashed", "Stashed changes"), ("tagged", "1 tag not pushed (v1)")] {
            assert!(l.skipped.contains(&skip(&a.id, rel, &format!("kept: {why}"))), "{rel}: {:?}", l.skipped);
            assert!(ws.join(rel).join("a.txt").exists(), "{rel}");
        }
    }

    /// A clean idle worktree goes even when its branch isn't pushed; its clone, Checked once it's gone, stays for it.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_idle_clean_worktree_goes_and_its_clone_stays_for_the_branch_it_left() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let loft = pushed_clone(&ws, &origin, "loft");
        git(&loft, &["worktree", "add", "-q", "../wt", "-b", "feat"]);
        commit_in(&ws.join("wt"), "f.txt");
        age_by(&ws, WEEK_AND_A_DAY);

        let l = run(&st, None, Some(&a.id), None).await;
        assert_eq!(removed_rels(&l), ["wt"], "{:?}", l.skipped);
        assert!(!ws.join("wt").exists());
        assert!(l.skipped.contains(&skip(&a.id, "loft", "kept: 1 commit not pushed (feat)")), "{:?}", l.skipped);
        git(&loft, &["log", "-1", "feat"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_clone_within_settings_days_or_of_a_working_agent_stays() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let loft = pushed_clone(&ws, &origin, "loft");
        age_by(&ws, Duration::from_secs(2 * 24 * 60 * 60));
        assert_eq!(clone_idle(&st.settings.get()), Duration::from_secs(7 * 24 * 60 * 60), "7 days with nothing saved");

        let l = run(&st, None, Some(&a.id), None).await;
        assert!(l.lines.is_empty(), "{:?}", l.lines);
        assert!(l.skipped.contains(&skip(&a.id, "loft", "younger than 7 days")), "{:?}", l.skipped);

        let mut s = st.settings.get();
        s.idle_clone_days = 1;
        st.settings.save(s).unwrap();
        st.rt.lock().unwrap().running.insert(a.id.clone(), Default::default());
        let l = run(&st, None, Some(&a.id), None).await;
        assert!(l.lines.is_empty(), "{:?}", l.lines);
        assert!(l.skipped.contains(&skip(&a.id, "", "agent is working")), "{:?}", l.skipped);
        assert!(loft.join("a.txt").exists());

        st.rt.lock().unwrap().running.remove(&a.id);
        let l = run(&st, None, Some(&a.id), None).await;
        assert_eq!(removed_rels(&l), ["loft"], "{:?}", l.skipped);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_clone_with_a_worktree_is_not_safe_and_clean_keeps_it() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let loft = pushed_clone(&ws, &origin, "loft");
        git(&loft, &["worktree", "add", "-q", "--detach", "../wt"]);
        commit_in(&ws.join("wt"), "only-here.txt");
        let items = preview_of(&st, Some(&a.id)).await;
        let by = |n: &str| items.iter().find(|i| i.rel == n).unwrap_or_else(|| panic!("no {n}")).clone();
        assert_eq!(by("loft").blocked, "Has worktrees: delete them first");
        assert_eq!(by("wt").blocked, "1 commit not pushed (detached HEAD)");
        let l = clean_paths(&st, Some(&a.id), vec![ws.join("loft")]).await;
        assert_eq!(l.removed, 0);
        assert!(ws.join("loft/.git").exists());
        git(&ws.join("wt"), &["log", "-1"]);
        // Once the worktree is gone, the clone is safe again.
        git(&loft, &["worktree", "remove", "--force", "../wt"]);
        assert_eq!(preview_of(&st, Some(&a.id)).await.iter().find(|i| i.rel == "loft").unwrap().blocked, "");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_listing_runs_the_git_check_on_every_clone_and_locks_the_unsafe_ones_with_the_reason() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        pushed_clone(&ws, &origin, "loft");
        let dirty = pushed_clone(&ws, &origin, "dirty");
        fs::write(dirty.join("a.txt"), "changed").unwrap();
        commit_in(&pushed_clone(&ws, &origin, "ahead"), "b.txt");
        let stash = pushed_clone(&ws, &origin, "stash");
        fs::write(stash.join("a.txt"), "changed").unwrap();
        git(&stash, &["stash", "-q"]);
        let detached = pushed_clone(&ws, &origin, "detached");
        git(&detached, &["checkout", "-q", "--detach"]);
        commit_in(&detached, "d.txt");
        let refused = pushed_clone(&ws, &origin, "refused");
        let config = fs::read_to_string(refused.join(".git/config")).unwrap();
        fs::write(refused.join(".git/config"), format!("{config}[core]\n\tfsmonitor = true\n")).unwrap();

        let items = preview_of(&st, Some(&a.id)).await;
        let by = |n: &str| items.iter().find(|i| i.name == n).unwrap();
        let main = by("loft");
        assert_eq!((main.label.as_str(), main.blocked.as_str(), main.opens), ("", "", true), "{main:?}");
        assert_eq!(main.note, "Clean, all pushed: safe to delete · the agent clones it again on its next ticket");
        assert_eq!(by("dirty").blocked, "Uncommitted changes (1 file)");
        assert_eq!(by("ahead").blocked, "1 commit not pushed (main)");
        assert_eq!(by("stash").blocked, "Stashed changes");
        assert_eq!(by("detached").blocked, "1 commit not pushed (detached HEAD)");
        assert!(by("refused").blocked.starts_with("Can't check: "), "{:?}", by("refused").blocked);
        assert!(by("refused").doubt && !by("ahead").doubt, "a check that can't tell is a doubt");
        assert!(items.iter().all(|i| i.name != ".git"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_safe_main_clone_goes_whole_and_an_unsafe_one_stays_with_the_reason_in_the_log() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        pushed_clone(&ws, &origin, "loft");
        let ahead = pushed_clone(&ws, &origin, "ahead");
        commit_in(&ahead, "b.txt");
        let l = clean_paths(&st, Some(&a.id), vec![ws.join("loft"), ahead.clone(), ws.join("loft/.git")]).await;
        assert_eq!((l.removed, l.failed), (1, 0), "{l:?}");
        assert!(!ws.join("loft").exists(), "the main clone goes, .git too");
        assert!(ahead.join("b.txt").exists());
        let reasons: Vec<_> = l.skipped.iter().map(|s| (s.rel.as_str(), s.reason.as_str())).collect();
        assert_eq!(reasons, [("ahead", "kept: 1 commit not pushed (main)"), ("loft/.git", "no longer there")]);
    }

    /// Every clone the Check locks lists what deleting it loses, and goes with Delete anyway once the user confirms
    /// that list: the log says it was deleted anyway and what was lost. One the Check finds safe goes as before.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_locked_clone_goes_anyway_once_its_list_is_confirmed_and_the_log_says_what_was_lost() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let safe = pushed_clone(&ws, &origin, "safe");
        let env = pushed_clone(&ws, &origin, "env");
        fs::write(env.join(".git/info/exclude"), ".env\nmedia/\n").unwrap();
        file(&env.join(".env"));
        file(&env.join("media/a.mov"));
        let ahead = pushed_clone(&ws, &origin, "ahead");
        fs::write(ahead.join(".git/info/exclude"), ".env\n").unwrap();
        file(&ahead.join(".env"));
        commit_in(&ahead, "b.txt");
        let items = preview_of(&st, Some(&a.id)).await;
        let by = |n: &str| items.iter().find(|i| i.name == n).unwrap().clone();
        assert!(by("safe").blocked.is_empty() && by("safe").loses.is_none() && !by("safe").doubt);
        assert!(!by("env").doubt && !by("ahead").doubt);
        assert_eq!(by("env").blocked, "Ignored files that aren't build output (.env, media/)");
        let (env_loses, ahead_loses) = (by("env").loses.unwrap(), by("ahead").loses.unwrap());
        assert_eq!(env_loses.repos[0].ignored, [".env", "media/"]);
        assert_eq!((ahead_loses.repos[0].commits[0].branch.as_str(), ahead_loses.repos[0].commits[0].count), ("main", 1));
        // Without the confirmation it stays, as before.
        let l = clean_paths(&st, Some(&a.id), vec![ahead.clone()]).await;
        assert_eq!((l.removed, l.skipped[0].reason.as_str()), (0, "kept: 1 commit not pushed (main) · Ignored files that aren't build output (.env)"));
        let anyway = |path: &Path, loses: &crate::git_check::Loses| Anyway { path: path.to_path_buf(), loses: loses.clone() };
        let l = clean_anyway(&st, Some(&a.id), vec![env.clone(), ahead.clone(), safe.clone()], vec![anyway(&env, &env_loses), anyway(&ahead, &ahead_loses)]).await;
        assert_eq!((l.removed, l.failed), (3, 0), "{l:?}");
        assert!(!env.exists() && !ahead.exists() && !safe.exists());
        let lost: Vec<(&str, Option<&str>)> = l.lines.iter().map(|l| (l.rel.as_str(), l.anyway.as_deref())).collect();
        assert_eq!(lost, [("env", Some("ignored .env, media/")), ("ahead", Some("1 commit (main), ignored .env")), ("safe", None)]);
    }

    /// When the Check, run again just before, finds something the confirmation didn't list, nothing is deleted, and
    /// the log says what is new, counted as failed.
    #[tokio::test(flavor = "multi_thread")]
    async fn delete_anyway_is_refused_when_the_check_finds_something_not_confirmed() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let kiln = pushed_clone(&ws, &origin, "kiln");
        fs::write(kiln.join("a.txt"), "changed").unwrap();
        let confirmed = checked(&st, &a.id, "kiln").await.loses;
        assert_eq!(confirmed.repos[0].files, ["a.txt"]);
        commit_in(&kiln, "b.txt");
        let l = clean_anyway(&st, Some(&a.id), vec![kiln.clone()], vec![Anyway { path: kiln.clone(), loses: confirmed }]).await;
        assert_eq!((l.removed, l.failed, l.freed_bytes), (0, 1, 0), "{l:?}");
        assert_eq!(l.lines[0].error.as_deref(), Some("the Check now finds 1 commit not pushed on main, which you didn't confirm. Look at it in Clean and delete anyway again."));
        assert_eq!(l.lines[0].anyway.as_deref(), Some(""));
        assert!(kiln.join("b.txt").exists());
    }

    /// A working agent's clone has nothing to delete anyway: its rows are locked "Working", and a confirmation sent
    /// for it through the API removes nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn delete_anyway_never_removes_a_working_agent_s_clone() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let kiln = pushed_clone(&ws, &origin, "kiln");
        commit_in(&kiln, "b.txt");
        let loses = checked(&st, &a.id, "kiln").await.loses;
        st.rt.lock().unwrap().running.insert(a.id.clone(), Default::default());
        let row = preview_of(&st, Some(&a.id)).await.into_iter().find(|i| i.name == "kiln").unwrap();
        assert!(row.blocked == "Working" && row.loses.is_none(), "{row:?}");
        let l = clean_anyway(&st, Some(&a.id), vec![kiln.clone()], vec![Anyway { path: kiln.clone(), loses }]).await;
        st.rt.lock().unwrap().running.remove(&a.id);
        assert_eq!((l.removed, l.failed), (0, 1), "{l:?}");
        assert_eq!(l.lines[0].error.as_deref(), Some("agent started working"));
        assert!(kiln.join("b.txt").exists());
    }

    /// A folder at the top of the workspace with repos in it lists each repo's losses by its path, and goes anyway too.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_folder_of_repos_goes_anyway_with_each_repo_s_losses_named() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let projects = ws.join("projects");
        fs::create_dir_all(&projects).unwrap();
        let demo = pushed_clone(&projects, &origin, "demo");
        commit_in(&demo, "b.txt");
        let row = preview_of(&st, Some(&a.id)).await.into_iter().find(|i| i.name == "projects").unwrap();
        assert_eq!(row.blocked, "demo: 1 commit not pushed (main)");
        let loses = row.loses.unwrap();
        assert_eq!(loses.repos[0].repo, "demo");
        let l = clean_anyway(&st, Some(&a.id), vec![projects.clone()], vec![Anyway { path: projects.clone(), loses }]).await;
        assert_eq!((l.removed, l.lines[0].anyway.as_deref()), (1, Some("demo: 1 commit (main)")), "{l:?}");
        assert!(!projects.exists());
    }

    /// Whether git can read `repo`'s history: a repo whose borrowed objects went can't.
    fn reads(repo: &Path) -> bool {
        crate::sys::command("git").arg("-C").arg(repo).args(["log", "--oneline"]).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap().status.success()
    }

    /// A clone another repo borrows objects from lists that in what Delete anyway loses: a confirmation that doesn't
    /// list it removes nothing, and one that does removes it.
    #[tokio::test(flavor = "multi_thread")]
    async fn delete_anyway_lists_the_repo_that_borrows_a_clone_s_objects() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let lender = pushed_clone(&ws, &origin, "lender");
        git(&ws, &["clone", "-q", "--shared", lender.to_str().unwrap(), "borrower"]);
        let borrower = ws.join("borrower");
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&borrower, &["config", kv[0], kv[1]]);
        }
        commit_in(&borrower, "work.txt");
        fs::write(lender.join(".git/info/exclude"), ".env\n").unwrap();
        file(&lender.join(".env"));
        *LENT.lock().unwrap() = None;
        let items = preview_of(&st, Some(&a.id)).await;
        let loses = items.iter().find(|i| i.name == "lender").unwrap().loses.clone().unwrap();
        assert!(loses.lends && loses.repos[0].ignored == [".env"], "{loses:?}");
        let only_env = crate::git_check::Loses { lends: false, ..loses.clone() };
        let l = clean_anyway(&st, Some(&a.id), vec![lender.clone()], vec![Anyway { path: lender.clone(), loses: only_env }]).await;
        assert_eq!((l.removed, l.failed), (0, 1), "{l:?}");
        assert!(l.lines[0].error.as_deref().unwrap().starts_with("the Check now finds that a repo outside it borrows its git objects"));
        assert!(lender.exists() && reads(&borrower));
        let l = clean_anyway(&st, Some(&a.id), vec![lender.clone()], vec![Anyway { path: lender.clone(), loses }]).await;
        assert_eq!(l.removed, 1, "{l:?}");
        assert_eq!(l.lines[0].anyway.as_deref(), Some("ignored .env, the git objects a repo outside it borrows"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_clone_that_changed_since_the_table_loaded_is_kept_and_the_log_says_why() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        let loft = pushed_clone(&ws, &origin, "loft");
        let items = preview_of(&st, Some(&a.id)).await;
        let main = items.iter().find(|i| i.name == "loft").unwrap();
        assert!(main.blocked.is_empty() && main.label.is_empty());
        commit_in(&loft, "new.txt");
        let l = clean_paths(&st, Some(&a.id), vec![main.path.clone()]).await;
        assert_eq!((l.removed, l.skipped.len()), (0, 1), "{l:?}");
        assert_eq!(l.skipped[0].reason, "kept: 1 commit not pushed (main)");
        assert!(loft.join("new.txt").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_preview_for_an_agent_that_is_a_path_walks_nothing() {
        let st = crate::tasks::tests::state();
        pushed_workspace(&st);
        let outside = temp();
        file(&outside.join("secret-client-name/x"));
        for agent in [outside.to_str().unwrap(), "..", "a/../.."] {
            assert!(preview_of(&st, Some(agent)).await.is_empty(), "{agent}");
        }
        assert_eq!(kept(&outside), None, "not measured");
        assert_eq!(kept(&outside.join("secret-client-name")), None);
        assert_eq!(kept(st.cfg.storage_dir.canonical().unwrap().parent().unwrap()), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_deferred_preview_locks_every_clone_and_worktree_until_its_check_and_a_plain_one_still_checks() {
        let st = crate::tasks::tests::state();
        let (a, ws, origin) = pushed_workspace(&st);
        pushed_clone(&ws, &origin, "loft");
        fs::write(pushed_clone(&ws, &origin, "dirty").join("a.txt"), "changed").unwrap();
        let loft = ws.join("loft");
        git(&loft, &["worktree", "add", "-q", "--detach", "../wt"]);
        file(&ws.join("dev.log"));

        // Without `defer`: git runs, the unsafe clone is locked with the reason.
        let items = preview_of(&st, Some(&a.id)).await;
        let by = |items: &[Item], n: &str| items.iter().find(|i| i.name == n).unwrap().clone();
        assert_eq!(by(&items, "dirty").blocked, "Uncommitted changes (1 file)");
        assert!(items.iter().all(|i| !i.to_check));

        // With `defer=1`: no git ran, and no clone or worktree can be ticked before its check.
        let q = format!("/?agent={}&defer=1", a.id);
        let axum::Json(l) = preview(axum::extract::State(st.clone()), axum::extract::Query::try_from_uri(&q.parse().unwrap()).unwrap()).await;
        let clones: Vec<_> = l.items.iter().filter(|i| matches!(i.kind, "clone" | "worktree")).collect();
        assert_eq!(clones.len(), 3);
        assert!(clones.iter().all(|i| i.blocked == "Checking git…" && !i.ticked && i.to_check && i.note.is_empty()), "{clones:?}");
        assert!(!by(&l.items, "dev.log").to_check && by(&l.items, "dev.log").blocked.is_empty());
        // The check each is then asked for says what the plain preview said.
        assert_eq!(checked(&st, &a.id, "dirty").await.lines, ["Uncommitted changes (1 file)"]);
        assert_eq!(checked(&st, &a.id, "loft").await.lines, ["Has worktrees: delete them first"]);
    }

    /// Windows: free space, hard links, and a removal that never follows a link and leaves only what's in use.
    #[cfg(windows)]
    mod windows {
        use super::*;
        use std::os::windows::fs::OpenOptionsExt;

        fn junction(link: &Path, target: &Path) {
            crate::sys::link(target, link);
        }

        fn read_only(p: &Path) {
            let mut perm = fs::metadata(p).unwrap().permissions();
            perm.set_readonly(true);
            fs::set_permissions(p, perm).unwrap();
        }

        /// `p` open the way an editor or a running build holds a file: not sharing deletion.
        fn in_use(p: &Path) -> fs::File {
            fs::OpenOptions::new().read(true).share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ).open(p).unwrap()
        }

        #[test]
        fn free_space_is_measured_on_the_disk_of_the_nearest_folder_that_exists() {
            let d = temp();
            let free = free_bytes(&d).unwrap();
            assert!(free > 0);
            let later = free_bytes(&d.join("not/made/yet")).unwrap();
            assert!(later.abs_diff(free) < 1_000_000_000, "{free} then {later}");
        }

        #[test]
        fn a_file_and_its_hard_link_measure_as_one_file_counted_only_where_its_last_link_goes() {
            let root = temp();
            fs::create_dir_all(root.join("a/deps")).unwrap();
            fs::create_dir_all(root.join("b")).unwrap();
            fs::write(root.join("a/deps/x.rlib"), vec![b'x'; 5000]).unwrap();
            fs::hard_link(root.join("a/deps/x.rlib"), root.join("a/x")).unwrap();
            let (x, rlib) = (crate::sys::stat(&root.join("a/x")).unwrap(), crate::sys::stat(&root.join("a/deps/x.rlib")).unwrap());
            assert_eq!((x.links, x.bytes, x.file, x.dir), (2, 5000, true, false));
            assert!(x.id.is_some() && x.id == rlib.id, "{:?} {:?}", x.id, rlib.id);
            assert_eq!(du(&root.join("a")).0, 5000, "both links inside: once");
            assert_eq!(du(&root.join("a/deps")).0, 0, "its other link stays");
            fs::write(root.join("b/y"), vec![b'y'; 300]).unwrap();
            assert_eq!(du(&root.join("b")).0, 300);
        }

        #[test]
        fn read_only_files_like_git_objects_go_and_so_do_files_open_with_delete_sharing() {
            let root = temp();
            let dir = root.join("a/scratch/1");
            let object = dir.join("repo/.git/objects/ab/cdef");
            file(&object);
            read_only(&object);
            read_only(&object.parent().unwrap().to_path_buf());
            file(&dir.join("open.log"));
            let _open = fs::File::open(dir.join("open.log")).unwrap();
            assert_eq!(remove_under(&root, &dir), Ok(()));
            assert!(!dir.exists());
        }

        #[test]
        fn a_file_in_use_is_left_with_the_rest_removed_and_goes_on_the_next_try() {
            let root = temp();
            let target = root.join("a/loft/target");
            for f in ["debug/app.exe", "debug/deps/x.rlib", "release/y"] {
                file(&target.join(f));
            }
            let held = in_use(&target.join("debug/app.exe"));
            let e = remove_under(&root, &target).unwrap_err();
            assert!(e.starts_with("left for the next run: app.exe"), "{e}");
            assert!(target.join("debug/app.exe").exists());
            assert!(!target.join("debug/deps").exists() && !target.join("release").exists());
            drop(held);
            assert_eq!(remove_under(&root, &target), Ok(()));
            assert!(!target.exists());
        }

        #[test]
        fn a_junction_inside_goes_but_not_what_it_points_at() {
            let root = temp();
            let outside = temp();
            file(&outside.join("keep.txt"));
            let target = root.join("a/loft/target");
            file(&target.join("debug/app.exe"));
            junction(&target.join("debug/out"), &outside);
            assert_eq!(remove_under(&root, &target), Ok(()));
            assert!(!target.exists() && outside.join("keep.txt").exists());
        }

        #[test]
        fn a_junction_on_the_way_fails_the_removal_instead_of_leading_outside() {
            let root = temp();
            let outside = temp();
            file(&outside.join("target/keep.txt"));
            fs::create_dir_all(root.join("a")).unwrap();
            junction(&root.join("a/loft"), &outside);
            assert_eq!(remove_under(&root, &root.join("a/loft/target")), Err("symlink".into()));
            assert!(outside.join("target/keep.txt").exists());
            // Clean says so before it tries.
            assert_eq!(check(&root, &root.join("a/loft/target"), &|_| HashMap::new()), Err("symlink"));
        }

        #[test]
        fn the_sweep_removes_build_output_and_leaves_a_file_in_use_for_the_next_one() {
            let storage = temp();
            let loft = storage.join("a/loft");
            clone(&loft);
            fs::write(loft.join("target/debug/app.exe"), vec![b'x'; 4000]).unwrap();
            let held = in_use(&loft.join("target/debug/app"));
            let l = sweep(&storage, Some("a"), &|_| false, later(), IDLE);
            let line = l.lines.iter().find(|l| l.rel == "loft/target").unwrap_or_else(|| panic!("{:?}", l.lines));
            assert!(line.error.as_deref().is_some_and(|e| e.contains("left for the next run")), "{line:?}");
            assert!(line.bytes >= 4000, "what went counts: {line:?}");
            assert!(!loft.join("target/debug/app.exe").exists() && !loft.join("frontend/node_modules").exists(), "{:?}", l.lines);
            drop(held);
            let l = sweep(&storage, Some("a"), &|_| false, later(), IDLE);
            assert_eq!(l.removed_paths(), [loft.join("target")], "{:?}", l.lines);
        }

        #[test]
        fn clean_lists_and_logs_paths_with_forward_slashes() {
            let storage = temp();
            let ws = storage.join("a");
            file(&ws.join("notes/run/dev.log"));
            let items = listing(&storage, Some("a"), &|_| vec![], &|_| false);
            assert!(items.iter().any(|i| i.rel == "notes/run/dev.log"), "{items:?}");
            assert_eq!(split(&storage, &ws.join("scratch").join("1")), ("a".into(), "scratch/1".into()));
            assert_eq!(rm_command(Path::new(r"C:\Users\me\loft\target")), "rm -rf 'C:/Users/me/loft/target'");
        }
    }

    /// A spec mockups folder for spec #spec on `repo`, with one mockup in it.
    fn mockups_of(st: &AppState, repo: &str, spec: i64) -> PathBuf {
        let dir = crate::design::mockups_dir(st, repo, spec);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("home.png"), b"\x89PNG\r\n\x1a\nhome").unwrap();
        dir
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn spec_mockups_go_when_the_delivery_ends() {
        let st = crate::tasks::tests::state();
        let repo = "octo/mockups-end";
        for spec in [40, 41, 42] {
            crate::delivery::record_spec(&st, repo, spec, "web", "", &format!("spec/{spec}-x"));
            crate::delivery::update(&st, repo, spec, |d| d.state = "running".into()).unwrap();
        }
        let (d40, d41, d42) = (mockups_of(&st, repo, 40), mockups_of(&st, repo, 41), mockups_of(&st, repo, 42));
        let staged = d40.with_file_name(format!("{}.new", d40.file_name().unwrap().to_string_lossy()));
        fs::create_dir_all(&staged).unwrap();
        // A change that doesn't end the Delivery keeps them.
        crate::delivery::update(&st, repo, 40, |d| d.ready_retry = true).unwrap();
        assert!(d40.exists() && staged.exists());
        // The spec PR merged or closed: the folder goes, staged mockups too, and only that spec's.
        crate::delivery::update(&st, repo, 40, |d| d.state = "settled".into()).unwrap();
        assert!(!d40.exists() && !staged.exists() && d41.exists() && d42.exists());
        // A plan kept in Loft merged.
        crate::delivery::update(&st, repo, 41, |d| d.state = "merged".into()).unwrap();
        assert!(!d41.exists() && d42.exists());
        // A folder that is a symlink: the link goes, never what it points to.
        let elsewhere = st.cfg.root.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("keep.txt"), "x").unwrap();
        fs::remove_dir_all(&d42).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&elsewhere, &d42).unwrap();
        crate::delivery::update(&st, repo, 42, |d| d.state = "settled".into()).unwrap();
        assert!(d42.symlink_metadata().is_err() && elsewhere.join("keep.txt").exists());
        // Nothing outside the spec mockups folder is ever removed.
        assert_eq!(crate::design::remove_folder(&st, &elsewhere), Err("not a spec mockups folder".into()));
        assert!(elsewhere.exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_lists_spec_mockups_ticked_when_the_spec_is_closed_and_the_sweep_removes_those() {
        let fake = crate::github::tests::fake_github();
        let st = crate::planning::tests::state();
        let repo = "octo/mockups-clean";
        for (spec, issue) in [(40, Some((200, "open"))), (41, Some((200, "closed"))), (42, None), (43, Some((500, ""))), (44, Some((404, "")))] {
            crate::delivery::record_spec(&st, repo, spec, "web", "", &format!("spec/{spec}-x"));
            crate::delivery::update(&st, repo, spec, |d| d.state = "running".into()).unwrap();
            if let Some((code, state)) = issue {
                fake.route("GET", &format!("/repos/{repo}/issues/{spec}"), code, serde_json::json!({ "number": spec, "state": state }));
            }
        }
        let dirs: Vec<PathBuf> = [40, 41, 42, 43, 44].into_iter().map(|n| mockups_of(&st, repo, n)).collect();
        // Spec #42 ended, but its folder outlived it (a removal that failed).
        crate::delivery::update(&st, repo, 42, |d| d.state = "settled".into()).unwrap();
        let d42 = mockups_of(&st, repo, 42);
        // One no Delivery names, and a plan kept in Loft whose spec is done, and one whose spec is open.
        let stray = crate::design::mockups_root(&st).join("gone-7-00000000");
        fs::create_dir_all(&stray).unwrap();
        let local = crate::delivery::local_repo("web");
        for (spec, status) in [(1, "done"), (2, "in_progress")] {
            let id = format!("plan-{spec}");
            st.db.save_task(&crate::db::Task { id: id.clone(), title: format!("Plan {spec}"), status: status.into(), kind: "work".into(), ..Default::default() }).unwrap();
            crate::delivery::record_spec(&st, &local, spec, "web", "", &format!("spec/{spec}-x"));
            crate::delivery::update(&st, &local, spec, |d| (d.local, d.spec_id, d.title, d.state) = (true, id, format!("Plan {spec}"), "running".into())).unwrap();
        }
        let (done, open) = (mockups_of(&st, &local, 1), mockups_of(&st, &local, 2));

        // Clean all lists each folder, owned by no agent: ticked with why when its spec is closed, locked while it is open.
        let items: Vec<Item> = preview_of(&st, None).await.into_iter().filter(|i| i.kind == "mockups").collect();
        let row = |p: &Path| items.iter().find(|i| i.path == p).map(|i| (i.agent.as_str(), i.ticked, i.label.as_str(), i.blocked.as_str())).unwrap();
        assert_eq!(items.len(), 8, "{items:?}");
        assert_eq!(row(&dirs[0]), ("", false, "", "spec #40 in progress"));
        assert_eq!(row(&dirs[1]), ("", true, "spec #41 closed", ""));
        assert_eq!(row(&d42), ("", true, "spec #42 ended", ""));
        assert_eq!(row(&dirs[3]), ("", false, "", "spec #43: couldn't check GitHub"));
        assert_eq!(row(&dirs[4]), ("", true, "spec #44 not found on GitHub", ""));
        assert_eq!(row(&stray), ("", true, "no Delivery", ""));
        assert_eq!(row(&done), ("", true, "spec \"Plan 1\" closed", ""));
        assert_eq!(row(&open), ("", false, "", "spec \"Plan 2\" in progress"));
        let i = items.iter().find(|i| i.path == dirs[1]).unwrap();
        assert_eq!((i.rel.clone(), i.bytes > 0, i.command.starts_with("rm -rf ")), (format!("spec-mockups/{}", dirs[1].file_name().unwrap().to_string_lossy()), true, true));
        // Clean of one agent lists none, and removes none.
        assert!(preview_of(&st, Some("someone")).await.iter().all(|i| i.kind != "mockups"));
        let l = clean_paths(&st, Some("someone"), vec![dirs[1].clone()]).await;
        assert_eq!((l.removed, l.skipped[0].reason.as_str()), (0, "not in this agent's workspace"));
        assert!(dirs[1].exists());

        // Clean all removes the ticked ones, and keeps an open spec's whatever is sent.
        let l = clean_paths(&st, None, vec![dirs[1].clone(), dirs[0].clone()]).await;
        assert_eq!(l.removed_paths(), [dirs[1].clone()]);
        assert_eq!(l.lines[0].agent, "");
        assert_eq!(l.skipped.iter().map(|s| s.reason.as_str()).collect::<Vec<_>>(), ["kept: spec #40 in progress"]);
        assert!(!dirs[1].exists() && dirs[0].exists());

        // The daily sweep removes what is left of closed specs and keeps the open ones'.
        let l = run(&st, Some("Daily sweep"), None, None).await;
        let mut gone = l.removed_paths();
        gone.sort();
        let mut want = vec![d42.clone(), stray.clone(), done.clone(), dirs[4].clone()];
        want.sort();
        assert_eq!(gone, want);
        assert!(dirs[0].exists() && dirs[3].exists() && open.exists());
        assert!(l.skipped.iter().any(|s| s.rel.ends_with(&*dirs[0].file_name().unwrap().to_string_lossy()) && s.reason == "spec #40 in progress"), "{:?}", l.skipped);
        // A sweep of one workspace leaves them.
        fake.route("GET", &format!("/repos/{repo}/issues/40"), 200, serde_json::json!({ "number": 40, "state": "closed" }));
        run(&st, None, Some("someone"), None).await;
        assert!(dirs[0].exists());
        run(&st, None, None, None).await;
        assert!(!dirs[0].exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn spec_mockups_whose_spec_reopened_during_the_sweep_are_kept() {
        let st = crate::planning::tests::state();
        let local = crate::delivery::local_repo("web");
        let plan = |status: &str| crate::db::Task { id: "plan-1".into(), title: "Plan 1".into(), status: status.into(), kind: "work".into(), ..Default::default() };
        st.db.save_task(&plan("done")).unwrap();
        crate::delivery::record_spec(&st, &local, 1, "web", "", "spec/1-x");
        crate::delivery::update(&st, &local, 1, |d| (d.local, d.spec_id, d.title, d.state) = (true, "plan-1".into(), "Plan 1".into(), "running".into())).unwrap();
        let dir = mockups_of(&st, &local, 1);
        let planned = crate::design::leftovers(&st).await;
        assert!(planned.iter().any(|l| l.path == dir && l.kept.is_none()), "{planned:?}");
        let log = tokio::task::spawn_blocking({
            let st = st.clone();
            move || {
                let rt = tokio::runtime::Handle::current();
                let mut log = Log::default();
                // The plan reopens while the sweep is on the workspaces.
                let now = || {
                    st.db.save_task(&plan("in_progress")).unwrap();
                    rt.block_on(crate::design::leftovers(&st))
                };
                sweep_mockups(&st, &planned, now, &mut log, &|_| {});
                log
            }
        })
        .await
        .unwrap();
        assert_eq!(log.skipped.iter().map(|s| s.reason.as_str()).collect::<Vec<_>>(), ["kept: spec \"Plan 1\" in progress"]);
        assert!(dir.exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_standalone_tickets_mockups_go_like_a_specs() {
        let fake = crate::github::tests::fake_github();
        let st = crate::planning::tests::state();
        let repo = "octo/mockups-ticket";
        for (n, state) in [(41, "closed"), (42, "open"), (43, "open")] {
            crate::delivery::record_standalone(&st, repo, n, "Card", "web", "");
            fake.route("GET", &format!("/repos/{repo}/issues/{n}"), 200, serde_json::json!({ "number": n, "state": state }));
        }
        let (d41, d42, d43) = (mockups_of(&st, repo, 41), mockups_of(&st, repo, 42), mockups_of(&st, repo, 43));
        // The ticket's PR merged: its folder goes.
        crate::delivery::update(&st, repo, 43, |d| d.state = "settled".into()).unwrap();
        assert!(!d43.exists());

        // Clean lists the others as the ticket's: ticked once it's closed, locked while it's open.
        let items: Vec<Item> = preview_of(&st, None).await.into_iter().filter(|i| i.kind == "mockups").collect();
        let row = |p: &Path| items.iter().find(|i| i.path == p).map(|i| (i.ticked, i.label.as_str(), i.blocked.as_str())).unwrap();
        assert_eq!(row(&d41), (true, "ticket #41 closed", ""));
        assert_eq!(row(&d42), (false, "", "ticket #42 in progress"));
        // The daily sweep removes the closed ticket's.
        let l = run(&st, Some("Daily sweep"), None, None).await;
        assert_eq!(l.removed_paths(), [d41.clone()]);
        assert!(!d41.exists() && d42.exists());
    }


    /// The DerivedData lines and skips of a log, as (agent, rel).
    fn derived_lines(l: &Log) -> Vec<(String, String)> {
        l.lines.iter().filter(|x| x.error.is_none() && x.rel.starts_with("DerivedData/")).map(|x| (x.agent.clone(), x.rel.clone())).collect()
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn derived_data_from_a_workspace_goes_after_build_output_days_or_with_its_clone_and_others_stay() {
        use crate::derived_data::tests::entry;
        let st = crate::tasks::tests::state();
        let dd = st.cfg.derived_data.clone().unwrap();
        let (a, b) = (crate::tasks::tests::agent(&st, "Builder"), crate::tasks::tests::agent(&st, "Busy"));
        let (ws, wb) = (crate::agents::workspace(&st, &a.id), crate::agents::workspace(&st, &b.id));
        for p in ["app/App.xcodeproj/project.pbxproj", "young/Y.xcodeproj/project.pbxproj"] {
            file(&ws.join(p));
        }
        file(&wb.join("app/App.xcodeproj/project.pbxproj"));
        let mine = st.cfg.root.join("projects/mine");
        file(&mine.join("Mine.xcodeproj/project.pbxproj"));
        let old = entry(&dd, "App-aaaaaaaaaaaaaaaaaaaaaaaaaaaa", &ws.join("app/App.xcodeproj"));
        let young = entry(&dd, "Young-bbbbbbbbbbbbbbbbbbbbbbbbbbbb", &ws.join("young/Y.xcodeproj"));
        // A project its clone's current commit doesn't have: the clone is there, so its age decides.
        let moved = entry(&dd, "Moved-hhhhhhhhhhhhhhhhhhhhhhhhhhhh", &ws.join("young/Old.xcodeproj"));
        // Its clone was removed: it goes whatever its age.
        let gone = entry(&dd, "Gone-cccccccccccccccccccccccccccc", &ws.join("gone/G.xcodeproj"));
        // The user's own project's, a working agent's, one with no info.plist, and a symlink to an agent's.
        let user = entry(&dd, "Mine-dddddddddddddddddddddddddddd", &mine.join("Mine.xcodeproj"));
        let busy = entry(&dd, "App-eeeeeeeeeeeeeeeeeeeeeeeeeeee", &wb.join("app/App.xcodeproj"));
        let odd = dd.join("Odd-ffffffffffffffffffffffffffff");
        file(&odd.join("Build/x"));
        let target = entry(&st.cfg.root.join("elsewhere"), "Link-gggggggggggggggggggggggggggg", &ws.join("app/App.xcodeproj"));
        std::os::unix::fs::symlink(&target, dd.join("Link-gggggggggggggggggggggggggggg")).unwrap();
        for e in [&old, &user, &busy, &odd, &target] {
            age(e);
        }
        st.rt.lock().unwrap().running.insert(b.id.clone(), Default::default());

        let l = run(&st, Some("Daily sweep"), None, None).await;
        assert_eq!(derived_lines(&l), [(a.id.clone(), "DerivedData/App-aaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()), (a.id.clone(), "DerivedData/Gone-cccccccccccccccccccccccccccc".into())], "{:?}", l.skipped);
        assert!(l.lines.iter().all(|x| x.bytes > 0 && x.command.starts_with("rm -rf ")), "{:?}", l.lines);
        assert!(!old.exists() && !gone.exists());
        for kept in [&young, &moved, &user, &busy, &odd, &target] {
            assert!(kept.join("Build").exists(), "{kept:?}");
        }
        assert!(dd.join("Link-gggggggggggggggggggggggggggg").symlink_metadata().is_ok_and(|m| m.is_symlink()));
        assert!(l.skipped.contains(&skip(&a.id, "DerivedData/Young-bbbbbbbbbbbbbbbbbbbbbbbbbbbb", "younger than 3 days")), "{:?}", l.skipped);
        assert!(l.skipped.contains(&skip(&a.id, "DerivedData/Moved-hhhhhhhhhhhhhhhhhhhhhhhhhhhh", "younger than 3 days")), "{:?}", l.skipped);
        assert!(l.skipped.contains(&skip(&b.id, "DerivedData/App-eeeeeeeeeeeeeeeeeeeeeeeeeeee", "agent is working")), "{:?}", l.skipped);
        // What isn't an agent's isn't even in the log.
        let named = |n: &str| l.skipped.iter().any(|s| s.rel.contains(n)) || l.lines.iter().any(|x| x.rel.contains(n));
        assert!(!named("Mine-dddddddddddddddddddddddddddd") && !named("Odd-ffffffffffffffffffffffffffff") && !named("Link-gggggggggggggggggggggggggggg"));
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn derived_data_pointed_at_the_user_s_files_is_left_alone() {
        use crate::derived_data::tests::entry;
        let st = crate::tasks::tests::state();
        let dd = st.cfg.derived_data.clone().unwrap();
        let a = crate::tasks::tests::agent(&st, "Builder");
        let ws = crate::agents::workspace(&st, &a.id);
        std::fs::create_dir_all(&ws).unwrap();
        // An agent moved Xcode's folder aside for a symlink to the home folder, and planted an info.plist naming a
        // project of its workspace that is gone in the folder that holds the user's checkouts, and in an Xcode-named one.
        let home = dd.parent().unwrap().join("home");
        let checkout = home.join("Documents/projects/mine");
        file(&checkout.join(".git/HEAD"));
        entry(&home, "Documents", &ws.join("gone/G.xcodeproj"));
        let named = entry(&home, "Gone-cccccccccccccccccccccccccccc", &ws.join("gone/G.xcodeproj"));
        std::os::unix::fs::symlink(&home, &dd).unwrap();

        let l = run(&st, Some("Daily sweep"), None, None).await;
        assert!(!l.lines.iter().any(|x| x.rel.starts_with("DerivedData/")) && !l.skipped.iter().any(|x| x.rel.starts_with("DerivedData/")), "{:?} {:?}", l.lines, l.skipped);
        assert!(checkout.join(".git/HEAD").exists() && named.join("Build").exists());
        let listed = preview_of(&st, None).await;
        assert!(!listed.iter().any(|i| i.kind == "derived"), "{listed:?}");
        let l = clean_paths(&st, None, vec![dd.join("Documents"), dd.join("Gone-cccccccccccccccccccccccccccc")]).await;
        assert!(l.lines.iter().all(|x| x.error.is_some()), "{:?}", l.lines);
        assert!(checkout.join(".git/HEAD").exists() && named.join("Build").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clean_lists_an_agent_s_derived_data_and_removes_it_with_its_clone() {
        use crate::derived_data::tests::entry;
        let st = crate::tasks::tests::state();
        let dd = st.cfg.derived_data.clone().unwrap();
        let (a, ws, origin) = pushed_workspace(&st);
        let other = crate::tasks::tests::agent(&st, "Other");
        let wo = crate::agents::workspace(&st, &other.id);
        let app = pushed_clone(&ws, &origin, "app");
        let lib = pushed_clone(&ws, &origin, "lib");
        entry(&dd, "App-aaaaaaaaaaaaaaaaaaaaaaaaaaaa", &app.join("App.xcodeproj"));
        entry(&dd, "AppTests-bbbbbbbbbbbbbbbbbbbbbbbbbbbb", &app.join("ios/Tests.xcworkspace"));
        entry(&dd, "Lib-cccccccccccccccccccccccccccc", &lib.join("Lib.xcodeproj"));
        let theirs = entry(&dd, "Other-dddddddddddddddddddddddddddd", &wo.join("x/X.xcodeproj"));
        let user = entry(&dd, "Mine-eeeeeeeeeeeeeeeeeeeeeeeeeeee", &st.cfg.root.join("projects/mine/M.xcodeproj"));
        let dc = dd.canonical().unwrap();

        // Clean of the agent lists its entries, ticked, with the project that made them; not another agent's nor the user's.
        let rows = |items: Vec<Item>| items.into_iter().filter(|i| i.kind == "derived").map(|i| (i.agent, i.rel, i.ticked, i.note, i.blocked, i.bytes > 0 && i.command.starts_with("rm -rf "))).collect::<Vec<_>>();
        let row = |agent: &str, name: &str, project: &str| (agent.to_string(), format!("DerivedData/{name}"), true, format!("Xcode's build data of {project}"), String::new(), true);
        assert_eq!(rows(preview_of(&st, Some(&a.id)).await), [row(&a.id, "App-aaaaaaaaaaaaaaaaaaaaaaaaaaaa", "app/App.xcodeproj"), row(&a.id, "AppTests-bbbbbbbbbbbbbbbbbbbbbbbbbbbb", "app/ios/Tests.xcworkspace"), row(&a.id, "Lib-cccccccccccccccccccccccccccc", "lib/Lib.xcodeproj")]);
        // Clean all lists the other agent's too, with its owner; a working agent's is locked.
        st.rt.lock().unwrap().running.insert(other.id.clone(), Default::default());
        let all = rows(preview_of(&st, None).await);
        assert_eq!(all.len(), 4, "{all:?}");
        assert_eq!(all[3], (other.id.clone(), "DerivedData/Other-dddddddddddddddddddddddddddd".into(), false, "Xcode's build data of x/X.xcodeproj".into(), "Working".into(), true));
        st.rt.lock().unwrap().running.remove(&other.id);

        // Clean of one agent removes its own ticked entry, never another agent's nor the user's.
        let l = clean_paths(&st, Some(&a.id), vec![dc.join("Lib-cccccccccccccccccccccccccccc"), dc.join("Other-dddddddddddddddddddddddddddd"), dc.join("Mine-eeeeeeeeeeeeeeeeeeeeeeeeeeee")]).await;
        assert_eq!(derived_lines(&l), [(a.id.clone(), "DerivedData/Lib-cccccccccccccccccccccccccccc".into())]);
        assert_eq!(l.skipped, [skip(&other.id, "DerivedData/Other-dddddddddddddddddddddddddddd", "another agent's"), skip("", "DerivedData/Mine-eeeeeeeeeeeeeeeeeeeeeeeeeeee", "not an agent's Xcode build data")]);
        assert!(!dc.join("Lib-cccccccccccccccccccccccccccc").exists() && theirs.exists() && user.exists());

        // A clone ticked with its entries (as Clean ticks them): one line each, entries before or after the clone.
        let tools = pushed_clone(&ws, &origin, "tools");
        let (t1, t2) = (entry(&dd, "Tools-ffffffffffffffffffffffffffff", &tools.join("T.xcodeproj")), entry(&dd, "ToolsKit-gggggggggggggggggggggggggggg", &tools.join("K.xcodeproj")));
        let l = clean_paths(&st, None, vec![dc.join(t1.file_name().unwrap()), tools.clone(), dc.join(t2.file_name().unwrap())]).await;
        let mut got: Vec<(&str, &str, bool)> = l.lines.iter().map(|x| (x.agent.as_str(), x.rel.as_str(), x.error.is_none())).collect();
        got.sort();
        assert_eq!(got, [(a.id.as_str(), "DerivedData/Tools-ffffffffffffffffffffffffffff", true), (a.id.as_str(), "DerivedData/ToolsKit-gggggggggggggggggggggggggggg", true), (a.id.as_str(), "tools", true)]);
        assert!(l.skipped.is_empty(), "{:?}", l.skipped);
        assert!(!tools.exists() && !t1.exists() && !t2.exists());

        // Removing a clone in Clean removes its entries with it.
        let l = clean_paths(&st, Some(&a.id), vec![app.clone()]).await;
        assert_eq!(l.lines.iter().map(|x| (x.agent.as_str(), x.rel.as_str(), x.error.is_none())).collect::<Vec<_>>(), [(a.id.as_str(), "app", true), (a.id.as_str(), "DerivedData/App-aaaaaaaaaaaaaaaaaaaaaaaaaaaa", true), (a.id.as_str(), "DerivedData/AppTests-bbbbbbbbbbbbbbbbbbbbbbbbbbbb", true)], "{:?}", l.skipped);
        assert!(!app.exists() && !dc.join("App-aaaaaaaaaaaaaaaaaaaaaaaaaaaa").exists() && !dc.join("AppTests-bbbbbbbbbbbbbbbbbbbbbbbbbbbb").exists());
        assert!(lib.exists() && theirs.exists() && user.exists());
    }

    #[test]
    fn a_git_checkout_in_a_build_folder_goes_only_when_its_git_check_finds_nothing_to_lose() {
        let storage = temp();
        let repo = storage.join("a/loft");
        clone(&repo);
        file(&repo.join("pyproject.toml"));
        file(&repo.join(".venv/lib/x.py"));
        // An editable install from git (`pip install -e git+…`) with a commit on no remote.
        let pkg = repo.join(".venv/src/pkg");
        git(&pkg, &["init", "-q", "-b", "main"]);
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&pkg, &["config", kv[0], kv[1]]);
        }
        commit_in(&pkg, "a.py");
        let l = sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(pkg.join("a.py").exists() && !repo.join("target").exists());
        assert!(l.skipped.contains(&skip("a", "loft/.venv", "kept: src/pkg: 1 commit not pushed (main)")), "{:?}", l.skipped);
        // Nothing to lose in it: it goes.
        fs::remove_dir_all(&pkg).unwrap();
        git(&pkg, &["init", "-q"]);
        sweep(&storage, None, &|_| false, later(), IDLE);
        assert!(!repo.join(".venv").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_on_another_device_than_its_parent_is_not_removed() {
        use std::os::unix::ffi::OsStrExt;
        let root = temp();
        file(&root.join("a/out/data.bin"));
        let parent = open_dir(libc::AT_FDCWD, &std::ffi::CString::new(root.join("a").as_os_str().as_bytes()).unwrap()).unwrap();
        let dev = device(&parent).unwrap();
        // As if `out` were a mount point.
        assert_eq!(remove_at(&parent, c"out", dev ^ 1), Err("a mount point: not removed".into()));
        assert!(root.join("a/out/data.bin").exists());
        remove_at(&parent, c"out", dev).unwrap();
        assert!(!root.join("a/out").exists());
    }

    #[test]
    fn a_scratch_repo_another_repo_borrows_objects_from_stays_and_so_does_one_whose_config_includes_a_file() {
        let storage = temp();
        let ws = storage.join("a");
        let seed = ws.join("scratch/340/seed");
        git(&seed, &["init", "-q"]);
        let at = |now: SystemTime| {
            let mut p = Plan::default();
            plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Closed, &[], &mut p);
            p
        };
        let reason = |p: &Plan, n: u64| p.skipped.iter().find(|k| k.rel == format!("scratch/{n}")).map(|k| k.reason.clone()).unwrap_or_default();
        let two_days = SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60);
        assert_eq!(planned(&at(two_days)), ["scratch/340"]);
        // A clone made with `--reference scratch/340/seed`: its objects are there.
        git(&ws.join("loft"), &["init", "-q"]);
        fs::write(ws.join("loft/.git/objects/info/alternates"), format!("{}\n", seed.join(".git/objects").display())).unwrap();
        // The walk is reused for a minute: this one is from before the clone.
        *LENT.lock().unwrap() = None;
        for now in [two_days, SystemTime::now() + WEEK_AND_A_DAY] {
            let p = at(now);
            assert!(p.folders.is_empty() && reason(&p, 340) == BORROWED, "{:?}", p.skipped);
        }
        // Relative to its objects folder, as git reads it too.
        fs::write(ws.join("loft/.git/objects/info/alternates"), "../../../scratch/340/seed/.git/objects\n").unwrap();
        assert_eq!(reason(&at(two_days), 340), BORROWED);
        fs::remove_dir_all(ws.join("loft")).unwrap();
        // A config that includes another file may set its work tree there.
        let s = benchmark_scratch(&ws, 341);
        let config = s.join("local/.git/config");
        fs::write(&config, format!("{}[include]\n\tpath = ../../elsewhere.cfg\n", fs::read_to_string(&config).unwrap())).unwrap();
        let p = at(SystemTime::now() + WEEK_AND_A_DAY);
        assert!(!planned(&p).contains(&"scratch/341".to_string()) && reason(&p, 341) == WORKTREE_OUTSIDE, "{:?}", p.skipped);
    }

    /// A closed ticket's scratch is asked again just before it goes: a repo that borrowed its objects, or a worktree
    /// outside made after the plan, keeps it. The borrowers come from the walk, reused for a
    /// minute: one made in the last minute is missed while that walk is cached.
    #[test]
    fn a_closed_ticket_s_scratch_is_asked_for_borrowers_and_worktrees_again_before_it_goes() {
        let storage = temp().canonical().unwrap();
        let ws = storage.join("a");
        let (lends, has_worktree) = (benchmark_scratch(&ws, 326), benchmark_scratch(&ws, 327));
        let now = SystemTime::now() + WEEK_AND_A_DAY;
        let mut p = Plan::default();
        plan_scratch(&storage, None, &|_| false, now, &|_, _| Ticket::Closed, &[], &mut p);
        assert_eq!(planned(&p), ["scratch/326", "scratch/327"]);
        let before = walk_lent(&storage);
        git(&ws, &["clone", "-q", "--shared", lends.join("local").to_str().unwrap(), "loft2"]);
        git(&has_worktree.join("local"), &["worktree", "add", "-q", "--detach", ws.join("wt327").to_str().unwrap()]);
        // The walk from before the borrower is reused for a minute, so the re-check misses it: this is the window
        // Security accepted.
        *LENT.lock().unwrap() = Some((std::time::Instant::now(), storage.clone(), before));
        assert!(!borrowed(&lent(&storage), &lends));
        // Once the cache is over, a fresh walk sees the borrower.
        *LENT.lock().unwrap() = None;
        let mut log = Log::default();
        apply(&storage, p.folders, &|_| false, now, &|_, _| Ticket::Closed, &no_build, &no_clone, &mut log, &|_| {});
        assert!(log.lines.is_empty(), "{:?}", log.lines);
        let mut kept = log.skipped.clone();
        kept.sort_by(|a, b| a.rel.cmp(&b.rel));
        assert_eq!(kept, [skip("a", "scratch/326", BORROWED), skip("a", "scratch/327", WORKTREE_OUTSIDE)]);
        assert!(lends.exists() && has_worktree.exists() && reads(&ws.join("loft2")) && reads(&ws.join("wt327")));
    }

    /// A build folder with a git checkout in it that was safe when planned is asked again just before it goes: a
    /// commit made meanwhile keeps it.
    #[test]
    fn a_git_checkout_in_a_build_folder_is_checked_again_before_it_goes() {
        let storage = temp();
        let repo = storage.join("a/loft");
        clone(&repo);
        file(&repo.join("pyproject.toml"));
        file(&repo.join(".venv/lib/x.py"));
        let pkg = repo.join(".venv/src/pkg");
        git(&pkg, &["init", "-q", "-b", "main"]);
        for kv in [["user.name", "T"], ["user.email", "t@example.com"]] {
            git(&pkg, &["config", kv[0], kv[1]]);
        }
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let p = untracked(rt.handle(), plan(&storage, None, &|_| false, later(), IDLE, &|_| false));
        assert!(planned(&p).contains(&"loft/.venv".to_string()), "{:?}", p.skipped);
        commit_in(&pkg, "a.py");
        let root = storage.canonical().unwrap();
        let mut log = Log::default();
        apply(&root, p.folders, &|_| false, later(), &no_ticket, &build_of(&root), &no_clone, &mut log, &|_| {});
        assert!(pkg.join("a.py").exists() && !repo.join("target").exists());
        assert!(log.skipped.contains(&skip("a", "loft/.venv", "kept: src/pkg: 1 commit not pushed (main)")), "{:?}", log.skipped);
    }

    /// The walk of who borrows objects is reused for a minute from when it started, not from when it ended: a
    /// borrower made during a slow walk isn't missed for longer.
    #[test]
    fn the_lent_cache_is_stamped_before_its_walk() {
        let root = temp();
        // Enough folders for the walk to take a few milliseconds.
        for i in 0..2000 {
            fs::create_dir_all(root.join(format!("a/d{}/e{i}", i % 40))).unwrap();
        }
        // Other tests walk and reset the cache too: measure until it holds this one's. The stamp is judged against
        // this same call (nearer its start than its end), not a separate walk, whose time differs with a warm cache.
        for _ in 0..20 {
            *LENT.lock().unwrap() = None;
            let before = std::time::Instant::now();
            lent(&root);
            let after = std::time::Instant::now();
            let Some((at, r, _)) = LENT.lock().unwrap().clone() else { continue };
            if r == root {
                let (lead, walk) = (at.duration_since(before), after.duration_since(at));
                assert!(lead < walk, "stamped {lead:?} into the call, {walk:?} before its end");
                return;
            }
        }
        panic!("another test replaced the cache every time");
    }

    /// #723: on the Mac, Clean (of one agent or all) lists the device of each agent that has one, with its name, size
    /// and last use, unticked; a working agent's locked. The user's own devices, a deleted agent's and a "(Loft)" one
    /// this Loft didn't make are never listed. Deleting a row shuts the device down if needed and erases its data, the
    /// device staying, and the log says the command and what it freed; a working agent's device isn't touched.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn clean_lists_each_agent_s_simulator_device_and_deleting_it_erases_its_data() {
        use crate::simulator::tests::{PRISTINE, data_of, device, fake_xcrun, simctl_log, state_of, used};
        let mut st = crate::tasks::tests::state();
        fake_xcrun(&mut st);
        let with_device = |name: &str, state: &str| {
            let a = crate::tasks::tests::agent(&st, name);
            let udid = device(&st, &format!("{name} (Loft)"), state, 4_900_000_000);
            st.db.set_agent_device(&a.id, &udid).unwrap();
            used(&st, &udid, 2);
            (a, udid)
        };
        let (qa, qa_udid) = with_device("Kiln QA", "Booted");
        let (dev, dev_udid) = with_device("Kiln Dev", "Shutdown");
        st.rt.lock().unwrap().running.insert(dev.id.clone(), Default::default());
        let (gone, gone_udid) = with_device("Gone", "Shutdown");
        st.db.delete_agent(&gone.id).unwrap();
        let users = [device(&st, "iPhone 17", "Shutdown", 7_000_000_000), device(&st, "Kiln QA (Loft)", "Shutdown", 5)];

        let devices = |items: Vec<Item>| items.into_iter().filter(|i| i.kind == "device").collect::<Vec<_>>();
        let all = devices(preview_of(&st, None).await);
        let mut rows: Vec<_> = all.iter().map(|i| (i.agent.as_str(), i.name.as_str(), i.rel.as_str(), i.bytes, i.ticked, i.blocked.as_str(), i.note.as_str())).collect();
        rows.sort();
        let note = "Erases its data; the device stays.";
        let mut want = vec![(dev.id.as_str(), "Kiln Dev (Loft)", "Kiln Dev (Loft)", 4_900_000_000, false, "Working", note), (qa.id.as_str(), "Kiln QA (Loft)", "Kiln QA (Loft)", 4_900_000_000, false, "", note)];
        want.sort();
        assert_eq!(rows, want, "{all:?}");
        let qa_row = all.iter().find(|i| i.agent == qa.id).unwrap();
        let days = (Local::now() - qa_row.changed).num_days();
        assert_eq!(days, 2, "its last use: {:?}", qa_row.changed);
        assert_eq!(qa_row.path, PathBuf::from(format!("/sim/{qa_udid}")));
        assert_eq!(qa_row.command, format!("xcrun simctl shutdown {qa_udid} && xcrun simctl erase {qa_udid}"));
        let mine = devices(preview_of(&st, Some(&qa.id)).await);
        assert_eq!(mine.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Kiln QA (Loft)"], "an agent's Clean lists its own");
        assert!(simctl_log(&st).lines().all(|l| l == "simctl list devices -j"), "listing only lists: {}", simctl_log(&st));

        // Delete selected: the device is shut down and erased, and stays.
        let dev_path = PathBuf::from(format!("/sim/{dev_udid}"));
        let log = clean_paths(&st, None, vec![qa_row.path.clone(), dev_path.clone(), PathBuf::from(format!("/sim/{}", users[0])), PathBuf::from(format!("/sim/{gone_udid}"))]).await;
        let lines: Vec<_> = log.lines.iter().map(|l| (l.agent.as_str(), l.rel.as_str(), l.done.as_str(), l.command.as_str(), l.bytes, l.error.as_deref())).collect();
        let erase = format!("xcrun simctl shutdown {qa_udid} && xcrun simctl erase {qa_udid}");
        let working = format!("xcrun simctl erase {dev_udid}");
        assert_eq!(lines, [
            (qa.id.as_str(), "Kiln QA (Loft)", crate::simulator::ERASED, erase.as_str(), 4_900_000_000 - PRISTINE, None),
            (dev.id.as_str(), "Kiln Dev (Loft)", crate::simulator::ERASED, working.as_str(), 0, Some("agent started working")),
        ], "{log:?}");
        assert_eq!((log.removed, log.failed, log.freed_bytes), (1, 1, 4_900_000_000 - PRISTINE));
        assert_eq!((data_of(&st, &qa_udid), state_of(&st, &qa_udid).as_deref()), (0, Some("Shutdown")), "erased, not deleted");
        for u in [&dev_udid, &gone_udid, &users[0], &users[1]] {
            assert!(data_of(&st, u) > 0, "{u} keeps its data");
        }
        assert_eq!(simctl_log(&st).matches("simctl erase").count(), 1, "{}", simctl_log(&st));
        assert_eq!(log.skipped.len(), 2, "the user's device and a deleted agent's aren't erased: {:?}", log.skipped);
        // Settings' log shows it too.
        let axum::Json(shown) = super::log(axum::extract::State(st.clone()), Default::default()).await;
        assert!(shown.what == "Clean all" && shown.lines.iter().any(|l| l.command == erase && l.error.is_none()), "{shown:?}");

        // Another agent's Clean doesn't erase it.
        st.rt.lock().unwrap().running.remove(&dev.id);
        let log = clean_paths(&st, Some(&qa.id), vec![dev_path]).await;
        assert!(log.lines.is_empty() && log.skipped == [skip(&dev.id, "Kiln Dev (Loft)", "another agent's")], "{log:?}");
        assert!(data_of(&st, &dev_udid) > 0);
    }

    /// #723: off the Mac, Clean lists no Simulator device and nothing runs simctl, even for a device Loft knows.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn off_the_mac_clean_lists_no_simulator_device_and_never_runs_simctl() {
        use crate::simulator::tests::{data_of, device, fake_xcrun, simctl_log};
        let mut st = crate::tasks::tests::state();
        fake_xcrun(&mut st);
        let c = &st.cfg;
        st.cfg = std::sync::Arc::new(crate::state::Config { port: c.port, storage_dir: c.storage_dir.clone(), xcrun: c.xcrun.clone(), xcode: c.xcode.clone(), root: c.root.clone(), derived_data: c.derived_data.clone(), simulator: false, transcripts: c.transcripts.clone(), lofts: c.lofts.clone() });
        let a = crate::tasks::tests::agent(&st, "Kiln QA");
        let udid = device(&st, "Kiln QA (Loft)", "Shutdown", 4_900_000_000);
        st.db.set_agent_device(&a.id, &udid).unwrap();

        assert!(preview_of(&st, None).await.iter().chain(&preview_of(&st, Some(&a.id)).await).all(|i| i.kind != "device"));
        let log = clean_paths(&st, None, vec![PathBuf::from(format!("/sim/{udid}"))]).await;
        assert!(log.lines.is_empty(), "{log:?}");
        assert!(data_of(&st, &udid) > 0);
        assert_eq!(simctl_log(&st), "", "simctl never ran");
    }

    /// A session of `id` in transcripts folder `dir`, with a first message (so `/resume` lists it), `bytes` long, and a
    /// `<id>/` folder of tool output when `folder`; all of it last changed `days` ago.
    fn session(dir: &Path, id: &str, bytes: usize, folder: bool, days: u64) {
        let line = format!(r#"{{"type":"user","timestamp":"2026-11-01T09:00:00Z","message":{{"content":"Session {id}"}}}}"#);
        crate::sessions::tests::write(dir, id, &[&line, &"x".repeat(bytes.saturating_sub(line.len() + 1))]);
        if folder {
            fs::create_dir_all(dir.join(id).join("tool-results")).unwrap();
            fs::write(dir.join(id).join("tool-results/out.txt"), "y".repeat(1000)).unwrap();
            age_by(&dir.join(id), Duration::from_secs(days * 24 * 60 * 60));
        }
        crate::testdir::set_modified(&dir.join(format!("{id}.jsonl")), SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60));
    }

    /// An agent with its workspace made, and with `current` as its current session.
    fn with_session(st: &AppState, name: &str, current: Option<&str>) -> (crate::db::Agent, PathBuf) {
        let a = crate::tasks::tests::agent(st, name);
        fs::create_dir_all(crate::agents::workspace(st, &a.id)).unwrap();
        st.db.update_agent(&a.id, |x| x.session_id = current.map(Into::into)).unwrap();
        let dir = crate::sessions::of_agent(st, &a.id);
        (a, dir)
    }

    /// #724: the daily Sweep deletes an agent's sessions untouched for Settings → Disk's transcript days (14 by
    /// default), and a new value counts from the next Sweep. The agent's current session stays whatever its age, and so
    /// do `memory/`, a working agent's sessions, and transcripts of folders that aren't this Loft's workspaces (the
    /// user's own projects, a folder inside a workspace). A sweep of one agent, or at a ticket's end, deletes none.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_daily_sweep_deletes_transcripts_untouched_for_the_days_but_the_current_session() {
        let st = crate::tasks::tests::state();
        assert_eq!(st.settings.get().transcript_days, 14);
        let (a, dir) = with_session(&st, "Fern Designer", Some("c0c0-0001"));
        session(&dir, "0001-aaaa", 300_000, true, 20);
        session(&dir, "0002-bbbb", 200_000, false, 3);
        session(&dir, "c0c0-0001", 100_000, true, 40);
        fs::create_dir_all(dir.join("memory")).unwrap();
        fs::write(dir.join("memory/MEMORY.md"), "- a fact").unwrap();
        age_by(&dir.join("memory"), Duration::from_secs(40 * 24 * 60 * 60));
        let (busy, busy_dir) = with_session(&st, "Kiln Dev", None);
        session(&busy_dir, "0003-cccc", 1000, false, 30);
        st.rt.lock().unwrap().running.insert(busy.id.clone(), Default::default());
        // Not this Loft's workspaces: the user's own project, and a folder an agent ran claude in inside its workspace.
        let project = st.settings.get().projects_dir.join("mine");
        fs::create_dir_all(&project).unwrap();
        let theirs = crate::sessions::transcripts_dir_in(&st.cfg.transcripts, &project);
        session(&theirs, "0004-dddd", 1000, true, 90);
        let inner = crate::agents::workspace(&st, &a.id).join("scratch/12");
        fs::create_dir_all(&inner).unwrap();
        let inner = crate::sessions::transcripts_dir_in(&st.cfg.transcripts, &inner);
        session(&inner, "0005-eeee", 1000, false, 90);

        for l in [run(&st, Some("Sweep at ticket end #1"), Some(&a.id), Some(&[ended("#1")])).await, run(&st, Some("Clean"), Some(&a.id), None).await] {
            assert!(l.lines.iter().all(|x| x.rel != "transcripts"), "{:?}", l.lines);
        }
        assert!(dir.join("0001-aaaa.jsonl").exists());

        let l = run(&st, Some(DAILY), None, None).await;
        let lines: Vec<_> = l.lines.iter().filter(|x| x.rel == "transcripts").map(|x| (x.agent.as_str(), x.done.as_str(), x.bytes, x.error.as_deref())).collect();
        assert_eq!(lines, [(a.id.as_str(), "Deleted 1 session from", 301_000, None)], "{:?}", l.lines);
        let line = l.lines.iter().find(|x| x.rel == "transcripts").unwrap();
        assert_eq!(line.command, format!("cd {} && rm -rf 0001-aaaa.jsonl 0001-aaaa", quoted(&dir)));
        assert!(l.skipped.contains(&skip(&busy.id, "transcripts", "agent is working")), "{:?}", l.skipped);
        assert!(!dir.join("0001-aaaa.jsonl").exists() && !dir.join("0001-aaaa").exists(), "the old session and its folder went");
        for kept in [dir.join("0002-bbbb.jsonl"), dir.join("c0c0-0001.jsonl"), dir.join("c0c0-0001/tool-results/out.txt"), dir.join("memory/MEMORY.md"), busy_dir.join("0003-cccc.jsonl"), theirs.join("0004-dddd.jsonl"), theirs.join("0004-dddd"), inner.join("0005-eeee.jsonl")] {
            assert!(kept.exists(), "{} stays", kept.display());
        }

        // Two days now: the next Sweep goes by them.
        let mut s = st.settings.get();
        s.transcript_days = 2;
        st.settings.save(s).unwrap();
        let l = run(&st, Some(DAILY), None, None).await;
        assert!(l.lines.iter().any(|x| x.agent == a.id && x.done == "Deleted 1 session from" && x.bytes == 200_000), "{:?}", l.lines);
        assert!(!dir.join("0002-bbbb.jsonl").exists());
        assert!(dir.join("c0c0-0001.jsonl").exists() && dir.join("memory/MEMORY.md").exists(), "the current session and memory stay");
    }

    /// #724: Clean (of one agent or all) lists each agent's transcripts in one row, with the sessions but its current
    /// one and their size, unticked; a working agent's locked, and none for an agent with only its current session.
    /// Deleting the row deletes those sessions, the current one staying, and the log says what it freed; they leave
    /// `/resume`'s list, and resuming one says it's gone. A working agent's, or another agent's from its Clean, stay.
    #[tokio::test(flavor = "multi_thread")]
    async fn clean_lists_each_agent_s_transcripts_and_deleting_the_row_keeps_the_current_session() {
        let st = crate::tasks::tests::state();
        let (fern, dir) = with_session(&st, "Fern Designer", Some("c0c0-0001"));
        session(&dir, "0001-aaaa", 300_000, true, 20);
        session(&dir, "0002-bbbb", 200_000, false, 2);
        session(&dir, "c0c0-0001", 100_000, false, 1);
        fs::create_dir_all(dir.join("memory")).unwrap();
        fs::write(dir.join("memory/MEMORY.md"), "- a fact").unwrap();
        let (kiln, kiln_dir) = with_session(&st, "Kiln Dev", None);
        session(&kiln_dir, "0003-cccc", 5000, false, 1);
        session(&kiln_dir, "0004-dddd", 5000, false, 0);
        st.rt.lock().unwrap().running.insert(kiln.id.clone(), Default::default());
        let (_only_current, solo) = with_session(&st, "Solo", Some("c0c0-0002"));
        session(&solo, "c0c0-0002", 1000, false, 30);

        let rows = |items: Vec<Item>| items.into_iter().filter(|i| i.kind == "transcripts").collect::<Vec<_>>();
        let all = rows(preview_of(&st, None).await);
        let mut seen: Vec<_> = all.iter().map(|i| (i.agent.as_str(), i.name.as_str(), i.note.as_str(), i.bytes, i.ticked, i.blocked.as_str())).collect();
        seen.sort();
        let mut want = vec![(fern.id.as_str(), "transcripts", "2 sessions · the current one stays", 501_000, false, ""), (kiln.id.as_str(), "transcripts", "2 sessions", 10_000, false, "Working")];
        want.sort();
        assert_eq!(seen, want, "{all:?}");
        let row = all.iter().find(|i| i.agent == fern.id).unwrap();
        assert_eq!((row.path.as_path(), row.rel.as_str()), (dir.as_path(), "transcripts"));
        assert_eq!((Local::now() - row.changed).num_days(), 2, "its newest session's change");
        assert_eq!(rows(preview_of(&st, Some(&fern.id)).await).iter().map(|i| i.agent.as_str()).collect::<Vec<_>>(), [fern.id.as_str()]);

        let resumable = |id: String| {
            let st = st.clone();
            async move {
                let axum::Json(v) = crate::api::list_sessions(axum::extract::State(st), axum::extract::Path(id)).await.ok().unwrap();
                let mut ids: Vec<String> = v["sessions"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
                ids.sort();
                ids
            }
        };
        assert_eq!(resumable(fern.id.clone()).await, ["0001-aaaa", "0002-bbbb", "c0c0-0001"]);

        // Another agent's Clean doesn't delete them.
        let log = clean_paths(&st, Some(&kiln.id), vec![dir.clone()]).await;
        assert!(log.lines.is_empty() && log.skipped == [skip(&fern.id, "transcripts", "another agent's")], "{log:?}");
        assert!(dir.join("0001-aaaa.jsonl").exists());

        let log = clean_paths(&st, None, vec![dir.clone(), kiln_dir.clone()]).await;
        let lines: Vec<_> = log.lines.iter().map(|l| (l.agent.as_str(), l.rel.as_str(), l.done.as_str(), l.bytes, l.error.as_deref())).collect();
        assert_eq!(lines, [
            (fern.id.as_str(), "transcripts", "Deleted 2 sessions from", 501_000, None),
            (kiln.id.as_str(), "transcripts", "Deleted 0 of 2 sessions from", 0, Some("agent started working")),
        ], "{log:?}");
        assert_eq!((log.removed, log.failed, log.freed_bytes), (1, 1, 501_000));
        assert!(!dir.join("0001-aaaa.jsonl").exists() && !dir.join("0001-aaaa").exists() && !dir.join("0002-bbbb.jsonl").exists());
        assert!(dir.join("c0c0-0001.jsonl").exists() && dir.join("memory/MEMORY.md").exists(), "the current session and memory stay");
        assert!(kiln_dir.join("0003-cccc.jsonl").exists() && kiln_dir.join("0004-dddd.jsonl").exists(), "a working agent's stay");
        let axum::Json(shown) = super::log(axum::extract::State(st.clone()), Default::default()).await;
        assert!(shown.what == "Clean all" && shown.lines.iter().any(|l| l.agent == fern.id && l.done == "Deleted 2 sessions from" && l.bytes == 501_000), "{shown:?}");

        // Gone from /resume, without an error; asking for one says so.
        assert_eq!(resumable(fern.id.clone()).await, ["c0c0-0001"]);
        let body = axum::Json(serde_json::from_value(serde_json::json!({ "session_id": "0001-aaaa" })).unwrap());
        let err = crate::api::resume_session(axum::extract::State(st.clone()), axum::extract::Path(fern.id.clone()), body).await.unwrap_err();
        assert_eq!(err.0, axum::http::StatusCode::NOT_FOUND);
        // Nothing left to delete but the current one: no row.
        assert!(rows(preview_of(&st, Some(&fern.id)).await).is_empty());
    }

    /// A state whose Lofts' folder is a temp `loft/` with this Loft's data folder in it (`this-11111111`, its workspaces
    /// inside), the embedding models, and two other Lofts' data folders, a month old: `root-aaaaaaaa` (a test Loft, 3000
    /// bytes in an agent's scratch/) and `wt-bbbbbbbb` (1000 bytes in its database). The Lofts' folder at its real path.
    fn beside_other_lofts() -> (AppState, PathBuf) {
        let mut st = crate::tasks::tests::state();
        let base = crate::testdir::for_this_test("lofts");
        fs::create_dir_all(&base).unwrap();
        let lofts = base.canonical().unwrap().join("loft");
        let storage = lofts.join("this-11111111").join(crate::storage::NAME);
        fs::create_dir_all(&storage).unwrap();
        fs::create_dir_all(lofts.join("models/models--Xenova--bge-small-en-v1.5")).unwrap();
        fs::write(lofts.join("models/models--Xenova--bge-small-en-v1.5/model.onnx"), vec![0u8; 2000]).unwrap();
        for (name, file, bytes) in [("root-aaaaaaaa", "agent-local-storage/ws/scratch/12/out.bin", 3000), ("wt-bbbbbbbb", "loft.db", 1000)] {
            let dir = lofts.join(name);
            fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
            fs::create_dir_all(dir.join(crate::storage::NAME)).unwrap();
            fs::write(dir.join(file), vec![0u8; bytes]).unwrap();
            age_by(&dir, Duration::from_secs(30 * 24 * 60 * 60));
        }
        let c = &st.cfg;
        st.cfg = std::sync::Arc::new(crate::state::Config { port: c.port, root: c.root.clone(), storage_dir: storage, xcrun: c.xcrun.clone(), xcode: c.xcode.clone(), derived_data: c.derived_data.clone(), simulator: c.simulator, transcripts: c.transcripts.clone(), lofts: Some(lofts.clone()) });
        (st, lofts)
    }

    /// #725: Clean all lists each other Loft's data folder beside this Loft's, owned by no agent, unticked, with its
    /// size, last change and the warning; never this Loft's own nor the models, nor a folder that holds no Loft's data.
    /// Clean of one agent lists none, and a Loft whose workspaces aren't in the Lofts' folder lists none either.
    #[tokio::test(flavor = "multi_thread")]
    async fn clean_all_lists_other_lofts_data_unticked_with_the_warning_and_clean_of_one_agent_doesn_t() {
        let (st, lofts) = beside_other_lofts();
        // Not a Loft's data: nothing in it is a storage folder.
        fs::create_dir_all(lofts.join("notes-cccccccc/stuff")).unwrap();
        fs::write(lofts.join("stray.txt"), "x").unwrap();
        let a = crate::tasks::tests::agent(&st, "Kiln Dev");
        fs::create_dir_all(crate::agents::workspace(&st, &a.id).join("scratch/9")).unwrap();

        let rows = |items: Vec<Item>| items.into_iter().filter(|i| i.kind == "other_loft").collect::<Vec<_>>();
        let all = rows(preview_of(&st, None).await);
        let seen: Vec<_> = all.iter().map(|i| (i.agent.as_str(), i.name.as_str(), i.rel.as_str(), i.ticked, i.blocked.as_str(), i.note.as_str(), i.warning.as_str())).collect();
        let note = "Another Loft's data. It may still be in use and hold work.";
        assert_eq!(seen, [("", "root-aaaaaaaa", "root-aaaaaaaa", false, "", note, ""), ("", "wt-bbbbbbbb", "wt-bbbbbbbb", false, "", note, "")], "{all:?}");
        assert_eq!(all[0].path, lofts.join("root-aaaaaaaa"));
        assert!(all[0].bytes >= 3000 && all[1].bytes >= 1000, "{all:?}");
        assert_eq!((Local::now() - all[0].changed).num_days(), 30, "its newest file's change");
        assert!(all[0].command.starts_with("rm -rf ") && all[0].command.contains("root-aaaaaaaa"), "{}", all[0].command);
        let listed = preview_of(&st, None).await;
        assert!(!listed.iter().any(|i| i.path.starts_with(lofts.join("models")) || i.path == lofts.join("this-11111111")), "{listed:?}");

        assert!(rows(preview_of(&st, Some(&a.id)).await).is_empty(), "Clean of one agent doesn't list them");

        // This Loft's workspaces elsewhere (an older checkout's): nothing beside them is another Loft's.
        let mut moved = st.clone();
        let c = &st.cfg;
        moved.cfg = std::sync::Arc::new(crate::state::Config { port: c.port, root: c.root.clone(), storage_dir: c.root.join("agents"), xcrun: c.xcrun.clone(), xcode: c.xcode.clone(), derived_data: c.derived_data.clone(), simulator: c.simulator, transcripts: c.transcripts.clone(), lofts: c.lofts.clone() });
        fs::create_dir_all(&moved.cfg.storage_dir).unwrap();
        assert!(rows(preview_of(&moved, None).await).is_empty());
    }

    /// #725: deleting another Loft's data folder from Clean all removes it, with its line in Clean's log; from one agent's
    /// Clean it stays. This Loft's own data folder, the models, a folder that isn't a Loft's and a path outside the
    /// Lofts' folder are refused, whatever the API is asked.
    #[tokio::test(flavor = "multi_thread")]
    async fn deleting_another_loft_s_data_removes_it_and_logs_it_and_this_loft_s_and_the_models_are_refused() {
        let (st, lofts) = beside_other_lofts();
        fs::create_dir_all(lofts.join("notes-cccccccc")).unwrap();
        let a = crate::tasks::tests::agent(&st, "Kiln Dev");
        fs::create_dir_all(crate::agents::workspace(&st, &a.id)).unwrap();
        let (other, mine, models) = (lofts.join("root-aaaaaaaa"), lofts.join("this-11111111"), lofts.join("models"));

        let log = clean_paths(&st, Some(&a.id), vec![other.clone()]).await;
        assert!(log.lines.is_empty() && log.skipped == [skip("", "root-aaaaaaaa", "not in this agent's workspace")], "{log:?}");
        assert!(other.exists());

        let paths = vec![other.clone(), mine.clone(), models.clone(), lofts.join("notes-cccccccc"), lofts.clone(), lofts.join("wt-bbbbbbbb/agent-local-storage"), lofts.join("gone-dddddddd")];
        let log = clean_paths(&st, None, paths).await;
        let lines: Vec<_> = log.lines.iter().map(|l| (l.agent.as_str(), l.rel.as_str(), l.path.as_path(), l.error.as_deref(), l.bytes >= 3000)).collect();
        assert_eq!(lines, [("", "root-aaaaaaaa", other.as_path(), None, true)], "{log:?}");
        assert_eq!(log.removed, 1);
        let skipped: Vec<_> = log.skipped.iter().map(|s| (s.rel.as_str(), s.reason.as_str())).collect();
        assert_eq!(&skipped[..3], [("this-11111111", "this Loft's data: never deleted"), ("models", "the embedding models: never deleted"), ("notes-cccccccc", "not another Loft's data")].as_slice(), "{log:?}");
        assert_eq!(skipped[5], ("gone-dddddddd", "no longer there"));
        // The Lofts' folder itself, and a folder inside another Loft's, aren't in a workspace.
        assert!(log.skipped[3..5].iter().all(|s| s.reason == "outside agent-local-storage"), "{log:?}");
        assert!(!other.exists());
        assert!(mine.join(crate::storage::NAME).is_dir() && models.join("models--Xenova--bge-small-en-v1.5/model.onnx").exists());
        assert!(lofts.join("notes-cccccccc").is_dir() && lofts.join("wt-bbbbbbbb/agent-local-storage").is_dir());
        let axum::Json(shown) = super::log(axum::extract::State(st.clone()), Default::default()).await;
        assert!(shown.what == "Clean all" && shown.lines.iter().any(|l| l.path == other && l.error.is_none()), "{shown:?}");
        // Gone from the list.
        assert!(!preview_of(&st, None).await.iter().any(|i| i.path == other));
    }

    /// #725: the Sweep never deletes another Loft's data folder, however old: daily, at a ticket's end or of one agent.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_sweep_never_deletes_another_loft_s_data_whatever_its_age() {
        let (st, lofts) = beside_other_lofts();
        let a = crate::tasks::tests::agent(&st, "Kiln Dev");
        fs::create_dir_all(crate::agents::workspace(&st, &a.id)).unwrap();
        age_by(&lofts.join("root-aaaaaaaa"), Duration::from_secs(400 * 24 * 60 * 60));
        let daily = run(&st, Some("Daily sweep"), None, None).await;
        run(&st, None, Some(&a.id), Some(&[ended("#12")])).await;
        run(&st, None, None, Some(&[ended("#12")])).await;
        assert!(lofts.join("root-aaaaaaaa/agent-local-storage/ws/scratch/12/out.bin").exists() && lofts.join("wt-bbbbbbbb/loft.db").exists());
        assert!(!daily.lines.iter().any(|l| l.path.starts_with(&lofts) && !l.path.starts_with(lofts.join("this-11111111"))), "{daily:?}");
    }

    /// #725: a symlink in the place of another Loft's data folder is neither listed, followed nor deleted.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_symlink_in_place_of_another_loft_s_data_is_not_listed_followed_or_deleted() {
        let (st, lofts) = beside_other_lofts();
        let outside = crate::testdir::for_this_test("elsewhere").canonical().unwrap();
        fs::create_dir_all(outside.join(crate::storage::NAME)).unwrap();
        fs::write(outside.join("keep.txt"), "mine").unwrap();
        std::os::unix::fs::symlink(&outside, lofts.join("link-eeeeeeee")).unwrap();
        assert!(!preview_of(&st, None).await.iter().any(|i| i.name == "link-eeeeeeee"));
        let log = clean_paths(&st, None, vec![lofts.join("link-eeeeeeee"), lofts.join("link-eeeeeeee/agent-local-storage")]).await;
        assert!(log.lines.is_empty(), "{log:?}");
        assert_eq!(log.skipped[0], skip("", "link-eeeeeeee", "symlink"));
        assert!(lofts.join("link-eeeeeeee").symlink_metadata().unwrap().is_symlink() && outside.join("keep.txt").exists() && outside.join(crate::storage::NAME).is_dir());
    }

    /// #1215: Clean all lists another Loft's data folder whose Loft is running (it holds the folder's lock) locked as in
    /// use, and refuses to delete it, while one whose Loft exited (its lock file held by no one) is still offered and
    /// deleted. Once the running Loft lets go, its folder can be deleted. The lock is the open file's, so a file opened
    /// here stands for the other Loft's process.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_running_loft_s_data_is_locked_in_clean_all_and_never_deleted() {
        let (st, lofts) = beside_other_lofts();
        let (live, exited) = (lofts.join("root-aaaaaaaa"), lofts.join("wt-bbbbbbbb"));
        let held = crate::storage::hold_lock(&live.join(crate::storage::NAME)).unwrap();
        // A lock file no one holds: its Loft exited.
        fs::write(exited.join("loft.lock"), "").unwrap();

        let rows: Vec<_> = preview_of(&st, None).await.into_iter().filter(|i| i.kind == "other_loft").map(|i| (i.name, i.blocked, i.ticked)).collect();
        assert_eq!(rows, [("root-aaaaaaaa".into(), "in use by a running Loft".into(), false), ("wt-bbbbbbbb".into(), String::new(), false)]);
        let log = clean_paths(&st, None, vec![live.clone(), exited.clone()]).await;
        assert_eq!(log.skipped, [skip("", "root-aaaaaaaa", "in use by a running Loft")], "{log:?}");
        assert_eq!(log.removed, 1, "{log:?}");
        assert!(live.join("agent-local-storage/ws/scratch/12/out.bin").exists() && !exited.exists());

        drop(held);
        // A process another test is starting may have a copy of the lock's file until it runs its program.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while crate::storage::in_use(&live) {
            assert!(std::time::Instant::now() < deadline, "the lock let go is still held");
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let log = clean_paths(&st, None, vec![live.clone()]).await;
        assert!(log.skipped.is_empty() && log.removed == 1 && !live.exists(), "{log:?}");
    }

    /// A workspace with something in each of Settings → Disk's categories of the workspaces: a clone, a worktree, a
    /// folder of repos with build output below it (`repos/.venv`), build output at the top, two scratch entries,
    /// notes with test output in them, uploads, and `.cargo`, which is in none.
    fn every_category(st: &AppState, id: &str) -> PathBuf {
        let ws = crate::agents::workspace(st, id);
        for (f, bytes) in [
            ("loft/.git/HEAD", 20_000),
            ("wt/.git", 10),
            ("wt/src.rs", 9000),
            ("repos/demo/.git/HEAD", 3000),
            ("repos/.venv/pyvenv.cfg", 10),
            ("repos/.venv/lib.so", 12_000),
            (".cargo-build/debug/app", 15_000),
            ("scratch/589r2/out.bin", 7000),
            ("scratch/12/x.bin", 2000),
            ("notes/report.md", 400),
            ("notes/run.log", 6000),
            ("uploads/img.png", 3000),
            (".cargo/config.toml", 100),
        ] {
            fs::create_dir_all(ws.join(f).parent().unwrap()).unwrap();
            fs::write(ws.join(f), vec![b'x'; bytes]).unwrap();
        }
        ws
    }

    /// #726: Settings → Disk's total is the sum of its categories: the agents' Simulator devices, clones (a worktree
    /// and a folder of repos too), scratch/, transcripts (but the current session), the models, other Lofts' data,
    /// DerivedData of agents' builds, build output (below a folder too, taken out of that folder's), Loft CI's checkouts
    /// (#708), and notes/ with uploads/; spec mockups and a stray `.cargo` are in none. Each Clean row says its category, which Clean filters
    /// by. `GET /api/workspaces` answers with it and the 30 GB warning, and the sizes keep saying when they were taken.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn loft_s_total_is_the_sum_of_its_categories_and_each_clean_row_says_its_category() {
        use crate::simulator::tests::{device, fake_xcrun};
        let (mut st, lofts) = beside_other_lofts();
        fake_xcrun(&mut st);
        let (a, transcripts) = with_session(&st, "Kiln Dev", Some("c0c0-0001"));
        session(&transcripts, "0001-aaaa", 50_000, false, 1);
        session(&transcripts, "c0c0-0001", 90_000, false, 0);
        let ws = every_category(&st, &a.id);
        let udid = device(&st, "Kiln Dev (Loft)", "Shutdown", 4_000_000);
        st.db.set_agent_device(&a.id, &udid).unwrap();
        let derived = st.cfg.derived_data.clone().unwrap();
        let entry = crate::derived_data::tests::entry(&derived, "Loft-aaaaaaaaaaaaaaaaaaaaaaaaaaaa", &ws.join("loft/Loft.xcodeproj"));
        let checkout = crate::loft_ci::root(&st).join("checkouts/kiln-0a1b2c3d");
        fs::create_dir_all(checkout.join(".git")).unwrap();
        fs::write(checkout.join("node_modules.bin"), vec![b'x'; 6000]).unwrap();

        let axum::Json(v) = super::sizes(axum::extract::State(st.clone())).await.ok().unwrap();
        let d: Vec<(String, u64)> = v["loft"]["categories"].as_array().unwrap().iter().map(|c| (c["key"].as_str().unwrap().to_string(), c["bytes"].as_u64().unwrap())).collect();
        let of = |k: &str| d.iter().find(|(key, _)| key == k).map(|(_, b)| *b).unwrap_or_else(|| panic!("no {k}: {d:?}"));
        let at = |rel: &str| size(&ws.join(rel));
        let others = size(&lofts.join("root-aaaaaaaa")) + size(&lofts.join("wt-bbbbbbbb"));
        assert_eq!(of("devices"), 4_000_000);
        assert_eq!(of("clones"), at("loft") + at("wt") + at("repos") - at("repos/.venv"), "a folder of repos is a clone's, but not its build output");
        assert_eq!(of("build"), at(".cargo-build") + at("repos/.venv"));
        assert_eq!(of("scratch"), at("scratch/589r2") + at("scratch/12"));
        assert_eq!(of("notes"), at("notes") + at("uploads"), "test output in notes/ is notes'");
        assert_eq!(of("transcripts"), 50_000, "the current session isn't Clean's to delete");
        assert_eq!(of("models"), size(&lofts.join("models")));
        assert_eq!(of("other_lofts"), others);
        assert_eq!(of("derived"), size(&entry));
        assert_eq!(of("loft_ci"), size(&checkout));
        assert!(d.iter().all(|(_, b)| *b > 0), "{d:?}");
        let sum: u64 = d.iter().map(|(_, b)| b).sum();
        assert_eq!(v["loft"]["total_bytes"].as_u64(), Some(sum), "the categories add up to the total");
        assert_eq!(d.len(), 10, "{d:?}");
        assert!(d.windows(2).all(|w| w[0].1 >= w[1].1), "biggest first: {d:?}");
        assert_eq!(v["loft_warn_bytes"].as_u64(), Some(30_000_000_000));
        assert!(v["measured_at"].is_string(), "{v}");
        assert_eq!(st.rt.lock().unwrap().loft_disk.as_ref().map(|d| d.total_bytes), Some(sum), "kept for Needs you");

        // Clean's rows, each with its category.
        let mut rows: Vec<(String, &str)> = preview_of(&st, None).await.into_iter().map(|i| (i.rel, i.category)).collect();
        rows.sort();
        let mut want = vec![
            (".cargo", ""),
            (".cargo-build", "build"),
            ("DerivedData/Loft-aaaaaaaaaaaaaaaaaaaaaaaaaaaa", "derived"),
            ("Kiln Dev (Loft)", "devices"),
            ("loft", "clones"),
            ("loft-ci/checkouts/kiln-0a1b2c3d", "loft_ci"),
            ("notes", "notes"),
            ("notes/run.log", "notes"),
            ("repos", "clones"),
            ("repos/.venv", "build"),
            ("root-aaaaaaaa", "other_lofts"),
            ("scratch/12", "scratch"),
            ("scratch/589r2", "scratch"),
            ("transcripts", "transcripts"),
            ("uploads", "notes"),
            ("wt", "clones"),
            ("wt-bbbbbbbb", "other_lofts"),
        ];
        want.sort();
        assert_eq!(rows.iter().map(|(r, c)| (r.as_str(), *c)).collect::<Vec<_>>(), want);
    }

    /// #859: a CI run's CI output is a row of Clean all with its size, in Loft CI's category, unticked while its ticket is
    /// open, and Delete removes it whatever it holds; Clean of one agent can't.
    #[tokio::test(flavor = "multi_thread")]
    async fn clean_and_settings_disk_list_a_ci_runs_output_with_its_size_and_delete_removes_it() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Kiln Dev");
        let folder = |id: &str| {
            let dir = crate::loft_ci::output_dir(&st, id);
            fs::create_dir_all(dir.join("app/.git")).unwrap();
            fs::write(dir.join("app/run"), vec![b'x'; 60_000]).unwrap();
            st.db.save_ci_run(id, "kiln", id, "passed", "", &serde_json::to_string(&crate::loft_ci::tests::line_run(id, "kiln", "passed")).unwrap()).unwrap();
            dir
        };
        let (left, open) = (folder("left"), folder("open"));
        let mut d: crate::db::Delivery = serde_json::from_value(serde_json::json!({ "repo": "octo/kiln", "project": "kiln", "spec": 400, "state": "running", "created_at": "" })).unwrap();
        let mut t = crate::db::DeliveryTicket::new(41, "Store", vec![], "review");
        t.loft_ci = "open".into();
        d.tickets = vec![t];
        st.db.save_delivery(&d).unwrap();

        let rows: Vec<Item> = preview_of(&st, None).await.into_iter().filter(|i| i.kind == "ci_output").collect();
        let shown: Vec<_> = rows.iter().map(|i| (i.rel.as_str(), i.name.as_str(), i.category, i.ticked, i.label.as_str(), i.blocked.as_str())).collect();
        assert_eq!(shown, [("loft-ci/outputs/left", "CI output of kiln", "loft_ci", true, "", ""), ("loft-ci/outputs/open", "CI output of kiln", "loft_ci", false, "CI run of #41, still open", "")]);
        assert!(rows.iter().all(|i| i.bytes >= 60_000 && i.agent.is_empty() && i.warning.is_empty()), "{rows:?}");
        // A green CI run is reused, so nothing builds them again.
        assert!(rows.iter().all(|i| i.note.ends_with(" built, kept for the reviewers. Once deleted, they build the app themselves.")), "{rows:?}");
        assert!(preview_of(&st, Some(&a.id)).await.iter().all(|i| i.kind != "ci_output"), "Clean all only");
        let axum::Json(v) = super::sizes(axum::extract::State(st.clone())).await.ok().unwrap();
        let ci = v["loft"]["categories"].as_array().unwrap().iter().find(|c| c["key"] == "loft_ci").unwrap()["bytes"].as_u64();
        assert_eq!(ci, Some(rows.iter().map(|i| i.bytes).sum()));

        let log = clean_paths(&st, Some(&a.id), vec![left.clone()]).await;
        assert_eq!((log.removed, log.skipped[0].reason.as_str()), (0, "not in this agent's workspace"));
        let log = clean_paths(&st, None, vec![left.clone(), open.clone()]).await;
        assert_eq!((log.removed, log.failed, log.skipped.len()), (2, 0, 0), "{log:?}");
        assert!(log.freed_bytes >= 120_000 && !left.exists() && !open.exists());
    }

    /// #869: with a folder of `loft-ci` a symlink, Clean all lists nothing of where it leads, and refuses to delete a folder
    /// there asked for by its path.
    #[tokio::test(flavor = "multi_thread")]
    async fn clean_neither_lists_nor_deletes_through_a_symlink_in_loft_ci() {
        for folder in ["checkouts", "outputs"] {
            for outside in [false, true] {
                let st = crate::tasks::tests::state();
                let target = if outside { crate::testdir::for_this_test("ci-clean") } else { st.settings.boot().projects_dir.clone() };
                fs::create_dir_all(target.join("kiln/.git")).unwrap();
                fs::write(target.join("kiln/unpushed"), "work").unwrap();
                let root = crate::loft_ci::root(&st);
                fs::create_dir_all(&root).unwrap();
                crate::sys::link(&target, &root.join(folder));

                let rows = preview_of(&st, None).await;
                assert!(rows.iter().all(|i| i.category != "loft_ci"), "{rows:?}");
                let log = clean_paths(&st, None, vec![root.join(folder).join("kiln")]).await;
                assert_eq!((log.removed, log.failed, log.freed_bytes), (0, 0, 0), "{log:?}");
                let skipped: Vec<_> = log.skipped.iter().map(|s| (s.rel.clone(), s.reason.clone())).collect();
                assert_eq!(skipped, [(format!("loft-ci/{folder}/kiln"), format!("kept: {} is a symlink", root.join(folder).display()))]);
                assert!(target.join("kiln/unpushed").exists() && target.join("kiln/.git").exists());
            }
        }
    }

    /// #726: off the Mac, Loft's total has no Simulator devices' nor DerivedData's category, and still adds up.
    #[tokio::test(flavor = "multi_thread")]
    async fn off_the_mac_the_total_has_no_simulator_devices_or_derived_data() {
        let mut st = crate::tasks::tests::state();
        let c = &st.cfg;
        st.cfg = std::sync::Arc::new(crate::state::Config { port: c.port, storage_dir: c.storage_dir.clone(), xcrun: c.xcrun.clone(), xcode: c.xcode.clone(), root: c.root.clone(), derived_data: None, simulator: false, transcripts: c.transcripts.clone(), lofts: c.lofts.clone() });
        let a = crate::tasks::tests::agent(&st, "Kiln Dev");
        every_category(&st, &a.id);
        let axum::Json(v) = super::sizes(axum::extract::State(st.clone())).await.ok().unwrap();
        let keys: Vec<&str> = v["loft"]["categories"].as_array().unwrap().iter().map(|c| c["key"].as_str().unwrap()).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(sorted, ["build", "clones", "loft_ci", "models", "notes", "other_lofts", "scratch", "transcripts"]);
        let sum: u64 = v["loft"]["categories"].as_array().unwrap().iter().map(|c| c["bytes"].as_u64().unwrap()).sum();
        assert_eq!(v["loft"]["total_bytes"].as_u64(), Some(sum));
    }

    /// #726 (Code Review): once Loft's total was measured, `GET /api/workspaces` answers with it at once, without
    /// building Clean's listing, and has it measured again in the background, one at a time.
    #[tokio::test(flavor = "multi_thread")]
    async fn workspaces_answers_with_the_last_total_and_measures_it_again_behind() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Kiln Dev");
        every_category(&st, &a.id);
        let kept = LoftDisk { total_bytes: 7, categories: vec![Category { key: "clones", bytes: 7 }] };
        st.rt.lock().unwrap().loft_disk = Some(kept.clone());

        let axum::Json(v) = super::sizes(axum::extract::State(st.clone())).await.ok().unwrap();
        assert_eq!(v["loft"]["total_bytes"].as_u64(), Some(7), "the last total, not one measured now: {v}");
        let mut measured = false;
        for _ in 0..600 {
            if st.rt.lock().unwrap().loft_disk.as_ref().is_some_and(|d| *d != kept) {
                measured = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(measured, "measured again in the background");
        assert!(st.rt.lock().unwrap().loft_disk.as_ref().unwrap().total_bytes > 7);
        for _ in 0..600 {
            if !st.rt.lock().unwrap().totaling {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!st.rt.lock().unwrap().totaling, "the slot is free once the measure ends");
    }

    /// #726 (Code Review): a measure that never ran (its runtime gone first) still frees the slot.
    #[test]
    fn a_background_measure_dropped_before_it_runs_frees_the_slot() {
        let st = crate::tasks::tests::state();
        st.rt.lock().unwrap().loft_disk = Some(LoftDisk::default());
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(total(&st));
        assert!(st.rt.lock().unwrap().totaling, "a measure was started");
        drop(rt);
        assert!(!st.rt.lock().unwrap().totaling, "and its slot freed with the task");
    }

    /// #726 (Code Review): right after a clean, `GET /api/workspaces` shows the total without what it removed, though
    /// the measure the clean started may not have ended.
    #[tokio::test(flavor = "multi_thread")]
    async fn after_a_clean_workspaces_shows_the_total_without_what_it_removed() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Kiln Dev");
        let ws = every_category(&st, &a.id);
        let axum::Json(v) = super::sizes(axum::extract::State(st.clone())).await.ok().unwrap();
        let before = v["loft"]["total_bytes"].as_u64().unwrap();

        let log = clean_paths(&st, Some(&a.id), vec![ws.join("scratch/589r2").canonical().unwrap()]).await;
        assert_eq!(log.removed, 1, "{:?}", log.lines);
        assert!(log.freed_bytes >= 7000, "{:?}", log.lines);
        let axum::Json(v) = super::sizes(axum::extract::State(st.clone())).await.ok().unwrap();
        assert_eq!(v["loft"]["total_bytes"].as_u64(), Some(before - log.freed_bytes), "{v}");
    }

    /// #726: a row below a workspace's top moves its bytes from its top-level row's category to its own, and one in
    /// the same category (test output in notes/) counts once; rows in no category count nowhere.
    #[test]
    fn a_row_below_the_top_counts_once() {
        let row = |rel: &str, kind: &'static str, bytes: u64, repos: bool| {
            let mut i = item("a", rel.into(), PathBuf::from("/nowhere").join(rel));
            (i.kind, i.bytes, i.holds_repos) = (kind, bytes, repos);
            i
        };
        let items = [row("repos", "folder", 100, true), row("repos/.venv", "build", 30, false), row("notes", "folder", 50, false), row("notes/run.log", "file", 20, false), row("misc", "folder", 70, false), row("misc/target", "build", 5, false)];
        let d = totals(&items, 1, false, false);
        let of = |k: &str| d.categories.iter().find(|c| c.key == k).unwrap().bytes;
        assert_eq!((of("clones"), of("build"), of("notes"), of("models")), (70, 35, 50, 1));
        assert_eq!(d.total_bytes, 156);
    }
}
