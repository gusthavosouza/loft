# Loft

A local command center where a team of Claude Code agents works on the user's projects, followed from the web and the iOS app.

## Agents and work

**Agent**:
A long-lived Claude Code worker with its own name, instructions, memory and workspace.
_Avoid_: Bot, assistant

**Group**:
A label that keeps agents together, such as Dineout or Loft. It owns no projects, folder or main project, and is never a repo or a place to publish: projects belong to each agent.
_Avoid_: Workspace, organisation

**Team**:
The agents of one group. A team has at most one Lead. A Delivery's team is the group's: its Lead hands out the tickets of any project the group's agents work in, any of its Devs can build them, and its reviewers review them. The Lead and the Devs are never taken from another group. A reviewer role (QA, Security, Code reviewer, Designer) the group lacks comes from the project: its agents in that role with no group first, else those of one other group, with a line in the spec's thread naming them and their group; when nobody in the project has the role, it's skipped, with a line in the spec's thread. Any other reviewer of another group can't give a verdict. Agents with no group keep the old rule: the team of a project is the agents that have it. On a group's Delivery they fill in only a role the group lacks. A Delivery's group is its planner's; one nobody planned (a spec from another Loft or GitHub, a ticket the user wrote) gets the only group whose agents work in its project or, when more than one does, the group the user picks at Start delivery.
_Avoid_: Squad, crew

**Project**:
One folder under the user's projects directory that is, or will become, one git repo: its `origin` is the project's repo, and Loft can create the repo for a project that has none. A folder holding several repos is allowed on an agent, but issues and Deliveries need one repo, so Loft only hints at it.
_Avoid_: Workspace (that is the agent's private folder), group

**Home**:
The page at Loft's root, the first one the user sees. Its Overview shows, in order, what needs the user, the work moving now (by Delivery) and the projects; its Stats tab (`/stats`) shows this week's numbers and the charts.
_Avoid_: Dashboard, Repos page

**Recap**:
A short, shareable story of what the user and their agents did over a period (the last 2 weeks, this month or this year): Loft's own numbers plus GitHub-wide ones, for the projects the user ticks. It plays as cards in the web app and saves as a video file; it never shows spend, and private projects are left out unless ticked.
_Avoid_: Wrapped, year in review, report

**Live view**:
A web page that shows every team on one board, a frame per team: the team's Lead as its sticker (none when it has no Lead) and a card for each of its agents, with what the agent is doing and its state (Working, Needs you, Waiting or Idle). A line joins the Lead to each working agent and turns to the attention colour when that agent needs the user. The board moves and zooms like a canvas, opens fitted to every team, and agents with no team sit in a last "No team" frame. Opens from the Live view link on the Agents page. Web only; hosted lofts have it too.
_Avoid_: Dashboard, live map, monitor

**Project page**:
One project's own page in Loft, opened from the Projects list or the Home: an Overview tab (branch, local changes, pull requests, issues, Deliveries, recent commits, sites) and a Settings tab with its Project settings.
_Avoid_: Repo drawer, repo panel

**Project settings**:
The settings one project keeps in Loft, in the Settings tab of the project's page: CI mode, per-ticket reviewers, rounds of changes, base branch, the team's default model and effort, GitHub publishing, merge method, CI grace, sccache and DESIGN.md. Each starts at Loft's default; the user changes it by hand, or the project's Lead does after the user says yes, and the page shows who changed it and when. The project's Designer changes only DESIGN.md, and only to off, when the user says no to the file. Some settings only the user widens (GitHub publishing, sccache, DESIGN.md back on).
_Avoid_: Repo config, project preferences

**Lead**:
The agent with the Lead role: it plans with the user (grill, spec, tickets) and answers questions. A team has at most one.
_Avoid_: Orchestrator, manager, planner

**Role**:
What an agent does in its team: Lead, Dev, Code reviewer, QA, Security, Designer or Custom. Loft wakes an agent when its role's step in the work comes up and sends it that role's brief with the wake; a Custom agent has no step and follows only its own instructions. An agent has exactly one role, and its role is the label Loft shows for it: agents have no separate title.
_Avoid_: Job, type, flag, title

**Agent template**:
The starting point for a new agent: a role with ready-made instructions, schedule and model. The New agent dialog and lofty pick from the same list; Deps, Docs, Triage and CI are templates of the Custom role.
_Avoid_: Preset, start from, blueprint

**Delivery**:
Loft running a spec's tickets, or one standalone ticket, from published to merged: it starts each unblocked ticket on the Dev, hands its commits to the reviewers while it follows their CI on GitHub and the Dev starts the next unblocked ticket (with at most one of its tickets in review; a fix waits for the ticket being built and comes before any new one), closes it when they pass and the CI is green (in a project with Loft CI, each submit starts a CI run on the commit delivered beside the reviews, and the ticket closes on its reviewers and a green CI run, without the CI on GitHub unless the Delivery's CI mode is Loft CI and GitHub; a red CI run joins the Change round's one list with the commands that failed and the end of their logs, and one Loft CI can't run stalls the Delivery for the user), and tells the user when a ticket needs them or the spec PR is ready and its CI green: Loft keeps following the CI after it marks the PR ready, and a red one sends the Dev a final round, like the final Code Review's. When the spec PR merges, into any base branch, Loft closes the spec and any ticket still open in its repo (one in another repo keeps its Owner) and ends the Delivery, even one never started. No agent coordinates it.
_Avoid_: Build, run, pipeline

