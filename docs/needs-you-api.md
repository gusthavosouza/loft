# "Needs you" API (v1)

Everything waiting on the user, from all agents, for the apps' inbox and badge. The server only gathers
and orders it: by fixed urgency, then newest first. Ranking and summarising with a model (the phone's
on-device model, iOS P-2) happen on the client.

Feature flag: `needs_you` in `GET /api/info` → `features`.

## `GET /api/needs-you`

```jsonc
{
  "version": 1,
  "count": 7,             // all items
  "urgent": 4,            // items with urgency >= 2
  "new": 2,               // badge: items the user hasn't seen (on any client)
  "new_urgent": 1,        // of those, urgency >= 2
  "generated_at": "2026-10-23T14:37:36Z",
  "items": [ Item, … ]    // most urgent first, then newest first
}
```

### Item

| Field | Type | Notes |
|---|---|---|
| `id` | string | Stable while the situation is the same; **a new id when it changes** (new status, new commit, new question). Format `<type-ish>:<…>`; treat as opaque. |
| `type` | string | One of the types below. Unknown types: show them generically (title, reason, open). |
| `urgency` | 0–3 | 3 blocks an agent now · 2 waiting for your answer · 1 worth a look · 0 to review |
| `agent` | `{id, name}` \| null | |
| `task_id` | string \| null | |
| `title` | string | ≤ 120 chars, one line |
| `reason` | string | ≤ 160 chars, one plain line: why it's here |
| `text` | string | ≤ 2000 chars, the full text (may contain markdown characters and newlines) |
| `created_at` | RFC 3339 | When it started waiting |
| `age_seconds` | int | At `generated_at` |
| `links` | `[{label, url?, path?}]` | Kept apart from the text. `url`: external (GitHub); `path`: a Loft web path (`/tasks/<id>`) |
| `actions` | `[Action]` | What the user can do, in display order |
| `project` | string \| null | Grouping key: the GitHub repo's name for PR items (`pos`), else the issue's or agent's project |
| `repo` | string \| null | PR items: the GitHub slug (`acme/shop`), the same as `pr.repo` |
| `seen` | bool | The user has seen it, on any client (`POST /api/needs-you/seen`). Seen items stay listed, less prominent; a changed item has a new id, so it's unseen again, and an item that leaves the list and comes back (an issue blocked again) is unseen again too |
| `pr` | object \| null | PR items only: `{repo: "owner/name", project, number, title, url, author, draft: false, checks: "passing"\|"none", checks_green: true, review_requested}` |
| `loftflow` | object \| null | `loftflow` items only: `{id, project, now: {steps}, proposed: {steps}, stale, roles, lead_avatar}`, plus `group` and `projects` (how many projects follow it) on a group's proposal, whose `project` is empty, and `follows` (the group's name, else null) on a project's: the project follows that group's flow, and approving gives it its own. `now` is the project's (or group's) LoftFlow as it is now; `stale` is true when the user changed it after the Lead proposed. Steps and `roles` as `GET /api/projects/loftflow` returns them |
| `command` | string \| null | `permission` items for a shell command (`Bash`, `Probe`): the exact command, alone. Show it as the command; the agent's own words never belong in it |
| `description` | string \| null | With `command`, for `Bash`: the agent's description of it, shown apart from the command. Null for `Probe` (its `reason` says what it is) |
| `severity` | `"high"` \| `"medium"` \| null | `follow_up` items only: the Follow-up's severity. Show it as a word (High, Medium), never as a colour alone |
| `diff` | object \| null | `ci_recipe` items only: `{file, text}`, the recipe's file (`loft-ci.toml`) and the diff from the base branch's recipe to the branch's: every line of both, each starting with ` `, `-` or `+`, no header. Never clipped: show it whole, since Approve makes exactly that count |

**All text is plain text.** Never render it as HTML. Anything that looks like a credential (known token
prefixes, JWTs, `Bearer …`, `password=…`, `token: …`) is replaced with `[redacted]` before it's sent.

