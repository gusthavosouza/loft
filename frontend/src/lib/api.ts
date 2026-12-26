import type { NeedsYouAction, NeedsYouList } from "./needsYou";
import { errorText } from "./useAction.ts";
import { newId } from "./id.ts";
import type { AgentTemplate } from "./newAgent";
import type { PlanName } from "./includedUsage";
import type { UiGrill } from "./uiGrill";
import type { FlowStep, LoftFlowView } from "./loftflow";

export type Avatar = { svg: string };

/** A weekly window with no autonomous wake-ups, in the Mac's local time. Days: 0 = Monday … 6 = Sunday. */
export type QuietWindow = { days: number[]; start: string; end: string };

export type Agent = {
  id: string;
  name: string;
  /** Its main project, where its issues go by default: the first of `projects`. */
  project: string;
  /** Free-text group its team goes by (Acme); "" means no team. Missing from servers before groups. */
  group?: string;
  /** The projects it works in, main first. Missing from servers before groups. */
  projects?: string[];
  /** Projects that are a folder of repos or a missing folder: kept, but the user picks again. */
  project_problems?: { project: string; problem: string; hint?: boolean }[];
  personality: string;
  prompt: string;
  /** The CLI its runs go through. Missing or empty from servers before harnesses: Claude Code. */
  harness?: HarnessId | "";
  /** One of its harness's models. */
  model: string;
  effort: string;
  interval_minutes: number;
  quiet_hours: QuietWindow[];
  /** `/loop`: the prompt Loft sends again every interval until it's stopped. */
  loop?: { prompt: string; interval_minutes: number; next_at: string } | null;
  /** `/schedule`: prompts Loft sends once, or at each due time of a repeat. */
  schedules?: { id: string; prompt: string; every: string | null; time: string | null; next_at: string }[];
  /** The smart heartbeat: probes Loft runs with no model, and what to do when one changed. Missing from older servers. */
  heartbeat?: Heartbeat;
  /** Wakes the agent set itself with `schedule_wake`, soonest first. */
  wakes?: AgentWake[];
  /** Heartbeat runs in a row that ended in a silent acknowledgement. */
  acks_in_row?: number;
  /** When a heartbeat run last did something. */
  last_acted_at?: string | null;
  allowed_tools: string[];
  disallowed_tools: string[];
  mcp_servers: Record<string, unknown>;
  permission_mode: string;
  /** Model for every subagent it spawns; "" is Claude Code's default. */
  subagent_model: string;
  /** Subagents running at once; null is Claude Code's default, 0 turns them off. */
  max_subagents: number | null;
  /** What it does in its team: one of `ROLES`. A Lead (one per group, `teamOf`) wears a captain hat. */
  role?: string;
  /** Fresh context for each Delivery ticket: "off", "above_80k" (agents saved before the setting), "above_100k" … "above_200k" or "always" (a new agent's). */
  fresh_context?: string;
  /** Whether that setting applies: to every agent but a Lead that only coordinates (its team has a Dev). */
  fresh_context_applies?: boolean;
  /** What it can fix in a Delivery review: "nothing", "tests_docs" or "anything", its role's default when it has none of its own. */
  can_fix?: string;
  avatar: Avatar;
  status: "idle" | "running" | "waiting" | "error" | string;
  status_text: string;
  session_id: string | null;
  /** Tokens in the Claude session's context as of its last reply; null until a run reports it. */
  context_tokens?: number | null;
  /** The `/goal` condition active in its Session (Goal active); null when there's none. */
  goal?: string | null;
  last_run_at: string | null;
  next_run_at: string | null;
  total_cost_usd: number;
  created_at: string;
  /** Loft's own agent: always there, and it can't be deleted. */
  builtin?: boolean;
  /** Hosted, in an org: the member who shared it with the org. Its memories and files are the org's. */
  shared_by?: string | null;
  /** The agent that created this one, if an agent did. */
  created_by?: string | null;
  running?: boolean;
  /** A Redraw waits behind its current run or is drawing now. Missing from servers before Redraw showed it. */
  redrawing?: boolean;
  workspace?: string;
  /** Last event from claude in the current run; null when not running. */
  last_output_at?: string | null;
  /** Background tasks the agent waits on after it has replied, and since when. */
  waiting_on?: string[];
  waiting_since?: string | null;
  /** Subagents the agent itself started in the current run that haven't returned yet. */
  subagents?: RunningSubagent[];
  /** A run the user started (by a message or a schedule) ended with a reply or an error they haven't seen. */
  unread_reply?: boolean;
  /** Agent messages in its chat (their ids) waiting for its current run to end. */
  queued_messages?: number[];
  /** Of `queued_messages`, the ones held for Loft's restart into an update: no run takes them before it (older servers omit it). */
  held_messages?: number[];
};

export type ProbeRun = { fingerprint: string; output: string; exit_code: number | null; checked_at: string; changed_at: string | null; error?: string | null };
/** A probe the agent added (only it adds or removes them); the user can turn it off. `approved`: the user allowed its
 * command; `refused`: why Loft turned it off when it asked ("denied", "no answer"). */
export type Probe = { id: string; name: string; command: string; why?: string; enabled: boolean; approved?: boolean; refused?: string | null; created_at?: string; last?: ProbeRun | null };
/** `approved_commands`: the probe and watch commands the user allowed for this agent; the same one doesn't ask again. */
export type Heartbeat = { probes: Probe[]; approved_commands?: string[] };
export type AgentWake = { id: string; at: string; reason: string; created_at: string; enabled?: boolean; watch?: string | null; approved?: boolean; refused?: string | null; watch_output?: string | null; watch_checked_at?: string | null };
/** One line of the heartbeat log. `skipped` cost no model call. */
export type Beat = { id: number; at: string; outcome: "skipped" | "woke" | "ack" | "acted" | "error" | string; reason: string; detail: string };

/** The roles an agent can have, as stored in `Agent.role`, with what each does. */
export const ROLES: { value: string; label: string; hint: string }[] = [
  { value: "lead", label: "Lead", hint: "plans with you" },
  { value: "dev", label: "Dev", hint: "builds the tickets" },
  { value: "code_reviewer", label: "Code reviewer", hint: "reviews the code" },
  { value: "qa", label: "QA", hint: "tests the work" },
  { value: "security", label: "Security", hint: "checks for security problems" },
  { value: "designer", label: "Designer", hint: "designs the UI and writes the specs" },
  { value: "custom", label: "Custom", hint: "follows only its own instructions" },
];

/** The label an agent goes by, from its role: "Code reviewer", "Custom". No role yet reads as Custom. */
export const roleLabel = (role?: string) => ROLES.find((r) => r.value === (role || "custom"))?.label ?? role ?? "Custom";

type RunningSubagent = { id: string; description: string; type: string; started_at: string };

export type Message = {
  id: number;
  agent_id: string;
  run_id: string | null;
  role: "user" | "assistant" | "system" | "tool";
  kind: "text" | "thinking" | "tool_use" | "tool_result" | "permission" | "error" | "notice" | "run_start" | "run_end" | "clear" | "compact" | "resume" | "remembered";
  content: string;
  meta: Record<string, any>;
  created_at: string;
};

/** One of an agent's past Sessions, from Claude Code's transcripts (`/api/agents/{id}/sessions`). */
export type PastSession = {
  id: string;
  started_at: string;
  first_message: string;
  /** The agent that sent `first_message`, when another agent started the Session. */
  from_agent: string | null;
  context_tokens: number | null;
};

export type TaskStatus = "inbox" | "ready" | "in_progress" | "blocked" | "waiting_approval" | "done" | "failed" | "cancelled";

/** A task on the shared list (`/api/tasks`). */
/** A Loft issue (stored as a task): shaped like a GitHub issue, plus an agent, an execution status and a thread. */
/** A Delivery as an issue page shows it. A spec's also lists its tickets: "elsewhere" ones are being built
 *  outside it (`skipped` says why), so it never hands them out. */
/** An open ticket outside a spec that one of its tickets waits on (`owner/repo#n`), and the Delivery that owns it (null when it has none). */
/** `project` is the other spec's; `groups`, when its Start asks which group delivers it (as on its own read). */
export type WaitsOn = { blocker: string; delivery: { repo: string; spec: number; project?: string; started: boolean; issue_id: string | null; groups?: string[] } | null };

export type IssueDelivery = {
  /** "planned", "running", "final_review", "final_fixes", "needs_human", "stalled", "paused", "ready", "settled" or "merged". */
  state: string;
  /** Why it stalled: "usage_limit", "api_error", "run_failed", "no_call", "restart", "ci_missing", "billing" (a Billing block), "infra" (its CI failed twice for GitHub's infrastructure) or "ci_queued" (a CI job sat queued 30 minutes without starting), among others; null unless stalled. */
  stall_reason?: string | null;
  /** When a "usage_limit" stall frees (RFC 3339); null otherwise. */
  stall_resets_at?: string | null;
  /** Stalled by a Billing block: the repo owner's billing page on GitHub; null otherwise. An older server doesn't send it. */
  billing_url?: string | null;
  /** The card's state line as the server words it; null before it started. An older server doesn't send it.
   *  `starts_at`: while its text says when a CI run in line should start, that time (RFC 3339), to count down from. */
  state_line?: { tone: string; text: string; starts_at?: string | null } | null;
  /** Pause applies: the Delivery is running (its final review and fixes included), and no ticket waits for the user. */
  can_pause?: boolean;
  /** Resume applies: the Delivery is stalled or paused, or a ticket or its final review waits for the user. */
  can_resume?: boolean;
  /** Reopen delivery applies: it's done, and tickets published into the spec since are open. */
  can_reopen?: boolean;
  /** Its spec PR merged, and Loft closed the spec and its tickets. An older server doesn't send it. */
  pr_merged?: boolean;
  /** A ticket, or the final review, waits for the user after too many changes rounds. */
  needs_human?: boolean;
  started: boolean;
  /** Started and not done: a ready PR counts only while Loft still follows its CI. The Home's Live work and Active projects and the Project page count these. */
  under_way: boolean;
  /** A Loft issue whose project can't hold its Delivery (no git repo of its own): why, instead of a Start button. */
  cannot_start?: string;
  /** The spec's UI grill is running on this Designer: Start delivery waits until it ends or is stopped. Only before it started; an older server doesn't send it. */
  ui_grill?: { agent_id: string; agent_name: string } | null;
  /** UI tickets that only wait for the design (the LoftFlow's Design step), and the Designer whose UI grill the card offers until it starts. An older server doesn't send it. */
  design_wait?: DesignWait | null;
  agent_id: string | null;
  agent_name: string | null;
  pr: number | null;
  /** Its PR's Checks tab on GitHub (the spec PR, or a standalone ticket's PR); null in a plan kept in Loft or before the PR opens. An older server doesn't send it. */
  checks_url?: string | null;
  /** When its earliest ticket waiting for CI started waiting (RFC 3339), a standalone ticket's included, or, while that CI sits queued with no job running ("CI queued, not started"), since when it does; null when none is. An older server doesn't send it. */
  ci_since?: string | null;
  /** The GitHub Actions minutes its branch spent so far, each job rounded up as GitHub bills it; null before it started or in a plan kept in Loft. An older server doesn't send it. */
  actions_minutes?: number | null;
  /** `actions_minutes` as they use up the Billing account's Included usage (each job by its runner's price over Linux's: macOS about 10.3×, Windows about 1.67×); null when `actions_minutes` is. An older server doesn't send it. */
  actions_weighted?: number | null;
  /** Its time and Change rounds; null before it started. An older server doesn't send it. */
  measures?: DeliveryMeasures | null;
  spec?: boolean;
  current?: { number: number; title: string } | null;
  /** What the spec's tickets wait on outside it: starting it before those close leaves them waiting. */
  waits_on?: WaitsOn[];
  /** `waiting_for_ci`: its reviewers all passed, only its CI is left (no agent on it), since `ci_since` (RFC 3339);
   *  `waiting_for_loft_ci`: that CI is only its CI run (Loft CI), `loft_ci` the run's id, `loft_ci_run` where it stands
   *  and `loft_ci_error` why Loft couldn't run it.
   *  `rounds`: its changes rounds so far; `log`: each submit, verdict and CI result, oldest first (an older server sends neither). */
  tickets?: { number: number; title: string; state: string; skipped: string; waiting_on?: string[]; agent_id?: string | null; agent_name?: string | null; waiting?: string | null; waiting_for_ci?: boolean; waiting_for_loft_ci?: boolean; loft_ci?: string | null; loft_ci_run?: import("./loftCi").CiRunBrief | null; loft_ci_error?: string | null; ci_since?: string | null; step?: string | null; rounds?: number; change_rounds?: ChangeRound[]; reviewers?: string[]; log?: import("./loftflowLive").TicketEvent[] }[];
  /** The final review's CI run, once it asked for one (its card's Final review row). */
  final_loft_ci_run?: import("./loftCi").CiRunBrief | null;
  /** What that run is for (`final_review`, or `every_check` before a PR with no review goes ready), and the step the
   *  Delivery is at, or stopped at. */
  final_row?: { kind: string; step: string } | null;
  /** A standalone ticket's CI run, and why Loft couldn't run it: its card's agent and PR line. */
  loft_ci_run?: import("./loftCi").CiRunBrief | null;
  loft_ci_error?: string | null;
  /** With a Lead on the team: the ready tickets nobody has yet, while the Lead hands them out. */
  waiting_for_lead?: number[];
  /** Tickets that had too many rounds of changes: no agent runs them until the user resumes. */
  waiting_on_you?: number[];
  /** Its open PR's branch is behind its base by `count` commits; null when it isn't. An older server doesn't send it. */
  behind?: { count: number; base: string } | null;
  /** A ticket started while the spec PR was ready for review: Loft put it back to draft (`ok`), or GitHub refused, and `text` says so; null otherwise. An older server doesn't send it. */
  draft_again?: { ok: boolean; text: string } | null;
  /** A line per ticket whose CI passed with none run on its commit although the repo has active workflows. An older server doesn't send it. */
  no_ci?: string[];
  /** On a private repo: what the workflow check found, until the Delivery is done; null when there's nothing to warn about. An older server doesn't send it. */
  workflows?: WorkflowCheck | null;
  /** An open spec on GitHub: its Owner, whose Loft delivers it (ADR 0008); null when it has none (open to the team). Only a spec's, and only once Loft knows its user. An older server doesn't send it. */
  owner?: string | null;
  /** The Owner is Loft's user: this Loft delivers it. Sent with `owner`. */
  owner_is_you?: boolean;
  /** A spec someone else owns: its tickets as GitHub has them now (`in_progress`: labelled `in-progress`, built in the Owner's Loft). */
  github_tickets?: GithubTicket[];
  /** A spec someone else owns whose tickets GitHub didn't give: why. */
  github_error?: string;
  /** A spec someone else owns whose UI grill (its `## UI` section) left its spec mockups in another Loft: Take over's confirmation warns. */
  mockups_elsewhere?: boolean;
  /** Not started, nobody planned it, and agents of more than one group work in its project: the groups Start delivery
   *  asks the user to pick from. An older server doesn't send it. */
  groups?: string[];
};

