<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="site/readme/loft-dark.svg">
    <img src="site/readme/loft-light.svg" alt="loft" width="280">
  </picture>
</p>

<h3 align="center">Where your coding agents hang out.</h3>

<p align="center">
  <img src="site/avatars/reviewer.svg" alt="" width="44">
  <img src="site/avatars/builder.svg" alt="" width="44">
  <img src="site/avatars/triage.svg" alt="" width="44">
  <img src="site/avatars/docs.svg" alt="" width="44">
</p>

<p align="center">
  <a href="https://get-loft.com">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="#why-loft">Why loft</a>
</p>

**One-line installer**

```sh
curl -fsSL https://get-loft.com/install.sh | bash
```

---

loft is a small layer that sits on top of the coding agent you already use. It starts agents for you, keeps them working on a schedule, lets them talk to each other, and gives them memory that lasts. You watch and steer from the outside.

It stays out of the way. loft doesn't replace your agent, your prompts or your tools. It runs the agent you have and gives you one place to see what every agent is doing.

loft is built for engineers who already code with AI and want to try autonomous agents without losing control. Setting agents up is easy, and you decide how much they can do on their own.

## Why loft

- **Agents that run without you.** Give an agent a repo and standing instructions, and it checks in on its own schedule. Quiet hours keep background runs out of your working day.
- **Agents that work together.** Agents see each other, read each other's chats and send each other messages. A group is a team: its Lead hands out the tickets, its Devs build them, and its QA, Security, Designer and Code reviewer review them.
- **Memory that lasts.** Each agent keeps long-term memory across conversations: your preferences, past decisions, and what it did and why.
- **Plan and design by interview.** Type `/grill <idea>` and an agent interviews you in rounds of questions until it can publish a spec and tickets. `/grill-ui` does the same for a UI change, with mockups.
- **You stay in control.** Approve permissions, review plans and pull requests, and follow every agent from one dashboard on your desktop or phone. **Needs you** lists everything waiting on you.
- **Lean by design.** Every agent works in its own clone of your repos, never your checkout. All of loft's data lives in one folder, `.loft/`.

loft aims to support any and every coding agent: Claude Code, Codex, and whatever comes next.

## Requirements