### Types

| `type` | urgency | When | Actions |
|---|---|---|---|
| `permission` | 3 | A permission prompt is pending | approve, approve_always, deny, open |
| `task_approval` | 3 | Issue in `waiting_approval` | answer, open, dismiss |
| `task_blocked` | 2 | Issue `blocked` (reason = its error). A Follow-up whose Lead asks the user something after Start delivery reads "<Lead> asks: <question>" instead, and its answer goes back to the Lead. So does a question from an agent on a Delivery's step (the Dev, a reviewer): one item per question (`id` starts with `asks:`), with the asker in `agent`, the question in `text` and "<agent> asks you something" in the push. Its answer wakes that agent on the step | resume (when a Delivery ticket or final review blocked it after too many Change rounds), answer, open, dismiss |
| `question` | 2 | An idle agent's last reply ends with a question and you haven't written since (last 7 days). Like an Unread reply, only a reply in a run you started (your message, a schedule or Run now) counts, not one in a run another agent started; and only your own message answers it, not another agent's | answer, open, dismiss |
| `grill_round` | 2 (1 if paused) | An interview round waits for your answers: one item per round, its questions in `text` | open |
| `stuck` | 2 | A run waits on background work, or has had no output, for ≥ 10 min. The reason ends "Restart keeps queued messages." | restart, open, dismiss |
| `delivery_stalled` | 2 | A Delivery is stalled: the run Loft woke for its step failed, ended without its call, or was lost to a restart (reason says which, and the step it stopped at). One item per stall. When that run's last reply ended with a question, the item names the agent (`agent`), `reason` is "<agent> asks: <question>", `text` holds the stall and the whole reply, and the push body says "<agent> asks you something". The team's Lead gets an FYI with the tickets and why | resume, answer + open (the agent's chat, when it asked something), open (the spec's or standalone ticket's issue), dismiss |
| `delivery_design` | 2 | A started Delivery (running or paused) has a ticket waiting for the design (the LoftFlow's Design step) and for nothing else. One item a ticket, one id for the whole wait (`design:<repo>:<spec>:<ticket>`), titled "Waits for your design: <ticket title>", reason "#971 waits for your design approval. Its Delivery builds it once you approve the mockups in a UI grill, or skip the design."; `agent` is the Designer. What the user can do changes **in place, with the same id**: UI grill on the Designer, then, once the UI grill runs, its chat to open instead, or, when the team has no Designer, asking the setup agent for one. So a seen item stays seen and is pushed once; the `needs_you` event is sent on such a change too, with the same `ids`: refetch on every event while one shows. Not dismissible: it goes when the design is approved or skipped, or the ticket starts. Pushed under the `delivery_stalled` kind with the same title | ui_grill (`POST /api/agents/<designer>/ui-grill` `{topic: "#<spec>"}`; on GitHub only, until its UI grill starts) or team_setup ("Ask <setup agent> for a Designer": `POST /api/agents/<setup agent>/messages` with the setup message, when the team has no Designer), skip ("Skip design": `POST /api/deliveries/skip-design` `{repo, spec, ticket}`), open (the ticket's issue), open ("Open <Designer>'s chat", while its UI grill runs) |
| `delivery_checks` | 1 | A Delivery in work (running, stalled, paused, waiting for the user, or in its final review or fixes) started with reviewer roles of its LoftFlow that nobody on its team has: a check step's role (one limited to a label only when a ticket carries it) or the Code reviewer of the final Code Review. Those checks are skipped; the Delivery goes on. The Design step isn't one: `delivery_design` covers it. Recorded once, at Start: one item a Delivery (`checks:<repo>:<spec>`), titled "Checks skipped: <spec title>", reason "No Security or Code reviewer on the team: the LoftFlow skips their checks. The Delivery goes on without them.", `text` saying what to do. As roles get agents, the reason names the ones left **in place, with the same id** (the `needs_you` event is sent too); it goes when every one has an agent or the Delivery ends. Pushed under the `delivery_stalled` kind | check_setup ("Ask <setup agent> for a Security and a Code reviewer": `POST /api/agents/<setup agent>/messages` with the setup message), open (the spec's issue), dismiss (hides it for the whole Delivery) |
| `ci_recipe` | 2 | A Delivery in work whose branch changes the CI recipe (`loft-ci.toml`) its base branch has: one item a version of the branch's recipe (`ci_recipe:<repo>:<spec>:<version>`), from the submit that brought it until the user decides. Titled "Approve the CI recipe change: spec #412 Offline sync" (the push uses the same title), reason "The spec branch changes the CI recipe. Until you approve it, CI runs keep using the version on main." with the real base branch; the change is in `diff`. A newer version after a decision is a new item. A change Loft can't ask about (the branch removes the recipe, it isn't valid, or it has something the card would hide) is never an item: Loft refuses it. No Done. Pushed under the `delivery_stalled` kind | approve_recipe (Approve: `POST /api/deliveries/ci-recipe` with `{repo, spec, version, approve: true}`), refuse_recipe (Refuse: the same with `approve: false`), open (Open pull request: the spec PR). Refused (400, with why) for a change already decided or a Delivery that ended |
| `delivery_done` | 1 | Loft marked a Delivery's spec PR (or standalone ticket's PR) ready, or set a plan kept in Loft to ready to Merge, whatever GitHub says of its checks or conflicts. Until the PR merges or closes, or the plan is merged. One item per Delivery. Its `reason` ends with what the Delivery measured (its time from Start, its Change rounds and its GitHub Actions minutes), then, when agents handed in Follow-ups during it, how many of each severity ("Left 3 Follow-ups: 1 high, 1 medium, 1 low.", only the severities there are; past the 160 characters when needed). Its `text` has them in full: the Change rounds by who asked, the Actions weights, the CI jobs that passed only on Loft's re-run (flaky), those that failed for GitHub's infrastructure and passed on Loft's re-run ("Infrastructure failures (re-run by Loft): …"), and "Follow-ups it left (3):" with one line each, highest first ("- High: <title> (QA on #41)"). A Delivery with no Follow-up has neither | open (the spec's or standalone ticket's issue), Open pull request or merge (a plan kept in Loft), dismiss |
| `task_failed` | 1 | Issue `failed` | answer, retry (reopen and send), open, dismiss |
| `follow_up` | 2 | An open Follow-up, medium or high, from the moment it's handed in (`follow_up:<issue id>`). `title` is the Follow-up's, `agent` who found it, `severity` its severity, and `reason` where it was found then the first sentence of its What's wrong: "Found on #416 of spec Offline sync. …", "Found on #416." (a standalone ticket's Delivery), "Found in the final review of spec …" or "Found during a check-in.". No Done: it goes when the Follow-up turns low, is dismissed, closes or becomes a ticket, and once Start delivery or Fix in this Delivery hands it to the Lead. A severity change between medium and high changes it **in place, with the same id**. A low Follow-up is never an item. Pushed under the `task_approval` kind | start_follow_up (Start delivery: `POST /api/issues/<id>/start-delivery`, one press, no confirmation: the project's Lead checks it still happens and rewrites it as a Standalone ticket, whose Delivery then starts; pressed again it wakes nobody), fix_follow_up (Fix in this Delivery, only while a spec of the project has its PR open: `POST /api/issues/<id>/fix-in-delivery` with `{repo, spec}`; ask which spec first, from `GET /api/issues/<id>/fix-choices` (`choices`: each spec's `repo`, `spec`, `title`, `pr`, `line`, `found_it`, `reopens`, the one that found it first); `body` names that first one. The project's Lead checks it still happens and adds it as one more ticket of that spec: a running Delivery builds it, a done one reopens. Refused (409) once the spec PR is merged or closed), dismiss_follow_up (Dismiss: `POST /api/issues/<id>/dismiss` with `{reason}`; ask why first, it's optional), open (the Follow-up's issue) |
| `pr_ready` | 1 | Open, not a draft, mergeable, checks green. PRs agents opened here, plus the user's own ready PRs on GitHub in known repos | merge (tracked PRs) or open (GitHub), dismiss |
| `pr_workflows` | 2 | An open PR agents opened here (a Delivery's spec PR too) that changed `.github/workflows/` or `.github/actions/`: on a branch of the repo those run with its secrets as soon as they're pushed, so its CI may already have run. One item per workflow change (`pr_workflows:<pr id>:<workflows_key>`, a hash of the PR's changed workflow and action files): a head that reverts the change keeps the key, so a dismissed item stays dismissed; a new workflow change gets a new key and comes back. Pushed under the `delivery_stalled` kind | open (the PR's files on GitHub), dismiss |
| `pr_review` | 1 | Someone else's open, non-draft PR with green checks, in a known repo, where the user's review is requested | open (GitHub), dismiss |
| `backup_failed` | 1 | The last backup of Loft's database failed and the last good one is more than 2 days old (or there is none). One item until a good backup; not pushed | retry (Back up now: `POST /api/backups`), open (Settings → Backups, when the Mac has a tailnet name), dismiss |
| `push_off` | 1 | A phone is registered but push is off (no APNs key, no relay key): every alert is dropped. One item per off period, aged from when it began: a Dismiss lasts until push is back on and off again (or Loft restarts) | open (Settings → Push, when the Mac has a tailnet name; `links` has the `/settings#push` path), dismiss |
| `actions_quota` | 1 | A Billing account's (org or account) with a private repo: its GitHub Actions minutes this month reached 70%, 90% or 100% of the Included usage of its plan (read from GitHub when the token may, else picked in Settings → Accounts, else Free): one item a line a month (`actions_quota:<account>:<YYYY-MM>:<line>`), a higher line taking the lower one's place; it goes if the minutes fall back under the line (a bigger plan). Titled "<account> used <n>% of its GitHub Actions Included usage", at 100% "<account> used up its GitHub Actions Included usage", with whether the CI stops or GitHub charges up to the org's Actions budget when Loft may read it. When the minutes or the plan are an estimate, `text` ends with the command that lets Loft read the real ones (`gh auth refresh -s admin:org,read:user`). `links`: "Billing on GitHub" (the Billing account's billing page) and the `/settings/accounts#github` path. Pushed under the `delivery_stalled` kind | open "Open billing" (the Billing account's billing page on GitHub), open (Settings → Accounts, when the Mac has a tailnet name), dismiss |
| `ssd_wear` | 1 | Where Loft reads the drive's own health record (a Mac's internal SSD): at the rate of Disk writes of the last 7 days (fewer in a new history, at least one), the drive has under 5 years of its rated life left. One item a day (`ssd_wear:<YYYY-MM-DD>`), so a dismissed one shows again the next day it still holds; once shown it stays until that day ends, also if the projection goes back to 5 years or more, and the next day it shows only if the projection is under 5 years. Titled "At this rate the SSD would last 4.2 years" ("more than 4.2 years" while the drive's gauge says 0%, "The SSD is past its rated life" once it's used up), with the rate, the percentage used and the total written since new as the reason. There it replaces `disk_writes` (`disk_writes:<YYYY-MM-DD>`), the item for a day whose total passes Settings → Disk's line in GB, which shows only where the record can't be read. Loft holds no work for either | open "Open SSD wear" (Settings → Disk), dismiss |
| `workspaces_not_moved` | 1 | On start, the agents' workspaces couldn't move out of Loft's checkout (ADR 0005): `text` says why. Loft keeps using the old folder. Stays until a start moves them; not dismissible | none |
| `loftflow` | 2 | The project's Lead proposed a LoftFlow change (`propose_loftflow`), or a Lead proposed one for its own group (then `project` is null and `loftflow.group` names it): `title` is its title, `reason` and `text` its reason, `loftflow` the flow now and the proposed one. One per project or group, a newer proposal taking the older one's place. Nothing changes until Approve. Not dismissible. What's approved is the step list, so the item hands out no approve or deny: only the web card, which draws Now and Proposed, decides, with `POST /api/projects/loftflow/proposals/<loftflow.id>` `{decision: "approve" \| "reject"}` (approve saves it, logged as the Lead's with its reason) | open "Review in Loft" (the web Needs you) |
| `task_done` | 0 | An issue **you** created finished in the last 48 h | answer (follow up = reopen and send), open, dismiss |