/** A Change round: when it opened and who asked for it, each a role ("qa", "security", "designer", "code_reviewer") or "ci". */
export type ChangeRound = { at: string; by: string[] };

/** A CI job that failed on commit `head` and passed on Loft's re-run, at `at`, with the link to its failed run.
 *  `tickets`: those waiting for that CI; none for the ready spec PR's. */
export type FlakyJob = { at: string; head: string; job: string; url: string; tickets?: number[] };

/** A Delivery's measures. `started_at` and `elapsed_secs` are null for one started before Loft measured them;
 *  `elapsed_secs` runs to `ended_at`, or to the read while it's `live`. `change_rounds`: all of them, its tickets' and
 *  its final review's; `by`: how many each role (or "ci") asked for; `final`: the final review's own. */
export type DeliveryMeasures = {
  started_at: string | null;
  ended_at: string | null;
  elapsed_secs: number | null;
  live: boolean;
  change_rounds: number;
  by: Record<string, number>;
  final?: ChangeRound[];
  flaky?: FlakyJob[];
  /** The Follow-ups it left, highest severity first: only on a spec's or standalone ticket's own page. */
  follow_ups?: LeftFollowUp[];
};

/** A Follow-up a Delivery left: who found it (`role`) and on which ticket (0 in the final review; a plan kept in Loft
 *  names it by `ticket_title`). */
export type LeftFollowUp = { id: string; title: string; severity: string; role: string; ticket: number; ticket_title?: string; state?: string };

/** A spec's ticket as GitHub has it, on someone else's spec. `repo`: set when it isn't in the spec's repo (Take over
 *  leaves its Owner as it is). */
export type GithubTicket = { number: number; title: string; state: "closed" | "in_progress" | "open"; repo?: string };

/** The workflow check of a private repo: each workflow's way of spending more Actions minutes than it needs to on the
 *  draft spec PR ("push_and_pull_request", "no_cancel_in_progress", "heavy_in_draft"), with the minutes each ticket will
 *  spend (`measured` on recent runs, else a guess) and `text`, the line saying so. */
export type WorkflowCheck = {
  warnings: { kind: string; workflow: string; text: string }[];
  minutes_per_ticket: number;
  measured: boolean;
  text: string;
  checked_at: string;
  /** When no ticket waits for its CI on GitHub (Loft CI, or At the end): the Delivery's commits carry `skip-checks: true`, so
   *  the draft spends no Actions minutes, and `text` says so. Absent otherwise, and from an older server. */
  marks?: boolean;
  /** When the Delivery's commits aren't marked (each ticket waits for GitHub's CI) and its workflows run heavy jobs on the
   *  draft: the team's Lead and the message that asks it for the PR making them skip the draft (null with no Lead).
   *  Loft never edits the workflows itself. Absent otherwise, and from an older server. */
  ask_lead?: { agent_id: string; agent_name: string; message: string } | null;
};

export type Task = {
  id: string;
  title: string;
  /** Markdown. */
  description: string;
  /** Label names, as on GitHub. */
  labels: string[];
  /** GitHub login of the person who owns it, or "". */
  owner: string;
  /** Derived from status: done and cancelled are closed. Read-only. */
  state: "open" | "closed";
  /** The GitHub issue it mirrors, or null for a Loft-only issue. `state` is GitHub's. */
  github: { repo: string; number: number; url: string; state: "open" | "closed"; updated_at: string; sub_total?: number; sub_done?: number; /** who opened it on GitHub */ author?: string } | null;
  /** todo (personal) | work (meant for an agent) */
  kind: string;
  status: TaskStatus;
  priority: "low" | "normal" | "high" | "urgent";
  project: string;
  agent_id: string | null;
  parent_id: string | null;
  depends_on: string[];
  due_at: string | null;
  /** "user", or the id of the agent that created it */
  created_by: string;
  note: string;
  summary: string;
  error: string;
  created_at: string;
  updated_at: string;
  started_at: string | null;
  completed_at: string | null;
  /** A Follow-up's record (an issue labelled `follow-up`): its severity, who found it and where. Absent on other issues. */
  follow_up?: FollowUp;
  /** Blocked by a question an agent on its Delivery's step asked you (`by`): a reply is the answer, and goes to that agent. */
  asked?: { by: string; item: string; status: TaskStatus };
};

/** A Follow-up found again: by which agent (its name then and its role), on which ticket (0: none numbered), and when. */
export type Sighting = { by: string; by_name: string; role: string; ticket: number; ticket_title: string; at: string };

/** What a Follow-up keeps: its severity (low | medium | high), the agent that found it (its id, its name then, its role
 *  on the Delivery), the ticket it was found on (0: the final review, or a plan kept in Loft), the spec's Loft issue id
 *  (empty for a standalone ticket), how many times it was seen and each time after the first, and how it was closed:
 *  `by` "user" when the user dismissed it (with `reason`), an agent's id when it saw it no longer happen (at `commit`), or
 *  the Lead's, with its `reason`, when the Lead found it no longer happens after Start delivery. */
export type FollowUp = {
  severity: string;
  found_by: string;
  found_by_name: string;
  role: string;
  ticket: number;
  ticket_title: string;
  spec_id: string;
  seen: number;
  seen_again: Sighting[];
  closed?: { by: string; by_name: string; role: string; commit: string; reason: string; at: string } | null;
  /** Start delivery (#740): the Lead the user handed it to, to rewrite it as a ticket, and when. After Fix in this Delivery
   *  (#741), the spec it joins as one more ticket (`spec` 0 with Start delivery). */
  rewrite?: { lead: string; lead_name: string; at: string; repo?: string; spec?: number; spec_title?: string } | null;
};

/** A spec Fix in this Delivery offers for a Follow-up (#741): its repo, number, title and spec PR, where its Delivery is
 *  ("#412 · In Delivery · 3 of 5 tickets"), whether it's the Delivery that found it, and whether Loft reopens it. */
export type FixChoice = { repo: string; spec: number; title: string; pr: number; line: string; found_it: boolean; reopens: boolean };

/** One entry in a task's thread. */
export type TaskComment = {
  id: number;
  task_id: string;
  /** "user", or an agent id */
  author: string;
  kind: "comment" | "note" | "status";
  text: string;
  meta: {
    author_name?: string; status?: string; summary?: string; error?: string; private?: boolean; to_agent?: string; client_id?: string;
    /** A status line saying an agent handed the issue to `to_agent` by message: the sender's id. */
    handed_by?: string;
    /** On a mirrored issue: pending (waits for your approval), posted, kept (in Loft only), or from_github. */
    github?: { state: "pending" | "posted" | "kept" | "from_github"; comment_id?: number; auto?: boolean };
  };
  created_at: string;
};

/** A task split into subtasks (`GET /api/tasks/{id}/plan`). */
export type TaskPlan = {
  task: { id: string; title: string; status: TaskStatus; agent: { id: string; name: string } | null; summary: string };
  subtasks: {
    id: string;
    title: string;
    status: TaskStatus;
    agent: { id: string; name: string } | null;
    note: string;
    summary: string;
    error: string;
    updated_at: string;
    prs: { id: string; slug: string; number: number; title: string; url: string; state: string }[];
  }[];
  progress: { total: number; done: number; in_progress: number; waiting: number; failed: number; todo: number; cancelled: number; percent: number };
};

/** One question of a grill round, with the user's answer so far. */
export type GrillQuestion = {
  id: string;
  text: string;
  speak: string;
  kind: string;
  options: string[];
  /** An image per option, in `options`' order: an upload's name, or null. Missing when no option has one, and from older Loft versions. */
  option_previews?: (string | null)[];
  /** An image shown with the question (an upload's name): a mockup or a diagram. Missing when there's none. */
  preview?: string | null;
  /** An HTML mockup shown with the question (an upload's name, `.html`), drawn in a sealed frame. Missing when there's none. */
  html_preview?: string | null;
  /** An HTML mockup per option, like `option_previews`. Missing when no option has one. */
  option_html_previews?: (string | null)[];
  /** The width the HTML previews are designed at: 1440 (desktop) or 390 (phone). Only with an HTML preview. */
  preview_width?: number | null;
  /** The agent's proposed answer; "yes" accepts it. */
  recommendation: string;
  /** discuss: the answer is a comment, not a decision; decided: left to the agent, its recommendation stands; carried: sent unanswered. */
  state: "open" | "answered" | "discuss" | "decided" | "carried";
  answer: string | null;
  /** The answer is the recommendation, accepted as-is. */
  accepted: boolean;
  /** Carried over unanswered: the round it was first asked in. */
  from_round: number | null;
  /** Uploads sent with a typed answer or comment. Missing from older Loft versions. */
  images?: string[];
};

/** An interview (grill) the agent is running, in rounds; `GET /agents/{id}/grill`. */
export type GrillSession = {
  session_id: string;
  agent_id: string;
  state: "preparing" | "active" | "paused" | "ended";
  end_reason: string | null;
  topic: string;
  /** The latest round's number, its size and how many of its questions have an answer. */
  round: number | null;
  total: number | null;
  answered: number | null;
  /** The latest round was sent; the agent is working on the next one. */
  waiting: boolean;
  questions: GrillQuestion[] | null;
  started_at: string;
  updated_at: string;
  /** The new Project this grill was started for from Projects, for the chat's project strip. */
  project?: { name: string; path: string } | null;
};

