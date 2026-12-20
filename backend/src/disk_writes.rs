//! How much Loft and its agents write to disk (#1271), for the This Mac menu, Settings → Disk and a Needs you item.
//! Disk writes are what wear an SSD out: Loft once wrote 3.4 TB of SQLite temp files in two weeks (#1269), and
//! nothing showed it.
//!
//! macOS only. Once a minute it reads the kernel's counters, which never touch the disk: each process's bytes written
//! since it started (`proc_pid_rusage`), for Loft's own process and the processes in the agents' recorded sessions
//! (processes.rs), and the `Bytes (Write)` statistic of the block storage driver under Loft's data folder. A process's
//! share is the difference between two readings; one seen for the first time counts its whole total, so only a process
//! that starts and exits between two readings is missed. The first reading only sets the baseline.
//!
//! The history is a total per minute for the last 24 hours, in memory only: it starts over when Loft restarts.

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Local, TimeZone};
use serde_json::{Value, json};

use crate::state::AppState;

pub const INTERVAL: Duration = Duration::from_secs(60);
/// Loft's own writes in the last hour pass this many times its usual hourly rate for a warning...
const SPIKE_FACTOR: u64 = 10;
/// ...and at least this much: ten times a few MB is no news.
const SPIKE_FLOOR: u64 = 1_000_000_000;
/// The hours of history Loft's usual rate needs before a spike counts.
const USUAL_HOURS: i64 = 3;
/// A warning ends once the 24 h total is back under this share of the line (percent), so it doesn't come and go.
const CLEAR_PERCENT: u64 = 90;
/// The agents the breakdown names.
const TOP_AGENTS: usize = 5;

/// Who wrote: Loft's own process, or an agent's (by id).
#[derive(Debug, Clone, PartialEq)]
pub enum Owner {
    Loft,
    Agent(String),
}

/// One process's counter: its pid and start time (so a reused pid isn't taken for the same process), and the bytes
/// it wrote since it started.
#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: i32,
    pub start: u64,
    pub written: u64,
    pub owner: Owner,
}

/// One reading of the counters.
#[derive(Debug, Default)]
pub struct Reading {
    pub procs: Vec<Proc>,
    /// The whole disk's bytes written since it attached, when it can be read.
    pub disk: Option<u64>,
}

/// What was written in one minute.
#[derive(Debug)]
struct Minute {
    at: DateTime<Local>,
    loft: u64,
    disk: Option<u64>,
    agents: Vec<(String, u64)>,
}

/// Why the Needs you item shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spike {
    /// Loft and its agents wrote more than Settings → Disk's line in 24 h.
    Total,
    /// Loft's own process wrote more than ten times its usual hourly rate in the last hour.
    LoftRate,
}

#[derive(Default)]
pub struct Monitor {
    /// The last reading's counters, by (pid, start).
    last: HashMap<(i32, u64), u64>,
    last_disk: Option<u64>,
    /// When the baseline was read: the history starts there.
    since: Option<DateTime<Local>>,
    minutes: VecDeque<Minute>,
    /// The spike Needs you shows, until it falls back.
    pub spike: Option<Spike>,
}

/// The last 24 hours, or since the history started.
#[derive(Debug, PartialEq)]
pub struct Day {
    pub loft: u64,
    /// Every agent that wrote, most first.
    pub agents: Vec<(String, u64)>,
    pub disk: Option<u64>,
}

impl Day {
    pub fn agents_total(&self) -> u64 {
        self.agents.iter().map(|a| a.1).sum()
    }
}

impl Monitor {
    /// Adds a reading taken at `at`: the first one is the baseline.
    pub fn add(&mut self, at: DateTime<Local>, r: Reading) {
        let first = self.since.is_none();
        let (mut loft, mut agents) = (0, HashMap::<String, u64>::new());
        let mut last = HashMap::with_capacity(r.procs.len());
        for p in r.procs {
            let before = self.last.get(&(p.pid, p.start)).copied().unwrap_or(0);
            let wrote = p.written.saturating_sub(before);
            last.insert((p.pid, p.start), p.written);
            match p.owner {
                Owner::Loft => loft += wrote,
                Owner::Agent(id) if wrote > 0 => *agents.entry(id).or_default() += wrote,
                Owner::Agent(_) => {}
            }
        }
        let disk = r.disk.zip(self.last_disk).map(|(now, before)| now.saturating_sub(before));
        self.last = last;
        self.last_disk = r.disk;
        if first {
            self.since = Some(at);
            return;
        }
        let mut agents: Vec<_> = agents.into_iter().collect();
        agents.sort();
        self.minutes.push_back(Minute { at, loft, disk, agents });
        let cut = at - chrono::Duration::hours(24);
        while self.minutes.front().is_some_and(|m| m.at <= cut) {
            self.minutes.pop_front();
        }
    }

