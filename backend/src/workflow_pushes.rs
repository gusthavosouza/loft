//! Pushes that change GitHub Actions workflows, on any branch (#708). A workflow or action pushed to a branch of the
//! repo runs with the repo's secrets, with or without a PR, and a head replaced before the PR poll reads it still ran.
//! So every push an agent makes from its clone is checked once: Loft reads the clones' reflogs as text (each push is
//! an `update by push` line on the remote-tracking ref; no git is run in agents' repos), compares the pushed commit
//! with the default branch on GitHub, and keeps the result. One that changed `.github/workflows/` or
//! `.github/actions/` goes to Needs you with its commit and the Actions run, until the user dismisses it.

use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::state::AppState;

/// Pushes older than this aren't checked, and those that changed no workflow are forgotten after it.
const WINDOW_DAYS: i64 = 2;

/// A push read from a clone's reflog.
#[derive(Debug, PartialEq)]
struct Push {
    repo: String,
    branch: String,
    sha: String,
    at: DateTime<Utc>,
    /// The branch it's compared with: the clone's `origin/HEAD`, else `main`.
    base: String,
}

/// What was found for a checked push.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Checked {
    pub branch: String,
    pub at: String,
    /// [`crate::prs::workflows_key`] of what it changes against the default branch; empty when it changes none.
    pub key: String,
    /// The workflow and action files it changes.
    pub files: Vec<String>,
    /// The Actions run of the pushed commit that ran a changed workflow (else its first run), once GitHub lists one.
    pub run_url: String,
}

/// A flagged push, for Needs you.
pub(crate) struct Flagged {
    pub repo: String,
    pub sha: String,
    pub checked: Checked,
}

/// The pushes in `clone`'s reflogs of `origin`'s branches since `since`.
fn pushes_of(clone: &Path, repo: &str, since: DateTime<Utc>) -> Vec<Push> {
    let git = clone.join(".git");
    let base = std::fs::read_to_string(git.join("refs/remotes/origin/HEAD"))
        .ok()
        .and_then(|s| s.trim().strip_prefix("ref: refs/remotes/origin/").map(str::to_string))
        .unwrap_or_else(|| "main".into());
    let root = git.join("logs/refs/remotes/origin");
    let mut out = vec![];
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for p in rd.filter_map(|e| e.ok()).map(|e| e.path()) {
            if p.is_dir() {
                dirs.push(p);
                continue;
            }
            let Some(branch) = p.strip_prefix(&root).ok().map(|b| b.to_string_lossy().replace('\\', "/")) else { continue };
            let Ok(log) = std::fs::read_to_string(&p) else { continue };
            for line in log.lines() {
                // `<old> <new> <name> <email> <seconds> <zone>\tupdate by push`
                let Some((who, "update by push")) = line.split_once('\t') else { continue };
                let words: Vec<&str> = who.split(' ').collect();
                let (Some(sha), Some(secs)) = (words.get(1), words.len().checked_sub(2).and_then(|i| words[i].parse::<i64>().ok())) else { continue };
                let at = DateTime::from_timestamp(secs, 0).unwrap_or_default();
                if sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()) && *sha != "0".repeat(40) && at >= since {
                    out.push(Push { repo: repo.to_string(), branch: branch.clone(), sha: sha.to_string(), at, base: base.clone() });
                }
            }
        }
    }
    out
}