### Action

```jsonc
// An HTTP action: send `body` as JSON to `path` with `method`.
{ "kind": "approve", "label": "Allow once", "method": "POST", "path": "/api/permissions/p1", "body": { "decision": "allow_once" } }

// "answer" / "retry" carry a body with an empty "text": put the user's words there before sending.
{ "kind": "answer", "label": "Reply", "method": "POST", "path": "/api/agents/<id>/messages", "body": { "text": "" } }
{ "kind": "answer", "label": "Answer", "method": "POST", "path": "/api/agents/<id>/messages",
  "body": { "text": "", "meta": { "grill": { "role": "answer", "session_id": "…", "question_id": "…" } } } }
{ "kind": "answer", "label": "Reply on the issue", "method": "POST", "path": "/api/tasks/<id>/comments", "body": { "text": "", "send": true } }
// On a question from an agent on a Delivery's step, `question` (the item's id) says which one it answers. Once that question
// was answered or its step moved on, the reply is refused with 409 and nothing is sent: show the error and keep the text.
{ "kind": "answer", "label": "Reply", "method": "POST", "path": "/api/tasks/<id>/comments",
  "body": { "text": "", "send": true, "github": false, "agent_id": "<agent>", "question": "asks:…" } }
// The reply goes to the issue's agent and hands the turn back: blocked or waiting_approval moves to in_progress,
// failed runs again with the reply. The item clears at once. When the item has no `agent`, ask which agent to
// send it to and add `"agent_id"` (the agent takes the issue); without one the reply is kept as a private note and
// the response's `delivered_to` is null, so say so (and dismiss the item if the user wants it gone).

// Navigation, no request: `target` is { screen: "chat", agent_id } | { screen: "task", task_id } | { url }.
{ "kind": "open", "label": "Open chat", "target": { "screen": "chat", "agent_id": "…" } }
```

