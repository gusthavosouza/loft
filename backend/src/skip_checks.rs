//! A Delivery whose tickets wait for no CI on GitHub spends no GitHub Actions minutes before its PR is ready (#782, #802,
//! ADR 0012): with Loft CI its tickets close on their CI runs, at the end on their reviewers, and GitHub's CI is checked
//! once, on the ready PR. Yet every push to the branch of a draft PR still ran the repo's workflows (`push`, and
//! `pull_request` on the draft), for no one to read. Loft cuts those runs without editing any workflow:
//! - **The mark.** Every commit a Delivery pushes to its branch ends with GitHub's trailer `skip-checks: true`, for which
//!   GitHub starts no `push` or `pull_request` workflow, written as GitHub's docs ask: the last trailer, the trailers
//!   after two empty lines ([`marked`]). It doesn't depend on the agent: every agent run gets two git hooks through its
//!   environment ([`agent_env`], git's config-based hooks, git 2.54 or newer), which run beside the repo's own.
//!   `commit-msg` adds the trailer to a commit made on such a branch, a merge of the base among them, and `pre-push`
//!   refuses a push to one whose last commit doesn't end so (a rebase, a fast-forward, `--no-verify`), saying how to fix
//!   it. Git's cleanup would make the two empty lines one: the environment also includes [`INCLUDES_FILE`], which turns
//!   it off on those branches, and the hook does that cleanup itself. Loft's own commits there through GitHub's API (a
//!   "Start ticket" commit, a DESIGN.md) end so too ([`with_mark`]). `[skip ci]` isn't used: anywhere in a squash's
//!   message, it would skip the base's CI after the merge.
//! - **Which branches.** Those of the Deliveries in work, before their PR is ready, whose CI mode as they started waits
//!   for no CI on GitHub per ticket: Loft CI (not Loft CI and GitHub, which asked for GitHub's runs on every ticket), or
//!   At the end: [`marks`], [`skips_github`]. Loft writes them to a file beside the hooks, which they read ([`follow`],
//!   every minute, and as a Delivery starts).
//! - **The ready commit.** GitHub ran no CI on the branch's commits: as Loft marks the PR ready, it adds an empty commit
//!   without the mark on top of them, through GitHub's API ([`ready_tree`], [`push_ready`]), and follows that commit's
//!   CI. Pushed after the PR is marked ready, so the workflows that skip drafts run on it; pushed first, the PR still a
//!   draft, when a workflow runs on the PR's `ready_for_review` and no other would skip the draft for good
//!   ([`crate::workflows::ready_runs`]): marking it ready then starts that run on the ready commit, one run, where the
//!   other order starts one on the old head that the commit's own run cancels a moment later (#809). Before
//!   marking it, Loft waits a moment for GitHub to take the push into the PR ([`crate::delivery::push_taken`]), and after,
//!   for that run: the checks the push left on the draft aren't the ready PR's CI ([`crate::db::ReadyRuns`]).
//!   The last commit on the branch, it's also what a merge, a squash or a rebase leaves at the end of the base's
//!   message, so the base's CI runs after the merge.
//! - **The safety net.** A workflow run GitHub still starts for such a branch on a push or a pull request (a commit
//!   without the mark: a git older than the hooks, a push from outside Loft) is cancelled once Loft sees it, within a
//!   minute ([`follow`]), unless the PR went ready meanwhile, and never the ready commit's ([`cancel_runs`]).

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::json;

use crate::db::Delivery;
use crate::state::AppState;

/// GitHub's trailer that skips a commit's `push` and `pull_request` workflows.
pub const MARK: &str = "skip-checks: true";

/// The folder of the hooks and the branches they mark, next to the agents' workspaces folder.
const FOLDER: &str = "git-hooks";
/// The hooks' script, in [`FOLDER`].
const SCRIPT_FILE: &str = "skip-checks.sh";
/// The branches the hooks mark, in [`FOLDER`]: a line `<owner>/<repo>\t<branch>` each, the repo in lower case.
const BRANCHES_FILE: &str = "branches";

/// The message of the ready commit ([`push_ready`]).
pub const READY_MESSAGE: &str = "Run the CI on the ready PR\n\nThis Delivery's commits skipped GitHub's workflows until its PR was ready (`skip-checks: true`): this empty commit runs them once, on the ready PR.";

/// Loft's `include.path` for an agent's git, in [`FOLDER`]: an `includeIf "onbranch:<branch>"` of [`VERBATIM_FILE`] for
/// each branch listed in [`BRANCHES_FILE`].
const INCLUDES_FILE: &str = "branches.gitconfig";
/// `commit.cleanup=verbatim`, in [`FOLDER`]: on a marked branch git keeps the message the hook wrote as it is, two empty
/// lines included, where its own cleanup would make them one.
const VERBATIM_FILE: &str = "verbatim.gitconfig";
const VERBATIM: &str = "# Loft's (backend/src/skip_checks.rs): git keeps the two empty lines before `skip-checks: true`.\n[commit]\n\tcleanup = verbatim\n";

