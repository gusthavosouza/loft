//! Project settings: the settings one project keeps in Loft, each starting at Loft's default. The user changes them
//! on the project's own page (`/api/project-settings`), or the project's Lead with `set_project_setting` once the
//! user said yes; each change records who made it and when.

use axum::Json;
use axum::extract::{Query, State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{ApiError, ApiResult, bad};
use crate::db::{Agent, ProjectSetting};
use crate::state::AppState;

/// The values a setting takes.
#[derive(PartialEq)]
enum Kind {
    /// One of its fixed choices.
    Choice,
    /// One of the repo's branches.
    Branch,
    /// A list of the roles in `REVIEWER_ROLES`.
    Reviewers,
    /// A whole number from `min` to `max`, in `unit`.
    Number { min: i64, max: i64, unit: &'static str },
    /// One of its fixed choices that the repo allows on GitHub: a merge method.
    MergeMethod,
    /// A list of CI locks ([`locks_in`]).
    Locks,
}

/// One setting: what it's called, what it does, the values it takes (each with its label and what it does) and
/// Loft's default. A branch setting takes one of the repo's branches instead of fixed choices, the reviewers
/// setting a list of roles, and a number setting a whole number in its range.
struct Def {
    key: &'static str,
    label: &'static str,
    help: &'static str,
    choices: &'static [(&'static str, &'static str, &'static str)],
    default: &'static str,
    kind: Kind,
}

pub const CI_MODE: &str = "ci_mode";
/// CI mode: each ticket closes only once its CI is green (the default).
pub const PER_TICKET: &str = "per_ticket";
/// CI mode: tickets close on their reviewers, and the CI is checked once the spec PR is ready.
pub const AT_THE_END: &str = "at_the_end";
/// Whether a project with Loft CI also has each Delivery ticket wait for its CI on GitHub: `off` (the default) or `on`.
pub const GITHUB_CI_WITH_LOFT_CI: &str = "github_ci_with_loft_ci";
/// Whether the project's Deliveries use Loft CI: `on` or `off`. Never changed, on when the repo has a CI recipe on its
/// base branch and off without one (#800). Only the user turns it off.
pub const LOFT_CI: &str = "loft_ci";
/// The names of things two CI runs can't use at once (`port:5432`): CI runs of two projects that list the same name
/// never run together ([`crate::ci_queue`]). None by default.
pub const CI_LOCKS: &str = "ci_locks";
/// How many CI locks a project lists at most.
const MAX_LOCKS: usize = 16;
/// How many characters a CI lock has at most.
const LOCK_LEN: usize = 64;
/// What a CI lock may have besides letters and numbers, as the refusals say it.
const LOCK_CHARS: &str = "letters, numbers and . _ - : / @ +";
/// The CI mode of a project with Loft CI, as the page shows it: each ticket waits for its CI run only.
pub const MODE_LOFT_CI: &str = "loft_ci";
/// The CI mode of a project with Loft CI and `github_ci_with_loft_ci` on: each ticket waits for both.
pub const MODE_LOFT_CI_AND_GITHUB: &str = "loft_ci_and_github";
/// The CI mode as the page shows it, one choice from `loft_ci`, `github_ci_with_loft_ci` and `ci_mode` (#800), in the
/// page's order: each with its label, what it does and what it costs in GitHub Actions minutes.
pub const CI_MODES: &[(&str, &str, &str, &str)] = &[
    (MODE_LOFT_CI, "Loft CI", "The CI recipe runs on your machine for each ticket. GitHub runs once, on the ready PR.", "1 run per Delivery"),
    (MODE_LOFT_CI_AND_GITHUB, "Loft CI and GitHub", "Each ticket waits for the CI recipe and for GitHub's CI.", "every push"),
    (PER_TICKET, "GitHub per ticket", "Each ticket waits for GitHub's CI.", "every push"),
    (AT_THE_END, "At the end", "No CI per ticket: tickets close on their reviewers. GitHub runs once, on the ready PR.", "1 run per Delivery"),
];
/// The branch a project's next spec PRs and standalone tickets start from and merge into.
pub const BASE_BRANCH: &str = "base_branch";
/// The roles that review each ticket of the project's Deliveries.
pub const TICKET_REVIEWERS: &str = "ticket_reviewers";
/// How many rounds of changes a Delivery ticket (or the final review) gets before it waits for the user.
pub const MAX_ROUNDS: &str = "max_rounds";
/// How many minutes a commit with no check at all waits for one before Loft takes it as "no CI ran".
pub const CI_GRACE: &str = "ci_grace_minutes";
/// The model new agents of the project start on; empty: each its template's.
pub const TEAM_MODEL: &str = "team_model";
/// The effort new agents of the project start on; empty: each its template's.
pub const TEAM_EFFORT: &str = "team_effort";
/// The model the subagents of new agents of the project run on; empty: each its template's.
pub const TEAM_SUBAGENT_MODEL: &str = "team_subagent_model";
/// Whether the project's agents build Rust through the shared sccache.
pub const SCCACHE: &str = "sccache";
/// Whether new Loft issues of the project are published to GitHub as they're made.
pub const AUTO_PUBLISH: &str = "auto_publish";
/// When comments on the project's mirrored issues go to GitHub: `ask`, `own` or `all`.
pub const COMMENT_APPROVAL: &str = "comment_approval";
/// How the Merge on the project's PR cards merges: `squash`, `merge` or `rebase`, one the repo allows.
pub const MERGE_METHOD: &str = "merge_method";
/// Loft's merge method, when the repo allows it.
const SQUASH: &str = "squash";
/// Whether the Designer creates, proposes and changes the project's DESIGN.md, and `attach_design` takes it: `on`
/// (the default) or `off`. Off, a DESIGN.md already in the repo is still read.
pub const DESIGN_MD: &str = "design_md";
/// The settings only the user widens, each with its choices from narrowest to widest: the GitHub publishing ones,
/// which a Lead could be talked into by a comment mirrored from GitHub (#467), the shared build cache, where one
/// agent's build can change what another's gets (#749), and DESIGN.md, which the Designer turns off when the user
/// says no to the file (#581).
const USER_WIDENS: &[(&str, &[&str])] =
    &[(AUTO_PUBLISH, &["off", "on"]), (COMMENT_APPROVAL, &["ask", "own", "all"]), (SCCACHE, &["off", "on"]), (DESIGN_MD, &["off", "on"])];
/// The team defaults, each with the agent field it sets.
const TEAM: &[(&str, &str)] = &[(TEAM_MODEL, "model"), (TEAM_EFFORT, "effort"), (TEAM_SUBAGENT_MODEL, "subagent_model")];

/// The roles that can review each ticket, in the order they are woken, each with what the page says of it.
pub const REVIEWER_ROLES: &[(&str, &str)] = &[
    ("qa", "Tests that each ticket delivers its acceptance criteria."),
    ("security", "Checks each ticket for security problems an attacker could really use."),
    ("designer", "Compares the screens of each UI ticket with the spec mockups; other tickets skip it."),
    ("code_reviewer", "Always does the final review of the whole spec PR; on, it also reviews each ticket."),
];
/// Loft's default ticket reviewers: QA, Security and, on UI tickets, the Designer, whichever the team has.
const DEFAULT_REVIEWERS: &[&str] = &["qa", "security", "designer"];

