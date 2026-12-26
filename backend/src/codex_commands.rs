//! The commands a Codex agent offers: Loft's own that work there, the user's Codex custom prompts and skills, and
//! Codex's interactive commands, which `codex exec` can't run. `codex exec` has no slash commands: a prompt is plain
//! text to it, so `prompt` turns a `/name` into what Codex acts on.
//!
//! Folders and formats are Codex's own (openai/codex): skills from `codex-rs/ext/skills/src/host_roots.rs`, custom
//! prompts from `core/src/custom_prompts.rs` and `tui/src/bottom_pane/prompt_args.rs`, as they were before Codex
//! dropped custom prompts (openai/codex#16115). Loft expands them itself, so they work on a newer Codex too.
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::commands::{Command, LOFT};
use crate::db::Agent;
use crate::state::AppState;

/// Codex's interactive commands (`codex-rs/tui/src/slash_command.rs`), without its debugging ones.
const TERMINAL: &[(&str, &str)] = &[
    ("agents", "Open the agent command center."),
    ("app", "Continue this session in the desktop app."),
    ("approve", "Approve one retry of a recent auto-review denial."),
    ("apps", "Manage apps."),
    ("archive", "Archive this session."),
    ("btw", "Start a side conversation."),
    ("cd", "Change the working directory."),
    ("compact", "Summarize the conversation to free up context."),
    ("config", "Configure Codex preferences."),
    ("copy", "Copy the last response or part of it."),
    ("daemon", "Manage the local background server."),
    ("daybreak", "Turn Daybreak on or off."),
    ("debug-config", "Show config layers for debugging."),
    ("delete", "Permanently delete this session."),
    ("diff", "Show the git diff, untracked files too."),
    ("dot", "Open your Dot conversation."),
    ("exit", "Exit Codex."),
    ("experimental", "Toggle experimental features."),
    ("export", "Export the conversation as markdown."),
    ("feedback", "Send logs to Codex's maintainers."),
    ("fork", "Fork the current chat."),
    ("goal", "Set or view the goal for a long-running task."),
    ("hooks", "View and manage lifecycle hooks."),
    ("ide", "Include the open files and selection from your IDE."),
    ("import", "Import setup and recent chats from Claude Code."),
    ("init", "Create an AGENTS.md file with instructions for Codex."),
    ("keymap", "Remap the terminal app's shortcuts."),
    ("logout", "Log out of Codex."),
    ("mcp", "List MCP tools."),
    ("memories", "Configure memory use and generation."),
    ("mention", "Mention a file."),
    ("new", "Start a new chat."),
    ("permissions", "Choose what Codex is allowed to do."),
    ("persistent", "Enable persistent mode."),
    ("pets", "Choose or hide the terminal pet."),
    ("plan", "Switch to Plan mode."),
    ("plugins", "Browse plugins."),
    ("presets", "Run or save reusable prompts."),
    ("ps", "List background terminals."),
    ("pwd", "Show the working directory."),
    ("quit", "Exit Codex."),
    ("raw", "Toggle raw scrollback mode."),
    ("rc", "Manage remote control."),
    ("recap", "Summarize the conversation now."),
    ("rename", "Rename the thread."),
    ("resume", "Resume a saved chat."),
    ("review", "Review the current changes and find issues."),
    ("setup-default-sandbox", "Set up the elevated agent sandbox."),
    ("side", "Start a side conversation."),
    ("skills", "Browse skills."),
    ("statusline", "Configure the status line."),
    ("stop", "Stop all background terminals."),
    ("subagents", "Switch between this session's subagents."),
    ("theme", "Choose a syntax highlighting theme."),
    ("title", "Configure the terminal title."),
    ("tui", "Choose the terminal app's mode."),
    ("usage", "View account usage."),
    ("vim", "Toggle Vim mode for the composer."),
    ("voice", "Start or stop voice."),
    ("warnings", "View warnings and diagnostic details."),
    ("worktree", "Continue in a new worktree."),
];

/// Loft's commands that don't work on Codex: it compacts by itself, and Loft lists only Claude Code's past sessions.
const NOT_ON_CODEX: [&str; 2] = ["compact", "resume"];

