//! User settings, edited on the Settings page and stored in `.loft/settings.json`.
//! Most apply immediately; `RESTART_FIELDS` take effect on the next start.

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Folder holding the user's git repos.
    pub projects_dir: PathBuf,
    /// Claude Code binary the agents run.
    pub claude_bin: String,
    /// Codex CLI binary the agents on the Codex harness run.
    pub codex_bin: String,
    /// SSH host other machines use for this one; `/code` through a proxy then opens VS Code Remote-SSH. Empty = off.
    pub ssh_host: String,
    /// Explicit GitHub token; empty falls back to `gh auth token`. Read from `settings.json` but never
    /// serialized, so no view or log can carry it: only `Store::save` writes it, through `OnDisk`.
    #[serde(skip_serializing)]
    pub github_token: String,
    /// Pull, rebuild and restart when the upstream branch moves (see updater.rs).
    pub auto_update: bool,
    /// The branch of origin auto-update follows. Empty: whatever branch the checkout tracks, as before. Saving
    /// another switches the checkout to it (see `updater::can_switch`).
    pub update_from: String,
    /// Show the Simulator tab in the web navbar. Off by default: only useful for iOS work on this Mac.
    pub show_simulator: bool,
    /// Session, week, RAM and temperature as meters in the web top bar; off (the default) puts them in its status menu.
    pub readings_in_bar: bool,
    /// Give every agent Loft's messaging rules (see `agents::MESSAGING_RULES`). On by default.
    pub messaging_rules: bool,
    /// GitHub publishing as Settings kept it before it moved to each project's Project settings (#467): read from
    /// `settings.json` and from older clients, but never written back, so it goes once
    /// `project_settings::migrate_github_settings` has handed it to the projects. The global switch for new Loft
    /// issues (`None`: never set, the older per-project `auto_publish` list then says).
    #[serde(skip_serializing)]
    pub auto_publish_all: Option<bool>,
    /// The per-project list from before the global switch.
    #[serde(skip_serializing)]
    pub auto_publish: Vec<String>,
    /// The per-project comment approval modes from before the global one.
    #[serde(skip_serializing)]
    pub comment_approval: std::collections::HashMap<String, String>,
    /// The comment approval mode for every project: `ask`, `own` or `all`; empty when never set.
    #[serde(skip_serializing)]
    pub comment_approval_default: String,
    pub push: Push,
    /// Where the daily backups go (see backup.rs). Empty: `Loft/backups` in the system's data folder
    /// (`~/Library/Application Support` on a Mac, `%APPDATA%` on Windows).
    pub backup_dir: String,
    /// Hours with no run after which an agent counts as idle: Loft then shuts its Simulator device down.
    pub idle_timeout_hours: u32,
    /// Days after which the sweep removes build output no file in has changed ([`crate::sweep`]); within
    /// [`BUILD_OUTPUT_DAYS`].
    pub build_output_days: u32,
    /// Days after which the sweep deletes a clone or worktree no file in has changed, when Check says it is safe
    /// ([`crate::sweep`]); within [`BUILD_OUTPUT_DAYS`].
    pub idle_clone_days: u32,
    /// Days after which the daily sweep deletes the transcripts of agents' sessions no file of has changed, never an
    /// agent's current session ([`crate::sessions`]); within [`BUILD_OUTPUT_DAYS`].
    pub transcript_days: u32,
    /// Megabytes an agent's `notes/` and `scratch/` take together past which Needs you warns ([`crate::sweep::measure_notes`]);
    /// within [`NOTES_WARN_MB`]. Nothing is removed for it.
    pub notes_warn_mb: u32,
    /// Gigabytes Loft's total on disk passes for a warning in Needs you ([`crate::sweep::measure_total`]); within
    /// [`LOFT_WARN_GB`]. Nothing is removed for it.
    pub loft_warn_gb: u32,
    /// Gigabytes written to the disk in a day, by every program, past which Needs you warns ([`crate::disk_writes`]);
    /// 0 turns the warning off, None is half the disk's size. Within [`DISK_WRITES_DAY_GB`]. (The `disk_writes_warn_gb`
    /// saved before #854 counted only Loft and its agents: it is ignored.)
    pub disk_writes_day_gb: Option<u32>,
    /// How many CI runs Loft CI runs at once on this machine, its CI slots (ADR 0012, [`crate::ci_queue`]): runs of
    /// different projects run together, each project one at a time. Within [`CI_SLOTS`]; a change applies at once.
    pub ci_slots: u32,
    /// When `ci_slots` last changed (RFC 3339): what Loft suggests of it counts from then ([`crate::ci_suggestion`]).
    /// [`Store::save`] keeps it, whatever a client sends.
    pub ci_slots_changed_at: Option<String>,
    /// Hosted, in an org: the highest risk of a colleague's hand-off that runs without asking ("none", "low",
    /// "medium" or "high"; org.rs). Riskier ones wait in Needs you.
    pub handoff_auto_approve: String,
    /// Windows and Linux: build Loft with voice (whisper.cpp, which needs CMake and LLVM). The user's choice, off until
    /// setup.sh or Settings turns it on; the build scripts read it (scripts/voice-feature.sh). A Mac ignores it.
    pub voice: bool,
    /// The file types (extensions, like `log`) the chat attaches besides images and videos ([`crate::uploads`]).
    pub upload_types: Vec<String>,
}

