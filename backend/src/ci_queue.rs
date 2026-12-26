//! The Loft CI queue (ADR 0012): which CI runs start, given the Loft's CI slots, the CI runs running and those that
//! wait, in one pass in the order they were asked for. A pure function: [`crate::loft_ci`] keeps the runs and calls it
//! whenever one is asked for or ends, and when the CI slots or a project's CI locks change.
//!
//! A CI run starts when a CI slot is free, no CI run of its project runs or waits before it, and no CI run running
//! lists one of its CI locks: a project runs one CI run at a time, since its runs share one checkout (a Lead's tried
//! recipe counts as one of its project's runs), and two projects that list the same CI lock never run together. One
//! that waits for its project or a CI lock takes no CI slot, so it never holds back a run of another project asked for
//! after it that doesn't list that name. A run that waits keeps its CI locks for itself: one asked for after it that
//! lists one of them waits behind it, instead of starting first and making it wait longer.
//!
//! A CI run that replaces another ([`Queue::ask`]: a newer submit of its ticket, a reviewer's commits on it, a new
//! commit of the final review) takes its place in line: the place it waited at, or, when it ran, the first. A run a
//! Change round cancelled keeps its place for the run that replaces it ([`Queue::keep`]) while a run that waited behind
//! it then still waits; one cancelled because its Delivery paused or ended, or by the user, keeps none.
//!
//! A CI run that ran beside another and must run again alone ([`Queue::alone`]: a command timed out, or a check failed
//! and runs again from scratch) goes back to the front of the line: it starts once no CI run runs, and none starts
//! before it nor beside it until it ended.
//!
//! While an update that is built waits only for the CI runs under way ([`Queue::held`]), no other starts, so Loft
//! restarts once they ended ([`schedule_held`]).

use std::collections::HashSet;

/// A CI run running or waiting, as the queue sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// Its project's name: runs of one project never run together.
    pub project: String,
    /// Its project's CI locks: those it started with while it runs, its project's now while it waits.
    pub locks: Vec<String>,
    /// It runs again alone ([`Queue::alone`]): it starts once no CI run runs, and none starts while it waits or runs.
    pub alone: bool,
}

/// Why a CI run waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Every CI slot holds a CI run.
    Slot,
    /// A CI run of its own project runs, or waits before it.
    Project,
    /// This CI lock, one of its project's: a CI run of another project that lists it runs, or waits before it.
    Lock(String),
    /// A CI run runs again alone, or waits to: none starts beside it. Or it is that run, waiting for those running to
    /// end.
    Alone,
    /// Loft restarts into an update once the CI runs under way ended ([`schedule_held`]).
    Update,
}

impl Wait {
    /// The reason as the API names it: `slot`, `project`, `lock`, `alone` or `update`.
    pub fn kind(&self) -> &'static str {
        match self {
            Wait::Slot => "slot",
            Wait::Project => "project",
            Wait::Lock(_) => "lock",
            Wait::Alone => "alone",
            Wait::Update => "update",
        }
    }

    /// The CI lock it waits for, when it waits for one.
    pub fn lock(&self) -> Option<&str> {
        match self {
            Wait::Lock(name) => Some(name),
            _ => None,
        }
    }
}

/// What [`schedule`] decides: the runs that start now, in the order they were asked for, and why each of the others
/// waits, in that order too.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub start: Vec<String>,
    pub waits: Vec<(String, Wait)>,
}

/// Which of `waiting` (in the order they were asked for) start, with `slots` CI slots and `running` the CI runs
/// already running, and why each of the others waits. With fewer slots than runs running (the user lowered the number)
/// none starts: those running end first. There is always at least one slot, so Loft CI never stalls on a 0. A run that
/// runs again alone starts only when none runs; while it waits or runs, none starts.
pub fn schedule(slots: usize, running: &[Entry], waiting: &[Entry]) -> Plan {
    let mut free = slots.max(1).saturating_sub(running.len());
    // A run running alone, or one waiting to before the run looked at: no other starts.
    let mut alone = running.iter().any(|e| e.alone);
    let mut started = running.len();
    // The projects with a run running or starting, and those with one waiting before the run looked at.
    let mut busy: HashSet<&str> = running.iter().map(|e| e.project.as_str()).collect();
    let mut before: HashSet<&str> = HashSet::new();
    // The CI locks a run running or starting holds, and those a run waiting before the run looked at keeps.
    let mut held: HashSet<&str> = running.iter().flat_map(|e| e.locks.iter().map(String::as_str)).collect();
    let mut kept: HashSet<&str> = HashSet::new();
    let mut plan = Plan::default();
    for e in waiting {
        let project = e.project.as_str();
        // A lock held by a run running names what it really waits for, ahead of one a waiting run keeps.
        let lock = e.locks.iter().find(|l| held.contains(l.as_str())).or_else(|| e.locks.iter().find(|l| kept.contains(l.as_str())));
        if e.alone && !alone && started == 0 {
            // Alone: nothing runs, so it starts, and nothing after it does.
            alone = true;
            started += 1;
            busy.insert(project);
            held.extend(e.locks.iter().map(String::as_str));
            plan.start.push(e.id.clone());
            continue;
        } else if e.alone || alone {
            plan.waits.push((e.id.clone(), Wait::Alone));
            alone = true;
        } else if busy.contains(project) || before.contains(project) {
            plan.waits.push((e.id.clone(), Wait::Project));
        } else if let Some(lock) = lock {
            plan.waits.push((e.id.clone(), Wait::Lock(lock.clone())));
        } else if free > 0 {
            free -= 1;
            started += 1;
            busy.insert(project);
            held.extend(e.locks.iter().map(String::as_str));
            plan.start.push(e.id.clone());
            continue;
        } else {
            plan.waits.push((e.id.clone(), Wait::Slot));
        }
        before.insert(project);
        kept.extend(e.locks.iter().map(String::as_str));
    }
    plan
}

