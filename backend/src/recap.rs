//! Loft Recap (#1291, v0 #1287): a short story of Loft's own numbers for the last 2 weeks, this month or this year, from
//! Loft's database only. Counts and names only: no cost, spend, tokens or message text.
//! It counts the projects the user ticks (#1294): a private one shows only under the name the user gives it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use anyhow::Result;
use axum::Json;
use axum::extract::{Query, State};
use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::api::{ApiResult, bad};
use crate::state::AppState;

#[derive(Debug, Serialize, PartialEq)]
pub struct Day {
    /// A local date, YYYY-MM-DD.
    pub date: String,
    pub runs: i64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Named {
    pub name: String,
    pub count: i64,
}

/// `GET /api/recap`.
#[derive(Debug, Serialize, PartialEq)]
pub struct Recap {
    /// 2w | month | year
    pub period: String,
    pub from: String,
    pub to: String,
    pub runs: i64,
    /// Where runs start counting: `from`, or later when the run ledger doesn't reach back to it (`Db::run_ledger_since`).
    pub runs_from: String,
    pub busiest_day: Option<Day>,
    /// PRs Loft first tracked in the period (one agent's PR, then the others that track it later).
    pub prs_opened: i64,
    pub prs_merged: i64,
    pub issues_done: i64,
    pub memories: i64,
    pub agents: i64,
    pub teams: i64,
    /// The agent with the most runs, of those that still exist.
    pub top_agent: Option<Named>,
    /// The repo with the most merged PRs.
    pub top_project: Option<Named>,
}

/// One of the user's Loft projects in the Recap's checklist.
#[derive(Debug, Serialize, PartialEq, Clone)]
pub struct Project {
    pub name: String,
    /// Private on GitHub, or without a GitHub repo, or GitHub couldn't tell: it shows only under a name the user gives it.
    pub private: bool,
    /// An organisation owns its repo.
    pub org: bool,
}

impl Project {
    /// Ticked unless it's private or an organisation's.
    pub fn ticked(&self) -> bool {
        !self.private && !self.org
    }
}

/// What a ticked private project shows as when the user gave it no name.
pub const PRIVATE_NAME: &str = "a private project";
/// How long a repo's privacy is trusted before GitHub is asked again.
const VISIBILITY_TTL: Duration = Duration::from_secs(3600);

/// A ticked project, as the Recap counts it: the name it shows under, its GitHub repo (`owner/repo`, lowercase), and
/// whether it's private (then its agents don't show under their own names either: they're often named after it).
pub struct Ticked {
    pub shown: String,
    pub repo: Option<String>,
    pub private: bool,
}

/// Whether `slug` is private and an organisation's, from GitHub, cached for an hour. None when GitHub can't tell.
async fn visibility(state: &AppState, slug: &str) -> Option<(bool, bool)> {
    if let Some((at, v)) = state.repos.visibility.lock().unwrap().get(slug)
        && at.elapsed() < VISIBILITY_TTL
    {
        return Some(*v);
    }
    let r = crate::github::get(state, &format!("/repos/{slug}")).await.ok()?;
    let v = (r["private"].as_bool()?, r["owner"]["type"].as_str() == Some("Organization"));
    state.repos.visibility.lock().unwrap().insert(slug.to_string(), (Instant::now(), v));
    Some(v)
}

/// The user's Loft projects with their GitHub repo, if any.
async fn known(state: &AppState) -> Result<Vec<(Project, Option<String>)>> {
    let names = crate::mirror::projects(state)?;
    Ok(futures::future::join_all(names.into_iter().map(|name| async move {
        let repo = crate::repos::github_repo(state, &name).await.ok();
        let (private, org) = match &repo {
            Some(slug) => visibility(state, slug).await.unwrap_or((true, false)),
            None => (true, false),
        };
        (Project { name, private, org }, repo.map(|r| r.to_lowercase()))
    }))
    .await)
}

/// The user's pick: a project, and for a private one the name it shows under.
#[derive(Deserialize)]
pub struct Pick {
    pub name: String,
    #[serde(rename = "as", default)]
    pub shown_as: Option<String>,
}

/// The projects to count: those picked (each known project once), or without a pick the ones ticked by default. A public
/// project shows under its repo's name; a private one only under the name picked for it, else `PRIVATE_NAME`.
pub async fn ticked(state: &AppState, picks: Option<Vec<Pick>>) -> Result<HashMap<String, Ticked>> {
    let mut out = HashMap::new();
    for (p, repo) in known(state).await? {
        let typed = match &picks {
            Some(picks) => match picks.iter().find(|k| k.name == p.name) {
                Some(k) => k.shown_as.as_deref().unwrap_or(""),
                None => continue,
            },
            None if p.ticked() => "",
            None => continue,
        };
        let shown = if p.private {
            let typed: String = typed.trim().chars().take(60).collect();
            if typed.is_empty() { PRIVATE_NAME.to_string() } else { typed }
        } else {
            repo.as_deref().and_then(|r| r.rsplit('/').next()).unwrap_or(&p.name).to_string()
        };
        out.insert(p.name, Ticked { shown, repo, private: p.private });
    }
    Ok(out)
}

/// Where `period` starts, up to `now`.
pub fn start(period: &str, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let day = now.date_naive();
    let first = match period {
        "2w" => return Some(now - chrono::Duration::days(14)),
        "month" => day.with_day(1)?,
        "year" => NaiveDate::from_ymd_opt(day.year(), 1, 1)?,
        _ => return None,
    };
    Some(crate::stats::midnight(&Local, first))
}

fn in_range(t: &str, from: i64, to: i64) -> bool {
    DateTime::parse_from_rfc3339(t).is_ok_and(|t| (from..to).contains(&t.timestamp_millis()))
}

/// The Recap of the `ticked` projects. A run counts for its agent's main project, an issue for its own; those with no
/// project (and runs of agents since deleted) always count. A PR counts only in a ticked project's repo.
pub fn recap(state: &AppState, period: &str, now: DateTime<Local>, ticked: &HashMap<String, Ticked>) -> Result<Option<Recap>> {
    let Some(from) = start(period, now) else { return Ok(None) };
    let (from_s, to_s) = (from.with_timezone(&Utc).to_rfc3339(), now.with_timezone(&Utc).to_rfc3339());
    let (lo, hi) = (from.timestamp_millis(), now.timestamp_millis());
    let agents = state.db.list_agents()?;
    // An agent of a ticked private project shows as "An agent on <its picked name>", never under its own name.
    let names: HashMap<&str, String> = agents
        .iter()
        .map(|a| {
            let name = match ticked.get(a.project.trim()) {
                Some(t) if t.private => format!("An agent on {}", t.shown),
                _ => a.name.clone(),
            };
            (a.id.as_str(), name)
        })
        .collect();
    let counts = |project: &str| project.is_empty() || ticked.contains_key(project);
    let out: HashSet<&str> = agents.iter().filter(|a| !counts(a.project.trim())).map(|a| a.id.as_str()).collect();
    let shown_by_repo: HashMap<&str, &str> = ticked.values().filter_map(|t| Some((t.repo.as_deref()?, t.shown.as_str()))).collect();

    // Runs, by local day and by agent.
    let kept = state.db.run_ledger_since()?.and_then(|t| DateTime::parse_from_rfc3339(&t).ok()).map(|t| t.with_timezone(&Local));
    let runs_from = from.max(kept.unwrap_or(now - chrono::Duration::days(crate::db::RUN_LEDGER_DAYS)));
    let mut ledger = state.db.ledger_runs(&runs_from.with_timezone(&Utc).to_rfc3339(), &to_s)?;
    ledger.retain(|(_, agent, _)| agent.as_deref().is_none_or(|a| !out.contains(a)));
    let (mut days, mut by_agent) = (BTreeMap::<NaiveDate, i64>::new(), HashMap::<String, i64>::new());
    for (ended, agent, _) in &ledger {
        let Ok(t) = DateTime::parse_from_rfc3339(ended) else { continue };
        *days.entry(t.with_timezone(&Local).date_naive()).or_default() += 1;
        if let Some(a) = agent.as_deref().filter(|a| names.contains_key(a)) {
            *by_agent.entry(a.to_string()).or_default() += 1;
        }
    }
    // The most, the earliest on a tie.
    let busiest_day = days.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(d, n)| Day { date: d.format("%Y-%m-%d").to_string(), runs: *n });
    let top_agent = by_agent.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| names[b.0.as_str()].cmp(&names[a.0.as_str()]))).map(|(id, n)| Named { name: names[id.as_str()].clone(), count: *n });

    // Pull requests: each one once, though several agents can track it. "Opened" is when Loft first tracked it (the
    // earliest agent's row): the database has no GitHub open time.
    let (mut first, mut merged) = (HashMap::<(String, i64), i64>::new(), HashSet::new());
    for (slug, number, created, merged_at) in state.db.pr_times()? {
        let key = (slug.to_lowercase(), number);
        if !shown_by_repo.contains_key(key.0.as_str()) {
            continue;
        }
        if merged_at.as_deref().is_some_and(|m| in_range(m, lo, hi)) {
            merged.insert(key.clone());
        }
        if let Ok(t) = DateTime::parse_from_rfc3339(&created).map(|t| t.timestamp_millis()) {
            first.entry(key).and_modify(|e| *e = (*e).min(t)).or_insert(t);
        }
    }
    let prs_opened = first.values().filter(|t| (lo..hi).contains(*t)).count() as i64;
    let mut by_repo = BTreeMap::<String, i64>::new();
    for (slug, _) in &merged {
        *by_repo.entry(shown_by_repo[slug.as_str()].to_string()).or_default() += 1;
    }
    let top_project = by_repo.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(n, c)| Named { name: n.clone(), count: *c });

    // Loft issues done, and memories saved.
    let issues_done = state.db.done_times()?.iter().filter(|(t, p)| counts(p.trim()) && in_range(t, lo, hi)).count() as i64;
    let memories = state.db.new_memories_between(&from_s, &to_s)?;

    let teams = agents.iter().map(|a| a.group.as_str()).filter(|g| !g.is_empty()).collect::<HashSet<_>>().len() as i64;
    Ok(Some(Recap {
        period: period.to_string(),
        from: from.to_rfc3339(),
        to: now.to_rfc3339(),
        runs: ledger.len() as i64,
        runs_from: runs_from.to_rfc3339(),
        busiest_day,
        prs_opened,
        prs_merged: merged.len() as i64,
        issues_done,
        memories,
        agents: agents.len() as i64,
        teams,
        top_agent,
        top_project,
    }))
}