const DEFS: &[Def] = &[
    Def {
        key: CI_MODE,
        label: "CI mode",
        help: "When a Delivery waits for the CI on GitHub. It only changes what Loft waits for, never which workflows GitHub runs. With Loft CI on, GitHub CI with Loft CI decides instead.",
        choices: &[
            (PER_TICKET, "Per ticket", "Each ticket closes only once its CI is green."),
            (AT_THE_END, "At the end", "Tickets close on their reviewers; the CI is checked once the spec PR is ready."),
        ],
        default: PER_TICKET,
        kind: Kind::Choice,
    },
    Def {
        key: GITHUB_CI_WITH_LOFT_CI,
        label: "GitHub CI with Loft CI",
        help: "With Loft CI on, each ticket closes on its reviewers and its CI run. This says whether it also waits for its CI on GitHub. With Loft CI off, CI mode decides.",
        choices: &[
            ("off", "Off", "The CI on GitHub is checked once, when the spec PR is ready."),
            ("on", "On", "Each ticket also waits for its CI on GitHub before it closes."),
        ],
        default: "off",
        kind: Kind::Choice,
    },
    Def {
        key: LOFT_CI,
        label: "Loft CI",
        help: "Whether Loft runs the project's CI recipe (loft-ci.toml) on this machine for each ticket of a Delivery. Never changed, it's on when the repo has a recipe on its base branch and off without one. Turned on without a recipe, the next Delivery starts with the Lead proposing it, and tickets wait for GitHub's CI until it applies. Off, Loft ignores the recipe. Only you turn it off.",
        choices: &[
            ("off", "Off", "Loft runs no CI recipe: CI mode decides what each ticket waits for."),
            ("on", "On", "Loft runs the CI recipe for each ticket."),
        ],
        // Read from the recipe: see `view`.
        default: "off",
        kind: Kind::Choice,
    },
    Def {
        key: CI_LOCKS,
        label: "CI locks",
        help: "Things two CI runs can't use at once, like a port or a database. Projects that list the same name never run together.",
        choices: &[],
        // An empty list.
        default: "",
        kind: Kind::Locks,
    },
    Def {
        key: BASE_BRANCH,
        label: "Base branch",
        help: "The branch the next spec PRs and standalone tickets start from and merge into. Deliveries already under way keep the base they have.",
        choices: &[],
        // Empty: the repo's default branch on GitHub.
        default: "",
        kind: Kind::Branch,
    },
    Def {
        key: TICKET_REVIEWERS,
        label: "Ticket reviewers",
        help: "Who reviews each ticket of a Delivery before it closes. A role with no agent on the team is skipped.",
        choices: &[],
        // Read from DEFAULT_REVIEWERS.
        default: "",
        kind: Kind::Reviewers,
    },
    Def {
        key: MAX_ROUNDS,
        label: "Rounds of changes",
        help: "How many rounds of changes a ticket, or the final review, gets before the Delivery waits for you. It counts from the next round on.",
        choices: &[],
        default: "3",
        kind: Kind::Number { min: 1, max: 5, unit: "rounds" },
    },
    Def {
        key: CI_GRACE,
        label: "CI grace",
        help: "How long a commit with no check at all waits for one when the repo has workflows, before Loft takes it as \"no CI ran\" and carries on.",
        choices: &[],
        default: "10",
        kind: Kind::Number { min: 1, max: 120, unit: "minutes" },
    },
    Def {
        key: TEAM_MODEL,
        label: "Team model",
        help: "The model new agents of the project start on. Each agent stays editable on its own; \"Apply to the team now\" moves the ones it has.",
        choices: &[
            ("", "Each agent's own", "New agents start on their template's model."),
            ("sonnet", "Sonnet", "Balanced."),
            ("opus", "Opus", "Most capable."),
            ("fable", "Fable", "Anthropic's Fable model."),
            ("haiku", "Haiku", "Fastest."),
        ],
        default: "",
        kind: Kind::Choice,
    },
    Def {
        key: TEAM_EFFORT,
        label: "Team effort",
        help: "The effort new agents of the project start on.",
        choices: &[
            ("", "Each agent's own", "New agents start on their template's effort."),
            ("low", "Low", "Quickest and cheapest."),
            ("medium", "Medium", "Some thinking."),
            ("high", "High", "More thinking."),
            ("xhigh", "Extra high", "Even more thinking."),
            ("max", "Max", "The most thinking, and the most cost."),
        ],
        default: "",
        kind: Kind::Choice,
    },
    Def {
        key: TEAM_SUBAGENT_MODEL,
        label: "Team subagent model",
        help: "The model the subagents of new agents of the project run on, Explore included.",
        choices: &[
            ("", "Each agent's own", "New agents start on their template's subagent model."),
            ("sonnet", "Sonnet", "Balanced."),
            ("opus", "Opus", "Most capable."),
            ("fable", "Fable", "Anthropic's Fable model."),
            ("haiku", "Haiku", "Fastest, and keeps searches cheap."),
        ],
        default: "",
        kind: Kind::Choice,
    },
    Def {
        key: SCCACHE,
        label: "Rust build cache",
        help: "Whether the project's agents build Rust through sccache, sharing compiled dependencies with the other agents. Agents share one build cache, so one agent's build can change what another's gets. Off until you turn it on; it's used only once sccache is installed, and counts from each agent's next run.",
        choices: &[
            ("off", "Off", "Agents build Rust without sccache."),
            ("on", "On", "Agents share compiled Rust dependencies through one sccache cache."),
        ],
        default: "off",
        kind: Kind::Choice,
    },
    Def {
        key: AUTO_PUBLISH,
        label: "Publish new issues to GitHub",
        help: "Whether each new Loft issue of the project becomes a GitHub issue right away. Only a project with a GitHub repo can publish.",
        choices: &[
            ("off", "Off", "New Loft issues stay in Loft until you press Publish to GitHub."),
            ("on", "On", "Each new Loft issue becomes a GitHub issue as it's made."),
        ],
        default: "off",
        kind: Kind::Choice,
    },
    Def {
        key: COMMENT_APPROVAL,
        label: "Comments going to GitHub",
        help: "Which comments on the project's GitHub issues wait for your approval before Loft posts them there. Progress notes and private notes always stay in Loft.",
        choices: &[
            ("ask", "Ask for every comment", "Every comment waits for your approval."),
            ("own", "Auto-approve my own comments", "Yours go straight to GitHub; agents' wait for your approval."),
            ("all", "Auto-approve everything", "Every comment goes straight to GitHub."),
        ],
        default: "ask",
        kind: Kind::Choice,
    },
    Def {
        key: MERGE_METHOD,
        label: "Merge method",
        help: "How Merge on the project's pull request cards merges. Only the methods the repo allows on GitHub are offered; when the repo stops allowing this one, Merge uses squash, or else one it allows.",
        choices: &[
            (SQUASH, "Squash and merge", "The PR's commits become one commit on the base branch."),
            ("merge", "Create a merge commit", "The PR's commits join the base branch through a merge commit."),
            ("rebase", "Rebase and merge", "The PR's commits are replayed one by one onto the base branch."),
        ],
        default: SQUASH,
        kind: Kind::MergeMethod,
    },
    Def {
        key: DESIGN_MD,
        label: "DESIGN.md",
        help: "Whether the project keeps its look in a DESIGN.md at the repo root, which the Designer creates and changes in UI grills, with your yes. Off, the Designer doesn't create, propose or change it, and Loft refuses it from attach_design; a DESIGN.md already in the repo is still read by UI tickets. The Designer turns it off when you say no to the file; only you turn it back on.",
        choices: &[
            ("on", "On", "The Designer keeps the project's DESIGN.md, with your yes in a UI grill."),
            ("off", "Off", "No DESIGN.md from the Designer; one already in the repo is still read."),
        ],
        default: "on",
        kind: Kind::Choice,
    },
];

/// A choice as text: in backticks, or "empty" for the empty one.
fn quoted(v: &str) -> String {
    if v.is_empty() { "empty".into() } else { format!("`{v}`") }
}

fn def(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

/// `project`'s value of setting `key`: the one saved, or Loft's default (also for a saved value the setting no
/// longer takes).
fn value_of(state: &AppState, project: &str, key: &str) -> String {
    saved_of(state, project, key).unwrap_or_else(|| def(key).expect("a known setting").default.to_string())
}

/// `project`'s value of setting `key` when it saved one it takes: None at Loft's default.
fn saved_of(state: &AppState, project: &str, key: &str) -> Option<String> {
    let d = def(key).expect("a known setting");
    let saved = state.db.project_settings(project).ok().and_then(|mut s| s.remove(key));
    let saved = saved.and_then(|s| s.value.as_str().map(str::to_string));
    let taken = |v: &String| if d.kind == Kind::Branch { v.is_empty() || crate::planning::is_branch_name(v) } else { d.choices.iter().any(|c| c.0 == v) };
    saved.filter(taken)
}

/// A number setting's value in `v`, a whole number or one written as text, when it's in the setting's range.
fn number_in(d: &Def, v: &Value) -> Option<i64> {
    let Kind::Number { min, max, .. } = d.kind else { return None };
    let n = v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))?;
    (min..=max).contains(&n).then_some(n)
}

/// `project`'s value of number setting `key`: the one saved, or Loft's default (also for a saved value out of its
/// range now).
fn number_of(state: &AppState, project: &str, key: &str) -> i64 {
    let d = def(key).expect("a known setting");
    let saved = state.db.project_settings(project.trim()).ok().and_then(|mut s| s.remove(key));
    saved.and_then(|s| number_in(d, &s.value)).unwrap_or_else(|| d.default.parse().expect("a number default"))
}

/// A list of reviewer roles, in the order they are woken; None when `v` isn't a list of them (an array, or a
/// string of roles split by commas or spaces), naming the first one that isn't.
fn reviewers_in(v: &Value) -> Result<Vec<&'static str>, Option<String>> {
    let given: Vec<String> = match v {
        Value::Array(a) => a.iter().map(|r| r.as_str().map(|r| r.trim().to_string()).ok_or(None)).collect::<Result<_, _>>()?,
        Value::String(s) => s.split([',', ' ']).map(str::trim).filter(|r| !r.is_empty()).map(str::to_string).collect(),
        _ => return Err(None),
    };
    if let Some(bad) = given.iter().find(|r| !REVIEWER_ROLES.iter().any(|(k, _)| k == r)) {
        return Err(Some(bad.clone()));
    }
    Ok(REVIEWER_ROLES.iter().map(|(k, _)| *k).filter(|k| given.iter().any(|r| r == k)).collect())
}