/// Why a command of `TERMINAL` can't run, with what to do instead where there is something.
fn reason(name: &str) -> String {
    match name {
        "compact" => "Codex compacts its context on its own. Use /clear for a fresh session.",
        "resume" => "Each run already continues this agent's session. Older ones open only in Codex's own terminal app.",
        "review" => "Codex runs it only in its own terminal app. Ask for a review in a message instead.",
        "permissions" => "Set the agent's permission mode in its settings instead.",
        "skills" => "Your Codex skills are in this menu, each under its own name.",
        _ => "Codex runs it only in its own terminal app, not in the headless mode Loft uses.",
    }
    .to_string()
}

struct Prompt {
    name: String,
    description: String,
    hint: String,
    body: String,
}

struct Skill {
    name: String,
    description: String,
}

/// The folder Codex takes as the user's home. Tests use their own.
fn home(state: &AppState) -> PathBuf {
    if cfg!(test) { state.cfg.storage_dir.clone() } else { dirs::home_dir().unwrap_or_default() }
}

/// The first `max` bytes of a regular file, as text.
fn read(path: &Path, max: u64) -> Option<String> {
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut out = vec![];
    std::fs::File::open(path).ok()?.take(max).read_to_end(&mut out).ok()?;
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// The most of a prompt, or of Codex's config, that is read.
const MAX_FILE: u64 = 1_000_000;
/// A `SKILL.md` is read only for the front matter it starts with.
const MAX_FRONT: u64 = 16_000;
/// The most characters of a description the menu takes.
const MAX_DESCRIPTION: usize = 1000;
/// Codex's own limits on its walk of a skills folder.
const MAX_DEPTH: usize = 6;
const MAX_FOLDERS: usize = 2000;
/// The most files, folders and links one walk looks at.
const MAX_ENTRIES: usize = 20_000;

/// The folders under `root` that hold a `SKILL.md`, in order. An agent writes in its workspace's skills, so the walk is
/// bounded: each real folder once, however many links lead to it, down to Codex's own limits. Dot folders are skipped.
fn skill_folders(root: &Path) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut left = MAX_ENTRIES;
    let mut out = vec![];
    let mut level = vec![root.to_path_buf()];
    for _ in 0..=MAX_DEPTH {
        let mut next = vec![];
        for dir in level {
            let Ok(real) = crate::sys::canonical(&dir) else { continue };
            if seen.len() >= MAX_FOLDERS || !seen.insert(real) {
                continue;
            }
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                if left == 0 {
                    break;
                }
                left -= 1;
                let name = e.file_name();
                if name == "SKILL.md" {
                    out.push(dir.clone());
                } else if !name.to_string_lossy().starts_with('.') && e.path().is_dir() {
                    next.push(e.path());
                }
            }
        }
        next.sort();
        level = next;
    }
    out.sort();
    out
}

/// The top-level `key: value` lines between the `---` lines a file starts with, and the text after them. A value may
/// go on over the indented lines below it (`description: >`). None without a closed block.
fn front_matter(text: &str) -> Option<(HashMap<String, String>, &str)> {
    let mut at = 0;
    let mut keys: HashMap<String, String> = HashMap::new();
    let mut last = String::new();
    for (i, line) in text.split_inclusive('\n').enumerate() {
        at += line.len();
        let t = line.trim();
        if i == 0 {
            if t != "---" {
                return None;
            }
        } else if t == "---" {
            for v in keys.values_mut() {
                let quoted = v.len() >= 2 && ['"', '\''].iter().any(|q| v.starts_with(*q) && v.ends_with(*q));
                if quoted {
                    *v = v[1..v.len() - 1].to_string();
                }
            }
            return Some((keys, &text[at..]));
        } else if line.starts_with([' ', '\t']) {
            if let Some(v) = keys.get_mut(&last).filter(|_| !t.is_empty()) {
                if !v.is_empty() {
                    v.push(' ');
                }
                v.push_str(t);
            }
        } else if let Some((k, v)) = t.split_once(':').filter(|_| !t.starts_with('#')) {
            last = k.trim().to_ascii_lowercase().replace('_', "-");
            let block = matches!(v.trim(), "|" | ">" | "|-" | ">-" | "|+" | ">+");
            keys.insert(last.clone(), if block { String::new() } else { v.trim().to_string() });
        }
    }
    None
}

