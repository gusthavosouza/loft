//! What a CI run uses of the machine, and how long it waited and why (ADR 0012): the numbers behind the CI slots Loft
//! suggests and a project's Loft CI history. They stay in the Loft that measured them, in the run's record.
//!
//! While a run's commands run, a [`Meter`] reads every second the CPU time and the memory of all the run's processes,
//! and the machine's free memory. On macOS and Linux those processes are the ones in its commands' process groups, what
//! they started, and what left both: a service in a session of its own (`pg_ctl start`), told by what it inherited, the
//! run's logs folder open as [`MARK_FD`] or the [`MARK`] in its environment, or by its working folder, the run's
//! checkout. One of them isn't enough: a service that sets its process title (redis) writes over its environment, macOS
//! hides that of its own programs, and some close every file they inherit. On Windows they are the ones in its commands'
//! jobs, which nothing leaves.
//!
//! [`Waits`] adds up how long each run waited for each reason, as the queue moves, and how busy the machine's CPU was
//! while it waited for a CI slot.
//!
//! Nothing here fails a run: what can't be read is absent. Everything read goes through [`Probe`], so tests say what the
//! machine reads.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::ci_queue::Wait;

/// The environment variable that marks a CI run's processes: the run's id.
pub const MARK: &str = "LOFT_CI_RUN";

/// The file descriptor that marks a CI run's processes too: the run's logs folder, open to read. A number no shell gives
/// by itself nor scripts use by habit, under the 256 files macOS lets a process open.
#[cfg(unix)]
pub const MARK_FD: i32 = 187;

/// How often a run's processes are read, once it ran for a moment: sooner at first ([`FIRST`], then twice as long each
/// time), so a short run is measured too.
const EVERY: Duration = Duration::from_secs(1);
const FIRST: Duration = Duration::from_millis(100);

/// How long a run waits for a reading that hangs before it goes on without it.
#[cfg(not(test))]
const PATIENCE: Duration = Duration::from_secs(5);
#[cfg(test)]
const PATIENCE: Duration = Duration::from_secs(1);

/// What a CI run used of the machine, over all its attempts. Shares are of the whole machine, from 0 to 1. Each is absent
/// when Loft couldn't read it, or the run was too short to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    /// The CPU its processes used: 95% of the time, at most this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_p95: Option<f64>,
    /// The CPU its processes used, on average.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_avg: Option<f64>,
    /// The most memory its processes used at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_mem_bytes: Option<u64>,
    /// The least memory the machine had free while it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_free_mem_bytes: Option<u64>,
    /// The same while other CI runs ran with it. Absent when none did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<Beside>,
}

/// The least memory the machine had free with CI runs at once, and how many ran then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beside {
    pub min_free_mem_bytes: u64,
    pub runs: usize,
}

/// How long a CI run waited in the queue for each reason ([`Wait`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Waited {
    pub slot_ms: u64,
    pub project_ms: u64,
    pub lock_ms: u64,
    /// For a run that runs again alone, or to run again alone itself.
    pub alone_ms: u64,
    /// How busy the machine's CPU was while it waited for a CI slot, from 0 to 1. Absent when it waited for none, or
    /// Loft couldn't read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_cpu: Option<f64>,
}

/// The machine's CPU time since it started, in any unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ticks {
    pub busy: u64,
    pub total: u64,
}

/// What a CI run's processes use: the CPU time they used so far, those that ended too, and the memory they use now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub cpu: Duration,
    pub memory: u64,
}

/// What Loft reads of the machine to measure CI runs: [`Machine`], or a test's own.
pub trait Probe: Send + Sync {
    /// The time, from any fixed moment.
    fn now(&self) -> Duration;
    fn cores(&self) -> usize;
    fn cpu(&self) -> Option<Ticks>;
    fn free_memory(&self) -> Option<u64>;
    fn total_memory(&self) -> Option<u64>;
    fn usage(&self, run: &mut Owned) -> Option<Reading>;
}

/// This machine.
pub struct Machine;

impl Probe for Machine {
    fn now(&self) -> Duration {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed()
    }

    fn cores(&self) -> usize {
        std::thread::available_parallelism().map_or(1, |n| n.get())
    }

    fn cpu(&self) -> Option<Ticks> {
        os::cpu()
    }

    fn free_memory(&self) -> Option<u64> {
        os::free_memory()
    }

    fn total_memory(&self) -> Option<u64> {
        os::total_memory()
    }

    fn usage(&self, run: &mut Owned) -> Option<Reading> {
        os::usage(run)
    }
}

/// A command of a CI run, as its processes are found: its process group.
#[cfg(unix)]
pub type Command = i32;
/// A command of a CI run, as its processes are found: its job.
#[cfg(windows)]
pub type Command = crate::job::Gauge;

/// The commands of a CI run's attempt whose processes count, as they start.
pub type Commands = Arc<Mutex<Vec<Command>>>;

/// The processes of a CI run, over all its attempts: a service one attempt left running is still the run's in the next.
pub struct Owned {
    /// The run's id.
    #[cfg_attr(windows, allow(dead_code))]
    pub run: String,
    /// The checkout it runs in.
    #[cfg_attr(windows, allow(dead_code))]
    dir: PathBuf,
    /// Its logs folder, which [`MARK_FD`] is.
    #[cfg_attr(windows, allow(dead_code))]
    logs: PathBuf,
    commands: Commands,
    seen: os::Seen,
}

