//! The checkout scan: the folders a command changes, as its `cd`s leave the shell.

use std::path::{Component, Path, PathBuf};

use super::*;

/// A command that changes the checkout in `folder`.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Change {
    pub folder: PathBuf,
    /// The simple command that does it, as its words.
    pub command: String,
}

impl Change {
    /// Whether Loft couldn't check the command (`TOO_COMPLEX`), or the program it runs (`VARIABLE`, `VARIABLE_HERE`).
    pub(super) fn unchecked(&self) -> bool {
        self.command.starts_with(TOO_COMPLEX) || self.variable() || self.refused()
    }

    /// Whether the command runs a program from a variable outside the agent's workspace: Loft asks (`VARIABLE`).
    pub(super) fn variable(&self) -> bool {
        self.command.starts_with(VARIABLE)
    }

    /// Whether it runs one in the agent's workspace: the hook refuses it without asking (`VARIABLE_HERE`).
    pub(super) fn refused(&self) -> bool {
        self.command.starts_with(VARIABLE_HERE)
    }
}

/// Package manager commands that build or install into the folder they run in.
pub(super) const PM_CHANGES: &[&str] = &["install", "i", "ci", "add", "remove", "rm", "uninstall", "update", "up", "build"];
/// Git's options before the subcommand whose value is the next word.
pub(super) const GIT_VALUED: &[&str] = &["-C", "-c", "--work-tree", "--git-dir", "--namespace", "--config-env", "--super-prefix", "--attr-source"];
/// Builtins, besides those `literal_program` refuses, that set a variable one of their words names (`printf -v M x`).
const SETTERS: &[&str] = &[
    "printf", "print", "let", "getopts", "mapfile", "readarray", "wait", "integer", "float", "private", "nameref", "vared", "zparseopts",
    "zformat", "zregexparse", "zstat", "stat", "strftime", "sysread", "sysopen", "zsocket", "zselect", "zpty", "zcurses", "ztie", "pcre_match",
];
/// cargo commands that write into the folder (`target/`, `Cargo.lock`).
pub(super) const CARGO_CHANGES: &[&str] = &["build", "b", "run", "r", "test", "t", "check", "c", "clean", "update", "install", "add", "remove"];

/// Where a command runs, as the commands before it leave it: its folder (None when the guard can't tell, as after
/// `cd "$dir"`), the folder before the last `cd` (for `cd -`) and the `pushd` stack. A `cd -` or `popd` past what the
/// command set goes to where it started: the agent's own folder, which may be inside the user's checkout.
#[derive(Clone, Default)]
pub(super) struct Dirs {
    pub(super) start: Option<PathBuf>,
    pub(super) cwd: Option<PathBuf>,
    pub(super) old: Option<PathBuf>,
    pub(super) stack: Vec<Option<PathBuf>>,
    /// The folders git doesn't look in or above for a repository, from a folder below one (GIT_CEILING_DIRECTORIES).
    pub(super) ceiling: Vec<PathBuf>,
    /// The shell has `cd`'d (or `pushd`/`popd`'d) since the command began.
    pub(super) moved: bool,
    /// The folders an earlier command of the line set `GIT_DIR` or `GIT_WORK_TREE` to (`export GIT_DIR=x/.git`): git uses them.
    pub(super) git_env: Vec<PathBuf>,
    /// An earlier command of the line set `GIT_DIR` or `GIT_WORK_TREE` to a folder the guard can't place
    /// (`export GIT_DIR=$X`): git may use any repository.
    pub(super) git_env_unknown: bool,
    /// The work the whole command has taken so far, shared by every copy: see `MAX_WORK`.
    pub(super) work: std::rc::Rc<std::cell::Cell<usize>>,
    /// Other folders the shell may be in: where it was before a `cd` that may not have run (`false && cd x`), and the
    /// literal start of a folder the guard can't name (`cd ~/dev/lo*/` may be anywhere in `~/dev`).
    pub(super) maybe: Vec<PathBuf>,
    /// A `cd` went to a folder with no literal start (`cd $X`, `cd "$(…)"`) from this one: a change after it may be in
    /// any checkout, and asks from there, naming that `cd`.
    pub(super) blind: Option<Blind>,
    /// The `blind` and `maybe` a `cd` to an absolute path cleared, which a `cd -` right back brings back. A later move
    /// that surely runs drops it; one that may not keeps it.
    pub(super) cleared: Option<(Option<Blind>, Vec<PathBuf>)>,
    /// The text being followed may not run (`false && eval 'cd x'`): a move in it may leave the shell where it was.
    pub(super) unsure: bool,
    /// The text being followed may run later or more than once (`for …; do eval "cd $W"; done`): see `Cmd::later`.
    pub(super) later: bool,
    /// Other folders a `cd -` may go back to: the `old` a move that may not have run replaced (`cd x; [ -d b ] &&
    /// cd b; cd -` goes back to where it was before `cd x` when `b` is missing). A move that surely runs drops them.
    pub(super) olds: Vec<PathBuf>,
    /// The variables a command surely set to a literal folder (`W=/x/clone; cd $W/backend`), by name: see `note`.
    pub(super) vars: Vec<(String, String)>,
    /// The variables a command surely set to a literal command (`M="uv run x.py"; $M a`), by name: see `with_program`.
    pub(super) programs: Vec<(String, String)>,
    /// The folder the agents' workspaces are in (Loft's ceiling): empty when Loft didn't run the command.
    pub(super) storage: PathBuf,
    /// Every name the command has used so far other than to read it (`W=x`, `read W`, `X='W=1'`), shared by every copy.
    pub(super) named: std::rc::Rc<std::cell::RefCell<std::collections::HashSet<String>>>,
    /// A command may have set a variable the guard can't name (`read $N`, `source x`): no variable is known after it.
    pub(super) blurred: std::rc::Rc<std::cell::Cell<bool>>,
    /// A function took the name of a builtin the guard follows (`cd() { builtin cd x; }`): from where, and that command.
    /// Like `blind`, a change after it asks, but no `cd` clears it.
    pub(super) redefined: Option<Blind>,
    /// The text of each `trap` set so far: it may run at any later point (`DEBUG`, `ERR`, a signal, `EXIT`).
    pub(super) traps: Vec<String>,
    /// The functions defined so far with a `{ … }` body, by name, with the body's work and how many `$`s it has: a
    /// call runs the body where the shell is then.
    pub(super) functions: Vec<(String, std::rc::Rc<[Cmd]>, usize, usize)>,
}

/// The folder a `cd` the guard can't place left, and that `cd`.
pub(super) type Blind = (PathBuf, String);

impl Dirs {
    /// `path` from the current folder; an absolute one (`/x`, `~/x`, `$HOME/x`) even when that is unknown. With `..`
    /// after a link going up from where the link points, as git and the kernel do.
    pub(super) fn at(&self, path: &str) -> Option<PathBuf> {
        self.resolve(path, true)
    }

    /// The same with `..` folded as text, as the shell does for `cd` and Node does for a path it is given.
    pub(super) fn at_text(&self, path: &str) -> Option<PathBuf> {
        self.resolve(path, false)
    }

    pub(super) fn resolve(&self, path: &str, physical: bool) -> Option<PathBuf> {
        // `~+` is the current folder.
        if let Some(rest) = path.strip_prefix("~+").filter(|r| r.is_empty() || r.starts_with('/')) {
            return resolve(self.cwd.as_deref()?, &format!(".{rest}"), physical);
        }
        let absolute = path.starts_with(['/', '~']) || path.starts_with("$HOME") || path.starts_with("${HOME}");
        resolve(if absolute { Path::new("/") } else { self.cwd.as_deref()? }, path, physical)
    }

    /// Moves to `to`. Leaving a folder the guard couldn't tell keeps the last one it could as `old`.
    pub(super) fn cd(&mut self, to: Option<PathBuf>) {
        if let Some(from) = std::mem::replace(&mut self.cwd, to) {
            self.old = Some(from);
        }
    }

    /// The shell is in a folder the guard can't tell (`cd "$dir"`, `cd +1`). The one it left stays among the places a
    /// command then asks about.
    pub(super) fn lose(&mut self) {
        self.cd(None);
    }

    /// `env -C <folder>` for each of `chdir`: a relative one goes from the one before. A known variable is followed where
    /// the command runs in the text's order (`follow`), as for `cd $W`; any other expansion is as after `cd $X`, named
    /// by `env`, the words that do it.
    pub(super) fn enter(&mut self, chdir: &[&str], follow: bool, env: &str) {
        for d in chdir {
            let known = self.known(d).filter(|_| follow);
            let d = known.as_deref().unwrap_or(d);
            if folder_expands(d) {
                self.unplace(d, env);
                self.cwd = None;
            } else {
                self.cwd = self.at(d);
            }
        }
    }

    /// `GIT_DIR` or `GIT_WORK_TREE` is set to `value`: git uses that folder. A variable is followed as for `cd $W`,
    /// where the command runs in the text's order (`follow`); any other expansion leaves git's folder unknown.
    pub(super) fn set_git_env(&mut self, value: &str, follow: bool) {
        let known = self.known(value).filter(|_| follow);
        let value = known.as_deref().unwrap_or(value);
        if folder_expands(value) {
            self.git_env_unknown = true;
        } else if let Some(p) = self.at(value) {
            self.git_env.push(if p.ends_with(".git") { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p });
        }
    }

    /// `cd` to a folder with a variable, a substitution, a glob or braces: the shell is somewhere under the path's
    /// literal start (`~/dev/lo*/` is in `~/dev`), or anywhere when it has none (`$X`, `lo*`): then `cd` is the command
    /// that went there.
    pub(super) fn lose_to(&mut self, path: &str, cd: &str) {
        self.unplace(path, cd);
        self.lose();
    }

    /// The shell, or the command `cmd` runs, goes to `path`, a folder the guard can't place: see `lose_to`.
    pub(super) fn unplace(&mut self, path: &str, cmd: &str) {
        let from = self.cwd.clone().or(self.start.clone()).unwrap_or_default();
        if placeless(path) {
            self.blind = self.blind.take().or(Some((from, cmd.to_string())));
        } else {
            let l = literal_start(path);
            self.maybe.extend(self.at(if l.is_empty() { "/" } else { &l }));
        }
    }

    /// Follows the variables `cmd` sets, before it runs. One it surely sets (`sure`) to a literal folder (`W=/x/clone`,
    /// `export W=~/x`), named nowhere else in the command so far, is known from then on; a later command that names it
    /// (`read W`, `W=y`, `X='W=1'`) makes it unknown again. A command that may set a variable the guard can't name leaves
    /// none known, for good: one that expands anything `names_in` can't read (`read $N`, `$(…)`, `'$W'`), has
    /// a glob (`read ?`), sets `IFS` (the shell would split `$W`) or sources a file (`blur`). `cmd` is as written, and
    /// `followed` the same with its program put in (`with_program`), when it was.
    pub(super) fn note(&mut self, cmd: &Cmd, followed: Option<&Cmd>, sure: bool) {
        // Whether it surely sets no variable its words name: `echo`, or a program a variable held that is no such builtin.
        let sets_none = match unwrap(&followed.unwrap_or(cmd).words, &mut false) {
            Run::Words([name, ..]) => name == "echo" || (followed.is_some() && !matches!(name.as_str(), "eval" | "trap") && !SETTERS.contains(&name.as_str())),
            _ => false,
        };
        let mut used = vec![];
        let mut blurs = false;
        for (i, w) in cmd.words.iter().enumerate() {
            blurs |= (w.contains('$') && !cmd.plain[i]) || (hides(w, cmd.live[i]) && !matches!(w.as_str(), "[" | "]"));
            // Once for each word: a value may have its variable's name too (`uv=/opt/bin/uv`).
            let mut names = vec![];
            blurs |= !self.names_in(w, sets_none, &mut names);
            names.sort();
            names.dedup();
            used.extend(names);
        }
        for t in cmd.targets.iter().chain([&cmd.expands]) {
            blurs |= !self.names_in(t, sets_none, &mut used);
        }
        if blurs || used.iter().any(|n| n == "IFS") {
            self.blur();
        }
        self.vars.retain(|(n, _)| !used.contains(n));
        self.programs.retain(|(n, _)| !used.contains(n));
        let export = cmd.words.first().is_some_and(|w| w == "export") && cmd.words.len() > 1;
        if sure && !self.blurred.get() && cmd.words[export as usize..].iter().all(|w| assignment(w).is_some()) {
            for (w, &quoted) in cmd.words.iter().zip(&cmd.quoted).skip(export as usize) {
                let Some((name, value)) = w.split_once('=') else { continue };
                let once = used.iter().filter(|n| *n == name).count() == 1 && !self.named.borrow().contains(name);
                // Never `INPUT`: `$INPUT` is read as the input of `xargs` or `parallel`.
                if once && !shell_sets(name) && name != &INPUT[1..] {
                    if literal_value(value, quoted) {
                        self.vars.push((name.to_string(), value.to_string()));
                    }
                    if literal_program(value) {
                        self.programs.push((name.to_string(), value.to_string()));
                    }
                }
            }
        }
        self.named.borrow_mut().extend(used);
    }

    /// No variable is known from here on.
    pub(super) fn blur(&mut self) {
        self.blurred.set(true);
        self.vars.clear();
        self.programs.clear();
    }