/// A list of CI locks, in its order, each trimmed: a list of names (a string is a list of one, an empty one a list of
/// none). Each has 1 to 64 characters, letters, numbers and `. _ - : / @ +`, starting with a letter or a number, and a
/// list has at most 16, each once. Err says why `v` isn't one.
fn locks_in(v: &Value) -> Result<Vec<String>, String> {
    let given: Vec<String> = match v {
        Value::Array(a) => a.iter().map(|l| l.as_str().map(|l| l.trim().to_string())).collect::<Option<_>>(),
        Value::String(s) if s.trim().is_empty() => Some(vec![]),
        Value::String(s) => Some(vec![s.trim().to_string()]),
        _ => None,
    }
    .ok_or_else(|| "CI locks takes a list of names, like [\"port:5432\"], or an empty one for none.".to_string())?;
    for (n, l) in given.iter().enumerate() {
        let Some(first) = l.chars().next() else { return Err(format!("A CI lock can't be empty: use {LOCK_CHARS}.")) };
        if let Some(c) = l.chars().find(|c| !c.is_ascii_alphanumeric() && !".-_:/@+".contains(*c)) {
            return Err(if c.is_whitespace() { format!("A CI lock can't have a space: use {LOCK_CHARS}.") } else { format!("A CI lock can't have `{c}`: use {LOCK_CHARS}.") });
        }
        if !first.is_ascii_alphanumeric() {
            return Err(format!("A CI lock starts with a letter or a number: `{l}` starts with `{first}`."));
        }
        if l.len() > LOCK_LEN {
            return Err(format!("A CI lock has at most {LOCK_LEN} characters: `{l}` has {}.", l.len()));
        }
        if given[..n].contains(l) {
            return Err(format!("`{l}` is in the list twice."));
        }
    }
    if given.len() > MAX_LOCKS {
        return Err(format!("A project lists at most {MAX_LOCKS} CI locks: this list has {}.", given.len()));
    }
    Ok(given)
}

/// `project`'s CI locks: the ones saved, or none.
pub fn ci_locks(state: &AppState, project: &str) -> Vec<String> {
    let saved = state.db.project_settings(project.trim()).ok().and_then(|mut s| s.remove(CI_LOCKS));
    saved.and_then(|s| locks_in(&s.value).ok()).unwrap_or_default()
}

/// Each of `project`'s CI locks with the other projects that list it too, by name: projects whose folder is gone
/// don't count.
fn locks_shared(state: &AppState, project: &str) -> Vec<(String, Vec<String>)> {
    let others: Vec<(String, Vec<String>)> = state
        .db
        .setting_of_projects(CI_LOCKS)
        .unwrap_or_default()
        .into_iter()
        .filter(|(p, _)| p.trim() != project.trim() && crate::repos::project_problem(state, p).is_none())
        .filter_map(|(p, v)| locks_in(&v).ok().map(|l| (p, l)))
        .collect();
    ci_locks(state, project).into_iter().map(|l| {
        let with = others.iter().filter(|(_, ls)| ls.contains(&l)).map(|(p, _)| p.clone()).collect();
        (l, with)
    }).collect()
}

/// The roles that review each ticket of `project`'s Deliveries, in the order they are woken, whether or not the
/// team has an agent in them: the ones saved, or QA, Security and the Designer.
pub fn ticket_reviewers(state: &AppState, project: &str) -> Vec<&'static str> {
    let saved = state.db.project_settings(project.trim()).ok().and_then(|mut s| s.remove(TICKET_REVIEWERS));
    saved.and_then(|s| reviewers_in(&s.value).ok()).unwrap_or_else(|| DEFAULT_REVIEWERS.to_vec())
}

/// Agents in one role as the pages show them: the first one's id and face, every one's name and every one's id. None
/// for none.
pub(crate) fn shown(all: &[crate::db::Agent]) -> Option<Value> {
    let names = all.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    all.first().map(|a| json!({ "id": a.id, "ids": all.iter().map(|a| &a.id).collect::<Vec<_>>(), "name": names, "avatar": a.avatar }))
}

/// The agents in `role` a Delivery of `project` wakes ([`crate::delivery::project_roles`]), as the pages show them
/// ([`shown`]): Err with each group's when that depends on the group delivering (the project is in more than one).
pub(crate) fn role_agents(agents: &[crate::db::Agent], project: &str, role: &str) -> Result<Option<Value>, Vec<Value>> {
    match crate::delivery::project_roles(agents, project, role) {
        Ok(all) => Ok(shown(&all)),
        Err(each) => Err(each.iter().map(|(g, all)| json!({ "group": g, "agent": shown(all) })).collect()),
    }
}

/// The reviewers setting as the page shows it: one row per role, with the agents a Delivery of the project wakes in
/// it, the first one's face and every one's name (none when the team has none, so the page offers to create one),
/// and whether it reviews each ticket. When they depend on the group delivering (the project is in more than one
/// group), `groups` has each group's agents instead.
pub(crate) fn reviewer_rows(state: &AppState, project: &str) -> Vec<Value> {
    let on = ticket_reviewers(state, project);
    let agents = state.db.list_agents().unwrap_or_default();
    REVIEWER_ROLES
        .iter()
        .map(|(role, note)| {
            let (agent, groups) = match role_agents(&agents, project, role) {
                Ok(a) => (a, None),
                Err(each) => (None, Some(each)),
            };
            json!({ "role": role, "label": crate::planning::role_label(role), "note": note, "agent": agent, "groups": groups, "on": on.contains(role) })
        })
        .collect()
}

/// The branch `project`'s next spec PRs and standalone tickets start from and merge into, when it isn't the repo's
/// default branch on GitHub.
pub fn base_branch(state: &AppState, project: &str) -> Option<String> {
    Some(value_of(state, project, BASE_BRANCH)).filter(|b| !project.trim().is_empty() && !b.is_empty())
}

/// How many rounds of changes each ticket, and the final review, of `project`'s Deliveries gets before it waits
/// for the user: 3 unless the project says otherwise.
pub fn max_rounds(state: &AppState, project: &str) -> u32 {
    number_of(state, project, MAX_ROUNDS) as u32
}

/// How many minutes a commit of `project` with no check at all waits for one: 10 unless the project says otherwise.
pub fn ci_grace_minutes(state: &AppState, project: &str) -> i64 {
    number_of(state, project, CI_GRACE)
}

/// Whether `project`'s CI mode is `at the end`: its Delivery tickets close on their reviewers, without waiting for CI.
pub fn ci_at_the_end(state: &AppState, project: &str) -> bool {
    !project.trim().is_empty() && value_of(state, project, CI_MODE) == AT_THE_END
}

/// Whether `project`'s Delivery tickets also wait for their CI on GitHub when it has Loft CI: only when it turned
/// `github_ci_with_loft_ci` on. Left at Loft's default, a ticket closes on its reviewers and its CI run, and the CI on
/// GitHub is checked once the spec PR is ready, whatever its CI mode.
pub fn github_ci_with_loft_ci(state: &AppState, project: &str) -> bool {
    !project.trim().is_empty() && value_of(state, project, GITHUB_CI_WITH_LOFT_CI) == "on"
}

/// `project`'s `loft_ci` once someone changed it: None never changed, when its recipe decides (#800).
pub fn loft_ci_saved(state: &AppState, project: &str) -> Option<bool> {
    let project = project.trim();
    if project.is_empty() {
        return None;
    }
    saved_of(state, project, LOFT_CI).map(|v| v == "on")
}

/// The CI mode the page shows (one of [`CI_MODES`]) for a project whose Loft CI is `loft_ci`.
pub fn ci_mode_of(state: &AppState, project: &str, loft_ci: bool) -> &'static str {
    match (loft_ci, github_ci_with_loft_ci(state, project)) {
        (true, true) => MODE_LOFT_CI_AND_GITHUB,
        (true, false) => MODE_LOFT_CI,
        _ if ci_at_the_end(state, project) => AT_THE_END,
        _ => PER_TICKET,
    }
}

/// How `project`'s Deliveries are checked, as its settings page shows it (#800): whether it has a CI recipe on its base
/// branch (null when Loft can't tell, with `recipe_error`), whether Loft CI is on (`loft_ci`: as saved, else on with a
/// recipe) and its default, the CI mode of [`CI_MODES`] with all of them, and whether Loft CI waits for its recipe
/// (on without one), with the Lead to ask for one now (`ask_lead`, null without a Lead).
async fn ci_view(state: &AppState, project: &str) -> Value {
    let recipe = crate::loft_ci::has_recipe(state, project).await;
    let has = recipe.as_ref().ok().copied();
    let on = loft_ci_saved(state, project).unwrap_or(has == Some(true));
    let waiting = on && has == Some(false);
    let modes: Vec<Value> = CI_MODES.iter().map(|(v, l, h, c)| json!({ "value": v, "label": l, "help": h, "cost": c })).collect();
    json!({
        "mode": ci_mode_of(state, project, on),
        "modes": modes,
        "loft_ci": on,
        "loft_ci_default": has == Some(true),
        "has_recipe": has,
        "recipe_error": recipe.err(),
        "waiting_for_recipe": waiting,
        "ask_lead": if waiting { crate::loft_ci::ask_for_recipe(state, project) } else { None },
    })
}

/// Whether `project`'s agents build Rust through sccache (when it's installed): no unless the project turned it on.
/// Only a saved `on` counts, so a project that had it on by Loft's old default is off.
pub fn sccache_on(state: &AppState, project: &str) -> bool {
    !project.trim().is_empty() && value_of(state, project.trim(), SCCACHE) == "on"
}

/// Whether `project`'s new Loft issues are published to GitHub as they're made: no unless the project turned it on.
pub fn auto_publish(state: &AppState, project: &str) -> bool {
    !project.trim().is_empty() && value_of(state, project.trim(), AUTO_PUBLISH) == "on"
}

