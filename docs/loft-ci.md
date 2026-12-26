# Loft CI

Loft can run a project's checks itself, on the machine it runs on, instead of waiting for the repo's CI on GitHub
(ADR 0012). It is optional, and runs from a **CI recipe**, the file `loft-ci.toml` at the root of its repo. The code
is `backend/src/loft_ci.rs`.

## On or off: the `loft_ci` Project setting

Loft CI is on or off by the project's `loft_ci` Project setting (#800). Never changed, it follows the recipe: on for a
project with `loft-ci.toml` on its base branch, off without one, so a project that keeps its CI on GitHub is never
asked for a recipe. Off, Loft ignores the recipe: no CI run, no mark on the commits, and no Delivery asks for a first
recipe. On without a recipe, Loft CI waits for one: the next Delivery's start has the Lead propose it (below), and
tickets wait for GitHub's CI until it applies. Only the user turns it off, on the Project settings page; the Lead turns
it on with `set_project_setting` once the user said yes.

The settings page shows it with the rest as one **CI mode** of four, derived from `loft_ci`, `github_ci_with_loft_ci`
and `ci_mode`: `loft_ci` (Loft CI on, GitHub CI with Loft CI off), `loft_ci_and_github` (both on), `per_ticket` and
`at_the_end` (Loft CI off, the `ci_mode`). `GET /api/project-settings` gives it in `ci`, with `has_recipe`,
`waiting_for_recipe` (on without a recipe) and `ask_lead`; `PUT /api/project-settings` with `ci_mode` and one of the
four saves the settings it's made of (`per_ticket` and `at_the_end` turn Loft CI off). The page shows the four as one row
of radios (#803), each with what it does and its cost; a chosen Loft CI mode without a recipe shows it waits for one,
with **Ask <Lead> now**.

A Delivery keeps the CI mode it started with (#801): its Start records `ci_mode` on the Delivery (`loft_ci` as saved,
else whether the base branch has a recipe; `github_too`; `at_the_end`), and its submits, the mark, the Dev's brief and
the first recipe step read that record, so a change to the settings meanwhile counts from the next Delivery. A
Delivery started before the record (or whose Start couldn't tell whether there's a recipe) has none, and reads the
project's settings as they are now.

## Turning it on: the Lead's PRs

Nobody writes the first recipe by hand. The user asks the project's Lead for Loft CI (in chat, or with **Ask <Lead> now**
where the project shows Loft CI waits for its recipe: `ask_lead` in `GET /api/loft-ci/recipe`), and the Lead, following
the Loft CI steps of its planning guide (`mcp__loft__planning_guide`):

1. Reads the repo's workflows and the scripts their jobs call, and writes `loft-ci.toml` from the commands that check
   a pull request and those that prepare the machine for them.
2. Tries it with `mcp__loft__try_ci_recipe`. Every `run` in a recipe runs as you, so Loft first shows you the whole
   recipe (**Lena wants to try a Loft CI recipe**) and runs it only once you allow it. Each new recipe is asked about;
   there's no Always allow. A recipe with invisible characters, something that looks like a secret, or a `name`, `run` or
   path a TOML escape (`\n`, `\u007c`) changes is refused before you're asked, since the card wouldn't show what runs. Allowed, Loft runs it as a CI run on the head of the
   base branch, with that recipe in place of the branch's, and answers with each command's result and the end of the
   log of each that failed (its last 40 lines, at most 8 KB). The run is recorded like any other (`tried: true`), so
   the same recipe on the same code isn't run (or asked about) again while that run is queued, running or green: a
   red one is asked about and runs again when the Lead tries it again. It runs in a checkout of its own,
   `loft-ci/tries/<run>`, removed when it ends, so nothing it leaves reaches the checkout the project's CI runs use;
   without a recipe on the base branch, Loft's checkout goes too. A tried recipe holds the one CI turn of the Loft, so
   each of its commands stops after 30 minutes whatever its timeout, and trying another recipe cancels the Lead's
   earlier try still queued or running. One call waits up to 10 minutes for the run, and answers within the 16 minutes
   a tool call may take, your time to allow it included: when the run isn't done by then it says so, with how long it
   waited, and the Lead calls it again with the same recipe to wait for the same run, without asking you again. Only a
   Lead can call it, for its own projects.
3. Opens a PR that adds only `loft-ci.toml`, saying which workflow step or script each command came from and how the
   CI run went. It never merges it.

Loft CI reads the recipe from the base branch, so it starts only once the user merges that PR, or, for one Delivery,
once the user approves the recipe its Lead proposed as it started (below).

## Turning it on: the first step of a Delivery

Nobody needs to remember to ask, either. When a Delivery starts in a project on GitHub that turned Loft CI on (a saved
`loft_ci` `on`) and has no `loft-ci.toml` on its base branch, Loft wakes the Lead with the step of proposing the recipe
first, ahead of handing out the tickets: once a Delivery (`recipe_step`), and only for a team with a Lead, even when
every ticket waits for the design as it starts. A project with a recipe on its base branch, with Loft CI off, or kept in
Loft gets nothing, and so does a Delivery that starts while another in work of the same repo is on its own
first recipe (asked or proposed, not refused): two would add two `loft-ci.toml` that conflict. Its tickets get Loft CI
once the other's recipe merges.

