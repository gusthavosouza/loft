//! Deliveries: Loft running a spec's tickets from published to merged, with no agent coordinating it. The
//! Dev builds one ticket at a time, and starts the next unblocked one while its last is in review. The
//! record (`db::Delivery`) is written when the spec is published and its tickets added as they are; "Start
//! delivery" on the end-of-planning card, or on a spec's or a standalone ticket's issue page, starts the
//! first one. A spec published earlier gets its record from GitHub there.

use axum::Json;
use chrono::{DateTime, Utc};
use axum::extract::{Path, State};
use serde_json::{Value, json};

use crate::api::{ApiResult, bad, not_found};
use crate::db::{ChangeRound, Delivery, DeliveryTicket, Question, WAIT_USER};
use crate::loft_ci::Replaces;
use crate::state::AppState;
use crate::sys::Canonical;

/// Has Loft track the Delivery's PR, owned by its Dev or else its planner, so its card shows and checkers can
/// set verdicts on it. A PR Loft already tracks keeps its owner and is read again: the planner, when it was
/// opened before a Dev was assigned, which is the same team.
pub async fn track_pr(state: &AppState, d: &Delivery) {
    let Some(pr) = d.pr else { return };
    if let Ok(Some(known)) = state.db.pull_request_by_number(&d.repo, pr) {
        let _ = crate::prs::refresh(state, &known.id).await;
        return;
    }
    let owner = [&d.dev, &d.planner].into_iter().find(|id| !id.is_empty() && matches!(state.db.get_agent(id), Ok(Some(_))));
    if let Some(owner) = owner
        && let Err(e) = crate::prs::register(state, owner, &d.repo, pr, None).await
    {
        tracing::warn!("delivery {}#{}: couldn't track PR #{pr}: {e}", d.repo, d.spec);
    }
}

/// As ticket #n of `d` starts with `dev`: Loft tracks the Delivery's PR from now on, owned by `dev`, and has read it, so
/// a submit is checked against its base (#886). At Start it may have had no owner: a spec no agent of this Loft
/// published has no planner. A PR Loft already read keeps its owner and its card, and isn't read again. When Loft can't,
/// the log says why and the ticket starts anyway.
async fn track_pr_for(state: &AppState, d: &Delivery, n: i64, dev: &str) {
    if d.local {
        return;
    }
    let warn = |what: &str, why: &str| tracing::warn!("delivery {}#{}: #{n} starts, but Loft couldn't track {what}: {why}", d.repo, d.spec);
    let Some(pr) = d.pr else { return warn("its PR", "the Delivery has none recorded") };
    let read = match tracked_pr(state, d) {
        Some(known) if !known.state.is_empty() => return,
        Some(known) => crate::prs::refresh(state, &known.id).await,
        None => crate::prs::register(state, dev, &d.repo, pr, None).await,
    };
    let why = match read {
        Ok(p) if !p.state.is_empty() => return,
        Ok(p) => p.error.unwrap_or_else(|| "GitHub hasn't answered for it yet".into()),
        Err(e) => e.to_string(),
    };
    warn(&format!("PR #{pr}"), &why);
}

/// Whether `d` still has work before its PR may be ready: it isn't done, whatever it's doing (not started, building,
/// in its final review, stalled, paused or waiting for the user), or it was done and a ticket is open again.
fn unfinished(d: &Delivery) -> bool {
    !matches!(d.state.as_str(), "ready" | "merged" | "settled") || d.tickets.iter().any(|t| t.state != "closed")
}

/// Whether PR #pr of `repo` is a Delivery's that hasn't finished (#887): only that Delivery marks it ready, once its
/// tickets close (`planning::mark_ready`). Its verdict labels are each about one ticket, not the whole PR. When the
/// records can't be read, it's taken as one: the PR stays a draft until the next read.
pub(crate) fn holds_draft(state: &AppState, repo: &str, pr: i64) -> bool {
    match state.db.deliveries_of_pr(repo, pr) {
        Ok(ds) => ds.iter().any(unfinished),
        Err(e) => {
            tracing::warn!("{repo}#{pr} stays a draft: couldn't read whether it's a Delivery's: {e}");
            true
        }
    }
}

/// On start-up: tracks the PRs of Deliveries not yet settled, opened before Loft tracked them.
pub async fn track_open_prs(state: AppState) {
    for s in ["planned", "running", "final_review", "final_fixes", "needs_human", "stalled", "paused"] {
        for d in state.db.deliveries_in_state(s).unwrap_or_default() {
            track_pr(&state, &d).await;
        }
    }
}

/// The Delivery of spec #spec on `repo`, made when the spec is published, with its branch. A record
/// already there keeps what it has, and gets the branch if it had none.
pub fn record_spec(state: &AppState, repo: &str, spec: i64, project: &str, planner: &str, branch: &str) {
    locked(repo, spec, || {
        let d = match state.db.get_delivery(repo, spec) {
            Ok(Some(mut d)) => {
                if d.branch.is_empty() {
                    d.branch = branch.into();
                }
                if d.project.is_empty() {
                    (d.project, d.planner) = (project.into(), planner.into());
                    d.group = group_for(&state.db.list_agents().unwrap_or_default(), project, planner);
                }
                d
            }
            Ok(None) => Delivery {
                repo: repo.into(),
                spec,
                project: project.into(),
                planner: planner.into(),
                group: group_for(&state.db.list_agents().unwrap_or_default(), project, planner),
                branch: branch.into(),
                pr: None,
                state: "planned".into(),
                resume_to: String::new(),
                stall_reason: String::new(),
                stall_resets_at: String::new(),
                stalled_at: String::new(),
                stalled_on: vec![],
                stall_ask: None,
                questions: vec![],
                lead_resumes: vec![],
                brake: String::new(),
                auto_resumes: vec![],
                quiet: false,
                taken_by: String::new(),
                kept_label: vec![],
                opened: false,
                done_at: String::new(),
                started_at: String::new(),
                ended_at: String::new(),
                final_change_rounds: vec![],
                unchecked: vec![],
                ready_retry: false,
                merge_closed: false,
                pr_ended: String::new(),
                tickets: vec![],
                current: None,
                dev: String::new(),
                final_rounds: 0,
                final_ci: String::new(),
                final_ci_since: String::new(),
                final_ci_fix: String::new(),
                ready_runs: None,
                final_no_ci: String::new(),
                actions_runs: Default::default(),
                reviewed_to: String::new(),
                draft_again: None,
                billing: None,
                infra: None,
                ci_rerun: None,
                flaky: vec![],
                infra_failures: vec![],
                recipe_changes: vec![],
                recipe_step: String::new(),
                recipe_step_why: String::new(),
                ci_mode: None,
                final_loft_ci: String::new(),
                final_every_check: false,
                final_loft_ci_error: String::new(),
                ci_queued_since: String::new(),
                ci_head: String::new(),
                ci_head_seen: String::new(),
                workflows: None,
                last_notes: String::new(),
                migrated: false,
                standalone: false,
                local: false,
                spec_id: String::new(),
                base: String::new(),
                bases: Default::default(),
                title: String::new(),
                design: None,
                created_at: crate::db::now(),
            },
            Err(e) => return tracing::warn!("delivery {repo}#{spec}: {e}"),
        };
        if state.db.save_delivery(&d).is_ok() {
            changed(state, &d);
        }
    });
}

/// Tells the clients showing the Delivery that it changed.
fn changed(state: &AppState, d: &Delivery) {
    state.emit(crate::state::Event::Delivery { repo: d.repo.clone(), spec: d.spec });
}

/// The Delivery of standalone ticket #n on `repo`, its only ticket, on the branch `ticket/<N>-<slug>`.
/// One already there is left as it is. The branch and its PR are made when the Delivery starts.
pub fn record_standalone(state: &AppState, repo: &str, n: i64, title: &str, project: &str, planner: &str) {
    if !matches!(state.db.get_delivery(repo, n), Ok(None)) {
        return;
    }
    record_spec(state, repo, n, project, planner, &crate::planning::ticket_branch(n, title));
    update(state, repo, n, |d| d.standalone = true);
    record_ticket(state, repo, n, n, title, vec![]);
}

/// The `repo` key of a plan kept in Loft in `project`.
pub fn local_repo(project: &str) -> String {
    format!("loft:{}", project.trim())
}

/// The Delivery of the plan kept in Loft whose spec is Loft issue `spec_id`.
pub fn local_of(state: &AppState, project: &str, spec_id: &str) -> Option<Delivery> {
    state.db.deliveries(&local_repo(project), false).ok()?.into_iter().find(|d| d.spec_id == spec_id)
}

/// The Delivery kept in Loft whose spec (or standalone ticket) is Loft issue `id`, in whichever project it
/// started: one whose issue moved to another project since keeps it.
pub(crate) fn local_of_issue(state: &AppState, id: &str) -> Option<Delivery> {
    state.db.all_deliveries().ok()?.into_iter().find(|d| d.local && d.spec_id == id)
}

/// The Delivery of a plan kept in Loft, made when its spec is saved: the next number in the project, and
/// the spec branch `spec/<number>-<slug>` it gets in the project's own repo when it starts.
pub fn record_local_spec(state: &AppState, project: &str, spec_id: &str, title: &str, planner: &str) {
    if local_of(state, project, spec_id).is_some() {
        return;
    }
    let repo = local_repo(project);
    let n = state.db.deliveries(&repo, false).unwrap_or_default().iter().map(|d| d.spec).max().unwrap_or(0) + 1;
    record_spec(state, &repo, n, project.trim(), planner, &crate::planning::spec_branch(n, title));
    update(state, &repo, n, |d| (d.local, d.spec_id, d.title) = (true, spec_id.into(), title.into()));
}

/// Adds a ticket of a plan kept in Loft to its Delivery: numbered in the plan, blocked by the tickets with
/// the Loft issues `blocked_by`, changing `repo` inside the project folder (empty: the folder itself). One
/// already there is left as it is, but takes a `repo` given before the Delivery starts.
pub fn record_local_ticket(state: &AppState, project: &str, spec_id: &str, id: &str, title: &str, blocked_by: &[String], repo: &str) {
    let Some(d) = local_of(state, project, spec_id) else { return };
    update(state, &d.repo, d.spec, |d| {
        let planned = d.state == "planned";
        if let Some(t) = d.tickets.iter_mut().find(|t| t.id == id) {
            if planned && !repo.is_empty() {
                t.repo = repo.into();
            }
            return;
        }
        let number = d.tickets.iter().map(|t| t.number).max().unwrap_or(0) + 1;
        let blocked_by = d.tickets.iter().filter(|t| blocked_by.contains(&t.id)).map(|t| t.number).collect();
        d.tickets.push(DeliveryTicket { id: id.into(), repo: repo.into(), ..DeliveryTicket::new(number, title, blocked_by, "open") });
    });
}

/// The Delivery of standalone Loft issue `id`, a ticket under no spec, kept in Loft like a plan: its only
/// ticket, on the branch `ticket/<number>-<slug>` it gets in the project's own repo when it starts. One
/// already there is left as it is.
pub fn record_local_standalone(state: &AppState, project: &str, id: &str, title: &str, planner: &str) {
    if local_of(state, project, id).is_some() {
        return;
    }
    record_local_spec(state, project, id, title, planner);
    let Some(d) = local_of(state, project, id) else { return };
    update(state, &d.repo, d.spec, |d| {
        (d.standalone, d.branch) = (true, crate::planning::ticket_branch(d.spec, title));
        d.tickets = vec![DeliveryTicket { id: id.into(), ..DeliveryTicket::new(1, title, vec![], "open") }];
    });
}

/// Changes the Delivery of spec #spec on `repo`, if it has one, and saves it. An ended one keeps no spec mockups and no
/// design: also one attached while it ended, and, when it is reopened, one it kept from a build before this rule. One
/// that pauses or stops being under way cancels its tickets' CI runs, and the last of its project to stop being under
/// way has Loft CI's checkout of it removed. Closing a ticket releases any CI output no review still needs.
pub fn update(state: &AppState, repo: &str, spec: i64, f: impl FnOnce(&mut Delivery)) -> Option<Delivery> {
    let saved = locked(repo, spec, || {
        let mut d = state.db.get_delivery(repo, spec).ok()??;
        let ended = |d: &Delivery| matches!(d.state.as_str(), "settled" | "merged");
        let was = ended(&d);
        let (was_on, was_paused) = (under_way(&d), d.state == "paused");
        let cant = |d: &Delivery| d.tickets.iter().filter(|t| !t.loft_ci_error.is_empty()).map(|t| t.number).collect::<Vec<_>>();
        let had = cant(&d);
        let closed = |d: &Delivery| d.tickets.iter().filter(|t| t.state == "closed").count();
        let were_closed = closed(&d);
        let asked = d.questions.clone();
        f(&mut d);
        // A question goes once its step moved on (its call came, another agent has it, the Delivery ended).
        let left: Vec<Question> = d.questions.iter().filter(|q| still_asked(&d, q)).cloned().collect();
        d.questions = left;
        // A Loft CI stall goes with its cause: a ticket whose CI run Loft can now ask for (or no longer needs) leaves it,
        // and once no ticket has one Loft couldn't run and no other step stalls it, the Delivery carries on.
        if d.state == "stalled" && d.stall_reason == "loft_ci" {
            let left = cant(&d);
            d.stalled_on.retain(|n| !had.contains(n) || left.contains(n));
            if left.is_empty() && d.stalled_on.is_empty() && d.final_loft_ci_error.is_empty() {
                d.unstall();
            }
        }
        // The spec has ended (or had, before a reopen): its mockups are gone or go, and so does the design that names them.
        let now = ended(&d);
        if was || now {
            d.design = None;
        }
        state.db.save_delivery(&d).ok()?;
        let stopped = was_on && !under_way(&d);
        let halted = stopped || !was_paused && d.state == "paused";
        let ticket_closed = closed(&d) > were_closed;
        Some((d, now, stopped, halted, asked, ticket_closed))
    });
    let (d, now, stopped, halted, asked, ticket_closed) = saved?;
    if d.questions != asked {
        show_questions(state, &d, &asked);
    }
    if now {
        crate::design::forget_mockups(state, &d);
    }
    if halted {
        let why = if stopped { "its Delivery ended" } else { "its Delivery was paused" };
        cancel_ci_runs(state, d.tickets.iter().map(|t| t.loft_ci.as_str()).chain([d.final_loft_ci.as_str()]), why);
    }
    if stopped {
        crate::loft_ci::delivery_ended(state, &d.project);
    }
    if ticket_closed {
        crate::loft_ci::release_outputs(state);
    }
    changed(state, &d);
    Some(d)
}

/// Cancels the CI runs `ids` (`why`), but any a ticket of a Delivery running, or one in its final review, still waits
/// for: the same content can be another ticket's run. They keep no place in Loft CI's queue.
fn cancel_ci_runs<'a>(state: &AppState, ids: impl Iterator<Item = &'a str>, why: &str) {
    cancel_ci_runs_with(state, ids, why, crate::loft_ci::cancel);
}

/// [`cancel_ci_runs`] for the CI runs a Change round made moot: each keeps its place in Loft CI's queue for the run of
/// its ticket's next submit ([`crate::loft_ci::moot`]).
fn moot_ci_runs<'a>(state: &AppState, ids: impl Iterator<Item = &'a str>, why: &str) {
    cancel_ci_runs_with(state, ids, why, crate::loft_ci::moot);
}

/// Whether `d`, running, has a ticket, its final review or its ready step waiting for CI run `id`.
fn waits_on_ci_run(d: &Delivery, id: &str) -> bool {
    under_way(d) && d.state != "paused" && ((d.final_loft_ci == id && takes_final_run(d)) || d.tickets.iter().any(|t| t.loft_ci == id && waits_for_loft_ci(t)))
}

fn cancel_ci_runs_with<'a>(state: &AppState, ids: impl Iterator<Item = &'a str>, why: &str, cancel: fn(&AppState, &str, &str) -> bool) {
    let ids: Vec<&str> = ids.filter(|id| !id.is_empty()).collect();
    if ids.is_empty() {
        return;
    }
    let all = state.db.all_deliveries().unwrap_or_default();
    for id in ids.into_iter().filter(|id| !all.iter().any(|d| waits_on_ci_run(d, id))) {
        if cancel(state, id, why) {
            tracing::info!("loft ci: cancelled the CI run {id}: {why}");
        }
    }
}

/// Runs `body` (a read of the Delivery of spec #spec on `repo`, a change and its save) holding that Delivery's lock, so
/// two changes at once (an end and a design attached) both stay.
fn locked<T>(repo: &str, spec: i64, body: impl FnOnce() -> T) -> T {
    let key = (repo.to_string(), spec);
    let lock = UPDATING.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default().clone();
    let done = {
        let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
        body()
    };
    // Its lock goes once nothing else holds it (only the map and this call do): one waiting keeps it.
    let mut locks = UPDATING.lock().unwrap_or_else(|e| e.into_inner());
    if std::sync::Arc::strong_count(&lock) == 2 {
        locks.remove(&key);
    }
    done
}

/// The lock of each Delivery that [`locked`] holds, by repo and spec: without it the later of two saves writes back what it read
/// before the other saved, and the other's change is lost. A lock is taken out of it, and an update takes its own, only
/// with the map held, so one nothing else holds can go.
type Locks = std::collections::HashMap<(String, i64), std::sync::Arc<std::sync::Mutex<()>>>;
static UPDATING: std::sync::LazyLock<std::sync::Mutex<Locks>> = std::sync::LazyLock::new(Default::default);

/// What a Delivery wake asks of its agent: the step, and the call that moves it on.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Hand the ready tickets out to Devs: ends with `assign_ticket`, or with nothing left to hand out.
    Assign,
    /// Build ticket #ticket, after `round` changes rounds: ends with `submit_ticket`.
    Build { ticket: i64, round: u32 },
    /// Review ticket #ticket as `role` in changes round `round`: ends with `review_ticket`.
    Review { ticket: i64, role: String, round: u32 },
    /// The final Code Review, after `round` rounds of fixes: ends with `review_ticket`.
    FinalReview { round: u32 },
    /// Fix what the final Code Review found in round `round`: ends with `submit_ticket`.
    FinalFixes { round: u32 },
}

impl Step {
    /// Whether `d` still waits on this step: its call never came. One whose agent asked the user waits on the answer.
    fn waiting(&self, state: &AppState, d: &Delivery) -> bool {
        match self {
            // Tickets being worked keep the Delivery going, and their close wakes the Lead again; one whose Dev waits doesn't.
            Step::Assign => d.state == "running" && !ready_tickets(state, d).is_empty() && none_working(d),
            // A ticket its Dev reported as waiting (`wait_ticket`) waits on what it names, not on the Dev.
            Step::Build { ticket, round } => d.ticket(*ticket).is_some_and(|t| t.building() && t.rounds == *round),
            Step::Review { ticket, role, round } => d.ticket(*ticket).is_some_and(|t| t.state == "review" && t.rounds == *round && t.verdicts.get(role).is_some_and(|v| v == "pending")) && asking(d, Some(*ticket), role).is_none(),
            // A pass whose ready call failed waits on Loft's retry, not on the Code reviewer.
            Step::FinalReview { round } => d.step_state() == "final_review" && d.final_rounds == *round && !d.ready_retry && asking(d, None, "code_reviewer").is_none(),
            Step::FinalFixes { round } => d.step_state() == "final_fixes" && d.final_rounds == *round && asking(d, None, "dev").is_none(),
        }
    }
}

/// A Delivery wake: the step of the Delivery of spec #spec on `repo` it woke an agent for. It goes with the
/// wake's prompt, queued or not, to the run that takes it (`agents::start_with`), checked when that run ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Wake {
    pub repo: String,
    pub spec: i64,
    pub step: Step,
}

fn wake_for(d: &Delivery, step: Step) -> Wake {
    Wake { repo: d.repo.clone(), spec: d.spec, step }
}

/// A run of `agent_id` ended (`failed`: claude reported an error, or exited without a result nobody asked
/// for). Each Delivery step it was woken for that still waits on its call stalls its Delivery, unless
/// another Delivery wake for the agent is still queued: the run that takes it carries on.
#[cfg(test)]
pub async fn run_ended(state: &AppState, agent_id: &str, failed: bool) {
    run_ended_with(state, agent_id, failed.then_some("")).await
}

/// Like `run_ended`, with the error the failed run ended with (None when it didn't fail): a stall says whether
/// it was the plan's usage limit, an API error or any other failure.
pub async fn run_ended_with(state: &AppState, agent_id: &str, error: Option<&str>) {
    let ended = {
        let mut rt = state.rt.lock().unwrap();
        let ended = rt.delivery_running.remove(agent_id).unwrap_or_default();
        if let Some(q) = rt.delivery_queued.get_mut(agent_id).filter(|q| !q.is_empty()) {
            // The run that takes the queue carries on: it checks these steps too when it ends, whichever
            // Delivery its own wake is for.
            q.extend(ended.into_iter().map(|w| (w, None)));
            return;
        }
        ended
    };
    for w in ended {
        let _held = state.publish_locks.of(&w.repo).lock_owned().await;
        let Some(d) = state.db.get_delivery(&w.repo, w.spec).ok().flatten() else { continue };
        // A Dev whose ticket the Lead moved to another one has nothing left to submit.
        if let Step::Build { ticket, .. } = &w.step
            && d.ticket(*ticket).is_some_and(|t| builder_id(&d, t) != agent_id)
        {
            continue;
        }
        if w.step.waiting(state, &d) {
            let ticket = match &w.step {
                Step::Build { ticket, .. } | Step::Review { ticket, .. } => Some(*ticket),
                _ => None,
            };
            let ask = last_ask(state, agent_id, ticket);
            let (reason, resets_at) = match error {
                Some(e) => classify_run_error(state, e).await,
                None => ("no_call", None),
            };
            stall_for(state, &d, reason, resets_at, ticket.into_iter().collect(), Some(agent_id), ask);
        }
    }
}

/// Why a failed run stalled its Delivery, from the error it ended with: "usage_limit" (Claude Code's plan limit
/// message, with when it frees), "api_error" (529, overloaded or another 5xx from the API) or "run_failed".
async fn classify_run_error(state: &AppState, error: &str) -> (&'static str, Option<DateTime<Utc>>) {
    let now = Utc::now();
    let (reason, resets_at) = classify_error_text(error, now);
    if reason != "usage_limit" || resets_at.is_some() {
        return (reason, resets_at);
    }
    // The error names no time: the plan's 5-hour window says, else five hours from now.
    let usage = crate::usage::get(state).await;
    let window = usage["windows"].as_array().and_then(|w| w.iter().find(|w| w["key"] == "five_hour"));
    let from_plan = window.and_then(|w| w["resets_at"].as_str()).and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|t| t.with_timezone(&Utc)).filter(|t| *t > now);
    (reason, Some(from_plan.unwrap_or(now + chrono::Duration::hours(5))))
}

/// The pure part of `classify_run_error`: the reason, and the reset time when the message carries one.
fn classify_error_text(error: &str, now: DateTime<Utc>) -> (&'static str, Option<DateTime<Utc>>) {
    let m = error.to_lowercase();
    let limit = m.contains("usage limit") || m.contains("hit your limit") || m.contains("hit your session limit") || m.contains("hit your weekly limit") || (m.contains("limit reached") && !m.contains("rate"));
    if limit {
        return ("usage_limit", limit_resets_at(error, now));
    }
    let server = m.contains("overloaded") || m.contains("529") || m.contains("internal server error") || m.contains("service unavailable") || m.contains("bad gateway") || m.contains("gateway timeout")
        || m.find("api error: 5").is_some_and(|i| m[i + 11..].starts_with(|c: char| c.is_ascii_digit()));
    if server {
        return ("api_error", None);
    }
    ("run_failed", None)
}

/// When a usage limit frees, from Claude Code's message: "Claude AI usage limit reached|1760000000" (Unix seconds),
/// or "You've hit your limit · resets 3pm (America/Sao_Paulo)" / "resets 3:30pm" / "resets Nov 24, 9am", on this Mac's clock.
fn limit_resets_at(error: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    use chrono::{Local, NaiveDate, TimeZone};
    if let Some((_, tail)) = error.split_once('|') {
        let digits: String = tail.trim_start().chars().take_while(char::is_ascii_digit).collect();
        if (10..=13).contains(&digits.len()) {
            let n: i64 = digits.parse().ok()?;
            return DateTime::from_timestamp(if digits.len() == 13 { n / 1000 } else { n }, 0);
        }
    }
    let lower = error.to_lowercase();
    let rest = lower.split_once("resets")?.1.trim_start().trim_start_matches("at").trim_start();
    let rest = rest.split('(').next()?.trim();
    // An optional "Nov 24," before the time.
    let (date, clock) = match rest.split_once(',') {
        Some((d, c)) => (Some(d.trim()), c.trim()),
        None => (None, rest),
    };
    let clock = clock.split_whitespace().collect::<String>();
    let (num, pm) = clock.strip_suffix("pm").map(|n| (n, Some(true))).or_else(|| clock.strip_suffix("am").map(|n| (n, Some(false)))).unwrap_or((clock.as_str(), None));
    let (h, min) = num.split_once(':').map_or((num, "0"), |(h, m)| (h, m));
    let (mut h, min): (u32, u32) = (h.parse().ok()?, min.parse().ok()?);
    match pm {
        Some(true) if h < 12 => h += 12,
        Some(false) if h == 12 => h = 0,
        _ => {}
    }
    let today = now.with_timezone(&Local).date_naive();
    let at = |day: NaiveDate| Local.from_local_datetime(&day.and_hms_opt(h, min, 0)?).earliest().map(|t| t.with_timezone(&Utc));
    match date {
        None => {
            let t = at(today)?;
            if t > now { Some(t) } else { at(today.succ_opt()?) }
        }
        Some(d) => {
            let (mon, day) = d.split_once(' ')?;
            let month = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|m| mon.starts_with(m))? as u32 + 1;
            let day: u32 = day.trim().parse().ok()?;
            let t = at(NaiveDate::from_ymd_opt(chrono::Datelike::year(&today), month, day)?)?;
            if t > now { Some(t) } else { at(NaiveDate::from_ymd_opt(chrono::Datelike::year(&today) + 1, month, day)?) }
        }
    }
}

/// What the run of `agent_id` that just ended asked the user, when its last reply ends with a question: a
/// Delivery it stalls shows it in Needs you, so the user sees what the agent waits for.
fn last_ask(state: &AppState, agent_id: &str, ticket: Option<i64>) -> Option<crate::db::StallAsk> {
    let msgs = state.db.list_messages(agent_id, 50, None).ok()?;
    let last = msgs.iter().rposition(|m| m.role == "assistant" && m.kind == "text" && m.meta["subagent"].is_null())?;
    // A reply from an earlier run doesn't count: this one ended without any.
    if msgs[last..].iter().any(|m| m.kind == "run_start") {
        return None;
    }
    let reply = &msgs[last];
    Some(crate::db::StallAsk { agent: agent_id.into(), ticket, question: asked(&reply.content)?, text: reply.content.clone() })
}

/// The question a reply ends with: the last line that ends with `?`, when it's among the reply's last three
/// lines (a closing "Let me know." still leaves the question at the end). Markdown emphasis is dropped.
fn asked(reply: &str) -> Option<String> {
    let lines: Vec<&str> = reply.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines.iter().rev().take(3).find(|l| l.trim_end_matches(['*', '_', ')', '`']).ends_with('?')).map(|l| {
        l.trim_start_matches(['#', '>', '-', '*', ' ']).replace("**", "").replace('`', "")
    })
}

/// Marks `d` stalled with `reason`, remembering the state to go back to. Only a Delivery whose step an
/// agent should be working on: never a paused one, nor one waiting for the user (`needs_human`). `who` is
/// the agent whose run ended, and `ask` what that run asked the user. The team's Lead is woken with it.
fn stall(state: &AppState, d: &Delivery, reason: &str, tickets: Vec<i64>, who: Option<&str>, ask: Option<crate::db::StallAsk>) -> Option<Delivery> {
    stall_for(state, d, reason, None, tickets, who, ask)
}

/// `stall`, with the time a "usage_limit" stall frees.
#[allow(clippy::too_many_arguments)]
fn stall_for(state: &AppState, d: &Delivery, reason: &str, resets_at: Option<DateTime<Utc>>, tickets: Vec<i64>, who: Option<&str>, ask: Option<crate::db::StallAsk>) -> Option<Delivery> {
    // A Billing block (or an infrastructure failure) takes over a stall already there: it's what the user must fix
    // first, and its Resume resumes the tickets that stalled before it too. A new stall, so a new Needs you item. It
    // never takes over another of its kind: a Billing block stays one until its Resume.
    if d.state == "stalled" && crate::db::ci_stall(reason) && !crate::db::ci_stall(&d.stall_reason) {
        tracing::info!("delivery {}#{}: stalled ({reason})", d.repo, d.spec);
        let d = update(state, &d.repo, d.spec, |d| {
            (d.stall_reason, d.stalled_at, d.quiet) = (reason.into(), crate::db::now(), false);
            d.stall_resets_at = resets_at.map(|t| t.to_rfc3339()).unwrap_or_default();
            let new: Vec<i64> = tickets.iter().copied().filter(|n| !d.stalled_on.contains(n)).collect();
            d.stalled_on.extend(new);
        })?;
        tell_lead(state, &d, &tickets, who);
        return Some(d);
    }
    // Already stalled: another ticket's step joins the ones that stall it.
    if d.state == "stalled" && !tickets.is_empty() {
        let new: Vec<i64> = tickets.iter().copied().filter(|n| !d.stalled_on.contains(n)).collect();
        let was_quiet = d.quiet;
        let d = update(state, &d.repo, d.spec, |d| {
            d.stalled_on.extend(&new);
            if ask.is_some() {
                d.stall_ask = ask;
            }
            // Joining a quiet restart stall: Loft won't resume it now, so it's a new Needs you item, pushed, and
            // the Lead told even with no new ticket.
            if d.quiet {
                (d.quiet, d.stalled_at) = (false, crate::db::now());
            }
        })?;
        if !new.is_empty() {
            tell_lead(state, &d, &new, who);
        } else if was_quiet {
            tell_lead(state, &d, &d.stalled_on, who);
        }
        return Some(d);
    }
    // The ready PR's CI stalls only for a Billing block or an infrastructure failure: Resume brings it back to
    // following that CI.
    if !matches!(d.state.as_str(), "running" | "final_review" | "final_fixes") && !(crate::db::ci_stall(reason) && follows_ready_ci(d)) {
        return None;
    }
    tracing::info!("delivery {}#{}: stalled ({reason})", d.repo, d.spec);
    let d = update(state, &d.repo, d.spec, |d| mark_stalled(d, reason, resets_at, tickets.clone(), ask))?;
    tell_lead(state, &d, &tickets, who);
    Some(d)
}

/// Stalls `d` for `reason`, remembering the state to go back to.
fn mark_stalled(d: &mut Delivery, reason: &str, resets_at: Option<DateTime<Utc>>, tickets: Vec<i64>, ask: Option<crate::db::StallAsk>) {
    d.resume_to = std::mem::replace(&mut d.state, "stalled".into());
    (d.stall_reason, d.stalled_at) = (reason.into(), crate::db::now());
    d.stall_resets_at = resets_at.map(|t| t.to_rfc3339()).unwrap_or_default();
    d.stalled_on = tickets;
    d.stall_ask = ask;
    d.quiet = false;
}

/// A needs-action wake to the team's Lead that `d` stalled, naming the tickets and why: it can't resume it (only
/// the user can), but it answers the question or tells the user. Not when the run that stalled it was the Lead's own.
fn tell_lead(state: &AppState, d: &Delivery, tickets: &[i64], who: Option<&str>) {
    let Some(lead) = team_role(state, d, "lead") else { return };
    if who == Some(lead.id.as_str()) {
        return;
    }
    let at = match tickets.iter().filter_map(|n| d.ticket(*n)).map(|t| tag(d, t)).collect::<Vec<_>>() {
        named if !named.is_empty() => format!(" at {}", list_of(&named)),
        _ => String::new(),
    };
    let asked = d.stall_ask.as_ref().map_or(String::new(), |a| {
        let name = state.db.get_agent(&a.agent).ok().flatten().map_or_else(|| "The agent".to_string(), |x| x.name);
        format!(" {name} ended its run asking: \"{}\"", a.question)
    });
    let text = format!(
        "[Loft Delivery: {}] The Delivery stalled{at}: {}.{asked}{resume} Answer what the agent asked if you can, and tell the user what the Delivery waits on.",
        subject(d),
        stall_why(&d.stall_reason, &d.stall_resets_at),
        resume = lead_resume_hint(state, d).unwrap_or_else(|| " Only the user can resume it (Needs you → Resume).".into()),
    );
    crate::agents::needs_action_from_loft(state, &lead, &text);
}

/// The id of a stalled Delivery's Needs you item: a new stall is a new item, pushed again.
pub(crate) fn stalled_item_id(d: &Delivery) -> String {
    // A brake that held the Lead back makes it a new item: pushed again, saying which brake.
    let brake = if d.brake.is_empty() { "" } else { ":brake" };
    format!("stalled:{}:{}:{}{brake}", d.repo, d.spec, d.stalled_at)
}

/// At start-up, before any run: runs and their queues live only in memory, so no agent is still working on
/// any Delivery's step. Each Delivery with a ticket being built or in review, or in its final review or
/// fixes, stalls: its run was lost to the restart. A final review that passed and only waits on the ready
/// retry doesn't. The lost run is Loft's doing, so the stall is quiet (no Needs you push, no Lead wake) and
/// the Deliveries returned are for [`resume_after_restart`] once agents can run. So is a quiet stall the last
/// start didn't get to resume (Loft exited first). One the brakes hold back ([`auto_resume_brake`]) stalls as
/// any other: its Needs you item is news, so it's pushed even though the pusher's first look takes what's
/// already waiting as old. One whose PR merged or closed meanwhile, by its card, settles instead.
pub fn stall_lost_runs(state: &AppState) -> Vec<(String, i64)> {
    let now = Utc::now();
    let mut quiet = vec![];
    let prs = state.db.list_pull_requests(None).unwrap_or_default();
    for d in ENDS_WITH_PR.iter().flat_map(|s| state.db.deliveries_in_state(s).unwrap_or_default()) {
        settle_if_pr_ended(state, &d, &prs);
    }
    // The quiet stalls left by the last start first, so the ones made here aren't read again.
    for s in ["stalled", "running", "final_review", "final_fixes"] {
        for d in state.db.deliveries_in_state(s).unwrap_or_default() {
            let lost = match s {
                // Or the Lead's wake: it has tickets to hand out, and nothing is in flight to wake it later.
                "running" => d.tickets.iter().any(|t| lost_run(&d, t)) || waits_on_lead(state, &d),
                // A final review that passed only waits on Loft's ready retry, which survives the restart.
                "final_review" => !d.ready_retry && asking(&d, None, "code_reviewer").is_none(),
                "stalled" => quiet_restart(&d),
                _ => asking(&d, None, "dev").is_none(),
            };
            if !lost {
                continue;
            }
            // A restart Loft made on purpose (Restart, an update) isn't a crash loop: no brake (#1131).
            let brake = if state.rt.lock().unwrap().planned_restart { None } else { auto_resume_brake(&d, now) };
            if let Some(why) = &brake {
                tracing::info!("delivery {}#{}: not resumed after the restart: {why}", d.repo, d.spec);
            }
            if s == "stalled" {
                match brake {
                    // Its 30 minutes to go loud ([`QUIET_RESTART_MINUTES`]) count from this start.
                    None => {
                        update(state, &d.repo, d.spec, |d| d.stalled_at = crate::db::now());
                        quiet.push((d.repo, d.spec))
                    }
                    Some(_) => announce(state, &d.repo, d.spec),
                }
                continue;
            }
            let tickets: Vec<i64> = d.tickets.iter().filter(|t| lost_run(&d, t)).map(|t| t.number).collect();
            if brake.is_none() {
                tracing::info!("delivery {}#{}: stalled (restart), resuming it once agents can run", d.repo, d.spec);
                let quietly = |d: &mut Delivery| {
                    mark_stalled(d, "restart", None, tickets, None);
                    d.quiet = true;
                };
                if let Some(d) = update(state, &d.repo, d.spec, quietly) {
                    quiet.push((d.repo, d.spec));
                }
            } else if let Some(d) = stall(state, &d, "restart", tickets, None, None) {
                state.rt.lock().unwrap().news_at_start.insert(stalled_item_id(&d));
            }
        }
    }
    quiet
}

/// Whether `d` is still the quiet `restart` stall [`stall_lost_runs`] made: nothing joined or replaced it, and
/// nobody resumed or paused it since.
fn quiet_restart(d: &Delivery) -> bool {
    d.state == "stalled" && d.quiet && d.stall_reason == "restart" && d.stall_ask.is_none()
}

/// How long a quiet restart stall may wait on GitHub (unreachable since the start) before it goes loud.
const QUIET_RESTART_MINUTES: i64 = 30;

/// Loft's automatic resumes after a restart allowed in an hour and in a day, as the Lead's defaults (ADR 0006).
const AUTO_RESUMES_PER_HOUR: usize = 2;
const AUTO_RESUMES_PER_DAY: usize = 6;

/// Why Loft doesn't resume `d` on its own after a restart at `now`, or None when it may: it (or the Lead, for a
/// restart) resumed it within `REPEAT_STALL_MINUTES`, so resuming loops, or its resumes of the hour or the day are used up.
fn auto_resume_brake(d: &Delivery, now: DateTime<Utc>) -> Option<String> {
    let age = |s: &str| DateTime::parse_from_rfc3339(s).ok().map(|t| now - t.with_timezone(&Utc));
    let lead = d.lead_resumes.iter().filter(|r| r.reason == "restart").map(|r| r.at.as_str());
    if d.auto_resumes.iter().map(String::as_str).chain(lead).filter_map(age).any(|a| a <= chrono::Duration::minutes(REPEAT_STALL_MINUTES)) {
        return Some(format!("it was resumed after a restart less than {REPEAT_STALL_MINUTES} minutes ago"));
    }
    let ages: Vec<chrono::Duration> = d.auto_resumes.iter().filter_map(|t| age(t)).collect();
    if ages.iter().filter(|a| **a < chrono::Duration::hours(1)).count() >= AUTO_RESUMES_PER_HOUR {
        return Some(format!("Loft already resumed it {AUTO_RESUMES_PER_HOUR} times in the last hour"));
    }
    (ages.iter().filter(|a| **a < chrono::Duration::days(1)).count() >= AUTO_RESUMES_PER_DAY).then(|| format!("Loft already resumed it {AUTO_RESUMES_PER_DAY} times in the last day"))
}

/// A quiet stall Loft won't resume becomes a stall as any other: a new Needs you item, pushed, and the Lead told.
fn announce(state: &AppState, repo: &str, spec: i64) {
    let loud = |d: &mut Delivery| {
        if d.state == "stalled" {
            (d.quiet, d.stalled_at) = (false, crate::db::now());
        }
    };
    let Some(d) = update(state, repo, spec, loud).filter(|d| d.state == "stalled") else { return };
    state.rt.lock().unwrap().news_at_start.insert(stalled_item_id(&d));
    tell_lead(state, &d, &d.stalled_on, None);
}

/// Resumes the Deliveries [`stall_lost_runs`] stalled quietly, as the user's Resume does, with a line in the
/// spec thread. Only one still in that stall, checked under the repo's publish lock: the server and the pollers
/// already run, so the user may have resumed or paused it, a CI stall replaced it or a question joined it. The
/// resume is counted before it starts, so a crash during it still counts. One Loft can't resume, even in part
/// (a second ticket's reviewer is gone), stalls as any other. One whose first look at GitHub fails (Loft started
/// before the network was up, or a 5xx) stays quiet and uncounted, nothing woken: the Delivery poll tries it again
/// each tick, and after [`QUIET_RESTART_MINUTES`] it's announced instead. A lasting GitHub error (a 401, a 404) is
/// announced at once. One whose spec has another Owner on GitHub now (taken over while Loft was down), or none (opened to
/// the team), is paused as the mirror's poll pauses it ([`owner_lost`]), nobody woken; GitHub's Owner is read like the
/// rest of that first look.
pub async fn resume_after_restart(state: &AppState, stalled: Vec<(String, i64)>) {
    for (repo, spec) in stalled {
        let _held = state.publish_locks.of(&repo).lock_owned().await;
        let Some(d) = state.db.get_delivery(&repo, spec).ok().flatten().filter(quiet_restart) else { continue };
        // Its PR merged or closed while Loft was down, by its card read since the start: nothing to resume.
        if settle_if_pr_ended(state, &d, &state.db.list_pull_requests(None).unwrap_or_default()) {
            continue;
        }
        // The card may not have been read since the start: GitHub says, before anyone is woken.
        let looked = match pr_ended_on_github(state, &d).await {
            Ok(Some(how)) => {
                settle(state, &d, how);
                continue;
            }
            // Its spec may have gone to someone else, or to the team, while Loft was down: GitHub says, as Start reads
            // it, and then it's paused here as the mirror's poll would pause it, nobody woken.
            Ok(None) => match owner_on_github(state, &d).await {
                Ok(Owner::Other(owner)) => {
                    owner_lost(state, d, &Lost::To(owner)).await;
                    continue;
                }
                Ok(Owner::Nobody(_)) => {
                    owner_lost(state, d, &Lost::Opened).await;
                    continue;
                }
                Ok(Owner::Mine) => reconcile(state, &d).await.map(|_| ()),
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        };
        if let Err(e) = looked {
            let since = DateTime::parse_from_rfc3339(&d.stalled_at).map_or(chrono::Duration::zero(), |t| Utc::now() - t.with_timezone(&Utc));
            if crate::github::is_lasting(&e) || since >= chrono::Duration::minutes(QUIET_RESTART_MINUTES) {
                tracing::warn!("delivery {repo}#{spec}: not resumed after the restart: {e}");
                announce(state, &repo, spec);
            } else {
                tracing::warn!("delivery {repo}#{spec}: not resumed after the restart yet, the Delivery poll tries again: {e}");
            }
            continue;
        }
        // Read again: a stall may have joined (without the publish lock) while GitHub answered.
        let Some(_) = state.db.get_delivery(&repo, spec).ok().flatten().filter(quiet_restart) else { continue };
        let now = Utc::now();
        let kept = |t: &&String| DateTime::parse_from_rfc3339(t).is_ok_and(|t| now - t.with_timezone(&Utc) < chrono::Duration::days(1));
        // A resume after a restart Loft made on purpose doesn't count against the brakes either.
        let planned = state.rt.lock().unwrap().planned_restart;
        let Some(d) = update(state, &repo, spec, |d| d.auto_resumes = d.auto_resumes.iter().filter(kept).cloned().chain((!planned).then(|| now.to_rfc3339())).collect()) else { continue };
        let mut resumed = vec![];
        match resume_held(state, &repo, spec, d, &mut resumed).await {
            Ok(line) => {
                tracing::info!("delivery {repo}#{spec}: {line}");
                if let Some(t) = state.db.get_delivery(&repo, spec).ok().flatten().and_then(|d| delivery_task(state, &d)) {
                    let at = now.with_timezone(&chrono::Local).format("%b %-d, %H:%M");
                    crate::tasks::log_status(state, &t, "loft", &format!("Resumed by Loft at {at}: its run was lost when Loft restarted."));
                }
            }
            Err(e) => {
                tracing::warn!("delivery {repo}#{spec}: couldn't resume it after the restart: {e}");
                match state.db.get_delivery(&repo, spec).ok().flatten() {
                    // Refused, nothing resumed: the attempt doesn't count against the brakes. Announced once: a
                    // loud stall isn't read again by the next start, so it isn't pushed again until it changes.
                    Some(d) if d.state == "stalled" => {
                        if !planned {
                            update(state, &repo, spec, |d| {
                                d.auto_resumes.pop();
                            });
                        }
                        announce(state, &repo, spec);
                    }
                    // Resumed in part: the tickets still waiting on a run stall it again, not the ones just resumed.
                    Some(d) => {
                        let tickets: Vec<i64> = d.tickets.iter().filter(|t| lost_run(&d, t) && !resumed.contains(&t.number)).map(|t| t.number).collect();
                        if let Some(d) = stall(state, &d, "restart", tickets, None, None) {
                            state.rt.lock().unwrap().news_at_start.insert(stalled_item_id(&d));
                        }
                    }
                    None => {}
                }
            }
        }
    }
}

/// Whether ticket `t` waits on an agent's run: being built, or in review with a reviewer's verdict to come.
/// One that only waits for its CI waits on Loft, which follows it again after a restart, and so does one
/// waiting on an issue, an agent or the user's answer.
fn lost_run(d: &Delivery, t: &DeliveryTicket) -> bool {
    t.building() || t.state == "review" && !waiting_for_ci(t) && !waits_for_answers(d, t)
}

/// The call a stalled Delivery waited on for ticket #n came after all (say the user nudged the agent): it
/// carries on, unless another ticket still stalls it.
fn unstalled(state: &AppState, d: Delivery, n: i64) -> Delivery {
    if d.state != "stalled" {
        return d;
    }
    update(state, &d.repo.clone(), d.spec, |d| d.clear_stall(n)).unwrap_or(d)
}

/// Adds a published ticket to its spec's Delivery, after the tickets that block it. One already there is left as it is.
pub fn record_ticket(state: &AppState, repo: &str, spec: i64, number: i64, title: &str, blocked_by: Vec<i64>) {
    record_ticket_waiting(state, repo, spec, number, title, blocked_by, vec![]);
}

/// [`record_ticket`] for a ticket that also waits on open blockers outside its spec, as `owner/repo#n`. A
/// blocker that is a ticket of this same Delivery counts as one of its own.
pub fn record_ticket_waiting(state: &AppState, repo: &str, spec: i64, number: i64, title: &str, mut blocked_by: Vec<i64>, waiting_on: Vec<String>) {
    update(state, repo, spec, |d| {
        if d.ticket(number).is_some() {
            return;
        }
        let mut waiting = vec![];
        for w in waiting_on {
            match parse_blocker(&w).filter(|(r, _)| r.eq_ignore_ascii_case(&d.repo)).map(|(_, n)| n) {
                Some(n) if d.ticket(n).is_some() => blocked_by.push(n),
                _ => waiting.push(w),
            }
        }
        d.tickets.push(DeliveryTicket { waiting_on: waiting, ..DeliveryTicket::new(number, title, blocked_by, "open") });
    });
}

/// Marks ticket #number of spec #spec's Delivery on `repo` a UI ticket (published with `ui`): its Designer reviews it.
pub fn mark_ui(state: &AppState, repo: &str, spec: i64, number: i64) {
    if state.db.get_delivery(repo, spec).ok().flatten().is_some_and(|d| d.ticket(number).is_some_and(|t| !t.ui)) {
        update(state, repo, spec, |d| d.ticket_mut(number).into_iter().for_each(|t| t.ui = true));
    }
}

/// Marks ticket #number of spec #spec's Delivery on `repo` Needs design (published with `needs_design`), a UI ticket too:
/// with the Design step on, it waits for the design.
pub fn mark_needs_design(state: &AppState, repo: &str, spec: i64, number: i64) {
    if state.db.get_delivery(repo, spec).ok().flatten().is_some_and(|d| d.ticket(number).is_some_and(|t| !t.needs_design || !t.ui)) {
        update(state, repo, spec, |d| d.ticket_mut(number).into_iter().for_each(|t| (t.ui, t.needs_design) = (true, true)));
    }
}

/// Whether ticket `t` is a UI ticket: published with `ui`, labelled `ui` on its Loft issue (mirrored from GitHub
/// for a GitHub ticket), or given a UI section by the spec's UI grill.
pub(crate) fn is_ui(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> bool {
    t.ui || d.design.as_ref().is_some_and(|g| g.tickets.contains(&t.number)) || loft_issue(state, d, Some(t)).is_some_and(|x| x.labels.iter().any(|l| l.eq_ignore_ascii_case("ui")))
}

/// Whether ticket `t` Needs design: published with it, labelled `needs-design` on its Loft issue (mirrored from GitHub
/// for a GitHub ticket), or a UI ticket recorded before the mark existed, which waited for the design as any UI ticket did.
pub(crate) fn needs_design(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> bool {
    t.needs_design || (t.ui_waits && is_ui(state, d, t)) || loft_issue(state, d, Some(t)).is_some_and(|x| x.labels.iter().any(|l| l.eq_ignore_ascii_case(crate::planning::NEEDS_DESIGN_LABEL.0)))
}

/// What holding `d`'s tickets for the design depends on beyond each ticket, read once per Delivery rather than per
/// ticket: whether its project has the LoftFlow's Design step on (`on`), and the UI grill running on it (`grill`, as
/// [`ui_grill`]; only looked up with the step on, as nothing waits otherwise).
pub(crate) struct DesignFacts {
    on: bool,
    grill: Option<(String, String)>,
}

impl DesignFacts {
    pub(crate) fn of(state: &AppState, d: &Delivery) -> Self {
        let on = crate::loftflow::design_on(state, &d.project, &flow_group(state, d));
        DesignFacts { on, grill: if on { ui_grill(state, d) } else { None } }
    }
}

/// Whether ticket `t` is held for the design (the LoftFlow's Design step, `f`): it's on, and either `t` Needs design and
/// the spec has no design from its UI grill yet (`attach_design`), or `t` is a UI ticket and that UI grill is still
/// running. One whose design the user skipped ([`skip_design`]) is never held.
fn held_for_design(state: &AppState, d: &Delivery, t: &DeliveryTicket, f: &DesignFacts) -> bool {
    t.design_skipped.is_none() && f.on && ((d.design.is_none() && needs_design(state, d, t)) || (f.grill.is_some() && is_ui(state, d, t)))
}

/// Whether ticket `t` waits for the design: nobody has started it, and it's held for the design.
pub(crate) fn waits_for_design(state: &AppState, d: &Delivery, t: &DeliveryTicket, f: &DesignFacts) -> bool {
    t.state == "open" && t.agent.is_empty() && held_for_design(state, d, t, f)
}

/// The UI tickets of `d` that only wait for the design, named as the Lead reads them: blocked by nothing else.
pub(crate) fn waiting_for_design(state: &AppState, d: &Delivery) -> Vec<String> {
    only_design(state, d, &DesignFacts::of(state, d)).into_iter().map(|t| tag(d, t)).collect()
}

/// The tickets of `d` that wait for the design and for nothing else.
fn only_design<'a>(state: &AppState, d: &'a Delivery, f: &DesignFacts) -> Vec<&'a DeliveryTicket> {
    d.tickets.iter().filter(|t| t.waiting_on.is_empty() && open_blockers(d, t).is_empty() && waits_for_design(state, d, t, f)).collect()
}

/// Whether nothing but the design can hold `d`: it runs, no ticket is in play (built, reviewed or waiting for CI) and
/// none is ready to hand out.
fn only_design_can_hold(state: &AppState, d: &Delivery, f: &DesignFacts) -> bool {
    let in_play = d.tickets.iter().any(|t| matches!(t.state.as_str(), "started" | "review" | "changes" | "closing" | "needs_human"));
    d.state == "running" && !in_play && ready_with(state, d, f).is_empty()
}

/// The tickets of `d` waiting for the design when that wait is all that holds it ([`only_design_can_hold`]). Its state
/// line then says so, and that the team has no Designer when its design can't come until it has one or the user skips
/// it (#687).
fn design_holds<'a>(state: &AppState, d: &'a Delivery, f: &DesignFacts) -> Vec<&'a DeliveryTicket> {
    if !only_design_can_hold(state, d, f) {
        return vec![];
    }
    only_design(state, d, f)
}

/// Whether `d`'s design can come: its UI grill runs (`f`), or its project has a Designer to run one.
fn can_design(state: &AppState, d: &Delivery, f: &DesignFacts) -> bool {
    f.grill.is_some() || team_role(state, d, "designer").is_some()
}

/// The project's Designer the cards offer `d`'s UI grill on: none while that grill runs (`f`).
fn designer_for(state: &AppState, d: &Delivery, f: &DesignFacts) -> Option<crate::db::Agent> {
    if f.grill.is_some() {
        return None;
    }
    agents_in_role(state, d, "designer").into_iter().find(|a| a.project.trim() == d.project.trim())
}

/// A started Delivery's design wait, as Needs you lists it (#683): each ticket waiting for the design and for nothing
/// else, with how the cards name it and its Loft issue; the UI grill running on it (`grill`, as `(agent id, name)`), or
/// the Designer the cards offer one on (`designer`, as in [`delivery_json`]); `no_designer` when neither can come.
pub(crate) struct DesignWaiting {
    pub tickets: Vec<(DeliveryTicket, String, Option<crate::db::Task>)>,
    pub grill: Option<(String, String)>,
    pub designer: Option<crate::db::Agent>,
    pub no_designer: bool,
}

/// [`DesignWaiting`] of `d` once it started (running or paused): None before Start, once done, or when no ticket waits.
pub(crate) fn design_waiting(state: &AppState, d: &Delivery) -> Option<DesignWaiting> {
    if !matches!(d.state.as_str(), "running" | "paused") {
        return None;
    }
    let f = DesignFacts::of(state, d);
    let tickets: Vec<(DeliveryTicket, String, Option<crate::db::Task>)> = only_design(state, d, &f).into_iter().map(|t| (t.clone(), tag(d, t), loft_issue(state, d, Some(t)))).collect();
    if tickets.is_empty() {
        return None;
    }
    let designer = designer_for(state, d, &f);
    Some(DesignWaiting { tickets, no_designer: !can_design(state, d, &f), designer, grill: f.grill })
}

/// What asking the setup agent for a Designer says, for `d`'s team, which has none to run the UI grill of `waiting`
/// (left out on a standalone ticket: it is the ticket the subject already names).
pub(crate) fn designer_setup_message(state: &AppState, d: &Delivery, waiting: &str) -> String {
    let group = team_group(&state.db.list_agents().unwrap_or_default(), d);
    let designer = crate::planning::role_label("designer");
    let team = if group.is_empty() { format!("the {} project", d.project) } else { format!("the {group} group") };
    let which = if d.standalone { String::new() } else { format!(" ({waiting})") };
    format!("Set up a {designer} for {team}: it has none to run the UI grill {} waits for{which}. Propose the {designer} it needs and create it in {team} if I approve.", subject(d))
}

/// The setup agent's name, which the cards and lines name as who to ask for a Designer.
pub(crate) fn setup_name(state: &AppState) -> String {
    let setup = crate::setup::LOFT_ID;
    state.db.get_agent(setup).ok().flatten().map_or_else(|| setup.to_string(), |a| a.name)
}

/// What the Delivery's thread says of UI tickets `design` waiting for the design. With no Designer to run the UI
/// grill (`setup`: who to ask for one, #687), it says so, as the cards do.
pub(crate) fn design_line(design: &[String], setup: Option<&str>) -> String {
    let (waits, its) = match design {
        [one] => (format!("{one} waits"), "its"),
        _ => (format!("{} wait", list_of(design)), "their"),
    };
    match (design, setup) {
        (_, Some(who)) => format!("{waits} for your design approval, and the team has no Designer: ask {who} for one to run {its} UI grill, or skip the design."),
        ([_], None) => format!("{waits} for your design approval: it starts once you approve the mockup in the UI grill."),
        _ => format!("{waits} for your design approval: they start once you approve the mockups in the UI grill."),
    }
}

/// Whether a UI grill can still go on `d` once it started: the Design step is on, and its tickets that Need design (or
/// ticket #n, a UI one) are all still waiting, so none is built before its design.
pub(crate) fn designable(state: &AppState, d: &Delivery, n: Option<i64>) -> bool {
    let ui: Vec<&DeliveryTicket> = d.tickets.iter().filter(|t| if let Some(n) = n { t.number == n && is_ui(state, d, t) } else { needs_design(state, d, t) }).collect();
    crate::loftflow::design_on(state, &d.project, &flow_group(state, d)) && !matches!(d.state.as_str(), "ready" | "settled" | "merged") && !ui.is_empty() && ui.iter().all(|t| t.state == "open" && t.agent.is_empty())
}

/// The UI grill of `d`'s spec ended, or its design came after it ended (`attach_design`): with the Design step on, the
/// UI tickets that waited for its design start now, as any ticket does when it becomes ready (`advance`). The line
/// saying what moved, empty when nothing did.
pub async fn design_settled(state: &AppState, repo: &str, spec: i64) -> String {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let Some(d) = state.db.get_delivery(repo, spec).ok().flatten() else { return String::new() };
    if d.state != "running" || !ready_tickets(state, &d).iter().any(|t| is_ui(state, &d, t)) {
        return String::new();
    }
    let line = advance(state, repo, spec).await;
    tracing::info!("delivery {repo}#{spec}: the design is approved.{}", line.trim_end());
    line
}

/// Skip design on ticket #n of spec #spec's Delivery on `repo`: the user decided it is built without a design. Only the
/// user, from their own endpoints (ADR 0004): no agent tool calls it. Recorded on the ticket with who and when, said in
/// its thread, and, once the Delivery runs, it moves on as when a ticket becomes ready ([`advance`]: the Dev, or the
/// Lead when the team has one). The ticket stays a UI ticket, so its Designer still reviews it. Refused, saying why, for
/// a ticket already being built or one that doesn't wait for the design. The line saying what it did.
pub async fn skip_design(state: &AppState, repo: &str, spec: i64, n: i64) -> Result<String, String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or_else(|| format!("Spec #{spec} on {repo} has no Delivery."))?;
    let t = d.ticket(n).ok_or_else(|| format!("#{n} isn't a ticket of {}.", subject(&d)))?;
    let name = tag(&d, t);
    if t.state == "closed" {
        return Err(format!("{name} is done, so it has no design to skip."));
    }
    if t.state != "open" || !t.agent.is_empty() {
        return Err(format!("{name} is already being built, so its design can't be skipped any more."));
    }
    if t.design_skipped.is_some() {
        return Err(format!("{name}'s design was already skipped: the Delivery builds it without one."));
    }
    if !held_for_design(state, &d, t, &DesignFacts::of(state, &d)) {
        return Err(format!("{name} doesn't wait for the design, so there's nothing to skip."));
    }
    skip_designs(state, &d, &[n]).await
}

/// Skip design on the whole of spec #spec's Delivery on `repo`, from the spec's own page and end-of-planning card: every
/// ticket that waits for the design is built without one, each said in its own thread, and the Delivery moves on once.
/// Tickets already being built, or that don't wait, are left as they are. Only the user (ADR 0004). Refused, saying why,
/// when no ticket waits. The line saying what it did.
pub async fn skip_spec_design(state: &AppState, repo: &str, spec: i64) -> Result<String, String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or_else(|| format!("Spec #{spec} on {repo} has no Delivery."))?;
    let f = DesignFacts::of(state, &d);
    let waiting: Vec<i64> = d.tickets.iter().filter(|t| waits_for_design(state, &d, t, &f)).map(|t| t.number).collect();
    if waiting.is_empty() {
        return Err(format!("No ticket of {} waits for the design, so there's nothing to skip.", subject(&d)));
    }
    skip_designs(state, &d, &waiting).await
}

/// Records Skip design on tickets `ns` of `d` (checked by the caller, which holds the repo's publish lock): who and when,
/// a line in each one's thread, then, once the Delivery runs, one [`advance`] for them all. The line saying what it did.
async fn skip_designs(state: &AppState, d: &Delivery, ns: &[i64]) -> Result<String, String> {
    let (d, names) = record_skips(state, d, ns, "user", "user", |name| format!("You skipped the design of {name}: the Delivery builds it now, without mockups. The Designer still reviews it."))?;
    tracing::info!("delivery {}#{}: the user skipped the design of {}", d.repo, d.spec, list_of(&names));
    let line = match names.as_slice() {
        [one] => format!("You skipped the design of {one}: the Delivery builds it now, without mockups. The Designer still reviews it."),
        _ => format!("You skipped the design of {}: the Delivery builds them now, without mockups. The Designer still reviews them.", list_of(&names)),
    };
    let next = if d.state == "running" { advance(state, &d.repo, d.spec).await } else { String::new() };
    Ok(format!("{line}{next}"))
}

/// Saves Skip design on tickets `ns` of `d`, `by` "user" (the button) or "grill" (a UI grill that ended with no design),
/// and writes `said(name)` in each one's thread as `author`. The Delivery as saved, and how the cards name the tickets.
fn record_skips(state: &AppState, d: &Delivery, ns: &[i64], by: &str, author: &str, said: impl Fn(&str) -> String) -> Result<(Delivery, Vec<String>), String> {
    let at = crate::db::now();
    let d = update(state, &d.repo, d.spec, |d| {
        for t in d.tickets.iter_mut().filter(|t| ns.contains(&t.number)) {
            t.design_skipped = Some(crate::db::DesignSkip { at: at.clone(), by: by.into() });
        }
    })
    .ok_or("Nothing was skipped: the Delivery record couldn't be saved.")?;
    let mut names = Vec::new();
    for t in d.tickets.iter().filter(|t| ns.contains(&t.number)) {
        let name = tag(&d, t);
        if let Some(x) = loft_issue(state, &d, Some(t)) {
            crate::tasks::log_status(state, &x, author, &said(&name));
        }
        names.push(name);
    }
    if names.is_empty() {
        return Err("The tickets left the Delivery record.".into());
    }
    Ok((d, names))
}

/// The UI grill of spec #spec's Delivery on `repo` ends with no design (`grill_end` with `no_design`): the user decided in
/// one of its rounds that the tickets need no mockup, which counts as Skip design on each ticket that waits for the
/// design (only #`only`, for a grill on one ticket of a spec). Recorded as the grill's (`by` "grill"), said in each
/// ticket's thread as `author`, the agent that ran it. The grill's end then moves the Delivery on ([`design_settled`]);
/// for a grill that had already ended (`ended`: the user stopped it), it moves on here. Refused, saying why, when no
/// ticket waits. How the cards name the tickets it freed, and the line saying what moved.
pub(crate) async fn skip_design_in_grill(state: &AppState, repo: &str, spec: i64, only: Option<i64>, author: &str, ended: bool) -> Result<(Vec<String>, String), String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or_else(|| format!("Spec #{spec} on {repo} has no Delivery."))?;
    let f = DesignFacts::of(state, &d);
    let waiting: Vec<i64> = d.tickets.iter().filter(|t| only.is_none_or(|n| t.number == n) && waits_for_design(state, &d, t, &f)).map(|t| t.number).collect();
    if waiting.is_empty() {
        return Err(format!("No ticket of {} waits for the design, so `no_design` has nothing to skip: call grill_end again without it.", subject(&d)));
    }
    let (d, names) = record_skips(state, &d, &waiting, "grill", author, |name| format!("The UI grill decided {name} needs no design: the Delivery builds it now, without mockups. The Designer still reviews it."))?;
    tracing::info!("delivery {repo}#{spec}: the UI grill decided {} need no design", list_of(&names));
    let next = if ended && d.state == "running" { advance(state, repo, spec).await } else { String::new() };
    Ok((names, next))
}

/// Skip design as a button sends it on `d`: ticket #n when it names one; with none, a standalone ticket's own (in a plan
/// kept in Loft its number is its place, 1), or on a spec every ticket that waits ([`skip_spec_design`]).
async fn skip_from_card(state: &AppState, d: &Delivery, ticket: Option<i64>) -> Result<String, crate::api::ApiError> {
    let done = match ticket {
        Some(n) => skip_design(state, &d.repo, d.spec, n).await,
        None if d.standalone => skip_design(state, &d.repo, d.spec, d.tickets.first().map(|t| t.number).ok_or_else(|| bad("This ticket's Delivery has no ticket."))?).await,
        None => skip_spec_design(state, &d.repo, d.spec).await,
    };
    done.map_err(bad)
}

#[derive(serde::Deserialize)]
pub struct SkipDesign {
    repo: String,
    spec: i64,
    #[serde(default)]
    ticket: Option<i64>,
}

/// `POST /api/deliveries/skip-design` with `{ repo, spec, ticket }`: Skip design beside UI grill on the end-of-planning
/// card. No `ticket` skips a standalone ticket's own, or on a spec every ticket that waits. The Delivery as the cards show
/// it, and what it did.
pub async fn skip_design_route(State(state): State<AppState>, Json(w): Json<SkipDesign>) -> ApiResult<Value> {
    let d = state.db.get_delivery(&w.repo, w.spec)?.ok_or_else(|| bad(format!("Spec #{} on {} has no Delivery.", w.spec, w.repo)))?;
    let message = skip_from_card(&state, &d, w.ticket).await?;
    card_reply(&state, &d, message)
}

/// `POST /api/issues/{id}/skip-design`: Skip design on a standalone ticket's issue page and its card in the chat, or on a
/// spec's page, where it skips every ticket that waits. The Delivery as the card shows it, and what it did.
pub async fn skip_design_from_issue(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    let d = delivery_of_issue(&state, &id)?;
    let message = skip_from_card(&state, &d, None).await?;
    card_reply(&state, &d, message)
}

/// The group whose LoftFlow `d` runs when its project has none of its own (ADR 0011): the group delivering it.
fn flow_group(state: &AppState, d: &Delivery) -> String {
    // The recorded group needs no agents: this runs per ticket in every status build.
    if !d.group.is_empty() {
        return d.group.clone();
    }
    team_group(&agents(state), d)
}

thread_local! {
    /// The agents [`read_agents_once`] read, while it runs.
    static AGENTS: std::cell::RefCell<Option<std::rc::Rc<Vec<crate::db::Agent>>>> = const { std::cell::RefCell::new(None) };
}

/// Every agent: read once for the whole of [`read_agents_once`], else from the database.
fn agents(state: &AppState) -> std::rc::Rc<Vec<crate::db::Agent>> {
    AGENTS.with_borrow(|a| a.clone()).unwrap_or_else(|| std::rc::Rc::new(state.db.list_agents().unwrap_or_default()))
}

/// Runs `f`, which only reads, with every agent read once: a board of hundreds of Deliveries asks for them a few
/// times per Delivery and per ticket, and each read parses every agent.
fn read_agents_once<R>(state: &AppState, f: impl FnOnce() -> R) -> R {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            AGENTS.set(None);
        }
    }
    AGENTS.set(Some(std::rc::Rc::new(state.db.list_agents().unwrap_or_default())));
    let _clear = Clear;
    f()
}

/// `group`'s LoftFlow turned its Design step off: its running Deliveries' UI tickets that waited for a design start
/// now, as for a project's ([`flow_changed`]).
pub async fn group_flow_changed(state: &AppState, group: &str) {
    // The rule the Design step reads: a Delivery runs its recorded group's flow even after its agents moved.
    let running: Vec<(String, i64)> = state.db.all_deliveries().unwrap_or_default().into_iter().filter(|d| d.state == "running" && flow_group(state, d) == group.trim()).map(|d| (d.repo, d.spec)).collect();
    for (repo, spec) in running {
        design_settled(state, &repo, spec).await;
    }
}

/// `project`'s LoftFlow turned its Design step off: a running Delivery whose UI tickets waited for the design starts them.
pub async fn flow_changed(state: &AppState, project: &str) {
    let running: Vec<(String, i64)> = state.db.all_deliveries().unwrap_or_default().into_iter().filter(|d| d.state == "running" && d.project.trim() == project.trim()).map(|d| (d.repo, d.spec)).collect();
    for (repo, spec) in running {
        design_settled(state, &repo, spec).await;
    }
}

/// Whether ticket `t` is a UI ticket whose branch has a DESIGN.md at its root: its Dev builds with it and the
/// Designer reviews against it. Only on GitHub.
async fn design_md(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> bool {
    !d.local && is_ui(state, d, t) && crate::design_md::on_branch(state, &d.repo, &d.branch).await
}

/// The Loft issue of ticket `t` (with None, of the spec or the standalone ticket): its own in a plan kept in Loft,
/// else the one mirroring its GitHub issue.
fn loft_issue(state: &AppState, d: &Delivery, t: Option<&DeliveryTicket>) -> Option<crate::db::Task> {
    if d.local {
        return state.db.get_task(t.map_or(d.spec_id.as_str(), |t| t.id.as_str())).ok().flatten();
    }
    // A ticket in another repo is mirrored from its own.
    let repo = t.map_or(d.repo.as_str(), |t| if t.repo.is_empty() { &d.repo } else { &t.repo });
    state.db.task_of_issue(repo, t.map_or(d.spec, |t| t.number)).ok().flatten()
}

/// `owner/repo#n`: how a blocker outside the spec is named.
pub(crate) fn blocker_name(repo: &str, n: i64) -> String {
    format!("{repo}#{n}")
}

/// The repo and number of a blocker named `owner/repo#n` ([`blocker_name`]). None for anything else: the repo
/// goes into a GitHub API path, so `..` as owner or repo, which would walk out of it, is refused, and so is a
/// number that isn't positive.
pub(crate) fn parse_blocker(s: &str) -> Option<(&str, i64)> {
    let (repo, n) = s.trim().split_once('#')?;
    plain_repo(repo).then_some(())?;
    Some((repo, n.parse::<i64>().ok().filter(|n| *n > 0)?))
}

/// Issue #n of `repo` closed: no ticket waits on it any more. Wakes the Lead of a running Delivery that
/// has a ticket to hand out now; a team without a Lead gets it from the mirror's next poll ([`retry`]).
/// The caller holds `held`'s publish lock; a Delivery of another repo changes under its own lock, and when
/// that is busy it is left for [`retry`] (waiting for it could deadlock two repos on each other).
pub async fn blocker_closed(state: &AppState, repo: &str, n: i64, held: &str) {
    let blocker = blocker_name(repo, n);
    let is_it = |t: &DeliveryTicket| t.state != "closed" && t.repo.eq_ignore_ascii_case(repo) && t.number == n;
    for d in state.db.all_deliveries().unwrap_or_default() {
        let elsewhere = !d.local && d.tickets.iter().any(is_it);
        if !elsewhere && !d.tickets.iter().any(|t| t.waiting_on.iter().any(|w| w.eq_ignore_ascii_case(&blocker))) {
            continue;
        }
        let _lock = if d.repo.eq_ignore_ascii_case(held) {
            None
        } else {
            match state.publish_locks.of(&d.repo).try_lock_owned() {
                Ok(l) => Some(l),
                Err(_) => continue,
            }
        };
        let Some(d) = update(state, &d.repo, d.spec, |d| {
            for t in &mut d.tickets {
                t.waiting_on.retain(|w| !w.eq_ignore_ascii_case(&blocker));
                if elsewhere && is_it(t) {
                    t.state = "closed".into();
                }
            }
        }) else {
            continue;
        };
        if elsewhere && d.state == "running" {
            match crate::planning::after_tickets(state, &d).await {
                Ok(Some(line)) => tracing::info!("delivery {}#{}: {blocker} closed.{}", d.repo, d.spec, line.trim_end()),
                Ok(None) => {}
                Err(e) => tracing::warn!("delivery {}#{}: {blocker} closed, but {e}", d.repo, d.spec),
            }
        }
        if let Some(lead) = lead_of(state, &d)
            && d.state == "running"
            && none_working(&d)
            && !ready_tickets(state, &d).is_empty()
        {
            wake_lead(state, &d, &lead, &format!("{blocker} closed: tickets that waited on it are ready."));
        }
    }
}

/// The mirror's catch-up for blockers closed where Loft doesn't see it (an issue that isn't a ticket, in a repo
/// that isn't a Loft project): each open blocker the unsettled Deliveries of `repo` wait on is read again, and
/// one that is closed stops being waited on. One that is gone or unreadable (404, 410) releases nothing: the
/// running Deliveries waiting on it stall with `blocker_gone`. An unchanged one answers 304, which costs nothing.
/// The caller holds `repo`'s publish lock.
async fn clear_closed_blockers(state: &AppState, repo: &str) {
    let mut open: Vec<String> = vec![];
    for d in state.db.deliveries(repo, true).unwrap_or_default() {
        // A ticket in another repo is read like a blocker: it's done once its issue closes.
        let elsewhere = d.tickets.iter().filter(|t| !d.local && !t.repo.is_empty() && t.state != "closed").map(|t| blocker_name(&t.repo, t.number));
        for w in d.tickets.iter().filter(|t| t.state != "closed").flat_map(|t| t.waiting_on.iter().cloned()).chain(elsewhere) {
            if !open.iter().any(|o| o.eq_ignore_ascii_case(&w)) {
                open.push(w);
            }
        }
    }
    for w in open {
        // The name was checked when it was stored, but it goes into an API path: check it again.
        let Some((r, n)) = parse_blocker(&w) else {
            tracing::warn!("delivery {repo}: {w} isn't a blocker name, left alone");
            continue;
        };
        let key = w.to_lowercase();
        let etag = state.mirror.wait_etags.lock().unwrap().get(&key).cloned();
        let closed = match crate::github::get_if_changed(state, &format!("/repos/{r}/issues/{n}"), etag.as_deref()).await {
            Ok(None) => false,
            Ok(Some((i, tag))) => {
                // Kept only while it's open: a closed one is read again until every Delivery is cleared of it.
                let closed = i["state"] == "closed";
                match tag.filter(|_| !closed) {
                    Some(tag) => state.mirror.wait_etags.lock().unwrap().insert(key, tag),
                    None => state.mirror.wait_etags.lock().unwrap().remove(&key),
                };
                closed
            }
            // Gone, or no longer readable (access lost): not the same as closed, so nothing is released. The
            // running Deliveries waiting on it stall, and Needs you shows why.
            Err(e) if crate::github::is_gone(&e) => {
                stall_on_lost_blocker(state, repo, &w);
                false
            }
            Err(e) if crate::github::is_paused(&e) => return,
            Err(e) => {
                tracing::warn!("delivery {repo}: couldn't read {w}: {e}");
                false
            }
        };
        if closed {
            blocker_closed(state, r, n, repo).await;
        }
    }
}

/// Stalls each running Delivery of `repo` with a ticket waiting on `blocker`, which Loft can't read any more. A
/// ticket in another repo that is `blocker` itself says so, and stalls the Delivery once nothing else is left to
/// build: Loft can't tell when it closes.
fn stall_on_lost_blocker(state: &AppState, repo: &str, blocker: &str) {
    for d in state.db.deliveries(repo, true).unwrap_or_default() {
        let waiting: Vec<i64> = d.tickets.iter().filter(|t| t.state != "closed" && t.waiting_on.iter().any(|w| w.eq_ignore_ascii_case(blocker))).map(|t| t.number).collect();
        if !waiting.is_empty() {
            stall(state, &d, "blocker_gone", waiting, None, None);
            continue;
        }
        let Some((r, n)) = parse_blocker(blocker) else { continue };
        let lost = |t: &DeliveryTicket| t.state == "elsewhere" && t.number == n && t.repo.eq_ignore_ascii_case(r);
        if d.local || !d.tickets.iter().any(lost) {
            continue;
        }
        let why = format!("{} Loft can't read it now (deleted, or no access), so it can't tell when it closes: restore its access, or take it off the spec.", elsewhere_in(r, n, &d.repo));
        let Some(d) = update(state, &d.repo, d.spec, |d| d.tickets.iter_mut().filter(|t| lost(t)).for_each(|t| t.skipped = why.clone())) else { continue };
        if d.state == "running" && d.tickets.iter().all(|t| matches!(t.state.as_str(), "closed" | "elsewhere")) {
            stall(state, &d, "elsewhere_gone", vec![], None, None);
        }
    }
}

/// The tickets by which `blocker` already waits, directly or through others, on `ticket` (both `(repo, number)`),
/// as `owner/repo#n` from the blocker on; None when it doesn't. Read from the Deliveries' records, so a loop is
/// found before anything is created: a ticket waiting on a blocker that waits on it would wait for ever.
pub fn wait_loop(state: &AppState, ticket: (&str, i64), blocker: (&str, i64)) -> Option<Vec<String>> {
    let all = state.db.all_deliveries().unwrap_or_default();
    let mut seen: Vec<(String, i64)> = vec![];
    let mut stack = vec![vec![(blocker.0.to_lowercase(), blocker.1)]];
    while let Some(path) = stack.pop() {
        let (r, n) = path.last().cloned().unwrap_or_default();
        if r == ticket.0.to_lowercase() && n == ticket.1 {
            return Some(path.iter().map(|(r, n)| blocker_name(r, *n)).collect());
        }
        if seen.contains(&(r.clone(), n)) {
            continue;
        }
        seen.push((r.clone(), n));
        for d in all.iter().filter(|d| d.repo.eq_ignore_ascii_case(&r)) {
            for t in d.ticket(n).into_iter().filter(|t| t.state != "closed") {
                let outside = t.waiting_on.iter().filter_map(|w| parse_blocker(w)).map(|(r, n)| (r.to_lowercase(), n));
                let inside = t.blocked_by.iter().map(|b| (r.clone(), *b));
                for next in outside.chain(inside) {
                    let mut p = path.clone();
                    p.push(next);
                    stack.push(p);
                }
            }
        }
    }
    None
}

/// What a ticket of `d` still waits on, as the briefs name it: its open blockers in the spec (`#7`) and
/// the ones outside it (`owner/repo#7`).
fn open_blockers(d: &Delivery, t: &DeliveryTicket) -> Vec<String> {
    let mut out: Vec<String> = t.blocked_by.iter().filter(|b| d.ticket(**b).is_some_and(|b| b.state != "closed")).map(|b| format!("#{b}")).collect();
    out.extend(t.waiting_on.iter().cloned());
    out
}

/// The Delivery that ticket #number on `repo` belongs to.
pub fn of_ticket(state: &AppState, repo: &str, number: i64) -> Option<Delivery> {
    state.db.deliveries(repo, false).ok()?.into_iter().find(|d| d.ticket(number).is_some())
}

/// Notes on its Delivery that ticket #number closed. The Delivery as it is now, if the ticket has one.
pub fn ticket_closed(state: &AppState, repo: &str, number: i64) -> Option<Delivery> {
    let d = of_ticket(state, repo, number)?;
    let was_closed = d.ticket(number).is_some_and(|t| t.state == "closed");
    let d = update(state, repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(number) {
            t.state = "closed".into();
        }
        if d.current == Some(number) {
            d.current = None;
        }
    })?;
    if !was_closed {
        sweep_ended(state, &d, number);
    }
    Some(d)
}

/// Ticket #n ended: the Sweep runs in the workspaces of the agents that worked on it, its Dev and the reviewers
/// whose verdict it has, each once out of its run ([`crate::sweep::ticket_ended`]).
fn sweep_ended(state: &AppState, d: &Delivery, n: i64) {
    let Some(t) = d.ticket(n) else { return };
    let mut agents = vec![builder_id(d, t).to_string()];
    agents.extend(t.verdicts.keys().filter(|role| !is_ci(role)).filter_map(|role| reviewer(state, d, t, role)).map(|a| a.id));
    let id = if d.local { t.id.clone() } else { blocker_name(if t.repo.is_empty() { &d.repo } else { &t.repo }, t.number) };
    crate::sweep::ticket_ended(state, crate::sweep::Ended { id, tag: tag(d, t) }, &agents);
}

/// The next ticket to build: of the open ones whose blockers are all closed (and, for a UI ticket, whose design is
/// approved), the one with the highest priority, the first published on a tie.
pub(crate) fn next_ticket<'a>(state: &AppState, d: &'a Delivery) -> Option<&'a DeliveryTicket> {
    let closed = |n: &i64| d.ticket(*n).is_some_and(|t| t.state == "closed");
    let f = DesignFacts::of(state, d);
    let open = d.tickets.iter().filter(|t| t.state == "open" && t.waiting_on.is_empty() && t.blocked_by.iter().all(closed) && !held_for_design(state, d, t, &f)).collect();
    by_priority(state, d, open).into_iter().next()
}

/// A priority's place in the order free Devs take work: high (and urgent) first, low last.
fn rank(priority: &str) -> u8 {
    match priority {
        "urgent" | "high" => 0,
        "low" => 2,
        _ => 1,
    }
}

/// The priority rank of ticket `t` of `d`, or of its spec with None, read from the Loft issue that holds it:
/// normal when there's none.
fn rank_of(state: &AppState, d: &Delivery, t: Option<&DeliveryTicket>) -> u8 {
    let task = match t {
        Some(t) if d.local => state.db.get_task(&t.id),
        Some(t) => state.db.task_of_issue(if t.repo.is_empty() { &d.repo } else { &t.repo }, t.number),
        None if d.local => state.db.get_task(&d.spec_id),
        None => state.db.task_of_issue(&d.repo, d.spec),
    };
    task.ok().flatten().map_or(1, |t| rank(&t.priority))
}

/// Tickets `ts` of `d`, the highest priority first; ties keep their order, the published one.
pub(crate) fn by_priority<'a>(state: &AppState, d: &Delivery, mut ts: Vec<&'a DeliveryTicket>) -> Vec<&'a DeliveryTicket> {
    ts.sort_by_cached_key(|t| rank_of(state, d, Some(t)));
    ts
}

/// The ready tickets of the running Deliveries of `d`'s project, in the order free Devs take them: the
/// highest-priority spec's first, each spec's highest-priority ticket first; ties keep the published order.
/// Named as the Lead reads them: `#7`, and `#12 (spec #10)` for a ticket of another spec than `d`'s.
fn hand_out_order(state: &AppState, d: &Delivery) -> Vec<String> {
    let project = d.project.trim();
    let mut ds: Vec<Delivery> = state.db.all_deliveries().unwrap_or_default().into_iter().filter(|o| o.state == "running" && !project.is_empty() && o.project.trim() == project).collect();
    if !ds.iter().any(|o| o.repo == d.repo && o.spec == d.spec) {
        ds.push(d.clone());
    }
    ds.sort_by_cached_key(|o| (rank_of(state, o, None), o.spec));
    ds.iter()
        .flat_map(|o| {
            let theirs = o.repo != d.repo || o.spec != d.spec;
            by_priority(state, o, ready_tickets(state, o)).into_iter().map(move |t| if theirs { format!("{} ({})", tag(o, t), subject(o)) } else { tag(o, t) })
        })
        .collect()
}

/// No ticket is being built, reviewed, waiting for its fix or waiting for the user: nothing will wake the
/// Lead by closing. A ticket whose Dev reported waiting (`wait_ticket`) doesn't count: that Dev is free.
fn none_working(d: &Delivery) -> bool {
    d.tickets.iter().all(|t| !matches!(t.state.as_str(), "review" | "changes" | "closing" | "needs_human") && !t.building())
}

/// Whether Dev `id` is building one of `d`'s tickets: started, and not waiting.
fn building(d: &Delivery, id: &str) -> bool {
    d.tickets.iter().any(|t| t.building() && builder_id(d, t) == id)
}

/// Whether Dev `id` can take a new ticket: it builds none and has at most one in review or waiting.
fn free(d: &Delivery, id: &str) -> bool {
    !building(d, id) && d.tickets.iter().filter(|t| (t.state == "review" || !t.wait_for.is_empty()) && builder_id(d, t) == id).count() <= 1
}

/// A running Delivery of a team with a Lead that has tickets to hand out and nothing in flight: it waits on the Lead.
fn waits_on_lead(state: &AppState, d: &Delivery) -> bool {
    d.state == "running" && none_working(d) && !ready_tickets(state, d).is_empty() && lead_of(state, d).is_some()
}

/// The tickets ready to hand out: open, with every blocker closed, nobody on them, and not waiting for the design.
pub(crate) fn ready_tickets<'a>(state: &AppState, d: &'a Delivery) -> Vec<&'a DeliveryTicket> {
    ready_with(state, d, &DesignFacts::of(state, d))
}

/// [`ready_tickets`], with `d`'s design facts already read.
fn ready_with<'a>(state: &AppState, d: &'a Delivery, f: &DesignFacts) -> Vec<&'a DeliveryTicket> {
    let closed = |n: &i64| d.ticket(*n).is_some_and(|t| t.state == "closed");
    d.tickets.iter().filter(|t| t.state == "open" && t.agent.is_empty() && t.waiting_on.is_empty() && t.blocked_by.iter().all(closed) && !held_for_design(state, d, t, f)).collect()
}

/// The agent building ticket `t`: the one it was handed to, else the Delivery's Dev.
fn builder_id<'a>(d: &'a Delivery, t: &'a DeliveryTicket) -> &'a str {
    if t.agent.is_empty() { &d.dev } else { &t.agent }
}

/// Whether issue `i` on GitHub has label `name` (in any case).
pub(crate) fn issue_has_label(i: &Value, name: &str) -> bool {
    i["labels"].as_array().into_iter().flatten().any(|l| l["name"].as_str().is_some_and(|l| l.eq_ignore_ascii_case(name)))
}

/// The sub-issues of spec #`spec` on `repo` as GitHub lists them, issues only (a PR or a row with no number is left
/// out). Err says it couldn't read them.
async fn spec_subs(state: &AppState, repo: &str, spec: i64) -> Result<Vec<Value>, String> {
    let subs = crate::github::get(state, &format!("/repos/{repo}/issues/{spec}/sub_issues?per_page=100")).await.map_err(|e| format!("Couldn't read spec #{spec}'s tickets on {repo}: {e}"))?;
    Ok(subs.as_array().into_iter().flatten().filter(|x| x.get("pull_request").is_none() && x["number"].is_i64()).cloned().collect())
}

/// Whether `a` works in `project`: its main project or one of its projects. An empty project has nobody.
fn works_in(a: &crate::db::Agent, project: &str) -> bool {
    let project = project.trim();
    !project.is_empty() && (a.project.trim() == project || a.has_project(project))
}

/// The group delivering a Delivery of `project` that `planner` planned: the planner's group or, with no planner (or
/// one gone), the only group whose agents work in the project. Empty when there's none, or several: Start then asks
/// the user which one ([`group_choices`]); until then the team is the project's agents, as for agents with no group.
pub(crate) fn group_for(agents: &[crate::db::Agent], project: &str, planner: &str) -> String {
    if let Some(p) = agents.iter().find(|a| !planner.is_empty() && a.id == planner) {
        return p.team().to_string();
    }
    match &groups_in(agents, project)[..] {
        [one] => one.clone(),
        _ => String::new(),
    }
}

/// The groups whose agents work in `project`, sorted.
fn groups_in(agents: &[crate::db::Agent], project: &str) -> Vec<String> {
    let mut groups: Vec<String> = agents.iter().filter(|a| works_in(a, project)).map(|a| a.team().to_string()).filter(|g| !g.is_empty()).collect();
    groups.sort_unstable();
    groups.dedup();
    groups
}

/// The Lead of the team that delivers work of `project` that `planner` planned ([`group_for`]): the one of that group
/// or, with no group, one that works in the project (the first by name when there are several). None with no Lead.
pub(crate) fn lead_in(agents: &[crate::db::Agent], project: &str, planner: &str) -> Option<crate::db::Agent> {
    let group = group_for(agents, project, planner);
    agents.iter().filter(|a| a.role == "lead" && on_team(agents, &group, project, a)).min_by_key(|a| a.name.to_lowercase()).cloned()
}

/// The groups the user picks from to deliver a Delivery of `project` that `planner` planned: with no planner (or one
/// gone) and agents of more than one group in the project, those groups. Empty when the group is plain.
pub(crate) fn group_choices(agents: &[crate::db::Agent], project: &str, planner: &str) -> Vec<String> {
    if agents.iter().any(|a| !planner.is_empty() && a.id == planner) {
        return vec![];
    }
    let groups = groups_in(agents, project);
    if groups.len() > 1 { groups } else { vec![] }
}

/// The groups Start delivery on issue `t` asks the user to pick from ([`group_choices`]): its Delivery's while it
/// hasn't started and has no group, or for one with no Delivery yet, its project's with its author as the planner.
pub(crate) fn start_choices(state: &AppState, agents: &[crate::db::Agent], t: &crate::db::Task) -> Vec<String> {
    match delivery_of_task(state, t) {
        Some(d) if d.state != "planned" || !d.group.is_empty() => vec![],
        Some(d) => group_choices(agents, &d.project, &d.planner),
        None => group_choices(agents, &t.project, if t.created_by != "user" { &t.created_by } else { "" }),
    }
}

/// Why Start delivery of `what` in `project` waits for the user to pick one of `groups`.
fn pick_group(what: &str, project: &str, groups: &[String]) -> String {
    format!("The Delivery didn't start: agents of more than one group work in {} ({}), so the user picks the group that delivers {what}.", project.trim(), list_of(groups))
}

/// The group delivering `d`: the one it recorded or, for a record from before groups, [`group_for`] now.
fn team_group(agents: &[crate::db::Agent], d: &Delivery) -> String {
    if !d.group.is_empty() {
        return d.group.clone();
    }
    group_for(agents, &d.project, &d.planner)
}

/// Whether `a` is on the team of a Delivery of `project` delivered by `group`: an agent of that group, in any of its
/// projects. When the Delivery has no group, the rule is by project: any agent that works in the project. A role the
/// group lacks is filled from the project only: a reviewer role by the project's agents in it ([`outside_reviewers`]),
/// the Lead or a Dev by an agent with no group that works in the project. Another group's Lead or Dev never is.
fn on_team(agents: &[crate::db::Agent], group: &str, project: &str, a: &crate::db::Agent) -> bool {
    if group.is_empty() {
        return works_in(a, project);
    }
    if a.team() == group {
        return true;
    }
    if agents.iter().any(|b| b.team() == group && b.role == a.role) {
        return false;
    }
    if reviews(&a.role) {
        return outside_reviewers(agents, project, &a.role).iter().any(|o| o.id == a.id);
    }
    a.team().is_empty() && works_in(a, project)
}

/// Whether `role` reviews a Delivery's work: QA, Security, the Code reviewer or the Designer.
fn reviews(role: &str) -> bool {
    crate::project_settings::REVIEWER_ROLES.iter().any(|(r, _)| *r == role)
}

/// The agents a group without reviewer `role` borrows for its Deliveries of `project`, in list order: the ones with
/// that role that work in the project and have no group, or else the ones of the first other group (in list order)
/// that has one there. Empty when nobody in the project has it.
fn outside_reviewers<'a>(agents: &'a [crate::db::Agent], project: &str, role: &str) -> Vec<&'a crate::db::Agent> {
    let has = |a: &&crate::db::Agent| a.role == role && works_in(a, project);
    let Some(first) = agents.iter().filter(has).find(|a| a.team().is_empty()).or_else(|| agents.iter().find(has)) else { return vec![] };
    agents.iter().filter(has).filter(|a| a.team() == first.team()).collect()
}

/// Who a group without reviewer `role` borrows ([`outside_reviewers`]), mid-sentence: their names, then the role and
/// their group in brackets, and `one` or `many` after it (the verb). None when nobody in the project has the role.
fn borrowed(agents: &[crate::db::Agent], project: &str, role: &str, (one, many): (&str, &str)) -> Option<String> {
    let all = outside_reviewers(agents, project, role);
    let first = all.first()?;
    let label = crate::planning::role_label(role);
    let names = list_of(&all.iter().map(|a| a.name.clone()).collect::<Vec<_>>());
    let whose = if first.team().is_empty() { format!("{label}, with no group") } else { format!("{label} of the {} group", first.team()) };
    Some(format!("{names} ({whose}) {}", if all.len() > 1 { many } else { one }))
}

/// Whether `a` is on `d`'s team ([`on_team`]).
fn in_team(agents: &[crate::db::Agent], d: &Delivery, a: &crate::db::Agent) -> bool {
    on_team(agents, &team_group(agents, d), &d.project, a)
}

/// The agents (in list order) with `role` on the team of a Delivery of `project` delivered by `group` ([`on_team`]).
fn roles_on(agents: &[crate::db::Agent], group: &str, project: &str, role: &str) -> Vec<crate::db::Agent> {
    agents.iter().filter(|a| a.role == role && on_team(agents, group, project, a)).cloned().collect()
}

/// The first agent (in list order) with `role` on the team of a Delivery of `project` delivered by `group` ([`on_team`]).
fn role_on(agents: &[crate::db::Agent], group: &str, project: &str, role: &str) -> Option<crate::db::Agent> {
    agents.iter().find(|a| a.role == role && on_team(agents, group, project, a)).cloned()
}

/// The first agent (in list order) with `role` (the Lead, a Dev, QA, Security, Code reviewer, Designer) on `d`'s team,
/// if any: its group's ([`on_team`]). A group without a reviewer role borrows the project's; without the Lead or a
/// Dev, only an agent with no group that works in the project fills it in. With no group the rule is by project.
pub(crate) fn team_role(state: &AppState, d: &Delivery, role: &str) -> Option<crate::db::Agent> {
    let agents = agents(state);
    role_on(&agents, &team_group(&agents, d), &d.project, role)
}

/// The agents with `role` that `project`'s Deliveries get by the team rule ([`on_team`]), when nobody planned them,
/// as Project settings and the LoftFlow editor show them. With agents of more than one group in the project, Start
/// asks which group delivers, so they're the agents every one of those groups gets; Err with each group's agents
/// when that depends on the group.
pub(crate) fn project_roles(agents: &[crate::db::Agent], project: &str, role: &str) -> Result<Vec<crate::db::Agent>, Vec<(String, Vec<crate::db::Agent>)>> {
    let groups = groups_in(agents, project);
    if groups.len() < 2 {
        return Ok(roles_on(agents, &group_for(agents, project, ""), project, role));
    }
    let each: Vec<(String, Vec<crate::db::Agent>)> = groups.iter().map(|g| (g.clone(), roles_on(agents, g, project, role))).collect();
    let ids = |all: &[crate::db::Agent]| all.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
    if each.iter().all(|(_, all)| ids(all) == ids(&each[0].1)) {
        return Ok(each.into_iter().next().map(|(_, all)| all).unwrap_or_default());
    }
    Err(each)
}

/// The first agent with `role` that `project`'s Deliveries get ([`project_roles`]); Err with each group's first.
pub(crate) fn project_role(agents: &[crate::db::Agent], project: &str, role: &str) -> Result<Option<crate::db::Agent>, Vec<(String, Option<crate::db::Agent>)>> {
    project_roles(agents, project, role).map(|all| all.into_iter().next()).map_err(|each| each.into_iter().map(|(g, all)| (g, all.into_iter().next())).collect())
}

/// The spec thread's lines for the reviewer roles a Delivery delivered by a group uses and the group has no one in:
/// the agent the project lends it and its group, or, when nobody in the project has the role, that it's skipped. The
/// roles are the ones of the project's LoftFlow check steps (a role with a label only when a ticket carries it) and
/// the Code reviewer when the flow ends with the final Code Review. None for a Delivery with no group: its team is the
/// project's agents.
fn outside_reviewer_lines(state: &AppState, d: &Delivery) -> Vec<String> {
    let agents = state.db.list_agents().unwrap_or_default();
    let group = team_group(&agents, d);
    if group.is_empty() {
        return vec![];
    }
    let (checks, roles) = flow_reviewers(state, d, &group);
    let what = |role: &str| if checks.iter().any(|r| r == role) { "reviews its tickets" } else { "does its final review" };
    roles
        .iter()
        .map(String::as_str)
        .filter(|r| !agents.iter().any(|a| a.team() == group && a.role == *r))
        .map(|r| {
            let label = crate::planning::role_label(r);
            let verb = if what(r) == "reviews its tickets" { ("reviews its tickets", "review its tickets") } else { ("does its final review", "do its final review") };
            match borrowed(&agents, &d.project, r, verb) {
                Some(who) => format!("The {group} group has no {label}, so {who} for {}.", subject(d)),
                None => format!("The {group} group has no {label}, and nobody in {} has one either, so {} goes without a {label}.", d.project.trim(), subject(d)),
            }
        })
        .collect()
}

/// The reviewer roles `d` uses in the LoftFlow it runs for `group` ([`crate::loftflow::reviewer_roles`]), each once in
/// flow order: the roles of its check steps (a role whose steps all need a label only when a ticket carries one), then
/// those plus the Code reviewer when the flow ends with the final Code Review. The Design step isn't one: it keeps its
/// own wait ([`design_waiting`]).
fn flow_reviewers(state: &AppState, d: &Delivery, group: &str) -> (Vec<String>, Vec<String>) {
    let all = crate::loftflow::reviewer_roles(state, &d.project, group);
    let carried = |l: &Option<String>| l.as_deref().is_none_or(|l| d.tickets.iter().any(|t| has_label(state, d, t, l)));
    let checks: Vec<String> = all.iter().filter(|r| r.labels.iter().any(carried)).map(|r| r.role.clone()).collect();
    let mut roles = checks.clone();
    roles.extend(all.into_iter().filter(|r| r.final_review && !checks.contains(&r.role)).map(|r| r.role));
    (checks, roles)
}

/// The reviewer roles of `d`'s LoftFlow ([`flow_reviewers`]) that nobody on its team has, in flow order (#700): their
/// checks are skipped.
fn unchecked_roles(state: &AppState, d: &Delivery) -> Vec<String> {
    let agents = state.db.list_agents().unwrap_or_default();
    let group = team_group(&agents, d);
    let (_, roles) = flow_reviewers(state, d, &flow_group(state, d));
    roles.into_iter().filter(|r| roles_on(&agents, &group, &d.project, r).is_empty()).collect()
}

/// The roles `d` started without ([`Delivery::unchecked`]) that still have nobody on its team: what its Needs you
/// warning names (#700). Empty once each got an agent.
pub(crate) fn still_unchecked(state: &AppState, d: &Delivery) -> Vec<String> {
    if d.unchecked.is_empty() {
        return vec![];
    }
    let agents = state.db.list_agents().unwrap_or_default();
    let group = team_group(&agents, d);
    d.unchecked.iter().filter(|r| roles_on(&agents, &group, &d.project, r).is_empty()).cloned().collect()
}

/// What asking the setup agent for the reviewer `roles` `d`'s team lacks says (#700).
pub(crate) fn checks_setup_message(state: &AppState, d: &Delivery, roles: &[String]) -> String {
    let group = team_group(&state.db.list_agents().unwrap_or_default(), d);
    let team = if group.is_empty() { format!("the {} project", d.project.trim()) } else { format!("the {group} group") };
    let labels = list_of(&roles.iter().map(|r| format!("a {}", crate::planning::role_label(r))).collect::<Vec<_>>());
    let (them, agents) = if roles.len() > 1 { ("them", "the agents") } else { ("it", "the agent") };
    format!(
        "Set up {labels} for {team}: its LoftFlow has checks for {them}, and {} started with nobody in {them} on its team, so those checks are skipped. Propose {agents} it needs and create {them} in {team} if I approve.",
        subject(d)
    )
}

/// Once `d` started: logs [`outside_reviewer_lines`] on the spec's thread and records the roles it starts without
/// ([`unchecked_roles`]) for its Needs you warning, and has the git hooks mark its commits for Loft CI from the first
/// ([`crate::skip_checks`]), and makes the branch the agents put a PR's images on ([`make_pr_assets`]). A Start that
/// fails and is tried again doesn't do it twice, and one on a running Delivery never gets here: once per Delivery.
fn on_started(state: &AppState, d: &Delivery) {
    log_outside_reviewers(state, d);
    crate::skip_checks::follow_soon(state);
    make_pr_assets_soon(state, d);
    let roles = unchecked_roles(state, d);
    if !roles.is_empty() {
        update(state, &d.repo, d.spec, |d| d.unchecked = roles);
    }
}

/// The branch the agents put a PR's images on, as their prompt says (agents.rs). Loft makes it, never an agent:
/// Claude Code's auto mode refuses them a new ref.
const PR_ASSETS: &str = "pr-assets";

/// [`make_pr_assets`] in the background, so a slow or absent GitHub doesn't hold the Start. A failure is only logged:
/// the agents then describe what to check instead of posting an image. A plan kept in Loft has no PR, so nothing to make.
fn make_pr_assets_soon(state: &AppState, d: &Delivery) {
    if d.local {
        return;
    }
    let (state, repo, spec) = (state.clone(), d.repo.clone(), d.spec);
    tokio::spawn(async move {
        if let Err(e) = make_pr_assets(&state, &repo).await {
            tracing::warn!("delivery {repo}#{spec}: couldn't create the branch `{PR_ASSETS}` for its images: {e}");
        }
    });
}

/// Makes [`PR_ASSETS`] on `repo` at the tip of its default branch, unless it's there.
async fn make_pr_assets(state: &AppState, repo: &str) -> anyhow::Result<()> {
    match crate::github::get(state, &format!("/repos/{repo}/git/ref/heads/{PR_ASSETS}")).await {
        Ok(_) => return Ok(()),
        Err(e) if crate::github::is_gone(&e) => {}
        Err(e) => return Err(e),
    }
    let meta = crate::github::get(state, &format!("/repos/{repo}")).await?;
    let base = meta["default_branch"].as_str().filter(|b| !b.is_empty()).ok_or_else(|| anyhow::anyhow!("GitHub didn't give the repo's default branch"))?;
    let head = crate::github::get(state, &format!("/repos/{repo}/git/ref/heads/{}", crate::workflows::encode(base))).await?;
    let sha = head["object"]["sha"].as_str().ok_or_else(|| anyhow::anyhow!("GitHub gave no commit for `{base}`"))?;
    let body = json!({ "ref": format!("refs/heads/{PR_ASSETS}"), "sha": sha });
    match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{repo}/git/refs"), Some(body)).await {
        // Another Delivery on the repo, started at the same time, made it first.
        Err(e) if e.to_string().contains("Reference already exists") => Ok(()),
        made => made.map(|_| ()),
    }
}

/// A Dev of the Delivery's team: an agent with the Dev role on it ([`on_team`]), even one that doesn't have the
/// project yet (it clones the repo).
fn is_team_dev(agents: &[crate::db::Agent], d: &Delivery, a: &crate::db::Agent) -> bool {
    !d.project.trim().is_empty() && a.role == "dev" && in_team(agents, d, a)
}

/// The team's Lead, when the team also has a Dev: then the Lead hands the tickets out (`assign_ticket`).
fn lead_of(state: &AppState, d: &Delivery) -> Option<crate::db::Agent> {
    team_role(state, d, "lead").filter(|_| team_role(state, d, "dev").is_some())
}

/// How `Agent::delivery_ticket` names ticket #n of `d`, or with None the final review of its spec PR. A
/// ticket gets the key a message naming it gets (`agents::message_ticket_key`): `owner/repo#N` on GitHub,
/// its Loft issue id in a plan kept in Loft. So a hand-off by message after a Delivery wake on the same
/// ticket isn't a new one.
fn ticket_key(d: &Delivery, n: Option<i64>) -> String {
    let fallback = || format!("{}#{}/{}", d.repo, d.spec, n.map_or("final".to_string(), |n| n.to_string()));
    match n {
        Some(n) if d.local => d.tickets.iter().find(|t| t.number == n && !t.id.is_empty()).map_or_else(fallback, |t| t.id.clone()),
        Some(n) => format!("{}#{n}", d.repo),
        None => fallback(),
    }
}

/// Whether the Fresh context setting applies to `a`: to every agent but a Lead that only coordinates. A
/// Lead builds the tickets when its team (its group) has no Dev (`builder`).
pub fn fresh_context_applies(state: &AppState, a: &crate::db::Agent) -> bool {
    a.role != "lead" || !state.db.list_agents().unwrap_or_default().iter().any(|o| o.role == "dev" && !a.team().is_empty() && o.team() == a.team())
}

/// What a Delivery delivers: "spec #40", "ticket #7" for a standalone ticket, or `spec "Title"` (`ticket
/// "Title"`) kept in Loft.
pub(crate) fn subject(d: &Delivery) -> String {
    let what = if d.standalone { "ticket" } else { "spec" };
    if d.local {
        return format!("{what} \"{}\"", d.title);
    }
    format!("{what} #{}", d.spec)
}

/// How a brief names a ticket: `#7 "Title" (its GitHub link)`, or `"Title" (Loft issue <id>)`.
fn ticket_ref(d: &Delivery, t: &DeliveryTicket) -> String {
    if d.local {
        format!("\"{}\" (Loft issue {})", t.title, t.id)
    } else {
        let repo = if t.repo.is_empty() { &d.repo } else { &t.repo };
        format!("{} \"{}\" (https://github.com/{repo}/issues/{n})", tag(d, t), t.title, n = t.number)
    }
}

/// What the Delivery tools take for a ticket: its number, or its Loft issue id.
fn ticket_arg(d: &Delivery, t: &DeliveryTicket) -> String {
    if d.local { format!("\"{}\"", t.id) } else { t.number.to_string() }
}

/// How a reply names a ticket: "#7", or its title in quotes.
pub(crate) fn tag(d: &Delivery, t: &DeliveryTicket) -> String {
    if d.local {
        format!("\"{}\"", t.title)
    } else if !t.repo.is_empty() {
        blocker_name(&t.repo, t.number)
    } else {
        format!("#{}", t.number)
    }
}

/// The commit trailer naming a ticket: `Refs #7`, or `Refs <its Loft issue id>`.
fn refs(d: &Delivery, t: &DeliveryTicket) -> String {
    if d.local { format!("Refs {}", t.id) } else { format!("Refs #{}", t.number) }
}

/// The project's own folder, where a plan kept in Loft keeps its spec branch: resolved inside the projects
/// folder, never an agent's workspace, and a repo with its own `.git` folder, so Loft never runs git in a
/// repo an agent made.
fn project_dir(state: &AppState, d: &Delivery) -> Result<std::path::PathBuf, String> {
    own_repo(state, &d.project)
}

/// [`project_dir`] for `project`: its folder, or why a Delivery kept in Loft can't run git there, mid-sentence.
fn own_repo(state: &AppState, project: &str) -> Result<std::path::PathBuf, String> {
    crate::repos::project_dir(state, project)
        .filter(|dir| crate::repos::own_git_dir(dir))
        .ok_or_else(|| crate::repos::project_hint(state, project).map(|h| format!("{h}, and its Delivery needs the project folder itself to be a git repo")).unwrap_or_else(|| format!("the project folder of {} isn't a git repo of its own in the projects folder, so Loft won't run git there", project.trim())))
}

/// The folder of `repo`, a ticket's repo in a plan kept in Loft: the project folder itself when empty, else
/// that subfolder of it, which must stay inside it and be a git repo of its own. Err says why, mid-sentence.
pub(crate) fn repo_dir(state: &AppState, project: &str, repo: &str) -> Result<std::path::PathBuf, String> {
    if repo.is_empty() {
        return own_repo(state, project);
    }
    let project = project.trim();
    if repo.contains(['/', '\\']) {
        return Err(format!("`{repo}` isn't a folder directly inside {project}: name the repo's own folder"));
    }
    let root = crate::repos::project_dir(state, project).ok_or_else(|| format!("there's no folder {project} in the projects folder"))?;
    crate::repos::project_dir(state, &format!("{project}/{repo}"))
        .filter(|dir| crate::sys::within(dir, &root) && *dir != root && crate::repos::own_git_dir(dir))
        .ok_or_else(|| format!("`{repo}` isn't a git repo of its own inside {project}"))
}

/// A ticket's repo as briefs name it.
fn repo_shown(state: &AppState, d: &Delivery, repo: &str) -> String {
    repo_dir(state, &d.project, repo).unwrap_or_else(|_| state.settings.boot().projects_dir.join(d.project.trim()).join(repo)).display().to_string()
}

/// The repos a plan kept in Loft changes, each once in ticket order (empty: the project folder), with the
/// branch its spec branch merges into there.
fn repos_of(d: &Delivery) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for t in &d.tickets {
        if !out.iter().any(|(r, _)| *r == t.repo) {
            let base = if t.repo.is_empty() { d.base.clone() } else { d.bases.get(&t.repo).cloned().unwrap_or_default() };
            out.push((t.repo.clone(), base));
        }
    }
    if out.is_empty() {
        out.push((String::new(), d.base.clone()));
    }
    out
}

/// What Merge merges a plan kept in Loft's branch into: "`main`", or "`main` in api and `master` in web".
pub(crate) fn merge_into(d: &Delivery) -> String {
    let repos = repos_of(d);
    if let [(r, base)] = repos.as_slice()
        && r.is_empty()
    {
        return format!("`{base}`");
    }
    let each: Vec<String> = repos.iter().map(|(r, base)| format!("`{base}` in {}", if r.is_empty() { d.project.trim() } else { r })).collect();
    list_of(&each)
}

/// How Needs you and its push name a Delivery: the spec's (or standalone ticket's) title, else its subject.
pub(crate) fn title_of(d: &Delivery, issue_title: Option<&str>) -> String {
    let title = if d.local { Some(d.title.as_str()) } else if d.standalone { d.tickets.first().map(|t| t.title.as_str()) } else { issue_title };
    title.filter(|t| !t.trim().is_empty()).map_or_else(|| subject(d), str::to_string)
}

/// Why a Delivery stalled, mid-sentence. `resets_at` is when a usage limit frees (RFC 3339).
fn stall_why(reason: &str, resets_at: &str) -> String {
    if reason == "usage_limit" {
        return match DateTime::parse_from_rfc3339(resets_at) {
            Ok(t) => format!("the plan's usage limit was reached; it frees at {}", when(t.with_timezone(&Utc))),
            Err(_) => "the plan's usage limit was reached".into(),
        };
    }
    stall_why_fixed(reason).to_string()
}

/// A time for a stall's text: the hour on this Mac's clock, with the date when it isn't today.
fn when(t: DateTime<Utc>) -> String {
    let t = t.with_timezone(&chrono::Local);
    let fmt = if t.date_naive() == chrono::Local::now().date_naive() { "%H:%M" } else { "%b %-d, %H:%M" };
    t.format(fmt).to_string()
}

fn stall_why_fixed(reason: &str) -> &'static str {
    match reason {
        "api_error" => "the Claude API failed (overloaded, 529 or a server error) while the run Loft woke for its step was working",
        "run_failed" => "the run Loft woke for its step failed",
        "restart" => "its run was lost when Loft restarted",
        "wait_gone" => "a ticket waited on an issue or agent that is gone (deleted, or Loft can no longer read it): tell its Dev what to do, then Resume",
        "blocker_gone" => "a ticket waits on an issue in another spec or repo that is gone or that Loft can no longer read: restore access to it, then Resume",
        "elsewhere_gone" => "a ticket in another repo is gone or Loft can no longer read it, so Loft can't tell when it closes: restore access to it, or take it off the spec, then Resume",
        "ci_missing" => "its submitted commits aren't on its branch on GitHub, so Loft can't follow its CI: push them, then Resume",
        "billing" => "GitHub Actions is blocked by billing (a failed payment or the spending limit): fix it on GitHub, then Resume, and Loft re-runs the failed jobs",
        "infra" => "its CI failed twice for GitHub's infrastructure, not the code: check GitHub Actions, then Resume, and Loft re-runs the failed jobs",
        "ci_queued" => "its CI sat queued for 30 minutes without starting, with no job running: check GitHub Actions (minutes left, runners), then Resume for 30 more minutes",
        "loft_ci" => "Loft CI couldn't run a CI run, for the machine or the CI recipe rather than the code: fix what it says, then Resume, and Loft asks for the CI run again",
        _ => "the run Loft woke for its step ended without its call",
    }
}

/// The name of the agent building ticket `t`, else its id when the agent is gone.
fn builder_name(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> String {
    let id = builder_id(d, t);
    state.db.get_agent(id).ok().flatten().map_or_else(|| id.to_string(), |a| a.name)
}

/// The Devs who built the spec's tickets, each once, in ticket order.
pub(crate) fn builders(state: &AppState, d: &Delivery) -> Vec<String> {
    let mut names: Vec<String> = vec![];
    for t in d.tickets.iter().filter(|t| t.skipped.is_empty() && t.state != "open" && !builder_id(d, t).is_empty()) {
        let n = builder_name(state, d, t);
        if !names.contains(&n) {
            names.push(n);
        }
    }
    names
}

/// "A", "A and B", "A, B and C".
pub(crate) fn list_of(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Why a Delivery stalled and what waits, for Needs you: names and titles only.
pub(crate) fn stalled_reason(state: &AppState, d: &Delivery) -> String {
    let why = stall_why(&d.stall_reason, &d.stall_resets_at);
    let why = format!("{}{}", why[..1].to_uppercase(), &why[1..]);
    // Every ticket in flight, with the agent on it.
    let in_flight: Vec<&DeliveryTicket> = d.tickets.iter().filter(|t| matches!(t.state.as_str(), "started" | "review" | "closing")).collect();
    let on_ci: Vec<String> = d.stalled_on.iter().filter_map(|n| d.ticket(*n)).filter(|t| waits_for_ci(t)).map(|t| tag(d, t)).collect();
    let cant: Vec<String> = cant_run(d).iter().map(|(what, _, why)| format!("the CI run of {what} ({})", why.trim_end_matches('.'))).collect();
    let what = match d.resume_to.as_str() {
        _ if d.stall_reason == "loft_ci" && !cant.is_empty() => list_of(&cant),
        "ready" => format!("the CI of the ready {}", final_tag(d)),
        _ if crate::db::ci_stall(&d.stall_reason) && !on_ci.is_empty() => format!("the CI of {}", list_of(&on_ci)),
        "final_review" => "the final Code Review".to_string(),
        "final_fixes" if d.final_ci == "fixing" => "the fixes for the CI of the ready PR".to_string(),
        "final_fixes" if whole_run_red(d) => "the fixes for the checks Loft CI ran before the PR goes ready".to_string(),
        "final_fixes" => "the fixes from the final Code Review".to_string(),
        _ if in_flight.is_empty() => "its next step".to_string(),
        _ => list_of(&in_flight.iter().map(|t| match t.state.as_str() {
            "started" if !t.wait_for.is_empty() => format!("{} {}", tag(d, t), waiting_text(state, d, t, "your")),
            "review" if waits_for_answers(d, t) => format!("{} waiting for your answer", tag(d, t)),
            "started" => format!("building {} on {}", tag(d, t), builder_name(state, d, t)),
            "closing" => format!("closing {}", tag(d, t)),
            _ => format!("the review of {}", tag(d, t)),
        }).collect::<Vec<_>>()),
    };
    format!("{why}. Stopped at: {}", sentence(&what))
}

/// The most of a command's log a Delivery stalled by Loft CI shows in Needs you, whose text is short.
const LOFT_CI_CANT_LOG: usize = 1000;

/// The CI runs Loft couldn't run that stall `d`: whose each is (a ticket, or the PR before it goes ready), its id and
/// why.
fn cant_run(d: &Delivery) -> Vec<(String, &str, &str)> {
    let tickets = d.stalled_on.iter().filter_map(|n| d.ticket(*n)).filter(|t| waits_for_loft_ci(t) && !t.loft_ci_error.is_empty());
    let whole = (!d.final_loft_ci_error.is_empty()).then(|| (final_tag(d), d.final_loft_ci.as_str(), d.final_loft_ci_error.as_str()));
    tickets.map(|t| (tag(d, t), t.loft_ci.as_str(), t.loft_ci_error.as_str())).chain(whole).collect()
}

/// A Delivery Loft CI stalled (`stall_reason` "loft_ci"), for Needs you: what it couldn't run, short, and the text
/// with, for each ticket whose CI run failed for the machine, the command that failed and the end of its log, as plain
/// text (Needs you doesn't render Markdown).
pub(crate) fn loft_ci_cant_run(state: &AppState, d: &Delivery) -> (String, String) {
    let runs = cant_run(d);
    let cant = list_of(&runs.iter().map(|(what, _, why)| format!("the CI run of {what}: {}", why.trim_end_matches('.'))).collect::<Vec<_>>());
    let reason = if cant.is_empty() { stalled_reason(state, d) } else { format!("Loft CI couldn't run {cant}. Fix it, then Resume.") };
    let logs: Vec<String> = runs
        .iter()
        .filter_map(|(whose, id, _)| {
            let run = crate::loft_ci::get(state, id)?;
            let (i, _) = run.environment()?;
            let c = &run.commands[i];
            let mut tail = crate::loft_ci::log_tail(state, &run.id, i, 20);
            if tail.len() > LOFT_CI_CANT_LOG {
                let mut at = tail.len() - LOFT_CI_CANT_LOG;
                while !tail.is_char_boundary(at) {
                    at += 1;
                }
                tail = format!("… {}", &tail[at..]);
            }
            // Plain text, as Needs you shows it: each block indented, no Markdown fences.
            let indent = |s: &str| s.lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n");
            let what = if c.phase == "prepare" { format!("the prepare command `{}`", c.name) } else { format!("`{}`", c.name) };
            Some(format!("{whose}, {what}:\n{}\nThe end of its log:\n{}", indent(c.run.trim_end()), indent(&tail)))
        })
        .collect();
    let text = match (logs.is_empty(), loft_ci_low_disk(state, d)) {
        (true, false) => stalled_reason(state, d),
        (true, true) => format!("{reason}\n\nLoft already deleted the Loft CI checkouts of projects with no Delivery under way. Open Clean (Settings → This Mac → Disk → Check space) lists what else can be deleted: tick it, then Resume asks for the CI run again."),
        (false, _) => format!("{reason}\n\n{}", logs.join("\n\n")),
    };
    (reason, text)
}

/// Whether a CI run `d` stalled on (`stall_reason` "loft_ci") didn't start for lack of disk.
pub(crate) fn loft_ci_low_disk(state: &AppState, d: &Delivery) -> bool {
    let whole = (!d.final_loft_ci_error.is_empty()).then_some(d.final_loft_ci.as_str());
    let tickets = d.stalled_on.iter().filter_map(|n| d.ticket(*n)).filter(|t| waits_for_loft_ci(t)).map(|t| t.loft_ci.as_str());
    tickets.chain(whole).filter_map(|id| crate::loft_ci::get(state, id)).any(|r| r.low_disk.is_some())
}

/// "spec PR", or "PR" for a standalone ticket.
pub(crate) fn pr_name(d: &Delivery) -> &'static str {
    if d.standalone { "PR" } else { "spec PR" }
}

/// The number the final round's calls take: the spec PR's, or the spec's Loft issue in a plan kept in Loft.
fn final_number(d: &Delivery) -> String {
    if d.local { format!("\"{}\"", d.spec_id) } else { format!("#{}", d.pr.unwrap_or_default()) }
}

/// What a brief of the final round gives the calls for it: the spec PR's number, or the spec's Loft issue id in quotes.
fn final_arg(d: &Delivery) -> String {
    if d.local { format!("\"{}\"", d.spec_id) } else { d.pr.unwrap_or(d.spec).to_string() }
}

/// How replies name what the final Code Review looks at: "spec PR #500", or the spec branch.
fn final_tag(d: &Delivery) -> String {
    if d.local { format!("the {} `{}`", branch_name(d), d.branch) } else { format!("{} #{}", pr_name(d), d.pr.unwrap_or_default()) }
}

/// "spec branch", or "ticket branch" for a standalone ticket.
pub(crate) fn branch_name(d: &Delivery) -> &'static str {
    if d.standalone { "ticket branch" } else { "spec branch" }
}

/// The line every role brief ends its rules with: what the agent's own instructions can and can't change, and to decide
/// instead of ending on a question.
/// `arg` is what `update_issue` takes for the step's ticket: [`ticket_arg`], or [`final_arg`] in the final round.
fn own_rules(what: &str, arg: &str) -> String {
    format!("Your own instructions can add anything to this brief, like how to {what} in this project, but they can't change the Delivery's tools, its branch or how the work closes or merges. Decide with sensible defaults and carry on: don't end your run on a question. If a decision truly belongs to the user, mark the ticket blocked with the question instead (`mcp__loft__update_issue` with `id` {arg}, `status` `blocked` and the question in `error`), then end your run: Loft asks the user, and wakes you with the answer.")
}

/// The brief line that tells the Dev and every reviewer not to wait for the CI on GitHub before `to` ("submit",
/// "give your verdict"), and why (#784): Loft follows it itself, the ticket's and the ready PR's, hands a red one to
/// the Dev with its log, and closes nothing on a red CI. Empty in a plan kept in Loft, which has no CI on GitHub.
fn no_ci_wait(d: &Delivery, to: &str) -> String {
    if d.local {
        return String::new();
    }
    format!(
        "- Don't wait for the CI on GitHub to {to}: Loft follows the CI itself, the ticket's and the ready {}'s, sends a red one back to the Dev with the end of its log, and closes a ticket or finishes the Delivery only once the CI it waits for is green. Waiting for it yourself only makes the round longer.\n",
        pr_name(d)
    )
}

/// The base ticket `t`'s branch merges into, as `origin/<name>`: the PR's base, or a plan kept in Loft's own. When
/// Loft doesn't know it yet, `origin/<base>` and what `<base>` stands for.
fn origin_base(state: &AppState, d: &Delivery, t: Option<&DeliveryTicket>) -> String {
    let base = match (d.local, t) {
        (true, Some(t)) if !t.repo.is_empty() => d.bases.get(&t.repo).cloned().unwrap_or_default(),
        (true, _) => d.base.clone(),
        _ => pr_base(state, d).unwrap_or_default(),
    };
    if base.is_empty() { format!("origin/<base>` (`<base>` is the {}'s base branch)", if d.local { "spec branch" } else { pr_name(d) }) } else { format!("origin/{base}`") }
}

/// What runs the whole suite on a submit when `loft` (the project has Loft CI), so the Dev doesn't: Loft CI, or GitHub
/// for a fix of the ready PR's CI, which is the one Loft follows then. None without Loft CI.
fn suite_runner(d: &Delivery, loft: bool) -> Option<&'static str> {
    loft.then_some(if d.final_ci == "fixing" { "the CI on GitHub" } else { "Loft CI" })
}

/// What the briefs of a ticket say of the checks its CI run may skip ([`crate::loft_ci`]).
const SKIPS: &str = "A ticket's CI run can skip a check whose `paths` in the recipe cover nothing the branch changed, and says so; the final review's runs every check.";

/// The tests a Dev runs once the base is merged in: with a `runner` of the whole suite ([`suite_runner`]), only those
/// its change touches.
fn tests_to_run(runner: Option<&str>) -> String {
    format!("the tests{}", runner.map(|r| format!(" your change touches ({r} runs the whole suite)")).unwrap_or_default())
}

/// The line of a Change round's wake (a ticket's or the final one) that keeps the Dev from running the whole suite, as
/// the build wake's Loft CI line does (#852); empty without a `runner` ([`suite_runner`]).
fn no_whole_suite(runner: Option<&str>) -> String {
    runner.map(|r| format!("- Don't run the whole suite before you submit: {r} runs it. Run only the tests your change touches.\n")).unwrap_or_default()
}

/// How a Dev hands its commits in: one push per submission, with the base merged in and the tests run first
/// ([`tests_to_run`]). Every push runs the repo's CI, so a partial push costs a whole run.
fn one_push(state: &AppState, d: &Delivery, t: Option<&DeliveryTicket>, runner: Option<&str>) -> String {
    format!(
        "Push once per submission, when the work is done: `git fetch origin`, `git merge {base} into the branch (merge, not rebase), resolve any conflicts and run {tests}, then pull the branch again (other Devs may push to it while you work) and push it with `git push origin {branch}`. Every push runs the repo's CI: never push work in progress.",
        base = origin_base(state, d, t),
        branch = d.branch,
        tests = tests_to_run(runner),
    )
}

/// The Dev brief's line on Loft's git hooks, when `d`'s commits carry the mark ([`crate::skip_checks`]).
fn hooks_line(d: &Delivery) -> String {
    format!("Loft's git hooks end each commit you make on `{}` with `{}`, so GitHub runs no workflow on it before the PR is ready: leave it in, and if Loft refuses a push for a commit without it, add it as the refusal says.", d.branch, crate::skip_checks::MARK)
}

/// The Dev role brief, sent with the wake that hands a ticket to the Dev.
pub(crate) async fn dev_brief(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> String {
    let repo = &d.repo;
    let whose = if d.standalone { "ticket" } else { "spec" };
    let pr = d.pr.map(|pr| format!(" Open no PR: the {} https://github.com/{repo}/pull/{pr} is the {whose}'s only one.", pr_name(d))).unwrap_or_default();
    let spec = match (d.standalone, d.local) {
        (true, _) => String::new(),
        (_, true) => format!(" and its spec (Loft issue {})", d.spec_id),
        _ => format!(" and its spec #{}", d.spec),
    };
    let work = if d.local {
        format!("Work on the {} `{}` of the project's own repo `{}`, your clone's `origin`: fetch it and commit there. There is no PR.", branch_name(d), d.branch, repo_shown(state, d, &t.repo))
    } else {
        format!("Work on the {} `{}`: pull it and commit there.{pr}", branch_name(d), d.branch)
    };
    // Loft can't tell: the Delivery's other tickets say.
    let loft = !d.local && loft_ci_on(state, d).await.unwrap_or_else(|_| used_loft_ci(d));
    format!(
        "[Loft Delivery: {about}] This is not a message from the user. You are the Dev on this Delivery: build ticket {ticket}.\n\
         - Read the ticket{spec} first, and build only what the ticket asks.\n\
         {design}{design_md}- {work}\n\
         - {push}\n\
         - One or more commits, each message ending with `{refs}`.\n\
         {follow_ups}{loft_ci}{no_wait}- {own}\n\
         - When the commits are on GitHub and {tested}, call `mcp__loft__submit_ticket` with {arg} and all the ticket's commit SHAs, oldest first{map}. Loft hands the commits to the team's reviewers and closes the ticket when they pass{green}: never close it yourself.\n\
         - If the ticket can't go on until another issue closes or another agent answers, commit what you have, without pushing it, and call `mcp__loft__wait_ticket` with {arg}, what it waits on and why, then end your run. Never end your run mid-ticket without `submit_ticket`, `wait_ticket` or that question to the user: Loft would report the Delivery as stalled. Loft wakes you on the ticket when that issue closes or that agent messages you.",
        about = subject(d),
        ticket = ticket_ref(d, t),
        design = crate::design::brief_line(d, t.number, "build its screens from").map(|l| format!("- {l}\n")).unwrap_or_default(),
        design_md = if design_md(state, d, t).await {
            format!("- This project's look is in `DESIGN.md` at the root of the {}: read it and build the ticket's screens with its tokens and components, by their names, without inventing values it doesn't have. Change the file only when the ticket asks for it.\n", branch_name(d))
        } else {
            String::new()
        },
        refs = refs(d, t),
        arg = ticket_arg(d, t),
        own = own_rules("build and check the work", &ticket_arg(d, t)),
        follow_ups = follow_up_rules(state, d, "mcp__loft__submit_ticket", "ticket", None),
        no_wait = no_ci_wait(d, "submit"),
        push = one_push(state, d, Some(t), suite_runner(d, loft)),
        tested = if loft { "the tests you ran for what you built pass" } else { "your local tests pass" },
        loft_ci = if loft {
            format!(
                "- This project has Loft CI: on each submit Loft runs its CI recipe (`{file}`: its lint, type checks and whole test suite) on your last commit (or on the branch's newest one, when yours is behind the base branch), so don't run the whole suite before you submit: run only what you need to build and check your work. A red CI run comes back to you with the end of its log, and `mcp__loft__ci_run` with {arg} shows your ticket's last CI run whenever you need it.{mark} {SKIPS}\n",
                file = crate::loft_ci::RECIPE_FILE,
                arg = ticket_arg(d, t),
                mark = if crate::skip_checks::skips_github(state, d, true) { format!(" {}", hooks_line(d)) } else { String::new() },
            )
        } else if crate::skip_checks::skips_github(state, d, false) {
            // At the end (#802): no ticket waits for a CI, so its commits skip GitHub's workflows too.
            format!("- {}\n", hooks_line(d))
        } else {
            String::new()
        },
        map = match criteria_of(state, d, t).await.len() {
            0 => String::new(),
            n => format!(", and `map`: for each of its {n} acceptance criteria, by its number, the test that proves it (`file` and `test`), or `manual` with the steps to check it by hand when no test fits. Loft refuses a submit that leaves a criterion without proof"),
        },
        green = if d.local {
            ""
        } else if loft {
            if github_too(state, d) {
                " and its CI run is green (Loft CI runs this project's CI recipe on each submit), and its CI on GitHub too"
            } else {
                " and its CI run is green (Loft CI runs this project's CI recipe on each submit; the CI on GitHub is checked once the PR is ready)"
            }
        } else if at_the_end(state, d) {
            " (this project's CI mode is `at the end`: Loft checks the CI once the PR is ready)"
        } else {
            " and the CI is green"
        },
    )
}

/// Whether `d`'s tickets each wait for their CI before they close: on GitHub, unless its CI mode is `at the end` (then
/// only the ready PR's CI is followed). With Loft CI see [`github_per_ticket`].
fn ci_per_ticket(state: &AppState, d: &Delivery) -> bool {
    !d.local && !at_the_end(state, d)
}

/// Whether `d`'s tickets each wait for their CI on GitHub when `loft`, it has Loft CI: then only with
/// `github_ci_with_loft_ci` on ([`github_too`]), whatever its CI mode, as each ticket waits for its CI run instead.
fn github_per_ticket(state: &AppState, d: &Delivery, loft: bool) -> bool {
    match loft {
        true => !d.local && github_too(state, d),
        false => ci_per_ticket(state, d),
    }
}

/// Records how `d`'s tickets are checked ([`Delivery::ci_mode`]) from its project's settings now, as it starts (#801):
/// again on each Start while it's planned, so the last settings before it runs count. Loft CI as saved, else whether
/// its base branch has a CI recipe; nothing recorded when Loft can't tell that, so it reads the settings as they are
/// then. A plan kept in Loft has no CI to record. `d` as it is after.
pub(crate) async fn record_ci_mode(state: &AppState, d: Delivery) -> Delivery {
    if d.local || d.state != "planned" {
        return d;
    }
    let mode = match ci_mode_now(state, &d).await {
        Ok(m) => m,
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't tell whether it has a CI recipe, so its CI mode isn't recorded: {e}", d.repo, d.spec);
            return d;
        }
    };
    if d.ci_mode == Some(mode) {
        return d;
    }
    update(state, &d.repo, d.spec, |d| d.ci_mode = Some(mode)).unwrap_or(d)
}

/// `d`'s CI mode by its project's settings now ([`record_ci_mode`]). Err when Loft can't tell whether it has a recipe.
pub(crate) async fn ci_mode_now(state: &AppState, d: &Delivery) -> Result<crate::db::CiMode, String> {
    let loft_ci = match crate::project_settings::loft_ci_saved(state, &d.project) {
        Some(on) => on,
        None => crate::loft_ci::has_recipe(state, &d.project).await?,
    };
    Ok(crate::db::CiMode {
        loft_ci,
        github_too: crate::project_settings::github_ci_with_loft_ci(state, &d.project),
        at_the_end: crate::project_settings::ci_at_the_end(state, &d.project),
    })
}

/// Whether `d` turned Loft CI on or off as it started ([`Delivery::ci_mode`]), or for one that recorded nothing, its
/// project's `loft_ci` as saved now: None when never changed, and its CI recipe decides.
pub(crate) fn loft_ci_chosen(state: &AppState, d: &Delivery) -> Option<bool> {
    match d.ci_mode {
        Some(m) => Some(m.loft_ci),
        None => crate::project_settings::loft_ci_saved(state, &d.project),
    }
}

/// Whether `d`'s tickets wait for their CI on GitHub too when it has Loft CI: `github_ci_with_loft_ci` as it started, or
/// its project's now for one that recorded nothing.
pub(crate) fn github_too(state: &AppState, d: &Delivery) -> bool {
    d.ci_mode.map_or_else(|| crate::project_settings::github_ci_with_loft_ci(state, &d.project), |m| m.github_too)
}

/// Whether `d`'s CI mode is `at the end`: as it started, or its project's now for one that recorded nothing. Never with
/// Loft CI turned on ([`loft_ci_chosen`]), whatever `ci_mode` an older save left behind (#811): until its recipe
/// applies, its tickets wait for their CI on GitHub.
pub(crate) fn at_the_end(state: &AppState, d: &Delivery) -> bool {
    loft_ci_chosen(state, d) != Some(true) && d.ci_mode.map_or_else(|| crate::project_settings::ci_at_the_end(state, &d.project), |m| m.at_the_end)
}

/// Whether `d`'s tickets wait for a CI run of Loft CI: on GitHub, when it didn't start with Loft CI turned off (#800,
/// #801) and its repo has a CI recipe, or once the user approved the first recipe its branch adds (#783). Err when Loft
/// can't tell.
pub(crate) async fn loft_ci_on(state: &AppState, d: &Delivery) -> Result<bool, String> {
    if d.local || loft_ci_chosen(state, d) == Some(false) {
        return Ok(false);
    }
    // Read again: the user may have approved its first recipe since `d` was read.
    let fresh = state.db.get_delivery(&d.repo, d.spec).ok().flatten();
    if first_recipe(fresh.as_ref().unwrap_or(d)).is_some() {
        return Ok(true);
    }
    crate::loft_ci::has_recipe(state, &d.project).await
}

/// The first CI recipe the user approved for `d` (#783): its branch added it, its base branch has none, and its CI
/// runs use it while the base branch has none.
pub(crate) fn first_recipe(d: &Delivery) -> Option<&str> {
    first_of(&d.recipe_changes)
}

/// [`first_recipe`] among `changes`: the latest approved change made to no recipe (an empty `base`).
fn first_of(changes: &[crate::db::RecipeChange]) -> Option<&str> {
    changes.iter().rev().find(|c| c.base.is_empty() && c.state == "approved" && !c.text.is_empty()).map(|c| c.text.as_str())
}

/// Whether `d` went without Loft CI for good (#783): the Lead couldn't make a first recipe that passes, or the first
/// recipe was refused, so Loft asks about no other.
fn without_loft_ci(d: &Delivery) -> bool {
    d.recipe_step == "none" || d.recipe_changes.iter().any(|c| c.base.is_empty() && c.state == "refused" && c.why != MOOT)
}

/// Whether `d` gets the step of proposing its first CI recipe (#783), recorded as asked when it does: once a Delivery,
/// on GitHub, that started with Loft CI turned on (#800, #801) and has no CI recipe on its base branch, while no other
/// Delivery in work of that repo is on its own first recipe. The Delivery as it is then, or None without the step.
/// Never changed, Loft CI is off without a recipe, so a project that keeps its CI on GitHub is never asked for one.
async fn asks_for_recipe(state: &AppState, d: &Delivery) -> Option<Delivery> {
    if d.local || !d.recipe_step.is_empty() || loft_ci_chosen(state, d) != Some(true) {
        return None;
    }
    // One first recipe at a time in a repo: another Delivery in work whose Lead is on it would propose a `loft-ci.toml`
    // of its own, whose merge conflicts with this one's. Once that recipe merges, this Delivery's tickets get Loft CI.
    let proposing = |o: &Delivery| {
        (o.repo.eq_ignore_ascii_case(&d.repo) && o.spec != d.spec) && IN_WORK.contains(&o.state.as_str()) && matches!(o.recipe_step.as_str(), "asked" | "proposed") && !without_loft_ci(o)
    };
    if state.db.all_deliveries().unwrap_or_default().iter().any(proposing) {
        return None;
    }
    match crate::loft_ci::has_recipe(state, &d.project).await {
        Ok(false) => {}
        Ok(true) => return None,
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't tell whether it has a CI recipe, so the Lead isn't asked for one: {e}", d.repo, d.spec);
            return None;
        }
    }
    update(state, &d.repo, d.spec, |d| d.recipe_step = "asked".into())
}

/// Who builds the tickets: the team's Dev, or the agent that planned the spec when the team has none, as long
/// as it's on the team (or it can't hand the ticket in): see [`on_team`].
fn builder(state: &AppState, d: &Delivery, fallback: &str) -> Option<crate::db::Agent> {
    let all = state.db.list_agents().ok()?;
    let project = d.project.trim();
    let group = team_group(&all, d);
    let works_here = |a: &&crate::db::Agent| project.is_empty() || on_team(&all, &group, project, a);
    let dev = all.iter().find(|a| !project.is_empty() && a.role == "dev" && works_here(a));
    let planner = || all.iter().find(|a| a.id == d.planner).filter(works_here).or_else(|| all.iter().find(|a| a.id == fallback).filter(works_here));
    dev.or_else(planner).cloned()
}

/// The UI grill running on `d`'s spec, or on one of its tickets, or on its standalone ticket (`grill::ui_grill_on`), with
/// the agent running it: Start delivery waits for it. As `(agent id, name)`.
fn ui_grill(state: &AppState, d: &Delivery) -> Option<(String, String)> {
    let s = if d.local { crate::grill::ui_grill_on(state, "", 0, &d.spec_id) } else { crate::grill::ui_grill_on(state, &d.repo, d.spec, "") }?;
    let name = state.db.get_agent(&s.agent_id).ok().flatten().map_or_else(|| "the Designer".to_string(), |a| a.name);
    Some((s.agent_id, name))
}

/// The UI grill that keeps `d` from starting: its spec's, while it runs. With the LoftFlow's Design step on, none
/// does: the Delivery starts, and only its UI tickets wait for the design.
fn grill_blocks_start(state: &AppState, d: &Delivery) -> Option<(String, String)> {
    if crate::loftflow::design_on(state, &d.project, &flow_group(state, d)) { None } else { ui_grill(state, d) }
}

/// Why `d` can't start yet: its spec's UI grill is still running.
fn ui_grill_refusal(state: &AppState, d: &Delivery) -> Option<String> {
    let (_, name) = grill_blocks_start(state, d)?;
    Some(format!("The Delivery didn't start: the UI grill of {} is still running with {name}. Start it once that grill ends, or stop the grill first.", subject(d)))
}

/// What Start delivery did: the ticket and the agent building it, and whether it had already started. `design`: the
/// UI tickets that wait for the design when they were all it had to start (`ticket` is then 0).
pub struct Started {
    pub ticket: i64,
    pub agent: crate::db::Agent,
    pub already: bool,
    pub design: Vec<String>,
}

/// Starts the Delivery of spec #spec on `repo`: labels the first unblocked ticket `in-progress` and wakes
/// the team's Dev (or `fallback`, the agent that planned it, with no Dev) with the Dev brief. A Delivery
/// already started starts nothing. With `claim` (a spec with no Owner), Loft's user becomes its Owner once
/// nothing else can refuse the Start, just before the first ticket goes out: a refused Start claims nothing. One whose
/// group the user picks ([`group_choices`]) is refused without `group`, one of those groups, which it records then.
pub async fn start(state: &AppState, repo: &str, spec: i64, fallback: &str, claim: Option<&Claim>, group: Option<&str>) -> Result<Started, String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let mut d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or_else(|| format!("Spec #{spec} on {repo} has no Delivery."))?;
    let choices = if d.state == "planned" && d.group.is_empty() { group_choices(&state.db.list_agents().unwrap_or_default(), &d.project, &d.planner) } else { vec![] };
    // Picked here, recorded once nothing else can refuse: until then it only chooses the team.
    let picked = match group.map(str::trim) {
        _ if choices.is_empty() => None,
        Some(g) if choices.iter().any(|c| c == g) => Some(g.to_string()),
        Some(g) => return Err(format!("The Delivery didn't start: {g} isn't one of the groups that work in {} ({}).", d.project.trim(), list_of(&choices))),
        None => return Err(pick_group(&subject(&d), &d.project, &choices)),
    };
    if let Some(g) = &picked {
        d.group = g.clone();
    }
    let agent = builder(state, &d, fallback).ok_or_else(|| format!("Nobody can build the tickets: {} has no Dev, and the agent that planned it is gone or doesn't work in it.", d.project.trim()))?;
    if d.state != "planned" {
        return Ok(Started { ticket: d.current.unwrap_or_default(), agent, already: true, design: vec![] });
    }
    if let Some(why) = ui_grill_refusal(state, &d) {
        return Err(why);
    }
    // Its CI mode, before anything reads it: the standalone ticket's Start commit is marked by it. The bigger steps
    // of a start are boxed, so its future stays small (a test awaiting it on Windows' stack).
    let d = Box::pin(record_ci_mode(state, d)).await;
    let d = if d.local && d.base.is_empty() && d.bases.is_empty() {
        let repos = repos_of(&d);
        // In a folder of several repos, every ticket names the one it changes.
        let unnamed: Vec<String> = d.tickets.iter().filter(|t| t.repo.is_empty()).map(|t| format!("\"{}\"", t.title)).collect();
        let named = d.tickets.iter().any(|t| !t.repo.is_empty()) || crate::repos::project_hint(state, &d.project).is_some();
        if named && !unnamed.is_empty() && project_dir(state, &d).is_err() {
            let (verb, them) = if unnamed.len() == 1 { ("names", "it") } else { ("name", "them") };
            return Err(format!(
                "The Delivery didn't start: {} isn't a git repo itself, so each ticket names the repo inside it that it changes, and {} {verb} none yet. Publish {them} again with `repo` set.",
                d.project.trim(),
                list_of(&unnamed)
            ));
        }
        let mut bases = vec![];
        for (r, _) in &repos {
            let dir = repo_dir(state, &d.project, r).map_err(|e| format!("The Delivery didn't start: {e}."))?;
            bases.push((r.clone(), local_branch(&dir, &d.branch).await.map_err(|e| format!("The Delivery didn't start: {e}."))?));
        }
        update(state, repo, spec, |d| {
            for (r, base) in bases {
                if r.is_empty() {
                    d.base = base;
                } else {
                    d.bases.insert(r, base);
                }
            }
        })
        .ok_or("The Delivery record couldn't be saved.")?
    } else if d.standalone && d.pr.is_none() {
        let title = d.tickets.first().map(|t| t.title.clone()).unwrap_or_default();
        // With Loft CI or at the end, its "Start" commit skips GitHub's workflows like the Dev's (crate::skip_checks).
        let mark = crate::skip_checks::starts_marked(state, &d).await;
        Box::pin(crate::planning::branch_and_pr(state, repo, spec, &title, "ticket", None, mark)).await.map_err(|e| format!("The Delivery didn't start: {e}."))?;
        state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or("The Delivery record is gone.")?
    } else {
        d
    };
    let mut d = d;
    if let Some(g) = &picked {
        d.group = g.clone();
    }
    if d.branch.is_empty() {
        return Err(format!("Spec #{spec} has no spec branch yet: call publish_spec again with the same title to make it."));
    }
    // Read again as it starts: the workflows may have changed since the spec was published, or it wasn't published by Loft.
    if !d.local {
        Box::pin(crate::workflows::record(state, repo, spec)).await;
    }
    let n = next_ticket(state, &d).map(|t| t.number);
    // Only the design holds it: the Delivery runs, and its tickets that Need design start once the UI grill ends (`design_settled`).
    // A team with no Designer starts too (#687): its tickets wait, and the cards offer Skip design and asking for one.
    let design = if n.is_none() { waiting_for_design(state, &d) } else { vec![] };
    if n.is_none() {
        if design.is_empty() {
            let waits: Vec<String> = d.tickets.iter().filter(|t| t.state == "open").flat_map(|t| t.waiting_on.clone()).collect();
            let by = if waits.is_empty() { String::new() } else { format!(" It waits on {}: start the Delivery that owns {} first.", list_of(&waits), if waits.len() == 1 { "it" } else { "them" }) };
            let f = DesignFacts::of(state, &d);
            let design = if d.tickets.iter().any(|t| waits_for_design(state, &d, t, &f)) { " Its tickets that Need design wait for the design (the LoftFlow's Design step): run its UI grill first." } else { "" };
            return Err(format!("Spec #{spec} has no ticket ready to start: every open ticket is blocked, or none was published.{by}{design}"));
        }
    }
    if let Some(c) = claim {
        claim_spec(state, repo, spec, c).await.map_err(|e| format!("The Delivery didn't start: {e}."))?;
    }
    if let Some(g) = picked {
        d = update(state, repo, spec, |d| d.group = g).ok_or("The Delivery record couldn't be saved.")?;
    }
    let Some(n) = n else {
        let d = update(state, repo, spec, run).ok_or("The Delivery record couldn't be saved.")?;
        if let Some(t) = delivery_task(state, &d) {
            let setup = (!can_design(state, &d, &DesignFacts::of(state, &d))).then(|| setup_name(state));
            crate::tasks::log_status(state, &t, "loft", &format!("Delivery started. {}", design_line(&design, setup.as_deref())));
        }
        on_started(state, &d);
        let lead = lead_of(state, &d);
        // Its first CI recipe is asked for as it starts (#783), while its tickets wait for the design: the Lead's later
        // wakes never ask for it.
        if let Some(lead) = &lead
            && let Some(d) = asks_for_recipe(state, &d).await
        {
            let key = format!("{}#{}/lead", d.repo, d.spec);
            let why = "The user started this Delivery: its tickets wait for the design, so none is ready to hand out yet.";
            crate::agents::wake_on_ticket(state, &lead.id, &key, false, lead_brief_with(state, &d, why, true), wake_for(&d, Step::Assign));
        }
        let agent = lead.unwrap_or(agent);
        return Ok(Started { ticket: 0, agent, already: false, design });
    };
    if let Some(lead) = lead_of(state, &d) {
        // The Lead hands the tickets out (`assign`); the Delivery keeps the bookkeeping.
        let d = update(state, repo, spec, run).ok_or("The Delivery record couldn't be saved.")?;
        on_started(state, &d);
        let why = "The user started this Delivery: hand out its tickets.";
        match asks_for_recipe(state, &d).await {
            Some(d) => {
                let key = format!("{}#{}/lead", d.repo, d.spec);
                crate::agents::wake_on_ticket(state, &lead.id, &key, false, lead_brief_with(state, &d, why, true), wake_for(&d, Step::Assign));
            }
            None => wake_lead(state, &d, &lead, why),
        }
        return Ok(Started { ticket: 0, agent: lead, already: false, design: vec![] });
    }
    Box::pin(begin(state, &d, n, &agent)).await.map_err(|e| format!("The Delivery didn't start. {e}"))?;
    on_started(state, &d);
    Ok(Started { ticket: n, agent, already: false, design: vec![] })
}

/// Logs [`outside_reviewer_lines`] on the spec's thread, once `d` has started: a Start that fails and is tried again
/// doesn't post them twice.
fn log_outside_reviewers(state: &AppState, d: &Delivery) {
    if let Some(t) = delivery_task(state, d) {
        for line in outside_reviewer_lines(state, d) {
            crate::tasks::log_status(state, &t, "loft", &line);
        }
    }
}

/// The Lead's brief: the spec, its tickets with their state, blockers and agent, and what each Dev is doing.
fn lead_brief(state: &AppState, d: &Delivery, why: &str) -> String {
    lead_brief_with(state, d, why, false)
}

/// [`lead_brief`], with `recipe` the step of proposing the first CI recipe before the hand-out (#783): only in the
/// brief of the Start that asked for it ([`asks_for_recipe`]).
fn lead_brief_with(state: &AppState, d: &Delivery, why: &str, recipe: bool) -> String {
    let agents = state.db.list_agents().unwrap_or_default();
    let f = DesignFacts::of(state, d);
    let name = |id: &str| agents.iter().find(|a| a.id == id).map_or("someone", |a| a.name.as_str()).to_string();
    let tickets: Vec<String> = d
        .tickets
        .iter()
        .map(|t| {
            let blockers = open_blockers(d, t);
            let waits_design = waits_for_design(state, d, t, &f);
            let state = match t.state.as_str() {
                "open" if !blockers.is_empty() => format!("blocked by {}", blockers.join(", ")),
                "open" if waits_design => "waiting for the design (its UI grill)".to_string(),
                "open" => "ready, nobody on it".to_string(),
                "elsewhere" if !t.repo.is_empty() => t.skipped.clone(),
                "elsewhere" => "built elsewhere".to_string(),
                s if !t.agent.is_empty() && s != "closed" => format!("{s}, with {}", name(&t.agent)),
                s => s.to_string(),
            };
            format!("  - {}: {state}", ticket_ref(d, t))
        })
        .collect();
    let devs: Vec<String> = agents
        .iter()
        .filter(|a| is_team_dev(&agents, d, a))
        .map(|a| {
            let mine = d.tickets.iter().filter(|t| t.agent == a.id);
            // A ticket whose Dev reported waiting (`wait_ticket`) isn't work: that Dev is free.
            let working = |t: &&DeliveryTicket| matches!(t.state.as_str(), "review" | "changes" | "closing" | "needs_human") || t.building();
            let on: Vec<String> = mine.clone().filter(working).map(|t| format!("{} ({})", tag(d, t), t.state)).collect();
            let waits: Vec<String> = mine.filter(|t| t.state == "started" && !t.wait_for.is_empty()).map(|t| format!("{} {}", tag(d, t), waiting_text(state, d, t, "the user's"))).collect();
            let free = if waits.is_empty() { "free".to_string() } else { format!("free ({})", waits.join(", ")) };
            format!("  - {}: {}", a.name, if on.is_empty() { free } else { format!("on {}", on.join(", ")) })
        })
        .collect();
    let order = match hand_out_order(state, d) {
        o if o.is_empty() => String::new(),
        o => format!("Ready, highest priority first: {}. Hand them out in that order, the first to a free Dev.\n", o.join(", ")),
    };
    let recipe = if recipe { recipe_step_brief(state, d) } else { String::new() };
    format!(
        "[Loft Delivery: {about}] This is not a message from the user. {why}\n\
         Tickets:\n{tickets}\n\
         Devs:\n{devs}\n\
         {order}\
         {recipe}\
         - Hand out the ready tickets with `mcp__loft__assign_ticket` (ticket and the Dev's name). You may hand several ready tickets to different Devs at once; a blocked ticket is refused. A Dev whose ticket is in review can take the next one: Loft sends it any fix first, after it submits the ticket it's building. Loft wakes the Dev with its brief, takes each ticket through review and closes it, and wakes you again when a ticket closes, when the Delivery stalls and when it's done.\n\
         - Hand out only what is ready now, and do nothing else on this Delivery: Loft coordinates it.",
        about = subject(d),
        tickets = tickets.join("\n"),
        devs = devs.join("\n"),
    )
}

/// The step of proposing `d`'s first CI recipe, ahead of the hand-out in the Lead's brief (#783).
fn recipe_step_brief(state: &AppState, d: &Delivery) -> String {
    let file = crate::loft_ci::RECIPE_FILE;
    let base = pr_base(state, d).or_else(|| crate::project_settings::base_branch(state, &d.project)).map_or_else(|| "the base branch".to_string(), |b| format!("`{b}`"));
    format!(
        "- First, before you hand out the tickets, propose this project's first CI recipe, so Loft CI checks this Delivery's tickets: the user turned Loft CI on for this project, and it has no `{file}` on {base}. Write it and try it with `mcp__loft__try_ci_recipe` as the Loft CI steps of `mcp__loft__planning_guide` say, until it passes. Then, instead of a PR of its own, commit only `{file}` on the {bname} `{branch}` (pull it first; the message ending with `Refs #{spec}`), push it, and call `mcp__loft__propose_ci_recipe` with {spec}: Loft reads `{file}` on the branch's last commit and asks the user to approve it in Needs you. Approved, the tickets submitted after that get CI runs of Loft CI, and the recipe reaches {base} when the PR merges. When you can't make one that passes (the user denies the tries, the machine lacks a tool), commit nothing and call `mcp__loft__propose_ci_recipe` with {spec} and `none`, saying why. Loft asks for this step once a Delivery.\n\
         - Then hand out the ready tickets at once: they don't wait for the user's approval, and those submitted before it get their CI runs once it's approved.\n",
        bname = branch_name(d),
        branch = d.branch,
        spec = d.spec,
    )
}

/// Wakes the team's Lead with the tickets to hand out. The caller holds the repo's publish lock.
fn wake_lead(state: &AppState, d: &Delivery, lead: &crate::db::Agent, why: &str) {
    let key = format!("{}#{}/lead", d.repo, d.spec);
    let step = Step::Assign;
    crate::agents::wake_on_ticket(state, &lead.id, &key, false, lead_brief(state, d, why), wake_for(d, step));
}

/// Whether Lead `me` leads `d`: it's on its team ([`on_team`]). A Delivery from before Deliveries had projects
/// matches a Lead with no main project either, so the Lead tools can say why it isn't theirs.
fn leads(agents: &[crate::db::Agent], me: &crate::db::Agent, d: &Delivery) -> bool {
    if d.project.trim().is_empty() {
        return me.project.trim().is_empty();
    }
    in_team(agents, d, me)
}

/// `assign_ticket`: the Lead hands ready ticket `ticket` to Dev `dev`; Loft wakes the Dev with its brief.
async fn assign(state: &AppState, me: &crate::db::Agent, args: &Value) -> Result<String, String> {
    if me.role != "lead" {
        return Err("Only the team's Lead hands out the tickets of a Delivery.".into());
    }
    // The Delivery of the Lead's team (any project its group works in, or any of its projects) that has the ticket.
    let want = number_of(&args["ticket"]).ok_or("ticket is required: the ticket's GitHub issue number or its Loft issue id")?;
    let has = |d: &Delivery| d.tickets.iter().any(|t| match &want {
        TicketNumber::GitHub(n) => !d.local && t.number == *n && t.repo.is_empty(),
        TicketNumber::Loft(id) => d.local && t.id == *id,
    });
    let agents = state.db.list_agents().map_err(|e| e.to_string())?;
    let mut found: Vec<Delivery> = state.db.all_deliveries().map_err(|e| e.to_string())?.into_iter().filter(|d| leads(&agents, me, d) && has(d)).collect();
    if found.len() > 1 {
        return Err("That ticket number is on more than one of your projects' Deliveries: name the ticket by its Loft issue id.".into());
    }
    let found = found.pop().ok_or("That isn't a ticket of a Delivery on your team: only tickets started with Start delivery go through assign_ticket.")?;
    if found.project.trim().is_empty() {
        // From before Deliveries had projects: it'd match any Lead whose main project is empty too.
        return Err("That ticket's Delivery has no project (it started before Deliveries had one), so Loft can't tell whose team it is: restart it with Start delivery.".into());
    }
    let _held = state.publish_locks.of(&found.repo).lock_owned().await;
    let d = state.db.get_delivery(&found.repo, found.spec).map_err(|e| e.to_string())?.ok_or("The Delivery record is gone.")?;
    refuse_paused(&d)?;
    let n = match &want {
        TicketNumber::GitHub(n) => *n,
        TicketNumber::Loft(id) => d.tickets.iter().find(|t| t.id == *id).map(|t| t.number).expect("just found"),
    };
    let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
    let name = tag(&d, t);
    let reassign = args["reassign"].as_bool() == Some(true) && t.state == "started" && !t.agent.is_empty();
    // A stall that waits on the Lead's hand-out (its run ended without one, or Loft restarted while it was due)
    // ends with it, whichever run hands the ticket out.
    let lead_stall = d.state == "stalled" && d.resume_to == "running" && d.stalled_on.is_empty() && !crate::db::ci_stall(&d.stall_reason);
    // A stalled Delivery (the Dev's run ended without submitting) can still move its ticket to another Dev.
    if d.state != "running" && !lead_stall && !(reassign && d.state == "stalled" && d.resume_to == "running") {
        return Err(format!("{name} can't be assigned: its Delivery isn't running."));
    }
    if !reassign && (t.state != "open" || !t.agent.is_empty()) {
        return Err(format!("{name} can't be assigned: it's {}.", match (t.state.as_str(), t.agent.is_empty()) {
            (_, true) => "not open".to_string(),
            ("review", _) => "under review: reassign it once its round ends".to_string(),
            ("started", _) => "already with a Dev (pass `reassign: true` to move it to another)".to_string(),
            _ => "already with a Dev".to_string(),
        }));
    }
    let open = open_blockers(&d, t);
    if !reassign && !open.is_empty() {
        return Err(format!("{name} is blocked by {}: assign it once they close.", open.join(", ")));
    }
    if waits_for_design(state, &d, t, &DesignFacts::of(state, &d)) {
        return Err(format!("{name} waits for the design: Loft tells you when the user approves the mockup in the UI grill."));
    }
    let key = args["dev"].as_str().unwrap_or("").trim();
    let dev = agents.iter().find(|a| a.id == key || a.name.eq_ignore_ascii_case(key)).filter(|a| is_team_dev(&agents, &d, a));
    let dev = dev.ok_or_else(|| format!("{key:?} isn't a Dev on your team."))?;
    // The pipeline: a Dev builds one ticket at a time, and takes the next only with at most one in review.
    if !free(&d, &dev.id) {
        let on: Vec<String> = d.tickets.iter().filter(|t| matches!(t.state.as_str(), "started" | "review") && builder_id(&d, t) == dev.id).map(|t| format!("{} ({})", tag(&d, t), t.state)).collect();
        return Err(format!(
            "{name} can't go to {}: they're on {}, and a Dev builds one ticket at a time, with at most one more in review. Give it to a free Dev, or assign it once they submit.",
            dev.name,
            list_of(&on)
        ));
    }
    if reassign {
        // Unlike a first assignment, this skips the blocked-by check on purpose: the ticket is already started.
        let old = t.agent.clone();
        if old == dev.id {
            return Err(format!("{name} is already with {}.", dev.name));
        }
        let d = update(state, &d.repo, d.spec, |d| {
            d.clear_stall(n);
            // `d.dev` is the Dev of the ticket in `current` (the final fixes and fallbacks read it); a parallel
            // ticket's Dev is only its `agent`, so moving that one must not take `d.dev` from the current ticket.
            if d.current == Some(n) {
                d.dev = dev.id.clone();
            }
            if let Some(x) = d.ticket_mut(n) {
                x.agent = dev.id.clone();
                // The new Dev builds it: whatever the old one waited on is theirs to find out again.
                (x.wait_for, x.wait_reason) = (String::new(), String::new());
            }
        })
        .ok_or("The Delivery record couldn't be saved.")?;
        let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
        if d.local {
            note(state, &t.id, &dev.id, &format!("Reassigned to {} by the Lead.", dev.name));
            with_dev(state, &t.id, dev);
        }
        if let Some(old) = agents.iter().find(|a| a.id == old) {
            crate::agents::fyi_from_agent(state, me, old, &format!("{name} is now with {}: the Lead moved it. Don't submit it; your commits stay on the spec branch.", dev.name));
        }
        let step = Step::Build { ticket: n, round: t.rounds };
        let mut brief = dev_brief(state, &d, t).await;
        let notes = t.notes.trim();
        if t.rounds > 0 && !notes.is_empty() {
            brief.push_str(&format!("\n\nRound {} of changes was asked:\n\n{notes}", t.rounds));
        }
        crate::agents::wake_on_ticket(state, &dev.id, &ticket_key(&d, Some(n)), true, brief, wake_for(&d, step));
        return Ok(format!("{name} moved to {}: Loft woke them with the ticket and told the previous Dev.", dev.name));
    }
    begin(state, &d, n, dev).await?;
    if lead_stall {
        update(state, &d.repo, d.spec, |d| d.unstall());
    }
    Ok(format!("{name} is with {}: Loft woke them with the ticket.", dev.name))
}

/// [`crate::repos::git`] in `dir`: its trimmed output, or what git said.
async fn git(dir: &std::path::Path, args: &[&str]) -> Result<String, String> {
    crate::repos::git(dir, args).await.map(|o| o.trim().to_string()).map_err(|e| e.to_string())
}

/// Makes the spec branch of a plan kept in Loft in the project's own repo `dir`, from the branch checked
/// out there, unless it's already there. That branch is what it merges into: returned.
async fn local_branch(dir: &std::path::Path, branch: &str) -> Result<String, String> {
    if git(dir, &["rev-parse", "--is-inside-work-tree"]).await.is_err() {
        return Err(format!("the project folder `{}` has no git repo", dir.display()));
    }
    let base = git(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).await.map_err(|e| format!("couldn't read the branch checked out in `{}`: {e}", dir.display()))?;
    if base == "HEAD" {
        return Err(format!("`{}` has no branch checked out: check out its default branch first", dir.display()));
    }
    if git(dir, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).await.is_err() {
        git(dir, &["branch", branch, &base]).await.map_err(|e| format!("couldn't create the spec branch `{branch}`: {e}"))?;
    } else if git(dir, &["rev-list", "--count", &format!("{base}..refs/heads/{branch}")]).await.map_err(|e| format!("couldn't read `{branch}`: {e}"))? != "0" {
        // Numbers start at 1 in each project: an old branch of that name isn't this Delivery's work.
        return Err(format!("`{}` already has a branch `{branch}` with commits not on `{base}`: rename or delete it, then start again", dir.display()));
    }
    Ok(base)
}

/// A plan kept in Loft: ticket `id`'s Loft issue is in progress with Dev `agent`, as a GitHub ticket labelled
/// `in-progress` is, so the Issues list and Active work show who builds it. One blocked (it needs the user) stays so.
fn with_dev(state: &AppState, id: &str, agent: &crate::db::Agent) {
    if let Ok(Some(mut x)) = state.db.get_task(id).map(|x| x.filter(|x| x.state() == "open")) {
        x.agent_id = Some(agent.id.clone());
        x.started_at.get_or_insert_with(crate::db::now);
        let status = if crate::tasks::is_active(&x) { x.status.clone() } else { "in_progress".into() };
        crate::tasks::set_status(state, &mut x, &status, &agent.id, None);
    }
}

/// Adds a note to Loft issue `id` as `author`'s.
fn note(state: &AppState, id: &str, author: &str, text: &str) {
    if let Ok(Some(t)) = state.db.get_task(id) {
        crate::tasks::log(state, &t, author, "comment", text, json!({}));
    }
}

/// Hands ticket #n of `d` to `agent`: labels it `in-progress` (in a plan kept in Loft, notes it on its
/// Loft issue), has Loft track the Delivery's PR ([`track_pr_for`]), records the ticket as the one being built, and
/// wakes the agent with the Dev brief. The caller holds the repo's publish lock.
async fn begin(state: &AppState, d: &Delivery, n: i64, agent: &crate::db::Agent) -> Result<(), String> {
    if d.local {
        let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
        // A ticket published after Start, in a repo the plan hadn't branched in yet: its spec branch is made now.
        if !t.repo.is_empty() && !d.bases.contains_key(&t.repo) {
            let dir = repo_dir(state, &d.project, &t.repo).map_err(|e| format!("{} can't start: {e}.", tag(d, t)))?;
            let base = local_branch(&dir, &d.branch).await.map_err(|e| format!("{} can't start: {e}.", tag(d, t)))?;
            let r = t.repo.clone();
            update(state, &d.repo, d.spec, |d| {
                d.bases.insert(r, base);
            })
            .ok_or("The Delivery record couldn't be saved.")?;
        }
        note(state, &t.id, &agent.id, &format!("Started by Loft's Delivery: with {} on the {} `{}`.", agent.name, branch_name(d), d.branch));
        with_dev(state, &t.id, agent);
    } else {
        label_in_progress(state, d, n).await?;
    }
    let again = back_to_draft(state, d, n).await;
    // Before the brief, which names the PR's base.
    Box::pin(track_pr_for(state, d, n, &agent.id)).await;
    // Done before (its final review passed): like a reopen, the next final review covers only what comes after now.
    let head = match &again {
        Some(a) if a.ok && !d.done_at.is_empty() => branch_head(state, d).await.ok(),
        _ => None,
    };
    let d = update(state, &d.repo, d.spec, |d| {
        if let Some(a) = again {
            if a.ok {
                // A draft again: Loft stops following the ready PR's CI and marks it ready the usual way.
                (d.ready_retry, d.final_ci, d.final_ci_since, d.final_ci_fix) = (false, String::new(), String::new(), String::new());
                d.final_no_ci.clear();
                if !d.done_at.is_empty() {
                    (d.done_at, d.final_rounds) = (String::new(), 0);
                    d.ended_at.clear();
                    d.reviewed_to = head.unwrap_or_else(|| d.reviewed_to.clone());
                }
            }
            d.draft_again = Some(a);
        }
        run(d);
        (d.current, d.dev) = (Some(n), agent.id.clone());
        if let Some(x) = d.ticket_mut(n) {
            (x.state, x.agent) = ("started".into(), agent.id.clone());
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
    let step = Step::Build { ticket: n, round: t.rounds };
    crate::agents::wake_on_ticket(state, &agent.id, &ticket_key(&d, Some(n)), true, dev_brief(state, &d, t).await, wake_for(&d, step));
    Ok(())
}

/// What the Dev does next, once it isn't building a ticket (it submitted it, or the ticket closed or went
/// back for changes): a fix waiting in its queue first, then the next unblocked ticket while at most one
/// of its tickets is in review. Nothing while it builds or fixes one, so a run is never interrupted, and
/// no new ticket while one waits for the user. The caller holds the repo's publish lock. A line for the reply.
pub(crate) async fn advance(state: &AppState, repo: &str, spec: i64) -> String {
    let Some(d) = state.db.get_delivery(repo, spec).ok().flatten() else { return String::new() };
    let mut out = String::new();
    // Fixes first: each Dev's oldest, once that Dev isn't building another ticket.
    let mut fixes: Vec<(String, i64)> = vec![];
    for t in d.tickets.iter().filter(|t| t.state == "changes") {
        let dev = builder_id(&d, t).to_string();
        if !building(&d, &dev) && !fixes.iter().any(|(x, _)| *x == dev) {
            fixes.push((dev, t.number));
        }
    }
    for (_, n) in fixes {
        out += &fix(state, &d, n);
    }
    let Some(d) = state.db.get_delivery(repo, spec).ok().flatten() else { return out };
    if let Some(lead) = lead_of(state, &d) {
        let ready: Vec<String> = by_priority(state, &d, ready_tickets(state, &d)).iter().map(|t| tag(&d, t)).collect();
        if ready.is_empty() {
            return format!("{out}\nThe {} has no ticket ready to hand out.", subject(&d));
        }
        let agents = state.db.list_agents().unwrap_or_default();
        if !agents.iter().any(|a| is_team_dev(&agents, &d, a) && free(&d, &a.id)) {
            return out;
        }
        wake_lead(state, &d, &lead, &format!("Ready to hand out now: {}.", ready.join(", ")));
        return format!("{out}\nReady: {}. {} hands them out.", ready.join(", "), lead.name);
    }
    if !out.is_empty() || d.tickets.iter().any(DeliveryTicket::building) {
        return out;
    }
    if let Some(t) = d.tickets.iter().find(|t| t.state == "needs_human") {
        return format!("\n{} waits for the user, so no new ticket starts.", tag(&d, t));
    }
    // A waiting ticket counts as one in review.
    let in_review = d.tickets.iter().filter(|t| t.state == "review" || !t.wait_for.is_empty()).count();
    if in_review > 1 {
        return String::new();
    }
    let Some(t) = next_ticket(state, &d).cloned() else {
        let f = DesignFacts::of(state, &d);
        let design: Vec<String> = d.tickets.iter().filter(|t| waits_for_design(state, &d, t, &f)).map(|t| tag(&d, t)).collect();
        return match (design.len(), in_review) {
            (0, 0) => format!("\nThe {} has no ticket left to start.", subject(&d)),
            (0, _) => String::new(),
            (1, _) => format!("\n{} waits for the design: it starts once the user approves the mockup in the UI grill.", design[0]),
            _ => format!("\n{} wait for the design: they start once the user approves the mockup in the UI grill.", list_of(&design)),
        };
    };
    let (n, name) = (t.number, tag(&d, &t));
    let Some(agent) = builder(state, &d, &d.dev) else {
        return format!("\nNobody can build {name}: the team has no Dev and the agent that planned the spec is gone.");
    };
    match begin(state, &d, n, &agent).await {
        Ok(()) => format!("\nNext: {name} is with {}.", agent.name),
        Err(e) => {
            tracing::warn!("delivery {repo}#{spec}: {e}");
            format!("\n{name} is next, but {e}: the mirror's next poll starts it.")
        }
    }
}

/// Hands the Dev the fix waiting for ticket #n: the ticket is being built again by the Dev that built it,
/// with the changes brief queued when it went back. A line for the reply.
fn fix(state: &AppState, d: &Delivery, n: i64) -> String {
    let limit = max_rounds(state, &d);
    let mut brief = String::new();
    let Some(d) = update(state, &d.repo, d.spec, |d| {
        let Some(dev) = d.ticket(n).map(|t| builder_id(d, t).to_string()) else { return };
        (d.current, d.dev) = (Some(n), dev);
        if let Some(t) = d.ticket_mut(n) {
            t.state = "started".into();
            brief = std::mem::take(&mut t.changes);
        }
    }) else {
        return String::new();
    };
    let Some(t) = d.ticket(n) else { return String::new() };
    let step = Step::Build { ticket: n, round: t.rounds };
    crate::agents::wake_on_ticket(state, builder_id(&d, t), &ticket_key(&d, Some(n)), true, brief, wake_for(&d, step));
    format!("\nNext: the Dev fixes {} (round {} of {limit}).", tag(&d, t), t.rounds)
}

/// Change round `rounds` on ticket `t` is the last: the ticket waits for the user, with `notes` (the round's list,
/// what a reassigned Dev starts from) on its Loft issue and `why` in Needs you, asked for by `by` (roles, or "ci").
/// The note for the reply, from [`needs_human`].
async fn to_user(state: &AppState, d: &Delivery, t: &DeliveryTicket, by: &[String], rounds: u32, notes: &str, why: &str) -> Result<String, String> {
    let moot = moot_loft_ci(d, t.number);
    update(state, &d.repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(t.number) {
            round_ended(t, by);
            (t.rounds, t.state) = (rounds, "needs_human".into());
            t.notes = notes.into();
        }
        d.last_notes = notes.into();
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    moot_ci_runs(state, moot.iter().map(String::as_str), &format!("a Change round of #{} made it moot", t.number));
    Ok(needs_human(state, d, Some(t), rounds, why).await)
}

/// Sends ticket #n back to its Dev with `brief` and `notes` (the round's list, what a reassigned Dev starts from), for
/// Change round `rounds`: at once when that Dev isn't building another ticket, otherwise once it submits that one,
/// before any new ticket. `by` (roles, or "ci") asked for it. The line for the reply.
async fn send_back(state: &AppState, d: &Delivery, n: i64, by: &[String], rounds: u32, notes: &str, brief: String) -> Result<String, String> {
    let limit = max_rounds(state, &d);
    let moot = moot_loft_ci(d, n);
    let d = update(state, &d.repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            round_ended(t, by);
            (t.rounds, t.notes) = (rounds, notes.into());
            (t.state, t.changes) = ("changes".into(), brief);
        }
        d.last_notes = notes.into();
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    moot_ci_runs(state, moot.iter().map(String::as_str), &format!("a Change round of #{n} made it moot"));
    let name = d.ticket(n).map(|t| tag(&d, t)).unwrap_or_default();
    let dev = d.ticket(n).map(|t| builder_id(&d, t)).unwrap_or_default();
    if let Some(other) = d.tickets.iter().find(|t| t.state == "started" && builder_id(&d, t) == dev) {
        return Ok(format!(" The Dev is building {} now: it fixes {name} (round {rounds} of {limit}) once it submits that one, before any new ticket.", tag(&d, other)));
    }
    advance(state, &d.repo, d.spec).await;
    Ok(format!(" The Dev is fixing {name} (round {rounds} of {limit})."))
}

/// The CI run ticket #n of `d` waits for, which its Change round makes moot: the Dev's fix gets a new one, and until then
/// it would hold a CI slot and its project's turn for nothing.
fn moot_loft_ci(d: &Delivery, n: i64) -> Option<String> {
    d.ticket(n).filter(|t| t.verdicts.get(LOFT_CI).is_some_and(|v| v == "pending")).map(|t| t.loft_ci.clone())
}

/// Ends ticket `t`'s Change round asked for by `by`: it's counted, and its verdicts stay (a pass is still a pass)
/// until the next submit, but a CI still pending is moot, since the fix runs it again.
fn round_ended(t: &mut DeliveryTicket, by: &[String]) {
    t.change_rounds.push(ChangeRound::now(&by.iter().map(String::as_str).collect::<Vec<_>>()));
    t.asks.clear();
    t.ci_since.clear();
    t.loft_ci_error.clear();
    for ci in ["ci", LOFT_CI] {
        if t.verdicts.get(ci).is_some_and(|v| v == "pending") {
            t.verdicts.remove(ci);
        }
    }
}

/// Whether ticket `t`'s check step still waits for a reviewer's verdict.
fn step_open(t: &DeliveryTicket) -> bool {
    t.verdicts.iter().any(|(r, v)| !is_ci(r) && v == "pending")
}

/// Whether a reviewer asked for changes on ticket `t` this round, or its CI failed.
fn asks_changes(t: &DeliveryTicket) -> bool {
    t.verdicts.values().any(|v| v == "changes")
}

/// Who asked for ticket `t`'s changes this round: its roles in the order of its check steps, then "ci" and "loft_ci".
fn askers(t: &DeliveryTicket) -> Vec<String> {
    let mut by: Vec<String> = t.checks.iter().flatten().filter(|r| t.asks.contains_key(*r)).cloned().collect();
    let rest: Vec<String> = t.asks.keys().filter(|r| !is_ci(r) && !by.contains(r)).cloned().collect();
    by.extend(rest);
    by.extend(["ci", LOFT_CI].into_iter().filter(|ci| t.asks.contains_key(*ci)).map(String::from));
    by
}

/// Every reviewer of ticket #n's check step gave its verdict and some asked for changes, or its CI failed with no
/// review left to wait for: one Change round, whose one list has each changes verdict's notes under its role and
/// the CI's failure, for the Dev. It counts against `max_rounds`, and the last one waits for the user. The line for
/// the reply.
async fn change_round(state: &AppState, d: &Delivery, n: i64) -> Result<String, String> {
    let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?.clone();
    let by = askers(&t);
    let agent = |r: &str| t.reviewers.get(r).and_then(|id| state.db.get_agent(id).ok().flatten()).map(|a| a.name);
    let heading = |r: &str| match (r, agent(r)) {
        ("ci", _) => "CI".to_string(),
        (LOFT_CI, _) => "Loft CI".to_string(),
        (r, Some(a)) => format!("{} ({a})", crate::planning::role_label(r)),
        (r, None) => crate::planning::role_label(r).to_string(),
    };
    let mut notes = by.iter().map(|r| format!("## {}\n\n{}", heading(r), t.asks[r].trim())).collect::<Vec<_>>().join("\n\n");
    // A change to the CI recipe refused since the last round: the Dev hears it once, in this one.
    let recipe = refused_recipes(d);
    let d = &match recipe.is_empty() {
        true => d.clone(),
        false => {
            notes = format!("{notes}\n\n{recipe}");
            update(state, &d.repo, d.spec, |d| d.recipe_changes.iter_mut().filter(|c| c.state == "refused").for_each(|c| c.told = true)).ok_or("The Delivery record couldn't be saved.")?
        }
    };
    let who: Vec<String> = by
        .iter()
        .map(|r| match (r.as_str(), agent(r)) {
            ("ci", _) => "the CI".to_string(),
            (LOFT_CI, _) => "Loft CI".to_string(),
            (r, Some(a)) => format!("{a} ({})", crate::planning::role_label(r)),
            (r, None) => crate::planning::role_label(r).to_string(),
        })
        .collect();
    let who = list_of(&who);
    let who = who.strip_prefix("the CI").map_or_else(|| who.clone(), |rest| format!("The CI{rest}"));
    let (rounds, limit) = (t.rounds + 1, max_rounds(state, d));
    if rounds >= limit {
        let first = |r: &String| t.asks[r].lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
        let why = by.iter().map(|r| if by.len() > 1 { format!("{}: {}", heading(r), first(r)) } else { first(r) }).collect::<Vec<_>>().join("; ");
        let user = to_user(state, d, &t, &by, rounds, &notes, &why).await?;
        return Ok(format!(" That's round {rounds} of changes on {}, so it waits for the user now{user}.", tag(d, &t)));
    }
    let brief = changes_brief(state, d, &t, rounds, &who, &notes);
    send_back(state, d, n, &by, rounds, &notes, brief).await
}

/// Refuses the verdict of a reviewer that isn't on `d`'s team ([`on_team`]): the same project in another group
/// reviews that group's Deliveries, not this one. It names who does: the group's own, or the agent the project lends
/// a group without the role ([`outside_reviewers`]). An agent that doesn't work in the project at all (another project
/// folder with the same GitHub origin) is left to the role's checks, which name the project.
fn refuse_outsider(state: &AppState, d: &Delivery, me: &crate::db::Agent) -> Result<(), String> {
    let agents = state.db.list_agents().map_err(|e| e.to_string())?;
    if in_team(&agents, d, me) || !works_in(me, &d.project) {
        return Ok(());
    }
    let group = team_group(&agents, d);
    let label = crate::planning::role_label(&me.role);
    let whose = if group.is_empty() { format!("{}'s team", d.project.trim()) } else { format!("the {group} group") };
    let who = if group.is_empty() || agents.iter().any(|a| a.team() == group && a.role == me.role) {
        format!("its own {label} reviews it")
    } else {
        borrowed(&agents, &d.project, &me.role, ("reviews it", "review it")).unwrap_or_else(|| format!("it goes without a {label}"))
    };
    Err(format!("The Delivery of {} is delivered by {whose}, and you aren't on it: {who}. Nothing was posted.", subject(d)))
}

/// The agents with `role` on `d`'s team ([`on_team`]), in list order: its group's, or the ones the project lends a
/// group without that reviewer role. With no group, the ones that work in the project.
fn agents_in_role(state: &AppState, d: &Delivery, role: &str) -> Vec<crate::db::Agent> {
    let agents = agents(state);
    roles_on(&agents, &team_group(&agents, d), &d.project, role)
}

/// The agent of `role` that reviews ticket `t`: the one its reviews went to before (or, for the Designer, the one
/// whose UI grill drew its design) while it's still on the team; else a free one: not running, with the fewest
/// reviews waiting, the first in list order on a tie.
pub(crate) fn reviewer(state: &AppState, d: &Delivery, t: &DeliveryTicket, role: &str) -> Option<crate::db::Agent> {
    let all = agents_in_role(state, d, role);
    let find = |id: &String| all.iter().find(|a| &a.id == id).cloned();
    if let Some(a) = t.reviewers.get(role).and_then(find) {
        return Some(a);
    }
    if all.len() < 2 {
        return all.into_iter().next();
    }
    // Busy: running, or with a UI grill open (waiting for the user between rounds).
    let busy = |id: &str| crate::agents::is_running(state, id) || state.db.active_grill(id).ok().flatten().is_some_and(|s| s.is_ui());
    // The Designer whose UI grill drew the spec's design comes first, unless it's busy and another one isn't.
    if let Some(a) = d.design.as_ref().filter(|_| role == "designer").and_then(|x| find(&x.by)).filter(|a| !busy(&a.id) || all.iter().all(|b| busy(&b.id))) {
        return Some(a);
    }
    let deliveries = state.db.all_deliveries().unwrap_or_default();
    let waiting = |id: &str| {
        let tickets = deliveries.iter().flat_map(|d| &d.tickets);
        tickets.filter(|t| t.verdicts.get(role).is_some_and(|v| v == "pending") && t.reviewers.get(role).is_some_and(|r| r == id)).count()
    };
    all.into_iter().min_by_key(|a| (busy(&a.id), waiting(&a.id)))
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// The line of a reviewer's brief that says what it can fix itself (`fixes`, [`crate::db::Agent::fixes`]) on `d`'s
/// branch, and how its commits, each ending with `refs`, go with its verdict.
fn what_you_fix(d: &Delivery, fixes: &str, refs: &str) -> String {
    let what = match fixes {
        "nothing" => return "What you can fix yourself is nothing: say in `notes` what's wrong, and the Dev fixes it.".into(),
        "anything" => "any file: a commit to product code has the ticket's other reviewers check it again",
        _ => "only tests and docs: a missing or wrong test, a line of docs",
    };
    format!(
        "What you can fix yourself is {what}. Commit it on the {} `{}`, each commit ending with `{refs}`, pull the branch and push it once (`git push origin {1}`: every push runs the CI), then list your commits in `commits` with your verdict. Loft refuses a verdict whose commits change a file you can't fix. A pass with your commits ends your part and waits for their CI; with changes, a failing test you commit shows the Dev the bug: name it in your notes. Anything else, say in `notes` and the Dev fixes it.",
        branch_name(d),
        d.branch,
    )
}

/// The Follow-up rules every role brief carries (spec #733), as brief lines: what a Follow-up is and the field of
/// `tool` it goes in, that a problem the `work` (ticket or spec) brought is changes, that nobody opens an issue during
/// a Delivery, who fixes a test that was already broken, and the project's open Follow-ups to mark seen again or no
/// longer happening. `fixes`: what the reviewer's agent can fix; None for the Dev.
fn follow_up_rules(state: &AppState, d: &Delivery, tool: &str, work: &str, fixes: Option<&str>) -> String {
    let (with, on) = if fixes.is_some() { ("your verdict", " whatever your verdict") } else { ("your submit", "") };
    let branch = format!("the {} `{}`", branch_name(d), d.branch);
    let broken = match fixes {
        None => format!("a reviewer whose agent can fix tests fixes it on the spot, on {branch}, when the fix changes only test or docs files; when it needs product code, hand it in as a Follow-up."),
        Some("nothing") => "you can't fix tests, so hand it in as a Follow-up.".to_string(),
        Some(_) => format!("fix it now yourself, on {branch}, when the fix changes only test or docs files, and list those commits in `commits`; when it needs product code, hand it in as a Follow-up."),
    };
    let brought = match fixes {
        None => format!("it's `changes` a reviewer would ask for in a Change round, so fix it in this {work}"),
        Some(_) => "it's `changes`, and the Dev fixes it in a Change round".to_string(),
    };
    format!(
        "- A Follow-up is a problem you found that this {work} didn't cause (an older bug, a weakness in code it didn't touch): hand it in with {with}, in `follow_ups` of `{tool}`, each with its `title`, `severity` (low, medium or high), `problem`, `how_to_see` and `fix`. It doesn't hold the {work}{on}.\n\
         - A problem in the code this {work} brought, however small, is never a Follow-up: {brought}.\n\
         - During a Delivery you create no issue, neither with `mcp__loft__create_issue` nor with `gh`: Loft creates one from each Follow-up.\n\
         - A test that was already broken or flaky: {broken}\n\
         {open}",
        open = crate::follow_ups::open_in_brief(state, &d.project, tool),
    )
}

/// The ticket reviewers' role briefs (QA, Security, the Designer on UI tickets and, when the project turns it on,
/// the Code reviewer), sent with the wake that asks for a ticket's review.
pub(crate) async fn review_brief(state: &AppState, d: &Delivery, t: &DeliveryTicket, role: &str) -> String {
    let repo = &d.repo;
    // What its agent can fix: its own setting, else the role's default.
    let fixes = reviewer(state, d, t, role).map_or_else(|| crate::db::role_fixes(role).to_string(), |a| a.fixes().to_string());
    let fixes = fixes.as_str();
    let commits = t.commits.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ");
    let pr = d.pr.map(|pr| format!(" ({} https://github.com/{repo}/pull/{pr})", pr_name(d))).unwrap_or_default();
    let place = if d.local { format!(" of the project's own repo `{}`", repo_shown(state, d, &t.repo)) } else { String::new() };
    let posted = if d.local { "on the ticket's Loft issue".to_string() } else { format!("on the {}", pr_name(d)) };
    // With a CI run of the ticket, every reviewer reads the lint, type checks and test suite there. The QA checks each
    // test fails without the change, so it changes code to test whatever its agent can fix.
    let loft_ci = if t.loft_ci.is_empty() {
        String::new()
    } else {
        format!(
            "- Loft CI runs this project's CI recipe (its lint, type checks and whole test suite) on these commits, so don't run them yourself. {} A red CI run already goes back to the Dev with its log, so don't ask for that again. {SKIPS}{}\n",
            from_ci_run(&ticket_arg(d, t), role == "qa" || fixes != "nothing"),
            output_brief(state, d, t, matches!(role, "qa" | "designer")),
        )
    };
    let (who, job) = match role {
        "qa" if !t.loft_ci.is_empty() => ("QA", "Test that they deliver the ticket's acceptance criteria: try the behaviour the ticket changes."),
        "qa" => ("QA", "Test that they deliver the ticket's acceptance criteria: run the tests and try the behaviour the ticket changes."),
        "code_reviewer" => ("Code reviewer", "Review the code: correctness, edge cases, and whether it fits the code around it. You still review the whole spec PR once every ticket is closed."),
        "designer" => ("Designer", "This is a UI ticket: run the app on the branch (a web server on your own ports, or your own Simulator), screenshot each screen and state the ticket changes, and compare them with the ticket, its `## UI` section and the spec mockups when the UI grill left them: layout, states, copy and the components reused. Keep the screenshots in your workspace, never in the repo, and say in your notes what differs and where."),
        _ => ("Security", "Check them for security problems an attacker could really use, tracing each input to where it's used. No speculative findings."),
    };
    format!(
        "[Loft Delivery: {about}] This is not a message from the user. You are {who} on this Delivery: review ticket {ticket}, submitted as {commits} on the {bname} `{branch}`{place}{pr}.\n\
         - Pull the branch and read the ticket and only these commits. {job}\n\
         {loft_ci}{map}{design}{design_md}- {fix}\n\
         {no_wait}{follow_ups}- {own}\n\
         - When you're done, call `mcp__loft__review_ticket` with {arg}, `verdict` \"pass\" or \"changes\", and `notes`: what you checked and, for changes, each problem and how to see it. Loft posts it {posted}.",
        about = subject(d),
        bname = branch_name(d),
        ticket = ticket_ref(d, t),
        arg = ticket_arg(d, t),
        fix = what_you_fix(d, fixes, &refs(d, t)),
        follow_ups = follow_up_rules(state, d, "mcp__loft__review_ticket", "ticket", Some(fixes)),
        no_wait = no_ci_wait(d, "give your verdict"),
        branch = d.branch,
        map = if role == "qa" && !t.proofs.is_empty() {
            format!(
                "- Start with the Dev's criterion → test map, below and on the {}: for each acceptance criterion, read its test and check it really proves the criterion (it fails without the change), and follow each manual one's steps. A test that doesn't prove its criterion, or a criterion it misses, is a change to ask for.\n{}\n",
                if d.local { "ticket's Loft issue" } else { pr_name(d) },
                map_text(t).lines().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n"),
            )
        } else {
            String::new()
        },
        design = crate::design::brief_line(d, t.number, "check the built screens against").map(|l| format!("- {l}\n")).unwrap_or_default(),
        design_md = if role == "designer" && design_md(state, d, t).await {
            format!("- `DESIGN.md` at the root of the {} is this project's look: in your notes, also point out what in the built UI differs from it (a color, type, spacing, radius or component that isn't the file's), and never change the file.\n", branch_name(d))
        } else {
            String::new()
        },
        own = own_rules(match role {
            "qa" => "test it",
            "code_reviewer" => "review code",
            "designer" => "run the app and screenshot it",
            _ => "check its security",
        }, &ticket_arg(d, t)),
    )
}

/// What a reviewer's brief says of the CI run it reads with `arg`, on a ticket or in the final review (#858): look there
/// for a test's result, wait for it, and compile only code of its own. `changes_code`: it may change the code to test.
/// It's advice: Loft neither blocks nor asks about a reviewer's build.
fn from_ci_run(arg: &str, changes_code: bool) -> String {
    format!(
        "To know whether a test passes on this commit, look for it in that CI run: `mcp__loft__ci_run` with {arg} and the test's name in `search`. While it's queued or running, read the code first, then wait for it with `wait` true. Compile only to run code you changed yourself.{}",
        if changes_code { " When you change the code to see a test fail, put all your changes together in one build." } else { "" }
    )
}

/// Every reviewer can use the ticket's CI output. Only QA and the Designer are asked to try the app
/// even when the recipe keeps none. Resolve the actual files through ci_run, as they may still be building.
fn output_brief(state: &AppState, d: &Delivery, t: &DeliveryTicket, tries_app: bool) -> String {
    let run = crate::loft_ci::get(state, &t.loft_ci);
    let outputs: Vec<String> = run.iter().flat_map(|r| crate::loft_ci::outputs_to_start_from(state, r)).map(|p| format!("`{p}`")).collect();
    if outputs.is_empty() {
        return if tries_app { " This ticket's CI run keeps no built app, so build the app when you need to see it run.".into() } else { String::new() };
    }
    format!(" {}", app_from_ci(&ticket_arg(d, t), &outputs))
}

/// A search gives test results only. Ask for the paths separately, always by ticket or PR number.
fn app_from_ci(arg: &str, outputs: &[String]) -> String {
    let paths = if outputs.is_empty() { String::new() } else { format!(" ({})", outputs.join(", ")) };
    format!("To run the app, use the CI output{paths} from `mcp__loft__ci_run` with {arg}, `wait` true and no `search`. Keep its data in your own workspace. Build locally only if the app is unavailable or incompatible, or to run code you changed.")
}

pub fn mcp_tools() -> Vec<Value> {
    vec![json!({
        "name": "assign_ticket",
        "description": "As the Lead on a Delivery: hand a ready ticket to a Dev of the team. Loft sets the ticket's agent and wakes the Dev with its brief. Hand several ready tickets to different Devs at once; a ticket still blocked by an open ticket is refused.",
        "inputSchema": { "type": "object", "properties": {
            "ticket": { "type": ["integer", "string"], "description": "The ticket's GitHub issue number, or its Loft issue id in a plan kept in Loft." },
            "dev": { "type": "string", "description": "The Dev's name." },
            "reassign": { "type": "boolean", "description": "true to move a ticket that is already started (or back with its Dev for changes) to another Dev, keeping its commits and rounds. Refused while it's under review." }
        }, "required": ["ticket", "dev"] }
    }), json!({
        "name": "submit_ticket",
        "description": "As the Dev on a Delivery: hand in the ticket Loft gave you once its commits are pushed to the spec branch and your local tests pass. Don't wait for the CI: Loft follows it. Loft wakes the project's ticket reviewers (its QA, its Security and, on a UI ticket, its Designer, unless its Project settings say otherwise) to review them, hands you the next unblocked ticket meanwhile, and closes the ticket when they pass and, unless the project's CI mode is `at the end`, the CI is green. On changes or a red CI, Loft waits for every reviewer's verdict, then wakes you once with one list: each reviewer's notes and the failure's log, after you submit the ticket you're building. Fix with new commits and submit again: when they change only tests and docs, only the reviewers that didn't pass review them again. A ticket with acceptance criteria needs your criterion → test map: for each criterion, the test that proves it, or `manual` with the steps when no test fits. Loft refuses a submit that leaves a criterion without proof, posts the map on the spec PR, and its QA starts from it. Submitting a fix, the last map stands unless you give a new one. Fixes asked for in the final Code Review are submitted with the spec PR's number, with no map. A problem you met that the ticket didn't cause goes in `follow_ups`: Loft creates a Loft issue labelled `follow-up` for each, and refuses the submit when one lacks a field. An open Follow-up of the project you met again goes in `seen_again` instead, and one you saw no longer happens in `no_longer_happens`, with the commit you checked it at: Loft counts the first and closes the second, and refuses the submit when one isn't an open Follow-up of the project.",
        "inputSchema": { "type": "object", "properties": {
            "number": { "type": ["integer", "string"], "description": "The ticket's GitHub issue number, or its Loft issue id in a plan kept in Loft; for final Code Review fixes, the spec PR's number, or the spec's Loft issue id." },
            "commits": { "type": "array", "items": { "type": "string" }, "description": "The SHAs of all the ticket's commits, oldest first." },
            "map": { "type": "array", "description": "The criterion → test map: one entry per proof, each criterion of the ticket's `## Acceptance criteria` with at least one. Give `file` and `test`, or `manual`.", "items": { "type": "object", "properties": {
                "criterion": { "type": ["integer", "string"], "description": "The criterion's number in the ticket's list, from 1." },
                "file": { "type": "string", "description": "The test's file, from the repo's root." },
                "test": { "type": "string", "description": "The test's name." },
                "manual": { "type": "string", "description": "When no test fits: the steps that check it by hand, and what to see." }
            }, "required": ["criterion"] } },
            "follow_ups": crate::follow_ups::schema(),
            "seen_again": crate::follow_ups::seen_again_schema(),
            "no_longer_happens": crate::follow_ups::no_longer_schema()
        }, "required": ["number", "commits"] }
    }), json!({
        "name": "wait_ticket",
        "description": "As the Dev on a Delivery: report that the ticket you're building can't go on until an issue closes (in any repo) or another agent answers. Commit what you have first, but don't push it: every push runs the CI, and you push once, when you submit the ticket. Loft shows the ticket as waiting, not stalled, may hand you another ready ticket meanwhile, and wakes you on this ticket when that issue closes or that agent messages you. End your run after calling it. The issue must be open and readable by Loft; if it's deleted, or the agent is, the Delivery stalls so the user can step in.",
        "inputSchema": { "type": "object", "properties": {
            "number": { "type": ["integer", "string"], "description": "The ticket's GitHub issue number, or its Loft issue id in a plan kept in Loft." },
            "on": { "type": "string", "description": "What it waits on: an issue as `owner/repo#N`, `#N` (on the ticket's repo) or its link, or an agent's name." },
            "reason": { "type": "string", "description": "Why, in one sentence: what the ticket needs from it." }
        }, "required": ["number", "on", "reason"] }
    }), json!({
        "name": "review_ticket",
        "description": "As QA, Security or the Designer (on UI tickets) on a Delivery, or the Code reviewer when the project has it review each ticket: give your verdict on the ticket Loft asked you to review. As the Code reviewer: give your verdict on the whole spec PR, once every ticket is closed. Loft posts it on the spec PR as a comment with your notes and, for a ticket, a `qa-passed`, `security:passed`, `design:passed`, `code-review:passed` or `changes-requested` label. On changes, Loft waits for the other reviewers of your step, then wakes the Dev once with every reviewer's notes (and a failed CI's log) in one list. When every reviewer passed a ticket and its CI is green, Loft closes it; when the Code reviewer passes the spec PR, Loft marks it ready to merge. What you can fix yourself, your brief says: commit it on the branch, push, and list your commits in `commits`. Loft checks each is on the branch and changes only files you can fix, and refuses the verdict otherwise. A pass with commits waits for their CI; changes with a failing test you committed show the Dev the bug. A problem you found that the ticket didn't cause goes in `follow_ups`, with either verdict: Loft creates a Loft issue labelled `follow-up` for each, lists them in the verdict's comment, and the ticket goes on as if there were none. An open Follow-up of the project you met again goes in `seen_again` instead, and one you saw no longer happens in `no_longer_happens`, with the commit you checked it at: Loft counts the first and closes the second. Loft refuses the verdict, and posts nothing, when a Follow-up lacks a field or an id isn't an open Follow-up of the project.",
        "inputSchema": { "type": "object", "properties": {
            "number": { "type": ["integer", "string"], "description": "The ticket's GitHub issue number, or its Loft issue id in a plan kept in Loft; for the Code reviewer, the spec PR's number, or the spec's Loft issue id." },
            "verdict": { "type": "string", "enum": ["pass", "changes"], "description": "\"changes\" for any finding; \"pass\" only when nothing is left to fix." },
            "notes": { "type": "string", "description": "What you checked; for changes, each problem and how to see it." },
            "commits": { "type": "array", "items": { "type": "string" }, "description": "Your own commits on the branch, oldest first, when you fixed something yourself (only what your brief says you can fix): their SHAs." },
            "follow_ups": crate::follow_ups::schema(),
            "seen_again": crate::follow_ups::seen_again_schema(),
            "no_longer_happens": crate::follow_ups::no_longer_schema()
        }, "required": ["number", "verdict", "notes"] }
    }), json!({
        "name": "ci_run",
        "description": "On a Delivery whose project has Loft CI (a CI recipe, `loft-ci.toml`): read the CI run Loft CI made of a ticket's last submitted commit (or of the branch's newest one, when that commit is behind the base branch: the answer names the commit it ran on) or, with the spec PR's number in the final Code Review, of the PR's last commit. Loft, never an agent, runs the recipe (lint, type checks, the test suite) and records each CI run, so read its result here instead of running them again yourself. Every reviewer uses it, the QA, the Code reviewer, Security and the Designer, on a ticket and in the final review: to know whether a test passes on that commit, search the CI run for it (`search`), waiting for one still queued or running (`wait`), rather than compile the same code again. It answers with the run's state, each command's result and the end of the log of each that failed, or says that the run is still queued or running. To know whether a test ran on that commit and how it ended, give its name as `search`: it answers with the lines of the log that match instead, of every command, those that passed too. A ticket's CI run can skip a check whose `paths` in the recipe cover nothing the branch changed: it says which and why. The final review's runs every check. When a command of the recipe lists the files it delivers (`outputs`, such as the built app), it says where the CI run kept each, its CI output: start the app from there instead of building it. Only the agents of the Delivery's team read its CI runs.",
        "inputSchema": { "type": "object", "properties": {
            "number": { "type": ["integer", "string"], "description": "The ticket's GitHub issue number; for the final Code Review, the spec PR's number." },
            "wait": { "type": "boolean", "description": "true to wait up to 10 minutes for a queued or running CI run to end before answering." },
            "search": { "type": "string", "description": "A text to find in the CI run's log, like a test's name: a piece of one line, upper or lower case alike, not a pattern. The answer is the lines that match, each with its command's name (50 at most, and it says when there are more), or that nothing matches and which commands it searched. On a running CI run it searches what the commands wrote so far; with `wait`, it searches once the run ends." }
        }, "required": ["number"] }
    }), json!({
        "name": "propose_ci_recipe",
        "description": "As the Lead, when the brief of a Delivery's start asks you for its first CI recipe (its project turned Loft CI on and has no `loft-ci.toml` on its base branch): hand that step in, once. After you tried the recipe with `try_ci_recipe` and committed only `loft-ci.toml` on the spec branch and pushed it, call it with the spec: Loft reads `loft-ci.toml` on the branch's last commit and asks the user to approve it in Needs you; approved, the Delivery's tickets submitted after that get CI runs of Loft CI. When you couldn't make a recipe that passes, call it with `none` and commit nothing: the Delivery goes on with the CI on GitHub, and Needs you tells the user why. It never approves anything: only the user does.",
        "inputSchema": { "type": "object", "properties": {
            "spec": { "type": ["integer", "string"], "description": "The spec's GitHub issue number." },
            "none": { "type": "string", "description": "Only when you couldn't make a CI recipe that passes: why, in a sentence (the user denied the tries, the machine lacks a tool). Leave it out once `loft-ci.toml` is on the spec branch." }
        }, "required": ["spec"] }
    })]
}

/// The Delivery tools only the Lead of a project with the option "the Lead can start and resume Deliveries"
/// on gets (ADR 0006): they stay off the list of everyone else.
pub fn lead_mcp_tools() -> Vec<Value> {
    vec![json!({
        "name": "start_delivery",
        "description": "As the Lead, where the project's option \"The Lead can start and resume Deliveries\" is on: start the Delivery of a spec or standalone ticket already published, like Start delivery does. Refused, with the reason, when you aren't the project's Lead, the Delivery already started, the spec has no tickets, a ticket isn't labelled ready-for-agent, none is ready, or the project already runs its maximum of Deliveries (it lists them).",
        "inputSchema": { "type": "object", "properties": {
            "ticket": { "type": ["integer", "string"], "description": "The spec's (or standalone ticket's) GitHub issue number, or its Loft issue id." },
            "reason": { "type": "string", "description": "Why you start it now: it goes in the spec's thread." }
        }, "required": ["ticket"] }
    }), json!({
        "name": "resume_delivery",
        "description": "As the Lead, where the project's option \"The Lead can start and resume Deliveries\" is on: resume a Delivery that stalled for a transient reason (usage limit, once it frees; API error; a failed or lost run; a run that ended without a question). Does what Resume does. Refused, with the reason, for a paused Delivery, anything that waits on the user, a stall that needs someone to fix something, and a usage limit that hasn't freed yet.",
        "inputSchema": { "type": "object", "properties": {
            "ticket": { "type": ["integer", "string"], "description": "The spec's (or standalone ticket's) GitHub issue number, or its Loft issue id in a plan kept in Loft." }
        }, "required": ["ticket"] }
    })]
}

/// Whether `me` is the Lead of a project whose option lets the Lead start and resume Deliveries: one of its own, or
/// one its group's agents work in.
pub fn lead_has_tools(state: &AppState, me: &crate::db::Agent) -> bool {
    if me.role != "lead" {
        return false;
    }
    let agents = if me.team().is_empty() { vec![] } else { state.db.list_agents().unwrap_or_default() };
    let group = agents.iter().filter(|a| a.team() == me.team()).flat_map(|a| std::iter::once(&a.project).chain(&a.projects));
    std::iter::once(&me.project).chain(&me.projects).chain(group).map(|p| p.trim()).any(|p| !p.is_empty() && crate::lead_delivery::options(state, p).enabled)
}

/// Whether the Lead may resume stalled `d` at `now`, or why not, and from when for a usage limit.
#[derive(Debug, PartialEq)]
enum LeadResume {
    Now,
    After(DateTime<Utc>),
    Never(String),
}

fn lead_resume_verdict(d: &Delivery, now: DateTime<Utc>) -> LeadResume {
    let what = subject(d);
    let never = |why: String| LeadResume::Never(format!("{what} {why}"));
    if d.state == "paused" {
        return never("is paused: the user paused it, and only the user resumes it.".into());
    }
    if waits_for_user(d) {
        return never("waits for the user (too many rounds of changes): only the user resumes it.".into());
    }
    if d.state != "stalled" {
        return LeadResume::Never(not_resumable(d));
    }
    if d.stall_ask.is_some() {
        return never("stalled because an agent ended its run asking the user a question: only the user resumes it, after answering.".into());
    }
    match d.stall_reason.as_str() {
        "usage_limit" => match DateTime::parse_from_rfc3339(&d.stall_resets_at) {
            Ok(t) if t.with_timezone(&Utc) > now => LeadResume::After(t.with_timezone(&Utc)),
            Ok(_) => LeadResume::Now,
            Err(_) => never("stalled on the usage limit, and Loft doesn't know when it frees: only the user resumes it.".into()),
        },
        "api_error" | "run_failed" | "restart" => LeadResume::Now,
        "no_call" => LeadResume::Now,
        other => never(format!("stalled because {}: only the user resumes it.", stall_why_fixed(other))),
    }
}

/// What the stall wake tells the Lead about resuming `d`: when the project's option is on, whether it can and from when.
fn lead_resume_hint(state: &AppState, d: &Delivery) -> Option<String> {
    if !crate::lead_delivery::options(state, d.project.trim()).enabled {
        return None;
    }
    let arg = if d.local { format!("\"{}\"", d.spec_id) } else { d.spec.to_string() };
    Some(match lead_resume_verdict(d, Utc::now()) {
        LeadResume::Now => format!(" You can resume it now: call `mcp__loft__resume_delivery` with ticket {arg}."),
        LeadResume::After(t) => format!(" You can resume it from {}: call `mcp__loft__resume_delivery` with ticket {arg} then, not before.", when(t)),
        LeadResume::Never(why) => format!(" You can't resume it: {why}"),
    })
}

/// The Lead's resumes of `d` in the last hour and the last day before `now`.
fn lead_resume_counts(d: &Delivery, now: DateTime<Utc>) -> (u32, u32) {
    let ages: Vec<chrono::Duration> = d.lead_resumes.iter().filter_map(|r| DateTime::parse_from_rfc3339(&r.at).ok()).map(|t| now - t.with_timezone(&Utc)).collect();
    let within = |w: chrono::Duration| ages.iter().filter(|a| **a < w).count() as u32;
    (within(chrono::Duration::hours(1)), within(chrono::Duration::days(1)))
}

/// How soon after a Lead's resume the same stall counts as the resume not working.
const REPEAT_STALL_MINUTES: i64 = 10;

/// The brake that holds the Lead's resume of stalled `d` back at `now` (ADR 0006), or None: the hour's or the day's
/// resumes used up, or the Delivery stopped again for the same reason within 10 minutes of the Lead's last resume.
fn resume_brake(d: &Delivery, opts: &crate::lead_delivery::Options, now: DateTime<Utc>) -> Option<String> {
    let (hour, day) = lead_resume_counts(d, now);
    if hour >= opts.resumes_per_hour {
        return Some(format!("the Lead already resumed it {hour} time(s) in the last hour (the project allows {})", opts.resumes_per_hour));
    }
    if day >= opts.resumes_per_day {
        return Some(format!("the Lead already resumed it {day} time(s) in the last day (the project allows {})", opts.resumes_per_day));
    }
    let at = |s: &str| DateTime::parse_from_rfc3339(s).ok().map(|t| t.with_timezone(&Utc));
    let last = d.lead_resumes.iter().filter_map(|r| at(&r.at).map(|t| (t, r))).max_by_key(|(t, _)| *t)?;
    let stalled = at(&d.stalled_at)?;
    let gap = stalled - last.0;
    (last.1.reason == d.stall_reason && gap >= chrono::Duration::zero() && gap <= chrono::Duration::minutes(REPEAT_STALL_MINUTES))
        .then(|| format!("it stopped again for the same reason ({}) {} minute(s) after the Lead's resume, so resuming again would loop", d.stall_reason, gap.num_minutes()))
}

/// `resume_delivery`: the Lead resumes a Delivery stalled for a transient reason.
pub(crate) async fn resume_by_lead(state: &AppState, me: &crate::db::Agent, args: &Value, now: DateTime<Utc>) -> Result<String, String> {
    if me.role != "lead" {
        return Err("Only the team's Lead resumes a Delivery this way.".into());
    }
    let want = number_of(&args["ticket"]).ok_or("ticket is required: the spec's GitHub issue number or its Loft issue id")?;
    let agents = state.db.list_agents().map_err(|e| e.to_string())?;
    let mine = |d: &Delivery| leads(&agents, me, d);
    let mut found: Vec<Delivery> = state
        .db
        .all_deliveries()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|d| mine(d) && match &want {
            TicketNumber::GitHub(n) => !d.local && d.spec == *n,
            TicketNumber::Loft(id) => d.local && d.spec_id == *id,
        })
        .collect();
    if found.len() > 1 {
        return Err("That number is on more than one of your projects' Deliveries: name it by its Loft issue id.".into());
    }
    let d = found.pop().ok_or("That isn't the spec or standalone ticket of a Delivery on your team.")?;
    if d.project.trim().is_empty() {
        return Err("That Delivery has no project (it started before Deliveries had one), so Loft can't tell whose team it is.".into());
    }
    // Checked again on every call: turning the option off refuses the next call at once.
    if !crate::lead_delivery::options(state, d.project.trim()).enabled {
        return Err(format!("The Lead can't resume Deliveries in {}: the project's option \"The Lead can start and resume Deliveries\" is off.", d.project.trim()));
    }
    match lead_resume_verdict(&d, now) {
        LeadResume::Now => {}
        LeadResume::After(t) => return Err(format!("{} stalled on the plan's usage limit, which frees at {}: resume it then, not before.", subject(&d), when(t))),
        LeadResume::Never(why) => return Err(why),
    }
    let opts = crate::lead_delivery::options(state, d.project.trim());
    if let Some(brake) = resume_brake(&d, &opts, now) {
        // The Delivery stays stalled; the user is told which brake held it (Needs you item, push) and the thread says so.
        if d.brake != brake {
            update(state, &d.repo, d.spec, |d| d.brake = brake.clone());
            if let Some(t) = delivery_task(state, &d) {
                let text = format!("Resume by {} (Lead) refused at {}: {brake}. The Delivery stays stalled ({}) for the user to resume.", me.name, now.with_timezone(&chrono::Local).format("%b %-d, %H:%M"), d.stall_reason);
                crate::tasks::log_status(state, &t, &me.id, &text);
            }
        }
        return Err(format!("{} stays stalled: {brake}. Only the user resumes it now (Needs you → Resume); Loft told them.", subject(&d)));
    }
    let (reason, why) = (d.stall_reason.clone(), stall_why(&d.stall_reason, &d.stall_resets_at));
    let line = resume(state, &d.repo, d.spec).await?;
    let kept = |r: &&crate::db::LeadResumed| DateTime::parse_from_rfc3339(&r.at).is_ok_and(|t| now - t.with_timezone(&Utc) < chrono::Duration::days(1));
    let done = update(state, &d.repo, d.spec, |d| {
        d.lead_resumes = d.lead_resumes.iter().filter(kept).cloned().chain([crate::db::LeadResumed { at: now.to_rfc3339(), reason: reason.clone() }]).collect();
    });
    if let Some(t) = delivery_task(state, &d) {
        let (hour, day) = done.as_ref().map_or((1, 1), |d| lead_resume_counts(d, now));
        let text = format!(
            "Resumed by {} (Lead) at {}: the Delivery had stalled ({reason}) because {why}. Lead resumes on it: {hour} in the last hour, {day} in the last day.",
            me.name,
            now.with_timezone(&chrono::Local).format("%b %-d, %H:%M")
        );
        crate::tasks::log_status(state, &t, &me.id, &text);
    }
    Ok(line)
}

/// `start_delivery`: the Lead starts the Delivery of a spec or standalone ticket, as the button does, after the
/// option and the rules of ADR 0006: its project's Lead, not started yet, tickets all `ready-for-agent` with one
/// ready, and fewer Deliveries running than the project allows. Each start is a line in the thread.
async fn start_by_lead(state: &AppState, me: &crate::db::Agent, args: &Value, now: DateTime<Utc>) -> Result<String, String> {
    if me.role != "lead" {
        return Err("Only the team's Lead starts a Delivery this way.".into());
    }
    let want = number_of(&args["ticket"]).ok_or("ticket is required: the spec's GitHub issue number or its Loft issue id")?;
    // An issue of the Lead's team: its Delivery's, or for one with no Delivery yet, the group that would deliver it.
    let agents = state.db.list_agents().map_err(|e| e.to_string())?;
    let mine = |t: &crate::db::Task| {
        let project = t.project.trim();
        let recorded = match &t.github {
            Some(g) if local_of_issue(state, &t.id).is_none() => state.db.get_delivery(&g.repo, g.number).ok().flatten(),
            _ => local_of_issue(state, &t.id),
        };
        let group = match recorded.filter(|d| d.project.trim() == project) {
            Some(d) => team_group(&agents, &d),
            None => group_for(&agents, project, if t.created_by != "user" { &t.created_by } else { "" }),
        };
        // One whose group the user picks is the Lead's too when its group is one of them: refused below with why.
        !project.is_empty() && (on_team(&agents, &group, project, me) || start_choices(state, &agents, t).iter().any(|g| g == me.team()))
    };
    let mut found: Vec<crate::db::Task> = match &want {
        TicketNumber::GitHub(n) => state.db.list_tasks().map_err(|e| e.to_string())?.into_iter().filter(|t| t.github.as_ref().is_some_and(|g| g.number == *n) && mine(t)).collect(),
        TicketNumber::Loft(id) => state.db.get_task(id).map_err(|e| e.to_string())?.into_iter().filter(|t| mine(t)).collect(),
    };
    if found.len() > 1 {
        return Err("That number is on more than one of your projects' issues: name it by its Loft issue id.".into());
    }
    let t = found.pop().ok_or("That isn't a spec or ticket of a project you lead.")?;
    if crate::follow_ups::is_follow_up(&t) {
        return Err(format!("\"{}\" is a Follow-up: only the user starts it, with Start delivery on its page. Loft then hands it to you to rewrite as a ticket.", t.title));
    }
    let project = t.project.trim().to_string();
    // Checked again on every call: turning the option off refuses the next call at once.
    let opts = crate::lead_delivery::options(state, &project);
    if !opts.enabled {
        return Err(format!("The Lead can't start Deliveries in {project}: the project's option \"The Lead can start and resume Deliveries\" is off."));
    }
    let is_spec = t.labels.iter().any(|l| l.eq_ignore_ascii_case("spec"));
    let existing = match &t.github {
        Some(g) if local_of_issue(state, &t.id).is_none() => state.db.get_delivery(&g.repo, g.number).map_err(|e| e.to_string())?,
        _ => local_of_issue(state, &t.id),
    };
    if let Some(d) = existing.as_ref().filter(|d| d.state != "planned") {
        return Err(format!("{} already started: it is {}. Nothing to start.", subject(d), d.state));
    }
    let choices = start_choices(state, &agents, &t);
    if !choices.is_empty() {
        let what = if is_spec { "this spec" } else { "this ticket" };
        return Err(format!("{} You can't start it: ask the user to pick the group with Start delivery on its page.", pick_group(what, &project, &choices)));
    }
    let not_ready = |titles: Vec<String>| format!("{} {} aren't labelled `ready-for-agent`: only a spec whose tickets all are can start.", if is_spec { "Tickets" } else { "Ticket" }, titles.join(", "));
    if !is_spec {
        if !t.labels.iter().any(|l| l == "ready-for-agent") {
            return Err(not_ready(vec![format!("\"{}\"", t.title)]));
        }
    } else if let Some(d) = existing.as_ref().filter(|d| d.local) {
        let open: Vec<&DeliveryTicket> = d.tickets.iter().filter(|k| k.state == "open").collect();
        if open.is_empty() {
            return Err(format!("{} has no tickets to deliver: publish its tickets first.", subject(d)));
        }
        let off: Vec<String> = open.iter().filter(|k| !state.db.get_task(&k.id).ok().flatten().is_some_and(|x| x.labels.iter().any(|l| l == "ready-for-agent"))).map(|k| format!("\"{}\"", k.title)).collect();
        if !off.is_empty() {
            return Err(not_ready(off));
        }
    } else if let Some(g) = t.github.as_ref().filter(|_| is_spec) {
        let subs = spec_subs(state, &g.repo, g.number).await?;
        let open: Vec<&Value> = subs.iter().filter(|x| x["state"] == "open").collect();
        if open.is_empty() {
            return Err(format!("Spec #{} has no open tickets: publish its tickets first.", g.number));
        }
        let off: Vec<String> = open.iter().filter(|x| !x["labels"].as_array().into_iter().flatten().any(|l| l["name"] == "ready-for-agent")).map(|x| format!("#{}", x["number"])).collect();
        if !off.is_empty() {
            return Err(not_ready(off));
        }
    }
    // A stalled Delivery counts: the Lead can resume it, and a usage limit stalls them all at once.
    let running: Vec<String> = state
        .db
        .all_deliveries()
        .map_err(|e| e.to_string())?
        .iter()
        .filter(|d| d.project.trim() == project && matches!(d.state.as_str(), "running" | "final_review" | "final_fixes" | "stalled"))
        .map(subject)
        .collect();
    if running.len() as u32 >= opts.running_deliveries {
        return Err(format!("{project} already runs {} of {} Deliveries at once: {}. Start this one when one of them is done.", running.len(), opts.running_deliveries, running.join(", ")));
    }
    let started = start_from_issue(State(state.clone()), Path(t.id.clone())).await.map_err(|e| e.1)?.0;
    let why = args["reason"].as_str().map(str::trim).filter(|r| !r.is_empty()).unwrap_or("the Lead judged it ready");
    let what = if is_spec { "spec" } else { "ticket" };
    let text = format!("Delivery started by {} (Lead) at {}: {why}.", me.name, now.with_timezone(&chrono::Local).format("%b %-d, %H:%M"));
    crate::tasks::log_status(state, &t, &me.id, &text);
    let agent = started["agent_name"].as_str().unwrap_or("the team");
    Ok(format!("Started the Delivery of {what} \"{}\": {agent} has its first step.", t.title))
}

/// The Loft issue of `d`'s spec (or standalone ticket): the one whose thread shows what the Lead did.
pub(crate) fn delivery_task(state: &AppState, d: &Delivery) -> Option<crate::db::Task> {
    if d.local {
        return state.db.get_task(&d.spec_id).ok().flatten();
    }
    state.db.task_of_issue(&d.repo, d.spec).ok().flatten()
}

/// Handle the Delivery tools. None when `name` isn't one of them.
pub async fn mcp_call(state: &AppState, me: &crate::db::Agent, name: &str, args: &Value) -> Option<Result<String, String>> {
    // Each tool boxed: held inline, the largest (Resume's, tens of KB in a debug build) sat in every caller's future,
    // and a test awaiting many tool calls overflowed a Windows test thread's 2 MB before its first line.
    Some(match name {
        "assign_ticket" => Box::pin(assign(state, me, args)).await,
        "submit_ticket" => Box::pin(submit(state, me, args)).await,
        "wait_ticket" => Box::pin(wait(state, me, args)).await,
        // A question to the user from an agent on a Delivery's step; any other call is the issues' own.
        n if crate::tasks::tool_name(n) == "update_issue" => return Box::pin(ask_user(state, me, args)).await,
        "review_ticket" => Box::pin(review(state, me, args)).await,
        "ci_run" => Box::pin(ci_run(state, me, args, CI_RUN_WAIT)).await,
        "propose_ci_recipe" => Box::pin(propose_recipe(state, me, args)).await,
        "start_delivery" => Box::pin(start_by_lead(state, me, args, Utc::now())).await,
        "resume_delivery" => Box::pin(resume_by_lead(state, me, args, Utc::now())).await,
        _ => return None,
    })
}

/// What a Delivery tool's `number` names: a GitHub issue number, given as an integer or as a string of
/// digits (`"310"`, `"#310"`), or the Loft issue id of a ticket in a plan kept in Loft.
#[derive(Debug, PartialEq)]
enum TicketNumber {
    GitHub(i64),
    Loft(String),
}

/// None when `number` is missing, empty or not a positive issue number.
fn number_of(number: &Value) -> Option<TicketNumber> {
    if let Some(n) = number.as_i64() {
        return (n > 0).then_some(TicketNumber::GitHub(n));
    }
    let s = number.as_str()?.trim();
    let digits = s.strip_prefix('#').map(str::trim);
    if digits.is_some() || s.bytes().all(|b| b.is_ascii_digit()) {
        return digits.unwrap_or(s).parse().ok().filter(|n| *n > 0).map(TicketNumber::GitHub);
    }
    Some(TicketNumber::Loft(s.to_string()))
}

/// The projects `me` works in, main first: where its Delivery tools look for a ticket, the same projects
/// `agents_with_role` wakes it for (#1073).
fn my_projects(me: &crate::db::Agent) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in std::iter::once(&me.project).chain(&me.projects).map(|p| p.trim()) {
        if !p.is_empty() && !out.iter().any(|o| o == p) {
            out.push(p.to_string());
        }
    }
    out
}

/// The GitHub repos of `me`'s projects, main first; none without a token.
async fn github_homes(state: &AppState, me: &crate::db::Agent) -> Vec<String> {
    if crate::github::token(state).is_none() {
        return vec![];
    }
    let mut out: Vec<String> = vec![];
    for p in my_projects(me) {
        if let Ok(slug) = crate::repos::github_repo(state, &p).await
            && !out.contains(&slug)
        {
            out.push(slug);
        }
    }
    out
}

/// What a Delivery tool's number names in one Delivery: the Delivery, the number, and whether it's the Delivery's
/// spec PR or spec (its final review) rather than one of its tickets.
type Named = (Delivery, i64, bool);

/// What `num` names in each of `repos`: at most one per repo, since a number names one thing there. A standalone
/// ticket's own number counts as its final in its final review and fixes, as its PR's does: the Dev and the Code
/// reviewer know it by that number.
fn named_in(state: &AppState, repos: &[String], num: &TicketNumber) -> Result<Vec<Named>, String> {
    let mut out = vec![];
    for repo in repos {
        let ds = state.db.deliveries(repo, false).map_err(|e| e.to_string())?;
        let fin = |d: &Delivery| match num {
            TicketNumber::GitHub(n) => {
                let n = *n;
                (d.pr == Some(n) || d.spec == n)
                    && (d.tickets.iter().all(|t| t.number != n) || d.pr == Some(n) || (d.standalone && ["final_review", "final_fixes"].contains(&d.step_state())))
            }
            TicketNumber::Loft(id) => d.spec_id == *id,
        };
        let ticket = |d: &Delivery| match num {
            TicketNumber::GitHub(n) => d.ticket(*n).map(|t| t.number),
            TicketNumber::Loft(id) => d.tickets.iter().find(|t| t.id == *id).map(|t| t.number),
        };
        if let Some(d) = ds.iter().find(|d| fin(d)) {
            out.push((d.clone(), if let TicketNumber::GitHub(n) = num { *n } else { d.spec }, true));
        } else if let Some((d, n)) = ds.iter().find_map(|d| ticket(d).map(|n| (d, n))) {
            out.push((d.clone(), n, false));
        }
    }
    Ok(out)
}

/// Whether ticket #n of `d` (or, `fin`, its final review) waits on a call now: an open ticket of a Delivery not
/// settled yet, or a final review or its fixes. A paused Delivery takes no call, so pausing one is how the user
/// picks the other of the same number (#1095).
fn waiting(d: &Delivery, n: i64, fin: bool) -> bool {
    if d.state == "paused" {
        return false;
    }
    if fin {
        return ["final_review", "final_fixes"].contains(&d.step_state());
    }
    !["ready", "settled", "merged"].contains(&d.step_state()) && d.ticket(n).is_some_and(|t| t.state != "closed")
}

/// Whether `me` is on ticket #n of `d`: its builder or one of its recorded reviewers, or a teammate of the role that
/// can take over a review whose recorded reviewer left (as `review_ticket` lets it, #1095). On a final (`fin`): one
/// of the project's Code reviewers in the final review, or the Dev in its fixes.
fn is_on(state: &AppState, d: &Delivery, n: i64, fin: bool, me: &crate::db::Agent) -> bool {
    match (fin, d.step_state()) {
        (true, "final_review") => agents_in_role(state, d, "code_reviewer").iter().any(|a| a.id == me.id),
        (true, "final_fixes") => d.dev == me.id,
        (true, _) => false,
        (false, _) => d.ticket(n).is_some_and(|t| {
            let takes_over = || {
                let team = agents_in_role(state, d, &me.role);
                t.state == "review"
                    && t.verdicts.get(&me.role).is_some_and(|v| v == "pending")
                    && team.iter().any(|a| a.id == me.id)
                    && !t.reviewers.get(&me.role).is_some_and(|r| team.iter().any(|a| &a.id == r))
            };
            builder_id(d, t) == me.id || t.reviewers.values().any(|r| *r == me.id) || takes_over()
        }),
    }
}

/// Of what a number names in `me`'s projects, the one to use: of the ones waiting on a call (else of all), the only
/// one, else the only one `me` is on. Err names them when that doesn't settle it, or says they're all paused.
fn one_of(state: &AppState, found: Vec<Named>, me: &crate::db::Agent, name: &str) -> Result<Option<Named>, String> {
    let live: Vec<&Named> = found.iter().filter(|(d, n, fin)| waiting(d, *n, *fin)).collect();
    let pool = if live.is_empty() { found.iter().collect() } else { live };
    if pool.len() < 2 {
        return Ok(pool.first().map(|x| (*x).clone()));
    }
    // All paused: say so, not "pick one" (#1095).
    if pool.iter().all(|(d, _, _)| d.state == "paused") {
        refuse_paused(&pool[0].0)?;
    }
    let mine: Vec<&&Named> = pool.iter().filter(|(d, n, fin)| is_on(state, d, *n, *fin, me)).collect();
    if let [one] = mine[..] {
        return Ok(Some((*one).clone()));
    }
    let all = pool
        .iter()
        .map(|(d, n, fin)| format!("{} of {} in project {}", if *fin { "the final review".to_string() } else { format!("ticket #{n}") }, subject(d), d.project.trim()))
        .collect::<Vec<_>>()
        .join(", and ");
    Err(format!("{name} names more than one Delivery in your projects: {all}. Loft can't tell which one you mean, so nothing was done: tell the user, who must pick one."))
}

/// The repos a Delivery tool looks in for `num`, `me`'s projects' with its main project first (their GitHub repos
/// for a GitHub issue number), then those of the Deliveries of `me`'s team ([`on_team`]) in projects it doesn't
/// have (its group delivers them, and a Dev of the group builds their tickets), and what `num` names there, chosen
/// by [`one_of`].
async fn named(state: &AppState, me: &crate::db::Agent, num: &TicketNumber, name: &str) -> Result<(Vec<String>, Option<Named>), String> {
    let local = matches!(num, TicketNumber::Loft(_));
    let mut repos = if local { my_projects(me).iter().map(|p| local_repo(p)).collect() } else { github_homes(state, me).await };
    if local || crate::github::token(state).is_some() {
        let agents = state.db.list_agents().map_err(|e| e.to_string())?;
        for d in state.db.all_deliveries().map_err(|e| e.to_string())? {
            if d.local == local && !d.project.trim().is_empty() && !repos.contains(&d.repo) && in_team(&agents, &d, me) {
                repos.push(d.repo);
            }
        }
    }
    let found = named_in(state, &repos, num)?;
    Ok((repos, one_of(state, found, me, name)?))
}

fn name_of(num: &TicketNumber) -> String {
    match num {
        TicketNumber::GitHub(n) => format!("#{n}"),
        TicketNumber::Loft(id) => format!("Loft issue {id}"),
    }
}

/// The repo, number and Delivery of the ticket a Delivery tool names, with the repo's publish lock held. Looked
/// up in every project `me` works in.
async fn ticket_of(state: &AppState, me: &crate::db::Agent, args: &Value, tool: &str) -> Result<(String, i64, Delivery, tokio::sync::OwnedMutexGuard<()>), String> {
    let num = number_of(&args["number"]).ok_or("number is required: the ticket's GitHub issue number (85), or a Loft issue id in a plan kept in Loft")?;
    let (repos, hit) = named(state, me, &num, &name_of(&num)).await?;
    // A standalone ticket in its final review is still its own ticket.
    let Some((d, n, _)) = hit.filter(|(d, _, fin)| !fin || d.standalone) else {
        let now = repos.iter().map(|r| in_progress(state, r)).collect::<Vec<_>>().join(" ");
        return Err(match &num {
            // A plan kept in Loft names its tickets by their Loft issue ids.
            TicketNumber::Loft(id) => format!("Loft issue {id} isn't a ticket of a Delivery in project {} (read as a Loft issue id: a GitHub issue number is only digits): only tickets started with Start delivery go through {tool}. {now}", my_projects(me).join(", ")),
            TicketNumber::GitHub(_) if repos.is_empty() => {
                let why = crate::planning::github_home(state, me).await.err().unwrap_or_else(|| "none of your projects is on GitHub".into());
                format!("{tool} works on tickets on GitHub, and {why}.")
            }
            TicketNumber::GitHub(n) => format!("#{n} on {} isn't a ticket of a Delivery (read as a GitHub issue number): only tickets started with Start delivery go through {tool}. {now}", repos.join(" or ")),
        });
    };
    let held = state.publish_locks.of(&d.repo).lock_owned().await;
    // Read again with the lock held.
    let d = state.db.get_delivery(&d.repo, d.spec).map_err(|e| e.to_string())?.filter(|d| d.ticket(n).is_some()).ok_or("The Delivery changed meanwhile: call again.")?;
    Ok((d.repo.clone(), n, d, held))
}

/// How long `ci_run` with `wait` waits for a queued or running CI run to end.
pub(crate) const CI_RUN_WAIT: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// `ci_run`: the CI run of the ticket `number` names (its last submit's) or, for the number of a spec PR (or a
/// standalone ticket in its final review), of the PR's last commit, as text. Only an agent on the Delivery's team
/// reads it ([`in_team`]). With `wait`, waits up to `wait` for a queued or running one to end. With `search`, the lines of
/// its log that match instead.
async fn ci_run(state: &AppState, me: &crate::db::Agent, args: &Value, wait: std::time::Duration) -> Result<String, String> {
    use std::time::{Duration, Instant};
    let num = number_of(&args["number"]).ok_or("number is required: the ticket's GitHub issue number (85), or the spec PR's for the final Code Review")?;
    let search = crate::loft_ci::Search::of(&args["search"])?;
    let (_, hit) = named(state, me, &num, &name_of(&num)).await?;
    let Some((d, n, fin)) = hit else {
        return Err(format!("{} isn't a ticket or spec PR of a Delivery in your projects ({}), so Loft has no CI run of it for you.", name_of(&num), my_projects(me).join(", ")));
    };
    let agents = state.db.list_agents().map_err(|e| e.to_string())?;
    if !in_team(&agents, &d, me) {
        return Err(format!("{} is in a Delivery of project {} that another team delivers: only that team reads its CI runs.", name_of(&num), d.project.trim()));
    }
    let none = || format!("Project {} has no Loft CI (no {} on its base branch), so Loft runs no CI run: run its lint, type checks and tests yourself.", d.project.trim(), crate::loft_ci::RECIPE_FILE);
    if d.local {
        return Ok(format!("{} is a plan kept in Loft, which has no Loft CI: run the project's lint, type checks and tests yourself.", subject(&d)));
    }
    let (run, what) = if fin {
        if !loft_ci_on(state, &d).await? {
            return Ok(none());
        }
        let what = format!("the {} #{}'s last commit", pr_name(&d), d.pr.unwrap_or(n));
        if in_final_review(&d) {
            (final_loft_ci(state, &d).await?, what)
        } else {
            // Only the final review starts a CI run of the PR: otherwise read the one it ran on that commit, if any.
            let head = branch_head(state, &d).await.map_err(|e| format!("Loft couldn't read the last commit of `{}` on GitHub: {e}", d.branch))?;
            match crate::loft_ci::get(state, &d.final_loft_ci).filter(|r| r.sha == head) {
                Some(run) => (run, what),
                None => {
                    let when = match d.state.as_str() {
                        "paused" => "the Delivery is paused, and Loft CI runs one when the final Code Review goes on".to_string(),
                        _ if !under_way(&d) => "the Delivery has ended".to_string(),
                        _ => "Loft CI runs one when the final Code Review begins, and on each of its rounds".to_string(),
                    };
                    return Ok(format!("No CI run of {what} (`{}`) yet: {when}. Each ticket's own CI run is read with its number.", &head[..head.len().min(7)]));
                }
            }
        }
    } else {
        let t = d.ticket(n).ok_or("The Delivery changed meanwhile: call again.")?;
        let what = format!("ticket {}", tag(&d, t));
        if !t.loft_ci_error.is_empty() {
            return Ok(format!("Loft CI couldn't run the CI run of {what}: {}. That isn't the code's failure: the Delivery waits for the user to fix it and Resume, and Loft asks for the CI run again.", t.loft_ci_error.trim_end_matches('.')));
        }
        if t.loft_ci.is_empty() {
            return Ok(match loft_ci_on(state, &d).await? {
                false => none(),
                true => format!("{what} has no CI run yet: Loft CI runs one each time the Dev submits it, on its last commit, or on the branch's newest one when that is behind the base branch."),
            });
        }
        (crate::loft_ci::get(state, &t.loft_ci).ok_or_else(|| format!("The CI run of {what} isn't recorded any more."))?, what)
    };
    let deadline = Instant::now() + if args["wait"].as_bool() == Some(true) { wait } else { Duration::ZERO };
    let mut run = run;
    while matches!(run.state.as_str(), "queued" | "running") && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(200)).await;
        run = crate::loft_ci::get(state, &run.id).unwrap_or(run);
    }
    Ok(match search {
        Some(s) => crate::loft_ci::search_text(state, &run, &what, &s).await,
        None => crate::loft_ci::read_text(state, &run, &what),
    })
}

/// Loft CI's run of the last commit of `d`'s spec PR, for its final Code Review: of the whole recipe, whatever the
/// checks' paths. One of the same content already green, queued or running, or a new one, with the CI recipe the base branch has or a change the user approved for `d`.
/// Recorded on the Delivery as its [`Delivery::final_loft_ci`], cancelling the one an earlier round had, whose place in
/// the queue it takes; one the Delivery left the final review meanwhile (paused or ended) is cancelled instead. With no
/// final review, [`whole_run_hold`] asks for it before the PR goes ready.
pub(crate) async fn final_loft_ci(state: &AppState, d: &Delivery) -> Result<crate::loft_ci::CiRun, String> {
    let head = branch_head(state, d).await.map_err(|e| format!("Loft couldn't read the last commit of `{}` on GitHub: {e}", d.branch))?;
    // Read again: the user may have approved a change since `d` was read, and an earlier round asked for a CI run.
    let now = state.db.get_delivery(&d.repo, d.spec).ok().flatten();
    let (changes, replaces) = now.map_or_else(|| (d.recipe_changes.clone(), d.final_loft_ci.clone()), |d| (d.recipe_changes, d.final_loft_ci));
    let approved: Vec<String> = changes.iter().filter(|c| c.state == "approved").map(|c| c.version.clone()).collect();
    let (run, _, changed) = crate::loft_ci::request_in(state, &d.project, &head, github_of(d), &approved, first_of(&changes), recipe_base(d), Replaces::run(&replaces), true).await.map_err(|e| e.message())?;
    // A change made in the final fixes is asked about like a ticket's, and holds the ready step until it's decided.
    if let Some(c) = changed {
        note_recipe(state, d, 0, &run.sha, c);
    }
    let mut before = String::new();
    let kept = update(state, &d.repo, d.spec, |d| {
        if takes_final_run(d) {
            before = std::mem::replace(&mut d.final_loft_ci, run.id.clone());
            // Its fixes keep whose it was.
            if d.state != "final_fixes" {
                d.final_every_check = d.state == "running";
            }
        }
    })
    .is_some_and(|d| d.final_loft_ci == run.id);
    if !kept {
        cancel_ci_runs(state, [run.id.as_str()].into_iter(), "its Delivery left the final review");
    } else if before != run.id {
        cancel_ci_runs(state, [before.as_str()].into_iter(), "a newer commit of the spec PR replaced it");
        // The PR's run now owns the output it needs. Release any ticket output held for the handoff.
        if before.is_empty() {
            crate::loft_ci::release_outputs(state);
        }
    }
    Ok(run)
}

/// `propose_ci_recipe`: the Lead hands in the step of proposing the first CI recipe that the Start of its team's
/// Delivery asked it for (#783), once. With `none`, it couldn't make one that passes: the Delivery goes on with the CI on
/// GitHub, and Needs you says why. Otherwise Loft reads the recipe on the spec branch's last commit, refuses one the
/// user couldn't be asked about (the Lead fixes it and calls again), and records it as a change to no recipe, which the
/// user approves or refuses in Needs you like any change to the recipe ([`decide_recipe`]).
async fn propose_recipe(state: &AppState, me: &crate::db::Agent, args: &Value) -> Result<String, String> {
    if me.role != "lead" {
        return Err("Only the team's Lead proposes a Delivery's first CI recipe.".into());
    }
    let Some(TicketNumber::GitHub(spec)) = number_of(&args["spec"]) else {
        return Err("spec is required: the spec's GitHub issue number.".into());
    };
    let agents = state.db.list_agents().map_err(|e| e.to_string())?;
    let mut found: Vec<Delivery> = state.db.all_deliveries().map_err(|e| e.to_string())?.into_iter().filter(|d| !d.local && d.spec == spec && under_way(d) && leads(&agents, me, d)).collect();
    if found.len() > 1 {
        return Err(format!("More than one Delivery your team runs has spec #{spec}: {}. Loft can't tell which one this is for.", found.iter().map(subject).collect::<Vec<_>>().join(", ")));
    }
    let found = found.pop().ok_or_else(|| format!("#{spec} isn't the spec of a Delivery your team runs."))?;
    let _held = state.publish_locks.of(&found.repo).lock_owned().await;
    let d = state.db.get_delivery(&found.repo, found.spec).map_err(|e| e.to_string())?.ok_or("The Delivery record is gone.")?;
    refuse_paused(&d)?;
    let file = crate::loft_ci::RECIPE_FILE;
    match d.recipe_step.as_str() {
        "asked" => {}
        "" => return Err(format!("Loft didn't ask you for a CI recipe on the Delivery of {}: it asks only as a Delivery starts in a project on GitHub that turned Loft CI on and has no {file} on its base branch.", subject(&d))),
        _ => return Err(format!("You already handed in the CI recipe step of the Delivery of {}: Loft asks for it once.", subject(&d))),
    }
    let thread = |line: &str| {
        if let Some(t) = delivery_task(state, &d) {
            crate::tasks::log_status(state, &t, &me.id, line);
        }
    };
    if let Some(why) = args["none"].as_str().map(str::trim).filter(|w| !w.is_empty()) {
        let why = why.trim_end_matches('.').to_string();
        update(state, &d.repo, d.spec, |d| (d.recipe_step, d.recipe_step_why) = ("none".into(), why.clone())).ok_or("The Delivery record couldn't be saved.")?;
        thread(&format!("{} couldn't make a CI recipe that passes: {why}. This Delivery goes on with the CI on GitHub.", me.name));
        return Ok("Recorded: this Delivery goes on with the CI on GitHub, and Needs you tells the user why. Now hand out the ready tickets.".into());
    }
    let head = branch_head(state, &d).await.map_err(|e| format!("Loft couldn't read the last commit of `{}` on GitHub: {e}. Call again.", d.branch))?;
    let change = crate::loft_ci::recipe_change(state, &d.project, &head, "", recipe_base(&d)).await.map_err(|e| format!("Loft couldn't read {file} on `{}`: {}", short(&head), e.message()))?;
    let Some(c) = change else {
        return Err(format!("The last commit of `{}`, `{}`, has no {file} the base branch doesn't: commit it on the {} and push it, then call again.", d.branch, short(&head), branch_name(&d)));
    };
    if let Some(problem) = &c.problem {
        return Err(format!("Loft can't ask the user about {file} on `{}`, since {problem}. Fix it, push it, and call again.", short(&head)));
    }
    note_recipe(state, &d, 0, &head, c);
    update(state, &d.repo, d.spec, |d| d.recipe_step = "proposed".into()).ok_or("The Delivery record couldn't be saved.")?;
    thread(&format!("{} proposed a CI recipe for this Delivery ({file} on `{}`): it waits for your approval in Needs you.", me.name, short(&head)));
    Ok(format!(
        "Loft asks the user to approve {file} on `{}` in Needs you. Approved, the tickets submitted after that get CI runs of Loft CI; until then, and if the user refuses it, they wait for the CI on GitHub. Now hand out the ready tickets: they don't wait for it.",
        short(&head)
    ))
}

/// Whether `d` is in its final Code Review (or the fixes for it), not paused or ended: only then does Loft CI run its
/// spec PR's last commit.
fn in_final_review(d: &Delivery) -> bool {
    matches!(d.state.as_str(), "final_review" | "final_fixes")
}

/// Whether Loft CI's run of the whole recipe on `d`'s last commit is still for something: its final Code Review, or,
/// with none, the ready step ([`whole_run_hold`], which marks it to be tried again first).
fn takes_final_run(d: &Delivery) -> bool {
    in_final_review(d) || (d.state == "running" && d.ready_retry && !d.tickets.is_empty() && d.tickets.iter().all(|t| t.state == "closed"))
}

/// Whether a final Code Review ends `d` ([`begin_final_review`]): its CI run is of the whole recipe, so the tickets' may
/// skip checks by their paths. Without one they run every check, since nothing would after them.
pub(crate) fn final_review_ahead(state: &AppState, d: &Delivery) -> bool {
    crate::loftflow::has_final_review(state, &d.project, &flow_group(state, d)) && team_role(state, d, "code_reviewer").is_some()
}

/// Whether `d` runs with Loft CI, by its tickets: one has had a CI run (or Loft couldn't run it one). What the final
/// Code Review's brief goes by, where Loft doesn't ask GitHub for the recipe.
pub(crate) fn used_loft_ci(d: &Delivery) -> bool {
    !d.local && (d.tickets.iter().any(has_loft_ci) || first_recipe(d).is_some())
}

/// Whether ticket `t`'s last submit got a CI run, or Loft couldn't run it one: its project has Loft CI.
fn has_loft_ci(t: &DeliveryTicket) -> bool {
    !t.loft_ci.is_empty() || !t.loft_ci_error.is_empty()
}

/// The final Code Review of `d` begins (or a round of it): with Loft CI, the CI run of its spec PR's last commit starts
/// now, so the Code reviewer reads it rather than waiting for it.
fn start_final_loft_ci(state: &AppState, d: &Delivery) {
    if !used_loft_ci(d) {
        return;
    }
    if let Ok(rt) = tokio::runtime::Handle::try_current() {
        let (st, d) = (state.clone(), d.clone());
        rt.spawn(async move {
            if let Err(e) = final_loft_ci(&st, &d).await {
                tracing::warn!("delivery {}#{}: couldn't ask Loft CI for the spec PR's last commit: {e}", d.repo, d.spec);
            }
        });
    }
}

/// A paused Delivery takes no call: the user paused it, so it moves on, and wakes anyone, only once they
/// resume it. Resume then reads what was done meanwhile (commits on the branch) and wakes who it waits on.
fn refuse_paused(d: &Delivery) -> Result<(), String> {
    if d.state != "paused" {
        return Ok(());
    }
    Err(format!("The Delivery of {} is paused: the user paused it, so Loft took nothing in. Stop here: when they resume it, Loft wakes the agent its step waits on with what's already done.", subject(d)))
}

/// The PR Loft tracks for the Delivery, if it has one on GitHub.
pub(crate) fn tracked_pr(state: &AppState, d: &Delivery) -> Option<crate::db::PullRequest> {
    let n = d.pr.filter(|_| !d.local)?;
    state.db.pull_request_by_number(&d.repo, n).ok()?
}

/// The branch the Delivery's PR merges into: the one it has on GitHub, or, until Loft has read it, the one Loft
/// recorded when it opened it. None without a PR, or for one Loft neither opened nor read.
pub(crate) fn pr_base(state: &AppState, d: &Delivery) -> Option<String> {
    d.pr.filter(|_| !d.local)?;
    tracked_pr(state, d).map(|p| p.base_ref).filter(|b| !b.is_empty()).or_else(|| recipe_base(d).map(String::from))
}

/// The branch whose CI recipe is `d`'s base: the one Loft opened its PR to, not the PR's base on GitHub now, which any
/// agent can change (F5, #1241). None for a Delivery that recorded none: the `base_branch` setting, which only the
/// user changes, or the repo's default branch.
fn recipe_base(d: &Delivery) -> Option<&str> {
    Some(d.base.as_str()).filter(|b| !b.is_empty())
}

/// Refuses a submission whose branch is behind the base of its PR, by GitHub's compare (Loft runs no git in
/// agents' clones), and keeps the count on the PR for its card and the Delivery's. When Loft can't tell (no
/// PR, or GitHub didn't answer) it lets the submission through.
async fn refuse_behind(state: &AppState, d: &Delivery) -> Result<(), String> {
    let Some(base) = pr_base(state, d).filter(|_| !d.branch.is_empty()) else { return Ok(()) };
    let v = match crate::github::get(state, &format!("/repos/{}/compare/{base}...{}", d.repo, d.branch)).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't compare `{}` with `{base}`: {e}", d.repo, d.spec, d.branch);
            return Ok(());
        }
    };
    let behind = v["behind_by"].as_i64().unwrap_or(0);
    // A PR not read yet has no count to show.
    if let Some(mut pr) = tracked_pr(state, d).filter(|p| p.base_ref == base && p.behind_by != behind) {
        pr.behind_by = behind;
        if state.db.save_pull_request(&pr).is_ok() {
            crate::prs::emit(state, &pr);
            changed(state, d);
        }
    }
    if behind == 0 {
        return Ok(());
    }
    let runner = suite_runner(d, loft_ci_on(state, d).await.unwrap_or_else(|_| used_loft_ci(d)));
    Err(format!(
        "`{}` is {behind} commit{} behind origin/{base}, so Loft took nothing in: `git fetch origin`, `git merge origin/{base}` into it (merge, not rebase), resolve any conflicts, {tests}, push, then submit again.",
        d.branch,
        if behind == 1 { "" } else { "s" },
        tests = if runner.is_some() { format!("run {}", tests_to_run(runner)) } else { "re-run the tests".into() },
    ))
}

/// Refuses a submission whose last commit isn't on the branch on GitHub (never pushed, rebased away, or
/// mistyped): Loft would wait for its CI forever. When Loft can't tell (GitHub didn't answer) it lets it through.
async fn refuse_unpushed(state: &AppState, d: &Delivery, commits: &[String]) -> Result<(), String> {
    let Some(last) = commits.last().filter(|_| !d.local && !d.branch.is_empty()) else { return Ok(()) };
    let on = match branch_head(state, d).await {
        Ok(head) => includes(state, &d.repo, &head, last).await.map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    match on {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!(
            "`{}` isn't on the {} `{}` on GitHub, so Loft took nothing in: push it (`git push origin {2}`), check the commits are the ones GitHub has, then submit again.",
            short(last),
            branch_name(d),
            d.branch,
        )),
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't check `{}` is on `{}`: {e}", d.repo, d.spec, short(last), d.branch);
            Ok(())
        }
    }
}

/// The newest commit of `d`'s branch on GitHub.
pub(crate) async fn branch_head(state: &AppState, d: &Delivery) -> Result<String, String> {
    let head = crate::github::get(state, &format!("/repos/{}/git/ref/heads/{}", d.repo, d.branch)).await.map_err(|e| e.to_string())?;
    head["object"]["sha"].as_str().map(String::from).ok_or_else(|| format!("GitHub gave the branch `{}` no commit", d.branch))
}

/// The tickets being built or in review on `slug`, for a refusal.
fn in_progress(state: &AppState, slug: &str) -> String {
    let ds = state.db.deliveries(slug, true).unwrap_or_default();
    let names: Vec<String> = ds.iter().flat_map(|d| d.tickets.iter().filter(|t| ["started", "review"].contains(&t.state.as_str())).map(move |t| tag(d, t))).collect();
    if names.is_empty() { "No ticket is being built there now.".into() } else { format!("Being built there now: {}.", names.join(", ")) }
}

/// GitHub lists at most this many of a commit's files: one with as many may have more Loft doesn't see.
const COMMIT_FILES: usize = 300;

/// The files ticket `t`'s fix changed: those of each of its `commits` that its last submit didn't have. None when Loft
/// can't tell: no new commit (the same ones handed in again), or one whose files it couldn't read.
async fn fix_files(state: &AppState, d: &Delivery, t: &DeliveryTicket, commits: &[String]) -> Option<Vec<String>> {
    let same = |a: &str, b: &str| a.starts_with(b) || b.starts_with(a);
    let new: Vec<&String> = commits.iter().filter(|c| !t.commits.iter().any(|o| same(&o.to_ascii_lowercase(), c))).collect();
    if new.is_empty() {
        return None;
    }
    let mut files = vec![];
    for sha in new {
        files.extend(commit_files(state, d, &t.repo, sha).await?);
    }
    Some(files)
}

/// The files commit `sha` changed in `repo`, a ticket's (empty: the Delivery's own), from its first parent, a renamed
/// file under both names. None when Loft can't read them.
async fn commit_files(state: &AppState, d: &Delivery, repo: &str, sha: &str) -> Option<Vec<String>> {
    if d.local {
        let dir = repo_dir(state, &d.project, repo).ok()?;
        let out = git(&dir, &["diff", "--name-only", "--no-renames", &format!("{sha}^1"), sha]).await;
        return out.map(|o| o.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()).inspect_err(|e| tracing::warn!("delivery {}: couldn't read the files of `{}`: {e}", d.repo, short(sha))).ok();
    }
    let repo = if repo.is_empty() { &d.repo } else { repo };
    let v = match crate::github::get(state, &format!("/repos/{repo}/commits/{sha}")).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't read the files of `{}`: {e}", d.repo, d.spec, short(sha));
            return None;
        }
    };
    let files = v["files"].as_array().filter(|fs| fs.len() < COMMIT_FILES)?;
    let names = files.iter().flat_map(|f| [&f["filename"], &f["previous_filename"]]).filter_map(Value::as_str);
    Some(names.map(String::from).collect())
}

/// What a fix that changed `files` changed when they are only tests and docs: "tests", "docs" or "tests and docs".
fn only_of(files: &[String]) -> Option<&'static str> {
    use crate::test_docs::{kind, Kind};
    if !crate::test_docs::only_tests_or_docs(files) {
        return None;
    }
    let (tests, docs) = (files.iter().any(|f| kind(f) == Kind::Test), files.iter().any(|f| kind(f) == Kind::Docs));
    Some(match (tests, docs) {
        (true, true) => "tests and docs",
        (true, false) => "tests",
        _ => "docs",
    })
}

/// The commits reviewer `me` hands in with its verdict (`review_ticket`'s optional `commits`) on ticket `t` of `d`, or
/// with None on its final review: each must be on the branch, and every file each one changes one `me` can fix
/// ([`crate::db::Agent::fixes`]). Each commit with its files, none without `commits`. Err says what's refused: nothing
/// is posted then.
async fn reviewer_commits(state: &AppState, d: &Delivery, t: Option<&DeliveryTicket>, me: &crate::db::Agent, args: &Value) -> Result<Vec<(String, Vec<String>)>, String> {
    let commits = match given_commits(&args["commits"])? {
        Some(c) => crate::planning::commits_in(&json!({ "commits": c })).map_err(|e| format!("{e}. Nothing was posted."))?,
        None => return Ok(vec![]),
    };
    let label = crate::planning::role_label(&me.role);
    let can = me.fixes();
    if can == "nothing" {
        return Err(format!("You can't commit fixes yourself: as {label}, what you can fix is nothing. Say in `notes` what's wrong and the Dev fixes it, and give your verdict without `commits`. Nothing was posted."));
    }
    // A plan kept in Loft keeps each repo's branch in the project: the ticket's repo, or on the final review the one of
    // the spec's repos that has the commit.
    let repos: Vec<String> = match t {
        Some(t) => vec![t.repo.clone()],
        None if d.local => repos_of(d).into_iter().map(|(r, _)| r).collect(),
        None => vec![String::new()],
    };
    let head = if d.local {
        None
    } else {
        let head = branch_head(state, d).await;
        Some(head.map_err(|e| format!("Loft couldn't read the {} `{}` on GitHub ({e}), so it can't check your commits: nothing was posted. Call review_ticket again.", branch_name(d), d.branch))?)
    };
    let mut out = vec![];
    for sha in commits {
        let repo = on_branch(state, d, head.as_deref(), &repos, &sha).await?;
        let files = commit_files(state, d, &repo, &sha)
            .await
            .ok_or_else(|| format!("Loft couldn't read the files of `{}`, so it can't check you may commit them: nothing was posted. Call review_ticket again.", short(&sha)))?;
        out.push((sha, files));
    }
    if can == "tests_docs" {
        use crate::test_docs::{kind, Kind};
        let outside: Vec<String> = out
            .iter()
            .filter_map(|(sha, files)| {
                let other: Vec<&str> = files.iter().filter(|f| kind(f) == Kind::Other).map(String::as_str).collect();
                (!other.is_empty()).then(|| format!("- `{}`: {}", short(sha), other.join(", ")))
            })
            .collect();
        if !outside.is_empty() {
            return Err(format!(
                "As {label} you can fix only tests and docs, and your commits change other files:\n{}\nNothing was posted. Revert those changes on the {} `{}`, say in `notes` what they fixed so the Dev does it, and give your verdict again without them.",
                outside.join("\n"),
                branch_name(d),
                d.branch,
            ));
        }
    }
    Ok(out)
}

/// `review_ticket`'s `commits` as a list of SHAs: an array of strings, or one sent as a JSON string (as some clients
/// do). None when it's missing or empty; Err when it's anything else, since a list Loft can't read would skip the
/// check of what the reviewer committed.
fn given_commits(v: &Value) -> Result<Option<Vec<Value>>, String> {
    let not_list = || "commits must be a list of the SHAs you committed, like [\"1a2b3c4\"]: nothing was posted. Call review_ticket again.".to_string();
    let list = match v {
        Value::Null => return Ok(None),
        Value::Array(a) => a.clone(),
        Value::String(s) if s.trim().is_empty() => return Ok(None),
        Value::String(s) => match serde_json::from_str::<Value>(s.trim()) {
            Ok(Value::Array(a)) => a,
            _ => return Err(not_list()),
        },
        _ => return Err(not_list()),
    };
    if !list.iter().all(Value::is_string) {
        return Err(not_list());
    }
    Ok((!list.is_empty()).then_some(list))
}

/// Which of `repos` has commit `sha` on `d`'s branch: on GitHub, where the branch's newest commit is `head`, the first
/// one, once `head` includes it. Err says it isn't there, or that Loft couldn't tell.
async fn on_branch(state: &AppState, d: &Delivery, head: Option<&str>, repos: &[String], sha: &str) -> Result<String, String> {
    let not_on = || {
        let on = if d.local { "" } else { " on GitHub" };
        format!("`{}` isn't on the {} `{}`{on}: push it (`git push origin {2}`), then give your verdict again. Nothing was posted.", short(sha), branch_name(d), d.branch)
    };
    if let Some(head) = head {
        return match includes(state, &d.repo, head, sha).await {
            Ok(true) => Ok(repos.first().cloned().unwrap_or_default()),
            Ok(false) => Err(not_on()),
            Err(e) => Err(format!("Loft couldn't check `{}` is on the {} `{}` ({e}): nothing was posted. Call review_ticket again.", short(sha), branch_name(d), d.branch)),
        };
    }
    for repo in repos {
        let Ok(dir) = repo_dir(state, &d.project, repo) else { continue };
        if git(&dir, &["merge-base", "--is-ancestor", sha, &format!("refs/heads/{}", d.branch)]).await.is_ok() {
            return Ok(repo.clone());
        }
    }
    Err(not_on())
}

/// How a verdict names the reviewer's own commits: "`abc1234` (tests/store.rs), `def5678` (README.md)", at most five
/// files each.
fn committed(mine: &[(String, Vec<String>)]) -> String {
    let each = |(sha, files): &(String, Vec<String>)| {
        let mut names: Vec<String> = files.iter().take(5).map(|f| format!("`{f}`")).collect();
        if files.len() > 5 {
            names.push(format!("{} more", files.len() - 5));
        }
        format!("`{}` ({})", short(sha), names.join(", "))
    };
    mine.iter().map(each).collect::<Vec<_>>().join(", ")
}

/// `submit_ticket`: the Dev hands in its commits, and Loft wakes the team's reviewers (or closes the ticket
/// when the team has none). A fix after a Change round that changes only tests and docs ([`crate::test_docs`]) is
/// reviewed again only by the roles that didn't pass it.
async fn submit(state: &AppState, me: &crate::db::Agent, args: &Value) -> Result<String, String> {
    let commits = crate::planning::commits_in(args)?;
    // Follow-ups are checked whole before anything else: one missing a field refuses the submit.
    const AFTER: &str = "Loft took nothing in: call submit_ticket again.";
    let handed = crate::follow_ups::given(args, AFTER)?;
    if let Some(out) = final_submit(state, me, args, &commits, &handed, AFTER).await {
        return out;
    }
    let (slug, n, d, _held) = ticket_of(state, me, args, "submit_ticket").await?;
    refuse_paused(&d)?;
    let t = d.ticket(n).expect("of_ticket found it");
    let name = tag(&d, t);
    if t.state != "started" {
        let why = match t.state.as_str() {
            "review" => "it's already submitted and waiting for its reviewers".into(),
            "changes" => "it has changes waiting, and Loft sends them to you once you submit the ticket you're building".into(),
            "closed" | "closing" if d.step_state() == "final_fixes" => format!("it has passed review already, and it's in the final review: submit the fixes with {}", final_number(&d)),
            "closed" | "closing" => "it has passed review already".into(),
            "needs_human" => "it's waiting for the user after too many changes rounds".into(),
            _ => "it isn't the ticket being built".into(),
        };
        return Err(format!("{name} can't be submitted: {why}."));
    }
    if builder_id(&d, t) != me.id {
        let who = state.db.get_agent(builder_id(&d, t)).ok().flatten().map_or("another agent".to_string(), |a| a.name);
        return Err(format!("{name} is with {who}: only the agent building it submits it."));
    }
    // The criterion → test map, refused before anything else is checked when a criterion is left without proof.
    let criteria = criteria_of(state, &d, t).await;
    let given = if criteria.is_empty() { None } else { args.get("map").filter(|m| !m.is_null()).map(|m| proofs_in(&name, m, &criteria)).transpose()? };
    let proofs = match &given {
        Some(p) => p.clone(),
        None if criteria.is_empty() => t.proofs.clone(),
        None => proven(&name, &criteria, t.proofs.clone())?,
    };
    // Follow-ups seen again or no longer happening must be open ones of the project.
    let made = crate::follow_ups::made(state, &d, Some(t), me, "dev", &handed, AFTER)?;
    refuse_behind(state, &d).await?;
    refuse_unpushed(state, &d, &commits).await?;
    // The LoftFlow's first check step that applies to it reviews it first; each next one once that one passed.
    let steps = check_steps(state, &d, t);
    // A fix that changes only tests and docs keeps the passes given before it: only the roles that asked for changes
    // (and those whose step it hadn't reached) review it again, and a step left with none is skipped.
    // A role a reviewer's product commit reached with changes (#697) reviews it again, whatever it gave.
    let passed: Vec<String> = steps.iter().flatten().filter(|(r, _)| !t.recheck.contains(r) && t.verdicts.get(r).is_some_and(|v| v == "pass")).map(|(r, _)| r.clone()).collect();
    let fix = if passed.is_empty() { None } else { fix_files(state, &d, t, &commits).await };
    let (kept, what) = match fix.as_deref().and_then(only_of) {
        Some(what) => (passed, what),
        None => (vec![], ""),
    };
    let again = |s: &Vec<(String, crate::db::Agent)>| s.iter().filter(|(r, _)| !kept.contains(r)).cloned().collect::<Vec<_>>();
    let first = steps.iter().position(|s| !again(s).is_empty());
    let reviewers = first.map(|i| again(&steps[i])).unwrap_or_default();
    // With Loft CI its CI run starts now, on the commit delivered (or the branch's newest: [`ci_commit`]), beside its
    // reviews; the one it had before is cancelled.
    let replaced = t.loft_ci.clone();
    let (loft, on) = match commits.last().filter(|_| !d.local) {
        Some(last) => ask_loft_ci(state, &d, n, last, &replaced).await.unzip(),
        None => (None, None),
    };
    // A plan kept in Loft has no GitHub CI to follow, and with the CI mode `at the end`, or Loft CI, it's followed once
    // the PR is ready.
    let ci = github_per_ticket(state, &d, loft.is_some());
    let d = unstalled(state, d, n);
    let d = update(state, &slug, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            t.state = "review".into();
            (t.wait_for, t.wait_reason) = (String::new(), String::new());
            t.commits = commits.clone();
            t.proofs = proofs.clone();
            // A resumed ticket starts its rounds over but keeps its log: a fix answers any changes asked before.
            let fixes = t.log.iter().any(|e| e.what == "changes");
            t.logged("dev", if fixes { "fixed" } else { "built" }, "");
            t.verdicts = kept.iter().map(|r| (r.clone(), "pass".to_string())).collect();
            t.verdicts.extend(reviewers.iter().map(|(r, _)| (r.to_string(), "pending".to_string())));
            t.asks.clear();
            t.recheck.clear();
            t.step = first.unwrap_or(steps.len().saturating_sub(1));
            t.checks = steps.iter().map(|s| s.iter().map(|(r, _)| r.clone()).collect()).collect();
            t.reviewers.extend(reviewers.iter().map(|(r, a)| (r.clone(), a.id.clone())));
            if ci {
                t.verdicts.insert("ci".into(), "pending".into());
            }
            (t.loft_ci, t.loft_ci_commit, t.loft_ci_error) = Default::default();
            if let (Some(run), Some((sha, _))) = (&loft, &on) {
                set_loft_ci(t, sha, run);
            }
            t.submitted_at = crate::db::now();
            // New commits: whether a CI runs on them is for their own CI to say.
            t.no_ci.clear();
            // With no reviewer to wait for, only its CI is left from the submit on.
            t.ci_since = if reviewers.is_empty() && (waits_for_ci(t) || waits_for_loft_ci(t)) { t.submitted_at.clone() } else { String::new() };
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    if d.ticket(n).is_some_and(|t| t.loft_ci != replaced) {
        cancel_ci_runs(state, std::iter::once(replaced.as_str()), &format!("a newer submit of #{n} replaced it"));
    }
    crate::follow_ups::save(state, &made).await;
    let mapped = post_map(state, &d, n, me, given.is_some(), &made).await + &crate::follow_ups::answer(&made);
    // Loft CI couldn't take the CI run: the user must see why, and Resume asks for it again.
    let cant = match &loft {
        Some(Err(why)) => loft_ci_cant(state, &d, n, why),
        _ => String::new(),
    };
    let elsewhere = on.filter(|(_, why)| cant.is_empty() && !why.is_empty()).map(|(_, why)| format!(" Its CI run is {why}.")).unwrap_or_default();
    let d = state.db.get_delivery(&slug, d.spec).ok().flatten().unwrap_or(d);
    let loft = loft.is_some();
    let keep = if kept.is_empty() {
        String::new()
    } else {
        let roles: Vec<String> = kept.iter().map(|r| crate::planning::role_label(r).to_string()).collect();
        let (verb, whose) = if kept.len() == 1 { ("keeps", "its") } else { ("keep", "their") };
        format!("{} {verb} {whose} pass", list_of(&roles))
    };
    if reviewers.is_empty() && !ci && !loft {
        let closed = finish(state, &d, n).await?;
        let end = if d.local { "" } else { " (the CI mode is `at the end`: Loft checks the CI once the PR is ready)" };
        if !kept.is_empty() {
            return Ok(format!("Submitted {name}. The fix changes only {what}, so {keep} and it passed as submitted{end}.{mapped}{closed}"));
        }
        return Ok(format!("Submitted {name}. No reviewer reviews each ticket here, so it passed as submitted{end}.{mapped}{closed}"));
    }
    // Free of #n: the Dev moves on while it's reviewed, in a run of its own.
    let mut next = advance(state, &slug, d.spec).await;
    if !next.is_empty() && state.db.get_delivery(&slug, d.spec).ok().flatten().is_some_and(|d| d.tickets.iter().any(|t| t.state == "started")) {
        next += " Loft wakes you with it once this run ends.";
    }
    let words = ci_words(ci, loft);
    if reviewers.is_empty() {
        let followed = follow_cis_or(state, &d, &format!(" Loft closes it when {}, and wakes you if it fails.", words.green.trim_start_matches(" and "))).await;
        let only = words.waited;
        if !kept.is_empty() {
            return Ok(format!("Submitted {name}. The fix changes only {what}, so {keep} and only {only} waited for.{mapped}{elsewhere}{cant}{followed}{next}"));
        }
        return Ok(format!("Submitted {name}. No reviewer reviews each ticket here, so only {only} waited for.{mapped}{elsewhere}{cant}{followed}{next}"));
    }
    let t = d.ticket(n).expect("just saved");
    for (role, a) in &reviewers {
        let step = Step::Review { ticket: n, role: role.to_string(), round: t.rounds };
        crate::agents::wake_on_ticket(state, &a.id, &ticket_key(&d, Some(n)), false, review_brief(state, &d, t, role).await, wake_for(&d, step));
    }
    let names = reviewer_names(&reviewers);
    let later = steps.iter().skip(first.map_or(steps.len(), |i| i + 1)).map(again).filter(|s| !s.is_empty());
    let then: String = later.map(|s| format!(" Then {} review it.", s.iter().map(|(r, _)| crate::planning::role_label(r)).collect::<Vec<_>>().join(" and "))).collect();
    let (and_ci, fails, green) = (words.follows, words.fails, words.green);
    let keep = if kept.is_empty() { String::new() } else { format!(" {keep}: the fix changes only {what}.") };
    // A CI run of the same content may have passed before: its verdict is in at once.
    let ran = if loft && cant.is_empty() { follow_loft_ci(state, &d).await.unwrap_or_default() } else { String::new() };
    Ok(format!("Submitted {name}: {names} are reviewing it{and_ci}.{keep}{then} Loft wakes you if they ask for changes{fails}, and closes it when they pass{green}.{mapped}{elsewhere}{cant}{ran}{next}"))
}

/// The words of a reply for the CIs a ticket waits for besides its reviewers: its CI on GitHub (`github`), its CI run
/// of Loft CI (`loft`), or both.
struct CiWords {
    /// "its CI is", for "only … waited for".
    waited: &'static str,
    /// ", and Loft follows its CI", after who reviews it.
    follows: &'static str,
    /// " or the CI fails", after "Loft wakes you if they ask for changes".
    fails: &'static str,
    /// " and the CI is green", after "closes it when they pass".
    green: &'static str,
}

fn ci_words(github: bool, loft: bool) -> CiWords {
    let (waited, follows, fails, green) = match (github, loft) {
        (true, false) => ("its CI is", ", and Loft follows its CI", " or the CI fails", " and the CI is green"),
        (false, true) => ("its CI run is", ", and Loft CI runs its checks", " or its CI run fails", " and its CI run is green"),
        (true, true) => ("its CI run and its CI on GitHub are", ", and Loft CI runs its checks while Loft follows its CI on GitHub", " or a CI fails", " and its CI run and its CI on GitHub are green"),
        (false, false) => ("", "", "", ""),
    };
    CiWords { waited, follows, fails, green }
}

/// The acceptance criteria of a ticket's Markdown `body`: the items of its `## Acceptance criteria` section (any heading
/// level, or `Critérios de aceitação`/`aceite`), without their checkbox, in order. Indented lines (a sub-item, a wrapped
/// line) and fenced code are part of the item above; a deeper heading (`### Web` under `## Acceptance criteria`) groups
/// items inside the section, and the next heading as high as its own ends it. Empty when it has no such section.
pub(crate) fn acceptance_criteria(body: &str) -> Vec<String> {
    const TITLES: [&str; 5] = ["acceptance criteria", "critérios de aceitação", "critérios de aceite", "criterios de aceitacao", "criterios de aceite"];
    let (mut inside, mut level, mut fenced, mut out) = (false, 0, false, Vec::new());
    for line in body.lines() {
        let line = line.trim_end();
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let hashes = line.len() - line.trim_start_matches('#').len();
        if hashes > 0 && line[hashes..].starts_with(' ') {
            if inside && hashes > level {
                continue;
            }
            let title = line[hashes..].trim().trim_end_matches(':').to_lowercase();
            inside = TITLES.contains(&title.as_str());
            level = hashes;
            continue;
        }
        if !inside || line.starts_with([' ', '\t']) {
            continue;
        }
        let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let item = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).or_else(|| line.strip_prefix("+ ")).or_else(|| (digits > 0).then(|| line[digits..].strip_prefix(". ").or_else(|| line[digits..].strip_prefix(") "))).flatten());
        let Some(item) = item else { continue };
        let item = item.trim_start();
        let item = ["[ ]", "[x]", "[X]"].iter().find_map(|b| item.strip_prefix(b)).unwrap_or(item).trim();
        if !item.is_empty() {
            out.push(item.to_string());
        }
    }
    out
}

/// The acceptance criteria of ticket `t` ([`acceptance_criteria`]), from its Loft issue (on GitHub, the issue's mirror)
/// or, with none, from its GitHub issue. Empty when it has none, or Loft can't read it: its submit then needs no map.
async fn criteria_of(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> Vec<String> {
    if let Some(x) = loft_issue(state, d, Some(t)) {
        return acceptance_criteria(&x.description);
    }
    if d.local {
        return Vec::new();
    }
    let repo = if t.repo.is_empty() { &d.repo } else { &t.repo };
    match crate::github::get(state, &format!("/repos/{repo}/issues/{}", t.number)).await {
        Ok(v) => acceptance_criteria(v["body"].as_str().unwrap_or_default()),
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't read #{}'s acceptance criteria, so its submit needs no map: {e}", d.repo, d.spec, t.number);
            Vec::new()
        }
    }
}

/// The criterion → test map `submit_ticket` was given for ticket `name`, checked against the ticket's `criteria`: each entry names one
/// of them by its number and proves it with `file` and `test`, or `manual` steps. Sorted by criterion; every criterion
/// left without proof is refused ([`proven`]).
fn proofs_in(name: &str, map: &Value, criteria: &[String]) -> Result<Vec<crate::db::Proof>, String> {
    let entries = map.as_array().ok_or("map must be a list of entries, each with `criterion` and either `file` and `test`, or `manual`. Loft took nothing in.")?;
    let mut proofs = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let field = |k: &str| e[k].as_str().map(str::trim).unwrap_or_default().to_string();
        let c = criterion_of(&e["criterion"]).ok_or_else(|| {
            format!("map entry {}'s `criterion` is {}: it must be the criterion's number, 1 to {}. Loft took nothing in.", i + 1, e["criterion"], criteria.len())
        })?;
        if !(1..=criteria.len()).contains(&c) {
            return Err(format!("map entry {} names criterion {c}, but the ticket's acceptance criteria are numbered 1 to {}. Loft took nothing in.", i + 1, criteria.len()));
        }
        let (file, test, manual) = (field("file"), field("test"), field("manual"));
        let proof = if !file.is_empty() && !test.is_empty() {
            crate::db::Proof { criterion: c, text: criteria[c - 1].clone(), file, test, manual: String::new() }
        } else if !manual.is_empty() && file.is_empty() && test.is_empty() {
            crate::db::Proof { criterion: c, text: criteria[c - 1].clone(), manual, ..Default::default() }
        } else {
            return Err(format!("map entry {} (criterion {c}) has no proof: give the test's `file` and `test` name, or `manual` with the steps to check it by hand. Loft took nothing in.", i + 1));
        };
        proofs.push(proof);
    }
    proofs.sort_by_key(|p| p.criterion);
    proven(name, criteria, proofs)
}

/// A map entry's `criterion` number: an integer, given as a number (`2`, `2.0`) or as text (`"2"`, `"#2"`), as MCP
/// clients send either. None when it's anything else.
fn criterion_of(v: &Value) -> Option<usize> {
    if let Some(s) = v.as_str() {
        let s = s.trim();
        return s.strip_prefix('#').unwrap_or(s).trim().parse().ok();
    }
    v.as_u64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64)).map(|c| c as usize)
}

/// `proofs` with each criterion's text as the ticket has it now, when every one of the ticket's `criteria` has a proof.
/// Refused otherwise, naming the ones left: a map kept from an earlier submit may predate a criterion added since.
fn proven(name: &str, criteria: &[String], mut proofs: Vec<crate::db::Proof>) -> Result<Vec<crate::db::Proof>, String> {
    proofs.retain(|p| p.criterion >= 1 && p.criterion <= criteria.len());
    for p in &mut proofs {
        p.text = criteria[p.criterion - 1].clone();
    }
    let missing: Vec<String> = criteria.iter().enumerate().filter(|(i, _)| !proofs.iter().any(|p| p.criterion == i + 1)).map(|(i, c)| format!("{}. {c}", i + 1)).collect();
    if missing.is_empty() {
        return Ok(proofs);
    }
    let head = if proofs.is_empty() {
        format!("{name} can't be submitted without its criterion → test map: call `submit_ticket` again with `map`, giving each acceptance criterion, by its number, the test that proves it (`file` and `test`), or `manual` with the steps when no test fits.")
    } else {
        format!("{name} can't be submitted: the map leaves {} acceptance criteri{} without proof. Give each a test (`file` and `test`) or `manual` steps, then submit again.", missing.len(), if missing.len() == 1 { "on" } else { "a" })
    };
    Err(format!("{head} Loft took nothing in. Without proof:\n{}", missing.join("\n")))
}

/// Ticket `t`'s criterion → test map in Markdown: each criterion, then its proofs.
fn map_text(t: &DeliveryTicket) -> String {
    let mut out = Vec::new();
    for (i, p) in t.proofs.iter().enumerate() {
        if i == 0 || t.proofs[i - 1].criterion != p.criterion {
            out.push(format!("{}. {}", p.criterion, p.text));
        }
        out.push(if p.manual.is_empty() {
            format!("   - Test `{}` in `{}`", p.test, p.file)
        } else {
            format!("   - Manual: {}", p.manual.lines().collect::<Vec<_>>().join("\n     "))
        });
    }
    out.join("\n")
}

/// Posts what ticket #n's submit by `me` hands in: its criterion → test map when one was `given`, and the Follow-ups
/// `made` from it, in one comment on the spec PR (with none yet, the ticket), or in a plan kept in Loft on its Loft
/// issue. What to add to the submit's answer when GitHub refused it: the QA still gets the map in its brief.
async fn post_map(state: &AppState, d: &Delivery, n: i64, me: &crate::db::Agent, given: bool, made: &crate::follow_ups::Made) -> String {
    let Some(t) = d.ticket(n) else { return String::new() };
    let map = given && !t.proofs.is_empty();
    if !map && made.is_empty() {
        return String::new();
    }
    let sha = t.commits.last().map(|c| short(c).to_string()).unwrap_or_default();
    let body = if map {
        format!("**Criterion → test map** for ticket {} at `{sha}`, from {} (Dev):\n\n{}", tag(d, t), me.name, map_text(t))
    } else {
        format!("**Dev** ({}) submitted ticket {} at `{sha}`.", me.name, tag(d, t))
    };
    let body = if made.is_empty() { body } else { format!("{body}\n\n{}", crate::follow_ups::listed(made, d.local)) };
    if d.local {
        note(state, &t.id, &me.id, &body);
        return String::new();
    }
    let on = d.pr.unwrap_or(n);
    let what = if map { "criterion → test map" } else { "Follow-ups' list" };
    match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/issues/{on}/comments", d.repo), Some(json!({ "body": body }))).await {
        Ok(_) if map => format!(" Your criterion → test map is posted on #{on}."),
        Ok(_) => String::new(),
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't post {}'s {what} on #{on}: {e}", d.repo, d.spec, tag(d, t));
            if map {
                format!(" Your criterion → test map couldn't be posted on #{on} ({e}), but the QA gets it in its brief.")
            } else {
                format!(" The Follow-ups' list couldn't be posted on #{on} ({e}), but their Loft issues are made.")
            }
        }
    }
}

/// `Tester (QA) and Guard (Security)`.
fn reviewer_names(reviewers: &[(String, crate::db::Agent)]) -> String {
    reviewers.iter().map(|(r, a)| format!("{} ({})", a.name, crate::planning::role_label(r))).collect::<Vec<_>>().join(" and ")
}

/// Whether ticket `t` carries `label`: `ui` as [`is_ui`] reads it, any other on its Loft issue.
pub(crate) fn has_label(state: &AppState, d: &Delivery, t: &DeliveryTicket, label: &str) -> bool {
    if label.eq_ignore_ascii_case("ui") {
        return is_ui(state, d, t);
    }
    loft_issue(state, d, Some(t)).is_some_and(|x| x.labels.iter().any(|l| l.eq_ignore_ascii_case(label)))
}

/// The project's LoftFlow check steps that apply to ticket `t`, in order, each with its roles that do: a role
/// with a label only when the ticket carries it, and only when the team has an agent in it. A step left with no
/// role is skipped.
fn check_steps(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> Vec<Vec<(String, crate::db::Agent)>> {
    crate::loftflow::checks(state, &d.project, &flow_group(state, d))
        .into_iter()
        .map(|roles| {
            roles
                .into_iter()
                .filter(|r| r.label.as_deref().is_none_or(|l| has_label(state, d, t, l)))
                .filter_map(|r| reviewer(state, d, t, &r.role).map(|a| (r.role, a)))
                .collect::<Vec<_>>()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// How a waiting ticket says what it waits on, mid-sentence: `waiting on octo/api#12: needs its field.` with
/// an agent by its name, or `waiting for your answer to Builder: Which store?` with `whose` answer it is to the reader
/// ("your", or "the user's" to an agent).
fn waiting_text(state: &AppState, d: &Delivery, t: &DeliveryTicket, whose: &str) -> String {
    if t.wait_for == WAIT_USER {
        return answer_text(&builder_name(state, d, t), &t.wait_reason, whose);
    }
    let on = if t.wait_for.contains('#') {
        t.wait_for.strip_prefix(&format!("{}#", d.repo)).map_or_else(|| t.wait_for.clone(), |n| format!("#{n}"))
    } else {
        state.db.get_agent(&t.wait_for).ok().flatten().map_or_else(|| t.wait_for.clone(), |a| a.name)
    };
    format!("waiting on {on}: {}", sentence(&t.wait_reason))
}

/// `s` with one full stop at its end, or its own `?` or `!`.
fn sentence(s: &str) -> String {
    let s = s.trim_end_matches('.');
    format!("{s}{}", if s.ends_with(['?', '!', '…']) { "" } else { "." })
}

/// "waiting for your answer to QA: Is the old total right?", with `whose` answer as in [`waiting_text`].
fn answer_text(asker: &str, question: &str, whose: &str) -> String {
    format!("waiting for {whose} answer to {asker}: {}", sentence(question))
}

/// What ticket `t` waits on, for the user: what its Dev reported or asked, or the reviewers' open questions.
fn ticket_waits(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> Option<String> {
    if t.state == "started" && !t.wait_for.is_empty() {
        return Some(waiting_text(state, d, t, "your"));
    }
    let asked: Vec<String> = open_questions(d, Some(t.number)).map(|q| answer_text(&asker_name(state, q), &question_line(&q.text), "your")).collect();
    (!asked.is_empty()).then(|| asked.join(" "))
}

/// The longest reason `wait_ticket` takes: it's shown on the Delivery's state line.
const MAX_WAIT_REASON: usize = 300;

/// Whether `repo` is a plain `owner/name`: letters, digits, `_`, `.` and `-`, neither part `.` or `..`. It goes
/// into a GitHub API path.
pub(crate) fn plain_repo(repo: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p != "." && p != ".." && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b));
    repo.split_once('/').is_some_and(|(o, n)| part(o) && part(n))
}

/// `wait_ticket`: the Dev reports the ticket it's building as waiting on an issue or an agent. Its run can end
/// without stalling the Delivery, and the Dev is free for another ticket meanwhile. An issue is read first
/// (without the lock): one that's missing, unreadable or already closed is refused.
async fn wait(state: &AppState, me: &crate::db::Agent, args: &Value) -> Result<String, String> {
    let reason = args["reason"].as_str().map(|r| r.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|r| !r.is_empty()).ok_or("reason is required: what the ticket needs from what it waits on, in one sentence")?;
    if reason.chars().count() > MAX_WAIT_REASON {
        return Err(format!("reason is too long: say it in one sentence, at most {MAX_WAIT_REASON} characters."));
    }
    let on = args["on"].as_str().map(str::trim).filter(|o| !o.is_empty()).ok_or("on is required: the issue it waits on (owner/repo#N, #N or its link) or the agent's name")?;
    // First pass under the lock: the ticket, and what `on` names.
    let (issue, slug) = {
        let (slug, n, d, _held) = ticket_of(state, me, args, "wait_ticket").await?;
        waitable(state, me, &d, n)?;
        let issue = crate::agents::message_ticket_key(on, (!d.local).then_some(d.repo.as_str())).ok().flatten().filter(|k| k.contains('#') && !k.starts_with('#'));
        if let Some(k) = &issue {
            let repo = k.rsplit_once('#').map_or("", |(r, _)| r);
            if !plain_repo(repo) {
                return Err(format!("`{on}` isn't an issue Loft can read: name it as owner/repo#N, #N or its link."));
            }
            if k.eq_ignore_ascii_case(&ticket_key(&d, Some(n))) {
                return Err(format!("{} can't wait on itself.", tag(&d, d.ticket(n).expect("of_ticket found it"))));
            }
        }
        (issue, slug)
    };
    if let Some(k) = &issue {
        let (repo, num) = k.rsplit_once('#').expect("checked above");
        match crate::github::get(state, &format!("/repos/{repo}/issues/{num}")).await {
            Ok(v) if v["state"] == "closed" => return Err(format!("{k} is already closed: carry on with the ticket.")),
            Ok(_) => {}
            Err(e) => return Err(format!("Loft can't read {k} ({e}), so it couldn't tell when it closes: check the issue, or wait on an agent instead.")),
        }
    }
    let (_, n, d, _held) = ticket_of(state, me, args, "wait_ticket").await?;
    waitable(state, me, &d, n)?;
    let name = tag(&d, d.ticket(n).expect("of_ticket found it"));
    let (wait_for, shown, when) = match issue {
        Some(k) => (k.clone(), k.clone(), format!("{k} closes")),
        None => {
            let mut all = state.db.list_agents().map_err(|e| e.to_string())?;
            // Like message_agent: the caller's own team first.
            all.sort_by_key(|a| a.team() != me.team());
            let a = all.iter().find(|a| a.id == on).or_else(|| all.iter().find(|a| a.name.eq_ignore_ascii_case(on))).ok_or_else(|| format!("`{on}` is neither an issue (owner/repo#N, #N or its link) nor an agent's name."))?;
            if a.id == me.id {
                return Err(format!("{name} can't wait on you: name the issue or the other agent it waits on."));
            }
            (a.id.clone(), a.name.clone(), format!("{} messages you", a.name))
        }
    };
    let d = unstalled(state, d, n);
    update(state, &slug, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            (t.wait_for, t.wait_reason) = (wait_for.clone(), reason.clone());
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let next = advance(state, &slug, d.spec).await;
    Ok(format!("{name} is waiting on {shown}: the Delivery shows it as waiting, not stalled. End your run now: Loft wakes you on {name} when {when}.{next}"))
}

/// Refuses `wait_ticket` on ticket #n unless `me` is building it in a Delivery that isn't paused.
fn waitable(state: &AppState, me: &crate::db::Agent, d: &Delivery, n: i64) -> Result<(), String> {
    refuse_paused(d)?;
    let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
    let name = tag(d, t);
    if t.wait_for == WAIT_USER {
        return Err(format!("{name} already waits for the user's answer to your question: Loft wakes you on it with the answer."));
    }
    if t.state != "started" {
        return Err(format!("{name} can't wait: only a ticket being built can, and it's {}.", t.state));
    }
    if builder_id(d, t) != me.id {
        let who = state.db.get_agent(builder_id(d, t)).ok().flatten().map_or("another agent".to_string(), |a| a.name);
        return Err(format!("{name} is with {who}: only the agent building it reports it waiting."));
    }
    Ok(())
}

/// Clears the wait of ticket #n. The Delivery as saved, while the ticket still waited on `on`; None otherwise
/// (another call got there first, or the save failed). The caller holds the repo's publish lock.
fn clear_wait(state: &AppState, d: &Delivery, n: i64, on: &str) -> Option<Delivery> {
    let mut cleared = false;
    let d = update(state, &d.repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n).filter(|t| t.state == "started" && t.wait_for == on) {
            (t.wait_for, t.wait_reason, cleared) = (String::new(), String::new(), true);
        }
    })?;
    cleared.then_some(d)
}

/// Wakes the Dev of ticket #n, whose wait ended because `what` happened (its issue closed, or its agent wrote).
fn wake_after_wait(state: &AppState, d: &Delivery, n: i64, what: &str) {
    let Some(t) = d.ticket(n) else { return };
    tracing::info!("delivery {}#{}: {} no longer waits: {what}", d.repo, d.spec, tag(d, t));
    let prompt = format!(
        "[Loft Delivery: {about}] This is not a message from the user. {what}, so ticket {ticket} no longer waits: carry on building it on the {branch} `{b}`. When it's done, call `mcp__loft__submit_ticket` with {arg} and all the ticket's commit SHAs, oldest first; if it has to wait again, call `mcp__loft__wait_ticket`.",
        about = subject(d),
        ticket = ticket_ref(d, t),
        branch = branch_name(d),
        b = d.branch,
        arg = ticket_arg(d, t),
    );
    let step = Step::Build { ticket: n, round: t.rounds };
    crate::agents::wake_on_ticket(state, builder_id(d, t), &ticket_key(d, Some(n)), true, prompt, wake_for(d, step));
}

/// What a tick finds a waiting ticket's wait on: closed (or answered), gone, or still open.
enum WaitNow {
    Ended(String),
    Gone(String),
    Open,
}

/// One tick, for each ticket of a running Delivery that waits: its issue closed wakes its Dev; an issue that's
/// gone (deleted, or no longer readable) or an agent that was deleted stalls the Delivery, so the user sees it.
/// GitHub is read before the lock is taken.
async fn wake_closed_waits(state: &AppState) {
    for d in state.db.deliveries_in_state("running").unwrap_or_default() {
        let waits: Vec<(i64, String)> = d.tickets.iter().filter(|t| t.state == "started" && !t.wait_for.is_empty() && t.wait_for != WAIT_USER).map(|t| (t.number, t.wait_for.clone())).collect();
        let mut found = vec![];
        for (n, on) in waits {
            let now = match on.rsplit_once('#') {
                Some((repo, num)) => match crate::github::get(state, &format!("/repos/{repo}/issues/{num}")).await {
                    Ok(v) if v["state"] == "closed" => WaitNow::Ended(format!("{on} closed")),
                    Ok(_) => WaitNow::Open,
                    Err(e) if crate::github::is_gone(&e) => WaitNow::Gone(format!("{on} is gone or Loft can no longer read it")),
                    Err(e) => {
                        tracing::warn!("delivery {}#{}: couldn't read {on}: {e}", d.repo, d.spec);
                        WaitNow::Open
                    }
                },
                None if state.db.get_agent(&on).ok().flatten().is_none() => WaitNow::Gone("the agent it waited on was deleted".into()),
                None => WaitNow::Open,
            };
            found.push((n, on, now));
        }
        if found.iter().all(|(_, _, now)| matches!(now, WaitNow::Open)) {
            continue;
        }
        let _held = state.publish_locks.of(&d.repo).lock_owned().await;
        for (n, on, now) in found {
            let Some(d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten() else { break };
            match now {
                WaitNow::Open => {}
                WaitNow::Ended(what) => {
                    if let Some(d) = clear_wait(state, &d, n, &on) {
                        wake_after_wait(state, &d, n, &what);
                    }
                }
                WaitNow::Gone(why) => {
                    if let Some(d) = clear_wait(state, &d, n, &on) {
                        tracing::info!("delivery {}#{}: #{n} stalls: {why}", d.repo, d.spec);
                        let dev = d.ticket(n).map(|t| builder_id(&d, t).to_string());
                        stall(state, &d, "wait_gone", vec![n], dev.as_deref(), None);
                    }
                }
            }
        }
    }
}

// ---- Questions to the user (#862) ----

/// The open questions of `d` on ticket #n, or (None) on its final round.
fn open_questions(d: &Delivery, ticket: Option<i64>) -> impl Iterator<Item = &Question> {
    d.questions.iter().filter(move |q| q.open() && q.ticket == ticket)
}

/// The open question of the agent on `role`'s step ("dev", or a reviewing role) on ticket #n, or on the final round.
fn asking<'a>(d: &'a Delivery, ticket: Option<i64>, role: &str) -> Option<&'a Question> {
    open_questions(d, ticket).find(|q| q.role == role)
}

/// Whether ticket `t` is in review and every reviewer still to give its verdict asked the user something: no agent is on it.
fn waits_for_answers(d: &Delivery, t: &DeliveryTicket) -> bool {
    let mut pending = t.verdicts.iter().filter(|(r, v)| !is_ci(r) && *v == "pending").peekable();
    t.state == "review" && pending.peek().is_some() && pending.all(|(r, _)| asking(d, Some(t.number), r).is_some())
}

/// Whether `d` is still on the step question `q` was asked on, by the agent that asked it.
fn still_asked(d: &Delivery, q: &Question) -> bool {
    let dev = q.role == "dev";
    match q.ticket {
        _ if ["planned", "ready", "settled", "merged"].contains(&d.step_state()) => false,
        Some(n) => d.ticket(n).is_some_and(|t| {
            t.rounds == q.round
                && if dev {
                    t.state == "started" && builder_id(d, t) == q.agent && (!q.open() || t.wait_for == WAIT_USER)
                } else {
                    t.state == "review" && t.verdicts.get(&q.role).is_some_and(|v| v == "pending")
                }
        }),
        None if dev => d.step_state() == "final_fixes" && d.final_rounds == q.round && d.dev == q.agent,
        None => d.step_state() == "final_review" && d.final_rounds == q.round,
    }
}

/// The id of a question's Needs you item: a new question is a new item, pushed again.
pub(crate) fn question_item_id(d: &Delivery, q: &Question) -> String {
    format!("asks:{}:{}:{}:{}:{}", d.repo, d.spec, q.ticket.map_or("final".to_string(), |n| n.to_string()), q.role, q.at)
}

fn asker_name(state: &AppState, q: &Question) -> String {
    state.db.get_agent(&q.agent).ok().flatten().map_or_else(|| "An agent".into(), |a| a.name)
}

/// A question in one line, for a state line.
fn question_line(text: &str) -> String {
    crate::tasks::clip(&text.split_whitespace().collect::<Vec<_>>().join(" "), MAX_WAIT_REASON)
}

/// The Loft issue question `q` of `d` is on: its ticket's, the spec's, or the standalone ticket's.
pub(crate) fn question_issue(state: &AppState, d: &Delivery, q: &Question) -> Option<crate::db::Task> {
    loft_issue(state, d, q.ticket.and_then(|n| d.ticket(n)))
}

/// The questions of `d` changed from `before`: each Loft issue they're on is blocked with its oldest open one, or, with
/// none left, goes back to the status it had.
fn show_questions(state: &AppState, d: &Delivery, before: &[Question]) {
    let mut done: Vec<Option<i64>> = vec![];
    for q in before.iter().chain(&d.questions) {
        if done.contains(&q.ticket) {
            continue;
        }
        done.push(q.ticket);
        let Some(mut x) = question_issue(state, d, q) else { continue };
        let was = x.asked.take();
        match open_questions(d, q.ticket).next() {
            Some(q) => {
                let item = question_item_id(d, q);
                if x.status == "blocked" && was.as_ref().is_some_and(|w| w.item == item) {
                    continue;
                }
                let status = was.map_or_else(|| x.status.clone(), |w| w.status);
                x.asked = Some(crate::db::Asked { by: q.agent.clone(), item, status });
                x.error = q.text.clone();
                crate::tasks::set_status(state, &mut x, "blocked", &q.agent, None);
            }
            None => {
                let Some(was) = was else { continue };
                // Closed, or sent on, meanwhile: only the question goes.
                let status = if x.status == "blocked" { was.status } else { x.status.clone() };
                if x.status == "blocked" {
                    x.error.clear();
                }
                crate::tasks::set_status(state, &mut x, &status, "loft", None);
            }
        }
    }
}

/// The step of `d` that `me` is on, on ticket #n or (None) in the final round: "dev", or the role whose verdict it waits
/// for. Only the agent that can make the step's call is on it.
fn step_role(state: &AppState, d: &Delivery, ticket: Option<i64>, me: &crate::db::Agent) -> Option<String> {
    let team = agents_in_role(state, d, &me.role);
    let on_team = team.iter().any(|a| a.id == me.id);
    let Some(n) = ticket else {
        return match d.step_state() {
            "final_fixes" if d.dev == me.id => Some("dev".into()),
            "final_review" if me.role == "code_reviewer" && on_team && !d.ready_retry => Some(me.role.clone()),
            _ => None,
        };
    };
    let t = d.ticket(n)?;
    if t.state == "started" {
        return (builder_id(d, t) == me.id).then(|| "dev".into());
    }
    let pending = t.state == "review" && !is_ci(&me.role) && t.verdicts.get(&me.role).is_some_and(|v| v == "pending");
    // As `review_ticket` takes it: from the agent the review was sent to, while it's still of the role on the team.
    let others = t.reviewers.get(&me.role).is_some_and(|r| *r != me.id && team.iter().any(|a| &a.id == r));
    (pending && on_team && !others).then(|| me.role.clone())
}

/// Where Loft issue `x` is in `d`: one of its tickets, or (`Some(None)`) its final round, on the spec's issue or the
/// standalone ticket's. None when it's neither.
fn place_of(d: &Delivery, x: &crate::db::Task) -> Option<Option<i64>> {
    let (ticket, spec) = if d.local {
        (d.tickets.iter().find(|t| t.id == x.id).map(|t| t.number), d.spec_id == x.id)
    } else {
        let g = x.github.as_ref().filter(|g| g.repo.eq_ignore_ascii_case(&d.repo))?;
        (d.ticket(g.number).filter(|t| t.repo.is_empty()).map(|t| t.number), d.spec == g.number)
    };
    let last = d.standalone && ["final_review", "final_fixes"].contains(&d.step_state());
    match ticket.filter(|_| !last) {
        Some(n) => Some(Some(n)),
        None => spec.then_some(None),
    }
}

/// `update_issue` from an agent on a Delivery's step: the one thing it can do there is ask the user something, `blocked`
/// with the question in `error`, naming the ticket as its brief does (its number, or the spec PR's in the final round)
/// or by its Loft issue id. The step then waits for the answer, which wakes the agent on it ([`answered`]). Never done
/// or failed, even when the Loft issue is its own: those would close the issue on GitHub past its reviewers. None when the
/// call isn't about a step the agent is on, or is another report on its own Loft issue.
async fn ask_user(state: &AppState, me: &crate::db::Agent, args: &Value) -> Option<Result<String, String>> {
    let num = number_of(&args["id"])?;
    let field = |k: &str| args[k].as_str().map(str::trim).unwrap_or("");
    let question = field("status") == "blocked" && !field("error").is_empty();
    let (d, ticket) = match &num {
        TicketNumber::GitHub(n) => match named(state, me, &num, &name_of(&num)).await {
            Ok((_, Some((d, n, fin)))) => (d, (!fin).then_some(n)),
            Ok((_, None)) => return Some(Err(format!("#{n} isn't a ticket of a Delivery in your projects: name any other issue by its Loft issue id. Nothing changed."))),
            Err(e) => return Some(Err(e)),
        },
        TicketNumber::Loft(id) => {
            let x = state.db.get_task(&crate::tasks::id_of(id)).ok().flatten()?;
            let own = x.agent_id.as_deref() == Some(&me.id) || x.created_by == me.id;
            let all = state.db.all_deliveries().unwrap_or_default();
            let (d, n) = all.into_iter().find_map(|d| place_of(&d, &x).filter(|n| step_role(state, &d, *n, me).is_some()).map(|n| (d, n)))?;
            // Its own issue: its other reports go on as before, but not one that ends a ticket on GitHub.
            if own && !question && (d.local || !matches!(field("status"), "done" | "failed")) {
                return None;
            }
            (d, n)
        }
    };
    if step_role(state, &d, ticket, me).is_none() {
        let name = name_of(&num);
        return Some(Err(format!("You aren't on {name}'s current step in its Delivery, so you can't change it: only the agent building or reviewing it now can ask the user something on it. Nothing changed.")));
    }
    if !question {
        return Some(Err("On a Delivery's ticket `update_issue` only asks the user something: `status` `blocked` with the question in `error`. Its work is handed in with `submit_ticket` or `review_ticket`, and Loft closes it. Nothing changed.".into()));
    }
    Some(put_question(state, me, &d, ticket, field("error"), field("note")).await)
}

/// Records what `me` asks the user on its step of `d`, and puts it in Needs you.
async fn put_question(state: &AppState, me: &crate::db::Agent, d: &Delivery, ticket: Option<i64>, text: &str, note: &str) -> Result<String, String> {
    let _held = state.publish_locks.of(&d.repo).lock_owned().await;
    // Read again with the lock held.
    let d = state.db.get_delivery(&d.repo, d.spec).map_err(|e| e.to_string())?.ok_or("The Delivery record is gone.")?;
    refuse_paused(&d)?;
    let role = step_role(state, &d, ticket, me).ok_or("The Delivery moved on meanwhile, and you aren't on that step any more: nothing was asked.")?;
    let name = ticket.and_then(|n| d.ticket(n)).map_or_else(|| final_tag(&d), |t| tag(&d, t));
    let issue = if d.local { loft_issue(state, &d, ticket.and_then(|n| d.ticket(n))) } else { issue_here(state, &d, ticket.unwrap_or(d.spec)).await };
    let issue = issue.ok_or("Loft couldn't read the issue to ask on: call update_issue again. Nothing was asked.")?;
    // A stalled Delivery whose agent asks after all (say the user nudged it) carries on, as with its step's call.
    let d = match ticket {
        Some(n) => unstalled(state, d, n),
        None if d.state == "stalled" => update(state, &d.repo.clone(), d.spec, Delivery::unstall).unwrap_or(d),
        None => d,
    };
    let round = ticket.and_then(|n| d.ticket(n)).map_or(d.final_rounds, |t| t.rounds);
    let q = Question { ticket, role, agent: me.id.clone(), round, text: crate::tasks::clip(text, 2000), at: crate::db::now(), answer: String::new() };
    update(state, &d.repo, d.spec, |d| {
        if q.role == "dev"
            && let Some(t) = ticket.and_then(|n| d.ticket_mut(n))
        {
            (t.wait_for, t.wait_reason) = (WAIT_USER.into(), question_line(&q.text));
        }
        d.questions.retain(|x| x.ticket != ticket || x.role != q.role);
        d.questions.push(q.clone());
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    tracing::info!("delivery {}#{}: {} asked the user on {name}", d.repo, d.spec, me.name);
    if !note.is_empty() {
        crate::tasks::log(state, &issue, &me.id, "note", note, json!({}));
    }
    crate::tasks::log(state, &issue, &me.id, "status", &format!("Blocked, reported by {}", me.name), json!({ "status": "blocked", "error": q.text }));
    let next = if q.role == "dev" && ticket.is_some() { advance(state, &d.repo, d.spec).await } else { String::new() };
    Ok(format!("Asked the user: {name} waits for their answer, and the Delivery shows so, not a stall. End your run now: Loft wakes you on {name} with the answer.{next}"))
}

/// Why a reply to a question that isn't open any more is refused.
pub(crate) const QUESTION_CLOSED: &str = "That question was already answered, or its step moved on. Nothing was sent.";

/// The open question the user answers on Loft issue `x`: the one whose Needs you item is `item`, else the one agent `who`
/// asked, else (the reply names neither) the oldest. None when the reply answers no question. Err when the one it names
/// isn't open any more: it's never taken as the answer to another.
pub(crate) fn question_on(state: &AppState, x: &crate::db::Task, item: Option<&str>, who: Option<&str>) -> Result<Option<(Delivery, Question)>, &'static str> {
    let mut found: Vec<(Delivery, Question)> = vec![];
    for d in state.db.all_deliveries().unwrap_or_default().into_iter().filter(|d| d.questions.iter().any(Question::open)) {
        if let Some(place) = place_of(&d, x) {
            found.extend(open_questions(&d, place).map(|q| (d.clone(), q.clone())));
        }
    }
    if item.is_none() && found.is_empty() {
        return Ok(None);
    }
    let named = |(d, q): &(Delivery, Question)| match (item, who) {
        (Some(id), _) => question_item_id(d, q) == id,
        (None, Some(a)) => q.agent == a,
        (None, None) => true,
    };
    found.into_iter().find(named).map(Some).ok_or(QUESTION_CLOSED)
}

/// The user answered question `q` of `d` with `text`: its step no longer waits, and the agent that asked is woken on it
/// with the answer (on a paused Delivery, by its Resume). `before_wake` runs just before that, once the answer is taken. False
/// when it was answered or the step moved on meanwhile, so there was nothing left to answer.
pub(crate) async fn answered(state: &AppState, d: &Delivery, q: &Question, text: &str, before_wake: impl FnOnce()) -> bool {
    let _held = state.publish_locks.of(&d.repo).lock_owned().await;
    let mut hit = false;
    let d = update(state, &d.repo, d.spec, |d| {
        let Some(x) = d.questions.iter_mut().find(|x| x.open() && (x.ticket, &x.role, &x.at) == (q.ticket, &q.role, &q.at)) else { return };
        (x.answer, hit) = (text.to_string(), true);
        if q.role == "dev"
            && let Some(t) = q.ticket.and_then(|n| d.ticket_mut(n))
        {
            (t.wait_for, t.wait_reason) = (String::new(), String::new());
        }
    });
    let Some(d) = d.filter(|_| hit) else { return false };
    before_wake();
    if let Some(x) = question_issue(state, &d, q) {
        crate::tasks::log_status(state, &x, "user", "Answered by you");
    }
    if d.state == "paused" {
        return true;
    }
    if state.db.get_agent(&q.agent).ok().flatten().is_none() {
        // Nobody to wake: Resume hands the step, with the answer, to whoever does it now.
        stall(state, &d, "wait_gone", q.ticket.into_iter().collect(), None, None);
        return true;
    }
    wake_answered(state, &d, q, text);
    true
}

/// Wakes the agent that asked `q` on its step, with the user's answer and the call that ends the step. It stands on its
/// own: the agent may have cleared its context on another ticket since.
fn wake_answered(state: &AppState, d: &Delivery, q: &Question, answer: &str) {
    let t = q.ticket.and_then(|n| d.ticket(n));
    let (branch, dev) = (format!("{} `{}`", branch_name(d), d.branch), q.role == "dev");
    let review = |arg: String| format!("When you're done, call `mcp__loft__review_ticket` with {arg}, `verdict` \"pass\" or \"changes\", and `notes`");
    let (what, work, step) = match t {
        Some(t) if dev => (
            format!("ticket {}", ticket_ref(d, t)),
            format!("Carry on building it on the {branch}. When it's done, call `mcp__loft__submit_ticket` with {} and all the ticket's commit SHAs, oldest first", ticket_arg(d, t)),
            Step::Build { ticket: t.number, round: q.round },
        ),
        Some(t) => {
            let commits = t.commits.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ");
            (
                format!("ticket {}", ticket_ref(d, t)),
                format!("Carry on reviewing it as its {}: its commits are {commits} on the {branch}. {}", crate::planning::role_label(&q.role), review(ticket_arg(d, t))),
                Step::Review { ticket: t.number, role: q.role.clone(), round: q.round },
            )
        }
        None if dev => (
            format!("the final round of {}", final_tag(d)),
            format!("Carry on with the fixes on the {branch}. When they're done, call `mcp__loft__submit_ticket` with {} and the new commits, oldest first", final_arg(d)),
            Step::FinalFixes { round: q.round },
        ),
        None => (
            format!("the final review of {}", final_tag(d)),
            format!("Carry on reviewing it whole, on the {branch}. {}", review(final_arg(d))),
            Step::FinalReview { round: q.round },
        ),
    };
    let prompt = format!(
        "[Loft Delivery: {about}] The user answered the question you asked them on {what}.\n\nYou asked:\n{asked}\n\nThe user's answer:\n{answer}\n\n{work}. If another decision truly belongs to the user, ask it the same way (`mcp__loft__update_issue`).",
        about = subject(d),
        asked = q.text,
    );
    crate::agents::wake_on_ticket(state, &q.agent, &ticket_key(d, q.ticket), dev, prompt, wake_for(d, step));
}

/// What a Resume tells the agent on `role`'s step of what it asked the user and the answer it got, if any.
fn answer_done(d: &Delivery, ticket: Option<i64>, role: &str) -> Vec<String> {
    let q = d.questions.iter().find(|q| !q.open() && q.ticket == ticket && q.role == role);
    q.map(|q| format!("The user was asked: \"{}\" Their answer: \"{}\"", q.text, q.answer)).into_iter().collect()
}

/// A Resume's line for a step that still waits for the user's answer.
fn still_waits_line(state: &AppState, d: &Delivery, q: &Question) -> String {
    let what = q.ticket.and_then(|n| d.ticket(n)).map_or_else(|| "The final review".to_string(), |t| tag(d, t));
    format!(" {what} still waits for your answer to {}.", asker_name(state, q))
}

/// Whether a message's ticket `k` names ticket `t`: by its key (`owner/repo#N`), or in a plan kept in Loft by
/// its Loft issue id, whichever form the sender used.
fn names_ticket(d: &Delivery, t: &DeliveryTicket, k: &str) -> bool {
    k.eq_ignore_ascii_case(&ticket_key(d, Some(t.number))) || (!t.id.is_empty() && k.eq_ignore_ascii_case(&t.id))
}

/// Agent `from` messages `to`, about `ticket` if it names one: each ticket `to` builds that waits on `from`
/// (only that ticket, when the message names one) stops waiting, and `to` is woken on it. The message goes as
/// an FYI, read at the start of that wake, so it isn't a second run. The tickets woken, as `#7`; empty when
/// none waited on `from`, and then nothing is delivered.
pub async fn agent_wrote(state: &AppState, from: &crate::db::Agent, to: &crate::db::Agent, text: &str, ticket: Option<&str>) -> Vec<String> {
    let waits = |d: &Delivery, t: &DeliveryTicket| {
        t.state == "started" && t.wait_for == from.id && builder_id(d, t) == to.id && ticket.is_none_or(|k| names_ticket(d, t, k))
    };
    let mut woken = vec![];
    for d in state.db.deliveries_in_state("running").unwrap_or_default() {
        if !d.tickets.iter().any(|t| waits(&d, t)) {
            continue;
        }
        let _held = state.publish_locks.of(&d.repo).lock_owned().await;
        let Some(d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten() else { continue };
        for n in d.tickets.iter().filter(|t| waits(&d, t)).map(|t| t.number).collect::<Vec<_>>() {
            let Some(d) = clear_wait(state, &d, n, &from.id) else { continue };
            // Before the wake, so the run it starts reads the message first.
            if woken.is_empty() {
                crate::agents::fyi_from_agent(state, from, to, text);
            }
            wake_after_wait(state, &d, n, &format!("{} messaged you (its message is above)", from.name));
            woken.push(d.ticket(n).map_or_else(|| format!("#{n}"), |t| tag(&d, t)));
        }
    }
    woken
}

/// Changes rounds after which a ticket (or the final review) waits for the user instead of going back to the Dev:
/// the project's, read anew at each round so a change counts from the next one.
fn max_rounds(state: &AppState, d: &Delivery) -> u32 {
    crate::project_settings::max_rounds(state, &d.project)
}

/// `review_ticket`: a reviewer's verdict, posted on the spec PR. Once every reviewer of the check step gave theirs,
/// any changes (and a CI that failed meanwhile) go back to the Dev in one Change round (or, on the project's last
/// round, to the user); the last pass closes the ticket.
async fn review(state: &AppState, me: &crate::db::Agent, args: &Value) -> Result<String, String> {
    let verdict = args["verdict"].as_str().filter(|v| ["pass", "changes"].contains(v)).ok_or("verdict must be \"pass\" or \"changes\"")?;
    let notes = args["notes"].as_str().map(str::trim).unwrap_or("");
    if verdict == "changes" && notes.is_empty() {
        return Err("notes are required with changes: say what's wrong and how to see it, for the Dev.".into());
    }
    if args["tech_debt"].as_array().is_some_and(|a| !a.is_empty()) {
        return Err("tech_debt is gone: put every finding in `notes`, each with its file, line and fix, with verdict \"changes\". The Dev fixes them on the same PR.".into());
    }
    // Follow-ups are checked whole before anything else: one missing a field refuses the verdict.
    const AFTER: &str = "Nothing was posted: call review_ticket again.";
    let handed = crate::follow_ups::given(args, AFTER)?;
    // The Code reviewer's verdict is on the whole spec PR, unless it names a ticket: then the project has it review
    // each ticket too.
    if me.role == "code_reviewer" && final_of(state, me, args).await.map_or(true, |(_, _, d, _)| d.is_some()) {
        return final_review(state, me, args, verdict, notes, &handed, AFTER).await;
    }
    let (slug, n, d, _held) = ticket_of(state, me, args, "review_ticket").await?;
    refuse_paused(&d)?;
    refuse_outsider(state, &d, me)?;
    let role = me.role.as_str();
    let t = d.ticket(n).expect("of_ticket found it").clone();
    let name = tag(&d, &t);
    if role == "code_reviewer" && ["closed", "closing"].contains(&t.state.as_str()) && d.step_state() == "final_review" {
        return Err(format!("{name} can't be reviewed: it has passed review already, and it's in the final review: review the whole {} with {}.", if d.local { branch_name(&d) } else { pr_name(&d) }, final_number(&d)));
    }
    if role == "code_reviewer" && !t.verdicts.contains_key(role) {
        return Err(format!("{name} isn't waiting for your review: the Code reviewer reviews the whole spec PR once every ticket is closed, and each ticket only when the project's Project settings have it."));
    }
    if t.state != "review" {
        return Err(format!("{name} isn't waiting for a review: nothing was posted."));
    }
    match t.verdicts.get(role).map(String::as_str) {
        Some("pending") => {}
        Some("changes") => return Err(format!("You already asked for changes on {name} in this round: nothing was posted. The Dev gets them once its other reviewers are done.")),
        Some(_) => return Err(format!("You already passed {name} in this round: nothing was posted.")),
        None => return Err(format!("{name} isn't waiting for a {} review: only the project's ticket reviewers review tickets.", crate::planning::role_label(role))),
    }
    // The review stays with the agent it was sent to while it's still of the role on the team; once it's gone, any
    // other agent of the role on the Delivery's project may give the verdict, and the ticket's later rounds go to
    // that one. The Delivery was found by the caller's GitHub repo, which another project folder can share.
    let team = agents_in_role(state, &d, role);
    if let Some(who) = t.reviewers.get(role).filter(|id| **id != me.id).and_then(|id| team.iter().find(|a| &a.id == id)) {
        return Err(format!("{name}'s {} review is with {}: only the agent it was sent to reviews it. Nothing was posted.", crate::planning::role_label(role), who.name));
    }
    if !team.iter().any(|a| a.id == me.id) {
        return Err(format!("{name} is reviewed by the {} agents of the project {}, and you aren't one: nothing was posted.", crate::planning::role_label(role), d.project.trim()));
    }
    // A run woken for an earlier round reviewed that round's commits: a red CI or another reviewer may have
    // sent the ticket back since, and its verdict isn't on the fixes. A run with no Delivery wake (a user's
    // nudge) may still give one.
    let rounds: Vec<u32> = {
        let rt = state.rt.lock().unwrap();
        rt.delivery_running.get(&me.id).into_iter().flatten().filter_map(|w| match &w.step {
            Step::Review { ticket, role: r, round } if w.repo == d.repo && w.spec == d.spec && *ticket == n && r == role => Some(*round),
            _ => None,
        }).collect()
    };
    // A reviewer's commit to product code woke it again in this round while this run went on: its verdict is on the
    // commits from before, and the wake waiting for this run to end is on the new ones.
    let woken_again = {
        let rt = state.rt.lock().unwrap();
        let this = |w: &Wake| w.repo == d.repo && w.spec == d.spec && matches!(&w.step, Step::Review { ticket, role: r, round } if *ticket == n && r == role && *round == t.rounds);
        rt.delivery_running.get(&me.id).is_some_and(|ws| ws.iter().any(this)) && rt.delivery_queued.get(&me.id).is_some_and(|ws| ws.iter().any(|(w, _)| this(w)))
    };
    if woken_again {
        let commits = t.commits.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ");
        return Err(format!("{name} got new commits since this run was woken to review it (now {commits}): nothing was posted. Loft has woken you again: review them all and give your verdict in that run."));
    }
    if let Some(&old) = rounds.iter().max().filter(|_| !rounds.contains(&t.rounds)) {
        let commits = t.commits.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ");
        return Err(format!(
            "That verdict is on round {old}'s commits of {name}, but it was sent back and resubmitted since (now {commits}): nothing was posted. Loft wakes you for round {}'s.",
            t.rounds
        ));
    }
    // Tests and docs the reviewer committed itself, checked before anything is posted.
    let mine = reviewer_commits(state, &d, Some(&t), me, args).await?;
    // Follow-ups seen again or no longer happening must be open ones of the project. Their issues are saved once the
    // verdict is posted, so a refused post leaves none behind.
    let made = crate::follow_ups::made(state, &d, Some(&t), me, role, &handed, AFTER)?;
    // A commit to product code, from a reviewer that can fix any file, is a fix like the Dev's: by the rule of who
    // reviews a fix again, every other role that reviews the ticket this round checks it, those that passed and those
    // still reviewing the commits from before it. With a pass, now; with changes, on the Dev's next submit.
    let product = mine.iter().any(|(_, files)| !crate::test_docs::only_tests_or_docs(files));
    let reviewed: Vec<String> = if product {
        let mut r: Vec<String> = vec![];
        for x in t.checks.iter().flatten().filter(|x| x.as_str() != role && t.verdicts.get(*x).is_some_and(|v| v == "pass" || v == "pending")) {
            if !r.contains(x) {
                r.push(x.clone());
            }
        }
        r
    } else {
        vec![]
    };
    let again: Vec<(String, crate::db::Agent)> = reviewed.iter().filter_map(|r| reviewer(state, &d, &t, r).map(|a| (r.clone(), a))).collect();
    let again_roles = list_of(&again.iter().map(|(r, _)| crate::planning::role_label(r).to_string()).collect::<Vec<_>>());
    if t.reviewers.get(role) != Some(&me.id) {
        // A teammate of a reviewer that left takes the review over, with its later rounds.
        let record = |d: &mut Delivery| {
            if let Some(t) = d.ticket_mut(n) {
                t.reviewers.insert(role.into(), me.id.clone());
            }
        };
        update(state, &slug, d.spec, record).ok_or("The Delivery record couldn't be saved.")?;
    }
    let label = crate::planning::role_label(role);
    let sha = t.commits.last().map(|c| short(c).to_string()).unwrap_or_default();
    let (head, label_tag) = match (verdict, role) {
        ("pass", "qa") => (format!("**{label}** ({}) passed ticket {name} at `{sha}`.", me.name), "qa-passed"),
        ("pass", "code_reviewer") => (format!("**{label}** ({}) passed ticket {name} at `{sha}`.", me.name), "code-review:passed"),
        ("pass", "designer") => (format!("**{label}** ({}) passed ticket {name} at `{sha}`.", me.name), "design:passed"),
        ("pass", _) => (format!("**{label}** ({}) passed ticket {name} at `{sha}`.", me.name), "security:passed"),
        _ => (format!("**{label}** ({}) asks for changes on ticket {name} at `{sha}`.", me.name), "changes-requested"),
    };
    let body = if notes.is_empty() { head } else { format!("{head}\n\n{notes}") };
    let shown = committed(&mine);
    let body = if mine.is_empty() { body } else { format!("{body}\n\nCommitted on the {} `{}`: {shown}.", branch_name(&d), d.branch) };
    let body = if again.is_empty() {
        body
    } else {
        let when = if verdict == "pass" { "now" } else { "with the Dev's fix" };
        format!("{body} It changes product code, so {again_roles} {} it again {when}.", if again.len() == 1 { "reviews" } else { "review" })
    };
    let body = if made.is_empty() { body } else { format!("{body}\n\n{}", crate::follow_ups::listed(&made, d.local)) };
    let (on, labelled) = if d.local {
        // A plan kept in Loft: the verdict is a note on the ticket's Loft issue.
        note(state, &t.id, &me.id, &body);
        ("its Loft issue".to_string(), String::new())
    } else {
        let on = d.pr.unwrap_or(n);
        crate::github::request(state, reqwest::Method::POST, &format!("/repos/{slug}/issues/{on}/comments"), Some(json!({ "body": body })))
            .await
            .map_err(|e| format!("Couldn't post the verdict on #{on}: {e}. Call review_ticket again."))?;
        let labelled = label_issue(state, &slug, on, label_tag).await.err().map(|e| format!(" The comment is posted, but {e}.")).unwrap_or_default();
        (format!("#{on}"), labelled)
    };
    crate::follow_ups::save(state, &made).await;
    let labelled = format!("{labelled}{}", crate::follow_ups::answer(&made));

    // The step's last verdict hands the ticket to the next check step fixed at its submit when every one passed; a
    // role whose agent left the team since is skipped, and so is a step left with none. A changes verdict, or a CI
    // that failed meanwhile, ends the step in a Change round instead, once its other reviewers' verdicts are in.
    let next = t.checks.iter().enumerate().skip(t.step + 1).find_map(|(i, roles)| {
        // A role whose pass a fix of only tests and docs kept is passed already.
        let again = roles.iter().filter(|r| t.verdicts.get(*r).is_none_or(|v| v != "pass"));
        let s: Vec<(String, crate::db::Agent)> = again.filter_map(|r| reviewer(state, &d, &t, r).map(|a| (r.clone(), a))).collect();
        (!s.is_empty()).then_some((i, s))
    });
    let mut stepped = false;
    // With Loft CI the reviewer's commits get a CI run of their own, as its CI on GitHub runs them: a pass waits for it,
    // and with changes a red CI run stands while a green one doesn't.
    let rerun = !mine.is_empty() && t.verdicts.get(LOFT_CI).is_some_and(|v| v == "pass" || verdict == "pass");
    // A CI run already of a commit after them (another reviewer's on top of them) runs them too: it stays.
    let current = crate::loft_ci::get(state, &t.loft_ci).filter(|r| r.state != "cancelled").map(|r| r.sha);
    let asked = match mine.last().filter(|_| rerun) {
        Some((sha, _)) if current.is_some() && crate::loft_ci::contains(state, &d.project, current.as_deref().unwrap_or_default(), sha).await => None,
        Some((sha, _)) => Some((sha, loft_ci_request(state, &d, n, sha, Replaces::run(&t.loft_ci), false).await)),
        None => None,
    };
    let pull = format!("{notes}\n\n{} committed on the {} `{}`: {shown}. Pull it before you fix.", me.name, branch_name(&d), d.branch).trim().to_string();
    let d = update(state, &slug, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            t.verdicts.insert(role.into(), verdict.into());
            if verdict == "changes" {
                // A test committed with the changes shows the Dev the bug: the round's list points at it.
                t.asks.insert(role.into(), if mine.is_empty() { notes.into() } else { pull.clone() });
            }
            // The reviewer's commits are the ticket's too, and a pass with them waits for their CI.
            for (sha, _) in &mine {
                if !t.commits.iter().any(|c| c.starts_with(sha.as_str()) || sha.starts_with(c.as_str())) {
                    t.commits.push(sha.clone());
                }
            }
            // A CI that ran before them didn't run them: a pass waits for a CI that includes them, rather than a red one
            // from before. With changes, a red CI from before stands, but a green one doesn't: a red CI with the
            // reviewer's failing test is this ticket's, not a later one's, so it falls on this ticket while it's fixed.
            if !mine.is_empty() && t.verdicts.get("ci").is_some_and(|v| v == "pass" || verdict == "pass" && v == "changes") {
                t.verdicts.insert("ci".into(), "pending".into());
                t.asks.remove("ci");
                t.no_ci.clear();
            }
            if let Some((sha, run)) = &asked {
                set_loft_ci(t, sha, run);
            }
            // The roles a product commit reaches: with a pass they review it now; with changes, any verdict of theirs,
            // given before it or after, doesn't stand at the Dev's next submit.
            if verdict == "pass" {
                for (r, a) in &again {
                    t.verdicts.insert(r.clone(), "pending".into());
                    t.reviewers.insert(r.clone(), a.id.clone());
                }
            } else {
                for r in &reviewed {
                    if !t.recheck.contains(r) {
                        t.recheck.push(r.clone());
                    }
                }
            }
            t.logged(role, verdict, if verdict == "changes" { notes } else { "" });
            let passed = t.verdicts.iter().all(|(r, v)| v == "pass" || is_ci(r) && v == "pending");
            if let Some((i, next)) = next.as_ref().filter(|_| passed) {
                t.step = *i;
                t.verdicts.extend(next.iter().map(|(r, _)| (r.clone(), "pending".to_string())));
                t.reviewers.extend(next.iter().map(|(r, a)| (r.clone(), a.id.clone())));
                stepped = true;
            }
            if waiting_for_ci(t) {
                t.ci_since = crate::db::now();
            }
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    // The CI run before the reviewer's commits, when one of them replaced it, is cancelled.
    if asked.is_some() && d.ticket(n).is_some_and(|now| now.loft_ci != t.loft_ci) {
        cancel_ci_runs(state, std::iter::once(t.loft_ci.as_str()), &format!("{}'s commits on #{n} replaced it", me.name));
    }
    let with = if mine.is_empty() { String::new() } else { format!(", with your commits {shown}") };
    let cant = match &asked {
        Some((_, Err(why))) => loft_ci_cant(state, &d, n, why),
        _ => String::new(),
    };
    let d = state.db.get_delivery(&slug, d.spec).ok().flatten().unwrap_or(d);
    let posted = format!("Posted your {}{with} on {on}.{labelled}{cant}", if verdict == "pass" { "pass" } else { "changes" });
    if let Some((_, next)) = next.filter(|_| stepped) {
        // This step is done, so a stalled Delivery carries on with the next.
        let d = unstalled(state, d, n);
        let t = d.ticket(n).expect("just saved");
        for (r, a) in &next {
            let step = Step::Review { ticket: n, role: r.clone(), round: t.rounds };
            crate::agents::wake_on_ticket(state, &a.id, &ticket_key(&d, Some(n)), false, review_brief(state, &d, t, r).await, wake_for(&d, step));
        }
        return Ok(format!("{posted} Next on {name}: {} reviewing it.", reviewer_names(&next)));
    }
    let t = d.ticket(n).expect("just saved");
    if verdict == "pass" && !again.is_empty() {
        for (r, a) in &again {
            let step = Step::Review { ticket: n, role: r.clone(), round: t.rounds };
            crate::agents::wake_on_ticket(state, &a.id, &ticket_key(&d, Some(n)), false, review_brief(state, &d, t, r).await, wake_for(&d, step));
        }
        return Ok(format!("{posted} Your commits change product code, so {} {} {name} again: it waits for {}.", reviewer_names(&again), if again.len() == 1 { "reviews" } else { "review" }, if again.len() == 1 { "its verdict" } else { "their verdicts" }));
    }
    if step_open(t) {
        // A stalled Delivery stays stalled: the verdict it waits on may be the other reviewer's.
        let list = if asks_changes(t) { " Loft sends the Dev one list with every reviewer's notes once their verdicts are in." } else { "" };
        return Ok(format!("{posted} {name} waits for its other reviewers.{list}"));
    }
    // The step's last verdict: the review step is done, so a stalled Delivery carries on.
    let d = unstalled(state, d, n);
    if d.ticket(n).is_some_and(asks_changes) {
        let back = change_round(state, &d, n).await?;
        return Ok(format!("{posted}{back}"));
    }
    if let Some(t) = d.ticket(n).filter(|t| t.verdicts.iter().any(|(r, v)| is_ci(r) && v != "pass")) {
        // The CI may well be done by now, so it's read at once.
        let waiting = match (t.verdicts.get("ci").is_some_and(|v| v != "pass"), t.verdicts.get(LOFT_CI).is_some_and(|v| v != "pass")) {
            (true, false) => format!(" {name} waits for its CI: Loft closes it when the CI is green."),
            (false, _) => format!(" {name} waits for its CI run: Loft closes it when the CI run is green."),
            (true, true) => format!(" {name} waits for its CI run and its CI on GitHub: Loft closes it when both are green."),
        };
        let followed = follow_cis_or(state, &d, &waiting).await;
        return Ok(format!("{posted}{followed}"));
    }
    let closed = finish(state, &d, n).await?;
    Ok(format!("{posted}{closed}"))
}

/// The wake that sends ticket `t` back to the Dev for Change round `rounds`, asked for by `who` (its reviewers,
/// and the CI) with `notes`, the round's one list. It names the ticket and the commits it judged, so it stands on its own after a
/// cleared context.
fn changes_brief(state: &AppState, d: &Delivery, t: &DeliveryTicket, rounds: u32, who: &str, notes: &str) -> String {
    let limit = max_rounds(state, &d);
    let commits = t.commits.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ");
    let runner = suite_runner(d, has_loft_ci(t));
    format!(
        "[Loft Delivery: {about}] This is not a message from the user. {who} asked for changes on ticket {ticket} (round {rounds} of {limit}), submitted as {commits}:\n\n{notes}\n\n\
         Fix it on the {bname} `{branch}` with new commits, each ending with `{refs}`. {push} Then call `mcp__loft__submit_ticket` again with {arg} and all the ticket's commits, oldest first{map}.\n{suite}{no_wait}{own}",
        own = own_rules("build and check the work", &ticket_arg(d, t)),
        no_wait = no_ci_wait(d, "submit"),
        push = one_push(state, d, Some(t), runner),
        suite = if has_loft_ci(t) { format!("{}- {SKIPS}\n", no_whole_suite(runner)) } else { no_whole_suite(runner) },
        map = if t.proofs.is_empty() { "" } else { ". Your criterion → test map stands: give `map` again, whole, only to change it (a test added or renamed)" },
        about = subject(d),
        bname = branch_name(d),
        ticket = if d.local { ticket_ref(d, t) } else { format!("#{} \"{}\"", t.number, t.title) },
        refs = refs(d, t),
        arg = ticket_arg(d, t),
        branch = d.branch,
    )
}

/// Labels `d`'s ticket #n `in-progress`: it's being built, so no other Loft's Start hands it out.
async fn label_in_progress(state: &AppState, d: &Delivery, n: i64) -> Result<(), String> {
    crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/issues/{n}/labels", d.repo), Some(json!({ "labels": ["in-progress"] })))
        .await
        .map(|_| ())
        .map_err(|e| format!("Couldn't label #{n} `in-progress`: {e}"))
}

/// Adds label `name` to issue or PR #n, creating it on the repo first if it's missing.
async fn label_issue(state: &AppState, slug: &str, n: i64, name: &str) -> Result<(), String> {
    let (color, about) = match name {
        "qa-passed" => ("0e8a16", "QA passed a ticket"),
        "security:passed" => ("1d76db", "Security passed a ticket"),
        "code-review:passed" => ("5319e7", "The Code reviewer passed a ticket"),
        "design:passed" => ("c5def5", "The Designer passed a UI ticket"),
        "changes-requested" => ("d93f0b", "A reviewer asked for changes"),
        _ => ("b60205", "Stuck: needs the user"),
    };
    crate::planning::ensure_label(state, slug, name, color, about).await?;
    crate::github::request(state, reqwest::Method::POST, &format!("/repos/{slug}/issues/{n}/labels"), Some(json!({ "labels": [name] })))
        .await
        .map(|_| ())
        .map_err(|e| format!("couldn't label #{n} `{name}`: {e}"))
}

/// After the last changes round on ticket `t` (or, with None, on the final Code Review): the ticket (or the
/// spec PR) gets `needs-human`, and the ticket's (or the spec's) Loft issue is blocked, which puts it in
/// Needs you and sends a push. Empty, or a note when GitHub refused the label.
async fn needs_human(state: &AppState, d: &Delivery, t: Option<&DeliveryTicket>, rounds: u32, notes: &str) -> String {
    let what = match t {
        Some(t) => tag(d, t),
        None => final_tag(d),
    };
    let blocked = |mut x: crate::db::Task| {
        x.error = format!("{rounds} rounds of changes on {what}: it needs you. Last notes: {}", notes.lines().next().unwrap_or(""));
        crate::tasks::set_status(state, &mut x, "blocked", "loft", None);
    };
    if d.local {
        let id = t.map_or(d.spec_id.as_str(), |t| t.id.as_str());
        if let Ok(Some(x)) = state.db.get_task(id) {
            blocked(x);
        }
        return String::new();
    }
    let (labelled, issue) = match t {
        Some(t) => (t.number, t.number),
        None => (d.pr.unwrap_or(d.spec), d.spec),
    };
    let labelled = label_issue(state, &d.repo, labelled, "needs-human").await.err().map(|e| format!(" (and {e})")).unwrap_or_default();
    if let Some(x) = issue_here(state, d, issue).await {
        blocked(x);
    }
    labelled
}

/// The Loft issue of issue #n on `d`'s repo. Not mirrored yet, it's brought in now, so it reaches Needs you without
/// waiting for the next poll.
async fn issue_here(state: &AppState, d: &Delivery, n: i64) -> Option<crate::db::Task> {
    if let Some(x) = state.db.task_of_issue(&d.repo, n).ok().flatten() {
        return Some(x);
    }
    let i = crate::github::get(state, &format!("/repos/{}/issues/{n}", d.repo)).await.ok()?;
    crate::mirror::bring_in(state, d.project.trim(), &d.repo, &i).map(|(x, _)| x)
}

/// Every reviewer passed ticket #n: closes it on GitHub and starts the next one. A failed close is kept as
/// "closing" and retried on the mirror's next poll. The lines for the reply.
async fn finish(state: &AppState, d: &Delivery, n: i64) -> Result<String, String> {
    let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
    if d.local {
        // A plan kept in Loft: its Loft issue is marked done, with the commits. A standalone ticket's is its
        // Delivery's own, done when Merge merges it.
        let by = state.db.get_agent(builder_id(d, t)).ok().flatten();
        if let Ok(Some(mut x)) = state.db.get_task(&t.id) {
            let shas = t.commits.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ");
            let author = by.as_ref().map_or("loft", |a| a.id.as_str());
            let done = if d.standalone { "Passed its reviews" } else { "Done" };
            crate::tasks::log(state, &x, author, "comment", &format!("{done} in {shas}, on the {} `{}`.", branch_name(d), d.branch), json!({}));
            if !d.standalone {
                crate::tasks::set_status(state, &mut x, "done", author, Some("Closed by Loft: its reviewers passed it"));
            }
        }
        let d = update(state, &d.repo, d.spec, |d| {
            if let Some(t) = d.ticket_mut(n) {
                t.state = "closed".into();
            }
            if d.current == Some(n) {
                d.current = None;
            }
        })
        .ok_or("The Delivery record couldn't be saved.")?;
        sweep_ended(state, &d, n);
        let after = crate::planning::after_tickets(state, &d).await.unwrap_or_default().unwrap_or_default();
        if d.standalone {
            return Ok(format!("\n{} passed its reviews.{after}", tag(&d, t)));
        }
        let next = advance(state, &d.repo, d.spec).await;
        tell_closed(state, &d.repo, d.spec, n);
        return Ok(format!("\n{} is done.{after}{next}", tag(&d, t)));
    }
    if d.standalone {
        // Its PR closes it when it merges: Loft doesn't close it now.
        let d = update(state, &d.repo, d.spec, |d| {
            if let Some(t) = d.ticket_mut(n) {
                t.state = "closed".into();
            }
            if d.current == Some(n) {
                d.current = None;
            }
        })
        .ok_or("The Delivery record couldn't be saved.")?;
        sweep_ended(state, &d, n);
        unlabel_changes(state, &d, n).await;
        let after = crate::planning::after_tickets(state, &d).await.unwrap_or_else(|e| Some(format!("\nBut {e}: Loft tries again on its next poll.")));
        let pr = d.pr.map(|pr| format!(" PR #{pr}")).unwrap_or_default();
        return Ok(format!("\n#{n} passed its reviews. It stays open until its{pr} merges.{}", after.unwrap_or_default()));
    }
    let by = state.db.get_agent(builder_id(d, t)).ok().flatten().ok_or("The agent that built the ticket is gone.")?;
    update(state, &d.repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            t.state = "closing".into();
        }
    });
    let closed = match crate::planning::close_ticket(state, &d.project, &by, &d.repo, n, &t.commits).await {
        Ok(line) => line,
        // Closed by an earlier try whose answer was lost, or by hand.
        Err(e) if e.contains("is already closed") => {
            ticket_closed(state, &d.repo, n);
            // An earlier try's close went through before it could take `in-progress` off.
            let _ = unlabel_issue(state, &d.repo, n, "in-progress").await;
            format!("#{n} was already closed.")
        }
        Err(e) => return Ok(format!("\n#{n} passed, but {e}")),
    };
    unlabel_changes(state, d, n).await;
    let next = advance(state, &d.repo, d.spec).await;
    tell_closed(state, &d.repo, d.spec, n);
    Ok(format!("\n{closed}{next}"))
}

/// Ticket #n closed: the Lead is woken with what closed and what's still open, unless `advance` just woke it
/// with tickets to hand out (it does when a Dev is free). The caller holds the repo's publish lock.
fn tell_closed(state: &AppState, repo: &str, spec: i64, n: i64) {
    let Some(d) = state.db.get_delivery(repo, spec).ok().flatten() else { return };
    let Some(lead) = lead_of(state, &d) else { return };
    if d.state != "running" {
        return;
    }
    // `advance` wakes the Lead with the ready tickets when a Dev is free to take them.
    let ready = ready_tickets(state, &d);
    let agents = state.db.list_agents().unwrap_or_default();
    if !ready.is_empty() && agents.iter().any(|a| is_team_dev(&agents, &d, a) && free(&d, &a.id)) {
        return;
    }
    let ready = match by_priority(state, &d, ready).iter().map(|t| tag(&d, t)).collect::<Vec<_>>() {
        r if r.is_empty() => "Nothing is ready to hand out yet.".to_string(),
        r => format!("Ready, but every Dev is busy: {}.", r.join(", ")),
    };
    let open: Vec<String> = d.tickets.iter().filter(|t| t.state != "closed").map(|t| tag(&d, t)).collect();
    let open = if open.is_empty() { "none".to_string() } else { open.join(", ") };
    let closed = d.ticket(n).map_or_else(|| format!("#{n}"), |t| tag(&d, t));
    wake_lead(state, &d, &lead, &format!("{closed} closed. Still open: {open}. {ready}"));
}

/// Ticket #n passed: the PR no longer waits for changes on it, so `changes-requested` comes off, unless another
/// ticket still owes changes (back with its Dev, or being fixed after a round).
async fn unlabel_changes(state: &AppState, d: &Delivery, n: i64) {
    let owed = d.tickets.iter().any(|t| t.number != n && (t.state == "changes" || t.state == "started" && t.rounds > 0));
    if let Some(pr) = d.pr.filter(|_| !owed) {
        let _ = crate::github::request(state, reqwest::Method::DELETE, &format!("/repos/{}/issues/{pr}/labels/changes-requested", d.repo), None).await;
    }
}

/// How often Loft reads the CI of the tickets waiting for it.
const CI_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// How long, in minutes, a commit with no check at all waits for one when the repo has workflows: a workflow's
/// checks show up seconds after a push, so none after this means none runs on the branch. The project's CI grace,
/// 10 minutes unless it says otherwise; a submitted commit that never reaches the branch waits as long.
fn ci_grace(state: &AppState, d: &Delivery) -> i64 {
    crate::project_settings::ci_grace_minutes(state, &d.project)
}

/// How long, in minutes, a CI job may sit queued with none running before the Delivery stalls: GitHub starts a job
/// within seconds when a runner is free, so this long means none will (no minutes left, no runner with its labels).
const CI_QUEUE_MINUTES: i64 = 30;

/// The last lines of a failed job's log a changes round carries; the whole log is at the check's link.
const LOG_LINES: usize = 300;

/// How often Loft reads the Actions minutes of a Delivery's branch.
const ACTIONS_EVERY: std::time::Duration = std::time::Duration::from_secs(300);

/// Whether `since` (RFC 3339, or nothing) is more than `grace` minutes ago.
fn past_grace(since: &str, grace: i64) -> bool {
    chrono::DateTime::parse_from_rfc3339(since).map_or(true, |t| chrono::Utc::now().signed_duration_since(t) > chrono::Duration::minutes(grace))
}

/// The latest `submitted_at` of `tickets` (RFC 3339 sorts as text), or nothing.
fn newest_submit<'a>(tickets: &[&'a DeliveryTicket]) -> &'a str {
    tickets.iter().map(|t| t.submitted_at.as_str()).max().unwrap_or_default()
}

/// Whether ticket `t` is submitted and waits for its CI.
pub(crate) fn waits_for_ci(t: &DeliveryTicket) -> bool {
    t.state == "review" && t.verdicts.get("ci").is_some_and(|v| v == "pending")
}

/// The verdict of a ticket's CI run, in a project with Loft CI, beside its reviewers' and its CI on GitHub's ("ci").
pub(crate) const LOFT_CI: &str = "loft_ci";

/// How many lines of the log of each command that failed a CI run go in its Change round.
const LOFT_CI_LOG_LINES: usize = 100;

/// Whether verdict `r` is a CI's rather than a reviewer's: the CI on GitHub's, or the CI run's.
fn is_ci(r: &str) -> bool {
    r == "ci" || r == LOFT_CI
}

/// Whether ticket `t` is submitted and waits for its CI run (Loft CI).
pub(crate) fn waits_for_loft_ci(t: &DeliveryTicket) -> bool {
    t.state == "review" && t.verdicts.get(LOFT_CI).is_some_and(|v| v == "pending")
}

/// Whether ticket `t` is waiting for CI: its reviewers all passed it, so only its CI (on GitHub, its CI run, or both)
/// is left and no agent works on it.
pub(crate) fn waiting_for_ci(t: &DeliveryTicket) -> bool {
    (waits_for_ci(t) || waits_for_loft_ci(t)) && t.verdicts.iter().all(|(r, v)| is_ci(r) || v == "pass")
}

/// Whether ticket `t` is waiting for Loft CI: only its CI run is left.
pub(crate) fn waiting_for_loft_ci(t: &DeliveryTicket) -> bool {
    waiting_for_ci(t) && waits_for_loft_ci(t) && !waits_for_ci(t)
}

/// What ticket `t` still waits on before it closes, for a reply: "its reviewers", "its CI on GitHub" or "its CI run".
fn still_waits(t: &DeliveryTicket) -> &'static str {
    if t.verdicts.iter().any(|(r, v)| !is_ci(r) && v != "pass") {
        "its reviewers"
    } else if waits_for_ci(t) {
        "its CI on GitHub"
    } else {
        "its CI run"
    }
}

/// When ticket `t` started waiting for CI, or None when it isn't. A ticket saved before Loft kept the time
/// gives its submit.
fn ci_since(t: &DeliveryTicket) -> Option<&str> {
    waiting_for_ci(t).then(|| if t.ci_since.is_empty() { t.submitted_at.as_str() } else { t.ci_since.as_str() })
}

/// When the Delivery's earliest ticket waiting for CI started waiting, or None when none is: the elapsed time on
/// its card, for a spec and a standalone ticket alike. While that CI sits queued, since when it does.
fn delivery_ci_since(d: &Delivery) -> Option<&str> {
    if let Some(since) = ci_queued(d) {
        return Some(since);
    }
    if follows_ready_ci(d) {
        return Some(d.final_ci_since.as_str()).filter(|s| !s.is_empty());
    }
    d.tickets.iter().filter_map(ci_since).filter_map(|s| chrono::DateTime::parse_from_rfc3339(s).ok().map(|at| (at, s))).min().map(|(_, s)| s)
}

/// Since when the CI Loft follows for `d` (its tickets', or its ready PR's) has sat queued with no job running, or
/// None when it doesn't, or Loft follows none.
fn ci_queued(d: &Delivery) -> Option<&str> {
    let follows = follows_ready_ci(d) || d.state == "running" && d.tickets.iter().any(waits_for_ci);
    Some(d.ci_queued_since.as_str()).filter(|s| follows && !s.is_empty())
}

/// The page of the Delivery's CI checks on GitHub: its PR's Checks tab (the spec PR, or a standalone
/// ticket's PR). None for a plan kept in Loft, or before the PR is open.
pub(crate) fn checks_url(d: &Delivery) -> Option<String> {
    d.pr.filter(|_| !d.local).map(|pr| format!("https://github.com/{}/pull/{pr}/checks", d.repo))
}

/// What the checks of a commit say.
enum Ci {
    /// Some still run, or none showed up yet.
    Running,
    /// Some jobs are queued and none runs: since when (RFC 3339) as GitHub tells it, the later of when they queued and
    /// when the last check finished. None when GitHub gave no time.
    Queued(Option<String>),
    Green,
    /// The repo has no CI, or none runs on the branch.
    Absent,
    /// The repo has active workflows, but no check showed up on the commit within the CI grace: a workflow's
    /// `paths` filter can skip a commit, so it passes, and Loft says so on the PR and the card.
    NoneRan,
    /// The failed check runs and commit statuses, and the tails of the job logs already read, by check run id: the
    /// changes round reuses them rather than downloading them again. Then the runner's step each job already found to
    /// have failed setting up its runner failed in, by check run id (see [`all_infra`]).
    Red(Vec<Value>, Vec<Value>, std::collections::BTreeMap<i64, String>, std::collections::BTreeMap<i64, String>),
    /// A Billing block: GitHub refused to run the jobs (the owner's payments failed, or its spending limit was
    /// reached). The failed check runs.
    Billing(Vec<Value>),
    /// Failed for GitHub's infrastructure, not the code: each failed check run was cancelled with no newer run on the
    /// commit, didn't start (`startup_failure`), went `stale`, or is a job that failed setting up its runner or with no
    /// log. The failed check runs, and the runner's step each one that failed setting it up failed in, by check run id.
    Infra(Vec<Value>, std::collections::BTreeMap<i64, String>),
}

/// Follows the CI of `d`'s tickets that wait for it, on the newest commit of its branch on GitHub. For the
/// waiting tickets that commit includes, a green CI (or none at all) is their pass, and a red one is a
/// changes round with the failure's log for the oldest open ticket it includes. The caller holds the
/// repo's publish lock. The lines for the reply, empty when nothing changed.
async fn follow_ci(state: &AppState, d: &Delivery) -> Result<String, String> {
    let waiting: Vec<&DeliveryTicket> = d.tickets.iter().filter(|t| waits_for_ci(t)).collect();
    if d.local || waiting.is_empty() {
        return Ok(String::new());
    }
    let err = |e: anyhow::Error| e.to_string();
    let head = branch_head(state, d).await?;
    let seen = head_seen(state, d, &head)?;
    // The CI first: which tickets the commit includes only matters once it's done.
    // The oldest submit (#20): a newer submit never delays a ticket that waited longer; each ticket's own grace is
    // counted below when no check ran.
    let since = waiting.iter().map(|t| t.submitted_at.as_str()).min().unwrap_or_default();
    let grace = ci_grace(state, d);
    let ci = rerun_pending(d, ci_of(state, &d.repo, &head, since, grace).await.map_err(err)?, grace);
    // Queued with no runner taking it: the card says so, and past `CI_QUEUE_MINUTES` the Delivery stalls for the user.
    if let Some(stuck) = queue_clock(state, d, &ci)? {
        return Ok(ci_queued_stall(state, d, &stuck, waiting.iter().map(|t| t.number).collect()));
    }
    if matches!(ci, Ci::Running | Ci::Queued(_)) {
        return Ok(String::new());
    }
    // A Billing block isn't the code's fault: the whole Delivery stalls for the user, with no round for the Dev.
    if let Ci::Billing(runs) = &ci {
        return billing_block(state, d, runs, waiting.iter().map(|t| t.number).collect()).await;
    }
    // Nor is GitHub's infrastructure failing the jobs: Loft re-runs them once, and stalls if they fail so again.
    if let Ci::Infra(runs, steps) = &ci {
        return infra_failed(state, d, runs, steps, &head, waiting.iter().map(|t| t.number).collect()).await;
    }
    // Green only on Loft's re-run: an instability, whatever the tickets did meanwhile, or an infrastructure failure gone.
    let flaky = if matches!(ci, Ci::Green) { reran_passed(state, d, &head, waiting.iter().map(|t| t.number).collect())? } else { String::new() };
    // The tickets still open that the commit includes, oldest first.
    let mut included = vec![];
    for t in d.tickets.iter().filter(|t| matches!(t.state.as_str(), "started" | "review" | "changes" | "needs_human")) {
        let Some(last) = t.commits.last() else { continue };
        if includes(state, &d.repo, &head, last).await.map_err(err)? {
            included.push(t);
        }
    }
    let ready: Vec<&DeliveryTicket> = included.iter().copied().filter(|t| waits_for_ci(t)).collect();
    // Submitted a while ago and still not on the branch (rebased away, say): its CI will never show up.
    let lost: Vec<&DeliveryTicket> = d.tickets.iter().filter(|t| waits_for_ci(t) && !ready.iter().any(|r| r.number == t.number) && past_grace(&t.submitted_at, grace)).collect();
    if !lost.is_empty() {
        let names = list_of(&lost.iter().map(|t| format!("{} (`{}`)", tag(d, t), t.commits.last().map_or("", |c| short(c)))).collect::<Vec<_>>());
        stall(state, d, "ci_missing", lost.iter().map(|t| t.number).collect(), None, None);
        return Ok(format!("{flaky}\nThe {} `{}` doesn't have the commits of {names}, so Loft can't follow their CI: the Delivery stalled.", branch_name(d), d.branch));
    }
    if ready.is_empty() {
        return Ok(flaky);
    }
    match ci {
        Ci::Running | Ci::Queued(_) | Ci::Billing(_) | Ci::Infra(..) => Ok(String::new()),
        ci @ (Ci::Green | Ci::Absent | Ci::NoneRan) => {
            let why = match ci {
                Ci::Green => format!("its CI is green on `{}`", short(&head)),
                Ci::NoneRan => format!("no CI ran on `{}`, though the repo has workflows", short(&head)),
                _ => "the repo runs no CI on its branch".to_string(),
            };
            let mut numbers: Vec<i64> = ready.iter().map(|t| t.number).collect();
            // No check ran: the head waits the grace from the newest submit it includes, or from when Loft first saw
            // it if later, so a head pushed seconds ago (its ticket not submitted yet) never passes on an older ticket's grace.
            if matches!(ci, Ci::NoneRan) && !past_grace(newest_submit(&ready).max(&seen), grace) {
                numbers.clear();
            }
            // Said before they pass: passing can close them and end the Delivery.
            let mut out = if matches!(ci, Ci::NoneRan) && !numbers.is_empty() { no_ci_ran(state, d, &numbers, &head, grace, false).await? } else { flaky };
            for n in numbers {
                out += &ci_passed(state, &d.repo, d.spec, n, &why).await?;
            }
            Ok(out)
        }
        Ci::Red(runs, statuses, logs, steps) => {
            // A ticket whose CI already passed on an earlier commit isn't what broke it.
            match included.iter().find(|t| t.verdicts.get("ci").is_none_or(|v| v != "pass")) {
                Some(t) if waits_for_ci(t) => {
                    // A flaky test isn't worth a round: the failed jobs run once more first.
                    if let Some(out) = rerun_once(state, d, &runs, &statuses, &steps, &head).await? {
                        return Ok(out);
                    }
                    let (names, log) = failure_of(state, &d.repo, &runs, &statuses, &logs).await;
                    ci_failed(state, d, t, &head, &names, &failed_again(d, &head, &runs, log)).await
                }
                // Being fixed, waiting for its fix, or waiting for the user: its next commit runs the CI again.
                _ => Ok(String::new()),
            }
        }
    }
}

/// When Loft first saw `head` as `d`'s branch head: now, the first time; kept on `d` across polls.
fn head_seen(state: &AppState, d: &Delivery, head: &str) -> Result<String, String> {
    if d.ci_head == head && !d.ci_head_seen.is_empty() {
        return Ok(d.ci_head_seen.clone());
    }
    let now = crate::db::now();
    update(state, &d.repo, d.spec, |d| (d.ci_head, d.ci_head_seen) = (head.to_string(), now.clone())).ok_or("The Delivery record couldn't be saved.")?;
    Ok(now)
}

/// [`follow_ci`] for a reply: its lines, or `waiting` when nothing changed. A GitHub error is logged and counts
/// as nothing: the poller tries again.
async fn follow_ci_or(state: &AppState, d: &Delivery, waiting: &str) -> String {
    let followed = follow_ci(state, d).await.unwrap_or_else(|e| {
        tracing::warn!("delivery {}#{}: CI: {e}", d.repo, d.spec);
        String::new()
    });
    if followed.is_empty() { waiting.to_string() } else { followed }
}

/// Whether commit `sha` (full or short) is `head` or one of its ancestors.
async fn includes(state: &AppState, repo: &str, head: &str, sha: &str) -> anyhow::Result<bool> {
    let sha = sha.to_ascii_lowercase();
    if head.starts_with(&sha) {
        return Ok(true);
    }
    match crate::github::get(state, &format!("/repos/{repo}/compare/{sha}...{head}")).await {
        Ok(v) => Ok(matches!(v["status"].as_str(), Some("ahead" | "identical"))),
        // A commit GitHub doesn't have isn't on the branch.
        Err(e) if crate::github::is_gone(&e) => Ok(false),
        Err(e) => Err(e),
    }
}

/// The checks on commit `sha` of `repo`: its check runs and commit statuses. With none at all, a repo
/// with active workflows waits for them until `grace` minutes after `since`, the ticket's submit.
async fn ci_of(state: &AppState, repo: &str, sha: &str, since: &str, grace: i64) -> anyhow::Result<Ci> {
    use crate::prs::Check;
    let (runs, statuses) = crate::prs::commit_checks(state, repo, sha).await;
    let (runs, mut statuses) = (runs?, statuses?);
    // Loft CI's own status is only for people to see: never a check to wait for, whoever wrote it.
    statuses.retain(|s| s["context"] != crate::loft_ci::STATUS_CONTEXT);
    // A job cancelled because a newer run took its place on the same commit isn't a result: the newer one is.
    let Some(runs) = without_superseded(state, repo, sha, runs).await? else { return Ok(Ci::Running) };
    if runs.is_empty() && statuses.is_empty() {
        let workflows = match crate::github::get(state, &format!("/repos/{repo}/actions/workflows")).await {
            Ok(v) => v,
            Err(e) if crate::github::is_gone(&e) => Value::Null,
            Err(e) => return Err(e),
        };
        let active = workflows["workflows"].as_array().is_some_and(|w| w.iter().any(|w| w["state"] == "active"));
        return Ok(match (active, past_grace(since, grace)) {
            (true, false) => Ci::Running,
            (true, true) => Ci::NoneRan,
            (false, _) => Ci::Absent,
        });
    }
    if runs.iter().any(|c| Check::of_run(c) == Check::Pending) || statuses.iter().any(|s| Check::of_status(s) == Check::Pending) {
        return Ok(queued(&runs, &statuses));
    }
    let failed_runs: Vec<Value> = runs.into_iter().filter(|c| Check::of_run(c) == Check::Failed).collect();
    let failed_statuses: Vec<Value> = statuses.into_iter().filter(|s| Check::of_status(s) == Check::Failed).collect();
    if failed_runs.is_empty() && failed_statuses.is_empty() {
        return Ok(Ci::Green);
    }
    if billing_blocked(state, repo, &failed_runs).await? {
        return Ok(Ci::Billing(failed_runs));
    }
    let (mut logs, mut steps) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
    if failed_statuses.is_empty() && all_infra(state, repo, &failed_runs, &mut logs, &mut steps).await? {
        return Ok(Ci::Infra(failed_runs, steps));
    }
    Ok(Ci::Red(failed_runs, failed_statuses, logs, steps))
}

/// What the runs that marking the PR ready starts say of a ready commit pushed on the draft (see [`ready_run`]).
#[derive(PartialEq)]
enum ReadyRun {
    /// None of its workflows has a run on the commit: not started yet, or their `paths` filters skip the PR.
    Missing,
    /// A workflow has only the run the push started, on the draft.
    OnDraft,
    Running,
    Done,
}

/// How many times Loft looks at GitHub for the push of the ready commit before it marks the PR ready, and how long it
/// waits between two looks: about 10 seconds, as the caller holds the repo's publish lock.
pub(crate) const PUSH_LOOKS: usize = 10;
const PUSH_LOOK_EVERY: std::time::Duration = if cfg!(test) { std::time::Duration::from_millis(10) } else { std::time::Duration::from_secs(1) };

/// Waits for GitHub to take the push of `ready`'s commit into the draft PR #`pr`, before Loft marks it ready: GitHub
/// moves the PR's head, and starts the push's runs, a moment after the branch moves. Marked ready before the head moves,
/// the `ready_for_review` run would be on the old head; before the push's run starts, that run, whose event still says
/// draft, would be the newer one and cancel the real one. An error when the head doesn't move in time: a later try goes
/// on from the same commit. A run that doesn't show up (a `paths` filter skips the PR) holds nothing.
pub(crate) async fn push_taken(state: &AppState, repo: &str, pr: i64, ready: &crate::db::ReadyRuns) -> Result<(), String> {
    let mut moved = false;
    for look in 0..PUSH_LOOKS {
        if look > 0 {
            tokio::time::sleep(PUSH_LOOK_EVERY).await;
        }
        if !moved {
            let p = crate::github::get(state, &format!("/repos/{repo}/pulls/{pr}")).await.map_err(|e| e.to_string())?;
            moved = p["head"]["sha"] == ready.head.as_str();
        }
        if moved {
            match pushes_run(state, repo, ready).await {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(e) => tracing::info!("{repo}#{pr}: couldn't read the runs of `{}`: {e}", short(&ready.head)),
            }
        }
    }
    if moved { Ok(()) } else { Err(format!("GitHub hasn't moved it to the pushed commit `{}` yet", short(&ready.head))) }
}

/// Whether each of `ready`'s workflows that its push starts too has a run on its commit.
async fn pushes_run(state: &AppState, repo: &str, ready: &crate::db::ReadyRuns) -> anyhow::Result<bool> {
    if ready.workflows.values().all(|want| *want < 2) {
        return Ok(true);
    }
    let runs = runs_on_ready(state, repo, ready).await?;
    Ok(ready.workflows.iter().filter(|(_, want)| **want > 1).all(|(path, _)| runs.iter().any(|r| of_workflow(r, path))))
}

/// The `pull_request` workflow runs GitHub lists on `ready`'s commit.
async fn runs_on_ready(state: &AppState, repo: &str, ready: &crate::db::ReadyRuns) -> anyhow::Result<Vec<Value>> {
    let listed = match crate::github::get(state, &format!("/repos/{repo}/actions/runs?head_sha={}&per_page=100", ready.head)).await {
        Ok(v) => v["workflow_runs"].as_array().cloned().unwrap_or_default(),
        Err(e) if crate::github::is_gone(&e) => vec![],
        Err(e) => return Err(e),
    };
    Ok(listed.into_iter().filter(|r| r["event"] == "pull_request" && r["head_sha"] == ready.head.as_str()).collect())
}

/// Whether workflow run `r` is of the workflow at `path`: a run's path can carry `@ref`.
fn of_workflow(r: &Value, path: &str) -> bool {
    r["path"].as_str().and_then(|p| p.split('@').next()) == Some(path)
}

/// Where the runs of `ready`'s workflows on its commit are. GitHub's API doesn't say which of a workflow's two runs is
/// the draft's, so Loft counts them. A workflow with no run at all beside one that has its own is skipped by its `paths`
/// filter.
async fn ready_run(state: &AppState, repo: &str, ready: &crate::db::ReadyRuns) -> anyhow::Result<ReadyRun> {
    let runs = runs_on_ready(state, repo, ready).await?;
    let mut started = false;
    let mut running = false;
    for (path, want) in &ready.workflows {
        let own: Vec<&Value> = runs.iter().filter(|r| of_workflow(r, path)).collect();
        if own.is_empty() {
            continue;
        }
        if own.len() < *want {
            return Ok(ReadyRun::OnDraft);
        }
        started = true;
        running |= own.iter().any(|r| r["status"] != "completed");
    }
    Ok(match (started, running) {
        (false, _) => ReadyRun::Missing,
        (true, true) => ReadyRun::Running,
        (true, false) => ReadyRun::Done,
    })
}

/// [`ci_of`] the ready PR's head `head`. A ready commit pushed on the draft (`Delivery::ready_runs`) has checks from
/// before the PR was ready, `skipped` for the jobs that skip drafts: they pass nothing until the run that marking the
/// PR ready starts is done too, waited for until `grace` minutes after `since`. Past that, when they're all there is,
/// no CI ran on the ready PR: `NoneRan`, and true.
async fn ready_ci_of(state: &AppState, d: &Delivery, head: &str, since: &str, grace: i64) -> anyhow::Result<(Ci, bool)> {
    let run = match d.ready_runs.as_ref().filter(|r| r.head == head) {
        Some(r) => ready_run(state, &d.repo, r).await?,
        None => ReadyRun::Done,
    };
    if matches!(run, ReadyRun::Missing | ReadyRun::OnDraft) && !past_grace(since, grace) {
        return Ok((Ci::Running, false));
    }
    Ok(match (ci_of(state, &d.repo, head, since, grace).await?, run) {
        // Its jobs may not have check runs yet.
        (Ci::Green | Ci::Absent | Ci::NoneRan, ReadyRun::Running) => (Ci::Running, false),
        (Ci::Green, ReadyRun::OnDraft) => (Ci::NoneRan, true),
        (ci, _) => (ci, false),
    })
}

/// What a commit's pending checks say: `Queued` when some check run is `queued` and nothing runs (no check run
/// `in_progress`, nor another not done, nor a pending commit status), since the later of when those queued (their
/// `started_at`, which GitHub sets as a job queues) and when the last finished check did; `Running` otherwise.
fn queued(runs: &[Value], statuses: &[Value]) -> Ci {
    let waiting: Vec<&Value> = runs.iter().filter(|c| c["status"] != "completed").collect();
    if waiting.is_empty() || waiting.iter().any(|c| c["status"] != "queued") || statuses.iter().any(|s| crate::prs::Check::of_status(s) == crate::prs::Check::Pending) {
        return Ci::Running;
    }
    let at = |c: &Value, key: &str| c[key].as_str().and_then(|x| chrono::DateTime::parse_from_rfc3339(x).ok());
    let queued = waiting.iter().filter_map(|c| at(c, "started_at"));
    let finished = runs.iter().filter(|c| c["status"] == "completed").filter_map(|c| at(c, "completed_at"));
    Ci::Queued(queued.chain(finished).max().map(|t| t.to_rfc3339()))
}

/// Keeps `d`'s queue clock (`Delivery::ci_queued_since`) by its CI `ci`: set while it's queued, to the later of when
/// GitHub says it queued and when it last had one (Resume restarts it), and cleared once it isn't. The time it sits
/// queued since, once that's past `CI_QUEUE_MINUTES`; None before, or when it isn't queued.
fn queue_clock(state: &AppState, d: &Delivery, ci: &Ci) -> Result<Option<String>, String> {
    let Ci::Queued(github) = ci else {
        if !d.ci_queued_since.is_empty() {
            update(state, &d.repo, d.spec, |d| d.ci_queued_since.clear()).ok_or("The Delivery record couldn't be saved.")?;
        }
        return Ok(None);
    };
    let parse = |x: &str| chrono::DateTime::parse_from_rfc3339(x).ok();
    let since = match (parse(&d.ci_queued_since), github.as_deref().and_then(parse)) {
        (Some(kept), Some(github)) => kept.max(github).to_rfc3339(),
        (Some(kept), None) => kept.to_rfc3339(),
        (None, Some(github)) => github.to_rfc3339(),
        (None, None) => crate::db::now(),
    };
    if parse(&since) != parse(&d.ci_queued_since) {
        update(state, &d.repo, d.spec, |d| d.ci_queued_since = since.clone()).ok_or("The Delivery record couldn't be saved.")?;
    }
    Ok(past_grace(&since, CI_QUEUE_MINUTES).then_some(since))
}

/// `d`'s CI has sat queued since `since`, past `CI_QUEUE_MINUTES`, with no job running: no runner will take it (the
/// owner's minutes ran out, say, or no runner has its labels). The whole Delivery stalls for the user, with no round
/// for the Dev. `tickets` are those waiting for that CI. The lines for the reply.
fn ci_queued_stall(state: &AppState, d: &Delivery, since: &str, tickets: Vec<i64>) -> String {
    stall(state, d, "ci_queued", tickets, None, None);
    let what = if follows_ready_ci(d) { format!("the ready {}", final_tag(d)) } else { format!("the {} `{}`", branch_name(d), d.branch) };
    let minutes = chrono::DateTime::parse_from_rfc3339(since).map_or(CI_QUEUE_MINUTES, |t| chrono::Utc::now().signed_duration_since(t).num_minutes());
    format!("\nThe CI of {what} is queued and hasn't started: a job has sat queued for {minutes} minutes with none running, so the Delivery stalled until the user checks GitHub Actions and resumes it.")
}

/// `runs`, the check runs of commit `sha`, without the jobs cancelled because a newer run took their place: a newer
/// check run of the same name in the same workflow run (another workflow's job of that name is no stand-in), or a
/// newer workflow run of the same workflow on that commit. None while such a newer workflow run hasn't finished: its
/// jobs may not have check runs yet.
async fn without_superseded(state: &AppState, repo: &str, sha: &str, runs: Vec<Value>) -> anyhow::Result<Option<Vec<Value>>> {
    let id = |c: &Value| c["id"].as_i64().unwrap_or_default();
    let same_check = |o: &Value, c: &Value| o["name"] == c["name"] && o["app"]["slug"] == c["app"]["slug"] && linked_run(o) == linked_run(c);
    let newer_named = |c: &Value| runs.iter().any(|o| same_check(o, c) && id(o) > id(c));
    let (newer, cancelled): (Vec<&Value>, Vec<&Value>) = runs.iter().filter(|c| c["conclusion"] == "cancelled").partition(|c| newer_named(c));
    let mut gone: Vec<i64> = newer.iter().map(|c| id(c)).collect();
    if !cancelled.is_empty() {
        let listed = match crate::github::get(state, &format!("/repos/{repo}/actions/runs?head_sha={sha}&per_page=100")).await {
            Ok(v) => v["workflow_runs"].as_array().cloned().unwrap_or_default(),
            Err(e) if crate::github::is_gone(&e) => vec![],
            Err(e) => return Err(e),
        };
        for c in cancelled {
            let Some(own) = workflow_run_of(state, repo, c).await.and_then(|r| listed.iter().find(|w| w["id"].as_i64() == Some(r))) else { continue };
            let newer: Vec<&Value> = listed.iter().filter(|w| w["workflow_id"] == own["workflow_id"] && w["id"].as_i64() > own["id"].as_i64()).collect();
            if newer.iter().any(|w| w["status"] != "completed") {
                return Ok(None);
            }
            if !newer.is_empty() {
                gone.push(id(c));
            }
        }
    }
    Ok(Some(runs.into_iter().filter(|c| !gone.contains(&id(c))).collect()))
}

/// The conclusions of a check run GitHub's infrastructure failed: the job didn't run its steps to the end.
const INFRA_CONCLUSIONS: [&str; 3] = ["cancelled", "startup_failure", "stale"];

/// The steps GitHub's runner runs before any of the job's own: a job that failed in one of them failed setting up its
/// runner (a service container's image the registry refused, say), whatever its conclusion and its log say.
const RUNNER_STEPS: [&str; 2] = ["Set up job", "Initialize containers"];

/// The runner's step (one of `RUNNER_STEPS`) Actions job `id` of `repo` failed in, as its `steps` on GitHub say: None
/// when its first failed step is another (an action's `Pre` or `Post` step, or the project's own), or GitHub can't say.
async fn runner_step(state: &AppState, repo: &str, id: i64) -> anyhow::Result<Option<String>> {
    let job = match crate::github::get(state, &format!("/repos/{repo}/actions/jobs/{id}")).await {
        Ok(v) => v,
        Err(e) if crate::github::is_gone(&e) => return Ok(None),
        Err(e) => return Err(e),
    };
    let failed = job["steps"].as_array().and_then(|s| s.iter().find(|s| s["conclusion"] == "failure"));
    Ok(failed.and_then(|s| s["name"].as_str()).filter(|n| RUNNER_STEPS.contains(n)).map(String::from))
}

/// Whether every one of these failed check runs (`without_superseded`'s) failed for GitHub's infrastructure, not
/// the code: an infrastructure conclusion, or an Actions job that failed in a runner's step (that step goes in `steps`,
/// by check run id) or with no log. A failure with a log stops it at once, and its log's tail goes in `logs` for
/// [`failure_of`].
async fn all_infra(state: &AppState, repo: &str, failed_runs: &[Value], logs: &mut std::collections::BTreeMap<i64, String>, steps: &mut std::collections::BTreeMap<i64, String>) -> anyhow::Result<bool> {
    for c in failed_runs {
        if c["conclusion"].as_str().is_some_and(|x| INFRA_CONCLUSIONS.contains(&x)) {
            continue;
        }
        let Some(id) = c["id"].as_i64().filter(|_| c["app"]["slug"] == "github-actions") else { return Ok(false) };
        if let Some(step) = runner_step(state, repo, id).await? {
            steps.insert(id, step);
            continue;
        }
        match crate::github::get_text(state, &format!("/repos/{repo}/actions/jobs/{id}/logs")).await {
            Ok(text) if !text.trim().is_empty() => {
                logs.insert(id, log_tail(&text));
                return Ok(false);
            }
            Ok(_) => {}
            Err(e) if crate::github::is_gone(&e) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(!failed_runs.is_empty())
}

/// What GitHub's annotation on a job it refused for billing says, in lower case: "The job was not started because
/// recent account payments have failed or your spending limit needs to be increased."
const BILLING_MARKS: [&str; 2] = ["payments have failed", "spending limit"];

/// Whether GitHub refused to run any of these failed check runs for billing, as the annotations of those with some say.
async fn billing_blocked(state: &AppState, repo: &str, failed_runs: &[Value]) -> anyhow::Result<bool> {
    for c in failed_runs.iter().filter(|c| c["output"]["annotations_count"].as_i64().unwrap_or(0) > 0) {
        let Some(id) = c["id"].as_i64() else { continue };
        let notes = match crate::github::get(state, &format!("/repos/{repo}/check-runs/{id}/annotations?per_page=50")).await {
            Ok(v) => v,
            Err(e) if crate::github::is_gone(&e) => continue,
            Err(e) => return Err(e),
        };
        let blocked = |a: &Value| a["message"].as_str().map(str::to_lowercase).is_some_and(|m| BILLING_MARKS.iter().any(|x| m.contains(x)));
        if notes.as_array().is_some_and(|a| a.iter().any(blocked)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `ci` as `d` should take it: a Billing block, an infrastructure failure or a red CI whose checks are all the ones Loft
/// asked GitHub to re-run is still running, until the re-run's checks take their place, or for `grace` minutes at most
/// (GitHub didn't re-run them). A red CI's re-run can leave an infrastructure failure: its code job passed, and the old
/// check of the one that failed setting up its runner is still listed.
fn rerun_pending(d: &Delivery, ci: Ci, grace: i64) -> Ci {
    let pending = |rerun_at: &str, checks: &[i64], runs: &[Value]| {
        !rerun_at.is_empty() && !past_grace(rerun_at, grace) && runs.iter().all(|c| c["id"].as_i64().is_some_and(|id| checks.contains(&id)))
    };
    let red_pending = |runs: &[Value]| d.ci_rerun.as_ref().is_some_and(|r| !r.passed && pending(&r.rerun_at, &r.checks, runs));
    match (ci, &d.billing, &d.infra) {
        (Ci::Billing(runs), Some(b), _) if pending(&b.rerun_at, &b.checks, &runs) => Ci::Running,
        (Ci::Infra(runs, _), _, Some(f)) if pending(&f.rerun_at, &f.checks, &runs) => Ci::Running,
        (Ci::Infra(runs, _), _, _) if red_pending(&runs) => Ci::Running,
        (Ci::Red(runs, statuses, ..), _, _) if statuses.is_empty() && red_pending(&runs) => Ci::Running,
        (ci, _, _) => ci,
    }
}

/// The workflow run of check run `c`, an Actions job: from its link, else from GitHub. None for a check that isn't one.
async fn workflow_run_of(state: &AppState, repo: &str, c: &Value) -> Option<i64> {
    let linked = linked_run(c);
    if linked.is_some() {
        return linked;
    }
    let id = c["id"].as_i64()?;
    crate::github::get(state, &format!("/repos/{repo}/actions/jobs/{id}")).await.ok()?["run_id"].as_i64()
}

/// The workflow run in check run `c`'s link, an Actions job's. None for any other check.
fn linked_run(c: &Value) -> Option<i64> {
    c["details_url"].as_str().and_then(run_in_url)
}

/// The workflow run in an Actions job's link `url`. None for any other link.
fn run_in_url(url: &str) -> Option<i64> {
    url.split("/actions/runs/").nth(1).and_then(|r| r.split(['/', '?']).next()).and_then(|r| r.parse().ok())
}

/// The billing page on GitHub of `repo`'s owner: an org's own, or the signed-in account's.
async fn billing_url(state: &AppState, repo: &str) -> String {
    let owner = repo.split('/').next().unwrap_or_default();
    match crate::github::get(state, &format!("/repos/{repo}")).await {
        Ok(v) if v["owner"]["type"] == "Organization" => format!("https://github.com/organizations/{owner}/settings/billing"),
        _ => "https://github.com/settings/billing".to_string(),
    }
}

/// GitHub refused to run `d`'s CI jobs (`failed`) for billing: a Billing block. The whole Delivery stalls, with the
/// owner's billing page for the user and the workflow runs Resume re-runs, and with no round for the Dev: the code
/// isn't at fault. `tickets` are those waiting for that CI. The lines for the reply.
async fn billing_block(state: &AppState, d: &Delivery, failed: &[Value], tickets: Vec<i64>) -> Result<String, String> {
    let checks: Vec<i64> = failed.iter().filter_map(|c| c["id"].as_i64()).collect();
    let mut runs = vec![];
    for c in failed {
        if let Some(r) = workflow_run_of(state, &d.repo, c).await.filter(|r| !runs.contains(r)) {
            runs.push(r);
        }
    }
    let url = billing_url(state, &d.repo).await;
    let block = crate::db::BillingBlock { url: url.clone(), runs, checks, rerun_at: String::new() };
    let d = update(state, &d.repo, d.spec, |d| d.billing = Some(block.clone())).ok_or("The Delivery record couldn't be saved.")?;
    stall(state, &d, "billing", tickets, None, None);
    Ok(format!("\nGitHub refused to run the CI jobs of the {} for billing (a failed payment or the spending limit): the Delivery stalled until the user fixes it ({url}) and resumes it.", if follows_ready_ci(&d) { final_tag(&d) } else { format!("{} `{}`", branch_name(&d), d.branch) }))
}

/// Asks GitHub to re-run the failed jobs of workflow runs `runs`, or the whole run when it has none to re-run (one
/// that never started). Each run is asked, even after a refusal; the refusals, as GitHub worded them.
async fn rerun_failed(state: &AppState, repo: &str, runs: &[i64]) -> Result<(), String> {
    let mut refused = vec![];
    for r in runs {
        let failed = crate::github::request(state, reqwest::Method::POST, &format!("/repos/{repo}/actions/runs/{r}/rerun-failed-jobs"), None).await;
        if let Err(e) = failed
            && let Err(whole) = crate::github::request(state, reqwest::Method::POST, &format!("/repos/{repo}/actions/runs/{r}/rerun"), None).await
        {
            refused.push(format!("GitHub refused to re-run the failed jobs of workflow run {r}: {e}; and the whole run: {whole}"));
        }
    }
    if refused.is_empty() { Ok(()) } else { Err(refused.join("; ")) }
}

/// GitHub's infrastructure failed `d`'s CI jobs (`failed`, those that failed setting up the runner with its step in
/// `steps`) on commit `head`, not the code: no round for the Dev. The first time on that commit Loft asks GitHub to
/// re-run them; failed so again (or not re-run), the whole Delivery stalls for the user. `tickets` are those waiting for
/// that CI. The lines for the reply.
async fn infra_failed(state: &AppState, d: &Delivery, failed: &[Value], steps: &std::collections::BTreeMap<i64, String>, head: &str, tickets: Vec<i64>) -> Result<String, String> {
    let checks: Vec<i64> = failed.iter().filter_map(|c| c["id"].as_i64()).collect();
    let mut runs = vec![];
    for c in failed {
        if let Some(r) = workflow_run_of(state, &d.repo, c).await.filter(|r| !runs.contains(r)) {
            runs.push(r);
        }
    }
    let what = if follows_ready_ci(d) { format!("the ready {}", final_tag(d)) } else { format!("the {} `{}`", branch_name(d), d.branch) };
    let why = |c: &Value| match c["id"].as_i64().and_then(|id| steps.get(&id)) {
        Some(step) => format!("failed in `{step}`"),
        None => c["conclusion"].as_str().unwrap_or("failed").to_string(),
    };
    let names = list_of(&failed.iter().map(|c| format!("`{}` ({})", c["name"].as_str().unwrap_or("a check"), why(c))).collect::<Vec<_>>());
    let mut jobs = failed_jobs(failed);
    for (c, j) in failed.iter().zip(jobs.iter_mut()) {
        j.runner_step = c["id"].as_i64().and_then(|id| steps.get(&id)).cloned().unwrap_or_default();
    }
    // A commit gets one re-run: an earlier infrastructure failure's, or a red CI's (#699) whose jobs now fail so.
    let again = d.infra.as_ref().is_some_and(|f| f.head == head && !f.rerun_at.is_empty()) || d.ci_rerun.as_ref().is_some_and(|r| r.head == head);
    let mut refused = String::new();
    if !again && !runs.is_empty() {
        match rerun_failed(state, &d.repo, &runs).await {
            Ok(()) => {
                let failure = crate::db::InfraFailure { head: head.into(), runs, checks, rerun_at: crate::db::now(), jobs, passed: false };
                update(state, &d.repo, d.spec, |d| d.infra = Some(failure.clone())).ok_or("The Delivery record couldn't be saved.")?;
                return Ok(format!("\nThe CI of {what} failed for GitHub's infrastructure, not the code ({names}) on `{}`: Loft asked GitHub to re-run it once.", short(head)));
            }
            Err(e) => refused = format!(" ({e})"),
        }
    }
    let failure = crate::db::InfraFailure { head: head.into(), runs, checks, rerun_at: String::new(), jobs, passed: false };
    // The red CI's re-run of those jobs didn't pass: a pass after Resume lists them with the Infrastructure failures, and
    // never again as that re-run's.
    let failed_again = |j: &crate::db::FlakyJob| failed.iter().any(|c| c["name"].as_str() == Some(j.name.as_str()) && linked_run(c).is_some_and(|r| run_in_url(&j.url) == Some(r)));
    let d = update(state, &d.repo, d.spec, |d| {
        d.infra = Some(failure.clone());
        if let Some(r) = d.ci_rerun.as_mut().filter(|r| r.head == head && !r.passed) {
            r.jobs.retain(|j| !failed_again(j));
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    stall(state, &d, "infra", tickets, None, None);
    let why = if again { "again after Loft re-ran it" } else if refused.is_empty() { "and Loft can't re-run it" } else { "and Loft couldn't re-run it" };
    Ok(format!("\nThe CI of {what} failed for GitHub's infrastructure ({names}) on `{}` {why}{refused}: the Delivery stalled until the user resumes it.", short(head)))
}

/// `d`'s CI is red on commit `head` (failed check runs `failed`, commit statuses `statuses`), and a Change round would
/// open for it: the first time on that commit, Loft asks GitHub to re-run the failed jobs once, and no round opens while
/// they run (see [`rerun_pending`]). The lines for the reply then; None when the round opens now: the commit had its
/// re-run already (this one, or an infrastructure failure's), a failure isn't an Actions job (a commit status, another
/// app's check), or GitHub refused to re-run it. Each failed job keeps the runner's step it failed in, when it failed
/// setting up its runner (from `steps`, else from GitHub), so a pass never marks that one flaky.
async fn rerun_once(state: &AppState, d: &Delivery, failed: &[Value], statuses: &[Value], steps: &std::collections::BTreeMap<i64, String>, head: &str) -> Result<Option<String>, String> {
    let had = d.ci_rerun.as_ref().is_some_and(|r| r.head == head) || d.infra.as_ref().is_some_and(|f| f.head == head && !f.rerun_at.is_empty());
    if had || failed.is_empty() || !statuses.is_empty() {
        return Ok(None);
    }
    let mut runs = vec![];
    for c in failed {
        let Some(r) = Some(c).filter(|c| c["app"]["slug"] == "github-actions").and_then(linked_run) else { return Ok(None) };
        if !runs.contains(&r) {
            runs.push(r);
        }
    }
    if let Err(e) = rerun_failed(state, &d.repo, &runs).await {
        tracing::warn!("delivery {}#{}: re-run of a red CI: {e}", d.repo, d.spec);
        return Ok(None);
    }
    let mut jobs = failed_jobs(failed);
    for (c, j) in failed.iter().zip(jobs.iter_mut()) {
        let Some(id) = c["id"].as_i64() else { continue };
        j.runner_step = match steps.get(&id) {
            Some(step) => step.clone(),
            None => runner_step(state, &d.repo, id).await.unwrap_or_else(|e| {
                tracing::warn!("delivery {}#{}: steps of job {id}: {e}", d.repo, d.spec);
                None
            }).unwrap_or_default(),
        };
    }
    let names = list_of(&jobs.iter().map(|j| format!("`{}`", j.name)).collect::<Vec<_>>());
    let checks = failed.iter().filter_map(|c| c["id"].as_i64()).collect();
    let rerun = crate::db::CiRerun { head: head.into(), runs, checks, jobs, rerun_at: crate::db::now(), passed: false };
    update(state, &d.repo, d.spec, |d| d.ci_rerun = Some(rerun.clone())).ok_or("The Delivery record couldn't be saved.")?;
    let what = if follows_ready_ci(d) { format!("the ready {}", final_tag(d)) } else { format!("the {} `{}`", branch_name(d), d.branch) };
    Ok(Some(format!("\nThe CI of {what} failed on `{}` ({names}): Loft asked GitHub to re-run the failed jobs once before a Change round.", short(head))))
}

/// The failure's log for a Change round, saying first what came of Loft's re-run of commit `head`: failed check runs
/// `failed` that aren't the ones it asked to re-run failed again; the same ones mean GitHub never re-ran them.
fn failed_again(d: &Delivery, head: &str, failed: &[Value], log: String) -> String {
    let Some(r) = d.ci_rerun.as_ref().filter(|r| r.head == head && !r.passed) else { return log };
    if failed.is_empty() {
        return log;
    }
    if failed.iter().all(|c| c["id"].as_i64().is_some_and(|id| r.checks.contains(&id))) {
        format!("Loft asked GitHub to re-run the failed jobs once, and GitHub didn't re-run them in time: this is their first failure.\n\n{log}")
    } else {
        format!("Loft re-ran the failed jobs once, and they failed again.\n\n{log}")
    }
}

/// Failed check runs `failed` as the jobs a re-run keeps: each one's name and the link to its failed run.
fn failed_jobs(failed: &[Value]) -> Vec<crate::db::FlakyJob> {
    failed.iter().map(|c| crate::db::FlakyJob { name: c["name"].as_str().unwrap_or("a check").into(), url: c["details_url"].as_str().unwrap_or_default().into(), runner_step: String::new() }).collect()
}

/// `d`'s CI is green on commit `head`: what [`flaky_passed`] and [`infra_passed`] make of it. The lines for the reply.
fn reran_passed(state: &AppState, d: &Delivery, head: &str, tickets: Vec<i64>) -> Result<String, String> {
    Ok(flaky_passed(state, d, head, tickets.clone())? + &infra_passed(state, d, head, tickets)?)
}

/// `d`'s CI is green on commit `head`: when that's Loft's (or Resume's) re-run of an infrastructure failure, its jobs
/// that failed first are listed with the Infrastructure failures, once, for `tickets` (those waiting for that CI; none
/// for the ready PR's), and never as flaky. The line for the reply, empty otherwise.
fn infra_passed(state: &AppState, d: &Delivery, head: &str, tickets: Vec<i64>) -> Result<String, String> {
    let Some(f) = d.infra.as_ref().filter(|f| f.head == head && !f.rerun_at.is_empty() && !f.passed) else { return Ok(String::new()) };
    let at = crate::db::now();
    let passed: Vec<crate::db::Flaky> = f.jobs.iter().map(|j| crate::db::Flaky { at: at.clone(), head: head.into(), job: j.name.clone(), url: j.url.clone(), tickets: tickets.clone() }).collect();
    update(state, &d.repo, d.spec, |d| {
        if let Some(f) = d.infra.as_mut() {
            f.passed = true;
        }
        d.infra_failures.extend(passed.iter().cloned());
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    if f.jobs.is_empty() {
        return Ok(String::new());
    }
    let names = list_of(&f.jobs.iter().map(|j| format!("`{}`", j.name)).collect::<Vec<_>>());
    Ok(format!("\nThe CI passed on `{}` on Loft's re-run: {names} had failed for GitHub's infrastructure, so the Delivery lists {} with its Infrastructure failures, not as flaky.", short(head), if f.jobs.len() == 1 { "it" } else { "them" }))
}

/// `d`'s CI is green on commit `head`: when that's Loft's re-run of a red one, its jobs that failed first are marked
/// flaky, once, for `tickets` (those waiting for that CI; none for the ready PR's), but for those that failed setting
/// up their runner: those are listed with the Infrastructure failures. The lines for the reply, empty otherwise.
fn flaky_passed(state: &AppState, d: &Delivery, head: &str, tickets: Vec<i64>) -> Result<String, String> {
    let Some(r) = d.ci_rerun.as_ref().filter(|r| r.head == head && !r.passed) else { return Ok(String::new()) };
    let at = crate::db::now();
    let passed = |j: &crate::db::FlakyJob| crate::db::Flaky { at: at.clone(), head: head.into(), job: j.name.clone(), url: j.url.clone(), tickets: tickets.clone() };
    let (infra, flaky): (Vec<&crate::db::FlakyJob>, Vec<&crate::db::FlakyJob>) = r.jobs.iter().partition(|j| !j.runner_step.is_empty());
    let (to_infra, to_flaky): (Vec<crate::db::Flaky>, Vec<crate::db::Flaky>) = (infra.iter().map(|j| passed(j)).collect(), flaky.iter().map(|j| passed(j)).collect());
    update(state, &d.repo, d.spec, |d| {
        if let Some(r) = d.ci_rerun.as_mut() {
            r.passed = true;
        }
        d.flaky.extend(to_flaky.iter().cloned());
        d.infra_failures.extend(to_infra.iter().cloned());
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let names = |jobs: &[&crate::db::FlakyJob]| list_of(&jobs.iter().map(|j| format!("`{}`", j.name)).collect::<Vec<_>>());
    let them = |jobs: &[&crate::db::FlakyJob]| if jobs.len() == 1 { "it" } else { "them" };
    let mut out = String::new();
    if !flaky.is_empty() {
        out += &format!("\nThe CI passed on `{}` only on Loft's re-run: {} failed first, so the Delivery marks {} flaky.", short(head), names(&flaky), them(&flaky));
    }
    if !infra.is_empty() {
        out += &format!("\nThe CI passed on `{}` on Loft's re-run: {} had failed for GitHub's infrastructure, so the Delivery lists {} with its Infrastructure failures, not as flaky.", short(head), names(&infra), them(&infra));
    }
    Ok(out)
}

/// The names of the failed check runs and commit statuses, and each one's failure with its log: read only when
/// a ticket goes back for it, unless `logs` has it already (see [`all_infra`]).
async fn failure_of(state: &AppState, repo: &str, failed_runs: &[Value], failed_statuses: &[Value], logs: &std::collections::BTreeMap<i64, String>) -> (Vec<String>, String) {
    let (mut names, mut log) = (vec![], String::new());
    for c in failed_runs {
        let name = c["name"].as_str().unwrap_or("a check");
        names.push(name.to_string());
        log += &format!("### `{name}`: {}\n", c["conclusion"].as_str().unwrap_or("failed"));
        if let Some(url) = c["details_url"].as_str() {
            log += &format!("{url}\n");
        }
        for part in ["title", "summary", "text"] {
            if let Some(x) = c["output"][part].as_str().map(str::trim).filter(|x| !x.is_empty()) {
                log += &format!("{x}\n");
            }
        }
        if c["app"]["slug"] == "github-actions"
            && let Some(id) = c["id"].as_i64()
        {
            let read = match logs.get(&id) {
                Some(tail) => Ok(tail.clone()),
                None => crate::github::get_text(state, &format!("/repos/{repo}/actions/jobs/{id}/logs")).await.map(|text| log_tail(&text)),
            };
            match read {
                Ok(tail) => log += &format!("```\n{tail}\n```\n"),
                Err(e) => log += &format!("(Loft couldn't read its log: {e})\n"),
            }
        }
        log.push('\n');
    }
    for s in failed_statuses {
        let name = s["context"].as_str().unwrap_or("a status");
        names.push(name.to_string());
        log += &format!("### `{name}`: {}\n", s["state"].as_str().unwrap_or("failed"));
        for part in ["description", "target_url"] {
            if let Some(x) = s[part].as_str().map(str::trim).filter(|x| !x.is_empty()) {
                log += &format!("{x}\n");
            }
        }
        log.push('\n');
    }
    (names, log.trim_end().to_string())
}

/// The last `LOG_LINES` lines of a GitHub Actions job log, without the timestamp GitHub starts each with.
fn log_tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let cut = lines.len().saturating_sub(LOG_LINES);
    let strip = |l: &'_ str| -> String {
        match l.split_once(' ') {
            Some((stamp, rest)) if stamp.ends_with('Z') && chrono::DateTime::parse_from_rfc3339(stamp).is_ok() => rest.to_string(),
            _ => l.to_string(),
        }
    };
    let tail = lines[cut..].iter().map(|l| strip(l)).collect::<Vec<_>>().join("\n");
    if cut > 0 { format!("… ({cut} earlier lines cut)\n{tail}") } else { tail }
}

/// No CI ran on commit `head`, which includes `tickets`, although the repo has active workflows: none showed up within
/// `grace` minutes of their submit. They still pass (a workflow's `paths` filter can skip a commit), but each keeps
/// that commit for the card, and the PR gets a comment saying so. The lines for the reply.
/// With no `tickets`, it's the ready PR's newest commit (see [`follow_ready_ci`]).
async fn no_ci_ran(state: &AppState, d: &Delivery, tickets: &[i64], head: &str, grace: i64, on_draft: bool) -> Result<String, String> {
    let d = update(state, &d.repo, d.spec, |d| {
        for n in tickets {
            if let Some(t) = d.ticket_mut(*n) {
                t.no_ci = short(head).to_string();
            }
        }
        if tickets.is_empty() {
            d.final_no_ci = short(head).to_string();
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let names = list_of(&d.tickets.iter().filter(|t| tickets.contains(&t.number)).map(|t| tag(&d, t)).collect::<Vec<_>>());
    let Some(pr) = d.pr else { return Ok(String::new()) };
    let what = if tickets.is_empty() {
        format!("the newest commit of the ready {}", pr_name(&d))
    } else {
        format!("which includes {} {names}", if tickets.len() == 1 { "ticket" } else { "tickets" })
    };
    let why = if on_draft {
        format!("Its checks are from while the PR was a draft: the run that marking it ready starts didn't show up within {grace} minutes")
    } else {
        format!("The repo has active workflows, but no check showed up within {grace} minutes after Loft first saw it (a workflow's `paths` filter can skip a commit)")
    };
    let body = format!("**CI**: no CI ran on `{}`, {what}. {why}, so it passes without one.", short(head));
    let what = if tickets.is_empty() { format!("the ready {}", final_tag(&d)) } else { format!("which includes {names}") };
    Ok(match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/issues/{pr}/comments", d.repo), Some(json!({ "body": body }))).await {
        Ok(_) => format!("\nNo CI ran on `{}`, {what}: posted on #{pr}.", short(head)),
        Err(e) => format!("\nNo CI ran on `{}`, {what}. Couldn't post it on #{pr}: {e}.", short(head)),
    })
}

/// What a Delivery card says of its tickets whose CI passed with none run although the repo has workflows, one line each.
fn no_ci_lines(d: &Delivery) -> Vec<String> {
    let mut lines: Vec<String> = d.tickets.iter().filter(|t| !t.no_ci.is_empty()).map(|t| format!("No CI ran on {} for {}: it passed without one.", t.no_ci, tag(d, t))).collect();
    if !d.final_no_ci.is_empty() {
        lines.push(format!("No CI ran on {} of the ready {}: it passed without one.", d.final_no_ci, final_tag(d)));
    }
    lines
}

/// The CI of ticket #n passed (`why`): it closes when its reviewers (and its CI run) passed too. The lines for the reply.
async fn ci_passed(state: &AppState, repo: &str, spec: i64, n: i64, why: &str) -> Result<String, String> {
    let d = update(state, repo, spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            t.verdicts.insert("ci".into(), "pass".into());
            if !waits_for_loft_ci(t) {
                t.ci_since.clear();
            }
            t.logged("ci", "pass", "");
        }
        d.infra = None;
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
    let name = tag(&d, t);
    if t.verdicts.values().any(|v| v != "pass") {
        return Ok(format!("\n{name}: {why}. It waits for {}.", still_waits(t)));
    }
    let closed = finish(state, &d, n).await?;
    Ok(format!("\n{name}: {why}.{closed}"))
}

/// The CI failed on commit `head`, which includes ticket `t`: posted on the PR, and the failure's log is the CI's part
/// of `t`'s Change round. While its reviews run it waits for them, so the Dev gets one list with their notes; once
/// every reviewer passed it's a Change round of its own. The lines for the reply.
async fn ci_failed(state: &AppState, d: &Delivery, t: &DeliveryTicket, head: &str, names: &[String], log: &str) -> Result<String, String> {
    let (n, name) = (t.number, tag(d, t));
    let checks = names.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ");
    let mut posted = String::new();
    if let Some(pr) = d.pr {
        let body = format!("**CI** failed on `{}`, which includes ticket {name}: {checks}.", short(head));
        posted = match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/issues/{pr}/comments", d.repo), Some(json!({ "body": body }))).await {
            Ok(_) => label_issue(state, &d.repo, pr, "changes-requested").await.err().map(|e| format!(" Posted on #{pr}, but {e}.")).unwrap_or_default(),
            Err(e) => format!(" Couldn't post it on #{pr}: {e}."),
        };
    }
    let notes = format!("The CI failed on `{}`, the newest commit of the {} `{}`, which includes the ticket. Failed: {checks}.\n\n{log}", short(head), branch_name(d), d.branch);
    let d = update(state, &d.repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            t.verdicts.insert("ci".into(), "changes".into());
            t.asks.insert("ci".into(), notes.clone());
            t.logged("ci", "changes", &format!("Failed: {checks}"));
            t.ci_since.clear();
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    if d.ticket(n).is_some_and(step_open) {
        return Ok(format!("\nThe CI failed on {name} ({checks}).{posted} It waits for its reviewers: the Dev gets the failure with their notes, in one list."));
    }
    let back = change_round(state, &d, n).await?;
    Ok(format!("\nThe CI failed on {name} ({checks}).{posted}{back}"))
}

/// What Loft CI says to a submit of ticket #n of `d` whose last commit is `last`: None when its project has no Loft CI;
/// else its CI run (one of the same content already green, queued or running, or a new one queued), or why Loft couldn't
/// ask for it, also when Loft can't tell whether the project has Loft CI: the ticket then waits for the user's Resume,
/// never closing without the CI run it may need (ADR 0012). A new run takes the place in the queue of run `replaces`,
/// the ticket's before. With it, the commit it was asked for and why that isn't `last` ([`ci_commit`]).
async fn ask_loft_ci(state: &AppState, d: &Delivery, n: i64, last: &str, replaces: &str) -> Option<(Result<crate::loft_ci::CiRun, String>, (String, String))> {
    match loft_ci_on(state, d).await {
        Ok(true) => {}
        Ok(false) => return None,
        Err(e) => return Some((Err(format!("Loft couldn't tell whether project {} has Loft CI: {}", d.project.trim(), e.trim_end_matches('.'))), Default::default())),
    }
    let (sha, why) = ci_commit(state, d, last).await;
    Some((loft_ci_request(state, d, n, &sha, Replaces::run(replaces), false).await, (sha, why)))
}

/// The commit a ticket's CI run takes when the last one its Dev listed is `last`: that one, unless it is behind the base
/// of `d`'s PR. The base merged after it, its recipe may use files only that merge brought (#884), so the run takes the
/// branch's newest commit on GitHub, which [`refuse_behind`] and [`refuse_unpushed`] hold to have both. When Loft can't
/// tell (no PR, or GitHub didn't answer), `last`. With it, why it isn't `last`: "on `<sha>`, …", else empty.
async fn ci_commit(state: &AppState, d: &Delivery, last: &str) -> (String, String) {
    let listed = (last.to_string(), String::new());
    let Some(base) = pr_base(state, d).filter(|_| !d.branch.is_empty()) else { return listed };
    let read = async {
        let v = crate::github::get(state, &format!("/repos/{}/compare/{base}...{last}", d.repo)).await.map_err(|e| e.to_string())?;
        let behind = v["behind_by"].as_i64().unwrap_or(0);
        Ok::<_, String>((behind, if behind > 0 { branch_head(state, d).await? } else { String::new() }))
    };
    match read.await {
        Ok((behind, head)) if behind > 0 && !head.starts_with(&last.to_ascii_lowercase()) => {
            let why = format!(
                "on `{}`, the newest commit of `{}`, not on `{}`: that one is {behind} commit{} behind origin/{base}, whose CI recipe may need files it doesn't have",
                short(&head),
                d.branch,
                short(last),
                if behind == 1 { "" } else { "s" },
            );
            (head, why)
        }
        Ok(_) => listed,
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't tell whether `{}` has `{base}`, so its CI run is on it: {e}", d.repo, d.spec, short(last));
            listed
        }
    }
}

/// Loft CI's run of commit `sha` of `d`'s branch, which ticket #n delivers: with the base branch's recipe, or the
/// commit's own once the user approved that change for `d`. A commit whose recipe differs from the base branch's
/// records the change ([`note_recipe`]). A new run that replaces the ticket's run `replaces` (a newer submit, a
/// reviewer's commits) takes its place in the queue; with none, empty, it goes at the end. It skips the checks whose
/// paths the branch changed nothing in, unless it runs the `whole` recipe or no final review will ([`final_review_ahead`]).
async fn loft_ci_request(state: &AppState, d: &Delivery, n: i64, sha: &str, replaces: Replaces<'_>, whole: bool) -> Result<crate::loft_ci::CiRun, String> {
    let whole = whole || !final_review_ahead(state, d);
    // Read again: the user may have approved a change since `d` was read.
    let changes = state.db.get_delivery(&d.repo, d.spec).ok().flatten().map_or_else(|| d.recipe_changes.clone(), |d| d.recipe_changes);
    let approved: Vec<String> = changes.iter().filter(|c| c.state == "approved").map(|c| c.version.clone()).collect();
    let (run, _, changed) = crate::loft_ci::request_in(state, &d.project, sha, github_of(d), &approved, first_of(&changes), recipe_base(d), replaces, whole).await.map_err(|e| e.message())?;
    if let Some(c) = changed {
        note_recipe(state, d, n, &run.sha, c);
    }
    Ok(run)
}

/// Records the change commit `sha` (ticket #n's) makes to the CI recipe of `d`'s base branch, once per version of the
/// recipe: asked about in Needs you, where only the user approves it, or refused by Loft when the user couldn't see all
/// of it or it can't count (`problem`), which the Dev hears in its next Change round. A version seen before stays as it
/// was decided; one still asked about gets the base branch's recipe as it is now, for its diff.
fn note_recipe(state: &AppState, d: &Delivery, n: i64, sha: &str, c: crate::loft_ci::Changed) {
    let version = c.version();
    let saved = update(state, &d.repo, d.spec, |d| match d.recipe_changes.iter_mut().find(|x| x.version == version) {
        Some(x) => {
            if x.state == "asked" {
                (x.base, x.branch) = (c.base.clone(), c.branch.clone());
            }
        }
        None => {
            // A Delivery's first recipe is asked about once (#783): gone without Loft CI, another isn't.
            let problem = c.problem.clone().or_else(|| (c.base.is_empty() && without_loft_ci(d)).then(|| ONCE.to_string()));
            d.recipe_changes.push(crate::db::RecipeChange {
                version: version.clone(),
                text: c.text.clone(),
                base: c.base.clone(),
                branch: c.branch.clone(),
                sha: sha.into(),
                ticket: n,
                state: if problem.is_some() { "refused" } else { "asked" }.into(),
                at: crate::db::now(),
                decided_at: if problem.is_some() { crate::db::now() } else { String::new() },
                why: problem.unwrap_or_default(),
                told: false,
            })
        }
    });
    if saved.is_none() {
        tracing::warn!("delivery {}#{}: couldn't record the change to {} on `{}`", d.repo, d.spec, crate::loft_ci::RECIPE_FILE, short(sha));
    }
}

/// The CI recipe changes of `d` refused that its Dev hasn't heard of yet, as a section of a Change round's list; empty
/// without one.
fn refused_recipes(d: &Delivery) -> String {
    let file = crate::loft_ci::RECIPE_FILE;
    let lines: Vec<String> = d
        .recipe_changes
        .iter()
        .filter(|c| c.state == "refused" && !c.told)
        .map(|c| match (c.why.as_str(), c.base.is_empty()) {
            ("", false) => format!("The user refused the change to `{file}` on `{}`: CI runs of this Delivery keep the version on `{}`.", short(&c.sha), c.branch),
            (why, false) => format!("Loft didn't ask the user about the change to `{file}` on `{}`, since {why}: CI runs of this Delivery keep the version on `{}`.", short(&c.sha), c.branch),
            ("", true) => format!("The user refused the CI recipe `{file}` on `{}` adds: this Delivery goes on with the CI on GitHub.", short(&c.sha)),
            (why, true) => format!("Loft didn't ask the user about the CI recipe `{file}` on `{}` adds, since {why}: this Delivery goes on with the CI on GitHub.", short(&c.sha)),
        })
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    let last = d.recipe_changes.iter().rev().find(|c| c.state == "refused" && !c.told);
    let branch = last.map(|c| c.branch.as_str()).unwrap_or_default();
    if last.is_some_and(|c| c.base.is_empty()) {
        return format!("## CI recipe\n\n{}\n\nRemove `{file}` from the branch, as `{branch}` has none, so the PR doesn't add it.", lines.join("\n"));
    }
    format!("## CI recipe\n\n{}\n\nPut `{file}` back as `{branch}` has it, so the PR doesn't carry the change, and make the ticket pass with that recipe.", lines.join("\n"))
}

/// What holds `d`'s spec PR from going ready for its CI recipe (spec #703), so an agent's change never merges without
/// the user's approval: the spec PR's last commit is read, and a recipe there that differs from the base branch's and
/// isn't a version the user approved holds it. Still to be decided, it waits for the user in Needs you (Loft tries the
/// ready step again on its polls, and the decision takes it); refused (by the user, or by Loft), the Dev puts it back
/// in final fixes ([`recipe_fixes`]). A change still asked about that the last commit no longer has is moot: it leaves
/// Needs you ([`MOOT`]). None when nothing holds it; else the line for the reply, empty when it was held already. Err
/// (the ready step is tried again) when Loft couldn't read the commit. The caller holds the repo's publish lock.
pub(crate) async fn recipe_hold(state: &AppState, d: &Delivery) -> Result<Option<String>, String> {
    if d.local {
        return Ok(None);
    }
    let d = state.db.get_delivery(&d.repo, d.spec).ok().flatten().unwrap_or_else(|| d.clone());
    let file = crate::loft_ci::RECIPE_FILE;
    let held = |e: String| {
        update(state, &d.repo, d.spec, |d| d.ready_retry = true);
        e
    };
    // Without Loft CI (turned off, or no recipe yet) no CI run recorded a change, yet the branch may change or add one
    // all the same (#1238, and a first recipe the Lead committed without proposing it, #783).
    if !used_loft_ci(&d) && d.recipe_changes.is_empty() && !branch_changes_recipe(state, &d).await.map_err(held)? {
        return Ok(None);
    }
    let head = branch_head(state, &d).await.map_err(|e| held(format!("Loft couldn't read the last commit of `{}` on GitHub, to check its {file}: {e}", d.branch)))?;
    let change = crate::loft_ci::recipe_change(state, &d.project, &head, first_recipe(&d).unwrap_or(""), recipe_base(&d)).await.map_err(|e| held(format!("Loft couldn't check {file} on `{}`: {}", short(&head), e.message())))?;
    let version = change.as_ref().map(crate::loft_ci::Changed::version);
    if let Some(c) = change {
        note_recipe(state, &d, 0, &head, c);
    }
    // The changes still asked about that the last commit doesn't have: nobody needs to decide them any more.
    let d = update(state, &d.repo, d.spec, |d| {
        for c in d.recipe_changes.iter_mut().filter(|c| c.state == "asked" && Some(&c.version) != version.as_ref()) {
            (c.state, c.why, c.told) = ("refused".into(), MOOT.into(), true);
            c.decided_at = crate::db::now();
        }
    })
    .unwrap_or(d);
    let Some(version) = version else { return Ok(None) };
    match d.recipe_changes.iter().find(|c| c.version == version).map(|c| c.state.as_str()) {
        Some("approved") => Ok(None),
        Some("refused") => Ok(Some(recipe_fixes(state, &d, &head, &version))),
        _ => {
            let again = d.ready_retry;
            update(state, &d.repo, d.spec, |d| d.ready_retry = true);
            let pr = d.pr.map(|pr| format!(" #{pr}")).unwrap_or_default();
            let what = if d.standalone { "PR" } else { "spec PR" };
            Ok(Some(if again { String::new() } else { format!("\nThe {what}{pr} stays a draft: its last commit `{}` changes `{file}`, and the user hasn't approved or refused that yet in Needs you. Loft marks it ready once they approve it.", short(&head)) }))
        }
    }
}

/// What holds `d`'s PR from going ready with no final Code Review when a ticket's CI run skipped a check by its paths:
/// a review was to come when that run was asked for, and none did (the Code reviewer left the team, or the LoftFlow lost
/// the step). Loft CI then runs the whole recipe on the PR's last commit, a green run of the same content standing for
/// it, and the PR stays a draft until it's green (Loft tries the ready step again as that run ends). Red, it's a final
/// round for the Dev ([`whole_run_failed`]); one Loft couldn't run stalls the Delivery for the user. None when nothing
/// holds it; else the line for the reply, empty when it was held already. The caller holds the repo's publish lock.
pub(crate) async fn whole_run_hold(state: &AppState, d: &Delivery) -> Result<Option<String>, String> {
    let d = state.db.get_delivery(&d.repo, d.spec).ok().flatten().unwrap_or_else(|| d.clone());
    if d.local || d.state != "running" || !d.tickets.iter().any(|t| crate::loft_ci::is_partial(state, &t.loft_ci)) {
        return Ok(None);
    }
    // Marked first: the run is recorded, and stays, only for a Delivery that waits for it ([`takes_final_run`]).
    let (again, before) = (d.ready_retry, d.final_loft_ci.clone());
    let d = update(state, &d.repo, d.spec, |d| {
        d.ready_retry = true;
        // Resumed after one Loft couldn't run: a new one.
        if !std::mem::take(&mut d.final_loft_ci_error).is_empty() {
            d.final_loft_ci.clear();
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    if !loft_ci_on(state, &d).await? {
        return Ok(None);
    }
    let head = branch_head(state, &d).await.map_err(|e| format!("Loft couldn't read the last commit of `{}` on GitHub, to run the checks its tickets' CI runs skipped: {e}", d.branch))?;
    // The one asked for before, unless a pause cancelled it or Loft stopped in the middle of it.
    let run = match crate::loft_ci::get(state, &d.final_loft_ci).filter(|r| r.sha == head && r.state != "cancelled" && r.error.as_deref() != Some(crate::loft_ci::INTERRUPTED)) {
        Some(run) => run,
        None => final_loft_ci(state, &d).await?,
    };
    let environment = run.environment().map(|(_, why)| why);
    match run.state.as_str() {
        "passed" => Ok(None),
        "queued" | "running" if again && run.id == before => Ok(Some(String::new())),
        "queued" | "running" => Ok(Some(format!(
            "\nThe {} stays a draft: its tickets' CI runs skipped checks by their paths, and no final Code Review runs them. Loft CI runs every check on `{}` now, and Loft marks it ready once they pass.",
            final_tag(&d),
            short(&head)
        ))),
        "failed" if environment.is_none() => whole_run_failed(state, &d, &run).await.map(Some),
        _ => Ok(Some(whole_run_cant(state, &d, &environment.or(run.error.clone()).unwrap_or_else(|| "its CI run ended in an error".into())))),
    }
}

/// Loft CI couldn't run `d`'s run of every check before its PR goes ready (`why`): not the code's failure, so the
/// Delivery stalls for the user, and Resume asks for it again. The line for the reply.
fn whole_run_cant(state: &AppState, d: &Delivery, why: &str) -> String {
    let Some(d) = update(state, &d.repo, d.spec, |d| d.final_loft_ci_error = why.into()) else { return String::new() };
    stall(state, &d, "loft_ci", vec![], None, None);
    format!("\nLoft CI couldn't run the CI run of {}: {}. The Delivery stalled for the user: Resume asks for it again.", final_tag(&d), why.trim_end_matches('.'))
}

/// `d`'s run of every check before its PR goes ready failed: a final round for the Dev with each command that failed and
/// the end of its log, counted against `max_rounds` like the final Code Review's, and the last one waits for the user.
/// The PR stays a draft. The lines for the reply.
async fn whole_run_failed(state: &AppState, d: &Delivery, run: &crate::loft_ci::CiRun) -> Result<String, String> {
    let (limit, pr, what) = (max_rounds(state, &d), d.pr.unwrap_or_default(), final_tag(d));
    let (checks, again, logs) = loft_ci_failure(state, run);
    let body = format!("**Loft CI** failed on `{}`, the last commit of the {}, where it ran every check: {checks}.", short(&run.sha), pr_name(d));
    let posted = match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/issues/{pr}/comments", d.repo), Some(json!({ "body": body }))).await {
        Ok(_) => label_issue(state, &d.repo, pr, "changes-requested").await.err().map(|e| format!(" Posted on #{pr}, but {e}.")).unwrap_or_default(),
        Err(e) => format!(" Couldn't post it on #{pr}: {e}."),
    };
    let dev = state.db.get_agent(&d.dev).ok().flatten().or_else(|| builder(state, d, &d.dev));
    let rounds = d.final_rounds + 1;
    let stuck = rounds >= limit || dev.is_none();
    let notes = format!(
        "Loft CI failed on `{}`, the last commit of the {} `{}`: {checks}.{again} The tickets' CI runs skipped checks by their paths, and with no final Code Review Loft ran every check before marking the {} ready. Run the command in your clone to see it fail.\n\n{logs}",
        short(&run.sha),
        branch_name(d),
        d.branch,
        pr_name(d)
    );
    let d = update(state, &d.repo, d.spec, |d| {
        d.final_rounds = rounds;
        d.final_change_rounds.push(ChangeRound::now(&[LOFT_CI]));
        (d.state, d.ready_retry) = (if stuck { "needs_human" } else { "final_fixes" }.into(), false);
        d.last_notes = notes.clone();
        if let Some(dev) = &dev {
            d.dev = dev.id.clone();
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let Some(dev) = dev.filter(|_| !stuck) else {
        let why = needs_human(state, &d, None, rounds, &notes).await;
        let because = if rounds >= limit { format!("That's round {rounds} of changes on it") } else { "Nobody can fix it: the team has no Dev and the agent that planned it is gone".to_string() };
        return Ok(format!("\nLoft CI failed on the {what} ({checks}).{posted} {because}, so it waits for the user now{why}."));
    };
    crate::agents::wake_on_ticket(state, &dev.id, &ticket_key(&d, None), true, fixes_brief(state, &d), wake_for(&d, Step::FinalFixes { round: rounds }));
    Ok(format!("\nLoft CI failed on the {what} ({checks}).{posted} {} is fixing it in a final round ({rounds} of {limit}), and the PR stays a draft until every check passes.", dev.name))
}

/// Whether `d`'s ready step waits for Loft CI's run of every check, still queued or running ([`whole_run_hold`]).
fn waits_for_whole_run(state: &AppState, d: &Delivery) -> bool {
    !in_final_review(d) && takes_final_run(d) && crate::loft_ci::get(state, &d.final_loft_ci).is_some_and(|r| matches!(r.state.as_str(), "queued" | "running"))
}

/// Whether `d`'s last final round came from Loft CI's run of every check before the PR goes ready ([`whole_run_failed`]).
fn whole_run_red(d: &Delivery) -> bool {
    d.final_ci != "fixing" && d.final_change_rounds.last().is_some_and(|r| r.by == [LOFT_CI])
}

/// Whether `d`'s branch has a CI recipe other than its base branch's, as GitHub tells it (the file's blob, or one side
/// without one): read through GitHub, so a project that may have no Loft CI gets no checkout of it. Err says what Loft
/// couldn't read.
async fn branch_changes_recipe(state: &AppState, d: &Delivery) -> Result<bool, String> {
    let file = crate::loft_ci::RECIPE_FILE;
    let base = recipe_base(d).map(str::to_string).or_else(|| crate::project_settings::base_branch(state, &d.project));
    let mut blobs = vec![];
    for (on, branch) in [(Some(d.branch.as_str()), d.branch.as_str()), (base.as_deref(), base.as_deref().unwrap_or("the default branch"))] {
        let at = on.map(|b| format!("?ref={}", crate::workflows::encode(b))).unwrap_or_default();
        blobs.push(match crate::github::get(state, &format!("/repos/{}/contents/{file}{at}", d.repo)).await {
            Ok(f) => Some(f["sha"].as_str().unwrap_or_default().to_string()),
            Err(e) if crate::github::is_gone(&e) => None,
            Err(e) => return Err(format!("Loft couldn't read {file} on `{branch}` on GitHub: {e}")),
        });
    }
    Ok(blobs[0] != blobs[1])
}

/// Before the final Code Review of `d` begins, without Loft CI: a recipe its branch changes or adds is recorded, so it
/// is asked about in Needs you and the Code reviewer's brief tells of it, as Loft CI's runs do (#1238). What Loft
/// couldn't read is left to [`recipe_hold`], which reads it again before the PR goes ready.
pub(crate) async fn note_branch_recipe(state: &AppState, d: &Delivery) {
    if d.local || used_loft_ci(d) || !d.recipe_changes.is_empty() || !matches!(branch_changes_recipe(state, d).await, Ok(true)) {
        return;
    }
    let Ok(head) = branch_head(state, d).await else { return };
    if let Ok(Some(c)) = crate::loft_ci::recipe_change(state, &d.project, &head, first_recipe(d).unwrap_or(""), recipe_base(d)).await {
        note_recipe(state, d, 0, &head, c);
    }
}

/// The `why` of a change to the CI recipe still asked about when the spec PR's last commit no longer had it: closed
/// unasked, and no Dev hears of it.
pub(crate) const MOOT: &str = "the branch no longer has it";

/// The `why` of a first CI recipe Loft refuses itself (#783): the Delivery already went without Loft CI.
const ONCE: &str = "this Delivery already goes without Loft CI, and Loft asks about its first recipe once";

/// The last commit (`head`) of `d`'s spec PR has a CI recipe change (`version`) that was refused: the Dev puts the recipe back in
/// final fixes, which go to the Code reviewer (or, with none, to the ready step) like any. The line for the reply.
fn recipe_fixes(state: &AppState, d: &Delivery, head: &str, version: &str) -> String {
    let file = crate::loft_ci::RECIPE_FILE;
    let (why, branch, first) = d.recipe_changes.iter().find(|c| c.version == version).map_or_else(Default::default, |c| (c.why.clone(), c.branch.clone(), c.base.is_empty()));
    let because = if why.is_empty() { "the user refused it".to_string() } else { format!("Loft couldn't ask the user about it, since {why}") };
    // A first recipe (#783) comes off the branch: its base branch has none.
    let put_back = if first { format!("Remove `{file}`, which `{branch}` doesn't have,") } else { format!("Put `{file}` back as `{branch}` has it,") };
    let pass = if first { "" } else { ", and make the checks pass with that recipe" };
    let Some(d) = update(state, &d.repo, d.spec, |d| {
        d.unstall();
        (d.state, d.ready_retry) = ("final_fixes".into(), false);
        d.recipe_changes.iter_mut().filter(|c| c.state == "refused").for_each(|c| c.told = true);
    }) else {
        return " But the Delivery record couldn't be saved.".into();
    };
    let pr = d.pr.unwrap_or_default();
    let runner = suite_runner(&d, true);
    let brief = format!(
        "[Loft Delivery: {about}] This is not a message from the user. The {pname} https://github.com/{repo}/pull/{pr} can't be marked ready: its last commit `{sha}` changes `{file}`, and {because}. Merged, the change would be the CI recipe of `{branch}`.\n\n\
         {put_back} on the {bname} `{b}`, with a new commit ending with `Refs #{spec}`{pass}. {push} Then call `mcp__loft__submit_ticket` with {pr} and the new commits, oldest first.\n{suite}{no_wait}{own}",
        about = subject(&d),
        pname = pr_name(&d),
        repo = d.repo,
        sha = short(head),
        no_wait = no_ci_wait(&d, "submit"),
        bname = branch_name(&d),
        b = d.branch,
        spec = d.spec,
        push = one_push(state, &d, None, runner),
        suite = no_whole_suite(runner),
        own = own_rules("build and check the work", &final_arg(&d)),
    );
    crate::agents::wake_on_ticket(state, &d.dev, &ticket_key(&d, None), true, brief, wake_for(&d, Step::FinalFixes { round: d.final_rounds }));
    format!("\nThe {} stays a draft: its last commit `{}` changes `{file}`, and {because}. The Dev puts it back first.", pr_name(&d), short(head))
}

#[derive(serde::Deserialize)]
pub struct RecipeDecision {
    repo: String,
    spec: i64,
    version: String,
    approve: bool,
}

/// `POST /api/deliveries/ci-recipe` with `{ repo, spec, version, approve }`: Approve or Refuse on the Needs you item of
/// a change a Delivery's branch made to the CI recipe. Only the user, from their own endpoints (ADR 0004): no agent tool
/// calls it, so an agent can't make its own CI pass by changing the recipe. Approved, that version is the recipe of the
/// Delivery's CI runs from then on, while its commits have it; refused, the base branch's stays, and the Dev hears it in
/// its next Change round. Either is a line in the spec's thread. Refused, saying why, for a change that isn't asked
/// about.
pub async fn recipe_route(State(state): State<AppState>, Json(w): Json<RecipeDecision>) -> ApiResult<Value> {
    let message = decide_recipe(&state, &w.repo, w.spec, &w.version, w.approve).await.map_err(bad)?;
    Ok(Json(json!({ "ok": true, "message": message })))
}

/// See [`recipe_route`]. The line said in the spec's thread.
pub(crate) async fn decide_recipe(state: &AppState, repo: &str, spec: i64, version: &str, approve: bool) -> Result<String, String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or_else(|| format!("Spec #{spec} on {repo} has no Delivery."))?;
    let file = crate::loft_ci::RECIPE_FILE;
    let c = d.recipe_changes.iter().find(|c| c.version == version).ok_or_else(|| format!("{} has no change to {file} like that.", subject(&d)))?;
    match c.state.as_str() {
        "asked" => {}
        "approved" => return Err(format!("This change to {file} was already approved.")),
        _ => return Err(format!("This change to {file} was already refused.")),
    }
    if !IN_WORK.contains(&d.state.as_str()) {
        return Err(format!("The Delivery of {} has ended, so its CI recipe no longer counts.", subject(&d)));
    }
    let (branch, first) = (c.branch.clone(), c.base.is_empty());
    let d = update(state, repo, spec, |d| {
        if let Some(c) = d.recipe_changes.iter_mut().find(|c| c.version == version) {
            c.state = if approve { "approved" } else { "refused" }.into();
            c.decided_at = crate::db::now();
        }
    })
    .ok_or("Nothing was saved: the Delivery record couldn't be saved.")?;
    let line = match (approve, first) {
        (true, false) => "You approved the CI recipe change: CI runs of this Delivery use it from now on.".to_string(),
        (false, false) => format!("You refused the CI recipe change: CI runs keep the version on {branch}, and the Dev hears it in the next Change round."),
        (true, true) => format!("You approved the CI recipe: this Delivery's tickets submitted from now on get CI runs of Loft CI, and the recipe reaches {branch} when its PR merges."),
        (false, true) => format!("You refused the CI recipe: this Delivery goes on with the CI on GitHub, and Loft doesn't ask again. Its {file} comes off the branch before the PR is ready."),
    };
    let mut line = line;
    if approve && first {
        // The tickets submitted before it get their CI runs first: the mark's safety net cancels their CI on GitHub.
        line += &onto_first_recipe(state, &d).await;
        // Its commits carry the mark from now on, as in any project with Loft CI.
        crate::skip_checks::follow_soon(state);
    }
    if let Some(x) = delivery_task(state, &d) {
        crate::tasks::log_status(state, &x, "user", &line);
    }
    tracing::info!("delivery {repo}#{spec}: the user {} the change to {file}", if approve { "approved" } else { "refused" });
    // The spec PR waited for this decision to go ready: it goes now, or the Dev puts the recipe back first.
    if d.ready_retry {
        match Box::pin(crate::planning::after_tickets(state, &d)).await {
            Ok(Some(next)) if !next.trim().is_empty() => tracing::info!("delivery {repo}#{spec}: {}", next.trim()),
            Ok(_) => {}
            Err(e) => tracing::warn!("delivery {repo}#{spec}: {e}"),
        }
    }
    Ok(line)
}

/// The user approved `d`'s first CI recipe (#783): each ticket still waiting for its CI on GitHub gets a CI run of it on
/// its last commit, and no longer waits for the CI on GitHub (unless the project turned `github_ci_with_loft_ci` on), as
/// if it had been submitted after. Its commits then carry the mark, so the CI on GitHub it waited for would be cancelled
/// or never run. One Loft couldn't ask for stalls the Delivery for the user, as at a submit. What the user's line adds.
async fn onto_first_recipe(state: &AppState, d: &Delivery) -> String {
    if d.local {
        return String::new();
    }
    let keep_ci = github_per_ticket(state, d, true);
    let waiting: Vec<(i64, String)> = d.tickets.iter().filter(|t| waits_for_ci(t) && !has_loft_ci(t)).filter_map(|t| Some((t.number, t.commits.last()?.clone()))).collect();
    let mut out = String::new();
    for (n, sha) in waiting {
        let asked = first_recipe_request(state, d, n, &sha).await;
        let Some(d) = update(state, &d.repo, d.spec, |d| {
            if let Some(t) = d.ticket_mut(n).filter(|t| waits_for_ci(t) && !has_loft_ci(t)) {
                if !keep_ci {
                    t.verdicts.remove("ci");
                    t.no_ci.clear();
                }
                set_loft_ci(t, &sha, &asked);
            }
        }) else {
            continue;
        };
        let name = d.ticket(n).map(|t| tag(&d, t)).unwrap_or_default();
        out += &match &asked {
            Ok(_) if keep_ci => format!(" {name}, submitted before, gets a CI run of it now, on `{}`, beside its CI on GitHub.", short(&sha)),
            Ok(_) => format!(" {name}, submitted before, gets a CI run of it now, on `{}`, in place of its CI on GitHub.", short(&sha)),
            Err(why) => {
                loft_ci_cant(state, &d, n, why);
                format!(" Loft couldn't run the CI run of {name}, submitted before: {}. The Delivery stalled for you: Resume asks for it again.", why.trim_end_matches('.'))
            }
        };
    }
    out
}

/// Whether a ticket of `d` still waits for its CI on GitHub with no CI run though the user approved `d`'s first recipe:
/// Loft stopped between saving the approval and [`onto_first_recipe`]. A submit after the approval always gets a CI run.
fn left_off_first_recipe(d: &Delivery) -> bool {
    !d.local && first_recipe(d).is_some() && d.tickets.iter().any(|t| waits_for_ci(t) && !has_loft_ci(t) && !t.commits.is_empty())
}

/// What a late [`onto_first_recipe`] says before its lines.
const MOVED: &str = "Loft CI checks this Delivery with the CI recipe you approved:";

/// The lines of a late [`onto_first_recipe`], on the spec's thread.
fn tell_moved(state: &AppState, d: &Delivery, moved: &str) {
    tracing::info!("delivery {}#{}: {MOVED}{moved}", d.repo, d.spec);
    if let Some(x) = delivery_task(state, d) {
        crate::tasks::log_status(state, &x, "loft", &format!("{MOVED}{moved}"));
    }
}

/// [`loft_ci_request`] for ticket #n of `d`, submitted before the user approved `d`'s first recipe: its commit `sha` may
/// come before the Lead's recipe, and doesn't remove it from the branch, so a commit without one records no change.
async fn first_recipe_request(state: &AppState, d: &Delivery, n: i64, sha: &str) -> Result<crate::loft_ci::CiRun, String> {
    let changes = state.db.get_delivery(&d.repo, d.spec).ok().flatten().map_or_else(|| d.recipe_changes.clone(), |d| d.recipe_changes);
    let approved: Vec<String> = changes.iter().filter(|c| c.state == "approved").map(|c| c.version.clone()).collect();
    let (run, _, changed) = crate::loft_ci::request_in(state, &d.project, sha, github_of(d), &approved, first_of(&changes), recipe_base(d), Replaces::run(""), !final_review_ahead(state, d)).await.map_err(|e| e.message())?;
    if let Some(c) = changed.filter(|c| !c.text.is_empty()) {
        note_recipe(state, d, n, &run.sha, c);
    }
    Ok(run)
}

/// The GitHub repo where `d`'s CI runs show as the "Loft CI" status: its own, unless it is local.
fn github_of(d: &Delivery) -> Option<&str> {
    (!d.local).then_some(d.repo.as_str())
}

/// Ticket `t` waits for CI run `run` now, asked for on commit `sha`, or, when Loft couldn't ask for one, for the user's
/// Resume.
fn set_loft_ci(t: &mut DeliveryTicket, sha: &str, run: &Result<crate::loft_ci::CiRun, String>) {
    t.verdicts.insert(LOFT_CI.into(), "pending".into());
    t.asks.remove(LOFT_CI);
    (t.loft_ci, t.loft_ci_commit, t.loft_ci_error) = match run {
        Ok(r) => (r.id.clone(), sha.to_string(), String::new()),
        Err(why) => (String::new(), String::new(), why.clone()),
    };
}

/// Loft CI couldn't run ticket #n's CI run (`why`): not the code's failure, so no Change round. The Delivery stalls for
/// the user, and Resume asks for the CI run again. The line for the reply.
fn loft_ci_cant(state: &AppState, d: &Delivery, n: i64, why: &str) -> String {
    let Some(d) = update(state, &d.repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            t.loft_ci_error = why.into();
        }
    }) else {
        return String::new();
    };
    stall(state, &d, "loft_ci", vec![n], None, None);
    let name = d.ticket(n).map(|t| tag(&d, t)).unwrap_or_default();
    format!("\nLoft CI couldn't run the CI run of {name}: {}. The Delivery stalled for the user: Resume asks for it again.", why.trim_end_matches('.'))
}

/// Follows the CI runs of `d`'s tickets that wait for one: a green one is the ticket's pass, a red one its part of the
/// Change round, with each command that failed and the end of its log; one that failed for the machine (a prepare
/// command, a command it doesn't have, a timeout) stalls the Delivery for the user. One Loft stopped in the middle of (a restart),
/// cancelled (a pause), or whose record is gone, is asked for again; one Loft couldn't run stalls the Delivery for the user. The caller holds
/// the repo's publish lock. The lines for the reply, empty when nothing changed.
async fn follow_loft_ci(state: &AppState, d: &Delivery) -> Result<String, String> {
    let mut out = String::new();
    let waiting: Vec<i64> = d.tickets.iter().filter(|t| waits_for_loft_ci(t) && t.loft_ci_error.is_empty()).map(|t| t.number).collect();
    for n in waiting {
        // Read again: the ticket before may have closed it, sent it back, or stalled the Delivery.
        let Some(d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten().filter(|d| d.state == "running") else { break };
        let Some(t) = d.ticket(n).filter(|t| waits_for_loft_ci(t) && t.loft_ci_error.is_empty()) else { continue };
        let run = crate::loft_ci::get(state, &t.loft_ci);
        let machine = run.as_ref().and_then(crate::loft_ci::CiRun::environment).map(|(_, why)| why);
        out += &match run {
            Some(r) if matches!(r.state.as_str(), "queued" | "running") => continue,
            Some(r) if r.state == "passed" => loft_ci_passed(state, &d, n, &r).await?,
            // The machine's failure, not the code's: no Change round, the user sees what failed.
            Some(_) if machine.is_some() => loft_ci_cant(state, &d, n, machine.as_deref().unwrap_or_default()),
            Some(r) if r.state == "failed" => loft_ci_failed(state, &d, n, &r).await?,
            // Cancelled while its Delivery was paused: asked for again now it runs.
            Some(r) if r.state != "cancelled" && r.error.as_deref() != Some(crate::loft_ci::INTERRUPTED) => loft_ci_cant(state, &d, n, r.error.as_deref().unwrap_or("its CI run ended in an error")),
            _ => ask_loft_ci_again(state, &d, n).await?,
        };
    }
    Ok(out)
}

/// Asks Loft CI again for ticket #n's CI run, on the commit of its last one (or, with none recorded, the one a submit
/// would take: [`ci_commit`]): Loft stopped in the middle of it, or couldn't run it. One Loft can't ask for stalls the
/// Delivery again. The line for the reply.
async fn ask_loft_ci_again(state: &AppState, d: &Delivery, n: i64) -> Result<String, String> {
    let Some(t) = d.ticket(n) else { return Ok(String::new()) };
    // Loft couldn't tell at the submit whether the project has Loft CI, and it has none: the ticket waits as it would
    // have without it.
    if !t.loft_ci_error.is_empty() && t.loft_ci.is_empty() && matches!(loft_ci_on(state, d).await, Ok(false)) {
        let ci = ci_per_ticket(state, d);
        let d = update(state, &d.repo, d.spec, |d| {
            if let Some(t) = d.ticket_mut(n) {
                t.verdicts.remove(LOFT_CI);
                t.loft_ci_error.clear();
                if ci {
                    t.verdicts.entry("ci".into()).or_insert_with(|| "pending".into());
                }
            }
        })
        .ok_or("The Delivery record couldn't be saved.")?;
        let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
        let name = tag(&d, t);
        if t.verdicts.values().all(|v| v == "pass") {
            let closed = finish(state, &d, n).await?;
            return Ok(format!("\nProject {} has no Loft CI, so {name} needs no CI run.{closed}", d.project.trim()));
        }
        return Ok(format!("\nProject {} has no Loft CI, so {name} needs no CI run: it waits for {}.", d.project.trim(), still_waits(t)));
    }
    let (sha, why) = match (crate::loft_ci::get(state, &t.loft_ci), t.commits.last()) {
        (Some(run), _) => (run.sha, String::new()),
        (None, Some(last)) => ci_commit(state, d, last).await,
        (None, None) => return Ok(String::new()),
    };
    let asked = loft_ci_request(state, d, n, &sha, Replaces::run(""), false).await;
    let d = update(state, &d.repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            set_loft_ci(t, &sha, &asked);
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let name = d.ticket(n).map(|t| tag(&d, t)).unwrap_or_default();
    Ok(match asked {
        Ok(_) if why.is_empty() => format!("\nLoft CI runs the checks of {name} again, on `{}`.", short(&sha)),
        Ok(_) => format!("\nLoft CI runs the checks of {name} again, {why}."),
        Err(why) => loft_ci_cant(state, &d, n, &why),
    })
}

/// Why the CI run of a slow command was cancelled: the user picked Cancel and run again.
pub(crate) const RUN_AGAIN: &str = "the user cancelled it to run it again";

/// **Cancel and run again**: the user cancels CI run `id`, which runs, and another of the same commit takes its place,
/// the next to start. Every ticket and final review that waited for it waits for the new one, so its cancel is no result
/// to any of them: no Change round, no stall. The new run is asked for first: when Loft can't, nothing is cancelled.
/// The new run's id, None when it was run again already (a second click). Err says why not.
pub(crate) async fn run_ci_again(state: &AppState, id: &str) -> Result<Option<String>, String> {
    let waiting = || state.db.all_deliveries().unwrap_or_default().into_iter().filter(|d| waits_on_ci_run(d, id)).collect::<Vec<_>>();
    // Its Delivery's lock, held as a submit or a review does: a second click waits for the first, and nothing follows
    // the cancelled run meanwhile.
    let repo = waiting().into_iter().next().map(|d| d.repo);
    let _held = match &repo {
        Some(repo) => Some(state.publish_locks.of(repo).lock_owned().await),
        None => None,
    };
    let all = waiting();
    let run = crate::loft_ci::get(state, id).ok_or("The CI run isn't recorded any more.")?;
    let Some(d) = all.first() else {
        return match crate::loft_ci::cancelled_why(state, id) {
            Some(why) if why == RUN_AGAIN => Ok(None),
            _ if run.state == "running" => Err("No Delivery waits for this CI run, so Loft doesn't run it again.".into()),
            _ => Err(format!("The CI run is {}, so there's nothing to cancel.", run.state)),
        };
    };
    if run.state != "running" {
        return Err(format!("The CI run is {}, so there's nothing to cancel.", run.state));
    }
    // 0: the final review's.
    let n = d.tickets.iter().find(|t| t.loft_ci == id && waits_for_loft_ci(t)).map_or(0, |t| t.number);
    // The whole recipe again when this run was one: a final review may wait for it beside a ticket.
    let new = loft_ci_request(state, d, n, &run.sha, Replaces::again(id), !run.partial()).await?.id;
    // It passed meanwhile: that is its result.
    if new == id {
        return Err("The CI run just passed, so there's nothing to cancel.".into());
    }
    for d in &all {
        update(state, &d.repo, d.spec, |d| {
            if takes_final_run(d) && d.final_loft_ci == id {
                d.final_loft_ci = new.clone();
            }
            for t in d.tickets.iter_mut().filter(|t| t.loft_ci == id && waits_for_loft_ci(t)) {
                t.loft_ci = new.clone();
            }
        });
    }
    // The new one too, when what waited for it no longer does.
    cancel_ci_runs(state, [id, new.as_str()].into_iter(), RUN_AGAIN);
    Ok(Some(new))
}

/// Ticket #n's CI run `run` passed: it closes when its reviewers (and its CI on GitHub, when it waits for it too)
/// passed. A run that passed only when Loft ran it again from scratch marks the checks that failed first flaky, in the
/// Delivery's record with the CI on GitHub's, once per commit. The lines for the reply.
async fn loft_ci_passed(state: &AppState, d: &Delivery, n: i64, run: &crate::loft_ci::CiRun) -> Result<String, String> {
    let at = crate::db::now();
    let flaky: Vec<crate::db::Flaky> = run.flaky().iter().map(|c| crate::db::Flaky { at: at.clone(), head: run.sha.clone(), job: format!("Loft CI: {c}"), url: String::new(), tickets: vec![n] }).collect();
    let d = update(state, &d.repo, d.spec, |d| {
        for f in &flaky {
            if !d.flaky.iter().any(|k| k.head == f.head && k.job == f.job) {
                d.flaky.push(f.clone());
            }
        }
        if let Some(t) = d.ticket_mut(n) {
            t.verdicts.insert(LOFT_CI.into(), "pass".into());
            if !waits_for_ci(t) {
                t.ci_since.clear();
            }
            t.logged(LOFT_CI, "pass", "");
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
    let name = tag(&d, t);
    let flaky = list_of(&run.flaky().iter().map(|c| format!("`{c}`")).collect::<Vec<_>>());
    let timed_out = list_of(&run.timed_out_before().iter().map(|c| format!("`{c}`")).collect::<Vec<_>>());
    let why = match (flaky.is_empty(), timed_out.is_empty()) {
        (true, false) => format!("its CI run passed on `{}` when Loft ran it again alone: {timed_out} ran past its timeout the first time, beside another CI run", short(&run.sha)),
        // Run again alone for the timeout, the build kept: not from scratch.
        (false, false) => format!("its CI run passed on `{}` when Loft ran it again alone: {timed_out} ran past its timeout the first time, beside another CI run, and {flaky} failed first, so the Delivery marks it flaky", short(&run.sha)),
        (true, true) => format!("its CI run passed on `{}`", short(&run.sha)),
        (false, true) => format!("its CI run passed on `{}` only when Loft ran it again from scratch: {flaky} failed first, so the Delivery marks it flaky", short(&run.sha)),
    };
    // The checks it skipped by their paths aren't green: they never ran.
    let why = run.skipped_text().map_or(why.clone(), |skipped| format!("{why}, {skipped}"));
    if t.verdicts.values().any(|v| v != "pass") {
        return Ok(format!("\n{name}: {why}. It waits for {}.", still_waits(t)));
    }
    let closed = finish(state, &d, n).await?;
    Ok(format!("\n{name}: {why}.{closed}"))
}

/// What failed in CI run `run`, for the Dev: the names of its commands that did, what Loft says of its first attempt
/// (empty for one), and each command with the end of its log.
fn loft_ci_failure(state: &AppState, run: &crate::loft_ci::CiRun) -> (String, String, String) {
    let failed: Vec<(usize, &crate::loft_ci::CommandRun)> = run.commands.iter().enumerate().filter(|(_, c)| matches!(c.state.as_str(), "failed" | "timed_out")).collect();
    let checks = failed.iter().map(|(_, c)| format!("`{}`", c.name)).collect::<Vec<_>>().join(", ");
    let logs: Vec<String> = failed
        .iter()
        .map(|(i, c)| {
            let how = if c.state == "timed_out" { format!("ran past its timeout of {}", c.timeout) } else { c.exit_code.map_or("failed".to_string(), |code| format!("exited with {code}")) };
            let tail = crate::loft_ci::log_tail(state, &run.id, *i, LOFT_CI_LOG_LINES);
            format!("### `{}` ({how})\n\n```sh\n{}\n```\n\nThe end of its log:\n\n```\n{tail}\n```", c.name, c.run.trim_end())
        })
        .collect();
    let timed_out = list_of(&run.timed_out_before().iter().map(|c| format!("`{c}`")).collect::<Vec<_>>());
    let again = match run.first.is_some() {
        true if !timed_out.is_empty() => format!(" {timed_out} ran past its timeout the first time, beside another CI run: Loft ran it again alone, and it failed."),
        true => " Loft ran it again from scratch, with the build removed, and it failed again.".to_string(),
        false => String::new(),
    };
    (checks, again, logs.join("\n\n"))
}

/// Ticket #n's CI run `run` failed: posted on the PR, and each command that failed, with the end of its log, is Loft
/// CI's part of the ticket's Change round. While its reviews run it waits for them, so the Dev gets one list with their
/// notes; once every reviewer passed it's a Change round of its own. The lines for the reply.
async fn loft_ci_failed(state: &AppState, d: &Delivery, n: i64, run: &crate::loft_ci::CiRun) -> Result<String, String> {
    let t = d.ticket(n).ok_or("The ticket left the Delivery record.")?;
    let name = tag(d, t);
    let (checks, again, logs) = loft_ci_failure(state, run);
    let mut posted = String::new();
    if let Some(pr) = d.pr {
        let body = format!("**Loft CI** failed on `{}`, ticket {name}: {checks}.", short(&run.sha));
        posted = match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/issues/{pr}/comments", d.repo), Some(json!({ "body": body }))).await {
            Ok(_) => label_issue(state, &d.repo, pr, "changes-requested").await.err().map(|e| format!(" Posted on #{pr}, but {e}.")).unwrap_or_default(),
            Err(e) => format!(" Couldn't post it on #{pr}: {e}."),
        };
    }
    // The branch's newest commit, or another with the same content, isn't the ticket's own.
    let whose = if t.commits.iter().any(|c| run.sha.starts_with(&c.to_ascii_lowercase())) { "the ticket's commit" } else { "which has the ticket's code" };
    let notes = format!(
        "Loft CI failed on `{}`, {whose}: {checks}.{again} Run the command in your clone to see it fail, fix it, and submit again.\n\n{}",
        short(&run.sha),
        logs
    );
    let d = update(state, &d.repo, d.spec, |d| {
        if let Some(t) = d.ticket_mut(n) {
            t.verdicts.insert(LOFT_CI.into(), "changes".into());
            t.asks.insert(LOFT_CI.into(), notes.clone());
            t.logged(LOFT_CI, "changes", &format!("Failed: {checks}"));
            t.ci_since.clear();
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    if d.ticket(n).is_some_and(step_open) {
        return Ok(format!("\nLoft CI failed on {name} ({checks}).{posted} It waits for its reviewers: the Dev gets the failure with their notes, in one list."));
    }
    let back = change_round(state, &d, n).await?;
    Ok(format!("\nLoft CI failed on {name} ({checks}).{posted}{back}"))
}

/// [`follow_ci_or`] for every CI `d`'s tickets wait for: their CI on GitHub, then their CI runs. A GitHub or Loft CI
/// error is logged and counts as nothing: the poller tries again. `waiting` when nothing changed.
async fn follow_cis_or(state: &AppState, d: &Delivery, waiting: &str) -> String {
    let mut out = if d.tickets.iter().any(waits_for_ci) { follow_ci_or(state, d, "").await } else { String::new() };
    let d = state.db.get_delivery(&d.repo, d.spec).ok().flatten().unwrap_or_else(|| d.clone());
    if d.state == "running" && d.tickets.iter().any(waits_for_loft_ci) {
        out += &follow_loft_ci(state, &d).await.unwrap_or_else(|e| {
            tracing::warn!("delivery {}#{}: Loft CI: {e}", d.repo, d.spec);
            String::new()
        });
    }
    if out.is_empty() { waiting.to_string() } else { out }
}

/// Whether Loft follows the CI of `d`'s ready PR: its reviews passed and Loft marked the spec PR (or a
/// standalone ticket's PR) ready, so only its CI is left before the Delivery is done.
pub(crate) fn follows_ready_ci(d: &Delivery) -> bool {
    d.state == "ready" && d.final_ci == "following" && !d.local && d.pr.is_some()
}

/// The states of a Delivery on GitHub that end when its PR merges or closes: every one past planned and not ended,
/// a ready one only while Loft follows its CI (a done one waits on the user's merge, its Needs you item gone then).
const ENDS_WITH_PR: [&str; 7] = ["running", "stalled", "paused", "final_review", "final_fixes", "needs_human", "ready"];

/// "merged" or "closed" when Loft's card of `d`'s PR says it merged or closed, by what the PR poller last read:
/// no GitHub read of its own. None with no PR, a plan kept in Loft, a PR still open, or one GitHub no longer has.
/// Of several cards of one PR (one per agent), a merged one, else the one read last.
fn pr_ended<'a>(prs: &'a [crate::db::PullRequest], d: &Delivery) -> Option<&'a str> {
    let n = d.pr.filter(|_| !d.local)?;
    let p = prs.iter().filter(|p| p.slug.eq_ignore_ascii_case(&d.repo) && p.number == n && !p.gone).max_by_key(|p| (p.state == "merged", p.checked_at.clone()))?;
    matches!(p.state.as_str(), "merged" | "closed").then_some(p.state.as_str())
}

/// Settles `d` when its PR merged or closed ([`pr_ended`]), in whatever state it was: stalled, paused, running or in its
/// final review, it would stay so for ever, in Live work and Needs you. Its stall goes with it, so nothing resumes it
/// (not the user, the Lead, nor Loft after a restart), and nobody is woken: as Pause does, the runs still working on
/// its steps are stopped and its Delivery wakes still queued are dropped. The caller holds the repo's publish lock,
/// or runs at start-up before anything else. Whether it settled.
fn settle_if_pr_ended(state: &AppState, d: &Delivery, prs: &[crate::db::PullRequest]) -> bool {
    pr_ended(prs, d).is_some_and(|how| settle(state, d, how))
}

/// "merged" or "closed" when GitHub says `d`'s PR merged or closed, asked now: the card may not have been read since
/// Loft started. None while it's open, or with no PR or a plan kept in Loft.
async fn pr_ended_on_github(state: &AppState, d: &Delivery) -> Result<Option<&'static str>, String> {
    let Some(n) = d.pr.filter(|_| !d.local) else { return Ok(None) };
    let p = crate::github::get(state, &format!("/repos/{}/pulls/{n}", d.repo)).await.map_err(|e| format!("couldn't read {} #{n} on GitHub: {e}", pr_name(d)))?;
    Ok(if p["merged"] == true || p["merged_at"].is_string() { Some("merged") } else if p["state"] == "closed" { Some("closed") } else { None })
}

/// Whether `d` settles now that its PR merged or closed (`how`): in one of [`ENDS_WITH_PR`]'s states, or, when its spec
/// PR merged, in any state not ended yet, a planned one or a done one waiting on that merge too.
fn settles(d: &Delivery, how: &str) -> bool {
    let ends = ENDS_WITH_PR.contains(&d.state.as_str()) && (d.state != "ready" || follows_ready_ci(d));
    ends || how == "merged" && !d.standalone && !d.local && !matches!(d.state.as_str(), "settled" | "merged")
}

/// Settles `d`, whose PR merged or closed (`how`), as [`settle_if_pr_ended`] says. Whether it settled.
fn settle(state: &AppState, d: &Delivery, how: &str) -> bool {
    if !settles(d, how) {
        return false;
    }
    let was = d.state.clone();
    let settled = update(state, &d.repo, d.spec, |d| {
        d.state = "settled".into();
        ended(d);
        (d.final_ci, d.final_ci_since, d.final_ci_fix) = (String::new(), String::new(), String::new());
        (d.resume_to, d.stall_reason, d.stalled_at, d.stall_resets_at) = (String::new(), String::new(), String::new(), String::new());
        (d.stalled_on, d.stall_ask, d.quiet) = (vec![], None, false);
    });
    let Some(settled) = settled else { return false };
    tracing::info!("delivery {}#{}: settled ({was}): {} #{} {how}", d.repo, d.spec, pr_name(d), d.pr.unwrap_or_default());
    if d.ended_at.is_empty() {
        shut_team_devices(state, &settled);
    }
    // Settled first: the stopped runs' ends then find nothing to stall.
    let (stopped, _) = drop_wakes(state, &settled);
    stop_runs(state, &stopped, &format!("Run stopped: its Delivery's PR {how}."));
    true
}

/// Whether Loft still has to close what `d`'s spec PR left open when it merged ([`close_merged`]).
fn closes_on_merge(d: &Delivery) -> bool {
    !d.standalone && !d.local && !d.merge_closed
}

/// Settles every Delivery whose PR merged or closed ([`settle_if_pr_ended`]), and closes what a merged spec PR left
/// open ([`close_merged`]), even of one already settled, each under its repo's publish lock.
async fn settle_ended_prs(state: &AppState) {
    let Ok(prs) = state.db.list_pull_requests(None) else { return };
    let due = |d: &Delivery| pr_ended(&prs, d).is_some_and(|how| settles(d, how) || how == "merged" && closes_on_merge(d));
    let due: Vec<Delivery> = state.db.all_deliveries().unwrap_or_default().into_iter().filter(due).collect();
    for d in due {
        let _held = state.publish_locks.of(&d.repo).lock_owned().await;
        // Read again under the lock: a submit or a review may have changed it.
        let Some(d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten() else { continue };
        settle_if_pr_ended(state, &d, &prs);
        if pr_ended(&prs, &d) == Some("merged") && closes_on_merge(&d)
            && let Some(d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten()
        {
            close_merged(state, &d).await;
        }
    }
}

/// `d`'s spec PR merged, into whatever base: GitHub closes the issues a PR's `Closes #` names only on a merge into the
/// default branch, so Loft closes the spec and each of its tickets still open on GitHub as completed, with a comment
/// naming the PR, takes `in-progress` off them and marks their Loft issues done. One already closed gets no comment.
/// A ticket in another repo (a sub-issue there) is left alone, open or not: it keeps its Owner, and its number names
/// another issue in the spec's repo. Done once (`merge_closed`): a GitHub error leaves it for the next tick, which doesn't post a comment again on an
/// issue whose close failed after it. The caller holds the repo's publish lock.
async fn close_merged(state: &AppState, d: &Delivery) {
    let Some(pr) = d.pr else { return };
    let comment = format!("Closed by Loft: the spec PR #{pr} merged.");
    let mut issues = vec![d.spec];
    let here = |t: &DeliveryTicket| t.repo.trim().is_empty();
    issues.extend(d.tickets.iter().filter(|t| here(t)).map(|t| t.number).filter(|&n| n != d.spec));
    let mut failed = vec![];
    for n in issues {
        if let Err(e) = close_on_merge(state, d, n, &comment).await {
            failed.push(e);
        }
    }
    if !failed.is_empty() {
        tracing::warn!("delivery {}#{}: its spec PR #{pr} merged, but {}: the next tick tries again", d.repo, d.spec, failed.join("; "));
        return;
    }
    let open: Vec<i64> = d.tickets.iter().filter(|t| here(t) && t.state != "closed").map(|t| t.number).collect();
    let Some(closed) = update(state, &d.repo, d.spec, |d| {
        d.merge_closed = true;
        for t in d.tickets.iter_mut().filter(|t| here(t)) {
            t.state = "closed".into();
        }
        d.current = None;
    }) else {
        return;
    };
    for n in open {
        sweep_ended(state, &closed, n);
    }
    tracing::info!("delivery {}#{}: its spec PR #{pr} merged: the spec and its tickets are closed", d.repo, d.spec);
    state.emit(crate::state::Event::Issues { project: d.project.trim().to_string() });
}

/// Closes issue #n of `d`'s spec, as [`close_merged`] says, when it's still open on GitHub. One GitHub no longer has
/// is fine.
async fn close_on_merge(state: &AppState, d: &Delivery, n: i64, comment: &str) -> Result<(), String> {
    let repo = d.repo.as_str();
    let i = match crate::github::get(state, &format!("/repos/{repo}/issues/{n}")).await {
        Ok(i) => i,
        Err(e) if crate::github::is_gone(&e) => return Ok(()),
        Err(e) => return Err(format!("couldn't read #{n}: {e}")),
    };
    if i["state"] != "open" {
        return Ok(());
    }
    let note = format!("Closed by Loft: the spec PR #{} merged", d.pr.unwrap_or_default());
    match crate::planning::comment_and_close(state, &d.project, repo, n, &i, comment, "merge_comment", "loft", &note).await {
        Ok(Some(e)) => tracing::warn!("delivery {repo}#{}: #{n} is closed, but Loft {e}", d.spec),
        Ok(None) => {}
        Err(crate::planning::CloseFailed::Comment(e)) => return Err(format!("couldn't comment on #{n}: {e}")),
        Err(crate::planning::CloseFailed::Close(e)) => return Err(format!("couldn't close #{n}: {e}")),
    }
    Ok(())
}

/// Follows the CI of `d`'s ready PR, on its head commit on GitHub, once that includes the Dev's last CI fix. Green,
/// or no CI at all, and the Delivery is done: the user is told the PR can be merged. Red is a final round for the
/// Dev with the failure's log, like the final Code Review's. A PR merged or closed meanwhile leaves nothing to follow: the Delivery is settled. The caller holds the repo's publish lock. The lines for the reply, empty when
/// nothing changed.
async fn follow_ready_ci(state: &AppState, d: &Delivery) -> Result<String, String> {
    if !follows_ready_ci(d) {
        return Ok(String::new());
    }
    let (repo, spec, pr) = (d.repo.as_str(), d.spec, d.pr.unwrap_or_default());
    let p = match crate::github::get(state, &format!("/repos/{repo}/pulls/{pr}")).await {
        Ok(p) => p,
        Err(e) if crate::github::is_gone(&e) => Value::Null,
        Err(e) => return Err(e.to_string()),
    };
    if p["state"] != "open" {
        let settled = update(state, repo, spec, |d| {
            (d.state, d.final_ci, d.final_ci_since, d.final_ci_fix) = ("settled".into(), String::new(), String::new(), String::new());
            ended(d);
        });
        if let Some(settled) = settled.filter(|_| d.ended_at.is_empty()) {
            shut_team_devices(state, &settled);
        }
        return Ok(format!("\nThe ready {} merged or closed: Loft stopped following its CI.", final_tag(d)));
    }
    let head = p["head"]["sha"].as_str().ok_or_else(|| format!("GitHub gave PR #{pr} no head commit"))?.to_string();
    // A fix not on the PR yet: its checks are still the red commit's. Like a ticket's (`follow_ci`), it waits for the
    // push, and past the grace it stalls the final fixes.
    if !d.final_ci_fix.is_empty() && !includes(state, repo, &head, &d.final_ci_fix).await.map_err(|e| e.to_string())? {
        if !past_grace(&d.final_ci_since, ci_grace(state, d)) {
            return Ok(String::new());
        }
        let fix = short(&d.final_ci_fix).to_string();
        let back = update(state, repo, spec, |d| {
            d.state = "final_fixes".into();
            (d.final_ci, d.final_ci_since, d.final_ci_fix) = ("fixing".into(), String::new(), String::new());
        })
        .ok_or("The Delivery record couldn't be saved.")?;
        stall(state, &back, "ci_missing", vec![], None, None);
        return Ok(format!("\nThe ready {} doesn't have the CI fix `{fix}`, so Loft can't follow its CI: the Delivery stalled.", final_tag(d)));
    }
    // Exhaustive like `follow_ci`'s: what stalls a ticket's CI stalls the ready PR's too.
    let grace = ci_grace(state, d);
    // No check yet counts from the later of the CI start and Loft's first sight of this head: a push moves the clock.
    let seen = head_seen(state, d, &head)?;
    let since = d.final_ci_since.as_str().max(seen.as_str());
    let (ci, on_draft) = Box::pin(ready_ci_of(state, d, &head, since, grace)).await.map_err(|e| e.to_string())?;
    let ci = rerun_pending(d, ci, grace);
    if let Some(stuck) = queue_clock(state, d, &ci)? {
        return Ok(ci_queued_stall(state, d, &stuck, vec![]));
    }
    match ci {
        Ci::Running | Ci::Queued(_) => Ok(String::new()),
        Ci::Billing(runs) => billing_block(state, d, &runs, vec![]).await,
        Ci::Infra(runs, steps) => infra_failed(state, d, &runs, &steps, &head, vec![]).await,
        ci @ (Ci::Green | Ci::Absent | Ci::NoneRan) => {
            let why = match ci {
                Ci::Green => format!("its CI is green on `{}`", short(&head)),
                Ci::NoneRan => format!("no CI ran on `{}`, though the repo has workflows", short(&head)),
                _ => "the repo runs no CI on its branch".to_string(),
            };
            if d.final_rounds > 0 {
                let _ = crate::github::request(state, reqwest::Method::DELETE, &format!("/repos/{repo}/issues/{}/labels/changes-requested", d.pr.unwrap_or_default()), None).await;
            }
            // Said on the PR and the card, like a ticket's: with CI mode `at the end` it's the only CI check. Green only
            // on Loft's re-run is marked flaky (or an infrastructure failure) before the done summary is written.
            let said = if matches!(ci, Ci::NoneRan) { no_ci_ran(state, d, &[], &head, grace, on_draft).await? } else { String::new() };
            let said = if matches!(ci, Ci::Green) { reran_passed(state, d, &head, vec![])? + &said } else { said };
            // The done summary says what it spent, all of it.
            let runs = read_minutes(state, d).await;
            update(state, repo, spec, |d| {
                (d.final_ci, d.final_ci_since, d.final_ci_fix) = (String::new(), String::new(), String::new());
                d.infra = None;
                if let Some(runs) = runs {
                    d.actions_runs = runs;
                }
            })
            .ok_or("The Delivery record couldn't be saved.")?;
            done(state, repo, spec);
            Ok(format!("{said}\nThe ready {}: {why}, so the user is told it can be merged.", final_tag(d)))
        }
        Ci::Red(runs, statuses, logs, steps) => {
            if let Some(out) = rerun_once(state, d, &runs, &statuses, &steps, &head).await? {
                return Ok(out);
            }
            let (names, log) = failure_of(state, repo, &runs, &statuses, &logs).await;
            ready_ci_failed(state, d, &head, &names, &failed_again(d, &head, &runs, log)).await
        }
    }
}

/// [`follow_ready_ci`] for a reply: its lines, empty when nothing changed. A GitHub error is logged and counts
/// as nothing: the poller tries again.
pub(crate) async fn follow_ready_ci_or(state: &AppState, d: &Delivery) -> String {
    follow_ready_ci(state, d).await.unwrap_or_else(|e| {
        tracing::warn!("delivery {}#{}: CI of the ready PR: {e}", d.repo, d.spec);
        String::new()
    })
}

/// The CI of `d`'s ready PR failed on commit `head`: a final round for the Dev with the failure's log, counted
/// against `max_rounds` like the final Code Review's, and the last one waits for the user. The PR stays ready,
/// and Loft follows its CI again once the Dev submits the fix. The lines for the reply.
async fn ready_ci_failed(state: &AppState, d: &Delivery, head: &str, names: &[String], log: &str) -> Result<String, String> {
    let limit = max_rounds(state, &d);
    let (pr, what) = (d.pr.unwrap_or_default(), final_tag(d));
    let checks = names.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ");
    let body = format!("**CI** failed on `{}`, the newest commit of the ready {}: {checks}.", short(head), pr_name(d));
    let posted = match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/issues/{pr}/comments", d.repo), Some(json!({ "body": body }))).await {
        Ok(_) => label_issue(state, &d.repo, pr, "changes-requested").await.err().map(|e| format!(" Posted on #{pr}, but {e}.")).unwrap_or_default(),
        Err(e) => format!(" Couldn't post it on #{pr}: {e}."),
    };
    let dev = state.db.get_agent(&d.dev).ok().flatten().or_else(|| builder(state, d, &d.dev));
    let rounds = d.final_rounds + 1;
    let stuck = rounds >= limit || dev.is_none();
    let notes = format!("The CI failed on `{}`, the newest commit of the {} `{}`, after Loft marked the {} ready. Failed: {checks}.\n\n{log}", short(head), branch_name(d), d.branch, pr_name(d));
    let d = update(state, &d.repo, d.spec, |d| {
        d.final_rounds = rounds;
        d.final_change_rounds.push(ChangeRound::now(&["ci"]));
        d.state = if stuck { "needs_human" } else { "final_fixes" }.into();
        (d.final_ci, d.final_ci_since, d.final_ci_fix) = ("fixing".into(), String::new(), String::new());
        d.last_notes = notes.clone();
        if let Some(dev) = &dev {
            d.dev = dev.id.clone();
        }
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    let Some(dev) = dev.filter(|_| !stuck) else {
        let why = needs_human(state, &d, None, rounds, &notes).await;
        let because = if rounds >= limit { format!("That's round {rounds} of changes on it") } else { "Nobody can fix it: the team has no Dev and the agent that planned it is gone".to_string() };
        return Ok(format!("\nThe CI failed on the ready {what} ({checks}).{posted} {because}, so it waits for the user now{why}."));
    };
    crate::agents::wake_on_ticket(state, &dev.id, &ticket_key(&d, None), true, fixes_brief(state, &d), wake_for(&d, Step::FinalFixes { round: rounds }));
    Ok(format!("\nThe CI failed on the ready {what} ({checks}).{posted} {} is fixing it in a final round ({rounds} of {limit}), and Loft follows the CI again after.", dev.name))
}

/// Follows the CI of every running Delivery's tickets that wait for it, and of every ready PR, on a tick of its
/// own: a ticket closes, or goes back to the Dev, within a minute of its CI finishing, without waiting for the
/// PR card's poll or spending an agent's run.
pub async fn ci_poller(state: AppState) {
    let mut tick = tokio::time::interval(CI_EVERY);
    // A hosted machine wakes from sleep with ticks missed: one look then, not one per missed tick.
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    crate::github::as_source("delivery", async {
        loop {
            tick.tick().await;
            follow_all(&state).await;
        }
    })
    .await
}

/// One tick of `ci_poller`.
pub(crate) async fn follow_all(state: &AppState) {
    // First: what ended with its PR has no wait, stall or CI left to follow.
    Box::pin(settle_ended_prs(state)).await;
    wake_closed_waits(state).await;
    // The quiet restart stalls GitHub kept from resuming at start-up.
    let quiet = state.db.deliveries_in_state("stalled").unwrap_or_default().into_iter().filter(quiet_restart).map(|d| (d.repo, d.spec)).collect();
    // Boxed, as the bigger steps below are: the poll's future stays small (a test awaiting it on Windows' stack).
    Box::pin(resume_after_restart(state, quiet)).await;
    for d in state.db.deliveries_in_state("running").unwrap_or_default() {
        if d.local || !d.tickets.iter().any(|t| waits_for_ci(t) || waits_for_loft_ci(t)) {
            continue;
        }
        let _held = state.publish_locks.of(&d.repo).lock_owned().await;
        // Read again under the lock: a submit or a review may have changed it.
        let Some(mut d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten() else { continue };
        // A ticket the approval of the first recipe didn't move (Loft stopped in the middle) moves now, before the mark
        // cancels the CI on GitHub it waits for.
        if left_off_first_recipe(&d) {
            let moved = onto_first_recipe(state, &d).await;
            if !moved.is_empty() {
                tell_moved(state, &d, &moved);
            }
            let Some(fresh) = state.db.get_delivery(&d.repo, d.spec).ok().flatten().filter(|d| d.state == "running") else { continue };
            d = fresh;
        }
        if d.tickets.iter().any(waits_for_ci) {
            match Box::pin(follow_ci(state, &d)).await {
                Ok(line) if !line.is_empty() => tracing::info!("delivery {}#{}: {}", d.repo, d.spec, line.trim()),
                Ok(_) => {}
                Err(e) if e.starts_with("GitHub paused") => {}
                Err(e) => tracing::warn!("delivery {}#{}: CI: {e}", d.repo, d.spec),
            }
        }
        // Then its CI runs, on the Delivery as the CI on GitHub left it.
        let Some(d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten().filter(|d| d.state == "running") else { continue };
        match Box::pin(follow_loft_ci(state, &d)).await {
            Ok(line) if !line.is_empty() => tracing::info!("delivery {}#{}: {}", d.repo, d.spec, line.trim()),
            Ok(_) => {}
            Err(e) => tracing::warn!("delivery {}#{}: Loft CI: {e}", d.repo, d.spec),
        }
    }
    // The PRs whose every check Loft CI ran before the ready step: that run ended, so they go ready or back to the Dev.
    for d in state.db.deliveries_in_state("running").unwrap_or_default() {
        if d.local || d.final_loft_ci.is_empty() || !takes_final_run(&d) || waits_for_whole_run(state, &d) {
            continue;
        }
        let _held = state.publish_locks.of(&d.repo).lock_owned().await;
        let Some(d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten().filter(takes_final_run) else { continue };
        match Box::pin(crate::planning::after_tickets(state, &d)).await {
            Ok(Some(line)) if !line.trim().is_empty() => tracing::info!("delivery {}#{}: {}", d.repo, d.spec, line.trim()),
            Ok(_) => {}
            Err(e) => tracing::warn!("delivery {}#{}: {e}", d.repo, d.spec),
        }
    }
    for d in state.db.deliveries_in_state("ready").unwrap_or_default() {
        if !follows_ready_ci(&d) {
            continue;
        }
        let _held = state.publish_locks.of(&d.repo).lock_owned().await;
        let Some(d) = state.db.get_delivery(&d.repo, d.spec).ok().flatten() else { continue };
        match Box::pin(follow_ready_ci(state, &d)).await {
            Ok(line) if !line.is_empty() => tracing::info!("delivery {}#{}: {}", d.repo, d.spec, line.trim()),
            Ok(_) => {}
            Err(e) if e.starts_with("GitHub paused") => {}
            Err(e) => tracing::warn!("delivery {}#{}: CI of the ready PR: {e}", d.repo, d.spec),
        }
    }
    follow_minutes(state).await;
    // The branches whose commits skip GitHub's workflows, and the runs GitHub started on them all the same.
    Box::pin(crate::skip_checks::follow(state)).await;
}

/// The states of a Delivery in work, besides a ready one that follows its PR's CI (see [`counts_minutes`]).
pub(crate) const IN_WORK: [&str; 6] = ["running", "stalled", "paused", "final_review", "final_fixes", "needs_human"];

/// Whether the poller reads the Actions minutes of `d`'s branch: a Delivery on GitHub in work. A done one stays
/// `ready` after its PR merges, so it's left out: `follow_ready_ci` made its last read when it was done.
fn counts_minutes(d: &Delivery) -> bool {
    !d.local && !d.branch.is_empty() && (IN_WORK.contains(&d.state.as_str()) || follows_ready_ci(d))
}

/// The Actions minutes of `d`'s branch now (see [`crate::actions::of_branch`]), or None when they didn't change
/// or GitHub couldn't say: the next read tries again.
async fn read_minutes(state: &AppState, d: &Delivery) -> Option<std::collections::BTreeMap<String, crate::actions::RunMinutes>> {
    state.rt.lock().unwrap().actions_read.insert(format!("{}#{}", d.repo, d.spec), std::time::Instant::now());
    match crate::actions::of_branch(state, &d.repo, &d.branch, &d.created_at, &d.actions_runs).await {
        Ok(runs) => Some(runs).filter(|r| *r != d.actions_runs),
        Err(e) => {
            tracing::warn!("delivery {}#{}: Actions minutes: {e}", d.repo, d.spec);
            None
        }
    }
}

/// Reads the Actions minutes of each Delivery that counts them and wasn't read in the last `ACTIONS_EVERY`, and
/// saves the ones that changed.
async fn follow_minutes(state: &AppState) {
    let in_work = IN_WORK.iter().chain(&["ready"]).flat_map(|s| state.db.deliveries_in_state(s).unwrap_or_default());
    for d in in_work.filter(counts_minutes) {
        let due = state.rt.lock().unwrap().actions_read.get(&format!("{}#{}", d.repo, d.spec)).is_none_or(|at| at.elapsed() >= ACTIONS_EVERY);
        if !due {
            continue;
        }
        let Some(runs) = read_minutes(state, &d).await else { continue };
        let _held = state.publish_locks.of(&d.repo).lock_owned().await;
        update(state, &d.repo, d.spec, |d| d.actions_runs = runs);
    }
}

/// The mirror's catch-up: closes the tickets whose close failed after they passed, then moves the Dev of a
/// running Delivery on when it builds nothing (a start that failed).
pub(crate) async fn retry(state: &AppState, repo: &str) {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    clear_closed_blockers(state, repo).await;
    for d in state.db.deliveries_in(repo, "running").unwrap_or_default() {
        for t in d.tickets.iter().filter(|t| t.state == "closing") {
            match finish(state, &d, t.number).await {
                Ok(line) => tracing::info!("delivery {repo}#{}: {}", d.spec, line.trim()),
                Err(e) => tracing::warn!("delivery {repo}#{}: {e}", d.spec),
            }
        }
        let d = state.db.get_delivery(repo, d.spec).ok().flatten().unwrap_or(d);
        let waits = |s: &str| d.tickets.iter().any(|t| t.state == s);
        let fix_due = d.tickets.iter().any(|t| t.state == "changes" && !building(&d, builder_id(&d, t)));
        let in_review = d.tickets.iter().filter(|t| t.state == "review").count();
        let next_due = lead_of(state, &d).is_none() && !waits("started") && !waits("needs_human") && in_review <= 1 && next_ticket(state, &d).is_some();
        if fix_due || next_due {
            let line = advance(state, repo, d.spec).await;
            tracing::info!("delivery {repo}#{}: {}", d.spec, line.trim());
        }
    }
}

/// Why a Delivery that isn't stalled or paused can't be resumed.
fn not_resumable(d: &Delivery) -> String {
    let what = subject(d);
    match d.state.as_str() {
        "planned" => format!("{what} hasn't started: Start delivery starts it."),
        "running" | "final_review" | "final_fixes" => format!("{what} isn't stalled or paused: an agent is working on its step, so there's nothing to resume."),
        _ => format!("{what} is done: every review passed, so there's nothing to resume."),
    }
}

/// Resume's first look at what was done while the Delivery stalled: its tickets closed by hand (on GitHub,
/// or Loft issues done or cancelled in a plan kept in Loft) are marked closed. The Delivery as it is now,
/// and those tickets. The caller holds the repo's publish lock.
async fn reconcile(state: &AppState, d: &Delivery) -> Result<(Delivery, Vec<i64>), String> {
    let open: Vec<i64> = d.tickets.iter().filter(|t| t.state != "closed" && (d.local || t.repo.is_empty())).map(|t| t.number).collect();
    let mut closed = vec![];
    if open.is_empty() {
        return Ok((d.clone(), closed));
    }
    if d.local {
        for t in d.tickets.iter().filter(|t| open.contains(&t.number)) {
            if let Ok(Some(x)) = state.db.get_task(&t.id)
                && matches!(x.status.as_str(), "done" | "cancelled")
            {
                closed.push(t.number);
            }
        }
    } else if d.standalone {
        let i = crate::github::get(state, &format!("/repos/{}/issues/{}", d.repo, d.spec)).await.map_err(|e| format!("couldn't read #{} on GitHub: {e}", d.spec))?;
        if i["state"] == "closed" {
            closed.push(d.spec);
        }
    } else {
        let subs = crate::github::get(state, &format!("/repos/{}/issues/{}/sub_issues?per_page=100", d.repo, d.spec)).await.map_err(|e| format!("couldn't read spec #{}'s tickets on GitHub: {e}", d.spec))?;
        // A sub-issue in another repo closes through the blocker poll ([`clear_closed_blockers`]).
        let own = |x: &&Value| crate::planning::repo_of(x, &d.repo).eq_ignore_ascii_case(&d.repo);
        closed = subs.as_array().into_iter().flatten().filter(own).filter(|x| x["state"] == "closed").filter_map(|x| x["number"].as_i64()).filter(|n| open.contains(n)).collect();
    }
    if closed.is_empty() {
        return Ok((d.clone(), closed));
    }
    let d = update(state, &d.repo, d.spec, |d| {
        for n in &closed {
            if let Some(t) = d.ticket_mut(*n) {
                t.state = "closed".into();
            }
        }
        if d.current.is_some_and(|n| closed.contains(&n)) {
            d.current = None;
        }
    })
    .ok_or("the Delivery record couldn't be saved")?;
    Ok((d, closed))
}

/// Whether a commit message carries `trailer` (`Refs #41`, not `Refs #410`).
fn has_trailer(message: &str, trailer: &str) -> bool {
    message.match_indices(trailer).any(|(i, _)| !message[i + trailer.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// The commits on the Delivery's branch whose message carries `trailer`, pushed after the newest of `known`
/// (the last submit's commits): "`abc1234` Subject" each, oldest first. Read on GitHub, or for a plan kept
/// in Loft in the project's own repo.
async fn branch_commits(state: &AppState, d: &Delivery, trailer: &str, known: &[String]) -> Result<Vec<String>, String> {
    let list: Vec<(String, String)> = if d.local {
        // Each repo's branch in turn: its commits are newest first, and the trailer tells the tickets apart.
        let mut all = vec![];
        // A repo with no base has no spec branch yet: none of its tickets started.
        for (r, _) in repos_of(d).into_iter().filter(|(_, base)| !base.is_empty()) {
            let dir = repo_dir(state, &d.project, &r)?;
            let log = git(&dir, &["log", "-n", "200", "--format=%H%x1f%B%x1e", &format!("refs/heads/{}", d.branch)]).await?;
            all.extend(log.split('\x1e').filter_map(|c| c.trim().split_once('\x1f').map(|(sha, m)| (sha.to_string(), m.to_string()))));
        }
        all
    } else {
        let v = crate::github::get(state, &format!("/repos/{}/commits?sha={}&per_page=100", d.repo, d.branch)).await.map_err(|e| e.to_string())?;
        v.as_array().into_iter().flatten().filter_map(|c| Some((c["sha"].as_str()?.to_string(), c["commit"]["message"].as_str().unwrap_or("").to_string()))).collect()
    };
    let known = |sha: &str| {
        let sha = sha.to_lowercase();
        known.iter().any(|k| !k.is_empty() && (sha.starts_with(k.as_str()) || k.starts_with(&sha)))
    };
    // Newest first: back to the last submit.
    let mut found: Vec<String> = list.iter().take_while(|(sha, _)| !known(sha)).filter(|(_, m)| has_trailer(m, trailer)).map(|(sha, m)| format!("`{}` {}", short(sha), m.lines().next().unwrap_or("").trim())).collect();
    found.reverse();
    Ok(found)
}

/// The "this is a resume" section a Resume wake adds to the role brief: why the step stopped (`stopped`, a
/// clause), and what's already done.
fn resume_section(stopped: &str, done: &[String]) -> String {
    let done = done.iter().map(|l| format!("\n- {l}")).collect::<String>();
    format!("\n\nThis is a resume: {stopped}, and the user pressed Resume. Pick the work up where it stopped instead of starting over.{done}")
}

/// What a Resume wake to the Dev on ticket `t` says is done: its commits found on the branch, and its
/// changes rounds.
async fn build_done(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> Vec<String> {
    let mut done = vec![];
    if t.rounds > 0 {
        let at = if d.local { "its Loft issue".to_string() } else { format!("the {}", pr_name(d)) };
        let last = t.commits.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ");
        done.push(format!("Its reviewers asked for changes {} time(s); their notes are on {at}. You last submitted {last}.", t.rounds));
    }
    let since = if t.commits.is_empty() { "" } else { " since then" };
    done.push(match branch_commits(state, d, &refs(d, t), &t.commits).await {
        Ok(c) if c.is_empty() => format!("No commit with `{}` is on the {} `{}`{since} yet.", refs(d, t), branch_name(d), d.branch),
        Ok(c) => format!("Already on the {} `{}`{since}, with `{}`: {}. Check them, finish what's missing, then submit all the ticket's commits.", branch_name(d), d.branch, refs(d, t), c.join(", ")),
        Err(e) => format!("Loft couldn't read the {} ({e}): check what's already on it yourself.", branch_name(d)),
    });
    done
}

/// The Dev brief for the final Code Review's fixes, for a Resume: the Code reviewer's notes are on the spec
/// PR (or the spec's Loft issue), since Loft doesn't keep them.
pub(crate) fn fixes_brief(state: &AppState, d: &Delivery) -> String {
    let follow_ups = follow_up_rules(state, d, "mcp__loft__submit_ticket", if d.standalone { "ticket" } else { "spec" }, None);
    let limit = max_rounds(state, &d);
    // None yet after a Resume on a final review that waited for the user: its rounds start over.
    let rounds = if d.final_rounds > 0 { format!(" (round {} of {limit})", d.final_rounds) } else { String::new() };
    let runner = suite_runner(d, used_loft_ci(d));
    if d.final_ci == "fixing" {
        let notes = if d.last_notes.trim().is_empty() { String::new() } else { format!("\n\n{}", d.last_notes.trim()) };
        return format!(
            "[Loft Delivery: {about}] This is not a message from the user. You are the Dev on this Delivery: the CI failed on the {pname} https://github.com/{repo}/pull/{pr} after Loft marked it ready, so this is a final round of changes{rounds}, like one from the final Code Review.{notes}\n\n\
             Fix it on the {bname} `{branch}` with new commits, each ending with `Refs #{spec}`. {push} Then call `mcp__loft__submit_ticket` with {pr} and the new commits, oldest first. The PR stays ready; Loft follows its CI again until it's green.\n{suite}{no_wait}{follow_ups}- {own}",
            about = subject(d),
            pname = pr_name(d),
            repo = d.repo,
            pr = d.pr.unwrap_or_default(),
            bname = branch_name(d),
            branch = d.branch,
            spec = d.spec,
            own = own_rules("build and check the work", &final_arg(&d)),
            no_wait = no_ci_wait(d, "submit"),
            push = one_push(state, d, None, runner),
            suite = no_whole_suite(runner),
        );
    }
    if whole_run_red(d) {
        let notes = if d.last_notes.trim().is_empty() { String::new() } else { format!("\n\n{}", d.last_notes.trim()) };
        return format!(
            "[Loft Delivery: {about}] This is not a message from the user. You are the Dev on this Delivery: Loft CI failed on the {pname} https://github.com/{repo}/pull/{pr} before Loft marked it ready, so this is a final round of changes{rounds}, like one from the final Code Review.{notes}\n\n\
             Fix it on the {bname} `{branch}` with new commits, each ending with `Refs #{spec}`. {push} Then call `mcp__loft__submit_ticket` with {pr} and the new commits, oldest first. The PR stays a draft until Loft CI passes every check.\n{suite}{no_wait}{follow_ups}- {own}",
            about = subject(d),
            pname = pr_name(d),
            repo = d.repo,
            pr = d.pr.unwrap_or_default(),
            bname = branch_name(d),
            branch = d.branch,
            spec = d.spec,
            own = own_rules("build and check the work", &final_arg(&d)),
            no_wait = no_ci_wait(d, "submit"),
            push = one_push(state, d, None, runner),
            suite = no_whole_suite(runner),
        );
    }
    if d.local {
        return format!(
            "[Loft Delivery: {about}] This is not a message from the user. You are the Dev on this Delivery: fix what the Code reviewer asked for on the spec branch `{branch}`{rounds}. Its notes are its last note on the spec's Loft issue {spec_id}.\n\
             Fix them on that branch with new commits, each ending with `Refs {spec_id}`. {push} Then call `mcp__loft__submit_ticket` with \"{spec_id}\" and the new commits, oldest first.\n{follow_ups}- {own}",
            about = subject(d),
            branch = d.branch,
            spec_id = d.spec_id,
            own = own_rules("build and check the work", &final_arg(&d)),
            push = one_push(state, d, None, runner),
        );
    }
    let pr = d.pr.unwrap_or_default();
    format!(
        "[Loft Delivery: {about}] This is not a message from the user. You are the Dev on this Delivery: fix what the Code reviewer asked for on the {pname} https://github.com/{repo}/pull/{pr}{rounds}. Its notes are its last comment there.\n\
         Fix them on the {bname} `{branch}` with new commits, each ending with `Refs #{spec}`. {push} Then call `mcp__loft__submit_ticket` with {pr} and the new commits, oldest first.\n{suite}{no_wait}{follow_ups}- {own}",
        about = subject(d),
        pname = pr_name(d),
        repo = d.repo,
        bname = branch_name(d),
        branch = d.branch,
        spec = d.spec,
        own = own_rules("build and check the work", &final_arg(&d)),
        no_wait = no_ci_wait(d, "submit"),
        push = one_push(state, d, None, runner),
        suite = no_whole_suite(runner),
    )
}

/// The agent building the Delivery's tickets: its Dev, or whoever builds them now when it's gone.
fn dev_of(state: &AppState, d: &Delivery, agent: &str) -> Result<crate::db::Agent, String> {
    state.db.get_agent(agent).ok().flatten().or_else(|| builder(state, d, &d.dev)).ok_or_else(|| "Nothing was resumed: the team has no Dev and the agent that planned the spec is gone.".to_string())
}

/// Whether a ticket of `d`, or its final review, waits for the user after too many changes rounds: Resume
/// gives it a fresh set of rounds.
pub(crate) fn waits_for_user(d: &Delivery) -> bool {
    d.state == "needs_human" || (d.state == "running" && d.tickets.iter().any(|t| t.state == "needs_human"))
}

/// Whether the Loft issue `t` is the one blocked by `d`'s ticket (or final review) waiting for the user: its
/// Needs you item offers Resume.
pub(crate) fn blocked_by_rounds(d: &Delivery, t: &crate::db::Task) -> bool {
    if !waits_for_user(d) {
        return false;
    }
    let ticket = d.tickets.iter().find(|x| x.state == "needs_human");
    if d.local {
        return t.id == if d.state == "needs_human" { d.spec_id.as_str() } else { ticket.map_or("", |x| x.id.as_str()) };
    }
    let n = if d.state == "needs_human" { Some(d.spec) } else { ticket.map(|x| x.number) };
    t.github.as_ref().is_some_and(|g| g.repo.eq_ignore_ascii_case(&d.repo) && Some(g.number) == n)
}

/// Takes label `name` off issue or PR #n; one that's gone already is fine.
pub(crate) async fn unlabel_issue(state: &AppState, slug: &str, n: i64, name: &str) -> Result<(), String> {
    match crate::github::request(state, reqwest::Method::DELETE, &format!("/repos/{slug}/issues/{n}/labels/{name}"), None).await {
        Err(e) if !crate::github::is_gone(&e) => Err(format!("couldn't take `{name}` off #{n}: {e}")),
        _ => Ok(()),
    }
}

/// The ticket's (with None the spec's, or the standalone ticket's) Loft issue goes back to in progress, if
/// `needs_human` blocked it.
fn unblock(state: &AppState, d: &Delivery, t: Option<&DeliveryTicket>) {
    let limit = max_rounds(state, &d);
    if let Some(mut x) = loft_issue(state, d, t).filter(|x| x.status == "blocked") {
        x.error.clear();
        crate::tasks::set_status(state, &mut x, "in_progress", "user", Some(&format!("Resumed by you: a fresh {limit} rounds of changes")));
    }
}

/// Resume on a ticket or final review waiting for the user after too many changes rounds, once they looked
/// at it: its rounds start over, `needs-human` comes off the ticket (or the spec PR), its Loft issue is
/// unblocked, and the Dev is woken with the last changes notes. The ticket is built again (the Delivery goes
/// back to its final fixes), and the Delivery carries on as usual. A ticket closed by hand meanwhile is
/// marked closed, and the next one starts. The line saying what it did.
async fn resume_needs_human(state: &AppState, d: Delivery) -> Result<String, String> {
    let limit = max_rounds(state, &d);
    let (d, closed) = reconcile(state, &d).await.map_err(|e| format!("Nothing was resumed: {e}."))?;
    let (repo, spec) = (d.repo.clone(), d.spec);
    // The ticket waiting for the user, or with None the final review.
    let waiting = if d.state == "needs_human" { Some(None) } else { d.tickets.iter().find(|t| t.state == "needs_human").cloned().map(Some) };
    let Some(t) = waiting else {
        // Its ticket was closed by hand meanwhile: on to the next one.
        let names = closed.iter().filter_map(|n| d.ticket(*n)).map(|t| tag(&d, t)).collect::<Vec<_>>().join(", ");
        let line = if !d.tickets.is_empty() && d.tickets.iter().all(|t| t.state == "closed") {
            crate::planning::after_tickets(state, &d).await.unwrap_or_else(|e| Some(format!("\nBut {e}: Loft tries again on its next poll."))).unwrap_or_default()
        } else {
            advance(state, &repo, spec).await
        };
        return Ok(format!("Resumed {}. Closed by hand meanwhile, so marked closed: {names}.{}", subject(&d), line.replace('\n', " ").trim_end()));
    };
    let dev = dev_of(state, &d, t.as_ref().map_or(&d.dev, |t| builder_id(&d, t)))?;
    let what = t.as_ref().map_or_else(|| final_tag(&d), |t| tag(&d, t));
    let rounds = t.as_ref().map_or(d.final_rounds, |t| t.rounds);
    // A ticket resumes with its own notes; `last_notes` is the Delivery's latest, whichever ticket it was on.
    let notes = t.as_ref().map_or(&d.last_notes, |t| &t.notes).trim().to_string();
    let saved = update(state, &repo, spec, |d| {
        match &t {
            Some(t) => {
                if let Some(t) = d.ticket_mut(t.number) {
                    (t.rounds, t.state) = (0, "started".into());
                    t.verdicts.clear();
                    t.ci_since.clear();
                }
                d.current = Some(t.number);
            }
            None => (d.final_rounds, d.state) = (0, "final_fixes".into()),
        }
        d.dev = dev.id.clone();
    })
    .ok_or("Nothing was resumed: the Delivery record couldn't be saved.")?;
    let unlabelled = if d.local {
        String::new()
    } else {
        let on = t.as_ref().map_or(d.pr.unwrap_or(d.spec), |t| t.number);
        unlabel_issue(state, &repo, on, "needs-human").await.err().map(|e| format!(" But Loft {e}.")).unwrap_or_default()
    };
    unblock(state, &d, t.as_ref());

    // The brief: the role's, the resume section, and the notes that asked for the last changes.
    let at = match (&t, d.local) {
        (Some(t), true) => format!("its Loft issue {}", t.id),
        (None, true) => format!("the spec's Loft issue {}", d.spec_id),
        _ => format!("the {} https://github.com/{repo}/pull/{}", pr_name(&d), d.pr.unwrap_or_default()),
    };
    let stopped = format!("{what} waited for the user after {rounds} rounds of changes; they looked at it, so it gets a fresh {limit} rounds");
    let notes = if t.is_none() && (d.final_ci == "fixing" || whole_run_red(&d)) {
        // The CI fixes brief carries the failure and its log.
        String::new()
    } else if notes.is_empty() {
        format!("\n\nLoft doesn't have the last notes asking for changes: read them on {at}.")
    } else {
        format!("\n\nThe last notes asking for changes, also on {at}:\n\n{notes}")
    };
    let line = match &t {
        Some(t) => {
            let done = build_done(state, &d, t).await;
            let t = saved.ticket(t.number).expect("just saved");
            let brief = format!("{}{}{notes}", dev_brief(state, &saved, t).await, resume_section(&stopped, &done));
            crate::agents::resume_on_ticket(state, &dev.id, &ticket_key(&saved, Some(t.number)), brief, wake_for(&saved, Step::Build { ticket: t.number, round: 0 }));
            format!(" {} is fixing {what} again, with a fresh {limit} rounds of changes.", dev.name)
        }
        None => {
            let brief = format!("{}{}{notes}", fixes_brief(state, &saved), resume_section(&stopped, &[]));
            crate::agents::resume_on_ticket(state, &dev.id, &ticket_key(&saved, None), brief, wake_for(&saved, Step::FinalFixes { round: 0 }));
            if saved.final_ci == "fixing" {
                format!(" {} is fixing the CI of the ready PR, with a fresh {limit} rounds of changes; then Loft follows the CI again.", dev.name)
            } else if whole_run_red(&saved) {
                format!(" {} is fixing the checks Loft CI ran before the PR goes ready, with a fresh {limit} rounds of changes; then Loft CI runs them all again.", dev.name)
            } else {
                format!(" {} is fixing what the final Code Review found, with a fresh {limit} rounds of changes; then the Code reviewer looks again.", dev.name)
            }
        }
    };
    Ok(format!("Resumed {}.{line}{unlabelled}", subject(&saved)))
}

/// Resume on a stalled or paused Delivery. It first reconciles what was done meanwhile (tickets closed by hand), then
/// wakes only the role its step waits on, with its role brief and a "this is a resume" section: the Dev for a
/// ticket being built or the final fixes, the reviewers whose verdict is still pending, the Code reviewer for
/// the final review, or the next ticket's builder when nothing is in flight. The Delivery goes back to the
/// state it stalled or paused in, so a stall's Needs you item goes. A ticket or final review waiting for the user gets a fresh
/// set of rounds instead (`resume_needs_human`). Anything else is refused, saying why. The line saying what it
/// did.
pub async fn resume(state: &AppState, repo: &str, spec: i64) -> Result<String, String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or_else(|| format!("Spec #{spec} on {repo} has no Delivery."))?;
    // The spec's Owner on GitHub, read now as Start reads it (the mirror may not have seen it yet). Someone else: their
    // Loft delivers it, until it comes back. Nobody (opened to the team): Loft's user becomes its Owner again, with its
    // open tickets, as Start does on a spec with no Owner. Only for one Resume could resume.
    let resumable = matches!(d.state.as_str(), "stalled" | "paused") || waits_for_user(&d);
    let again = |e: String| format!("Nothing was resumed: {e}. Resume tries again.");
    let owner = if resumable { owner_on_github(state, &d).await.map_err(again)? } else { Owner::Mine };
    if let Owner::Other(owner) = &owner {
        return Err(format!("Nothing was resumed: {} is delivered by @{owner}, its Owner on GitHub, so their Loft delivers it. To resume it here, take it over on the spec's page first (Take over).", subject(&d)));
    }
    let claimed = if let Owner::Nobody(login) = owner {
        let subs = spec_subs(state, repo, spec).await.map_err(again)?;
        claim_spec(state, repo, spec, &Claim { login, subs }).await.map_err(again)?;
        format!(" You are the Owner of spec #{spec} on GitHub now, so this Loft delivers it.")
    } else {
        String::new()
    };
    // Back from another Owner, or from the team: the tickets that pause freed are in play here again, so they're
    // `in-progress` again.
    let d = if d.state == "paused" && held(&d) {
        for t in d.tickets.iter().filter(|t| held_out(t)) {
            label_in_progress(state, &d, t.number).await.map_err(again)?;
        }
        update(state, repo, spec, |d| (d.taken_by, d.kept_label, d.opened) = (String::new(), vec![], false)).ok_or("Nothing was resumed: the Delivery record couldn't be saved.")?
    } else {
        d
    };
    resume_held(state, repo, spec, d, &mut vec![]).await.map(|line| line + &claimed)
}

/// [`resume`] of `d`, read under the repo's publish lock, which the caller holds. The tickets whose step it woke
/// again go in `resumed`, also when it fails part way.
async fn resume_held(state: &AppState, repo: &str, spec: i64, d: Delivery, resumed: &mut Vec<i64>) -> Result<String, String> {
    // Paused by a new Owner while stalled or waiting for the user ([`owner_lost`]): back to that, and resumed as such.
    let back = |d: &Delivery| {
        let mut b = d.clone();
        b.unstall();
        b
    };
    let d = if d.state == "paused" && (!d.stall_reason.is_empty() || waits_for_user(&back(&d))) {
        update(state, repo, spec, |d| if d.stall_reason.is_empty() { d.unstall() } else { d.state = "stalled".into() }).ok_or("Nothing was resumed: the Delivery record couldn't be saved.")?
    } else {
        d
    };
    if d.state == "stalled" && d.stall_reason == "loft_ci" {
        return resume_loft_ci(state, d).await;
    }
    if d.state == "stalled" && crate::db::ci_stall(&d.stall_reason) {
        return resume_ci(state, d).await;
    }
    if waits_for_user(&d) {
        return resume_needs_human(state, d).await;
    }
    let stalled = match d.state.as_str() {
        "stalled" => format!("the Delivery stalled because {}", stall_why(&d.stall_reason, &d.stall_resets_at)),
        "paused" => "the user paused the Delivery, and Loft stopped the work on its step".to_string(),
        _ => return Err(not_resumable(&d)),
    };
    let (d, closed) = reconcile(state, &d).await.map_err(|e| format!("Nothing was resumed: {e}."))?;
    let closed = match closed.as_slice() {
        [] => String::new(),
        ns => format!(" Closed by hand meanwhile, so marked closed: {}.", ns.iter().filter_map(|n| d.ticket(*n)).map(|t| tag(&d, t)).collect::<Vec<_>>().join(", ")),
    };
    let unstall = |f: &dyn Fn(&mut Delivery)| {
        update(state, repo, spec, |d| {
            d.unstall();
            f(d);
        })
        .ok_or("Nothing was resumed: the Delivery record couldn't be saved.")
    };
    let line = match d.resume_to.as_str() {
        "final_review" => {
            let cr = team_role(state, &d, "code_reviewer").ok_or("Nothing was resumed: the team has no Code reviewer any more, so nobody can do the final review.")?;
            let d = unstall(&|_| {})?;
            // Pause cancelled its CI run.
            start_final_loft_ci(state, &d);
            if let Some(q) = asking(&d, None, "code_reviewer") {
                still_waits_line(state, &d, q)
            } else {
                let brief = format!("{}{}", final_brief(state, &d, &cr), resume_section(&stalled, &answer_done(&d, None, "code_reviewer")));
                crate::agents::resume_on_ticket(state, &cr.id, &ticket_key(&d, None), brief, wake_for(&d, Step::FinalReview { round: d.final_rounds }));
                format!(" {} (Code reviewer) is doing the final review again.", cr.name)
            }
        }
        "final_fixes" if asking(&d, None, "dev").is_some() => {
            let d = unstall(&|_| {})?;
            asking(&d, None, "dev").map(|q| still_waits_line(state, &d, q)).unwrap_or_default()
        }
        "final_fixes" => {
            let dev = dev_of(state, &d, &d.dev)?;
            let mut done = answer_done(&d, None, "dev");
            let trailer = if d.local { format!("Refs {}", d.spec_id) } else { format!("Refs #{}", d.spec) };
            let found = match branch_commits(state, &d, &trailer, &[]).await {
                Ok(c) if c.is_empty() => format!("No commit with `{trailer}` is on the {} yet.", branch_name(&d)),
                Ok(c) => format!("On the {} with `{trailer}` (this round's fixes, or earlier rounds'): {}.", branch_name(&d), c.join(", ")),
                Err(e) => format!("Loft couldn't read the {} ({e}): check what's already on it yourself.", branch_name(&d)),
            };
            done.push(found);
            let d = unstall(&|d| d.dev = dev.id.clone())?;
            let brief = format!("{}{}", fixes_brief(state, &d), resume_section(&stalled, &done));
            crate::agents::resume_on_ticket(state, &dev.id, &ticket_key(&d, None), brief, wake_for(&d, Step::FinalFixes { round: d.final_rounds }));
            let what = if d.final_ci == "fixing" { "the CI of the ready PR" } else if whole_run_red(&d) { "the checks Loft CI ran before the PR goes ready" } else { "what the final Code Review found" };
            format!(" {} is fixing {what} again.", dev.name)
        }
        _ => {
            let inflight: Vec<DeliveryTicket> = d.tickets.iter().filter(|t| matches!(t.state.as_str(), "started" | "review" | "closing")).cloned().collect();
            // A stall on named tickets resumes those: the others' steps never stopped (or were resumed already).
            let stuck: Vec<&DeliveryTicket> = inflight.iter().filter(|t| d.state != "stalled" || d.stalled_on.is_empty() || d.stalled_on.contains(&t.number)).collect();
            let mut lines = String::new();
            for t in &stuck {
                lines += &resume_ticket(state, repo, spec, t, &stalled).await?;
                resumed.push(t.number);
            }
            if stuck.is_empty() && !inflight.is_empty() {
                // The tickets it stalled on aren't in flight any more (closed by hand meanwhile): the others never stopped.
                unstall(&|_| {})?;
                lines = format!(" Nobody needed waking: {} kept going.", list_of(&inflight.iter().map(|t| tag(&d, t)).collect::<Vec<_>>()));
            }
            if !inflight.is_empty() {
                lines
            } else {
                // Nothing in flight: the next ticket, or what comes after the last one.
                let d = unstall(&|_| {})?;
                if !d.tickets.is_empty() && d.tickets.iter().all(|t| t.state == "closed") {
                    crate::planning::after_tickets(state, &d).await.unwrap_or_else(|e| Some(format!("\nBut {e}: Loft tries again on its next poll."))).unwrap_or_default()
                } else {
                    advance(state, repo, spec).await
                }
            }
        }
    };
    Ok(format!("Resumed {}.{closed}{}", subject(&d), line.replace('\n', " ").trim_end()))
}

/// Resume on a Delivery stalled on its CI for something only the user can fix (a Billing block, or GitHub's
/// infrastructure failing twice), once they fixed it: Loft asks GitHub to re-run the failed jobs of those workflow
/// runs (no new push) and follows that CI again; failed so again, it stalls again. A CI queued too long has nothing
/// to re-run: Loft follows it again, and it stalls again if it's still queued `CI_QUEUE_MINUTES` later. No agent is woken for the CI,
/// since the stall stopped none: only a ticket whose step stalled meanwhile is resumed as usual. A re-run GitHub
/// refuses (one already re-run on GitHub, or a run too old to re-run) resumes it all the same, saying so: the CI is
/// followed again, and its old failed checks staying past the grace stall it again. The caller holds the repo's
/// publish lock. The line saying what it did.
async fn resume_ci(state: &AppState, d: Delivery) -> Result<String, String> {
    let (repo, spec) = (d.repo.clone(), d.spec);
    let (billing, queued) = (d.stall_reason == "billing", d.stall_reason == "ci_queued");
    let runs = if billing { d.billing.as_ref().map(|b| b.runs.clone()) } else if queued { None } else { d.infra.as_ref().map(|f| f.runs.clone()) }.unwrap_or_default();
    let refused = if queued { None } else { rerun_failed(state, &repo, &runs).await.err() };
    // A CI run Loft CI couldn't run, whose stall joined this one: asked for again too.
    let loft_again: Vec<i64> = d.tickets.iter().filter(|t| waits_for_loft_ci(t) && !t.loft_ci_error.is_empty()).map(|t| t.number).collect();
    let stuck: Vec<DeliveryTicket> = d.tickets.iter().filter(|t| d.stalled_on.contains(&t.number) && matches!(t.state.as_str(), "started" | "review" | "closing") && !waits_for_ci(t) && !loft_again.contains(&t.number)).cloned().collect();
    let saved = update(state, &repo, spec, |d| {
        d.unstall();
        if queued {
            d.ci_queued_since = crate::db::now();
        }
        let rerun_at = if billing { d.billing.as_mut().map(|b| &mut b.rerun_at) } else if queued { None } else { d.infra.as_mut().map(|f| &mut f.rerun_at) };
        if let Some(at) = rerun_at {
            *at = crate::db::now();
        }
    })
    .ok_or("Nothing was resumed: the Delivery record couldn't be saved.")?;
    let again = if billing { "if GitHub still refuses them for billing" } else { "if they fail for GitHub's infrastructure again" };
    let rerun = match (runs.as_slice(), &refused) {
        _ if queued => format!(" Loft follows the CI again and gives its queued jobs another {CI_QUEUE_MINUTES} minutes to start; still queued then, it stalls again."),
        (_, Some(e)) => format!(" {e}. Loft follows the CI again all the same, in case the jobs were re-run on GitHub; {again} or nothing re-runs them, it stalls again."),
        ([], None) => " Loft found no workflow run to re-run: re-run the failed jobs on GitHub, and Loft follows the CI again.".to_string(),
        ([r], None) => format!(" Loft asked GitHub to re-run the failed jobs of workflow run {r} and follows the CI again; {again}, it stalls again."),
        (rs, None) => format!(" Loft asked GitHub to re-run the failed jobs of workflow runs {} and follows the CI again; {again}, it stalls again.", list_of(&rs.iter().map(i64::to_string).collect::<Vec<_>>())),
    };
    let mut lines = String::new();
    for n in loft_again {
        let d = state.db.get_delivery(&repo, spec).map_err(|e| e.to_string())?.ok_or("Nothing was resumed: the Delivery record is gone.")?;
        lines += &ask_loft_ci_again(state, &d, n).await?;
    }
    // A ticket the approval of the first recipe didn't move waited for a CI on GitHub the mark cancels: it moves now.
    if left_off_first_recipe(&saved) {
        let d = state.db.get_delivery(&repo, spec).map_err(|e| e.to_string())?.ok_or("Nothing was resumed: the Delivery record is gone.")?;
        let moved = onto_first_recipe(state, &d).await;
        if !moved.is_empty() {
            lines += &format!("\n{}{moved}", MOVED);
        }
    }
    let stalled = if billing {
        "the Delivery stalled while GitHub Actions was blocked by billing, and this ticket's step stopped meanwhile"
    } else if queued {
        "the Delivery stalled while its CI sat queued without starting, and this ticket's step stopped meanwhile"
    } else {
        "the Delivery stalled while GitHub's infrastructure failed its CI, and this ticket's step stopped meanwhile"
    };
    for t in &stuck {
        lines += &resume_ticket(state, &repo, spec, t, stalled).await?;
    }
    let in_flight = saved.tickets.iter().any(|t| matches!(t.state.as_str(), "started" | "review" | "closing"));
    if saved.state == "running" && !in_flight {
        lines += &advance(state, &repo, spec).await;
    }
    Ok(format!("Resumed {}.{rerun}{}", subject(&saved), lines.replace('\n', " ").trim_end()))
}

/// Resume on a Delivery stalled on Loft CI, once the user fixed what kept it from running: Loft asks again for the CI
/// run of each ticket it couldn't run (one it still can't stalls it again). No agent is woken for those, since the
/// stall stopped none: only a ticket whose step stalled meanwhile is resumed as usual. The caller holds the repo's
/// publish lock. The line saying what it did.
async fn resume_loft_ci(state: &AppState, d: Delivery) -> Result<String, String> {
    let (repo, spec) = (d.repo.clone(), d.spec);
    let again: Vec<i64> = d.tickets.iter().filter(|t| waits_for_loft_ci(t) && !t.loft_ci_error.is_empty()).map(|t| t.number).collect();
    let stuck: Vec<DeliveryTicket> = d.tickets.iter().filter(|t| d.stalled_on.contains(&t.number) && matches!(t.state.as_str(), "started" | "review" | "closing") && !again.contains(&t.number)).cloned().collect();
    let saved = update(state, &repo, spec, |d| {
        // The run of every check before the ready step: its next try asks for a new one.
        if !std::mem::take(&mut d.final_loft_ci_error).is_empty() {
            d.final_loft_ci.clear();
        }
        d.unstall();
    })
    .ok_or("Nothing was resumed: the Delivery record couldn't be saved.")?;
    if saved.state == "running" && !saved.tickets.is_empty() && saved.tickets.iter().all(|t| t.state == "closed") {
        let line = crate::planning::after_tickets(state, &saved).await.unwrap_or_else(|e| Some(format!("\nBut {e}: Loft tries again on its next poll."))).unwrap_or_default();
        return Ok(format!("Resumed {}.{}", subject(&saved), line.replace('\n', " ").trim_end()));
    }
    let mut lines = String::new();
    for n in again {
        let d = state.db.get_delivery(&repo, spec).map_err(|e| e.to_string())?.ok_or("Nothing was resumed: the Delivery record is gone.")?;
        lines += &ask_loft_ci_again(state, &d, n).await?;
    }
    for t in &stuck {
        lines += &resume_ticket(state, &repo, spec, t, "the Delivery stalled while Loft CI couldn't run a CI run, and this ticket's step stopped meanwhile").await?;
    }
    let in_flight = saved.tickets.iter().any(|t| matches!(t.state.as_str(), "started" | "review" | "closing"));
    if saved.state == "running" && !in_flight {
        lines += &advance(state, &repo, spec).await;
    }
    Ok(format!("Resumed {}.{}", subject(&saved), lines.replace('\n', " ").trim_end()))
}

/// Resume on one ticket of a stalled or paused Delivery that was in flight: wakes whoever its step waits on.
async fn resume_ticket(state: &AppState, repo: &str, spec: i64, t: &DeliveryTicket, stalled: &str) -> Result<String, String> {
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or("Nothing was resumed: the Delivery record is gone.")?;
    let unstall = |f: &dyn Fn(&mut Delivery)| {
        update(state, repo, spec, |d| {
            d.unstall();
            f(d);
        })
        .ok_or("Nothing was resumed: the Delivery record couldn't be saved.")
    };
    let t = d.ticket(t.number).cloned().unwrap_or_else(|| t.clone());
    // Whoever still waits for the user's answer isn't woken: the answer does it.
    let still: String = open_questions(&d, Some(t.number)).map(|q| still_waits_line(state, &d, q)).collect();
    let line = if t.state == "started" && !still.is_empty() || waits_for_answers(&d, &t) {
                unstall(&|_| {})?;
                still
    } else if t.state == "started" {
                let dev = dev_of(state, &d, builder_id(&d, &t))?;
                let mut done = build_done(state, &d, &t).await;
                done.extend(answer_done(&d, Some(t.number), "dev"));
                let d = unstall(&|d| d.dev = dev.id.clone())?;
                let brief = format!("{}{}", dev_brief(state, &d, &t).await, resume_section(stalled, &done));
                crate::agents::resume_on_ticket(state, &dev.id, &ticket_key(&d, Some(t.number)), brief, wake_for(&d, Step::Build { ticket: t.number, round: t.rounds }));
                format!(" {} is building {} again.", dev.name, tag(&d, &t))
    } else if t.state == "review" {
                let pending: Vec<&str> = crate::project_settings::REVIEWER_ROLES.iter().map(|(r, _)| *r).filter(|r| t.verdicts.get(*r).is_some_and(|v| v == "pending") && asking(&d, Some(t.number), r).is_none()).collect();
                let reviewers = pending
                    .iter()
                    .map(|r| reviewer(state, &d, &t, r).map(|a| (*r, a)).ok_or_else(|| format!("Nothing was resumed: {} waits for a {} verdict, and the team has no {0} any more.", tag(&d, &t), crate::planning::role_label(r))))
                    .collect::<Result<Vec<_>, _>>()?;
                let d = unstall(&|d| {
                    if let Some(t) = d.ticket_mut(t.number) {
                        t.reviewers.extend(reviewers.iter().map(|(r, a)| (r.to_string(), a.id.clone())));
                    }
                })?;
                if reviewers.is_empty() && asks_changes(&t) {
                    // Every verdict is in and some asked for changes: the step ends in its Change round.
                    change_round(state, &d, t.number).await?
                } else if reviewers.is_empty() && t.verdicts.iter().any(|(r, v)| is_ci(r) && v != "pass") {
                    // Every reviewer passed it: its CI may be done by now, else Loft keeps following it. A CI run Loft
                    // couldn't run is asked for again.
                    let again = if waits_for_loft_ci(&t) && !t.loft_ci_error.is_empty() { ask_loft_ci_again(state, &d, t.number).await? } else { String::new() };
                    let d = state.db.get_delivery(repo, spec).ok().flatten().unwrap_or(d);
                    again + &follow_cis_or(state, &d, &format!(" {} waits for its CI.", tag(&d, &t))).await
                } else if reviewers.is_empty() {
                    // Every verdict is in: it only had to close.
                    finish(state, &d, t.number).await?
                } else {
                    let passed: Vec<&str> = t.verdicts.iter().filter(|(r, v)| *v == "pass" && !is_ci(r)).map(|(r, _)| crate::planning::role_label(r)).collect();
                    let done = if passed.is_empty() { vec![] } else { vec![format!("Verdicts already in: {} passed it.", passed.join(" and "))] };
                    // Its CI run, if Loft CI couldn't run it, is asked for again beside the reviews.
                    let again = if waits_for_loft_ci(&t) && !t.loft_ci_error.is_empty() { ask_loft_ci_again(state, &d, t.number).await? } else { String::new() };
                    // Read again: the brief sends the reviewer to the CI run just asked for.
                    let d = state.db.get_delivery(repo, spec).ok().flatten().unwrap_or(d);
                    let t = d.ticket(t.number).cloned().unwrap_or(t);
                    for (role, a) in &reviewers {
                        let done = [done.clone(), answer_done(&d, Some(t.number), role)].concat();
                        let brief = format!("{}{}", review_brief(state, &d, &t, role).await, resume_section(stalled, &done));
                        crate::agents::resume_on_ticket(state, &a.id, &ticket_key(&d, Some(t.number)), brief, wake_for(&d, Step::Review { ticket: t.number, role: role.to_string(), round: t.rounds }));
                    }
                    let names = reviewers.iter().map(|(r, a)| format!("{} ({})", a.name, crate::planning::role_label(r))).collect::<Vec<_>>().join(" and ");
                    format!(" {names} {} reviewing {} again.{again}{still}", if reviewers.len() > 1 { "are" } else { "is" }, tag(&d, &t))
                }
    } else {
                let d = unstall(&|_| {})?;
                finish(state, &d, t.number).await?
    };
    Ok(line)
}

/// `POST /api/issues/{id}/resume-delivery`: Resume on the Delivery card of a spec's or standalone ticket's
/// issue (its Loft issue, in a plan kept in Loft). The Delivery as the card shows it, and what Resume did.
pub async fn resume_from_issue(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    let d = delivery_of_issue(&state, &id)?;
    let message = resume(&state, &d.repo, d.spec).await.map_err(bad)?;
    card_reply(&state, &d, message)
}

/// The Delivery of a spec's or standalone ticket's issue `id` (its Loft issue, kept in Loft).
fn delivery_of_issue(state: &AppState, id: &str) -> Result<Delivery, crate::api::ApiError> {
    let t = state.db.get_task(id)?.ok_or_else(not_found)?;
    delivery_of_task(state, &t).ok_or_else(|| bad("This issue has no Delivery."))
}

/// The Delivery of issue `t`: on GitHub by its number, or kept in Loft by its Loft issue id.
/// One kept in Loft stays its Delivery after the issue is published to GitHub.
pub(crate) fn delivery_of_task(state: &AppState, t: &crate::db::Task) -> Option<Delivery> {
    let github = t.github.as_ref().and_then(|g| state.db.get_delivery(&g.repo, g.number).ok().flatten().filter(|d| !d.local));
    github.or_else(|| local_of_issue(state, &t.id))
}

/// A Delivery card button's answer: the Delivery as the card shows it now, and what the button did.
fn card_reply(state: &AppState, d: &Delivery, message: String) -> ApiResult<Value> {
    let mut v = delivery_json(state, &state.db.get_delivery(&d.repo, d.spec)?.ok_or_else(not_found)?);
    v["ok"] = json!(true);
    v["message"] = json!(message);
    Ok(Json(v))
}

/// Whether the user can pause `d`: an agent should be working on its step (building tickets, the final review
/// or its fixes), and no ticket waits for the user.
fn pausable(d: &Delivery) -> bool {
    matches!(d.state.as_str(), "running" | "final_review" | "final_fixes") && !waits_for_user(d)
}

/// Why a Delivery the user can't pause can't be.
fn not_pausable(d: &Delivery) -> String {
    let what = subject(d);
    match d.state.as_str() {
        "planned" => format!("{what} hasn't started, so there's nothing to pause."),
        "paused" => format!("{what} is already paused: Resume carries it on."),
        "stalled" => format!("{what} is stalled: no agent is working on it, so there's nothing to pause. Resume carries it on."),
        _ if waits_for_user(d) => format!("{what} waits for you after too many changes rounds, so no agent is working on it. Resume gives it a fresh set of rounds."),
        _ => format!("{what} is done: every review passed, so there's nothing to pause."),
    }
}

/// Pause on a running Delivery (its final review and fixes included): it's marked paused, keeping the state
/// to go back to, then each run working on one of its steps is stopped the way the agent's Stop does, and
/// its Delivery wakes still queued are dropped. That stop doesn't stall it, and while paused it starts no
/// ticket, takes no Delivery call and sends no wake, until Resume. Anything else is refused, saying why.
/// The line saying what it did.
pub async fn pause(state: &AppState, repo: &str, spec: i64) -> Result<String, String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or_else(|| format!("Spec #{spec} on {repo} has no Delivery."))?;
    if !pausable(&d) {
        return Err(not_pausable(&d));
    }
    // Paused first: the stopped runs' ends then find nothing to stall.
    let d = update(state, repo, spec, |d| d.resume_to = std::mem::replace(&mut d.state, "paused".into())).ok_or("Nothing was paused: the Delivery record couldn't be saved.")?;
    tracing::info!("delivery {repo}#{spec}: paused");
    let (stopped, dropped) = drop_wakes(state, &d);
    stop_runs(state, &stopped, "Run stopped: the user paused its Delivery.");
    let names = |ids: &[String]| ids.iter().map(|id| state.db.get_agent(id).ok().flatten().map_or_else(|| id.clone(), |a| a.name)).collect::<Vec<_>>().join(" and ");
    let mut line = format!("Paused {}.", subject(&d));
    if !stopped.is_empty() {
        line += &format!(" Stopped the run of {}.", names(&stopped));
    }
    if !dropped.is_empty() {
        line += &format!(" Dropped the Delivery wake queued for {}.", names(&dropped));
    }
    Ok(format!("{line} Loft sends no more wakes until you resume it."))
}

/// The states of a Delivery under way that losing its spec's Owner pauses ([`pause_if_owner_lost`]).
const OWNER_PAUSES: [&str; 5] = ["running", "stalled", "final_review", "final_fixes", "needs_human"];

/// Why Loft's user doesn't deliver a spec any more (ADR 0008).
enum Lost {
    /// Someone else is its Owner (this login): their Loft delivers it.
    To(String),
    /// It has no Owner: it's open to the team, and whoever starts it first becomes its Owner.
    Opened,
}

/// Why Loft's user (`me`, None while it isn't known) doesn't deliver `d`'s spec any more, by its Owner as mirrored:
/// someone else's, or nobody's (open to the team; known without the user). None while it's the user's, for a plan kept
/// in Loft and a standalone ticket.
fn lost_owner(state: &AppState, d: &Delivery, me: Option<&str>) -> Option<Lost> {
    if d.local || d.standalone {
        return None;
    }
    let owner = delivery_task(state, d)?.owner.trim().to_string();
    if owner.is_empty() {
        return Some(Lost::Opened);
    }
    (!owner.eq_ignore_ascii_case(me?)).then_some(Lost::To(owner))
}

/// Whether `d` is paused because its spec lost its Owner ([`owner_lost`], [`paused_owner_lost`]): its tickets were freed.
fn held(d: &Delivery) -> bool {
    !d.taken_by.is_empty() || d.opened
}

/// On the mirror's poll of `repo`: each Delivery under way here ([`OWNER_PAUSES`]) whose spec, as mirrored, now has
/// someone else as its Owner, since their Loft delivers it (ADR 0008), or no Owner, since it's open to the team and
/// another Loft may claim it, is paused. As Pause does, the runs working on its steps stop and its Delivery wakes still
/// queued are dropped; its open tickets lose `in-progress`, so the new Owner's Start (or the team's) can hand them out;
/// and the spec's thread says who took it over, or that it was opened to the team. Its commits stay on the spec branch.
/// A stalled one, or one waiting for the user, keeps that to go back to on Resume. A planned one is left as it is (its
/// page shows the mirrored Owner). Someone else's Owner is compared only while Loft's user is known. The caller holds the
/// repo's publish lock.
/// One the user paused is held the same way ([`paused_owner_lost`]): it stays paused as it was, its tickets freed. One
/// held so earlier whose tickets kept `in-progress` (GitHub failed to take it off) tries again, while the spec still
/// isn't the user's.
pub(crate) async fn pause_if_owner_lost(state: &AppState, repo: &str) {
    let here = |d: &Delivery| !d.local && !d.standalone && d.repo.eq_ignore_ascii_case(repo);
    let ours: Vec<Delivery> = OWNER_PAUSES.iter().flat_map(|s| state.db.deliveries_in_state(s).unwrap_or_default()).filter(here).collect();
    let (fresh, kept): (Vec<Delivery>, Vec<Delivery>) = state.db.deliveries_in_state("paused").unwrap_or_default().into_iter().filter(|d| here(d) && (!held(d) || !d.kept_label.is_empty())).partition(|d| !held(d));
    // Loft's user is read (once per token) only when a Delivery here has someone as its spec's Owner to compare.
    let owned = ours.iter().chain(&fresh).chain(&kept).any(|d| delivery_task(state, d).is_some_and(|t| !t.owner.trim().is_empty()));
    let me = if owned { crate::planning::login(state).await.ok() } else { None };
    for d in ours {
        if let Some(lost) = lost_owner(state, &d, me.as_deref()) {
            owner_lost(state, d, &lost).await;
        }
    }
    for d in fresh {
        if let Some(lost) = lost_owner(state, &d, me.as_deref()) {
            paused_owner_lost(state, d, &lost).await;
        }
    }
    for d in kept {
        if let Some(lost) = lost_owner(state, &d, me.as_deref()) {
            unlabel_kept(state, d, &lost).await;
        }
    }
}

/// The tickets `d` handed out and didn't close: the ones it labelled `in-progress`.
fn held_out(t: &DeliveryTicket) -> bool {
    matches!(t.state.as_str(), "started" | "review" | "changes" | "closing" | "needs_human")
}

/// "it" or "them", for `n` tickets.
fn it_them(n: usize) -> &'static str {
    if n == 1 { "it" } else { "them" }
}

/// Takes `in-progress` off the tickets `d` freed (the spec isn't Loft's user's any more), the ones in `of`. The
/// ones GitHub failed for are kept in `kept_label`, for the next poll, with the first error.
async fn free_tickets(state: &AppState, d: &Delivery, of: &[i64]) -> (Vec<i64>, Vec<i64>, String) {
    let (mut freed, mut kept, mut why) = (vec![], vec![], String::new());
    for &n in of {
        match unlabel_issue(state, &d.repo, n, "in-progress").await {
            Ok(()) => freed.push(n),
            Err(e) => {
                tracing::warn!("delivery {}#{}: {e}", d.repo, d.spec);
                if why.is_empty() {
                    why = e;
                }
                kept.push(n);
            }
        }
    }
    let k = kept.clone();
    update(state, &d.repo, d.spec, |d| d.kept_label = k);
    (freed, kept, why)
}

/// "#41 and #42"
fn numbers(ns: &[i64]) -> String {
    list_of(&ns.iter().map(|n| format!("#{n}")).collect::<Vec<_>>())
}

/// What the spec's thread says of the tickets freed and kept by [`free_tickets`], with `who` the Lofts that can hand them
/// out now: the kept ones are named, so the user can take the label off by hand.
fn freed_line(freed: &[i64], kept: &[i64], why: &str, who: &str) -> String {
    let mut line = String::new();
    if !freed.is_empty() {
        line += &format!(" {} lost `in-progress`, so {who} can hand {} out.", numbers(freed), it_them(freed.len()));
    }
    if !kept.is_empty() {
        let has = if kept.len() == 1 { "has" } else { "have" };
        line += &format!(" {} still {has} `in-progress`: {why}. Loft tries again on its next polls, or take it off by hand so {who} can hand {} out.", numbers(kept), it_them(kept.len()));
    }
    line
}

/// [`pause_if_owner_lost`] of a held `d` whose tickets in `kept_label` kept `in-progress`: tried again, and the
/// spec's thread says so once they're all freed.
async fn unlabel_kept(state: &AppState, d: Delivery, lost: &Lost) {
    let (freed, kept, _) = free_tickets(state, &d, &d.kept_label).await;
    if freed.is_empty() || !kept.is_empty() {
        return;
    }
    let Some(t) = delivery_task(state, &d) else { return };
    let who = match lost {
        Lost::To(owner) => format!("@{owner}'s Loft"),
        Lost::Opened => "any Loft of the team".into(),
    };
    let text = format!("{} lost `in-progress` now, so {who} can hand {} out.", numbers(&freed), it_them(freed.len()));
    crate::tasks::log_status(state, &t, "loft", &text);
}

/// Why a Delivery paused because its spec lost its Owner is still held, while it is: someone else's (Resume is refused
/// until it comes back), or open to the team (Resume makes Loft's user its Owner again). Someone else's is read with
/// Loft's user as known already.
fn held_now(state: &AppState, d: &Delivery) -> Option<Lost> {
    if d.state != "paused" || !held(d) {
        return None;
    }
    lost_owner(state, d, crate::planning::known_login(state).as_deref())
}

/// What the spec's thread says first when `d`'s spec was lost so, and the stop line for the runs on its steps.
fn lost_lines(d: &Delivery, lost: &Lost) -> (String, String) {
    match lost {
        Lost::To(owner) => (
            format!("@{owner} took over {}: they are its Owner on GitHub now, so their Loft delivers it.", subject(d)),
            format!("Run stopped: @{owner} is now the Owner of spec #{}, so their Loft delivers it.", d.spec),
        ),
        Lost::Opened => (
            format!("Spec #{} was opened to the team: it has no Owner on GitHub now, so the first Loft of the team to start it becomes its Owner.", d.spec),
            format!("Run stopped: spec #{} has no Owner now, so it's open to the team.", d.spec),
        ),
    }
}

/// Who can hand out the tickets freed when `d`'s spec was lost so, and what Resume does then, for the spec's thread.
fn lost_after(lost: &Lost) -> (&'static str, &'static str) {
    match lost {
        Lost::To(_) => ("their Loft", "Resume carries it on here if the spec comes back to you."),
        Lost::Opened => ("any Loft of the team", "Resume (or Start delivery) makes you its Owner again and carries it on here."),
    }
}

/// [`pause_if_owner_lost`] of `d`, whose spec isn't Loft's user's any more (`lost`).
async fn owner_lost(state: &AppState, d: Delivery, lost: &Lost) {
    let was = d.state.clone();
    // Paused first: the stopped runs' ends then find nothing to stall. A stall keeps its reason and the state it goes
    // back to, so Resume resumes it as the stall it was.
    let paused = update(state, &d.repo, d.spec, |d| {
        if d.state == "stalled" {
            d.state = "paused".into();
        } else {
            d.resume_to = std::mem::replace(&mut d.state, "paused".into());
        }
        match lost {
            Lost::To(owner) => d.taken_by = owner.clone(),
            Lost::Opened => d.opened = true,
        }
        d.quiet = false;
    });
    let Some(d) = paused else { return };
    let (first, stop) = lost_lines(&d, lost);
    tracing::info!("delivery {}#{}: paused ({was}): {first}", d.repo, d.spec);
    let (stopped, _) = drop_wakes(state, &d);
    stop_runs(state, &stopped, &stop);
    let out: Vec<i64> = d.tickets.iter().filter(|t| held_out(t)).map(|t| t.number).collect();
    let (freed, kept, why) = free_tickets(state, &d, &out).await;
    let Some(t) = delivery_task(state, &d) else { return };
    let (who, then) = lost_after(lost);
    let freed = freed_line(&freed, &kept, &why, who);
    let text = format!("{first} Loft paused the Delivery here and stopped the work on its step; its commits stay on the {}.{freed} {then}", branch_name(&d));
    crate::tasks::log_status(state, &t, "loft", &text);
}

/// [`pause_if_owner_lost`] of `d`, which the user paused, whose spec isn't theirs any more (`lost`): it stays paused, with
/// the state it goes back to on Resume, and is held as [`owner_lost`] holds one (so Resume is refused while it's someone
/// else's, and claims it back while it's open to the team); its tickets lose `in-progress`, so another Loft can hand them out.
async fn paused_owner_lost(state: &AppState, d: Delivery, lost: &Lost) {
    let held = update(state, &d.repo, d.spec, |d| match lost {
        Lost::To(owner) => d.taken_by = owner.clone(),
        Lost::Opened => d.opened = true,
    });
    let Some(d) = held else { return };
    let (first, _) = lost_lines(&d, lost);
    tracing::info!("delivery {}#{}: held (paused): {first}", d.repo, d.spec);
    let out: Vec<i64> = d.tickets.iter().filter(|t| held_out(t)).map(|t| t.number).collect();
    let (freed, kept, why) = free_tickets(state, &d, &out).await;
    let Some(t) = delivery_task(state, &d) else { return };
    let (who, then) = lost_after(lost);
    let freed = freed_line(&freed, &kept, &why, who);
    let text = format!("{first} The Delivery here was paused already and stays paused; its commits stay on the {}.{freed} {then}", branch_name(&d));
    crate::tasks::log_status(state, &t, "loft", &text);
}

/// Stops the runs of `agents` the way the agent's Stop does, denying their pending permissions with `why`.
fn stop_runs(state: &AppState, agents: &[String], why: &str) {
    for id in agents {
        for p in state.db.list_permissions(Some(id)).unwrap_or_default().into_iter().filter(|p| p.status == "pending") {
            let _ = crate::agents::decide(state, &p.id, "deny", None, Some(why.into()), None);
        }
        crate::agents::stop(state, id);
    }
}

/// Pause's hold on the agents' runs, a settled Delivery's too: forgets the steps of `d` that runs are working on, and drops its wakes
/// still queued (their prompts too). The agents whose run to stop, and those whose queued wake was dropped.
fn drop_wakes(state: &AppState, d: &Delivery) -> (Vec<String>, Vec<String>) {
    let of_d = |w: &Wake| w.repo == d.repo && w.spec == d.spec;
    let mut rt = state.rt.lock().unwrap();
    let rt = &mut *rt;
    let mut stopped = vec![];
    for (id, ws) in rt.delivery_running.iter_mut() {
        if ws.iter().any(of_d) {
            ws.retain(|w| !of_d(w));
            stopped.push(id.clone());
        }
    }
    let mut dropped = vec![];
    for (id, ws) in rt.delivery_queued.iter_mut() {
        if !ws.iter().any(|(w, _)| of_d(w)) {
            continue;
        }
        for (_, prompt) in ws.iter().filter(|(w, _)| of_d(w)) {
            if let (Some(p), Some(q)) = (prompt, rt.queued.get_mut(id))
                && let Some(i) = q.iter().position(|x| x == p)
            {
                q.remove(i);
            }
        }
        ws.retain(|(w, _)| !of_d(w));
        if ws.is_empty() {
            // No queued wake left to start a new ticket.
            rt.fresh_before.remove(id);
        }
        dropped.push(id.clone());
    }
    rt.queued.retain(|_, q| !q.is_empty());
    rt.delivery_queued.retain(|_, ws| !ws.is_empty());
    rt.delivery_running.retain(|_, ws| !ws.is_empty());
    stopped.sort();
    dropped.sort();
    (stopped, dropped)
}

/// `POST /api/issues/{id}/pause-delivery`: Pause on the Delivery card of a spec's or standalone ticket's issue
/// (its Loft issue, in a plan kept in Loft). The Delivery as the card shows it, and what Pause did.
pub async fn pause_from_issue(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    let d = delivery_of_issue(&state, &id)?;
    let message = pause(&state, &d.repo, d.spec).await.map_err(bad)?;
    card_reply(&state, &d, message)
}

/// `POST /api/deliveries/resume` with `{ repo, spec }`: the "Delivery stalled" Needs you item's Resume.
pub async fn resume_route(State(state): State<AppState>, Json(w): Json<Which>) -> ApiResult<Value> {
    let message = resume(&state, &w.repo, w.spec).await.map_err(bad)?;
    Ok(Json(json!({ "ok": true, "message": message })))
}

/// `POST /api/issues/{id}/start-delivery`: "Start delivery" on a standalone ticket's Loft issue. Makes its
/// Delivery the first time (only for an open `ready-for-agent` issue that isn't a spec's ticket), then
/// starts it like the end-of-planning card does: its branch, its draft PR with `Closes #N`, and the Dev.
pub async fn start_from_issue(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    start_issue(&state, &id, None).await
}

#[derive(serde::Deserialize)]
pub struct StartIssueQuery {
    group: Option<String>,
}

/// The route of [`start_from_issue`], with `?group=` the group the user picked to deliver it when agents of more than
/// one group work in its project and nobody planned it ([`start_choices`]).
pub async fn start_from_issue_route(State(state): State<AppState>, Path(id): Path<String>, axum::extract::Query(q): axum::extract::Query<StartIssueQuery>) -> ApiResult<Value> {
    start_issue(&state, &id, q.group.as_deref()).await
}

pub(crate) async fn start_issue(state: &AppState, id: &str, group: Option<&str>) -> ApiResult<Value> {
    let t = state.db.get_task(id)?.ok_or_else(not_found)?;
    // A Follow-up is never built as it is (spec #733): the user's Start hands it to the Lead to rewrite as a ticket
    // (#740), and that ticket's Delivery starts then. The Lead's own `start_delivery` refuses it before this.
    if crate::follow_ups::is_follow_up(&t) {
        return Box::pin(crate::follow_ups::start(state, id)).await;
    }
    // Asked before anything is made for it: the spec branch and PR, or a standalone ticket's record.
    let choices = start_choices(state, &state.db.list_agents()?, &t);
    if !choices.is_empty() && !group.is_some_and(|g| choices.iter().any(|c| c == g.trim())) {
        let what = if t.labels.iter().any(|l| l.eq_ignore_ascii_case("spec")) { "this spec" } else { "this ticket" };
        return Err(bad(match group {
            Some(g) => format!("The Delivery didn't start: {} isn't one of the groups that work in {} ({}).", g.trim(), t.project.trim(), list_of(&choices)),
            // Only a client that doesn't ask sends none: the iPhone app, or an older page.
            None => format!("{} Start it from its page in Loft on the web, which asks which one.", pick_group(what, &t.project, &choices)),
        }));
    }
    let state = state.clone();
    // A Loft issue's Delivery stays kept in Loft once the issue is published: no second one on GitHub.
    let Some(g) = t.github.clone().filter(|_| local_of_issue(&state, &t.id).is_none()) else {
        return start_loft_issue(&state, &t, group).await;
    };
    let (repo, n) = (g.repo.clone(), g.number);
    if t.labels.iter().any(|l| l.eq_ignore_ascii_case("spec")) {
        return start_spec(&state, &t, &repo, n, group).await;
    }
    if let Some(d) = of_ticket(&state, &repo, n).filter(|d| !d.standalone) {
        return Err(bad(format!("#{n} is a ticket of spec #{}: start the spec's Delivery from the spec's page.", d.spec)));
    }
    if t.parent_id.is_some() {
        return Err(bad(format!("#{n} is part of a spec: its tickets go through the spec's Delivery, not one of their own.")));
    }
    if matches!(state.db.get_delivery(&repo, n), Ok(None)) {
        let i = crate::github::get(&state, &format!("/repos/{repo}/issues/{n}")).await.map_err(|e| bad(format!("Couldn't read #{n} on {repo}: {e}")))?;
        let ticket = i.get("pull_request").is_none() && i["labels"].as_array().into_iter().flatten().any(|l| l["name"] == "ready-for-agent");
        if !ticket || i["state"] != "open" {
            return Err(bad(format!("#{n} isn't an open ticket (an issue labelled `ready-for-agent`), so it has no Delivery.")));
        }
        if i["parent_issue_url"].is_string() {
            return Err(bad(format!("#{n} is part of a spec on GitHub: its tickets go through the spec's Delivery, not one of their own.")));
        }
        let planner = if t.created_by != "user" { t.created_by.as_str() } else { "" };
        record_standalone(&state, &repo, n, i["title"].as_str().unwrap_or(&t.title), &t.project, planner);
    }
    let s = start(&state, &repo, n, "", None, group).await.map_err(bad)?;
    // The Delivery as the card shows it, like Pause and Resume answer, with who started it.
    let mut v = delivery_json(&state, &state.db.get_delivery(&repo, n)?.ok_or_else(not_found)?);
    v["ok"] = json!(true);
    v["duplicate"] = json!(s.already);
    v["ticket"] = json!(n);
    v["agent_id"] = json!(s.agent.id);
    v["agent_name"] = json!(s.agent.name);
    Ok(Json(v))
}

/// Start delivery on a Loft issue, not on GitHub: a spec kept in Loft starts its Delivery, and a standalone
/// ticket (open, `ready-for-agent`, under no spec) gets one of its own, like a plan kept in Loft: a branch in
/// the project's own repo, the team's Dev and reviewers through Loft, and Merge in Loft.
async fn start_loft_issue(state: &AppState, t: &crate::db::Task, group: Option<&str>) -> ApiResult<Value> {
    let project = t.project.trim();
    if project.is_empty() {
        return Err(bad("Pick a project first: its Delivery runs in the project's own repo."));
    }
    let fresh = local_of_issue(state, &t.id).is_none();
    if fresh {
        if t.labels.iter().any(|l| l.eq_ignore_ascii_case("spec")) {
            return Err(bad("This spec has no Delivery yet: its tickets get one when they're published with publish_tickets."));
        }
        if t.parent_id.is_some() {
            return Err(bad("This ticket is part of a spec: its tickets go through the spec's Delivery, not one of their own."));
        }
        if t.state() != "open" || !t.labels.iter().any(|l| l == "ready-for-agent") {
            return Err(bad("This isn't an open ticket (an issue labelled `ready-for-agent`), so it has no Delivery."));
        }
        let planner = if t.created_by != "user" { t.created_by.as_str() } else { "" };
        let _held = state.publish_locks.of(&local_repo(project)).lock_owned().await;
        record_local_standalone(state, project, &t.id, &t.title, planner);
    }
    let d = local_of_issue(state, &t.id).ok_or("The Delivery record couldn't be saved.").map_err(bad)?;
    let s = match start(state, &d.repo, d.spec, "", None, group).await {
        Ok(s) => s,
        Err(e) => {
            // A refused first start leaves no record, so the card offers Start again only for what can start.
            if fresh {
                forget_unstarted(state, &d.repo, d.spec).await?;
            }
            return Err(bad(e));
        }
    };
    let mut v = delivery_json(state, &state.db.get_delivery(&d.repo, d.spec)?.ok_or_else(not_found)?);
    v["ok"] = json!(true);
    v["duplicate"] = json!(s.already);
    v["ticket"] = json!(s.ticket);
    v["agent_id"] = json!(s.agent.id);
    v["agent_name"] = json!(s.agent.name);
    Ok(Json(v))
}

/// Deletes the Delivery of spec #spec on `repo` if it still hasn't started, under the repo's publish lock, so a
/// Start that got in since keeps its record.
async fn forget_unstarted(state: &AppState, repo: &str, spec: i64) -> Result<(), crate::api::ApiError> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    // Under the Delivery's own lock too: an update in flight would save it back after the delete.
    locked(repo, spec, || -> Result<(), crate::api::ApiError> {
        if state.db.get_delivery(repo, spec)?.is_some_and(|d| d.state == "planned") {
            state.db.delete_delivery(repo, spec)?;
        }
        Ok(())
    })
}

/// Start delivery on spec #spec's Loft issue, for a spec published before this build or whose end-of-planning
/// card is gone. The first time (and while it hasn't started) Loft builds the Delivery from GitHub: the
/// spec's sub-issues are its tickets, with their blocking links; closed ones are done, and one labelled
/// `in-progress` or with an open PR of its own is built elsewhere, so it's never handed out. Then the spec
/// branch and draft spec PR, reused when there (a `spec/<N>-` PR from the repo itself, never a fork's), and
/// the first unblocked ticket on the team's Dev. A spec whose Owner on GitHub is someone else is refused (their
/// Loft delivers it), and one with no Owner becomes Loft's user's, with its open tickets, before a ticket goes out.
/// One paused here when its spec was opened to the team carries on as Resume does, which claims it the same way.
async fn start_spec(state: &AppState, t: &crate::db::Task, repo: &str, spec: i64, group: Option<&str>) -> ApiResult<Value> {
    if state.db.get_delivery(repo, spec)?.is_some_and(|d| d.state == "paused" && d.opened) {
        // Boxed: Resume's future is large, and every Start (the Lead's tool too) would carry it on its stack.
        let message = Box::pin(resume(state, repo, spec)).await.map_err(bad)?;
        let d = state.db.get_delivery(repo, spec)?.ok_or_else(not_found)?;
        let mut v = delivery_json(state, &d);
        (v["ok"], v["duplicate"], v["ticket"], v["message"]) = (json!(true), json!(false), json!(d.current.unwrap_or_default()), json!(message));
        return Ok(Json(v));
    }
    let planned = |d: &Delivery| d.state == "planned" && !d.local;
    let mut claim = None;
    // Refused before it is read again from GitHub: nothing changes while the spec's UI grill runs.
    if let Some(why) = state.db.get_delivery(repo, spec)?.filter(|d| d.state == "planned").and_then(|d| ui_grill_refusal(state, &d)) {
        return Err(bad(why));
    }
    if state.db.get_delivery(repo, spec)?.is_none_or(|d| planned(&d)) {
        let read = |path: String| async move { crate::github::get(state, &format!("/repos/{repo}{path}")).await.map_err(|e| bad(format!("Couldn't read spec #{spec} on {repo}: {e}"))) };
        let i = read(format!("/issues/{spec}")).await?;
        let is_spec = issue_has_label(&i, "spec");
        if !is_spec || i["state"] != "open" || i.get("pull_request").is_some() {
            return Err(bad(format!("#{spec} isn't an open spec on GitHub (an issue labelled `spec`), so it has no Delivery.")));
        }
        let owner = owner_of(state, &i).await.map_err(bad)?;
        if let Owner::Other(who) = &owner {
            return Err(bad(owned_elsewhere(spec, who)));
        }
        let subs = spec_subs(state, repo, spec).await.map_err(bad)?;
        if !subs.iter().any(|x| x["state"] == "open") {
            return Err(bad(format!("Spec #{spec} has no open sub-issue on GitHub, so there is no ticket to deliver.")));
        }
        // A sub-issue keeps its own repo: one in another repo is never built here (see `elsewhere_in`).
        let other = |x: &Value| Some(crate::planning::repo_of(x, repo)).filter(|r| !r.eq_ignore_ascii_case(repo));
        let numbers: Vec<i64> = subs.iter().filter(|x| other(x).is_none()).filter_map(|x| x["number"].as_i64()).collect();
        let mut blockers = std::collections::HashMap::new();
        for x in subs.iter().filter(|x| other(x).is_none()).filter(|x| x["issue_dependencies_summary"]["blocked_by"].as_i64().or(x["issue_dependencies_summary"]["total_blocked_by"].as_i64()).unwrap_or(0) > 0) {
            let n = x["number"].as_i64().unwrap_or_default();
            let v = read(format!("/issues/{n}/dependencies/blocked_by?per_page=100")).await?;
            let all = v.as_array().cloned().unwrap_or_default();
            let ours = |b: &Value| crate::planning::repo_of(b, repo).eq_ignore_ascii_case(repo);
            let by: Vec<i64> = all.iter().filter(|b| ours(b)).filter_map(|b| b["number"].as_i64()).filter(|b| numbers.contains(b) && *b != n).collect();
            // An open blocker anywhere else: the Delivery waits for it to close.
            let out: Vec<String> = all.iter().filter(|b| b["state"] != "closed" && !(ours(b) && b["number"].as_i64().is_some_and(|b| numbers.contains(&b)))).filter_map(|b| Some(blocker_name(&crate::planning::repo_of(b, repo), b["number"].as_i64()?))).collect();
            blockers.insert(n, (by, out));
        }
        let prs = own_open_prs(state, repo, spec).await.map_err(bad)?;
        let spec_pr = prs.iter().find(|p| closes_issue(p["body"].as_str().unwrap_or(""), spec) && p["head"]["ref"].as_str().is_some_and(|r| r.starts_with(&format!("spec/{spec}-"))));

        let title = i["title"].as_str().unwrap_or(&t.title).to_string();
        let planner = if t.created_by != "user" { t.created_by.as_str() } else { "" };
        let _held = state.publish_locks.of(repo).lock_owned().await;
        let branch = spec_pr.and_then(|p| p["head"]["ref"].as_str()).map_or_else(|| crate::planning::spec_branch(spec, &title), String::from);
        record_spec(state, repo, spec, &t.project, planner, &branch);
        update(state, repo, spec, |d| {
            if d.pr.is_none() {
                d.pr = spec_pr.and_then(|p| p["number"].as_i64());
            }
            if d.state != "planned" {
                return;
            }
            for x in &subs {
                let n = x["number"].as_i64().unwrap_or_default();
                let elsewhere = other(x).unwrap_or_default();
                let (state, skipped) = standing_on_github(x, repo, &prs);
                // Read for the spec repo's tickets only: another repo's ticket with the same number has none here.
                let (blocked_by, waiting_on) = if elsewhere.is_empty() { blockers.remove(&n).unwrap_or_default() } else { Default::default() };
                let title = x["title"].as_str().unwrap_or_default().to_string();
                let labelled = |name: &str| x["labels"].as_array().into_iter().flatten().any(|l| l["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)));
                let needs_design = labelled(crate::planning::NEEDS_DESIGN_LABEL.0);
                let ui = needs_design || labelled("ui");
                match d.tickets.iter_mut().find(|k| k.number == n && k.repo.eq_ignore_ascii_case(&elsewhere)) {
                    Some(k) => {
                        (k.title, k.blocked_by, k.waiting_on, k.state, k.skipped) = (title, blocked_by, waiting_on, state.into(), skipped.unwrap_or_default());
                        k.ui |= ui;
                        k.needs_design |= needs_design;
                    }
                    None => d.tickets.push(DeliveryTicket { skipped: skipped.unwrap_or_default(), waiting_on, ui, needs_design, repo: elsewhere, ..DeliveryTicket::new(n, title, blocked_by, state) }),
                }
            }
            // A ticket taken off the spec on GitHub isn't the Delivery's any more.
            d.tickets.retain(|k| subs.iter().any(|x| x["number"].as_i64() == Some(k.number) && other(x).unwrap_or_default().eq_ignore_ascii_case(&k.repo)));
        });
        if let Some(d) = state.db.get_delivery(repo, spec)?.filter(|d| d.pr.is_none()) {
            // Its CI mode as it starts (#801), which marks the spec PR's first commit.
            let d = record_ci_mode(state, d).await;
            let mark = crate::skip_checks::starts_marked(state, &d).await;
            crate::planning::branch_and_pr(state, repo, spec, &title, "spec", None, mark).await.map_err(|e| bad(format!("The Delivery didn't start: {e}.")))?;
        }
        if let Owner::Nobody(login) = owner {
            claim = Some(Claim { login, subs });
        }
    }
    let s = start(state, repo, spec, "", claim.as_ref(), group).await.map_err(bad)?;
    let mut v = delivery_json(state, &state.db.get_delivery(repo, spec)?.ok_or_else(not_found)?);
    v["ok"] = json!(true);
    v["duplicate"] = json!(s.already);
    v["ticket"] = json!(s.ticket);
    Ok(Json(v))
}

/// The open PRs of `repo` made from the repo itself, read for spec #spec's Start. Only those: a public repo's fork
/// PRs are anyone's, so one must never become the spec PR (agents would build and push to its head) nor mark a
/// ticket built elsewhere.
async fn own_open_prs(state: &AppState, repo: &str, spec: i64) -> Result<Vec<Value>, String> {
    let mut prs: Vec<Value> = vec![];
    for page in 1..=10 {
        let got = crate::github::get(state, &format!("/repos/{repo}/pulls?state=open&per_page=100&page={page}")).await.map_err(|e| format!("Couldn't read spec #{spec} on {repo}: {e}"))?;
        let got = got.as_array().cloned().unwrap_or_default();
        let last = got.len() < 100;
        prs.extend(got);
        if last {
            break;
        }
    }
    prs.retain(|p| p["head"]["repo"]["full_name"].as_str().is_some_and(|r| r.eq_ignore_ascii_case(repo)));
    Ok(prs)
}

/// What sub-issue `x` of a spec in `repo` is to its Delivery as GitHub has it now, with `prs` the repo's own open
/// PRs: "closed" (done), "elsewhere" with why (in another repo, labelled `in-progress` by another Loft's Delivery,
/// or with an open PR of its own: never handed out), or "open".
fn standing_on_github(x: &Value, repo: &str, prs: &[Value]) -> (&'static str, Option<String>) {
    if x["state"] != "open" {
        return ("closed", None);
    }
    let n = x["number"].as_i64().unwrap_or_default();
    let other = crate::planning::repo_of(x, repo);
    let own_pr = || {
        prs.iter()
            .find(|p| closes_issue(p["body"].as_str().unwrap_or(""), n) || p["head"]["ref"].as_str().is_some_and(|r| r.starts_with(&format!("ticket/{n}-"))))
            .and_then(|p| p["number"].as_i64())
    };
    let skipped = if !other.eq_ignore_ascii_case(repo) {
        Some(elsewhere_in(&other, n, repo))
    } else if issue_has_label(x, "in-progress") {
        Some("is labelled in-progress".to_string())
    } else {
        own_pr().map(|pr| format!("has its own open PR #{pr}"))
    };
    (if skipped.is_some() { "elsewhere" } else { "open" }, skipped)
}

/// Who delivers `d`'s spec by its Owner on GitHub, read now (ADR 0008). A plan kept in Loft and a standalone ticket
/// have no Owner to read: this Loft delivers them (`Mine`).
async fn owner_on_github(state: &AppState, d: &Delivery) -> Result<Owner, String> {
    if d.local || d.standalone {
        return Ok(Owner::Mine);
    }
    let i = crate::github::get(state, &format!("/repos/{}/issues/{}", d.repo, d.spec)).await.map_err(|e| format!("couldn't read the Owner of spec #{} on GitHub: {e}", d.spec))?;
    owner_of(state, &i).await
}

/// Who spec issue `i`, as GitHub has it now, says delivers it (ADR 0008): its Owner, the first assignee, against
/// Loft's user.
enum Owner {
    /// Loft's user: this Loft delivers it.
    Mine,
    /// No one: open to the team, and Loft's user (this login) becomes its Owner by starting it.
    Nobody(String),
    /// Someone else (this login): their Loft delivers it, and this one doesn't start it.
    Other(String),
}

async fn owner_of(state: &AppState, i: &Value) -> Result<Owner, String> {
    let me = crate::planning::login(state).await?;
    Ok(match i["assignees"].as_array().and_then(|a| a.first()).and_then(|a| a["login"].as_str()) {
        None | Some("") => Owner::Nobody(me),
        Some(o) if o.eq_ignore_ascii_case(&me) => Owner::Mine,
        Some(o) => Owner::Other(o.to_string()),
    })
}

/// Why Start refuses spec #spec, whose Owner on GitHub is `who`: their Loft delivers it.
fn owned_elsewhere(spec: i64, who: &str) -> String {
    format!("Spec #{spec} is delivered by @{who}: they are its Owner on GitHub, so their Loft delivers it. To deliver it from this Loft, take it over on the spec's page first (Take over).")
}

/// What Start claims on a spec with no Owner: Loft's user (`login`) and the spec's sub-issues as GitHub lists them
/// (`subs`).
pub struct Claim {
    login: String,
    subs: Vec<Value>,
}

/// Start on spec #spec, which has no Owner: Loft's user becomes the Owner of its open tickets in `repo` and then
/// of the spec, once [`start`] can't refuse any more, before its first ticket goes out. The spec last, so a write
/// that fails leaves it open and the next Start claims it all again.
async fn claim_spec(state: &AppState, repo: &str, spec: i64, c: &Claim) -> Result<(), String> {
    let login = c.login.as_str();
    let open = c.subs.iter().filter(|x| x["state"] == "open" && crate::planning::repo_of(x, repo).eq_ignore_ascii_case(repo)).filter_map(|x| x["number"].as_i64());
    for n in open.chain([spec]) {
        crate::mirror::write_owner(state, repo, n, login).await.map_err(|e| format!("Couldn't make {login} the Owner of #{n} on {repo}: {e}"))?;
    }
    Ok(())
}

/// `POST /api/issues/{id}/take-over`: Take over on the page of a spec someone else owns (ADR 0008). Read again on
/// GitHub first, Loft's user becomes the Owner of its open tickets in the spec's repo and then of the spec, as
/// [`claim_spec`] does; closed tickets stay as they are. Its page then offers Start delivery (Resume, on a Delivery
/// paused here when the spec went to someone else). One that is already the user's changes nothing (`already`).
/// `previous`: who delivered it until now (null when it had no Owner). `mockups_elsewhere`: see [`mockups_elsewhere`].
/// A user endpoint (ADR 0004): no MCP tool takes a spec over.
pub async fn take_over_from_issue(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    let t = state.db.get_task(&id)?.ok_or_else(not_found)?;
    let Some(g) = t.github.clone().filter(|_| t.labels.iter().any(|l| l.eq_ignore_ascii_case("spec"))) else {
        return Err(bad("Only a spec on GitHub has an Owner to take over."));
    };
    let (repo, spec, st) = (g.repo.as_str(), g.number, &state);
    let read = |path: String| async move { crate::github::get(st, &format!("/repos/{repo}{path}")).await.map_err(|e| bad(format!("Couldn't read spec #{spec} on {repo}: {e}"))) };
    let i = read(format!("/issues/{spec}")).await?;
    let is_spec = issue_has_label(&i, "spec");
    if !is_spec || i["state"] != "open" || i.get("pull_request").is_some() {
        return Err(bad(format!("#{spec} isn't an open spec on GitHub (an issue labelled `spec`), so there's nothing to take over.")));
    }
    let me = crate::planning::login(&state).await.map_err(bad)?;
    let previous = match owner_of(&state, &i).await.map_err(bad)? {
        Owner::Mine => return Ok(Json(json!({ "ok": true, "already": true, "owner": me, "previous": null, "mockups_elsewhere": false, "message": format!("Spec #{spec} is already yours: this Loft delivers it.") }))),
        Owner::Nobody(_) => None,
        Owner::Other(who) => Some(who),
    };
    let subs = spec_subs(&state, repo, spec).await.map_err(bad)?;
    let open = subs.iter().filter(|x| x["state"] == "open" && crate::planning::repo_of(x, repo).eq_ignore_ascii_case(repo)).count();
    let kept = elsewhere_open(&subs, repo);
    claim_spec(&state, repo, spec, &Claim { login: me.clone(), subs }).await.map_err(bad)?;
    let elsewhere = mockups_elsewhere(&state, repo, spec, i["body"].as_str().unwrap_or(""));
    let tickets = match open {
        0 => String::new(),
        1 => " and its open ticket".into(),
        n => format!(" and its {n} open tickets"),
    };
    let from = previous.as_ref().map_or_else(String::new, |w| format!(" from @{w}"));
    let mockups = if elsewhere { " Its spec mockups stayed in the Loft that ran its UI grill: the Designer and the Dev get its UI section as text only." } else { "" };
    let message = format!("You took over spec #{spec}{from}: you are the Owner of the spec{tickets} on GitHub now, so this Loft delivers it.{}{mockups}", kept_owner(&kept));
    if let Some(t) = state.db.get_task(&id)? {
        crate::tasks::log_status(&state, &t, "user", &message);
    }
    Ok(Json(json!({ "ok": true, "already": false, "owner": me, "previous": previous, "mockups_elsewhere": elsewhere, "message": message })))
}

/// The open tickets among a spec's sub-issues `subs` that are in another repo than the spec's `repo`, as `owner/repo#N`:
/// Take over leaves their Owner as it is, as [`claim_spec`] does.
fn elsewhere_open(subs: &[Value], repo: &str) -> Vec<String> {
    subs.iter()
        .filter(|x| x["state"] == "open")
        .filter_map(|x| {
            let r = crate::planning::repo_of(x, repo);
            (!r.eq_ignore_ascii_case(repo)).then(|| format!("{r}#{}", x["number"]))
        })
        .collect()
}

/// What Take over says about the open tickets `kept` in other repos, whose Owner it doesn't change (empty for none).
fn kept_owner(kept: &[String]) -> String {
    match kept {
        [] => String::new(),
        [one] => format!(" {one} is in another repo, so it keeps its Owner."),
        many => format!(" {} are in other repos, so they keep their Owner.", list_of(many)),
    }
}

/// Whether spec #spec on `repo`, whose body is `body`, had a UI grill (its `## UI` section) whose spec mockups this Loft
/// doesn't have: the grill ran in another Loft, so its Designer and Dev here get the section in text only. A design
/// attached here with no mockups lacks none.
fn mockups_elsewhere(state: &AppState, repo: &str, spec: i64, body: &str) -> bool {
    let here = state.db.get_delivery(repo, spec).ok().flatten().and_then(|d| d.design).is_some_and(|g| g.mockups.iter().all(|m| std::path::Path::new(&g.dir).join(m).is_file()));
    crate::design::has_section(body) && !here
}

/// The end-of-planning card's Start reads spec #spec's tickets on GitHub again first, as Start on the spec's page
/// does: one closed since it was published counts as done, and one labelled `in-progress` (another Loft builds it)
/// or with an open PR of its own is built elsewhere, so it's never handed out. Its blockers stay as published. It
/// reads the spec's Owner too: refused when it's someone else, and when it has none, what [`start`] claims. For a
/// spec on GitHub whose Delivery hasn't started; the rest start as they are.
async fn reread_tickets(state: &AppState, repo: &str, spec: i64) -> Result<Option<Claim>, String> {
    if !state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.is_some_and(|d| d.state == "planned" && !d.local && !d.standalone) {
        return Ok(None);
    }
    let i = crate::github::get(state, &format!("/repos/{repo}/issues/{spec}")).await.map_err(|e| format!("Couldn't read spec #{spec} on {repo}: {e}"))?;
    let owner = owner_of(state, &i).await?;
    if let Owner::Other(who) = &owner {
        return Err(owned_elsewhere(spec, who));
    }
    let subs = spec_subs(state, repo, spec).await?;
    let prs = own_open_prs(state, repo, spec).await?;
    let _held = state.publish_locks.of(repo).lock_owned().await;
    update(state, repo, spec, |d| {
        if d.state != "planned" {
            return;
        }
        for x in &subs {
            let other = crate::planning::repo_of(x, repo);
            let elsewhere = if other.eq_ignore_ascii_case(repo) { "" } else { other.as_str() };
            let Some(k) = d.tickets.iter_mut().find(|k| Some(k.number) == x["number"].as_i64() && k.repo.eq_ignore_ascii_case(elsewhere)) else { continue };
            let (now, skipped) = standing_on_github(x, repo, &prs);
            (k.state, k.skipped) = (now.into(), skipped.unwrap_or_default());
        }
    });
    drop(_held);
    Ok(match owner {
        Owner::Nobody(login) => Some(Claim { login, subs }),
        _ => None,
    })
}

/// Why ticket #n of `other`, a sub-issue of a spec in `repo`, is never handed out: the Delivery builds and
/// checks its tickets in the spec's repo only. It counts as done once its issue closes.
fn elsewhere_in(other: &str, n: i64, repo: &str) -> String {
    format!("{} is in {other}, not the spec's repo {repo}: a Delivery builds tickets in its spec's repo only. Build it with its own PR there, or move it, then close it.", blocker_name(other, n))
}

/// Whether a PR body closes issue #n with a GitHub closing keyword: "Closes #n", "fixes: #n" and so on.
pub(crate) fn closes_issue(body: &str, n: i64) -> bool {
    const KEYWORDS: &[&str] = &["close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved"];
    let body = body.to_lowercase();
    let at = format!("#{n}");
    body.match_indices(&at).any(|(i, _)| {
        let after = body[i + at.len()..].chars().next();
        let before = body[..i].trim_end().trim_end_matches(':').trim_end();
        let word = before.rsplit(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("");
        !after.is_some_and(|c| c.is_ascii_digit()) && KEYWORDS.contains(&word)
    })
}

/// A Delivery card's state line, `{ tone, text }`, or null before it started: the web and iOS cards show it as
/// is and only map its tone (running, ci, stalled, paused, needs_you, final or done) to a colour. Waiting for the
/// user (a ticket after too many change rounds, or the final review) wins over running. So does the design, with the
/// same tone, when tickets waiting for it are all that holds a running Delivery ([`design_holds`]). A running Delivery
/// with no agent at work and tickets waiting for CI says which, with the `ci` tone, and, while their CI runs wait in
/// Loft CI's queue, the first one's place in line and when it should start (`starts_at` too then, RFC 3339).
fn state_line(state: &AppState, d: &Delivery) -> Value {
    let stalled;
    let mut starts_at = None;
    // Only a running Delivery can be held by the design alone: read once, for the guard below and its arm.
    let facts = (d.state == "running").then(|| DesignFacts::of(state, d));
    let holds = facts.as_ref().map(|f| design_holds(state, d, f)).unwrap_or_default();
    let (tone, text) = match d.state.as_str() {
        "planned" => return Value::Null,
        "stalled" => {
            stalled = format!("Stalled: {}.", stall_why(&d.stall_reason, &d.stall_resets_at));
            ("stalled", stalled.as_str())
        }
        "paused" => match held_now(state, d) {
            Some(Lost::To(owner)) => {
                stalled = format!("Paused: @{owner} is the spec's Owner now, so their Loft delivers it.");
                ("paused", stalled.as_str())
            }
            Some(Lost::Opened) => ("paused", "Paused: the spec is open to the team, with no Owner on GitHub. Resume makes you its Owner and carries it on here."),
            None => ("paused", "Paused: Loft sends no wakes until you resume it."),
        },
        "needs_human" if d.final_ci == "fixing" => ("needs_you", "Needs you: too many rounds of changes for the CI of the ready PR."),
        "needs_human" => ("needs_you", "Needs you: too many rounds of changes in the final review."),
        "final_review" | "final_fixes" if open_questions(d, None).next().is_some() => {
            let asked = open_questions(d, None).map(|q| answer_text(&asker_name(state, q), &question_line(&q.text), "your")).collect::<Vec<_>>().join(" ");
            stalled = format!("Needs you: the final review is {asked}");
            ("needs_you", stalled.as_str())
        }
        "final_review" => ("final", "Final review: the Code reviewer is reviewing the whole PR."),
        "final_fixes" if d.final_ci == "fixing" => ("final", "Final round: the Dev is fixing the CI that failed on the ready PR."),
        "final_fixes" if whole_run_red(d) => ("final", "Final round: the Dev is fixing what failed when Loft CI ran every check."),
        "final_fixes" => ("final", "Final review: the Dev is fixing what the Code reviewer found."),
        "running" if waits_for_whole_run(state, d) => {
            stalled = format!("Waiting for Loft CI on {}: every check runs before it's ready", final_tag(d));
            ("ci", stalled.as_str())
        }
        _ if follows_ready_ci(d) => {
            let waiting = if ci_queued(d).is_some() { "CI queued, not started" } else { "Waiting for CI" };
            stalled = format!("{waiting} on the ready {}", final_tag(d));
            ("ci", stalled.as_str())
        }
        "ready" | "settled" if d.merge_closed => ("done", "Done: its spec PR merged."),
        "ready" | "settled" if reopenable(d) => ("done", "Done, but tickets published since are open: Reopen delivery builds them."),
        "ready" | "settled" | "merged" => ("done", "Done: every review passed."),
        _ if d.tickets.iter().any(|t| t.state == "needs_human") => ("needs_you", "Needs you: a ticket had too many rounds of changes."),
        // Only the design holds it: nothing runs until the user approves it in a UI grill or skips it.
        _ if !holds.is_empty() => {
            let design: Vec<String> = holds.iter().map(|t| tag(d, t)).collect();
            let none = if facts.as_ref().is_some_and(|f| can_design(state, d, f)) { "" } else { ", and the team has no Designer" };
            stalled = format!("Needs you: {} {} for your design approval{none}", list_of(&design), if design.len() == 1 { "waits" } else { "wait" });
            ("needs_you", stalled.as_str())
        }
        _ => {
            // Waiting tickets say what they wait on; the Delivery still runs.
            let waits: Vec<String> = d.tickets.iter().filter_map(|t| Some(format!("{} is {}", tag(d, t), ticket_waits(state, d, t)?))).collect();
            // Nobody at work and an agent asked the user something: only the answer moves it.
            let moving = d.tickets.iter().any(|t| t.building() || matches!(t.state.as_str(), "changes" | "closing") || t.state == "review" && !waits_for_answers(d, t));
            let asked = d.questions.iter().any(Question::open);
            // No agent at work and only CI left on some tickets: the Delivery waits for CI. Clients add how long.
            let on_ci: Vec<String> = d.tickets.iter().filter(|t| waiting_for_ci(t)).map(|t| tag(d, t)).collect();
            let at_work = d.tickets.iter().any(|t| matches!(t.state.as_str(), "started" | "review" | "changes" | "closing") && !waiting_for_ci(t));
            if !on_ci.is_empty() && !at_work {
                // Only their CI runs left: Loft CI has them, not GitHub.
                let loft = d.tickets.iter().filter(|t| waiting_for_ci(t)).all(waiting_for_loft_ci);
                let waiting = if ci_queued(d).is_some() {
                    "CI queued, not started"
                } else if loft {
                    "Waiting for Loft CI"
                } else {
                    "Waiting for CI"
                };
                // Their CI runs waiting in Loft CI's queue: the place of the first in line, named when it isn't the only
                // ticket, and when it should start (`starts_at` too, so the web counts down).
                let now = Utc::now();
                let first = d.tickets.iter().filter(|t| loft && waiting_for_ci(t)).filter_map(|t| Some((t, crate::loft_ci::in_line(state, &crate::loft_ci::get(state, &t.loft_ci)?, now)?))).min_by_key(|(_, l)| l.position);
                let place = first.as_ref().map(|(t, l)| format!("{} {}", if on_ci.len() > 1 { format!(": {}", tag(d, t)) } else { ",".into() }, l.place_and_start(now))).unwrap_or_default();
                starts_at = first.and_then(|(_, l)| l.starts_at);
                stalled = format!("{waiting} on {}{place}", on_ci.join(", "));
                ("ci", stalled.as_str())
            } else if waits.is_empty() {
                ("running", "Running.")
            } else if asked && !moving {
                stalled = format!("Needs you: {}", waits.join(" "));
                ("needs_you", stalled.as_str())
            } else {
                stalled = format!("Running. {}", waits.join(" "));
                ("running", stalled.as_str())
            }
        }
    };
    let mut line = json!({ "tone": tone, "text": text });
    if let Some(at) = starts_at {
        line["starts_at"] = json!(at.to_rfc3339());
    }
    line
}

/// What an issue page shows of its Delivery: its state (with why it stalled, its state line, whether Pause and Resume apply, and
/// whether a ticket or its final review waits for the user, whether its merged spec PR closed it), whether it started, who has it, its PR (and its checks page),
/// since when it waits for CI, the Actions minutes its branch spent so far (null for a plan kept in Loft), the workflow check's
/// warnings while it has some and isn't done, a line per ticket whose CI passed with none run although the repo has workflows,
/// and, for a spec, its tickets. A ticket waiting for CI has no agent on it: no Dev is shown as on it.
pub(crate) fn delivery_json(state: &AppState, d: &Delivery) -> Value {
    let on_ci = d.current.and_then(|n| d.ticket(n)).is_some_and(waiting_for_ci);
    let dev = state.db.get_agent(&d.dev).ok().flatten().filter(|_| !on_ci);
    let current = d.current.and_then(|n| d.ticket(n)).filter(|t| t.state != "needs_human" && !waiting_for_ci(t));
    let mut v = json!({
        "state": d.state,
        "stall_reason": (d.state == "stalled").then_some(d.stall_reason.as_str()),
        "stall_resets_at": (d.state == "stalled" && !d.stall_resets_at.is_empty()).then_some(d.stall_resets_at.as_str()),
        "billing_url": d.billing.as_ref().filter(|_| d.state == "stalled" && d.stall_reason == "billing").map(|b| b.url.as_str()),
        "state_line": state_line(state, d),
        "can_pause": pausable(d),
        "can_resume": can_resume(state, d),
        "can_reopen": can_reopen(state, d),
        "pr_merged": d.merge_closed,
        "needs_human": d.state == "needs_human" || d.tickets.iter().any(|t| t.state == "needs_human"),
        "started": d.state != "planned",
        "under_way": under_way(d),
        "agent_id": dev.as_ref().map(|a| a.id.clone()),
        "agent_name": dev.as_ref().map(|a| a.name.clone()),
        "pr": d.pr,
        "checks_url": checks_url(d),
        "ci_since": delivery_ci_since(d),
        "actions_minutes": (!d.local && d.state != "planned").then(|| crate::actions::total(&d.actions_runs)),
        "actions_weighted": (!d.local && d.state != "planned").then(|| crate::actions::weighted_total(&d.actions_runs)),
        "measures": (d.state != "planned").then(|| measures_json(d)),
        "draft_again": d.draft_again,
        "no_ci": no_ci_lines(d),
        "behind": tracked_pr(state, d).filter(|p| p.behind_by > 0 && p.state == "open").map(|p| json!({ "count": p.behind_by, "base": p.base_ref })),
    });
    // A spec or standalone ticket whose UI grill is running can't start yet: its cards say so in place of Start delivery.
    if d.state == "planned" {
        if let Some((id, name)) = grill_blocks_start(state, d) {
            v["ui_grill"] = json!({ "agent_id": id, "agent_name": name });
        }
    }
    // Tickets that only wait for the design (the LoftFlow's Design step): the cards say so and, until its UI grill
    // starts, offer it on the project's Designer (`/grill-ui #N` in its chat: the cards offer it only on GitHub).
    // With no Designer to run the grill (#687), `no_designer` says so and `setup` is who to ask for one, with the message
    // asking it (`designer_setup_message`): the cards offer it in place of UI grill, beside Skip design.
    // `numbers`: the same tickets by number, so a spec's ticket's own page knows it waits and skips only it.
    // `holds`: the wait is all that holds the Delivery, so its state line says it: the cards show only its buttons.
    let f = DesignFacts::of(state, d);
    let design = only_design(state, d, &f);
    if !design.is_empty() {
        let designer = designer_for(state, d, &f);
        let (tags, numbers): (Vec<String>, Vec<i64>) = design.iter().map(|t| (tag(d, t), t.number)).unzip();
        let mut w = json!({ "tickets": tags, "numbers": numbers, "holds": only_design_can_hold(state, d, &f), "designer": designer.map(|a| json!({ "agent_id": a.id, "agent_name": a.name })) });
        if !can_design(state, d, &f) {
            w["no_designer"] = json!(true);
            w["setup"] = json!({ "agent_id": crate::setup::LOFT_ID, "agent_name": setup_name(state), "message": designer_setup_message(state, d, &list_of(&tags)) });
        }
        v["design_wait"] = w;
    }
    // The workflow check warns until the Delivery is done.
    if let Some(w) = crate::workflows::json(state, d).filter(|_| !matches!(d.state.as_str(), "ready" | "settled" | "merged")) {
        v["workflows"] = w;
    }
    // The final review's CI run, once it asked for one, or the ready step's of every check: the card's last row, which
    // says which of the two it is and the step the Delivery is at, or stopped at.
    v["final_loft_ci_run"] = json!(ci_run_brief(state, &d.final_loft_ci));
    if !v["final_loft_ci_run"].is_null() {
        v["final_row"] = json!({ "kind": final_run_kind(d), "step": d.step_state() });
    }
    if d.standalone {
        // Its one ticket's CI run, in its card's agent and PR line.
        let t = d.tickets.first();
        v["loft_ci_run"] = t.map(|t| loft_ci_run_json(state, t)).unwrap_or_default();
        v["loft_ci_error"] = json!(t.map(|t| t.loft_ci_error.as_str()).filter(|e| !e.is_empty()));
    }
    if !d.standalone {
        v["spec"] = json!(true);
        v["current"] = json!(current.map(|t| json!({ "number": t.number, "title": t.title })));
        v["tickets"] = tickets_json(state, d);
        v["waits_on"] = json!(waits_on(state, d));
        // Ready tickets nobody has yet, while the Lead hands them out.
        let waiting: Vec<i64> = if d.state == "running" && lead_of(state, d).is_some() { ready_tickets(state, d).iter().map(|t| t.number).collect() } else { vec![] };
        v["waiting_for_lead"] = json!(waiting);
        // A ticket after too many changes rounds waits on the user: no agent is running it.
        // So does one an agent asked the user about.
        v["waiting_on_you"] = json!(d.tickets.iter().filter(|t| t.state == "needs_human" || open_questions(d, Some(t.number)).next().is_some()).map(|t| t.number).collect::<Vec<_>>());
    }
    v
}

/// [`measures`] for the API: `started_at` and `elapsed_secs` are null for a Delivery started before Loft measured them,
/// `live` while its time still runs, `change_rounds` its total with `by` role (and "ci"), and `final` the final review's
/// Change rounds (each ticket carries its own), `flaky` the CI jobs that passed only on Loft's re-run and
/// `infra_failures` those that failed for GitHub's infrastructure first. The Actions minutes are `actions_minutes` beside it.
fn measures_json(d: &Delivery) -> Value {
    let m = measures(d, Utc::now());
    json!({
        "started_at": m.started_at,
        "ended_at": m.ended_at,
        "elapsed_secs": m.elapsed,
        "live": m.elapsed.is_some() && m.ended_at.is_none(),
        "change_rounds": m.rounds,
        "by": m.by,
        "final": d.final_change_rounds,
        "flaky": d.flaky,
        "infra_failures": d.infra_failures,
    })
}

/// The LoftFlow step ticket `t` is in, as the Delivery card and Live work name it: "Design" for a UI ticket held
/// until its mockup is approved, "Build" while its Dev builds or fixes it, and while it's reviewed the roles of its
/// check step joined with " + " ("QA + Security"). None while it waits to start, after it, or once it's done.
pub(crate) fn ticket_step(state: &AppState, d: &Delivery, t: &DeliveryTicket, f: &DesignFacts) -> Option<String> {
    fn role(r: &String) -> &str {
        match r.as_str() {
            "qa" => "QA",
            "security" => "Security",
            "designer" => "Designer",
            "code_reviewer" => "Code Review",
            "dev" => "Dev",
            other => other,
        }
    }
    match t.state.as_str() {
        "started" | "changes" => Some("Build".into()),
        "review" | "closing" => t.checks.get(t.step).filter(|rs| !rs.is_empty()).map(|rs| rs.iter().map(role).collect::<Vec<_>>().join(" + ")),
        "open" if waits_for_design(state, d, t, f) => Some("Design".into()),
        _ => None,
    }
}

/// The roles that check ticket `t`: those its submit fixed for the round, or before one, those the LoftFlow gives it now
/// (a role with a label only on a ticket that carries it). LoftFlow Live shows the others as skipped.
fn reviewing_roles(state: &AppState, d: &Delivery, t: &DeliveryTicket) -> Vec<String> {
    if !t.checks.is_empty() {
        return t.checks.concat();
    }
    // Only whether the team has an agent in the role: picking which one is for the submit.
    crate::loftflow::checks(state, &d.project, &flow_group(state, d))
        .into_iter()
        .flatten()
        .filter(|r| r.label.as_deref().is_none_or(|l| has_label(state, d, t, l)))
        .filter(|r| !agents_in_role(state, d, &r.role).is_empty())
        .map(|r| r.role)
        .collect()
}

/// A Delivery's tickets as its card shows them: state, blockers, the agent at work on one in play (none while only
/// its CI is left), what a waiting one waits on, and since when one waits for CI.
fn tickets_json(state: &AppState, d: &Delivery) -> Value {
    let f = DesignFacts::of(state, d);
    let agent = |t: &DeliveryTicket| state.db.get_agent(builder_id(d, t)).ok().flatten().filter(|_| matches!(t.state.as_str(), "started" | "review" | "changes" | "closing") && !waiting_for_ci(t));
    json!(d.tickets.iter().map(|t| json!({ "number": t.number, "title": t.title, "state": t.state, "skipped": t.skipped, "waiting_on": t.waiting_on, "agent_id": agent(t).map(|a| a.id), "agent_name": agent(t).map(|a| a.name), "waiting": ticket_waits(state, d, t), "waiting_for_ci": waiting_for_ci(t), "waiting_for_loft_ci": waiting_for_loft_ci(t), "loft_ci": Some(t.loft_ci.as_str()).filter(|r| !r.is_empty()), "loft_ci_run": loft_ci_run_json(state, t), "loft_ci_error": Some(t.loft_ci_error.as_str()).filter(|e| !e.is_empty()), "ci_since": ci_since(t), "step": ticket_step(state, d, t, &f), "rounds": t.rounds, "change_rounds": t.change_rounds, "reviewers": reviewing_roles(state, d, t), "log": t.log })).collect::<Vec<_>>())
}

/// Ticket `t`'s CI run as its row shows it, null without one: [`ci_run_brief`], and whether it is the run of another
/// commit than the one Loft asked it for (`commit`), with the same content, reused (`reused`). A run recorded without
/// that commit is held against the ticket's own.
fn loft_ci_run_json(state: &AppState, t: &DeliveryTicket) -> Value {
    let Some(mut v) = ci_run_brief(state, &t.loft_ci) else { return Value::Null };
    let sha = v["sha"].as_str().unwrap_or_default().to_string();
    let same = |c: &String| c.starts_with(sha.as_str()) || sha.starts_with(c.as_str());
    let asked = if t.loft_ci_commit.is_empty() { t.commits.as_slice() } else { std::slice::from_ref(&t.loft_ci_commit) };
    v["reused"] = json!(!asked.is_empty() && !asked.iter().any(same));
    v["commit"] = json!(asked.last());
    v
}

/// CI run `id` as a Delivery's row shows it, None without one: its state and times, the check commands that passed only
/// when Loft ran it again from scratch (`flaky`), why it failed for the machine (`environment`), while it waits in
/// Loft CI's queue, where (`queue`, [`crate::loft_ci::InLine::json`]), and the command it runs, with when it is slow
/// (`pace`, [`crate::loft_ci::Pace::json`]).
fn ci_run_brief(state: &AppState, id: &str) -> Option<Value> {
    let run = Some(id).filter(|id| !id.is_empty()).and_then(|id| crate::loft_ci::get(state, id))?;
    let now = Utc::now();
    Some(json!({
        "id": run.id, "state": run.state, "sha": run.sha, "error": run.error,
        "started_at": run.started_at, "ended_at": run.ended_at, "duration_ms": run.duration_ms,
        "flaky": run.flaky(), "environment": run.environment().map(|(_, why)| why),
        "queue": crate::loft_ci::in_line(state, &run, now).map(|l| l.json()),
        "pace": crate::loft_ci::pace(state, &run, now).map(|p| p.json()),
    }))
}

/// The tickets whose CI run is `id`, each with its Delivery.
pub(crate) fn on_ci_run(state: &AppState, id: &str) -> Vec<(Delivery, i64)> {
    let all = state.db.all_deliveries().unwrap_or_default();
    all.into_iter().flat_map(|d| d.tickets.iter().filter(|t| t.loft_ci == id).map(|t| t.number).collect::<Vec<_>>().into_iter().map(move |n| (d.clone(), n))).collect()
}

/// What `d`'s [`Delivery::final_loft_ci`] is for, as the API names it.
pub(crate) fn final_run_kind(d: &Delivery) -> &'static str {
    if d.final_every_check { "every_check" } else { "final_review" }
}

/// The Delivery whose final review's CI run, or whose ready step's, is `id`.
pub(crate) fn on_final_ci_run(state: &AppState, id: &str) -> Option<Delivery> {
    state.db.all_deliveries().unwrap_or_default().into_iter().find(|d| d.final_loft_ci == id)
}

/// CI run `id` moved on (it started, a command started or ended, it ended, or its place in Loft CI's queue changed):
/// the clients showing a Delivery with a ticket or its final review on it are told, so the mark and the open CI run
/// follow it live.
pub(crate) fn ci_run_moved(state: &AppState, id: &str) {
    let all = state.db.all_deliveries().unwrap_or_default();
    for d in all.iter().filter(|d| d.final_loft_ci == id || d.tickets.iter().any(|t| t.loft_ci == id)) {
        changed(state, d);
    }
}

/// The open blockers outside `d`'s spec that its tickets wait on, each with the Delivery it belongs to
/// (null when it has none), so the user can start that one first: its project, and the groups its Start asks the
/// user to pick from ([`start_choices`]) when it asks.
fn waits_on(state: &AppState, d: &Delivery) -> Vec<Value> {
    let mut all: Vec<&String> = d.tickets.iter().filter(|t| t.state != "closed").flat_map(|t| &t.waiting_on).collect();
    all.dedup();
    if all.is_empty() {
        return vec![];
    }
    let others = state.db.all_deliveries().unwrap_or_default();
    let agents = state.db.list_agents().unwrap_or_default();
    all.iter()
        .map(|w| {
            let of = parse_blocker(w).and_then(|(repo, n)| others.iter().find(|o| o.repo.eq_ignore_ascii_case(repo) && o.ticket(n).is_some()));
            // `issue_id`: the spec's Loft issue, to start its Delivery from here.
            let issue = of.and_then(|o| state.db.task_of_issue(&o.repo, o.spec).ok().flatten());
            let delivery = of.map(|o| {
                let mut v = json!({ "repo": o.repo, "spec": o.spec, "project": o.project, "started": o.state != "planned", "issue_id": issue.as_ref().map(|t| t.id.clone()) });
                let groups = issue.as_ref().map(|t| start_choices(state, &agents, t)).unwrap_or_default();
                if !groups.is_empty() {
                    v["groups"] = json!(groups);
                }
                v
            });
            json!({ "blocker": w, "delivery": delivery })
        })
        .collect()
}

/// `GET /api/issues/{id}/delivery`: the Delivery of a standalone ticket's or a spec's Loft issue, for its
/// page: whether it started, who has it and its PR, and a spec's tickets. `null` when it has none, or for a Loft
/// issue whose project can't hold one, `started: false` with `cannot_start` saying why. An open spec on GitHub
/// also says who delivers it ([`spec_owner`]), with or without a Delivery here.
pub async fn issue_delivery(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    let t = state.db.get_task(&id)?.ok_or_else(not_found)?;
    let owner = spec_owner(&state, &t).await;
    // The groups Start delivery asks the user to pick from, when it asks.
    let groups = start_choices(&state, &state.db.list_agents()?, &t);
    let groups = (!groups.is_empty()).then(|| json!({ "groups": groups }));
    let Some(d) = delivery_of_task(&state, &t) else {
        // A Loft issue whose project can't hold its Delivery says why up front, so the card offers no Start.
        if t.github.is_none()
            && !t.project.trim().is_empty()
            && let Err(why) = own_repo(&state, &t.project)
        {
            return Ok(Json(json!({ "state": "planned", "started": false, "agent_id": null, "agent_name": null, "pr": null, "cannot_start": format!("Start delivery can't run here: {why}.") })));
        }
        if owner.is_none() && groups.is_none() {
            return Ok(Json(Value::Null));
        }
        let mut v = json!({ "state": "planned", "started": false, "under_way": false, "agent_id": null, "agent_name": null, "pr": null });
        if t.labels.iter().any(|l| l.eq_ignore_ascii_case("spec")) {
            v["spec"] = json!(true);
        }
        for more in [owner, groups].into_iter().flatten() {
            set_fields(&mut v, more);
        }
        return Ok(Json(v));
    };
    let mut v = delivery_json(&state, &d);
    for more in [owner, groups].into_iter().flatten() {
        set_fields(&mut v, more);
    }
    // The Follow-ups it left, for its page's measures.
    if v["measures"].is_object() {
        v["measures"]["follow_ups"] = crate::follow_ups::left_json(&crate::follow_ups::left_by(&state, &d));
    }
    Ok(Json(v))
}

/// `v` with `more`'s fields set on it.
fn set_fields(v: &mut Value, more: Value) {
    if let (Some(v), Value::Object(more)) = (v.as_object_mut(), more) {
        v.extend(more);
    }
}

/// Who delivers open spec `t` on GitHub, for its page (ADR 0008): `owner`, its Owner as mirrored (null when it has
/// none: open to the team), and `owner_is_you`, whether that's Loft's user. Outside the Owner's Loft, its tickets as
/// GitHub has them now, `github_tickets` (each `closed`, `in_progress` when labelled `in-progress`, or `open`, with
/// its `repo` when that isn't the spec's: Take over leaves its Owner as it is), or
/// `github_error` when they couldn't be read, and `mockups_elsewhere` ([`mockups_elsewhere`]) for Take over's
/// confirmation. None for any other issue, or while Loft's user isn't known.
async fn spec_owner(state: &AppState, t: &crate::db::Task) -> Option<Value> {
    let g = t.github.as_ref()?;
    if g.state != "open" || !t.labels.iter().any(|l| l.eq_ignore_ascii_case("spec")) {
        return None;
    }
    let me = crate::planning::login(state).await.ok()?;
    let owner = t.owner.trim();
    let mine = owner.eq_ignore_ascii_case(&me);
    let mut v = json!({ "owner": (!owner.is_empty()).then_some(owner), "owner_is_you": mine });
    if owner.is_empty() || mine {
        return Some(v);
    }
    // For Take over's confirmation to warn before anything changes.
    v["mockups_elsewhere"] = json!(mockups_elsewhere(state, &g.repo, g.number, &t.description));
    match spec_subs(state, &g.repo, g.number).await {
        Ok(subs) => {
            let tickets: Vec<Value> = subs
                .iter()
                .map(|x| {
                    let mut t = json!({ "number": x["number"], "title": x["title"], "state": if x["state"] != "open" { "closed" } else if issue_has_label(x, "in-progress") { "in_progress" } else { "open" } });
                    // One in another repo: Take over doesn't change its Owner.
                    let r = crate::planning::repo_of(x, &g.repo);
                    if !r.eq_ignore_ascii_case(&g.repo) {
                        t["repo"] = json!(r);
                    }
                    t
                })
                .collect();
            v["github_tickets"] = json!(tickets);
        }
        Err(e) => v["github_error"] = json!(e),
    }
    Some(v)
}

/// `GET /api/deliveries/summary`: every Delivery in one read, a spec's or a standalone ticket's (`standalone`), for
/// the Issues page's board: what `issue_delivery` shows, plus `repo` and `spec` (the ticket's number for a standalone
/// one, and `spec_id` for one kept in Loft) to tell which issue it belongs to, and each ticket's review verdicts (and
/// whether it is waiting for CI, since when). A standalone ticket's sends no tickets, like its own page: its card has none.
pub async fn summary_route(State(state): State<AppState>) -> ApiResult<Value> {
    let ds = state.db.all_deliveries()?;
    // Read once for every Delivery's Follow-ups: a merged spec's page has only this read to show them.
    let tasks = state.db.list_tasks().unwrap_or_default();
    let out: Vec<Value> = read_agents_once(&state, || ds
        .iter()
        .map(|d| {
            let mut v = delivery_json(&state, d);
            if v["measures"].is_object() {
                v["measures"]["follow_ups"] = crate::follow_ups::left_json(&crate::follow_ups::left_in(&tasks, d));
            }
            v["repo"] = json!(d.repo);
            v["spec"] = json!(d.spec);
            v["spec_id"] = json!(d.spec_id);
            v["local"] = json!(d.local);
            v["standalone"] = json!(d.standalone);
            // The spec's Loft issue, which the grill's end card links its state line to.
            v["issue_id"] = json!(delivery_task(&state, d).map(|t| t.id));
            match v["tickets"].as_array_mut() {
                Some(tickets) => {
                    for (t, j) in d.tickets.iter().zip(tickets) {
                        j["id"] = json!(t.id);
                        j["verdicts"] = json!(t.verdicts);
                    }
                }
                None => v["tickets"] = json!([]),
            }
            v
        })
        .collect());
    Ok(Json(json!(out)))
}

/// `d` ended, done or settled (its PR merged or closed) for the first time: the Simulator devices of its team's agents
/// are shut down and erased ([`crate::simulator::delivery_ended`]).
fn shut_team_devices(state: &AppState, d: &Delivery) {
    let agents = state.db.list_agents().unwrap_or_default();
    let team = agents.iter().filter(|a| in_team(&agents, d, a)).map(|a| a.id.clone()).collect();
    crate::simulator::delivery_ended(state, team);
}

/// Whether agent `id` is on the team of a Delivery under way ([`under_way`]): its Simulator device stays as it is when
/// another Delivery of its ends.
pub(crate) fn on_team_under_way(state: &AppState, id: &str) -> bool {
    let agents = state.db.list_agents().unwrap_or_default();
    let Some(a) = agents.iter().find(|a| a.id == id) else { return false };
    state.db.all_deliveries().unwrap_or_default().iter().filter(|d| under_way(d)).any(|d| in_team(&agents, d, a))
}

/// Whether `d` is under way, for the Home's Live work, Active projects and the Project page: started and not done. A ready PR whose CI Loft still follows
/// (it must be green before the Delivery is done) counts.
pub(crate) fn under_way(d: &Delivery) -> bool {
    match d.state.as_str() {
        "planned" | "settled" | "merged" => false,
        "ready" => follows_ready_ci(d),
        _ => true,
    }
}

/// Live work's order, by the state line's tone: Stalled first, then Waiting for CI and Paused, then the rest.
fn live_rank(v: &Value) -> u8 {
    match v["state_line"]["tone"].as_str() {
        Some("stalled") => 0,
        Some("ci" | "paused") => 1,
        _ => 2,
    }
}

/// What a step's agent does, when it isn't on a ticket.
fn step_what(step: &Step) -> Option<&'static str> {
    match step {
        Step::Assign => Some("handing out tickets"),
        Step::FinalReview { .. } => Some("the final review"),
        Step::FinalFixes { .. } => Some("the final fixes"),
        Step::Build { .. } | Step::Review { .. } => None,
    }
}

/// `GET /api/deliveries/live`: the Home's Live work. `deliveries`: each Delivery under way in every project, what its
/// card shows (`delivery_json`, a standalone ticket's one ticket included) plus its `title`, its spec's Loft issue
/// (`issue_id`, which Pause and Resume take), its `project`, and `steps`: each agent whose run is on one of its steps
/// now, with the ticket (or what it does without one) and `since` when that run started. A Stalled one with no run on
/// it names the Dev of each ticket it stalled on, since it stalled. `waiting`: the Dev of each submitted ticket, when
/// it isn't running, with what it waits `on` ("review", or "ci" once its reviewers passed), its LoftFlow `step` and since when. Ordered Stalled, then Waiting for CI and Paused,
/// then the rest, oldest first in each. `outside`: the agents running with no Delivery step, with their status line;
/// `idle`: the ids of the agents not running.
pub async fn live_route(State(state): State<AppState>) -> ApiResult<Value> {
    let agents = state.db.list_agents()?;
    let (running, steps): (std::collections::HashSet<String>, std::collections::HashMap<String, Vec<Wake>>) = {
        let rt = state.rt.lock().unwrap();
        (rt.running.keys().cloned().collect(), rt.delivery_running.iter().filter(|(id, w)| rt.running.contains_key(*id) && !w.is_empty()).map(|(id, w)| (id.clone(), w.clone())).collect())
    };
    let named = |id: &str| agents.iter().find(|a| a.id == id);
    let mut ds: Vec<Delivery> = state.db.all_deliveries()?.into_iter().filter(under_way).collect();
    ds.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    let mut out: Vec<Value> = ds
        .iter()
        .map(|d| {
            let mut v = delivery_json(&state, d);
            if d.standalone {
                v["tickets"] = tickets_json(&state, d);
            }
            let f = DesignFacts::of(&state, d);
            let issue = delivery_task(&state, d);
            let title = issue.as_ref().map(|t| t.title.clone()).filter(|t| !t.is_empty()).or_else(|| Some(d.title.clone()).filter(|t| !t.is_empty())).or_else(|| d.standalone.then(|| d.tickets.first().map(|t| t.title.clone())).flatten()).unwrap_or_else(|| format!("#{}", d.spec));
            let project = if d.project.is_empty() { d.repo.rsplit('/').next().unwrap_or(&d.repo).to_string() } else { d.project.clone() };
            let mut on: Vec<Value> = vec![];
            for a in agents.iter().filter(|a| running.contains(&a.id)) {
                for w in steps.get(&a.id).into_iter().flatten().filter(|w| w.repo == d.repo && w.spec == d.spec) {
                    let ticket = match &w.step {
                        Step::Build { ticket, .. } | Step::Review { ticket, .. } => Some(*ticket),
                        _ => None,
                    };
                    if on.iter().any(|s| s["agent_id"] == json!(a.id) && s["ticket"] == json!(ticket)) {
                        continue;
                    }
                    on.push(json!({ "agent_id": a.id, "agent_name": a.name, "ticket": ticket, "title": ticket.and_then(|n| d.ticket(n)).map(|t| t.title.as_str()), "what": step_what(&w.step), "step": ticket.and_then(|n| d.ticket(n)).and_then(|t| ticket_step(&state, d, t, &f)), "since": a.last_run_at }));
                }
            }
            // Stalled with nobody at work: who it stalled on, and since when.
            if on.is_empty() && d.state == "stalled" {
                for t in d.stalled_on.iter().filter_map(|n| d.ticket(*n)).filter(|t| matches!(t.state.as_str(), "started" | "changes")) {
                    if let Some(a) = named(builder_id(d, t)) {
                        on.push(json!({ "agent_id": a.id, "agent_name": a.name, "ticket": t.number, "title": t.title, "what": null, "step": ticket_step(&state, d, t, &f), "since": (!d.stalled_at.is_empty()).then_some(d.stalled_at.as_str()) }));
                    }
                }
            }
            // A submitted ticket's Dev, not running, waits on its review or, once its reviewers passed, its CI.
            let waiting: Vec<Value> = d
                .tickets
                .iter()
                .filter(|t| t.state == "review")
                .filter_map(|t| named(builder_id(d, t)).filter(|a| !running.contains(&a.id)).map(|a| (t, a)))
                .map(|(t, a)| {
                    let ci = waiting_for_ci(t);
                    let since = if ci { ci_since(t) } else { Some(t.submitted_at.as_str()).filter(|s| !s.is_empty()) };
                    let on = if waiting_for_loft_ci(t) { LOFT_CI } else if ci { "ci" } else { "review" };
                    json!({ "agent_id": a.id, "agent_name": a.name, "ticket": t.number, "title": t.title, "on": on, "step": ticket_step(&state, d, t, &f), "since": since })
                })
                .collect();
            v["repo"] = json!(d.repo);
            v["spec"] = json!(d.spec);
            v["standalone"] = json!(d.standalone);
            v["title"] = json!(title);
            v["waiting"] = json!(waiting);
            v["issue_id"] = json!(issue.map(|t| t.id));
            v["project"] = json!(project);
            v["created_at"] = json!(d.created_at);
            v["steps"] = json!(on);
            v
        })
        .collect();
    // Stable: oldest first within each group.
    out.sort_by_key(live_rank);
    let outside: Vec<Value> = agents
        .iter()
        .filter(|a| running.contains(&a.id) && !steps.contains_key(&a.id))
        .map(|a| json!({ "agent_id": a.id, "agent_name": a.name, "what": a.status_text, "since": a.last_run_at }))
        .collect();
    let idle: Vec<&str> = agents.iter().filter(|a| !running.contains(&a.id)).map(|a| a.id.as_str()).collect();
    Ok(Json(json!({ "deliveries": out, "outside": outside, "idle": idle })))
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
pub struct StartQuery {
    /// The user said yes to setting up git in a project folder that has none.
    init_git: bool,
    /// Which spec of a card with several, as `repo` and `spec` (two repos can each have a #1); the card's first one when absent.
    spec: Option<i64>,
    repo: Option<String>,
}

/// The project folder of a plan kept in Loft that hasn't started, when it has no git at all: a folder in
/// the projects folder, never an agent's workspace, with no `.git` (not even a file or a link) and not holding repos.
fn without_git(state: &AppState, d: &Delivery) -> Option<std::path::PathBuf> {
    if !d.local || !d.base.is_empty() {
        return None;
    }
    let dir = crate::repos::project_dir(state, &d.project)?;
    // A folder of several repos isn't set up as one: starting says why instead.
    std::fs::symlink_metadata(dir.join(".git")).is_err().then_some(dir).filter(|_| crate::repos::project_hint(state, &d.project).is_none())
}

/// `POST /api/agents/{id}/messages/{mid}/start-delivery`: the end-of-planning card's "Start delivery".
/// Starts the card's Delivery once and records on the card who got which ticket, so it shows as started
/// after a reload; a second press gets the card back without starting another ticket. A plan kept in Loft
/// whose folder has no git gets `needs_git` back instead, and `?init_git=true` sets git up first.
pub async fn start_from_card(State(state): State<AppState>, Path((id, mid)): Path<(String, i64)>, axum::extract::Query(q): axum::extract::Query<StartQuery>) -> ApiResult<Value> {
    let m = state.db.get_message(&id, mid)?.ok_or_else(not_found)?;
    // The card's first spec sits at its top, the others in `more`.
    let end = &m.meta["grill"]["end_card"];
    let is = |d: &Value| q.spec.is_none_or(|n| d["spec"].as_i64() == Some(n)) && q.repo.as_deref().is_none_or(|r| d["repo"].as_str() == Some(r));
    let entry = if is(&end["delivery"]) { None } else { end["more"].as_array().and_then(|a| a.iter().position(|e| is(&e["delivery"]))) };
    let card = &match entry {
        Some(i) => &end["more"][i],
        None => end,
    }["delivery"];
    if !is(card) {
        return Err(bad("This card has no such spec."));
    }
    let (Some(repo), Some(spec)) = (card["repo"].as_str(), card["spec"].as_i64()) else {
        return Err(bad("This card has no Delivery."));
    };
    let d = state.db.get_delivery(repo, spec)?;
    // Started already (running, stopped, done): the card's Start has nothing to do, and says what does.
    if let Some(d) = d.as_ref().filter(|d| d.state != "planned") {
        return Err(bad(already_started(&state, d)));
    }
    // Refused before the git question: nothing is set up for a Delivery that can't start yet.
    if let Some(why) = d.as_ref().and_then(|d| ui_grill_refusal(&state, d)) {
        return Err(bad(why));
    }
    // A plan kept in Loft in a folder with no git: ask first, and set it up only on the user's yes.
    if let Some(dir) = d.as_ref().and_then(|d| without_git(&state, d)) {
        if !q.init_git {
            return Ok(Json(json!({ "ok": false, "needs_git": true, "dir": dir.display().to_string(), "message": m })));
        }
        crate::greenfield::init_folder(&dir).await.map_err(bad)?;
    }
    // Its planner gone, in a project of several groups: the spec's page asks which one delivers it.
    if let Some(d) = d.as_ref().filter(|d| d.group.is_empty()) {
        let choices = group_choices(&state.db.list_agents()?, &d.project, &d.planner);
        if !choices.is_empty() {
            return Err(bad(format!("{} Start it from its page, which asks which one.", pick_group(&subject(d), &d.project, &choices))));
        }
    }
    let claim = reread_tickets(&state, repo, spec).await.map_err(|e| bad(format!("The Delivery didn't start: {e}")))?;
    let s = Box::pin(start(&state, repo, spec, &id, claim.as_ref(), None)).await.map_err(bad)?;
    // Another press started it meanwhile: refused the same way, and that press marks the card.
    if s.already {
        let d = state.db.get_delivery(repo, spec)?.ok_or_else(not_found)?;
        return Err(bad(already_started(&state, &d)));
    }
    if s.ticket > 0 || s.agent.role == "lead" || !s.design.is_empty() {
        let title = state.db.get_delivery(repo, spec)?.and_then(|d| d.ticket(s.ticket).map(|t| t.title.clone())).unwrap_or_default();
        let mut started = json!({ "ticket": s.ticket, "title": title, "agent_id": s.agent.id, "agent_name": s.agent.name, "at": crate::db::now() });
        if !s.design.is_empty() {
            started["design"] = json!(s.design);
        }
        if card["started"].is_null() {
            state.db.mark_delivery_started(&id, mid, entry, &started)?;
        }
    }
    let m = state.db.get_message(&id, mid)?.ok_or_else(not_found)?;
    state.emit(crate::state::Event::Message { message: json!(m) });
    Ok(Json(json!({ "ok": true, "message": m })))
}

/// Why the end-of-planning card's Start refuses a Delivery that isn't `planned` any more: the state it is in, and
/// only the button that carries it on (Reopen delivery or Resume), when one does.
fn already_started(state: &AppState, d: &Delivery) -> String {
    let merged = d.state == "merged" || tracked_pr(state, d).is_some_and(|p| p.state == "merged");
    let now = match d.state.as_str() {
        _ if merged => "merged",
        _ if waits_for_user(d) => "waiting for you",
        "ready" | "settled" => "done",
        "final_review" | "final_fixes" => "running",
        s => s,
    };
    let then = if can_reopen(state, d) {
        ": use Reopen delivery to build the new tickets"
    } else if can_resume(state, d) {
        ": use Resume to carry it on"
    } else {
        ""
    };
    format!("This Delivery is already {now}{then}.")
}

/// Every ticket of a Delivery Loft ran is closed: wakes the team's Code reviewer to review the whole spec
/// PR once. None when the project's LoftFlow has no final Code Review or the team has no Code reviewer (the PR is
/// then marked ready right away).
pub(crate) fn begin_final_review(state: &AppState, d: &Delivery) -> Option<String> {
    if !final_review_ahead(state, d) {
        return None;
    }
    let cr = team_role(state, d, "code_reviewer")?;
    // A ready call that failed before is moot: the Code reviewer's pass makes it again.
    let d = update(state, &d.repo, d.spec, |d| (d.state, d.ready_retry) = ("final_review".into(), false))?;
    start_final_loft_ci(state, &d);
    crate::agents::wake_on_ticket(state, &cr.id, &ticket_key(&d, None), false, final_brief(state, &d, &cr), wake_for(&d, Step::FinalReview { round: d.final_rounds }));
    let pr = if d.local { format!(" spec branch `{}`", d.branch) } else { d.pr.map(|pr| format!(" {} #{pr}", pr_name(&d))).unwrap_or_default() };
    let done = if d.standalone { "It passed its reviews" } else { "It was the spec's last open ticket" };
    Some(format!("\n{done}: {} (Code reviewer) is reviewing the whole{pr} now.", cr.name))
}

/// The Code reviewer role brief, sent with the wake that asks for the final review of the spec PR.
pub(crate) fn final_brief(state: &AppState, d: &Delivery, cr: &crate::db::Agent) -> String {
    let fix = what_you_fix(d, cr.fixes(), &if d.local { format!("Refs {}", d.spec_id) } else { format!("Refs #{}", d.spec) });
    let follow_ups = follow_up_rules(state, d, "mcp__loft__review_ticket", if d.standalone { "ticket" } else { "spec" }, Some(cr.fixes()));
    let repo = &d.repo;
    let pr = d.pr.unwrap_or_default();
    let tickets = d.tickets.iter().map(|t| format!("#{}", t.number)).collect::<Vec<_>>().join(", ");
    let done = if d.standalone { format!("ticket #{} passed QA and Security", d.spec) } else { format!("every ticket of spec #{} is closed ({tickets})", d.spec) };
    let again = if d.final_rounds > 0 { "\n- The Dev pushed fixes for your last notes: look again, at those fixes first." } else { "" };
    // Reopened for new tickets: what came before passed this review already.
    let scope = if d.reviewed_to.is_empty() {
        let base = pr_base(state, d).map_or_else(|| "the default branch".to_string(), |b| format!("`origin/{b}`"));
        format!("Pull the branch and review its whole diff against {base}")
    } else {
        // The spec PR's base; origin/HEAD (the default branch) while Loft doesn't know it.
        let base = pr_base(state, d).unwrap_or_else(|| "HEAD".into());
        format!(
            "The Delivery was reopened for new tickets: the commits up to `{short}` passed your review already, so review only the spec's own changes after it, `{diff}`, with the rest of the branch as context. That diff is against `{short}` merged with `origin/{base}` as it is now, so what the Devs merged in from `origin/{base}` since isn't in it, only their commits and how they resolved conflicts with it; don't review `git diff {sha}...origin/{branch}` or GitHub's compare, which include those merges",
            short = short(&d.reviewed_to),
            diff = reopen_diff(&d.reviewed_to, &base, &d.branch),
            sha = d.reviewed_to,
            branch = d.branch,
        )
    };
    if d.local {
        return format!(
            "[Loft Delivery: {about}] This is not a message from the user. You are the Code reviewer on this Delivery: {done}, and you review the whole {bname} `{branch}` once, {place}.\n\
             - Review the whole diff: correctness first (logic errors, edge cases, error handling, data loss, races), then what only shows across tickets: pieces that don't fit together, duplication, gaps in the tests.{again}\n\
             - {fix}\n\
             {follow_ups}- {own}\n\
             - When you're done, call `mcp__loft__review_ticket` with \"{spec_id}\": `verdict` \"changes\" if you found anything, however small (every finding in `notes`, each with its file, line and fix: the Dev fixes them all on this PR), otherwise \"pass\", which means nothing is left to fix, and `notes` saying what you checked.",
            about = subject(d),
            done = if d.standalone { format!("ticket \"{}\" (Loft issue {}) passed QA and Security", d.title, d.spec_id) } else { format!("every ticket of the spec (Loft issue {}) is done", d.spec_id) },
            bname = branch_name(d),
            spec_id = d.spec_id,
            branch = d.branch,
            place = {
                let each = |(r, base): &(String, String)| format!("`{}`, against `{base}` (`git diff {base}...{}`)", repo_shown(state, d, r), d.branch);
                match repos_of(d).as_slice() {
                    [one] => format!("in the project's own repo {}", each(one)),
                    all => format!("in each repo it changes: {}", all.iter().map(each).collect::<Vec<_>>().join("; ")),
                }
            },
            own = own_rules("review it", &final_arg(d)),
        );
    }
    format!(
        "[Loft Delivery: {about}] This is not a message from the user. You are the Code reviewer on this Delivery: {done}, and you review the whole {pname} https://github.com/{repo}/pull/{pr} once, on the {bname} `{branch}`.\n\
         - {scope}: correctness first (logic errors, edge cases, error handling, data loss, races), then what only shows across tickets: pieces that don't fit together, duplication, gaps in the tests.{again}\n\
         {loft_ci}- {fix}\n\
         {no_wait}{follow_ups}- {own}\n\
         - When you're done, call `mcp__loft__review_ticket` with {pr}: `verdict` \"changes\" if you found anything, however small (every finding in `notes`, each with its file, line and fix: the Dev fixes them all on this PR), otherwise \"pass\", which means nothing is left to fix, and `notes` saying what you checked.",
        about = subject(d),
        pname = pr_name(d),
        bname = branch_name(d),
        branch = d.branch,
        own = own_rules("review it", &final_arg(d)),
        no_wait = no_ci_wait(d, "give your verdict"),
        loft_ci = if used_loft_ci(d) {
            // The final CI run starts alongside this wake. Its id may still be the previous round's.
            let arg = pr.to_string();
            format!("- This project has Loft CI: Loft runs its CI recipe (its lint, type checks and whole test suite) on the {pname}'s last commit for this review. Don't run them yourself. {read} A red CI run is a finding, with the end of its log. It runs every check, also those the tickets' CI runs skipped by their `paths`: wait for its result before you pass.\n- {app}\n{recipe}", pname = pr_name(d), read = from_ci_run(&arg, cr.fixes() != "nothing"), app = app_from_ci(&arg, &[]), recipe = recipe_brief(d))
        } else {
            recipe_brief(d)
        },
    )
}

/// The CI recipe changes of `d` the user hasn't approved, as a line of the final Code Review's brief; empty without one.
fn recipe_brief(d: &Delivery) -> String {
    let file = crate::loft_ci::RECIPE_FILE;
    let shas = |state: &str| d.recipe_changes.iter().filter(|c| c.state == state && c.why != MOOT).map(|c| format!("`{}`", short(&c.sha))).collect::<Vec<_>>();
    let (asked, refused) = (shas("asked"), shas("refused"));
    if asked.is_empty() && refused.is_empty() {
        return String::new();
    }
    let mut parts = vec![];
    if !asked.is_empty() {
        parts.push(format!("on {} the user hasn't approved or refused yet", asked.join(", ")));
    }
    if !refused.is_empty() {
        parts.push(format!("on {} refused", refused.join(", ")));
    }
    format!(
        "- The branch changed `{file}` ({}). CI runs keep the base branch's recipe unless the user approved a change, and the {} goes ready only once its last commit has the base branch's recipe or one the user approved: a change to `{file}` is a finding when the spec doesn't ask for it, and never yours to approve.\n",
        parts.join("; "),
        pr_name(d),
    )
}

/// The command that shows a reopened Delivery's own changes since `reviewed_to`: the branch against `reviewed_to`
/// merged with the base as it is now, so the base's changes the Devs merged in since drop out.
fn reopen_diff(reviewed_to: &str, base: &str, branch: &str) -> String {
    format!("git fetch origin && git diff $(git merge-tree --write-tree origin/{base} {reviewed_to} | head -1) origin/{branch}")
}

/// Whether Reopen delivery applies to `d`: a spec's Delivery on GitHub that is done (its spec PR marked or found
/// ready) and has a ticket still open, published after it was done.
pub(crate) fn reopenable(d: &Delivery) -> bool {
    !d.local && !d.standalone && d.pr.is_some() && matches!(d.state.as_str(), "ready" | "settled") && d.tickets.iter().any(|t| t.state == "open")
}

/// Resume carries `d` on: it stopped (stalled, paused) or waits for the user, and nobody else holds its spec.
fn can_resume(state: &AppState, d: &Delivery) -> bool {
    (matches!(d.state.as_str(), "stalled" | "paused") || waits_for_user(d)) && !matches!(held_now(state, d), Some(Lost::To(_)))
}

/// [`reopenable`], and its spec PR isn't known to be merged or closed.
pub(crate) fn can_reopen(state: &AppState, d: &Delivery) -> bool {
    reopenable(d) && tracked_pr(state, d).is_none_or(|p| p.state == "open" && !p.gone)
}

/// Reopen delivery: a done spec Delivery with new open tickets runs again. Its spec PR goes back to draft, the
/// Lead (or, with none, the Dev) is woken with the ready tickets, and once they close, the Code reviewer's final
/// review covers only the commits after the branch's head now (`reviewed_to`) before the PR is ready again.
pub async fn reopen(state: &AppState, repo: &str, spec: i64) -> Result<String, String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.ok_or("Nothing was reopened: the Delivery record is gone.")?;
    if !reopenable(&d) {
        let why = match d.state.as_str() {
            _ if d.local || d.standalone => "only a spec's Delivery on GitHub reopens",
            "ready" | "settled" => "no ticket of the spec is open",
            _ => "it isn't done",
        };
        return Err(format!("Nothing was reopened: {why}."));
    }
    let pr = d.pr.expect("reopenable");
    // Who takes the new tickets, before anything changes on GitHub.
    let lead = lead_of(state, &d);
    let next = next_ticket(state, &d).map(|t| t.number);
    let ready: Vec<String> = by_priority(state, &d, ready_tickets(state, &d)).iter().map(|t| tag(&d, t)).collect();
    let agent = builder(state, &d, &d.planner);
    if lead.is_none() && agent.is_none() {
        return Err("Nothing was reopened: nobody can build the tickets, the team has no Dev and the agent that planned the spec is gone.".into());
    }
    if ready.is_empty() || (lead.is_none() && next.is_none()) {
        return Err("Nothing was reopened: every open ticket of the spec is blocked.".into());
    }
    let p = crate::github::get(state, &format!("/repos/{repo}/pulls/{pr}")).await.map_err(|e| format!("Nothing was reopened: couldn't read spec PR #{pr}: {e}"))?;
    if p["state"] != "open" {
        let how = if p["merged"] == true { "merged" } else { "closed" };
        return Err(format!("Nothing was reopened: spec PR #{pr} is {how}, so publish the new tickets in a new spec."));
    }
    let head = branch_head(state, &d).await.map_err(|e| format!("Nothing was reopened: {e}"))?;
    if p["draft"] != true {
        to_draft(state, &p).await.map_err(|e| format!("Nothing was reopened: couldn't put spec PR #{pr} back to draft: {e}"))?;
    }
    let d = update(state, repo, spec, |d| {
        d.state = "running".into();
        (d.done_at, d.ready_retry, d.final_rounds, d.current) = (String::new(), false, 0, None);
        d.ended_at.clear();
        (d.final_ci, d.final_ci_since, d.final_ci_fix) = (String::new(), String::new(), String::new());
        d.final_no_ci.clear();
        d.reviewed_to = head.clone();
        d.draft_again = None;
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    track_pr(state, &d).await;
    tracing::info!("delivery {repo}#{spec}: reopened at {}", short(&head));
    if let Some(lead) = lead {
        wake_lead(state, &d, &lead, &format!("The user reopened this Delivery for tickets published after it was done: hand them out. Ready now: {}.", ready.join(", ")));
        return Ok(format!("Reopened: spec PR #{pr} is a draft again, and {} hands out {}.", lead.name, list_of(&ready)));
    }
    let (n, agent) = (next.expect("checked"), agent.expect("checked"));
    begin(state, &d, n, &agent).await.map_err(|e| format!("Reopened, but {e}: the mirror's next poll starts it."))?;
    Ok(format!("Reopened: spec PR #{pr} is a draft again, and {} is building #{n}.", agent.name))
}

/// The final Code Review of `d` passed (or passed and couldn't mark the spec PR ready), or the Dev fixed the ready spec
/// PR's red CI, but a ticket joined the spec meanwhile (Fix in this Delivery, #741): instead of being ready, the Delivery
/// builds again, as after Reopen delivery, and its next final review covers only the commits after the branch's head
/// now. A spec PR marked ready already stops being followed, and goes back to draft when the ticket starts ([`begin`]).
/// None when every ticket is closed. The caller holds the repo's publish lock. The line for the reply.
pub(crate) async fn build_again(state: &AppState, d: &Delivery) -> Option<String> {
    let d = state.db.get_delivery(&d.repo, d.spec).ok().flatten().filter(|d| !d.local)?;
    let open: Vec<String> = d.tickets.iter().filter(|t| t.state != "closed").map(|t| tag(&d, t)).collect();
    if open.is_empty() {
        return None;
    }
    let ready = !d.final_ci.is_empty();
    // What passed. Without GitHub's answer, the next final review covers the whole PR again.
    let head = branch_head(state, &d).await.ok();
    let d = update(state, &d.repo, d.spec, |d| {
        if d.state == "stalled" {
            d.unstall();
        }
        d.state = "running".into();
        (d.ready_retry, d.final_rounds, d.current) = (false, 0, None);
        (d.final_ci, d.final_ci_since, d.final_ci_fix) = (String::new(), String::new(), String::new());
        d.final_no_ci.clear();
        if let Some(head) = &head {
            d.reviewed_to = head.clone();
        }
    })?;
    tracing::info!("delivery {}#{}: building again for {} after its final review", d.repo, d.spec, open.join(", "));
    let next = Box::pin(advance(state, &d.repo, d.spec)).await;
    let (them, pr) = (if open.len() == 1 { "it" } else { "them" }, format!("{} #{}", pr_name(&d), d.pr.unwrap_or_default()));
    Some(if ready {
        format!(" {} joined the spec while its CI was red, so the Delivery builds {them} before {pr} can be merged: the PR goes back to draft when {} starts, and the next final review covers only what comes after.{next}", list_of(&open), if open.len() == 1 { "it" } else { "the first" })
    } else {
        format!(" {} joined the spec during the final Code Review, so {pr} stays a draft: the Delivery builds {them} first, and the next final review covers only what comes after.{next}", list_of(&open))
    })
}

/// Puts the PR `p` (as GitHub's pulls API gives it) back to draft. What GitHub said when it refused.
async fn to_draft(state: &AppState, p: &Value) -> Result<(), String> {
    let query = "mutation($id: ID!) { convertPullRequestToDraft(input: { pullRequestId: $id }) { pullRequest { isDraft } } }";
    let v = crate::github::request(state, reqwest::Method::POST, "/graphql", Some(json!({ "query": query, "variables": { "id": p["node_id"] } }))).await.map_err(|e| e.to_string())?;
    match v["errors"].as_array().and_then(|es| es.first()) {
        Some(e) => Err(e["message"].as_str().unwrap_or("GitHub refused").to_string()),
        None => Ok(()),
    }
}

/// Ticket #n of a spec's Delivery on GitHub starts while its spec PR is open and ready for review (tickets
/// published after the ready, started without Reopen delivery): the PR goes back to draft, as Reopen does, so
/// the workflows that skip drafts save again, and it's marked ready the usual way once the tickets close. The
/// card's line, or None when the PR is a draft already, isn't open, or Loft couldn't read it.
async fn back_to_draft(state: &AppState, d: &Delivery, n: i64) -> Option<crate::db::DraftAgain> {
    let pr = d.pr.filter(|_| !d.local && !d.standalone)?;
    let p = match crate::github::get(state, &format!("/repos/{}/pulls/{pr}", d.repo)).await {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("delivery {}#{}: couldn't read spec PR #{pr} to keep it a draft: {e}", d.repo, d.spec);
            return None;
        }
    };
    if p["state"] != "open" || p["draft"] != false {
        return None;
    }
    let again = match to_draft(state, &p).await {
        Ok(()) => crate::db::DraftAgain { ok: true, text: format!("Spec PR #{pr} is a draft again: #{n} started while it was ready for review. Loft marks it ready again once the tickets close.") },
        Err(e) => crate::db::DraftAgain {
            ok: false,
            text: format!("Spec PR #{pr} stayed ready for review when #{n} started: GitHub refused to put it back to draft ({e}). Every push runs its whole CI until you make it a draft on GitHub."),
        },
    };
    tracing::info!("delivery {}#{}: {}", d.repo, d.spec, again.text);
    Some(again)
}

/// `POST /api/issues/{id}/reopen-delivery`: Reopen delivery on a spec's Delivery card.
pub async fn reopen_from_issue(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Value> {
    let d = delivery_of_issue(&state, &id)?;
    let message = reopen(&state, &d.repo, d.spec).await.map_err(bad)?;
    card_reply(&state, &d, message)
}

/// `POST /api/deliveries/reopen` with `{ repo, spec }`: Reopen on the Needs you item for new tickets on a done Delivery.
pub async fn reopen_route(State(state): State<AppState>, Json(w): Json<Which>) -> ApiResult<Value> {
    let message = reopen(&state, &w.repo, w.spec).await.map_err(bad)?;
    Ok(Json(json!({ "ok": true, "message": message })))
}

/// The Delivery whose spec PR (or spec) the number names in its final review, or in a plan kept in Loft whose spec
/// is the Loft issue named, with the repo's publish lock held, and the name to use in replies. Looked up with the
/// tickets of the same number in every project `me` works in ([`one_of`]): None when it names a ticket.
async fn final_of(state: &AppState, me: &crate::db::Agent, args: &Value) -> Result<(String, String, Option<Delivery>, tokio::sync::OwnedMutexGuard<()>), String> {
    let num = number_of(&args["number"]).ok_or("number is required")?;
    let name = name_of(&num);
    let (repos, hit) = named(state, me, &num, &name).await?;
    let (slug, fin) = match hit {
        Some((d, _, fin)) => (d.repo, fin),
        None if repos.is_empty() => return Err(crate::planning::github_home(state, me).await.err().unwrap_or_else(|| "none of your projects is on GitHub".into())),
        None => (repos[0].clone(), false),
    };
    let held = state.publish_locks.of(&slug).lock_owned().await;
    // Read again with the lock held.
    let d = named_in(state, std::slice::from_ref(&slug), &num)?.into_iter().find(|h| fin && h.2).map(|(d, _, _)| d);
    Ok((slug, name, d, held))
}

/// `submit_ticket` for fixes asked for in the final Code Review: wakes the Code reviewer to look again. Fixes for
/// the CI of the ready PR go back to Loft following it instead. None when #number isn't a spec PR waiting for
/// fixes, so it's a ticket.
async fn final_submit(state: &AppState, me: &crate::db::Agent, args: &Value, commits: &[String], handed: &crate::follow_ups::Given, after: &str) -> Option<Result<String, String>> {
    let (slug, n, d, _held) = final_of(state, me, args).await.ok()?;
    let d = d.filter(|d| d.step_state() == "final_fixes")?;
    if let Err(e) = refuse_paused(&d) {
        return Some(Err(e));
    }
    if d.dev != me.id {
        return Some(Err(format!("{n}'s fixes are with another agent: only the agent fixing it submits them.")));
    }
    let made = match crate::follow_ups::made(state, &d, None, me, "dev", handed, after) {
        Ok(m) => m,
        Err(e) => return Some(Err(e)),
    };
    if let Err(e) = refuse_behind(state, &d).await {
        return Some(Err(e));
    }
    let shas = commits.iter().map(|c| format!("`{}`", short(c))).collect::<Vec<_>>().join(", ");
    // A fix for the ready PR's CI: Loft follows the CI again, with no new Code Review.
    if d.final_ci == "fixing" {
        if let Err(e) = refuse_unpushed(state, &d, commits).await {
            return Some(Err(e));
        }
        // A ticket joined the spec while the Dev fixed it (Fix in this Delivery): it's built before the PR can be merged.
        if let Some(again) = Box::pin(build_again(state, &d)).await {
            let fu = final_follow_ups(state, &d, me, &made).await;
            return Some(Ok(format!("Submitted the CI fixes for the ready {}: {shas}.{again}{fu}", final_tag(&d))));
        }
        let Some(d) = update(state, &slug, d.spec, |d| {
            d.unstall();
            d.state = "ready".into();
            (d.final_ci, d.final_ci_since) = ("following".into(), crate::db::now());
            d.final_ci_fix = commits.last().cloned().unwrap_or_default();
            d.final_no_ci.clear();
        }) else {
            return Some(Err("The Delivery record couldn't be saved.".into()));
        };
        let followed = follow_ready_ci_or(state, &d).await;
        let fu = final_follow_ups(state, &d, me, &made).await;
        return Some(Ok(format!("Submitted the CI fixes for the ready {}: {shas}. Loft follows its CI again, and tells the user it can be merged once it's green.{followed}{fu}", final_tag(&d))));
    }
    // Fixes with no final review (Loft asked for the CI recipe back, or its run of every check failed, on a team with no
    // Code reviewer): on to the ready step.
    let Some(cr) = team_role(state, &d, "code_reviewer").filter(|_| crate::loftflow::has_final_review(state, &d.project, &flow_group(state, &d))) else {
        let Some(d) = update(state, &slug, d.spec, |d| {
            d.unstall();
            d.state = "running".into();
            // A red run of every check doesn't count for the fixes, even with the same last commit.
            if whole_run_red(d) {
                d.final_loft_ci.clear();
            }
        }) else {
            return Some(Err("The Delivery record couldn't be saved.".into()));
        };
        let next = match Box::pin(crate::planning::after_tickets(state, &d)).await {
            Ok(line) => line.unwrap_or_default(),
            Err(e) => format!(" But {e}: Loft tries again on its next poll."),
        };
        let fu = final_follow_ups(state, &d, me, &made).await;
        return Some(Ok(format!("Submitted the fixes for {}: {shas}.{next}{fu}", final_tag(&d))));
    };
    let Some(d) = update(state, &slug, d.spec, |d| {
        d.unstall();
        d.state = "final_review".into();
    }) else {
        return Some(Err("The Delivery record couldn't be saved.".into()));
    };
    let step = Step::FinalReview { round: d.final_rounds };
    start_final_loft_ci(state, &d);
    crate::agents::wake_on_ticket(state, &cr.id, &ticket_key(&d, None), false, format!("{}\n- The fixes: {shas}.", final_brief(state, &d, &cr)), wake_for(&d, step));
    let fu = final_follow_ups(state, &d, me, &made).await;
    Some(Ok(format!("Submitted the fixes for {}: {} (Code reviewer) is looking again.{fu}", final_tag(&d), cr.name)))
}

/// The Follow-ups the Dev `handed` in with fixes for the spec PR: their issues, listed in a comment on the spec PR (in
/// a plan kept in Loft, a note on the spec's Loft issue). What to add to the submit's answer.
async fn final_follow_ups(state: &AppState, d: &Delivery, me: &crate::db::Agent, made: &crate::follow_ups::Made) -> String {
    if made.is_empty() {
        return String::new();
    }
    crate::follow_ups::save(state, made).await;
    let body = format!("**Dev** ({}) submitted fixes for {}.\n\n{}", me.name, final_tag(d), crate::follow_ups::listed(made, d.local));
    let refused = if d.local {
        note(state, &d.spec_id, &me.id, &body);
        String::new()
    } else {
        let pr = d.pr.unwrap_or_default();
        match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/issues/{pr}/comments", d.repo), Some(json!({ "body": body }))).await {
            Ok(_) => String::new(),
            Err(e) => format!(" The Follow-ups' list couldn't be posted on #{pr} ({e}), but their Loft issues are made."),
        }
    };
    format!("{}{refused}", crate::follow_ups::answer(made))
}

/// `review_ticket` from the Code reviewer: its verdict on the whole spec PR. Any finding is changes, which go
/// back to the Dev (or, on the project's last round, to the user); a pass marks the
/// spec PR ready to merge.
async fn final_review(state: &AppState, me: &crate::db::Agent, args: &Value, verdict: &str, notes: &str, handed: &crate::follow_ups::Given, after: &str) -> Result<String, String> {
    let (slug, n, d, _held) = final_of(state, me, args).await?;
    let d = d.filter(|d| d.step_state() == "final_review").ok_or_else(|| format!("{n} isn't a spec PR waiting for its Code Review: the Code reviewer reviews the whole spec PR once every ticket is closed."))?;
    refuse_paused(&d)?;
    refuse_outsider(state, &d, me)?;
    // The Delivery was found by the caller's GitHub repo, which another project folder can share.
    if !agents_in_role(state, &d, "code_reviewer").iter().any(|a| a.id == me.id) {
        return Err(format!("{n} is reviewed by the Code reviewer agents of the project {}, and you aren't one: nothing was posted.", d.project.trim()));
    }
    let pr = d.pr.unwrap_or_default();
    if !d.local && pr == 0 {
        return Err("The Delivery has no spec PR.".into());
    }
    // Tests and docs the Code reviewer committed itself, checked before anything is posted.
    let mine = reviewer_commits(state, &d, None, me, args).await?;
    // The Follow-ups' issues are saved once the verdict is posted, so a refused post leaves none behind.
    let made = crate::follow_ups::made(state, &d, None, me, "code_reviewer", handed, after)?;
    let shown = committed(&mine);
    let line = format!("{} committed on the {} `{}`: {shown}.", me.name, branch_name(&d), d.branch);
    let notes = match (mine.is_empty(), verdict) {
        (true, _) => notes.to_string(),
        (false, "pass") => format!("{notes}\n\n{line}"),
        _ => format!("{notes}\n\n{line} Pull it before you fix."),
    };
    let notes = notes.trim();
    let what = if d.local { "spec branch".to_string() } else { pr_name(&d).to_string() };
    let head = if verdict == "pass" {
        format!("**Code reviewer** ({}) passed the {what}.", me.name)
    } else {
        format!("**Code reviewer** ({}) asks for changes on the {what}.", me.name)
    };
    let body = format!("{head}{}", if notes.is_empty() { String::new() } else { format!("\n\n{notes}") });
    let body = if made.is_empty() { body } else { format!("{body}\n\n{}", crate::follow_ups::listed(&made, d.local)) };
    let on = if d.local {
        note(state, &d.spec_id, &me.id, &body);
        "the spec's Loft issue".to_string()
    } else {
        crate::github::request(state, reqwest::Method::POST, &format!("/repos/{slug}/issues/{pr}/comments"), Some(json!({ "body": body })))
            .await
            .map_err(|e| format!("Couldn't post the verdict on #{pr}: {e}. Call review_ticket again."))?;
        format!("#{pr}")
    };
    crate::follow_ups::save(state, &made).await;
    let fu = crate::follow_ups::answer(&made);
    let d = if d.state == "stalled" { update(state, &slug, d.spec, Delivery::unstall).unwrap_or(d) } else { d };
    if verdict == "pass" {
        let on = if mine.is_empty() { on } else { format!("{on}, with your commits {shown}") };
        if d.local {
            let ready = local_ready(state, &d);
            return Ok(format!("Posted your pass on {on}.{ready}{fu}"));
        }
        let _ = crate::github::request(state, reqwest::Method::DELETE, &format!("/repos/{slug}/issues/{pr}/labels/changes-requested"), None).await;
        // A ticket joined the spec during the review (Fix in this Delivery): it's built before the PR is ready.
        if let Some(again) = Box::pin(build_again(state, &d)).await {
            return Ok(format!("Posted your pass on {on}.{again}{fu}"));
        }
        // A change to the CI recipe nobody approved doesn't go ready with it.
        match recipe_hold(state, &d).await {
            Ok(Some(held)) => return Ok(format!("Posted your pass on {on}.{held}{fu}")),
            Ok(None) => {}
            Err(e) => return Ok(format!("Posted your pass on {on}. But {e}: Loft tries again on its next poll.{fu}")),
        }
        let what = if d.standalone { "PR" } else { "Spec PR" };
        let ready = match crate::planning::ready_if_done(state, &d).await {
            Ok(Some(_)) => format!(" {what} #{pr} is ready for review now, and the user is told it can be merged once its CI is green."),
            Ok(None) => format!(" {what} #{pr} was no longer a draft, so it was left as it is."),
            Err(e) => format!(" But {e}: Loft tries again on its next poll."),
        };
        return Ok(format!("Posted your pass on {on}.{ready}{fu}"));
    }
    let labelled = if d.local { String::new() } else { label_issue(state, &slug, pr, "changes-requested").await.err().map(|e| format!(" The comment is posted, but {e}.")).unwrap_or_default() };
    let (rounds, limit) = (d.final_rounds + 1, max_rounds(state, &d));
    let stuck = rounds >= limit;
    update(state, &slug, d.spec, |d| {
        d.final_rounds = rounds;
        d.final_change_rounds.push(ChangeRound::now(&["code_reviewer"]));
        d.state = if stuck { "needs_human" } else { "final_fixes" }.into();
        d.last_notes = notes.into();
    })
    .ok_or("The Delivery record couldn't be saved.")?;
    if stuck {
        let why = needs_human(state, &d, None, rounds, notes).await;
        return Ok(format!("Posted your changes on {on}.{labelled}{fu} That's round {rounds} of changes on the {what}, so it waits for the user now{why}."));
    }
    let runner = suite_runner(&d, used_loft_ci(&d));
    let brief = if d.local {
        format!(
            "[Loft Delivery: {about}] This is not a message from the user. {who} (Code reviewer) asked for changes on the spec branch `{branch}` (round {rounds} of {limit}):\n\n{notes}\n\n\
             Fix them on that branch with new commits, each ending with `Refs {spec_id}`. {push} Then call `mcp__loft__submit_ticket` with \"{spec_id}\" and the new commits, oldest first.\n{own}",
        own = own_rules("build and check the work", &final_arg(&d)),
        push = one_push(state, &d, None, runner),
            about = subject(&d),
            spec_id = d.spec_id,
            who = me.name,
            branch = d.branch,
        )
    } else {
        format!(
            "[Loft Delivery: {about}] This is not a message from the user. {who} (Code reviewer) asked for changes on the {pname} https://github.com/{slug}/pull/{pr} (round {rounds} of {limit}):\n\n{notes}\n\n\
             Fix them on the {bname} `{branch}` with new commits, each ending with `Refs #{spec}`. {push} Then call `mcp__loft__submit_ticket` with {pr} and the new commits, oldest first.\n{suite}{no_wait}{own}",
        own = own_rules("build and check the work", &final_arg(&d)),
        no_wait = no_ci_wait(&d, "submit"),
        push = one_push(state, &d, None, runner),
        suite = no_whole_suite(runner),
            about = subject(&d),
            pname = pr_name(&d),
            bname = branch_name(&d),
            spec = d.spec,
            who = me.name,
            branch = d.branch,
        )
    };
    crate::agents::wake_on_ticket(state, &d.dev, &ticket_key(&d, None), true, brief, wake_for(&d, Step::FinalFixes { round: rounds }));
    Ok(format!("Posted your changes on {on}.{labelled}{fu} The Dev is fixing them (round {rounds} of {limit}); the {what} {}.", if d.local { "isn't merged" } else { "stays a draft" }))
}

/// A plan kept in Loft whose last review passed: ready for the user's Merge, which Needs you and the
/// end-of-planning card offer. A standalone ticket's Loft issue is ready with no agent meanwhile, so the user can
/// edit or send it and Live work doesn't list it as active; Merge marks it done. The line for the reply.
pub(crate) fn local_ready(state: &AppState, d: &Delivery) -> String {
    update(state, &d.repo, d.spec, |d| d.state = "ready".into());
    if let Some(mut x) = state.db.get_task(&d.spec_id).ok().flatten().filter(|x| d.standalone && x.state() == "open") {
        x.agent_id = None;
        crate::tasks::set_status(state, &mut x, "ready", "loft", Some("Passed its reviews: waits for your Merge"));
    }
    done(state, &d.repo, d.spec);
    format!(" The {} `{}` is ready to merge into {}: the user is offered Merge.", branch_name(d), d.branch, merge_into(d))
}

/// The Delivery is done: Loft marked its spec PR ready and its CI is green, or set a plan kept in Loft to ready. Only the first
/// time (a retried ready call finds `done_at` set): Needs you gets its Delivery done item, and the agent that
/// planned it and the team's Lead (once, when they're the same) are woken with a summary, in a run whose reply is an Unread reply.
pub(crate) fn done(state: &AppState, repo: &str, spec: i64) {
    let mut first = false;
    let Some(d) = update(state, repo, spec, |d| {
        if d.done_at.is_empty() {
            (d.done_at, first) = (crate::db::now(), true);
            if d.ended_at.is_empty() {
                d.ended_at = d.done_at.clone();
            }
        }
    }) else {
        return;
    };
    if !first {
        return;
    }
    shut_team_devices(state, &d);
    let planner = Some(d.planner.as_str()).filter(|p| !p.is_empty()).and_then(|p| state.db.get_agent(p).ok().flatten());
    let lead = team_role(state, &d, "lead");
    if planner.is_none() && lead.is_none() {
        return tracing::info!("delivery {repo}#{spec}: done, with nobody to tell but the user");
    }
    let lead_is_planner = planner.as_ref().zip(lead.as_ref()).is_some_and(|(p, l)| p.id == l.id);
    if let Some(p) = &planner {
        crate::agents::wake_with_reply(state, &p.id, done_brief(state, &d, false));
    }
    if let Some(l) = lead.filter(|_| !lead_is_planner) {
        crate::agents::wake_with_reply(state, &l.id, done_brief(state, &d, planner.is_none()));
    }
}

/// `d` runs: one the user starts now (planned until then) starts its time ([`Delivery::started_at`]).
fn run(d: &mut Delivery) {
    if d.state == "planned" && d.started_at.is_empty() {
        d.started_at = crate::db::now();
    }
    d.state = "running".into();
}

/// `d`'s time stops now ([`Delivery::ended_at`]), unless it stopped already.
fn ended(d: &mut Delivery) {
    if d.ended_at.is_empty() {
        d.ended_at = crate::db::now();
    }
}

/// What a Delivery measured: its time by the clock, from Start to its PR ready with a green CI (pauses and waits
/// included), and its Change rounds, its tickets' and its final review's, with how many each role (or "ci") asked for.
#[derive(Debug, PartialEq)]
pub(crate) struct Measures {
    /// None for a Delivery started before Loft measured them: it shows only what it recorded.
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    /// Seconds from the start to its end, or to `now` while it runs.
    pub elapsed: Option<i64>,
    pub rounds: usize,
    /// By role or "ci": a Change round several roles asked for counts once for each.
    pub by: std::collections::BTreeMap<String, usize>,
}

pub(crate) fn measures(d: &Delivery, now: DateTime<Utc>) -> Measures {
    let at = |s: &str| DateTime::parse_from_rfc3339(s).ok().map(|t| t.with_timezone(&Utc));
    let started = at(&d.started_at);
    let ended = at(&d.ended_at);
    let elapsed = started.map(|s| (ended.unwrap_or(now) - s).num_seconds().max(0));
    let all: Vec<&ChangeRound> = d.tickets.iter().flat_map(|t| &t.change_rounds).chain(&d.final_change_rounds).collect();
    let mut by = std::collections::BTreeMap::new();
    for who in all.iter().flat_map(|r| &r.by) {
        *by.entry(who.clone()).or_insert(0) += 1;
    }
    let set = |s: &String| Some(s.clone()).filter(|s| !s.is_empty());
    Measures { started_at: started.and(set(&d.started_at)), ended_at: started.and(set(&d.ended_at)), elapsed, rounds: all.len(), by }
}

/// A span of seconds as the user reads it: "45 s", "12 min", "3 h 5 min", "2 d 4 h".
fn span_text(secs: i64) -> String {
    let (m, h, days) = (secs / 60, secs / 3600, secs / 86_400);
    match () {
        _ if secs < 60 => format!("{secs} s"),
        _ if h == 0 => format!("{m} min"),
        _ if days == 0 => if m % 60 == 0 { format!("{h} h") } else { format!("{h} h {} min", m % 60) },
        _ => if h % 24 == 0 { format!("{days} d") } else { format!("{days} d {} h", h % 24) },
    }
}

/// The time and Change rounds of `d`, for its done summary: "Took 3 h 5 min, from Start to its PR ready with a green CI.
/// 3 Change rounds: CI 1, QA 2." None for a Delivery started before Loft measured them.
pub(crate) fn measures_line(d: &Delivery) -> Option<String> {
    let m = measures(d, Utc::now());
    let took = m.elapsed?;
    let to = if d.local { format!("its {} ready to merge", branch_name(d)) } else { format!("its {} ready with a green CI", pr_name(d)) };
    let rounds = match m.rounds {
        0 => "No Change rounds.".to_string(),
        n => {
            let by: Vec<String> = m.by.iter().map(|(who, k)| format!("{} {k}", match who.as_str() { "ci" => "CI", LOFT_CI => "Loft CI", _ => crate::planning::role_label(who) })).collect();
            format!("{n} Change round{}: {}.", if n == 1 { "" } else { "s" }, by.join(", "))
        }
    };
    Some(format!("Took {}, from Start to {to}. {rounds}", span_text(took)))
}

/// The Delivery done item's short line of measures, to fit its reason: "Took 3 h 5 min, 3 Change rounds, 12 min of
/// GitHub Actions." Only what `d` recorded: no time or Change rounds for one started before Loft measured them, no
/// Actions for a plan kept in Loft. None when that leaves nothing.
pub(crate) fn measures_short(d: &Delivery) -> Option<String> {
    let m = measures(d, Utc::now());
    let mut parts = vec![];
    if let Some(took) = m.elapsed {
        parts.push(format!("took {}", span_text(took)));
        parts.push(format!("{} Change round{}", m.rounds, if m.rounds == 1 { "" } else { "s" }));
    }
    if !d.local {
        parts.push(format!("{} min of GitHub Actions", crate::actions::total(&d.actions_runs)));
    }
    let line = parts.join(", ");
    let mut c = line.chars();
    c.next().map(|f| format!("{}{}.", f.to_uppercase(), c.as_str()))
}

/// What a Delivery on GitHub spent on Actions, for its done summary: its jobs' time, and what that used up of the
/// Billing account's Included usage, in Linux minutes, when macOS or Windows jobs weigh more. None for a plan kept in Loft.
pub(crate) fn minutes_line(d: &Delivery) -> Option<String> {
    let (n, w) = (crate::actions::total(&d.actions_runs), crate::actions::weighted_total(&d.actions_runs));
    let weighted = if w > n { format!(" ({w} Linux minutes of the Billing account's Included usage: {})", crate::actions::weights_text()) } else { String::new() };
    (!d.local).then(|| format!("GitHub Actions: {n} min of jobs on its {} `{}`{weighted}.", branch_name(d), d.branch))
}

/// The CI jobs of `d` that passed only on Loft's re-run, for its done summary: "Flaky CI (failed, then passed on
/// Loft's re-run): `test` on `c1c1c1c` for #41 (https://…)." None when there were none.
pub(crate) fn flaky_line(d: &Delivery) -> Option<String> {
    jobs_line(d, &d.flaky, "Flaky CI (failed, then passed on Loft's re-run)")
}

/// The CI jobs of `d` that failed for GitHub's infrastructure and passed on Loft's re-run, for its done summary beside
/// [`flaky_line`]: "Infrastructure failures (re-run by Loft): `test` on `c1c1c1c` for #41 (https://…)." None when there
/// were none.
pub(crate) fn infra_line(d: &Delivery) -> Option<String> {
    jobs_line(d, &d.infra_failures, "Infrastructure failures (re-run by Loft)")
}

/// `jobs`, CI jobs of `d`, each with its commit, its tickets (or the ready PR) and its link, after `label`.
fn jobs_line(d: &Delivery, jobs: &[crate::db::Flaky], label: &str) -> Option<String> {
    let each = jobs.iter().map(|f| {
        let tickets = d.tickets.iter().filter(|t| f.tickets.contains(&t.number)).map(|t| tag(d, t)).collect::<Vec<_>>();
        let of = if tickets.is_empty() { format!(" of the ready {}", final_tag(d)) } else { format!(" for {}", list_of(&tickets)) };
        let link = if f.url.is_empty() { String::new() } else { format!(" ({})", f.url) };
        format!("`{}` on `{}`{of}{link}", f.job, short(&f.head))
    });
    let each: Vec<String> = each.collect();
    (!each.is_empty()).then(|| format!("{label}: {}.", each.join("; ")))
}

/// The summary the done wake carries: the spec, its PR (or branch), the tickets closed, its measures and the Follow-ups it
/// left.
fn done_brief(state: &AppState, d: &Delivery, lead: bool) -> String {
    let issue = delivery_task(state, d);
    let title = title_of(d, issue.as_ref().map(|t| t.title.as_str()));
    let about = subject(d);
    // A plan kept in Loft's subject is its title already.
    let named = if d.local || title == about { about.clone() } else { format!("{about} \"{title}\"") };
    let lead = if lead { " You get this as the team's Lead: the agent that planned it is gone." } else { "" };
    let ready = if d.local {
        format!("Its {} `{}` is ready to merge into {}: the user is offered Merge.", branch_name(d), d.branch, merge_into(d))
    } else {
        format!("Loft marked its {} https://github.com/{}/pull/{} ready for review: the user merges it.", pr_name(d), d.repo, d.pr.unwrap_or_default())
    };
    let closed: Vec<String> = d.tickets.iter().filter(|t| t.state == "closed").map(|t| if d.local { format!("\"{}\"", t.title) } else { format!("#{} \"{}\"", t.number, t.title) }).collect();
    let closed = if d.standalone || closed.is_empty() { String::new() } else { format!("\n- Tickets closed: {}.", closed.join(", ")) };
    let measured = measures_line(d).map(|m| format!("\n- {m}")).unwrap_or_default();
    let minutes = minutes_line(d).map(|m| format!("\n- {m}")).unwrap_or_default();
    let flaky = [flaky_line(d), infra_line(d)].into_iter().flatten().map(|m| format!("\n- {m}")).collect::<String>();
    // The Follow-ups it left, each a link to its Loft issue.
    let left = crate::follow_ups::left_list(&crate::follow_ups::left_by(state, d), |t| format!("[{}](/issues/{})", t.title, t.id));
    let left = left.map(|l| format!("\n- {}", l.replace("\n- ", "\n  - "))).unwrap_or_default();
    format!(
        "[Loft Delivery: {about}] This is not a message from the user. The Delivery of {named} is done.{lead}\n- {ready}{closed}{measured}{minutes}{flaky}{left}\n\
         Nothing is left to build: tell the user in a line or two."
    )
}

#[derive(serde::Deserialize)]
pub struct Which {
    pub(crate) repo: String,
    pub(crate) spec: i64,
}

/// `GET /api/deliveries/state?repo=&spec=`: where a Delivery stands, for the end-of-planning card's Merge.
pub async fn state_route(State(state): State<AppState>, axum::extract::Query(w): axum::extract::Query<Which>) -> ApiResult<Value> {
    let d = state.db.get_delivery(&w.repo, w.spec)?.ok_or_else(not_found)?;
    Ok(Json(json!({ "state": d.state, "local": d.local, "branch": d.branch, "base": d.base })))
}

/// `POST /api/deliveries/merge` with `{ repo, spec }`: Merge for a plan kept in Loft.
pub async fn merge_route(State(state): State<AppState>, Json(w): Json<Which>) -> ApiResult<Value> {
    let message = merge(&state, &w.repo, w.spec).await.map_err(bad)?;
    state.emit(crate::state::Event::Issues { project: w.repo.trim_start_matches("loft:").to_string() });
    Ok(Json(json!({ "ok": true, "message": message })))
}

/// The Dev's clone of the project's own repo `project`: a checkout in its workspace (a few levels deep)
/// whose `origin` is that folder.
fn dev_clone(state: &AppState, d: &Delivery, project: &std::path::Path) -> Option<std::path::PathBuf> {
    fn walk(dir: &std::path::Path, depth: usize, project: &std::path::Path) -> Option<std::path::PathBuf> {
        let mut dirs: Vec<_> = std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        dirs.sort();
        for p in dirs {
            let hidden = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.') || n == "node_modules" || n == "target");
            if hidden || !p.is_dir() {
                continue;
            }
            if crate::repos::own_git_dir(&p) {
                let cfg = std::fs::read_to_string(p.join(".git").join("config")).unwrap_or_default();
                let origin = cfg.split("[remote \"origin\"]").nth(1).unwrap_or("").split("\n[").next().unwrap_or("");
                let url = origin.lines().find_map(|l| l.trim().strip_prefix("url").map(|r| r.trim_start().trim_start_matches('=').trim()));
                let to = url.map(|u| std::path::PathBuf::from(u.strip_prefix("file://").unwrap_or(u)));
                if to.and_then(|t| t.canonical().ok()).is_some_and(|t| t == project) {
                    return Some(p);
                }
            } else if depth < 3
                && let Some(found) = walk(&p, depth + 1, project)
            {
                return Some(found);
            }
        }
        None
    }
    if d.dev.is_empty() {
        return None;
    }
    walk(&crate::agents::workspace(state, &d.dev), 1, &project.canonical().ok()?)
}

/// Merges a plan kept in Loft whose last review passed: its spec branch, as the Dev last pushed it, into
/// the branch it started from, in the Dev's own clone of each repo it changes. The project's folders are only
/// read from, never written to. Its spec's Loft issue is then done.
pub async fn merge(state: &AppState, repo: &str, spec: i64) -> Result<String, String> {
    let _held = state.publish_locks.of(repo).lock_owned().await;
    let d = state.db.get_delivery(repo, spec).map_err(|e| e.to_string())?.filter(|d| d.local).ok_or("There's no plan kept in Loft with that Delivery.")?;
    match d.state.as_str() {
        "ready" => {}
        "merged" => return Ok(format!("`{}` is already merged into {}.", d.branch, merge_into(&d))),
        _ => return Err(format!("{} isn't ready to merge yet: its reviews haven't all passed.", subject(&d))),
    }
    // Every repo is checked before any is merged: a conflict anywhere merges nothing, so a plan is never half merged.
    let repos = repos_of(&d);
    let one = repos.len() == 1;
    let mut ready = vec![];
    for (r, into) in &repos {
        let project = repo_dir(state, &d.project, r).map_err(|e| format!("Nothing was merged: {e}."))?;
        let at = if one { String::new() } else { format!(" in {}", if r.is_empty() { d.project.trim() } else { r }) };
        ready.push(prepare_merge(state, &d, &project, into, &at).await?);
    }
    let mut merged: Vec<String> = vec![];
    for m in &ready {
        match finish_merge(&d, m).await {
            Ok(line) => merged.push(line),
            Err(e) if !merged.is_empty() => return Err(format!("{} But then: {e}", merged.join(" "))),
            Err(e) => return Err(e),
        }
    }
    update(state, repo, spec, |d| d.state = "merged".into());
    if let Ok(Some(mut t)) = state.db.get_task(&d.spec_id) {
        crate::tasks::set_status(state, &mut t, "done", "user", Some(&format!("Merged `{}` into {}", d.branch, merge_into(&d))));
    }
    Ok(merged.join(" "))
}

/// One repo's merge, checked and ready to write: the Dev's clone, the branch merged into and both tips, and
/// the merged tree (None when the spec branch is already in the base).
struct Merge {
    dir: std::path::PathBuf,
    into: String,
    base: String,
    branch: String,
    tree: Option<String>,
}

/// Reads what merging `d`'s spec branch into `into` in the Dev's clone of the repo `project` takes, writing no
/// branch: Err when it can't, or wouldn't merge cleanly. `at` names the repo in a plan of several (" in api").
async fn prepare_merge(state: &AppState, d: &Delivery, project: &std::path::Path, into: &str, at: &str) -> Result<Merge, String> {
    let dir = dev_clone(state, d, project).ok_or_else(|| format!("Nothing was merged: the Dev has no clone of `{}` in its workspace.", project.display()))?;
    let shown = dir.display();
    let spec_ref = format!("refs/remotes/origin/{}", d.branch);
    git(&dir, &["fetch", "-q", "origin", &format!("+refs/heads/{0}:{spec_ref}", d.branch), &format!("+refs/heads/{into}:refs/remotes/origin/{into}")])
        .await
        .map_err(|e| format!("Nothing was merged: couldn't fetch `{}` into `{shown}`: {e}", d.branch))?;
    let at_dir = dir.as_path();
    let tip = |r: String| async move { git(at_dir, &["rev-parse", "--verify", "--quiet", &format!("{r}^{{commit}}")]).await.ok() };
    // The clone's own base branch, or the project's when the clone has none yet.
    let base = match tip(format!("refs/heads/{into}")).await {
        Some(b) => b,
        None => tip(format!("refs/remotes/origin/{into}")).await.ok_or_else(|| format!("Nothing was merged: `{into}` isn't in `{shown}`."))?,
    };
    let branch = tip(spec_ref).await.ok_or_else(|| format!("Nothing was merged: `{}` isn't in `{shown}`.", d.branch))?;
    let tree = if git(&dir, &["merge-base", "--is-ancestor", &branch, &base]).await.is_ok() {
        None
    } else {
        let tree = git(&dir, &["merge-tree", "--write-tree", "--no-messages", &base, &branch]).await;
        let tree = tree.ok().and_then(|t| t.lines().next().map(str::to_string)).filter(|t| !t.is_empty());
        Some(tree.ok_or_else(|| format!("`{}` doesn't merge cleanly into `{into}`{at}, so nothing was merged.", d.branch))?)
    };
    Ok(Merge { dir, into: into.to_string(), base, branch, tree })
}

/// Writes a merge [`prepare_merge`] checked: the line saying so.
async fn finish_merge(d: &Delivery, m: &Merge) -> Result<String, String> {
    let (dir, into, base, branch) = (&m.dir, &m.into, &m.base, &m.branch);
    let base_ref = format!("refs/heads/{into}");
    let merged = format!("Merged `{}` into `{into}` in the Dev's clone `{}`.", d.branch, dir.display());
    let Some(tree) = &m.tree else {
        if git(dir, &["rev-parse", "--verify", "--quiet", &base_ref]).await.is_err() {
            git(dir, &["branch", into, base]).await.map_err(|e| format!("Nothing was merged: {e}"))?;
        }
        return Ok(merged);
    };
    let message = format!("Merge {}", subject(d));
    let commit = git(dir, &["commit-tree", tree, "-p", base, "-p", branch, "-m", &message]).await.map_err(|e| format!("Nothing was merged: {e}"))?;
    let on = git(dir, &["symbolic-ref", "--quiet", "HEAD"]).await.unwrap_or_default();
    if on == base_ref {
        // The Dev has the base checked out: its files follow, and git refuses rather than lose its uncommitted work.
        git(dir, &["merge", "-q", "--ff-only", &commit]).await.map_err(|e| format!("Nothing was merged: {e}"))?;
    } else {
        // Moves the branch only from the commit read above (or makes it), so a change since then fails instead of being lost.
        let old = if git(dir, &["rev-parse", "--verify", "--quiet", &base_ref]).await.is_ok() { base.as_str() } else { "" };
        git(dir, &["update-ref", "-m", &message, &base_ref, &commit, old]).await.map_err(|e| format!("Nothing was merged: {e}"))?;
    }
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acceptance_criteria_are_the_items_of_their_section_without_checkboxes() {
        let body = "## What to build\n\n- not a criterion\n\n## Acceptance criteria\n\n- [ ] Saves a note.\n  wrapped, still the first\n  - a sub-item\n- [x] Lists the notes.\n* Plain bullet.\n3. Numbered.\n```\n- in code\n```\n\n## Branch\n\n- not one either";
        assert_eq!(acceptance_criteria(body), ["Saves a note.", "Lists the notes.", "Plain bullet.", "Numbered."]);
        assert_eq!(acceptance_criteria("### Critérios de aceite:\n\n- [ ] Funciona."), ["Funciona."]);
        assert!(acceptance_criteria("## What to build\n\n- [ ] A task list, not criteria.").is_empty());
        assert!(acceptance_criteria("#12 isn't a heading\n## Acceptance criteria\n\n- [ ]   \n").is_empty());
        // QA r1: a deeper heading groups criteria inside the section; one as high as its own ends it.
        let grouped = "## Acceptance criteria\n\n### Web\n- [ ] One.\n#### Mobile web\n- [ ] Two.\n### iOS\n- [ ] Three.\n## Branch\n- [ ] Not one.";
        assert_eq!(acceptance_criteria(grouped), ["One.", "Two.", "Three."]);
        assert_eq!(acceptance_criteria("### Acceptance criteria\n- [ ] One.\n## Notes\n- [ ] Not one."), ["One."]);
        assert_eq!(acceptance_criteria("## Critérios de aceitação\n\n- [ ] Funciona.\n## Branch"), ["Funciona."]);
        assert_eq!(acceptance_criteria("## CRITÉRIOS DE ACEITAÇÃO\n- [ ] Funciona."), ["Funciona."]);
        assert_eq!(acceptance_criteria("## Criterios de aceitacao\n- [ ] Funciona."), ["Funciona."]);
    }

    /// QA r1: MCP clients send numbers as text, so a map entry's `criterion` may be `"2"` or `"#2"`, or `2.0`.
    #[test]
    fn a_map_criterion_is_its_number_as_an_integer_or_integer_text() {
        let criteria = ["One.".to_string(), "Two.".to_string()];
        let map = serde_json::json!([{ "criterion": "1", "file": "f", "test": "t" }, { "criterion": " #2 ", "manual": "m" }]);
        let proofs = proofs_in("#9", &map, &criteria).unwrap();
        assert_eq!(proofs.iter().map(|p| (p.criterion, p.text.as_str())).collect::<Vec<_>>(), [(1, "One."), (2, "Two.")]);
        assert_eq!(proofs_in("#9", &serde_json::json!([{ "criterion": 1.0, "file": "f", "test": "t" }, { "criterion": 2, "manual": "m" }]), &criteria).unwrap().len(), 2);
        for bad in [serde_json::json!("one"), serde_json::json!(1.5), serde_json::json!(-1), serde_json::json!(null)] {
            let err = proofs_in("#9", &serde_json::json!([{ "criterion": bad, "manual": "m" }]), &criteria).unwrap_err();
            assert_eq!(err, format!("map entry 1's `criterion` is {bad}: it must be the criterion's number, 1 to 2. Loft took nothing in."));
        }
        let err = proofs_in("#9", &serde_json::json!([{ "criterion": "3", "manual": "m" }]), &criteria).unwrap_err();
        assert_eq!(err, "map entry 1 names criterion 3, but the ticket's acceptance criteria are numbered 1 to 2. Loft took nothing in.");
    }

    /// A plan kept in Loft gets no step of proposing the first CI recipe (#783), and a Delivery that had it doesn't
    /// get it again: Loft asks GitHub nothing for either.
    #[tokio::test]
    async fn a_plan_kept_in_loft_or_a_delivery_asked_before_gets_no_recipe_step() {
        let st = crate::planning::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        // A repo with a workflow and no CI recipe: a Delivery on GitHub never asked before gets the step.
        let workflows = serde_json::json!([{ "type": "file", "name": "ci.yml" }]);
        fake.route("GET", "/repos/octo/kept/contents/.github/workflows", 200, workflows);
        record_spec(&st, "octo/kept", 40, "kept", "", "spec/40-kept");
        crate::project_settings::set(&st, "kept", crate::project_settings::LOFT_CI, &serde_json::json!("on"), None).unwrap();
        let mut d = st.db.get_delivery("octo/kept", 40).unwrap().unwrap();
        d.local = true;
        assert!(asks_for_recipe(&st, &d).await.is_none());
        for step in ["asked", "proposed", "none"] {
            (d.local, d.recipe_step) = (false, step.into());
            assert!(asks_for_recipe(&st, &d).await.is_none(), "{step}");
        }
        assert_eq!(st.db.get_delivery("octo/kept", 40).unwrap().unwrap().recipe_step, "");
        assert!(fake.seen("/").is_empty(), "nothing asked of GitHub: {:?}", fake.seen("/").iter().map(|s| &s.path).collect::<Vec<_>>());
        d.recipe_step.clear();
        assert_eq!(asks_for_recipe(&st, &d).await.map(|d| d.recipe_step), Some("asked".into()), "the step, never asked before");
    }

    /// While another Delivery in work of the repo is on its first CI recipe (#783), one that starts gets no step of its
    /// own (its `loft-ci.toml` would conflict with the other's), and Loft asks GitHub nothing for it.
    #[tokio::test]
    async fn a_delivery_gets_no_recipe_step_while_another_of_its_repo_is_on_one() {
        let st = crate::planning::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        fake.route("GET", "/repos/octo/twice/contents/.github/workflows", 200, serde_json::json!([{ "type": "file", "name": "ci.yml" }]));
        crate::project_settings::set(&st, "twice", crate::project_settings::LOFT_CI, &serde_json::json!("on"), None).unwrap();
        record_spec(&st, "octo/twice", 40, "twice", "", "spec/40-one");
        record_spec(&st, "octo/twice", 50, "twice", "", "spec/50-two");
        let second = update(&st, "octo/twice", 50, |d| d.state = "running".into()).unwrap();
        for step in ["asked", "proposed"] {
            update(&st, "octo/twice", 40, |d| (d.state, d.recipe_step) = ("running".into(), step.into())).unwrap();
            assert!(asks_for_recipe(&st, &second).await.is_none(), "{step}");
        }
        assert!(fake.seen("/").is_empty());
        // The other refused its recipe, or ended: this one gets the step.
        update(&st, "octo/twice", 40, |d| d.recipe_step = "none".into()).unwrap();
        assert_eq!(asks_for_recipe(&st, &second).await.map(|d| d.recipe_step), Some("asked".into()));
        update(&st, "octo/twice", 50, |d| d.recipe_step.clear()).unwrap();
        update(&st, "octo/twice", 40, |d| (d.state, d.recipe_step) = ("ready".into(), "proposed".into())).unwrap();
        assert_eq!(asks_for_recipe(&st, &second).await.map(|d| d.recipe_step), Some("asked".into()));
    }

    /// A Delivery without Loft CI that recorded no recipe (never asked for a first one, #1238, or the Lead's step #783
    /// unanswered or answered with none): its branch's recipe and its base branch's are read through GitHub, and with
    /// neither nothing holds its PR and nothing is checked out. One Loft couldn't read holds it, to try again.
    #[tokio::test]
    async fn a_delivery_asked_for_a_first_recipe_that_recorded_none_reads_the_branch_on_github_only() {
        let st = crate::planning::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        record_spec(&st, "octo/norecipe", 40, "norecipe", "", "spec/40-none");
        let (read, base) = ("/repos/octo/norecipe/contents/loft-ci.toml?ref=spec/40-none", "/repos/octo/norecipe/contents/loft-ci.toml");
        // Never asked (Loft CI off or no recipe, #1238) reads it too.
        for step in ["", "none", "asked"] {
            let d = update(&st, "octo/norecipe", 40, |d| (d.state, d.recipe_step) = ("final_review".into(), step.into())).unwrap();
            assert_eq!(recipe_hold(&st, &d).await, Ok(None), "{step}");
        }
        assert_eq!(fake.seen("/").iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), [read, base, read, base, read, base]);
        assert!(!crate::loft_ci::root(&st).exists(), "no checkout");
        fake.route("GET", read, 502, serde_json::json!({ "message": "Bad gateway" }));
        let d = st.db.get_delivery("octo/norecipe", 40).unwrap().unwrap();
        assert!(recipe_hold(&st, &d).await.unwrap_err().starts_with("Loft couldn't read loft-ci.toml on `spec/40-none` on GitHub"));
        assert!(st.db.get_delivery("octo/norecipe", 40).unwrap().unwrap().ready_retry, "tried again");
    }

    /// A running Delivery of spec #spec on `repo` in project "prio", its tickets open and unblocked, the spec and
    /// each ticket mirrored as a Loft issue with its priority: `tickets` are (number, priority).
    fn prioritised(st: &AppState, repo: &str, spec: (i64, &str), tickets: &[(i64, &str)]) -> Delivery {
        let mirror = |n: i64, priority: &str| {
            let github = Some(crate::db::GithubLink { repo: repo.into(), number: n, ..Default::default() });
            let t = crate::db::Task { id: uuid::Uuid::new_v4().to_string(), title: format!("#{n}"), priority: priority.into(), github, ..Default::default() };
            st.db.save_task(&t).unwrap();
        };
        mirror(spec.0, spec.1);
        record_spec(st, repo, spec.0, "prio", "", "spec/x");
        for &(n, p) in tickets {
            mirror(n, p);
        }
        update(st, repo, spec.0, |d| {
            d.state = "running".into();
            d.tickets = tickets.iter().map(|&(n, _)| DeliveryTicket::new(n, format!("T{n}"), vec![], "open")).collect();
        })
        .unwrap()
    }

    /// An agent of `role` working in `projects` (the first its main one), with a device of its own in the fake
    /// simctl in `state` ("Booted" or "Shutdown"): the agent and its device's UDID.
    #[cfg(unix)]
    fn with_device(st: &AppState, name: &str, role: &str, projects: &[&str], state: &str) -> (crate::db::Agent, String) {
        let a = crate::tasks::tests::agent(st, name);
        let a = st.db.update_agent(&a.id, |a| {
            a.role = role.into();
            a.project = projects[0].into();
            a.projects = projects.iter().map(|p| p.to_string()).collect();
        })
        .unwrap()
        .unwrap();
        let udid = crate::simulator::tests::device(st, &format!("{name} (Loft)"), state, 9);
        st.db.set_agent_device(&a.id, &udid).unwrap();
        (a, udid)
    }

    /// Waits for a Simulator cleanup's clean log other than `before`, which comes once every device it erases is
    /// done: its lines, as (agent, command, what was done).
    #[cfg(unix)]
    async fn cleanup_log(st: &AppState, before: &[(String, String, String)]) -> Vec<(String, String, String)> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while std::time::Instant::now() < deadline {
            let axum::Json(log) = crate::sweep::log(axum::extract::State(st.clone()), Default::default()).await;
            let mut lines: Vec<_> = log.lines.iter().map(|l| (l.agent.clone(), l.command.clone(), l.done.clone())).collect();
            lines.sort();
            if log.what == "Simulator cleanup" && lines != before {
                return lines;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("no Simulator cleanup");
    }

    /// #714, #722: a Delivery that ends done shuts down its team's booted devices and erases them at once (not
    /// deleted: the same UDID stays), a shut-down one with data too, the one of an agent still running when that run
    /// ends; the devices of an agent on the team of another Delivery under way, of agents off the team and the user's
    /// own stay as they are. Each erase is a line of the clean log, with its `simctl erase`.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_done_deliverys_team_devices_are_erased_now_or_when_their_run_ends() {
        let mut st = crate::tasks::tests::state();
        crate::simulator::tests::fake_xcrun(&mut st);
        let d = prioritised(&st, "octo/sims", (10, "normal"), &[(11, "normal")]);
        let (dev, dev_udid) = with_device(&st, "Builder", "dev", &["prio"], "Booted");
        let (qa, qa_udid) = with_device(&st, "Tester", "qa", &["prio"], "Booted");
        let (_, busy_udid) = with_device(&st, "Guard", "security", &["prio", "other"], "Booted");
        let (_, off_udid) = with_device(&st, "Elsewhere", "dev", &["else"], "Booted");
        let (idle, idle_udid) = with_device(&st, "Drawer", "designer", &["prio"], "Shutdown");
        let users = crate::simulator::tests::device(&st, "iPhone 17", "Booted", 7);
        // Guard is on the team of another Delivery, still running.
        record_spec(&st, "octo/other", 20, "other", "", "spec/y");
        update(&st, "octo/other", 20, |d| d.state = "running".into()).unwrap();
        st.rt.lock().unwrap().running.insert(qa.id.clone(), Default::default());

        // Done as Loft ends it: its PR ready and its CI green.
        let d = update(&st, &d.repo, d.spec, |d| d.state = "ready".into()).unwrap();
        done(&st, &d.repo, d.spec);
        let erased = |u: &str| format!("xcrun simctl shutdown {u} && xcrun simctl erase {u}");
        let first = cleanup_log(&st, &[]).await;
        let mut want = vec![(dev.id.clone(), erased(&dev_udid), "Erased Simulator device".into()), (idle.id.clone(), format!("xcrun simctl erase {idle_udid}"), "Erased Simulator device".into())];
        want.sort();
        assert_eq!(first, want);
        let state = |u: &str| crate::simulator::tests::state_of(&st, u);
        let data = |u: &str| crate::simulator::tests::data_of(&st, u);
        for u in [&dev_udid, &idle_udid] {
            assert_eq!((state(u).as_deref(), data(u)), (Some("Shutdown"), 0), "{u} erased, not deleted");
        }
        assert_eq!(st.db.agent_device(&dev.id).unwrap().as_deref(), Some(dev_udid.as_str()), "the same UDID");
        for u in [&qa_udid, &busy_udid, &off_udid, &users] {
            assert_eq!((state(u).as_deref(), data(u) > 0), (Some("Booted"), true), "{u} stays as it is");
        }
        let log = crate::simulator::tests::simctl_log(&st);
        assert_eq!(log.matches("simctl erase").count(), 2, "nothing else erased: {log}");
        assert!(!log.contains("delete"), "{log}");

        // Tester's run ends: its device is erased then.
        st.rt.lock().unwrap().running.remove(&qa.id);
        crate::simulator::run_left(&st, &qa.id);
        assert_eq!(cleanup_log(&st, &first).await, [(qa.id.clone(), erased(&qa_udid), "Erased Simulator device".into())]);
        assert_eq!((state(&qa_udid).as_deref(), data(&qa_udid)), (Some("Shutdown"), 0));
        // Once: its next run's end leaves it alone, and so does the Delivery done again, or another end of the team's
        // (erased, not used since: simctl still reports a pristine device's size).
        crate::simulator::run_left(&st, &qa.id);
        done(&st, &d.repo, d.spec);
        crate::simulator::delivery_ended(&st, vec![dev.id.clone(), qa.id.clone(), idle.id.clone()]);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(crate::simulator::tests::simctl_log(&st).matches("simctl erase").count(), 3);
        assert_eq!(state(&busy_udid).as_deref(), Some("Booted"), "the idle timeout sees to it");
    }

    /// #714, #722: the same when the Delivery is cancelled, its PR closed unmerged; an agent running then that joins
    /// another Delivery under way before its run ends keeps its device as it is.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_cancelled_deliverys_team_devices_are_erased_but_not_one_on_another_delivery() {
        let mut st = crate::tasks::tests::state();
        crate::simulator::tests::fake_xcrun(&mut st);
        let d = prioritised(&st, "octo/sims", (10, "normal"), &[(11, "normal")]);
        let (dev, dev_udid) = with_device(&st, "Builder", "dev", &["prio"], "Booted");
        let (qa, qa_udid) = with_device(&st, "Tester", "qa", &["prio"], "Booted");
        st.rt.lock().unwrap().running.insert(qa.id.clone(), Default::default());

        assert!(settle(&st, &d, "closed"));
        assert_eq!(cleanup_log(&st, &[]).await, [(dev.id.clone(), format!("xcrun simctl shutdown {dev_udid} && xcrun simctl erase {dev_udid}"), "Erased Simulator device".into())]);
        assert_eq!(crate::simulator::tests::state_of(&st, &dev_udid).as_deref(), Some("Shutdown"));
        assert_eq!(crate::simulator::tests::data_of(&st, &dev_udid), 0);

        // Tester joins another Delivery under way before its run ends.
        st.db.update_agent(&qa.id, |a| a.projects.push("other".into())).unwrap();
        record_spec(&st, "octo/other", 20, "other", "", "spec/y");
        update(&st, "octo/other", 20, |d| d.state = "final_review".into()).unwrap();
        st.rt.lock().unwrap().running.remove(&qa.id);
        crate::simulator::run_left(&st, &qa.id);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(crate::simulator::tests::state_of(&st, &qa_udid).as_deref(), Some("Booted"));
        assert!(crate::simulator::tests::data_of(&st, &qa_udid) > 0);
        assert_eq!(crate::simulator::tests::simctl_log(&st).matches("simctl erase").count(), 1);
    }

    /// #714: a ready PR closed unmerged while Loft still follows its CI, found by the CI poller before the card says so,
    /// settles the Delivery there: its team's devices are erased too, each a line of the clean log.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_ready_pr_closed_while_its_ci_is_followed_erases_the_teams_devices() {
        let (fake, mut st) = (crate::github::tests::fake_github(), crate::planning::tests::state());
        crate::simulator::tests::fake_xcrun(&mut st);
        let slug = "octo/sims-ready-closed";
        let d = prioritised(&st, slug, (10, "normal"), &[(11, "normal")]);
        let (dev, dev_udid) = with_device(&st, "Builder", "dev", &["prio"], "Booted");
        let (_, off_udid) = with_device(&st, "Elsewhere", "dev", &["else"], "Booted");
        let d = update(&st, &d.repo, d.spec, |d| (d.state, d.final_ci, d.pr) = ("ready".into(), "following".into(), Some(12))).unwrap();
        fake.route("GET", &format!("/repos/{slug}/pulls/12"), 200, json!({ "number": 12, "state": "closed", "merged": false }));

        let said = follow_ready_ci(&st, &d).await.unwrap();
        assert!(said.contains("Loft stopped following its CI"), "{said}");
        assert_eq!(st.db.get_delivery(slug, 10).unwrap().unwrap().state, "settled");
        assert_eq!(cleanup_log(&st, &[]).await, [(dev.id.clone(), format!("xcrun simctl shutdown {dev_udid} && xcrun simctl erase {dev_udid}"), "Erased Simulator device".into())]);
        assert_eq!(crate::simulator::tests::state_of(&st, &dev_udid).as_deref(), Some("Shutdown"));
        assert_eq!(crate::simulator::tests::state_of(&st, &off_udid).as_deref(), Some("Booted"), "off the team");
        assert!(crate::simulator::tests::data_of(&st, &off_udid) > 0, "off the team");
    }

    /// #714, #722: off the Mac (Windows, Linux) neither a Delivery's end nor the daily Sweep runs simctl.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn off_the_mac_a_deliverys_end_leaves_the_simulator_alone() {
        let mut st = crate::tasks::tests::state();
        crate::simulator::tests::fake_xcrun(&mut st);
        let c = st.cfg.clone();
        st.cfg = std::sync::Arc::new(crate::state::Config { port: c.port, root: c.root.clone(), storage_dir: c.storage_dir.clone(), xcrun: c.xcrun.clone(), xcode: c.xcode.clone(), derived_data: c.derived_data.clone(), simulator: false, transcripts: c.transcripts.clone(), lofts: c.lofts.clone() });
        let d = prioritised(&st, "octo/sims", (10, "normal"), &[(11, "normal")]);
        let (dev, udid) = with_device(&st, "Builder", "dev", &["prio"], "Booted");
        st.rt.lock().unwrap().running.insert(dev.id.clone(), Default::default());
        let d = update(&st, &d.repo, d.spec, |d| d.state = "ready".into()).unwrap();
        done(&st, &d.repo, d.spec);
        st.rt.lock().unwrap().running.remove(&dev.id);
        crate::simulator::run_left(&st, &dev.id);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        crate::simulator::tests::used(&st, &udid, 30);
        crate::sweep::run(&st, Some(crate::sweep::DAILY), None, None).await;
        assert_eq!(crate::simulator::tests::simctl_log(&st), "", "simctl never ran");
        assert_eq!(crate::simulator::tests::state_of(&st, &udid).as_deref(), Some("Booted"));
    }

    #[test]
    fn a_deliverys_time_is_the_clocks_with_its_pauses_and_waits_and_stops_when_it_ends() {
        let st = crate::tasks::tests::state();
        let repo = "octo/clock";
        let d = prioritised(&st, repo, (10, "normal"), &[(11, "normal"), (12, "normal")]);
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let now = at("2026-12-11T15:30:00+00:00");
        // Started at 12:00 and paused since 13:00, waiting on the user: its time still runs.
        let d = update(&st, repo, 10, |d| {
            (d.started_at, d.state, d.resume_to) = ("2026-12-11T12:00:00+00:00".into(), "paused".into(), "running".into());
            d.ticket_mut(11).unwrap().change_rounds = vec![ChangeRound { at: "2026-12-11T12:40:00+00:00".into(), by: vec!["qa".into(), "security".into()] }, ChangeRound { at: "2026-12-11T12:50:00+00:00".into(), by: vec!["ci".into()] }];
            d.final_change_rounds = vec![ChangeRound { at: "2026-12-11T13:00:00+00:00".into(), by: vec!["code_reviewer".into()] }];
        })
        .unwrap_or(d);
        let m = measures(&d, now);
        assert_eq!((m.elapsed, m.ended_at.as_deref()), (Some(3 * 3600 + 30 * 60), None));
        // One list from QA and Security is one Change round, and counts for each.
        assert_eq!(m.rounds, 3);
        assert_eq!(m.by, [("ci".to_string(), 1), ("code_reviewer".into(), 1), ("qa".into(), 1), ("security".into(), 1)].into_iter().collect());
        // Its PR merged at 14:15: the time stops there, whatever the clock says later.
        let mut merged = d.clone();
        merged.ended_at = "2026-12-11T14:15:00+00:00".into();
        assert_eq!(measures(&merged, now).elapsed, Some(2 * 3600 + 15 * 60));
        assert_eq!(measures(&merged, now + chrono::Duration::days(3)).elapsed, Some(2 * 3600 + 15 * 60));
        // Settling stops it, once.
        ended(&mut merged);
        assert_eq!(merged.ended_at, "2026-12-11T14:15:00+00:00");
    }

    #[test]
    fn only_a_start_from_planned_starts_a_deliverys_time() {
        let mut d = Delivery { state: "planned".into(), ..prioritised(&crate::tasks::tests::state(), "octo/run", (10, "normal"), &[]) };
        run(&mut d);
        assert!(d.state == "running" && !d.started_at.is_empty());
        let first = d.started_at.clone();
        d.state = "paused".into();
        run(&mut d);
        assert_eq!(d.started_at, first, "a later run keeps the start");
        // One started before Loft measured Deliveries doesn't get a start on its next ticket.
        d.started_at.clear();
        run(&mut d);
        assert_eq!(d.started_at, "");
    }

    #[test]
    fn spans_read_in_the_largest_units() {
        assert_eq!([0, 59, 60, 3599, 3600, 3660, 7500, 86_400, 90_000, 200_000].map(span_text), ["0 s", "59 s", "1 min", "59 min", "1 h", "1 h 1 min", "2 h 5 min", "1 d", "1 d 1 h", "2 d 7 h"]);
    }

    /// Turns the Design step of `project`'s LoftFlow on, as the user does in Project settings.
    pub(crate) fn design_step_on(st: &AppState, project: &str) {
        let mut f = crate::loftflow::default_flow(st, project);
        f.steps[0].on = true;
        st.db.save_loftflow(project, "user", "", "", &serde_json::to_string(&f).unwrap()).unwrap();
    }

    #[test]
    fn with_the_design_step_on_tickets_that_need_design_wait_for_it_and_the_others_go() {
        let st = crate::tasks::tests::state();
        let repo = "octo/design-wait";
        prioritised(&st, repo, (10, "normal"), &[(11, "high"), (12, "normal")]);
        mark_needs_design(&st, repo, 10, 11);
        let d = st.db.get_delivery(repo, 10).unwrap().unwrap();
        assert!(d.ticket(11).is_some_and(|t| t.ui && t.needs_design), "Needs design makes it a UI ticket");
        let ready = |d: &Delivery| ready_tickets(&st, d).iter().map(|t| t.number).collect::<Vec<_>>();
        let waits = |d: &Delivery| tickets_json(&st, d).as_array().unwrap().iter().map(|t| t["step"] == "Design").collect::<Vec<_>>();

        // Off (the default): every ticket goes as today, the UI one first by its priority.
        assert_eq!(next_ticket(&st, &d).map(|t| t.number), Some(11));
        assert_eq!((ready(&d), waits(&d)), (vec![11, 12], vec![false, false]));
        assert!(!designable(&st, &d, None), "no UI grill once it started");

        // On, with no design yet: the ticket that Needs design waits, the other goes, and the card, the Lead and Start say so.
        design_step_on(&st, "prio");
        assert_eq!(next_ticket(&st, &d).map(|t| t.number), Some(12));
        assert_eq!((ready(&d), waits(&d)), (vec![12], vec![true, false]));
        let brief = lead_brief(&st, &d, "Hand them out.");
        assert!(brief.contains("#11 \"T11\" (https://github.com/octo/design-wait/issues/11): waiting for the design (its UI grill)"), "{brief}");
        assert!(brief.contains("Ready, highest priority first: #12."), "{brief}");
        assert!(designable(&st, &d, None) && designable(&st, &d, Some(11)), "its UI grill can still run");
        assert!(!designable(&st, &d, Some(12)), "not on a ticket that isn't a UI one");
        assert!(grill_blocks_start(&st, &d).is_none());

        // Its UI grill attached the approved design: the UI ticket is ready like any other.
        let d = update(&st, repo, 10, |d| {
            d.design = Some(crate::db::Design { dir: "/m".into(), mockups: vec![], tickets: vec![11], by: "iris".into(), attached_at: crate::db::now(), grill: None, before: vec![], branch_made: false })
        })
        .unwrap();
        assert_eq!(next_ticket(&st, &d).map(|t| t.number), Some(11));
        assert_eq!((ready(&d), waits(&d)), (vec![11, 12], vec![false, false]));

        // A UI ticket already started never waits, and a started one keeps a new UI grill off the spec.
        let d = update(&st, repo, 10, |d| (d.design, d.ticket_mut(11).unwrap().state) = (None, "started".into())).unwrap();
        assert_eq!(waits(&d), [false, false]);
        assert!(!designable(&st, &d, None));
    }

    #[test]
    fn with_the_design_step_on_a_ui_ticket_without_needs_design_goes_and_one_recorded_before_the_mark_waits() {
        let st = crate::tasks::tests::state();
        let repo = "octo/design-mark";
        prioritised(&st, repo, (10, "normal"), &[(11, "high"), (12, "normal")]);
        design_step_on(&st, "prio");
        let ready = |d: &Delivery| ready_tickets(&st, d).iter().map(|t| t.number).collect::<Vec<_>>();

        // A UI ticket published without Needs design is built at once, and the Designer still reviews it.
        mark_ui(&st, repo, 10, 11);
        let d = st.db.get_delivery(repo, 10).unwrap().unwrap();
        assert!(is_ui(&st, &d, d.ticket(11).unwrap()) && !needs_design(&st, &d, d.ticket(11).unwrap()));
        assert_eq!((ready(&d), next_ticket(&st, &d).map(|t| t.number)), (vec![11, 12], Some(11)));
        assert!(waiting_for_design(&st, &d).is_empty());
        assert!(!designable(&st, &d, None), "no ticket Needs design: nothing for a UI grill to hold");

        // A UI ticket recorded before the mark existed has no `ui_waits` in its record: it waits, as it did then.
        let mut old = serde_json::to_value(&d).unwrap();
        for t in old["tickets"].as_array_mut().unwrap() {
            t.as_object_mut().unwrap().remove("ui_waits");
        }
        let old: Delivery = serde_json::from_value(old).unwrap();
        assert!(old.tickets.iter().all(|t| t.ui_waits));
        st.db.save_delivery(&old).unwrap();
        let d = st.db.get_delivery(repo, 10).unwrap().unwrap();
        assert_eq!((ready(&d), waiting_for_design(&st, &d)), (vec![12], vec!["#11".to_string()]));
        assert!(serde_json::to_value(&d).unwrap()["tickets"][0].get("ui_waits").is_none(), "it stays marked as recorded before");
        // Its UI grill attached the design: it goes, like any ticket that waited.
        let d = update(&st, repo, 10, |d| {
            d.design = Some(crate::db::Design { dir: "/m".into(), mockups: vec![], tickets: vec![11], by: "iris".into(), attached_at: crate::db::now(), grill: None, before: vec![], branch_made: false })
        })
        .unwrap();
        assert_eq!(ready(&d), [11, 12]);
    }

    #[test]
    fn the_next_ticket_is_the_highest_priority_ready_one_and_ties_keep_the_published_order() {
        let st = crate::tasks::tests::state();
        let d = prioritised(&st, "octo/prio-one", (10, "normal"), &[(11, "low"), (12, "normal"), (13, "high"), (14, "urgent"), (15, "normal")]);
        assert_eq!(next_ticket(&st, &d).map(|t| t.number), Some(13), "high and urgent rank alike: the first published wins");
        let order: Vec<i64> = by_priority(&st, &d, ready_tickets(&st, &d)).iter().map(|t| t.number).collect();
        assert_eq!(order, [13, 14, 12, 15, 11]);
        // A blocked high-priority ticket waits; the next best ready one goes.
        let d = update(&st, "octo/prio-one", 10, |d| {
            d.ticket_mut(13).unwrap().blocked_by = vec![11];
            d.ticket_mut(14).unwrap().state = "started".into();
        })
        .unwrap();
        assert_eq!(next_ticket(&st, &d).map(|t| t.number), Some(12));
        // A ticket with no Loft issue counts as normal.
        let d = update(&st, "octo/prio-one", 10, |d| d.tickets.insert(0, DeliveryTicket::new(9, "T9", vec![], "open"))).unwrap();
        assert_eq!(next_ticket(&st, &d).map(|t| t.number), Some(9));
    }

    #[test]
    fn the_lead_hands_out_the_highest_priority_specs_tickets_first() {
        let st = crate::tasks::tests::state();
        let low = prioritised(&st, "octo/prio-team", (10, "low"), &[(11, "high")]);
        let first = prioritised(&st, "octo/prio-team", (20, "normal"), &[(21, "normal"), (22, "high")]);
        prioritised(&st, "octo/prio-team", (30, "normal"), &[(31, "normal")]);
        prioritised(&st, "octo/prio-team", (40, "high"), &[(41, "low"), (42, "normal")]);
        // Not running, or another project: left out.
        prioritised(&st, "octo/prio-team", (50, "high"), &[(51, "high")]);
        update(&st, "octo/prio-team", 50, |d| d.state = "planned".into());
        prioritised(&st, "octo/prio-other", (60, "high"), &[(61, "high")]);
        update(&st, "octo/prio-other", 60, |d| d.project = "other".into());

        assert_eq!(hand_out_order(&st, &first), ["#42 (spec #40)", "#41 (spec #40)", "#22", "#21", "#31 (spec #30)", "#11 (spec #10)"]);
        let brief = lead_brief(&st, &low, "A Dev is free.");
        assert!(brief.contains("Ready, highest priority first: #42 (spec #40), #41 (spec #40), #22 (spec #20), #21 (spec #20), #31 (spec #30), #11. Hand them out in that order"), "{brief}");
    }

    /// An ended Delivery keeps no design. One attached while it ended (`attach_design` waits on GitHub before it saves)
    /// loses it, and its mockups, in that save; one an older build kept loses it when the Delivery is reopened.
    #[test]
    fn an_ended_delivery_keeps_no_design() {
        let st = crate::tasks::tests::state();
        let repo = "octo/ended-design";
        record_spec(&st, repo, 40, "ended-design", "planner", "spec/40-x");
        let dir = crate::design::mockups_dir(&st, repo, 40);
        let design = || crate::db::Design { dir: dir.display().to_string(), mockups: vec!["home.png".into()], tickets: vec![41], by: "designer".into(), attached_at: crate::db::now(), grill: None, before: vec![], branch_made: false };
        let saved = || st.db.get_delivery(repo, 40).unwrap().unwrap().design;

        update(&st, repo, 40, |d| d.state = "settled".into()).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("home.png"), "png").unwrap();
        assert_eq!(update(&st, repo, 40, |d| d.design = Some(design())).unwrap().design, None);
        assert_eq!(saved(), None);
        assert!(!dir.exists(), "the mockups it was given stay behind");

        // Saved by a build before this rule, then reopened.
        let mut old = st.db.get_delivery(repo, 40).unwrap().unwrap();
        old.design = Some(design());
        st.db.save_delivery(&old).unwrap();
        assert_eq!(update(&st, repo, 40, |d| d.state = "running".into()).unwrap().design, None);
        assert_eq!(saved(), None);

        // A running Delivery keeps the design it is given.
        update(&st, repo, 40, |d| d.design = Some(design())).unwrap();
        assert!(saved().is_some());
    }

    /// An end and a design attached at the same instant: the design's change reads the Delivery first and saves it last.
    /// Both stay (the Delivery ended, with no design), whichever goes first.
    #[test]
    fn an_end_and_a_design_at_once_both_stay() {
        let st = crate::tasks::tests::state();
        let repo = "octo/end-and-design";
        record_spec(&st, repo, 40, "end-and-design", "planner", "spec/40-x");
        let design = crate::db::Design { dir: "/nowhere".into(), mockups: vec![], tickets: vec![], by: "designer".into(), attached_at: crate::db::now(), grill: None, before: vec![], branch_made: false };
        std::thread::scope(|s| {
            s.spawn(|| {
                update(&st, repo, 40, |d| {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    d.design = Some(design);
                })
            });
            std::thread::sleep(std::time::Duration::from_millis(50));
            update(&st, repo, 40, |d| d.state = "settled".into()).unwrap();
        });
        let d = st.db.get_delivery(repo, 40).unwrap().unwrap();
        assert_eq!((d.state.as_str(), d.design), ("settled", None));
    }

    /// A spec published again (it gets its branch) while a design is attached: the attach reads the Delivery first and
    /// saves it last. Both stay.
    #[test]
    fn a_spec_published_again_and_a_design_at_once_both_stay() {
        let st = crate::tasks::tests::state();
        let repo = "octo/branch-and-design";
        record_spec(&st, repo, 40, "branch-and-design", "planner", "");
        let design = crate::db::Design { dir: "/nowhere".into(), mockups: vec![], tickets: vec![], by: "designer".into(), attached_at: crate::db::now(), grill: None, before: vec![], branch_made: false };
        std::thread::scope(|s| {
            s.spawn(|| {
                update(&st, repo, 40, |d| {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    d.design = Some(design);
                })
            });
            std::thread::sleep(std::time::Duration::from_millis(50));
            record_spec(&st, repo, 40, "branch-and-design", "planner", "spec/40-x");
        });
        let d = st.db.get_delivery(repo, 40).unwrap().unwrap();
        assert_eq!((d.branch.as_str(), d.design.is_some()), ("spec/40-x", true));
    }

    /// Each update's lock goes when it ends: Deliveries that come and end leave nothing behind in UPDATING.
    #[test]
    fn update_keeps_no_lock_of_a_delivery_after_it() {
        let st = crate::tasks::tests::state();
        let repo = "octo/no-lock-left";
        for spec in 1..=20 {
            record_spec(&st, repo, spec, "no-lock-left", "planner", "spec/x");
            update(&st, repo, spec, |d| d.state = "settled".into()).unwrap();
        }
        assert!(update(&st, repo, 99, |_| ()).is_none(), "no Delivery #99");
        assert!(!UPDATING.lock().unwrap().keys().any(|(r, _)| r == repo), "{:?}", UPDATING.lock().unwrap().keys().collect::<Vec<_>>());
    }

    #[test]
    fn a_blocker_is_named_owner_repo_number_and_dot_segments_are_not_names() {
        assert_eq!(parse_blocker(" octo/ext-api#9"), Some(("octo/ext-api", 9)));
        assert_eq!(parse_blocker("Octo/Ext.api_2#12 "), Some(("Octo/Ext.api_2", 12)));
        assert_eq!(parse_blocker(&blocker_name("octo/ext-api", 9)), Some(("octo/ext-api", 9)));
        for bad in ["../..#5", "./x#5", "octo/..#5", "octo/x/y#5", "octo/x#0", "octo/x#-3", "octo/x#", "octo/x", "x#5", "#5", "octo/x y#5", "octo/x#5#6", "octo/x#5 6"] {
            assert_eq!(parse_blocker(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_reopened_review_leaves_out_what_came_from_the_base() {
        let path = std::env::temp_dir().join(format!("loft-reopen-diff-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        let dir = &path;
        let git = |args: &[&str]| {
            let out = crate::sys::command("git").args(args).current_dir(dir).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t").output().unwrap();
            assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let commit = |file: &str, text: &str| {
            std::fs::write(dir.join(file), text).unwrap();
            git(&["add", file]);
            git(&["commit", "-qm", file]);
        };
        git(&["init", "-q", "-b", "develop"]);
        commit("base.txt", "base\n");
        git(&["switch", "-qc", "spec"]);
        commit("spec.txt", "reviewed\n");
        let reviewed_to = git(&["rev-parse", "HEAD"]);
        // After the reopen: develop moves on, the Dev merges it in, then builds the new ticket.
        git(&["switch", "-q", "develop"]);
        commit("develop.txt", "from develop\n");
        git(&["switch", "-q", "spec"]);
        git(&["merge", "-q", "--no-edit", "develop"]);
        commit("ticket.txt", "new ticket\n");
        git(&["update-ref", "refs/remotes/origin/develop", "develop"]);
        git(&["update-ref", "refs/remotes/origin/spec", "spec"]);

        let cmd = reopen_diff(&reviewed_to, "develop", "spec");
        let cmd = cmd.strip_prefix("git fetch origin && ").unwrap();
        let out = crate::sys::command("sh").args(["-c", &format!("{cmd} --name-only")]).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ticket.txt", "only the spec's own change");
        assert!(git(&["diff", "--name-only", &format!("{reviewed_to}...origin/spec")]).contains("develop.txt"), "the old range had the merge");
        std::fs::remove_dir_all(&path).unwrap();
    }

    #[test]
    fn a_question_counts_only_at_the_end_of_the_last_runs_reply() {
        assert_eq!(asked("Done.\n\n**Keep the old route?**\n\nLet me know."), Some("Keep the old route?".into()));
        assert_eq!(asked("Is it fine? I'll check.\nA\nB\nC"), None, "a question further up isn't what it waits on");
        assert_eq!(asked("All done."), None);

        let st = crate::tasks::tests::state();
        let dev = crate::tasks::tests::agent(&st, "Dev");
        let run = |text: Option<&str>| {
            let rid = uuid::Uuid::new_v4().to_string();
            crate::agents::add_msg(&st, &dev.id, Some(&rid), "system", "run_start", "", serde_json::json!({}));
            if let Some(t) = text {
                crate::agents::add_msg(&st, &dev.id, Some(&rid), "assistant", "text", t, serde_json::json!({}));
            }
        };
        run(Some("Which branch?"));
        assert_eq!(last_ask(&st, &dev.id, Some(7)).map(|a| (a.question, a.ticket)), Some(("Which branch?".into(), Some(7))));
        // A run with no reply of its own: the question of the run before isn't this one's.
        run(None);
        assert!(last_ask(&st, &dev.id, Some(7)).is_none());
        // A subagent's text isn't the reply.
        run(Some("Pushed."));
        crate::agents::add_msg(&st, &dev.id, None, "assistant", "text", "Found it?", serde_json::json!({ "subagent": "x" }));
        assert!(last_ask(&st, &dev.id, None).is_none());
    }

    /// The messages Claude Code ends a run with: the plan's usage limit (old and current wording), a 529 and a generic failure.
    #[test]
    fn a_failed_runs_error_says_usage_limit_api_error_or_run_failed() {
        use chrono::{Local, TimeZone};
        let now = Utc.with_ymd_and_hms(2026, 11, 23, 12, 0, 0).unwrap();
        // The older wording carries the reset as Unix seconds.
        let (why, at) = classify_error_text("Claude AI usage limit reached|1795000000", now);
        assert_eq!((why, at), ("usage_limit", DateTime::from_timestamp(1795000000, 0)));
        // The current one names the hour on this Mac's clock: the next 3pm, today or tomorrow.
        let (why, at) = classify_error_text("You've hit your limit · resets 3pm (America/Sao_Paulo)", now);
        let at = at.expect("a reset time").with_timezone(&Local);
        assert_eq!((why, chrono::Timelike::hour(&at), chrono::Timelike::minute(&at)), ("usage_limit", 15, 0));
        assert!(at.with_timezone(&Utc) > now && at.with_timezone(&Utc) <= now + chrono::Duration::days(1));
        let (_, at) = classify_error_text("5-hour limit reached ∙ resets 12:30am", now);
        let at = at.unwrap().with_timezone(&Local);
        assert_eq!((chrono::Timelike::hour(&at), chrono::Timelike::minute(&at)), (0, 30));
        // No time in it: the caller falls back to the plan's window.
        assert_eq!(classify_error_text("Claude usage limit reached", now), ("usage_limit", None));

        for e in [
            r#"API Error: 529 {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
            "API Error: 500 Internal server error",
            "API Error: 503 Service Unavailable",
            "Overloaded",
        ] {
            assert_eq!(classify_error_text(e, now), ("api_error", None), "{e}");
        }
        for e in ["boom", "claude exited (exit status: 1) without a result.", "API Error: 400 invalid_request_error", ""] {
            assert_eq!(classify_error_text(e, now), ("run_failed", None), "{e}");
        }
    }

    #[test]
    fn a_job_log_keeps_its_last_lines_without_their_timestamps() {
        let log = (1..=LOG_LINES + 2).map(|i| format!("2026-11-11T10:00:00.1234567Z line {i}")).collect::<Vec<_>>().join("\n");
        let tail = log_tail(&format!("{log}\nno stamp here"));
        let lines: Vec<&str> = tail.lines().collect();
        assert_eq!(lines[0], "… (3 earlier lines cut)");
        assert_eq!((lines[1], lines[lines.len() - 2], lines[lines.len() - 1]), ("line 4", "line 302", "no stamp here"));
        assert_eq!(log_tail("short\nlog"), "short\nlog");
    }

    /// The keys an agent's message naming the same ticket gets (`agents::message_ticket_key`), so Delivery and
    /// a hand-off by message share one ticket boundary.
    #[test]
    fn ticket_keys_match_a_message_naming_the_ticket() {
        let mut d: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": 9, "state": "running", "created_at": "" })).unwrap();
        assert_eq!(ticket_key(&d, Some(12)), crate::agents::message_ticket_key("#12", Some("o/r")).unwrap().unwrap());
        assert_eq!(ticket_key(&d, None), "o/r#9/final", "the final review is its own boundary");
        d.repo = local_repo("team");
        d.local = true;
        d.tickets.push(DeliveryTicket { id: "loft-issue-1".into(), ..DeliveryTicket::new(1, "A", vec![], "open") });
        assert_eq!(ticket_key(&d, Some(1)), crate::agents::message_ticket_key("loft-issue-1", None).unwrap().unwrap());
    }

    /// The card's Start on a Delivery past `planned` is refused with its state and the button that carries it on, and
    /// marks nothing on the card.
    #[tokio::test]
    async fn the_cards_start_on_a_delivery_already_started_is_refused_and_marks_nothing() {
        use crate::planning::tests::{planned, start_refused, summary, ticket};
        let (fake, st) = (crate::github::tests::fake_github(), crate::planning::tests::state());
        let slug = "octo/card-begun";
        let (mut a, m) = planned(&st, &fake, "card-begun", vec![ticket("Store", &[])]).await;
        // No Dev, planned by a Lead: Start used to mark the card "Delivery started" with nothing started.
        a.role = "lead".into();
        st.db.save_agent(&a).unwrap();
        // It says the state and only the button that applies: Reopen delivery when done with tickets open, Resume
        // when stopped.
        let reopen = ": use Reopen delivery to build the new tickets.";
        let resume = ": use Resume to carry it on.";
        for (now, said) in [("ready", format!("done{reopen}")), ("settled", format!("done{reopen}")), ("running", "running.".into()), ("paused", format!("paused{resume}")), ("stalled", format!("stalled{resume}")), ("needs_human", format!("waiting for you{resume}")), ("final_review", "running.".into()), ("merged", "merged.".into())] {
            update(&st, slug, 40, |d| d.state = now.into()).unwrap();
            assert_eq!(start_refused(&st, &a, &m, json!({})).await, format!("This Delivery is already {said}"), "{now}");
            assert_eq!(summary(&st, &a).meta["grill"]["end_card"]["delivery"]["started"], Value::Null, "{now}: the card isn't marked");
            assert_eq!(st.db.get_delivery(slug, 40).unwrap().unwrap().state, now, "nothing changed");
        }
        assert!(fake.seen(&format!("/repos/{slug}/issues/41/labels")).is_empty(), "no ticket went out");
    }

    /// Another press starts the Delivery after this one found it planned: `start` finds it started, and this press is
    /// refused the same way, marking nothing.
    #[tokio::test]
    async fn the_cards_start_that_loses_the_race_is_refused_and_marks_nothing() {
        use crate::planning::tests::{planned, press_with, summary, ticket};
        let (fake, st) = (crate::github::tests::fake_github(), crate::planning::tests::state());
        let slug = "octo/card-race";
        let (mut a, m) = planned(&st, &fake, "card-race", vec![ticket("Store", &[])]).await;
        a.role = "lead".into();
        st.db.save_agent(&a).unwrap();
        let reads = fake.seen(&format!("/repos/{slug}/issues/40")).len();
        let held = st.publish_locks.of(slug).lock_owned().await;
        let press = tokio::spawn({
            let (st, a, m) = (st.clone(), a.clone(), m.clone());
            async move { press_with(&st, &a, &m, json!({})).await }
        });
        // Past the planned check: it re-reads the spec on GitHub, then waits for the lock.
        crate::agents::tests::until("the press to re-read the spec", 10, || fake.seen(&format!("/repos/{slug}/issues/40")).len() > reads).await;
        update(&st, slug, 40, |d| d.state = "running".into()).unwrap();
        drop(held);
        let e = press.await.unwrap().err().expect("refused");
        assert_eq!((e.0, e.1.as_str()), (axum::http::StatusCode::BAD_REQUEST, "This Delivery is already running."));
        assert_eq!(summary(&st, &a).meta["grill"]["end_card"]["delivery"]["started"], Value::Null, "the card isn't marked");
        assert!(fake.seen(&format!("/repos/{slug}/issues/41/labels")).is_empty(), "no ticket went out");
    }

    /// One read lists every spec's Delivery with its tickets and verdicts, and leaves out a standalone ticket's.
    /// #451 security L4: a refused Start forgets its record only while it's still planned, read under the publish
    /// lock, so a Start that got in meanwhile keeps its own.
    #[tokio::test]
    async fn a_refused_start_forgets_only_an_unstarted_record() {
        let st = crate::planning::tests::state();
        record_local_spec(&st, "web", "spec-id", "Dark mode", "");
        let d = local_of(&st, "web", "spec-id").unwrap();
        let held = st.publish_locks.of(&d.repo).lock_owned().await;
        let forget = tokio::spawn({
            let (st, repo) = (st.clone(), d.repo.clone());
            async move { forget_unstarted(&st, &repo, 1).await.unwrap() }
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        // Another Start won the lock first and started it.
        update(&st, &d.repo, d.spec, |d| d.state = "running".into());
        drop(held);
        forget.await.unwrap();
        assert!(st.db.get_delivery(&d.repo, d.spec).unwrap().is_some(), "a started Delivery keeps its record");

        update(&st, &d.repo, d.spec, |d| d.state = "planned".into());
        forget_unstarted(&st, &d.repo, d.spec).await.unwrap();
        assert!(st.db.get_delivery(&d.repo, d.spec).unwrap().is_none(), "an unstarted one is forgotten");
    }

    /// A refused Start forgets the planned record while an update of it is in flight (it read it first and saves it
    /// last): the record stays gone.
    #[tokio::test]
    async fn an_update_in_flight_doesnt_bring_back_a_forgotten_record() {
        let st = crate::planning::tests::state();
        record_local_spec(&st, "web", "spec-id", "Dark mode", "");
        let d = local_of(&st, "web", "spec-id").unwrap();
        let slow = std::thread::spawn({
            let (st, repo) = (st.clone(), d.repo.clone());
            move || {
                update(&st, &repo, 1, |d| {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    d.title = "Dark mode, renamed".into();
                })
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        forget_unstarted(&st, &d.repo, d.spec).await.unwrap();
        slow.join().unwrap();
        assert!(st.db.get_delivery(&d.repo, d.spec).unwrap().is_none(), "the forgotten record came back");
    }

    #[tokio::test]
    async fn summary_lists_every_delivery_standalone_tickets_marked() {
        let st = crate::planning::tests::state();
        let mut a: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": 9, "state": "running", "created_at": "" })).unwrap();
        a.tickets = vec![ticket(10, "", "review"), ticket(11, "", "open")];
        a.tickets[0].verdicts.insert("qa".into(), "pending".into());
        a.current = Some(10);
        let mut b = a.clone();
        b.spec = 12;
        b.state = "merged".into();
        let mut one = a.clone();
        (one.spec, one.standalone, one.current) = (20, true, Some(20));
        one.tickets = vec![ticket(20, "", "review")];
        for d in [&a, &b, &one] {
            st.db.save_delivery(d).unwrap();
        }
        let dev = crate::tasks::tests::agent(&st, "Dev");
        let mut local = a.clone();
        (local.repo, local.spec, local.local, local.standalone, local.spec_id, local.dev) = ("loft:web".into(), 1, true, true, "t1".into(), dev.id.clone());
        local.tickets = vec![DeliveryTicket { agent: dev.id.clone(), ..ticket(1, "t1", "started") }];
        local.current = Some(1);
        st.db.save_delivery(&local).unwrap();
        // The spec of #12 is mirrored as a Loft issue: the end card links its state line there.
        let (mut spec, _) = crate::tasks::create(&st, &serde_json::json!({ "title": "Spec 12" }), "user").unwrap();
        spec.github = Some(crate::db::GithubLink { repo: "o/r".into(), number: 12, state: "open".into(), ..Default::default() });
        st.db.save_task(&spec).unwrap();
        let v = summary_route(State(st)).await.unwrap().0;
        assert_eq!((v[1]["issue_id"].as_str(), &v[2]["issue_id"]), (Some(spec.id.as_str()), &Value::Null));
        let all: Vec<(&str, i64, &str, bool)> = v.as_array().unwrap().iter().map(|d| (d["repo"].as_str().unwrap(), d["spec"].as_i64().unwrap(), d["state"].as_str().unwrap(), d["standalone"].as_bool().unwrap())).collect();
        assert_eq!(all, vec![("o/r", 20, "running", true), ("o/r", 12, "merged", false), ("o/r", 9, "running", false), ("loft:web", 1, "running", true)]);
        assert_eq!(v[2]["current"]["number"], 10);
        assert_eq!(v[2]["tickets"][0]["verdicts"]["qa"], "pending");
        assert_eq!(v[2]["tickets"][0]["id"], "", "a ticket kept in Loft carries its issue id");
        // A standalone ticket's Delivery sends no tickets (its card has no progress), but who builds it.
        assert_eq!((v[0]["tickets"].clone(), v[3]["tickets"].clone()), (serde_json::json!([]), serde_json::json!([])));
        assert_eq!((v[3]["spec_id"].clone(), v[3]["local"].clone()), (serde_json::json!("t1"), serde_json::json!(true)));
        assert_eq!(v[3]["agent_name"], "Dev");
    }

    /// Live work lists the Deliveries under way in every project, Stalled first, then Waiting for CI and Paused, then
    /// running, oldest first in each; each with its title, its issue, and who is on which step since when. Agents
    /// running with no Delivery step are outside; the rest are idle.
    #[tokio::test]
    async fn live_lists_deliveries_under_way_by_state_with_their_steps() {
        let st = crate::planning::tests::state();
        let (dev, quiet_dev, scout, idle) = (crate::tasks::tests::agent(&st, "Dev"), crate::tasks::tests::agent(&st, "Dev 2"), crate::tasks::tests::agent(&st, "Scout"), crate::tasks::tests::agent(&st, "Idle"));
        st.db.update_agent(&dev.id, |a| a.last_run_at = Some("2026-12-03T09:00:00+00:00".into())).unwrap();
        st.db.update_agent(&scout.id, |a| (a.status_text, a.last_run_at) = ("Weekly dependency check".into(), Some("2026-12-03T09:30:00+00:00".into()))).unwrap();
        let make = |spec: i64, state: &str, created: &str, tickets: Vec<DeliveryTicket>| {
            let mut d: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": spec, "project": "web", "state": state, "created_at": created })).unwrap();
            d.tickets = tickets;
            d
        };
        let on_ci = |n: i64| {
            let mut t = ticket(n, "", "review");
            t.verdicts = [("qa".to_string(), "pass".to_string()), ("ci".to_string(), "pending".to_string())].into_iter().collect();
            t.ci_since = "2026-12-03T08:00:00+00:00".into();
            t.checks = vec![vec!["qa".into(), "security".into()]];
            t
        };
        let running = make(1, "running", "2026-12-01T10:00:00+00:00", vec![ticket(2, "", "closed"), DeliveryTicket { agent: dev.id.clone(), ..ticket(3, "", "started") }, ticket(4, "", "open")]);
        let mut standalone = make(30, "running", "2026-11-30T10:00:00+00:00", vec![DeliveryTicket { agent: dev.id.clone(), ..ticket(30, "", "review") }]);
        standalone.standalone = true;
        let mut stalled = make(20, "stalled", "2026-12-02T10:00:00+00:00", vec![DeliveryTicket { agent: quiet_dev.id.clone(), ..ticket(21, "", "started") }]);
        (stalled.resume_to, stalled.stall_reason, stalled.stalled_at, stalled.stalled_on) = ("running".into(), "no_call".into(), "2026-12-03T08:18:00+00:00".into(), vec![21]);
        let in_review = DeliveryTicket { agent: quiet_dev.id.clone(), submitted_at: "2026-12-03T07:00:00+00:00".into(), ..ticket(43, "", "review") };
        let mut paused = make(40, "paused", "2026-11-29T10:00:00+00:00", vec![ticket(41, "", "closed"), ticket(42, "", "open"), in_review]);
        paused.resume_to = "running".into();
        let ci = make(50, "running", "2026-12-02T12:00:00+00:00", vec![DeliveryTicket { agent: idle.id.clone(), ..on_ci(51) }, ticket(52, "", "open")]);
        let mut ready_ci = make(60, "ready", "2026-11-28T10:00:00+00:00", vec![ticket(61, "", "closed")]);
        (ready_ci.final_ci, ready_ci.pr) = ("following".into(), Some(7));
        let mut done = make(70, "ready", "2026-11-27T10:00:00+00:00", vec![ticket(71, "", "closed")]);
        done.pr = Some(8);
        let planned = make(80, "planned", "2026-11-26T10:00:00+00:00", vec![ticket(81, "", "open")]);
        let merged = make(90, "merged", "2026-11-25T10:00:00+00:00", vec![ticket(91, "", "closed")]);
        for d in [&running, &standalone, &stalled, &paused, &ci, &ready_ci, &done, &planned, &merged] {
            st.db.save_delivery(d).unwrap();
        }
        let (mut spec, _) = crate::tasks::create(&st, &serde_json::json!({ "title": "Search filters" }), "user").unwrap();
        spec.github = Some(crate::db::GithubLink { repo: "o/r".into(), number: 1, state: "open".into(), ..Default::default() });
        st.db.save_task(&spec).unwrap();
        {
            let mut rt = st.rt.lock().unwrap();
            for a in [&dev, &scout] {
                rt.running.insert(a.id.clone(), std::sync::Arc::new(tokio::sync::Notify::new()));
            }
            rt.delivery_running.insert(dev.id.clone(), vec![Wake { repo: "o/r".into(), spec: 1, step: Step::Build { ticket: 3, round: 0 } }]);
        }

        let v = live_route(State(st.clone())).await.unwrap().0;
        let ds = v["deliveries"].as_array().unwrap();
        let order: Vec<(i64, &str)> = ds.iter().map(|d| (d["spec"].as_i64().unwrap(), d["state_line"]["tone"].as_str().unwrap())).collect();
        assert_eq!(order, vec![(20, "stalled"), (60, "ci"), (40, "paused"), (50, "ci"), (30, "running"), (1, "running")], "planned, done and merged ones aren't under way");
        // The summaries Active projects and the Project page count by carry the same flag.
        let flags: Vec<bool> = [&running, &ready_ci, &done, &planned, &merged].iter().map(|d| delivery_json(&st, d)["under_way"].as_bool().unwrap()).collect();
        assert_eq!(flags, vec![true, true, false, false, false]);

        let run = &ds[5];
        assert_eq!((run["title"].as_str(), run["issue_id"].as_str(), run["project"].as_str()), (Some("Search filters"), Some(spec.id.as_str()), Some("web")));
        assert_eq!(run["tickets"].as_array().unwrap().iter().map(|t| t["state"].as_str().unwrap()).collect::<Vec<_>>(), vec!["closed", "started", "open"]);
        assert_eq!(run["steps"], serde_json::json!([{ "agent_id": dev.id, "agent_name": "Dev", "ticket": 3, "title": "T3", "what": null, "step": "Build", "since": "2026-12-03T09:00:00+00:00" }]));
        assert_eq!(run["can_pause"], true);
        // Stalled with nobody running: the Dev it stalled on, since it stalled.
        assert_eq!(ds[0]["steps"], serde_json::json!([{ "agent_id": quiet_dev.id, "agent_name": "Dev 2", "ticket": 21, "title": "T21", "what": null, "step": "Build", "since": "2026-12-03T08:18:00+00:00" }]));
        assert_eq!((ds[0]["can_resume"].clone(), ds[0]["title"].clone(), ds[0]["issue_id"].clone()), (serde_json::json!(true), serde_json::json!("#20"), Value::Null));
        assert_eq!((ds[2]["steps"].clone(), ds[2]["can_resume"].clone()), (serde_json::json!([]), serde_json::json!(true)), "paused: nobody on it");
        assert_eq!(ds[3]["ci_since"], "2026-12-03T08:00:00+00:00");
        // A submitted ticket's Dev waits on its review, or on its CI once its reviewers passed, in its step (none
        // without LoftFlow checks); not while it runs.
        assert_eq!(ds[2]["waiting"], serde_json::json!([{ "agent_id": quiet_dev.id, "agent_name": "Dev 2", "ticket": 43, "title": "T43", "on": "review", "step": null, "since": "2026-12-03T07:00:00+00:00" }]));
        assert_eq!(ds[3]["waiting"], serde_json::json!([{ "agent_id": idle.id, "agent_name": "Idle", "ticket": 51, "title": "T51", "on": "ci", "step": "QA + Security", "since": "2026-12-03T08:00:00+00:00" }]));
        assert_eq!((ds[4]["waiting"].clone(), ds[5]["waiting"].clone()), (serde_json::json!([]), serde_json::json!([])), "its Dev runs: on a step, not waiting");
        // A standalone ticket's Delivery shows its one ticket, named after it.
        assert_eq!((ds[4]["title"].as_str(), ds[4]["tickets"].as_array().map(Vec::len)), (Some("T30"), Some(1)));

        assert_eq!(v["outside"], serde_json::json!([{ "agent_id": scout.id, "agent_name": "Scout", "what": "Weekly dependency check", "since": "2026-12-03T09:30:00+00:00" }]));
        let mut idle_ids: Vec<&str> = v["idle"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
        idle_ids.sort();
        let mut want = vec![quiet_dev.id.as_str(), idle.id.as_str()];
        want.sort();
        assert_eq!(idle_ids, want);
    }

    /// The card's state line comes from the server, for every state and stall reason: none before it started.
    #[tokio::test]
    async fn issue_delivery_carries_the_state_line() {
        let st = crate::planning::tests::state();
        let (mut t, _) = crate::tasks::create(&st, &serde_json::json!({ "title": "Spec" }), "user").unwrap();
        t.github = Some(crate::db::GithubLink { repo: "o/r".into(), number: 9, state: "open".into(), ..Default::default() });
        st.db.save_task(&t).unwrap();
        let line = |state: &str, reason: &str, tickets: Vec<DeliveryTicket>| {
            let mut d: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": 9, "state": state, "stall_reason": reason, "created_at": "" })).unwrap();
            d.tickets = tickets;
            st.db.save_delivery(&d).unwrap();
            let st = st.clone();
            let id = t.id.clone();
            async move { issue_delivery(State(st), Path(id)).await.unwrap().0["state_line"].clone() }
        };
        let says = |tone: &str, text: &str| serde_json::json!({ "tone": tone, "text": text });
        assert_eq!(line("planned", "", vec![]).await, Value::Null);
        assert_eq!(line("running", "", vec![ticket(10, "", "review")]).await, says("running", "Running."));
        assert_eq!(line("running", "", vec![ticket(10, "", "needs_human")]).await, says("needs_you", "Needs you: a ticket had too many rounds of changes."));
        assert_eq!(line("stalled", "run_failed", vec![]).await, says("stalled", "Stalled: the run Loft woke for its step failed."));
        assert_eq!(line("stalled", "no_call", vec![]).await, says("stalled", "Stalled: the run Loft woke for its step ended without its call."));
        assert_eq!(line("stalled", "restart", vec![ticket(10, "", "needs_human")]).await, says("stalled", "Stalled: its run was lost when Loft restarted."));
        assert_eq!(line("paused", "", vec![]).await, says("paused", "Paused: Loft sends no wakes until you resume it."));
        assert_eq!(line("needs_human", "", vec![]).await, says("needs_you", "Needs you: too many rounds of changes in the final review."));
        assert_eq!(line("final_review", "", vec![]).await, says("final", "Final review: the Code reviewer is reviewing the whole PR."));
        assert_eq!(line("final_fixes", "", vec![]).await, says("final", "Final review: the Dev is fixing what the Code reviewer found."));
        for done in ["ready", "settled", "merged"] {
            assert_eq!(line(done, "", vec![]).await, says("done", "Done: every review passed."), "{done}");
        }
        // Only CI left: the Delivery waits for CI on those tickets, until an agent works on another one.
        let on_ci = |n: i64| {
            let mut t = ticket(n, "", "review");
            t.verdicts = [("qa".to_string(), "pass".to_string()), ("ci".to_string(), "pending".to_string())].into_iter().collect();
            t
        };
        assert_eq!(line("running", "", vec![on_ci(10), ticket(11, "", "open")]).await, says("ci", "Waiting for CI on #10"));
        assert_eq!(line("running", "", vec![on_ci(10), ticket(11, "", "closed"), on_ci(12)]).await, says("ci", "Waiting for CI on #10, #12"));
        assert_eq!(line("running", "", vec![on_ci(10), ticket(11, "", "started")]).await, says("running", "Running."), "an agent builds #11");
        let mut reviewing = on_ci(11);
        reviewing.verdicts.insert("qa".into(), "pending".into());
        assert_eq!(line("running", "", vec![on_ci(10), reviewing]).await, says("running", "Running."), "a reviewer is on #11");
        assert_eq!(line("paused", "", vec![on_ci(10)]).await, says("paused", "Paused: Loft sends no wakes until you resume it."));
    }

    /// The card's elapsed time comes from the Delivery's `ci_since`: its earliest ticket waiting for CI, a standalone
    /// ticket's (which sends no `tickets`) included; null while none waits.
    #[tokio::test]
    async fn a_delivery_carries_since_when_it_waits_for_ci_standalone_or_spec() {
        let st = crate::planning::tests::state();
        let on_ci = |n: i64, since: &str| {
            let mut t = ticket(n, "", "review");
            t.verdicts = [("qa".to_string(), "pass".to_string()), ("ci".to_string(), "pending".to_string())].into_iter().collect();
            t.ci_since = since.into();
            t
        };
        let mut one: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": 7, "state": "running", "created_at": "" })).unwrap();
        one.standalone = true;
        one.pr = Some(12);
        one.tickets = vec![on_ci(7, "2026-11-13T12:00:00+00:00")];
        let v = delivery_json(&st, &one);
        assert_eq!(v["state_line"], serde_json::json!({ "tone": "ci", "text": "Waiting for CI on #7" }));
        assert_eq!((v["ci_since"].clone(), v["tickets"].clone()), (serde_json::json!("2026-11-13T12:00:00+00:00"), Value::Null), "a standalone ticket sends no tickets");
        assert_eq!(v["checks_url"], "https://github.com/o/r/pull/12/checks");
        one.tickets[0].verdicts.insert("qa".into(), "pending".into());
        assert_eq!(delivery_json(&st, &one)["ci_since"], Value::Null, "QA is still on it");

        let mut spec = one.clone();
        spec.standalone = false;
        spec.tickets = vec![on_ci(10, "2026-11-13T12:10:00+00:00"), on_ci(11, "2026-11-13T11:04:00.5+00:00"), ticket(12, "", "closed")];
        spec.tickets[2].ci_since = "2026-11-13T09:00:00+00:00".into();
        assert_eq!(delivery_json(&st, &spec)["ci_since"], "2026-11-13T11:04:00.5+00:00", "the earliest ticket still waiting");
    }

    /// With two tickets in flight, a stalled Delivery's reason names both and their agents, the Merge item
    /// names the Devs who built the spec, and the summary carries every started ticket's agent.
    #[tokio::test]
    async fn parallel_tickets_name_every_ticket_and_dev() {
        let st = crate::planning::tests::state();
        let a = crate::tasks::tests::agent(&st, "Backend Dev");
        let b = crate::tasks::tests::agent(&st, "Dev 2");
        let mut d: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": 9, "state": "stalled", "stall_reason": "restart", "created_at": "" })).unwrap();
        let (mut t1, mut t2, t3) = (ticket(1, "", "started"), ticket(2, "", "started"), ticket(3, "", "open"));
        (t1.agent, t2.agent) = (a.id.clone(), b.id.clone());
        d.tickets = vec![t1, t2, t3];
        assert_eq!(stalled_reason(&st, &d), "Its run was lost when Loft restarted. Stopped at: building #1 on Backend Dev and building #2 on Dev 2.");
        assert_eq!(builders(&st, &d), vec!["Backend Dev", "Dev 2"]);
        d.tickets.truncate(1);
        d.tickets[0].state = "closed".into();
        assert_eq!(stalled_reason(&st, &d), "Its run was lost when Loft restarted. Stopped at: its next step.");
        d.tickets[0].state = "started".into();
        d.tickets.push(ticket(2, "", "started"));
        d.tickets[1].agent = b.id.clone();
        d.state = "running".into();
        st.db.save_delivery(&d).unwrap();
        let v = summary_route(State(st)).await.unwrap().0;
        let agents: Vec<&str> = v[0]["tickets"].as_array().unwrap().iter().map(|t| t["agent_name"].as_str().unwrap()).collect();
        assert_eq!(agents, vec!["Backend Dev", "Dev 2"]);
    }

    /// The board (#1285) reads the agents once for all its Deliveries: the same JSON as reading them per Delivery,
    /// and a read that ends with it.
    #[tokio::test]
    async fn the_board_reads_the_agents_once_and_gives_the_same_json() {
        let st = crate::planning::tests::state();
        let role = |name: &str, role: &str| {
            let a = crate::tasks::tests::agent(&st, name);
            st.db.save_agent(&crate::db::Agent { role: role.into(), projects: vec!["app".into()], ..a }).unwrap();
        };
        role("Dev", "dev");
        role("Security", "security");
        let mut d: Delivery = serde_json::from_value(json!({ "repo": "o/r", "spec": 9, "project": "app", "state": "running", "created_at": "" })).unwrap();
        d.tickets = vec![ticket(1, "", "open")];
        st.db.save_delivery(&d).unwrap();
        let plain = delivery_json(&st, &d);
        assert_eq!(plain["tickets"][0]["reviewers"], json!(["security"]), "{plain}");
        assert_eq!(read_agents_once(&st, || delivery_json(&st, &d)), plain);
        // Read once: an agent added while it runs isn't seen there, and is by the next read.
        read_agents_once(&st, || {
            role("QA", "qa");
            assert_eq!(delivery_json(&st, &d), plain);
        });
        assert_eq!(delivery_json(&st, &d)["tickets"][0]["reviewers"], json!(["qa", "security"]));
        assert_eq!(summary_route(State(st.clone())).await.unwrap().0[0]["tickets"][0]["reviewers"], json!(["qa", "security"]));
    }

    /// A ticket waiting for the user isn't running: the summary gives it no agent and lists it as waiting on
    /// the user, a closing ticket isn't called a review, and Merge names builders only when there are some.
    #[tokio::test]
    async fn needs_human_ticket_waits_on_you_and_is_not_running() {
        let st = crate::planning::tests::state();
        let a = crate::tasks::tests::agent(&st, "Backend Dev");
        let mut d: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": 9, "state": "running", "created_at": "" })).unwrap();
        let (mut t1, mut t2) = (ticket(1, "", "needs_human"), ticket(2, "", "closing"));
        (t1.agent, t2.agent) = (a.id.clone(), a.id.clone());
        d.tickets = vec![t1, t2];
        d.current = Some(1);
        st.db.save_delivery(&d).unwrap();
        let v = summary_route(State(st.clone())).await.unwrap().0;
        assert_eq!((&v[0]["waiting_on_you"], &v[0]["current"], &v[0]["tickets"][0]["agent_id"]), (&json!([1]), &json!(null), &json!(null)));
        assert_eq!(v[0]["tickets"][1]["agent_name"], "Backend Dev");
        d.state = "stalled".into();
        d.stall_reason = "restart".into();
        assert_eq!(stalled_reason(&st, &d), "Its run was lost when Loft restarted. Stopped at: closing #2.");
        // Merge: no "Built by" without builders.
        let mut r: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": 10, "state": "ready", "created_at": "", "branch": "spec/x", "base": "main" })).unwrap();
        assert_eq!(crate::needs_you::merge_reason(&st, &r), "Its reviews passed: merge `spec/x` into `main`.");
        r.tickets = vec![ticket(1, "", "closed")];
        r.tickets[0].agent = a.id.clone();
        assert_eq!(crate::needs_you::merge_reason(&st, &r), "Its reviews passed: merge `spec/x` into `main`. Built by Backend Dev.");
    }

    fn ticket(number: i64, id: &str, state: &str) -> DeliveryTicket {
        DeliveryTicket { id: id.into(), ..DeliveryTicket::new(number, format!("T{number}"), vec![], state) }
    }

    /// Agents often send a GitHub number as text ("85"): both tools take it like 85, a Loft issue id still
    /// picks a ticket of a plan kept in Loft, and a refusal names the repo, the number and what's being built.
    #[tokio::test]
    async fn ticket_number_as_integer_text_or_loft_issue_id() {
        let st = crate::planning::tests::state();
        let me = crate::planning::tests::planner_on(&st, "web", Some("https://github.com/o/r.git"));
        let mut d: Delivery = serde_json::from_value(serde_json::json!({ "repo": "o/r", "spec": 9, "state": "running", "created_at": "" })).unwrap();
        d.tickets = vec![ticket(85, "", "started"), ticket(86, "", "open")];
        st.db.save_delivery(&d).unwrap();
        let mut l: Delivery = serde_json::from_value(serde_json::json!({ "repo": local_repo("web"), "spec": 1, "state": "running", "created_at": "", "local": true })).unwrap();
        let id = "0b9c6a52-0c5e-4f43-9a8e-3f1e2b7c4d10";
        l.tickets = vec![ticket(1, id, "started")];
        st.db.save_delivery(&l).unwrap();

        for tool in ["submit_ticket", "review_ticket"] {
            for number in [serde_json::json!(85), serde_json::json!("85"), serde_json::json!(" 85 ")] {
                let (slug, n, d, _) = ticket_of(&st, &me, &serde_json::json!({ "number": number }), tool).await.unwrap();
                assert_eq!((slug.as_str(), n, d.spec), ("o/r", 85, 9), "{tool} {number}");
            }
            let (slug, n, _, _) = ticket_of(&st, &me, &serde_json::json!({ "number": id }), tool).await.unwrap();
            assert_eq!((slug, n), (local_repo("web"), 1), "{tool}: a Loft issue id");

            let no = ticket_of(&st, &me, &serde_json::json!({ "number": "87" }), tool).await.err().unwrap();
            assert!(no.contains("#87 on o/r") && no.contains(tool) && no.contains("Being built there now: #85."), "{no}");
            let no = ticket_of(&st, &me, &serde_json::json!({ "number": "not-a-ticket" }), tool).await.err().unwrap();
            assert!(no.contains("Loft issue not-a-ticket") && no.contains("project web") && no.contains("\"T1\""), "{no}");
            for empty in [serde_json::json!(""), serde_json::json!(0), serde_json::json!(null)] {
                assert!(ticket_of(&st, &me, &serde_json::json!({ "number": empty }), tool).await.err().unwrap().starts_with("number is required"));
            }
        }
    }

    /// Agents send `number` as an integer or a string; digits name a GitHub issue either way (#312).
    #[test]
    fn a_numeric_string_names_a_github_issue() {
        use serde_json::json;
        assert_eq!(number_of(&json!(310)), Some(TicketNumber::GitHub(310)));
        assert_eq!(number_of(&json!("310")), Some(TicketNumber::GitHub(310)));
        assert_eq!(number_of(&json!("#310")), Some(TicketNumber::GitHub(310)));
        assert_eq!(number_of(&json!(" # 310 ")), Some(TicketNumber::GitHub(310)));
        let id = "0b9c7a3e-5f1d-4c2b-9e8a-7d6f5e4c3b2a";
        assert_eq!(number_of(&json!(id)), Some(TicketNumber::Loft(id.into())), "a Loft issue id keeps the Loft path");
        assert_eq!(number_of(&json!("loft-issue-1")), Some(TicketNumber::Loft("loft-issue-1".into())));
        for bad in [json!(0), json!(-3), json!("0"), json!("#"), json!(""), json!("  "), json!(null), json!(true)] {
            assert_eq!(number_of(&bad), None, "{bad} names no ticket");
        }
    }
}
