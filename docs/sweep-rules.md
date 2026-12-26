# Teaching the sweep a new stack

The daily sweep and Clean's preview remove build output from the agents' workspaces. What counts as build
output is one table, `RULES` in `backend/src/sweep.rs`, and outside clones a second one, `SIGNED`
([below](#outside-clones)). Nothing else in the sweep names a build folder.

## A rule

```rust
generic("bin", DOTNET),         // folder, markers; only when git ignores it
rule("Carthage/Build", &["Cartfile"]),
rule("node_modules", &[]),
generic("dist", &["package.json"]),
rule("*.tsbuildinfo", &[]),
```

- **folder**: a folder name, or a path from its parent, like `ios/build` or `Carthage/Build`. It matches folders
  only: a file called `dist` or `target` is somebody's file. A name with a `*` (`*.tsbuildinfo`) matches files
  instead: TypeScript writes its incremental build state as one file beside each `tsconfig.json`.
- **markers**: files that must sit in the folder's parent. The folder is build output only when at least one is
  there. A `*` matches any run of characters: `*.csproj` is any file ending in `.csproj`, `requirements*.txt`
  matches `requirements.txt` and `requirements-dev.txt`.
- **no markers** (`&[]`) is only for names that never hold anything but rebuildable files (`node_modules`,
  `DerivedData`). `.venv` needs a Python project beside it (`pyproject.toml`, `requirements*.txt`, `setup.py`,
  `setup.cfg` or `Pipfile`).

## Build cache

Some build output only speeds up the next build of the same tree: deleting it costs a slower build, never a
download. Those rows are `cache(…)` instead of `rule(…)`:

```rust
cache("target/*/incremental", &["Cargo.toml"]),  // a `*` in a path stands for any one folder
cache(".next/cache", &["package.json"]),
```

| Stack | Build cache |
| --- | --- |
| Rust | `target/<profile>/incremental` (beside `Cargo.toml`), `.cargo-build/<profile>/incremental` |
| Next.js | `.next/cache` (beside `package.json`) |
| Turborepo | `.turbo` (beside `package.json`) |
| Nx | `.nx/cache` (beside `nx.json`) |
| Node tools (Babel, Vite, ESLint, Webpack…) | `node_modules/.cache` |

A Build cache row is build output like any other: the daily sweep takes it by age, and Clean's Check doesn't let it lock
a clone. Its folder may sit inside another row's (`.next/cache` in `.next`): the sweep looks for it there too.

The Sweep at the end of a ticket runs once the Delivery ends a ticket (its reviewers passed it, or it closed), in the
workspace of each agent that worked on it: its Dev and the reviewers whose verdict it has. It waits for each agent's
run to end, and tickets that end before it runs share one sweep per agent ("Sweep at ticket end #5, #6" in the log).
The Sweeps at the end of the same ticket share one log, with every agent's lines and their totals: a Sweep goes on with
the last sweep's log when that one was for one of its tickets too, also when its agent's run held it back. Any other
sweep (the daily one, one for other tickets) starts a new log. Settings → Disk shows the last log.
What the type changes is that Sweep for reviewers (Code reviewer, QA and Security,
`drops_build_cache` in `sweep.rs`): their Build cache goes whatever its age, since they build each PR only a few
times. The rest of their build output (`deps`, `node_modules`, `.next/server`) keeps the age rule, and a Dev keeps
its Build cache under the caps below. Where the tool has a switch Loft can write in the workspace, a reviewer's cache
isn't even made: the `.cargo/config.toml` Loft writes in every workspace before each run has `incremental = false`
for a reviewer, and a role change takes effect from the agent's next run.

An agent that works often never leaves its `.cargo-build/` old enough for the age rule, so every Sweep, the daily one
and the one at the end of a ticket, also holds it to two caps:

| In `.cargo-build/` | Cap | Past it |
| --- | --- | --- |
| Build cache: the profiles' `incremental` folders together | 6 GB (`INCREMENTAL_CAP`) | all of them go |
| The rest, not counting the Build cache | 8 GB (`DEPS_CAP`) | the profiles' `deps` files no build wrote for a day go, oldest first, until it's under |

A build with `--target` puts its profiles a folder deeper, so both caps, and the Sweep at a ticket's end for reviewers,
take the profiles right in `.cargo-build/` (`debug`) and those in a target's folder (`x86_64-pc-windows-msvc/debug`)
alike. A folder is a profile when it has `incremental`, `deps` or `build` in it.

The first is sized for a Dev's cache to outlive its ticket: on Loft's own repo it takes 4.5 GB, and without it the next
ticket's first build compiles the whole backend again.

A new stack's cache is one more `cache(…)` row and its case in `CASES`;
`at_the_end_of_a_ticket_a_reviewer_s_build_cache_goes_whatever_its_age_and_a_dev_s_stays` checks every cache row.

## Outside clones

Agents also build outside their clones: a quick Rust experiment in `notes/`, a Python `.venv` at the workspace's top,
a throwaway project in `scratch/<ticket>/`. There no project file sits beside the folder to prove what it is, so
`RULES` doesn't apply. Instead the folder must hold the file its own tool writes in it: `SIGNED` in
`backend/src/sweep.rs`.

```rust
tagged("target"),                                            // CACHEDIR.TAG with its signature in it
Signed { folder: ".venv", file: "pyvenv.cfg", tag: false },  // just the file
```

| Stack | Folder | Signature in it |
| --- | --- | --- |
| Rust (Cargo) | `target` | `CACHEDIR.TAG` |
| Python | `.venv`, `venv` | `pyvenv.cfg` |
| pytest, mypy, Ruff | `.pytest_cache`, `.mypy_cache`, `.ruff_cache` | `CACHEDIR.TAG` |
| Node (npm 7+) | `node_modules` | `.package-lock.json` |

A `tagged(…)` row needs a `CACHEDIR.TAG` that starts with the [Cache Directory Tagging](https://bford.info/cachedir/)
signature (`Signature: 8a477f597d28d172789f06886806bc55`): a `notes/target/` of reports, or one with any other
`CACHEDIR.TAG`, stays. The sweep looks four folders down from the workspace's top, never inside a clone (`RULES` apply
there), `.git`, `.cargo-build/`, `uploads/` or an unsigned `node_modules`, and never opens a match. The same locks
hold: the build output days, agents in a run, symlinks (logged, never followed) and nothing outside the agent's
workspace. Clean lists such a folder as build output, ticked: on its own line below `notes/` or a top-level folder,
and as the entry itself at the top or in `scratch/`.

A new tool's signature is one more row in `SIGNED`; add its case to
`outside_clones_build_output_goes_by_its_signature_and_its_age_and_the_same_name_without_one_stays`.

## Scratch is Disposable

An agent's `scratch/` holds throwaway output: debug logs, benchmarks, a test Loft with its fake repos. Each entry is
Disposable ([ADR 0013](adr/0013-disposable-is-decided-by-place.md)): Loft decides by where it is, never by what is in it, so
neither Clean nor the Sweep runs the git Check on it (no `git status`, no `git ls-remote`), whatever its repos hold:
commits not pushed, no remote, a remote that doesn't answer, a bare repo.

An entry belongs to ticket `n` when its name starts with `n`: `412`, `412r2`, `412b`. Any other name (`foo`,
`r2-412`) is debug output.

- **Sweep at a ticket's end**: when the Delivery closes ticket `n`, its entries go from the workspace of its Dev and
  of each reviewer whose verdict it has, each once that agent is out of its run, whatever their age and without
  asking GitHub: the Delivery is what says the ticket is done. A Change round removes nothing. The log lists each entry
  with its size.
- **Sweep**: an entry of a ticket no Delivery closed goes once untouched for a day after `n` (an issue or PR of the
  agent's main project) is closed or merged, and stays while it is open. An entry with no number, one for a number GitHub doesn't know, and
  any while GitHub can't say, goes after 7 days untouched. Just before removing it, the Sweep reads `#n` again
  (reopened: kept), its age, and whether the agent started working.
- **Clean**: every entry of an agent not in a run can be ticked. It starts ticked when its ticket is closed or merged,
  or has no ticket, and unticked while its ticket is open. Deleting it runs no check.
- An agent in a run keeps everything: its rows say "Working", and the Sweep skips it.
- A symlink in `scratch/` (or `scratch/` itself as one) is never followed nor removed.
- Only what deleting it would break outside it keeps an entry: a worktree outside it of a repo in it, or a repo
  elsewhere in agent storage that borrows its git objects (alternates). The Sweep keeps such an entry and says why;
  Clean lists it unticked with that warning, and the user may still tick it. Loft reads these from files, with no git.

Build output in an entry goes on the build output days by `SIGNED` above, as anywhere else; when the entry itself goes,
its build output goes in the same line.

A folder at the top of a workspace that isn't a clone, `notes/`, `uploads/` or `scratch/` and holds repos is still an
agent's work: it goes only when the Check finds nothing to lose in each repo.

## Git cleanup in clones

Clones keep objects nothing uses any more (branches deleted after a merge, old fetches): one measured 451 MB, 84 MB
after `git gc`. The daily Sweep runs `git gc` (`backend/src/git_gc.rs`) in every clone left at the top of the
workspace of an agent out of a run, after removing idle clones. A worktree isn't cleaned apart: its clone's cleanup
counts its HEAD and index. `notes/`, `uploads/` and `scratch/` hold no clone. A Sweep at a ticket's end doesn't clean.

- **Nothing reachable is lost**: reflogs never expire (the stash is one), worktree records stay, and only objects
  nothing reaches that are over two weeks old (git's own default) go. Every commit a branch, tag, stash or reflog
  reaches stays.
- **A stopped merge or rebase**: a clone with `MERGE_HEAD`, `MERGE_AUTOSTASH`, `rebase-merge` or `rebase-apply` in its
  git folder or in any of its worktrees' folders is kept as it is: its autostash is reached only by a file there,
  which `git gc` doesn't read. So is a clone whose worktrees folder, or one worktree's record in it, can't be read. The log says why ("no git cleanup:
  a merge or rebase stopped partway").
- **The Check's guards**: git runs only when the clone's config files hold no key outside the Check's allowlist,
  on exactly the git folder Loft found, with neither the user's global nor the system config, and with hooks and
  fsmonitor off. A clone another repo borrows objects from (alternates) is left alone. Either one is a skip in the log
  with why ("no git cleanup: unusual git config").
- **Time limit**: 5 minutes per clone. Past it git is stopped with everything it started (its process group, SIGTERM
  first, on Unix; its own job on Windows), and a lock or temporary file it left is removed. Git writes each new pack
  and ref file whole before removing the old one, so the repo stays readable. The log line says it was stopped.
- An agent that starts a run waits for the cleanup of the clone in progress, as for a removal.

The log has a line per clone with what it freed ("Cleaned up git in loft (367 MB)"); it counts in the freed total,
not as a removal.

## Xcode DerivedData

Agents build iOS apps into Xcode's global DerivedData folder (`~/Library/Developer/Xcode/DerivedData`, or the absolute
folder Xcode's settings name), not into their workspace: one `<Name>-<hash>` entry per project path, so one per clone.
`backend/src/derived_data.rs` reads each entry's `info.plist`: an entry whose project (`WorkspacePath`) is inside the
agents' storage belongs to the agent whose workspace holds it. The Sweep removes such an entry once its newest file
is as old as the build output days, or whatever its age once its clone is gone (the Sweep checks after removing
idle clones, so a clone's entries go in the same run). Clean lists each under its agent ("Xcode DerivedData", ticked,
locked while the agent works), and deleting a clone in Clean deletes its entries too.

Never touched: entries of projects anywhere else (the user's own included), symlinks, folders not named like Xcode's
entries (`<Name>-` and 28 lowercase letters), entries with no readable `info.plist` (Xcode's shared
`ModuleCache.noindex` and the like), and anything off the Mac.

The folder itself is used only when it is a real folder at its real path (no symlink in its place or above it) that is
neither the home folder nor above it, nor inside or around the projects folder, Loft's checkout or the agents' storage:
an agent can change Xcode's setting or swap a symlink in, so otherwise the Sweep and Clean leave DerivedData alone and
the log warns.

## Why the marker is required

The sweep deletes. A bare `build/`, `dist/`, `bin/` or `out/` may be someone's real files (a script folder, a
checked-in release), so such a name is build output only beside a file that proves a build tool owns it: `bin/`
beside a `.csproj`, `build/` beside `build.gradle` or `pubspec.yaml`, `dist/` beside `package.json` (what Vite,
`tsc` and most JavaScript bundlers write). Never delete real files: when in doubt, ask for a marker.

## Generic names need git to ignore them too

`dist`, `build`, `bin` and `obj` are names people give their own folders even beside a marker. Their rows are
`generic(…)` instead of `rule(…)`: the sweep takes such a folder only when git ignores the folder itself (a stack's
own `.gitignore` always does). An untracked one nobody ignored is work Clean's Check calls "Uncommitted changes", so
it stays, logged as "git doesn't ignore it"; outside any repo nothing ignores it. Use `generic` for any new name
that isn't unmistakably a build tool's (`node_modules`, `.gradle`, `DerivedData` are).

## Clean's Check uses the same table

Clean's Check (`backend/src/git_check.rs`) keeps a clone that holds ignored files, except build output by this table
(and `.DS_Store`): a `dist/` or `*.tsbuildinfo` it matches doesn't lock a clone. Other ignored files (`.env`, local
media, a test instance's `.loft/`) do, and Delete anyway lists them by name, beside whatever else the Check found.

## Never a folder git tracks

Some teams commit `Pods/`, `Carthage/Build/`, `bin/` or even `node_modules/`. Before the sweep deletes a folder
inside a clone or worktree, it asks git whether it tracks any file in it (`git ls-files`). If git does, the
folder stays and the log lists it as skipped, "tracked by git". Git runs the way Clean's Check runs it
(`backend/src/git_check.rs`): only when the repo's config holds nothing outside a short allowlist, on exactly its
git folders, read-only, with a timeout. When git can't answer (an unusual config, an error, a timeout), the
folder stays too: "git can't say whether it tracks it".

The age rule, running agents, symlink handling and the tracked-folder check apply to every rule the same way; a
rule only says what is build output. The age rule goes by Settings → Disk, "Delete build output untouched for
(days)": a folder goes once no file in it has changed for that many days (3 by default, `build_output_days` in
`settings.json`), and one that hasn't stays in the log as "younger than 3 days", with the days set there.

## Worked example: adding Elixir

Elixir builds into `_build/` and `deps/` beside `mix.exs`.

1. Add the rows to `RULES`:

   ```rust
   // Elixir
   rule("_build", &["mix.exs"]),
   rule("deps", &["mix.exs"]),
   ```

2. Add the cases to `CASES` in the tests of `sweep.rs`:

   ```rust
   ("_build", Some("mix.exs")),
   ("deps", Some("mix.exs")),
   ```

That is all. `every_rule_is_swept_beside_its_marker_and_kept_without_it` builds a clone for each case, checks the
folder is swept when its marker is beside it and kept when it isn't, and that source files are untouched. It also
fails when a rule in `RULES` has no case, so a row can't be added without one.

Out of scope: caches shared across workspaces (`~/.nuget`, `~/.gradle`, pnpm's store) and Android emulator images.