    /// Adds the names `text` has to `used`, but those it reads (`$W`, `${W}`). A known program it reads adds the names in
    /// its value (`N=M; read $N`), without its own when the command sets none (`sets_none`: `uv=uv; echo $uv`). False
    /// when it expands anything but a known variable, `$HOME` or a number (`$?`).
    pub(super) fn names_in(&self, text: &str, sets_none: bool, used: &mut Vec<String>) -> bool {
        let mut rest = text;
        while let Some(at) = rest.find(|c: char| starts_name(c) || matches!(c, '$' | '`')) {
            rest = &rest[at..];
            let before = &text[..text.len() - rest.len()];
            let read = rest.strip_prefix('$');
            // `${=W}` is zsh's `$W` split at blanks.
            let braced = read.and_then(|r| r.strip_prefix('{')).map(|r| r.strip_prefix('=').unwrap_or(r));
            let name_end = |r: &str| r.find(|c: char| !starts_name(c)).unwrap_or(r.len());
            let (name, after) = match (read, braced) {
                (_, Some(r)) => match r.split_once('}') {
                    Some((n, a)) if !n.is_empty() && n.chars().all(starts_name) => (n, a),
                    _ => return false,
                },
                (Some(r), None) if r.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') => r.split_at(name_end(r)),
                // The shell's numbers name no variable.
                (Some(r), None) if r.starts_with(['?', '#', '$', '!']) => ("", &r[1..]),
                (Some(_), None) => return false,
                _ if rest.starts_with('`') => return false,
                _ => {
                    let (n, a) = rest.split_at(name_end(rest));
                    // The `C` of `git -C <path>` is an option, never the variable `C`.
                    let option = n == "C" && before.strip_suffix('-').is_some_and(|b| b.is_empty() || b.ends_with(char::is_whitespace)) && (a.is_empty() || a.starts_with(char::is_whitespace));
                    if !option {
                        used.push(n.to_string());
                    }
                    rest = a;
                    continue;
                }
            };
            // zsh reads a part of the value (`$W:t`, `$W[2]`), which may be any name.
            if braced.is_none() && !name.is_empty() && (after.starts_with('[') || after.strip_prefix(':').is_some_and(|a| a.starts_with(|c: char| c.is_ascii_alphabetic()))) {
                return false;
            }
            if name != "HOME" && !self.vars.iter().any(|(n, _)| n == name) {
                // The shell joins it to what it touches, into another name (`read M$?`, `read M$N`).
                if before.ends_with(starts_name) || after.starts_with(|c: char| starts_name(c) || matches!(c, '$' | '`')) {
                    return false;
                }
                if !name.is_empty() {
                    let Some((_, value)) = self.programs.iter().find(|(n, _)| n == name) else { return false };
                    let work = self.work.get() + value.len();
                    if work > MAX_WORK {
                        return false;
                    }
                    self.work.set(work);
                    // A literal value: it reads no variable but `$HOME`.
                    let mut names = vec![];
                    self.names_in(value, sets_none, &mut names);
                    used.extend(names.into_iter().filter(|n| !sets_none || n != name));
                }
            }
            rest = after;
        }
        true
    }

    /// `word` with the known variable it starts with put in (`$W/x`, `${W}/x` is `/x/clone/x`): None when it starts with
    /// none, or has another expansion.
    pub(super) fn known(&self, word: &str) -> Option<String> {
        let rest = word.strip_prefix('$')?;
        let (name, rest) = match rest.strip_prefix('{') {
            Some(r) => r.split_once('}')?,
            None => rest.split_at(rest.find(|c: char| !starts_name(c)).unwrap_or(rest.len())),
        };
        let value = &self.vars.iter().find(|(n, _)| n == name)?.1;
        // zsh reads what follows the name: `$W:h` is the folder above, `$W[1,5]` a part of it.
        Some(format!("{value}{rest}")).filter(|w| (rest.is_empty() || rest.starts_with('/')) && !folder_expands(w))
    }

    /// `known` for `word`, or for what follows its first `=` (`--work-tree=$W`).
    pub(super) fn known_word(&self, word: &str) -> Option<String> {
        self.known(word).or_else(|| {
            let (key, value) = word.split_once('=')?;
            Some(format!("{key}={}", self.known(value)?))
        })
    }

    /// `cmd` with the literal command its program's variable surely holds put in, as the shell splits it (`M="uv run x.py";
    /// ${=M} a` is `uv run x.py a`), and the same for the text `eval` or `trap` runs (`eval "$T"`). None when it runs no
    /// such variable, when a kill or a program Loft can't watch is among its words (the kill scan reads the command as
    /// written, so it wouldn't see that one), and when it may do more than the guard can tell (`unsure_program`).
    pub(super) fn with_program(&self, cmd: &Cmd) -> Option<Cmd> {
        if cmd.defines || cmd.arith || self.programs.is_empty() {
            return None;
        }
        let mut out = cmd.clone();
        let mut followed = false;
        // The value may be a wrapper of another one (`$E $G status`). Each turn uses up one of the command's variables.
        loop {
            let Run::Words(words) = unwrap(&out.words, &mut false) else { break };
            let at = out.words.len() - words.len();
            let Some(name) = words.first() else { break };
            if matches!(name.as_str(), "eval" | "trap") {
                for i in at + 1..out.words.len() {
                    if let Some(value) = self.program_in(&out, i) {
                        self.work.set(self.work.get() + value.len());
                        out.words[i] = value.to_string();
                        followed = true;
                    }
                }
                break;
            }
            let Some(value) = self.program_in(&out, at) else { break };
            // zsh splits `${=M}` in quotes too; a quoted value with a blank is one word, which names no program.
            if out.quoted[at] && value.contains(' ') && !out.words[at].starts_with("${=") {
                break;
            }
            self.work.set(self.work.get() + value.len());
            let parts: Vec<String> = value.split_whitespace().map(String::from).collect();
            let n = parts.len();
            out.words.splice(at..=at, parts);
            out.live.splice(at..=at, vec![false; n]);
            // What a variable holds is never a keyword.
            out.quoted.splice(at..=at, vec![true; n]);
            out.plain.splice(at..=at, vec![true; n]);
            followed = true;
        }
        let stops = |text: &String| text.split(|c| !starts_name(c)).any(|w| kill_program(w).is_some() || unwatched_program(w).is_some());
        (followed && !out.words.iter().chain([&out.stdin]).any(stops) && !self.unsure_program(&out)).then_some(out)
    }

    /// Whether `cmd`, with its program put in, may still do what the guards only see when it is written out:
    /// - run a shell, whose script (piped in, too) the kill scan reads from the text (`echo 'kill 1' | $M bash`);
    /// - give git or a build tool its folder by a word the guard can't read, where it lets the literal command run
    ///   (`npm install $K`, `git -c $K=x checkout .`). A tool that is only among the words (`eval "$A" "$K"`,
    ///   `watch npm install $K`, `find -exec`) takes no word from an expansion at all.
    fn unsure_program(&self, cmd: &Cmd) -> bool {
        const TOOLS: &[&str] = &["git", "cargo", "npm", "pnpm", "yarn", "bun", "xcodebuild"];
        // Git subcommands whose arguments name no other checkout, and run nothing, besides the ones that only read.
        const PLAIN: &[&str] = &["add", "branch", "checkout", "cherry-pick", "commit", "merge", "mv", "pull", "push", "reset", "restore", "revert", "rm", "stash", "switch", "tag"];
        // `inside`: the command runs is among the words or in a text (`eval "$M" bash`, `watch`, `find -exec`).
        let (words, inside) = match unwrap(&cmd.words, &mut false) {
            Run::Words(words) => (words, words.first().is_some_and(|n| matches!(program(n).as_str(), "eval" | "trap" | "find" | "fd"))),
            Run::Text(..) => (&[][..], true),
        };
        let (name, args) = words.split_first().map_or((String::new(), words), |(n, a)| (program(n), a));
        let unread = |a: &String| folder_expands(a) && self.known_word(a).is_none();
        if name == "git" {
            // Git's own options come before its subcommand, some with a value in the next word.
            let mut sub = 0;
            while let Some(o) = args.get(sub).filter(|a| a.starts_with('-')) {
                sub += if GIT_VALUED.contains(&o.as_str()) { 2 } else { 1 };
            }
            if args.get(sub).is_some_and(|s| PLAIN.contains(&s.as_str()) || git_reads(s, &[])) {
                return cmd.words[..cmd.words.len() - args.len() + sub].iter().any(unread);
            }
        }
        // Each program a word may name, also inside text (`watch 'npm install'`, `--split-string=bash`, `-Sbash`).
        let parts = cmd.words.iter().flat_map(|w| w.split(|c: char| !c.is_alphanumeric() && !"._-/\\:".contains(c)));
        let parts = parts.map(|n| if n.starts_with('-') { n.split_once('S').map_or("", |(_, s)| s) } else { n });
        let names: Vec<&str> = parts.filter(|n| !n.is_empty()).collect();
        // A shell the kill scan can't read, and `cmd`, only where they run: `--squash` and `cmd` may be arguments. So may
        // `start` (`$M start`), and what it runs is caught by its own word.
        let other = |n: &str| unread_shell(n) || program(n) == "cmd";
        if names.iter().any(|n| shell_name(&program(n)) || (inside && other(n))) || other(&name) || name == "start" {
            return true;
        }
        match name.as_str() {
            // `xcodebuild -project $D/x` isn't followed even when `D` is known.
            "cargo" | "npm" | "pnpm" | "yarn" | "bun" | "git" => cmd.words.iter().any(unread),
            _ => names.iter().any(|n| TOOLS.contains(&program(n).as_str())) && cmd.words.iter().any(|a| folder_expands(a)),
        }
    }

    /// The literal command the variable that is the whole word `at` of `cmd` holds (`$M`, `${M}`, zsh's `${=M}`). None
    /// past `MAX_WORK`.
    fn program_in(&self, cmd: &Cmd, at: usize) -> Option<&str> {
        let name = cmd.words[at].strip_prefix('$').filter(|_| cmd.plain[at])?;
        let name = match name.strip_prefix('{') {
            Some(n) => n.strip_suffix('}').map(|n| n.strip_prefix('=').unwrap_or(n))?,
            None => name,
        };
        let value = &self.programs.iter().find(|(n, _)| n == name)?.1;
        (self.work.get() + value.len() <= MAX_WORK).then_some(value)
    }

    /// Each folder a command may run in here, past the folders `env -C` gives it. None when the guard can't tell one.
    pub(super) fn places(&self, chdir: &[&str], follow: bool) -> Option<Vec<PathBuf>> {
        if self.blind.is_some() || self.redefined.is_some() {
            return None;
        }
        let places = std::iter::once(self.cwd.clone()).chain(self.maybe.iter().cloned().map(Some));
        let enter = |cwd| {
            let mut at = Dirs { cwd, ..self.clone() };
            at.enter(chdir, follow, "env");
            at.cwd
        };
        places.map(enter).collect()
    }

    /// The Change for `words`, whose program is a variable's: the hook refuses it when each folder it may run in is in
    /// the agents' workspaces, and Loft asks when one isn't, or the guard can't tell.
    pub(super) fn variable_program(&self, words: &[String], chdir: &[&str], follow: bool) -> Change {
        let places = self.places(chdir, follow);
        let outside = |p: &&PathBuf| !crate::storage::holds_in(&real(p.to_path_buf()), &self.storage);
        let (mark, folder) = match &places {
            Some(p) => p.iter().find(outside).map_or((VARIABLE_HERE, p.first()), |p| (VARIABLE, Some(p))),
            None => (VARIABLE, None),
        };
        let folder = folder.or(self.cwd.as_ref()).or(self.start.as_ref()).cloned().unwrap_or_default();
        Change { folder: outermost_checkout(&folder), command: format!("{mark}: {}", shown(words)) }
    }

    /// The folders the shell has been in during the command that it may go back to (`cd -`, `popd`), or may be in.
    pub(super) fn visited(&self) -> Vec<PathBuf> {
        self.stack.iter().flatten().chain(self.old.iter()).chain(&self.maybe).cloned().collect()
    }
}

/// Whether the shell sets or ties the variable `name` itself (`PWD`, `RANDOM`, zsh's `path`), or it isn't one a word
/// can set (`_`, `1`): what it holds may not be what the command assigned.
pub(super) fn shell_sets(name: &str) -> bool {
    const SET: &[&str] = &[
        "HOME", "PWD", "OLDPWD", "PATH", "CDPATH", "FPATH", "MANPATH", "MAILPATH", "MODULE_PATH", "IFS", "REPLY", "OPTARG",
        "OPTIND", "RANDOM", "SRANDOM", "SECONDS", "LINENO", "EPOCHSECONDS", "EPOCHREALTIME", "UID", "EUID", "GID", "EGID",
        "PPID", "SHLVL", "HISTCMD", "MAPFILE", "COPROC", "COLUMNS", "LINES", "MATCH", "MBEGIN", "MEND", "ARGV", "STATUS",
        "PIPESTATUS", "DIRSTACK", "TTYIDLE", "ERRNO",
    ];
    let upper = name.to_ascii_uppercase();
    !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') || name == "_" || SET.contains(&upper.as_str()) || upper.starts_with("BASH") || upper.starts_with("ZSH")
}

/// Whether `value`, assigned as written (`quoted` when part of the word is quoted), is a folder `$W` surely lands in: an
/// absolute path (`/x`, `~/x`, `$HOME/x`) of characters the shell neither splits nor globs.
pub(super) fn literal_value(value: &str, quoted: bool) -> bool {
    let home = ["$HOME", "${HOME}"].iter().find_map(|h| value.strip_prefix(h)).filter(|r| r.is_empty() || r.starts_with('/'));
    let rest = match value.strip_prefix('/') {
        Some(r) => r,
        None if !quoted && (value == "~" || value.starts_with("~/")) => &value[1..],
        None => match home {
            Some(r) => r,
            None => return false,
        },
    };
    rest.chars().all(|c| c.is_alphanumeric() || "/._-+@%,:".contains(c))
}