/// Whether `project` takes a DESIGN.md from the Designer: yes unless the project turned it off.
pub fn design_md_on(state: &AppState, project: &str) -> bool {
    project.trim().is_empty() || value_of(state, project.trim(), DESIGN_MD) == "on"
}

/// How `project`'s PRs merge, from the methods their repo allows (`allowed`; none known: any): the project's merge
/// method when it's one of them, else squash when it is, else the first one allowed.
pub fn merge_method(state: &AppState, project: &str, allowed: &[String]) -> String {
    let want = if project.trim().is_empty() { SQUASH.to_string() } else { value_of(state, project.trim(), MERGE_METHOD) };
    let ok = |m: &str| allowed.is_empty() || allowed.iter().any(|a| a == m);
    if ok(&want) {
        want
    } else if ok(SQUASH) {
        SQUASH.into()
    } else {
        allowed[0].clone()
    }
}

/// Which comments on `project`'s mirrored issues go straight to GitHub: `ask` (none, every one waits for approval,
/// the default), `own` (the user's) or `all`.
pub fn comment_approval(state: &AppState, project: &str) -> String {
    if project.trim().is_empty() { "ask".into() } else { value_of(state, project.trim(), COMMENT_APPROVAL) }
}

/// Hands the GitHub publishing Settings kept for every project (or, before that, per project there) to each of
/// `projects`, once (#467): a project gets the value it had, saved as the user's change when it isn't Loft's
/// default, unless it has its own already. Settings then drops it, so a project made later starts at Loft's default.
pub fn migrate_github_settings(state: &AppState, projects: &[String]) -> Result<(), String> {
    let mut s = state.settings.get();
    if s.auto_publish_all.is_none() && s.auto_publish.is_empty() && s.comment_approval.is_empty() && s.comment_approval_default.is_empty() {
        return Ok(());
    }
    for p in projects.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        let publish = s.auto_publish_all.unwrap_or_else(|| s.auto_publish.iter().any(|a| a.trim() == p));
        // Once Settings had a mode for every project (`auto_publish_all` set), the per-project map was no longer read.
        let mode = if s.auto_publish_all.is_some() { &s.comment_approval_default } else { s.comment_approval.get(p).unwrap_or(&s.comment_approval_default) };
        let mode = if matches!(mode.as_str(), "own" | "all") { mode.as_str() } else { "ask" };
        let saved = state.db.project_settings(p).map_err(|e| e.to_string())?;
        for (key, value) in [(AUTO_PUBLISH, if publish { "on" } else { "off" }), (COMMENT_APPROVAL, mode)] {
            if !saved.contains_key(key) && def(key).is_some_and(|d| d.default != value) {
                set(state, p, key, &json!(value), None)?;
            }
        }
    }
    (s.auto_publish_all, s.auto_publish, s.comment_approval, s.comment_approval_default) = (None, vec![], Default::default(), String::new());
    state.settings.save(s).map_err(|e| e.to_string())
}

/// `project`'s team defaults that are set, as the agent fields they set (`model`, `effort`, `subagent_model`) and
/// their values. A default left at "each agent's own" isn't there.
pub fn team_defaults(state: &AppState, project: &str) -> Vec<(&'static str, String)> {
    if project.trim().is_empty() {
        return vec![];
    }
    TEAM.iter().map(|(key, field)| (*field, value_of(state, project.trim(), key))).filter(|(_, v)| !v.is_empty()).collect()
}

/// Gives every agent whose main project is `project` the project's team defaults that are set. The agents it
/// changed; an error when no default is set. They name Claude models: an agent on another harness keeps its own.
pub fn apply_to_team(state: &AppState, project: &str) -> Result<Vec<Agent>, String> {
    let defaults = team_defaults(state, project);
    if defaults.is_empty() {
        return Err("No team default is set: pick a team model, effort or subagent model first.".into());
    }
    let mut changed = vec![];
    let team = state.db.list_agents().map_err(|e| e.to_string())?.into_iter().filter(|a| !a.builtin && a.project.trim() == project.trim());
    for mut a in team.filter(|a| a.harness() == crate::harness::CLAUDE) {
        let before = (a.model.clone(), a.effort.clone(), a.subagent_model.clone());
        for (field, v) in &defaults {
            match *field {
                "model" => a.model = v.clone(),
                "effort" => a.effort = v.clone(),
                _ => a.subagent_model = v.clone(),
            }
        }
        if (a.model.clone(), a.effort.clone(), a.subagent_model.clone()) != before {
            state.db.save_agent(&a).map_err(|e| e.to_string())?;
            crate::agents::emit_agent(state, &a);
            changed.push(a);
        }
    }
    Ok(changed)
}

/// Who changed a setting, as the page shows it: the agent (by its name now, or the one it had then once it's
/// gone), or none for the user.
fn changed_json(state: &AppState, s: &ProjectSetting) -> Value {
    let agent = (!s.changed_by.is_empty()).then(|| {
        let name = state.db.get_agent(&s.changed_by).ok().flatten().map_or_else(|| s.changed_by_name.clone(), |a| a.name);
        json!({ "id": s.changed_by, "name": name })
    });
    json!({ "at": s.changed_at, "agent": agent })
}

/// `project`'s settings, each with its choices, Loft's default, its value and, once changed, who changed it and when,
/// and how its Deliveries are checked (`ci`, see [`ci_view`]).
pub async fn view(state: &AppState, project: &str) -> Value {
    let ci = ci_view(state, project).await;
    let saved = state.db.project_settings(project).unwrap_or_default();
    let settings: Vec<Value> = DEFS
        .iter()
        .map(|d| {
            let choices: Vec<Value> = d.choices.iter().map(|(v, l, h)| json!({ "value": v, "label": l, "help": h })).collect();
            let mut s = json!({
                "key": d.key,
                "kind": match d.kind { Kind::Choice => "choice", Kind::Branch => "branch", Kind::Reviewers => "reviewers", Kind::Number { .. } => "number", Kind::MergeMethod => "merge_method", Kind::Locks => "locks" },
                "label": d.label,
                "help": d.help,
                "choices": choices,
                "default": d.default,
                "value": value_of(state, project, d.key),
                "changed": saved.get(d.key).map(|s| changed_json(state, s)),
            });
            if d.kind == Kind::Reviewers {
                (s["default"], s["value"]) = (json!(DEFAULT_REVIEWERS), json!(ticket_reviewers(state, project)));
                s["reviewers"] = json!(reviewer_rows(state, project));
            }
            if let Kind::Number { min, max, unit } = d.kind {
                (s["default"], s["value"]) = (json!(d.default.parse::<i64>().unwrap_or_default()), json!(number_of(state, project, d.key)));
                (s["min"], s["max"], s["unit"]) = (json!(min), json!(max), json!(unit));
            }
            if d.kind == Kind::Locks {
                let shared: Vec<Value> = locks_shared(state, project).into_iter().map(|(name, projects)| json!({ "name": name, "projects": projects })).collect();
                (s["default"], s["value"]) = (json!([]), json!(ci_locks(state, project)));
                (s["shared"], s["max"], s["max_length"]) = (json!(shared), json!(MAX_LOCKS), json!(LOCK_LEN));
            }
            if d.key == LOFT_CI {
                let off_on = |b: &Value| json!(if b == true { "on" } else { "off" });
                (s["default"], s["value"]) = (off_on(&ci["loft_ci_default"]), off_on(&ci["loft_ci"]));
            }
            s
        })
        .collect();
    json!({ "project": project.trim(), "settings": settings, "ci": ci })
}

/// Sets `project`'s setting `key` to `value`, recording who: agent `by`, or the user with None.
pub fn set(state: &AppState, project: &str, key: &str, value: &Value, by: Option<&Agent>) -> Result<(), String> {
    let d = def(key).ok_or_else(|| format!("There's no project setting `{key}`. The settings are: {}.", DEFS.iter().map(|d| format!("`{}`", d.key)).collect::<Vec<_>>().join(", ")))?;
    let v = match d.kind {
        Kind::Branch => {
            let v = value.as_str().map(str::trim).filter(|v| v.is_empty() || crate::planning::is_branch_name(v));
            json!(v.ok_or_else(|| format!("{} takes the name of one of the repo's branches, or an empty one for its default branch on GitHub.", d.label))?)
        }
        Kind::Choice | Kind::MergeMethod => {
            let v = value.as_str().map(str::trim).filter(|v| d.choices.iter().any(|c| c.0 == *v));
            json!(v.ok_or_else(|| format!("{} takes {}.", d.label, d.choices.iter().map(|c| quoted(c.0)).collect::<Vec<_>>().join(" or ")))?)
        }
        Kind::Reviewers => json!(reviewers_in(value).map_err(|bad| {
            let roles = REVIEWER_ROLES.iter().map(|(k, _)| format!("`{k}`")).collect::<Vec<_>>().join(", ");
            let bad = bad.map(|b| format!(" `{b}` isn't one.")).unwrap_or_default();
            format!("{} takes a list of the roles that review each ticket, from {roles}; an empty one for none.{bad}", d.label)
        })?),
        Kind::Number { min, max, unit } => json!(number_in(d, value).ok_or_else(|| format!("{} takes a whole number of {unit} from {min} to {max}.", d.label))?),
        Kind::Locks => json!(locks_in(value)?),
    };
    let s = ProjectSetting {
        value: v,
        changed_by: by.map(|a| a.id.clone()).unwrap_or_default(),
        changed_by_name: by.map(|a| a.name.clone()).unwrap_or_default(),
        changed_at: crate::db::now(),
    };
    state.db.set_project_setting(project, key, &s).map_err(|e| e.to_string())
}