/// Checks the agents' new pushes, and looks for the Actions run of flagged ones that have none yet. One GitHub
/// compare per new push; nothing is read again for a push already checked.
pub async fn check(state: &AppState) {
    if crate::github::token(state).is_none() {
        return;
    }
    let since = Utc::now() - Duration::days(WINDOW_DAYS);
    let _ = state.db.forget_plain_pushes(&since.to_rfc3339());
    // Reading the workspaces' files is done off the async workers.
    let root = state.cfg.storage_dir.clone();
    let pushes = tokio::task::spawn_blocking(move || crate::github_inbox::workspace_clones(&root).into_iter().flat_map(|(clone, repo)| pushes_of(&clone, &repo, since)).collect::<Vec<_>>())
        .await
        .unwrap_or_default();
    for p in pushes {
        if state.db.has_workflow_push(&p.repo, &p.sha).unwrap_or(true) {
            continue;
        }
        let files = match crate::github::get(state, &format!("/repos/{}/compare/{}...{}", p.repo, p.base, p.sha)).await {
            Ok(v) => v["files"].as_array().cloned().unwrap_or_default(),
            // Tried again on the next poll.
            Err(e) => {
                tracing::warn!("compare {}@{}: {e}", p.repo, p.sha);
                continue;
            }
        };
        let key = crate::prs::workflows_key(&files).unwrap_or_default();
        let ci = |n: &str| n.starts_with(".github/workflows/") || n.starts_with(".github/actions/");
        let files = files.iter().flat_map(|f| [&f["filename"], &f["previous_filename"]]).filter_map(Value::as_str).filter(|n| ci(n)).map(String::from).collect();
        let c = Checked { branch: p.branch, at: p.at.to_rfc3339(), key, files, run_url: String::new() };
        save(state, &p.repo, &p.sha, &c);
    }
    // The run shows up once GitHub queued it: looked for on each poll while the push is recent.
    for f in flagged(state).into_iter().filter(|f| f.checked.run_url.is_empty() && f.checked.at >= since.to_rfc3339()) {
        if let Ok(v) = crate::github::get(state, &format!("/repos/{}/actions/runs?head_sha={}&per_page=30", f.repo, f.sha)).await {
            let runs = v["workflow_runs"].as_array().cloned().unwrap_or_default();
            let used = runs.iter().find(|r| r["path"].as_str().is_some_and(|p| f.checked.files.iter().any(|x| x == p))).or(runs.first());
            if let Some(url) = used.and_then(|r| r["html_url"].as_str()) {
                save(state, &f.repo, &f.sha, &Checked { run_url: url.to_string(), ..f.checked });
            }
        }
    }
}

fn save(state: &AppState, repo: &str, sha: &str, c: &Checked) {
    if let Ok(data) = serde_json::to_string(c) {
        let _ = state.db.save_workflow_push(repo, sha, &c.at, &data);
    }
}