/// [`schedule`] while the queue is held for an update ([`Queue::held`]): only a run that runs again alone starts, once
/// none runs, since it is under way (it ran before), and the others wait for the update.
pub fn schedule_held(running: &[Entry], waiting: &[Entry]) -> Plan {
    let (alone, others): (Vec<Entry>, Vec<Entry>) = waiting.iter().cloned().partition(|e| e.alone);
    let mut plan = schedule(1, running, &alone);
    plan.waits.extend(others.into_iter().map(|e| (e.id, Wait::Update)));
    plan
}

/// The fewest CI runs that passed in the window a usual time is read from ([`usual`]): with fewer, there is none.
pub const USUAL_RUNS: usize = 3;

/// A usual time: the median of `times` (each a CI run's, or a command's, that passed in the last 30 days), None with
/// fewer than [`USUAL_RUNS`] of them.
pub fn usual(mut times: Vec<u64>) -> Option<u64> {
    if times.len() < USUAL_RUNS {
        return None;
    }
    times.sort_unstable();
    let mid = times.len() / 2;
    Some(if times.len() % 2 == 1 { times[mid] } else { (times[mid - 1] + times[mid]) / 2 })
}

/// How far past its usual time a command runs, at least, before it is slow ([`slow_after`]).
pub const SLOW_BY: u64 = 2 * 60 * 1000;

/// How many milliseconds a command whose usual time is `usual` runs before it is slow: over twice as long, and at
/// least [`SLOW_BY`] longer.
pub fn slow_after(usual: u64) -> u64 {
    (usual.saturating_mul(2).saturating_add(1)).max(usual.saturating_add(SLOW_BY))
}

/// In how many milliseconds CI run `id`, waiting, should start: the queue played forward with [`schedule`], each run
/// taking its project's usual time. `running` are the runs running, each with the time it still should take (None
/// when its project has no usual time, or it ran past it); `waiting` the runs that wait in order, each with its
/// project's usual time. None when a run running or one ahead of it in line has no time to go by: who is ahead is
/// what the estimate is made of. A run behind it with none never ends once started.
pub fn starts_in(slots: usize, running: &[(Entry, Option<u64>)], waiting: &[(Entry, Option<u64>)], id: &str) -> Option<u64> {
    let at = waiting.iter().position(|(e, _)| e.id == id)?;
    if running.iter().chain(&waiting[..at]).any(|(_, t)| t.is_none()) {
        return None;
    }
    let mut now = 0u64;
    // Each run running, with when it ends.
    let mut on: Vec<(Entry, Option<u64>)> = running.to_vec();
    let mut line: Vec<(Entry, Option<u64>)> = waiting.to_vec();
    // Each pass either starts runs or ends one, so it ends within twice the runs.
    for _ in 0..=2 * (running.len() + waiting.len()) {
        let entries = |v: &[(Entry, Option<u64>)]| v.iter().map(|(e, _)| e.clone()).collect::<Vec<_>>();
        let plan = schedule(slots, &entries(&on), &entries(&line));
        if plan.start.iter().any(|s| s == id) {
            return Some(now);
        }
        for s in &plan.start {
            let at = line.iter().position(|(e, _)| &e.id == s)?;
            let (e, took) = line.remove(at);
            on.push((e, took.map(|t| now + t)));
        }
        if !plan.start.is_empty() {
            continue;
        }
        // Nothing starts: the first run running to end frees what it held.
        let first = on.iter().filter_map(|(_, end)| *end).min()?;
        now = now.max(first);
        on.retain(|(_, end)| *end != Some(first));
    }
    None
}

/// A place in line as the user reads it: "next in line", "2nd in line", "23rd in line".
pub fn in_line(position: usize) -> String {
    if position <= 1 {
        return "next in line".into();
    }
    let th = match (position % 10, position % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{position}{th} in line")
}

/// The CI runs running and those that wait, in the order they start, each waiting one with `T` (what tells it to
/// start), among the places kept for runs a Change round cancelled.
pub struct Queue<T> {
    pub running: Vec<Entry>,
    line: Vec<Place<T>>,
    /// The runs whose place is kept when they leave ([`Queue::keep`]).
    keep: HashSet<String>,
    /// How many runs were asked for: each place's number in that order.
    asked: u64,
    /// The runs that ran beside another CI run at some point, until they leave.
    beside: HashSet<String>,
    /// A built update waits only for the CI runs under way: no other starts ([`schedule_held`]).
    pub held: bool,
}

/// A place in line.
enum Place<T> {
    /// A CI run waiting, in the place of the `asked`th run asked for (its own, or that of the run it replaced).
    Run { entry: Entry, with: T, asked: u64 },
    /// The place of run `id`, which a Change round cancelled, kept for the run that replaces it while a run that waited
    /// behind it then (asked for by the `made`th) still waits.
    Kept { id: String, asked: u64, made: u64 },
}

impl<T> Place<T> {
    fn id(&self) -> &str {
        match self {
            Place::Run { entry, .. } => &entry.id,
            Place::Kept { id, .. } => id,
        }
    }

    fn asked(&self) -> u64 {
        match self {
            Place::Run { asked, .. } | Place::Kept { asked, .. } => *asked,
        }
    }
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Queue { running: vec![], line: vec![], keep: HashSet::new(), asked: 0, beside: HashSet::new(), held: false }
    }
}