/// Refuses a branch setting's value that isn't one of the project's branches on GitHub, and a merge method the repo
/// doesn't allow. Anything else, an empty value (the default branch) and a project with no GitHub repo pass: those
/// are checked when saved, or never used.
async fn on_github(state: &AppState, project: &str, key: &str, value: &Value) -> Result<(), String> {
    if def(key).is_some_and(|d| d.kind == Kind::MergeMethod) {
        return allowed_on_github(state, project, value).await;
    }
    let branch = value.as_str().map(str::trim).unwrap_or_default();
    if !def(key).is_some_and(|d| d.kind == Kind::Branch) || branch.is_empty() || !crate::planning::is_branch_name(branch) {
        return Ok(());
    }
    let Ok(slug) = crate::repos::github_repo(state, project).await else { return Ok(()) };
    match crate::github::get(state, &format!("/repos/{slug}/git/ref/heads/{branch}")).await {
        Ok(_) => Ok(()),
        Err(e) if crate::github::is_gone(&e) => Err(format!("`{branch}` isn't a branch of {slug} on GitHub.")),
        Err(e) => Err(format!("Couldn't check that `{branch}` is a branch of {slug}: {e}")),
    }
}

/// Refuses a merge method the project's repo doesn't allow on GitHub.
async fn allowed_on_github(state: &AppState, project: &str, value: &Value) -> Result<(), String> {
    let method = value.as_str().map(str::trim).unwrap_or_default();
    // Not a merge method at all: saving it says so.
    if !def(MERGE_METHOD).is_some_and(|d| d.choices.iter().any(|c| c.0 == method)) {
        return Ok(());
    }
    let Ok(slug) = crate::repos::github_repo(state, project).await else { return Ok(()) };
    let repo = crate::github::get(state, &format!("/repos/{slug}")).await.map_err(|e| format!("Couldn't check that {slug} allows `{method}`: {e}"))?;
    let allowed = crate::prs::merge_methods_of(&repo);
    if allowed.iter().any(|m| m == method) {
        return Ok(());
    }
    let list = allowed.iter().map(|m| quoted(m)).collect::<Vec<_>>();
    let list = match list.split_last() {
        None => "none".to_string(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    };
    Err(format!("{slug} doesn't allow `{method}` on GitHub: it allows {list}."))
}

/// The merge methods `project`'s repo allows on GitHub, and the one its PRs merge with: what the merge method
/// setting can take.
async fn merge_methods_in(state: &AppState, project: &str) -> Result<Value, String> {
    let slug = crate::repos::github_repo(state, project).await?;
    let repo = crate::github::get(state, &format!("/repos/{slug}")).await.map_err(|e| format!("Couldn't read {slug} on GitHub: {e}"))?;
    let allowed = crate::prs::merge_methods_of(&repo);
    Ok(json!({ "repo": slug, "allowed": allowed, "method": merge_method(state, project, &allowed) }))
}

/// `project`'s branches on GitHub, by name, and its default branch: what a branch setting can take.
async fn branches_of(state: &AppState, project: &str) -> Result<Value, String> {
    let slug = crate::repos::github_repo(state, project).await?;
    let repo = crate::github::get(state, &format!("/repos/{slug}")).await.map_err(|e| format!("Couldn't read {slug} on GitHub: {e}"))?;
    let mut names: Vec<String> = vec![];
    // 100 a page, up to 1,000: far more than a repo's base is picked from.
    for page in 1..=10 {
        let got = crate::github::get(state, &format!("/repos/{slug}/branches?per_page=100&page={page}")).await.map_err(|e| format!("Couldn't read the branches of {slug}: {e}"))?;
        let got = got.as_array().cloned().unwrap_or_default();
        names.extend(got.iter().filter_map(|b| b["name"].as_str()).map(str::to_string));
        if got.len() < 100 {
            break;
        }
    }
    names.sort();
    Ok(json!({ "repo": slug, "default_branch": repo["default_branch"], "branches": names }))
}

/// `project`'s labels on GitHub, by name: what a role in a LoftFlow step can be limited to.
async fn labels_of(state: &AppState, project: &str) -> Result<Value, String> {
    let slug = crate::repos::github_repo(state, project).await?;
    let mut names: Vec<String> = vec![];
    // 100 a page, up to 1,000.
    for page in 1..=10 {
        let got = crate::github::get(state, &format!("/repos/{slug}/labels?per_page=100&page={page}")).await.map_err(|e| format!("Couldn't read the labels of {slug}: {e}"))?;
        let got = got.as_array().cloned().unwrap_or_default();
        names.extend(got.iter().filter_map(|l| l["name"].as_str()).map(str::to_string));
        if got.len() < 100 {
            break;
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    Ok(json!({ "repo": slug, "labels": names }))
}

/// `project` as the page and the API name it, once it's a folder in the projects folder.
pub(crate) fn known_project(state: &AppState, project: &str) -> Result<String, ApiError> {
    let name = crate::repos::project_name(project).map_err(bad)?;
    if name.is_empty() {
        return Err(bad("project is required"));
    }
    match crate::repos::project_problem(state, &name) {
        Some(why) => Err(ApiError(axum::http::StatusCode::NOT_FOUND, format!("{why}."))),
        None => Ok(name),
    }
}

#[derive(Deserialize)]
pub struct ProjectQuery {
    project: String,
}

/// `GET /api/project-settings?project=<name>`: the project's settings.
pub async fn get(State(state): State<AppState>, Query(q): Query<ProjectQuery>) -> ApiResult<Value> {
    let project = known_project(&state, &q.project)?;
    Ok(Json(view(&state, &project).await))
}

/// Whether another project that still exists has sccache on. A project whose folder is missing doesn't count, but
/// its saved `on` stays: the folder may only be unmounted for now.
fn sccache_shared(state: &AppState, project: &str) -> Result<bool, String> {
    let others = state.db.projects_with_setting(SCCACHE, &json!("on")).map_err(|e| e.to_string())?;
    Ok(others.iter().any(|p| p.trim() != project.trim() && crate::repos::project_problem(state, p).is_none()))
}

#[derive(Deserialize)]
pub struct Change {
    project: String,
    key: String,
    value: Value,
}

/// `GET /api/project-settings/branches?project=<name>`: the project's branches on GitHub, for its base branch.
pub async fn branches(State(state): State<AppState>, Query(q): Query<ProjectQuery>) -> ApiResult<Value> {
    let project = known_project(&state, &q.project)?;
    Ok(Json(branches_of(&state, &project).await.map_err(bad)?))
}

/// `GET /api/project-settings/labels?project=<name>`: the project's labels on GitHub, for its LoftFlow.
pub async fn labels(State(state): State<AppState>, Query(q): Query<ProjectQuery>) -> ApiResult<Value> {
    let project = known_project(&state, &q.project)?;
    Ok(Json(labels_of(&state, &project).await.map_err(bad)?))
}

/// `GET /api/project-settings/merge-methods?project=<name>`: the merge methods the project's repo allows on GitHub,
/// for its merge method, and the one its PRs merge with.
pub async fn merge_methods(State(state): State<AppState>, Query(q): Query<ProjectQuery>) -> ApiResult<Value> {
    let project = known_project(&state, &q.project)?;
    Ok(Json(merge_methods_in(&state, &project).await.map_err(bad)?))
}

/// `PUT /api/project-settings`: the user changes one setting of a project. Its settings after the change. The CI mode
/// (`ci_mode`) takes one of the page's four ([`CI_MODES`]) and saves the settings it's made of (#800).
pub async fn put(State(state): State<AppState>, Json(c): Json<Change>) -> ApiResult<Value> {
    let project = known_project(&state, &c.project)?;
    if c.key.trim() == CI_MODE {
        save_ci_mode(&state, &project, &c.value).map_err(bad)?;
    } else {
        save(&state, &project, &c.key, &c.value, None).await.map_err(bad)?;
    }
    Ok(Json(view(&state, &project).await))
}

/// The user picks `project`'s CI mode, one of [`CI_MODES`]: saved as the settings it's made of. Loft CI's modes turn
/// it on, say whether GitHub's CI counts per ticket too, and put `ci_mode` per ticket, so no `at the end` stays behind
/// the mode the page shows (#811); GitHub's turn it off.
fn save_ci_mode(state: &AppState, project: &str, mode: &Value) -> Result<(), String> {
    let mode = mode.as_str().map(str::trim).unwrap_or_default();
    let keys: &[(&str, &str)] = match mode {
        MODE_LOFT_CI => &[(LOFT_CI, "on"), (GITHUB_CI_WITH_LOFT_CI, "off"), (CI_MODE, PER_TICKET)],
        MODE_LOFT_CI_AND_GITHUB => &[(LOFT_CI, "on"), (GITHUB_CI_WITH_LOFT_CI, "on"), (CI_MODE, PER_TICKET)],
        PER_TICKET => &[(LOFT_CI, "off"), (CI_MODE, PER_TICKET)],
        AT_THE_END => &[(LOFT_CI, "off"), (CI_MODE, AT_THE_END)],
        _ => {
            let (last, rest) = CI_MODES.split_last().expect("CI modes");
            return Err(format!("CI mode takes {} or {}.", rest.iter().map(|m| quoted(m.0)).collect::<Vec<_>>().join(", "), quoted(last.0)));
        }
    };
    for (key, value) in keys {
        set(state, project, key, &json!(value), None)?;
    }
    Ok(())
}

/// Checks a change against GitHub, saves it, and carries it to what already depends on it: the open PRs' Merge
/// for the merge method.
async fn save(state: &AppState, project: &str, key: &str, value: &Value, by: Option<&Agent>) -> Result<(), String> {
    on_github(state, project, key, value).await?;
    // Turned on: the shared cache starts empty, so nothing built before it is trusted (#757). Not while another
    // project's agents build through it: it's already shared with them, and a reset would break their builds.
    if key.trim() == SCCACHE && value.as_str().is_some_and(|v| v.trim() == "on") && !sccache_on(state, project) {
        if !sccache_shared(state, project)? {
            crate::sccache::reset(state.settings.dir()).await;
        }
    }
    set(state, project, key, value, by)?;
    if key.trim() == MERGE_METHOD {
        crate::prs::merge_method_changed(state, project).await;
    }
    // The CI runs waiting take the new list now; the recipe and the green runs aren't touched.
    if key.trim() == CI_LOCKS {
        crate::loft_ci::locks_changed(state);
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct ProjectBody {
    project: String,
}

/// `POST /api/project-settings/apply-team`: gives the project's agents its team defaults that are set. Its settings,
/// with the agents changed in `applied`.
pub async fn apply_team(State(state): State<AppState>, Json(b): Json<ProjectBody>) -> ApiResult<Value> {
    let project = known_project(&state, &b.project)?;
    let changed = apply_to_team(&state, &project).map_err(bad)?;
    let mut v = view(&state, &project).await;
    v["applied"] = json!(changed.iter().map(|a| json!({ "id": a.id, "name": a.name })).collect::<Vec<_>>());
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct NewReviewer {
    project: String,
    role: String,
}

/// `POST /api/project-settings/reviewer`: asks Loft's own agent `loft` to set up an agent in a reviewer role the
/// project's team has no one in, as the user would in its chat. The agent asked and the message sent.
pub async fn create_reviewer(State(state): State<AppState>, Json(r): Json<NewReviewer>) -> ApiResult<Value> {
    let project = known_project(&state, &r.project)?;
    let role = REVIEWER_ROLES.iter().map(|(k, _)| *k).find(|k| *k == r.role.trim()).ok_or_else(|| bad(format!("`{}` isn't a role that reviews tickets.", r.role.trim())))?;
    let label = crate::planning::role_label(role);
    let agents = state.db.list_agents()?;
    // The group(s) the new agent joins: the ones without the role when it depends on the group, else the project's.
    let lacking: Vec<String> = match crate::delivery::project_role(&agents, &project, role) {
        Ok(Some(a)) => return Err(bad(format!("{project} already has a {label}: {}.", a.name))),
        Err(each) if each.iter().all(|(_, a)| a.is_some()) => return Err(bad(format!("Every group in {project} already has a {label}."))),
        Err(each) => each.into_iter().filter(|(_, a)| a.is_none()).map(|(g, _)| g).collect(),
        Ok(None) => agents.iter().filter(|a| a.project.trim() == project || a.has_project(&project)).map(|a| a.team().to_string()).find(|g| !g.is_empty()).into_iter().collect(),
    };
    let loft = state.db.get_agent(crate::setup::LOFT_ID)?.ok_or_else(|| bad("Loft's own agent `loft` isn't there to set it up."))?;
    let group = match lacking.as_slice() {
        [] => String::new(),
        [g] => format!(" (the {g} group)"),
        gs => format!(" (one for each of the {} groups)", crate::delivery::list_of(gs)),
    };
    let job = match role {
        "code_reviewer" => "do the final review of each Delivery's spec PR",
        "designer" => "review each UI ticket of its Deliveries against the spec mockups",
        _ => "review each ticket of its Deliveries",
    };
    let message = format!("Set up a {label} agent for the {project} project{group}: its team has none yet, and it would {job}. Propose the agent and create the one I approve.");
    crate::agents::enqueue_with(&state, &loft.id, Some(message.clone()), json!({}), "user");
    Ok(Json(json!({ "agent": { "id": loft.id, "name": loft.name }, "message": message })))
}

// ---- the agents' tools ---------------------------------------------------

pub fn mcp_tools() -> Vec<Value> {
    vec![
        json!({
            "name": "project_settings",
            "description": "Read the Project settings of one of your projects: each setting's value, its choices, Loft's default, and who changed it and when.",
            "inputSchema": { "type": "object", "properties": {
                "project": { "type": "string", "description": "The project; your main project when omitted." }
            } }
        }),
        json!({
            "name": "set_project_setting",
            "description": "As a project's Lead: change one of its Project settings, only once the user said yes to that change. Loft records you as who changed it, and when, on the project's settings page. Settings: `ci_mode` is `per_ticket` (each ticket closes only once its CI is green, the default) or `at_the_end` (tickets close on their reviewers, and the CI is checked once the spec PR is ready); it never changes which workflows GitHub runs. `loft_ci` is `on` or `off`: whether Loft runs the project's CI recipe (loft-ci.toml) for each ticket; never changed, it's on when the repo has a recipe on its base branch and off without one. Turned on without a recipe, the next Delivery starts with you proposing it, and tickets wait for GitHub's CI until it applies. You can only turn it `on`, once the user said yes: only the user turns it off. With Loft CI on, `ci_mode` doesn't count: each ticket closes on its reviewers and its CI run, and `github_ci_with_loft_ci` is `off` (GitHub's CI is checked once the spec PR is ready, the default) or `on` (each ticket also waits for its CI on GitHub). Deliveries already under way keep the CI mode and Loft CI they started with. `ci_locks` is a list of names of things two CI runs can't use at once, like `port:5432` or `db:test` (empty by default): CI runs of two projects that list the same name never run together; each name has 1 to 64 characters, letters, numbers and `. _ - : / @ +`, starting with a letter or a number, and a project lists at most 16. Pass the whole list each time. Prefer a service each CI run isolates (a port or a database of its own); propose a CI lock to the user only when that isn't possible, and save it with their yes. A change applies to the CI runs waiting at once, never needs the recipe approved, and keeps the green CI runs. `base_branch` is one of the repo's branches, the one the next spec PRs and standalone tickets start from and merge into, or empty for the repo's default branch on GitHub (the default); only the user changes it, and Deliveries already under way keep theirs. `ticket_reviewers`, the roles that review each ticket, only the user changes. `max_rounds` is how many rounds of changes a ticket, or the final review, gets before the Delivery waits for the user, from 1 to 5 (default 3), counted from the next round on. `ci_grace_minutes` is how many minutes a commit with no check at all waits for one when the repo has workflows before Loft takes it as \"no CI ran\", from 1 to 120 (default 10). `team_model`, `team_effort` and `team_subagent_model` are what new agents of the project start on: a model (`sonnet`, `opus`, `fable`, `haiku`), an effort (`low`, `medium`, `high`, `xhigh`, `max`) and the model their subagents run on, or empty for each agent's own (the default); the agents the team has keep theirs until the user applies them to the team on the settings page. `sccache` is `off` (the default) or `on`: whether the project's agents build Rust through the shared sccache, one cache all agents share. `auto_publish` is `off` (the default) or `on`: whether each new Loft issue of the project becomes a GitHub issue as it's made. `comment_approval` is which comments on the project's GitHub issues go straight to GitHub: `ask` (every one waits for the user's approval, the default), `own` (the user's go straight, agents' wait) or `all`. You can only narrow these three (`sccache` and `auto_publish` to `off`, `comment_approval` toward `ask`): only the user widens them, on the project's settings page. `merge_method` is how Merge on the project's pull request cards merges: `squash` (the default), `merge` or `rebase`, only one the repo allows on GitHub. `design_md` is `on` (the default) or `off`: whether the Designer keeps the project's DESIGN.md and `attach_design` takes it; off, a DESIGN.md already in the repo is still read by UI tickets. Only the user turns it on. As the project's Designer, this is the one setting you change: turn `design_md` `off` when the user says no to the file.",
            "inputSchema": { "type": "object", "properties": {
                "project": { "type": "string", "description": "The project; your main project when omitted." },
                "key": { "type": "string", "description": "The setting, like `ci_mode`." },
                "value": { "type": ["string", "array", "integer"], "items": { "type": "string" }, "description": "Its new value, like `at_the_end`; for `ticket_reviewers`, a list of roles like [\"qa\", \"designer\"]; for `ci_locks`, a list of names like [\"port:5432\"]; for `max_rounds` and `ci_grace_minutes`, a whole number like 4." }
            }, "required": ["key", "value"] }
        }),
    ]
}

/// The project a tool call names, or the caller's main project; one of the caller's projects either way.
pub(crate) fn project_arg(me: &Agent, args: &Value) -> Result<String, String> {
    let project = args["project"].as_str().map(str::trim).filter(|p| !p.is_empty()).unwrap_or(me.project.trim()).to_string();
    if project.is_empty() {
        return Err("project is required: you have no main project.".into());
    }
    if me.project.trim() != project && !me.has_project(&project) {
        return Err(format!("{project} isn't one of your projects."));
    }
    Ok(project)
}

/// The settings as tool text: one line each, with its value, Loft's default, its choices and who last changed it, then
/// the CI mode they make, as the user's settings page shows it.
async fn tool_text(state: &AppState, project: &str) -> String {
    let ci = ci_view(state, project).await;
    let saved = state.db.project_settings(project).unwrap_or_default();
    let lines: Vec<String> = DEFS
        .iter()
        .map(|d| {
            let choices = match d.kind {
                Kind::Branch => "one of the repo's branches, or empty for its default branch on GitHub".to_string(),
                Kind::Choice => d.choices.iter().map(|(v, _, h)| format!("{} ({})", quoted(v), h.trim_end_matches('.'))).collect::<Vec<_>>().join(", "),
                Kind::MergeMethod => format!(
                    "{}, one the repo allows on GitHub",
                    d.choices.iter().map(|(v, _, h)| format!("{} ({})", quoted(v), h.trim_end_matches('.'))).collect::<Vec<_>>().join(", ")
                ),
                Kind::Reviewers => format!(
                    "a list of {}, or an empty one for none; a role with no agent on the team is skipped",
                    REVIEWER_ROLES.iter().map(|(k, h)| format!("`{k}` ({})", h.trim_end_matches('.'))).collect::<Vec<_>>().join(", ")
                ),
                Kind::Number { min, max, unit } => format!("a whole number of {unit} from {min} to {max}"),
                Kind::Locks => format!("a list of up to {MAX_LOCKS} names of 1 to {LOCK_LEN} characters, {LOCK_CHARS}, each starting with a letter or a number, like [\"port:5432\"], or an empty one for none"),
            };
            let changed = saved.get(d.key).map_or(" Never changed.".to_string(), |s| {
                let who = if s.changed_by.is_empty() { "the user".to_string() } else { state.db.get_agent(&s.changed_by).ok().flatten().map_or_else(|| s.changed_by_name.clone(), |a| a.name) };
                format!(" Changed by {who} at {}.", s.changed_at)
            });
            let shown = |v: &str| if d.kind == Kind::Branch && v.is_empty() { "`` (the repo's default branch on GitHub)".to_string() } else { quoted(v) };
            let (value, default) = if d.kind == Kind::Reviewers {
                let list = |l: &[&str]| format!("`[{}]`", l.join(", "));
                (list(&ticket_reviewers(state, project)), list(DEFAULT_REVIEWERS))
            } else if matches!(d.kind, Kind::Number { .. }) {
                (format!("`{}`", number_of(state, project, d.key)), format!("`{}`", d.default))
            } else if d.kind == Kind::Locks {
                let shared = locks_shared(state, project);
                let each: Vec<String> = shared
                    .iter()
                    .map(|(l, with)| if with.is_empty() { format!("`{l}` (no other project lists it)") } else { format!("`{l}` ({} list it too)", crate::delivery::list_of(with)) })
                    .collect();
                (if each.is_empty() { "`[]`".to_string() } else { format!("[{}]", each.join(", ")) }, "`[]`".to_string())
            } else if d.key == LOFT_CI {
                (quoted(if ci["loft_ci"] == true { "on" } else { "off" }), "`on` with a CI recipe on the base branch, `off` without".to_string())
            } else {
                (shown(&value_of(state, project, d.key)), shown(d.default))
            };
            format!("- {} (`{}`): {value}. Loft's default: {default}. Choices: {choices}.{changed}", d.label, d.key)
        })
        .collect();
    let mode = CI_MODES.iter().find(|m| ci["mode"] == m.0).map_or("", |m| m.1);
    let recipe = match ci["has_recipe"].as_bool() {
        Some(true) => "it has a CI recipe on its base branch",
        Some(false) if ci["waiting_for_recipe"] == true => "Loft CI waits for its first CI recipe: the next Delivery starts with the Lead proposing it",
        Some(false) => "it has no CI recipe on its base branch",
        None => "Loft couldn't tell whether it has a CI recipe",
    };
    format!("Project settings of {project}:\n{}\nCI mode, as the user's settings page shows it: {mode}; {recipe}.", lines.join("\n"))
}

/// Handle the Project settings tools. None when `name` isn't one of them.
pub async fn mcp_call(state: &AppState, me: &Agent, name: &str, args: &Value) -> Option<Result<String, String>> {
    match name {
        "project_settings" => Some(match project_arg(me, args) {
            Ok(p) => Ok(tool_text(state, &p).await),
            Err(e) => Err(e),
        }),
        "set_project_setting" => Some(set_tool(state, me, args).await),
        _ => None,
    }
}

/// `set_project_setting`: the project's Lead changes one setting, or its Designer turns DESIGN.md off.
async fn set_tool(state: &AppState, me: &Agent, args: &Value) -> Result<String, String> {
    let project = if me.role == "designer" { designer_change(state, me, args).await? } else { lead_change(state, me, args).await? };
    Ok(format!("Saved, as changed by you now.\n{}", tool_text(state, &project).await))
}

/// The CI mode the user answered in `me`'s grill, saved when its spec is published, with `me` as who changed it:
/// by the Lead, or by another agent only when its running grill on a private repo has the user's answer naming it.
pub async fn grill_ci_mode(state: &AppState, me: &Agent, mode: &str) -> Result<String, String> {
    let project = me.project.trim().to_string();
    if me.role != "lead" && !crate::grill::answered_ci_mode(state, &me.id, &project, mode) {
        return Err(format!("no answer in your grill chose `{mode}`, and only the Lead changes Project settings otherwise."));
    }
    save(state, &project, CI_MODE, &json!(mode), Some(me)).await?;
    Ok(project)
}

/// The project's Designer turns DESIGN.md off, as `set_project_setting` asks: the only setting it changes, and
/// only toward off (the user's no to the file). The project changed.
async fn designer_change(state: &AppState, me: &Agent, args: &Value) -> Result<String, String> {
    let project = project_arg(me, args)?;
    let key = args["key"].as_str().map(str::trim).unwrap_or_default();
    if key != DESIGN_MD {
        return Err(format!("As the Designer, the one Project setting you change is `{DESIGN_MD}`, to `off` when the user says no to the DESIGN.md. Only the project's Lead changes the others."));
    }
    if args["value"].as_str().map(str::trim) != Some("off") {
        return Err(format!("You can only turn {project}'s DESIGN.md `off`: only the user turns it on, on {project}'s Project settings page."));
    }
    save(state, &project, key, &args["value"], Some(me)).await?;
    Ok(project)
}

/// The project's Lead changes one setting, as `set_project_setting` asks (`project`, `key`, `value`): also how
/// publishing a spec saves the CI mode the grill asked. The project changed.
pub async fn lead_change(state: &AppState, me: &Agent, args: &Value) -> Result<String, String> {
    if me.role != "lead" {
        return Err("Only the project's Lead changes its Project settings, once the user said yes.".into());
    }
    let project = project_arg(me, args)?;
    let key = args["key"].as_str().map(str::trim).filter(|k| !k.is_empty()).ok_or("key is required, like `ci_mode`")?;
    // They shape the project's LoftFlow, which decides the checks a change gets before it merges (ADR 0009).
    if key == TICKET_REVIEWERS {
        return Err(format!("Only the user changes who reviews {project}'s tickets, in its LoftFlow on {project}'s Project settings page: ask them."));
    }
    // It names the branch whose CI recipe runs without asking: an agent could make its own branch the base (F4, #1241).
    if key == BASE_BRANCH {
        return Err(format!("Only the user changes {project}'s base branch, on {project}'s Project settings page: ask them."));
    }
    // Off, Loft ignores the recipe that checks every ticket: an agent could make its CI pass by turning it off (#800).
    if key == LOFT_CI && args["value"].as_str().map(str::trim) == Some("off") {
        return Err(format!("Only the user turns {project}'s Loft CI off, in the CI mode on {project}'s Project settings page: ask them. You can only turn it on, once they said yes."));
    }
    if let Some((_, order)) = USER_WIDENS.iter().find(|(k, _)| *k == key) {
        let rank = |v: &str| order.iter().position(|o| *o == v.trim());
        let now = value_of(state, &project, key);
        if args["value"].as_str().and_then(rank).zip(rank(&now)).is_some_and(|(new, now)| new > now) {
            let label = def(key).map_or(key, |d| d.label);
            return Err(format!(
                "Only the user widens {project}'s {label}: it is {} and you can only narrow it. Ask the user to change it on {project}'s Project settings page.",
                quoted(&now)
            ));
        }
    }
    save(state, &project, key, &args["value"], Some(me)).await?;
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_project_with_sccache_on_is_not_another_project_using_it() {
        let st = crate::planning::tests::state();
        let root = st.settings.boot().projects_dir.clone();
        let on = ProjectSetting { value: json!("on"), changed_by: String::new(), changed_by_name: String::new(), changed_at: String::new() };
        for p in ["gone", "here", "me"] {
            st.db.set_project_setting(p, SCCACHE, &on).unwrap();
        }
        std::fs::create_dir_all(root.join("here")).unwrap();
        // "here" exists, so it's shared; "gone" has no folder.
        assert!(sccache_shared(&st, "me").unwrap());
        std::fs::remove_dir_all(root.join("here")).unwrap();
        assert!(!sccache_shared(&st, "me").unwrap(), "only a removed project had it on");
        assert_eq!(st.db.projects_with_setting(SCCACHE, &json!("on")).unwrap().len(), 3, "a missing folder keeps its row: it may be unmounted");
    }

    /// `project`'s `ci_locks` as `GET /api/project-settings` shows it.
    async fn locks_row(st: &AppState, project: &str) -> Value {
        let Json(v) = get(State(st.clone()), Query(ProjectQuery { project: project.into() })).await.unwrap();
        v["settings"].as_array().unwrap().iter().find(|s| s["key"] == CI_LOCKS).unwrap().clone()
    }

    /// The user sets `project`'s CI locks to `value` through `PUT /api/project-settings`.
    async fn put_locks(st: &AppState, project: &str, value: Value) -> Result<Value, ApiError> {
        put(State(st.clone()), Json(Change { project: project.into(), key: CI_LOCKS.into(), value })).await.map(|Json(v)| v)
    }

    fn lead(st: &AppState, project: &str) -> Agent {
        let mut a = crate::tasks::tests::agent(st, "Kiln Lead");
        (a.project, a.role) = (project.into(), "lead".into());
        st.db.save_agent(&a).unwrap();
        a
    }

    #[tokio::test]
    async fn ci_locks_start_as_an_empty_list_and_say_who_changed_them_and_when() {
        let st = crate::planning::tests::state();
        crate::planning::tests::planner_on(&st, "kiln", None);
        let row = locks_row(&st, "kiln").await;
        assert_eq!((&row["kind"], &row["label"], &row["value"], &row["default"], &row["changed"], &row["shared"]), (&json!("locks"), &json!("CI locks"), &json!([]), &json!([]), &Value::Null, &json!([])));
        assert_eq!((&row["max"], &row["max_length"]), (&json!(16), &json!(64)));
        assert!(ci_locks(&st, "kiln").is_empty());

        // The user adds one: saved now, as changed by them.
        put_locks(&st, "kiln", json!(["port:5432"])).await.unwrap();
        let row = locks_row(&st, "kiln").await;
        assert_eq!((&row["value"], &row["changed"]["agent"]), (&json!(["port:5432"]), &Value::Null));
        assert!(row["changed"]["at"].as_str().is_some_and(|at| !at.is_empty()), "{row}");
        // The Lead changes them, once the user said yes: as changed by the Lead.
        let lead = lead(&st, "kiln");
        let out = mcp_call(&st, &lead, "set_project_setting", &json!({ "key": "ci_locks", "value": ["port:5432", "db:test"] })).await.unwrap().unwrap();
        assert!(out.contains("- CI locks (`ci_locks`): [`port:5432` (no other project lists it), `db:test` (no other project lists it)]. Loft's default: `[]`. Choices: a list of up to 16 names of 1 to 64 characters, letters, numbers and . _ - : / @ +, each starting with a letter or a number, like [\"port:5432\"], or an empty one for none. Changed by Kiln Lead at "), "{out}");
        let row = locks_row(&st, "kiln").await;
        assert_eq!((&row["value"], &row["changed"]["agent"]["name"]), (&json!(["port:5432", "db:test"]), &json!("Kiln Lead")));
        assert_eq!(ci_locks(&st, "kiln"), ["port:5432", "db:test"]);
        // An empty list (or an empty name) is none again.
        put_locks(&st, "kiln", json!("")).await.unwrap();
        assert!(ci_locks(&st, "kiln").is_empty());
    }

    #[tokio::test]
    async fn a_ci_lock_has_1_to_64_letters_numbers_and_signs_and_a_project_lists_at_most_16_or_it_is_refused_saying_why() {
        let st = crate::planning::tests::state();
        crate::planning::tests::planner_on(&st, "kiln", None);
        put_locks(&st, "kiln", json!(["db:test"])).await.unwrap();
        let chars = "use letters, numbers and . _ - : / @ +";
        let long = "a".repeat(65);
        let seventeen: Vec<String> = (1..=17).map(|n| format!("lock-{n}")).collect();
        for (bad, why) in [
            (json!(["my port"]), format!("A CI lock can't have a space: {chars}.")),
            (json!(["port\t1"]), format!("A CI lock can't have a space: {chars}.")),
            (json!(["port#1"]), format!("A CI lock can't have `#`: {chars}.")),
            (json!(["pórt"]), format!("A CI lock can't have `ó`: {chars}.")),
            (json!(["-port"]), "A CI lock starts with a letter or a number: `-port` starts with `-`.".to_string()),
            (json!([":5432"]), "A CI lock starts with a letter or a number: `:5432` starts with `:`.".to_string()),
            (json!(["ok", " "]), format!("A CI lock can't be empty: {chars}.")),
            (json!([long]), format!("A CI lock has at most 64 characters: `{long}` has 65.")),
            (json!(["pg", "pg"]), "`pg` is in the list twice.".to_string()),
            (json!(seventeen), "A project lists at most 16 CI locks: this list has 17.".to_string()),
            (json!(5), "CI locks takes a list of names, like [\"port:5432\"], or an empty one for none.".to_string()),
            (json!([5]), "CI locks takes a list of names, like [\"port:5432\"], or an empty one for none.".to_string()),
        ] {
            let e = put_locks(&st, "kiln", bad.clone()).await.unwrap_err();
            assert_eq!((e.0, e.1), (axum::http::StatusCode::BAD_REQUEST, why), "{bad}");
        }
        assert_eq!(ci_locks(&st, "kiln"), ["db:test"], "nothing refused was saved");
        // Every sign it takes, 64 characters, 16 names, each trimmed: taken.
        let max = format!("a{}", "b".repeat(63));
        let ok: Vec<String> = ["Port.1_a-b:c/d@e+f", " x ", &max].into_iter().map(str::to_string).chain((1..=13).map(|n| n.to_string())).collect();
        put_locks(&st, "kiln", json!(ok)).await.unwrap();
        assert_eq!(ci_locks(&st, "kiln").len(), 16);
        assert_eq!(ci_locks(&st, "kiln")[..3], ["Port.1_a-b:c/d@e+f", "x", max.as_str()]);
        // The Lead's tool refuses the same, saying why.
        let lead = lead(&st, "kiln");
        let e = mcp_call(&st, &lead, "set_project_setting", &json!({ "key": "ci_locks", "value": ["my port"] })).await.unwrap().unwrap_err();
        assert_eq!(e, format!("A CI lock can't have a space: {chars}."));
    }

    #[tokio::test]
    async fn each_ci_lock_says_which_other_projects_list_it_too() {
        let st = crate::planning::tests::state();
        for p in ["kiln", "atlas", "forge"] {
            crate::planning::tests::planner_on(&st, p, None);
        }
        put_locks(&st, "kiln", json!(["port:5432", "db:test"])).await.unwrap();
        put_locks(&st, "atlas", json!(["port:5432"])).await.unwrap();
        put_locks(&st, "forge", json!(["port:5432", "redis"])).await.unwrap();
        // A project whose folder is gone doesn't count.
        let gone = ProjectSetting { value: json!(["db:test"]), changed_by: String::new(), changed_by_name: String::new(), changed_at: String::new() };
        st.db.set_project_setting("gone", CI_LOCKS, &gone).unwrap();
        assert_eq!(locks_row(&st, "kiln").await["shared"], json!([{ "name": "port:5432", "projects": ["atlas", "forge"] }, { "name": "db:test", "projects": [] }]));
        assert_eq!(locks_row(&st, "atlas").await["shared"], json!([{ "name": "port:5432", "projects": ["forge", "kiln"] }]));
        let out = mcp_call(&st, &lead(&st, "kiln"), "project_settings", &json!({})).await.unwrap().unwrap();
        assert!(out.contains("- CI locks (`ci_locks`): [`port:5432` (atlas and forge list it too), `db:test` (no other project lists it)]."), "{out}");
    }

    #[tokio::test]
    async fn the_labels_a_loftflow_role_can_take_are_the_repos_on_github() {
        let st = crate::planning::tests::state();
        let fake = crate::github::tests::own_fake(&st);
        crate::planning::tests::planner_on(&st, "lbl", Some("git@github.com:octo/lbl.git"));
        fake.route("GET", "/repos/octo/lbl/labels", 200, json!([{ "name": "ui" }, { "name": "Bug" }, { "name": "backend" }]));
        let Json(v) = labels(State(st.clone()), Query(ProjectQuery { project: "lbl".into() })).await.ok().unwrap();
        assert_eq!(v, json!({ "repo": "octo/lbl", "labels": ["backend", "Bug", "ui"] }));
        fake.route("GET", "/repos/octo/lbl/labels", 404, json!({ "message": "Not Found" }));
        let err = labels(State(st.clone()), Query(ProjectQuery { project: "lbl".into() })).await.unwrap_err();
        assert!(err.1.starts_with("Couldn't read the labels of octo/lbl"), "{}", err.1);
    }
}
