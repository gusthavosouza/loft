//! A run on the Codex harness: `codex exec --json`, its events turned into the same chat messages a Claude run
//! posts (text, reasoning, tool calls and their results, the run's end), so every client shows it unchanged.
//!
//! What Claude Code offers and Codex doesn't is left out here: approval cards (Codex runs with `approval_policy =
//! never` inside its sandbox, chosen from the agent's permission mode), messages sent into a run in progress (they
//! wait for the next run), background tasks, subagents and `/compact`. The session is Codex's thread: its id is
//! the agent's `session_id`, and the next run resumes it.
use std::process::Stdio;
use std::sync::Arc;

use anyhow::Result;
use chrono::Utc;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::Notify;

use crate::agents::{
    RunOutcome, emit_agent, end_run_info, mark_replied, memory_block, run_msg, set_context_tokens, set_session, set_status, set_status_text,
    system_prompt, terminate, tool_summary, truncate, workspace,
};
use crate::db::{Agent, now};
use crate::state::AppState;

/// The sandbox Codex runs the agent's commands in, from its permission mode: Plan only reads, and the rest write in
/// the workspace. Bypass too: Loft's kill and checkout guards don't run on Codex, so its sandbox is all that keeps an
/// agent's `killall node` or `git reset --hard` out of the user's processes and checkouts. Codex asks for no
/// approvals in `exec`: anything the sandbox refuses fails.
fn sandbox(permission_mode: &str) -> &'static str {
    match permission_mode {
        "plan" => "read-only",
        _ => "workspace-write",
    }
}

/// `v` as a TOML value for a `key = value` line: strings, numbers, booleans, arrays and inline tables.
fn toml(v: &Value) -> String {
    match v {
        Value::Object(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{} = {}", Value::String(k.clone()), toml(v))).collect::<Vec<_>>().join(", ")),
        Value::Array(a) => format!("[{}]", a.iter().map(toml).collect::<Vec<_>>().join(", ")),
        Value::Null => "\"\"".into(),
        // A JSON string, number or boolean is the same in TOML.
        v => v.to_string(),
    }
}

/// The MCP servers as Codex config lines: Loft's own, by its URL, and the user's (a command with its arguments and
/// environment, or a URL with its headers), as Claude Code's MCP config gives them.
fn mcp_overrides(state: &AppState, a: &Agent) -> Vec<String> {
    let mut out = vec![];
    let mut add = |name: &str, server: &Value| {
        // Codex's key path takes bare names only: a quoted one keeps its quotes in the server's name.
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            tracing::warn!("agent {}: MCP server {name:?} left out of its Codex run: Codex takes letters, digits, _ and - in a name", a.id);
            return;
        }
        let key = format!("mcp_servers.{name}");
        let mut t = serde_json::Map::new();
        if let Some(url) = server["url"].as_str() {
            t.insert("url".into(), json!(url));
            if let Some(h) = server["headers"].as_object().filter(|h| !h.is_empty()) {
                t.insert("http_headers".into(), Value::Object(h.clone()));
            }
            // Header names and the environment variables Codex reads their values from (Loft's own instance token).
            if let Some(h) = server["env_http_headers"].as_object() {
                t.insert("env_http_headers".into(), Value::Object(h.clone()));
            }
        } else if let Some(cmd) = server["command"].as_str() {
            t.insert("command".into(), json!(cmd));
            if let Some(args) = server["args"].as_array() {
                t.insert("args".into(), Value::Array(args.clone()));
            }
            if let Some(env) = server["env"].as_object().filter(|e| !e.is_empty()) {
                t.insert("env".into(), Value::Object(env.clone()));
            }
        } else {
            return;
        }
        // `exec` can't ask anyone: a tool that needs approval fails. Loft's own tools never need it (as on Claude Code,
        // where `mcp__loft` is allowed); the user's run unasked only where Claude Code's would have: their allow list
        // names the server, or the agent bypasses permissions. The rest still fail, as Codex refuses them.
        let prefix = format!("mcp__{name}");
        if name == "loft" || a.permission_mode == "bypassPermissions" || a.allowed_tools.iter().any(|r| *r == prefix || r.starts_with(&format!("{prefix}__"))) {
            t.insert("default_tools_approval_mode".into(), json!("approve"));
        }
        // Codex cuts an MCP call at its own limit (120 or 300 seconds, by version), too soon for Loft's tools that wait.
        // Only Loft's server gets another, as on Claude Code: the user's stay as they set them.
        if name == "loft" {
            t.insert("tool_timeout_sec".into(), json!(crate::agents::TOOL_WAIT.as_secs()));
        }
        out.push(format!("{key}={}", toml(&Value::Object(t))));
    };
    if let Value::Object(user) = &a.mcp_servers {
        for (k, v) in user {
            add(k, v);
        }
    }
    // The instance token comes from the run's environment, which it inherits from Loft, so it is never written down.
    // Codex leaves the header out when the variable isn't set (a Loft outside an org).
    let loft = json!({
        "url": format!("http://127.0.0.1:{}/mcp/{}", state.cfg.port, a.id),
        "env_http_headers": { crate::org::INSTANCE_HEADER: crate::org::INSTANCE_VAR },
    });
    add("loft", &loft);
    out
}