/// Whether `value`, assigned to a variable, is a command the guard reads the same from the variable as written out: plain
/// words with nothing the shell expands, quotes or splits at but blanks. Not one that runs what the shell or the guards
/// take from the text itself (a keyword, a builtin, an assignment), or with a shell, whose script the kill scan reads.
pub(super) fn literal_program(value: &str) -> bool {
    const OTHERS: &[&str] = &["function", "for", "foreach", "select", "case", "command", ".", "set", "shift", "read", "cmd", "start"];
    let words: Vec<String> = value.split_whitespace().map(String::from).collect();
    // The words up to the program, past its wrappers: after it, `start` or `exec` is an argument (`npm start`).
    let runs = match unwrap(&words, &mut false) {
        Run::Words(past) => (words.len() - past.len() + 1).min(words.len()),
        Run::Text(..) => words.len(),
    };
    let taken = |w: &String| {
        let listed = |n: &str| KEYWORDS.contains(&n) || BUILTINS.contains(&n) || OTHERS.contains(&n);
        listed(w) || listed(&program(w)) || assignment(w).is_some() || unread_shell(w)
    };
    let shell = |w: &String| shell_name(&program(w));
    let rest = value.strip_prefix("$HOME/").unwrap_or(value);
    !value.starts_with(['-', ' ']) && !value.is_empty() && rest.chars().all(|c| c.is_alphanumeric() || " /._-+@%,:=".contains(c)) && !words[..runs].iter().any(taken) && !words.iter().any(shell)
}

/// A command's words as the agent wrote them, near enough to name it: the lexer keeps a `$( )` or backticks as a bare
/// `$`, shown as `$(…)`.
pub(super) fn shown(words: &[String]) -> String {
    let word = |w: &String| {
        let mut out = String::new();
        let mut chars = w.chars().peekable();
        while let Some(c) = chars.next() {
            out.push(c);
            if c == '$' && !chars.peek().is_some_and(|n| n.is_alphanumeric() || "_{@*#?!-$".contains(*n)) {
                out.push_str("(…)");
            }
        }
        out
    };
    words.iter().map(word).collect::<Vec<_>>().join(" ")
}

/// Every change `command`, run in `cwd` with git's `ceiling` folders (GIT_CEILING_DIRECTORIES), makes to a checkout
/// (see the module docs), each folder once. A command the guard can't place (`cd "$dir"`) asks about the checkout around
/// where it may run. The ceiling counts only for a command that is plain git (`plain_git`); any other can move it, so it
/// has none.
pub(crate) fn checkout_changes(command: &str, cwd: &Path, ceiling: &[PathBuf]) -> Vec<Change> {
    let mut found = vec![];
    let start = Some(cwd.to_path_buf());
    let storage = ceiling.first().map(|c| real(c.clone())).unwrap_or_default();
    let ceiling: Vec<PathBuf> = ceiling.iter().filter(|c| c.is_absolute()).map(|c| real(c.clone())).collect();
    let ceiling = if plain_git(command, cwd, &ceiling) { ceiling } else { vec![] };
    changes(command, &mut Dirs { start: start.clone(), cwd: start, ceiling, storage, ..Default::default() }, 0, &mut found);
    let mut out: Vec<Change> = vec![];
    for c in found {
        // A symlink into a user's checkout counts as that checkout.
        let kind = (c.unchecked(), c.refused());
        let folder = real(c.folder);
        // Each folder once, and besides, once each, the ask of a command Loft can't check and a refusal.
        if !out.iter().any(|o| (o.unchecked(), o.refused()) == kind && (kind.0 || o.folder == folder)) {
            out.push(Change { folder, ..c });
        }
    }
    // A folder that asks as too complex to check needn't ask again.
    let unchecked: Vec<PathBuf> = out.iter().filter(|c| c.unchecked()).map(|c| c.folder.clone()).collect();
    out.retain(|c| c.unchecked() || !unchecked.contains(&c.folder));
    out
}

/// The command of the Change a command gets when its shell text nests deeper than `MAX_DEPTH`. After a `cd` the guard
/// can't place, it is followed by that `cd`: `(too complex for Loft to check): cd $X`.
pub(super) const TOO_COMPLEX: &str = "(too complex for Loft to check)";

/// The command of the Change for a program from a variable (`(program from a variable): $T commit`): Loft asks. In the
/// agent's workspace it is `VARIABLE_HERE`, which the hook refuses without asking.
pub(super) const VARIABLE: &str = "(program from a variable)";
pub(super) const VARIABLE_HERE: &str = "(program from a variable, in the workspace)";

/// Shell text nested deeper than this (`sh -c "eval '...'"`, or `$( )` and backticks in one another) isn't scanned: a kill there runs, and a command there asks.
/// It keeps the hook from running on and on.
pub(super) const MAX_DEPTH: usize = 8;

/// The most work one command may take: each text it runs counts its length in bytes, plus `TEXT_WORK` for following
/// it. Substitutions and heredocs nested in one another are each read once per level, so nesting multiplies the
/// texts. Past this, the command asks, like one too deep.
pub(super) const MAX_WORK: usize = 1 << 20;
pub(super) const TEXT_WORK: usize = 100;

pub(super) fn changes(text: &str, dirs: &mut Dirs, depth: usize, out: &mut Vec<Change>) {
    let work = dirs.work.get() + text.len() + TEXT_WORK;
    dirs.work.set(work);
    match (depth <= MAX_DEPTH && work <= MAX_WORK).then(|| parse(text)).flatten() {
        Some(cmds) => run(&cmds, dirs, depth, out),
        None => {
            // Too deep or too long to follow: it asks, in the folder it starts in, wherever that is.
            let folder = dirs.start.as_deref().map(outermost_checkout).unwrap_or_default();
            out.push(Change { folder, command: TOO_COMPLEX.into() });
        }
    }
}