/** A link to an issue the planning published. */
export type PlannedIssue = { number: number; title: string; url: string; /** A UI ticket. */ ui?: boolean };

/** A file attached to a message (`meta.files`): its upload, the name it had and its size in bytes. */
export type AttachedFile = { file: string; name: string; size: number };

/** The end-of-planning card on a grill's final summary (`meta.grill.end_card`). */
export type CardSpec = {
  repo: string;
  spec: PlannedIssue | null;
  tickets: PlannedIssue[];
  /** The spec's Delivery, for Start delivery; `started` once it started: who got which ticket. */
  delivery?: { repo: string; spec: number; standalone?: boolean; local?: boolean; started?: DeliveryStarted } | null;
  /** On a private repo whose workflows spend more than they need to: the workflow check, when the spec was published. */
  workflows?: WorkflowCheck;
  /** A spec with UI tickets, when the team has a Designer: its UI grill. */
  ui_grill?: UiGrill | null;
};

/** The first spec sits at the top (older cards have only that one); further specs of the grill are in `more`. */
export type EndCard = CardSpec & {
  /** "ui" for the end of a UI grill: its spec, its UI tickets and the spec's Start delivery, with no team check. */
  kind?: "ui";
  more?: CardSpec[];
  /** Left in the composer after Clear context, never sent by Loft. Empty once every spec has a Delivery. */
  next_message: string;
  /** Roles no agent in the project fills: "dev", "code_reviewer", "qa", "security", and "designer" for a spec with UI tickets. */
  missing_roles: string[];
  /** The message "Set up the team with lofty" sends, when roles are missing; `sent_at` once it was sent. */
  setup: { agent_id: string; message: string; sent_at?: string } | null;
};

/** Tickets waiting for the design (`#41`, or a plan kept in Loft's titles in quotes), and the project's Designer, null
 *  once its UI grill started or with no Designer.
 *  `numbers`: the same tickets by number, so a spec's ticket's own page knows it waits.
 *  `holds`: the wait is all that holds the started Delivery, so its state line says who waits (Needs you): the cards show
 *  only the wait's buttons.
 *  `no_designer`: the team has none to run the UI grill, so the cards offer asking `setup` (the setup agent, with its
 *  message) for one in its place.
 *  An older server sends none of `numbers`, `holds`, `no_designer` and `setup`. */
export type DesignWait = {
  tickets: string[];
  numbers?: number[];
  holds?: boolean;
  designer: { agent_id: string; agent_name: string } | null;
  no_designer?: boolean;
  setup?: { agent_id: string; agent_name: string; message: string } | null;
};

/** `design`: started with only UI tickets waiting for the design (`ticket` is then 0). */
export type DeliveryStarted = { ticket: number; title?: string; agent_id: string; agent_name: string; at: string; design?: string[] };

/** A phone registered for push (`/api/devices`). */
export type PushDevice = {
  token: string;
  platform: string;
  environment: "development" | "production";
  bundle_id: string;
  name: string;
  kinds: string[];
  quiet_hours: { start: string; end: string; tz: string; utc_offset_minutes: number } | null;
  created_at: string;
  last_seen_at: string;
};

/** The relay's portal page where the user manages their keys, when Sign in is offered; else null (only pasting a key). */
export const portalHome = (s: Pick<PushStatus, "relay_url" | "signin">): string | null => (s.signin && s.relay_url ? `${s.relay_url}/` : null);

/** `GET /api/push`: which path pushes take: `own_key` (straight to Apple), `relay` (the Loft push relay) or `none`. Never the key or the relay key. */
export type PushStatus = {
  path: "own_key" | "relay" | "none";
  /** Whether a relay key is stored and the relay hasn't refused it. */
  relay_key: boolean;
  /** The relay answered 401 to the stored key: pushes through it stopped until the user signs in again or pastes a new key. */
  relay_refused: boolean;
  /** Sign in was pressed and the code isn't allowed on the portal yet. */
  signing_in: boolean;
  /** While Sign in waits: the confirmation code the user types on the portal's Allow page (null from a relay that gives none). */
  signin_code: string | null;
  /** The relay address in use (saved, else LOFT_RELAY_URL, else the official relay); null when there is none. Its push portal is at the same address. */
  relay_url: string | null;
  /** The address saved in Settings ("" when none: the environment's, if any, is used). */
  relay_address: string;
  /** Sign in is offered: there is a relay, and it hasn't said its portal isn't configured. */
  signin: boolean;
  configured: boolean;
  key_present: boolean;
  key_id: string;
  team_id: string;
  bundle_id: string;
  devices: number;
};

export const MEMORY_TYPES = ["user", "feedback", "project", "reference", "episode", "procedure"] as const;
export type MemoryType = (typeof MEMORY_TYPES)[number];

/** A long-term memory (research/always-on/06): typed, scoped, and kept with its history. */
export type Memory = {
  id: number;
  agent_id: string;
  title: string;
  content: string;
  tags: string;
  created_at: string;
  updated_at: string | null;
  /** "" for a memory saved before types, until its agent's memory is next consolidated. */
  type: MemoryType | "";
  scope: "agent" | "team";
  team: string;
  pinned: boolean;
  valid_from: string;
  /** Set once it ended: forgotten, merged, contradicted, or (with `version_of`) an old version. */
  valid_to: string | null;
  superseded_by: number | null;
  version_of: number | null;
  end_reason: string;
  /** user, agent_run, web, github, email, agent, dream, import; "" for older ones. */
  source: string;
  source_ref: string;
  confidence: number | null;
  last_used_at: string | null;
  use_count: number;
  stale: boolean;
  /** Its agent's (not a teammate's, for a team memory). */
  own?: boolean;
  /** The teammate who saved a team memory. */
  by?: string | null;
  /** The chat message of the run it was learned in. */
  source_msg?: number | null;
};

export type MemoryEdit = Partial<{ title: string; content: string; type: MemoryType; pinned: boolean; tags: string }>;

export type PermissionRequest = {
  id: string;
  agent_id: string;
  /** prompt: a blocked tool call. request: the agent asked explicitly. questions: an allowed `AskUserQuestion`'s
   *  questions, answered rather than allowed. */
  source: "prompt" | "request" | "questions";
  tool_name: string;
  input: Record<string, any>;
  /** Loft's sentence (for `request`, the agent's own words). */
  reason: string;
  /** The agent's own words under Loft's sentence (set_group, create_agent, set_schedule); empty when none. */
  said?: string;
  /** Loft's title when the tool name wouldn't say what's asked ("Dev wants to watch a command"); absent otherwise. */
  title?: string;
  rule: string;
  status: "pending" | "allowed_once" | "allowed_always" | "denied" | "expired";
  created_at: string;
};

export type Commit = {
  hash: string;
  subject: string;
  author: string;
  timestamp: number;
  insertions: number | null;
  deletions: number | null;
  /** The author's GitHub login, when Loft could tell it; only `activity` sends it. */
  login?: string;
};

/** One author of a project's commits in the last 30 days. */
export type Contributor = {
  name: string;
  login: string | null;
  /** commits in the last 30 days */
  commits: number;
  /** their newest commit, epoch seconds */
  last: number;
  /** their commits per day for the last 182 days, oldest first, like `Repo.daily` */
  daily: number[];
};

export type LeadDeliveryOptions = { enabled: boolean; resumes_per_hour: number; resumes_per_day: number; running_deliveries: number };
export type LeadDeliveryView = {
  project: string;
  options: LeadDeliveryOptions;
  /** The most each limit can be set to; the least is 1. */
  ceilings: Omit<LeadDeliveryOptions, "enabled">;
  /** Changes to the options, newest first. */
  log: { at: string; by: string; before: LeadDeliveryOptions; after: LeadDeliveryOptions }[];
};

export type Repo = {
  name: string;
  path: string;
  branch: string;
  remote: string | null;
  github: string | null;
  ahead: number;
  behind: number;
  staged: number;
  modified: number;
  untracked: number;
  stashes: number;
  branches: number;
  total_commits: number;
  last_commit: Commit | null;
  daily: number[];
  languages: [string, number][];
  contributors: [string, number][];
  /** the project's websites, from `sites.json` at the repo root */
  sites: Site[];
  error: string | null;
};

export type Site = {
  name: string;
  url: string;
  description: string | null;
  group: string | null;
  /** only reachable from this machine or the tailnet */
  private: boolean;
};

export type GithubItem = {
  number: number;
  title: string;
  author: string;
  url: string;
  draft: boolean;
  labels: string[];
  comments: number;
  created_at: string;
  updated_at: string;
};

export type GithubInfo = {
  slug: string;
  stars: number;
  forks: number;
  watchers: number;
  default_branch: string;
  description: string | null;
  pulls: GithubItem[];
  issues: GithubItem[];
  error: string | null;
};

export type PullRequest = {
  id: string;
  agent_id: string;
  slug: string;
  number: number;
  url: string;
  tool_use_id: string | null;
  title: string;
  state: "open" | "closed" | "merged" | "";
  draft: boolean;
  mergeable: boolean | null;
  mergeable_state: string;
  merge_methods: string[];
  /** The method Merge uses: the project's merge method, when the repo allows it. */
  merge_method?: string;
  head_ref: string;
  base_ref: string;
  author: string;
  additions: number;
  deletions: number;
  changed_files: number;
  commits: number;
  comments: number;
  checks: { total: number; passed: number; failed: number; pending: number } | null;
  merged_by: string | null;
  merged_at: string | null;
  closed_at: string | null;
  error: string | null;
  checked_at: string | null;
  created_at: string;
  /** Label names, as GitHub has them (the verdicts are tests:green, qa:passed, security:passed, design:passed and
   *  their failures). */
  labels?: string[];
  /** The verdict kinds it needs passed on its head (tests, qa, security, design), from its project's LoftFlow. A kind
   *  has passed on the head when its pass label is in `labels` and `passes_sha` is `head_sha`. An older server doesn't
   *  send them. */
  needs?: string[];
  passes_sha?: string;
  /** Commits on the base the branch doesn't have; 0 when up to date. An older server doesn't send it. */
  behind_by?: number;
  /** Some head of it changed `.github/workflows/` or `.github/actions/`, which run with the repo's secrets; it stays
   *  set once true. null until its files are read. An older server doesn't send it. */
  changes_workflows?: boolean | null;
  /** The head commit its files (kind, `changes_workflows`) were read for, and its current head. */
  kind_sha?: string;
  head_sha?: string;
};

export type AgentSummary = {
  agent: Agent;
  days: number;
  /** Runs per local day, oldest first, ending today. */
  daily_auto: number[];
  daily_user: number[];
  tool_calls: number;
  /** Set when the agent's latest message was an error. */
  last_error: string | null;
  cost_usd: number;
  user_messages: number;
  top_tools: [string, number][];
  last_reply: { text: string; at: string } | null;
  memories: number;
  pending_permissions: number;
  prs: { total: number; open: number; merged: number };
};

/** A chat message kept in Saved (`/saved`). */
export type SavedItem = {
  id: number;
  title: string;
  tag: string;
  /** The message as Markdown. */
  content: string;
  /** The agent it was saved from, and its name then: the agent may be gone. */
  agent_id: string;
  agent_name: string;
  message_id: number;
  created_at: string;
  updated_at: string | null;
  /** The pull request of its last export to docs (an id in /pull-requests). */
  export_pr: string | null;
  /** A copy of the Components the message had (its meta's `components`); `content` still ends with their text
   *  versions. Missing or empty for an item saved before saved items kept them. */
  components?: { name: string; data: any; text: string }[];
};

/** A saved item as the list sends it: its Components by name only, and `preview`, its own text without their text
 *  versions. */
export type SavedListItem = Omit<SavedItem, "components"> & { components?: { name: string }[]; preview: string };

/** The home line's figures next to the per-agent summaries (`GET /agents/summary?totals=true`). */
export type AgentsSummary = {
  agents: AgentSummary[];
  /** Runs and estimated cost of the current Usage week (from the weekly reset minus 7 days), or of the last 7 days when the plan usage can't be read. */
  period: {
    kind: "usage_week" | "last_7_days";
    since: string;
    resets_at: string | null;
    runs: number;
    cost_usd: number;
    /** The span before, like with like: the previous usage week up to the same point in it, or the 7 days before the last 7. */
    previous: { since: string; until: string; runs: number; cost_usd: number };
  };
  /** The All-time spend: every run since Loft started counting, deleted agents and cleared chats included. */
  all_time: { runs: number; cost_usd: number };
};