**LoftFlow**:
An ordered list of steps that Deliveries run: design before the build for the tickets that Need design, then the build, then the checks, then the final Code Review. Each step names one or more roles that run together, and may apply only to tickets with a given label (such as `ui`). A project can have its own LoftFlow, and a group can have one: a Delivery runs its project's own LoftFlow, else its own group's, else Loft's default. The user edits a project's in Project settings and a group's from the group's header on the Agents page; edits change a draft that only Save writes. An agent can only propose a change, which waits for the user's approval.
_Avoid_: Workflow (that is a GitHub Actions workflow), pipeline, ticket flow

**Follows**:
A project with no LoftFlow of its own follows its group's: its Deliveries run the group's flow, and a change to that flow reaches it at once. Changing the flow for that project only gives it its own LoftFlow, a copy it then edits.
_Avoid_: Inherits, linked, synced

**Step**:
One stage of a LoftFlow: the roles it wakes, and the label a ticket needs for it to apply. A step whose role has no agent on the team is skipped, except the Design step: with no Designer, a ticket that Needs design waits, offering Skip design and setting up the team. A Delivery that starts with a check step or the final Code Review missing its role still runs, and Needs you warns of it once per Delivery, naming the roles, with a button that asks lofty to set them up.
_Avoid_: Stage, phase, job

**Change round**:
One return of a ticket, or of the final Code Review, to the Dev, carrying one list with the notes of every reviewer of the step and any CI failure. Loft opens it once every reviewer of the check step gave its verdict: a changes verdict doesn't cut the others short, and a pass already given stays. A CI failure on GitHub Actions is first re-run once (see Flaky CI job), and only a failure on that re-run, or one Loft can't re-run, counts: one that comes while reviews run waits for them and joins the list; one that comes after they all passed is a Change round of its own. A project's Rounds of changes limit counts these, one per list. Once the Dev submits the fix, Loft looks at the files it changed: only test or docs files (by Loft's own table, docs/test-and-docs-files.md) and only the roles that didn't pass review it again; any other file, or a fix Loft can't read, and every role that reviews the ticket does, step by step. A role with no agent on the team is never woken, and the CI of the fix is waited for as always. A reviewer may commit what its agent can fix itself, set per agent in its Config tab as What this reviewer can fix: Nothing, Tests and docs only or Any file (by default tests and docs for QA and the Code reviewer, nothing for Security and the Designer), and list those commits with its verdict: a pass with them ends its part without a Change round and waits for their CI (a CI that went red before them is dropped from the round), and changes with a failing test committed reach the Dev in the list, pointing at it. Loft refuses a verdict whose commits aren't on the branch or change a file the agent can't fix. With Any file, a reviewer commit that changes product code has every other role reviewing the ticket that round, those that passed and those still reviewing, review it again: at once with a pass (a verdict from a run woken before the commit is refused), or on the Dev's next submit with changes, even when that fix changes only tests and docs.
_Avoid_: Round (alone: that is a Planning round), review round, fix round