/// APNs push. Not secret: the key itself is a file only the user can read (see apns.rs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Push {
    /// The auth key's id (10 characters, shown next to the key in the Apple Developer portal).
    pub key_id: String,
    /// The Apple Developer team id.
    pub team_id: String,
    /// The app's bundle id, used as the APNs topic.
    pub bundle_id: String,
    /// The push relay's address (https), where its portal lives too. Empty: LOFT_RELAY_URL, else the official relay. Only
    /// `PUT /api/push` sets it. A `portal_url` saved by older versions is ignored.
    pub relay_url: String,
}

impl Default for Push {
    /// The team and bundle id start from LOFT_TEAM_ID and LOFT_BUNDLE_ID, as for the iOS build.
    fn default() -> Self {
        let env = |k: &str| std::env::var(k).map(|v| v.trim().to_string()).unwrap_or_default();
        Self { key_id: String::new(), team_id: env("LOFT_TEAM_ID"), bundle_id: env("LOFT_BUNDLE_ID"), relay_url: String::new() }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            projects_dir: dirs::home_dir().unwrap_or_default().join("projects"),
            claude_bin: "claude".into(),
            codex_bin: "codex".into(),
            ssh_host: String::new(),
            github_token: String::new(),
            auto_update: false,
            update_from: String::new(),
            show_simulator: false,
            readings_in_bar: false,
            auto_publish_all: None,
            messaging_rules: true,
            auto_publish: vec![],
            comment_approval: Default::default(),
            comment_approval_default: String::new(),
            push: Push::default(),
            backup_dir: String::new(),
            idle_timeout_hours: 4,
            build_output_days: 3,
            idle_clone_days: 7,
            transcript_days: 14,
            notes_warn_mb: 500,
            loft_warn_gb: 30,
            disk_writes_day_gb: None,
            ci_slots: 1,
            ci_slots_changed_at: None,
            handoff_auto_approve: "low".into(),
            voice: false,
            upload_types: crate::uploads::DEFAULT_FILE_TYPES.map(String::from).to_vec(),
        }
    }
}

/// What `settings.json` holds: the settings plus the token they leave out when serialized.
#[derive(Serialize)]
struct OnDisk<'a> {
    #[serde(flatten)]
    settings: &'a Settings,
    github_token: &'a str,
}

/// Whether `bin` names a file to run: a full path to one, or a bare name found in an absolute PATH folder or where
/// it is usually installed ([`crate::sys::find_tool`]; on Windows `claude` may be `claude.exe` or `claude.cmd`).
pub fn runnable(bin: &str) -> bool {
    crate::sys::find_tool(bin).is_some()
}