impl<T> Queue<T> {
    /// Which of the runs that wait start now, with `slots` CI slots, and why each of the others waits.
    pub fn plan(&self, slots: usize) -> Plan {
        if self.held { schedule_held(&self.running, &self.waiting()) } else { schedule(slots, &self.running, &self.waiting()) }
    }

    /// The CI runs under way, which an update waits for: those running, and those that ran and wait to run again alone.
    pub fn under_way(&self) -> usize {
        self.running.len() + self.waiting().iter().filter(|e| e.alone).count()
    }

    /// The CI runs that wait, in the order they start: what [`schedule`] takes.
    pub fn waiting(&self) -> Vec<Entry> {
        self.line.iter().filter_map(|p| if let Place::Run { entry, .. } = p { Some(entry.clone()) } else { None }).collect()
    }

    /// The CI runs that wait, to change their CI locks.
    pub fn waiting_mut(&mut self) -> impl Iterator<Item = &mut Entry> {
        self.line.iter_mut().filter_map(|p| if let Place::Run { entry, .. } = p { Some(entry) } else { None })
    }

    /// The first place a run can take: after the runs waiting to run again alone, which no run passes.
    fn front(&self) -> usize {
        self.line.iter().take_while(|p| matches!(p, Place::Run { entry, .. } if entry.alone)).count()
    }

    /// Queues CI run `entry`, with `with`: at the end of the line, or, when it replaces run `replaces`, in its place.
    /// That is where that run waits or its place is kept, or, when it runs, the first place. A run that replaces none
    /// in line, or isn't named, goes at the end: another ticket's run never takes a place. None goes before a run
    /// waiting to run again alone.
    pub fn ask(&mut self, entry: Entry, with: T, replaces: Option<&str>) {
        self.asked += 1;
        let (mut at, mut asked) = (self.line.len(), self.asked);
        if let Some(old) = replaces {
            // Its run is replaced: the new one has its place from now on, so none is kept when it leaves.
            self.keep.remove(old);
            if let Some(i) = self.line.iter().position(|p| p.id() == old) {
                (at, asked) = (i, self.line[i].asked());
                if let Place::Kept { .. } = self.line[i] {
                    self.line.remove(i);
                }
            } else if self.running.iter().any(|e| e.id == old) {
                at = 0;
            }
        }
        let at = at.max(self.front());
        self.line.insert(at, Place::Run { entry, with, asked });
    }

    /// Running CI run `id` runs again alone, with `with` telling it when: it leaves the runs running for the front of
    /// the line, behind only the runs already waiting to run alone, and starts once no CI run runs. Whether it ran.
    pub fn alone(&mut self, id: &str, with: T) -> bool {
        let Some(at) = self.running.iter().position(|e| e.id == id) else { return false };
        let entry = Entry { alone: true, ..self.running.remove(at) };
        let at = self.front();
        self.line.insert(at, Place::Run { entry, with, asked: 0 });
        true
    }

    /// Whether run `id` ran beside another CI run since it started: one ran when it started, or started while it ran.
    pub fn beside(&self, id: &str) -> bool {
        self.beside.contains(id)
    }

    /// Run `id`, waiting or running, was cancelled by a Change round: its place is kept for the run that replaces it
    /// once it leaves ([`Queue::leave`]). Whether it is in the queue.
    pub fn keep(&mut self, id: &str) -> bool {
        let here = self.running.iter().any(|e| e.id == id) || self.line.iter().any(|p| matches!(p, Place::Run { entry, .. } if entry.id == id));
        if here {
            self.keep.insert(id.to_string());
        }
        here
    }

    /// Run `id` keeps no place: its Delivery paused or ended, or the user cancelled it.
    pub fn forget(&mut self, id: &str) {
        self.keep.remove(id);
        self.line.retain(|p| !matches!(p, Place::Kept { id: kept, .. } if kept == id));
    }

    /// Run `id` starts: it leaves the line for the runs running. What tells it to start, None when it isn't waiting.
    pub fn start(&mut self, id: &str) -> Option<T> {
        let at = self.line.iter().position(|p| matches!(p, Place::Run { entry, .. } if entry.id == id))?;
        let Place::Run { entry, with, .. } = self.line.remove(at) else { return None };
        self.running.push(entry);
        if self.running.len() > 1 {
            self.beside.extend(self.running.iter().map(|e| e.id.clone()));
        }
        self.prune();
        Some(with)
    }

