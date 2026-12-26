//! One CI slot more or one fewer, as Loft suggests on the Loft CI card (ADR 0012), from what it measured of the CI runs
//! on this machine ([`crate::ci_usage`]) in the last 7 days. [`suggest`] only reads the runs' records: nothing here
//! changes the number, which is the user's, and nothing is sent.

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::loft_ci::CiRun;

/// How far back a suggestion looks.
pub const DAYS: i64 = 7;
/// How long CI runs waited for a CI slot, added up, before one more is worth it.
const WAITED_MS: u64 = 30 * 60_000;
/// The machine's CPU while they waited, under which it has room for one more.
const IDLE_CPU: f64 = 0.5;
/// The share of the machine's memory that must stay free: under it with runs at once, one CI slot fewer.
const FREE: f64 = 0.1;

/// The number of CI slots suggested, and the numbers behind it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Suggestion {
    pub ci_slots: u32,
    #[serde(flatten)]
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// CI runs waited `waited_ms` for a CI slot, with the CPU at `cpu` (from 0 to 1) meanwhile, and there is memory for
    /// one more.
    More { waited_ms: u64, cpu: f64 },
    /// What went wrong with CI runs at once: the memory, when it fell too low, and how many ran past a timeout.
    Fewer { memory: Option<LowMemory>, timed_out: usize },
}

/// The least free memory with CI runs at once, as a share of the machine's, and how many ran then.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LowMemory {
    pub free: f64,
    pub runs: usize,
}