/// The hooks, run by `sh` as `skip-checks.sh commit-msg <file>` and `skip-checks.sh pre-push <remote> <url>`, with git's
/// own commands and `sed`, `grep`, `tr` and `awk` (Git Bash has them on Windows).
const SCRIPT: &str = r#"#!/bin/sh
# Loft's git hooks for the branches of Deliveries that skip GitHub's CI on the draft (backend/src/skip_checks.rs). `commit-msg <file>` ends
# the message with the trailer `skip-checks: true` as GitHub asks for it (the last trailer, after two empty lines), so
# GitHub runs no workflow on the commit; `pre-push <remote> <url>` refuses a push whose last commit doesn't end so. Only
# on the branches listed in `branches`, beside this file. Loft writes the files of this folder: a change to them is lost.
list="$(dirname "$0")/branches"
[ -s "$list" ] || exit 0
tab=$(printf '\t')

# The owner/repo of a remote URL or path, in lower case: the last two parts of it.
slug() {
	printf '%s\n' "$1" | tr 'A-Z\\' 'a-z/' | sed -e 's#/*$##' -e 's#\.git$##' -e 's#.*[:/]\([^:/]*/[^:/]*\)$#\1#'
}

listed() {
	grep -qxF "$1$tab$2" "$list"
}

# Whether the message on stdin ends with the mark as GitHub asks: its last trailer `skip-checks: true`, the trailers
# after two empty lines, below a message.
ends_marked() {
	awk '
	{ l[NR] = $0 }
	END {
		n = NR; while (n > 0 && l[n] ~ /^[ \t\r]*$/) n--
		if (n == 0 || tolower(l[n]) !~ /^skip-checks: ?true[ \t\r]*$/) exit 1
		i = n; while (i > 0 && l[i] !~ /^[ \t\r]*$/) i--
		if (i < 2 || l[i - 1] !~ /^[ \t\r]*$/) exit 1
		while (i > 0 && l[i] ~ /^[ \t\r]*$/) i--
		exit (i == 0)
	}'
}

case "$1" in
commit-msg)
	branch=$(git symbolic-ref -q --short HEAD) || exit 0
	remote=$(git config --get "branch.$branch.remote") || remote=origin
	url=$(git config --get "remote.$remote.url") || exit 0
	listed "$(slug "$url")" "$branch" || exit 0
	c=$(git config --get core.commentChar)
	case "$c" in ?) ;; *) c='#' ;; esac
	# Git's own cleanup first, which Loft turns off on this branch so the two empty lines stay (`branches.gitconfig`):
	# what follows a scissors line and the comments at the end go, then spaces and extra blank lines. Then the trailer,
	# and a second empty line before the trailers.
	awk -v c="$c" '
	$0 == c " ------------------------ >8 ------------------------" { exit }
	{ l[++n] = $0 }
	END {
		while (n > 0 && (l[n] ~ /^[ \t\r]*$/ || l[n] == c || index(l[n], c " ") == 1 || index(l[n], c "\t") == 1)) n--
		for (i = 1; i <= n; i++) print l[i]
	}' "$2" | git stripspace |
		git interpret-trailers --where end --if-exists addIfDifferentNeighbor --trailer 'skip-checks: true' |
		awk '
		{ l[NR] = $0; if ($0 == "") b = NR }
		END { for (i = 1; i <= NR; i++) { if (i == b) print ""; print l[i] } }
		' >"$2.loft" && mv "$2.loft" "$2"
	;;