/// Codex's home, where `--profile <name>` reads `<name>.config.toml` from. Tests use their own.
pub(crate) fn codex_home(state: &AppState) -> std::path::PathBuf {
    if cfg!(test) { state.cfg.storage_dir.join(".codex") } else { crate::harness::codex_home() }
}

/// The agent's Codex profile: `<name>.config.toml` in Codex's home, read with `--profile <name>` (Codex 0.134.0 on;
/// older Codex reads `--profile` as a `[profiles.<name>]` table and fails the run).
fn profile_path(state: &AppState, agent_id: &str) -> std::path::PathBuf {
    codex_home(state).join(format!("loft-{agent_id}.config.toml"))
}

/// Removes the agent's Codex profile, with the MCP secrets it holds, when the agent is deleted.
pub(crate) fn remove_profile(state: &AppState, agent_id: &str) {
    let _ = std::fs::remove_file(profile_path(state, agent_id));
}

/// Writes the agent's Codex profile, owner-only: its system prompt and MCP servers (with the user's MCP secrets).
/// Passed by name with `--profile`, so none of it is on Codex's command line, where any user of the machine reads it
/// and an agent's `pkill -f vite` would match the brief.
fn write_profile(state: &AppState, a: &Agent) -> Result<String> {
    let name = format!("loft-{}", a.id);
    let mut lines = vec![format!("developer_instructions = {}", Value::String(system_prompt(state, a)))];
    lines.extend(mcp_overrides(state, a));
    let path = profile_path(state, &a.id);
    std::fs::create_dir_all(path.parent().unwrap())?;
    // Created anew, so an older file's looser mode doesn't carry over.
    let _ = std::fs::remove_file(&path);
    let mut f = crate::owner_only::options().write(true).create_new(true).open(&path)?;
    // JSON leaves DEL raw in a string; TOML refuses it, and Codex won't start on a profile it can't parse.
    std::io::Write::write_all(&mut f, lines.join("\n").replace('\u{7f}', "\\u007f").as_bytes())?;
    Ok(name)
}