    /// When the last reading was taken.
    pub fn last_read(&self) -> Option<DateTime<Local>> {
        self.minutes.back().map(|m| m.at).or(self.since)
    }

    /// When the history starts: the first reading since Loft started.
    pub fn since(&self) -> Option<DateTime<Local>> {
        self.since
    }

    /// Loft's and its agents' writes since local midnight.
    pub fn today(&self, now: DateTime<Local>) -> (u64, u64) {
        let midnight = Local.from_local_datetime(&now.date_naive().and_hms_opt(0, 0, 0).unwrap()).earliest().unwrap_or(now);
        self.minutes.iter().filter(|m| m.at > midnight).fold((0, 0), |(l, a), m| (l + m.loft, a + m.agents.iter().map(|x| x.1).sum::<u64>()))
    }

    /// The last 24 hours.
    pub fn day(&self) -> Day {
        let (mut loft, mut agents, mut disk) = (0, HashMap::<&str, u64>::new(), None::<u64>);
        for m in &self.minutes {
            loft += m.loft;
            for (id, b) in &m.agents {
                *agents.entry(id).or_default() += b;
            }
            if let Some(d) = m.disk {
                disk = Some(disk.unwrap_or(0) + d);
            }
        }
        let mut agents: Vec<(String, u64)> = agents.into_iter().map(|(id, b)| (id.to_string(), b)).collect();
        agents.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Day { loft, agents, disk }
    }

    /// Loft's own writes in the hour before `now`, and its usual hourly rate before that: None until the history
    /// holds [`USUAL_HOURS`] before that hour.
    pub fn loft_hour(&self, now: DateTime<Local>) -> (u64, Option<u64>) {
        let hour_ago = now - chrono::Duration::hours(1);
        let last: u64 = self.minutes.iter().filter(|m| m.at > hour_ago).map(|m| m.loft).sum();
        let before: u64 = self.minutes.iter().filter(|m| m.at <= hour_ago).map(|m| m.loft).sum();
        let secs = self.since.map_or(0, |s| (hour_ago - s).num_seconds());
        let usual = (secs >= USUAL_HOURS * 3600).then(|| before * 3600 / secs as u64);
        (last, usual)
    }

    /// Updates the spike Needs you shows, with Settings → Disk's line (None: the warning is off). Returns true when a
    /// spike just ended, so a dismissed item can show for the next one.
    pub fn check(&mut self, now: DateTime<Local>, line: Option<u64>) -> bool {
        let was = self.spike.is_some();
        self.spike = line.and_then(|line| {
            let day = self.day();
            // Once on, it stays until back under 90 % of the line: near the line it would come and go.
            let line = if was { line * CLEAR_PERCENT / 100 } else { line };
            if day.loft + day.agents_total() > line {
                return Some(Spike::Total);
            }
            let (hour, usual) = self.loft_hour(now);
            usual.is_some_and(|u| hour > (u * SPIKE_FACTOR).max(SPIKE_FLOOR)).then_some(Spike::LoftRate)
        });
        was && self.spike.is_none()
    }
}

/// Settings → Disk's line in bytes, None when the warning is off.
pub fn line(s: &crate::settings::Settings) -> Option<u64> {
    (s.disk_writes_warn_gb > 0).then(|| s.disk_writes_warn_gb as u64 * 1_000_000_000)
}

/// The id and kind of the Needs you item.
pub const ITEM: &str = "disk_writes";

/// Reads the counters once a minute (macOS only: main.rs starts it there).
pub async fn sampler(state: AppState) {
    let mut tick = tokio::time::interval(INTERVAL);
    loop {
        tick.tick().await;
        let (storage, dir) = (state.cfg.storage_dir.clone(), state.settings.dir().to_path_buf());
        let Ok(reading) = tokio::task::spawn_blocking(move || counters::read(&storage, &dir)).await else { continue };
        record(&state, Local::now(), reading);
    }
}

