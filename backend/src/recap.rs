//! Loft Recap (#1291, v0 #1287): a short story of Loft's own numbers for the last 2 weeks, this month or this year, from
//! Loft's database only. Counts and names only: no cost, spend, tokens or message text.
//! It counts the projects the user ticks (#1294): a private one shows only under the name the user gives it.
//! GitHub-wide numbers (#1295) come from GitHub's search for the ticked projects' repos, cached for an hour.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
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

#[derive(Debug, Serialize, PartialEq, Clone)]
pub struct Named {
    pub name: String,
    pub count: i64,
}

/// An agent's sticker on the cards (#1293): its avatar's SVG, and whether it's a Lead (the sticker gets the captain hat).
#[derive(Debug, Serialize, PartialEq, Clone)]
pub struct Face {
    pub svg: String,
    pub lead: bool,
}

/// The agent with the most runs, and its sticker.
#[derive(Debug, Serialize, PartialEq, Clone)]
pub struct TopAgent {
    pub name: String,
    pub count: i64,
    pub sticker: Face,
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
    pub top_agent: Option<TopAgent>,
    /// Every agent the Recap counts (`agents`), most runs in the period first, then by name: the final card's team photo.
    pub stickers: Vec<Face>,
    /// The repo with the most merged PRs.
    pub top_project: Option<Named>,
    /// The user's work on GitHub in the ticked projects' repos. None when GitHub couldn't be reached.
    pub github: Option<Github>,
}

/// The user's work on GitHub in the ticked repos over the period, whoever did it there (Loft's agents or not).
#[derive(Debug, Serialize, PartialEq, Clone, Default)]
pub struct Github {
    pub commits: i64,
    pub prs_opened: i64,
    pub prs_merged: i64,
    /// Others' PRs the user reviewed, of those opened in the period (GitHub's search has no review date).
    pub reviews: i64,
    /// Up to 3 repos with the most of the user's PRs merged, under the names they show as.
    pub top_repos: Vec<Named>,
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
/// How long a repo GitHub couldn't answer for stays private before GitHub is asked again.
const VISIBILITY_RETRY: Duration = Duration::from_secs(60);

/// A ticked project, as the Recap counts it: the name it shows under, its GitHub repo (`owner/repo`, lowercase), and
/// whether it's private (then its agents don't show under their own names either: they're often named after it).
pub struct Ticked {
    pub shown: String,
    pub repo: Option<String>,
    pub private: bool,
}

/// Whether `slug` is private and an organisation's, from GitHub, cached for an hour. None when GitHub can't tell,
/// cached for a minute.
async fn visibility(state: &AppState, slug: &str) -> Option<(bool, bool)> {
    if let Some((at, v)) = state.repos.visibility.lock().unwrap().get(slug)
        && at.elapsed() < if v.is_some() { VISIBILITY_TTL } else { VISIBILITY_RETRY }
    {
        return *v;
    }
    let r = crate::github::get(state, &format!("/repos/{slug}")).await.ok();
    let v = r.and_then(|r| Some((r["private"].as_bool()?, r["owner"]["type"].as_str() == Some("Organization"))));
    state.repos.visibility.lock().unwrap().insert(slug.to_string(), (Instant::now(), v));
    v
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

/// The Recap of the `ticked` projects. An agent and its runs count for its main project, an issue for its own; those with
/// no project (and runs of agents since deleted) always count. A PR counts only in a ticked project's repo.
pub fn recap(state: &AppState, period: &str, now: DateTime<Local>, ticked: &HashMap<String, Ticked>) -> Result<Option<Recap>> {
    let Some(from) = start(period, now) else { return Ok(None) };
    let (from_s, to_s) = (from.with_timezone(&Utc).to_rfc3339(), now.with_timezone(&Utc).to_rfc3339());
    let (lo, hi) = (from.timestamp_millis(), now.timestamp_millis());
    let counts = |project: &str| project.is_empty() || ticked.contains_key(project);
    let (agents, out): (Vec<_>, Vec<_>) = state.db.list_agents()?.into_iter().partition(|a| counts(a.project.trim()));
    let out: HashSet<&str> = out.iter().map(|a| a.id.as_str()).collect();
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
    // Loft's default sticker for an agent with none, and for one on a private project: its own may draw the project.
    let faces: HashMap<&str, Face> = agents
        .iter()
        .map(|a| {
            let own = ticked.get(a.project.trim()).is_none_or(|t| !t.private);
            let svg = if !own || a.avatar.svg.trim().is_empty() { crate::setup::LOFT_AVATAR.trim().to_string() } else { a.avatar.svg.clone() };
            (a.id.as_str(), Face { svg, lead: a.role == "lead" })
        })
        .collect();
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
    let top_agent = by_agent.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| names[b.0.as_str()].cmp(&names[a.0.as_str()]))).map(|(id, n)| TopAgent { name: names[id.as_str()].clone(), count: *n, sticker: faces[id.as_str()].clone() });
    let mut lineup: Vec<&crate::db::Agent> = agents.iter().collect();
    lineup.sort_by(|a, b| by_agent.get(&b.id).unwrap_or(&0).cmp(by_agent.get(&a.id).unwrap_or(&0)).then_with(|| names[a.id.as_str()].cmp(&names[b.id.as_str()])));
    let stickers = lineup.iter().map(|a| faces[a.id.as_str()].clone()).collect();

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
        stickers,
        top_project,
        github: None,
    }))
}