/// What `runs`, those of the last [`DAYS`] before `now`, say of the `slots` CI slots, `changed` being when the user last
/// changed them: what came before says nothing of this number. `total` is the machine's memory. One fewer wins over one
/// more. None without enough measures.
pub fn suggest(slots: u32, runs: &[CiRun], total: Option<u64>, changed: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Option<Suggestion> {
    let week = now - chrono::Duration::days(DAYS);
    let since = changed.map_or(week, |c| c.max(week));
    let counts = |at: &str| DateTime::parse_from_rfc3339(at).is_ok_and(|at| at >= since);
    let total = total.filter(|t| *t > 0);

    if slots > *crate::settings::CI_SLOTS.start() {
        // One that started before the change ran beside as many as the number before let.
        let ran = || runs.iter().filter(|r| r.started_at.as_deref().is_some_and(counts));
        let least = ran().filter_map(|r| r.usage.as_ref()?.beside.as_ref()).min_by_key(|b| b.min_free_mem_bytes);
        let memory = least.zip(total).map(|(b, total)| LowMemory { free: b.min_free_mem_bytes as f64 / total as f64, runs: b.runs }).filter(|m| m.free < FREE);
        let timed_out = ran().filter(|r| r.timed_out_beside()).count();
        if memory.is_some() || timed_out > 0 {
            return Some(Suggestion { ci_slots: slots - 1, why: Why::Fewer { memory, timed_out } });
        }
    }
    if slots >= *crate::settings::CI_SLOTS.end() {
        return None;
    }

    // One asked for before the change waited for the number before. A wait with no CPU read says nothing of the machine.
    let asked: Vec<&CiRun> = runs.iter().filter(|r| counts(&r.created_at)).collect();
    let waits: Vec<(u64, f64)> = asked.iter().filter_map(|r| r.waited.as_ref()).filter_map(|w| Some((w.slot_ms, w.slot_cpu?))).collect();
    let waited_ms: u64 = waits.iter().map(|(ms, _)| ms).sum();
    if waited_ms < WAITED_MS {
        return None;
    }
    let cpu = waits.iter().map(|(ms, cpu)| *ms as f64 * cpu).sum::<f64>() / waited_ms as f64;
    // Room for one more: a typical run on top of the least free memory while runs ran still leaves what must stay free,
    // or the next suggestion would be to take it back.
    let usages = || asked.iter().filter_map(|r| r.usage.as_ref());
    let free = usages().filter_map(|u| u.min_free_mem_bytes).min()?;
    let typical = crate::ci_queue::usual(asked.iter().filter(|r| r.state == "passed").filter_map(|r| r.usage.as_ref()?.peak_mem_bytes).collect())?;
    let room = free.saturating_sub(typical) as f64 >= total? as f64 * FREE;
    (cpu < IDLE_CPU && room).then_some(Suggestion { ci_slots: slots + 1, why: Why::More { waited_ms, cpu } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ci_usage::{Beside, Usage, Waited};
    use crate::loft_ci::tests::{line_run, took_cmd};

    const GB: u64 = 1 << 30;
    const MIN: u64 = 60_000;
    /// The machine's memory.
    const TOTAL: Option<u64> = Some(32 * GB);

    fn now() -> DateTime<Utc> {
        "2026-12-23T12:00:00Z".parse().unwrap()
    }

    fn days(n: i64) -> DateTime<Utc> {
        now() - chrono::Duration::days(n)
    }

    /// A CI run asked for and started at `at`, that waited `waited` minutes for a CI slot with the CPU at `cpu`, used 4 GB
    /// at most and left 20 GB free.
    fn run(at: DateTime<Utc>, waited: u64, cpu: f64) -> CiRun {
        CiRun {
            created_at: at.to_rfc3339(),
            started_at: Some(at.to_rfc3339()),
            usage: Some(Usage { peak_mem_bytes: Some(4 * GB), min_free_mem_bytes: Some(20 * GB), ..Default::default() }),
            waited: Some(Waited { slot_ms: waited * MIN, slot_cpu: Some(cpu), ..Default::default() }),
            ..line_run("run", "kiln", "passed")
        }
    }

    /// Three that waited 30 minutes in all, with the CPU at 30%.
    fn waited() -> Vec<CiRun> {
        vec![run(days(1), 10, 0.3), run(days(2), 10, 0.3), run(days(3), 10, 0.3)]
    }

    /// One that ran at `at` beside another, the least free memory then being `free`.
    fn beside(at: DateTime<Utc>, free: u64) -> CiRun {
        let mut r = run(at, 0, 0.0);
        r.beside = true;
        r.usage.as_mut().unwrap().beside = Some(Beside { min_free_mem_bytes: free, runs: 2 });
        r
    }

    /// One whose command ran past its timeout beside another, then passed alone.
    fn timed_out(at: DateTime<Utc>) -> CiRun {
        CiRun { alone: true, first: Some(vec![took_cmd("test", "timed_out", MIN)]), ..beside(at, 20 * GB) }
    }

    fn one_more(runs: &[CiRun]) -> bool {
        let s = suggest(1, runs, TOTAL, None, now());
        assert!(s.as_ref().is_none_or(|s| s.ci_slots == 2 && matches!(s.why, Why::More { .. })), "{s:?}");
        s.is_some()
    }

    #[test]
    fn suggests_one_more_after_30_minutes_waiting_for_a_slot_with_the_cpu_under_half_and_memory_for_one_more() {
        // Each wait counts for as long as it was: 20 minutes at 20% and 40 at 41%.
        let runs = [run(days(1), 20, 0.2), run(days(2), 40, 0.41), run(days(3), 0, 0.9)];
        let s = suggest(1, &runs, TOTAL, None, now()).unwrap();
        let Why::More { waited_ms, cpu } = s.why else { panic!("{s:?}") };
        assert_eq!((s.ci_slots, waited_ms, (cpu * 1000.0).round()), (2, 60 * MIN, 340.0));

        assert!(one_more(&waited()), "30 minutes are enough");
        let mut less = waited();
        less[0].waited.as_mut().unwrap().slot_ms -= 1;
        assert!(!one_more(&less), "under 30 minutes");
        assert!(!one_more(&waited().into_iter().map(|r| CiRun { created_at: days(8).to_rfc3339(), ..r }).collect::<Vec<_>>()), "before the last 7 days");
        assert!(!one_more(&[run(days(1), 30, 0.5), run(days(1), 0, 0.0), run(days(1), 0, 0.0)]), "the CPU at half");
        assert_eq!(suggest(64, &waited(), TOTAL, None, now()), None, "no more than the most there can be");
    }

    #[test]
    fn a_wait_for_the_project_a_ci_lock_or_a_run_alone_never_suggests_one_more() {
        let other = |change: fn(&mut Waited)| {
            waited().into_iter().map(|mut r| {
                let w = r.waited.as_mut().unwrap();
                *w = Waited { slot_cpu: Some(0.1), ..Default::default() };
                change(w);
                r
            }).collect::<Vec<_>>()
        };
        for change in [(|w| w.project_ms = 90 * MIN) as fn(&mut Waited), |w| w.lock_ms = 90 * MIN, |w| w.alone_ms = 90 * MIN] {
            assert!(!one_more(&other(change)));
        }
        assert!(one_more(&other(|w| w.slot_ms = 90 * MIN)));
    }

    #[test]
    fn one_more_needs_memory_for_a_typical_run_with_a_tenth_left() {
        let with = |free: u64, peaks: [u64; 3]| {
            let mut runs = waited();
            for (r, peak) in runs.iter_mut().zip(peaks) {
                r.usage.as_mut().unwrap().peak_mem_bytes = Some(peak * GB);
            }
            runs[1].usage.as_mut().unwrap().min_free_mem_bytes = Some(free * GB);
            one_more(&runs)
        };
        // 32 GB, 3.2 of them left free. The typical run is the median one.
        assert!(with(8, [4, 4, 4]));
        assert!(with(8, [4, 1, 30]));
        assert!(!with(7, [4, 4, 4]), "4 more would leave 3");
        assert!(!with(3, [4, 4, 4]), "less than one takes");
        // Only runs that passed say what a run takes: one that failed or was cancelled may have stopped early.
        for state in ["failed", "cancelled", "error"] {
            let mut runs = waited();
            runs[0].state = state.into();
            assert!(!one_more(&runs), "two runs that passed and one {state} say no typical one");
        }
    }

    #[test]
    fn suggests_one_fewer_when_memory_fell_under_a_tenth_with_runs_at_once_or_one_timed_out_beside_another() {
        let fewer = |slots, runs: &[CiRun]| suggest(slots, runs, TOTAL, None, now());
        let low = beside(days(1), 2 * GB);
        let memory = Some(LowMemory { free: 0.0625, runs: 2 });
        let says = |ci_slots, memory, timed_out| Some(Suggestion { ci_slots, why: Why::Fewer { memory, timed_out } });
        assert_eq!(fewer(2, &[low.clone(), beside(days(2), 3 * GB)]), says(1, memory.clone(), 0), "the least counts");
        assert_eq!(fewer(3, &[timed_out(days(1)), timed_out(days(2))]), says(2, None, 2));
        assert_eq!(fewer(2, &[low.clone(), timed_out(days(1))]), says(1, memory, 1));
        assert_eq!(fewer(1, &[low.clone(), timed_out(days(1))]), None, "there's no fewer than one");
        assert_eq!(fewer(2, &[beside(days(1), 4 * GB)]), None, "an eighth left");
        assert_eq!(fewer(2, &[beside(days(8), GB), timed_out(days(8))]), None, "before the last 7 days");

        // Memory that ran low while it ran alone, and a timeout with nothing beside it, aren't the CI slots'.
        let mut alone = run(days(1), 0, 0.0);
        alone.usage.as_mut().unwrap().min_free_mem_bytes = Some(GB);
        let slow = CiRun { state: "failed".into(), commands: vec![took_cmd("test", "timed_out", MIN)], ..run(days(1), 0, 0.0) };
        assert_eq!(fewer(2, &[alone, slow.clone()]), None);
        // Not run again (a recipe the Lead tried), it still timed out beside another.
        assert_eq!(fewer(2, &[CiRun { beside: true, tried: true, ..slow.clone() }]), says(1, None, 1));
        // It failed beside another, and timed out only when it ran again alone.
        assert_eq!(fewer(2, &[CiRun { beside: true, alone: true, first: Some(vec![took_cmd("test", "failed", MIN)]), ..slow }]), None);
    }

    #[test]
    fn one_fewer_wins_over_one_more() {
        let mut runs = waited();
        assert_eq!(suggest(2, &runs, TOTAL, None, now()).unwrap().ci_slots, 3);
        runs.push(timed_out(days(1)));
        assert_eq!(suggest(2, &runs, TOTAL, None, now()).unwrap().ci_slots, 1);
    }

    #[test]
    fn only_what_came_after_the_user_changed_the_number_counts() {
        let runs = waited();
        let at = |slots, runs: &[CiRun], changed| suggest(slots, runs, TOTAL, Some(changed), now()).map(|s| s.ci_slots);
        assert_eq!(at(1, &runs, days(4)), Some(2));
        assert_eq!(at(1, &runs, days(2) + chrono::Duration::hours(1)), None, "two of the waits were before");
        let low = [beside(days(1), GB), timed_out(days(1))];
        assert_eq!(at(2, &low, days(2)), Some(1));
        assert_eq!(at(2, &low, now()), None);
        // Asked for before the change and started after it: it ran with the new number, but waited for the old one.
        let across = |r: CiRun| CiRun { created_at: days(3).to_rfc3339(), started_at: Some(days(1).to_rfc3339()), ..r };
        assert_eq!(at(2, &[across(timed_out(days(1)))], days(2)), Some(1));
        assert_eq!(at(1, &waited().into_iter().map(across).collect::<Vec<_>>(), days(2)), None);
    }

    #[test]
    fn without_enough_measures_nothing_is_suggested() {
        assert!(!one_more(&[]));
        assert!(!one_more(&[run(days(1), 90, 0.1), run(days(1), 0, 0.0)]), "two runs say no typical one");
        let without = |change: fn(&mut CiRun)| {
            let mut runs = waited();
            runs.iter_mut().for_each(change);
            one_more(&runs)
        };
        assert!(without(|_| {}));
        assert!(!without(|r| r.waited = None));
        assert!(!without(|r| r.waited.as_mut().unwrap().slot_cpu = None));
        assert!(!without(|r| r.usage = None));
        assert!(!without(|r| r.usage.as_mut().unwrap().peak_mem_bytes = None));
        assert!(!without(|r| r.usage.as_mut().unwrap().min_free_mem_bytes = None));
        assert_eq!(suggest(1, &waited(), None, None, now()), None, "the machine's memory can't be read");
        assert_eq!(suggest(2, &[beside(days(1), GB)], None, None, now()), None);
    }
}