export type FileEntry = { path: string; dir: boolean; depth: number; size: number; is_repo: boolean };

/** Herdr UI on this machine (`GET /api/herdr`). */
type HerdrStatus = {
  herdr: { path: string; version: string | null } | null;
  /** Loft's plugin as Herdr has it linked, if it is. */
  linked: { root: string; enabled: boolean } | null;
  built: boolean;
  /** This machine's os-arch, e.g. macos-aarch64: other machines like it get a ready-made build. */
  platform: string;
  /** The Loft the Herdr UI client on this machine talks to. */
  url: string | null;
};

export type UpdateStatus = {
  phase: "disabled" | "up_to_date" | "waiting" | "available" | "updating" | "restart" | "error" | "blocked";
  current: string;
  /** The branch Loft follows: Update from in Settings, else the checkout's; null when detached (older servers omit it). */
  branch?: string | null;
  latest: string | null;
  /** For "available": the full sha of `latest`, which the Update click sends (older servers omit it). */
  latest_sha?: string | null;
  /** For "available": the subject line of the commit it offers (older servers omit it). */
  subject?: string | null;
  /** Whether each new commit on `branch` waits for the Update click: it isn't origin's default branch (older servers omit it). */
  asks?: boolean;
  /** origin's default branch, which updates by itself (older servers omit it). */
  default_branch?: string | null;
  running_agents: number;
  error: string | null;
  /** For "restart": why the restart hasn't happened. For "blocked": why the checkout can't update. */
  why: string | null;
  /** A voice rebuild: when its build, then its restart, began. */
  since?: string | null;
  /** The sweep, clean, agent runs or CI runs the restart waits for, with its build on disk, and since when. */
  before_restart?: { what: "sweeping" | "sweep" | "clean" | "runs" | "ci_runs"; since: string } | null;
  /** The CI runs under way the restart waits for, once no agent runs (older servers omit it). */
  ci_runs?: number;
  /** For "updating": the step it is on ("Pulling develop", "Building backend") and since when (older servers omit them). */
  step?: string | null;
  step_since?: string | null;
  /** New runs held while the built update waits for the running ones to end; they start after the restart (older servers omit it). */
  held_runs?: number;
};

export type Settings = {
  projects_dir: string;
  claude_bin: string;
  /** Missing from servers before the Codex harness. */
  codex_bin?: string;
  ssh_host: string;
  /** Always "" from the server; see SettingsView.github_token_set. */
  github_token: string;
  auto_update: boolean;
  /** The branch of origin auto-update follows; "" follows the checkout's own, as before. Saving another switches to it. */
  update_from?: string;
  show_simulator: boolean;
  /** Session, week, RAM and temperature as meters in the top bar; off (Menu, the default) puts them in its status menu. Missing from older servers. */
  readings_in_bar?: boolean;
  messaging_rules: boolean;
  /** Where the daily backups go; "" is Loft/backups in the system's data folder (~/Library/Application Support on a Mac, %APPDATA% on Windows). */
  backup_dir: string;
  /** Hours with no run before an agent counts as idle and Loft shuts its Simulator device down. At least 1. */
  idle_timeout_hours: number;
  /** Days with no change after which the sweep removes build output: a whole number from 1 to 365, 3 by default. */
  build_output_days: number;
  /** Days with no change after which the sweep deletes a clone or worktree git says is safe: a whole number from 1 to 365, 7 by default. */
  idle_clone_days: number;
  /** Days with no change after which the daily sweep deletes an agent's session transcripts, never its current one: a whole number from 1 to 365, 14 by default. */
  transcript_days: number;
  /** MB an agent's notes/ + scratch/ take together past which Needs you warns and Clean shows the agent: 500 by default. */
  notes_warn_mb: number;
  /** GB Loft's total on disk passes for a warning in Needs you; nothing is deleted for it: 30 by default. */
  loft_warn_gb: number;
  /** GB written to the disk in a day, by every program, past which Needs you warns; 0 turns the warning off, null is half the disk's size (the default). Missing from older servers. */
  disk_writes_day_gb?: number | null;
  /** How many CI runs Loft CI runs at once on this machine, one of each project: a whole number from 1 to 64, 1 by default. Missing from older servers. */
  ci_slots?: number;
  /** When the CI slots last changed, null if never. The server's own: what a client sends is ignored. Missing from older servers. */
  ci_slots_changed_at?: string | null;
  /** Hosted, in an org: the highest risk of a teammate's hand-off that runs without asking. */
  handoff_auto_approve?: "none" | "low" | "medium" | "high";
  /** Windows and Linux: build with voice (CMake and LLVM needed). Off until the user turns it on. */
  voice: boolean;
  /** File types (extensions, like "log") the chat attaches besides images and videos: log, txt and json by default. Missing from older servers. */
  upload_types?: string[];
};

/** The backups folder, its newest backup and the last attempt's error (a good backup clears it). */
export type BackupStatus = {
  dir: string;
  last: { at: string; bytes: number; path: string } | null;
  error: { message: string; at: string } | null;
  /** iCloud Drive → Loft backups, the one-click choice; null when iCloud Drive is off on the Mac. */
  icloud: string | null;
};

/** What was written to the disk Loft's data is on, by every program, from the system's own counter (#854): the last 24
 * hours with the parts of Loft, its agents and each project's Loft CI (the one that wrote most first), and each of the last 7 days, the newest first. `since`: when the history
 * starts. `line_gb`: the day's total past which Needs you warns (0 is off) where `wear` can't be read, `default_line_gb`
 * half the disk's size. The server says null where it can't read the counter. */
export type DiskWrites = {
  since: string | null;
  day: { total: number; loft: number; agents: number; top: { id: string; name: string | null; bytes: number }[]; loft_ci: { project: string; bytes: number }[]; unattributed: number };
  /** `date`: the server's calendar day, "2026-12-20". */
  days: { date: string; total: number; loft: number; agents: number; loft_ci: number; unattributed: number }[];
  line_gb: number;
  default_line_gb: number;
  wear: SsdWear | null;
} | null;

/** What the drive says of its own life (#856): the percentage of its rated life used and the bytes written since it was
 * new; and how many years it would last at the rate of the last `days` days (7, or fewer in a new history; null until
 * there is one), `at_least` those while its gauge says 0 %. Under `warn_years`, Needs you warns. */
export type SsdWear = {
  used_percent: number;
  written: number;
  projection: { years: number; at_least: boolean; bytes_per_day: number; days: number } | null;
  warn_years: number;
};

/** Every agent's workspace size, whether it is busy, how many processes it left running, and the disk's free space. */
export type WorkspaceSizes = {
  /** `busy`: in a run, so Clean can't remove its items. `processes`: how many an idle agent left running.
   * `notes_bytes`: what its notes/ + scratch/ take together, as last measured (when Loft starts, when its run ends, and after a sweep or clean). */
  agents: { id: string; name: string; bytes: number; busy: boolean; processes: number; notes_bytes: number }[];
  free_bytes: number | null;
  low_disk_bytes: number;
  /** Past this, an agent's notes/ + scratch/ get a warning: Settings → Disk's MB. */
  notes_warn_bytes: number;
  /** What Loft keeps on disk by category, biggest first, adding up to the total; past `loft_warn_bytes`, Needs you warns. */
  loft: LoftDisk;
  loft_warn_bytes: number;
  /** The shared Rust build cache: whether sccache is installed, what its cache takes, and its cap. */
  sccache: { installed: boolean; bytes: number; limit_bytes: number };
} & MeasuredSizes;

/** The sizes are the last measured: when the oldest shown was (null: just now), and whether old ones are being
 * measured again (asked again once done, they show the new ones). */
/** Settings → Disk's categories: the agents' Simulator devices and DerivedData only on the Mac. */
export type DiskCategoryKey = "devices" | "clones" | "scratch" | "transcripts" | "models" | "other_lofts" | "derived" | "build" | "loft_ci" | "notes";
export type LoftDisk = { total_bytes: number; categories: { key: DiskCategoryKey; bytes: number }[] };

export type MeasuredSizes = { measured_at: string | null; measuring: boolean };
/** A process an idle agent left running, listed in Clean; `age_secs` is how long ago it started. */
export type LeftProcess = { pid: number; command: string; age_secs: number };
/** What a clean leaves, and why; `rel` is inside the agent's workspace, empty for all of it. */
export type CleanSkip = { agent: string; rel: string; reason: string };
/** One thing Clean lists: a workspace's top-level item, or a folder inside a main clone. `path` is absolute; `command`
 * is the equivalent `rm -rf`, to read or copy (Loft removes by path); `changed` is its newest file's change. `label`
 * says why it starts unticked, `blocked` why it can't be ticked, and `opens` that it lists its own folders. */
export type CleanItem = {
  agent: string;
  path: string;
  rel: string;
  name: string;
  /** "mockups": a spec's mockups folder in Loft's storage, owned by no agent (`agent` is empty). "device": the agent's
   * Simulator device, on the Mac only: `path` is its folder, and deleting it erases its data (the device stays).
   * "transcripts": the agent's sessions but its current one, in one row: `path` is its transcripts folder, which stays.
   * "other_loft": another Loft's data folder on this machine, in Clean all only, owned by no agent and never ticked.
   * "loft_ci": Loft CI's checkout of a project, in Clean all only, owned by no agent: unticked while a Delivery of its
   * project is under way, locked while a CI run uses it. "ci_output": the files a CI run built and kept for the
   * reviewers, in Clean all only, owned by no agent: unticked while its ticket is open, locked while the CI run runs. */
  kind: "clone" | "worktree" | "build" | "folder" | "file" | "symlink" | "mockups" | "derived" | "device" | "transcripts" | "other_loft" | "loft_ci" | "ci_output";
  bytes: number;
  changed: string;
  command: string;
  label: string;
  note: string;
  warning: string;
  ticked: boolean;
  blocked: string;
  opens: boolean;
  /** Sent with `defer=1`: locked ("Checking git…") until `cleanCheck` says safe; the table asks for it. */
  to_check?: boolean;
  /** Locked because the git check couldn't tell ("Can't confirm…", "Can't check…"), not for work it found. */
  doubt: boolean;
  /** What the git check that locks it found deleting it would lose, for Delete anyway; null when no check locks it. */
  loses?: Loses | null;
  /** The category of Settings → Disk it is in, which Clean filters by (`?category=`); "" for none. */
  category?: DiskCategoryKey | "";
};
/** What deleting a clone, worktree or folder of repos would lose, as the Check found it: one entry per repo with
 * something to lose (`repo` "" for a clone or worktree, its path in a folder), and whether a repo outside it borrows
 * its git objects. */
export type Loses = { repos: RepoLoses[]; lends: boolean };
export type RepoLoses = {
  repo: string;
  /** Commits not pushed (or that it can't confirm are, `doubt`) by branch, with the branch's last commit. */
  commits: { branch: string; count: number; tip: string; doubt: boolean }[];
  /** Files whose changes are only in the work tree, the first ones by name, and how many there are. */
  files: string[];
  files_count: number;
  stashes: number;
  tags: string[];
  ignored: string[];
  worktrees: string[];
  /** A remote that couldn't be reached, with git's error. */
  unreachable: { remote: string; error: string } | null;
  /** Why the Check couldn't look: anything in it may be lost. */
  unchecked: string | null;
};
/** Clean's Check of a clone or worktree: "safe" (clean and pushed), "unsafe" (unpushed commits or uncommitted
 * changes) or "unknown" (Loft wouldn't run git there, or commits it can't confirm are pushed), what to say, and what
 * deleting it would lose, for Delete anyway. */
export type GitCheck = { state: "safe" | "unsafe" | "unknown"; lines: string[]; loses?: Loses };
/** An item to delete anyway, with what its confirmation listed. */
export type CleanAnyway = { path: string; loses: Loses };
/** A clean's log, live while `running`: each removal (or its error), what was skipped, and the totals. */
export type CleanLog = {
  at: string | null;
  what: string;
  /** "Cleaning Loft Tester…" while running, then "Cleaned Loft Tester"; empty in an older log. */
  title?: string;
  running: boolean;
  /** A sweep's, not the user's clean: each has its own live log. Missing from older Loft versions. */
  sweep?: boolean;
  /** When it finished; missing while it runs and from older Loft versions. */
  ended_at?: string | null;
  /** `done` is what was done when it isn't a removal, like "Shut down" a Simulator device (`rel` is its name).
   * `anyway`: a Delete anyway, with what it lost, or "" (with `error`) when it was refused. */
  lines: { agent: string; path: string; rel: string; bytes: number; error: string | null; command: string; done?: string; anyway?: string }[];
  skipped: CleanSkip[];
  freed_bytes: number;
  removed: number;
  failed: number;
};