impl Owned {
    pub fn new(run: &str, dir: PathBuf, logs: PathBuf) -> Self {
        Owned { run: run.to_string(), dir, logs, commands: Default::default(), seen: Default::default() }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Three decimals say enough of a share.
fn share(x: f64) -> f64 {
    (x.clamp(0.0, 1.0) * 1000.0).round() / 1000.0
}

/// What a run's readings add up to, over its attempts.
#[derive(Default)]
pub struct Tally {
    /// The last reading that worked, or this attempt's start: when, and the CPU time the run had used until then.
    last: Option<(Duration, Duration)>,
    /// How much of the machine's CPU the run used between two readings, and how long that was.
    shares: Vec<(Duration, f64)>,
    /// The CPU time used, and the time it was measured for, on all cores.
    cpu: Duration,
    over: Duration,
    peak: Option<u64>,
    free: Option<u64>,
    beside: Option<Beside>,
}

impl Tally {
    /// An attempt starts at `now`, its processes read just before its first command: what a service the attempt before
    /// left running used until then isn't this one's.
    fn begin(&mut self, now: Duration, reading: Option<Reading>, free: Option<u64>) {
        let used = reading.map(|r| r.cpu).or(self.last.map(|(_, cpu)| cpu));
        self.last = Some((now, used.unwrap_or_default()));
        self.free = [self.free, free].into_iter().flatten().min();
    }

    fn add(&mut self, now: Duration, cores: usize, reading: Option<Reading>, free: Option<u64>) {
        self.free = [self.free, free].into_iter().flatten().min();
        let Some(r) = reading else { return };
        if r.memory > 0 {
            self.peak = self.peak.max(Some(r.memory));
        }
        let (at, before) = self.last.unwrap_or((now, r.cpu));
        let (took, used) = (now.saturating_sub(at), r.cpu.saturating_sub(before));
        if took.is_zero() {
            return;
        }
        let all = took * cores.max(1) as u32;
        self.shares.push((took, used.as_secs_f64() / all.as_secs_f64()));
        self.cpu += used;
        self.over += all;
        self.last = Some((now, r.cpu));
    }

    /// `free` memory was read while `runs` CI runs ran, this one among them.
    fn together(&mut self, free: Option<u64>, runs: usize) {
        if let Some(free) = free.filter(|free| runs > 1 && self.beside.as_ref().is_none_or(|b| *free < b.min_free_mem_bytes)) {
            self.beside = Some(Beside { min_free_mem_bytes: free, runs });
        }
    }

    /// The run's measures: None when nothing could be read. With no process of the run ever seen, its CPU isn't known
    /// either.
    pub fn usage(&self) -> Option<Usage> {
        let seen = self.peak.is_some() && !self.over.is_zero();
        // A reading taken early says little: it counts only for a run with no other.
        let whole = self.shares.iter().any(|(took, _)| *took >= EVERY / 2);
        let mut shares: Vec<f64> = self.shares.iter().filter(|(took, _)| !whole || *took >= EVERY / 2).map(|(_, s)| *s).collect();
        shares.sort_by(f64::total_cmp);
        let p95 = shares.get((shares.len() * 95).div_ceil(100).saturating_sub(1)).copied();
        let usage = Usage {
            cpu_p95: p95.filter(|_| seen).map(share),
            cpu_avg: seen.then(|| share(self.cpu.as_secs_f64() / self.over.as_secs_f64())),
            peak_mem_bytes: self.peak,
            min_free_mem_bytes: self.free,
            beside: self.beside.clone(),
        };
        (usage != Usage::default()).then_some(usage)
    }
}

/// Reads what a CI run uses while the commands of each of its attempts run, into its [`Tally`]. Dropped, it stops.
pub struct Meter {
    probe: Arc<dyn Probe>,
    /// How many CI runs run now.
    running: Arc<dyn Fn() -> usize + Send + Sync>,
    tally: Arc<Mutex<Tally>>,
    commands: Commands,
    /// The run's processes, while no attempt is read. None once a reading panicked or hung: which are the run's is lost
    /// with it, so its next attempt isn't measured.
    run: Option<Owned>,
    reading: Option<(tokio::sync::oneshot::Sender<()>, tokio::task::JoinHandle<Option<Owned>>)>,
}

impl Meter {
    pub fn new(probe: Arc<dyn Probe>, run: Owned, running: Arc<dyn Fn() -> usize + Send + Sync>) -> Meter {
        Meter { probe, running, tally: Default::default(), commands: run.commands.clone(), run: Some(run), reading: None }
    }

    /// Starts reading an attempt, the first time before it returns: a process running then isn't the run's, but for
    /// what its attempt before left. The attempt's commands go in what it returns, as they start.
    pub async fn start(&mut self) -> Commands {
        // The attempt before ended its commands' groups: their numbers may be another program's by now.
        lock(&self.commands).clear();
        let Some(mut run) = self.run.take() else { return self.commands.clone() };
        let (stop, mut stopped) = tokio::sync::oneshot::channel();
        let (ready, first) = tokio::sync::oneshot::channel();
        let (probe, tally, running) = (self.probe.clone(), self.tally.clone(), self.running.clone());
        let task = tokio::spawn(async move {
            let (mut ready, mut last, mut every) = (Some(ready), false, FIRST);
            loop {
                let (p, t, running, begins) = (probe.clone(), tally.clone(), running.clone(), ready.is_some());
                let read = tokio::task::spawn_blocking(move || {
                    let reading = p.usage(&mut run);
                    let (now, free, runs) = (p.now(), p.free_memory(), running());
                    let mut t = lock(&t);
                    if begins {
                        t.begin(now, reading, free);
                    } else {
                        t.add(now, p.cores(), reading, free);
                    }
                    t.together(free, runs);
                    drop(t);
                    run
                });
                run = match read.await {
                    Ok(run) => run,
                    Err(e) => {
                        tracing::warn!("stopped measuring a CI run: {e}");
                        return None;
                    }
                };
                if let Some(ready) = ready.take() {
                    let _ = ready.send(());
                }
                if last {
                    return Some(run);
                }
                tokio::select! {
                    _ = &mut stopped => last = true,
                    _ = tokio::time::sleep(every) => every = (every * 2).min(EVERY),
                }
            }
        });
        let _ = tokio::time::timeout(PATIENCE, first).await;
        self.reading = Some((stop, task));
        self.commands.clone()
    }

    /// Reads the attempt one last time, and stops.
    pub async fn stop(&mut self) {
        let Some((stop, task)) = self.reading.take() else { return };
        let _ = stop.send(());
        self.run = tokio::time::timeout(PATIENCE, task).await.ok().and_then(Result::ok).flatten();
    }

    /// What the run used so far.
    pub fn usage(&self) -> Option<Usage> {
        lock(&self.tally).usage()
    }
}

/// How long each CI run in the queue waited so far, for each reason.
#[derive(Default)]
pub struct Waits(HashMap<String, Waiting>);

#[derive(Clone, Default)]
struct Waiting {
    slot: Duration,
    project: Duration,
    lock: Duration,
    alone: Duration,
    /// The machine's CPU time over the waits for a CI slot.
    busy: u64,
    total: u64,
    /// Why it waits now, since when, and the machine's CPU time then.
    now: Option<(Wait, Duration, Option<Ticks>)>,
}

impl Waiting {
    fn end(&mut self, now: Duration, cpu: Option<Ticks>) {
        let Some((why, since, before)) = self.now.take() else { return };
        let took = now.saturating_sub(since);
        match why {
            Wait::Slot => {
                self.slot += took;
                if let (Some(a), Some(b)) = (before, cpu) {
                    self.busy += b.busy.saturating_sub(a.busy);
                    self.total += b.total.saturating_sub(a.total);
                }
            }
            Wait::Project => self.project += took,
            Wait::Lock(_) => self.lock += took,
            Wait::Alone => self.alone += took,
            // Not measured. Loft usually restarts and the run is asked for again; one goes on after waiting so only when
            // the restart failed, was called off (automatic updates turned off) or an agent started running first.
            Wait::Update => {}
        }
    }
}

impl Waits {
    /// The queue moved: `starts` start, and each of `waits` waits, for that reason from now on.
    pub fn moved(&mut self, starts: &[String], waits: &[(String, Wait)], now: Duration, cpu: Option<Ticks>) {
        for id in starts {
            self.0.entry(id.clone()).or_default().end(now, cpu);
        }
        for (id, why) in waits {
            let w = self.0.entry(id.clone()).or_default();
            if w.now.as_ref().is_none_or(|(before, ..)| before.kind() != why.kind()) {
                w.end(now, cpu);
                w.now = Some((why.clone(), now, cpu));
            }
        }
    }

    /// How long run `id` waited until now. None for one the queue doesn't have.
    pub fn of(&self, id: &str, now: Duration, cpu: Option<Ticks>) -> Option<Waited> {
        let mut w = self.0.get(id)?.clone();
        w.end(now, cpu);
        let ms = |d: Duration| d.as_millis() as u64;
        Some(Waited {
            slot_ms: ms(w.slot),
            project_ms: ms(w.project),
            lock_ms: ms(w.lock),
            alone_ms: ms(w.alone),
            slot_cpu: (w.total > 0).then(|| share(w.busy as f64 / w.total as f64)),
        })
    }

    /// Run `id` left the queue.
    pub fn forget(&mut self, id: &str) {
        self.0.remove(id);
    }
}

#[cfg(unix)]
mod os {
    use std::collections::{HashMap, HashSet};
    use std::os::unix::fs::MetadataExt;
    use std::time::Duration;

    use super::{MARK, MARK_FD, Owned, Reading, lock};

    pub use sys::{cpu, free_memory, total_memory};

    /// A process, as the system lists it.
    #[derive(Clone, Debug)]
    pub struct Proc {
        pub pid: i32,
        pub ppid: i32,
        pub pgid: i32,
        /// When it started, which tells it from another one given the same PID later.
        pub start: u64,
    }

    /// The run's processes the last time Loft looked.
    #[derive(Default)]
    pub struct Seen {
        /// By PID and start: its parent then, and the CPU time it and the children it waited for had used.
        mine: HashMap<(i32, u64), (i32, Duration)>,
        /// The processes that aren't the run's, each looked at once. None before the first look.
        others: Option<HashSet<(i32, u64)>>,
        /// The CPU time of those that ended with no process of the run left to wait for them.
        gone: Duration,
        /// The most CPU time the run was seen to have used.
        cpu: Duration,
    }

    pub fn usage(run: &mut Owned) -> Option<Reading> {
        let groups = lock(&run.commands).clone();
        let table = sys::table()?;
        let mark = format!("{MARK}={}", run.run);
        let logs = std::fs::metadata(&run.logs).ok().map(|m| (m.dev(), m.ino()));
        // Loft's own git works in the checkout too, but under Loft: by its folder, only a daemon is the run's.
        let marked = |p: &Proc| {
            (logs.is_some() && sys::open_as(p.pid, MARK_FD) == logs)
                || sys::environ(p.pid).is_some_and(|e| e.windows(mark.len()).any(|w| w == mark.as_bytes()))
                || (sys::adopts(p.ppid) && crate::processes::cwd_of(p.pid).is_some_and(|d| d.starts_with(&run.dir)))
        };
        Some(count(&mut run.seen, &groups, &table, marked, |p| sys::used(p.pid)))
    }

    /// What the run's processes use, of those `table` lists: those of `groups`, its commands' process groups, but the
    /// placeholder that leads each; those it had before; what any of them started, and the groups they made; and those
    /// `marked`, which left all that. The processes the first look finds elsewhere were there before the run.
    ///
    /// A process that ended is counted by the parent that waited for it, in the CPU time of its children, so one that
    /// started and ended between two looks counts too. One no process of the run waited for keeps what it had used.
    pub fn count(seen: &mut Seen, groups: &[i32], table: &[Proc], marked: impl Fn(&Proc) -> bool, used: impl Fn(&Proc) -> Option<(Duration, u64)>) -> Reading {
        // SAFETY: no pointers.
        let loft = unsafe { libc::getpgrp() };
        let mut pids: HashSet<i32> = table.iter().filter(|p| groups.contains(&p.pgid) || seen.mine.contains_key(&(p.pid, p.start))).map(|p| p.pid).collect();
        related(&mut pids, table, loft);
        let first = seen.others.is_none();
        let others = seen.others.get_or_insert_default();
        let running: HashSet<i32> = table.iter().map(|p| p.pid).collect();
        let mut found = vec![];
        for p in table.iter().filter(|p| !pids.contains(&p.pid)) {
            let key = (p.pid, p.start);
            if others.contains(&key) {
                continue;
            }
            if !first && marked(p) {
                found.push(p.pid);
            } else if first || p.ppid <= 1 || running.contains(&p.ppid) {
                // One whose parent ended as the table was read is looked at again, once it has another.
                others.insert(key);
            }
        }
        if !found.is_empty() {
            pids.extend(found);
            related(&mut pids, table, loft);
        }
        let listed: HashSet<(i32, u64)> = table.iter().filter(|p| !pids.contains(&p.pid)).map(|p| (p.pid, p.start)).collect();
        others.retain(|k| listed.contains(k));

        let (mut now, mut memory) = (HashMap::new(), 0);
        for p in table.iter().filter(|p| pids.contains(&p.pid) && !groups.contains(&p.pid)) {
            let key = (p.pid, p.start);
            let cpu = match used(p) {
                Some((cpu, bytes)) => {
                    memory += bytes;
                    cpu
                }
                // Ending, or another user's: what it had.
                None => seen.mine.get(&key).map_or(Duration::ZERO, |m| m.1),
            };
            now.insert(key, (p.ppid, cpu));
        }
        let before: HashMap<i32, i32> = seen.mine.iter().map(|((pid, _), (ppid, _))| (*pid, *ppid)).collect();
        for (key, (ppid, cpu)) in &seen.mine {
            if !now.contains_key(key) && !waited_for(*ppid, &before, &now) {
                seen.gone += *cpu;
            }
        }
        // One that ended but wasn't waited for yet is in neither count for a moment: the total never goes back.
        seen.cpu = seen.cpu.max(seen.gone + now.values().map(|(_, cpu)| *cpu).sum::<Duration>());
        seen.mine = now;
        Reading { cpu: seen.cpu, memory }
    }

    /// Adds to `pids` what those processes started, and what is in a process group one of them is in, but Loft's own.
    fn related(pids: &mut HashSet<i32>, table: &[Proc], loft: i32) {
        loop {
            let groups: HashSet<i32> = table.iter().filter(|p| pids.contains(&p.pid) && p.pgid != loft).map(|p| p.pgid).collect();
            let more: Vec<i32> = table.iter().filter(|p| !pids.contains(&p.pid) && (pids.contains(&p.ppid) || groups.contains(&p.pgid))).map(|p| p.pid).collect();
            if more.is_empty() {
                return;
            }
            pids.extend(more);
        }
    }

    /// Whether a process that ended, whose parent was `ppid`, is in the CPU time of a process still running: its parent,
    /// or, when that ended too, the parent's (`before`: each process's parent, the last time Loft looked).
    fn waited_for(mut ppid: i32, before: &HashMap<i32, i32>, now: &HashMap<(i32, u64), (i32, Duration)>) -> bool {
        // No longer than the processes there were.
        for _ in 0..=before.len() {
            if now.keys().any(|(pid, _)| *pid == ppid) {
                return true;
            }
            match before.get(&ppid) {
                Some(up) => ppid = *up,
                None => return false,
            }
        }
        false
    }

    #[cfg(target_os = "macos")]
    mod sys {
        use std::ffi::{c_int, c_void};
        use std::sync::OnceLock;
        use std::time::Duration;

        use super::super::Ticks;
        use super::Proc;

        #[repr(C)]
        struct Timebase {
            numer: u32,
            denom: u32,
        }

        unsafe extern "C" {
            fn mach_host_self() -> libc::mach_port_t;
            fn mach_timebase_info(info: *mut Timebase) -> c_int;
            fn host_statistics(host: libc::mach_port_t, flavor: c_int, info: *mut c_int, count: *mut u32) -> c_int;
        }

        pub fn cpu() -> Option<Ticks> {
            static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
            // SAFETY: no pointers.
            let host = *HOST.get_or_init(|| unsafe { mach_host_self() });
            let mut ticks = [0u32; libc::CPU_STATE_MAX as usize];
            let mut count = ticks.len() as u32;
            // SAFETY: a buffer of `count` integers, as the flavor asks for.
            if unsafe { host_statistics(host, libc::HOST_CPU_LOAD_INFO, ticks.as_mut_ptr().cast(), &mut count) } != 0 {
                return None;
            }
            let total = ticks.iter().map(|t| *t as u64).sum::<u64>();
            Some(Ticks { busy: total - ticks[libc::CPU_STATE_IDLE as usize] as u64, total })
        }

        pub fn free_memory() -> Option<u64> {
            crate::system::memory_used_total().map(|(used, total)| total - used)
        }

        pub fn total_memory() -> Option<u64> {
            crate::system::memory_used_total().map(|(_, total)| total)
        }

        pub fn table() -> Option<Vec<Proc>> {
            // SAFETY: with no buffer it only counts.
            let n = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
            let mut pids = vec![0i32; usize::try_from(n).ok().filter(|n| *n > 0)? + 64];
            // SAFETY: a buffer of that many bytes.
            let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * size_of::<i32>()) as c_int) };
            pids.truncate(usize::try_from(n).ok().filter(|n| *n > 0)?);
            Some(pids.into_iter().filter(|pid| *pid > 0).filter_map(proc).collect())
        }