/// The pushes that changed workflows, one per repo and change (the latest push of it).
pub(crate) fn flagged(state: &AppState) -> Vec<Flagged> {
    let mut out: Vec<Flagged> = vec![];
    for (repo, sha, data) in state.db.workflow_pushes().unwrap_or_default() {
        let Ok(checked) = serde_json::from_str::<Checked>(&data) else { continue };
        if checked.key.is_empty() {
            continue;
        }
        out.retain(|f| !(f.repo == repo && f.checked.key == checked.key));
        out.push(Flagged { repo, sha, checked });
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::github::tests::{own_fake, state_with_token};
    use serde_json::json;

    /// An agent's clone of `repo` in its workspace, with these reflog lines on `origin/<branch>`.
    pub(crate) fn clone_with(st: &AppState, name: &str, repo: &str, logs: &[(&str, &str)]) -> std::path::PathBuf {
        let clone = st.cfg.storage_dir.join("agent-1").join(name);
        let git = clone.join(".git");
        std::fs::create_dir_all(git.join("refs/remotes/origin")).unwrap();
        std::fs::write(git.join("config"), format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:{repo}.git\n")).unwrap();
        std::fs::write(git.join("refs/remotes/origin/HEAD"), "ref: refs/remotes/origin/develop\n").unwrap();
        for (branch, text) in logs {
            let p = git.join("logs/refs/remotes/origin").join(branch);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        clone
    }

    /// A reflog line for a push of `sha` `ago` minutes ago.
    pub(crate) fn pushed(old: &str, sha: &str, ago: i64) -> String {
        format!("{old} {sha} Dev <dev@example.com> {} +0000\tupdate by push\n", (Utc::now() - Duration::minutes(ago)).timestamp())
    }

    fn sha(c: char) -> String {
        c.to_string().repeat(40)
    }

    #[test]
    fn pushes_are_read_from_the_reflogs_of_the_remote_branches() {
        let st = crate::tasks::tests::state();
        let zero = "0".repeat(40);
        let log = format!(
            "{}{}{}{}",
            pushed(&zero, &sha('a'), 10),
            format_args!("{} {} Dev <d@e> {} +0000\tfetch: fast-forward\n", sha('a'), sha('b'), Utc::now().timestamp()),
            pushed(&sha('b'), &sha('c'), 5),
            pushed(&sha('c'), &zero, 1),
        );
        let old = pushed(&zero, &sha('d'), 60 * 24 * 3);
        let clone = clone_with(&st, "web", "octo/web", &[("feat/x", &log), ("old", &old)]);
        let got: Vec<(String, String, String)> = pushes_of(&clone, "octo/web", Utc::now() - Duration::days(WINDOW_DAYS)).into_iter().map(|p| (p.branch, p.sha, p.base)).collect();
        assert_eq!(got, [("feat/x".to_string(), sha('a'), "develop".to_string()), ("feat/x".to_string(), sha('c'), "develop".to_string())], "pushes only, not fetches or deletes, and not older than the window");
    }

    /// #708: a push to a branch with no PR that changes a workflow, and a head replaced since, are both flagged in
    /// Needs you with the commit and the Actions run that used the changed workflow; kept across a restart (in the
    /// database) and checked once.
    #[tokio::test]
    async fn a_push_changing_a_workflow_is_flagged_with_its_commit_and_run() {
        let st = state_with_token();
        let fake = own_fake(&st);
        let (bad, fixed, plain) = (sha('a'), sha('b'), sha('c'));
        let log = format!("{}{}", pushed(&"0".repeat(40), &bad, 20), pushed(&bad, &fixed, 10));
        clone_with(&st, "web", "octo/web", &[("feat/x", &log), ("docs", &pushed(&"0".repeat(40), &plain, 5))]);
        let ci = json!({ "filename": ".github/workflows/ci.yml", "status": "modified", "sha": "blob1" });
        fake.route("GET", &format!("/repos/octo/web/compare/develop...{bad}"), 200, json!({ "files": [{ "filename": "src/a.rs" }, ci] }));
        // Replaced by a head that reverts the workflow: the first push still ran it.
        fake.route("GET", &format!("/repos/octo/web/compare/develop...{fixed}"), 200, json!({ "files": [{ "filename": "src/a.rs" }] }));
        fake.route("GET", &format!("/repos/octo/web/compare/develop...{plain}"), 200, json!({ "files": [{ "filename": "README.md" }] }));
        fake.route("GET", &format!("/repos/octo/web/actions/runs?head_sha={bad}&per_page=30"), 200, json!({ "workflow_runs": [] }));

        check(&st).await;
        let items = || crate::needs_you::collect(&st).unwrap().into_iter().filter(|i| i.kind == "push_workflows").collect::<Vec<_>>();
        assert_eq!(items().len(), 1);
        let v = crate::needs_you::snapshot(&st).unwrap();
        let i = v["items"].as_array().unwrap().iter().find(|i| i["type"] == "push_workflows").unwrap().clone();
        assert!(i["title"].as_str().unwrap().starts_with("octo/web: feat/x"), "{i}");
        assert!(i["reason"].as_str().unwrap().contains(".github/workflows/ci.yml"), "{i}");
        assert_eq!(i["links"], json!([{ "label": "Commit", "url": format!("https://github.com/octo/web/commit/{bad}") }, { "label": "Actions runs", "url": "https://github.com/octo/web/actions?query=branch%3Afeat%2Fx" }]), "no run listed yet");

        // The run shows up on a later poll; nothing is compared again.
        fake.route("GET", &format!("/repos/octo/web/actions/runs?head_sha={bad}&per_page=30"), 200, json!({ "workflow_runs": [
            { "path": ".github/workflows/lint.yml", "html_url": "https://github.com/octo/web/actions/runs/1" },
            { "path": ".github/workflows/ci.yml", "html_url": "https://github.com/octo/web/actions/runs/2" },
        ] }));
        check(&st).await;
        assert_eq!(fake.seen(&format!("/repos/octo/web/compare/develop...{bad}")).len(), 1, "checked once");
        let v = crate::needs_you::snapshot(&st).unwrap();
        let i = v["items"].as_array().unwrap().iter().find(|i| i["type"] == "push_workflows").unwrap().clone();
        assert_eq!(i["links"][1], json!({ "label": "Actions run", "url": "https://github.com/octo/web/actions/runs/2" }), "the run of the changed workflow");

        // Dismissed, it stays dismissed.
        let id = i["id"].as_str().unwrap().to_string();
        let _ = crate::needs_you::dismiss_item(axum::extract::State(st.clone()), axum::extract::Path(id)).await.unwrap();
        assert!(crate::needs_you::snapshot(&st).unwrap()["items"].as_array().unwrap().iter().all(|i| i["type"] != "push_workflows"));
    }
}