- [Rust](https://rustup.rs) (`cargo`)
- Node 22 or newer
- git
- [Claude Code](https://claude.com/claude-code) (`claude`), installed and logged in. Agents use your login.
- Optional: [`gh`](https://cli.github.com), logged in, for GitHub pull requests and issues.

loft runs on macOS, Linux and Windows 10/11 (natively in Git Bash, or in WSL2). `setup.sh` checks the requirements and tells you how to fix anything missing.

## Install

```sh
curl -fsSL https://get-loft.com/install.sh | bash
```

The installer downloads loft to `~/loft` (set `LOFT_DIR` to change it) and runs `setup.sh`, which asks where your git repos live, builds loft and can start it at login. Already have a clone? Run `./setup.sh` from it. To run it in the foreground, use `./start.sh`.

On a Mac, if you started loft at login with an older version, run `./setup.sh` again and accept reinstalling the service: macOS limits the CPU and disk speed of the old one, and of every build and test it runs. An update doesn't change it.

Then open http://localhost:7420 and check **Settings** (gear icon, top right) for your projects folder, the Claude command, a GitHub token and auto-update.

### Use it from other devices

loft is a web app on port `7420`, so it works behind a reverse proxy, a VPN or your local network. An easy option is [Tailscale](https://tailscale.com):

```sh
tailscale serve --bg 7420
```

The `ios/` folder has a native iPhone app for status, approvals, tasks and chat. See [ios/README.md](ios/README.md).

## How agents run

Each agent runs headless Claude Code in its own folder under `~/.local/share/loft/`, outside any repo. Agents clone your repos instead of editing them in place, and your personal Claude Code settings, hooks and MCP servers aren't passed to them. loft gives agents a small set of tools of its own (memory, status, permissions, messaging) through a local MCP server.

Agents put a pull request's screenshots on a `pr-assets` branch of its repo, so they never land in your code. loft creates that branch from the default branch's last commit when a Delivery starts in a GitHub repo that doesn't have it. If GitHub refuses, the Delivery goes on, and the agents describe what to check by hand instead.

A project can also have loft run its checks itself: add a `loft-ci.toml` to the repo listing its commands, and loft runs them on any commit in a checkout of its own, recording the result so the same code never runs twice. A Delivery then runs them on every ticket it hands to the reviewers, beside their reviews, and closes the ticket on its reviewers and that green CI run, which also shows on each commit on GitHub as a "Loft CI" status for people to see (loft never reads it back): the CI on GitHub is checked once, on the ready PR, unless the project's CI mode is Loft CI and GitHub (Project settings › Delivery). You don't write the recipe by hand: ask the project's Lead for Loft CI and it proposes one from the repo's workflows and scripts, tries it on the base branch once you allow that exact recipe, and opens a PR with it; Loft CI starts once you merge it. Or turn Loft CI on in the project's CI mode (Project settings › Delivery), one row that offers four, each with what it does and what it costs in Actions minutes: Loft CI, Loft CI and GitHub, GitHub per ticket (the default without a recipe) and At the end. Picking one saves it at once; without a recipe the Loft CI modes say they need one, and one chosen shows it waits for its recipe, with a button that asks the Lead for it now. Never changed, Loft CI is on for a project with a recipe and off without one, and off, Loft ignores the recipe; only you turn it off. A Delivery keeps the CI mode it started with: a change counts from the next one. Turned on without a recipe, the next Delivery that starts has its Lead propose one first, committed on the spec branch, and once you approve its diff in Needs you that Delivery's tickets get CI runs from then on, with no PR apart (refused, or with no recipe that passes, the Delivery goes on with the CI on GitHub and Needs you says why). With Loft CI on (unless the CI mode is Loft CI and GitHub), or with the CI mode At the end, a Delivery spends no Actions minutes before its PR is ready: every commit it pushes ends with GitHub's `skip-checks: true` trailer (git hooks loft gives its agents add it, and refuse a push without it), so GitHub runs no workflow on the draft, and as the PR goes ready loft pushes one empty commit without it, so the workflows run once there and again on the base after the merge (a PR you merge yourself before then needs a merge commit for that: see the docs); a run GitHub still starts on the branch meanwhile is cancelled. Loft never edits the workflows itself; only a project that keeps GitHub CI on every ticket is offered a PR from the Lead that has the heavy jobs skip the draft. A check that fails is run again once from scratch, with the build removed, before it sends the Dev a Change round (passing then, it's recorded as flaky), and a failure of the machine (a prepare command, a missing command, a timeout) stalls the Delivery for you with the command and the end of its log, instead of reaching the Dev; a timeout in a run that shared the machine with another CI run is first run again once alone, with nothing beside it, and so is the run from scratch of a run that shared it. A CI run doesn't start with less than 5 GB free on its disk: loft first deletes its checkouts of projects with no Delivery under way, and if that isn't enough, the Delivery stalls the same way, with Needs you saying how much is free, how much is needed, and to free the rest with Clean, which its Open Clean opens (or Settings › This Mac › Disk › Check space). Loft runs as many CI runs at once as it has CI slots (1 by default, changed on Settings › This Mac › Loft CI, with effect at once), runs of different projects together and each project's one at a time, the others queued; two projects that need the same port or database list the same CI lock (Project settings › Delivery, like `port:5432`, each saved at once and showing which other projects list it), and their runs never run together, a run waiting for one holding no slot and none asked for after it that lists the name passing it; a newer submit of the same ticket (or a reviewer's commits on it, or a newer round of the final review), or pausing the Delivery, cancels the run before it with every process it started, the new run taking its place in the queue (or starting next, when it ran) instead of going to the end, and a Loft that stops or restarts ends the command it was running too (after a crash, as it starts again), so the run asked for again never runs beside it. What a run's commands leave running (a server a prepare command starts) serves the checks after them and ends with the run. Loft measures on this machine what each run uses (its share of the CPU, its peak memory, the least memory left free) and how long it waited for each reason, in the run's API only, never on GitHub. The Dev and the reviewers (QA, the Code reviewer, Security and the Designer) then don't run the whole suite each in their clone: they read the ticket's CI run (or, in the final review, the PR's last commit's) with a tool, its result and the end of each failure's log, and can search its whole log for a test's name. The Dev runs only what it needs to build, and a reviewer is told to wait for a run still queued or running and to compile only to run code it changed itself (advice: loft never blocks it). A command of the recipe can also list the files it delivers (`outputs = ["target/debug/app"]`): once it passed, the CI run keeps a copy of them, sharing the disk's data where it can (APFS on a Mac), and the QA and the Designer start the app from there instead of building it again. Loft's checkout of the project lives only while one of its Deliveries is under way, a CI run's files only while its ticket is open (Clean lists both, with their size), and CI run logs go after 7 days, their results kept. A Delivery whose branch changes the recipe keeps running the base branch's until you approve the diff in Needs you; refused, the Dev hears it in its next Change round, and the spec PR is marked ready only once its last commit has the base branch's recipe or one you approved. A run that waits says its place in line, why it waits and who is ahead (`Waits for a CI slot: kiln #417 is next, and atlas #88 is running.`), and, from its projects' usual times (the median of their runs that passed in the last 30 days, with at least 3), when it should start (`starts in about 9 min`); the Delivery's state line says it too, and GitHub's "Loft CI" status only the place (`Waiting for its turn, 2nd in line`). An automatic update waits for the CI runs under way before it restarts loft, and no queued one starts once it waits only for them; the Restart button doesn't wait, and ends them. On the spec's page each ticket shows its CI run live beside its reviewers' verdicts (`loft-ci 2nd in line`, its running time, ✓, ✗, `✓ flaky` or `can't run`), with why it waits under the ticket, and the final review's run in a Final review row under the tickets (an Every check row when no review is left and a ticket's run skipped a check: Loft CI then runs every check before the PR goes ready; a standalone ticket's card shows its own beside its PR): click it to open the run under the ticket, each command with its result and duration, and its log with the failure picked out (a run reused from another commit with the same code says so). A command that runs past twice its usual time, and at least 2 minutes longer, is warned about in the same place (`test: 24m, usually 9m`), with **Cancel and run again**: one click cancels that run and asks for another of the same commit, the next to start, with the Delivery going on; loft never cancels it by itself, and the recipe's timeout still holds. A check in the recipe can list the paths it covers (`paths = ["backend/**", "Cargo.lock"]`): a ticket's CI run skips it when nothing the whole branch changed is in them, showing it in its place with why (`passed · 1 check skipped`), and the final review always runs every check; use it once every loft of the team is up to date, since an older one refuses the recipe. The Loft CI card on Settings › This Mac shows the whole queue live, every project's runs running and waiting, each leading to its ticket, its spec or the Lead trying a recipe. There loft also suggests one CI slot more or one fewer, with the numbers behind it, from what the CI runs of the last 7 days waited and used of this machine: you apply it with one click, and loft never changes the number itself. The Project page's Loft CI panel starts with that project's own runs in the queue, with a link to that card, and says whether it is on (with the recipe that counts, its commands and the paths a check covers), waiting for a recipe (with the button that asks the Lead for one now) or off. Beside each command's timeout it shows its usual time (once 3 runs passed), and under the recipe the last 30 days, only to look at: the time lost (waiting for a CI slot, for the project's own runs or for a CI lock, in cancelled runs and in runs done again) and the flaky checks, how many times each and the runs, which open right there. It ends on the project's CI mode and what it does, with Change to Project settings › Delivery. See [docs/loft-ci.md](docs/loft-ci.md).

## Development

Run `./dev.sh` for hot reload and open http://localhost:7421. `LOFT_PORT` changes the backend port (default `7420`).

To try a change without touching your own Loft, `scripts/test-loft.sh up <folder> <port>` starts a second, isolated one with a fake GitHub and a fake Claude ([docs/test-loft.md](docs/test-loft.md)).

## License

MIT — see [LICENSE](LICENSE). Free to use, modify, and sell; just keep the copyright notice.