        /// None once it ended, and for one Loft may not read (another user's).
        fn proc(pid: i32) -> Option<Proc> {
            // SAFETY: zeroes are a valid proc_bsdinfo.
            let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
            let size = size_of::<libc::proc_bsdinfo>() as c_int;
            // SAFETY: a buffer of `size` bytes for the call to fill.
            let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
            (got == size).then(|| Proc { pid, ppid: info.pbi_ppid as i32, pgid: info.pbi_pgid as i32, start: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec })
        }

        /// The CPU time `pid` and the children it waited for used, and its memory as Activity Monitor counts it.
        pub fn used(pid: i32) -> Option<(Duration, u64)> {
            static UNIT: OnceLock<(u32, u32)> = OnceLock::new();
            let (numer, denom) = *UNIT.get_or_init(|| {
                let mut t = Timebase { numer: 0, denom: 0 };
                // SAFETY: an out pointer.
                if unsafe { mach_timebase_info(&mut t) } == 0 && t.denom > 0 { (t.numer, t.denom) } else { (1, 1) }
            });
            // SAFETY: zeroes are a valid rusage_info_v4.
            let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
            // SAFETY: a buffer of the size the flavor asks for.
            if unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, (&raw mut info).cast()) } != 0 {
                return None;
            }
            // In the CPU clock's own steps, 1/24 µs on Apple Silicon.
            let steps = info.ri_user_time + info.ri_system_time + info.ri_child_user_time + info.ri_child_system_time;
            Some((Duration::from_nanos((steps as u128 * numer as u128 / denom as u128) as u64), info.ri_phys_footprint))
        }

        /// The file or folder `pid` has open as `fd`: its device and inode.
        pub fn open_as(pid: i32, fd: i32) -> Option<(u64, u64)> {
            /// `vnode_fdinfo`: how it is open (`proc_fileinfo`), and what.
            #[repr(C)]
            struct Open {
                how: [u64; 3],
                what: libc::vnode_info,
            }
            const PROC_PIDFDVNODEINFO: c_int = 1;
            // SAFETY: zeroes are a valid Open.
            let mut info: Open = unsafe { std::mem::zeroed() };
            let size = size_of::<Open>() as c_int;
            // SAFETY: a buffer of `size` bytes for the call to fill.
            let got = unsafe { libc::proc_pidfdinfo(pid, fd, PROC_PIDFDVNODEINFO, (&raw mut info).cast(), size) };
            let stat = &info.what.vi_stat;
            // The device as std gives it.
            (got == size).then(|| (stat.vst_dev as i32 as u64, stat.vst_ino))
        }

        /// Whether `pid` is the one that takes in the processes whose parent ended.
        pub fn adopts(pid: i32) -> bool {
            pid == 1
        }

        /// The arguments and the environment `pid` started with. macOS leaves the environment out for its own programs.
        pub fn environ(pid: i32) -> Option<Vec<u8>> {
            let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
            let mut len = 0usize;
            // SAFETY: with no buffer it only says how many bytes it needs.
            if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, std::ptr::null_mut(), &mut len, std::ptr::null_mut::<c_void>(), 0) } != 0 {
                return None;
            }
            let mut buf = vec![0u8; len];
            // SAFETY: a buffer of `len` bytes.
            if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut::<c_void>(), 0) } != 0 {
                return None;
            }
            buf.truncate(len);
            Some(buf)
        }
    }

    /// Linux, from /proc.
    #[cfg(any(target_os = "linux", test))]
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    mod proc_fs {
        use std::os::unix::fs::MetadataExt;
        use std::time::Duration;

        use super::super::Ticks;
        use super::Proc;

        pub fn cpu() -> Option<Ticks> {
            parse_cpu(&std::fs::read_to_string("/proc/stat").ok()?)
        }

        /// The first line of `/proc/stat`: user, nice, system, idle, iowait, irq, softirq and steal. What follows, the
        /// guests' time, is in user already.
        pub fn parse_cpu(stat: &str) -> Option<Ticks> {
            let t: Vec<u64> = stat.lines().next()?.strip_prefix("cpu ")?.split_whitespace().take(8).map_while(|n| n.parse().ok()).collect();
            let total = t.iter().sum();
            Some(Ticks { busy: total - t.get(3)? - t.get(4)?, total })
        }

        pub fn free_memory() -> Option<u64> {
            parse_memory(&std::fs::read_to_string("/proc/meminfo").ok()?, "MemAvailable:")
        }

        pub fn total_memory() -> Option<u64> {
            parse_memory(&std::fs::read_to_string("/proc/meminfo").ok()?, "MemTotal:")
        }

        /// A line of `/proc/meminfo`, in bytes. `MemAvailable:` is the memory free, or in a cache the system gives back.
        pub fn parse_memory(meminfo: &str, line: &str) -> Option<u64> {
            let kb: u64 = meminfo.lines().find_map(|l| l.strip_prefix(line))?.split_whitespace().next()?.parse().ok()?;
            Some(kb * 1024)
        }

        pub fn table() -> Option<Vec<Proc>> {
            let pids = std::fs::read_dir("/proc").ok()?.flatten().filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok());
            Some(pids.filter_map(|pid| Some(parse_stat(pid, &std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)?.0)).collect())
        }

        /// `/proc/<pid>/stat`: the process, and the CPU time it and the children it waited for used, in clock ticks.
        /// The fields follow the command's name, which may hold spaces and parentheses: the first is its state.
        pub fn parse_stat(pid: i32, stat: &str) -> Option<(Proc, u64)> {
            let f: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
            let n = |i: usize| f.get(i)?.parse::<u64>().ok();
            let p = Proc { pid, ppid: n(1)? as i32, pgid: n(2)? as i32, start: n(19)? };
            Some((p, n(11)? + n(12)? + n(13)? + n(14)?))
        }

        /// The CPU time `pid` and the children it waited for used, and the memory it shares with no file or process.
        pub fn used(pid: i32) -> Option<(Duration, u64)> {
            let (_, ticks) = parse_stat(pid, &std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)?;
            // SAFETY: no pointers.
            let (hz, page) = unsafe { (libc::sysconf(libc::_SC_CLK_TCK), libc::sysconf(libc::_SC_PAGESIZE)) };
            let pages = parse_statm(&std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?)?;
            Some((Duration::from_secs_f64(ticks as f64 / hz.max(1) as f64), pages * page.max(0) as u64))
        }

        /// `/proc/<pid>/statm`: the pages in memory, less the shared ones.
        pub fn parse_statm(statm: &str) -> Option<u64> {
            let mut f = statm.split_whitespace().skip(1).map_while(|n| n.parse::<u64>().ok());
            Some(f.next()?.saturating_sub(f.next()?))
        }

        /// The file or folder `pid` has open as `fd`, when it is the user's: its device and inode.
        pub fn open_as(pid: i32, fd: i32) -> Option<(u64, u64)> {
            std::fs::metadata(format!("/proc/{pid}/fd/{fd}")).ok().map(|m| (m.dev(), m.ino()))
        }

        /// Whether `pid` is one that takes in the processes whose parent ended: the first, or the user's own systemd.
        pub fn adopts(pid: i32) -> bool {
            pid == 1 || std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|c| c.trim_end() == "systemd")
        }

        /// The environment `pid` started with, when it is the user's.
        pub fn environ(pid: i32) -> Option<Vec<u8>> {
            std::fs::read(format!("/proc/{pid}/environ")).ok()
        }
    }

    #[cfg(target_os = "linux")]
    use proc_fs as sys;

    /// Other systems: nothing is read.
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    mod sys {
        use std::time::Duration;

        pub fn cpu() -> Option<super::super::Ticks> {
            None
        }

        pub fn free_memory() -> Option<u64> {
            None
        }

        pub fn total_memory() -> Option<u64> {
            None
        }

        pub fn table() -> Option<Vec<super::Proc>> {
            None
        }

        pub fn used(_: i32) -> Option<(Duration, u64)> {
            None
        }

        pub fn environ(_: i32) -> Option<Vec<u8>> {
            None
        }

        pub fn open_as(_: i32, _: i32) -> Option<(u64, u64)> {
            None
        }

        pub fn adopts(pid: i32) -> bool {
            pid == 1
        }
    }

    #[cfg(test)]
    mod tests {
        use super::proc_fs::{parse_cpu, parse_memory, parse_stat, parse_statm};
        use super::*;

        const SECOND: Duration = Duration::from_secs(1);

        fn p(pid: i32, ppid: i32, pgid: i32) -> Proc {
            Proc { pid, ppid, pgid, start: pid as u64 }
        }

        /// Each process's CPU seconds and memory, by PID.
        fn uses(of: &[(i32, u32, u64)]) -> impl Fn(&Proc) -> Option<(Duration, u64)> {
            move |p| of.iter().find(|(pid, ..)| *pid == p.pid).map(|(_, cpu, mem)| (SECOND * *cpu, *mem))
        }

        #[test]
        fn a_runs_processes_are_its_groups_what_they_started_and_what_left_them_and_never_another_runs() {
            // Before the run: another program in the checkout, which isn't the run's.
            let before = [p(1, 0, 1), p(50, 1, 50)];
            let mut seen = Seen::default();
            assert_eq!(count(&mut seen, &[], &before, |_| true, |_| Some((SECOND, 9))), Reading::default());

            // This run: placeholder 100, bash 101 and its server 102, moved to a group of its own, with a worker 103.
            // 200 left everything (its parent ended, its session is its own), and is known only by its mark; 201 is
            // its child. The other run has 300 and 301, and its own service 400.
            let table = [p(1, 0, 1), p(50, 1, 50), p(100, 7, 100), p(101, 7, 100), p(102, 101, 102), p(103, 102, 102), p(200, 1, 200), p(201, 200, 201), p(300, 7, 300), p(301, 7, 300), p(400, 1, 400)];
            let using = uses(&[(1, 90, 900), (50, 90, 900), (100, 90, 900), (101, 1, 10), (102, 2, 20), (103, 3, 30), (200, 4, 40), (201, 5, 50), (300, 90, 900), (301, 90, 900), (400, 90, 900)]);
            assert_eq!(count(&mut seen, &[100], &table, |p| p.pid == 200, &using), Reading { cpu: SECOND * 15, memory: 150 });

            let mut other = Seen::default();
            count(&mut other, &[], &before, |_| false, |_| None);
            assert_eq!(count(&mut other, &[300], &table, |p| p.pid == 400, uses(&[(301, 7, 70), (400, 8, 80), (101, 1, 10), (200, 4, 40)])), Reading { cpu: SECOND * 15, memory: 150 });

            // Its bash ended, so the server is nobody's child: still the run's, seen before.
            let left = [p(100, 7, 100), p(102, 1, 102), p(200, 1, 200)];
            assert_eq!(count(&mut seen, &[100], &left, |_| false, uses(&[(102, 5, 20), (200, 9, 40)])).memory, 60);

            // Its number is another program's by now: not the run's.
            let reused = [Proc { start: 9999, ..p(200, 1, 200) }];
            assert_eq!(count(&mut seen, &[], &reused, |_| false, uses(&[(200, 90, 900)])).memory, 0);
        }

        #[test]
        fn the_cpu_time_of_a_process_that_ended_counts_once_waited_for_or_not() {
            let mut seen = Seen::default();
            count(&mut seen, &[], &[], |_| false, |_| None);
            let cpu = |seen: &mut Seen, table: &[Proc], of: &[(i32, u32, u64)]| count(seen, &[100], table, |_| false, uses(of)).cpu.as_secs();
            assert_eq!(cpu(&mut seen, &[p(101, 7, 100), p(102, 101, 100)], &[(101, 1, 1), (102, 10, 1)]), 11);
            // 102 ended, not waited for yet; then bash has its time, with that of others Loft never saw.
            assert_eq!(cpu(&mut seen, &[p(101, 7, 100)], &[(101, 1, 1)]), 11);
            assert_eq!(cpu(&mut seen, &[p(101, 7, 100)], &[(101, 15, 1)]), 15);
            // Bash ended, waited for by Loft: what it used stays, and the next command's adds to it.
            assert_eq!(cpu(&mut seen, &[], &[]), 15);
            assert_eq!(cpu(&mut seen, &[p(105, 7, 100)], &[(105, 2, 1)]), 17);
        }

        #[test]
        fn linuxs_proc_files_read_as_the_kernel_writes_them() {
            let stat = "4242 (tokio (a) b) S 4000 4100 4000 0 -1 4194560 2217 88 0 0 150 50 30 20 20 0 9 0 987654 1234567 890 18446744073709551615";
            let (proc, ticks) = parse_stat(4242, stat).unwrap();
            assert_eq!((proc.pid, proc.ppid, proc.pgid, proc.start, ticks), (4242, 4000, 4100, 987654, 250));
            assert_eq!(parse_statm("5000 900 300 10 0 700 0\n"), Some(600));
            let cpu = parse_cpu("cpu  100 5 45 800 50 0 0 0 30 0\ncpu0 1 1 1 1 1 1 1 1 0 0\n").unwrap();
            assert_eq!((cpu.busy, cpu.total), (150, 1000));
            let meminfo = "MemTotal:       16000 kB\nMemFree:          100 kB\nMemAvailable:    8000 kB\n";
            assert_eq!(["MemAvailable:", "MemTotal:"].map(|l| parse_memory(meminfo, l)), [Some(8000 * 1024), Some(16000 * 1024)]);
            assert!(parse_stat(1, "").is_none() && parse_statm("").is_none() && parse_cpu("").is_none() && parse_memory("", "MemTotal:").is_none());
        }
    }
}