`kind` values: `approve`, `approve_always`, `deny`, `answer`, `retry`, `skip`, `merge`, `restart`, `resume`, `ui_grill`, `team_setup`, `check_setup`, `open`, `dismiss`.
`ui_grill` (on `delivery_design`) starts the Designer's UI grill on the Delivery's spec, as the cards' UI grill does: show "Starting…" while it waits. An answer with `"busy": true` started nothing: the Designer is in another grill, so say so and leave the item. `skip` (on `delivery_design`) is Skip design on that one ticket: show "Skipping…"; a refusal (the ticket is already being built, or doesn't wait any more) is a 400 saying why. Both send `body` as given; the item then changes or leaves the list.
`resume` (on `delivery_stalled`, and on a `task_blocked` issue a Delivery ticket or final review blocked after too many Change rounds) is `POST /api/deliveries/resume` with `{ "repo", "spec" }`: Loft reconciles what was done while the Delivery stalled, then wakes only the agent its step waits on. On a ticket or final review waiting for the user, its rounds start over, `needs-human` comes off, the issue is unblocked and the Dev is woken with the last Change round's list. A Delivery that isn't stalled or waiting for the user any more gets a 400 saying why.
Use the `path` and `body` as given. Add `client_id` to message and comment bodies as the apps do today.

