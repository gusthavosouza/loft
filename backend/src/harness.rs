//! The harnesses an agent's runs can go through, Claude Code or Codex, and the models each offers.
//! An agent picks a harness first, then one of its models and, where the model has them, an effort.
//! `GET /api/harnesses` lists them for the agent's settings and the chat bar's picker.
use std::path::PathBuf;

use axum::extract::State;
use axum::Json;
use serde::Serialize;
use serde_json::Value;

use crate::api::ApiResult;
use crate::state::AppState;

pub const CLAUDE: &str = "claude";
pub const CODEX: &str = "codex";
pub const HARNESSES: [&str; 2] = [CLAUDE, CODEX];

/// Claude Code's efforts, the same for each of its models.
const CLAUDE_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// Claude Code's model aliases, each following the newest model of its family.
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
}

pub fn label(harness: &str) -> &'static str {
    if harness == CODEX { "Codex" } else { "Claude Code" }
}

/// Codex's home: `CODEX_HOME`, else `~/.codex`.
pub(crate) fn codex_home() -> PathBuf {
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
    HARNESSES.iter().map(|h| Harness { id: h, label: label(h), installed: installed(state, h), models: models(h) }).collect()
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
}