#[cfg(windows)]
mod os {
    use std::time::Duration;

    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    use super::{Owned, Reading, Ticks, lock};

    /// The CPU time each command's job had used when Loft last read it: what stays of one that ended.
    pub type Seen = Vec<Duration>;

    pub fn usage(run: &mut Owned) -> Option<Reading> {
        let jobs = lock(&run.commands);
        run.seen.resize(jobs.len(), Duration::ZERO);
        let mut memory = 0;
        for (job, cpu) in jobs.iter().zip(&mut run.seen) {
            if let Some((used, bytes)) = job.read() {
                *cpu = used;
                memory += bytes;
            }
        }
        Some(Reading { cpu: run.seen.iter().sum(), memory })
    }

    pub fn cpu() -> Option<Ticks> {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: three out pointers.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        let n = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        // The kernel's time has the idle one in it.
        let total = n(kernel) + n(user);
        Some(Ticks { busy: total.saturating_sub(n(idle)), total })
    }

    pub fn free_memory() -> Option<u64> {
        memory().map(|m| m.ullAvailPhys)
    }

    pub fn total_memory() -> Option<u64> {
        memory().map(|m| m.ullTotalPhys)
    }

    fn memory() -> Option<MEMORYSTATUSEX> {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: a structure that says its size.
        (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m)
    }
}