### Pull requests from GitHub

Besides the PRs agents opened here (tracked and polled every 30 s), the server searches GitHub every 5 minutes, with one GraphQL request, for open, non-draft PRs that are **the user's own** (agents push with the user's token, so theirs count) or that **request the user's review**. It keeps only PRs that:
- are in a known repo: the projects folder, the agents' workspaces, or a repo agents opened PRs in;
- have green checks, or no checks;
- are mergeable (for the user's own PRs).

Teammates' PRs only appear when they request the user's review. A PR already tracked here is listed once, with its Merge action. Group PR items by `pr.repo` or `project`.

## `POST /api/needs-you/seen`

`{ "ids": ["permission:p1", …] }`: the items a client showed when the user opened Needs you. They count as seen on
every client (web and iPhone), like the chat's read mark, until they change (a new id). Ids not in the list are
ignored. Answers `{ "ok": true, "new": 0, "new_urgent": 0 }` and sends a `needs_you` event. Push doesn't change.

## `POST /api/needs-you/{id}/dismiss`

The item's Done check (the action's label is "Done"). Hides an item until it changes, so a changed item comes back with a new id. Dismissals are kept 30 days.
`permission` and `grill_round` items can't be dismissed (400): they block an agent until answered. Unknown ids get 404.

## Live updates