/// What GitHub's searches found, as cached: no names, so a private repo renamed within the hour shows its new one.
#[derive(Clone)]
pub(crate) struct Found {
    commits: i64,
    prs_opened: i64,
    reviews: i64,
    /// Merged PRs by repo (`owner/repo`, lowercase).
    merged: BTreeMap<String, i64>,
}

/// How long the Recap's GitHub numbers are reused for the same period and repos.
const GITHUB_TTL: Duration = Duration::from_secs(3600);
/// The most results GitHub's search lists for one query, however many it counts.
const SEARCH_CAP: i64 = 1000;
const PER_PAGE: i64 = 100;

/// A search for `q` over `field` from `from` to `to` (Unix seconds, both included), one page of it.
pub(crate) fn search_path(kind: &str, q: &str, field: &str, from: i64, to: i64, per_page: i64, page: i64) -> String {
    let at = |s: i64| DateTime::from_timestamp(s, 0).unwrap_or_default().format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
    format!("/search/{kind}?q={}&per_page={per_page}&page={page}", crate::workflows::encode(&format!("{q} {field}:{}..{}", at(from), at(to))))
}

/// How many results a search finds. GitHub counts all of them, though it lists only the first 1,000.
async fn total(state: &AppState, kind: &str, q: &str, field: &str, from: i64, to: i64) -> Result<i64> {
    let v = crate::github::get(state, &search_path(kind, q, field, from, to, 1, 1)).await?;
    v["total_count"].as_i64().ok_or_else(|| anyhow!("GitHub's search gave no count"))
}

/// The repo (`owner/repo`, lowercase) of every PR a search finds merged from `from` to `to`. A range that finds more than
/// GitHub lists is split in two halves by date, again and again, so every one is listed.
async fn merged_repos(state: &AppState, q: &str, from: i64, to: i64) -> Result<Vec<String>> {
    let (mut out, mut ranges) = (vec![], vec![(from, to)]);
    while let Some((a, b)) = ranges.pop() {
        for page in 1..=SEARCH_CAP / PER_PAGE {
            let v = crate::github::get(state, &search_path("issues", q, "merged", a, b, PER_PAGE, page)).await?;
            let found = v["total_count"].as_i64().ok_or_else(|| anyhow!("GitHub's search gave no count"))?;
            if page == 1 && found > SEARCH_CAP && b > a {
                let mid = a + (b - a) / 2;
                ranges.extend([(mid + 1, b), (a, mid)]);
                break;
            }
            let items = v["items"].as_array().map(Vec::as_slice).unwrap_or_default();
            out.extend(items.iter().filter_map(|i| Some(i["repository_url"].as_str()?.split("/repos/").nth(1)?.to_lowercase())));
            if (items.len() as i64) < PER_PAGE || page * PER_PAGE >= found {
                break;
            }
        }
    }
    Ok(out)
}

