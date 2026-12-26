//! `/model`, `/effort`, `/cost` and `/status`: Loft's own versions of the CLI's terminal-only commands.
//! Each answers with a notice in the agent's chat.
use axum::extract::{Path, State};
use axum::Json;
use chrono::{Duration, Utc};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::agents::{add_msg, emit_agent};
use crate::api::{bad, not_found, ApiResult};
use crate::state::AppState;


#[derive(Deserialize)]
pub struct Body {
    name: String,
    #[serde(default)]
    arg: String,
}

/// Shows or sets one agent setting: its name, its choices, and whether "default" is one (it clears the setting).
fn setting(state: &AppState, id: &str, (what, choices, allow_default): (&str, &[String], bool), arg: &str, current: String, set: fn(&mut crate::db::Agent, String)) -> Result<String, crate::api::ApiError> {
    let arg = arg.trim().to_lowercase();
    let list = if allow_default { format!("{}, default", choices.join(", ")) } else { choices.join(", ") };
    if arg.is_empty() {
        let now = if current.is_empty() { "default".to_string() } else { current };
        return Ok(format!("{what}: {now}. Choices: {list}."));
    }
    let value = if allow_default && arg == "default" { String::new() } else { arg };
    if !value.is_empty() && !choices.contains(&value) {
        return Err(bad(format!("{what} is one of {list}.")));
    }
    let a = state.db.update_agent(id, |a| set(a, value.clone()))?.ok_or_else(not_found)?;
    emit_agent(state, &a);
    Ok(format!("{what} set to {}. The next run uses it.", if value.is_empty() { "default" } else { &value }))
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

async fn usage_text(state: &AppState, id: &str, with_plan: bool) -> Result<String, crate::api::ApiError> {
    let a = state.db.get_agent(id)?.ok_or_else(not_found)?;
    let codex = a.harness() == crate::harness::CODEX;
    // Claude's usage: its week and its plan limits aren't a Codex agent's.
    let usage = if codex { Value::Null } else { crate::usage::get(state).await };
    let (since, kind) = match crate::usage::usage_week(&usage) {
        Some((start, _)) => (start, "this usage week"),
        None => (Utc::now() - Duration::days(7), "the last 7 days"),
    };
    let (runs, cost) = state.db.spend_between(&since.to_rfc3339(), None)?;
    let tokens = a.context_tokens.map_or("not reported yet".to_string(), |t| if t >= 1000 { format!("{}k tokens in context", t / 1000) } else { format!("{t} tokens in context") });
    let usd = |v: f64| if v > 0.0 && v < 0.01 { "<$0.01".to_string() } else { format!("${v:.2}") };
    let own = if codex { "Codex doesn't report its context size or cost.".to_string() } else { format!("{tokens}; {} in total, {} this session.", usd(a.total_cost_usd), usd(a.session_cost_usd)) };
    let mut out = format!("{}: {own}\nAll agents, {kind}: {runs} run{}, {}.", a.name, if runs == 1 { "" } else { "s" }, usd(cost));
    if with_plan && codex {
        out.push_str("\nPlan limits: Loft can't read Codex's. Run /status in Codex's own terminal app.");
    } else if with_plan {
        match usage["windows"].as_array().filter(|w| !w.is_empty()) {
            Some(ws) => {
                for w in ws {
                    out.push_str(&format!("\nPlan {}: {:.0}% used.", cap(w["label"].as_str().unwrap_or("limit")), w["percent"].as_f64().unwrap_or(0.0)));
                }
            }
            None => out.push_str(&format!("\nPlan limits: {}", usage["error"].as_str().unwrap_or("not available."))),
        }
    }
    Ok(out)
}

pub async fn run(State(state): State<AppState>, Path(id): Path<String>, Json(b): Json<Body>) -> ApiResult<Value> {
    let a = state.db.get_agent(&id)?.ok_or_else(not_found)?;
    let text = match b.name.as_str() {
        // The choices are the agent's harness's: its models, and the efforts its model takes.
        // Before Codex's first run Loft knows none of its models by name.
        "model" if crate::harness::models(a.harness()).iter().all(|m| m.id.is_empty()) => "Model (Codex): Codex default. Codex lists its other models once it has run on this machine.".into(),
        "model" => {
            let models: Vec<String> = crate::harness::models(a.harness()).into_iter().map(|m| m.id).filter(|m| !m.is_empty()).collect();
            let what = format!("Model ({})", crate::harness::label(a.harness()));
            let text = setting(&state, &id, (&what, &models, false), &b.arg, a.model, |a, v| a.model = v)?;
            // An effort the new model doesn't take goes back to its default.
            if let Some(x) = state.db.get_agent(&id)?
                && crate::harness::check(x.harness(), &x.model, &x.effort).is_err()
                && let Some(x) = state.db.update_agent(&id, |x| x.effort = String::new())?
            {
                emit_agent(&state, &x);
            }
            text
        }
        "effort" => {
            let efforts = crate::harness::efforts(a.harness(), &a.model);
            setting(&state, &id, ("Effort", &efforts, true), &b.arg, a.effort, |a, v| a.effort = v)?
        }
        "login" if a.harness() == crate::harness::CODEX => crate::login::codex_text(&state.settings.get().codex_bin).await,
        "login" => crate::login::text().await,
        "cost" => usage_text(&state, &id, false).await?,
        "status" => usage_text(&state, &id, true).await?,
        _ => return Err(bad("Unknown command.")),
    };
    add_msg(&state, &id, None, "system", "notice", &text, json!({ "command": b.name }));
    Ok(Json(json!({ "text": text })))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn call(st: &AppState, id: &str, name: &str, arg: &str) -> Result<String, String> {
        run(State(st.clone()), Path(id.into()), Json(Body { name: name.into(), arg: arg.into() }))
            .await
            .map(|j| j.0["text"].as_str().unwrap().to_string())
            .map_err(|e| e.1)
    }

    #[tokio::test]
    async fn model_and_effort_show_set_and_refuse() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Worker");
        assert!(call(&st, &a.id, "model", "").await.unwrap().contains("Choices: sonnet, opus, fable, haiku"));
        assert!(call(&st, &a.id, "model", "Opus").await.unwrap().contains("set to opus"));
        assert_eq!(st.db.get_agent(&a.id).unwrap().unwrap().model, "opus");
        assert!(call(&st, &a.id, "model", "gpt").await.is_err());
        assert!(call(&st, &a.id, "effort", "").await.unwrap().starts_with("Effort: default.") && call(&st, &a.id, "effort", "").await.unwrap().ends_with("max, default."));
        call(&st, &a.id, "effort", "high").await.unwrap();
        assert_eq!(st.db.get_agent(&a.id).unwrap().unwrap().effort, "high");
        assert!(call(&st, &a.id, "effort", "huge").await.is_err());
        call(&st, &a.id, "effort", "default").await.unwrap();
        assert_eq!(st.db.get_agent(&a.id).unwrap().unwrap().effort, "");
        let notices = st.db.list_messages(&a.id, 50, None).unwrap().iter().filter(|m| m.kind == "notice").count();
        assert_eq!(notices, 6, "each answer is a notice in the chat");
    }

    #[tokio::test]
    async fn the_model_can_be_set_while_the_agent_is_running_and_the_next_run_uses_it() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Worker");
        st.rt.lock().unwrap().running.insert(a.id.clone(), std::sync::Arc::new(tokio::sync::Notify::new()));
        assert!(call(&st, &a.id, "model", "haiku").await.unwrap().contains("The next run uses it"));
        assert_eq!(st.db.get_agent(&a.id).unwrap().unwrap().model, "haiku");
    }

    #[tokio::test]
    async fn cost_and_status_show_usage_and_status_adds_the_plan() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Worker");
        st.db.update_agent(&a.id, |x| {
            x.context_tokens = Some(41145);
            x.total_cost_usd = 1.5;
        })
        .unwrap();
        crate::usage::fake(&st, json!({ "windows": [{ "key": "five_hour", "label": "session", "percent": 42.0, "resets_at": null }], "error": null })).await;
        let cost = call(&st, &a.id, "cost", "").await.unwrap();
        assert!(cost.contains("0 runs,") && cost.contains("41k tokens in context") && cost.contains("$1.50 in total") && !cost.contains("Plan"), "{cost}");
        let status = call(&st, &a.id, "status", "").await.unwrap();
        st.db.update_agent(&a.id, |x| x.total_cost_usd = 0.003).unwrap();
        assert!(call(&st, &a.id, "cost", "").await.unwrap().contains("<$0.01 in total"));
        assert!(status.contains("Plan Session: 42% used."), "{status}");
        assert!(call(&st, &a.id, "nope", "").await.is_err());
    }

    #[tokio::test]
    async fn cost_and_status_on_codex_leave_claudes_plan_out() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Worker");
        st.db.update_agent(&a.id, |x| x.harness = "codex".into()).unwrap();
        crate::usage::fake(&st, json!({ "windows": [{ "key": "seven_day", "label": "week", "percent": 42.0, "resets_at": "2030-01-01T00:00:00Z" }], "error": null })).await;
        for name in ["cost", "status"] {
            let text = call(&st, &a.id, name, "").await.unwrap();
            assert!(text.contains("the last 7 days") && text.contains("Codex doesn't report") && !text.contains("42%") && !text.contains("$0.00 in total"), "{text}");
        }
        assert!(call(&st, &a.id, "status", "").await.unwrap().contains("Loft can't read Codex's"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn login_on_codex_says_what_codex_says_and_never_shows_its_key() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Worker");
        st.db.update_agent(&a.id, |x| x.harness = "codex".into()).unwrap();
        let script = st.cfg.root.join("fake-codex");
        let mut s = st.settings.get();
        s.codex_bin = script.to_string_lossy().into();
        st.settings.save(s).unwrap();
        let mut says = Vec::new();
        for (line, code) in [("Logged in using ChatGPT", 0), ("API key configured - sk-proj-***ABCDE", 0), ("Not logged in", 1), ("Error checking login status: boom", 1)] {
            crate::fake_program::write(&script, format!("#!/bin/sh\n[ \"$*\" = 'login status' ] || exit 9\necho '{line}' >&2\nexit {code}\n"));
            says.push(call(&st, &a.id, "login", "").await.unwrap());
        }
        assert!(says[0].starts_with("Codex is logged in with ChatGPT.") && says[1].starts_with("Codex is logged in with an API key.") && !says[1].contains("ABCDE"), "{says:?}");
        assert!(says[2].starts_with("Codex is not logged in.") && says[3].contains("boom"), "{says:?}");
        assert!(says.iter().all(|s| s.contains("codex login") && !s.contains("Claude") && !s.contains("claude")), "{says:?}");
        std::fs::remove_file(&script).unwrap();
        assert!(call(&st, &a.id, "login", "").await.unwrap().starts_with("Couldn't run"));
    }
}