1. The Lead writes the recipe from the workflows and the scripts they call, and tries it with
   `mcp__loft__try_ci_recipe`, as above. Then, instead of a PR of its own, it commits only `loft-ci.toml` on the spec
   branch, pushes it, and calls `mcp__loft__propose_ci_recipe` with the spec. Loft reads the recipe on the branch's last
   commit (one the user couldn't be asked about is refused there, for the Lead to fix) and records it as a change to no
   recipe.
2. You approve its diff in Needs you, as any change to the recipe (**Approve the CI recipe: spec #412 Offline sync**,
   the whole recipe as added lines). Approved, Loft CI is on for that Delivery: each ticket submitted from then on gets a
   CI run of that recipe, though the base branch still has none, and its commits carry the mark that spends no Actions
   minutes. The recipe reaches the base branch when the spec PR merges, and the next Deliveries find it there.
3. Refused, or when the Lead couldn't make a recipe that passes (it calls `propose_ci_recipe` with `none` and why), the
   Delivery goes on with the CI on GitHub, as before, and Needs you says why (**No Loft CI: spec #412 Offline sync**,
   with Done). Loft doesn't ask again in that Delivery: another recipe its branch adds is refused by Loft itself. A
   refused recipe comes off the branch before the PR is ready: the Dev hears it in its next Change round, and the PR
   stays a draft until its last commit has no `loft-ci.toml` (see [Before the PR is ready](#a-change-to-the-recipe)).
4. The tickets don't wait for any of it: the Lead hands out the ready tickets right after, and those submitted before
   your approval wait for the CI on GitHub, as before. Approved, each one still waiting for that CI gets a CI run of the
   recipe on its last commit in its place, as if submitted after (beside it, with **GitHub CI with Loft CI** on): its
   commits now skip GitHub's workflows, so the CI on GitHub it waited for would never come. One Loft didn't move
   (it stopped in the middle) moves on its next CI check, or as you resume the Delivery.

With Loft CI on, a Delivery's draft spends no Actions minutes: Loft marks its commits so GitHub runs no workflow on
them (see [No Actions minutes before the PR is ready](#no-actions-minutes-before-the-pr-is-ready)), without editing any
workflow. The workflow check's warning on the end-of-planning card and the Delivery card says so then (`workflows.marks`,
and `text` with the minutes of the one run on the ready PR). Where each ticket waits for GitHub's CI (the CI mode
**GitHub per ticket**, with or without a recipe, or **Loft CI and GitHub**), the commits aren't marked, and the warning
about heavy jobs on the draft offers **Ask <Lead> for the PR** (`workflows.ask_lead`: the Lead and the message to send
it): the Lead's PR changes only when those jobs run (they skip a draft PR and run once, on the ready PR, and a `push`
trigger is limited to the base branch), never what they check, and the user merges it. Loft never edits the workflows
itself.

## The CI recipe

```toml
# loft-ci.toml
[[prepare]]
name = "install"
run = "pnpm install --frozen-lockfile"
timeout = "10m"

[[check]]
name = "lint"
run = "pnpm lint"
timeout = "5m"

[[check]]
name = "test"
run = """
pnpm build
pnpm test
"""
timeout = "20m"
```

- **`[[prepare]]`** commands get the machine ready: install dependencies, start a database or another service the
  checks need. They are optional.
- **`[[check]]`** commands check the code: lint, types, tests. A recipe needs at least one.
- Each command has:
  - **`name`**: what Loft shows for it, unique in the recipe.
  - **`run`**: the script it runs, one line or several. It runs in bash (Git Bash on Windows) from the root of the
    repo, as `bash --noprofile --norc -eo pipefail`, the way a GitHub Actions `run` step does: it stops at its first
    line that fails.
    A command that runs tests should print each test's name with its result (`go test -v`, `pytest -v`,
    `jest --verbose`; `cargo test` already does), so the agents can [search the CI run](#the-agents-read-the-ci-run) for one.
  - **`timeout`**: how long it may take, as hours, minutes and seconds: `90s`, `10m`, `1h30m`; at most `24h`. A
    command past its timeout is stopped, with every process it started.
  - **`paths`**, only on a `[[check]]` and optional: the paths it covers (see [Checks by path](#checks-by-path)).
  - **`outputs`**, optional: the files it delivers, such as the built app, which the CI run keeps for the reviewers (see
    [The CI output](#the-ci-output)).
- Nothing else is allowed: an unknown key (a typo like `timout`) is an error, not ignored.

Loft reads the recipe from the project's **base branch** (the `base_branch` Project setting, or the repo's default
branch), never from the commit it checks, so a branch can't change the checks it is held to: a change to it counts only once
you approve it (see [A change to the recipe](#a-change-to-the-recipe)). A recipe that isn't
valid TOML, misses a key or has a bad value is refused with what is wrong: `loft-ci.toml on `main` isn't a valid CI
recipe: `test` has the timeout `ten minutes`, which isn't a duration like `90s`, `10m` or `1h30m``.

### Checks by path

A check can list the paths it covers, so a change to one part of the repo doesn't run the checks of another:

```toml
[[check]]
name = "backend"
run = "cargo test --locked"
timeout = "45m"
paths = ["backend/**", "Cargo.lock"]
```

- **A ticket's CI run skips the check** when no file its branch changed is in its paths. It compares the whole branch
  with its base, not only the ticket's commits: once a ticket changed the backend, the backend's check runs on every
  ticket after it. A deleted file counts, and a renamed one counts by both its paths. What the base changed meanwhile,
  merged into the branch or not, doesn't.
- **What always runs:** the prepare commands, and a check without `paths`. Every check runs when the branch changed
  `loft-ci.toml` (or has another one than its base), when Loft couldn't compare the branch with its base, and in a
  Delivery with no final Code Review, since nothing would run the skipped checks after it.
- **When the final Code Review goes away meanwhile** (the Code reviewer left the team, or the LoftFlow lost the step) and
  a ticket's CI run skipped a check, Loft CI runs the whole recipe on the PR's last commit, and the PR stays a draft until
  it's green. Red, it's a final round for the Dev; one this machine couldn't run stalls the Delivery, and Resume asks for
  it again.
- **The final review runs the whole recipe**, a standalone ticket's too, even when a ticket's green run has the same
  content: a list of paths can miss one. So does a run asked for through the API, and a recipe the Lead tries.
- **A green run that skipped a check** closes its ticket like any other, but never counts as a run of the whole recipe,
  nor for a run in which one of those checks has to run. A run whose checks are all skipped still prepares, and is green.
- The open CI run shows each skipped check in its place with why ("nothing changed in backend/**"), and says so at the
  top ("passed · 1 check skipped"). `ci_run` tells the agents the same, and the status on GitHub says how many.

A path is read from the repo's root, by its exact letters:

| Path | Covers |
|---|---|
| `backend/**` | everything in `backend`, at any depth |
| `backend/*` | the files right in `backend` |
| `**/*.sql` | every `.sql` file, those at the root too |
| `v?/api/**` | everything in `v1/api`, `v2/api` and so on: `?` is any one character but `/` |
| `Cargo.lock` | that file, or everything in the folder of that name |

`**` stands alone between `/`. Anything Loft could read otherwise than you meant is an error of the recipe that says why:
an empty list, `paths` on a `[[prepare]]`, brackets or braces, a `!` or a `/` at the start, a `/` at the end, `.` or `..`,
a `\`, or a space around a path. A path that a TOML escape changes can't be approved, like a `name` or a `run`: the card
shows the recipe as the file has it, so what it shows is what counts.

A Loft from before `paths` doesn't know the key and refuses the recipe, so its Deliveries stop. Use `paths` in a project
only once every Loft of the team is up to date. Loft's own recipe has none yet for that reason.

### The CI output

Reviewers can run the app Loft CI has already built. A command lists the files it delivers in `outputs`, and the CI run keeps them.

```toml
[[check]]
name = "build"
run = "cargo build --locked && pnpm --dir web build"
timeout = "20m"
outputs = ["target/debug/app", "web/dist"]
```

- **What is kept.** Once the command passed, and before the next one runs, Loft copies each file out of its checkout into
  a folder of that CI run, `loft-ci/outputs/<run>/`, at the same path: the project's next CI run writes over the
  checkout. The command must leave each file as this commit's, which one a build left in place because nothing changed is.
- **The copy** writes no data again where the file system can share it: a clone on macOS (APFS), `copy_file_range` on Linux
  (Btrfs, XFS). Anywhere else it is a plain copy.
- **A path** is written as one of `paths`, from the repo's root, but names what it matches: a file, or a folder with
  everything in it (`dist` and `dist/**` are the same, and `build/*.app` is each app). An empty list, a path outside the checkout,
  one Loft can't read and the whole checkout (`**`) are errors of the recipe. A symlink that leads outside the checkout is never
  followed, and one in a kept folder stays a symlink only when it never leaves that folder.
- **A file that isn't there** once the command passed is told as missing, and fails nothing. So is one Loft couldn't copy.
- **None is kept** of a command that failed or that its `paths` skipped: what the checkout has then may be another commit's.
  A run Loft ran again keeps the second attempt's, and a cancelled one none.
- **The same content** that reuses a green CI run has that run's CI output, while it is there.
- **It goes** as its ticket closes or its Delivery ends (see [On disk](#on-disk)).

Like `paths`, a change to `outputs` is a change to the recipe you approve. A path changed by a TOML escape can't be
approved. Older Lofts refuse the entire recipe if they don't understand `outputs`. Upgrade every Loft on the team
before adopting a recipe that uses it, including Loft's own.

### Loft's own recipe

This repo's `loft-ci.toml` has the checks of the `test` job in `.github/workflows/ci.yml`: the backend tests, the voice
tests (the backend with the `whisper` feature) and the web build and tests. The **voice tests don't run on macOS**: a
Mac's build never has whisper.cpp (`backend/build.rs`), so they would compile the backend a second time, with the same
code, to run tests the backend tests check already ran. There the check passes at once, and its log says it was skipped
and why. On Linux and Windows it runs, and GitHub's CI runs the voice tests on both.

The **backend tests** build the Loft executable for the integration tests. `scripts/ci-review-app.mjs` reads Cargo's
build messages and stages that executable with a hard link under `backend/target/loft-ci-review/`. Loft CI saves it when
the check passes, before the voice check can replace it. Reviewers pass the saved path to
[`scripts/test-loft.sh` with `LOFT_BIN`](test-loft.md) and use separate folders and ports. On macOS the shared
test app keeps Cargo's ad-hoc signature so it never writes a signed copy next to the shared file. If the file system
doesn't support hard links, the check still runs and `ci_run` reports the missing app.

Both Cargo checks set `LOFT_CI_TEST_BUILD=1`. With `LOFT_CI=1` and the debug profile, `backend/build.rs` leaves
the commit ID to the CI run. Moving Git HEAD alone no longer forces a rebuild. Cargo still tracks source changes
and runs the tests. Developer and release builds still embed the commit for the updater.

## A CI run

A **CI run** runs the recipe on one commit:

1. Loft fetches the commit into **its own checkout** of the project, `loft-ci/checkouts/<project>-<hash>` in Loft's
   data folder (next to `agent-local-storage`, by default under `~/.local/share/loft/`). It fetches from the project
   folder's `origin`, with Loft's GitHub token for a repo on GitHub. The checkout is never inside one of your
   projects, an agent's workspace or Loft's own checkout, and Loft refuses one behind a symlink in `loft-ci/`.
2. It checks out the exact commit and removes any file the commit doesn't have. Files git ignores (`node_modules/`,
   `target/`) stay, so the next run reuses the dependencies and builds of the last.
3. It runs the prepare commands one after the other. When one fails, the rest of the run is skipped.
4. It runs every check command, one after the other, even after one failed, so the run shows all of them.

Each command runs with `CI=true`, `LOFT_CI=1` and `LOFT_CI_RUN=<run>`, which marks the run's processes (below), and none
of Loft's own `LOFT_*` variables. On macOS and Linux it also has the run's logs folder open as file descriptor 187, the
other mark of its processes. Its output and errors go to one log file, `loft-ci/logs/<run>/<n>.log`. A log over 32 MB keeps only its last 1 MB, after a line saying how much
was cut, so a command that writes without end doesn't fill the disk.

On macOS and Linux each command may have 8192 files open at once (`ulimit -Sn`), however Loft was started: as it starts,
Loft raises its own soft limit, which its commands and its agents inherit (launchd gives it 256). It never goes past the
hard limit, so a machine whose hard limit is lower gives them that one, and a soft limit already higher stays. When the
limit ends up under 8192, or the system refuses to raise it, Loft goes on with the one it has and logs it (`open files:
the limit …`). A command that needs more raises it itself, up to the hard limit: `ulimit -Sn 20000`. Windows has no such
limit.

Loft's own git commands for a run (fetching, checking out) give up on a transfer that stalls for a minute, and stop
after 30 minutes, so a hung git never holds a CI slot or the checkout; a cancel stops them too.

**The machine's failure or the code's.** A run fails for the machine, not the code, when a prepare command fails, a
command isn't on the machine (bash's exit code 127, `command not found`), Loft couldn't start a command, or a command
ran past its timeout. It stays `failed`, with `environment` saying which command and what happened to it.

**Once more from scratch.** When a check command fails for the code, Loft runs the whole recipe again, once, in the
same run: back at the exact commit with every file the commit doesn't have removed, the ignored build output
(`node_modules/`, `target/`) too, so a dirty checkout or a flaky test isn't taken for the code's failure. The run's
result is the second one's: green, it is `passed` with `flaky` naming the checks that failed first; red, it is
`failed`. The first attempt's commands stay in `first`, their logs in `loft-ci/logs/<run>/first/`. A content is run
again from scratch at most once: asked for again (a resubmit with nothing changed), it runs once, and its result
stands. A run from scratch stopped before its end (cancelled, or Loft stopped), or that failed for the machine, gave no
result about the code, so it doesn't count. The machine's failures and a tried recipe's runs are never run again,
but for one timeout.

**Again alone, after running beside another.** With more than one CI slot, a command can run past its timeout only
because the machine was shared. A run with a command past its timeout that ran beside another CI run at some point
(`beside`: one ran when it started, or started while it ran) is run again once, alone: back at its exact commit, the
ignored build output kept. Green then, it is `passed`, and `first` keeps the first attempt with the command `timed_out`;
past its timeout again, it is the machine's failure, as before, its `environment` saying so (`` `test` ran past its
timeout of 10m, even when Loft ran it again alone on this machine``). A check that failed for the code in that first
attempt too and passes then is flaky, but that run wasn't one from scratch: a later run of the same content that fails a
check is still run again from scratch. A timeout with no run beside it is the machine's failure at once, never run
again. The run from scratch of a failure of the code runs alone too when its first attempt
ran beside another run, and beside the others otherwise. A run that runs again alone (`alone`) goes back to the front
of the queue: it stays `running`, waits for the runs running to end, and no run starts before it or beside it until it
ended. Cancelled while it waits, it never runs again, and the runs behind it start.

**CI slots.** A Loft runs as many CI runs at once as it has **CI slots**, a setting of the Loft (the Loft CI card on
Settings › This Mac, `ci_slots` in `PUT /api/settings`), not of a project: 1 until you change it, so by default one CI run runs at a time and the checks
don't fight the agents for the machine. With 2 or more, runs of different projects run together, each in its project's
checkout. A project still runs one CI run at a time, whatever the free slots, since its runs share that checkout; a
recipe the Lead tries counts as one of its project's runs. The others wait (`queued`), and one pass over them, oldest
first, starts each that has a free slot and no run of its project running or queued before it. A run that waits for its
own project takes no slot, so it never holds back a run of another project asked for after it.

**Where a run waits, and when it starts.** A run that waits knows its place in line (`next in line`, `2nd in line`),
why it waits (a CI slot, its own project's run, a CI lock, by name, a run that runs again alone, or Loft's update) and which project
and ticket is ahead of it, or which final review or Lead's recipe try: "Waits for a CI slot: kiln #417 is next, and
atlas #88 is running." It also says when it should start ("starts in about 9 min"): Loft plays the queue forward with
the same pass that starts the runs, each run taking its project's **usual time**, the median of its CI runs that passed
in the last 30 days, counted from their start (the wait in line doesn't count) and, for a run Loft ran again from
scratch or alone, only from its second attempt. Runs that skipped a check by its paths and runs of the whole recipe each
have their own. A project with fewer than 3 such runs has none. When a run running or
ahead of it has no usual time, or one running already ran past it, or it waits for a run that runs alone or for Loft's update, only the
place shows. Each command has a usual time by the same rule. The ticket's row, its open CI run and its Delivery's
state line (which the iPhone and Mac show too) say all that and follow the queue live, the agents read it with
`ci_run`, and GitHub shows only the place. While runs wait, Loft has the screens showing them read them again each
minute, and as soon as a run running passes its usual time, so an estimate that no longer holds goes by itself; between
those, the web counts down on its own (`state_line.starts_at` on the Delivery). With more than one ticket waiting, the
state line names the one whose place it says, the first in line: "on #418, #419: #419 next in line".

**Updates wait for the CI runs under way.** Once an update is built, Loft waits for the agents to end their runs, then for
the CI runs under way, before it restarts. While it waits only for CI runs, no other starts ("Waits for Loft to update: it
restarts once atlas #88 finishes."), except one that ran and runs again alone, which is under way too. While an agent
still runs the queue moves as usual, since that agent may wait for its own CI run. After the restart, each Delivery asks
again for the CI run it waited for. The status menu's Update row (and Settings on the Mac app) says how many CI runs the
restart waits for. **Restart** there waits for none of them: it restarts at once and ends their commands. When the
restart fails, or you turn automatic updates off, the queue moves on.

**The whole queue.** The Loft CI card on Settings › This Mac has the CI slots, saved on Enter or on leaving the field,
and under them the queue of every project, live: the runs running, with for how long, and those that wait, with their
place, why and when each should start. A run opens its ticket, the final review its spec's page, and a recipe try the
chat of the Lead that tried it. A Project page's Loft CI panel starts with that project's own runs, each at its place in
the whole queue, and leads to the card.

**One CI slot more or one fewer.** From what it measured on this machine in the last 7 days (below), Loft suggests on
that card one CI slot more or one fewer, with the numbers behind it (`backend/src/ci_suggestion.rs`). It never changes
the number itself: the suggestion's button does, or you do in the field. There is no notification and no Needs you item.

- **One more:** CI runs waited at least 30 minutes for a CI slot, added up, with the machine's CPU under 50% meanwhile,
  and there is memory for one more: the least that was free while runs ran, less what a typical run takes (the median of
  the most each run that passed used, with at least 3), leaves 10% of the machine's memory. A wait for the project's own
  run, a CI lock or a run that runs alone doesn't count: more CI slots wouldn't shorten it.
- **One fewer,** with 2 or more: the machine's free memory fell under 10% with CI runs at once, or a run ran past a
  timeout beside another. It wins when both hold.

Changing the number, by the button or in the field, makes the suggestion go, and only what happens after that counts for
the next (`ci_slots_changed_at` in Loft's settings). Without enough measures there is none.

**A run that replaces another takes its place.** The CI run of a newer submit of a ticket, of a reviewer's commits on
it, or of a new commit in the final Code Review replaces the run before it, and takes its place in the queue instead of
going to the end: where that run waited, or, when it ran, first in line, so it starts as soon as a CI slot, its project
and its CI locks allow. A run a Change round cancelled keeps its place for the run of the ticket's next submit, while a
run that waited behind it then still waits. One of another ticket never takes it, and a run cancelled because its
Delivery was paused or ended, or by you, keeps none: the run asked for after it goes at the end. One ticket's
replacements one after the other keep the first one's place.

**CI locks.** Two projects whose checks need the same thing on the machine (a fixed port, a shared database, a
simulator) list the same name among their **CI locks** (Project settings › Delivery, `ci_locks`, like `port:5432`):
their CI runs never run together, whatever the free slots. Prefer a service each run has to itself (a port it picks
free, a database of its own in a temporary folder), so the runs still run together; a CI lock is for what can't be
isolated. A name has 1 to 64 characters, letters, numbers and `. _ - : / @ +`, starting with a letter or a number, and
a project lists at most 16; anything else is refused with why. None by default. A run that waits for a CI lock takes no
slot and never holds back a run asked for after it that doesn't list that name, but it keeps its CI locks: a run asked
for after it that lists one of them waits behind it. A run holds the CI locks its project listed when it started until
it ends; a change counts at once for the runs that wait. The locks aren't in the recipe, so a change needs no approval
and keeps the green CI runs. You change them on the page; the Lead changes them with `set_project_setting` after your
yes, and the page shows which other projects list each name.

A change applies at once: more slots start right away the runs that can; fewer stop nothing, and the runs running end
first. `ci_slots` takes a whole number from 1 to 64; anything else (0, a negative number, a fraction, text) is refused
with why. A run holds its slot from its start to its very end: its run from scratch, and the end of what its commands
left running (a server a prepare command started), are part of it, and a run that runs again alone holds its turn
from its first attempt to its end.

Nothing a run left running outlives it, on macOS, Linux and Windows. Each command runs in a process group of its own
(a job object on Windows). What a command leaves running once it ends (`server &`, a watcher) keeps running while the
run goes on, so a server a prepare command starts serves the checks after it. When the run ends (passed, failed,
failed for the machine, or cancelled, and a recipe the Lead tries too), Loft ends every group its commands left,
before the next run gets the checkout; before a run from scratch too: on macOS and Linux with SIGTERM, then SIGKILL
once they all stopped or 10 seconds passed. On macOS and Linux a placeholder process Loft
starts leads each command's group until then, so the group stays the command's once the command ended: a group whose
first process is no longer that placeholder (a command ended it) is left alone, since its number may be another
program's by then.

**A recipe that starts services stops them.** On macOS and Linux a cancel or a timeout sends the command's process group
SIGTERM, then SIGKILL once the command and everything in its group ended or 10 seconds passed, so a `trap … EXIT` in the
command runs, and so does one in a script it calls directly (`bash scripts/ci.sh`). A service in a session of its own is
out of the group's reach (`pg_ctl start` leaves postgres in one), so only that trap stops it:

```toml
[[check]]
name = "test"
run = """
db=$(mktemp -d)
initdb -D "$db"
trap 'pg_ctl -D "$db" stop -m fast || true; rm -rf "$db"' EXIT
pg_ctl -D "$db" -w start
npm test
"""
timeout = "20m"
```

Put that trap in the recipe's own command (its `run`), as here, not in a script that `make` or `npm` calls. Both pass the
SIGTERM on to the process they started, which already got it with its group: it gets SIGTERM twice, and the second can cut
the trap short, so the service runs on with no owner.

The trap runs when its command ends too, so a service a prepare command starts for the checks after it runs in the
background instead (`server &`), never as a daemon. On Windows the command's job ends every process it started, those
in a session of their own too, with no trap run.

A run Loft was in the middle of when it stopped is recorded as an `error` ("Loft stopped before this CI run ended."),
and its commands' processes never run on beside the next run in the checkout:

- Stopped on purpose (a Restart, SIGTERM, SIGINT or SIGHUP; an update waits for them instead), Loft ends the CI command of each run running,
  with every process it started and what the commands before it left running, before it exits. A restart that fails leaves Loft
  up with the run `cancelled`.
- Stopped any other way (a crash, a kill), on macOS and Linux the run records each command's process group until the
  run ends, and the next Loft ends those groups as it starts, before any CI run, only when a group's first process
  still runs and started when the command did: a number another program has by now (after a reboot, say) is left
  alone, and so is a group whose first process ended. On Windows each command's job ends its processes when Loft's
  handle on it closes, however Loft stops.

A run can be **cancelled** (`cancelled`, with why in `error`): a newer submit of its ticket (or, in the final Code
Review, a newer round's commit of the spec PR) replaced it, in its place in the queue, a Change round made it moot, or
its Delivery was paused or ended. Queued, it never runs. Running, every process its command started is ended (its process group on
macOS and Linux, SIGTERM first; its job object on Windows), as on a timeout, the commands after it are skipped, and its log ends with
why. Only that run's processes end: another run running beside it goes on. A cancel that comes after its last command ended leaves its result as it was. A cancelled run is no result: its
content runs again when asked for. You can cancel a run yourself with `POST /api/loft-ci/runs/<id>/cancel`.

**A slow command.** While a command runs, Loft compares it with its usual time in the project: the median of its times in
the CI runs that passed in the last 30 days, with at least 3. Past twice that time, and at least 2 minutes longer, it is
slow: the Delivery warns under the ticket (or its Final review or Every check row, or a standalone ticket's card), and at the top of the CI
run once it's open, with both times (`test: 24m, usually 9m`), and `ci_run` tells the agents the same. A command with no usual
time has no warning, and the warning goes when the command ends. It is only told there: no notification, nothing in Needs
you, and Loft never cancels the run for it, so the command runs until it ends or reaches its timeout.

**Cancel and run again**, beside the warning, cancels the run at once and asks for another of the same commit, which is the
next to start. What waited for the old run waits for the new one, so its cancel is no result: no Change round opens and the
Delivery doesn't stall. A second click asks for nothing more. When Loft can't ask for the new run (the repo can't be
reached, say), it cancels nothing and says why.

**What a run uses, and how long it waited.** Loft measures each run on its own machine (`backend/src/ci_usage.rs`), on
macOS, Linux and Windows. The measures are in the run's record and its API, and stay in the Loft that took them: never
on GitHub, in the repo or in another Loft.

- `usage`, once the run ended, over all its attempts: the CPU its processes used as a share of the whole machine, from 0
  to 1 (`cpu_p95`, and `cpu_avg` on average), the most memory they used at once (`peak_mem_bytes`) and the least memory
  the machine had free meanwhile (`min_free_mem_bytes`), and, when other CI runs ran with it, the least while they did and
  how many ran then (`beside`, with `min_free_mem_bytes` and `runs`). Loft reads them every second, sooner at the start of the run.
  Memory is what each process has to itself as far as the system tells, so what several share (a database's buffers)
  counts little or not at all.
- `waited`: how long it waited in the queue for each reason (`slot_ms`, `project_ms`, `lock_ms`, and `alone_ms` for a run
  that runs again alone), and how busy the machine's CPU was, from 0 to 1, while it waited for a CI slot (`slot_cpu`).
- `beside`: whether it ran beside another CI run.

All the run's processes count, a service that left its command's process group too, like the postgres `pg_ctl start`
leaves in a session of its own, and never another run's. On Windows they are those in its commands' jobs. On macOS and
Linux they are those in its commands' process groups, what those started, and any process with one of the run's marks:
file descriptor 187 open on the run's logs folder, or the run's `LOFT_CI_RUN` in its environment. A daemon that works in
the run's checkout counts too. So a service is missed only when it becomes a daemon at once, works in another folder,
closed the files it inherited, and its environment can't be read: it wrote over it (as one that sets its process title
does), or it is one of macOS's own programs, whose environment macOS hides. A service the run's first attempt left running
counts in the second too, with what it uses from then on.

Measuring never fails a run: what Loft can't read is absent, as it is for a run too short to be read and for those
recorded before Loft measured them. Absent isn't zero.

### The last 30 days

The Project page's Loft CI panel shows what the project's CI runs of the last 30 days lost, and which checks to look at.
It's only for reading: Loft opens no ticket and no Follow-up from it.

- **Time lost**, split in: waiting for a CI slot, for its own project and for a CI lock; what cancelled runs ran; the
  runs done again, which is their second attempt and any wait for a run to run again alone; and the waits whose reason
  wasn't recorded, of runs from before Loft measured it. A part with no time isn't shown, so a reason no run recorded
  is absent, never zero.
- **Flaky checks**: each check that failed and then passed when Loft ran the recipe again from scratch, how many times,
  and those runs, each with its ticket.
- **The usual time** of each command of the recipe, beside its timeout: the median of the CI runs that passed, once there
  are 3.

A recipe the Lead tried counts in none of them.

## On disk

Loft CI's checkout, CI outputs and logs are Disposable (ADR 0013): they hold no work, and Loft deletes them without asking.

- **The checkout** of a project stays while a Delivery of that project is under way, so its CI runs reuse the
  dependencies and builds of the ones before. When the project's last Delivery under way ends (its PR ready with a
  green CI, merged or closed), the checkout is deleted, once no CI run uses it. A CI run asked for after that makes it again.
- **The CI output** of a CI run stays while an open ticket of a Delivery under way has that run, or its final review does,
  and so does that of the run it replaced, which a reviewer may still have open. It is deleted, with no Check of what is
  in it, as the ticket closes or the Delivery ends. If its run is another open ticket's too, it waits for that one.
  When the last ticket closes, Loft keeps the remaining output until the final review has selected its CI run.
  If the PR needs a different run, Loft releases the ticket's output then.
- **Logs** of a CI run are deleted 7 days after it ended. Its record stays: each command's result and duration, and
  whether its content is green.
- **The daily Sweep** deletes a checkout left with no Delivery of its project under way (Loft stopped before it could),
  never one during a Delivery, each CI output no open ticket has (one of a run asked for through the API or tried by the
  Lead), and the logs past their 7 days.
- **Clean** (Clean all) lists each checkout as Loft's row, "Loft CI checkout of <project>", with its size: ticked when
  no Delivery of its project is under way, unticked (but deletable) during one, and locked while a CI run uses it.
  Each CI output is a row too, "CI output of <project>": ticked when no open ticket has its run, unticked (but
  deletable) when one does, and locked while its run runs. Settings → Disk counts both as **Loft CI**.
  A file's size counts in each, also while the CI output shares its data with the checkout, so deleting it then frees less.
- **Symlinks.** From `loft-ci/` down, Loft deletes only real folders of its own: those right in `checkouts/`, `logs/`,
  `outputs/` and `tries/`. When one of these, `loft-ci/` itself or the folder to delete is a symlink (on Windows, a
  junction too), Loft lists, keeps and deletes nothing there, whoever asks: the Sweep, Clean, a Delivery's end or a CI
  run that needs disk. The Sweep's log says which folder and why, and the rest is cleaned. A CI run that needs a folder
  there for its checkout or its logs is an `error` that says so. The data folder above `loft-ci/` may be a symlink.
- **Free disk.** A CI run doesn't start with less than 5 GB free on the disk of `loft-ci/`. As it starts, before any
  git or command, Loft first deletes the checkouts of projects with no Delivery under way and no CI run queued or
  running (nothing else: not a log, not another project's checkout), and looks again. Still under 5 GB, no command
  runs: the run is an `error` with `low_disk` (the bytes free) and an error that says how much is free, how much is
  needed and to free the rest with Clean. Its Needs you item opens Clean with Open Clean, and its text gives the way
  there too (Settings → This Mac → Disk → Check space). It is the machine's failure: its Delivery stalls for you, as
  on another one, with no Change round and no flaky check, and Resume asks for the CI run again. A disk Loft can't
  read doesn't stop a run.
- **What a CI run writes** to the disk (its commands, what they start, and the git that readies the checkout) counts in
  Settings → Disk's **Disk writes** as "Loft CI" of its project, over the last 24 hours. It's approximate: Loft reads
  the processes every 2 seconds. A service that runs outside Loft, like a database your machine always runs, counts as
  not attributed even when a check uses it.

**The same content never runs twice.** A CI run is recorded for its content, a hash of the commit's tree and the
recipe's text, not for the commit. Asking for a commit whose content already has a green CI run returns that run
(`reused`), even when it came from another commit (a merge, a rebase, an empty commit), unless it skipped a check that
has to run now ([Checks by path](#checks-by-path)). A red one runs again. Asking
for content that is queued or running returns that run.

## The "Loft CI" status on GitHub

Each commit Loft CI is asked about shows its CI run on GitHub as a commit status named **Loft CI**, so you and your
colleagues see it on the PR: pending while the run waits its turn or runs, then green, or red with the commands that
failed (`Failed: test, lint`). A run that failed for the machine is an error that names the command
(`Couldn't run on this machine: install failed`, `… slow timed out`, `… too little free disk`), and one Loft couldn't run is an error that says
only that: never a path or a log of your machine. A run that passed from scratch says so (`Passed in 2m 3s, on a
second run from scratch`), and so does one that skipped checks by their paths (`Passed in 1m 52s, 1 check skipped`). A
commit whose content already has a green CI run gets the green status at once, without
running again. One run again alone after a timeout says that (`Waiting to run again alone`, `Passed in 2m 3s, on a
second run alone after a timeout`). A run that waits in Loft CI's queue says its place (`Waiting for its turn, 2nd in
line`), posted again each time it moves: never who is ahead, which may be another project, nor when it should start.

The status is only for people to see. Loft never reads it back: a ticket closes on Loft's own record of the CI run,
so a green "Loft CI" someone else writes on GitHub closes nothing. When Loft follows the CI on GitHub (the ready PR, or
each ticket with GitHub CI with Loft CI), a "Loft CI" status is never one of the checks it waits for.

Posting it never holds a Delivery. A status GitHub refuses (a token without the right to write statuses, GitHub down)
is recorded with why, under the run's `github_statuses`, and tried again a minute later, then less and less often,
for a day.

The commit statuses go to the Delivery's repo, or, for a CI run asked for through the API, to the project's `origin`
when it is on GitHub.

## API

- `POST /api/loft-ci/runs` with `{ "project": "<project>", "sha": "<commit>" }` asks for a CI run of the commit (a
  full or short SHA). It answers `{ "reused": bool, "run": {…} }` at once, with the run `queued` or `running`, or the
  green one recorded. A project without a recipe gets a 404, an invalid recipe a 422 that says what is wrong.
- `GET /api/loft-ci/runs/<id>` is the run: its `state` (`queued`, `running`, `passed`, `failed`, or `error` with an
  `error` saying why Loft couldn't run it), the commit (`sha`, `tree`), the `branch` the recipe came from, when it
  started and ended, `duration_ms`, and each command: its `phase` (`prepare` or `check`), `name`, `run`, `timeout`,
  `state` (`waiting`, `running`, `passed`, `failed`, `timed_out` or `skipped`), `exit_code`, `duration_ms`, `unchanged`
  (only on a check skipped by its paths: those paths), `outputs` (only on a command that lists some: each `path` with the
  `files` kept, how many `more`, the `links` left out and the `error` when Loft couldn't copy it) and `log`
  (its last 1 MB; `log_truncated` when there was more, `log_deleted` when it went after its 7 days). A running command's log is what it printed so far. `output_dir`
  is the folder of its CI output, null when it has none or it is gone. A run that
  waits in the queue (queued, or waiting to run again alone) has `queue`: its `position` (from 1), `in_line` (`next in
  line`, `2nd in line`), `wait` (`slot` when every CI slot holds a run, `project` when a run of its project runs or is
  queued before it, `lock` when a run of another project that lists its CI lock `lock` runs or is queued before it,
  `alone` when a run runs again alone or waits to, `update` when Loft restarts into an update once the runs under way
  ended), `lock`, `text` (why it waits and who is ahead, a CI lock's name in backticks) and
  `starts_at`, when it should start (null when that can't be told); null for any other run. Each command has
  `usual_ms`, its usual time in the project (null without one), and `started_at` once it started. While a command with a
  usual time runs, `pace` is that command: its index (`command`), `name`, `started_at`, `usual_ms`, and `slow_at`, when it is
  slow unless it ends before; null otherwise. A Delivery's ticket rows carry the same `queue` and `pace` in
  their `loft_ci_run`, as do its `final_loft_ci_run` (the final review's run, once it has one) and, for a standalone
  ticket, its `loft_ci_run`. With a `final_loft_ci_run`, `final_row` says what it is for (`kind`: `final_review`, or
  `every_check` when no review was left and Loft CI ran every check before the PR goes ready) and the `step` the Delivery
  is at, or stopped at while it is stalled or paused.
  `environment` is `{ "command": <index>, "why": "…" }` for a run that failed for the machine, else null; `approved` is
  true when the run used the commit's own recipe, a change you approved for its Delivery. `first`,
  for a run Loft ran again from scratch or alone, is its first attempt's commands, each with its `log` too; `flaky`
  names the checks that failed first in a run that then passed. `beside` is true for a run that ran beside another CI
  run, `alone` for one Loft runs, or ran, again alone. `usage` and `waited` are what it used of the machine and how long it
  waited for each reason (above), each absent when Loft didn't measure it. `github_statuses` lists the commits that show it on GitHub: each one's `repo`, `sha`, what GitHub was last told
  (`posted`, empty before it took one), the last refused try's `error` and the number of `tries` since.
- `POST /api/loft-ci/runs/<id>/cancel` cancels a run that is queued or running (a 409 for one that isn't). A ticket's
  run is asked for again when its Delivery follows it.
- `POST /api/loft-ci/runs/<id>/run-again` is **Cancel and run again**: it cancels a run that runs and asks for another of the
  same commit, the next to start, for every ticket and final review that waited for it. It answers `{ "ok": true, "run_id":
  "<the new run>" }`, `run_id` null when that was done already. A 409 says why not, with nothing cancelled: the run doesn't
  run, no Delivery waits for it, or Loft can't ask for the new one.
- `GET /api/loft-ci/queue` is the whole queue, of every project: `ci_slots`, the runs `running` and those `waiting`, in
  the order they start. Each has its `id`, `project`, what it is for (`kind`: `ticket`, `final_review`, `every_check`, `recipe_try` or
  `other`, one asked for through the API), the ticket's or the spec PR's `number`, the ticket's or the spec's `title`,
  where it leads (`issue_id`, its Loft issue; `url`, its page on GitHub; `agent_id` and `agent_name`, the Lead of a recipe
  try), `started_at`, and `queue` while it waits, as in a run. `suggestion` is the CI slots Loft suggests instead, null
  without one: the number (`ci_slots`) and why, `more` (`waited_ms`, and `cpu` from 0 to 1) or `fewer` (`memory`, with
  the share left `free` and how many `runs` ran then, null when it didn't fall too low, and how many `timed_out`). The
  event `loft_ci` says when to read it again.
- `GET /api/loft-ci/recipe?project=<project>` says whether the base branch has a recipe (`has_recipe`), with the base
  branch and the recipe's commands (a check with its `paths` when it has some), or `why` not; whether Loft CI is on (`loft_ci`) and the CI mode (`mode`), for the
  Project page's Loft CI panel; and, on without a recipe, the Lead to ask for one (`ask_lead`).
- `GET /api/loft-ci/history?project=<project>` is the last 30 days of the project's CI runs, for the same panel: how many
  (`runs`), the time lost, the flaky checks and the usual times ([The last 30 days](#the-last-30-days)). A recipe the
  Lead tried counts in none of it. `lost` is in milliseconds: the wait for a CI slot (`slot_ms`), for the project's own
  runs (`project_ms`) and for a CI lock (`lock_ms`), each null when no run recorded it; the wait of runs from before Loft
  recorded why (`unrecorded_ms`); `cancelled_ms` and `again_ms`. `flaky` lists each check's `name` and its `runs`, newest
  first: `id`, `sha`, when it ended (`at`), and what it was for (`kind`: `ticket`, `final_review`, `every_check` or `other`, with its
  `number`). `usual` is each command's usual time by its name, without those that have none. It only reads.

## In a Delivery

In a project with Loft CI (its repo has the recipe on its base branch), a Delivery waits for **CI runs** instead of the
repo's CI on GitHub, ticket by ticket:

- Each submit of a ticket asks for a CI run of the commit it delivers (its last), at once, while its reviewers review
  it. When that commit is behind the PR's base, because the base was merged after it, the run takes the branch's newest
  commit on GitHub instead, since the base's recipe may need files only the merge brought, and the submit's answer says
  so; when GitHub can't say, the run is of the last commit listed. The ticket's commits stay those the Dev listed, and
  its row says the run was reused only when it is another commit's than the one it was asked for. A reviewer's commits
  with its verdict get a CI run of their own. Content that already has a green CI run reuses it. These runs can skip a
  check by its paths ([Checks by path](#checks-by-path)); the final Code Review's never does.
- The ticket closes once its reviewers passed and its CI run is green. When only the CI run is left, the Delivery
  shows the ticket as **waiting for Loft CI**, with no agent on it.
- A red CI run is Loft CI's part of the ticket's Change round, in the one list the Dev gets with the reviewers' notes:
  each command that failed, its script and the last 100 lines of its log. Loft also posts it on the spec PR.
- The repo's CI on GitHub is followed once, on the ready PR, as with the CI mode `at the end`, whatever the project's
  CI mode. A project whose CI mode is **Loft CI and GitHub** (`github_ci_with_loft_ci` on, Project settings › Delivery ›
  CI mode) has each ticket wait for its CI on GitHub too.
- So a grill on a private repo with a recipe on its base branch (told as the Delivery tells it) doesn't ask the CI
  mode: when it matters, it says in a line how the tickets close in its CI mode, and only with **Loft CI and GitHub**
  suggests having the heavy jobs skip the draft (with **Loft CI** the draft spends no minutes). With Loft CI turned on
  and no recipe yet, it doesn't ask either: it says Loft CI waits for its recipe, that the next Delivery's Lead proposes
  it first, and that until it applies the tickets wait for GitHub's CI. With Loft CI off (turned off, or never turned on
  and no recipe, or when Loft can't tell), it asks GitHub per ticket or At the end, and says the user can choose a Loft
  CI mode in Project settings, whose first recipe the next Delivery's Lead proposes. Each time it describes the four CI
  modes, as the planning guide does.
- A CI run Loft CI can't run (a recipe that isn't valid, a commit it can't fetch, a run that ended in an error) or
  that failed for the machine (a prepare command, a command the machine doesn't have, a timeout) isn't the code's
  failure: no Change round opens and the Dev isn't woken. The Delivery stalls for the user, with **Loft CI can't run**
  in Needs you: what went wrong, and for a failed command its script and the end of its log. Resume asks for the CI
  run again. A run Loft was in the middle of when it stopped is asked for again on its own. The stall ends on its own
  when its tickets no longer need what Loft couldn't run (a Change round sends the ticket back to its Dev).
- A check that failed for the code was already run again once from scratch before the Delivery sees it. Green that
  second time, the ticket goes on, and the Delivery records each check that failed first as flaky (`Loft CI: <name>`,
  with the commit), with the flaky jobs of the CI on GitHub: in its done summary and its API (`measures.flaky`). Red
  again, the failure joins the Change round's one list, saying Loft ran it again from scratch.
- A check past its timeout beside another CI run was already run again once alone. Green that second time, the ticket
  goes on (a timeout isn't flaky, a check that failed beside it is), and the reply says the first attempt timed out; past its timeout again, the Delivery
  stalls as on any failure of the machine, Needs you saying it timed out even alone.
- A new submit of a ticket cancels the CI run of the one before when it hasn't ended, and so do a Change round (the
  fix gets a run of its own) and a reviewer's commits that get a CI run of their own. A reviewer's commits that the
  ticket's CI run already has (another reviewer's commit on top of them) keep that run. Pausing the Delivery cancels its tickets' CI runs, and Resume asks for them again;
  a Delivery that ends cancels them too.

A project whose repo is on GitHub is asked through GitHub's API whether it has the recipe, so a project without one
gets no checkout. Without a recipe, a Delivery waits for the CI on GitHub as before. When Loft can't tell (GitHub
fails), it goes by what it last read since it started; with nothing read yet, the ticket's submit stalls the Delivery
as a CI run Loft can't run, rather than let the ticket close without one, and Resume asks again.

## No Actions minutes before the PR is ready

The tickets of a Delivery with Loft CI close on their CI runs, and at the end on their reviewers, yet every push to
the branch of its draft PR would still run the repo's workflows on GitHub (`push`, and `pull_request` on the draft),
for no one to read. So, in a Delivery whose tickets wait for no CI on GitHub, the CI mode it started with being
**Loft CI** or **At the end** (not Loft CI and GitHub, nor GitHub per ticket), from its start until its PR is ready
(`backend/src/skip_checks.rs`):

- **Every commit the Delivery pushes ends with GitHub's trailer `skip-checks: true`**, for which GitHub starts no
  `push` or `pull_request` workflow. It's written as [GitHub's docs](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/skip-workflow-runs)
  ask: the last trailer, the trailers after two empty lines (`Store\n\nRefs #41\n\n\nskip-checks: true`). It
  doesn't depend on the agent remembering it: every agent's run gets two git hooks through its environment
  (`GIT_CONFIG_*` entries for git's config-based hooks, git 2.54 or newer), which run beside the repo's own.
  `commit-msg` adds the trailer to each commit made on the Delivery's branch, a merge of the base included, after
  git's usual cleanup of the message; `pre-push` refuses a push to it whose last commit doesn't end so (a rebase, a
  fast-forward, `--no-verify`), saying how to fix it. Git would make the two empty lines one, so the same environment
  includes a git config that sets `commit.cleanup=verbatim` on those branches only (`includeIf "onbranch:…"`). The
  hooks, that config and the list of branches they mark live in `git-hooks/` beside the agents' workspaces folder;
  Loft writes the list every minute and as a Delivery starts. The commits Loft makes itself on the branch during the
  Delivery (a standalone ticket's "Start ticket" commit, a DESIGN.md from a UI grill) end the same way. The trailer,
  not `[skip ci]`: that anywhere in a squash's message would skip the base's CI after the merge.
- **As the PR goes ready**, GitHub ran no CI on its commits: Loft adds an empty commit without the mark on top through
  GitHub's API ("Run the CI on the ready PR"), whatever the head's message (one without the mark had its runs
  cancelled), and follows the CI of that commit before the Delivery is done. It does so too whenever the PR's head
  ends with the mark, though the project no longer marks commits (Loft CI went, GitHub CI with Loft CI went on after
  that commit). Last on the branch, it's also what a merge commit, a squash (its message ends with that commit's) or a
  rebase leaves at the end of the base's push, so the base's CI runs after the merge. When it pushes that commit
  depends on the workflows, which Loft reads at the tip of the spec branch, in a public repo as in a private one:
  - **A workflow runs on the PR's `ready_for_review`**: one whose `pull_request` (for the PR's base branch) lists
    `ready_for_review` in its `types`, and no other workflow the push starts has a job that skips drafts without
    listing it too. Loft pushes the empty commit with the PR still a draft, waits up to about 10 seconds for GitHub
    to take the push into the PR (its head is the empty commit, and the run the push starts is listed), then marks it
    ready: sooner, the `ready_for_review` run could start on the old head, or be cancelled by the push's own run,
    started after it. If the PR's head hasn't moved by then, Loft tries again on its next poll; if only the run doesn't
    show up (a `paths` filter), it marks the PR ready all the same. The push runs only the jobs that don't skip drafts, and marking the PR ready starts the `ready_for_review` run on the
    empty commit: one run. The other order would start that run on the old head (GitHub starts it though the head
    carries the mark), and the empty commit's run would cancel it a moment later, cancelled jobs still billed a minute
    each. The checks the push left on the draft (`skipped`, for the jobs that skip drafts) aren't the ready PR's CI:
    Loft waits for the run that marking it ready starts, until the project's CI grace. If only the draft's checks are
    there by then, the Delivery is done as for a commit no CI ran on, and Loft says so on the PR and the card.
  - **Otherwise** (no workflow lists `ready_for_review`, another one with jobs that skip drafts doesn't, Loft can't
    read the workflows, or the PR is ready already): Loft marks the PR ready, then pushes the empty commit, so the jobs
    that skip drafts run on it. Pushed on the draft, the jobs of a workflow that doesn't list `ready_for_review` would
    be skipped and never run on the ready PR; with this order, a workflow that lists it still has the run on the old head
    cancelled. A PR already ready never goes back to draft for it.

  Either way the empty commit is recorded on the Delivery before it's pushed. If the PR isn't marked ready
  after the empty commit is pushed (GitHub refused, or hasn't moved the PR's head yet), Loft tries again on its next poll and marks the same commit ready, with no second
  empty commit.
- **A workflow run GitHub still starts** on the branch for a push or a pull request (a commit without the mark: a git
  older than 2.54, a push from outside Loft) is cancelled by Loft within a minute. Runs of other events (a
  `workflow_dispatch` someone started) are left alone, and so are the ready commit's, pushed on the draft or on the
  ready PR: Loft reads the Delivery again before each cancel, and records the ready commit before pushing it. So are the runs of a ticket's last commit while that
  ticket waits for its CI on GitHub: submitted before Loft CI came to the project (or before GitHub CI with Loft CI
  went off), it keeps the CI it was submitted with.
- **A PR merged before Loft marks it ready** (by hand, while the Delivery is paused, waits for you or was ended) has no
  ready commit: its last commit may carry the mark, and a rebase merge, or a squash whose message ends with that
  commit's, then puts it at the end of the base's push, so GitHub skips the base's CI for that merge. Merge such a PR
  with a merge commit, or take `skip-checks: true` out of the squash message, or run the base's CI by hand after.

In **GitHub per ticket** nothing is marked or cancelled, and neither is it in **Loft CI and GitHub**: those wait for
GitHub's runs on every ticket. Loft CI turned on but still waiting for its recipe marks them once the recipe applies. Once the PR is ready (and while the Dev fixes a red CI on it), commits aren't marked
either: GitHub's CI is the one Loft follows then.

## The agents read the CI run

Loft, never an agent, runs the recipe, so the Dev and the reviewers (QA, the Code reviewer, Security and the Designer)
don't each compile and run the suite in their clones on the same code. They read the CI run with `mcp__loft__ci_run`:

- With a ticket's number, it is the CI run of the ticket's last submit; with the spec PR's number, in the final Code
  Review, the CI run of the PR's last commit (Loft asks for it when the final review, or a round of it, begins or
  resumes, and the same content reuses a green run). Before the final review, or while the Delivery is paused or
  ended, the spec PR's number only reads the run the final review already had on that commit: it never starts one.
- It answers with the run's state, the commit and which recipe it used, each command's result and duration, and the
  last 100 lines (at most 8 KB) of the log of each command that failed; a run that failed for the machine, or passed
  only from scratch (flaky), says so. A run still `queued` (with its place in line, why it waits, who is ahead and,
  when it can be told, when it should start) or `running` (with each command so far) says that; `wait: true` waits up to 10 minutes for it to end.
- With `search`, a text like a test's name, it answers with the lines of the log that match instead, so nobody builds the
  commit again to see whether a test ran and how it ended. It searches the whole log of every command: those that
  passed, those that failed, the first attempt of a run Loft ran again, and what a running one wrote so far (`wait: true`
  searches once the run ends). The text is a piece of one line, upper or lower case alike. Each line comes with its
  command's name, 50 lines at most, and the answer says how many match when there are more. When nothing does, it says
  so. It always names the commands it searched, and those it didn't with why (skipped, waiting for its turn). A run
  that is queued has no log yet, and one whose logs were deleted (7 days after it ended) says so. It finds a test only
  when the recipe's command prints its name.
- When a command lists `outputs`, it ends with the [CI output](#the-ci-output): the path of each file kept, or why there
  is none (missing, its command failed or was skipped by its `paths`, deleted since).
- Only an agent on the Delivery's team reads it: an agent of another team, or one whose projects don't have the
  Delivery, is refused.

Their briefs change in a project with Loft CI:

- **Dev**: runs only what it needs to build and check its work (the tests its change touches), not the whole suite,
  before each submit, and reads its ticket's CI run when it needs it. A red one comes back in its Change round anyway.
  The wakes of a Change round and of the final round say it too, and so do the refusal of a branch behind its base and
  the prompt's rule on merging the base (which, for an agent with projects of both kinds, names those with Loft CI). In
  a round for a red CI on the ready PR, it's GitHub's CI that runs the whole suite.
- **Every reviewer** (QA, Code reviewer, Security, Designer), on a ticket: to know whether a test passes on the commit,
  it looks for it in the CI run (`search`); while the run is queued or running, it reads the code first, then waits for
  it (`wait`); it compiles only to run code it changed itself. One that may change code to test (QA, who checks each test
  fails without the change, and any whose "What this reviewer can fix" isn't nothing) is also told to put all its
  changes together in one build. It's advice: Loft neither blocks a reviewer that compiles nor asks you about it.
- **QA**: tries the behaviour the ticket changes, with no word on running the tests on the commit as it is.
- **Every reviewer** who needs to run the app starts it from the ticket's CI output when available. Each uses their own
  workspace for data. They build locally if a file they need is unavailable or they need to run code they changed.
- **Code reviewer**, in the final review: the same as on a ticket, with the CI run of the PR's last commit; a red one
  there is a finding.

Without a recipe, or on a ticket that got no CI run (Loft couldn't run it one), the reviewers' briefs say nothing of
Loft CI, and QA runs the tests itself. The tool says when the project has no Loft CI. When Resume asks for the CI run
again, the reviewers it wakes are sent to it.

## A change to the recipe

An agent can't make its CI pass by changing the recipe in its own PR (ADR 0012). A commit a ticket delivers whose
`loft-ci.toml` differs from the base branch's still gets its CI run with the **base branch's** recipe, and the change
waits for you in Needs you: **Approve the CI recipe change: spec #412 Offline sync**, with the diff (the base branch's
recipe to the branch's, whole), **Approve**, **Refuse** and the spec PR.

- One item a version of the recipe: a later ticket bringing the same change isn't asked about again.
- **Approve**: the Delivery's CI runs use that version from then on, on each commit that has it, and the spec's thread
  says "You approved the CI recipe change: CI runs of this Delivery use it from now on." Its CI runs say `approved`.
- **Refuse**: the base branch's recipe stays, the thread says so, and the Dev hears it in its next Change round, once,
  with the reviewers' notes: put the recipe back as the base branch has it, and make the ticket pass with that one.
- A new change after a decision is a new version, asked about again, and until then CI runs use the base branch's.
- With no recipe on the base branch, the first recipe you approved for the Delivery stands in for the base branch's: a
  later change to it is asked about the same way, as a change to that one.
- A change Loft can't ask about, because you couldn't see all of it (invisible characters, something that looks like a
  secret the card would hide, a line the branch adds with a run of 4 or more spaces or tabs inside it, which could push its end out of
  sight; the base branch's own lines, aligned columns and all, are fine; a command's `name`, `run`, `paths` or `outputs` that a TOML
  escape such as `\n` or `\u007c` changes, so what runs isn't what the card shows)
  or it can't count (it isn't a valid recipe, or the branch removes the file: a branch
  can't turn Loft CI off), is refused by Loft itself; the Dev hears why in its next Change round.
- Only you decide, from your own apps (`POST /api/deliveries/ci-recipe`): no agent tool approves a recipe.
- **Before the PR is ready.** The spec PR is marked ready only when its last commit has the base branch's recipe or a
  version you approved. A change still waiting for you (one the final fixes brought is asked about too) holds it a
  draft, as the Code reviewer's pass says, and your Approve then marks it ready. A refused one sends the Dev to put the
  recipe back in final fixes, which the Code reviewer reviews again. A change still waiting for you that the last
  commit no longer has (the branch put the recipe back) holds nothing: it leaves Needs you undecided. The Code
  reviewer's brief lists the changes you haven't approved.