SSE event on `/api/events` when the list changes (checked every 5 s, sent only on a change):

```json
{ "type": "needs_you", "count": 7, "urgent": 4, "new": 2, "new_urgent": 1, "ids": ["permission:p1", "task:…:blocked", …] }
```

Refetch `GET /api/needs-you` when `ids` differ from what you show, or on every event while a `loftflow`, `delivery_design`, `delivery_checks` or `follow_up` item shows: those change in place with the same id. `new` and `new_urgent` alone are enough for a badge;
the event is also sent when items are marked seen.

The web app's Needs you page (`/needs-you`) and its top-bar counter work this way: the page lists the items with their
actions, marks the ones it shows seen, and reloads on a change; the counter follows `new`, amber when `new_urgent` > 0,
and is hidden at 0. It marks items seen only while its tab is visible and its window has focus. The iPhone's Needs you
list marks what it shows the same way, and the app icon's badge is `new`, in pushes too.

## Safety

- Same access as the rest of the API (the tailnet). Because this payload holds conversation text, **a browser request from another site is refused (403) even for this GET**: Loft's CORS is permissive, so other GETs don't get this protection. Non-browser clients (the iOS app, curl) send no `Sec-Fetch-Site` and are allowed.
- No tokens or secrets on purpose: credential-looking values are redacted in `title`, `reason` and `text`.

## Fixtures

`docs/fixtures/needs-you.json` is a full response with one item of every type except `stuck`, `push_off`, `workspaces_not_moved` and `actions_quota`, generated by the backend's own test (`NEEDS_YOU_FIXTURE=<path> cargo test needs_you`). A `stuck` item looks like:

```json
{
  "id": "stuck:<agent-id>:<run-start>", "type": "stuck", "urgency": 2,
  "agent": { "id": "…", "name": "Tablebook Dev" }, "task_id": null,
  "title": "Tablebook Dev may be stuck",
  "reason": "Waiting on a background task for 14 min: Run Maestro F9, F11, F12, F14. Restart keeps queued messages.",
  "text": "Waiting on: Run Maestro F9, F11, F12, F14",
  "created_at": "…", "age_seconds": 840, "links": [],
  "actions": [
    { "kind": "restart", "label": "Restart", "method": "POST", "path": "/api/agents/<id>/restart", "body": {} },
    { "kind": "open", "label": "Open chat", "target": { "screen": "chat", "agent_id": "…" } },
    { "kind": "dismiss", "label": "Dismiss", "method": "POST", "path": "/api/needs-you/stuck%3A…/dismiss", "body": {} }
  ]
}
```