/// The commands `cmds` (a parse), run in order.
pub(super) fn run(cmds: &[Cmd], dirs: &mut Dirs, depth: usize, out: &mut Vec<Change>) {
    // The folders as each open subshell found them, to go back to when it ends.
    let mut saved: Vec<(usize, Dirs)> = vec![];
    // A change made after a `cd` the guard can't place at all (`blind`) may be in any checkout: Loft asks.
    let blind = |since: (usize, Option<Blind>), out: &mut Vec<Change>| {
        if let (Some((from, cd)), true) = (since.1, out.len() > since.0) {
            out.push(Change { folder: outermost_checkout(&from), command: format!("{TOO_COMPLEX}: {cd}") });
        }
    };
    // A trap's text may run wherever the shell is by then: before each command, and at the end
    // (`trap 'git reset --hard' EXIT; cd x`). Its moves stay in it: after `trap 'cd x' DEBUG`, a command isn't read
    // as in x. A variable in it (`trap 'cd $W' EXIT`) blurs them all when the trap is set (`note`), so it follows none.
    // One a function it runs may set (`f() { W=x; }; trap f DEBUG`) isn't known here either.
    let traps = |dirs: &mut Dirs, out: &mut Vec<Change>| {
        for t in dirs.traps.clone() {
            let mut inner = Dirs { traps: vec![], ..dirs.clone() };
            changes(&t, &mut inner, depth + 1, out);
            dirs.vars.retain(|v| inner.vars.contains(v));
            dirs.programs.retain(|v| inner.programs.contains(v));
        }
    };
    let mut since = (out.len(), None);
    // A function's body is read where it's called, not where it's defined: the commands up to here are its body.
    let mut body_end = 0;
    // The commands, with the program each runs from a variable the guard knows put in (`with_program`).
    let mut read = std::borrow::Cow::Borrowed(cmds);
    for (i, cmd) in cmds.iter().enumerate() {
        if i < body_end {
            continue;
        }
        let scope = &cmd.scope;
        while saved.last().is_some_and(|(s, _)| !scope.contains(s)) {
            // A subshell's own traps run as it ends (`(trap '…' EXIT; cd x)`), and end with it.
            traps(dirs, out);
            *dirs = saved.pop().unwrap().1;
        }
        for &s in &scope[saved.len()..] {
            saved.push((s, dirs.clone()));
        }
        traps(dirs, out);
        blind(since, out);
        since = (out.len(), dirs.blind.clone().or(dirs.redefined.clone()));
        // A function named like a builtin the guard follows (`cd() { … }`, `function cd { … }`): it may go anywhere.
        if redefines(cmd) {
            let from = dirs.cwd.clone().or(dirs.start.clone()).unwrap_or_default();
            let named = if cmd.defines { format!("{}()", shown(&cmd.words)) } else { shown(&cmd.words) };
            dirs.redefined = dirs.redefined.take().or(Some((from, named)));
        }
        // `f() { … }`, `function f { … }`: its names, past keywords and `function`, up to its `{`.
        if let Some(body) = &cmd.body {
            let mut at = cmds[i + body.start..i + body.end].to_vec();
            // In `function f { git reset --hard; }` the body's first command is this one: there it's only a command.
            if body.start == 0 {
                at[0].body = None;
            }
            // The subshells it's defined in (`( f() { cd x; }; f )`) end there, not in each call: its moves stay.
            for c in &mut at {
                c.scope.drain(..cmd.scope.len().min(c.scope.len()));
            }
            let work = at.iter().flat_map(|c| &c.words).map(|w| w.len() + 1).sum::<usize>() + TEXT_WORK;
            let dollars = at.iter().flat_map(|c| &c.words).map(|w| w.matches('$').count()).sum::<usize>();
            let at: std::rc::Rc<[Cmd]> = at.into();
            let names = cmd.words.iter().skip_while(|w| KEYWORDS.contains(&w.as_str()) || *w == "function").take_while(|w| !KEYWORDS.contains(&w.as_str()));
            for n in names {
                // zsh runs these itself, like a trap: `TRAPDEBUG() { … }`, and `chpwd` after each `cd`.
                if n.starts_with("TRAP") || n == "chpwd" {
                    dirs.traps.push(n.clone());
                }
                dirs.functions.push((n.clone(), at.clone(), work, dollars));
            }
            body_end = i + body.end;
            continue;
        }
        // A variable the guard knows is followed where the command runs in the text's order, even if it may not run
        // (`a && cd $W`): not in a loop or a function's body, which may run after a later command changed it.
        let follow = !cmd.later && !dirs.later;
        // The shell reads the program's variable before the command runs: before `note`.
        let followed = follow.then(|| dirs.with_program(cmd)).flatten();
        let sure = !cmd.maybe && !dirs.unsure && !piped(cmds, cmd);
        dirs.note(cmd, followed.as_ref(), sure);
        if let Some(c) = followed {
            read.to_mut()[i] = c;
        }
        let (cmds, cmd) = (&*read, &read[i]);
        let all = &cmd.words;
        // `export GIT_DIR=x`, `declare -x GIT_DIR=x`, `GIT_DIR=x;`, also past keywords and wrappers (`{ export …`,
        // `then GIT_DIR=x`, `builtin export …`): later git commands use that folder.
        let sets = match unwrap(all, &mut false) {
            Run::Words(past) => past.first().is_none_or(|w| matches!(base(w), "export" | "declare" | "typeset" | "readonly" | "local")),
            Run::Text(..) => false,
        };
        if sets {
            for v in all.iter().filter_map(|w| git_env_value(w)) {
                dirs.set_git_env(v, follow);
            }
        }
        // A function's name (`cd() { … }`) isn't a command, nor is arithmetic (`(( $n > 1 ))`).
        if cmd.defines || cmd.arith {
            continue;
        }
        // A here-document body may run commands (`$(…)`, backticks), whatever command reads it (a herestring's are parsed).
        for t in substitutions(&cmd.expands, &dirs.work) {
            changes(&t, &mut dirs.clone(), depth + 1, out);
        }
        let words = match unwrap(all, &mut false) {
            Run::Words(words) => words,
            Run::Text(text, used) => {
                let used = used.min(all.len());
                // Text `env -C <folder> -S '...'` runs is run from that folder. A variable this shell reads in it was
                // put in before it ran (`watch git -C $W pull`); one it doesn't (`watch 'cd $W'`) blurred them all (`note`).
                let mut inner = dirs.clone();
                inner.enter(&env_chdir(&all[..used]), follow, &shown(&all[..used]));
                // `parallel` puts its input in place of `{}` (`{.}`, `{1}`, `-I`'s string), or after the command.
                let Some(at) = all[..used].iter().position(|w| program(w) == "parallel") else {
                    changes(&text, &mut inner, depth + 1, out);
                    continue;
                };
                // Its words up to the input it lists (`:::`), counted from past `parallel`: a word before it may start so too.
                let end = all[at + 1..].iter().position(|w| w.starts_with(":::")).map_or(all.len(), |e| at + 1 + e);
                let w = &all[..end];
                for (from, place) in input_starts(w, at + 1) {
                    let mut text = parallel_input(&w[from..].join(" "), &place);
                    // With none, it adds the input after the words (`-m` several at once, from `:::` or stdin): read it
                    // there when the last word waits for a value (`git -C`). With no command, the input is the command.
                    if text.trim().is_empty() || (!text.contains(INPUT) && text.rsplit(' ').next().is_some_and(|l| l.starts_with('-'))) {
                        text = format!("{text} {INPUT}");
                    }
                    changes(&text, &mut input_dirs(&inner), depth + 1, out);
                }
                continue;
            }
        };
        // A command `xargs` or `find -exec` runs with words from its input (`xargs -I{} git -C {} pull`): followed with
        // the input as `$INPUT`, which may be any folder.
        if let Some(runs) = input_runs(cmd, all.len() - words.len()) {
            for r in runs {
                // Each reading is read in full, and one may hold another (`xargs -n1 xargs -n1 …`): count it as a text.
                let work = dirs.work.get() + r.iter().flat_map(|c| &c.words).map(|w| w.len() + 1).sum::<usize>() + TEXT_WORK;
                dirs.work.set(work);
                if work > MAX_WORK {
                    let folder = dirs.start.as_deref().map(outermost_checkout).unwrap_or_default();
                    out.push(Change { folder, command: TOO_COMPLEX.into() });
                    break;
                }
                run(&r, &mut input_dirs(dirs), depth + 1, out);
            }
            // The words are also read as they stand: a word only named `xargs` (`sudo -u xargs git …`) hides nothing.
        }
        let live = &cmd.live[all.len() - words.len()..];
        // `GIT_DIR=x git ...`, `env GIT_WORK_TREE=x git ...`
        let vars: Vec<&String> = all[..all.len() - words.len()].iter().filter(|w| assignment(w).is_some()).collect();
        let Some((name, args)) = words.split_first() else {
            continue;
        };
        // A function defined earlier (`f() { git reset --hard; }; cd x; f`): its body runs here, where the shell is now,
        // and may move it. Its variables aren't followed (`later`), as in any function's body. `command f`, `sudo f`
        // don't run it; `PATH=… f` does.
        let skips = all[..all.len() - words.len()].iter().any(|w| assignment(w).is_none() && matches!(program(w).as_str(), "command" | "builtin" | "sudo" | "doas"));
        if let Some((_, body, work, dollars)) = dirs.functions.iter().rev().find(|(n, ..)| n == name).filter(|_| !skips) {
            // The words the call fills in are read too (`f() { f "$@" "$@"; }; f a` doubles them each time): at most
            // all of them for each `$`, counted before they're built.
            let work = dirs.work.get() + work + dollars * args.iter().map(|w| w.len() + 1).sum::<usize>();
            let body = body.clone();
            dirs.work.set(work);
            if depth >= MAX_DEPTH || work > MAX_WORK {
                let folder = dirs.start.as_deref().map(outermost_checkout).unwrap_or_default();
                out.push(Change { folder, command: TOO_COMPLEX.into() });
            } else {
                let unsure = dirs.unsure || cmd.maybe || piped(cmds, cmd);
                let was = (std::mem::replace(&mut dirs.unsure, unsure), std::mem::replace(&mut dirs.later, true));
                run(&with_args(&body, cmd, all.len() - args.len()).unwrap_or_else(|| body.to_vec()), dirs, depth + 1, out);
                (dirs.unsure, dirs.later) = was;
            }
            // Its own words are read too: a function may not be defined (`x && git() { … }`), or hand them on
            // (`git() { command git "$@"; }; git -C u reset --hard`).
        }
        let unknown = |dirs: &Dirs| unknown_in(dirs, None).into_iter().map(|folder| Change { folder, command: words.join(" ") });
        // `source <(…)` and `. =(…)` run text the command makes.
        if matches!(name.as_str(), "source" | ".") && args.iter().any(|a| a.contains("<(") || a.contains("=(")) {
            out.extend(unknown(dirs));
            continue;
        }
        // `source` runs a script in this shell: one from stdin (a heredoc) is read here; a file named by an expansion
        // or stdin may end anywhere.
        if matches!(name.as_str(), "source" | ".") {
            dirs.blur();
            let body = shell_script(cmds, i, &["-s".to_string()]).unwrap_or_default();
            let unsure = dirs.unsure || cmd.maybe || piped(cmds, cmd);
            let was = std::mem::replace(&mut dirs.unsure, unsure);
            changes(&body, dirs, depth + 1, out);
            dirs.unsure = was;
            let file = args.iter().find(|a| !a.starts_with('-') || a.len() == 1);
            if file.is_none_or(|f| f == "-" || expands(f) || f.contains("/dev/")) {
                dirs.lose();
            }
            continue;
        }
        let chdir = env_chdir(&all[..all.len() - words.len()]);
        // A shell the guard doesn't read (`tcsh -c 'cd x; …'`, `fish --command`): what it runs is unknown, whatever its flags.
        // So is a command word from an expansion (`$X -C d reset`), braces or a glob (`pnpm{,} install`, `/bin/p*`).
        if (!shell_name(&program(name.trim_start_matches('='))) && unread_shell(name)) || expands(name) || (live.first().copied().unwrap_or(false) && !matches!(name.as_str(), "[" | "[[")) {
            out.extend(unknown(dirs));
            // One a variable holds (`$T`, `${CARGO:-cargo}`, `eval "$T"`, `xargs -I{} sh -c '{}'`, `env $G=x`) may be any
            // command in any checkout. Not a program in a folder from one (`$HOME/.cargo/bin/cargo`).
            let named = name.trim_start_matches('=');
            let var = named.strip_prefix('$').is_some_and(|v| v.starts_with(|c: char| starts_name(c) || "{@*".contains(c))) && (base(named).contains('$') || named.contains('='));
            // The input of `xargs`, `parallel` or `find` isn't a variable the agent can write out.
            let input = named.strip_prefix(INPUT).is_some_and(|r| !r.starts_with(starts_name));
            if var && !input {
                out.push(dirs.variable_program(words, &chdir, follow));
            } else if var {
                let from = dirs.cwd.clone().or(dirs.start.clone()).unwrap_or_default();
                out.push(Change { folder: outermost_checkout(&from), command: format!("{TOO_COMPLEX}: {}", shown(words)) });
            }
            // It's also read as the program it names, which a folder from a variable doesn't change
            // (`$HOME/.cargo/bin/cargo build`).
        }
        let (args, live) = (args, &live[1..]);
        // zsh's `=zsh` is the path of `zsh`. A program is found under any case and Windows extension (`GIT`, `git.exe`);
        // a builtin only as written (`program`).
        let prog = program(base(name.trim_start_matches('=')));
        let name = prog.as_str();
        // Another program's `cd` or `eval` (`env cd x`, `/x/eval`) runs nothing in this shell: it doesn't move it.
        let builtin = shell_builtin(&all[..all.len() - words.len()], &cmd.quoted, &words[0]);
        let moved = dirs.moved;
        // A move here may leave the shell where it was: it may not run (`false && cd x`, `cd x &`, a function's body,
        // `false && eval 'cd x'`), or bash runs it in a subshell (`cd x | cat`).
        let unsure = cmd.maybe || dirs.unsure || piped(cmds, cmd);
        let (mut cleared, mut olds) = (None, vec![]);
        if builtin && matches!(name, "cd" | "chdir" | "pushd" | "popd") {
            dirs.moved = true;
            cleared = dirs.cleared.take();
            olds = dirs.olds.clone();
            if unsure {
                dirs.maybe.extend(dirs.cwd.clone());
                dirs.cleared = cleared.clone();
                dirs.olds.extend(dirs.old.clone().or(dirs.start.clone()));
            } else {
                dirs.olds.clear();
            }
        }
        let mut lost = false;
        let folders = match name {
            // zsh's other name for `cd`.
            "cd" | "chdir" if builtin => {
                let (physical, i) = dir_word(args);
                // zsh's `cd old new` swaps `old` for `new` in the path.
                let two_words = args.iter().filter(|a| !a.starts_with('-') && *a != "}").count() >= 2;
                // `cd $W/x` with `W` known (`note` saw this command): the folder it names. Not in a loop or a function's
                // body, which may run after `W` changes (`follow`).
                let known = i.filter(|_| follow).and_then(|i| dirs.known(&args[i]));
                match i.map(|i| (known.as_deref().unwrap_or(&args[i]), live[i])) {
                    None => dirs.cd(dirs::home_dir()),
                    Some(("-" | "~-" | "$OLDPWD" | "${OLDPWD}", _)) => {
                        dirs.maybe.extend(olds);
                        match cleared {
                            // Back to a folder the guard couldn't place: it still can't.
                            Some((blind @ Some(_), maybe)) => {
                                dirs.blind = blind;
                                dirs.maybe.extend(maybe);
                                dirs.lose();
                            }
                            Some((None, maybe)) => {
                                dirs.maybe.extend(maybe);
                                dirs.cd(dirs.old.clone());
                            }
                            None => dirs.cd(dirs.old.clone().or(dirs.start.clone())),
                        }
                    }
                    // zsh's `cd -2`, `cd +1`: a folder of the stack, which the guard doesn't follow. After `--` it's a folder.
                    Some((d, _)) if two_words || (stack_entry(d) && !after_dashes(args, i)) => dirs.lose(),
                    // A variable, a substitution, a glob or braces: the guard can't tell where the shell lands.
                    Some((d, live)) if folder_expands(d) || hides(d, live) => dirs.lose_to(d, &shown(words)),
                    Some((d, _)) => {
                        dirs.cd(if physical { dirs.at(d) } else { dirs.at_text(d) });
                        // A `cd` that surely runs to an absolute path (`cd $X; cd /x`): the shell is there, wherever it was.
                        if !unsure && !two_words && (d.starts_with('/') || d == "~" || d.starts_with("~/")) && dirs.cwd.is_some() {
                            dirs.cleared = Some((dirs.blind.take(), std::mem::take(&mut dirs.maybe)));
                        }
                    }
                }
                continue;
            }
            "pushd" if builtin => {
                let (physical, i) = dir_word(args);
                let from = dirs.cwd.clone();
                match i.map(|i| (args[i].as_str(), live[i])) {
                    // `pushd` swaps the top two folders.
                    None => {
                        let to = dirs.stack.pop();
                        dirs.stack.push(from);
                        match to {
                            None if moved => dirs.cd(dirs.start.clone()),
                            to => dirs.cd(to.flatten()),
                        }
                    }
                    // `pushd +1` rotates the stack, which the guard doesn't follow.
                    Some((d, _)) if (stack_entry(d) || d == "-") && !after_dashes(args, i) => {
                        dirs.stack.push(from);
                        dirs.lose();
                    }
                    Some((d, live)) if folder_expands(d) || hides(d, live) => {
                        dirs.stack.push(from);
                        dirs.lose_to(d, &shown(words));
                    }
                    Some((d, _)) => {
                        dirs.stack.push(from);
                        dirs.cd(if physical { dirs.at(d) } else { dirs.at_text(d) });
                    }
                }
                continue;
            }
            "popd" if builtin => {
                // `popd`, `popd -q`: the top folder. Another entry (`popd +1`), or `-n`, isn't one the guard follows.
                let (_, i) = dir_word(args);
                match dirs.stack.pop() {
                    _ if args.iter().any(|a| a == "-n") || i.is_some() => dirs.lose(),
                    Some(to) => dirs.cd(to),
                    None => dirs.cd(dirs.start.clone()),
                }
                continue;
            }
            "cd" | "chdir" | "pushd" | "popd" => continue,
            "sh" | "bash" | "zsh" | "dash" | "ksh" => {
                if let Some(t) = shell_script(cmds, i, args) {
                    let mut inner = dirs.clone();
                    inner.enter(&chdir, follow, &shown(&all[..all.len() - words.len()]));
                    inner.vars.clear();
                    inner.programs.clear();
                    for v in vars.iter().filter_map(|v| git_env_value(v)) {
                        inner.set_git_env(v, false);
                    }
                    changes(&t, &mut inner, depth + 1, out);
                }
                continue;
            }
            // The trap's text, past `--`, `-p` and `-l`: read before each later command (`traps`).
            "trap" => {
                dirs.traps.extend(args.iter().find(|a| !matches!(a.as_str(), "--" | "-p" | "-l")).cloned());
                continue;
            }
            "eval" => {
                if builtin {
                    let was = (std::mem::replace(&mut dirs.unsure, unsure), std::mem::replace(&mut dirs.later, !follow));
                    changes(&args.join(" "), dirs, depth + 1, out);
                    (dirs.unsure, dirs.later) = was;
                } else {
                    changes(&args.join(" "), &mut Dirs { later: !follow, ..dirs.clone() }, depth + 1, out);
                }
                continue;
            }
            _ => {
                // `env -C <folder> cmd` runs cmd there. Where the guard can't tell, each folder it may be in, and where a
                // `cd` that may not have run left it.
                let places = std::iter::once(dirs.cwd.clone()).chain(dirs.maybe.iter().cloned().map(Some));
                // `git -C $W`, `pnpm -C $W` with `W` known (`note` saw this command): the folder it names, where it's
                // followed (`follow`), as for `cd $W`.
                let followed: Vec<String>;
                let args = if matches!(name, "git" | "cargo" | "npm" | "pnpm" | "yarn" | "bun") && follow {
                    followed = args.iter().map(|a| dirs.known_word(a).unwrap_or_else(|| a.clone())).collect();
                    &followed[..]
                } else {
                    args
                };
                let mut folders = vec![];
                for cwd in places {
                    let mut at = Dirs { cwd, ..dirs.clone() };
                    at.enter(&chdir, follow, &shown(all));
                    let found: Vec<PathBuf> = match at.cwd {
                        Some(_) => command_folders(name, args, live, &vars, &mut at, &mut lost),
                        None => unknown_in(&at, None).into_iter().flat_map(|f| command_folders(name, args, live, &vars, &mut Dirs { cwd: Some(f), ..at.clone() }, &mut lost)).collect(),
                    };
                    // A change after `env -C $X` may be in any checkout, as after `cd $X`.
                    if let (Some((from, env)), false) = (at.blind.take(), found.is_empty()) {
                        out.push(Change { folder: outermost_checkout(&from), command: format!("{TOO_COMPLEX}: {env}") });
                    }
                    folders.extend(found);
                }
                folders
            }
        };
        // A git folder with no literal start (`git -C $X reset --hard`) may be any checkout, as after `cd $X`: Loft
        // asks from where the command is, naming it.
        if lost {
            let from = dirs.cwd.clone().or(dirs.start.clone()).unwrap_or_default();
            let git: Vec<String> = vars.iter().map(|v| v.to_string()).chain(words.iter().cloned()).collect();
            out.push(Change { folder: outermost_checkout(&from), command: format!("{TOO_COMPLEX}: {}", shown(&git)) });
        }
        out.extend(folders.into_iter().map(|folder| Change { folder, command: words.join(" ") }));
    }
    // Subshells still open at the end (`f() { echo $(cd x) }`) end here too.
    while let Some((_, was)) = saved.pop() {
        traps(dirs, out);
        *dirs = was;
    }
    traps(dirs, out);
    blind(since, out);
}