    /// Run `id` leaves the queue: it ended, or was cancelled. A place [`Queue::keep`] kept for it stays where it waited,
    /// or first when it ran: behind the runs waiting to run again alone either way.
    pub fn leave(&mut self, id: &str) {
        let keep = self.keep.remove(id);
        self.beside.remove(id);
        let made = self.asked;
        let kept = |asked| Place::Kept { id: id.to_string(), asked, made };
        if let Some(at) = self.line.iter().position(|p| matches!(p, Place::Run { entry, .. } if entry.id == id)) {
            let asked = self.line[at].asked();
            self.line.remove(at);
            if keep {
                // Where it waited, or, when it waited to run alone, behind the others that still do.
                let at = at.max(self.front());
                self.line.insert(at, kept(asked));
            }
        } else if let Some(at) = self.running.iter().position(|e| e.id == id) {
            self.running.remove(at);
            if keep {
                let front = self.front();
                self.line.insert(front, kept(self.asked));
            }
        }
        self.prune();
    }

    /// Drops the kept places no run waits behind any more, of those that waited behind it when it was kept: a run
    /// asked for after that would wait at the end anyway.
    fn prune(&mut self) {
        let mut i = 0;
        while i < self.line.len() {
            let alive = match &self.line[i] {
                Place::Kept { made, .. } => self.line[i + 1..].iter().any(|p| matches!(p, Place::Run { asked, .. } if asked <= made)),
                Place::Run { .. } => true,
            };
            match alive {
                true => i += 1,
                false => _ = self.line.remove(i),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Entries `"<project><n>"`: the project is the id without its digits (`a1` and `a2` are both of `a`).
    fn entries(ids: &[&str]) -> Vec<Entry> {
        ids.iter().map(|id| Entry { id: id.to_string(), project: id.trim_end_matches(|c: char| c.is_ascii_digit()).to_string(), locks: vec![], alone: false }).collect()
    }

    /// Entries like [`entries`], each `"<id>:<lock>,<lock>"` listing its CI locks (`"a1:pg"`, or `"b1"` with none).
    fn locked(ids: &[&str]) -> Vec<Entry> {
        ids.iter()
            .map(|s| {
                let (id, locks) = s.split_once(':').unwrap_or((s, ""));
                let locks = locks.split(',').filter(|l| !l.is_empty()).map(str::to_string).collect();
                Entry { locks, ..entries(&[id]).remove(0) }
            })
            .collect()
    }

    fn plan_locked(slots: usize, running: &[&str], waiting: &[&str]) -> (Vec<String>, Vec<(String, Wait)>) {
        let p = schedule(slots, &locked(running), &locked(waiting));
        (p.start, p.waits)
    }

    fn lock(name: &str) -> Wait {
        Wait::Lock(name.to_string())
    }

    fn plan(slots: usize, running: &[&str], waiting: &[&str]) -> (Vec<String>, Vec<(String, Wait)>) {
        let p = schedule(slots, &entries(running), &entries(waiting));
        (p.start, p.waits)
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn waits(w: &[(&str, Wait)]) -> Vec<(String, Wait)> {
        w.iter().map(|(id, why)| (id.to_string(), why.clone())).collect()
    }

    #[test]
    fn with_one_ci_slot_one_run_runs_at_a_time_oldest_first() {
        assert_eq!(plan(1, &[], &["a1", "b1", "c1"]), (ids(&["a1"]), waits(&[("b1", Wait::Slot), ("c1", Wait::Slot)])));
        assert_eq!(plan(1, &["a1"], &["b1", "c1"]), (ids(&[]), waits(&[("b1", Wait::Slot), ("c1", Wait::Slot)])));
        assert_eq!(plan(1, &[], &[]), (ids(&[]), waits(&[])));
    }

    #[test]
    fn held_for_an_update_only_a_run_that_runs_again_alone_starts() {
        let held = |running: &[Entry], waiting: &[Entry]| {
            let p = schedule_held(running, waiting);
            (p.start, p.waits)
        };
        let update = waits(&[("b1", Wait::Update), ("c1", Wait::Update)]);
        assert_eq!(held(&entries(&["a1"]), &entries(&["b1", "c1"])), (ids(&[]), update.clone()));
        assert_eq!(held(&[], &entries(&["b1", "c1"])), (ids(&[]), update.clone()), "with nothing running either");
        // One that ran, and runs again alone, is under way: it waits for those running, then starts.
        let mut line = entries(&["d1", "b1", "c1"]);
        line[0].alone = true;
        let alone = [waits(&[("d1", Wait::Alone)]), update.clone()].concat();
        assert_eq!(held(&entries(&["a1"]), &line), (ids(&[]), alone));
        assert_eq!(held(&[], &line), (ids(&["d1"]), update));

        let mut q: Queue<()> = Queue::default();
        for e in entries(&["a1", "b1", "c1"]) {
            q.ask(e, (), None);
        }
        q.start("a1");
        assert_eq!((q.under_way(), q.plan(2).start), (1, ids(&["b1"])));
        q.held = true;
        assert_eq!((q.under_way(), q.plan(2).start), (1, ids(&[])));
        q.alone("a1", ());
        assert_eq!((q.under_way(), q.plan(2).start), (1, ids(&["a1"])), "it still ran, and is to run again");
        q.held = false;
        q.leave("a1");
        assert_eq!((q.under_way(), q.plan(2).start), (0, ids(&["b1", "c1"])));
    }

    #[test]
    fn with_two_ci_slots_two_projects_start_together_and_a_third_waits_for_a_slot() {
        assert_eq!(plan(2, &[], &["a1", "b1", "c1"]), (ids(&["a1", "b1"]), waits(&[("c1", Wait::Slot)])));
        assert_eq!(plan(2, &["a1"], &["b1", "c1"]), (ids(&["b1"]), waits(&[("c1", Wait::Slot)])));
        // One slot frees: the oldest waiting starts.
        assert_eq!(plan(2, &["b1"], &["c1", "d1"]), (ids(&["c1"]), waits(&[("d1", Wait::Slot)])));
    }

    #[test]
    fn two_runs_of_one_project_never_run_together_whatever_the_free_slots() {
        assert_eq!(plan(4, &["a1"], &["a2"]), (ids(&[]), waits(&[("a2", Wait::Project)])));
        assert_eq!(plan(4, &[], &["a1", "a2", "a3"]), (ids(&["a1"]), waits(&[("a2", Wait::Project), ("a3", Wait::Project)])));
        // Waiting for a slot before it, a run of its project still comes first.
        assert_eq!(plan(1, &["b1"], &["a1", "a2"]), (ids(&[]), waits(&[("a1", Wait::Slot), ("a2", Wait::Project)])));
    }

    #[test]
    fn a_run_waiting_for_its_project_never_holds_back_another_projects_run_asked_for_after_it() {
        assert_eq!(plan(2, &["a1"], &["a2", "b1"]), (ids(&["b1"]), waits(&[("a2", Wait::Project)])));
        // It takes no slot either: the slot left goes to the next project.
        assert_eq!(plan(3, &["a1"], &["a2", "a3", "b1", "c1", "d1"]), (ids(&["b1", "c1"]), waits(&[("a2", Wait::Project), ("a3", Wait::Project), ("d1", Wait::Slot)])));
    }

    #[test]
    fn more_ci_slots_start_more_runs_and_fewer_stop_none_of_those_running() {
        let running = ["a1", "b1"];
        assert_eq!(plan(2, &running, &["c1", "d1"]).0, ids(&[]));
        assert_eq!(plan(3, &running, &["c1", "d1"]).0, ids(&["c1"]));
        assert_eq!(plan(4, &running, &["c1", "d1"]).0, ids(&["c1", "d1"]));
        // Fewer slots than runs running: none starts until enough of them ended; none is stopped.
        assert_eq!(plan(1, &running, &["c1"]), (ids(&[]), waits(&[("c1", Wait::Slot)])));
        assert_eq!(plan(1, &["a1"], &["c1"]), (ids(&[]), waits(&[("c1", Wait::Slot)])));
        assert_eq!(plan(1, &[], &["c1"]), (ids(&["c1"]), waits(&[])));
        // No slot at all (never saved, and brought back to 1 when read): still one slot, never a stall.
        assert_eq!(plan(0, &[], &["c1", "d1"]), (ids(&["c1"]), waits(&[("d1", Wait::Slot)])));
        assert_eq!(plan(0, &["a1"], &["c1"]), (ids(&[]), waits(&[("c1", Wait::Slot)])));
    }

    #[test]
    fn with_two_ci_slots_runs_of_two_projects_that_share_a_ci_lock_run_one_after_the_other() {
        // Both list pg: b1 waits for it, though a slot is free.
        assert_eq!(plan_locked(2, &[], &["a1:pg", "b1:pg"]), (ids(&["a1"]), waits(&[("b1", lock("pg"))])));
        assert_eq!(plan_locked(2, &["a1:pg"], &["b1:pg"]), (ids(&[]), waits(&[("b1", lock("pg"))])));
        // a1 ended: b1 starts.
        assert_eq!(plan_locked(2, &[], &["b1:pg"]), (ids(&["b1"]), waits(&[])));
        // No name in common: they run together.
        assert_eq!(plan_locked(2, &[], &["a1:pg", "b1:redis"]), (ids(&["a1", "b1"]), waits(&[])));
        assert_eq!(plan_locked(2, &["a1:pg,port:80"], &["b1:redis"]), (ids(&["b1"]), waits(&[])));
        // One name in common out of several is enough, and the one held is the one named.
        assert_eq!(plan_locked(3, &["a1:pg,port:80"], &["b1:redis,port:80"]), (ids(&[]), waits(&[("b1", lock("port:80"))])));
    }

    #[test]
    fn a_run_waiting_for_a_ci_lock_takes_no_slot_and_never_holds_back_a_later_run_without_that_name() {
        // b1 waits for pg; c1, asked for after it, lists nothing in common and takes the free slot.
        assert_eq!(plan_locked(2, &["a1:pg"], &["b1:pg", "c1"]), (ids(&["c1"]), waits(&[("b1", lock("pg"))])));
        assert_eq!(plan_locked(2, &["a1:pg"], &["b1:pg", "c1:redis"]), (ids(&["c1"]), waits(&[("b1", lock("pg"))])));
        // With three slots, two later runs still start: the one waiting for its lock holds none.
        assert_eq!(plan_locked(3, &["a1:pg"], &["b1:pg", "c1", "d1"]), (ids(&["c1", "d1"]), waits(&[("b1", lock("pg"))])));
        // A run that waits for a slot names the slot, not a lock nothing holds.
        assert_eq!(plan_locked(1, &["a1:pg"], &["b1:redis"]), (ids(&[]), waits(&[("b1", Wait::Slot)])));
    }

    #[test]
    fn a_waiting_run_keeps_its_ci_locks_so_a_later_run_listing_one_of_them_never_starts_first() {
        // b1 waits for pg (a1 holds it) and also lists redis; c1, asked for after, lists redis: it waits for b1.
        assert_eq!(plan_locked(3, &["a1:pg"], &["b1:pg,redis", "c1:redis"]), (ids(&[]), waits(&[("b1", lock("pg")), ("c1", lock("redis"))])));
        // a1 ended: b1 starts, and c1 still waits, now for the run that holds redis.
        assert_eq!(plan_locked(3, &[], &["b1:pg,redis", "c1:redis"]), (ids(&["b1"]), waits(&[("c1", lock("redis"))])));
        // A run waiting for a slot keeps its locks too.
        assert_eq!(plan_locked(1, &["a1"], &["b1:pg", "c1:pg"]), (ids(&[]), waits(&[("b1", Wait::Slot), ("c1", lock("pg"))])));
        // A run waiting for its project keeps its locks as well.
        assert_eq!(plan_locked(2, &["a1"], &["a2:pg", "b1:pg"]), (ids(&[]), waits(&[("a2", Wait::Project), ("b1", lock("pg"))])));
    }

    #[test]
    fn a_running_run_holds_the_ci_locks_it_started_with_and_the_waiting_ones_have_their_projects_now() {
        // a1 started with pg and its project dropped it since: a1 still holds pg until it ends.
        assert_eq!(plan_locked(2, &["a1:pg"], &["b1:pg"]), (ids(&[]), waits(&[("b1", lock("pg"))])));
        // b's project dropped pg while b1 waited: the queue reads b1's locks as they are now, and it starts.
        assert_eq!(plan_locked(2, &["a1:pg"], &["b1"]), (ids(&["b1"]), waits(&[])));
        // b's project added pg while b1 waited: it waits for it now.
        assert_eq!(plan_locked(2, &["a1:pg"], &["b1:redis,pg"]), (ids(&[]), waits(&[("b1", lock("pg"))])));
    }

    // ---- A run that replaces another takes its place (#833) ----

    /// A queue with `running` running and `waiting` waiting, asked for in that order (ids as in [`entries`]).
    fn queue(running: &[&str], waiting: &[&str]) -> Queue<()> {
        let mut q = Queue::default();
        for e in entries(running) {
            let id = e.id.clone();
            q.ask(e, (), None);
            q.start(&id);
        }
        for e in entries(waiting) {
            q.ask(e, (), None);
        }
        q
    }

    /// The ids waiting, in the order they start.
    fn line(q: &Queue<()>) -> Vec<String> {
        q.waiting().into_iter().map(|e| e.id).collect()
    }

    fn ask(q: &mut Queue<()>, id: &str, replaces: Option<&str>) {
        q.ask(entries(&[id]).remove(0), (), replaces);
    }

    #[test]
    fn a_run_that_replaces_a_waiting_run_takes_its_place_and_the_replaced_one_leaves_it() {
        let mut q = queue(&["x1"], &["b1", "a1", "c1"]);
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["b1", "a2", "a1", "c1"]));
        // The replaced run is cancelled: the new one stays where it waited.
        q.leave("a1");
        assert_eq!(line(&q), ids(&["b1", "a2", "c1"]));
        // A run asked for after them all, replacing none, goes at the end.
        ask(&mut q, "d1", None);
        assert_eq!(line(&q), ids(&["b1", "a2", "c1", "d1"]));
        // And the queue starts them in that order.
        assert_eq!(schedule(1, &[], &q.waiting()).start, ids(&["b1"]));
    }

    #[test]
    fn a_run_that_replaces_a_running_run_is_the_next_to_start() {
        let mut q = queue(&["a1"], &["b1", "c1"]);
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["a2", "b1", "c1"]));
        // It waits for its project while the replaced run ends, holding back no other project's run.
        assert_eq!(schedule(2, &q.running, &q.waiting()), Plan { start: ids(&["b1"]), waits: waits(&[("a2", Wait::Project), ("c1", Wait::Slot)]) });
        q.leave("a1");
        // The slot it frees is its.
        assert_eq!(schedule(1, &q.running, &q.waiting()).start, ids(&["a2"]));
    }