/** GitHub's rate limit as its last answers said (`reset` in Unix seconds), and Loft's requests this hour by source. */
export type GithubBudget = {
  resources: Record<string, { limit: number; remaining: number; used: number; reset: number }>;
  by_source: Record<string, { requests: number; not_modified: number }>;
  window_reset: number | null;
  /** The token's scopes as GitHub listed them (a classic token); null for a fine-grained or app token. An older
   *  server doesn't send it. */
  scopes?: string[] | null;
};

/** A Billing account's Included usage in Linux minutes and dollars: the plan GitHub says (`github`, when the token may
 *  read it), else the one the user picked (`chosen`), else Free (`presumed`). */
type IncludedUsage = { plan: PlanName; minutes: number; dollars: number; source: "github" | "chosen" | "presumed" };

/** A Billing account's (org or account) GitHub Actions minutes this month, in UTC, as Linux minutes and dollars: the
 *  minutes GitHub's billing took off the org's Included usage, its private repos' (`billing`, when the token has
 *  `admin:org`), or the sum of its private repos Loft knows
 *  (`repos`), against its Included usage, which resets at `resets_at`. */
export type ActionsAccount = {
  account: string;
  /** `Organization` or `User`; empty before any repo of it was read. */
  kind: string;
  minutes: number;
  dollars: number;
  source: "billing" | "repos";
  included: IncludedUsage;
  /** The minutes or the plan weren't read from GitHub. An older server doesn't send it. */
  estimate?: boolean;
  /** 00:00 UTC on the 1st of next month. */
  resets_at: string;
  /** An org's Actions budget on GitHub, when the token may read it and there is one: once the Included usage is used
   *  up the CI stops (`stops`), or GitHub charges up to `dollars`. An older server doesn't send it. */
  budget?: { stops: boolean; dollars: number } | null;
  repos: { repo: string; minutes: number; private: boolean }[];
};

/** The Billing accounts' months, with the plans to pick and their Included usage, a Linux minute's price and the
 *  runners' weights in words ("macOS jobs count 10.3×, Windows 1.67×"). An older server doesn't send the last three. */
export type ActionsAccounts = {
  month: string;
  accounts: ActionsAccount[];
  plans?: { plan: Exclude<PlanName, "other">; minutes: number; dollars: number }[];
  linux_dollars_per_minute?: number;
  weights?: string;
};

/** A plan to pick for a Billing account: one of GitHub's, or other minutes. */
type PlanChoice = { plan: Exclude<PlanName, "other"> } | { plan: "other"; minutes: number };

/** A project's repo minutes this month and its Billing account's month; `repo` is null when the project isn't on GitHub. */
export type ProjectActions =
  | { project: string; repo: null; why: string }
  | { project: string; repo: string; month: string; read: boolean; private: boolean | null; minutes: number; account: ActionsAccount };

/** What reading GitHub just did: per mirrored project, and why the others aren't mirrored. */
export type MirrorSync = {
  connected: boolean;
  /** The GitHub user of Loft's token; null when nothing is mirrored or it can't be read. */
  login?: string | null;
  projects: { project: string; repo: string; created: number; updated: number; error?: string }[];
  skipped: { project: string; reason: string }[];
};

/** Loft's https address on the tailnet (null when `tailscale serve` doesn't serve it), and the command that turns it on. */
export type Https = { url: string | null; host: string | null; command: string };
/** Windows and Linux: whether Loft is built with the voice engine, which tools that needs are here, and what to run for the rest. */
export type VoiceEngine = { on: boolean; built: boolean; cmake: boolean; libclang: boolean; compiler: boolean; command: string; size: string };

/** Whether this Mac can transcribe the web's voice, and whether cleanup runs on Apple's on-device model or on Haiku. */
export type VoiceStatus = { speech: { ready: boolean; text: string }; cleanup: { on_device: boolean; text: string }; whisper?: Whisper };
/** Windows and Linux only (a Mac has no `whisper`): the voice model that transcribes on this machine. */
export type WhisperModelId = "large-v3-turbo" | "small";
export type Whisper = {
  state: "not_installed" | "downloading" | "ready" | "failed" | "unavailable";
  model: WhisperModelId;
  /** 0 to 1, while downloading. */
  progress?: number;
  downloaded_bytes?: number;
  /** Why it failed, or (`unavailable`) why this build has no voice engine and what to run. */
  reason?: string;
  /** `ready`, and another model downloading (`progress`) or failed (`reason`): the ready one still transcribes. */
  switching?: { model: WhisperModelId; progress?: number; downloaded_bytes?: number; reason?: string } | null;
  models: { id: WhisperModelId; bytes: number; recommended: boolean; installed: boolean }[];
};

/** Whether macOS lets Loft into each guarded folder; `waiting`: a prompt is up on the Mac now. */
export type MacAccess = {
  items: { id: string; label: string; folder: string; state: "allowed" | "blocked" | "waiting" | "missing" }[];
  binary: string | null;
  adhoc_signed: boolean | null;
  /** The identity Loft is signed with, like "loft"; null when ad-hoc or unknown. */
  signed_by?: string | null;
  host: string | null;
};

export type SettingsView = {
  settings: Settings;
  github_token_set: boolean;
  /** Fields that only apply after a restart. */
  restart_fields: string[];
  /** Restart-only fields saved but not yet in effect. */
  pending_restart: string[];
  running_agents: number;
};

/** Whether the claude CLI is logged in (`GET /claude/login`). */
export type ClaudeLogin = { logged_in: boolean; account: string | null; plan: string | null; note: string | null; steps: string };

/** Claude plan limits, as in Claude Code's /usage. percent is 0–100. */
type UsageWindow = { key: string; label: string; percent: number; resets_at: string | null };
export type Usage = { windows: UsageWindow[]; error: string | null };

/** The Mac's hottest CPU die sensor and memory, sampled every 30 s. Null where it can't be read. */
export type SystemReading = {
  cpu_temp_c: number | null;
  level: "nominal" | "warm" | "hot" | null;
  /** Active + wired + compressed, like Activity Monitor's "Memory Used". */
  mem_used_bytes: number | null;
  mem_total_bytes: number | null;
  /** high at ≥ 80 % used, critical at ≥ 90 %. */
  mem_level: "nominal" | "high" | "critical" | null;
  sampled_at: string | null;
};

/** A folder suggested for the Projects folder: `label` is `path` with `~` for home; `repos` counts the git repos in it. */
export type FolderSuggestion = { path: string; label: string; repos: number };
export type Info = { projects_dir: string; storage_dir: string; github_token: boolean; version: string; platform: string; features: string[]; older_build?: OlderBuild | null };
/** start.sh's build failed and Loft runs the older build on disk (updater.rs): the short shas of the running build and
 *  of the checkout's HEAD, the build's first error lines, and the fix. */
export type OlderBuild = { running: string; head: string; error: string; fix: string; since: string };

/** One of a project's settings: its choices, Loft's default, its value and, once changed, when and by which agent (none: the user).
 *  A `branch` setting takes one of the repo's branches (`projectBranches`) instead of `choices`; empty is the repo's default branch.
 *  A `number` setting takes a whole number from `min` to `max`, in `unit`.
 *  A `merge_method` setting takes one of its `choices` that the repo allows (`projectMergeMethods`). */
type ProjectSettingBase = {
  key: string;
  label: string;
  help: string;
  choices: { value: string; label: string; help: string }[];
  changed: { at: string; agent: { id: string; name: string } | null } | null;
};
/** One role that can review each ticket: the project's agent in it (none when the team has none) and whether it does. */
export type ReviewerAgent = { id: string; name: string; avatar: Avatar };
/** A reviewer role in Project settings: the agent a Delivery of the project wakes in it, or, when that depends on the
 *  group delivering (the project is in more than one group), `groups` with each group's agent and no `agent`. */
export type ReviewerRow = { role: string; label: string; note: string; agent: ReviewerAgent | null; groups: { group: string; agent: ReviewerAgent | null }[] | null; on: boolean };
export type ProjectSetting =
  | (ProjectSettingBase & { kind: "choice" | "branch" | "merge_method"; default: string; value: string })
  | (ProjectSettingBase & { kind: "reviewers"; default: string[]; value: string[]; reviewers: ReviewerRow[] })
  | (ProjectSettingBase & { kind: "number"; default: number; value: number; min: number; max: number; unit: string })
  | (ProjectSettingBase & { kind: "locks"; default: string[]; value: string[]; shared: import("./ciLocks").SharedLock[]; max: number; max_length: number });
/** One entry of the Component registry: what an agent can `show` (`agents`), or a card only Loft places. Its
 * fields are its data's, in words, required ones first. */
export type RegistryComponent = {
  name: string;
  title: string;
  purpose: string;
  agents: boolean;
  example: unknown;
  fields: { name: string; type: string; optional: boolean; description: string | null }[];
};
/** A project's settings, and how its Deliveries are checked (`ci`: the CI mode row's state). */
export type ProjectSettingsView = { project: string; settings: ProjectSetting[]; ci?: import("./ciMode").CiModeView };
/** The team defaults new agents of a project start on, shown together with "Apply to the team now". */
export const TEAM_SETTINGS = ["team_model", "team_effort", "team_subagent_model"];
export type ProjectBranches = { repo: string; default_branch: string; branches: string[] };
/** The merge methods a project's repo allows on GitHub, and the one its PRs' Merge uses. */
export type ProjectMergeMethods = { repo: string; allowed: string[]; method: string };

export type HarnessId = "claude" | "codex";

/** A model a harness offers, and the efforts it takes (lightest first; none: it takes none). */
export type HarnessModel = { id: string; label: string; description: string; efforts: string[] };

/** A CLI an agent's runs can go through, whether it's on this machine, and its models. */
export type Harness = { id: HarnessId; label: string; installed: boolean; models: HarnessModel[] };

/** The agent's harness: Claude Code unless it says Codex (older servers say nothing). */
export const harnessOf = (a: Pick<Agent, "harness">): HarnessId => (a.harness === "codex" ? "codex" : "claude");

