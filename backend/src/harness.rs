//! The harnesses an agent's runs can go through, Claude Code or Codex, and the models each offers.
//! An agent picks a harness first, then one of its models and, where the model has them, an effort.
//! `GET /api/harnesses` lists them for the agent's settings and the chat bar's picker.
//!
//! Claude Code's models are saved as aliases (`opus`), each following the newest model of its family. Which version that
//! is comes from Claude Code itself: a watcher asks it when its file changes and once an hour, and what it last said
//! names the models.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use axum::extract::State;
use axum::Json;
use serde::Serialize;
use serde_json::{json, Value};

use crate::api::ApiResult;
use crate::state::{AppState, Event};

pub const CLAUDE: &str = "claude";
pub const CODEX: &str = "codex";
pub const HARNESSES: [&str; 2] = [CLAUDE, CODEX];

/// Claude Code's efforts, the same for each of its models.
const CLAUDE_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// Claude Code's model aliases, each following the newest model of its family, and how they read until Claude Code has
/// said which version each is ([`ClaudeModels`]).
const CLAUDE_MODELS: [(&str, &str, &str); 4] = [
    ("sonnet", "Sonnet", "Balanced"),
    ("opus", "Opus", "Most capable"),
    ("fable", "Fable", "Frontier"),
    ("haiku", "Haiku", "Fastest"),
];
/// Codex's own model when its model cache isn't there to say which it has (Codex not run yet on this machine).
const CODEX_FALLBACK: [&str; 3] = ["low", "medium", "high"];

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Model {
    pub id: String,
    pub label: String,
    pub description: String,
    /// The efforts it takes, lightest first. Empty: it takes none.
    pub efforts: Vec<String>,
}

#[derive(Serialize)]
pub struct Harness {
    pub id: &'static str,
    pub label: &'static str,
    /// Its CLI is on this machine.
    pub installed: bool,
    pub models: Vec<Model>,
    /// The names of models it knows but doesn't offer, by full model name: for an agent whose model was set by hand.
    pub names: BTreeMap<String, String>,
}

/// What Claude Code last said its models are; empty until it answers, and when it can't.
#[derive(Default)]
pub struct ClaudeModels(Mutex<Vec<Named>>);

/// A model as Claude Code names it.
#[derive(Clone, Debug, PartialEq)]
struct Named {
    /// What `--model` takes: an alias or a full model name.
    value: String,
    /// The full name of the model that is.
    resolved: String,
    label: String,
    description: String,
}

pub fn label(harness: &str) -> &'static str {
    if harness == CODEX { "Codex" } else { "Claude Code" }
}

/// Codex's home: `CODEX_HOME`, else `~/.codex`. Tests get one that doesn't exist, never this machine's.
pub(crate) fn codex_home() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join("loft-test-no-codex-home");
    }
    std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".codex"))
}

/// The models Codex lists for this login, from the cache Codex keeps of what its server offers: the ones it shows in
/// its own picker (`visibility: list`), in its order.
fn codex_models_in(cache: &Value) -> Vec<Model> {
    let mut ms: Vec<&Value> = cache["models"].as_array().into_iter().flatten().filter(|m| m["visibility"] == "list" && m["slug"].is_string()).collect();
    ms.sort_by_key(|m| m["priority"].as_i64().unwrap_or(i64::MAX));
    ms.into_iter()
        .map(|m| {
            let slug = m["slug"].as_str().unwrap_or_default();
            Model {
                id: slug.to_string(),
                label: m["display_name"].as_str().unwrap_or(slug).to_string(),
                description: m["description"].as_str().unwrap_or_default().to_string(),
                efforts: m["supported_reasoning_levels"].as_array().into_iter().flatten().filter_map(|l| l["effort"].as_str().map(String::from)).collect(),
            }
        })
        .collect()
}