**Criterion → test map**:
What the Dev gives with `submit_ticket` for a ticket with acceptance criteria: for each criterion, by its number, the test that proves it (file and name) or the manual steps to check it. Loft refuses a submit that leaves a criterion without proof, posts the map on the spec PR (in a plan kept in Loft, on the ticket's Loft issue), and the QA starts its review from it. A fix's submit keeps the last map unless it gives a new one, which replaces it whole.
_Avoid_: Test plan, proof list, coverage map

**Priority**:
How soon a ticket or a spec should be built: high, normal (the default) or low, shown on GitHub as a `priority:high` or `priority:low` label. Free Devs take the highest-priority ready ticket of the highest-priority spec first.
_Avoid_: Urgency, rank, order

**Stalled**:
A Delivery waiting on a step no agent is working on: the run woken for it ended, failed or was lost to a restart without the call its step expects. It stays stalled until its PR is merged or closed (Loft then ends it, settled, without waking anyone), until the user resumes it, or until the Lead does where the project's option "The Lead can start and resume Deliveries" is on and the stall is transient (usage limit, API error, a failed or lost run, or a run that ended without a question): it then tells the Lead as well as the user. A stall that waits on the user's decision, or one the limits held back, is never resumed by the Lead.
_Avoid_: Stuck, failed, paused

**Waiting** (ticket):
A ticket its Dev reported, with `wait_ticket`, as unable to go on until an issue closes or another agent answers. Its Delivery keeps running and shows "waiting on …" with the reason, not a stall. Loft wakes the Dev on it when that issue closes or that agent messages it, and the Dev may take another ready ticket meanwhile. A ticket can also wait for the user's answer: whoever is on its step (the Dev, or a reviewer in review or in the final round) asked the user a question with `update_issue` (`blocked`, the question in `error`). It's in Needs you, the Delivery shows "waiting for your answer to …", and the answer wakes that agent on the step.
_Avoid_: Blocked (a ticket's blockers are set when it's published; `blocked` is only the status its Loft issue shows while a question is open), parked

**Waiting for CI** (ticket):
A ticket in review whose reviewers have all passed, so only its CI is left: its CI on GitHub, its CI run in a project with Loft CI, or both. Loft follows the CI itself and closes the ticket when it is green, or opens a Change round of its own when it fails, after re-running the failed jobs on GitHub once. No agent works on it meanwhile: the Delivery shows it as waiting for CI, not as running or stalled, and as waiting for Loft CI when only its CI run is left.
_Avoid_: Waiting (that is a Dev's `wait_ticket`), pending, CI running

**Base branch**:
A project setting: the branch the next spec branches and standalone ticket branches start from and their PRs merge into. Empty, it's the repo's default branch on GitHub. A Delivery already under way keeps the base its PR has.
_Avoid_: Target branch, trunk

**CI mode**:
How a project's Delivery tickets are checked before they close, one choice on the project's settings with four values: `Loft CI` (the CI recipe runs on this machine for each ticket, and GitHub's CI runs once, on the ready spec PR), `Loft CI and GitHub` (each ticket waits for both), `GitHub per ticket` (each ticket waits for its CI on GitHub, the default without a recipe) and `At the end` (no CI per ticket: tickets close on their reviewers, and GitHub's CI runs once, on the ready spec PR). In `Loft CI` and `At the end`, the Delivery's commits skip GitHub's workflows until the PR is ready. A Delivery keeps the CI mode it started with.
_Avoid_: CI policy, CI level, light CI, GitHub CI with Loft CI (that is only a setting's key)

**Loft CI**:
Loft running a project's checks itself, on the machine it runs on, for a Delivery's tickets, instead of waiting for the repo's CI on GitHub. Turned on by the project's CI mode (`Loft CI` or `Loft CI and GitHub`): off by default without a CI recipe, on for a project that already has one.
_Avoid_: Local CI, native CI, runner, checks (alone)

**CI recipe**:
The commands of a project that the Loft CI runs (`loft-ci.toml`), read from the base branch. A check may list the paths it covers: a ticket's CI run skips it when nothing the whole branch changed is under them. A Delivery whose branch changes it keeps running the base branch's until the user approves that change in Needs you, once per version of the recipe; refused, the base branch's stays and the Dev hears it in the next Change round. When the base branch has none and the repo has workflows, a Delivery's start has its Lead propose the first one, committed on the spec branch: approved in Needs you, it stands in for the base branch's in that Delivery until the PR merges it; refused, or with none that passes, the Delivery goes on with the CI on GitHub and Loft doesn't ask again.
_Avoid_: Workflow (that is a GitHub Actions workflow), pipeline, script

**CI run**:
One execution of a project's CI recipe by the Loft CI, recorded for one exact content of the code rather than for a commit, so the same content is never run twice; one that skipped a check by its paths doesn't count as a full one, and the final Code Review's always runs the whole recipe. A Loft runs as many at once as it has CI slots, at most one per project and never two whose projects share a CI lock; the others are queued, oldest first. One a newer submit of its ticket replaced, whose Delivery paused or ended, or on which the user chose Cancel and run again (offered while one of its commands is slow; the new run is of the same commit), is cancelled with every process it started; the run that replaces it takes its place in the queue, or is the next to start when it was already running. A check that fails for the code is run again once from scratch (the build removed), at most once per content; a run that fails for the machine (a prepare command, a command the machine doesn't have, a timeout) isn't, and stalls its Delivery for the user instead of opening a Change round, except that a timeout beside another CI run is run again once, alone, first. Its logs go 7 days after it ended, its record stays. The Dev and every reviewer read a ticket's CI run (or, in the final review, the PR's last commit's) with `ci_run` instead of running its tests again: a reviewer waits for it and searches its log for the tests it wants, and compiles only to run code it changed itself. Only the Delivery's team reads it.
_Avoid_: Run (alone: that is an agent's), check run (that is GitHub's), job

**CI output**:
The files a CI recipe says one of its commands delivers, such as a built app, that Loft CI copies out of its checkout once that command passes. Reviewers can start the app from the same CI output. A run that skipped the command keeps none. It is Disposable. Loft keeps it for open tickets and the final Code Review, including while that review selects its CI run. It goes when no review needs it, when the Delivery ends and in the Sweep.
_Avoid_: Artifact (that is GitHub Actions'), build output (that is a workspace's)

**CI slot**:
Room for one CI run on the machine Loft runs on. How many there are is a setting of the Loft, not of a project: 1 until the user changes it, with effect at once. Loft measures each CI run and suggests one more or one fewer, and never changes the number itself.
_Avoid_: Worker, runner, concurrency, turn

**CI lock**:
A name for something two CI runs can't use at once, such as a port or a database (`port:5432`), listed in a project's settings: CI runs of two projects that list the same name never run together. None by default; the project's Lead proposes them, and saves them after the user says yes.
_Avoid_: Mutex, resource, lock (alone)

**Flaky CI job**:
A CI job that failed on GitHub Actions and passed when Loft re-ran it, or a CI run's check that failed and passed when Loft ran the CI run again from scratch (recorded as `Loft CI: <name>`, with no link). On a red CI, of a ticket or of the ready PR, Loft re-runs the failed jobs once per commit before any Change round opens; if they pass the Delivery goes on and keeps the job and the link to its failed run, listed in its done summary and its API (`measures.flaky`); if they fail again, the Change round opens with the re-run's log. A failure that isn't an Actions job, a commit already re-run, a Billing block and an Infrastructure failure keep their own rules: an Infrastructure failure is never a Flaky CI job. The re-run's minutes count in the Delivery's Actions minutes.
_Avoid_: Retry, intermittent test, instability

**Infrastructure failure**:
A CI job on GitHub Actions that failed before the project's own steps could give a result: the runner's setup failed (its `Set up job` or `Initialize containers` step, such as a service container whose image couldn't be pulled), or the job ended `cancelled`, `startup_failure` or `stale`, or it left no log. It says nothing about the code: Loft re-runs it once with no Change round, and if it fails again the Delivery stalls for the user. One that passed on the re-run is listed apart in the Delivery's done summary, its Needs you item and its API, never as a Flaky CI job.
_Avoid_: Flaky CI job, runner error, infra flake

**Billing block**:
GitHub refused to start a Delivery's CI jobs because the account's payments failed or its Actions spending limit was reached. Loft stalls the Delivery with a Needs you item linking the billing page, never opens a Change round for it, and reruns the failed jobs when the user resumes.
_Avoid_: CI failure, quota error

**Paused**:
A Delivery the user paused, or that Loft paused because its spec got another **Owner** (their Loft delivers it now) or was left with none (open to the team): Loft stopped the run in flight and sends no more wakes until the user resumes it, or until its PR is merged or closed (Loft then ends it, settled, without waking anyone). A paused one whose spec gets another Owner frees its tickets the same way. One paused for another Owner can't be resumed until the spec is the user's again; Resume then labels its tickets `in-progress` again. One paused because the spec was opened to the team resumes at once: Resume (or Start delivery) makes the user its Owner again, as starting any spec with no Owner does. Unlike a stalled one, it sends no push and adds nothing to Needs you.
_Avoid_: Stopped, cancelled, on hold

**Resume**:
The action that restarts a stalled or paused Delivery, or a ticket that needs the user after too many change rounds: Loft first checks GitHub for what is already done, then wakes only the agent the step still waits on. The user may always resume; the Lead may resume a transient stall, never a paused Delivery or one waiting on the user, and only within the project's limits (ADR 0006).
_Avoid_: Retry, restart

**Reopen** (Delivery):
The action that restarts a done Delivery (ready or settled) to build the tickets published to its spec since: the spec PR goes back to draft and the next ticket starts. Only while the spec PR is not merged or closed; after that, new tickets go in a new spec. Every card that offers a spec's Delivery (the end-of-planning card, the issue card, the spec's page) offers Reopen in the same way.
_Avoid_: Re-open, restart, start again

**Role brief**:
The fixed instructions Loft writes for a role and sends with that role's wake in a Delivery. An agent's standing instructions add to it but can't change how the Delivery works.
_Avoid_: Role prompt, template

**Run**:
One stretch of an agent working, from what woke it (a message, an issue, a schedule) until it replies. The chat shows how long it has been running and, at the end, how long it took.
_Avoid_: Session, turn, job

**Send now**:
Delivering one of the user's queued messages into the agent's run in progress, as Claude Code's Ctrl+Enter does in the terminal, instead of waiting for the run to end. Once sent it can't be cancelled. Loft does it by itself when a goal or Stop hook keeps the run going while it waits for the user; agents' messages and Delivery steps always wait in the queue.
_Avoid_: Interrupt, inject, steer

**Session**:
The conversation an agent carries from run to run until the user clears it; Compact summarises it in place. Every model call in a run resends the whole session, mostly from the prompt cache.
_Avoid_: Conversation, thread

**Memory**:
A fact an agent keeps across sessions: a one-line title and a body. Every session starts with the titles of the agent's memories; the agent reads a body with `recall` when it needs it, and updates a memory instead of saving a near-copy.
_Avoid_: Note, knowledge

**Memory type**:
What kind of fact a memory is: user, feedback, project, reference, episode or procedure. The user's facts and feedback are always relevant; project facts and references age. A memory is the agent's own or, with team scope, shared by every agent in its group.
_Avoid_: Category, tag, kind

**Forget**:
Ending a memory, by the agent (`forget`) or the user (in its Memory tab), when it's wrong or no longer true. Nothing is deleted: the memory leaves the index and recall, keeps its history, and the user can bring it back.
_Avoid_: Delete, remove

**Consolidation**:
Loft keeping an agent's memories tidy without the user: before a session is summarised, a quiet turn asks the agent to save what's worth keeping, and in its off hours, about once a day when its memory changed, a dream merges near-duplicates, supersedes contradicted facts and makes relative dates absolute, and, once every pull request a memory names has merged or closed, ends it if it records only their status, or rewrites it without the status (Loft picks the memories, the dream's model makes the call). Its only trace is each memory's history.
_Avoid_: Cleanup, compaction (that is the session's), pruning

**Agent export**:
Saving an agent's definition (name, role, instructions, personality, model, schedule and sticker) to a `.loft-agent.json` file, from its settings, to import into another Loft from the New agent dialog. It never carries memories, chat, files, projects, group or permissions; an imported Lead comes in as Custom.
_Avoid_: Backup, clone, copy agent

**Org** (hosted only):
The people who share one hosted Loft machine. Each **member** has their own system user, Loft and coding agent login on it; owners also manage members and billing in the control plane.
_Avoid_: Team (that is a group's agents), workspace, company

**Shared agent** (hosted only):
An agent a member shared with their org. Every member's Loft has a copy, with its own chat and session, and all copies share its memories and its `team/` files. Whoever shared it, and the org's owners, change its setup. It shows an org badge on its sticker.
_Avoid_: Team agent, public agent, global agent

**Hand-off** (hosted only):
A shared agent's copy asking the same agent's copy in a colleague's Loft to do something only that colleague's system user can (their keys, logins, files). A short Sonnet call on the colleague's login rates it low, medium or high risk; it runs at once when within the risk the colleague allows (low by default), and otherwise waits for them in Needs you. The colleague's copy answers with `hand_off_reply`.
_Avoid_: Delegation, remote run, agent message (that is within one Loft)

**Unread reply**:
The end of a run the user started (by a message or a schedule) that the user hasn't seen yet in that agent's chat. Runs started only by other agents never leave one.
_Avoid_: Notification, new message, unread message

**Agent process**:
A process started by one of an agent's runs, including servers it left running in the background. Each run starts in its own process session, so Loft knows which agent owns which process. An agent may stop its own processes freely; stopping any other process needs the user's approval.
_Avoid_: Agent job, child process

**Checkout guard**:
The part of Loft's Bash hook (`loft kill-guard`) that asks the user before an agent's command changes one of the user's own project checkouts: a git write or a build in a folder outside the agent's workspace. It follows a literal `cd`, `pushd` and `popd` and the folder options git and the build tools take, and asks when it can't tell the folder. A program kept in a variable (`$T commit`) is read as the command the same line set it to; when Loft can't tell, the hook refuses it in the agent's workspace, telling the agent to write the program literally, and asks the user anywhere else. It catches honest mistakes, not an agent set on evading it.
_Avoid_: Kill guard (that is the hook's check on kills), repo lock

**Port range**:
The fixed set of local ports Loft gives one agent for its dev servers, the same across runs. An agent serves only on ports in its own range, so agents never collide.
_Avoid_: Port pool, port block

**Agent device**:
The iOS Simulator device Loft creates for one agent the first time it needs one, named after the agent. The agent installs and runs apps only on its own device; the user picks which agent's device to watch. Loft shuts a booted one down after the idle timeout with no run. Its data is Disposable: when a Delivery ends (done, or its PR merged or closed) Loft shuts down and erases (`simctl erase`) the device of each agent of its team, at once, or as the run of one still running ends, but never while the agent is on the team of another Delivery under way; the daily Sweep erases one unused for Settings → Disk's clone days. An erase keeps the device and its UDID, and Loft notes when it erased it: a device isn't erased again until it has been used since. Clean lists it under its agent, with its size, and deleting its row erases it too. Each shutdown and erase is a line of the clean log.
_Avoid_: Booted device, shared simulator

**Sticker**:
An agent's face: a small vector drawing, stored on the agent, that Loft shows wherever the agent appears. The agent draws it itself, from its role, its instructions and its project. Projects have no sticker.
_Avoid_: Avatar (kept only in API names), icon, picture

**Subagent**:
A short-lived Claude Code worker an agent starts inside a run for a side job (a search, a self-contained task). It ends with the run at the latest and never talks to the user.
_Avoid_: Sub-agent, child agent, worker

**Agent message**:
A message one agent sends another through Loft, as opposed to a message from the user. It says whether the recipient must act on it (needs action) or only needs to know (FYI), and it follows the messaging rules Loft gives every agent.
_Avoid_: Ping, DM, hand-off

**Component**:
A kind of content Loft draws in an agent's reply in the chat, filled with the agent's data: a pull request list, an issue card, a table, a checklist, an image, highlighted code, or the agent's own HTML in a sealed frame. Loft keeps the list, shows it in Settings → Components, and every component also has a plain-text version.
_Avoid_: Card, Block, Widget

**show**:
The tool an agent calls to place a component in its reply.
_Avoid_: render, display

**Mention**:
An `@` reference in a message: `@name` points at an agent, `@path` at a file or folder, read relative to the agent's project folder. As the user types after `@`, Loft suggests matching agents and files.
_Avoid_: Tag, reference

**Draft**:
A message typed in an agent's composer or a grill answer but not sent yet, with its pasted images and attached issue. Each agent keeps its own until it is sent or the agent's context is cleared.
_Avoid_: Unsent message, pending message

**Issue**:
A work item in Loft's list. It belongs to exactly one project; lists filter issues by group, but an issue never belongs to a group. An issue is either a GitHub issue or a Loft issue.
_Avoid_: Task (kept only in old API names), job, card

**GitHub issue**:
An issue mirrored two-way with its project's repo on GitHub: title, description, labels, owner and open or closed.
_Avoid_: Remote issue, synced task

**Loft issue**:
An issue that lives only in Loft, because its project has no repo yet or it isn't published; it can be published to GitHub later.
_Avoid_: Local task, draft issue

## Planning

**Planning**:
The flow that takes an idea to agent-ready tickets: grill, spec, tickets.
_Avoid_: Grill mode (grilling is one step of it)

**Interview**:
A grill as Loft shows it: an agent asking the user questions in rounds, inside the chat, until it ends with a summary. The user starts it with `/grill`; while one is open, the agent waits for the round's answers.
_Avoid_: Grill (in the UI), questionnaire, survey

**Round**:
The set of questions an agent asks at once during a grill: every question whose prerequisites are settled. The user answers them all, then sends the round.
_Avoid_: Batch, queue

**Recommendation**:
The agent's proposed answer to a question in a round, which the user can accept as-is.
_Avoid_: Default, suggestion

**Round note**:
Free text the user sends with a round, for ideas or questions the round doesn't cover. The agent turns it into questions in the next round.
_Avoid_: Extra answer, comment (that is a question's discuss answer)

**UI grill**:
A grill on screens: flows, states and copy, decided with the user over mockup previews. The user starts it from the end of the Lead's planning when a ticket is marked UI, or with `/grill-ui` in any chat, about a spec or ticket not yet being built (`/grill-ui #N`) or a free topic. The team's Designer runs it when there is one (a `/grill-ui` typed elsewhere starts in the Designer's chat); with no Designer, the agent it was typed to runs it. It ends with a UI section, in text, on the spec and its UI tickets (on that ticket alone for `/grill-ui #N` on a ticket; for a free topic, on a standalone UI ticket it publishes), and the spec mockups. While it runs, that spec's or ticket's Start delivery waits: the user can stop it from the chat it runs in, even before its first round.
_Avoid_: Design grill, design review, UI round

**UI ticket**:
A ticket the Lead marks as touching the UI when it publishes it (the `ui` label). Only UI tickets get the UI grill's UI section and the Designer's review. Being a UI ticket doesn't make it wait for the design: only Needs design does.
_Avoid_: Frontend ticket, design ticket

**Needs design**:
A UI ticket's mark that it waits for the user's design approval in a UI grill before the Delivery builds it, when the project's LoftFlow has its Design step on. The Lead proposes it per ticket and the user confirms it in the breakdown round. Once its Delivery started, a ticket waiting for it shows in Needs you, with UI grill and Skip design. A UI ticket without it is built and reviewed against DESIGN.md and the existing screens, with no mockups.
_Avoid_: Design ticket, design required

**Skip design**:
The user's decision that a ticket which Needs design is built without one: from the Skip design button beside UI grill wherever the wait shows, or by ending its UI grill with "no design". The ticket starts at once, its thread records who skipped and when, and it stays a UI ticket. Only before the ticket is being built, and only the user.
_Avoid_: Waive, bypass, cancel the design

**Spec mockups**:
The final mockups of a spec's UI grill, kept by Loft in a temporary folder per spec (per standalone UI ticket, for a UI grill on a free topic), never in the repo. The Dev and reviewers get their paths in the brief, and Loft deletes them when the spec or ticket ends (its PR merged or its Delivery closed).
_Avoid_: Design history, design files, assets

**DESIGN.md**:
A project's design system, in its repo: the design tokens (the named values of its look, like a colour or a corner radius) and the rules for using them, in one file for every surface. The Designer writes it in a UI grill (extracted from the existing UI, or, in a project with no UI yet, from the visual direction the user picks among 2 or 3), only a decision of the user changes it, and UI tickets are built and reviewed against it: the code follows it. A project can turn it off in its Project settings: the Designer then doesn't create, propose or change it, and a file already in the repo is still read.
_Avoid_: Style guide, design doc, tokens file

**Spec**:
An issue labelled `spec` that describes a feature from the user's perspective, written from a grill: on GitHub, or a Loft issue when the project has no GitHub repo.
_Avoid_: PRD, plan, design doc

**Ticket**:
An issue under a spec, labelled `ready-for-agent`: one tracer-bullet slice of the spec, with blocking links to the tickets it waits on. On GitHub (native sub-issue and blocking links), or a Loft issue under the spec when the project has no GitHub repo.
_Avoid_: Task, story, sub-task

**Standalone ticket**:
A ticket with no spec, labelled `ready-for-agent`. Its Delivery builds it on its own branch, `ticket/<N>-<slug>`, and its own PR, and it closes when that PR merges. Once its Delivery starts it moves through the board's stages like a spec.
_Avoid_: Loose issue, orphan ticket, single ticket

**Follow-up**:
An issue labelled `follow-up`: the report of a problem found while working on something else, which that work didn't cause (an older bug, a weakness in code the ticket didn't touch). It is a kind of issue, like a spec or a ticket, but it is never built as it is: no agent takes it and no Delivery builds it. Loft creates it from what an agent hands in (a reviewer with its verdict, the Dev with its submit, any agent on a check-in), with a severity (low, medium or high), who found it and on which ticket; agents never open an issue for one themselves. An agent that meets an open one again marks it seen again instead of handing in another, and one that notices it no longer happens tells Loft, which closes it. Medium and high ones show in Needs you at once; low ones in the Issues list and in the Delivery's done summary. Only the user decides what happens to it: Start delivery (the Lead checks it still happens and rewrites it as a standalone ticket: the same issue changes kind, and its Delivery starts), Fix in this Delivery (it becomes one more ticket of a spec whose PR isn't merged) or Dismiss. It lives only in Loft until then, whatever the project's publish setting. A problem in the code the ticket brought is never a Follow-up, however small: it is a change to ask for. A test that was already broken or flaky, when fixing it changes only test or docs files, is fixed on the spot by a reviewer whose agent can fix those, and isn't a Follow-up either.
_Avoid_: Finding, tech debt, out-of-scope issue, pendência

**Spec branch**:
The one branch a spec is built on, `spec/<N>-<slug>`, which Loft creates when it publishes the spec on GitHub: from the grill's docs commits when there are any, otherwise from the base branch. Every ticket of the spec is one or more commits on it.
_Avoid_: Feature branch, shared branch

**Spec PR**:
The one pull request from a spec branch to the base branch, opened as a draft with `Closes #<spec>` when the spec is published. It stays a draft until its Delivery finishes the tickets and marks it ready, whatever it changes and whatever labels it has. The spec ships when it merges.
_Avoid_: Feature PR, epic PR

**Owner**:
The GitHub user an issue is assigned to, shown with their GitHub profile picture. Always a person, never an agent: agents act on GitHub as the user who runs Loft. A spec's Owner is the person whose Loft delivers it: handing a spec to someone else on the team is changing its Owner. A spec with no Owner is open: whoever starts its Delivery becomes its Owner. In another Loft, Take over makes that Loft's user the Owner (ADR 0008).
_Avoid_: Assignee (GitHub's field name; the concept is ownership), claimer

## Autonomy

**Heartbeat**:
An agent's regular check, every interval set in its Autonomy tab, outside its quiet hours. A check runs the agent's probes and wakes the model only when one changed; an agent with no probes wakes every check unless it set its own wake.
_Avoid_: Cron, poll, ping

**Probe**:
A shell command an agent adds (`add_probe`) for its heartbeat to run with no model, like `gh pr list`. Loft keeps a fingerprint of its output and wakes the agent only when it changes. Each new command runs once the user allows it, always in the agent's workspace; the user can turn a probe off, and it stays off.
_Avoid_: Watcher, check, trigger

**Wake**:
A time an agent sets to be woken (`schedule_wake`), optionally watching a command so it wakes early when the command's output changes. Wakes are kept within limits from now and are refused while the heartbeat is off; the user can turn one off and back on.
_Avoid_: Alarm, reminder, timer

**Quiet ack**:
An agent ending a wake with nothing to do (`heartbeat_ok`, or a final reply of exactly `HEARTBEAT_OK`): the run leaves no Unread reply and no push, and its note goes only to the heartbeat log, shown as "Nothing to do".
_Avoid_: Silent reply, no-op, quiet hours (those are when the heartbeat doesn't check)

## Workspaces and disk

**Workspace**:
An agent's private folder, outside the user's projects, where it keeps its own clone of each project, its `notes/`, `scratch/` and chat uploads. Only that agent works in it.
_Avoid_: Sandbox, storage, folder (alone)

**Build output**:
Folders in a workspace that a build or an install can recreate: dependencies (`node_modules`, `.venv`), compiled output (`target`, `.cargo-build`, `build`) and build caches. Loft may delete it; nothing else in a workspace is treated as rebuildable.
_Avoid_: Junk, temp files

**Build cache**:
The part of build output that only speeds up the next build of the same tree, such as Rust's `incremental` or Next.js's `.next/cache`. Deleting it costs only a slower next build, so reviewers don't keep it between tickets.
_Avoid_: Incremental (alone), temp build

**Disposable**:
Something on disk that holds no work and can be made again: a `scratch/` entry, build output, the data of an agent's Simulator device, Loft CI's checkout, a CI run's CI output. What is Disposable is decided by where it is, never by looking inside it, so Loft deletes it without a Check. Clones and worktrees are an agent's work and never Disposable; `notes/` and chat uploads are kept.
_Avoid_: Throwaway, temp, junk

**Sweep**:
Loft's automatic cleanup of what it keeps on disk: it deletes what is Disposable once its time is up (a ticket or a Delivery ended, or it sat untouched for the days in Settings → Disk), and idle clones the Check says are safe, under fixed rules; once a day it also cleans up git in the clones (`git gc`), losing nothing a branch, tag, stash or reflog reaches, and deletes the agents' session transcripts untouched for Settings → Disk's days, never an agent's current session. It never touches an agent that is in a run, nor another Loft's data, whatever its age.
_Avoid_: Garbage collection, auto-clean

**Clean**:
The page where the user sees everything Loft keeps on disk, inside and outside the workspaces, with its size, and deletes what they tick. A lock there says what deleting the item would lose and protects against accidents, not against the user: Delete anyway, after a confirmation that lists what would be lost, overrides every lock the Check sets; an agent in a run has no override. Clean of all agents also lists the data folders of the other Lofts on this machine (test Lofts, sometimes another real one), as Loft's, never ticked and never picked by Select all, with a warning that one may still be in use and hold work; deleting one asks first. One whose Loft is running (it holds a lock on `loft.lock` in its folder for its whole life) is locked and never deleted. This Loft's own data folder and the embedding models are never listed.
_Avoid_: Cleanup page, disk manager

**Check**:
Loft's read-only git check of a clone or worktree: it is safe to delete only when nothing in it (uncommitted, unpushed or stashed work, tags) exists outside GitHub or another remote. A worktree's Check looks only at what deleting the worktree would lose: its uncommitted, untracked and ignored files (not build output), and a detached HEAD's commits no ref of the clone holds. Branches, tags and the stash live in the clone, whose Check answers for them, the worktree's own branch included. A worktree whose clone isn't at the top of the same workspace, or can't be read, gets the whole Check.
_Avoid_: Git scan, lock check

**Disk writes**:
How much the machine's disk had written in the last 24 hours, counted for the whole disk, whatever program wrote it, with the share of Loft, its agents and each project's Loft CI shown apart and the rest as not attributed. Loft never holds work because of it: it only warns in Needs you, by the SSD wear's projection where it can read the drive, and elsewhere when a day's total passes the user's line. A dismissed warning comes back on the next day over the line.
_Avoid_: Disk usage (that is space taken), I/O, write load

**SSD wear**:
What the drive itself reports about its life: the percentage of its rated endurance used and the total written since it was new. Loft reads it from the drive (on macOS for now), shows it in Settings → Disk with the years the drive would last at the last 7 days' rate of Disk writes, and warns in Needs you when that falls under 5 years.
_Avoid_: Disk health, SMART status (alone)

**Test Loft**:
A second Loft an agent starts from its clone with `scripts/test-loft.sh` to try a change: its own folder, port, fake GitHub, fake Claude and sample projects, isolated from the user's Loft. `down` stops only what `up` started in that folder.
_Avoid_: Test instance, dev Loft, sandbox Loft

## Platforms

**Mac-only feature**:
A part of Loft that exists only when Loft runs on a Mac: the Simulator, Mac access, opening Terminal to log in, and Herdr setup. Elsewhere (Linux, Windows) the backend doesn't offer it and the web app hides it instead of showing an error.
_Avoid_: Mac feature, native feature

## Usage and spend

**Usage week**:
The 7-day window of the Claude account's plan usage, ending at its weekly reset (the "week" meter in the navbar). When Loft can't read the plan usage, it stands in with the last 7 days and says so.
_Avoid_: Billing week, 7 days, week

**All-time spend**:
The runs and estimated cost of every agent run since Loft started counting, kept as a stored running total: it never goes down, even when an agent is deleted or its history is cleared.
_Avoid_: Total cost, lifetime cost

**Billing account**:
The GitHub org or personal account that pays for a repo's GitHub Actions: every private repo it owns draws from the same Included usage.
_Avoid_: Owner (that's who an issue is assigned to), org, account

**Included usage**:
The GitHub Actions usage a Billing account's plan covers each month, a dollar amount Loft shows as Linux minutes (Free US$12 = 2,000 minutes, Team or Pro US$18 = 3,000), resetting at 00:00 UTC on the 1st. Loft reads the plan when the token may, otherwise uses the plan the user picked, and until then presumes Free.
_Avoid_: Quota, free minutes, limit

## Push

**Push relay**:
A hosted service that holds Loft's Apple push key and forwards a Loft install's pushes to Apple, so installs run by other people never hold the key. It only forwards: which alerts a phone wants, quiet hours and rate limits stay in the install.
_Avoid_: Push server, push proxy, gateway

**Relay key**:
The secret an install uses to push through the push relay. The user gets it by signing in to the push portal with Apple; it belongs to that Apple ID and can be revoked there. There are no anonymous keys: without one, the install does not push through the relay.
_Avoid_: Relay token, account, login

**Push portal**:
A small web page on the relay's Vercel project, at the relay's own address, where a user signs in with Apple to create, name and revoke relay keys. It stores only Apple's user id and hashed keys.
_Avoid_: Dashboard, account page

## Threads

**Thread**:
A Loft issue's entries, oldest first: comments, notes and status entries.
_Avoid_: Timeline, history, log

**Comment**:
A thread entry someone wrote: the user, an agent, or someone on GitHub. On an issue that mirrors a GitHub issue, a Loft comment goes to GitHub only after the user approves it; GitHub's comments arrive in the thread.
_Avoid_: Reply, message

**Note**:
An agent's progress update on a Loft issue, written as it works. It stays in Loft.
_Avoid_: Comment, log entry

**Status entry**:
A thread entry Loft writes when something changes: created, started, done, reassigned, closed on GitHub. It stays in Loft.
_Avoid_: Event, activity