/// The user's work on GitHub in the `ticked` projects' repos from `from` to `now`, asked of GitHub once an hour for the
/// same period and repos. Each number is one search over all the repos; only the merged PRs are listed, for the top repos.
/// Its searches don't wait out a rate limit: Loft's own numbers don't wait for GitHub's.
pub async fn github(state: &AppState, period: &str, from: DateTime<Local>, now: DateTime<Local>, ticked: &HashMap<String, Ticked>) -> Result<Github> {
    let shown_by_repo: HashMap<&str, &str> = ticked.values().filter_map(|t| Some((t.repo.as_deref()?, t.shown.as_str()))).collect();
    if shown_by_repo.is_empty() {
        return Ok(Github::default());
    }
    let f = crate::github::as_source("recap", found(state, period, from, now, shown_by_repo.keys().copied().collect())).await?;
    // Named on every call, from the names picked now.
    let mut by_name = BTreeMap::<&str, i64>::new();
    for (slug, n) in &f.merged {
        if let Some(shown) = shown_by_repo.get(slug.as_str()) {
            *by_name.entry(shown).or_default() += n;
        }
    }
    let mut top_repos: Vec<Named> = by_name.into_iter().map(|(name, count)| Named { name: name.to_string(), count }).collect();
    top_repos.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
    top_repos.truncate(3);
    Ok(Github { commits: f.commits, prs_opened: f.prs_opened, prs_merged: f.merged.values().sum(), reviews: f.reviews, top_repos })
}