/// A machine nothing can be read of but the time: what tests run CI runs on, unless they say another.
#[cfg(test)]
pub struct Blind;

#[cfg(test)]
impl Probe for Blind {
    fn now(&self) -> Duration {
        Machine.now()
    }

    fn cores(&self) -> usize {
        1
    }

    fn cpu(&self) -> Option<Ticks> {
        None
    }

    fn free_memory(&self) -> Option<u64> {
        None
    }

    fn total_memory(&self) -> Option<u64> {
        None
    }

    fn usage(&self, _: &mut Owned) -> Option<Reading> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);
    const GB: u64 = 1 << 30;

    fn reading(cpu: Duration, memory: u64) -> Option<Reading> {
        Some(Reading { cpu, memory })
    }

    #[test]
    fn a_runs_usage_is_its_cpu_share_p95_and_average_peak_memory_and_the_least_free() {
        let mut t = Tally::default();
        t.begin(S * 100, reading(Duration::ZERO, 0), None);
        // 4 cores: 95 seconds with one core busy, then 5 with all four.
        let mut cpu = Duration::ZERO;
        for i in 1..=100u32 {
            cpu += if i <= 95 { S } else { S * 4 };
            t.add(S * (100 + i), 4, reading(cpu, if i == 40 { 3 * GB } else { GB }), Some(if i == 70 { 2 * GB } else { 8 * GB }));
        }
        let u = t.usage().unwrap();
        assert_eq!(u, Usage { cpu_p95: Some(0.25), cpu_avg: Some(0.288), peak_mem_bytes: Some(3 * GB), min_free_mem_bytes: Some(2 * GB), beside: None });
        // Its second attempt, one more second with all four. The 60 seconds of CPU time a service of the first used
        // between them are neither's.
        t.begin(S * 1000, reading(cpu + S * 60, GB), None);
        t.add(S * 1001, 4, reading(cpu + S * 64, GB), Some(GB));
        let u = t.usage().unwrap();
        assert_eq!((u.cpu_p95, u.cpu_avg, u.min_free_mem_bytes), (Some(1.0), Some(0.295), Some(GB)));
        // A third whose first look fails goes on from the last one.
        t.begin(S * 2000, None, None);
        t.add(S * 2001, 4, reading(cpu + S * 64, GB), None);
        assert_eq!(t.usage().unwrap().cpu_avg, Some(0.292));
    }

    #[test]
    fn the_least_free_memory_with_other_runs_running_is_kept_apart_with_how_many_ran() {
        let mut t = Tally::default();
        t.add(S, 1, None, Some(GB));
        t.together(Some(GB), 1);
        assert_eq!(t.usage().unwrap().beside, None, "it ran alone");
        for (free, runs) in [(Some(5 * GB), 2), (Some(3 * GB), 3), (None, 2), (Some(4 * GB), 2)] {
            t.together(free, runs);
        }
        assert_eq!(t.usage().unwrap(), Usage { min_free_mem_bytes: Some(GB), beside: Some(Beside { min_free_mem_bytes: 3 * GB, runs: 3 }), ..Default::default() });
    }

    #[test]
    fn what_cant_be_read_is_absent_and_a_reading_that_failed_is_made_up_for_by_the_next() {
        assert_eq!(Tally::default().usage(), None);
        let mut t = Tally::default();
        t.begin(S, None, None);
        t.add(S * 2, 2, None, None);
        assert_eq!(t.usage(), None);
        t.add(S * 3, 2, None, Some(GB));
        assert_eq!(t.usage(), Some(Usage { min_free_mem_bytes: Some(GB), ..Default::default() }));
        // No process of the run was ever seen: its CPU isn't 0, it isn't known.
        t.add(S * 4, 2, reading(Duration::ZERO, 0), None);
        assert_eq!(t.usage().unwrap().cpu_avg, None);
        t.add(S * 5, 2, None, None);
        t.add(S * 6, 2, reading(S * 2, GB), None);
        assert_eq!(t.usage().unwrap().cpu_p95, Some(0.5));
        assert_eq!(serde_json::to_value(Usage::default()).unwrap(), serde_json::json!({}));
    }

    #[test]
    fn a_wait_adds_up_by_reason_with_how_busy_the_cpu_was_while_it_waited_for_a_slot() {
        let mut w = Waits::default();
        let id = |s: &str| s.to_string();
        let at = |busy, total| Some(Ticks { busy, total });
        w.moved(&[id("a")], &[(id("b"), Wait::Slot), (id("c"), Wait::Project)], S, at(0, 0));
        // The queue moved, but b still waits for a slot; c now waits for a CI lock.
        w.moved(&[], &[(id("b"), Wait::Slot), (id("c"), Wait::Lock("port:1".into()))], S * 3, at(150, 200));
        // Another lock is the same reason. b waits for its project, with the CPU all busy: that isn't its slot's wait.
        w.moved(&[], &[(id("b"), Wait::Project), (id("c"), Wait::Lock("db".into()))], S * 5, at(200, 400));
        w.moved(&[id("b")], &[(id("c"), Wait::Alone)], S * 6, at(600, 800));
        let b = Waited { slot_ms: 4000, project_ms: 1000, slot_cpu: Some(0.5), ..Default::default() };
        assert_eq!(w.of("b", S * 60, at(9000, 9000)), Some(b), "it started: no wait goes on");
        assert_eq!(w.of("c", S * 10, None), Some(Waited { project_ms: 2000, lock_ms: 3000, alone_ms: 4000, ..Default::default() }), "it still waits: until now");
        assert_eq!(w.of("a", S * 60, None), Some(Waited::default()), "it never waited");
        // Run again alone, b waits once more.
        w.moved(&[], &[(id("b"), Wait::Alone)], S * 20, None);
        w.moved(&[id("b")], &[], S * 25, None);
        assert_eq!(w.of("b", S * 60, None).unwrap().alone_ms, 5000);
        w.forget("b");
        assert_eq!(w.of("b", S * 60, None), None);
        // With no CPU to read, the wait is still known.
        w.moved(&[], &[(id("d"), Wait::Slot)], S, None);
        assert_eq!(w.of("d", S * 2, at(5, 10)), Some(Waited { slot_ms: 1000, ..Default::default() }));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_probe_that_panics_or_hangs_never_stops_the_run() {
        struct Broken(bool);
        impl Probe for Broken {
            fn now(&self) -> Duration {
                Machine.now()
            }
            fn cores(&self) -> usize {
                1
            }
            fn cpu(&self) -> Option<Ticks> {
                None
            }
            fn free_memory(&self) -> Option<u64> {
                None
            }
            fn total_memory(&self) -> Option<u64> {
                None
            }
            fn usage(&self, _: &mut Owned) -> Option<Reading> {
                if self.0 {
                    panic!("a reading panicked, as this test asked");
                }
                std::thread::sleep(PATIENCE * 2);
                None
            }
        }
        for panics in [true, false] {
            let mut meter = Meter::new(Arc::new(Broken(panics)), Owned::new("run", PathBuf::new(), PathBuf::new()), Arc::new(|| 1));
            // The second attempt goes on too.
            let took = async {
                for _ in 0..2 {
                    meter.start().await;
                    meter.stop().await;
                }
            };
            tokio::time::timeout(PATIENCE * 4, took).await.expect("the run went on");
            assert_eq!(meter.usage(), None);
        }
    }

    #[test]
    fn this_machine_reads_a_plausible_cpu_and_free_memory() {
        let before = Machine.cpu().expect("the machine's CPU time");
        let start = std::time::Instant::now();
        while start.elapsed() < S {
            std::hint::black_box(0);
        }
        let after = Machine.cpu().unwrap();
        let (busy, total) = (after.busy - before.busy, after.total - before.total);
        assert!(busy > 0 && busy <= total, "{busy} of {total}");
        let free = Machine.free_memory().expect("the machine's free memory");
        assert!((1 << 20..1 << 46).contains(&free), "{free} bytes free");
        let total = Machine.total_memory().expect("the machine's memory");
        assert!((free..1 << 46).contains(&total), "{free} free of {total}");
        assert!(Machine.cores() > 0);
    }
}