/// Adds a reading to the history and updates the warning; once a spike ends, a dismissed item is forgotten, so the
/// next spike shows again.
pub fn record(state: &AppState, now: DateTime<Local>, reading: Reading) {
    let line = line(&state.settings.get());
    let ended = {
        let mut rt = state.rt.lock().unwrap();
        rt.disk_writes.add(now, reading);
        rt.disk_writes.check(now, line)
    };
    if ended {
        let _ = state.db.undismiss_needs_you(ITEM);
    }
}

/// Agent id -> name, for the breakdown and the item.
pub fn names(state: &AppState) -> HashMap<String, String> {
    state.db.list_agents().unwrap_or_default().into_iter().map(|a| (a.id, a.name)).collect()
}

/// `GET /api/disk-writes`: today's writes and the last 24 hours' breakdown; null where Loft doesn't read them (Linux,
/// Windows).
pub async fn get(State(state): State<AppState>) -> Json<Value> {
    if !cfg!(target_os = "macos") {
        return Json(Value::Null);
    }
    let names = names(&state);
    let rt = state.rt.lock().unwrap();
    let m = &rt.disk_writes;
    let (loft, agents) = m.today(Local::now());
    let day = m.day();
    let top: Vec<Value> = day.agents.iter().take(TOP_AGENTS).map(|(id, b)| json!({ "id": id, "name": names.get(id), "bytes": b })).collect();
    Json(json!({
        "since": m.since().map(|s| s.to_rfc3339()),
        "today": { "loft": loft, "agents": agents },
        "day": { "loft": day.loft, "agents": day.agents_total(), "top": top, "disk": day.disk },
    }))
}

#[cfg(target_os = "macos")]
mod counters {
    use std::collections::HashMap;
    use std::ffi::{CString, c_char, c_void};
    use std::path::Path;

    use super::{Owner, Proc, Reading};

    /// Loft's process and the processes in the agents' recorded sessions, and the disk under `data`.
    pub fn read(storage: &Path, data: &Path) -> Reading {
        Reading { procs: procs(&crate::processes::session_owners(storage)), disk: disk_written(data) }
    }