/// The user's custom prompts: the `.md` files right in `prompts` in Codex's home.
fn prompts(codex_home: &Path) -> Vec<Prompt> {
    let mut out: Vec<Prompt> = std::fs::read_dir(codex_home.join("prompts"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            path.extension().filter(|x| x.eq_ignore_ascii_case("md"))?;
            let name = path.file_stem()?.to_str().filter(|n| !n.contains(char::is_whitespace))?.to_string();
            let text = read(&path, MAX_FILE)?;
            let (mut keys, body) = front_matter(&text).unwrap_or((HashMap::new(), &text));
            let hint = keys.remove("argument-hint").unwrap_or_else(|| arg_names(body).iter().map(|n| format!("{n}=…")).collect::<Vec<_>>().join(" "));
            Some(Prompt { name, description: keys.remove("description").unwrap_or_default().chars().take(MAX_DESCRIPTION).collect(), hint, body: body.to_string() })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The folders Codex reads skills from, for a run in `workspace`: the project's first (from the workspace up to its
/// git repo's root, or the workspace alone outside one), then the user's, Codex's bundled ones and the machine's.
fn skill_roots(codex_home: &Path, home: &Path, workspace: &Path) -> Vec<PathBuf> {
    let up = workspace.ancestors().position(|d| d.join(".git").exists()).unwrap_or(0);
    let mut out: Vec<PathBuf> = workspace.ancestors().take(up + 1).flat_map(|d| [d.join(".agents/skills"), d.join(".codex/skills")]).collect();
    out.extend([codex_home.join("skills"), home.join(".agents/skills"), codex_home.join("skills/.system")]);
    if cfg!(unix) {
        out.push("/etc/codex/skills".into());
    }
    out
}

/// The names and paths of the skills the user turned off in Codex's config (`[[skills.config]]`, `enabled = false`).
fn skills_off(codex_home: &Path) -> Vec<String> {
    let config: toml::Table = read(&codex_home.join("config.toml"), MAX_FILE).and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
    let list = config.get("skills").and_then(|s| s.get("config")).and_then(|c| c.as_array());
    let off = list.into_iter().flatten().filter(|c| c.get("enabled").and_then(|e| e.as_bool()) == Some(false));
    off.filter_map(|c| c.get("name").or(c.get("path"))?.as_str().map(String::from)).collect()
}

/// The skills Codex loads: each `SKILL.md` with a description, by its `name` or its folder's. The first of a name wins,
/// as in Codex. One whose name Codex can't read in a `$name` mention is left out.
fn skills(codex_home: &Path, home: &Path, workspace: &Path) -> Vec<Skill> {
    let off = skills_off(codex_home);
    let mut out: Vec<Skill> = vec![];
    for root in skill_roots(codex_home, home, workspace) {
        for dir in skill_folders(&root) {
            let path = dir.join("SKILL.md");
            let Some(text) = read(&path, MAX_FRONT) else { continue };
            let Some((mut keys, _)) = front_matter(&text) else { continue };
            let folder = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let name = keys.remove("name").filter(|n| !n.is_empty()).unwrap_or(folder);
            let Some(description) = keys.remove("description").filter(|d| !d.is_empty()) else { continue };
            // `prompts:` is the custom prompts'.
            let mentionable = !name.is_empty() && !name.to_ascii_lowercase().starts_with("prompts:") && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':'));
            if mentionable && !off.iter().any(|o| *o == name || Path::new(o) == path) && !out.iter().any(|s| s.name == name) {
                out.push(Skill { name, description: description.chars().take(MAX_DESCRIPTION).collect() });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn is_loft(name: &str) -> bool {
    LOFT.iter().any(|(n, _)| *n == name)
}

/// What a Loft command does on Codex, where that differs from Claude Code.
fn loft_description(a: &Agent, name: &str, usual: &str) -> String {
    match name {
        "model" => {
            let names: Vec<String> = crate::harness::models(a.harness()).into_iter().map(|m| if m.id.is_empty() { m.label } else { m.id }).collect();
            format!("Show or switch the model. Choices: {}.", names.join(", "))
        }
        "effort" => format!("Show or set how hard the model thinks: /effort high. Choices: {}, default.", crate::harness::efforts(a.harness(), &a.model).join(", ")),
        "cost" => "Show the week's spend across agents. Codex doesn't report its own.".into(),
        "status" => "Show usage like /cost. Codex's plan limits aren't in it.".into(),
        "login" => "Show whether Codex is logged in and how to log in.".into(),
        _ => usual.into(),
    }
}

/// The menu of a Codex agent: Loft's commands, then the user's custom prompts and skills, then Codex's own that only
/// its terminal app runs.
pub fn list(state: &AppState, a: &Agent) -> Vec<Command> {
    let codex_home = crate::codex::codex_home(state);
    let mut out: Vec<Command> = LOFT
        .iter()
        .filter(|(n, _)| !NOT_ON_CODEX.contains(n))
        .map(|(n, d)| Command { name: format!("/{n}"), description: loft_description(a, n, d), tag: "loft", reason: None, args: None })
        .collect();
    for p in prompts(&codex_home) {
        let description = if p.description.is_empty() { "A Codex custom prompt.".into() } else { p.description };
        out.push(Command { name: format!("/prompts:{}", p.name), description, tag: "passthrough", reason: None, args: (!p.hint.is_empty()).then_some(p.hint) });
    }
    for s in skills(&codex_home, &home(state), &crate::agents::workspace(state, &a.id)).into_iter().filter(|s| !is_loft(&s.name.to_ascii_lowercase())) {
        out.push(Command { name: format!("/{}", s.name), description: s.description, tag: "passthrough", reason: None, args: None });
    }
    for (n, d) in TERMINAL {
        let name = format!("/{n}");
        // A skill of the same name is the one that runs.
        if !out.iter().any(|c| c.name == name) {
            out.push(Command { name, description: d.to_string(), tag: "terminal", reason: Some(reason(n)), args: None });
        }
    }
    out
}

/// What Codex gets for `text`: a custom prompt expanded with its arguments, a skill as the `$name` mention Codex loads
/// it by, and any other text as it is. A command Codex can't run here is an error, never sent as text.
pub fn prompt(state: &AppState, a: &Agent, text: &str) -> Result<String> {
    let Some(line) = text.strip_prefix('/') else { return Ok(text.into()) };
    let (name, rest) = line.split_at(line.find(char::is_whitespace).unwrap_or(line.len()));
    let codex_home = crate::codex::codex_home(state);
    if let Some(wanted) = name.strip_prefix("prompts:") {
        let all = prompts(&codex_home);
        // The composer may have lowercased the name.
        let Some(p) = all.iter().find(|p| p.name == wanted).or_else(|| all.iter().find(|p| p.name.eq_ignore_ascii_case(wanted))) else {
            bail!("Codex has no custom prompt named {wanted} in {}.", codex_home.join("prompts").display());
        };
        let text = expand(&p.body, rest).map_err(|e| anyhow::anyhow!("/{name}: {e}"))?;
        // A prompt that itself starts with a `/` is text: the line break keeps it from being read as a command again.
        return Ok(if text.starts_with('/') { format!("\n{text}") } else { text });
    }
    let lower = name.to_ascii_lowercase();
    if !is_loft(&lower) {
        let all = skills(&codex_home, &home(state), &crate::agents::workspace(state, &a.id));
        if let Some(s) = all.iter().find(|s| s.name == name).or_else(|| all.iter().find(|s| s.name.eq_ignore_ascii_case(name))) {
            return Ok(format!("${}{rest}", s.name));
        }
    }
    if TERMINAL.iter().any(|(n, _)| *n == lower) {
        bail!("/{lower} can't run here. {}", reason(&lower));
    }
    if is_loft(&lower) {
        bail!("/{lower} is Loft's own command, not Codex's: run it from the chat's / menu.");
    }
    Ok(text.into())
}

/// `args` cut into words as a shell does: quotes keep spaces, and a backslash keeps the next character (in double
/// quotes, only one that is special there: `"C:\new"` stays whole). With a quote left open (an apostrophe in plain text), cut at spaces alone, so nothing typed is lost.
fn words(args: &str) -> Vec<String> {
    let mut out = vec![];
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = args.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (Some('"'), '\\') if !chars.peek().is_some_and(|n| matches!(n, '"' | '\\' | '$' | '`')) => word.get_or_insert_default().push(c),
            (None | Some('"'), '\\') => word.get_or_insert_default().extend(chars.next()),
            (None, c) if c.is_whitespace() => out.extend(word.take()),
            (_, c) => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return args.split_whitespace().map(String::from).collect();
    }
    out.extend(word);
    out
}

/// The length of the `NAME` a placeholder's text starts with (`[A-Z][A-Z0-9_]*`), 0 when it starts with none.
fn name_len(s: &str) -> usize {
    if !s.starts_with(|c: char| c.is_ascii_uppercase()) {
        return 0;
    }
    s.find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')).unwrap_or(s.len())
}

/// The named placeholders of a prompt (`$FILE`), once each, in order. `$$FILE` is no placeholder, and `$ARGUMENTS` is
/// all the arguments.
fn arg_names(body: &str) -> Vec<&str> {
    let mut out = vec![];
    for (i, _) in body.match_indices('$').filter(|(i, _)| !body[..*i].ends_with('$')) {
        let name = &body[i + 1..][..name_len(&body[i + 1..])];
        if !name.is_empty() && name != "ARGUMENTS" && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// A custom prompt's text with its arguments, as Codex's terminal app expanded it: with named placeholders each is
/// given as `NAME=value`, else `$1` to `$9` are the words and `$ARGUMENTS` all of them. `$$` stays as it is.
fn expand(body: &str, args: &str) -> Result<String, String> {
    let words = words(args);
    let names = arg_names(body);
    let mut named: HashMap<&str, &str> = HashMap::new();
    if !names.is_empty() {
        for w in &words {
            match w.split_once('=') {
                Some((k, v)) if !k.is_empty() => named.insert(k, v),
                // A `#` tag or a link to a Loft issue or saved item is no argument: Loft describes it after the prompt.
                _ if ["#", "/issues/", "/tasks/", "/saved/", "loft://task/"].iter().any(|l| w.contains(l)) => continue,
                _ => return Err(format!("expected NAME=value but found '{w}'. Put a value with spaces in double quotes.")),
            };
        }
        let missing: Vec<&str> = names.iter().copied().filter(|n| !named.contains_key(n)).collect();
        if !missing.is_empty() {
            return Err(format!("missing {}. Give each as NAME=value, with a value with spaces in double quotes.", missing.join(", ")));
        }
    }
    let mut out = String::new();
    let mut rest = body;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let name = &rest[..name_len(rest)];
        if rest.starts_with('$') {
            out.push_str("$$");
            rest = &rest[1..];
            // `$$FILE` stays whole.
            continue;
        }
        if !names.is_empty() {
            match named.get(name) {
                Some(v) if !name.is_empty() => out.push_str(v),
                _ => out.push_str(&format!("${name}")),
            }
            rest = &rest[name.len()..];
        } else if let Some(n) = rest.chars().next().and_then(|c| c.to_digit(10)).filter(|n| *n > 0) {
            out.push_str(words.get(n as usize - 1).map_or("", |w| w));
            rest = &rest[1..];
        } else if let Some(after) = rest.strip_prefix("ARGUMENTS") {
            out.push_str(&words.join(" "));
            rest = after;
        } else {
            out.push('$');
        }
    }
    Ok(out + rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Codex agent, with a fake Codex home (`.codex`), user home and workspace in the test's storage folder.
    fn codex_agent() -> (AppState, Agent) {
        let st = crate::tasks::tests::state();
        let a = crate::tasks::tests::agent(&st, "Worker");
        let a = st.db.update_agent(&a.id, |a| (a.harness, a.model) = ("codex".into(), String::new())).unwrap().unwrap();
        (st, a)
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn skill(dir: PathBuf, description: &str) {
        write(dir.join("SKILL.md"), &format!("---\ndescription: {description}\n---\nbody"));
    }

    #[test]
    fn the_menu_has_lofts_commands_codexs_prompts_and_skills_and_its_terminal_ones() {
        let (st, a) = codex_agent();
        let s = &st.cfg.storage_dir;
        write(s.join(".codex/prompts/ship.md"), "---\ndescription: \"Ship a branch\"\nargument-hint: BRANCH=<name>\n---\nShip $BRANCH");
        write(s.join(".codex/prompts/plain.md"), "Say hi");
        write(s.join(".codex/prompts/notes.txt"), "not a prompt");
        write(s.join(".codex/skills/old/SKILL.md"), "---\nname: tidy\ndescription: >\n  Tidy the\n  imports\n---\nbody");
        skill(s.join(".agents/skills/release-notes"), "Write release notes");
        skill(s.join(".codex/skills/.system/imagegen"), "Make images");
        skill(s.join(".codex/skills/.hidden/secret"), "Never listed");
        write(s.join(".agents/skills/broken/SKILL.md"), "no front matter: Codex refuses it");
        skill(crate::agents::workspace(&st, &a.id).join(".agents/skills/house-rules"), "This project's rules");

        let menu = list(&st, &a);
        let find = |n: &str| menu.iter().find(|c| c.name == n).unwrap_or_else(|| panic!("{n} isn't in the menu"));
        let own: Vec<_> = menu.iter().filter(|c| c.tag == "passthrough").map(|c| (c.name.as_str(), c.description.as_str())).collect();
        let etc: Vec<_> = own.iter().filter(|(n, _)| !["/house-rules", "/imagegen", "/release-notes", "/tidy"].contains(n) && !n.starts_with("/prompts:")).collect();
        assert!(etc.is_empty() || Path::new("/etc/codex/skills").exists(), "{etc:?}");
        for want in [
            ("/prompts:plain", "A Codex custom prompt."),
            ("/prompts:ship", "Ship a branch"),
            ("/house-rules", "This project's rules"),
            ("/imagegen", "Make images"),
            ("/release-notes", "Write release notes"),
            ("/tidy", "Tidy the imports"),
        ] {
            assert!(own.contains(&want), "{want:?} isn't in {own:?}");
        }
        assert_eq!((find("/prompts:ship").args.as_deref(), find("/prompts:plain").args.as_deref()), (Some("BRANCH=<name>"), None));

        // Codex's interactive commands, each with a reason; Loft's /compact and /resume don't work here.
        for n in ["/compact", "/resume", "/review", "/init", "/diff"] {
            assert_eq!(find(n).tag, "terminal", "{n}");
            assert!(find(n).reason.as_deref().is_some_and(|r| !r.is_empty()), "{n}");
        }
        assert!(!menu.iter().any(|c| ["/code-review", "/dataviz", "/doctor"].contains(&c.name.as_str())), "none of Claude Code's");
        for n in ["/clear", "/model", "/effort", "/status", "/login", "/grill"] {
            assert_eq!(find(n).tag, "loft", "{n}");
        }
        let mut names: Vec<_> = menu.iter().map(|c| &c.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), menu.len(), "no name twice");
    }

    #[test]
    fn lofts_commands_describe_codexs_choices() {
        let (st, a) = codex_agent();
        let menu = list(&st, &a);
        let text = |n: &str| menu.iter().find(|c| c.name == n).unwrap().description.clone();
        for m in crate::harness::models("codex") {
            assert!(text("/model").contains(if m.id.is_empty() { &m.label } else { &m.id }), "{}", text("/model"));
        }
        for e in crate::harness::efforts("codex", &a.model) {
            assert!(text("/effort").contains(&e), "{}", text("/effort"));
        }
        for n in ["/model", "/effort", "/cost", "/status", "/login"] {
            assert!(!["sonnet", "opus", "Claude"].iter().any(|w| text(n).contains(w)), "{}", text(n));
        }
    }

    #[test]
    fn a_skill_turned_off_in_codexs_config_is_left_out() {
        let (st, a) = codex_agent();
        let s = &st.cfg.storage_dir;
        skill(s.join(".agents/skills/by-name"), "x");
        skill(s.join(".agents/skills/by-path"), "x");
        skill(s.join(".agents/skills/kept"), "x");
        let by_path = serde_json::json!(s.join(".agents/skills/by-path/SKILL.md"));
        write(s.join(".codex/config.toml"), &format!("[[skills.config]]\nname = \"by-name\"\nenabled = false\n[[skills.config]]\npath = {by_path}\nenabled = false\n[[skills.config]]\nname = \"kept\"\nenabled = true\n"));
        let names: Vec<_> = list(&st, &a).into_iter().map(|c| c.name).collect();
        assert!(names.contains(&"/kept".into()) && !names.contains(&"/by-name".into()) && !names.contains(&"/by-path".into()));
    }

    /// An agent writes these files itself, so nothing in them may keep Loft busy.
    #[cfg(unix)]
    #[test]
    fn linked_folders_and_big_files_in_a_workspace_dont_slow_the_scan() {
        let (st, a) = codex_agent();
        let root = crate::agents::workspace(&st, &a.id).join(".agents/skills");
        // 12 links a level to the next folder, 6 levels deep: 12^6 paths to `end`.
        let away = st.cfg.storage_dir.join("away");
        for i in 0..6 {
            let (from, to) = (if i == 0 { root.clone() } else { away.join(i.to_string()) }, if i == 5 { away.join("end") } else { away.join((i + 1).to_string()) });
            std::fs::create_dir_all(&from).unwrap();
            std::fs::create_dir_all(&to).unwrap();
            for l in 0..12 {
                std::os::unix::fs::symlink(&to, from.join(format!("l{l}"))).unwrap();
            }
        }
        write(away.join("end/SKILL.md"), &format!("---\nname: deep\ndescription: >\n{}\n---\n{}", "  word\n".repeat(2000), "x".repeat(3_000_000)));
        for n in ["Clear", "prompts:ship"] {
            write(root.join(n.replace(':', "-")).join("SKILL.md"), &format!("---\nname: {n}\ndescription: Not Loft's\n---\n"));
        }
        let started = std::time::Instant::now();
        let menu = list(&st, &a);
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
        let deep: Vec<_> = menu.iter().filter(|c| c.name == "/deep").collect();
        assert!(deep.len() == 1 && deep[0].description.chars().count() == MAX_DESCRIPTION, "{}", deep.len());
        assert!(!menu.iter().any(|c| c.name == "/Clear" || c.name == "/prompts:ship"), "no skill passes for one of Loft's or a prompt");
    }

    #[test]
    fn a_skill_named_like_a_terminal_command_runs_and_one_of_lofts_stays_lofts() {
        let (st, a) = codex_agent();
        skill(st.cfg.storage_dir.join(".agents/skills/review"), "Our review");
        skill(st.cfg.storage_dir.join(".agents/skills/status"), "Shadowed");
        let menu = list(&st, &a);
        let tags = |n: &str| menu.iter().filter(|c| c.name == n).map(|c| c.tag).collect::<Vec<_>>();
        assert_eq!((tags("/review"), tags("/status")), (vec!["passthrough"], vec!["loft"]));
        assert_eq!(prompt(&st, &a, "/review the diff").unwrap(), "$review the diff");
    }

    #[test]
    fn only_a_known_command_is_changed_and_a_terminal_one_is_refused() {
        let (st, a) = codex_agent();
        for text in ["hello", "/usr/bin is odd", "what does /compact do", "/"] {
            assert_eq!(prompt(&st, &a, text).unwrap(), text);
        }
        for text in ["/compact", "/Compact now", "/diff", "/init", "/resume"] {
            assert!(prompt(&st, &a, text).unwrap_err().to_string().contains("can't run here"), "{text}");
        }
        assert!(prompt(&st, &a, "/model gpt").unwrap_err().to_string().contains("Loft's own"));
        assert!(prompt(&st, &a, "/prompts:nope").unwrap_err().to_string().contains("no custom prompt named nope"));
    }

    #[test]
    fn a_prompt_is_found_in_any_case_and_its_text_is_never_read_as_a_command_again() {
        let (st, a) = codex_agent();
        write(st.cfg.storage_dir.join(".codex/prompts/Fix.md"), "/compact is what $1 is about");
        let once = prompt(&st, &a, "/prompts:fix this").unwrap();
        assert_eq!(once, "\n/compact is what this is about");
        assert_eq!(prompt(&st, &a, &once).unwrap(), once);
    }

    #[test]
    fn prompts_expand_as_in_codexs_terminal_app() {
        let ok = |body: &str, args: &str| expand(body, args).unwrap();
        assert_eq!(ok("Review $1 for $2$3", r#"src/a.rs "two words""#), "Review src/a.rs for two words");
        assert_eq!(ok("Do: $ARGUMENTS!", r#"a  "b c" d"#), "Do: a b c d!");
        assert_eq!(ok("Do: $ARGUMENTS", "don't lose this"), "Do: don't lose this", "an apostrophe is no open quote");
        assert_eq!(ok("$1", r#""C:\new \"x\" \\ \$HOME""#), r#"C:\new "x" \ $HOME"#, "a shell's escapes in double quotes");
        assert_eq!(ok("$USER on $BRANCH, $USER", r#"BRANCH=main USER="Ann Lee""#), "Ann Lee on main, Ann Lee");
        assert_eq!(ok("$$USER costs $5 and $x", ""), "$$USER costs  and $x");
        assert_eq!(ok("$A then $$A and $1 é$A", "A=1"), "1 then $$A and $1 é1");
        assert!(expand("$USER on $BRANCH", "USER=x").unwrap_err().contains("missing BRANCH"));
        assert_eq!(ok("$A", "#18 A=#2 octo/web#3 http://mac:7420/issues/x"), "#2", "tags and issue links are no arguments");
        assert!(expand("$USER", "x").unwrap_err().contains("found 'x'"));
    }

    /// What a fake Codex reads on stdin when the user sends `text`, or the error the run ends with.
    #[cfg(unix)]
    async fn codex_gets(st: &AppState, a: &Agent, text: &str) -> Result<String> {
        let (script, got) = (st.cfg.root.join("fake-codex"), st.cfg.root.join("codex-stdin"));
        let _ = std::fs::remove_file(&got);
        crate::fake_program::write(&script, format!("#!/bin/sh\ncat > '{}'\necho '{{\"type\":\"turn.completed\",\"usage\":{{}}}}'\n", got.display()));
        let mut s = st.settings.get();
        s.codex_bin = script.to_string_lossy().into();
        st.settings.save(s).unwrap();
        crate::codex::run_process(st, &a.id, text, "user", true, false, Default::default(), false, &mut false).await?;
        Ok(std::fs::read_to_string(&got)?)
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn codex_gets_the_expanded_prompt_the_skills_mention_and_never_a_terminal_command() {
        let (st, a) = codex_agent();
        let s = &st.cfg.storage_dir;
        write(s.join(".codex/prompts/ship.md"), "---\ndescription: Ship\n---\nShip $BRANCH to $TARGET.");
        skill(s.join(".agents/skills/release-notes"), "Write release notes");
        assert_eq!(codex_gets(&st, &a, r#"/prompts:ship BRANCH=fix/1 TARGET="the main branch""#).await.unwrap(), "Ship fix/1 to the main branch.");
        assert_eq!(codex_gets(&st, &a, "/release-notes for v2").await.unwrap(), "$release-notes for v2");
        assert!(codex_gets(&st, &a, "/compact").await.unwrap_err().to_string().contains("compacts its context on its own"));
        assert!(!st.cfg.root.join("codex-stdin").exists(), "Codex isn't started for it");
    }

    /// Loft puts a reply's quote before a message, and its attachments, issue header and tags after it.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_command_runs_with_a_reply_an_issue_link_and_a_file_around_it() {
        let (st, a) = codex_agent();
        let s = &st.cfg.storage_dir;
        write(s.join(".codex/prompts/fix.md"), "Fix: $ARGUMENTS.");
        write(s.join(".codex/prompts/ship.md"), "Ship $BRANCH.");
        skill(s.join(".agents/skills/release-notes"), "Write release notes");
        let (script, got) = (st.cfg.root.join("fake-codex"), st.cfg.root.join("codex-stdin"));
        crate::fake_program::write(&script, format!("#!/bin/sh\ncat > '{}'\necho '{{\"type\":\"turn.completed\",\"usage\":{{}}}}'\n", got.display()));
        let mut set = st.settings.get();
        set.codex_bin = script.to_string_lossy().into();
        st.settings.save(set).unwrap();
        let said = st.db.add_message(&a.id, None, "assistant", "text", "Done.", serde_json::json!({})).unwrap().id;
        let task = crate::tasks::create(&st, &serde_json::json!({ "title": "Login bug" }), "user").unwrap().0.id;
        let image = "2f1c4a8e-1d7b-4c43-9a43-0f6f0d7c1a11.png";
        let quoted = serde_json::json!({ "reply_to": crate::reply::reply_meta(&st, &a, said).map_err(|e| e.1).unwrap() });
        // What Codex was sent for a message with `meta`, and the last error in the chat.
        let sent = async |text: &str, meta: serde_json::Value| {
            let _ = std::fs::remove_file(&got);
            crate::agents::enqueue_chat(&st, &a.id, text.into(), meta);
            for _ in 0..500 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                if !crate::agents::is_running(&st, &a.id) {
                    break;
                }
            }
            let error = st.db.list_messages(&a.id, 50, None).unwrap().into_iter().rfind(|m| m.kind == "error").map(|m| m.content);
            (std::fs::read_to_string(&got).unwrap_or_default(), error.unwrap_or_default())
        };
        let (stdin, _) = sent("/prompts:fix login", quoted.clone()).await;
        assert!(stdin.contains("> Done.") && stdin.contains("\n\nFix: login."), "{stdin}");
        let (stdin, _) = sent("/release-notes v2", quoted.clone()).await;
        assert!(stdin.contains("> Done.") && stdin.contains("\n\n$release-notes v2"), "{stdin}");
        let refs = serde_json::json!({ "task_refs": [task], "images": [image] });
        let (stdin, _) = sent("/prompts:fix login", refs.clone()).await;
        assert!(stdin.contains(&format!("Fix: login.\n[Image attached: uploads/{image}]\n\n")) && stdin.contains(&task), "{stdin}");
        let (stdin, error) = sent(&format!("/prompts:ship BRANCH=x /issues/{task}"), refs).await;
        assert!(stdin.starts_with("Ship x.\n") && error.is_empty(), "{stdin} {error}");
        let (stdin, error) = sent("/compact", quoted).await;
        assert!(stdin.is_empty() && error.contains("/compact can't run here"), "{stdin} {error}");
    }
}