fn build_command(state: &AppState, a: &Agent, resume: Option<&str>, throwaway: bool) -> Result<Command> {
    crate::agents::write_cargo_config(&workspace(state, &a.id), &a.role)?;
    crate::org::link_files(state, a);
    let ports = crate::ports::range(state, &a.id)?;
    let mut cmd = crate::sys::async_command(crate::sys::program(&state.settings.get().codex_bin));
    // `--profile` is an option of `exec` only: after `resume`, Codex refuses it.
    cmd.current_dir(workspace(state, &a.id)).args(["exec", "--profile", &write_profile(state, a)?]);
    if let Some(thread) = resume {
        cmd.args(["resume", thread]);
    }
    cmd.args(["--json", "--skip-git-repo-check"]);
    if throwaway {
        cmd.arg("--ephemeral");
    }
    let mut config = vec![
        "approval_policy=\"never\"".to_string(),
        format!("sandbox_mode=\"{}\"", sandbox(&a.permission_mode)),
        // Agents push, pull and call GitHub from their workspace.
        "sandbox_workspace_write.network_access=true".to_string(),
    ];
    if !a.effort.is_empty() {
        config.push(format!("model_reasoning_effort=\"{}\"", a.effort));
    }
    for c in config {
        cmd.arg("-c").arg(c);
    }
    if !a.model.is_empty() {
        cmd.args(["-m", &a.model]);
    }
    // The prompt comes on stdin.
    cmd.arg("-")
        .env_remove("LOFT_RESTART_BY_EXIT")
        .env("PORT", ports.start().to_string())
        .env(crate::ports::RANGE_VAR, crate::ports::describe(&ports))
        .env("GIT_CEILING_DIRECTORIES", std::path::absolute(&state.cfg.storage_dir).unwrap_or_else(|_| state.cfg.storage_dir.clone()))
        .envs(crate::skip_checks::agent_env(state))
        .env("__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS", crate::tailnet::host().unwrap_or_default())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if crate::project_settings::sccache_on(state, &a.project) {
        crate::sccache::apply(&mut cmd, state.settings.dir());
    } else {
        crate::sccache::remove(&mut cmd);
    }
    #[cfg(unix)]
    unsafe {
        cmd.pre_exec(|| if libc::setsid() == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
    }
    #[cfg(windows)]
    cmd.creation_flags(crate::job::CREATION_FLAGS);
    Ok(cmd)
}

/// A Codex item as the tool call Claude Code would have made: its name and input, as `tool_summary` and the chat's
/// tool rows read them. None for an item that isn't a tool call.
fn as_tool(item: &Value) -> Option<(String, Value)> {
    let s = |k: &str| item[k].as_str().unwrap_or("").to_string();
    match item["type"].as_str()? {
        "command_execution" => Some(("Bash".into(), json!({ "command": unwrap_shell(&s("command")) }))),
        "file_change" => {
            let files: Vec<String> = item["changes"].as_array().into_iter().flatten().filter_map(|c| c["path"].as_str().map(String::from)).collect();
            let first = files.first().cloned().unwrap_or_default();
            Some(("Edit".into(), json!({ "file_path": first, "files": files, "changes": item["changes"] })))
        }
        "mcp_tool_call" => Some((format!("mcp__{}__{}", s("server"), s("tool")), item["arguments"].clone())),
        "web_search" => Some(("WebSearch".into(), json!({ "query": s("query") }))),
        "todo_list" => Some(("TodoWrite".into(), json!({ "todos": item["items"] }))),
        _ => None,
    }
}

/// The command a Codex shell call ran, without the `/bin/zsh -lc '…'` it wraps every command in.
fn unwrap_shell(cmd: &str) -> String {
    for sh in ["/bin/zsh -lc ", "/bin/bash -lc ", "bash -lc ", "/bin/sh -c ", "zsh -lc "] {
        if let Some(rest) = cmd.strip_prefix(sh) {
            let rest = rest.trim();
            if rest.len() >= 2 && ((rest.starts_with('\'') && rest.ends_with('\'')) || (rest.starts_with('"') && rest.ends_with('"'))) {
                return rest[1..rest.len() - 1].replace("'\\''", "'");
            }
            return rest.to_string();
        }
    }
    cmd.to_string()
}

/// A finished tool item's output and whether it failed.
fn tool_output(item: &Value) -> (String, bool) {
    match item["type"].as_str().unwrap_or("") {
        "command_execution" => {
            let out = item["aggregated_output"].as_str().unwrap_or("").to_string();
            let failed = item["exit_code"].as_i64().is_some_and(|c| c != 0) || item["status"] == "failed";
            let out = match (out.trim().is_empty(), item["exit_code"].as_i64()) {
                (true, Some(c)) if c != 0 => format!("(exit code {c})"),
                _ => out,
            };
            (out, failed)
        }
        "file_change" => {
            let lines: Vec<String> = item["changes"].as_array().into_iter().flatten().map(|c| format!("{} {}", c["kind"].as_str().unwrap_or("update"), c["path"].as_str().unwrap_or(""))).collect();
            (lines.join("\n"), item["status"] == "failed")
        }
        "mcp_tool_call" => {
            if let Some(e) = item["error"]["message"].as_str().or(item["error"].as_str()) {
                return (e.to_string(), true);
            }
            let content = &item["result"]["content"];
            let text: Vec<String> = content.as_array().into_iter().flatten().filter_map(|b| b["text"].as_str().map(String::from)).collect();
            let text = if text.is_empty() && !item["result"].is_null() { item["result"].to_string() } else { text.join("\n") };
            (text, item["status"] == "failed")
        }
        "todo_list" => {
            let lines: Vec<String> = item["items"].as_array().into_iter().flatten().map(|t| format!("[{}] {}", if t["completed"] == true { "x" } else { " " }, t["text"].as_str().unwrap_or(""))).collect();
            (lines.join("\n"), false)
        }
        _ => (String::new(), item["status"] == "failed"),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_process(
    state: &AppState,
    agent_id: &str,
    prompt: &str,
    trigger: &str,
    for_user: bool,
    throwaway: bool,
    kill: Arc<Notify>,
    resume: bool,
    delivered: &mut bool,
) -> Result<RunOutcome> {
    let mut agent = state.db.get_agent(agent_id)?.ok_or_else(|| anyhow::anyhow!("agent not found"))?;
    if !throwaway && (!resume || agent.session_id.is_none() || agent.memory_index.is_none()) {
        let block = memory_block(state, agent_id);
        agent = state.db.update_agent(agent_id, |a| a.memory_index = Some(block))?.unwrap_or(agent);
    }
    let quiet = trigger == "grill" || trigger == "avatar" || trigger == crate::dream::FLUSH_TRIGGER;
    // Before anything starts: a command Codex can't run ends here, with why.
    let (st, a, text) = (state.clone(), agent.clone(), prompt.to_string());
    let prompt = &tokio::task::spawn_blocking(move || crate::codex_commands::prompt(&st, &a, &text)).await??;
    state.rt.lock().unwrap().heartbeat_acks.remove(agent_id);
    std::fs::create_dir_all(workspace(state, agent_id))?;
    let mirrors = crate::mentions::take_mirrors(state, agent_id, prompt);
    let run_id = uuid::Uuid::new_v4().to_string();
    let rid = Some(run_id.as_str());
    let thread = if resume && !throwaway { agent.session_id.clone() } else { None };

    if let Some(a) = state.db.update_agent(agent_id, |a| {
        a.status = "running".into();
        a.status_text = match trigger {
            "schedule" => "Waking up…".into(),
            "grill" => "Following the interview…".into(),
            "avatar" => "Drawing its avatar…".into(),
            crate::dream::FLUSH_TRIGGER => "Saving what it learned…".into(),
            _ => "Thinking…".into(),
        };
        a.last_run_at = Some(Utc::now().to_rfc3339());
    })? {
        emit_agent(state, &a);
    }
    run_msg(quiet, state, agent_id, rid, "system", "run_start", trigger, json!({ "trigger": trigger, "resumed": thread.is_some(), "for_user": for_user, "harness": "codex" }));
    let recalled = state.rt.lock().unwrap().recalled_now.remove(agent_id);
    if let Some(meta) = recalled {
        run_msg(quiet, state, agent_id, rid, "system", "remembered", "", meta);
    }

    let mut child = build_command(state, &agent, thread.as_deref(), throwaway)?
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to start `{}`: {e}", state.settings.get().codex_bin))?;
    #[cfg(unix)]
    if let Some(pid) = child.id()
        && let Err(e) = crate::processes::record(&state.cfg.storage_dir, agent_id, pid)
    {
        tracing::warn!("agent {agent_id}: could not record its process session: {e}");
    }
    #[cfg(windows)]
    if let Err(e) = crate::job::join(&state.cfg.storage_dir, agent_id, &child).await {
        let _ = child.kill().await;
        anyhow::bail!("failed to start `{}` in the agent's job: {e}", state.settings.get().codex_bin);
    }
    {
        // The prompt, then end of input: Codex runs one turn and exits.
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(crate::uploads::plain_markers(prompt).as_bytes()).await?;
    }
    *delivered = true;
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut stderr = child.stderr.take().unwrap();
    let stderr_task = tokio::spawn(async move {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s).await;
        s
    });
    state.rt.lock().unwrap().runs.insert(agent_id.to_string(), crate::state::RunInfo { last_output_at: now(), for_user, ..Default::default() });
    state.rt.lock().unwrap().run_ids.insert(agent_id.to_string(), run_id.clone());

    let started = std::time::Instant::now();
    let mut got_result = false;
    let mut got_items = false;
    let mut killed = false;
    let mut last_text = String::new();
    let mut run_error: Option<String> = None;
    // The last error Codex reported: what the run failed with if no turn completes.
    let mut last_error: Option<String> = None;
    let mut opened_pr = false;
    // Tool items whose call row is already in the chat (from `item.started`).
    let mut shown: std::collections::HashSet<String> = Default::default();
    loop {
        let line = tokio::select! {
            l = lines.next_line() => l?,
            _ = kill.notified() => {
                tracing::info!("agent {agent_id}: stopping codex run {run_id}: stop or restart asked");
                terminate(state, agent_id, &mut child).await;
                killed = true;
                None
            }
        };
        let Some(line) = line else { break };
        let Ok(ev) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(i) = state.rt.lock().unwrap().runs.get_mut(agent_id) {
            i.last_output_at = now();
        }
        let item = &ev["item"];
        let item_id = item["id"].as_str().unwrap_or("").to_string();
        match ev["type"].as_str().unwrap_or("") {
            "thread.started" => {
                if let Some(t) = ev["thread_id"].as_str().filter(|_| !throwaway) {
                    set_session(state, agent_id, t)?;
                }
            }
            "turn.started" => set_status_text(state, agent_id, "Thinking…"),
            "item.started" => {
                got_items = true;
                if let Some((name, input)) = as_tool(item).filter(|_| item["type"] != "file_change" && item["type"] != "todo_list") {
                    let hide = quiet || name.starts_with("mcp__loft__grill_");
                    run_msg(hide, state, agent_id, rid, "assistant", "tool_use", &tool_summary(&name, &input), json!({ "id": item_id, "name": name, "input": input }));
                    shown.insert(item_id.clone());
                    if let Some(i) = state.rt.lock().unwrap().runs.get_mut(agent_id) {
                        i.tools_open.push(item_id);
                    }
                }
            }
            "item.updated" => {}
            "item.completed" => {
                got_items = true;
                match item["type"].as_str().unwrap_or("") {
                    "agent_message" => {
                        let t = item["text"].as_str().unwrap_or("");
                        if !t.trim().is_empty() {
                            last_text = t.to_string();
                            run_msg(quiet, state, agent_id, rid, "assistant", "text", t, json!({}));
                            set_status_text(state, agent_id, "Writing…");
                        }
                    }
                    "reasoning" => {
                        let t = item["text"].as_str().unwrap_or("");
                        if !t.trim().is_empty() {
                            run_msg(quiet, state, agent_id, rid, "assistant", "thinking", t, json!({}));
                        }
                    }
                    "error" => {
                        let t = item["message"].as_str().unwrap_or("Codex reported an error");
                        run_msg(quiet, state, agent_id, rid, "system", "notice", t, json!({}));
                    }
                    _ => {
                        if let Some((name, input)) = as_tool(item) {
                            let hide = quiet || name.starts_with("mcp__loft__grill_");
                            if !shown.remove(&item_id) {
                                run_msg(hide, state, agent_id, rid, "assistant", "tool_use", &tool_summary(&name, &input), json!({ "id": item_id, "name": name, "input": input }));
                            }
                            if let Some(i) = state.rt.lock().unwrap().runs.get_mut(agent_id) {
                                i.tools_open.retain(|t| *t != item_id);
                            }
                            let (full, failed) = tool_output(item);
                            if !failed && crate::prs::creates_pr(&name, &input) {
                                opened_pr = true;
                                for (slug, n) in crate::github::extract_pr_links(&full) {
                                    let (state, agent_id, use_id) = (state.clone(), agent_id.to_string(), item_id.clone());
                                    tokio::spawn(async move {
                                        let _ = crate::prs::register(&state, &agent_id, &slug, n, Some(use_id)).await;
                                    });
                                }
                            }
                            run_msg(hide, state, agent_id, rid, "tool", "tool_result", &truncate(&full, 6000), json!({ "tool_use_id": item_id, "is_error": failed }));
                        }
                    }
                }
            }
            "turn.completed" => {
                got_result = true;
                let u = &ev["usage"];
                // The turn's usage adds up every model call in it: it isn't the context's size, which Codex's JSON
                // doesn't say. Unknown rather than wrong (the context meter and Fresh context read it).
                if !throwaway {
                    set_context_tokens(state, agent_id, None);
                }
                run_msg(quiet, state, agent_id, rid, "system", "run_end", "", json!({
                    "cost_usd": 0.0,
                    "session_id": state.db.get_agent(agent_id).ok().flatten().and_then(|a| a.session_id),
                    "duration_ms": started.elapsed().as_millis() as u64,
                    "is_error": false,
                    "harness": "codex",
                    "usage": {
                        "input_tokens": u["input_tokens"].as_u64().unwrap_or(0).saturating_sub(u["cached_input_tokens"].as_u64().unwrap_or(0)),
                        "cache_read_input_tokens": u["cached_input_tokens"],
                        "output_tokens": u["output_tokens"],
                    },
                }));
            }
            "turn.failed" => {
                let msg = crate::login::codex_with_fix(ev["error"]["message"].as_str().unwrap_or("Codex turn failed"));
                run_msg(quiet, state, agent_id, rid, "system", "error", &msg, json!({}));
                run_msg(quiet, state, agent_id, rid, "system", "run_end", "", json!({ "is_error": true, "harness": "codex" }));
                got_result = true;
                run_error = Some(msg);
            }
            "error" => last_error = ev["message"].as_str().map(String::from),
            _ => {}
        }
    }

    let info = end_run_info(state, agent_id);
    let for_user = for_user || info.as_ref().is_some_and(|i| i.for_user);
    let status = match tokio::time::timeout(std::time::Duration::from_secs(10), child.wait()).await {
        Ok(s) => s?,
        Err(_) => {
            terminate(state, agent_id, &mut child).await;
            child.wait().await?
        }
    };
    let err = tokio::time::timeout(std::time::Duration::from_secs(10), stderr_task).await.ok().and_then(|r| r.ok()).unwrap_or_default();
    if !got_result && !killed {
        // A thread Codex no longer has: start a new one, as for a Claude session that's gone. Not when Codex said
        // what went wrong: that error is the run's, and the thread is still there.
        if thread.is_some() && !got_items && !status.success() && last_error.is_none() {
            tracing::info!("agent {agent_id}: codex couldn't resume its thread ({status}): starting a new one");
            return Ok(RunOutcome::StaleSession);
        }
        let tail: String = err.lines().filter(|l| !l.trim().is_empty()).rev().take(12).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        let text = crate::login::codex_with_fix(&last_error.unwrap_or_else(|| format!("codex exited ({status}) without finishing its turn.\n{tail}")));
        tracing::warn!("agent {agent_id}: codex run {run_id}: {text}");
        run_msg(quiet, state, agent_id, rid, "system", "error", &text, json!({}));
        run_msg(quiet, state, agent_id, rid, "system", "run_end", "", json!({ "is_error": true, "harness": "codex" }));
        run_error = Some(text);
    }
    if killed {
        let restarted = state.rt.lock().unwrap().restarting.remove(agent_id);
        let what = match restarted {
            Some("user") => "Restarted by user.",
            Some(_) => "Restarted by Loft: no output for a while.",
            None => "Stopped by user.",
        };
        run_msg(quiet, state, agent_id, rid, "system", "notice", what, json!({}));
        if !got_result {
            run_msg(quiet, state, agent_id, rid, "system", "run_end", "", json!({ "stopped": true }));
        }
    }
    let (st, text) = if !killed && run_error.is_some() { ("error", "Last run failed") } else { ("idle", "") };
    set_status(state, agent_id, st, text);
    let acked = trigger == "schedule" && !killed && crate::heartbeat::run_ended(state, agent_id, &last_text, run_error.as_deref(), opened_pr);
    state.rt.lock().unwrap().heartbeat_acks.remove(agent_id);
    if acked {
        run_msg(quiet, state, agent_id, rid, "system", "notice", "Heartbeat: nothing needed attention. You weren't notified.", json!({ "heartbeat_ok": true }));
    }
    if for_user && !quiet && !acked && (!last_text.is_empty() || run_error.is_some()) {
        mark_replied(state, agent_id);
    }
    if !mirrors.is_empty() && !killed {
        crate::mentions::mirror(state, &agent, &mirrors, &last_text, run_error.is_some());
    }
    Ok(RunOutcome::Done { error: run_error, killed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_resume_that_fails_with_codexs_own_error_keeps_the_thread() {
        let (st, mut a) = crate::agents::tests::fake_claude_state();
        let script = st.cfg.root.join("fake-codex");
        let mut s = st.settings.get();
        s.codex_bin = script.to_string_lossy().into();
        st.settings.save(s).unwrap();
        (a.harness, a.model, a.session_id) = ("codex".into(), String::new(), Some("thread-1".into()));
        st.db.save_agent(&a).unwrap();
        let fake = |body: &str| {
            crate::fake_program::write(&script, format!("#!/bin/sh\ncat > /dev/null\n{body}\nexit 1\n"));
        };
        let resume = || async { run_process(&st, &a.id, "hi", "user", true, false, Arc::new(Notify::new()), true, &mut false).await.unwrap() };

        // Codex said what went wrong: that's the run's error, and the thread stays.
        fake(r#"echo '{"type":"error","message":"The model gpt-x is not supported"}'"#);
        assert!(matches!(resume().await, RunOutcome::Done { error: Some(e), killed: false } if e.contains("not supported")));
        // It just failed, saying nothing: the thread is gone, start a new one.
        fake("");
        assert!(matches!(resume().await, RunOutcome::StaleSession));
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_run_that_fails_logged_out_says_how_to_log_codex_in() {
        let (st, mut a) = crate::agents::tests::fake_claude_state();
        let script = st.cfg.root.join("fake-codex");
        let mut s = st.settings.get();
        s.codex_bin = script.to_string_lossy().into();
        st.settings.save(s).unwrap();
        (a.harness, a.model) = ("codex".into(), String::new());
        st.db.save_agent(&a).unwrap();
        for says in [
            r#"echo '{"type":"error","message":"Not logged in"}'"#,
            r#"echo '{"type":"turn.failed","error":{"message":"unexpected status 401 Unauthorized"}}'"#,
            r#"echo '{"type":"turn.failed","error":{"message":"Your refresh token has expired. Please log out and sign in again."}}'"#,
            "echo 'Not logged in' >&2",
        ] {
            crate::fake_program::write(&script, format!("#!/bin/sh\ncat > /dev/null\n{says}\nexit 1\n"));
            let RunOutcome::Done { error: Some(e), .. } = run_process(&st, &a.id, "hi", "user", true, false, Arc::new(Notify::new()), false, &mut false).await.unwrap() else { panic!("{says}: no error") };
            assert!(e.contains("run `codex login`") && !e.contains("claude"), "{says}: {e}");
            let shown = st.db.list_messages(&a.id, 50, None).unwrap().into_iter().rfind(|m| m.kind == "error").unwrap();
            assert_eq!(shown.content, e, "the chat shows it");
        }
    }

    /// Codex takes no images: Loft's markers reach it as plain text naming the file, and the marker token never does,
    /// so a Codex agent can't write a marker another agent's run would read as Loft's (#1264).
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn codex_gets_image_markers_as_paths_never_the_token() {
        let (st, mut a) = crate::agents::tests::fake_claude_state();
        let script = st.cfg.root.join("fake-codex");
        let got = st.cfg.root.join("codex-stdin");
        let mut s = st.settings.get();
        s.codex_bin = script.to_string_lossy().into();
        st.settings.save(s).unwrap();
        (a.harness, a.model) = ("codex".into(), String::new());
        st.db.save_agent(&a).unwrap();
        crate::fake_program::write(&script, format!("#!/bin/sh\ncat > '{}'\nexit 1\n", got.display()));
        let (img, video) = ("2f1c4a8e-1d7b-4c43-9a43-0f6f0d7c1a11.png", "2f1c4a8e-1d7b-4c43-9a43-0f6f0d7c1a12.mp4");
        let prompt = crate::uploads::prompt("look", &serde_json::json!({ "images": [img, video] }));
        let _ = run_process(&st, &a.id, &prompt, "user", true, false, Arc::new(Notify::new()), false, &mut false).await;
        let stdin = std::fs::read_to_string(&got).unwrap();
        assert_eq!(stdin, format!("look\n[Image attached: uploads/{img}]\n[Video attached: uploads/{video}]"));
        assert!(!stdin.contains(crate::uploads::mark()));
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stop_ends_a_codex_run_as_stopped() {
        let (st, mut a) = crate::agents::tests::fake_claude_state();
        let script = st.cfg.root.join("fake-codex");
        let started = st.cfg.root.join("codex-started");
        let mut s = st.settings.get();
        s.codex_bin = script.to_string_lossy().into();
        st.settings.save(s).unwrap();
        (a.harness, a.model) = ("codex".into(), String::new());
        st.db.save_agent(&a).unwrap();
        // A turn that never ends until it's stopped.
        let body = format!("#!/bin/sh\ncat > /dev/null\necho '{{\"type\":\"thread.started\",\"thread_id\":\"t-1\"}}'\ntouch '{}'\nwhile :; do sleep 0.05; done\n", started.display());
        crate::fake_program::write(&script, body);
        let kill = Arc::new(Notify::new());
        let stop = kill.clone();
        tokio::spawn(async move {
            while !started.exists() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            stop.notify_one();
        });
        let mut delivered = false;
        let run = run_process(&st, &a.id, "hi", "user", true, false, kill, false, &mut delivered);
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(30), run).await.expect("the Stop ended the run").unwrap();
        assert!(matches!(outcome, RunOutcome::Done { error: None, killed: true }));
    }

    #[test]
    fn mcp_servers_become_toml_overrides() {
        assert_eq!(toml(&json!({ "url": "http://x", "http_headers": { "A-B": "c" } })), r#"{"http_headers" = {"A-B" = "c"}, "url" = "http://x"}"#);
        assert_eq!(toml(&json!(["-y", "pkg"])), r#"["-y", "pkg"]"#);
    }

    #[test]
    fn loft_tools_run_unasked_and_the_users_only_where_allowed() {
        let st = crate::tasks::tests::state();
        let mut a = crate::tasks::tests::agent(&st, "Worker");
        a.mcp_servers = json!({ "gh": { "url": "http://gh" }, "fs": { "command": "npx", "args": ["fs"] }, "bad name": { "url": "http://x" } });
        a.allowed_tools = vec!["mcp__gh".into()];
        a.permission_mode = "auto".into();
        let o = mcp_overrides(&st, &a);
        let find = |n: &str| o.iter().find(|c| c.starts_with(&format!("mcp_servers.{n}="))).cloned().unwrap_or_default();
        assert!(find("loft").contains(r#""default_tools_approval_mode" = "approve""#), "{o:?}");
        assert!(find("gh").contains("approve"));
        assert!(find("fs").contains(r#""command" = "npx""#) && !find("fs").contains("approve"));
        assert_eq!(o.len(), 3, "a name Codex can't take is left out: {o:?}");
    }

    #[test]
    fn only_the_loft_server_gets_a_time_limit_of_its_own() {
        let st = crate::tasks::tests::state();
        let mut a = crate::tasks::tests::agent(&st, "Worker");
        a.mcp_servers = json!({ "gh": { "url": "http://gh" }, "fs": { "command": "npx", "args": ["fs"] } });
        a.permission_mode = "bypassPermissions".into();
        write_profile(&st, &a).unwrap();
        let profile: toml::Table = toml::from_str(&std::fs::read_to_string(profile_path(&st, &a.id)).unwrap()).unwrap();
        let limit = |n: &str| profile["mcp_servers"][n].get("tool_timeout_sec").and_then(|v| v.as_integer());
        assert_eq!(limit("loft"), Some(crate::agents::TOOL_WAIT.as_secs() as i64), "in seconds, as Codex reads it");
        assert_eq!((limit("gh"), limit("fs")), (None, None), "the user's servers stay as they set them");
    }

    #[test]
    fn shell_commands_lose_codexs_wrapper() {
        assert_eq!(unwrap_shell("/bin/zsh -lc ls"), "ls");
        assert_eq!(unwrap_shell("/bin/zsh -lc 'git status && echo '\\''hi'\\'''"), "git status && echo 'hi'");
        assert_eq!(unwrap_shell("cargo test"), "cargo test");
    }

    #[test]
    fn codex_items_read_as_claude_tool_calls() {
        let cmd = json!({ "id": "i1", "type": "command_execution", "command": "/bin/zsh -lc 'gh pr create --fill'", "aggregated_output": "https://github.com/o/r/pull/7\n", "exit_code": 0 });
        let (name, input) = as_tool(&cmd).unwrap();
        assert_eq!((name.as_str(), input["command"].as_str()), ("Bash", Some("gh pr create --fill")));
        assert_eq!(tool_output(&cmd), ("https://github.com/o/r/pull/7\n".to_string(), false));
        let failed = json!({ "type": "command_execution", "command": "false", "aggregated_output": "", "exit_code": 1 });
        assert_eq!(tool_output(&failed), ("(exit code 1)".to_string(), true));
        let mcp = json!({ "type": "mcp_tool_call", "server": "loft", "tool": "remember", "arguments": {}, "result": { "content": [{ "type": "text", "text": "saved" }] } });
        assert_eq!(as_tool(&mcp).unwrap().0, "mcp__loft__remember");
        assert_eq!(tool_output(&mcp).0, "saved");
        assert!(as_tool(&json!({ "type": "agent_message" })).is_none());
    }

    #[test]
    fn the_sandbox_follows_the_permission_mode() {
        assert_eq!(sandbox("plan"), "read-only");
        // Loft's kill and checkout guards don't run on Codex: Bypass keeps the sandbox.
        assert_eq!(sandbox("bypassPermissions"), "workspace-write");
        assert_eq!(sandbox("auto"), "workspace-write");
    }

    #[test]
    fn secrets_and_the_system_prompt_stay_off_codex_s_command_line() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Worker");
        let a = st.db.update_agent(&a.id, |a| {
            a.prompt = "Standing instructions: be careful\u{7f}".into();
            a.permission_mode = "bypassPermissions".into();
            a.mcp_servers = json!({
                "fs": { "command": "npx", "args": ["fs"], "env": { "API_KEY": "env-secret-123" } },
                "gh": { "url": "http://gh", "headers": { "Authorization": "Bearer header-secret-456" } },
            });
        }).unwrap().unwrap();
        let cmd = build_command(&st, &a, None, false).unwrap();
        let argv: Vec<String> = cmd.as_std().get_args().map(|s| s.to_string_lossy().into_owned()).collect();
        let line = argv.join(" ");
        // Any user of the machine reads argv with `ps`, and an agent's `pkill -f vite` would match the brief.
        let storage = st.cfg.storage_dir.to_string_lossy().to_string();
        for text in ["env-secret-123", "header-secret-456", "Standing instructions", "vite --host", "# Identity", "developer_instructions", "mcp_servers", "x-loft-instance", storage.as_str()] {
            assert!(!line.contains(text), "{text:?} is on codex's command line:\n{line}");
        }
        assert!(line.contains(r#"sandbox_mode="workspace-write""#), "Bypass keeps the sandbox: {line}");
        assert!(!line.contains("danger-full-access"), "{line}");
        let name = format!("loft-{}", a.id);
        assert_eq!(argv[..3], ["exec".to_string(), "--profile".into(), name.clone()], "{line}");

        // Codex gets all of it from the owner-only profile it reads by that name.
        let path = profile_path(&st, &a.id);
        let profile = std::fs::read_to_string(&path).unwrap();
        for text in ["env-secret-123", "header-secret-456", "Standing instructions", "vite --host", "# Identity"] {
            assert!(profile.contains(text), "{text:?} isn't in the profile:\n{profile}");
        }
        // The instance token is never written down: Codex reads it from the run's environment.
        assert!(profile.contains(r#""env_http_headers" = {"x-loft-instance" = "LOFT_INSTANCE_TOKEN"}"#), "{profile}");
        // TOML takes no raw DEL: it is escaped, so the profile parses.
        assert!(!profile.contains('\u{7f}') && profile.contains("be careful\\u007f"), "{profile}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }

        // A resumed run reads the same profile, given to `exec` before `resume` (Codex refuses it after).
        let resumed: Vec<String> = build_command(&st, &a, Some("t1"), false).unwrap().as_std().get_args().map(|s| s.to_string_lossy().into_owned()).collect();
        assert_eq!(resumed[..5], ["exec".to_string(), "--profile".into(), name.clone(), "resume".into(), "t1".into()], "{resumed:?}");
        assert_eq!(resumed.iter().filter(|x| *x == "--profile").count(), 1, "{resumed:?}");
    }

    #[tokio::test]
    async fn deleting_the_agent_removes_its_codex_profile() {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Worker");
        build_command(&st, &a, None, false).unwrap();
        assert!(profile_path(&st, &a.id).exists());
        let uri: axum::http::Uri = "/?purge_files=false".parse().unwrap();
        let opts = axum::extract::Query::try_from_uri(&uri).unwrap();
        let _ = crate::api::delete_agent(axum::extract::State(st.clone()), axum::extract::Path(a.id.clone()), opts).await.ok().unwrap();
        assert!(!profile_path(&st, &a.id).exists(), "its MCP secrets are left behind");

        // So does a shared copy that is no longer shared (org sync).
        let b = crate::tasks::tests::agent(&st, "Copy");
        let b = st.db.update_agent(&b.id, |x| x.shared_by = Some("alice".into())).unwrap().unwrap();
        build_command(&st, &b, None, false).unwrap();
        crate::org::remove_copy(&st, &b.id);
        assert!(st.db.get_agent(&b.id).unwrap().is_none());
        assert!(!profile_path(&st, &b.id).exists(), "the copy's MCP secrets are left behind");
    }
}