    #[test]
    fn a_run_of_another_ticket_never_takes_a_place_nor_does_one_naming_a_run_not_in_the_queue() {
        let mut q = queue(&["x1"], &["a1", "b1"]);
        q.keep("a1");
        q.leave("a1");
        // b's next run names a run that isn't a's: it goes at the end, a's place stays kept.
        ask(&mut q, "b2", Some("b9"));
        ask(&mut q, "c1", None);
        assert_eq!(line(&q), ids(&["b1", "b2", "c1"]));
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["a2", "b1", "b2", "c1"]));
        // An empty queue: the run goes first, of course, and nothing is kept for a run that ended.
        let mut q = queue(&[], &[]);
        q.leave("a1");
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["a2"]));
    }

    #[test]
    fn a_run_a_change_round_cancelled_keeps_its_place_while_the_runs_behind_it_still_wait() {
        // a1 waited second: cancelled by a Change round, its place stays for a's next submit.
        let mut q = queue(&["x1"], &["b1", "a1", "c1", "d1"]);
        assert!(q.keep("a1"));
        q.leave("a1");
        assert_eq!(line(&q), ids(&["b1", "c1", "d1"]), "a kept place holds no run");
        ask(&mut q, "e1", None);
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["b1", "a2", "c1", "d1", "e1"]));

        // a1 ran: its place is the first.
        let mut q = queue(&["a1"], &["b1", "c1"]);
        q.keep("a1");
        q.leave("a1");
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["a2", "b1", "c1"]));
    }

    #[test]
    fn a_kept_place_goes_once_every_run_that_waited_behind_it_started() {
        let mut q = queue(&["x1"], &["a1", "b1"]);
        q.keep("a1");
        q.leave("a1");
        // c1 is asked for after the Change round: it doesn't keep the place.
        ask(&mut q, "c1", None);
        q.leave("x1");
        q.start("b1");
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["c1", "a2"]), "no run that waited behind it still waits: the end");

        // A run that waited behind it and was replaced since still holds it.
        let mut q = queue(&["x1"], &["a1", "b1"]);
        q.keep("a1");
        q.leave("a1");
        ask(&mut q, "b2", Some("b1"));
        q.leave("b1");
        ask(&mut q, "c1", None);
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["a2", "b2", "c1"]));
    }

    #[test]
    fn a_run_cancelled_for_a_pause_an_end_or_by_the_user_keeps_no_place() {
        // Cancelled without a Change round: its place goes with it.
        let mut q = queue(&["x1"], &["a1", "b1"]);
        q.leave("a1");
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["b1", "a2"]));
        // Kept by a Change round, then its Delivery paused: forgotten.
        let mut q = queue(&["x1"], &["a1", "b1"]);
        q.keep("a1");
        q.leave("a1");
        q.forget("a1");
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["b1", "a2"]));
        // Forgotten while it was still ending: nothing kept either.
        let mut q = queue(&["a1"], &["b1"]);
        q.keep("a1");
        q.forget("a1");
        q.leave("a1");
        ask(&mut q, "a2", Some("a1"));
        assert_eq!(line(&q), ids(&["b1", "a2"]));
        // A run no longer in the queue can't be kept.
        assert!(!q.keep("a1"));
    }

    #[test]
    fn replacements_one_after_the_other_keep_the_first_ones_place() {
        let mut q = queue(&["x1"], &["b1", "a1", "c1"]);
        // A reviewer's commits replace a1, then a Change round cancels their run, then the Dev's fix replaces it.
        ask(&mut q, "a2", Some("a1"));
        q.leave("a1");
        ask(&mut q, "d1", None);
        q.keep("a2");
        q.leave("a2");
        ask(&mut q, "e1", None);
        ask(&mut q, "a3", Some("a2"));
        assert_eq!(line(&q), ids(&["b1", "a3", "c1", "d1", "e1"]));
        // And again while it runs: first in line.
        q.leave("x1");
        q.start("b1");
        q.leave("b1");
        q.start("a3");
        ask(&mut q, "a4", Some("a3"));
        q.leave("a3");
        assert_eq!(line(&q), ids(&["a4", "c1", "d1", "e1"]));
    }

    // ---- A run runs again alone (#835) ----

    #[test]
    fn a_run_that_runs_again_alone_waits_for_those_running_and_none_starts_before_or_beside_it() {
        let mut q = queue(&["a1", "b1"], &["c1"]);
        assert!(q.beside("a1") && q.beside("b1"), "each ran beside the other");
        assert!(q.alone("a1", ()));
        assert_eq!(line(&q), ids(&["a1", "c1"]));
        // b1 still runs: a1 waits for it, and c1, with CI slots free, waits behind a1.
        assert_eq!(schedule(4, &q.running, &q.waiting()), Plan { start: ids(&[]), waits: waits(&[("a1", Wait::Alone), ("c1", Wait::Alone)]) });
        // A run asked for now goes behind it, even one that replaces the run running.
        ask(&mut q, "b2", Some("b1"));
        ask(&mut q, "d1", None);
        assert_eq!(line(&q), ids(&["a1", "b2", "c1", "d1"]));
        q.leave("b1");
        // Nothing runs: it starts, and nothing beside it.
        assert_eq!(schedule(4, &q.running, &q.waiting()), Plan { start: ids(&["a1"]), waits: waits(&[("b2", Wait::Alone), ("c1", Wait::Alone), ("d1", Wait::Alone)]) });
        q.start("a1");
        assert_eq!(schedule(4, &q.running, &q.waiting()), Plan { start: ids(&[]), waits: waits(&[("b2", Wait::Alone), ("c1", Wait::Alone), ("d1", Wait::Alone)]) });
        // It ended: the others start as before.
        q.leave("a1");
        assert_eq!(schedule(4, &q.running, &q.waiting()).start, ids(&["b2", "c1", "d1"]));
    }

    #[test]
    fn a_run_runs_beside_another_only_when_one_ran_with_it_and_two_that_run_again_alone_take_turns() {
        let mut q = queue(&["a1"], &["b1"]);
        assert!(!q.beside("a1"), "it ran alone so far");
        q.start("b1");
        assert!(q.beside("a1") && q.beside("b1"));
        // Both run again alone: the first to ask starts first, the other once it ended, never together.
        assert!(q.alone("b1", ()));
        assert!(q.alone("a1", ()));
        assert!(!q.alone("x9", ()), "a run that isn't running");
        assert_eq!(line(&q), ids(&["b1", "a1"]));
        assert_eq!(schedule(4, &q.running, &q.waiting()), Plan { start: ids(&["b1"]), waits: waits(&[("a1", Wait::Alone)]) });
        q.start("b1");
        assert_eq!(schedule(4, &q.running, &q.waiting()), Plan { start: ids(&[]), waits: waits(&[("a1", Wait::Alone)]) });
        q.leave("b1");
        assert!(!q.beside("b1"), "it left");
        assert_eq!(schedule(4, &q.running, &q.waiting()).start, ids(&["a1"]));
    }

    #[test]
    fn a_run_cancelled_while_it_waits_to_run_alone_frees_the_line_and_a_kept_place_never_passes_one_still_waiting() {
        let mut q = queue(&["a1", "b1", "c1"], &["d1"]);
        q.alone("a1", ());
        assert_eq!(schedule(4, &q.running, &q.waiting()).start, ids(&[]));
        // Cancelled while it waits (its Delivery paused): it leaves, and d1 starts beside those running.
        q.forget("a1");
        q.leave("a1");
        assert_eq!(schedule(4, &q.running, &q.waiting()), Plan { start: ids(&["d1"]), waits: waits(&[]) });

        // b1 waits to run alone and c1 too, behind it; a Change round cancels b1: its place is kept behind c1, and the
        // run that replaces it waits there.
        q.alone("b1", ());
        q.alone("c1", ());
        assert!(q.keep("b1"));
        q.leave("b1");
        ask(&mut q, "b2", Some("b1"));
        assert_eq!(line(&q), ids(&["c1", "b2", "d1"]));
        assert_eq!(schedule(4, &[], &q.waiting()), Plan { start: ids(&["c1"]), waits: waits(&[("b2", Wait::Alone), ("d1", Wait::Alone)]) });
    }

    fn timed(ids: &[(&str, Option<u64>)]) -> Vec<(Entry, Option<u64>)> {
        ids.iter().map(|(id, t)| (locked(&[id]).remove(0), *t)).collect()
    }

    const MIN: u64 = 60_000;

    #[test]
    fn a_usual_time_is_the_median_of_at_least_3_runs() {
        assert_eq!(usual(vec![]), None);
        assert_eq!(usual(vec![9 * MIN, 10 * MIN]), None);
        assert_eq!(usual(vec![12 * MIN, 9 * MIN, 10 * MIN]), Some(10 * MIN));
        // An even number: halfway between the middle two.
        assert_eq!(usual(vec![8 * MIN, 9 * MIN, 11 * MIN, 30 * MIN]), Some(10 * MIN));
    }

    #[test]
    fn the_start_is_estimated_by_playing_the_queue_forward_with_each_projects_usual_time() {
        // One slot: a1 has 4 min left, b1 takes 5: c1 starts in 9.
        assert_eq!(starts_in(1, &timed(&[("a1", Some(4 * MIN))]), &timed(&[("b1", Some(5 * MIN)), ("c1", Some(MIN))]), "c1"), Some(9 * MIN));
        // Next in line: when the run running ends.
        assert_eq!(starts_in(1, &timed(&[("a1", Some(4 * MIN))]), &timed(&[("b1", Some(5 * MIN))]), "b1"), Some(4 * MIN));
        // Two slots: b1 starts beside a1 at once, c1 takes the first slot to free.
        assert_eq!(starts_in(2, &timed(&[("a1", Some(4 * MIN))]), &timed(&[("b1", Some(2 * MIN)), ("c1", Some(MIN))]), "c1"), Some(2 * MIN));
        // Its own project: it waits for that run, not for the slot another project holds longer.
        assert_eq!(starts_in(2, &timed(&[("a1", Some(3 * MIN)), ("b1", Some(20 * MIN))]), &timed(&[("a2", Some(MIN))]), "a2"), Some(3 * MIN));
        // A CI lock: it waits for the run that holds it.
        let held = [(locked(&["a1:pg"]).remove(0), Some(6 * MIN))];
        let wants = [(locked(&["b1:pg"]).remove(0), Some(MIN))];
        assert_eq!(starts_in(4, &held, &wants, "b1"), Some(6 * MIN));
    }

    #[test]
    fn with_no_usual_time_for_a_run_before_it_or_one_past_its_own_there_is_no_estimate() {
        // a1 has no usual time, or ran past it.
        assert_eq!(starts_in(1, &timed(&[("a1", None)]), &timed(&[("b1", Some(MIN))]), "b1"), None);
        // b1, before it, has none.
        assert_eq!(starts_in(1, &timed(&[("a1", Some(MIN))]), &timed(&[("b1", None), ("c1", Some(MIN))]), "c1"), None);
        // Any run ahead: who is ahead is what the estimate is made of.
        assert_eq!(starts_in(2, &timed(&[("a1", Some(2 * MIN)), ("b1", None)]), &timed(&[("a2", Some(MIN))]), "a2"), None);
        // One behind it has none: it takes the slot b1 frees, and a2 still starts when a1 ends.
        assert_eq!(starts_in(2, &timed(&[("a1", Some(2 * MIN)), ("b1", Some(MIN))]), &timed(&[("a2", Some(MIN)), ("c1", None)]), "a2"), Some(2 * MIN));
    }

    #[test]
    fn a_place_in_line_reads_next_then_2nd_3rd_and_on() {
        assert_eq!([1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101, 111].map(in_line), ["next in line", "2nd in line", "3rd in line", "4th in line", "11th in line", "12th in line", "13th in line", "21st in line", "22nd in line", "23rd in line", "101st in line", "111th in line"]);
    }
}