fn codex_models() -> Vec<Model> {
    let cache = std::fs::read_to_string(codex_home().join("models_cache.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let ms = cache.map(|c| codex_models_in(&c)).unwrap_or_default();
    if !ms.is_empty() {
        return ms;
    }
    // No cache yet: the model Codex's own config picks.
    vec![Model { id: String::new(), label: "Codex default".into(), description: "The model in Codex's own config".into(), efforts: CODEX_FALLBACK.map(String::from).to_vec() }]
}

/// The models `harness` offers.
pub fn models(harness: &str) -> Vec<Model> {
    if harness == CODEX {
        return codex_models();
    }
    CLAUDE_MODELS
        .iter()
        .map(|(id, label, d)| Model { id: id.to_string(), label: label.to_string(), description: d.to_string(), efforts: CLAUDE_EFFORTS.map(String::from).to_vec() })
        .collect()
}

/// The efforts `model` takes on `harness`, lightest first. For a model it doesn't list, Claude Code's, or on Codex those
/// of its first model (an agent with no model set runs Codex's default).
pub fn efforts(harness: &str, model: &str) -> Vec<String> {
    efforts_in(models(harness), harness, model)
}

fn efforts_in(ms: Vec<Model>, harness: &str, model: &str) -> Vec<String> {
    let m = ms.iter().find(|m| m.id == model).or(ms.first().filter(|_| harness == CODEX));
    m.map(|m| m.efforts.clone()).unwrap_or_else(|| CLAUDE_EFFORTS.map(String::from).to_vec())
}

/// The model an agent switched to `harness` starts on: its first.
pub fn default_model(harness: &str) -> String {
    models(harness).into_iter().next().map(|m| m.id).unwrap_or_default()
}

/// Whether `model` (and `effort`, unless empty: the model's own default) can run on `harness`. A Claude model
/// Loft doesn't list (a full model name, set before there was a list) still runs: Claude Code checks it.
pub fn check(harness: &str, model: &str, effort: &str) -> Result<(), String> {
    if !HARNESSES.contains(&harness) {
        return Err(format!("harness is one of {}", HARNESSES.join(", ")));
    }
    let ms = models(harness);
    let found = ms.iter().find(|m| m.id == model);
    if harness == CODEX && found.is_none() && !(model.is_empty() && ms.iter().any(|m| m.id.is_empty())) {
        let names: Vec<_> = ms.iter().map(|m| m.id.as_str()).collect();
        return Err(format!("{} has no model {model}. Its models: {}", label(harness), names.join(", ")));
    }
    if !effort.is_empty() {
        let efforts = found.map(|m| m.efforts.clone()).unwrap_or_else(|| CLAUDE_EFFORTS.map(String::from).to_vec());
        if !efforts.iter().any(|e| e == effort) {
            return Err(format!("effort for {} is one of {}, or default", if model.is_empty() { "this model" } else { model }, efforts.join(", ")));
        }
    }
    Ok(())
}

/// Whether the harness's CLI is on this machine.
pub fn installed(state: &AppState, harness: &str) -> bool {
    let s = state.settings.get();
    crate::settings::runnable(if harness == CODEX { &s.codex_bin } else { &s.claude_bin })
}

pub fn list(state: &AppState) -> Vec<Harness> {
    let named = state.claude_models.0.lock().unwrap().clone();
    HARNESSES
        .iter()
        .map(|h| {
            let (models, names) = if *h == CLAUDE { name_claude(models(h), &named) } else { (models(h), BTreeMap::new()) };
            Harness { id: h, label: label(h), installed: installed(state, h), models, names }
        })
        .collect()
}

/// `models` with Claude Code's own names and descriptions, and the names of every model it knows by full name.
fn name_claude(mut models: Vec<Model>, named: &[Named]) -> (Vec<Model>, BTreeMap<String, String>) {
    for m in &mut models {
        if let Some(n) = named.iter().find(|n| n.value == m.id) {
            m.label = n.label.clone();
            if !n.description.is_empty() {
                m.description = n.description.clone();
            }
        }
    }
    let mut names = BTreeMap::new();
    for n in named {
        for id in [&n.value, &n.resolved] {
            if !id.is_empty() && !models.iter().any(|m| m.id == *id) {
                names.entry(id.clone()).or_insert_with(|| n.label.clone());
            }
        }
    }
    (models, names)
}

/// The models in what Claude Code printed for [`ask`]; None when it isn't an answer Loft can read.
fn claude_models_in(out: &str) -> Option<Vec<Named>> {
    let answer = out.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|v| v["type"] == "control_response")?;
    let text = |m: &Value, k: &str| m[k].as_str().unwrap_or_default().trim().to_string();
    let named: Vec<Named> = answer["response"]["response"]["models"]
        .as_array()?
        .iter()
        .filter_map(|m| {
            let (value, name, description) = (text(m, "value"), text(m, "displayName"), text(m, "description"));
            // `default` is Claude Code's own pick, not a model.
            if value.is_empty() || value == "default" || name.is_empty() {
                return None;
            }
            // Off a subscription the name is only the family's ("Opus") and the description starts with the version's:
            // "Opus 5.6 · For complex work · $4/$20 per Mtok". Only what the model is for is kept of the rest.
            let mut parts = description.split(" · ");
            let first = parts.next().unwrap_or_default();
            let versioned = first.strip_prefix(name.as_str()).and_then(|r| r.strip_prefix(' ')).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
            let (label, description) = if versioned { (first, parts.next().unwrap_or_default()) } else { (name.as_str(), first) };
            Some(Named { resolved: text(m, "resolvedModel"), label: label.to_string(), description: description.to_string(), value })
        })
        .collect();
    (!named.is_empty()).then_some(named)
}

/// Asks Claude Code for its models: the request an SDK opens a session with, which it answers without a prompt. It keeps
/// no session and reads none of the user's settings, so none of their hooks or MCP servers run.
///
/// It's stopped once it answered or `limit` passed, with every process it started: `claude` may be a wrapper, whose own
/// children would outlive it and hold its output open.
async fn ask(state: &AppState, limit: Duration) -> anyhow::Result<Vec<Named>> {
    let mut cmd = crate::sys::async_command(crate::sys::program(&state.settings.get().claude_bin));
    cmd.current_dir(&state.cfg.storage_dir)
        .args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
        .args(["--setting-sources", ""])
        .args(["--strict-mcp-config", "--no-session-persistence"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    cmd.creation_flags(crate::job::CREATION_FLAGS);
    let mut child = cmd.spawn()?;
    #[cfg(windows)]
    let job = match crate::job::own(&child).await {
        Ok(j) => j,
        Err(e) => {
            let _ = child.wait().await;
            anyhow::bail!("can't run it: {e}");
        }
    };
    let said = tokio::time::timeout(limit, answer_of(&mut child)).await;
    #[cfg(unix)]
    crate::git_gc::stop_group(&mut child).await;
    #[cfg(windows)]
    {
        job.end();
        let _ = child.wait().await;
    }
    said.map_err(|_| anyhow::anyhow!("it took too long"))?.ok_or_else(|| anyhow::anyhow!("no list of models in its answer"))
}

/// Sends the question to `child` and reads its output up to the answer.
async fn answer_of(child: &mut tokio::process::Child) -> Option<Vec<Named>> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let mut stdin = child.stdin.take()?;
    let question = json!({ "type": "control_request", "request_id": "1", "request": { "subtype": "initialize" } });
    // One too old to read it may be gone already: what it printed says so.
    let _ = stdin.write_all(format!("{question}\n").as_bytes()).await;
    drop(stdin);
    let mut lines = tokio::io::BufReader::new(child.stdout.take()?).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if line.contains("control_response") {
            return claude_models_in(&line);
        }
    }
    None
}

const ASK_TIMEOUT: Duration = Duration::from_secs(30);
/// How often Claude Code's file is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(60);
/// How often it's asked again with the same file: which model an alias is can change without an update.
const ASK_EVERY: Duration = Duration::from_secs(60 * 60);
/// The same while it hasn't said: a busy machine at the start shouldn't cost an hour without versions.
const RETRY_EVERY: Duration = Duration::from_secs(10 * 60);

/// Claude Code's file, as an update changes it: where it really is (each version has its own), its size and its date.
type Binary = (PathBuf, u64, Option<SystemTime>);

fn binary(bin: &str) -> Option<Binary> {
    let path = std::fs::canonicalize(crate::sys::find_tool(bin)?).ok()?;
    let md = path.metadata().ok()?;
    Some((path, md.len(), md.modified().ok()))
}

/// Which Claude Code was last asked, and when.
#[derive(Default)]
struct Watch(Option<(Option<Binary>, tokio::time::Instant)>);

impl Watch {
    /// Asks Claude Code for its models when it changed since the last time or an hour went by (less while there are no
    /// names), and tells open pages when the names changed. When it can't say, a new one goes back to the names without a version; the one that
    /// answered before keeps its own.
    async fn look(&mut self, state: &AppState) {
        let bin = state.settings.get().claude_bin;
        let now = tokio::task::spawn_blocking(move || binary(&bin)).await.unwrap_or_default();
        let same = self.0.as_ref().is_some_and(|(b, _)| *b == now);
        let every = if state.claude_models.0.lock().unwrap().is_empty() { RETRY_EVERY } else { ASK_EVERY };
        if same && self.0.as_ref().is_some_and(|(_, at)| at.elapsed() < every) {
            return;
        }
        let answer = if now.is_some() { ask(state, ASK_TIMEOUT).await } else { Ok(vec![]) };
        self.0 = Some((now, tokio::time::Instant::now()));
        let named = match answer {
            Ok(n) => n,
            Err(e) => {
                tracing::info!("Claude Code didn't say which models it has: {e:#}");
                if same {
                    return;
                }
                vec![]
            }
        };
        if std::mem::replace(&mut *state.claude_models.0.lock().unwrap(), named.clone()) == named {
            return;
        }
        let st = state.clone();
        if let Ok(harnesses) = tokio::task::spawn_blocking(move || list(&st)).await {
            state.emit(Event::Harnesses { harnesses: json!(harnesses) });
        }
    }
}

pub async fn watcher(state: AppState) {
    let mut watch = Watch::default();
    let mut tick = tokio::time::interval(LOOK_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        watch.look(&state).await;
    }
}

pub async fn get(State(state): State<AppState>) -> ApiResult<Vec<Harness>> {
    Ok(Json(tokio::task::spawn_blocking(move || list(&state)).await.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codex_lists_the_models_its_picker_shows_in_order() {
        let cache = json!({ "models": [
            { "slug": "b", "display_name": "B", "visibility": "list", "priority": 2, "supported_reasoning_levels": [{ "effort": "low" }] },
            { "slug": "hidden", "visibility": "hide", "priority": 0 },
            { "slug": "a", "display_name": "A", "description": "best", "visibility": "list", "priority": 1, "supported_reasoning_levels": [{ "effort": "low" }, { "effort": "high" }] },
        ]});
        let ms = codex_models_in(&cache);
        assert_eq!(ms.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(ms[0].efforts, ["low", "high"]);
        assert_eq!(ms[0].description, "best");
        assert_eq!((efforts_in(ms.clone(), CODEX, "b"), efforts_in(ms, CODEX, "")), (vec!["low".to_string()], vec!["low".to_string(), "high".into()]), "no model set: the first's, not Claude's");
    }

    #[test]
    fn claude_checks_its_efforts_and_keeps_full_model_names() {
        assert!(check(CLAUDE, "opus", "max").is_ok());
        assert!(check(CLAUDE, "claude-opus-5-5", "").is_ok());
        assert!(check(CLAUDE, "opus", "ultra").is_err());
        assert!(check("gemini", "x", "").is_err());
    }

    /// What Claude Code answers, with `models` as its list.
    fn answer(models: Value) -> String {
        json!({ "type": "control_response", "response": { "subtype": "success", "request_id": "1", "response": { "models": models } } }).to_string()
    }

    fn labels(hs: &[Harness]) -> Vec<&str> {
        hs[0].models.iter().map(|m| m.label.as_str()).collect()
    }

    #[test]
    fn claude_models_take_the_names_claude_code_gives_them() {
        let out = format!("not json\n{{\"type\":\"system\"}}\n{}", answer(json!([
            { "value": "default", "resolvedModel": "claude-opus-9-2", "displayName": "Default (recommended)", "description": "Opus 9.2 · For complex work" },
            { "value": "opus", "resolvedModel": "claude-opus-9-2", "displayName": "Opus 9.2", "description": "For complex work" },
            { "value": "haiku", "resolvedModel": "claude-haiku-9", "displayName": "Haiku 9", "description": "" },
            { "value": "claude-opus-9-1", "resolvedModel": "claude-opus-9-1", "displayName": "Opus 9.1", "description": "For complex work", "overflow": true },
            { "value": "broken", "displayName": 7 }, "text",
        ])));
        let (ms, names) = name_claude(models(CLAUDE), &claude_models_in(&out).unwrap());
        let shown: Vec<_> = ms.iter().map(|m| (m.id.as_str(), m.label.as_str(), m.description.as_str())).collect();
        assert_eq!(shown, [("sonnet", "Sonnet", "Balanced"), ("opus", "Opus 9.2", "For complex work"), ("fable", "Fable", "Frontier"), ("haiku", "Haiku 9", "Fastest")], "the aliases stay; one it doesn't list keeps its name");
        let names: Vec<_> = names.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(names, [("claude-haiku-9", "Haiku 9"), ("claude-opus-9-1", "Opus 9.1"), ("claude-opus-9-2", "Opus 9.2")], "older models are named, not offered");
    }

    /// Without a subscription (an API key), Claude Code puts the version in the description.
    #[test]
    fn a_version_in_the_description_names_the_model_too() {
        let named = claude_models_in(&answer(json!([
            { "value": "opus", "displayName": "Opus", "description": "Opus 9.2 · For complex work · $4/$20 per Mtok" },
            { "value": "fable", "displayName": "Fable", "description": "Fable is for hard work · $8" },
        ]))).unwrap();
        assert_eq!((named[0].label.as_str(), named[0].description.as_str()), ("Opus 9.2", "For complex work"));
        assert_eq!((named[1].label.as_str(), named[1].description.as_str()), ("Fable", "Fable is for hard work"));
    }

    #[test]
    fn an_answer_that_isnt_a_list_of_models_is_none() {
        for out in ["", "Error: unknown option", "[]", &answer(json!("opus")), &answer(json!([])), &answer(json!([{ "value": "opus" }]))] {
            assert_eq!(claude_models_in(out), None, "{out}");
        }
    }

    /// Makes `script` the machine's Claude Code. Each run adds its arguments to `argv` and its input to `stdin`.
    #[cfg(unix)]
    fn install(st: &AppState, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let bin = st.cfg.root.join("claude");
        std::fs::create_dir_all(&st.cfg.storage_dir).unwrap();
        std::fs::write(&bin, format!("#!/bin/sh\nroot='{}'\nprintf '%s\\n' \"$*\" >> \"$root/argv\"\ncat >> \"$root/stdin\"\n{script}\n", st.cfg.root.display())).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut s = st.settings.get();
        s.claude_bin = bin.to_string_lossy().into_owned();
        st.settings.save(s).unwrap();
    }

    #[cfg(unix)]
    fn says(name: &str) -> String {
        format!("echo '{}'", answer(json!([{ "value": "opus", "resolvedModel": "claude-opus-x", "displayName": name, "description": "For complex work" }])))
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_updated_claude_code_renames_the_models_on_open_pages() {
        let st = crate::tasks::tests::state();
        let mut events = st.events.subscribe();
        let mut watch = Watch::default();
        assert_eq!(labels(&list(&st)), ["Sonnet", "Opus", "Fable", "Haiku"], "until it answers");

        install(&st, &says("Opus 9.1"));
        watch.look(&st).await;
        watch.look(&st).await;
        assert_eq!(labels(&list(&st))[1], "Opus 9.1");
        assert!(matches!(events.try_recv(), Ok(Event::Harnesses { harnesses }) if harnesses[0]["models"][1]["label"] == "Opus 9.1"));
        assert!(events.try_recv().is_err(), "said once");
        let argv = std::fs::read_to_string(st.cfg.root.join("argv")).unwrap();
        assert_eq!(argv.lines().count(), 1, "the same Claude Code isn't asked again: {argv}");
        for flag in ["--setting-sources", "--strict-mcp-config", "--no-session-persistence"] {
            assert!(argv.contains(flag), "{argv}");
        }
        let sent = std::fs::read_to_string(st.cfg.root.join("stdin")).unwrap();
        assert_eq!(sent.lines().count(), 1);
        assert_eq!(serde_json::from_str::<Value>(&sent).unwrap()["request"], json!({ "subtype": "initialize" }), "no prompt");

        install(&st, &says("Opus 9.12"));
        watch.look(&st).await;
        assert_eq!(labels(&list(&st))[1], "Opus 9.12", "with no restart");
        assert!(matches!(events.try_recv(), Ok(Event::Harnesses { .. })));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_claude_code_that_cant_say_leaves_the_names_without_a_version() {
        let st = crate::tasks::tests::state();
        let mut watch = Watch::default();
        for broken in ["echo 'error: unknown option' >&2; exit 1", "echo '{\"type\":\"control_response\"}'", "echo hello"] {
            install(&st, &says("Opus 9.1"));
            watch.look(&st).await;
            assert_eq!(labels(&list(&st))[1], "Opus 9.1");
            install(&st, broken);
            watch.look(&st).await;
            assert_eq!(labels(&list(&st)), ["Sonnet", "Opus", "Fable", "Haiku"], "{broken}");
        }
        install(&st, &says("Opus 9.1"));
        watch.look(&st).await;
        std::fs::remove_file(st.cfg.root.join("claude")).unwrap();
        watch.look(&st).await;
        assert_eq!(labels(&list(&st))[1], "Opus", "uninstalled");
    }

    /// The hourly question going unanswered (a busy machine) doesn't take back what the same Claude Code said before.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_same_claude_code_keeps_its_names_when_it_once_fails() {
        let st = crate::tasks::tests::state();
        let mut watch = Watch::default();
        install(&st, &format!("[ -e \"$root/fail\" ] && exit 1\n{}", says("Opus 9.1")));
        watch.look(&st).await;
        std::fs::write(st.cfg.root.join("fail"), "").unwrap();
        watch.0.as_mut().unwrap().1 -= ASK_EVERY;
        watch.look(&st).await;
        assert_eq!(std::fs::read_to_string(st.cfg.root.join("argv")).unwrap().lines().count(), 2, "asked again after an hour");
        assert_eq!(labels(&list(&st))[1], "Opus 9.1");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_first_question_that_failed_is_asked_again_within_the_hour() {
        let st = crate::tasks::tests::state();
        let mut watch = Watch::default();
        std::fs::write(st.cfg.root.join("fail"), "").unwrap();
        install(&st, &format!("[ -e \"$root/fail\" ] && exit 1\n{}", says("Opus 9.1")));
        watch.look(&st).await;
        std::fs::remove_file(st.cfg.root.join("fail")).unwrap();
        watch.look(&st).await;
        assert_eq!(labels(&list(&st))[1], "Opus", "not at every look");
        watch.0.as_mut().unwrap().1 -= RETRY_EVERY;
        watch.look(&st).await;
        assert_eq!(labels(&list(&st))[1], "Opus 9.1");
    }

    /// Whether the process whose id the fake wrote to `child` is gone.
    #[cfg(unix)]
    async fn child_is_gone(st: &AppState) -> bool {
        let pid: i32 = std::fs::read_to_string(st.cfg.root.join("child")).unwrap().trim().parse().unwrap();
        for _ in 0..100 {
            // SAFETY: no pointers; signal 0 only checks the process is there.
            if unsafe { libc::kill(pid, 0) } != 0 {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_claude_code_that_hangs_is_stopped_with_what_it_started() {
        let st = crate::tasks::tests::state();
        install(&st, "sleep 300 & echo $! > \"$root/child\"; wait");
        let e = ask(&st, Duration::from_secs(5)).await.unwrap_err();
        assert_eq!(e.to_string(), "it took too long");
        assert!(child_is_gone(&st).await);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_answer_counts_though_a_child_holds_the_output_open() {
        let st = crate::tasks::tests::state();
        install(&st, &format!("sleep 300 & echo $! > \"$root/child\"\n{}", says("Opus 9.1")));
        assert_eq!(ask(&st, Duration::from_secs(60)).await.unwrap()[0].label, "Opus 9.1");
        assert!(child_is_gone(&st).await);
    }
}