/// `body`, a function's, as a call `cmd` runs it: `"$@"`, `$*`, `$1`… as the call's words from `from` on, but in a
/// function defined in it, which has its own. None when the body may change them (`shift`, `set`), or defines a
/// function with no `{ … }`.
pub(super) fn with_args(body: &[Cmd], cmd: &Cmd, from: usize) -> Option<Vec<Cmd>> {
    if body.iter().any(|c| matches!(unwrap(&c.words, &mut false), Run::Words([w, ..]) if w == "shift" || w == "set")) {
        return None;
    }
    // A function defined in it with no `{ … }` (`h() ( … )`, one in `function g { function h { … }; }`) would get these
    // words too: it's read as written. The first word of `function g { … }`'s first command is the body's own.
    let defines = |j: usize, c: &Cmd| c.body.is_none() && (c.defines || c.words.iter().zip(&c.quoted).enumerate().any(|(i, (w, q))| w == "function" && !q && (j, i) != (0, 0)));
    if body.iter().enumerate().any(|(j, c)| defines(j, c)) {
        return None;
    }
    let args = &cmd.words[from..];
    let mut out = body.to_vec();
    let mut nested = 0;
    for (j, c) in out.iter_mut().enumerate() {
        if let Some(b) = c.body.as_ref().filter(|_| j >= nested) {
            nested = j + b.end;
        }
        if j < nested {
            continue;
        }
        let was = std::mem::take(c);
        let (mut words, mut live, mut quoted, mut plain) = (vec![], vec![], vec![], vec![]);
        for (i, w) in was.words.iter().enumerate() {
            // Only a `$` this shell reads: in `sh -c 'git -C "$1" …'` it's the other shell's.
            if !was.plain[i] {
                words.push(w.clone());
                live.push(was.live[i]);
                quoted.push(was.quoted[i]);
                plain.push(false);
                continue;
            }
            // `"$*"` is one word, `"$@"` one per argument.
            if matches!(w.as_str(), "$@" | "${@}") && was.quoted[i] {
                words.extend(args.iter().cloned());
                live.extend(&cmd.live[from..]);
                quoted.extend(&cmd.quoted[from..]);
                plain.extend(&cmd.plain[from..]);
                continue;
            }
            let new = positional(w, args);
            if new == *w || was.quoted[i] {
                live.push(was.live[i] || (new != *w && cmd.live[from..].iter().any(|&l| l)));
                words.push(new);
                quoted.push(was.quoted[i]);
                plain.push(was.plain[i]);
                continue;
            }
            // Unquoted, bash splits what it's filled with at blanks and zsh keeps each argument whole; both drop an
            // empty one (`cargo $1 build`). Filled only when both run the same words, else left as written, and it asks.
            let whole = matches!(w.as_str(), "$@" | "${@}" | "$*" | "${*}");
            let zsh: Vec<&str> = if whole { args.iter().map(String::as_str).collect() } else { vec![new.as_str()] };
            let zsh: Vec<&str> = zsh.into_iter().filter(|a| !a.is_empty()).collect();
            let bash: Vec<&str> = new.split([' ', '\t', '\n']).filter(|p| !p.is_empty()).collect();
            let same = zsh == bash;
            for part in if same { bash } else { vec![w.as_str()] } {
                live.push(was.live[i] || (same && cmd.live[from..].iter().any(|&l| l)));
                words.push(part.to_string());
                quoted.push(false);
                plain.push(was.plain[i]);
            }
        }
        *c = Cmd { words, live, quoted, plain, ..was };
    }
    Some(out)
}

/// `word` with each `$1`…`$9`, `${N}`, and `$@` or `$*` in a longer word, as the call's `args`.
pub(super) fn positional(word: &str, args: &[String]) -> String {
    let (mut out, mut rest) = (String::new(), word);
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let r = &rest[at + 1..];
        let (n, len) = match r.strip_prefix('{').and_then(|b| b.split_once('}')) {
            Some((n, _)) if matches!(n, "@" | "*") || (!n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit())) => (n, n.len() + 2),
            _ if r.starts_with(|c: char| matches!(c, '1'..='9' | '@' | '*')) => (&r[..1], 1),
            _ => {
                out.push('$');
                rest = r;
                continue;
            }
        };
        match n {
            "@" | "*" => out.push_str(&args.join(" ")),
            n => out.push_str(n.parse::<usize>().ok().and_then(|n| args.get(n - 1)).map_or("", String::as_str)),
        }
        rest = &r[len..];
    }
    out + rest
}

/// What `xargs`, `parallel` or `find` reads its input into: a word that may be any folder.
pub(super) const INPUT: &str = "$INPUT";

/// The folders for a command `xargs`, `parallel` or `find` runs: a program of its own, whose words this shell
/// expanded first. Reading `$INPUT` there blurs none here. `INPUT` is never known (`note`): it is the input, never a
/// variable the command set (`INPUT=x; … | xargs …`, `parallel 'INPUT=x; git -C {} …'`).
pub(super) fn input_dirs(dirs: &Dirs) -> Dirs {
    Dirs { blurred: Default::default(), named: Default::default(), ..dirs.clone() }
}

/// The strings `xargs` or `parallel` puts its input in place of (`-I {}`, `-J %`, `-i`, `-rI{}`, `--replace=R`, and
/// each `--rpl` tag as well), how many of `opts`, the words after it, are its options, and whether it knew them all. An
/// option it doesn't know (`--max-args 1`) may take the next word: the command may start at any later word.
pub(super) fn input_place(opts: &[String]) -> (Vec<String>, usize, bool) {
    let (mut place, mut rpl, mut i, mut known) = (None, vec![], 0, true);
    while let Some(o) = opts.get(i).filter(|o| o.starts_with('-')) {
        i += 1;
        match o.as_str() {
            "-I" | "-J" => {
                place = opts.get(i).cloned();
                i += 1;
            }
            "-i" | "--replace" => place = Some("{}".into()),
            // parallel's `--rpl 'TAG perl'`: the tag, braces or not, is a replacement string too.
            "--rpl" => {
                rpl.extend(opts.get(i).and_then(|r| r.split_whitespace().next()).map(String::from));
                i += 1;
            }
            "-n" | "-L" | "-P" | "-s" | "-E" | "-R" | "-S" | "-d" | "-a" | "-j" | "-N" | "--jobs" | "--delay" | "--timeout" => i += 1,
            "--bar" | "--eta" | "--progress" | "--keep-order" | "--verbose" | "--null" | "--no-run-if-empty" => {}
            o if o.starts_with("--") => match o.strip_prefix("--replace=") {
                Some(p) => place = Some(p.into()),
                None => known &= o.contains('='),
            },
            // A bundle of short options (`-0rI{}`, `-rI {}`, `-kj4`): flags, then the place or a value in the rest of the
            // word or the next.
            o => {
                let mut rest = o[1..].trim_start_matches(|c| "0rtpxokv".contains(c)).chars();
                let (c, value) = (rest.next(), rest.as_str());
                match c {
                    Some('i') => place = Some(if value.is_empty() { "{}" } else { value }.into()),
                    Some('I' | 'J') if value.is_empty() => {
                        place = opts.get(i).cloned();
                        i += 1;
                    }
                    Some('I' | 'J') => place = Some(value.into()),
                    Some(c) if "nLPsERSdajN".contains(c) => i += value.is_empty() as usize,
                    // A flag it doesn't know (`parallel -kI@@`, `-vI@@`): the place may still be in the rest.
                    Some(_) => {
                        known = false;
                        if let Some(at) = o.find(['I', 'J']) {
                            match &o[at + 1..] {
                                "" => {
                                    place = opts.get(i).cloned();
                                    i += 1;
                                }
                                v => place = Some(v.into()),
                            }
                        }
                    }
                    None => {}
                }
            }
        }
    }
    // `-I` as the last word takes no value: its count stops at the words there are.
    (place.filter(|p| !p.is_empty()).into_iter().chain(rpl).collect(), i.min(opts.len()), known)
}

/// The words in `w` a command `xargs` or `parallel` runs may start at, `from` on: the first, and past an option it
/// doesn't know each later word, with the place for its input the options before it give.
pub(super) fn input_starts(w: &[String], from: usize) -> Vec<(usize, Vec<String>)> {
    let (mut place, n, mut known) = input_place(&w[from..]);
    let mut at = from + n;
    let mut starts = vec![(at, place.clone())];
    while !known && at < w.len() {
        let (p, n, k) = input_place(&w[at + 1..]);
        place.extend(p);
        (at, known) = (at + 1 + n, k);
        starts.push((at, place.clone()));
    }
    starts
}

/// The commands `cmd` runs with words from its input, when `xargs` or `find` runs them: each `xargs` or `find -exec`
/// command, past the words before `start` (assignments, `env -C`), with `{}` (or `xargs`' own string) as `$INPUT`, or
/// `$INPUT` after it when `xargs` has none. `-execdir` runs in the folder of what it found: a `cd $INPUT` first.
pub(super) fn input_runs(cmd: &Cmd, start: usize) -> Option<Vec<Vec<Cmd>>> {
    let w = &cmd.words;
    // `cmd` with the words at `keep`, the place `from` on as `$INPUT`, and `$INPUT` added after when it has no place.
    let input_cmd = |keep: Vec<usize>, from: usize, place: &[String]| {
        let mut c = Cmd { maybe: cmd.maybe, later: cmd.later, ..Default::default() };
        for i in keep {
            c.words.push(match i >= from {
                true => place.iter().fold(w[i].clone(), |w, p| w.replace(p, INPUT)),
                false => w[i].clone(),
            });
            c.live.push(cmd.live[i]);
            c.quoted.push(cmd.quoted[i]);
            c.plain.push(cmd.plain[i]);
        }
        if place.is_empty() {
            c.words.push(INPUT.into());
            c.live.push(false);
            c.quoted.push(false);
            c.plain.push(true);
        }
        c
    };
    if let Some(at) = w[..start].iter().position(|a| program(a) == "xargs") {
        // With no command, xargs runs `echo`.
        let starts = input_starts(w, at + 1).into_iter().filter(|(from, _)| *from < w.len());
        return Some(starts.map(|(from, place)| vec![input_cmd((0..at).chain(from..w.len()).collect(), from, &place)]).collect());
    }
    // `fd -x cmd`, `fd -X cmd` run it with each path for `{}` (`{/}`, `{.}`, …), or after it when it has none.
    if w.get(start).is_some_and(|a| program(a) == "fd") {
        let Some(x) = w.iter().skip(start).position(|a| matches!(a.as_str(), "-x" | "--exec" | "-X" | "--exec-batch")) else { return None };
        let from = start + x + 1;
        let end = w[from..].iter().position(|a| a == ";").map_or(w.len(), |e| from + e);
        let braces = ["{}".to_string()];
        let place = if w[from..end].iter().any(|a| parallel_input(a, &[]).contains(INPUT)) { &braces[..] } else { &[] };
        let mut c = input_cmd((0..start).chain(from..end).collect(), from, place);
        for word in &mut c.words[start..] {
            *word = parallel_input(word, &[]);
        }
        return Some(vec![vec![c]]);
    }
    if !w.get(start).is_some_and(|a| program(a) == "find") {
        return None;
    }
    let mut runs = vec![];
    let mut i = start + 1;
    while i < w.len() {
        let exec = &w[i];
        i += 1;
        if !matches!(exec.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
            continue;
        }
        let from = i;
        while w.get(i).is_some_and(|a| a != ";" && a != "+") {
            i += 1;
        }
        let mut r = vec![input_cmd((0..start).chain(from..i).collect(), from, &["{}".to_string()])];
        if exec.ends_with("dir") {
            let cd = Cmd { words: vec!["cd".into(), INPUT.into()], live: vec![false; 2], quoted: vec![false; 2], plain: vec![true; 2], maybe: cmd.maybe, later: cmd.later, ..Default::default() };
            r.insert(0, cd);
        }
        runs.push(r);
    }
    Some(runs)
}

/// `text` (what `parallel` runs) with each of its replacement strings (each of `place`, and `{}`, `{.}`, `{1}`, `{-1}`, `{+/}`,
/// `{= perl =}`: braces around no space, or `{=` to `=}`) as `$INPUT`. A shell group (`{ git pull; }`) stays. Input
/// parallel adds after a command with none isn't followed: its `:::` words are in sight.
pub(super) fn parallel_input(text: &str, place: &[String]) -> String {
    let text = place.iter().fold(text.to_string(), |t, p| t.replace(p, INPUT));
    let (mut out, mut rest) = (String::new(), text.as_str());
    while let Some(at) = rest.find('{') {
        let perl = rest[at..].starts_with("{=");
        let end = if perl { rest[at..].find("=}").map(|e| at + e + 1) } else { rest[at..].find('}').map(|e| at + e) };
        match end.filter(|&e| !rest[..at].ends_with('$') && (perl || !rest[at + 1..e].contains(char::is_whitespace))) {
            Some(e) => {
                out.push_str(&rest[..at]);
                out.push_str(INPUT);
                rest = &rest[e + 1..];
            }
            None => {
                out.push_str(&rest[..=at]);
                rest = &rest[at + 1..];
            }
        }
    }
    out + rest
}

/// Builtins the guard follows, which a function may take the name of.
pub(super) const FOLLOWED: &[&str] = &["cd", "chdir", "pushd", "popd", "builtin", "eval"];

/// Whether `cmd` defines a function named like one of `FOLLOWED`: `cd() …`, `cd pushd () …`, `function cd { … }`.
pub(super) fn redefines(cmd: &Cmd) -> bool {
    let w = &cmd.words;
    let named = |n: &String| FOLLOWED.contains(&n.as_str());
    if cmd.defines {
        return w.iter().any(named);
    }
    // Each `function`'s names, up to a keyword (`{`), where `function` is a keyword: `echo function cd` defines nothing.
    (0..w.len()).filter(|&i| w[i] == "function" && !cmd.quoted[i] && command_position(&w[..i], &cmd.quoted[..i])).any(|i| w[i + 1..].iter().take_while(|n| !KEYWORDS.contains(&n.as_str())).any(named))
}