/// The days Settings → Disk accepts for `build_output_days`, `idle_clone_days` and `transcript_days`.
pub const BUILD_OUTPUT_DAYS: std::ops::RangeInclusive<u32> = 1..=365;

/// Why a value for `build_output_days` is refused: anything but a whole number in [`BUILD_OUTPUT_DAYS`].
pub fn build_output_days_refused(v: &serde_json::Value) -> Option<String> {
    days_refused("Build output days", v)
}

/// Why a value for `idle_clone_days` is refused, as for [`build_output_days_refused`].
pub fn idle_clone_days_refused(v: &serde_json::Value) -> Option<String> {
    days_refused("Idle clone days", v)
}

/// Why a value for `transcript_days` is refused, as for [`build_output_days_refused`].
pub fn transcript_days_refused(v: &serde_json::Value) -> Option<String> {
    days_refused("Transcript days", v)
}

/// The megabytes Settings → Disk accepts for `notes_warn_mb`: up to 1 TB.
pub const NOTES_WARN_MB: std::ops::RangeInclusive<u32> = 1..=1_000_000;

/// Why a value for `notes_warn_mb` is refused: anything but a whole number in [`NOTES_WARN_MB`].
pub fn notes_warn_mb_refused(v: &serde_json::Value) -> Option<String> {
    let ok = v.as_u64().and_then(|n| u32::try_from(n).ok()).is_some_and(|n| NOTES_WARN_MB.contains(&n));
    (!ok).then(|| format!("The notes/ + scratch/ warning must be a whole number of MB from {} to {}", NOTES_WARN_MB.start(), NOTES_WARN_MB.end()))
}

/// The gigabytes Settings → Disk accepts for `loft_warn_gb`: up to 100 TB.
pub const LOFT_WARN_GB: std::ops::RangeInclusive<u32> = 1..=100_000;

/// Why a value for `loft_warn_gb` is refused: anything but a whole number in [`LOFT_WARN_GB`].
pub fn loft_warn_gb_refused(v: &serde_json::Value) -> Option<String> {
    let ok = v.as_u64().and_then(|n| u32::try_from(n).ok()).is_some_and(|n| LOFT_WARN_GB.contains(&n));
    (!ok).then(|| format!("Loft's total warning must be a whole number of GB from {} to {}", LOFT_WARN_GB.start(), LOFT_WARN_GB.end()))
}

/// The gigabytes Settings → Disk accepts for `disk_writes_day_gb`: 0 (off) up to 100 TB.
pub const DISK_WRITES_DAY_GB: std::ops::RangeInclusive<u32> = 0..=100_000;

/// Why a value for `disk_writes_day_gb` is refused: anything but null (half the disk's size) or a whole number in
/// [`DISK_WRITES_DAY_GB`].
pub fn disk_writes_day_gb_refused(v: &serde_json::Value) -> Option<String> {
    let ok = v.is_null() || v.as_u64().and_then(|n| u32::try_from(n).ok()).is_some_and(|n| DISK_WRITES_DAY_GB.contains(&n));
    (!ok).then(|| format!("The disk writes warning must be a whole number of GB from {} (off) to {}", DISK_WRITES_DAY_GB.start(), DISK_WRITES_DAY_GB.end()))
}

/// The CI slots Settings accepts for `ci_slots`: at least 1.
pub const CI_SLOTS: std::ops::RangeInclusive<u32> = 1..=64;

/// Why a value for `ci_slots` is refused: anything but a whole number in [`CI_SLOTS`].
pub fn ci_slots_refused(v: &serde_json::Value) -> Option<String> {
    let ok = v.as_u64().and_then(|n| u32::try_from(n).ok()).is_some_and(|n| CI_SLOTS.contains(&n));
    (!ok).then(|| format!("CI slots must be a whole number from {} to {}: how many CI runs run at once on this machine", CI_SLOTS.start(), CI_SLOTS.end()))
}

