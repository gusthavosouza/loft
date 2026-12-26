//! A project's Loft CI over the last 30 days, for its Project page: the time lost to its queue, to cancelled runs and
//! to runs done again, and its flaky checks. [`history`] only reads the runs' records: nothing here opens a ticket or a
//! Follow-up.

use serde::Serialize;

use crate::db::Delivery;
use crate::loft_ci::CiRun;

/// A wait under this with no reason recorded is only what starting a CI run takes.
const STARTED_AT_ONCE_MS: u64 = 1000;

/// The last days of a project's CI runs.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct History {
    /// How many CI runs, those queued or running too.
    pub runs: usize,
    pub lost: Lost,
    /// Each check that was flaky ([`CiRun::flaky`]), the one that was most often first.
    pub flaky: Vec<FlakyCheck>,
}

/// The time lost, in milliseconds, each part apart from the others.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Lost {
    /// In the queue, by reason. None, not zero, when no run recorded its reasons.
    pub slot_ms: Option<u64>,
    pub project_ms: Option<u64>,
    pub lock_ms: Option<u64>,
    /// In the queue, for the runs from before Loft recorded the reason.
    pub unrecorded_ms: u64,
    /// What cancelled runs ran before they were cancelled.
    pub cancelled_ms: u64,
    /// The second attempt of runs done again (from scratch, or alone after a timeout), and the waits for a run to run
    /// again alone.
    pub again_ms: u64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct FlakyCheck {
    pub name: String,
    /// The runs it failed in, then passed when Loft ran them again from scratch, newest first.
    pub runs: Vec<FlakyRun>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FlakyRun {
    pub id: String,
    pub sha: String,
    /// When it ended.
    pub at: String,
    /// What it was for, as in the queue: `ticket` or `final_review`, with its `number` (the ticket's, or the spec PR's),
    /// or `other`, with none.
    pub kind: &'static str,
    pub number: Option<i64>,
}

/// What `runs`, those a project asked for in the period, say. A recipe its Lead tried isn't the project's: it counts in
/// nothing.
pub fn history(runs: &[CiRun], deliveries: &[Delivery]) -> History {
    let mut h = History::default();
    for run in runs.iter().filter(|r| !r.tried) {
        h.runs += 1;
        h.lost.add(run);
        for name in run.flaky() {
            let (kind, number) = asked_by(deliveries, run);
            let found = FlakyRun { id: run.id.clone(), sha: run.sha.clone(), at: run.ended_at.clone().unwrap_or_else(|| run.created_at.clone()), kind, number };
            match h.flaky.iter_mut().find(|f| f.name == name) {
                Some(f) => f.runs.push(found),
                None => h.flaky.push(FlakyCheck { name: name.into(), runs: vec![found] }),
            }
        }
    }
    let when = |r: &FlakyRun| ms(&r.at);
    for f in &mut h.flaky {
        f.runs.sort_by_key(|r| std::cmp::Reverse(when(r)));
    }
    h.flaky.sort_by_key(|f| std::cmp::Reverse((f.runs.len(), when(&f.runs[0]))));
    h
}

impl Lost {
    fn add(&mut self, run: &CiRun) {
        let cancelled = run.state == "cancelled";
        // In line: until it started, or was cancelled there. One Loft stopped before then never says how long.
        let left = run.started_at.as_deref().or(run.ended_at.as_deref()).and_then(ms);
        let queued = left.zip(ms(&run.created_at)).map_or(0, |(left, asked)| (left - asked).max(0) as u64);
        if let Some(w) = &run.waited {
            for (part, took) in [(&mut self.slot_ms, w.slot_ms), (&mut self.project_ms, w.project_ms), (&mut self.lock_ms, w.lock_ms)] {
                *part = Some(part.unwrap_or(0) + took);
            }
            // A cancelled run's own wait to run again alone is in what it ran, below: only its wait in line is apart.
            let in_line = queued.saturating_sub(w.slot_ms + w.project_ms + w.lock_ms);
            self.again_ms += if cancelled { w.alone_ms.min(in_line) } else { w.alone_ms };
        } else if queued >= STARTED_AT_ONCE_MS {
            self.unrecorded_ms += queued;
        }
        if cancelled {
            self.cancelled_ms += run.duration_ms.unwrap_or(0);
        } else if run.first.is_some() {
            self.again_ms += run.commands.iter().filter_map(|c| c.duration_ms).sum::<u64>();
        }
    }
}

/// What `run` was for: the ticket or the final review whose CI run it is, or was. A ticket that moved on to another run
/// is still known by its flaky checks, recorded with the run's commit, or by its commits.
fn asked_by(deliveries: &[Delivery], run: &CiRun) -> (&'static str, Option<i64>) {
    let now = deliveries.iter().find_map(|d| d.tickets.iter().find(|t| t.loft_ci == run.id)).map(|t| t.number);
    if let Some(n) = now {
        return ("ticket", Some(n));
    }
    if let Some(d) = deliveries.iter().find(|d| d.final_loft_ci == run.id) {
        return (crate::delivery::final_run_kind(d), d.pr.or((!d.local).then_some(d.spec)));
    }
    let mine = || deliveries.iter().filter(|d| d.project.trim() == run.project.trim());
    let marked = mine().flat_map(|d| &d.flaky).find(|f| f.head == run.sha && f.job.starts_with("Loft CI: ")).and_then(|f| f.tickets.first().copied());
    let before = marked.or_else(|| mine().flat_map(|d| &d.tickets).find(|t| t.commits.contains(&run.sha)).map(|t| t.number));
    (if before.is_some() { "ticket" } else { "other" }, before)
}

fn ms(at: &str) -> Option<i64> {
    Some(chrono::DateTime::parse_from_rfc3339(at).ok()?.timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ci_usage::Waited;
    use crate::loft_ci::tests::{line_run, took_cmd};

    const MIN: u64 = 60_000;

    /// `mins` minutes into the day.
    fn at(mins: i64) -> String {
        let day: chrono::DateTime<chrono::Utc> = "2026-12-20T00:00:00Z".parse().unwrap();
        (day + chrono::Duration::minutes(mins)).to_rfc3339()
    }

    /// A run asked for at minute 0 that started at minute `started` and ran `ran` minutes, with no reason recorded for
    /// its wait, as an older Loft left it.
    fn old(id: &str, state: &str, started: i64, ran: i64) -> CiRun {
        CiRun { created_at: at(0), started_at: Some(at(started)), ended_at: Some(at(started + ran)), duration_ms: Some(ran as u64 * MIN), ..line_run(id, "kiln", state) }
    }

    /// [`old`], with what it waited for: a CI slot, its own project, a CI lock and a run running again alone.
    fn new(id: &str, state: &str, waited: [u64; 4], ran: i64) -> CiRun {
        let [slot, project, lock, alone] = waited.map(|m| m * MIN);
        let waited = Some(Waited { slot_ms: slot, project_ms: project, lock_ms: lock, alone_ms: alone, slot_cpu: None });
        CiRun { waited, ..old(id, state, ((slot + project + lock + alone) / MIN) as i64, ran) }
    }

    /// `run` done again: `first` as its first attempt, `then` as its last.
    fn again(run: CiRun, first: Vec<crate::loft_ci::CommandRun>, then: Vec<crate::loft_ci::CommandRun>) -> CiRun {
        CiRun { first: Some(first), commands: then, ..run }
    }

    fn mins(ms: u64) -> u64 {
        ms / MIN
    }

    #[test]
    fn the_time_in_the_queue_adds_up_by_reason() {
        let h = history(&[new("a", "passed", [10, 5, 0, 0], 9), new("b", "failed", [2, 0, 3, 0], 9)], &[]);
        assert_eq!(h.runs, 2);
        assert_eq!(h.lost, Lost { slot_ms: Some(12 * MIN), project_ms: Some(5 * MIN), lock_ms: Some(3 * MIN), ..Default::default() });
    }

    #[test]
    fn old_runs_count_their_wait_with_no_reason_and_the_reasons_are_absent_not_zero() {
        let h = history(&[old("a", "passed", 7, 9), old("b", "cancelled", 1, 4)], &[]);
        assert_eq!(h.lost, Lost { slot_ms: None, project_ms: None, lock_ms: None, unrecorded_ms: 8 * MIN, cancelled_ms: 4 * MIN, again_ms: 0 });
        // Cancelled in the queue: it waited until then. Queued now, or when Loft stopped: nothing tells how long.
        let gone = CiRun { started_at: None, ended_at: Some(at(6)), duration_ms: None, ..old("c", "cancelled", 0, 0) };
        let stopped = CiRun { started_at: None, ended_at: None, duration_ms: None, ..old("d", "error", 0, 0) };
        let h = history(&[gone, stopped, line_run("e", "kiln", "queued")], &[]);
        assert_eq!((h.runs, h.lost), (3, Lost { unrecorded_ms: 6 * MIN, ..Default::default() }));
        // Beside new ones, each counts where it can. One that started at once didn't wait.
        let quick = CiRun { started_at: Some("2026-12-20T00:00:00.400Z".into()), ..old("f", "passed", 0, 9) };
        let h = history(&[old("a", "passed", 7, 9), new("b", "passed", [0, 2, 0, 0], 9), quick], &[]);
        assert_eq!(h.lost, Lost { slot_ms: Some(0), project_ms: Some(2 * MIN), lock_ms: Some(0), unrecorded_ms: 7 * MIN, ..Default::default() });
    }

    #[test]
    fn a_cancelled_run_loses_what_it_ran_and_one_done_again_its_second_attempt() {
        let flaky = again(old("a", "passed", 0, 20), vec![took_cmd("test", "failed", 8 * MIN)], vec![took_cmd("lint", "passed", MIN), took_cmd("test", "passed", 9 * MIN)]);
        let red = again(old("b", "failed", 0, 20), vec![took_cmd("test", "failed", 8 * MIN)], vec![took_cmd("test", "failed", 6 * MIN)]);
        let h = history(&[flaky, red, old("c", "cancelled", 0, 5), old("d", "failed", 0, 30)], &[]);
        assert_eq!((mins(h.lost.again_ms), mins(h.lost.cancelled_ms)), (16, 5));
    }

    #[test]
    fn a_wait_to_run_again_alone_is_a_run_done_agains_and_no_time_counts_twice() {
        // One waited 4 minutes behind a run that ran again alone, another 3 to run again alone itself.
        let behind = new("a", "passed", [0, 0, 0, 4], 9);
        let itself = again(CiRun { started_at: Some(at(0)), ..new("b", "passed", [0, 0, 0, 3], 9) }, vec![took_cmd("test", "timed_out", MIN)], vec![took_cmd("test", "passed", 2 * MIN)]);
        assert_eq!(mins(history(&[behind, itself], &[]).lost.again_ms), 4 + 3 + 2);
        // Cancelled in its second attempt, its 12 minutes have its first attempt, its own wait and its second one.
        let cut = again(CiRun { started_at: Some(at(1)), ..new("c", "cancelled", [1, 0, 0, 3], 12) }, vec![took_cmd("test", "timed_out", MIN)], vec![took_cmd("test", "cancelled", 2 * MIN)]);
        let lost = history(&[cut], &[]).lost;
        assert_eq!((lost.slot_ms.map(mins), mins(lost.cancelled_ms), mins(lost.again_ms)), (Some(1), 12, 0));
    }

    /// A run that failed `checks`, then passed from scratch, ended at minute `ended`.
    fn flaky(id: &str, checks: &[&str], ended: i64) -> CiRun {
        let run = |state: &str| checks.iter().map(|c| took_cmd(c, state, MIN)).collect();
        CiRun { sha: format!("{id}-sha"), ..again(old(id, "passed", 0, ended), run("failed"), run("passed")) }
    }

    #[test]
    fn flaky_checks_are_listed_most_often_first_with_their_runs_newest_first() {
        let red = again(old("red", "failed", 0, 9), vec![took_cmd("lint", "failed", MIN)], vec![took_cmd("lint", "failed", MIN)]);
        let h = history(&[flaky("a", &["web"], 90), flaky("b", &["backend"], 10), flaky("c", &["backend", "docs"], 20), red, old("d", "passed", 0, 9)], &[]);
        let listed: Vec<(&str, Vec<&str>)> = h.flaky.iter().map(|f| (f.name.as_str(), f.runs.iter().map(|r| r.id.as_str()).collect())).collect();
        assert_eq!(listed, [("backend", vec!["c", "b"]), ("web", vec!["a"]), ("docs", vec!["c"])], "one that failed again isn't flaky");
        assert_eq!(h.flaky[0].runs[0], FlakyRun { id: "c".into(), sha: "c-sha".into(), at: at(20), kind: "other", number: None });
    }

    #[test]
    fn a_flaky_run_says_the_ticket_or_the_final_review_it_was_for_even_after_the_ticket_moved_on() {
        let delivery = |project: &str| -> Delivery { serde_json::from_value(serde_json::json!({ "repo": format!("octo/{project}"), "project": project, "spec": 400, "state": "running", "created_at": "" })).unwrap() };
        let ticket = |n: i64, run: &str, commits: &[&str]| crate::db::DeliveryTicket { loft_ci: run.into(), commits: commits.iter().map(|c| c.to_string()).collect(), ..crate::db::DeliveryTicket::new(n, "", vec![], "review") };
        let mut kiln = delivery("kiln");
        kiln.pr = Some(402);
        kiln.final_loft_ci = "final".into();
        kiln.tickets = vec![ticket(417, "now", &[]), ticket(418, "newer", &["committed-sha"]), ticket(419, "newest", &[])];
        kiln.flaky = vec![crate::db::Flaky { at: at(0), head: "marked-sha".into(), job: "Loft CI: test".into(), url: String::new(), tickets: vec![419] }];
        let mut atlas = delivery("atlas");
        atlas.tickets = vec![ticket(12, "", &["elsewhere-sha"])];
        (atlas.pr, atlas.final_loft_ci, atlas.final_every_check) = (Some(88), "every".into(), true);
        let runs = ["now", "final", "committed", "marked", "elsewhere", "every"].map(|id| flaky(id, &["test"], 5));
        let h = history(&runs, &[atlas, kiln]);
        let mut named: Vec<_> = h.flaky[0].runs.iter().map(|r| (r.id.as_str(), r.kind, r.number)).collect();
        named.sort();
        assert_eq!(named, [("committed", "ticket", Some(418)), ("elsewhere", "other", None), ("every", "every_check", Some(88)), ("final", "final_review", Some(402)), ("marked", "ticket", Some(419)), ("now", "ticket", Some(417))]);
    }

    #[test]
    fn a_recipe_the_lead_tried_counts_in_nothing() {
        let tried = CiRun { tried: true, ..flaky("try", &["test"], 9) };
        let waited = CiRun { tried: true, ..new("waited", "cancelled", [5, 5, 5, 5], 9) };
        assert_eq!(history(&[tried, waited], &[]), History::default());
    }
}