#[derive(Deserialize)]
pub struct Period {
    period: Option<String>,
    /// The ticked projects, as JSON: `[{"name": "kiln"}, {"name": "work/api", "as": "Side gig"}]`. None: the defaults.
    projects: Option<String>,
}

/// `GET /api/recap?period=2w|month|year&projects=[…]` (2w by default).
pub async fn get(State(state): State<AppState>, Query(q): Query<Period>) -> ApiResult<Recap> {
    let period = q.period.as_deref().unwrap_or("2w");
    let picks = q.projects.as_deref().map(serde_json::from_str::<Vec<Pick>>).transpose().map_err(|_| bad("projects must be a list of {name, as}"))?;
    let ticked = ticked(&state, picks).await?;
    recap(&state, period, Local::now(), &ticked)?.map(Json).ok_or_else(|| bad("period must be 2w, month or year"))
}

/// `GET /api/recap/projects`: the checklist, every Loft project with whether it's private or an organisation's.
pub async fn get_projects(State(state): State<AppState>) -> ApiResult<Vec<Project>> {
    Ok(Json(known(&state).await?.into_iter().map(|(p, _)| p).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{PullRequest, Task};
    use chrono::TimeZone;
    use rusqlite::params;
    use serde_json::json;

    fn local(y: i32, mo: u32, d: u32, h: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(y, mo, d, h, 0, 0).unwrap()
    }

    fn utc(t: DateTime<Local>) -> String {
        t.with_timezone(&Utc).to_rfc3339()
    }

    /// Public projects ticked, each named after its repo (`octo/<name>`).
    fn public(names: &[&str]) -> HashMap<String, Ticked> {
        names.iter().map(|n| (n.to_string(), Ticked { shown: n.to_string(), repo: Some(format!("octo/{n}")), private: false })).collect()
    }

    #[test]
    fn periods_start_14_days_back_on_the_1st_or_on_january_1st() {
        let now = local(2026, 12, 21, 15);
        assert_eq!(start("2w", now), Some(local(2026, 12, 7, 15)));
        assert_eq!(start("month", now), Some(local(2026, 12, 1, 0)));
        assert_eq!(start("year", now), Some(local(2026, 1, 1, 0)));
        assert_eq!(start("week", now), None);
    }

    /// One seeded database, read for each period: runs (with the busiest day and the top agent), PRs opened and
    /// merged (one tracked by two agents counts once), issues done, memories (a new version isn't another one),
    /// agents and teams, and the top project.
    #[test]
    fn counts_each_period_from_loft_s_own_database() {
        let st = crate::tasks::tests::state();
        // Now is a few days ago, so the ledger's dates are in the past whatever the clock says.
        let now = crate::stats::midnight(&Local, (Local::now() - chrono::Duration::days(3)).date_naive()) + chrono::Duration::hours(15);
        let day = |n: i64, h: i64| crate::stats::midnight(&Local, (now - chrono::Duration::days(n)).date_naive()) + chrono::Duration::hours(h);
        let mut ids = vec![];
        for (name, group) in [("Kiln Dev", "Kiln"), ("Kiln QA", "Kiln"), ("Notes Dev", "")] {
            let mut a = crate::tasks::tests::agent(&st, name);
            a.group = group.into();
            st.db.save_agent(&a).unwrap();
            ids.push(a.id);
        }
        let ran = |agent: &str, t: DateTime<Local>| {
            st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 1.5, ?2)", params![utc(t), agent]).unwrap();
        };
        // Yesterday: 3 runs, the busiest day. 2 days ago: 2. 20 days ago: 1 (in this month or not, by the date).
        for h in [9, 10, 11] {
            ran(&ids[0], day(1, h));
        }
        ran(&ids[1], day(2, 9));
        ran(&ids[1], day(2, 10));
        ran("deleted-agent", day(20, 9));
        // A run after now doesn't count.
        ran(&ids[0], now + chrono::Duration::hours(1));

        let pr = |agent: &str, slug: &str, n: i64, created: DateTime<Local>, merged: Option<DateTime<Local>>| {
            let p = PullRequest { id: format!("{agent}{slug}{n}"), agent_id: agent.into(), slug: slug.into(), number: n, created_at: utc(created), merged_at: merged.map(utc), ..Default::default() };
            st.db.save_pull_request(&p).unwrap();
        };
        pr(&ids[0], "octo/kiln", 1, day(1, 9), Some(day(1, 12)));
        pr(&ids[1], "octo/kiln", 1, day(1, 9), Some(day(1, 12)));
        pr(&ids[0], "octo/kiln", 2, day(2, 9), Some(day(1, 13)));
        pr(&ids[2], "octo/notes", 7, day(2, 9), None);
        pr(&ids[2], "octo/notes", 3, day(40, 9), Some(day(1, 9)));
        pr(&ids[2], "octo/notes", 4, day(400, 9), None);
        // First tracked 30 days ago, then by a reviewer yesterday: not opened in the last 2 weeks.
        pr(&ids[0], "octo/old", 9, day(30, 9), None);
        pr(&ids[1], "octo/old", 9, day(1, 9), None);

        let task = |id: &str, status: &str, done: DateTime<Local>| {
            let t = Task { id: id.into(), status: status.into(), created_at: utc(done), updated_at: utc(done), completed_at: Some(utc(done)), ..Default::default() };
            st.db.save_task(&t).unwrap();
        };
        task("t1", "done", day(1, 10));
        task("t2", "done", day(20, 10));
        task("t3", "failed", day(1, 10));

        // Kiln builds and a new version of it yesterday; Old 20 days ago.
        let m1 = st.db.add_memory(&ids[0], "Kiln builds", "x", "").unwrap();
        let m2 = st.db.add_memory(&ids[0], "Kiln builds", "y", "").unwrap();
        let m3 = st.db.add_memory(&ids[1], "Old", "x", "").unwrap();
        st.db.conn().execute("UPDATE memories SET created_at = ?1", [utc(day(1, 9))]).unwrap();
        st.db.conn().execute("UPDATE memories SET version_of = ?1 WHERE id = ?2", [m1.id, m2.id]).unwrap();
        st.db.conn().execute("UPDATE memories SET created_at = ?1 WHERE id = ?2", params![utc(day(20, 9)), m3.id]).unwrap();

        let ticks = public(&["kiln", "notes", "old"]);
        let w = recap(&st, "2w", now, &ticks).unwrap().unwrap();
        assert_eq!((w.runs, w.busiest_day), (5, Some(Day { date: day(1, 0).format("%Y-%m-%d").to_string(), runs: 3 })));
        assert_eq!(w.top_agent, Some(Named { name: "Kiln Dev".into(), count: 3 }));
        assert_eq!((w.prs_opened, w.prs_merged), (3, 3), "octo/kiln#1 counts once; #3 merged now though opened 40 days ago; octo/old#9 was first tracked 30 days ago");
        assert_eq!(w.top_project, Some(Named { name: "kiln".into(), count: 2 }));
        assert_eq!((w.issues_done, w.memories), (1, 1));
        assert_eq!((w.agents, w.teams), (3, 1));
        assert_eq!(w.runs_from, w.from);

        // The year holds the run, issue and memory from 20 days ago, as long as they're in this year.
        let y = recap(&st, "year", now, &ticks).unwrap().unwrap();
        let this_year = day(20, 0).year() == now.year();
        assert_eq!((y.runs, y.issues_done, y.memories), if this_year { (6, 2, 2) } else { (5, 1, 1) });
        let earlier = [40, 30].iter().filter(|n| day(**n, 0).year() == now.year()).count() as i64;
        assert_eq!((y.prs_opened, y.prs_merged), (3 + earlier, 3));
        // A new ledger reaches back before January 1st.
        assert_eq!(y.runs_from, y.from);

        let m = recap(&st, "month", now, &ticks).unwrap().unwrap();
        let in_month = |n: i64| day(n, 0).month() == now.month();
        assert_eq!(m.runs, [(1, 3), (2, 2), (20, 1)].iter().filter(|(n, _)| in_month(*n)).map(|(_, r)| r).sum::<i64>());
        assert_eq!(recap(&st, "decade", now, &ticks).unwrap(), None);
    }

    /// An install whose ledger was cut at 85 days counts the year's runs only since that cut, and says so.
    #[test]
    fn the_year_counts_runs_since_the_ledger_was_cut() {
        let st = crate::tasks::tests::state();
        let now = local(2026, 12, 21, 15);
        let cut = now - chrono::Duration::days(85);
        st.db.conn().execute("UPDATE run_ledger_kept SET since = ?1", [utc(cut)]).unwrap();
        for n in [10, 90] {
            st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 1.0, 'a')", [utc(now - chrono::Duration::days(n))]).unwrap();
        }
        let ticks = HashMap::new();
        let y = recap(&st, "year", now, &ticks).unwrap().unwrap();
        assert_eq!((y.runs, y.runs_from), (1, cut.to_rfc3339()), "runs from Sep 27, not Jan 1");
        assert_eq!(recap(&st, "2w", now, &ticks).unwrap().unwrap().runs_from, start("2w", now).unwrap().to_rfc3339());
    }

    /// Unticking a project takes its runs (by its agents' main project), its PRs and its done issues out of every count;
    /// what has no project still counts.
    #[test]
    fn unticking_a_project_takes_out_its_runs_prs_and_issues() {
        let st = crate::tasks::tests::state();
        let now = Local::now();
        let ago = |h: i64| now - chrono::Duration::hours(h);
        for (name, project, runs) in [("Alpha Dev", "alpha", 3), ("Beta Dev", "beta", 2), ("Helper", "", 1)] {
            let mut a = crate::tasks::tests::agent(&st, name);
            a.project = project.into();
            st.db.save_agent(&a).unwrap();
            for h in 1..=runs {
                st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 1.0, ?2)", params![utc(ago(h)), a.id]).unwrap();
            }
        }
        for (slug, n) in [("octo/alpha", 1), ("octo/beta", 2), ("octo/beta", 3)] {
            let p = PullRequest { id: format!("{slug}{n}"), agent_id: "x".into(), slug: slug.into(), number: n, created_at: utc(ago(5)), merged_at: Some(utc(ago(4))), ..Default::default() };
            st.db.save_pull_request(&p).unwrap();
        }
        for (id, project) in [("t1", "alpha"), ("t2", "beta"), ("t3", "beta"), ("t4", "")] {
            let t = Task { id: id.into(), status: "done".into(), project: project.into(), created_at: utc(ago(3)), updated_at: utc(ago(3)), completed_at: Some(utc(ago(3))), ..Default::default() };
            st.db.save_task(&t).unwrap();
        }
        let count = |ticks: &HashMap<String, Ticked>| {
            let r = recap(&st, "2w", now, ticks).unwrap().unwrap();
            (r.runs, r.prs_opened, r.prs_merged, r.issues_done, r.top_project.map(|p| p.name))
        };
        assert_eq!(count(&public(&["alpha", "beta"])), (6, 3, 3, 4, Some("beta".into())));
        assert_eq!(count(&public(&["alpha"])), (4, 1, 1, 2, Some("alpha".into())), "beta's 2 runs, 2 PRs and 2 issues are out");
        assert_eq!(count(&HashMap::new()), (1, 0, 0, 1, None), "only what has no project");
    }

    /// The checklist and the API through HTTP, with a fake GitHub: a private (organisation) project is unticked by
    /// default and left out; ticked, it counts and shows only under the name picked for it, or "a private project".
    /// Its real name and owner are in no `/api/recap` answer.
    #[tokio::test]
    async fn a_ticked_private_project_shows_only_under_its_picked_name() {
        let st = crate::tasks::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        crate::mirror::tests::project(&st, "kiln", Some("https://github.com/octo/kiln.git"));
        crate::mirror::tests::project(&st, "secret-sauce", Some("git@github.com:acme-corp/secret-sauce.git"));
        crate::mirror::tests::project(&st, "scratchpad", None);
        fake.route("GET", "/repos/octo/kiln", 200, json!({ "private": false, "owner": { "type": "User" } }));
        fake.route("GET", "/repos/acme-corp/secret-sauce", 200, json!({ "private": true, "owner": { "type": "Organization" } }));
        // The agents are named after their project ("secret-sauce-dev"), and the private one's agent ran the most.
        for a in st.db.list_agents().unwrap() {
            let runs = if a.project == "secret-sauce" { 3 } else { 1 };
            for h in 1..=runs {
                st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 1.0, ?2)", params![utc(Local::now() - chrono::Duration::hours(h)), a.id]).unwrap();
            }
        }
        let merged = |slug: &str, n: i64| {
            let t = utc(Local::now() - chrono::Duration::hours(2));
            st.db.save_pull_request(&PullRequest { id: format!("{slug}{n}"), agent_id: "x".into(), slug: slug.into(), number: n, created_at: t.clone(), merged_at: Some(t), ..Default::default() }).unwrap();
        };
        merged("octo/kiln", 1);
        merged("acme-corp/secret-sauce", 1);
        merged("acme-corp/secret-sauce", 2);

        let app = axum::Router::new().nest("/api", crate::api_routes()).with_state(st.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let get = |q: String| {
            let base = base.clone();
            async move { reqwest::Client::new().get(format!("{base}{q}")).send().await.unwrap().text().await.unwrap() }
        };
        let checklist: serde_json::Value = serde_json::from_str(&get("/recap/projects".into()).await).unwrap();
        assert_eq!(
            checklist,
            json!([
                { "name": "kiln", "private": false, "org": false },
                { "name": "scratchpad", "private": true, "org": false },
                { "name": "secret-sauce", "private": true, "org": true },
            ]),
            "a project with no GitHub repo counts as private"
        );
        let recap = |picks: Option<serde_json::Value>| {
            let mut q = vec![("period", "2w".to_string())];
            q.extend(picks.map(|p| ("projects", p.to_string())));
            let url = reqwest::Url::parse_with_params(&format!("{base}/recap"), &q).unwrap();
            async move { reqwest::Client::new().get(url).send().await.unwrap().text().await.unwrap() }
        };
        let leaks = |body: &str| ["secret", "sauce", "acme"].iter().any(|w| body.to_lowercase().contains(w));

        // By default the private one is out.
        let body = recap(None).await;
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!((&v["prs_merged"], &v["top_project"]["name"]), (&json!(1), &json!("kiln")));
        assert!(!leaks(&body), "{body}");
        // Ticked with a name, it counts under that name.
        let body = recap(Some(json!([{ "name": "kiln" }, { "name": "secret-sauce", "as": "Side gig" }]))).await;
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!((&v["prs_merged"], &v["top_project"]), (&json!(3), &json!({ "name": "Side gig", "count": 2 })));
        assert_eq!(v["top_agent"], json!({ "name": "An agent on Side gig", "count": 3 }));
        assert!(!leaks(&body), "{body}");
        // Ticked with no name, or only blanks, it's "a private project".
        let body = recap(Some(json!([{ "name": "secret-sauce", "as": "  " }]))).await;
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!((&v["top_project"], &v["top_agent"]["name"]), (&json!({ "name": "a private project", "count": 2 }), &json!("An agent on a private project")));
        assert!(!leaks(&body), "{body}");
        // A name that isn't a Loft project is ignored, and a malformed pick refused.
        let v: serde_json::Value = serde_json::from_str(&recap(Some(json!([{ "name": "acme-corp/secret-sauce" }]))).await).unwrap();
        assert_eq!(v["prs_merged"], json!(0));
        assert!(get("/recap?period=2w&projects=nope".into()).await.contains("projects must be"));
    }

    /// Agents are often named after their project ("secret-sauce-dev", as `mirror::tests::project` names them). When a
    /// ticked private project's agent ran the most, the team card mustn't name the project through its agent's name.
    #[test]
    fn a_ticked_private_project_s_agent_does_not_name_it_on_the_team_card() {
        let st = crate::tasks::tests::state();
        let now = Local::now();
        let mut a = crate::tasks::tests::agent(&st, "secret-sauce-dev");
        a.project = "secret-sauce".into();
        st.db.save_agent(&a).unwrap();
        for h in 1..=3 {
            st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 1.0, ?2)", params![utc(now - chrono::Duration::hours(h)), a.id]).unwrap();
        }
        let ticks = HashMap::from([("secret-sauce".to_string(), Ticked { shown: "Side gig".into(), repo: Some("acme-corp/secret-sauce".into()), private: true })]);
        let r = recap(&st, "2w", now, &ticks).unwrap().unwrap();
        assert_eq!(r.runs, 3, "its runs still count");
        assert_eq!(r.top_agent, Some(Named { name: "An agent on Side gig".into(), count: 3 }));
        let body = json!(r).to_string().to_lowercase();
        assert!(!["secret", "sauce", "acme"].iter().any(|w| body.contains(w)), "{body}");
    }

    #[test]
    fn an_empty_period_has_no_busiest_day_top_agent_or_project() {
        let st = crate::tasks::tests::state();
        let w = recap(&st, "month", Local::now(), &HashMap::new()).unwrap().unwrap();
        assert_eq!((w.runs, w.prs_opened, w.prs_merged, w.issues_done, w.memories), (0, 0, 0, 0, 0));
        assert_eq!((w.busiest_day, w.top_agent, w.top_project), (None, None, None));
    }

    /// The answer holds counts, dates and names only: no field for cost, spend, tokens or text.
    #[test]
    fn the_answer_has_no_cost_spend_tokens_or_text() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Kiln Dev");
        st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 9.5, ?2)", params![utc(Local::now() - chrono::Duration::hours(1)), a.id]).unwrap();
        let v = json!(recap(&st, "2w", Local::now(), &HashMap::new()).unwrap().unwrap());
        let mut keys = vec![];
        fn walk(v: &serde_json::Value, keys: &mut Vec<String>) {
            if let Some(o) = v.as_object() {
                for (k, v) in o {
                    keys.push(k.clone());
                    walk(v, keys);
                }
            }
        }
        walk(&v, &mut keys);
        keys.sort();
        assert_eq!(
            keys,
            ["agents", "busiest_day", "count", "date", "from", "issues_done", "memories", "name", "period", "prs_merged", "prs_opened", "runs", "runs", "runs_from", "teams", "to", "top_agent", "top_project"]
        );
        assert!(!v.to_string().contains("9.5"), "{v}");
    }

    /// `/api/recap` answers what `/api/wrapped` did, and `/api/wrapped` is gone.
    #[tokio::test]
    async fn the_api_answers_at_recap() {
        let st = crate::tasks::tests::state();
        let app = axum::Router::new().nest("/api", crate::api_routes()).with_state(st.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let get = |path: &str| reqwest::Client::new().get(format!("{base}{path}")).send();
        let r = get("/recap?period=year").await.unwrap();
        assert_eq!(r.status(), 200);
        let v: serde_json::Value = r.json().await.unwrap();
        assert_eq!((v["period"].as_str(), v["runs"].as_i64()), (Some("year"), Some(0)));
        assert_eq!(get("/recap?period=decade").await.unwrap().status(), 400);
        assert_eq!(get("/wrapped?period=year").await.unwrap().status(), 404);
    }
}