/// What GitHub's searches find for `repos`, cached for an hour per login, period and repos.
async fn found(state: &AppState, period: &str, from: DateTime<Local>, now: DateTime<Local>, mut repos: Vec<&str>) -> Result<Found> {
    let login = crate::planning::login(state).await.map_err(|e| anyhow!(e))?;
    repos.sort();
    let key = format!("{login}\n{period}\n{}", repos.join("\n"));
    if let Some((at, f)) = state.repos.recap.lock().unwrap().get(&key)
        && at.elapsed() < GITHUB_TTL
    {
        return Ok(f.clone());
    }
    let repos = repos.iter().map(|r| format!("repo:{r}")).collect::<Vec<_>>().join(" ");
    let (lo, hi) = (from.timestamp(), now.timestamp());
    let (commits_q, mine, reviewed) = (format!("author:{login} {repos}"), format!("type:pr author:{login} {repos}"), format!("type:pr reviewed-by:{login} -author:{login} {repos}"));
    let (commits, prs_opened, reviews, merged) = tokio::try_join!(
        total(state, "commits", &commits_q, "author-date", lo, hi),
        total(state, "issues", &mine, "created", lo, hi),
        total(state, "issues", &reviewed, "created", lo, hi),
        merged_repos(state, &mine, lo, hi),
    )?;
    let mut by_repo = BTreeMap::<String, i64>::new();
    for slug in merged {
        *by_repo.entry(slug).or_default() += 1;
    }
    let f = Found { commits, prs_opened, reviews, merged: by_repo };
    state.repos.recap.lock().unwrap().insert(key, (Instant::now(), f.clone()));
    Ok(f)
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
    let now = Local::now();
    let (Some(mut r), Some(from)) = (recap(&state, period, now, &ticked)?, start(period, now)) else { return Err(bad("period must be 2w, month or year")) };
    // Without GitHub the Recap still plays Loft's own numbers, and says GitHub's are missing.
    r.github = github(&state, period, from, now, &ticked).await.inspect_err(|e| tracing::warn!("recap: no GitHub numbers: {e}")).ok();
    Ok(Json(r))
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
        assert_eq!(w.top_agent.as_ref().map(|t| (t.name.as_str(), t.count)), Some(("Kiln Dev", 3)));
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

    /// Unticking a project takes its agents (by their main project), their teams and runs, its PRs and its done issues out
    /// of every count; what has no project still counts.
    #[test]
    fn unticking_a_project_takes_out_its_agents_runs_prs_and_issues() {
        let st = crate::tasks::tests::state();
        let now = Local::now();
        let ago = |h: i64| now - chrono::Duration::hours(h);
        for (name, project, runs) in [("Alpha Dev", "alpha", 3), ("Beta Dev", "beta", 2), ("Helper", "", 1)] {
            let mut a = crate::tasks::tests::agent(&st, name);
            (a.project, a.group) = (project.into(), project.into());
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
            (r.agents, r.teams, r.runs, r.prs_opened, r.prs_merged, r.issues_done, r.top_project.map(|p| p.name))
        };
        assert_eq!(count(&public(&["alpha", "beta"])), (3, 2, 6, 3, 3, 4, Some("beta".into())));
        assert_eq!(count(&public(&["alpha"])), (2, 1, 4, 1, 1, 2, Some("alpha".into())), "beta's agent, team, 2 runs, 2 PRs and 2 issues are out");
        assert_eq!(count(&HashMap::new()), (1, 0, 1, 0, 0, 1, None), "only what has no project");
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
        assert_eq!((&v["top_agent"]["name"], &v["top_agent"]["count"]), (&json!("An agent on Side gig"), &json!(3)));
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

    /// A repo GitHub can't answer for counts as private, and GitHub isn't asked about it again for a minute; then it is.
    #[tokio::test]
    async fn a_repo_github_can_t_answer_for_is_asked_about_once_a_minute() {
        let st = crate::tasks::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        crate::mirror::tests::project(&st, "kiln", Some("https://github.com/octo/kiln.git"));
        fake.in_turn("GET", "/repos/octo/kiln", vec![(404, json!({ "message": "Not Found" })), (200, json!({ "private": false, "owner": { "type": "User" } }))]);
        for _ in 0..3 {
            assert!(known(&st).await.unwrap()[0].0.private);
        }
        assert_eq!(fake.seen("/repos/octo/kiln").len(), 1);
        // A minute later GitHub answers, and that holds.
        st.repos.visibility.lock().unwrap().get_mut("octo/kiln").unwrap().0 -= VISIBILITY_RETRY;
        for _ in 0..3 {
            assert!(!known(&st).await.unwrap()[0].0.private);
        }
        assert_eq!(fake.seen("/repos/octo/kiln").len(), 2);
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
        assert_eq!(r.top_agent.as_ref().map(|t| (t.name.as_str(), t.count)), Some(("An agent on Side gig", 3)));
        let body = json!(r).to_string().to_lowercase();
        assert!(!["secret", "sauce", "acme"].iter().any(|w| body.contains(w)), "{body}");
    }

    /// The top agent's sticker, and every agent's in the team photo: most runs first, then by name, with the Lead's flag.
    /// One with no sticker or on a private project gets Loft's default one, never its own; one on a project that isn't
    /// ticked is left out.
    #[test]
    fn the_top_agent_and_every_counted_agent_come_with_their_sticker() {
        let st = crate::tasks::tests::state();
        let now = Local::now();
        let svg = |c: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="{c}"/></svg>"#);
        let agent = |name: &str, project: &str, role: &str, sticker: &str| {
            let mut a = crate::tasks::tests::agent(&st, name);
            (a.project, a.role, a.avatar.svg) = (project.into(), role.into(), sticker.into());
            st.db.save_agent(&a).unwrap();
            a.id
        };
        let (lead, dev, bare, secret, _) = (
            agent("Kiln Lead", "kiln", "lead", &svg("#111111")),
            agent("Kiln Dev", "kiln", "dev", &svg("#222222")),
            agent("Bare", "kiln", "dev", ""),
            agent("secret-sauce-dev", "secret-sauce", "dev", &svg("#ababab")),
            agent("Aaa Idle", "kiln", "dev", &svg("#333333")),
        );
        let ran = |id: &str, n: i64| {
            for h in 1..=n {
                st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 1.0, ?2)", params![utc(now - chrono::Duration::hours(h)), id]).unwrap();
            }
        };
        ran(&dev, 4);
        ran(&lead, 2);
        ran(&bare, 2);
        ran(&secret, 1);
        let mut ticks = public(&["kiln"]);
        ticks.insert("secret-sauce".into(), Ticked { shown: "Side gig".into(), repo: Some("acme-corp/secret-sauce".into()), private: true });
        let r = recap(&st, "2w", now, &ticks).unwrap().unwrap();
        let house = crate::setup::LOFT_AVATAR.trim().to_string();
        let face = |svg: String, lead: bool| Face { svg, lead };
        assert_eq!(r.top_agent, Some(TopAgent { name: "Kiln Dev".into(), count: 4, sticker: face(svg("#222222"), false) }));
        // 4 runs; 2 each, Bare before Kiln Lead; 1; then none.
        assert_eq!(r.stickers, [face(svg("#222222"), false), face(house.clone(), false), face(svg("#111111"), true), face(house.clone(), false), face(svg("#333333"), false)]);
        assert_eq!(r.stickers.len() as i64, r.agents, "the same agents as the team card's number");
        assert!(!json!(r).to_string().contains("#ababab"), "the private project's agent's own sticker never leaves");

        // Its agent ran the most: the top agent's sticker is Loft's default one too.
        ran(&secret, 9);
        let r = recap(&st, "2w", now, &ticks).unwrap().unwrap();
        assert_eq!(r.top_agent, Some(TopAgent { name: "An agent on Side gig".into(), count: 10, sticker: face(house, false) }));
        assert!(!json!(r).to_string().contains("#ababab"));

        // Not ticked: neither the team card nor the photo has it.
        let r = recap(&st, "2w", now, &public(&["kiln"])).unwrap().unwrap();
        assert_eq!((r.agents, r.stickers.len()), (4, 4));
        assert!(!json!(r).to_string().contains("#ababab"), "nor does an unticked project's agent's");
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
        st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 1234.5, ?2)", params![utc(Local::now() - chrono::Duration::hours(1)), a.id]).unwrap();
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
            ["agents", "busiest_day", "count", "date", "from", "github", "issues_done", "lead", "memories", "name", "period", "prs_merged", "prs_opened", "runs", "runs", "runs_from", "sticker", "stickers", "svg", "teams", "to", "top_agent", "top_project"]
        );
        // A cost no timestamp can contain: 4 digits, then a dot.
        assert!(!v.to_string().contains("1234.5"), "{v}");
    }

    /// Search results whose PRs are in `repo`, as GitHub lists them.
    fn found(repo: &str, n: usize) -> Vec<serde_json::Value> {
        vec![json!({ "repository_url": format!("https://api.github.com/repos/{repo}") }); n]
    }

    /// Serves the API on a free port; its base URL.
    async fn serve(st: &AppState) -> String {
        let app = axum::Router::new().nest("/api", crate::api_routes()).with_state(st.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        base
    }

    /// Each number is one search over every ticked repo, by the user's login, over the period: commits by author date,
    /// PRs opened by creation, others' PRs reviewed, and merged PRs listed for the top repos (at most 3, by count).
    #[tokio::test]
    async fn github_numbers_are_one_search_each_over_the_ticked_repos() {
        let st = crate::tasks::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        fake.route("GET", "/user", 200, json!({ "login": "octo-me" }));
        let (from, now) = (local(2026, 12, 1, 0), local(2026, 12, 21, 15));
        let (lo, hi) = (from.timestamp(), now.timestamp());
        let repos = "repo:octo/a repo:octo/b repo:octo/c repo:octo/d";
        let mine = format!("type:pr author:octo-me {repos}");
        fake.route("GET", &search_path("commits", &format!("author:octo-me {repos}"), "author-date", lo, hi, 1, 1), 200, json!({ "total_count": 1204, "items": [] }));
        fake.route("GET", &search_path("issues", &mine, "created", lo, hi, 1, 1), 200, json!({ "total_count": 64, "items": [] }));
        fake.route("GET", &search_path("issues", &format!("type:pr reviewed-by:octo-me -author:octo-me {repos}"), "created", lo, hi, 1, 1), 200, json!({ "total_count": 23, "items": [] }));
        let merged = [found("octo/b", 5), found("octo/a", 3), found("octo/d", 3), found("octo/c", 1)].concat();
        fake.route("GET", &search_path("issues", &mine, "merged", lo, hi, 100, 1), 200, json!({ "total_count": 12, "items": merged }));

        let g = github(&st, "month", from, now, &public(&["a", "b", "c", "d"])).await.unwrap();
        let named = |n: &str, c: i64| Named { name: n.into(), count: c };
        assert_eq!(g, Github { commits: 1204, prs_opened: 64, prs_merged: 12, reviews: 23, top_repos: vec![named("b", 5), named("a", 3), named("d", 3)] });
        assert_eq!(fake.seen("/search").len(), 4);
        // No GitHub repo ticked: nothing to ask.
        assert_eq!(github(&st, "month", from, now, &HashMap::new()).await.unwrap(), Github::default());
    }

    /// A period whose merged PRs are more than GitHub's search lists (1,000) is split in halves by date until each lists
    /// whole, so every PR counts.
    #[tokio::test]
    async fn a_period_with_more_than_1000_merged_prs_is_split_by_date_and_counts_them_all() {
        let st = crate::tasks::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        fake.route("GET", "/user", 200, json!({ "login": "octo-me" }));
        let (from, now) = (local(2026, 1, 1, 0), local(2026, 12, 21, 15));
        let (lo, hi) = (from.timestamp(), now.timestamp());
        let mid = lo + (hi - lo) / 2;
        let mine = "type:pr author:octo-me repo:octo/kiln repo:octo/notes";
        // The other searches find nothing.
        fake.route("GET", "/search/commits", 200, json!({ "total_count": 0 }));
        fake.route("GET", "/search/issues", 200, json!({ "total_count": 0, "items": [] }));
        // The whole year finds 1,500: more than one search lists. Its halves find 700 (kiln) and 800 (notes).
        fake.route("GET", &search_path("issues", mine, "merged", lo, hi, 100, 1), 200, json!({ "total_count": 1500, "items": found("octo/kiln", 100) }));
        for (a, b, repo, n) in [(lo, mid, "octo/kiln", 700), (mid + 1, hi, "octo/notes", 800)] {
            for page in 1..=n / 100 {
                fake.route("GET", &search_path("issues", mine, "merged", a, b, 100, page), 200, json!({ "total_count": n, "items": found(repo, 100) }));
            }
        }
        let g = github(&st, "year", from, now, &public(&["kiln", "notes"])).await.unwrap();
        assert_eq!(g.prs_merged, 1500);
        assert_eq!(g.top_repos, vec![Named { name: "notes".into(), count: 800 }, Named { name: "kiln".into(), count: 700 }]);
        assert_eq!(fake.seen("/search/issues").iter().filter(|s| s.path.contains("merged")).count(), 1 + 7 + 8, "the year once, then each half page by page");
    }

    /// Through the API with a fake GitHub: a second open within the hour doesn't ask GitHub again (another period does);
    /// a ticked private repo's PRs count under its picked name, and neither its real name nor any cost is in the answer.
    #[tokio::test]
    async fn github_numbers_are_cached_an_hour_and_name_a_private_repo_only_as_picked() {
        let st = crate::tasks::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        crate::mirror::tests::project(&st, "kiln", Some("https://github.com/octo/kiln.git"));
        crate::mirror::tests::project(&st, "secret-sauce", Some("git@github.com:acme-corp/secret-sauce.git"));
        crate::mirror::tests::project(&st, "notes", Some("https://github.com/octo/notes.git"));
        fake.route("GET", "/repos/octo/kiln", 200, json!({ "private": false, "owner": { "type": "User" } }));
        fake.route("GET", "/repos/octo/notes", 200, json!({ "private": false, "owner": { "type": "User" } }));
        fake.route("GET", "/repos/acme-corp/secret-sauce", 200, json!({ "private": true, "owner": { "type": "Organization" } }));
        fake.route("GET", "/user", 200, json!({ "login": "octo-me" }));
        fake.route("GET", "/search/commits", 200, json!({ "total_count": 9 }));
        fake.route("GET", "/search/issues", 200, json!({ "total_count": 3, "items": ([found("acme-corp/secret-sauce", 2), found("octo/kiln", 1)].concat()) }));
        let base = serve(&st).await;
        let recap = |period: &str, picks: serde_json::Value| {
            let url = reqwest::Url::parse_with_params(&format!("{base}/recap"), &[("period", period.to_string()), ("projects", picks.to_string())]).unwrap();
            async move { reqwest::Client::new().get(url).send().await.unwrap().text().await.unwrap() }
        };
        let picks = json!([{ "name": "kiln" }, { "name": "secret-sauce", "as": "Side gig" }]);

        let body = recap("2w", picks.clone()).await;
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            v["github"],
            json!({ "commits": 9, "prs_opened": 3, "prs_merged": 3, "reviews": 3, "top_repos": [{ "name": "Side gig", "count": 2 }, { "name": "kiln", "count": 1 }] })
        );
        let lower = body.to_lowercase();
        assert!(!["secret", "sauce", "acme", "cost", "spend", "token", "usd"].iter().any(|w| lower.contains(w)), "{body}");
        // GitHub was asked for the ticked repos only: the private one under its real name, notes not at all.
        let asked = fake.seen("/search");
        assert_eq!(asked.len(), 4);
        assert!(asked.iter().all(|s| s.path.contains("repo%3Aacme-corp/secret-sauce") && s.path.contains("repo%3Aocto/kiln") && !s.path.contains("notes")), "{asked:?}");

        // Opened again, renamed: the same repos, so GitHub isn't asked again, and the new name shows.
        let v: serde_json::Value = serde_json::from_str(&recap("2w", json!([{ "name": "kiln" }, { "name": "secret-sauce", "as": "Day job" }])).await).unwrap();
        assert_eq!(v["github"]["commits"], json!(9));
        assert_eq!(v["github"]["top_repos"][0], json!({ "name": "Day job", "count": 2 }), "the new name shows, not the cached one");
        assert!(!v.to_string().contains("Side gig"), "{v}");
        assert_eq!(fake.seen("/search").len(), 4, "cached for the hour");
        // Another period, or other repos, is asked for.
        recap("month", picks.clone()).await;
        assert_eq!(fake.seen("/search").len(), 8);
        recap("2w", json!([{ "name": "kiln" }])).await;
        assert_eq!(fake.seen("/search").len(), 12);
    }

    /// When GitHub can't be reached the Recap still answers Loft's own numbers, with no GitHub numbers; the next open
    /// asks again.
    #[tokio::test]
    async fn without_github_the_recap_has_loft_s_numbers_and_no_github_ones() {
        let st = crate::tasks::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        crate::mirror::tests::project(&st, "kiln", Some("https://github.com/octo/kiln.git"));
        fake.route("GET", "/repos/octo/kiln", 200, json!({ "private": false, "owner": { "type": "User" } }));
        fake.route("GET", "/user", 200, json!({ "login": "octo-me" }));
        fake.route("GET", "/search/commits", 502, json!({ "message": "Bad Gateway" }));
        fake.route("GET", "/search/issues", 200, json!({ "total_count": 0, "items": [] }));
        for a in st.db.list_agents().unwrap() {
            st.db.conn().execute("INSERT INTO run_ledger (ended_at, cost_usd, agent_id) VALUES (?1, 1.0, ?2)", params![utc(Local::now() - chrono::Duration::hours(1)), a.id]).unwrap();
        }
        let base = serve(&st).await;
        let get = || async { reqwest::Client::new().get(format!("{base}/recap?period=2w")).send().await.unwrap().json::<serde_json::Value>().await.unwrap() };
        let v = get().await;
        assert_eq!((&v["runs"], &v["github"]), (&json!(1), &json!(null)));
        let commits = fake.seen("/search/commits").len();
        get().await;
        assert_eq!(fake.seen("/search/commits").len(), commits + 1, "a failure isn't kept");
    }

    /// GitHub's search rate-limited: the Recap answers Loft's own numbers at once, without waiting for the reset.
    #[tokio::test]
    async fn a_rate_limited_search_does_not_hold_loft_s_numbers() {
        let st = crate::tasks::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        crate::mirror::tests::project(&st, "kiln", Some("https://github.com/octo/kiln.git"));
        fake.route("GET", "/repos/octo/kiln", 200, json!({ "private": false, "owner": { "type": "User" } }));
        fake.route("GET", "/user", 200, json!({ "login": "octo-me" }));
        let reset = (Utc::now().timestamp() + 5).to_string();
        fake.route("GET", "/search/commits", 403, json!({ "message": "API rate limit exceeded" }));
        fake.with_headers("GET", "/search/commits", &[("x-ratelimit-remaining", "0"), ("x-ratelimit-limit", "30"), ("x-ratelimit-resource", "search"), ("x-ratelimit-reset", &reset)]);
        fake.route("GET", "/search/issues", 200, json!({ "total_count": 0, "items": [] }));
        let base = serve(&st).await;
        let started = Instant::now();
        let v: serde_json::Value = reqwest::Client::new().get(format!("{base}/recap?period=2w")).send().await.unwrap().json().await.unwrap();
        assert_eq!(v["github"], json!(null));
        assert!(started.elapsed() < Duration::from_secs(3), "answered in {:?}", started.elapsed());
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