fn days_refused(what: &str, v: &serde_json::Value) -> Option<String> {
    let ok = v.as_u64().and_then(|n| u32::try_from(n).ok()).is_some_and(|n| BUILD_OUTPUT_DAYS.contains(&n));
    (!ok).then(|| format!("{what} must be a whole number from {} to {}", BUILD_OUTPUT_DAYS.start(), BUILD_OUTPUT_DAYS.end()))
}

/// Settings read once at startup; changing them asks for a restart.
pub const RESTART_FIELDS: &[&str] = &["projects_dir"];

pub struct Store {
    path: PathBuf,
    current: RwLock<Settings>,
    /// What this process started with, to tell which saved changes still need a restart.
    boot: Settings,
}

impl Store {
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join("settings.json");
        owner_only(&path)?;
        let mut s: Settings = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e.into()),
        };
        // A hand-edited `ci_slots` out of range: with 0 Loft CI would never start a run, and every Settings save would
        // be refused for it.
        s.ci_slots = s.ci_slots.clamp(*CI_SLOTS.start(), *CI_SLOTS.end());
        Ok(Self { path, current: RwLock::new(s.clone()), boot: s })
    }

    pub fn get(&self) -> Settings {
        self.current.read().unwrap().clone()
    }

    /// Loft's data folder, which holds `settings.json` and the database.
    pub fn dir(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }

    /// Values in effect for restart-only fields.
    pub fn boot(&self) -> &Settings {
        &self.boot
    }

    pub fn save(&self, mut s: Settings) -> Result<()> {
        // A share would be reached over the network just to check it.
        let remote = |p: &str| crate::sys::remote_or_device(p.trim());
        if remote(&s.projects_dir.to_string_lossy()) || remote(&s.backup_dir) || remote(&s.claude_bin) || remote(&s.codex_bin) {
            bail!("Folders and the Claude and Codex commands must be on this computer, not a network share");
        }
        if !s.projects_dir.is_dir() {
            bail!("Projects folder {} doesn't exist", s.projects_dir.display());
        }
        if s.claude_bin.trim().is_empty() {
            bail!("Claude command can't be empty");
        }
        if s.codex_bin.trim().is_empty() {
            bail!("Codex command can't be empty");
        }
        let backups = Path::new(s.backup_dir.trim());
        if !s.backup_dir.trim().is_empty() && (!backups.is_absolute() || backups.components().any(|c| c == std::path::Component::ParentDir)) {
            bail!("Backups folder must be a full path, like /Volumes/Disk/Loft backups");
        }
        if s.idle_timeout_hours == 0 {
            bail!("Idle timeout must be at least 1 hour");
        }
        if let Some(why) = build_output_days_refused(&s.build_output_days.into()).or_else(|| idle_clone_days_refused(&s.idle_clone_days.into())).or_else(|| transcript_days_refused(&s.transcript_days.into())).or_else(|| notes_warn_mb_refused(&s.notes_warn_mb.into())).or_else(|| loft_warn_gb_refused(&s.loft_warn_gb.into())).or_else(|| ci_slots_refused(&s.ci_slots.into())) {
            bail!(why);
        }
        let before = self.get();
        s.ci_slots_changed_at = if s.ci_slots == before.ci_slots { before.ci_slots_changed_at } else { Some(crate::db::now()) };
        let tmp = self.path.with_extension("json.tmp");
        let _ = std::fs::remove_file(&tmp);
        // Owner-only from the first byte: it holds the GitHub token.
        let mut f = crate::owner_only::options().write(true).create_new(true).open(&tmp)?;
        std::io::Write::write_all(&mut f, serde_json::to_string_pretty(&OnDisk { settings: &s, github_token: &s.github_token })?.as_bytes())?;
        drop(f);
        std::fs::rename(&tmp, &self.path)?;
        owner_only(&self.path)?;
        *self.current.write().unwrap() = s;
        Ok(())
    }

    /// Restart-only fields whose saved value differs from the running one.
    pub fn pending_restart(&self) -> Vec<&'static str> {
        let s = self.current.read().unwrap();
        let mut pending = Vec::new();
        if s.projects_dir != self.boot.projects_dir {
            pending.push("projects_dir");
        }
        pending
    }
}