async function req<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(`/api${path}`, {
    method,
    headers: body !== undefined ? { "content-type": "application/json" } : undefined,
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  return answer<T>(res);
}

/** A response's JSON, or its `error` thrown. */
async function answer<T>(res: Response): Promise<T> {
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error((data as any).error ?? `${res.status} ${res.statusText}`);
  return data as T;
}

/** A grill request's error as text for the user: the 409 codes the server sends when the round was sent or the
 * interview ended elsewhere. Same list as the app's `LoftStore.grillFailure`. */
export function grillError(e: unknown) {
  const m = errorText(e);
  if (m === "grill_closed") return "This interview has already ended.";
  if (m === "round_closed" || m === "question_closed") return "This round was already sent.";
  return m;
}

/** A booted simulator; `agent` is the agent whose device it is, null for one the user booted. */
export type Simulator = { udid: string; name: string; runtime: string; agent: { id: string; name: string } | null };
/** Points are fractions of the screen, 0–1. */
export type SimulatorInput =
  | { action: "tap"; x: number; y: number }
  | { action: "swipe"; x: number; y: number; x2: number; y2: number; duration: number }
  | { action: "type"; text: string }
  | { action: "key"; code: number }
  | { action: "button"; name: "home" | "lock" };

export type AgentCommand = { name: string; description: string; tag: "passthrough" | "loft" | "terminal"; reason: string | null };

export const api = {
  simulators: () => req<{ interactive: boolean; devices: Simulator[]; error?: string }>("GET", "/simulator"),
  simulatorInput: (udid: string, input: SimulatorInput) => req<{ ok: boolean }>("POST", "/simulator/input", { udid, ...input }),
  info: () => req<Info>("GET", "/info"),
  /** Hosted, in an org (org.rs): `on` is false everywhere else. */
  org: () => req<import("./org").Org>("GET", "/hosted/org"),
  shareAgent: (id: string, shared: boolean) => req<Agent>("POST", `/agents/${encodeURIComponent(id)}/share`, { shared }),
  update: () => req<UpdateStatus>("GET", "/update"),
  usage: () => req<Usage>("GET", "/usage"),
  system: () => req<SystemReading>("GET", "/system"),
  diskWrites: () => req<DiskWrites>("GET", "/disk-writes"),
  /** Lists a fixed set of macOS-guarded folders; can show macOS's prompts on the Mac. */
  claudeLogin: () => req<ClaudeLogin>("GET", "/claude/login"),
  claudeLoginTerminal: () => req<{ ok: boolean }>("POST", "/claude/login/terminal"),
  macAccess: () => req<MacAccess>("POST", "/system/mac-access"),
  /** Adds a chunk of a Talk session's audio (16 kHz mono 16-bit PCM) and returns the text of all of it so far; the
   * final chunk ends the session. */
  transcribe: async (session: string, audio: Uint8Array, final: boolean): Promise<{ text: string; final: boolean }> => {
    const res = await fetch(`/api/voice/transcribe?session=${encodeURIComponent(session)}${final ? "&final=true" : ""}`, {
      method: "POST",
      headers: { "content-type": "application/octet-stream" },
      body: audio as BodyInit,
    });
    return answer<{ text: string; final: boolean }>(res);
  },
  /** Tidies a dictation; the original comes back (`cleaned: false`) when it can't. */
  voiceClean: (text: string) => req<{ text: string; cleaned: boolean }>("POST", "/voice/clean", { text }),
  /** Asks Tailscale whether it serves Loft over https. */
  https: () => req<Https>("GET", "/system/https"),
  /** Checks the transcriber and the on-device model now. */
  /** Windows and Linux: the engine's build. `voiceEngineSet(true)` rebuilds and restarts Loft (the tools must be there). */
  voiceEngine: () => req<VoiceEngine>("GET", "/voice/engine"),
  voiceEngineSet: (on: boolean) => req<VoiceEngine>("PUT", "/voice/engine", { on }),
  voiceStatus: () => req<VoiceStatus>("GET", "/voice/status"),
  /** Windows and Linux: downloads a voice model (resuming a part), chooses it once installed, cancels or removes it. */
  voiceDownload: (model: WhisperModelId) => req<Whisper>("POST", "/voice/model/download", { model }),
  voiceCancel: () => req<Whisper>("POST", "/voice/model/cancel"),
  voiceChoose: (model: WhisperModelId) => req<Whisper>("PUT", "/voice/model", { model }),
  voiceRemove: () => req<Whisper>("DELETE", "/voice/model"),
  settings: () => req<SettingsView>("GET", "/settings"),
  /** The Component registry, for Settings → Components. */
  components: () => req<RegistryComponent[]>("GET", "/components"),
  /** github_token: undefined keeps the saved token, "" removes it. */
  saveSettings: (s: Omit<Settings, "github_token" | "backup_dir"> & { github_token?: string; backup_dir?: string }) => req<SettingsView>("PUT", "/settings", s),
  /** The project's option "the Lead can start and resume Deliveries", its limits and the log of changes. */
  leadDelivery: (project: string) => req<LeadDeliveryView>("GET", `/projects/lead-delivery?project=${encodeURIComponent(project)}`),
  saveLeadDelivery: (project: string, change: Partial<LeadDeliveryOptions>) => req<LeadDeliveryView>("PUT", "/projects/lead-delivery", { project, ...change }),
  restart: () => req<{ ok: boolean }>("POST", "/restart"),
  /** "Update to <sha>": installs the commit an update from another branch offers; refused once the branch moved on. */
  installUpdate: (sha: string) => req<{ ok: boolean }>("POST", "/update/install", { sha }),
  herdrStatus: () => req<HerdrStatus>("GET", "/herdr"),
  /** Builds the client, links Loft's plugin into this machine's Herdr and opens the agents' tabs. */
  herdrSetup: () => req<{ ok: boolean; done: string[]; message: string }>("POST", "/herdr/setup"),
  backups: () => req<BackupStatus>("GET", "/backups"),
  workspaces: () => req<WorkspaceSizes>("GET", "/workspaces"),
  /** What Clean on one agent, or Clean all, lists: each workspace's top-level items. */
  cleanPreview: (agent?: string) => req<{ items: CleanItem[] } & MeasuredSizes>("GET", agent ? `/workspaces/clean/preview?defer=1&agent=${encodeURIComponent(agent)}` : "/workspaces/clean/preview?defer=1"),
  /** The folders in `rel` inside one of the agent's main clones. */
  cleanFolders: (agent: string, rel: string) => req<{ items: CleanItem[] }>("GET", `/workspaces/clean/folders?agent=${encodeURIComponent(agent)}&rel=${encodeURIComponent(rel)}`),
  /** Runs Clean's read-only git check in one of the agent's clones or worktrees; only on the user's click. */
  cleanCheck: (agent: string, rel: string) => req<GitCheck>("POST", "/workspaces/clean/check", { agent, rel }),
  /** Removes the previewed folders the user kept ticked. */
  clean: (agent: string | undefined, paths: string[], anyway: CleanAnyway[] = []) => req<CleanLog>("POST", "/workspaces/clean", { agent, paths, anyway }),
  /** The running or last clean's log, the daily sweep's included. */
  /** `sweep`: that kind's own log, a sweep's or the user's clean's; without, the user's running clean, else the latest. */
  cleanLog: (sweep?: boolean) => req<CleanLog>("GET", sweep === undefined ? "/workspaces/log" : `/workspaces/log?sweep=${sweep}`),
  /** What each idle agent left running, by agent id. */
  leftRunning: () => req<Record<string, LeftProcess[]>>("GET", "/workspaces/processes"),
  /** Stops what an agent not in a run left running (409 when it is in one). */
  stopLeftRunning: (agent: string) => req<{ stopped: number }>("POST", `/workspaces/${agent}/stop-processes`),
  backUpNow: () => req<BackupStatus>("POST", "/backups"),
  githubBudget: () => req<GithubBudget>("GET", "/github/budget"),
  actionsAccounts: () => req<ActionsAccounts>("GET", "/actions/accounts"),
  /** Picks a Billing account's plan, or none with null (Free is presumed). */
  setActionsPlan: (account: string, plan: PlanChoice | null) => req<ActionsAccounts>("PUT", `/actions/accounts/${encodeURIComponent(account)}`, plan ?? { plan: null }),
  projectActions: (project: string) => req<ProjectActions>("GET", `/actions/project?project=${encodeURIComponent(project)}`),
  repos: (refresh = false) => req<Repo[]>("GET", `/repos${refresh ? "?refresh=true" : ""}`),
  /** Whether `name` can be a new Project: the fixed name, where it goes, and why it can't. */
  checkProjectName: (name: string) => req<import("./newProject").NameCheck>("GET", `/projects/check?name=${encodeURIComponent(name)}`),
  /** Creates the Project's folder, gives it to the Lead and starts the grill on it. */
  createProject: (b: { name: string; idea: string; lead_id: string }) =>
    req<{ ok: boolean; project: { name: string; path: string }; agent_id: string; session_id: string | null }>("POST", "/projects", b),
  github: (refresh = false) => req<Record<string, GithubInfo>>("GET", `/repos/github${refresh ? "?refresh=true" : ""}`),
  /** A Project page's last 30 commits and the contributors of the last 30 days, most commits first. */
  activity: (name: string) => req<{ commits: Commit[]; contributors: Contributor[] }>("GET", `/repos/${encodeURIComponent(name)}/activity`),
  /** Folders for what's typed in Settings → Projects folder: the typed parent's, then the ones found by name in home. */
  suggestFolders: (q: string) => req<FolderSuggestion[]>("GET", `/folders/suggest?q=${encodeURIComponent(q)}`),
  /** The Agent templates, their instructions filled in for `project` ("" before one is picked). */
  agentTemplates: (project: string) => req<AgentTemplate[]>("GET", `/agent-templates?project=${encodeURIComponent(project)}`),
  projectSettings: (project: string) => req<ProjectSettingsView>("GET", `/project-settings?project=${encodeURIComponent(project)}`),
  setProjectSetting: (project: string, key: string, value: string | string[] | number) => req<ProjectSettingsView>("PUT", "/project-settings", { project, key, value }),
  /** Asks Loft's own agent `loft` to set up an agent in a reviewer role the project's team has no one in. */
  /** Gives the agents whose main project it is the project's team defaults that are set; `applied` names the ones it changed. */
  applyTeamDefaults: (project: string) => req<ProjectSettingsView & { applied: { id: string; name: string }[] }>("POST", "/project-settings/apply-team", { project }),
  projectBranches: (project: string) => req<ProjectBranches>("GET", `/project-settings/branches?project=${encodeURIComponent(project)}`),
  projectMergeMethods: (project: string) => req<ProjectMergeMethods>("GET", `/project-settings/merge-methods?project=${encodeURIComponent(project)}`),
  projectLabels: (project: string) => req<{ repo: string; labels: string[] }>("GET", `/project-settings/labels?project=${encodeURIComponent(project)}`),
  loftflow: (project: string) => req<LoftFlowView>("GET", `/projects/loftflow?project=${encodeURIComponent(project)}`),
  setLoftflow: (project: string, steps: FlowStep[], from?: string) => req<LoftFlowView>("PUT", "/projects/loftflow", { project, steps, from }),
  removeLoftflow: (project: string) => req<LoftFlowView>("DELETE", `/projects/loftflow?project=${encodeURIComponent(project)}`),
  draftLoftflow: (project: string, text: string) => req<{ lead: { id: string; name: string; avatar: Avatar } }>("POST", "/projects/loftflow/draft", { project, text }),
  /** A group's LoftFlow (#1187): read, saved and removed by the group's name. */
  groupLoftflow: (group: string) => req<LoftFlowView>("GET", `/projects/loftflow?group=${encodeURIComponent(group)}`),
  setGroupLoftflow: (group: string, steps: FlowStep[], follow: string[] = []) => req<LoftFlowView>("PUT", "/projects/loftflow", { group, steps, follow }),
  removeGroupLoftflow: (group: string) => req<LoftFlowView>("DELETE", `/projects/loftflow?group=${encodeURIComponent(group)}`),
  draftGroupLoftflow: (group: string, text: string) => req<{ lead: { id: string; name: string; avatar: Avatar } }>("POST", "/projects/loftflow/draft", { group, text }),
  decideLoftflow: (id: number, decision: "approve" | "reject") => req<LoftFlowView>("POST", `/projects/loftflow/proposals/${id}`, { decision }),

  agents: () => req<Agent[]>("GET", "/agents"),
  /** Only what the ⌘J shortcut reads; see docs/needs-you-api.md for the whole item. */
  needsYou: () => req<{ items: { agent: { id: string; name: string } | null }[] }>("GET", "/needs-you"),
  /** The whole Needs you list, for its page and the top bar's counter. */
  needsYouList: () => req<NeedsYouList>("GET", "/needs-you"),
  /** Marks the Needs you items shown as seen, for every client: the counter stops counting them. */
  needsYouSeen: (ids: string[]) => req<{ ok: boolean; new: number; new_urgent: number }>("POST", "/needs-you/seen", { ids }),
  /** Done on these items (the ones shown) that still offer it, in one call; returns how many it cleared. */
  needsYouClearAll: (ids: string[]) => req<{ ok: boolean; cleared: number }>("POST", "/needs-you/dismiss-all", { ids }),
  /** Sends one of a Needs you item's actions as the item gives it; its path starts with `/api`. */
  needsYouCall: (a: NeedsYouAction, body?: Record<string, unknown>) =>
    req<{ delivered_to?: unknown; busy?: boolean }>(a.method ?? "POST", (a.path ?? "").replace(/^\/api(?=\/)/, ""), body ?? a.body ?? {}),
  agentsSummary: () => req<AgentsSummary>("GET", "/agents/summary?totals=true"),
  /** The Home's Stats tab: this calendar week and the 11 before it. */
  weekStats: () => req<import("./weekStats").WeekStats>("GET", "/stats/weeks"),
  /** Loft Recap (#1291): counts and names for the last 2 weeks, this month or this year. */
  recap: (period: import("./recap").Period, projects?: { name: string; as?: string }[]) =>
    req<import("./recap").Recap>("GET", `/recap?period=${period}${projects ? `&projects=${encodeURIComponent(JSON.stringify(projects))}` : ""}`),
  /** The Recap's checklist (#1294): every Loft project, with whether it's private or an organisation's. */
  recapProjects: () => req<import("./recap").RecapProject[]>("GET", "/recap/projects"),
  createAgent: (a: Partial<Agent>) => req<Agent & { notice?: string }>("POST", "/agents", a),
  reorderAgents: (ids: string[]) => req<{ ok: boolean }>("PUT", "/agents/order", { ids }),
  harnesses: () => req<Harness[]>("GET", "/harnesses"),
  updateAgent: (id: string, a: Partial<Agent>) => req<Agent & { notice?: string }>("PATCH", `/agents/${id}`, a),
  /** What deleting the agent with its workspace would free. */
  workspaceSize: (id: string) => req<{ bytes: number }>("GET", `/agents/${id}/workspace-size`),
  deleteAgent: (id: string, purge: boolean) => req<{ ok: boolean }>("DELETE", `/agents/${id}?purge_files=${purge}`),
  messages: (id: string) => req<Message[]>("GET", `/agents/${id}/messages?limit=400`),
  /** `taskId` attaches a task: the agent gets its title, status and latest note with the message. `replyTo`: the id
   * of the message in this chat it replies to, which the agent gets quoted first. */
  send: (id: string, text: string, images: string[] = [], taskId?: string, replyTo?: number, files: AttachedFile[] = []) =>
    req<{ ok: boolean; queued: boolean }>("POST", `/agents/${id}/messages`, {
      text, images, ...(files.length ? { files: files.map(({ file, name }) => ({ file, name })) } : {}), ...(taskId ? { meta: { task_id: taskId } } : {}), ...(replyTo != null ? { reply_to: replyTo } : {}),
    }),
  /** "Set up the team with lofty" on an end-of-planning card, or "Ask lofty for a Designer" under a UI grill: sends its setup message once. */
  sendTeamSetup: (id: string, messageId: number) =>
    req<{ ok: boolean; duplicate?: boolean; message: Message }>("POST", `/agents/${id}/messages/${messageId}/team-setup`),
  /** "UI grill" on an end-of-planning card's spec `entry` (0 the top one, then `more`'s): starts the Designer's UI grill, once. */
  startUiGrill: (id: string, messageId: number, entry: number) =>
    req<{ ok: boolean; duplicate?: boolean; message: Message }>("POST", `/agents/${id}/messages/${messageId}/ui-grill?entry=${entry}`),
  /** "Start delivery" on an end-of-planning card: starts the spec's first ready ticket on the team's Dev, once. */
  startDelivery: (id: string, messageId: number, repo: string, spec: number, initGit = false) =>
    req<{ ok: boolean; needs_git?: boolean; dir?: string; message: Message }>("POST", `/agents/${id}/messages/${messageId}/start-delivery?repo=${encodeURIComponent(repo)}&spec=${spec}${initGit ? "&init_git=true" : ""}`),
  /** Where a Delivery stands: for a plan kept in Loft, "ready" means Merge can run. */
  deliveryState: (repo: string, spec: number) =>
    req<{ state: string; local: boolean; branch: string; base: string }>("GET", `/deliveries/state?repo=${encodeURIComponent(repo)}&spec=${spec}`),
  /** Merge for a plan kept in Loft: its spec branch into the project's checked-out base, when the tree is clean. */
  mergeDelivery: (repo: string, spec: number) => req<{ ok: boolean; message: string }>("POST", "/deliveries/merge", { repo, spec }),
  /** Resume on a chat card: a stalled or paused Delivery (or one waiting for the user) carries on. */
  resumeDelivery: (repo: string, spec: number) => req<{ ok: boolean; message: string }>("POST", "/deliveries/resume", { repo, spec }),
  /** Skip design on a chat card: the ticket that waits for the design is built without one, at once. `ticket` left out
   *  skips a standalone ticket's own, or on a spec every ticket that waits. */
  skipDesign: (repo: string, spec: number, ticket?: number) => req<IssueDelivery & { ok: boolean; message: string }>("POST", "/deliveries/skip-design", { repo, spec, ticket }),
  /** Reopen delivery on a chat card: a done Delivery builds the tickets published since; its spec PR goes back to draft. */
  reopenDelivery: (repo: string, spec: number) => req<{ ok: boolean; message: string }>("POST", "/deliveries/reopen", { repo, spec }),
  /** Stores a pasted image for the next message; send its `file` in `send`'s images. With `name`, a file of a type
   *  Settings allows, sent in `send`'s files. */
  upload: async (id: string, image: Blob, name?: string) => {
    const res = await fetch(`/api/agents/${id}/uploads${name ? `?name=${encodeURIComponent(name)}` : ""}`, { method: "POST", body: image });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(data.error ?? `${res.status} ${res.statusText}`);
    return data as { file: string };
  },
  uploadUrl: (id: string, file: string) => `/api/agents/${id}/uploads/${file}`,
  clearMessages: (id: string) => req("DELETE", `/agents/${id}/messages`),
  run: (id: string) => req("POST", `/agents/${id}/run`),
  stop: (id: string) => req("POST", `/agents/${id}/stop`),
  /** What the agent's CLI offers (Loft's own commands, then the CLI's by name), each tagged with how it runs. */
  commands: (id: string) => req<AgentCommand[]>("GET", `/agents/${id}/commands`),
  /** The user has seen this chat: clears its Unread reply in every browser. */
  markRead: (id: string) => req<Agent>("POST", `/agents/${id}/read`),
  /** Takes an agent's message back out of the queue before a run takes it; `ok` is false when one already did. */
  cancelQueued: (agent: string, message: number) => req<{ ok: boolean }>("POST", `/agents/${agent}/messages/${message}/cancel`),
  /** Send now: the user's queued message into the agent's run in progress; `ok` is false when it stays queued (the run is ending, or takes no input). */
  sendNow: (agent: string, message: number) => req<{ ok: boolean }>("POST", `/agents/${agent}/messages/${message}/send-now`),
  /** Goal active's button: sends `/goal clear` as the user's message, into the run in progress when there is one. */
  clearGoal: (agent: string) => req<{ ok: boolean; message: Message | null }>("POST", `/agents/${agent}/goal/clear`),
  /** Stops a run that waits or went quiet; queued messages are kept and run next. */
  tasks: () => req<Task[]>("GET", "/issues"),
  /** Reads the projects' GitHub issues now; new and changed ones arrive as task events. */
  syncIssues: () => req<MirrorSync>("POST", "/issues/sync", {}),
  pushStatus: () => req<PushStatus>("GET", "/push"),
  configurePush: (b: { key_id?: string; team_id?: string; bundle_id?: string; key_p8?: string; remove_key?: boolean; relay_key?: string; remove_relay_key?: boolean; relay_url?: string }) =>
    req<PushStatus>("PUT", "/push", b),
  /** Asks the relay for a one-time code; `url` is the portal page that allows it. The key is collected by the backend. */
  pushSignIn: () => req<{ url: string; confirm: string | null }>("POST", "/push/signin"),
  devices: () => req<PushDevice[]>("GET", "/devices"),
  testPush: (token: string) => req<{ ok: boolean }>("POST", `/devices/${token}/test`),
  removeDevice: (token: string) => req<{ ok: boolean }>("DELETE", `/devices/${token}`),
  taskPlan: (id: string) => req<TaskPlan>("GET", `/issues/${id}/plan`),
  taskComments: (id: string) => req<TaskComment[]>("GET", `/issues/${id}/comments?limit=200`),
  /** `send`: deliver to the task's agent (else a private note); `github`: post it on the mirrored issue too, after approval;
   * `reopen`: run a finished task again with it (a failed one always runs again); `agent_id`: on a task with nobody on it,
   * hand it to this agent; `question`: the question it answers (`Task.asked.item`), refused once that one isn't open. */
  commentTask: (id: string, text: string, opts: { send: boolean; github: boolean; reopen: boolean; agent_id?: string; question?: string }) =>
    req<{ comment: TaskComment | null; queued?: boolean; delivered_to?: string | null; task?: Task }>("POST", `/issues/${id}/comments`, {
      text,
      client_id: newId(),
      ...opts,
    }),
  createTask: (t: Partial<Task> & { title: string }) => req<Task>("POST", "/issues", { ...t, id: newId() }),
  updateTask: (id: string, p: Partial<Omit<Task, "owner">> & { owner?: string | null }) => req<Task>("PATCH", `/issues/${id}`, p),
  runTask: (id: string, agentId?: string, note = "") => req<{ task: Task; queued: boolean }>("POST", `/issues/${id}/execute`, { agent_id: agentId, note }),
  /** A Follow-up's severity, from its page. */
  setSeverity: (id: string, severity: string) => req<Task>("PATCH", `/issues/${id}`, { severity }),
  /** Dismiss a Follow-up: it closes as not planned, with the reason given (maybe none). */
  dismissFollowUp: (id: string, reason: string) => req<Task>("POST", `/issues/${id}/dismiss`, { reason }),
  /** Start delivery on a Follow-up (#740): the project's Lead checks it and rewrites it as a ticket. Pressed again while the
   *  Lead has it, `duplicate` and nobody else is woken. */
  startFollowUp: (id: string) => req<{ ok: boolean; duplicate: boolean; rewriting: boolean; agent_id: string; agent_name: string; task: Task }>("POST", `/issues/${id}/start-delivery`),
  /** The specs Fix in this Delivery offers for a Follow-up (#741): none when no spec of its project has its PR open. */
  fixChoices: (id: string) => req<{ choices?: FixChoice[] }>("GET", `/issues/${id}/fix-choices`),
  /** Fix in this Delivery (#741): the project's Lead checks it and adds it as one more ticket of spec #`spec`. */
  fixFollowUp: (id: string, repo: string, spec: number) => req<{ ok: boolean; duplicate: boolean; rewriting: boolean; agent_id: string; agent_name: string; task: Task }>("POST", `/issues/${id}/fix-in-delivery`, { repo, spec }),
  cancelTask: (id: string, stopRun: boolean) => req<{ task: Task; stopped: boolean }>("POST", `/issues/${id}/cancel`, { stop_run: stopRun }),
  deleteTask: (id: string) => req<{ ok: boolean }>("DELETE", `/issues/${id}`),
  /** Publish to GitHub: creates the GitHub issue for a Loft-only issue and links them. */
  publishTask: (id: string) => req<Task>("POST", `/issues/${id}/publish`),
  /** Closed on GitHub while being worked on: go on, and reopen it there. */
  keepWorking: (id: string) => req<Task>("POST", `/issues/${id}/keep-working`, {}),
  /** The user opened the issue: a finished one's result to look at leaves Needs you, on every client. */
  issueOpened: (id: string) => req<{ ok: boolean; cleared: number }>("POST", `/issues/${id}/opened`, {}),
  /** A standalone ticket's or a spec's Delivery: whether it started, who has it, its PR and a spec's tickets; null when it has none. */
  /** Every spec's Delivery in one read, for the Issues page's spec views. */
  deliverySummaries: () => req<import("./specViews").DeliverySummary[]>("GET", "/deliveries/summary"),
  /** The Home's Live work: the Deliveries under way in every project, the agents running outside one, the idle ones. */
  liveWork: () => req<import("./liveWork").LiveWork>("GET", "/deliveries/live"),
  issueDelivery: (id: string) => req<IssueDelivery | null>("GET", `/issues/${id}/delivery`),
  /** A CI run of Loft CI, with each command's result and duration, and the logs of the commands `logs` lists by index
   *  (every one's when null). */
  loftCiRun: (id: string, logs: number[] | null = null) =>
    req<{ run: import("./loftCi").CiRun }>("GET", `/loft-ci/runs/${encodeURIComponent(id)}${logs ? `?logs=${logs.join(",")}` : ""}`),
  /** Cancel and run again: cancels a CI run that runs and asks for another of the same commit, the next to start. */
  runLoftCiAgain: (id: string) => req<{ ok: boolean; run_id: string | null }>("POST", `/loft-ci/runs/${encodeURIComponent(id)}/run-again`),
  /** Loft CI's whole queue: the CI slots, the runs running and those that wait, of every project. */
  loftCiQueue: () => req<import("./loftCi").CiQueueView>("GET", "/loft-ci/queue"),
  /** The CI slots alone, saved at once. */
  saveCiSlots: (ci_slots: number) => req<SettingsView>("PUT", "/settings", { ci_slots }),
  /** Whether a project has Loft CI, and the CI recipe on its base branch. */
  loftCiRecipe: (project: string) => req<import("./loftCi").CiRecipe>("GET", `/loft-ci/recipe?project=${encodeURIComponent(project)}`),
  /** A project's CI runs of the last 30 days: the time lost, its flaky checks and each command's usual time. */
  loftCiHistory: (project: string) => req<import("./loftCi").CiHistory>("GET", `/loft-ci/history?project=${encodeURIComponent(project)}`),
  /** "Start delivery" on a standalone ticket or a spec: its branch, its draft PR and the team's Dev, once. `group`: the
   *  group picked to deliver it, when the Delivery's read lists `groups`. */
  startIssueDelivery: (id: string, group?: string) => req<IssueDelivery & { ok: boolean; duplicate: boolean; ticket: number }>("POST", `/issues/${id}/start-delivery${group ? `?group=${encodeURIComponent(group)}` : ""}`),
  /** Resume on a stalled or paused Delivery: Loft checks what was done meanwhile, then wakes only the agent its step waits on. */
  resumeIssueDelivery: (id: string) => req<IssueDelivery & { ok: boolean; message: string }>("POST", `/issues/${id}/resume-delivery`),
  /** Skip design on a standalone ticket's issue, or on a spec's page every ticket that waits: built without a design, at
   *  once (on Start delivery, before it). */
  skipIssueDesign: (id: string) => req<IssueDelivery & { ok: boolean; message: string }>("POST", `/issues/${id}/skip-design`),
  /** Take over on a spec someone else owns: you become the Owner of the spec and its open tickets on GitHub, so this Loft delivers it. */
  takeOverSpec: (id: string) => req<{ ok: boolean; already: boolean; owner: string; previous: string | null; mockups_elsewhere: boolean; message: string }>("POST", `/issues/${id}/take-over`, {}),
  /** Pause on a running Delivery: Loft stops the run working on it and sends no more wakes until Resume. */
  pauseIssueDelivery: (id: string) => req<IssueDelivery & { ok: boolean; message: string }>("POST", `/issues/${id}/pause-delivery`),
  /** Reopen a done Delivery for tickets published since: its spec PR goes back to draft, and the Lead (or Dev) is woken. */
  reopenIssueDelivery: (id: string) => req<IssueDelivery & { ok: boolean; message: string }>("POST", `/issues/${id}/reopen-delivery`),
  /** Posts a Loft comment on the GitHub issue, with `text` instead when you edited it. */
  approveComment: (id: string, cid: number, text?: string) => req<TaskComment>("POST", `/issues/${id}/comments/${cid}/approve`, text === undefined ? {} : { text }),
  keepComment: (id: string, cid: number) => req<TaskComment>("POST", `/issues/${id}/comments/${cid}/keep`, {}),
  /** The agent's open interview, or null. */
  grill: (id: string) => req<GrillSession>("GET", `/agents/${id}/grill`).catch(() => null),
  /** `note`, with "send": the Round note that goes with the round. */
  grillCommand: (sessionId: string, command: "send" | "decide" | "pause" | "resume" | "end", questionId?: string, note?: { text: string; images: string[] }) =>
    req<{ ok: boolean; session: GrillSession }>("POST", `/grill/${sessionId}/command`, { command, question_id: questionId, client_id: newId(), note }),
  /** Holds an answer to a round question (Loft doesn't run the agent until the round is sent). "Yes" accepts the recommendation. */
  /** Holds an answer to one question of the open round; with `discuss`, it is a comment for the agent instead of a decision. */
  grillAnswer: (agentId: string, sessionId: string, questionId: string, text: string, discuss = false, images: string[] = []) =>
    req<{ ok: boolean }>("POST", `/agents/${agentId}/messages`, { text, images, meta: { grill: { role: "answer", session_id: sessionId, question_id: questionId, discuss } } }),
  /** Asks a Planning agent for a grill; the backend opens the session. */
  grillStart: (agentId: string, text: string, images: string[] = []) =>
    req<{ ok: boolean }>("POST", `/agents/${agentId}/messages`, { text, images, client_id: newId(), meta: { grill: { role: "start_request" } } }),
  /** `/grill-ui <topic>`: starts a UI grill on that free topic in this agent's chat, or on the team's Designer; `busy`
   *  when that Designer is in another grill and nothing started. The backend opens the session; `images` go with its
   *  start to whichever agent runs it. */
  uiGrillStart: (agentId: string, topic: string, images: string[] = []) =>
    req<{ ok: boolean; duplicate?: boolean; busy?: boolean; agent_id?: string }>("POST", `/agents/${agentId}/ui-grill`, { topic, images, client_id: newId() }),
  restartRun: (id: string) => req("POST", `/agents/${id}/restart`),
  resetSession: (id: string) => req<Agent>("POST", `/agents/${id}/reset-session`),
  loopStart: (id: string, interval: string, prompt: string) => req<{ ok: boolean }>("POST", `/agents/${id}/loop`, { interval, prompt }),
  scheduleAdd: (id: string, text: string) => req<{ ok: boolean }>("POST", `/agents/${id}/schedules`, { text }),
  heartbeats: (id: string) => req<{ beats: Beat[] }>("GET", `/agents/${id}/heartbeats`),
  heartbeatCheck: (id: string) => req<{ changed: string[]; failed: string[] }>("POST", `/agents/${id}/heartbeat/check`),
  wakeToggle: (id: string, wid: string, enabled: boolean) => req<{ ok: boolean }>("POST", `/agents/${id}/wakes/${wid}`, { enabled }),
  probeToggle: (id: string, pid: string, enabled: boolean) => req<{ ok: boolean }>("POST", `/agents/${id}/probes/${pid}`, { enabled }),
  forgetCommand: (id: string, command: string) => req<{ ok: boolean }>("DELETE", `/agents/${id}/approved-commands`, { command }),
  scheduleCancel: (id: string, sid: string) => req<{ ok: boolean }>("DELETE", `/agents/${id}/schedules/${sid}`),
  agentCommand: (id: string, name: string, arg: string) => req<{ text: string }>("POST", `/agents/${id}/command`, { name, arg }),
  loopStop: (id: string) => req<{ ok: boolean }>("DELETE", `/agents/${id}/loop`),
  compact: (id: string, instructions: string) => req<{ ok: boolean }>("POST", `/agents/${id}/compact`, { instructions }),
  sessions: (id: string) => req<{ sessions: PastSession[]; current: string | null }>("GET", `/agents/${id}/sessions`),
  resumeSession: (id: string, sessionId: string) => req<Agent>("POST", `/agents/${id}/resume-session`, { session_id: sessionId }),
  /** Redraw: the agent draws a new sticker in a quiet run; it arrives with the agent event. */
  redrawAvatar: (id: string) => req<{ ok: boolean }>("POST", `/agents/${id}/avatar/redraw`),
  saveMessage: (agentId: string, messageId: number, title: string, tag: string) =>
    req<SavedItem>("POST", "/saved", { agent_id: agentId, message_id: messageId, title, tag }),
  /** The list: each item's Components by name only (their data can be large); `savedItem` has them whole. */
  savedList: (q = "", tag = "") => req<{ items: SavedListItem[]; tags: string[] }>("GET", `/saved?${new URLSearchParams({ q, tag })}`),
  /** `source_exists`: the message it came from is still in its agent's chat; `pr`: its last export to docs. */
  savedItem: (id: number) => req<SavedItem & { source_exists: boolean; pr: PullRequest | null }>("GET", `/saved/${id}`),
  /** Opens a pull request adding (or updating) `docs/<slug>.md` on the project's repo. */
  exportSaved: (id: number, project: string) => req<PullRequest>("POST", `/saved/${id}/export`, { project }),
  /** `components`: the ones it keeps, out of its own (an edit can remove one, not add one); undefined keeps them all. */
  updateSaved: (id: number, title: string, tag: string, content: string, components?: NonNullable<SavedItem["components"]>) =>
    req<SavedItem>("PUT", `/saved/${id}`, { title, tag, content, components }),
  deleteSaved: (id: number) => req<{ ok: boolean }>("DELETE", `/saved/${id}`),
  /** Current memories (its own and its team's); with `q`, found by meaning and words, best first. */
  memories: (id: string, q = "") => req<Memory[]>("GET", `/agents/${id}/memories${q ? `?${new URLSearchParams({ q })}` : ""}`),
  addMemory: (id: string, title: string, content = "", opts: { type?: MemoryType; pinned?: boolean; scope?: "agent" | "team"; tags?: string } = {}) =>
    req<Memory>("POST", `/agents/${id}/memories`, { title, content, ...opts }),
  editMemory: (id: string, mid: number, e: MemoryEdit) => req<Memory>("PATCH", `/agents/${id}/memories/${mid}`, e),
  /** Forgets it: it stays in the history, where `restoreMemory` brings it back. */
  deleteMemory: (id: string, mid: number) => req("DELETE", `/agents/${id}/memories/${mid}`),
  restoreMemory: (id: string, mid: number) => req<Memory>("POST", `/agents/${id}/memories/${mid}/restore`),
  /** Its old versions, and the memories merged into it or replaced by it, newest first. */
  memoryHistory: (id: string, mid: number) => req<Memory[]>("GET", `/agents/${id}/memories/${mid}/history`),
  /** Forgotten, merged and contradicted memories, last ended first. */
  endedMemories: (id: string) => req<Memory[]>("GET", `/agents/${id}/memories/ended`),
  exportMemories: (id: string) => req<{ markdown: string }>("GET", `/agents/${id}/memories/export`),
  importMemories: (id: string, markdown: string) => req<{ imported: number }>("POST", `/agents/${id}/memories/import`, { markdown }),
  memoryStatus: () => req<{ embeddings: "off" | "loading" | "ready" | "failed" }>("GET", `/memory/status`),
  /** Opens the workspace in VS Code; on a remote loft, via a Remote-SSH link handed to the local VS Code. */
  openEditor: async (id: string) => {
    const r = await req<{ ok: boolean; path: string; url?: string }>("POST", `/agents/${id}/open-editor`);
    if (r.url) window.location.href = r.url;
    return r;
  },
  files: (id: string) => req<FileEntry[]>("GET", `/agents/${id}/files`),
  /** One folder's entries; `path` starts at the agent's project folder (else its workspace), `../` allowed up to the
   *  projects folder. `dir` is where it landed, relative to the projects folder. */
  ls: (id: string, path: string) =>
    req<{ dir: string; entries: { name: string; dir: boolean }[] }>("GET", `/agents/${id}/ls?path=${encodeURIComponent(path)}`),
  /** Up to 20 files and folders under the agent's `@` base whose path fuzzy-matches `q`, best first, with paths
   *  relative to the base. In a git repo, only what git tracks or doesn't ignore. */
  findFiles: (id: string, q: string) => req<{ path: string; dir: boolean }[]>("GET", `/agents/${id}/find?q=${encodeURIComponent(q)}`),
  permissions: (agentId?: string) => req<PermissionRequest[]>("GET", `/permissions${agentId ? `?agent_id=${agentId}` : ""}`),
  pullRequests: (agentId?: string) => req<PullRequest[]>("GET", `/pull-requests${agentId ? `?agent_id=${agentId}` : ""}`),
  refreshPullRequest: (id: string) => req<PullRequest>("POST", `/pull-requests/${id}/refresh`),
  /** Merges with the project's merge method. */
  // `sha`: the head shown, so a PR that moved on since isn't merged.
  mergePullRequest: (id: string, sha?: string) => req<PullRequest>("POST", `/pull-requests/${id}/merge`, { sha }),
  /** `answers` answers an `AskUserQuestion` prompt: the pick per question text. */
  decide: (id: string, decision: "allow_once" | "allow_always" | "deny", rule?: string, answers?: Record<string, string>) =>
    req<PermissionRequest>("POST", `/permissions/${id}`, { decision, rule, answers }),
};