    fn procs(sessions: &HashMap<i32, String>) -> Vec<Proc> {
        let me = std::process::id() as i32;
        let n = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        if n <= 0 {
            return vec![];
        }
        let mut pids = vec![0i32; n as usize + 64];
        let bytes = (pids.len() * size_of::<i32>()) as i32;
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) }.max(0) as usize;
        pids[..n.min(pids.len())]
            .iter()
            .filter_map(|&pid| {
                let owner = if pid == me {
                    Owner::Loft
                } else {
                    Owner::Agent(sessions.get(&unsafe { libc::getsid(pid) })?.clone())
                };
                let mut ri: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
                let ok = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, (&raw mut ri).cast()) } == 0;
                ok.then_some(Proc { pid, start: ri.ri_proc_start_abstime, written: ri.ri_diskio_byteswritten, owner })
            })
            .collect()
    }

    type CFTypeRef = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFAllocatorDefault: CFTypeRef;
        fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const c_char, enc: u32) -> CFTypeRef;
        fn CFDictionaryGetValue(d: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn CFNumberGetValue(n: CFTypeRef, kind: isize, out: *mut c_void) -> bool;
        fn CFRelease(t: CFTypeRef);
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOBSDNameMatching(port: u32, options: u32, name: *const c_char) -> CFTypeRef;
        fn IOServiceGetMatchingService(port: u32, matching: CFTypeRef) -> u32;
        fn IORegistryEntryGetParentEntry(entry: u32, plane: *const c_char, parent: *mut u32) -> i32;
        fn IORegistryEntryCreateCFProperty(entry: u32, key: CFTypeRef, alloc: CFTypeRef, options: u32) -> CFTypeRef;
        fn IOObjectConformsTo(o: u32, class: *const c_char) -> bool;
        fn IOObjectRelease(o: u32) -> i32;
    }

    const UTF8: u32 = 0x0800_0100;
    const NUMBER_SINT64: isize = 4;

    fn cfstr(s: &str) -> CFTypeRef {
        let c = CString::new(s).unwrap();
        unsafe { CFStringCreateWithCString(kCFAllocatorDefault, c.as_ptr(), UTF8) }
    }

    /// The `Bytes (Write)` statistic of the block storage driver under the volume `path` is on: the first one above the
    /// volume (an APFS container keeps statistics of its own, without that one).
    pub fn disk_written(path: &Path) -> Option<u64> {
        let c = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut fs) } != 0 {
            return None;
        }
        let from = unsafe { std::ffi::CStr::from_ptr(fs.f_mntfromname.as_ptr()) }.to_str().ok()?;
        let bsd = CString::new(from.strip_prefix("/dev/")?).ok()?;
        unsafe {
            let matching = IOBSDNameMatching(0, 0, bsd.as_ptr());
            if matching.is_null() {
                return None;
            }
            // It takes `matching`.
            let media = IOServiceGetMatchingService(0, matching);
            if media == 0 {
                return None;
            }
            let mut entry = media;
            while !IOObjectConformsTo(entry, c"IOBlockStorageDriver".as_ptr()) {
                let mut parent = 0;
                let found = IORegistryEntryGetParentEntry(entry, c"IOService".as_ptr(), &mut parent) == 0;
                IOObjectRelease(entry);
                if !found {
                    return None;
                }
                entry = parent;
            }
            let key = cfstr("Statistics");
            let stats = IORegistryEntryCreateCFProperty(entry, key, kCFAllocatorDefault, 0);
            CFRelease(key);
            IOObjectRelease(entry);
            if stats.is_null() {
                return None;
            }
            let key = cfstr("Bytes (Write)");
            let n = CFDictionaryGetValue(stats, key);
            let mut v: i64 = -1;
            let ok = !n.is_null() && CFNumberGetValue(n, NUMBER_SINT64, (&raw mut v).cast());
            CFRelease(key);
            CFRelease(stats);
            (ok && v >= 0).then_some(v as u64)
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod counters {
    pub fn read(_: &std::path::Path, _: &std::path::Path) -> super::Reading {
        super::Reading::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;

    fn at(h: u32, m: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 20, h, m, 0).unwrap()
    }

    fn loft(written: u64) -> Proc {
        Proc { pid: 10, start: 1, written, owner: Owner::Loft }
    }

    fn agent(pid: i32, id: &str, written: u64) -> Proc {
        Proc { pid, start: 1, written, owner: Owner::Agent(id.into()) }
    }

    fn reading(procs: Vec<Proc>, disk: u64) -> Reading {
        Reading { procs, disk: Some(disk) }
    }

    #[test]
    fn counts_the_differences_after_the_baseline() {
        let mut m = Monitor::default();
        m.add(at(9, 0), reading(vec![loft(500), agent(20, "dev", 7_000)], 1_000_000));
        assert_eq!(m.day(), Day { loft: 0, agents: vec![], disk: None }, "the first reading is the baseline");
        // The dev's process wrote 3 000 more; a new QA process counts its whole total.
        m.add(at(9, 1), reading(vec![loft(800), agent(20, "dev", 10_000), agent(30, "qa", 4_000)], 1_050_000));
        m.add(at(9, 2), reading(vec![loft(900), agent(30, "qa", 4_500)], 1_060_000));
        assert_eq!(m.day(), Day { loft: 400, agents: vec![("qa".into(), 4_500), ("dev".into(), 3_000)], disk: Some(60_000) });
        assert_eq!(m.today(at(9, 3)), (400, 7_500));
    }

    #[test]
    fn a_reused_pid_is_another_process() {
        let mut m = Monitor::default();
        m.add(at(9, 0), reading(vec![agent(20, "dev", 9_000)], 0));
        m.add(at(9, 1), reading(vec![Proc { start: 2, ..agent(20, "dev", 1_000) }], 0));
        assert_eq!(m.day().agents, vec![("dev".into(), 1_000)]);
    }

    #[test]
    fn keeps_24_hours_and_today_starts_at_midnight() {
        let mut m = Monitor::default();
        let start = at(0, 0) - chrono::Duration::hours(2);
        m.add(start, reading(vec![loft(0)], 0));
        for h in 1..=30 {
            m.add(start + chrono::Duration::hours(h), reading(vec![loft(h as u64 * GB)], 0));
        }
        // Each hour wrote 1 GB; 24 of them are kept.
        assert_eq!(m.day().loft, 24 * GB);
        let now = start + chrono::Duration::hours(30);
        // 22:00 to 04:00: four hours ended after midnight (01:00 through 04:00) and the one at midnight itself doesn't count.
        assert_eq!(m.today(now).0, 4 * GB);
    }

    #[test]
    fn warns_past_the_line_once_and_ends_back_under_90_percent() {
        let mut m = Monitor::default();
        let line = Some(50 * GB);
        m.add(at(1, 0), reading(vec![agent(20, "dev", 0)], 0));
        m.add(at(2, 0), reading(vec![agent(20, "dev", 49 * GB)], 0));
        assert!(!m.check(at(2, 0), line) && m.spike.is_none());
        m.add(at(3, 0), reading(vec![agent(20, "dev", 51 * GB)], 0));
        assert!(!m.check(at(3, 0), line));
        assert_eq!(m.spike, Some(Spike::Total));
        // Off: nothing shows, whatever was written.
        let mut off = Monitor { spike: Some(Spike::Total), ..Default::default() };
        assert!(off.check(at(3, 0), None) && off.spike.is_none());
        // 24 h later the 49 GB hour drops out; 2 GB is under 45 GB, so it ends.
        m.add(at(3, 0) + chrono::Duration::hours(23), reading(vec![agent(20, "dev", 51 * GB)], 0));
        assert_eq!(m.day().agents_total(), 2 * GB);
        assert!(m.check(at(3, 0) + chrono::Duration::hours(23), line), "it says the spike ended");
        assert_eq!(m.spike, None);
    }

    #[test]
    fn stays_on_between_the_line_and_90_percent() {
        let mut m = Monitor::default();
        m.add(at(1, 0), reading(vec![agent(20, "dev", 0)], 0));
        m.add(at(2, 0), reading(vec![agent(20, "dev", 47 * GB)], 0));
        assert!(!m.check(at(2, 0), Some(50 * GB)));
        assert_eq!(m.spike, None, "under the line: no warning");
        m.spike = Some(Spike::Total);
        assert!(!m.check(at(2, 0), Some(50 * GB)));
        assert_eq!(m.spike, Some(Spike::Total), "47 GB is over 45 GB: an ongoing warning stays");
    }

    #[test]
    fn warns_when_loft_writes_ten_times_its_usual_hourly_rate() {
        let mut m = Monitor::default();
        let mut total = 0;
        m.add(at(1, 0), reading(vec![loft(0)], 0));
        // Four hours at 200 MB an hour.
        for h in 2..=5 {
            total += GB / 5;
            m.add(at(h, 0), reading(vec![loft(total)], 0));
        }
        assert!(!m.check(at(5, 0), Some(500 * GB)) && m.spike.is_none());
        // 1.9 GB in the next hour: under 10 × 200 MB.
        total += 19 * GB / 10;
        m.add(at(6, 0), reading(vec![loft(total)], 0));
        assert!(!m.check(at(6, 0), Some(500 * GB)) && m.spike.is_none());
        // 6 GB in an hour: past ten times the usual rate, now 540 MB an hour with the hour before, and past the 1 GB floor.
        total += 6 * GB;
        m.add(at(7, 0), reading(vec![loft(total)], 0));
        assert!(!m.check(at(7, 0), Some(500 * GB)));
        assert_eq!(m.spike, Some(Spike::LoftRate));
        // A quiet hour after it: it ends.
        m.add(at(8, 0), reading(vec![loft(total)], 0));
        assert!(m.check(at(8, 0), Some(500 * GB)));
    }

    #[test]
    fn a_rate_spike_needs_some_history_and_the_floor() {
        let mut m = Monitor::default();
        m.add(at(1, 0), reading(vec![loft(0)], 0));
        m.add(at(2, 0), reading(vec![loft(5 * GB)], 0));
        assert!(!m.check(at(2, 0), Some(500 * GB)) && m.spike.is_none(), "no usual rate yet");
        let mut small = Monitor::default();
        small.add(at(1, 0), reading(vec![loft(0)], 0));
        for h in 2..=5 {
            small.add(at(h, 0), reading(vec![loft((h as u64 - 1) * 1_000_000)], 0));
        }
        small.add(at(6, 0), reading(vec![loft(900_000_000)], 0));
        assert!(!small.check(at(6, 0), Some(500 * GB)) && small.spike.is_none(), "under the 1 GB floor");
    }

    /// On a Mac, the counters read real values: Loft's own process (this test) and the disk under this folder.
    #[cfg(target_os = "macos")]
    #[test]
    fn reads_this_process_and_the_disk() {
        let dir = crate::testdir::TempDir::new("disk-writes");
        let r = counters::read(&dir, &dir);
        assert!(r.procs.iter().any(|p| p.owner == Owner::Loft && p.pid == std::process::id() as i32), "{r:?}");
        let disk = r.disk.expect("the disk's bytes written");
        assert!(disk > 0);
        eprintln!("{} B written to the disk under {}", disk, dir.display());
    }
}