/// Loft's data folder, `.loft` in the checkout `root`: made owner-only before anything is written in it, so on Windows
/// what Loft then makes there (the database first) gets only the user's ACE. One made before (an older install, a
/// backup restored into it, a checkout outside the user's profile) gets the same, with everything already in it.
pub fn data_dir(root: &Path) -> Result<PathBuf> {
    let dir = root.join(".loft");
    crate::owner_only::create_dir(&dir, true).with_context(|| format!("can't create {}", dir.display()))?;
    crate::owner_only::tree(&dir).with_context(|| format!("couldn't make {} owner-only", dir.display()))?;
    Ok(dir)
}

/// `.loft` 0700 and `settings.json` (when there is one) 0600: it holds the GitHub token. At start, for
/// files made before, and on every save.
fn owner_only(settings: &Path) -> Result<()> {
    if let Some(dir) = settings.parent().filter(|d| d.is_dir()) {
        crate::owner_only::dir(dir)?;
    }
    if settings.exists() {
        crate::owner_only::file(settings)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn store(json: &str) -> Store {
        let dir = crate::testdir::for_this_test("settings");
        std::fs::create_dir_all(dir.join("projects")).unwrap();
        // Inside a JSON string: a Windows path's backslashes escaped.
        let json = json.replace("PROJECTS", &dir.join("projects").to_string_lossy().replace('\\', "\\\\"));
        std::fs::write(dir.join("settings.json"), json).unwrap();
        Store::load(&dir).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn settings_and_their_folder_are_owner_only_at_start_and_on_save() {
        use std::os::unix::fs::MetadataExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().mode() & 0o777;
        let dir = crate::testdir::for_this_test("settings");
        std::fs::create_dir_all(dir.join("projects")).unwrap();
        let file = dir.join("settings.json");
        std::fs::write(&file, format!(r#"{{ "projects_dir": {:?} }}"#, dir.join("projects"))).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let s = Store::load(&dir).unwrap();
        assert_eq!((mode(&dir), mode(&file)), (0o700, 0o600), "made before: tightened at start");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        s.save(s.get()).unwrap();
        assert_eq!(mode(&file), 0o600, "on save");
        // A first start, with no settings yet, and the first save.
        let fresh = crate::testdir::for_this_test("settings");
        std::fs::create_dir_all(&fresh).unwrap();
        let s = Store::load(&fresh).unwrap();
        let mut first = s.get();
        first.projects_dir = dir.join("projects");
        s.save(first).unwrap();
        assert_eq!((mode(&fresh), mode(&fresh.join("settings.json"))), (0o700, 0o600));
    }

    #[cfg(unix)]
    #[test]
    fn the_data_folder_and_the_database_are_owner_only_from_the_first_start() {
        use std::os::unix::fs::MetadataExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().mode() & 0o777;
        let root = crate::testdir::for_this_test("data_dir");
        std::fs::create_dir_all(&root).unwrap();
        let dir = data_dir(&root).unwrap();
        assert_eq!((dir.clone(), mode(&dir)), (root.join(".loft"), 0o700), "a first start");
        let _db = crate::db::Db::open(&dir.join("loft.db")).unwrap();
        for f in ["loft.db", "loft.db-wal", "loft.db-shm"] {
            assert_eq!(mode(&dir.join(f)), 0o600, "{f}");
        }
        // An existing install: the folder tightened again, the database on opening it.
        let old = crate::testdir::for_this_test("data_dir");
        std::fs::create_dir_all(old.join(".loft")).unwrap();
        std::fs::set_permissions(old.join(".loft"), std::fs::Permissions::from_mode(0o755)).unwrap();
        drop(crate::db::Db::open(&old.join(".loft/loft.db")).unwrap());
        std::fs::set_permissions(old.join(".loft/loft.db"), std::fs::Permissions::from_mode(0o644)).unwrap();
        let dir = data_dir(&old).unwrap();
        assert_eq!(mode(&dir), 0o700);
        let _db = crate::db::Db::open(&dir.join("loft.db")).unwrap();
        assert_eq!(mode(&dir.join("loft.db")), 0o600);
    }

    /// Windows: a folder's ACL doesn't reach the files already in it, so `.loft` must be owner-only before the database
    /// is made, and an existing one gets every file in it tightened.
    #[cfg(windows)]
    #[test]
    fn the_data_folder_and_the_database_are_owner_only_from_the_first_start() {
        use crate::owner_only::tests::{dacl, only_the_user};
        let root = crate::testdir::for_this_test("data_dir");
        std::fs::create_dir_all(&root).unwrap();
        let dir = data_dir(&root).unwrap();
        assert!(dacl(&dir).0 && only_the_user(&dir), "a first start: protected, the user's ACE only");
        let db = crate::db::Db::open(&dir.join("loft.db")).unwrap();
        for f in ["loft.db", "loft.db-wal", "loft.db-shm"] {
            assert!(only_the_user(&dir.join(f)), "{f}: {:?}", dacl(&dir.join(f)));
        }
        drop(db);

        // An existing install, or a backup restored before the first start: made with the parent's ACEs.
        let old = crate::testdir::for_this_test("data_dir");
        std::fs::create_dir_all(old.join(".loft/before-restore")).unwrap();
        for f in ["loft.db", "loft.db-wal", "loft.db-shm", "settings.json", "service.env", "before-restore/loft.db"] {
            std::fs::write(old.join(".loft").join(f), "x").unwrap();
        }
        assert!(!only_the_user(&old.join(".loft/service.env")), "the parent's ACEs reach a file made in a plain folder");
        let dir = data_dir(&old).unwrap();
        assert!(dacl(&dir).0 && only_the_user(&dir));
        for f in ["loft.db", "loft.db-wal", "loft.db-shm", "settings.json", "service.env", "before-restore", "before-restore/loft.db"] {
            let p = dir.join(f);
            assert!(dacl(&p).0 && only_the_user(&p), "{f}: {:?}", dacl(&p));
        }
    }

    #[test]
    fn the_github_token_is_written_to_settings_json_and_never_serialized_otherwise() {
        let s = store(r#"{ "projects_dir": "PROJECTS", "github_token": "ghp_saved" }"#);
        assert_eq!(s.get().github_token, "ghp_saved", "read back from disk");
        assert!(!serde_json::to_string(&s.get()).unwrap().contains("ghp_saved"));
        assert!(serde_json::to_value(s.get()).unwrap().get("github_token").is_none());
        let mut next = s.get();
        next.github_token = "ghp_new".into();
        s.save(next).unwrap();
        let on_disk: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&s.path).unwrap()).unwrap();
        assert_eq!(on_disk["github_token"], "ghp_new");
        assert_eq!(Store::load(s.dir()).unwrap().get().github_token, "ghp_new", "survives a restart");
    }

    #[cfg(unix)]
    #[test]
    fn a_runnable_claude_command_is_a_full_path_to_a_file_or_a_name_on_path() {
        let dir = crate::testdir::for_this_test("settings");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(runnable("/bin/sh"));
        assert!(runnable("sh"), "on PATH");
        assert!(!runnable("/nonexistent/claude"));
        assert!(!runnable(&dir.to_string_lossy()), "a folder");
        assert!(!runnable("bin/sh"), "relative");
        assert!(!runnable("./sh"));
        assert!(!runnable("no-such-command-anywhere"));
        assert!(!runnable(""));
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_claude_command_may_leave_out_its_extension() {
        let dir = crate::testdir::for_this_test("settings-windows");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("claude.cmd"), "@echo off\r\n").unwrap();
        assert!(runnable(&dir.join("claude").to_string_lossy()));
        assert!(runnable(&dir.join("claude.cmd").to_string_lossy()));
        assert!(!runnable(&dir.join("codex").to_string_lossy()));
        assert!(runnable("cmd"), "cmd.exe, on PATH");
        assert!(!runnable(r"bin\claude"), "relative");
    }

    #[test]
    fn the_readings_go_in_the_menu_until_the_user_puts_them_in_the_bar() {
        let s = store(r#"{ "projects_dir": "PROJECTS" }"#);
        assert!(!s.get().readings_in_bar, "settings saved before it");
        let mut bar = s.get();
        bar.readings_in_bar = true;
        s.save(bar).unwrap();
        assert!(s.get().readings_in_bar);
    }

    #[test]
    fn a_show_live_view_saved_before_it_went_is_ignored_and_dropped_on_the_next_save() {
        let s = store(r#"{ "projects_dir": "PROJECTS", "show_live_view": true }"#);
        s.save(s.get()).unwrap();
        assert!(!std::fs::read_to_string(&s.path).unwrap().contains("show_live_view"));
    }

    #[test]
    fn the_idle_timeout_defaults_to_4_hours_and_is_at_least_1() {
        let s = store(r#"{ "projects_dir": "PROJECTS" }"#);
        assert_eq!(s.get().idle_timeout_hours, 4, "settings saved before it");
        let mut zero = s.get();
        zero.idle_timeout_hours = 0;
        assert!(s.save(zero).is_err());
    }

    #[test]
    fn build_output_days_default_to_3_and_take_only_whole_numbers_from_1_to_365() {
        let s = store(r#"{ "projects_dir": "PROJECTS" }"#);
        assert_eq!(s.get().build_output_days, 3, "settings saved before it");
        for bad in [0, 366] {
            let mut b = s.get();
            b.build_output_days = bad;
            assert_eq!(s.save(b).unwrap_err().to_string(), "Build output days must be a whole number from 1 to 365", "{bad}");
        }
        let mut one = s.get();
        one.build_output_days = 1;
        s.save(one).unwrap();
        assert_eq!(s.get().build_output_days, 1);
        for bad in [serde_json::json!(1.5), serde_json::json!(-2), serde_json::json!("3"), serde_json::Value::Null, serde_json::json!(4_294_967_297u64)] {
            assert!(build_output_days_refused(&bad).is_some(), "{bad}");
        }
        assert!(build_output_days_refused(&serde_json::json!(365)).is_none());
    }

    #[test]
    fn idle_clone_days_default_to_7_and_take_only_whole_numbers_from_1_to_365() {
        let s = store(r#"{ "projects_dir": "PROJECTS" }"#);
        assert_eq!(s.get().idle_clone_days, 7, "settings saved before it");
        for bad in [0, 366] {
            let mut b = s.get();
            b.idle_clone_days = bad;
            assert_eq!(s.save(b).unwrap_err().to_string(), "Idle clone days must be a whole number from 1 to 365", "{bad}");
        }
        let mut two = s.get();
        two.idle_clone_days = 2;
        s.save(two).unwrap();
        assert_eq!(s.get().idle_clone_days, 2);
        assert!(idle_clone_days_refused(&serde_json::json!(1.5)).is_some());
    }

    /// #724: the transcripts' days.
    #[test]
    fn transcript_days_default_to_14_and_take_only_whole_numbers_from_1_to_365() {
        let s = store(r#"{ "projects_dir": "PROJECTS" }"#);
        assert_eq!(s.get().transcript_days, 14, "settings saved before it");
        for bad in [0, 366] {
            let mut b = s.get();
            b.transcript_days = bad;
            assert_eq!(s.save(b).unwrap_err().to_string(), "Transcript days must be a whole number from 1 to 365", "{bad}");
        }
        let mut two = s.get();
        two.transcript_days = 2;
        s.save(two).unwrap();
        assert_eq!(s.get().transcript_days, 2);
        assert!(transcript_days_refused(&serde_json::json!(1.5)).is_some());
    }

    #[test]
    fn the_notes_warning_defaults_to_500_mb_and_takes_only_whole_numbers_from_1_to_1000000() {
        let s = store(r#"{ "projects_dir": "PROJECTS" }"#);
        assert_eq!(s.get().notes_warn_mb, 500, "settings saved before it");
        for bad in [0, 1_000_001] {
            let mut b = s.get();
            b.notes_warn_mb = bad;
            assert_eq!(s.save(b).unwrap_err().to_string(), "The notes/ + scratch/ warning must be a whole number of MB from 1 to 1000000", "{bad}");
        }
        let mut two = s.get();
        two.notes_warn_mb = 2000;
        s.save(two).unwrap();
        assert_eq!(s.get().notes_warn_mb, 2000);
        assert!(notes_warn_mb_refused(&serde_json::json!(1.5)).is_some());
        assert!(notes_warn_mb_refused(&serde_json::json!("500")).is_some());
    }

    /// #726: Settings → Disk's warning on Loft's total.
    #[test]
    fn the_total_warning_defaults_to_30_gb_and_takes_only_whole_numbers_from_1_to_100000() {
        let s = store(r#"{ "projects_dir": "PROJECTS" }"#);
        assert_eq!(s.get().loft_warn_gb, 30, "settings saved before it");
        for bad in [0, 100_001] {
            let mut b = s.get();
            b.loft_warn_gb = bad;
            assert_eq!(s.save(b).unwrap_err().to_string(), "Loft's total warning must be a whole number of GB from 1 to 100000", "{bad}");
        }
        let mut two = s.get();
        two.loft_warn_gb = 45;
        s.save(two).unwrap();
        assert_eq!(s.get().loft_warn_gb, 45);
        assert!(loft_warn_gb_refused(&serde_json::json!(1.5)).is_some());
        assert!(loft_warn_gb_refused(&serde_json::json!("30")).is_some());
    }

    /// #831: Loft CI's CI slots.
    #[test]
    fn ci_slots_default_to_1_and_take_only_whole_numbers_from_1_to_64() {
        let s = store(r#"{ "projects_dir": "PROJECTS" }"#);
        assert_eq!(s.get().ci_slots, 1, "settings saved before it");
        for bad in [0, 65] {
            let mut b = s.get();
            b.ci_slots = bad;
            assert_eq!(s.save(b).unwrap_err().to_string(), "CI slots must be a whole number from 1 to 64: how many CI runs run at once on this machine", "{bad}");
        }
        let mut two = s.get();
        two.ci_slots = 2;
        s.save(two).unwrap();
        assert_eq!(s.get().ci_slots, 2);
        for bad in [serde_json::json!(-1), serde_json::json!(1.5), serde_json::json!("2")] {
            assert!(ci_slots_refused(&bad).is_some(), "{bad}");
        }
    }

    /// #831 QA r1: a settings.json edited by hand to a number of CI slots Settings refuses.
    #[test]
    fn ci_slots_read_out_of_range_are_brought_back_from_1_to_64_and_other_settings_still_save() {
        for (read, kept) in [(0, 1), (65, 64), (1000, 64)] {
            let s = store(&format!(r#"{{ "projects_dir": "PROJECTS", "ci_slots": {read} }}"#));
            assert_eq!(s.get().ci_slots, kept, "{read}");
            let mut other = s.get();
            other.idle_timeout_hours = 5;
            s.save(other).unwrap();
            assert_eq!((s.get().idle_timeout_hours, s.get().ci_slots), (5, kept), "{read}");
        }
    }

    #[test]
    fn the_github_publishing_settings_had_is_read_but_never_written_back() {
        let s = store(r#"{ "projects_dir": "PROJECTS", "auto_publish_all": true, "auto_publish": ["a"], "comment_approval": { "a": "all" }, "comment_approval_default": "own" }"#);
        let got = s.get();
        assert_eq!((got.auto_publish_all, got.comment_approval_default.as_str(), got.comment_approval.len()), (Some(true), "own", 1), "read for the migration");
        s.save(got).unwrap();
        let file = std::fs::read_to_string(&s.path).unwrap();
        for key in ["auto_publish", "comment_approval"] {
            assert!(!file.contains(key), "{key} isn't written back: {file}");
        }
        let fresh = s.get();
        assert_eq!(fresh.auto_publish_all, Some(true), "the running settings keep it until the migration clears it");
    }
}