/// Whether `cmd` is in a pipeline of more than one command, at any level (`{ cd x; } | cat`): bash runs each in a
/// subshell, zsh all but the last.
pub(super) fn piped(cmds: &[Cmd], cmd: &Cmd) -> bool {
    cmd.pipes.iter().any(|&(pipe, place)| place > 0 || cmds.iter().any(|c| c.pipes.contains(&(pipe, 1))))
}

/// The texts `$( … )` and `` ` … ` `` in `s` run (a here-document body), each as written between its brackets. What
/// it reads counts toward `work`: past `MAX_WORK` it stops, and `changes` asks.
pub(super) fn substitutions(s: &str, work: &std::cell::Cell<usize>) -> Vec<String> {
    // A backslash before a newline joins the lines first (`$\<newline>(` is `$(`); an escaped backslash stays as it is.
    let mut c: Vec<char> = vec![];
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match (ch, chars.peek()) {
            ('\\', Some('\n')) => {
                chars.next();
            }
            ('\\', Some(_)) => {
                c.push(ch);
                c.extend(chars.next());
            }
            _ => c.push(ch),
        }
    }
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\\' {
            // `\`` and `\$(` are literal text.
            i += 2;
        } else if c[i] == '$' && c.get(i + 1) == Some(&'(') {
            // Up to its `)`, read as the shell reads it (a `)` in a quote or after a backslash doesn't end it), or to
            // the end of the body.
            let end = lex(&mut Parse::default(), &c, i + 2, Some(')'));
            work.set(work.get() + end - i);
            let body = if end > i + 2 && c[end - 1] == ')' { &c[i + 2..end - 1] } else { &c[i + 2..end] };
            out.push(body.iter().collect());
            i += 2;
        } else if c[i] == '`' {
            // Up to the next backtick that isn't escaped, unescaped as the shell does. Each backtick starts one, whatever
            // pairing the ones before it would make: a backtick in a quote or a comment inside `$(…)` is only text.
            let (body, next) = backtick_body(&c, i + 1, false);
            work.set(work.get() + next - i);
            out.push(body.into_iter().collect());
            i += 1;
        } else {
            i += 1;
        }
        // The `changes` call for the last one asks.
        if work.get() > MAX_WORK {
            break;
        }
    }
    out
}
/// Where cd's and pushd's folder is among `args`, past their options (`-L`, `-P`, `-q`, bundles like `-LP`, up to and
/// including `--`), and whether `-P` is among them (zsh takes it over `-L` in any order). A lone `-` and a stack entry (`-2`, `+1`) are the word.
pub(super) fn dir_word(args: &[String]) -> (bool, Option<usize>) {
    let mut physical = false;
    for (i, a) in args.iter().enumerate() {
        if a == "--" {
            return (physical, Some(i + 1).filter(|&n| n < args.len()));
        }
        if a.len() < 2 || !a.starts_with('-') || stack_entry(a) {
            return (physical, Some(i));
        }
        physical |= a.contains('P');
    }
    (physical, None)
}

/// Whether the word at `i` follows a `--`: a folder, whatever it looks like.
pub(super) fn after_dashes(args: &[String], i: Option<usize>) -> bool {
    i.is_some_and(|i| i > 0 && args[i - 1] == "--")
}

/// `-2` or `+1`: an entry of the directory stack.
pub(super) fn stack_entry(word: &str) -> bool {
    word.len() > 1 && word.starts_with(['-', '+']) && word[1..].bytes().all(|b| b.is_ascii_digit())
}

/// Each `-C <folder>`, `-C<folder>`, `--chdir=<folder>` or `--chdir <folder>` of the `env`s before a command, in order
/// (a relative one goes from the one before), as one option or bundled (`-iC <folder>`).
pub(super) fn env_chdir(prefix: &[String]) -> Vec<&str> {
    let mut found = vec![];
    let mut it = prefix.iter().skip_while(|w| program(w) != "env").skip(1);
    while let Some(o) = it.next() {
        if let Some(d) = o.strip_prefix("--chdir=") {
            found.push(d);
        } else if o == "--chdir" {
            found.extend(it.next().map(String::as_str));
        } else if o.starts_with('-') && !o.starts_with("--") {
            // A bundle: options up to the first that takes a value, which is the rest of the word or the next word.
            let Some(at) = o.find(['C', 'u', 'P', 'S']) else { continue };
            let rest = &o[at + 1..];
            let value = if rest.is_empty() { it.next().map(String::as_str) } else { Some(rest) };
            if o.as_bytes()[at] == b'C' {
                found.extend(value);
            }
        }
    }
    found
}

/// The folders one command (not a `cd`, a shell or an `eval`) changes, run in `dirs`.
/// `lost` is set when git names a folder with no literal start (`git -C $X reset`): see `git_changes`.
pub(super) fn command_folders(name: &str, args: &[String], live: &[bool], vars: &[&String], dirs: &mut Dirs, lost: &mut bool) -> Vec<PathBuf> {
    match name {
        "git" => git_changes(dirs, vars, args, live, lost),
        tool @ ("cargo" | "npm" | "pnpm" | "yarn" | "bun") => {
            let (dir_flags, subs): (&[&str], _) = match tool {
                "cargo" => (&["--manifest-path"], CARGO_CHANGES),
                "npm" => (&["--prefix", "-C"], PM_CHANGES),
                "pnpm" => (&["--dir", "-C"], PM_CHANGES),
                _ => (&["--cwd"], PM_CHANGES),
            };
            let (given, sub) = flags(args, dir_flags, subs);
            // A bare `yarn` installs.
            let changes = sub.map_or(tool == "yarn", |s| subs.contains(&s));
            // These read a folder option anywhere: a word from an expansion may be one (`npm install $K`). A folder or a
            // subcommand from one with no literal start (`pnpm -C $X install`, `xargs npm`) may be any checkout.
            // One with a literal start (`--prefix ~/dev/$p`) may change the folder it starts in, as for `git -C`.
            if hidden_arg(tool, args) {
                *lost |= sub.is_some_and(expands) || (changes && given.iter().any(|d| placeless(d)));
                let mut found = unknown_in(dirs, None);
                if changes {
                    found.extend(given.iter().filter_map(|d| literal_folder(dirs, d)));
                }
                return with_named(found, &option_folders(dirs, args));
            }
            if !changes {
                return vec![];
            }
            // cargo builds in the manifest's folder. Node folds `..` as text, the kernel after the links: both are asked about.
            let folders = |d: &str| match d {
                d if folder_expands(d) => unknown_in(dirs, None),
                d if tool == "cargo" => dirs.at(d).and_then(|f| f.parent().map(Path::to_path_buf)).into_iter().collect(),
                d => [dirs.at_text(d), dirs.at(d)].into_iter().flatten().collect(),
            };
            if given.is_empty() { dirs.cwd.clone().into_iter().collect() } else { given.into_iter().flat_map(folders).collect() }
        }
        "xcodebuild" => {
            let reads = ["-list", "-showBuildSettings", "-version", "-showsdks", "-showdestinations", "-help"];
            if args.iter().any(|a| reads.contains(&a.as_str())) {
                return vec![];
            }
            // The folder of the project or workspace it names builds there too.
            let named = args.windows(2).filter(|w| matches!(w[0].as_str(), "-project" | "-workspace")).map(|w| w[1].as_str());
            let named: Vec<PathBuf> = named.flat_map(|n| if folder_expands(n) { unknown_in(dirs, None) } else { dirs.at(n).and_then(|p| p.parent().map(Path::to_path_buf)).into_iter().collect() }).collect();
            dirs.cwd.clone().into_iter().chain(named).collect()
        }
        _ => vec![],
    }
}

/// Every value of the folder `options` in `args` (`--dir x`, `--dir=x`, `-Cx`, `-sC x`, `--dir` by a prefix of three or
/// more letters, as npm takes it), since a tool may take the last of a repeated one. And the subcommand: the first word
/// that isn't the word after an option, or is in `subs`; else the first word. (`--filter x` takes a value the guard can't
/// tell from a subcommand.)
pub(super) fn flags<'a>(args: &'a [String], options: &[&str], subs: &[&str]) -> (Vec<&'a str>, Option<&'a str>) {
    let (mut values, mut words, mut after_option) = (vec![], vec![], false);
    // npm reads an attached value that starts with `-` as another option (`--tag=--prefix=x`).
    let mut items: Vec<&str> = vec![];
    for a in args {
        let mut a = a.as_str();
        items.push(a);
        while let Some(v) = a.strip_prefix('-').and_then(|_| a.split_once('=')).map(|(_, v)| v).filter(|v| v.starts_with('-')) {
            items.push(v);
            a = v;
        }
    }
    let mut it = items.into_iter();
    while let Some(a) = it.next() {
        let was = std::mem::replace(&mut after_option, false);
        let name = a.split_once('=').map_or(a, |(n, _)| n);
        let long = |o: &&str| o.starts_with("--") && name.len() > 2 && o.starts_with(name);
        let short = |o: &&str| !o.starts_with("--") && a.starts_with('-') && !a.starts_with("--") && a[1..].contains(&o[1..]);
        if options.iter().any(|o| long(o)) {
            // npm ignores an ambiguous prefix (`--pre`, `--pre=x`): the folder may be the current one.
            if !options.contains(&name) {
                values.push(".");
            }
            match a.strip_prefix(name).and_then(|r| r.strip_prefix('=')) {
                Some(v) => values.push(v),
                // The next word may be a value or the subcommand, so it's both.
                None if !options.contains(&name) => {
                    values.extend(it.clone().next());
                    after_option = true;
                }
                None => values.extend(it.next()),
            }
        } else if let Some(o) = options.iter().find(|o| short(o)) {
            let rest = a[1..].split_once(&o[1..]).map_or("", |(_, r)| r);
            let rest = rest.strip_prefix('=').unwrap_or(rest);
            match rest {
                "" => values.extend(it.next()),
                v => values.push(v),
            }
        } else if !a.starts_with(['-', '+']) {
            words.push((a, was));
        } else {
            after_option = true;
        }
    }
    let sub = words.iter().find(|w| !w.1 || subs.contains(&w.0)).or(words.first()).map(|w| w.0);
    (values, sub)
}

/// Whether an argument of cargo, npm, pnpm, yarn or bun comes from an expansion the guard can't read, other than the
/// attached value of an option that names no folder (`--filter=$PKG`; npm, yarn and bun read a value that starts with `-`
/// as an option: `npm --tag=$K`) or the script after `run`. A separate value (`npm --tag $K`) may be an option itself.
pub(super) fn hidden_arg(tool: &str, args: &[String]) -> bool {
    const VALUED: &[&str] = &["--filter", "-F", "-p", "--package", "--workspace", "-w", "--features", "--bin", "--example", "--test", "--bench", "--target", "--profile", "--loglevel", "--reporter", "--registry", "--tag", "--jobs", "-j", "--color"];
    args.iter().enumerate().any(|(i, a)| {
        let run = i > 0 && matches!(args[i - 1].as_str(), "run" | "run-script") && args[..i - 1].iter().all(|b| b.starts_with('-'));
        let value = if a.starts_with('-') { a.split_once('=').map_or(a.as_str(), |(_, v)| v) } else { a.as_str() };
        folder_expands(value) && !run && !(matches!(tool, "cargo" | "pnpm") && a.split_once('=').is_some_and(|(o, _)| VALUED.contains(&o)))
    })
}

/// Git's own subcommands. Anything else may be an alias, which can run any shell command (`!…`).
pub(super) const GIT_BUILTINS: &[&str] = &[
    "add", "am", "apply", "blame", "branch", "checkout", "cherry-pick", "clean", "clone", "commit", "config", "describe",
    "diff", "fetch", "grep", "init", "log", "ls-files", "merge", "mv", "pull", "push", "rebase", "remote", "reset", "restore",
    "revert", "rev-parse", "rm", "show", "stash", "status", "submodule", "switch", "tag", "worktree",
];

/// Git's global options that take no value and don't change where git looks or what it runs.
pub(super) const GIT_PLAIN_OPTIONS: &[&str] = &["-p", "--paginate", "-P", "--no-pager", "--no-replace-objects", "--no-optional-locks", "--literal-pathspecs", "--no-advice"];

/// Whether `command` is plain git, so it runs with the run's GIT_CEILING_DIRECTORIES: only `git <subcommand> <args>`,
/// one or more joined by `&&` or `;`, each run directly (`plain_shell`), with only the global options git can't be
/// moved by and a built-in subcommand (`plain_git_args`). Anything else may move the ceiling, so the guard walks up.
pub(super) fn plain_git(command: &str, cwd: &Path, ceiling: &[PathBuf]) -> bool {
    let cmds = if plain_shell(command) { parse(command).unwrap_or_default() } else { vec![] };
    !cmds.is_empty()
        && cmds.iter().all(|c| match c.words.split_first() {
            Some((git, args)) if git == "git" => plain_git_args(args, cwd, ceiling),
            _ => false,
        })
}

/// Whether `command` has no shell feature but quotes, `;` and `&&`: no wrapper syntax, pipe, redirection, subshell,
/// expansion, glob, history, comment, background job or second line.
pub(super) fn plain_shell(command: &str) -> bool {
    !command.contains(['$', '`', '\\', '|', '<', '>', '(', ')', '{', '}', '*', '?', '[', ']', '~', '#', '!', '\n']) && !command.replace("&&", "").contains('&')
}

/// Whether git's `args` are global options from `GIT_PLAIN_OPTIONS` or a `-C` inside a `ceiling` folder, then a
/// built-in subcommand. Any other option before the subcommand may take a value (`--namespace x`) or move git.
pub(super) fn plain_git_args(args: &[String], cwd: &Path, ceiling: &[PathBuf]) -> bool {
    let mut it = args.iter().map(String::as_str);
    loop {
        match it.next() {
            Some("-C") => {
                if !it.next().is_some_and(|d| inside_ceiling(d, cwd, ceiling)) {
                    return false;
                }
            }
            Some(o) if GIT_PLAIN_OPTIONS.contains(&o) => {}
            Some(sub) => return GIT_BUILTINS.contains(&sub),
            None => return false,
        }
    }
}