pre-push)
	repo=$(slug "$3")
	refused=0
	while read -r lref lsha rref rsha; do
		case "$rref" in refs/heads/*) ;; *) continue ;; esac
		case "$lsha" in *[!0]*) ;; *) continue ;; esac
		branch=${rref#refs/heads/}
		listed "$repo" "$branch" || continue
		git log -1 --format=%B "$lsha" | ends_marked && continue
		echo "Loft refused this push: $branch is the branch of a Delivery whose commits skip GitHub's workflows until its PR is ready, where every commit ends with the trailer \`skip-checks: true\` so GitHub runs no workflow on it (it runs them once, on the ready PR), and $(git rev-parse --short "$lsha"), the last commit pushed, doesn't (GitHub wants it last, after two empty lines). On $branch, Loft's commit hook adds it: amend that commit if it's your own and not pushed yet (\`git commit --amend --no-edit\`), or add one on top (\`git commit --allow-empty -m 'Skip GitHub CI until the PR is ready'\`), then push again." >&2
		refused=1
	done
	exit $refused
	;;
esac
exit 0
"#;

/// Whether `message` ends with the mark as GitHub's docs ask for it, so GitHub skips the commit's workflows: its last
/// line that isn't blank is the trailer `skip-checks: true` (or `skip-checks:true`), the last of the trailers ending
/// it, and those come after two empty lines, below the message itself. What the push hook checks.
pub fn marked(message: &str) -> bool {
    let blank = |l: &str| l.trim().is_empty();
    let lines: Vec<&str> = message.lines().collect();
    let Some(last) = lines.iter().rposition(|l| !blank(l)) else { return false };
    let l = lines[last].trim_end().to_ascii_lowercase();
    if !l.strip_prefix("skip-checks:").is_some_and(|v| v.strip_prefix(' ').unwrap_or(v) == "true") {
        return false;
    }
    let Some(gap) = lines[..last].iter().rposition(|l| blank(l)) else { return false };
    gap >= 1 && blank(lines[gap - 1]) && lines[..gap].iter().any(|l| !blank(l))
}

/// `message` with the mark at its end, as [`marked`] wants it: for the commits Loft makes itself through GitHub's API
/// on a marked branch, which no hook sees.
pub fn with_mark(message: &str) -> String {
    format!("{}\n\n\n{MARK}", message.trim_end())
}

fn folder(state: &AppState) -> PathBuf {
    let storage = state.cfg.storage_dir.as_path();
    storage.parent().unwrap_or(storage).join(FOLDER)
}

/// Writes the hooks' script, and an empty list of branches when there is none yet.
fn install(state: &AppState) -> std::io::Result<()> {
    let dir = folder(state);
    std::fs::create_dir_all(&dir)?;
    for (file, text) in [(SCRIPT_FILE, SCRIPT), (VERBATIM_FILE, VERBATIM)] {
        let path = dir.join(file);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            write_atomic(&path, text)?;
        }
    }
    let branches = dir.join(BRANCHES_FILE);
    if !branches.exists() {
        write_atomic(&branches, "")?;
    }
    Ok(())
}

/// Writes `path` whole, so a hook never reads half of it. Through a temporary file of its own: named after the whole
/// file name (`branches` and `branches.gitconfig` never share one) and a counter, so two writes never mix.
fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_file_name(format!("{name}.tmp-{}-{n}", std::process::id()));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// `s` in single quotes for `sh`.
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The environment an agent's run gets so that git runs Loft's hooks: `GIT_CONFIG_*` entries for git's config-based
/// hooks, after any Loft's own environment already has. It writes nothing: [`follow`] writes the hooks, on the poller's
/// first tick, and a hook whose script isn't there yet does nothing (the safety net cancels what that lets through).
pub fn agent_env(state: &AppState) -> Vec<(String, String)> {
    let path = |file: &str| {
        let p = folder(state).join(file);
        crate::sys::forward_slashes(&std::path::absolute(&p).unwrap_or(p))
    };
    let script = quoted(&path(SCRIPT_FILE));
    // Git runs it as `sh -c '<command> "$@"'` with the hook's arguments: they go to the last command.
    let command = |event: &str| format!("test ! -f {script} || sh {script} {event}");
    let entries = [
        ("hook.loft-skip-checks.event".to_string(), "commit-msg".to_string()),
        ("hook.loft-skip-checks.command".to_string(), command("commit-msg")),
        ("hook.loft-skip-checks-push.event".to_string(), "pre-push".to_string()),
        ("hook.loft-skip-checks-push.command".to_string(), command("pre-push")),
        // Git keeps the message the hook writes as it is on a marked branch: a missing file is no include.
        ("include.path".to_string(), path(INCLUDES_FILE)),
    ];
    let first: usize = std::env::var("GIT_CONFIG_COUNT").ok().and_then(|n| n.trim().parse().ok()).unwrap_or(0);
    let mut env = vec![("GIT_CONFIG_COUNT".to_string(), (first + entries.len()).to_string())];
    for (i, (key, value)) in entries.into_iter().enumerate() {
        env.push((format!("GIT_CONFIG_KEY_{}", first + i), key));
        env.push((format!("GIT_CONFIG_VALUE_{}", first + i), value));
    }
    env
}

/// How often Loft asks again whether a project has Loft CI, for [`marks`]: a submit asks anyway.
const ASK_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Whether the commits of `d` carry the mark now: a Delivery on GitHub in work whose PR isn't ready yet (the ready PR's
/// CI is GitHub's to run), whose tickets wait for no CI on GitHub ([`starts_marked`]).
pub(crate) async fn marks(state: &AppState, d: &Delivery) -> bool {
    !d.branch.is_empty() && in_work(d) && starts_marked(state, d).await
}

/// A Delivery in work whose PR isn't ready yet.
fn in_work(d: &Delivery) -> bool {
    d.final_ci.is_empty() && crate::delivery::IN_WORK.contains(&d.state.as_str())
}

/// Whether `d`'s commits carry the mark once it's in work, as [`marks`] says: for what Loft commits itself as it starts.
/// By its CI mode as it started (#801), [`skips_github`]: at the end, whatever its recipe (#802); with Loft CI turned
/// on, once it has one, which is what a ticket's CI run says, else what Loft read of the project in the last
/// [`ASK_EVERY`], else asked now. Never with Loft CI turned off (#800) and its tickets waiting for GitHub's CI.
pub(crate) async fn starts_marked(state: &AppState, d: &Delivery) -> bool {
    // Whether a recipe applies changes nothing here: at the end alone is marked, Loft CI and GitHub never is.
    let (at_end, github_too) = (crate::delivery::at_the_end(state, d), crate::delivery::github_too(state, d));
    if d.local || crate::delivery::loft_ci_chosen(state, d) == Some(false) || at_end != github_too {
        return skips_github(state, d, false);
    }
    let loft = crate::delivery::used_loft_ci(d) || {
        let key = d.project.trim().to_string();
        let recent = state.rt.lock().unwrap().loft_ci_asked.get(&key).is_some_and(|at| at.elapsed() < ASK_EVERY);
        match state.ci.known_recipe(&d.project).filter(|_| recent) {
            Some(on) => on,
            None => {
                state.rt.lock().unwrap().loft_ci_asked.insert(key, std::time::Instant::now());
                crate::loft_ci::has_recipe(state, &d.project).await.unwrap_or(false)
            }
        }
    };
    skips_github(state, d, loft)
}

/// Whether `d`'s tickets wait for no CI on GitHub when `loft`, Loft CI checks them (its recipe applies), so its commits
/// carry the mark: by its CI mode as it started (#801). With Loft CI, unless GitHub CI with Loft CI asked for GitHub's
/// runs on every ticket too; without, at the end (#802), unless Loft CI and GitHub is turned on and only waits for its
/// recipe, whose tickets wait for GitHub's CI once it applies. What the workflows card goes by too.
pub(crate) fn skips_github(state: &AppState, d: &Delivery, loft: bool) -> bool {
    if d.local {
        return false;
    }
    let chosen = crate::delivery::loft_ci_chosen(state, d);
    if (loft || chosen == Some(true)) && crate::delivery::github_too(state, d) {
        return false;
    }
    loft || crate::delivery::at_the_end(state, d)
}

/// Writes the branches to mark, those of the Deliveries [`marks`] says, and cancels the workflow runs GitHub started
/// for them all the same. On every tick of the Delivery poller, and as a Delivery starts: one at a time, so a list
/// read before another start is never written after it.
pub(crate) async fn follow(state: &AppState) {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let mut marking = vec![];
    for s in crate::delivery::IN_WORK {
        for d in state.db.deliveries_in_state(s).unwrap_or_default() {
            if marks(state, &d).await {
                marking.push(d);
            }
        }
    }
    let lines: BTreeSet<String> = marking.iter().map(|d| format!("{}\t{}\n", d.repo.to_lowercase(), d.branch)).collect();
    if let Err(e) = write_branches(state, &lines.into_iter().collect::<String>()) {
        tracing::warn!("couldn't write the branches whose commits Loft marks: {e}");
    }
    for d in marking {
        if let Err(e) = cancel_runs(state, &d).await {
            tracing::warn!("delivery {}#{}: couldn't cancel the workflow runs of its branch: {e}", d.repo, d.spec);
        }
    }
}

/// [`follow`] in the background, as a Delivery starts: its Dev's first commit is marked without waiting for the tick.
pub(crate) fn follow_soon(state: &AppState) {
    if let Ok(rt) = tokio::runtime::Handle::try_current() {
        let state = state.clone();
        rt.spawn(async move { follow(&state).await });
    }
}

/// Writes `text`, the lines of [`BRANCHES_FILE`], and the [`INCLUDES_FILE`] of its branches.
fn write_branches(state: &AppState, text: &str) -> std::io::Result<()> {
    install(state)?;
    let names: BTreeSet<&str> = text.lines().filter_map(|l| l.split_once('\t')).map(|(_, b)| b).collect();
    let includes: String = names.iter().map(|b| format!("[includeIf \"onbranch:{}\"]\n\tpath = {VERBATIM_FILE}\n", b.replace('\\', "\\\\").replace('"', "\\\""))).collect();
    // The includes first: a branch is listed once git keeps its two empty lines.
    for (file, text) in [(INCLUDES_FILE, includes.as_str()), (BRANCHES_FILE, text)] {
        let path = folder(state).join(file);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            write_atomic(&path, text)?;
        }
    }
    Ok(())
}

/// The events a commit pushed to the branch starts workflows for, which the mark skips.
const MARKED_EVENTS: [&str; 2] = ["push", "pull_request"];

/// Cancels each workflow run of `d`'s branch not finished yet that a push or a pull request started: a commit without
/// the mark reached GitHub. Never the ready commit's ([`push_ready`]), nor any once the PR is ready: `d` is read again
/// before each, as the PR may have gone ready since. The ready commit is recorded before it's pushed, so a run of it
/// GitHub listed is one the Delivery read after the list knows of. Nor a run of a ticket's last commit while it waits
/// for its CI on GitHub: its route was set at its submit, before Loft CI came to the project (or GitHub CI with Loft CI
/// went off), and cancelled, that CI would read as GitHub's failure, run again and cancelled again.
pub(crate) async fn cancel_runs(state: &AppState, d: &Delivery) -> Result<(), String> {
    let path = format!("/repos/{}/actions/runs?branch={}&per_page=50", d.repo, crate::workflows::encode(&d.branch));
    let v = crate::github::get(state, &path).await.map_err(|e| e.to_string())?;
    for r in v["workflow_runs"].as_array().into_iter().flatten() {
        let Some(id) = r["id"].as_i64() else { continue };
        let leaked = r["status"] != "completed" && MARKED_EVENTS.iter().any(|e| r["event"] == *e) && r["head_branch"].as_str().is_none_or(|b| b == d.branch);
        if !leaked {
            continue;
        }
        let Some(now) = state.db.get_delivery(&d.repo, d.spec).ok().flatten() else { return Ok(()) };
        if !in_work(&now) {
            return Ok(());
        }
        if !now.final_ci_fix.is_empty() && r["head_sha"] == now.final_ci_fix.as_str() {
            continue;
        }
        if now.tickets.iter().any(|t| crate::delivery::waits_for_ci(t) && t.commits.last().is_some_and(|c| c.len() >= 7 && r["head_sha"].as_str().is_some_and(|h| h.starts_with(c.as_str())))) {
            continue;
        }
        let sha = r["head_sha"].as_str().unwrap_or_default();
        match crate::github::request(state, reqwest::Method::POST, &format!("/repos/{}/actions/runs/{id}/cancel", d.repo), None).await {
            Ok(_) => tracing::info!(
                "delivery {}#{}: cancelled workflow run {id} ({}) of `{}`: its commits skip GitHub's workflows until the PR is ready",
                d.repo,
                d.spec,
                r["name"].as_str().unwrap_or("?"),
                sha.get(..7).unwrap_or(sha),
            ),
            // One that finished meanwhile can't be cancelled (409): nothing to do.
            Err(e) => tracing::warn!("delivery {}#{}: couldn't cancel workflow run {id}: {e}", d.repo, d.spec),
        }
    }
    Ok(())
}

/// As `d`'s PR goes ready: whether it wants an empty commit without the mark on top of `head`, its newest commit, so
/// that GitHub's CI runs once, on the ready PR, and the tree that commit has, `head`'s. Wanted when `d`'s commits carry
/// the mark now ([`starts_marked`]), whatever `head`'s message (one without the mark had its runs cancelled by the safety
/// net all the same), and whenever `head`'s message ends with the mark, however it came to (Loft CI came or GitHub CI
/// with Loft CI went after it, a Delivery from before): GitHub would run nothing on the ready PR. None when not wanted.
pub(crate) async fn ready_tree(state: &AppState, d: &Delivery, head: &str) -> Result<Option<String>, String> {
    let repo = d.repo.as_str();
    let wanted = starts_marked(state, d).await;
    let c = match crate::github::get(state, &format!("/repos/{repo}/git/commits/{head}")).await {
        Ok(c) => c,
        // A head GitHub doesn't know has no message to end with the mark.
        Err(e) if !wanted && crate::github::is_gone(&e) => return Ok(None),
        Err(e) => return Err(format!("GitHub didn't give its newest commit `{}`: {e}", short(head))),
    };
    if !wanted && !c["message"].as_str().is_some_and(marked) {
        return Ok(None);
    }
    c["tree"]["sha"].as_str().map(|t| Some(t.to_string())).ok_or_else(|| format!("GitHub gave its newest commit `{}` no tree", short(head)))
}

/// The ready commit ([`ready_tree`]): an empty commit with `tree` on top of `head`, pushed to `branch` through GitHub's
/// API. `record` keeps its SHA on the Delivery before it's pushed, so the safety net leaves its runs alone, the PR still
/// a draft or not ([`cancel_runs`]). Its SHA.
pub(crate) async fn push_ready(state: &AppState, d: &Delivery, branch: &str, head: &str, tree: &str, record: impl FnOnce(&str)) -> Result<String, String> {
    let repo = d.repo.as_str();
    let body = json!({ "message": READY_MESSAGE, "tree": tree, "parents": [head] });
    let made = crate::github::request(state, reqwest::Method::POST, &format!("/repos/{repo}/git/commits"), Some(body)).await.map_err(|e| format!("GitHub refused to make it: {e}"))?;
    let sha = made["sha"].as_str().ok_or("GitHub gave it no SHA")?.to_string();
    record(&sha);
    let path = format!("/repos/{repo}/git/refs/heads/{}", crate::workflows::encode(branch));
    crate::github::request(state, reqwest::Method::PATCH, &path, Some(json!({ "sha": sha, "force": false }))).await.map_err(|e| format!("GitHub refused to push it to {branch}: {e}"))?;
    Ok(sha)
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::Path;

    /// A workflow run as GitHub lists it.
    pub(crate) fn run(id: i64, status: &str, event: &str, branch: &str, sha: &str) -> Value {
        json!({ "id": id, "name": "CI", "status": status, "event": event, "head_branch": branch, "head_sha": sha })
    }

    /// The branches the hooks mark now, as their file lists them.
    pub(crate) fn branches(st: &AppState) -> String {
        std::fs::read_to_string(folder(st).join(BRANCHES_FILE)).unwrap_or_default()
    }

    /// Commits `file` changed, with the hooks of `env`.
    pub(crate) fn commit_file(dir: &Path, env: &[(String, String)], file: &str, msg: &str) {
        std::fs::write(dir.join(file), msg).unwrap();
        git(dir, env, &["add", file]).unwrap();
        git(dir, env, &["commit", "-q", "-m", msg]).unwrap();
    }

    #[test]
    fn a_message_is_marked_when_its_last_line_is_the_trailer() {
        // As GitHub's docs ask: the last trailer, the trailers after two empty lines.
        assert!(marked("Fix\n\nRefs #1\n\n\nskip-checks: true\n"));
        assert!(marked("Fix\n\n\nCo-Authored-By: A <a@a>\nskip-checks:true"));
        assert!(marked("Fix\n\n\n\nSkip-Checks: True  \n\n"));
        assert!(!marked("Fix\n\nRefs #1\n\nskip-checks: true"), "one empty line");
        assert!(!marked("Fix\nskip-checks: true"), "no empty line");
        assert!(!marked("skip-checks: true") && !marked("\n\n\nskip-checks: true"), "no message");
        assert!(!marked("Fix\n\n\nskip-checks: true\n\nCo-Authored-By: A <a@a>"), "not at the end");
        assert!(!marked("Fix [skip ci]"));
        assert!(!marked("skip-checks:  true"));
        assert!(!marked("skip-checks: false"));
        assert!(!marked(""));
        assert!(!marked(READY_MESSAGE));
        assert_eq!(with_mark("Start ticket #5\n"), "Start ticket #5\n\n\nskip-checks: true");
        assert!(marked(&with_mark("Start ticket #5")));
    }

    /// Git in `dir` with the hooks an agent's run gets from `env`, as the agent's user `t`: its output, or Err with
    /// what it said when it failed.
    pub(crate) fn git(dir: &Path, env: &[(String, String)], args: &[&str]) -> Result<String, String> {
        let mut cmd = crate::sys::command("git");
        cmd.arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
    }

    /// The whole message of commit `rev` in `dir`.
    pub(crate) fn message(dir: &Path, rev: &str) -> String {
        git(dir, &[], &["log", "-1", "--format=%B", rev]).unwrap()
    }

    /// A bare repo `octo/<name>.git` with `main` holding one commit, and an agent's clone of it on `branch`, made from
    /// `main`: the clone, and a second clone to push the base from.
    pub(crate) fn clones(name: &str, branch: &str) -> (PathBuf, PathBuf) {
        let base = crate::testdir::for_this_test("skip-checks");
        let origin = base.join("octo").join(format!("{name}.git"));
        std::fs::create_dir_all(&origin).unwrap();
        git(&origin, &[], &["init", "-q", "--bare", "-b", "main"]).unwrap();
        let other = base.join("other");
        git(&base, &[], &["clone", "-q", origin.to_str().unwrap(), other.to_str().unwrap()]).unwrap();
        git(&other, &[], &["symbolic-ref", "HEAD", "refs/heads/main"]).unwrap();
        git(&other, &[], &["commit", "-q", "--allow-empty", "-m", "Start"]).unwrap();
        git(&other, &[], &["push", "-q", "origin", "main"]).unwrap();
        let work = base.join("work");
        git(&base, &[], &["clone", "-q", origin.to_str().unwrap(), work.to_str().unwrap()]).unwrap();
        git(&work, &[], &["switch", "-q", "-c", branch, "origin/main"]).unwrap();
        (work, other)
    }

    #[tokio::test]
    async fn the_hooks_mark_commits_only_on_a_listed_branch_and_refuse_a_push_of_one_without_the_mark() {
        let st = crate::planning::tests::state();
        let env = agent_env(&st);
        let first: usize = std::env::var("GIT_CONFIG_COUNT").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        assert_eq!(env.iter().find(|(k, _)| k == "GIT_CONFIG_COUNT").map(|(_, v)| v.clone()), Some((first + 5).to_string()));
        let (work, _) = clones("hooked", "spec/7-x");
        // Before Loft wrote the hooks, they do nothing.
        assert!(!folder(&st).join(SCRIPT_FILE).exists());
        git(&work, &env, &["commit", "-q", "--allow-empty", "-m", "Early"]).unwrap();
        assert_eq!(message(&work, "HEAD"), "Early");
        write_branches(&st, "octo/hooked\tspec/7-x\n").unwrap();

        // On the listed branch: marked as GitHub asks, the last of the trailers it had, after two empty lines that git
        // keeps there. Git's own cleanup still happens first: trailing spaces, extra blank lines.
        git(&work, &env, &["commit", "-q", "--allow-empty", "-m", "Build #8  \n\n\n\nRefs #8\n\nCo-Authored-By: A <a@a>\n\n"]).unwrap();
        let built = "Build #8\n\nRefs #8\n\n\nCo-Authored-By: A <a@a>\nskip-checks: true";
        assert_eq!(message(&work, "HEAD"), built);
        assert!(marked(built));
        // An amend keeps one mark, at the end; a subject that looks like a trailer is no trailer.
        git(&work, &env, &["commit", "-q", "--amend", "--no-edit", "--allow-empty"]).unwrap();
        assert_eq!(message(&work, "HEAD"), built);
        git(&work, &env, &["commit", "-q", "--allow-empty", "-m", "fix: the total"]).unwrap();
        assert_eq!(message(&work, "HEAD"), "fix: the total\n\n\nskip-checks: true");
        // An editor's message: its comments go, as git's cleanup would have done.
        let editor = work.join("editor.sh");
        std::fs::write(&editor, "printf 'Edited\\n\\n# Please enter the commit message.\\n#\\tnew file: x\\n' > \"$1.new\" && cat \"$1\" >> \"$1.new\" && mv \"$1.new\" \"$1\"\n").unwrap();
        let mut editing = env.clone();
        editing.push(("GIT_EDITOR".into(), format!("sh '{}'", crate::sys::forward_slashes(&editor))));
        git(&work, &editing, &["commit", "-q", "--allow-empty"]).unwrap();
        assert_eq!(message(&work, "HEAD"), "Edited\n\n\nskip-checks: true");
        git(&work, &env, &["push", "-q", "-u", "origin", "spec/7-x"]).unwrap();

        // `--no-verify` skips the commit hook: the push hook refuses that commit, saying how to add the mark. So it does
        // for a mark not as GitHub asks for it.
        git(&work, &env, &["commit", "-q", "--no-verify", "--allow-empty", "-m", "Unmarked"]).unwrap();
        let refused = git(&work, &env, &["push", "-q", "origin", "spec/7-x"]).unwrap_err();
        assert!(refused.contains("Loft refused this push: spec/7-x is the branch of a Delivery whose commits skip GitHub's workflows until its PR is ready") && !refused.contains("Loft CI") && refused.contains("(`git commit --amend --no-edit`)"), "{refused}");
        git(&work, &env, &["commit", "-q", "--amend", "--no-edit", "--allow-empty", "--no-verify", "--trailer", MARK]).unwrap();
        assert_eq!(message(&work, "HEAD"), "Unmarked\n\nskip-checks: true");
        assert!(git(&work, &env, &["push", "-q", "origin", "spec/7-x"]).unwrap_err().contains("Loft refused this push"));
        // As the refusal says: amended on the branch, Loft's hook ends it as GitHub asks.
        git(&work, &env, &["commit", "-q", "--amend", "--no-edit", "--allow-empty"]).unwrap();
        assert_eq!(message(&work, "HEAD"), "Unmarked\n\n\nskip-checks: true");
        git(&work, &env, &["push", "-q", "origin", "spec/7-x"]).unwrap();

        // Another branch, another repo's branch of the same name, or none listed: nothing is marked or refused.
        git(&work, &env, &["switch", "-q", "-c", "spec/9-y"]).unwrap();
        git(&work, &env, &["commit", "-q", "--allow-empty", "-m", "Elsewhere\n\n\nAs git cleans it"]).unwrap();
        assert_eq!(message(&work, "HEAD"), "Elsewhere\n\nAs git cleans it");
        git(&work, &env, &["push", "-q", "origin", "spec/9-y"]).unwrap();
        write_branches(&st, "octo/other\tspec/7-x\n").unwrap();
        git(&work, &env, &["switch", "-q", "spec/7-x"]).unwrap();
        git(&work, &env, &["commit", "-q", "--allow-empty", "-m", "Not listed"]).unwrap();
        assert_eq!(message(&work, "HEAD"), "Not listed");
        git(&work, &env, &["push", "-q", "origin", "spec/7-x"]).unwrap();
    }

    #[test]
    fn writes_of_the_branches_and_of_their_includes_at_once_never_mix() {
        let dir = crate::testdir::for_this_test("skip-checks-writes");
        std::fs::create_dir_all(&dir).unwrap();
        let writers: Vec<_> = (0..8)
            .map(|i| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    let file = if i % 2 == 0 { BRANCHES_FILE } else { INCLUDES_FILE };
                    for _ in 0..200 {
                        write_atomic(&dir.join(file), &format!("{file}\n")).unwrap();
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        for file in [BRANCHES_FILE, INCLUDES_FILE] {
            assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), format!("{file}\n"));
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "no temporary file left");
    }

    #[test]
    fn the_hooks_come_after_the_git_config_loft_itself_was_given() {
        let st = crate::planning::tests::state();
        let env = agent_env(&st);
        let keys: Vec<&str> = env.iter().filter(|(k, _)| k.starts_with("GIT_CONFIG_KEY_")).map(|(k, _)| k.as_str()).collect();
        let first: usize = std::env::var("GIT_CONFIG_COUNT").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        assert_eq!(keys, (first..first + 5).map(|i| format!("GIT_CONFIG_KEY_{i}")).collect::<Vec<_>>());
        let include = &env.iter().find(|(_, v)| v == "include.path").map(|(k, _)| k.replace("KEY", "VALUE")).unwrap();
        let include = &env.iter().find(|(k, _)| k == include).unwrap().1;
        assert!(include.ends_with(&format!("{FOLDER}/{INCLUDES_FILE}")) && !include.contains('\\'), "{include}");
        let command = &env.iter().find(|(_, v)| v.ends_with(" commit-msg")).unwrap().1;
        assert!(command.starts_with("test ! -f '") && command.ends_with(&format!("{SCRIPT_FILE}' commit-msg")) && !command.contains('\\'), "{command}");
    }

    /// The base's push after a merge of a Delivery's branch, by each of GitHub's merge methods: the message GitHub writes
    /// for it ends with the last commit's, the ready commit's, so it carries no mark and the base's CI runs.
    #[test]
    fn after_a_merge_a_squash_or_a_rebase_the_bases_push_carries_no_mark() {
        let st = crate::planning::tests::state();
        let env = agent_env(&st);
        let (work, other) = clones("merged", "spec/40-rounds");
        write_branches(&st, "octo/merged\tspec/40-rounds\n").unwrap();
        commit_file(&work, &env, "a.txt", "Build #41\n\nRefs #41");
        commit_file(&work, &env, "b.txt", "Build #42\n\nRefs #42");
        // The ready commit, as GitHub's API makes it: no hook runs.
        git(&work, &[], &["commit", "-q", "--allow-empty", "-m", READY_MESSAGE]).unwrap();
        let commits: Vec<String> = git(&work, &[], &["rev-list", "--reverse", "origin/main..HEAD"]).unwrap().lines().map(String::from).collect();
        let messages: Vec<String> = commits.iter().map(|c| message(&work, c)).collect();
        assert_eq!(messages.iter().map(|m| marked(m)).collect::<Vec<_>>(), [true, true, false]);
        // The base moved on meanwhile.
        commit_file(&other, &[], "c.txt", "Elsewhere on main");
        git(&other, &[], &["push", "-q", "origin", "main"]).unwrap();
        git(&work, &[], &["fetch", "-q", "origin"]).unwrap();
        let merge = |how: &str| -> String {
            git(&work, &[], &["switch", "-q", "-C", &format!("main-{how}"), "origin/main"]).unwrap();
            match how {
                // "Merge pull request #500 from octo/spec/40-rounds", then the PR's title.
                "merge" => git(&work, &[], &["merge", "-q", "--no-ff", "spec/40-rounds", "-m", "Merge pull request #500 from octo/spec/40-rounds\n\nLoft CI rounds"]).unwrap(),
                // The PR's title, then each commit's message as a list item, oldest first.
                "squash" => {
                    git(&work, &[], &["merge", "-q", "--squash", "spec/40-rounds"]).unwrap();
                    let list: Vec<String> = messages.iter().map(|m| format!("* {m}")).collect();
                    // GitHub writes it as it is: no cleanup.
                    git(&work, &[], &["commit", "-q", "--cleanup=verbatim", "-m", &format!("Loft CI rounds (#500)\n\n{}", list.join("\n\n"))]).unwrap()
                }
                // Each commit again, on the base: the push's last one is the ready commit.
                _ => {
                    git(&work, &[], &["switch", "-q", "-C", "rebased", "spec/40-rounds"]).unwrap();
                    git(&work, &[], &["rebase", "-q", "origin/main"]).unwrap();
                    git(&work, &[], &["switch", "-q", "-C", &format!("main-{how}"), "rebased"]).unwrap()
                }
            };
            message(&work, "HEAD")
        };
        for how in ["merge", "squash", "rebase"] {
            let m = merge(how);
            assert!(!marked(&m), "{how}: {m}");
        }
        assert!(merge("squash").starts_with("Loft CI rounds (#500)\n\n* Build #41\n\nRefs #41\n\n\nskip-checks: true\n\n"));
        assert_eq!(merge("rebase"), READY_MESSAGE);
    }
}