/// Whether `dir`, from `cwd` with symlinks followed, is in one of the `ceiling` folders.
pub(super) fn inside_ceiling(dir: &str, cwd: &Path, ceiling: &[PathBuf]) -> bool {
    resolve(cwd, dir, true).map(real).is_some_and(|d| ceiling.iter().any(|c| crate::sys::within(&d, c)))
}

/// The folders a git command changes, past its global options: its work tree (`--work-tree`, `GIT_WORK_TREE`) and
/// the checkout its repository is in (`--git-dir`, `GIT_DIR`), each by default the repository git finds from the
/// folder (`-C`): the nearest one up, which for an agent's workspace that isn't a clone is the user's checkout around
/// it. Every subcommand changes them but the ones that only read (`git_reads`).
///
/// What the shell expands (braces, globs) or an earlier command of this run may still make (a folder, a link, a
/// `.git` file) hides the folder or repository: then the answer is `unknown_in`. A folder option with no literal start
/// (`-C $X`, `--git-dir="$(…)"`) may be any checkout, as after `cd $X`: when the subcommand changes it, `lost` is set.
pub(super) fn git_changes(outer: &mut Dirs, vars: &[&String], args: &[String], live: &[bool], lost: &mut bool) -> Vec<PathBuf> {
    let mut dirs = outer.clone();
    let literal = named_folders(&dirs, vars, args);
    let (mut tree, mut git_dir) = (None, None);
    // The folder options from a variable, a substitution, a glob or braces: whether any has no literal start, and what
    // they may change. Known only to the shell, so they're asked about once the subcommand is known to change anything.
    let mut hidden: Option<(bool, Vec<PathBuf>)> = outer.git_env_unknown.then(|| (true, unknown_in(&dirs, None)));
    fn hide(hidden: &mut Option<(bool, Vec<PathBuf>)>, dirs: &Dirs, d: &str) {
        let (lost, found) = hidden.get_or_insert_with(Default::default);
        *lost |= placeless(d);
        found.extend(unknown_in(dirs, Some(d)));
    }
    // A word the guard can't read past: what git may change is unknown, and the folder options hidden so far still ask.
    let give_up = |dirs: &Dirs, hidden: &Option<(bool, Vec<PathBuf>)>, path: Option<&str>, lost: &mut bool| {
        let mut found = unknown_in(dirs, path);
        if let Some((placeless, h)) = hidden {
            *lost |= placeless;
            found.extend(h.iter().cloned());
        }
        with_named(found, &literal)
    };
    for v in vars {
        if let Some(d) = git_env_value(v).filter(|d| folder_expands(d)) {
            hide(&mut hidden, &dirs, d);
        } else if let Some(d) = v.strip_prefix("GIT_WORK_TREE=") {
            tree = Some(dirs.at(d));
        } else if let Some(d) = v.strip_prefix("GIT_DIR=") {
            git_dir = Some(dirs.at(d));
        }
    }
    // Braces the shell expands before git sees them (`git -C {../..,reset} --hard`). Past the budget, a folder option
    // may be among the words not read yet (`git -C $X {a,b}…{a,b} reset`): it may be any checkout.
    let Some(args) = expand_args(args, live) else {
        *lost = true;
        return give_up(&dirs, &hidden, None, lost);
    };
    let hid = |k: usize| args.get(k).is_some_and(|(w, live)| hides(w, *live));
    let mut i = 0;
    let sub = loop {
        // No subcommand but past a folder from an expansion: it may be several words (`xargs -L1 git -C` adds
        // `<folder> reset --hard`, bash splits an unquoted `$X`), the subcommand among them.
        let Some((a, _)) = args.get(i) else {
            return if hidden.is_some() && args.last().is_some_and(|(w, _)| folder_expands(w)) { give_up(&dirs, &hidden, None, lost) } else { vec![] };
        };
        i += 1;
        let a = a.as_str();
        let value = |o: &str| a.strip_prefix(o).and_then(|r| r.strip_prefix('='));
        let takes_value = GIT_VALUED.contains(&a);
        // A variable, a substitution, a glob or braces in a folder option: the shell tells git where, the guard can't.
        let dir_option = matches!(a, "-C" | "--work-tree" | "--git-dir");
        let dir_value = if dir_option { args.get(i).map(|(d, live)| (d.as_str(), *live)) } else { value("--work-tree").or(value("--git-dir")).map(|d| (d, args[i - 1].1)) };
        if let Some((d, _)) = dir_value.filter(|(d, live)| folder_expands(d) || hides(d, *live)) {
            hide(&mut hidden, &dirs, d);
            i += dir_option as usize;
            continue;
        }
        // An option or subcommand from an expansion (`git $K checkout .`) may be any of them. With no literal start
        // (`xargs git` with its input as the words), it may be a folder option too: any checkout.
        if expands(a) {
            *lost |= placeless(a);
            return give_up(&dirs, &hidden, None, lost);
        }
        if hid(i - 1) || (takes_value && hid(i)) {
            let path = if takes_value && hid(i) { args.get(i).map(|w| w.0.as_str()) } else { value("--git-dir").or(value("--work-tree")) };
            return give_up(&dirs, &hidden, path, lost);
        }
        let mut next = || {
            i += 1;
            args.get(i - 1).and_then(|(d, _)| dirs.at(d))
        };
        match a {
            "-C" => {
                let to = next();
                dirs.cwd = to;
            }
            "--work-tree" => {
                tree = Some(next());
            }
            "--git-dir" => {
                git_dir = Some(next());
            }
            _ if value("--work-tree").is_some() => {
                tree = Some(value("--work-tree").and_then(|d| dirs.at(d)));
            }
            _ if value("--git-dir").is_some() => {
                git_dir = Some(value("--git-dir").and_then(|d| dirs.at(d)));
            }
            // `-c core.worktree=x` names the work tree as `--work-tree` does.
            "-c" => {
                // A key from an expansion (`-c $K=x`, `-c $E`) may be `core.worktree`.
                if args.get(i).is_some_and(|(w, _)| expands(w.split_once('=').map_or(w.as_str(), |(k, _)| k))) {
                    return give_up(&dirs, &hidden, None, lost);
                }
                if let Some((_, v)) = args.get(i).and_then(|(w, _)| w.split_once('=')).filter(|(k, _)| k.eq_ignore_ascii_case("core.worktree")) {
                    // A variable or a substitution, as in any folder option.
                    if folder_expands(v) {
                        hide(&mut hidden, &dirs, v);
                    } else {
                        tree = Some(dirs.at(v));
                    }
                }
                i += 1;
            }
            // `--config-env core.worktree=V`: the work tree is in `$V`, which may be any checkout.
            "--config-env" if args.get(i).is_some_and(|(w, _)| w.to_ascii_lowercase().starts_with("core.worktree")) => {
                *lost = true;
                return give_up(&dirs, &hidden, None, lost);
            }
            _ if a.to_ascii_lowercase().starts_with("--config-env=core.worktree") => {
                *lost = true;
                return give_up(&dirs, &hidden, None, lost);
            }
            _ if takes_value => i += 1,
            o if o.starts_with('-') => {}
            sub => break sub,
        }
    };
    let rest: Vec<&str> = args[i..].iter().map(|(w, _)| w.as_str()).collect();
    if git_reads(sub, &rest) || (sub == "config" && rest.iter().any(|a| matches!(*a, "--global" | "--system"))) {
        return vec![];
    }
    if let Some((placeless, mut found)) = hidden {
        *lost |= placeless;
        // A literal `-C` after a hidden option still moves git (`--work-tree=./$S -C ../..`).
        found.extend(unknown_in(&dirs, None));
        return with_named(found, &literal);
    }
    // GIT_DIR or GIT_WORK_TREE anywhere in the command: git may use a repository the guard can't follow. A relative
    // one is read from the folder `-C` moves to, not from the one before it.
    // `clone` and `init` make a new repository: in the folder they name, or the folder they run in, not the one around it.
    if let Some(valued) = match sub {
        "clone" => Some(&["--branch", "--origin", "--config", "--depth", "--reference", "--reference-if-able", "--template", "--separate-git-dir", "--upload-pack", "--jobs", "--filter", "--shallow-since", "--shallow-exclude", "--server-option", "--bundle-uri", "-b", "-o", "-c", "-u", "-j"][..]),
        "init" => Some(&["--initial-branch", "--template", "--separate-git-dir", "--object-format", "--ref-format", "-b"][..]),
        _ => None,
    } {
        let (mut words, mut git_dir) = (vec![], None);
        let mut it = rest.iter();
        while let Some(a) = it.next() {
            // Git takes a long option by any unique prefix (`--orig`, `--dep`, `--separate-g`).
            let (name, inline) = a.split_once('=').map_or((*a, None), |(n, v)| (n, Some(v)));
            let long = if name.starts_with("--") { valued.iter().copied().find(|v| *v == name).or_else(|| valued.iter().copied().find(|v| v.starts_with(name))) } else { valued.iter().copied().find(|v| *v == name) };
            match (long, inline) {
                (Some("--separate-git-dir"), Some(d)) => git_dir = Some(d),
                (Some("--separate-git-dir"), None) => git_dir = it.next().copied(),
                (Some(_), None) => drop(it.next()),
                (Some(_), Some(_)) => {}
                (None, _) if !a.starts_with('-') => words.push(*a),
                (None, _) => {}
            }
        }
        // `clone <repository> [<folder>]`, `init [<folder>]`, and the repository's own folder when it's apart.
        let target = words.get(if sub == "clone" { 1 } else { 0 });
        let target = target.map_or(dirs.cwd.clone(), |t| dirs.at(t));
        return [target, git_dir.and_then(|d| dirs.at(d))].into_iter().flatten().collect();
    }
    let found = dirs.cwd.map(|d| repo_root(d, &dirs.ceiling));
    // A `.git` file or link points at the repository, which may be another checkout's.
    let linked = found.as_deref().map(linked_repos).unwrap_or_default();
    // The checkout a `.git` folder belongs to.
    let repos: Vec<PathBuf> = match git_dir {
        Some(d) => d.into_iter().collect(),
        None if linked.is_empty() => found.clone().into_iter().collect(),
        None => linked,
    };
    let repos = repos.into_iter().map(|d| if d.ends_with(".git") { d.parent().map(Path::to_path_buf).unwrap_or(d) } else { d });
    tree.unwrap_or(found).into_iter().chain(repos).chain(outer.git_env.iter().cloned()).collect()
}

/// The folder an assignment to `GIT_WORK_TREE` or `GIT_DIR` names (`GIT_DIR=x/.git` is `x/.git`).
pub(super) fn git_env_value(word: &str) -> Option<&str> {
    word.strip_prefix("GIT_WORK_TREE=").or(word.strip_prefix("GIT_DIR="))
}

/// The folders a git command names with a literal absolute path before its subcommand (`-C`, `--work-tree`, `--git-dir`,
/// `-c core.worktree=`, `GIT_DIR=`, `GIT_WORK_TREE=`), and those an earlier command of the line set: they are asked
/// about even when the folder git runs in is unknown.
pub(super) fn named_folders(dirs: &Dirs, vars: &[&String], args: &[String]) -> Vec<PathBuf> {
    let mut values: Vec<&str> = vars.iter().filter_map(|v| git_env_value(v)).collect();
    let mut it = args.iter().map(String::as_str);
    while let Some(a) = it.next() {
        match a {
            "-C" | "--work-tree" | "--git-dir" => values.extend(it.next()),
            "-c" => values.extend(it.next().and_then(|c| c.split_once('=')).filter(|(k, _)| k.eq_ignore_ascii_case("core.worktree")).map(|(_, v)| v)),
            _ if GIT_VALUED.contains(&a) => drop(it.next()),
            _ => match a.strip_prefix("--work-tree=").or(a.strip_prefix("--git-dir=")) {
                Some(v) => values.push(v),
                None if a.starts_with('-') || expands(a) => {}
                None => break,
            },
        }
    }
    let absolute = |p: &str| p.starts_with(['/', '~']) || p.starts_with("$HOME") || p.starts_with("${HOME}");
    let paths = values.into_iter().filter(|v| absolute(v) && !folder_expands(v)).filter_map(|v| dirs.at(v));
    paths.map(|p| if p.ends_with(".git") { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p }).chain(dirs.git_env.iter().cloned()).collect()
}

/// The folders a package manager or cargo is given with a literal absolute folder option (`-C`, `--dir`, `--prefix`, `--cwd`,
/// `--manifest-path`), attached or not: asked about even when another word of the command can't be placed.
pub(super) fn option_folders(dirs: &Dirs, args: &[String]) -> Vec<PathBuf> {
    let mut found = vec![];
    let mut it = args.iter().map(String::as_str);
    while let Some(a) = it.next() {
        let (name, attached) = a.split_once('=').map_or((a, None), |(n, v)| (n, Some(v)));
        if !matches!(name, "-C" | "--dir" | "--prefix" | "--cwd" | "--manifest-path") {
            continue;
        }
        let Some(v) = attached.or_else(|| it.next()) else { break };
        if v.starts_with(['/', '~']) || v.starts_with("$HOME") || v.starts_with("${HOME}") {
            let p = dirs.at(v).filter(|_| !folder_expands(v));
            found.extend(p.map(|p| if name == "--manifest-path" { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p }));
        }
    }
    found
}

pub(super) fn with_named(mut found: Vec<PathBuf>, named: &[PathBuf]) -> Vec<PathBuf> {
    found.extend(named.iter().cloned());
    found
}

/// What a command whose folder, work tree or repository the guard can't name may change: the folder the literal part of
/// `path` names (`<projects>/lof?` is `<projects>`) and the topmost checkout around where it runs. A folder it can't
/// name isn't asked about.
pub(super) fn unknown_in(dirs: &Dirs, path: Option<&str>) -> Vec<PathBuf> {
    let literal = path.and_then(|p| literal_folder(dirs, p));
    let hidden = dirs.cwd.as_deref().or(dirs.start.as_deref()).map(outermost_checkout);
    literal.into_iter().chain(hidden).chain(dirs.visited()).collect()
}

/// The folder a path with a variable, a substitution, a glob or braces starts from (`literal_start`).
pub(super) fn literal_folder(dirs: &Dirs, path: &str) -> Option<PathBuf> {
    let prefix = literal_start(path);
    dirs.at(if prefix.is_empty() && path.starts_with('/') { "/" } else if prefix.is_empty() { "." } else { &prefix })
}

/// The parts of `path` before the first that has a variable, a substitution, a glob or braces (`~/dev/lo*/x` is `~/dev`).
pub(super) fn literal_start(path: &str) -> String {
    path.split('/').take_while(|p| !folder_expands(p) && !p.contains(['*', '?', '[', '{'])).collect::<Vec<_>>().join("/")
}

/// Whether `path` has no literal start (`$X`, `lo*`, `"$(…)"/x`): it may be any folder.
pub(super) fn placeless(path: &str) -> bool {
    literal_start(path).is_empty() && !path.starts_with('/')
}

/// `path` with symlinks followed, even when it doesn't exist yet (a folder `clone` will make): its nearest folder that
/// exists is resolved, and the rest put back on. A dangling symlink on the way counts as where it points.
pub(super) fn real(path: PathBuf) -> PathBuf {
    real_at(path, 0)
}

pub(super) fn real_at(path: PathBuf, links: usize) -> PathBuf {
    for base in path.ancestors() {
        let rest = path.strip_prefix(base).unwrap_or(Path::new(""));
        if let Ok(r) = crate::sys::canonical(base) {
            return if rest.as_os_str().is_empty() { r } else { r.join(rest) };
        }
        // As many links as the system follows (a loop never resolves).
        if links < 40
            && let Ok(to) = std::fs::read_link(base)
        {
            let to = base.parent().map_or(to.clone(), |p| p.join(&to));
            return real_at(to.join(rest), links + 1);
        }
    }
    path
}

/// The checkout git works on from `folder`: the nearest folder up holding a `.git`, or `folder` when none does.
/// Symlinks are followed first, as git does. From below a `ceiling` folder, git doesn't look in it or above.
pub(super) fn repo_root(folder: PathBuf, ceiling: &[PathBuf]) -> PathBuf {
    let folder = real(folder);
    let below = |d: &Path| ceiling.iter().any(|c| d != c && crate::sys::within(d, c));
    let stop = ceiling.iter().any(|c| folder != *c && crate::sys::within(&folder, c));
    folder.ancestors().take_while(|d| !stop || below(d)).find(|d| d.join(".git").exists()).map(Path::to_path_buf).unwrap_or(folder)
}

/// Where a `.git` in `root` that isn't a plain folder (a file `gitdir: x`, or a link to another `.git`) sends git: the
/// checkout that holds that repository, and the one that holds the common repository its `commondir` file names.
pub(super) fn linked_repos(root: &Path) -> Vec<PathBuf> {
    use std::io::Read;
    // The first line of a small file, with `prefix` taken off.
    let line = |file: &Path, prefix: &str| -> Option<String> {
        let mut text = String::new();
        std::fs::File::open(file).ok()?.take(4096).read_to_string(&mut text).ok()?;
        text.lines().next()?.strip_prefix(prefix).map(|l| l.trim().to_string())
    };
    let dot = root.join(".git");
    let Ok(meta) = std::fs::symlink_metadata(&dot) else { return vec![] };
    let target = real(dot.clone());
    let gitdir = if meta.is_file() || (meta.is_symlink() && target.is_file()) {
        let from = if meta.is_file() { root } else { target.parent().unwrap_or(root) };
        match line(&target, "gitdir:") {
            Some(d) => real(from.join(d)),
            None => return vec![],
        }
    } else if meta.is_symlink() {
        target
    } else {
        return vec![];
    };
    // The checkout holding a `.git` folder: the one it is in, else the repository's folder itself.
    let checkout = |d: &Path| d.ancestors().find(|a| a.file_name().is_some_and(|n| n == ".git")).and_then(Path::parent).map_or(d.to_path_buf(), Path::to_path_buf);
    let common = line(&gitdir.join("commondir"), "").map(|c| real(gitdir.join(c)));
    [Some(checkout(&gitdir)), common.map(|c| checkout(&c))].into_iter().flatten().collect()
}

/// The topmost checkout around `folder`: where a command whose target the guard can't list may act.
pub(super) fn outermost_checkout(folder: &Path) -> PathBuf {
    let folder = real(folder.to_path_buf());
    folder.ancestors().filter(|d| d.join(".git").exists()).last().map(Path::to_path_buf).unwrap_or(folder)
}

/// Whether the shell turns `word` into names the guard can't list: it has a glob or braces (`{a,b}`, `{1..3}`) outside
/// quotes (`live`, from the lexer). The ones a git word has are expanded first (`expand_args`).
/// A folder word with a variable, a command substitution or a backtick: where it goes is known only to the shell.
pub(super) fn expands(word: &str) -> bool {
    // `~-`, `~1`: another folder, which the guard can't tell (`~`, `~/x`, `~+` and `~user` of a user that exists it can).
    let other_tilde = word.starts_with('~') && !(word == "~" || word.starts_with("~/") || word == "~+" || word.starts_with("~+/") || tilde_user(word).is_some());
    word.contains(['$', '`']) || other_tilde
}

/// `expands` for a folder option's value: `$HOME` and `${HOME}` at the start are the home folder, which the guard knows.
/// `$PWD` and `$(pwd)` are not: a command can set `PWD`, redefine `pwd`, or run in another folder than the shell expands it in.
pub(super) fn folder_expands(word: &str) -> bool {
    let rest = ["$HOME", "${HOME}"].iter().find_map(|h| word.strip_prefix(h).filter(|r| r.is_empty() || r.starts_with('/'))).unwrap_or(word);
    expands(rest)
}

pub(super) fn hides(word: &str, live: bool) -> bool {
    let braces = word.find('{').is_some_and(|i| !word[..i].ends_with('$') && word[i..].contains('}') && (word[i..].contains(',') || word[i..].contains("..")));
    live && (word.contains(['*', '?', '[']) || braces)
}

/// `args` with the braces of each unquoted word expanded as the shell does, each with whether it still may hold a glob.
/// None when it can't tell: braces in a word that is partly quoted, or an expansion too long to list.
pub(super) fn expand_args(args: &[String], live: &[bool]) -> Option<Vec<(String, bool)>> {
    let mut out = vec![];
    for (a, &live) in args.iter().zip(live) {
        if !live || !a.contains('{') {
            out.push((a.clone(), live));
        } else if a.contains(char::is_whitespace) {
            return None;
        } else {
            let mut budget = 4096;
            out.extend(expand_braces(a, &mut budget)?.into_iter().filter(|w| !w.is_empty()).map(|w| (w, true)));
        }
    }
    Some(out)
}

/// The words the shell makes of `word` by brace expansion: `{a,b}` is two. `${x}`, `{x}` and `{}` are literal, and a
/// sequence (`{1..3}`) stays as it is (`hides`). None past `budget` words.
pub(super) fn expand_braces(word: &str, budget: &mut usize) -> Option<Vec<String>> {
    let b = word.as_bytes();
    let Some(open) = (0..b.len()).find(|&i| b[i] == b'{' && (i == 0 || b[i - 1] != b'$')) else { return Some(vec![word.to_string()]) };
    let (mut depth, mut commas, mut close) = (0, vec![], None);
    for (i, c) in b.iter().enumerate().skip(open) {
        match c {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            b',' if depth == 1 => commas.push(i),
            _ => {}
        }
    }
    let Some(close) = close.filter(|_| !commas.is_empty()) else { return Some(vec![word.to_string()]) };
    let (pre, post) = (&word[..open], &word[close + 1..]);
    let mut out = vec![];
    let mut start = open + 1;
    for end in commas.iter().chain([&close]) {
        out.extend(expand_braces(&format!("{pre}{}{post}", &word[start..*end]), budget)?);
        start = end + 1;
    }
    *budget = budget.checked_sub(out.len())?;
    Some(out)
}

/// Whether a git subcommand, with its arguments, only reads.
pub(super) fn git_reads(sub: &str, rest: &[&str]) -> bool {
    let has = |opts: &[&str]| rest.iter().any(|a| opts.contains(a));
    let words = || rest.iter().filter(|a| !a.starts_with('-'));
    let first = rest.first().copied();
    match sub {
        "status" | "log" | "diff" | "show" | "fetch" | "rev-parse" | "rev-list" | "ls-files" | "ls-tree" | "ls-remote" | "blame"
        | "grep" | "describe" | "shortlog" | "cat-file" | "show-ref" | "for-each-ref" | "merge-base" | "name-rev"
        | "range-diff" | "cherry" | "check-ignore" | "count-objects" | "var" | "help" | "version" | "patch-id" | "diff-tree"
        | "diff-index" | "diff-files" | "check-ref-format" | "check-attr" | "show-branch" | "whatchanged" | "verify-commit"
        | "verify-tag" => true,
        // Plumbing that writes only with an option: `-w` stores the object, `--lost-found` keeps the dangling ones. Git takes bundled short options (`-wt blob`) and unique long prefixes (`--lost-f`, `--write-t`), so any `w` in a short option and any `--l*` or `--w*` asks. `merge-tree` writes by default, so it always asks.
        "hash-object" | "fsck" => !rest.iter().any(|a| a.starts_with("--l") || a.starts_with("--w") || (a.starts_with('-') && !a.starts_with("--") && a.contains('w'))),
        // Listing: no name given, or a listing option (`--merged` and the like imply `--list`).
        "branch" => {
            let lists = ["--list", "-l", "--show-current", "--contains", "--no-contains", "--merged", "--no-merged", "--points-at"];
            let changes = ["-d", "-D", "--delete", "-m", "-M", "--move", "-c", "-C", "--copy", "-f", "--force", "-u", "--set-upstream-to", "--unset-upstream", "--edit-description"];
            !has(&changes) && !rest.iter().any(|a| a.starts_with("--set-upstream-to=")) && (words().next().is_none() || has(&lists))
        }
        "tag" => !has(&["-d", "--delete", "-a", "-s", "-f", "--force", "-m", "-F", "-u"]) && (words().next().is_none() || has(&["-l", "--list"])),
        "remote" => matches!(first, None | Some("-v" | "--verbose" | "show" | "get-url")),
        "stash" => matches!(first, Some("list" | "show")),
        "clean" => has(&["-n", "--dry-run"]),
        "worktree" => first == Some("list"),
        "submodule" => matches!(first, Some("status" | "summary")),
        "reflog" => matches!(first, None | Some("show" | "exists")),
        // `config <key>` reads it; `config <key> <value>` sets it.
        "config" => {
            let sets = rest.iter().any(|a| ["--unset", "--add", "--replace", "--remove", "--rename", "--edit", "-e"].iter().any(|o| a.starts_with(o)));
            has(&["--get", "--get-all", "--get-regexp", "--get-urlmatch", "--list", "-l"])
                || matches!(first, Some("get" | "list"))
                || (!sets && words().count() == 1)
        }
        _ => false,
    }
}

/// `~name` or `~name/rest` with the home folder of the user `name` (from the user database). None when there is no such user.
#[cfg(unix)]
pub(super) fn tilde_user(path: &str) -> Option<String> {
    let (name, rest) = path.strip_prefix('~')?.split_once('/').map_or((&path[1..], ""), |(n, r)| (n, &path[path.len() - r.len() - 1..]));
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
        return None;
    }
    let name = std::ffi::CString::new(name).ok()?;
    let mut buf = vec![0 as libc::c_char; 4096];
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: the buffer outlives the call, and `pw_dir` is read before it is dropped.
    let home = unsafe {
        libc::getpwnam_r(name.as_ptr(), &mut pw, buf.as_mut_ptr(), buf.len(), &mut found);
        if found.is_null() || pw.pw_dir.is_null() {
            return None;
        }
        std::ffi::CStr::from_ptr(pw.pw_dir).to_string_lossy().into_owned()
    };
    Some(format!("{home}{rest}"))
}

/// Windows has no user database to look `~name` up in.
#[cfg(not(unix))]
pub(super) fn tilde_user(_path: &str) -> Option<String> {
    None
}

/// `path` from `cwd`, `~` and `$HOME` expanded, a Git Bash path (`/c/...`, `/tmp`) read where Git Bash mounts it on
/// Windows, and `..` folded (after the links on the way are followed when `physical`). None when it holds another
/// variable or a substitution, or is a Git Bash path Loft can't place (`/proc/self/cwd`).
pub(super) fn resolve(cwd: &Path, path: &str, physical: bool) -> Option<PathBuf> {
    let home = || dirs::home_dir().map(|h| h.to_string_lossy().into_owned());
    let path = match path {
        p if p.starts_with('/') => crate::sys::from_bash_path(p)?.into_owned(),
        p if p == "~" || p.starts_with("~/") => format!("{}{}", home()?, &p[1..]),
        p if p.starts_with("$HOME") => format!("{}{}", home()?, &p[5..]),
        p if p.starts_with("${HOME}") => format!("{}{}", home()?, &p[7..]),
        // `~-`, `~1`: another folder the guard can't tell.
        p if p.starts_with('~') => tilde_user(p)?,
        p => p.to_string(),
    };
    if path.contains(['$', '`']) {
        return None;
    }
    let mut out = PathBuf::new();
    for c in cwd.join(path).components() {
        match c {
            // Git and the kernel follow a link before they go up: `lnk/..` is the folder holding what `lnk` points at.
            // The shell's `cd` folds the text (`physical` is false).
            Component::ParentDir => {
                if physical {
                    out = real(out);
                }
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    Some(out)
}
