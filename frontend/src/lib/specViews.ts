/** The Issues page's spec views: which Delivery a spec (or a standalone ticket) has and where it stands. Pure, so the board, its URL options and a spec's own page agree. */
import type { ChangeRound, GithubTicket, IssueDelivery, Task, TaskStatus } from "./api";
import type { CiRunBrief } from "./loftCi";
import { NEEDS_YOU_LABEL } from "./taskStatus.ts";
import { byFollowUpOrder, isFollowUp } from "./followUps.ts";
import { deliveryHeader, deliveryStateLine } from "./deliveryState.ts";

/** `GET /api/deliveries/summary`: a spec's Delivery, with the spec it belongs to, or a standalone ticket's (`spec` is then the ticket's number, `spec_id` its Loft issue, and it has no `tickets`). */
export type DeliverySummary = Omit<IssueDelivery, "tickets" | "spec"> & {
  repo: string;
  spec: number;
  spec_id: string;
  local: boolean;
  /** A standalone ticket's Delivery. An older server sends none of those. */
  standalone?: boolean;
  /** The spec's Loft issue (a standalone ticket's own), when Loft has it. An older server sends none. */
  issue_id?: string | null;
  tickets: { number: number; id?: string; title: string; state: string; skipped: string; waiting_on?: string[]; agent_id?: string | null; agent_name?: string | null; waiting?: string | null; waiting_for_ci?: boolean; waiting_for_loft_ci?: boolean; loft_ci_run?: CiRunBrief | null; loft_ci_error?: string | null; ci_since?: string | null; verdicts?: Record<string, string>; step?: string | null; change_rounds?: ChangeRound[] }[];
  /** The final review's CI run, once it asked for one. An older server sends none. */
  final_loft_ci_run?: CiRunBrief | null;
  /** What that run is for, the final review or every check before a PR with no review goes ready, and the step the
   *  Delivery is at, or stopped at. An older server sends none. */
  final_row?: { kind: "final_review" | "every_check" | string; step: string } | null;
};

export type Stage = "planned" | "delivery" | "ready" | "shipped" | "dropped";
export const STAGES: { key: Stage; label: string }[] = [
  { key: "planned", label: "Planned" },
  { key: "delivery", label: "In Delivery" },
  { key: "ready", label: "Ready to merge" },
  { key: "shipped", label: "Shipped" },
];
/** Closed as not planned: never shown as Shipped, and out of the board unless asked for. */
export const DROPPED = { key: "dropped" as Stage, label: "Dropped" };

/** Where a spec comes from, so a spec mirrored from both a fork and its upstream reads as two: `owner/repo#12`, or the Loft project of a plan kept in Loft. */
export const specRef = (spec: Task) => (spec.github ? `${spec.github.repo}#${spec.github.number}` : `Loft${spec.project ? ` · ${spec.project}` : ""}`);

/** What a spec card's meta line says: where the spec lives, then its project, unless the ref already names it (a plan kept in Loft). */
export const specMeta = (spec: Task): { ref: string; project: string | null } => ({ ref: specRef(spec), project: spec.github && spec.project ? spec.project : null });

/** The Delivery of a spec's issue: a GitHub spec by repo and number, a plan kept in Loft by its issue. */
export function deliveryOf(spec: Task, all: DeliverySummary[]): DeliverySummary | null {
  return all.find((d) => (d.local ? d.spec_id === spec.id : !!spec.github && d.repo === spec.github.repo && d.spec === spec.github.number)) ?? null;
}

/** Where a spec stands: no Delivery or not started is Planned; Loft marked its PR ready (or found it so) and the issue is still open is Ready to merge; merged, or closed as completed, is Shipped; closed as not planned is Dropped; the rest is In Delivery. */
export function stageOf(spec: Task, d: DeliverySummary | null): Stage {
  if (d?.state === "merged") return "shipped";
  if (spec.state === "closed") return spec.status === "cancelled" ? "dropped" : "shipped";
  if (!d || d.state === "planned") return "planned";
  if (d.state === "ready" || d.state === "settled") return "ready";
  return "delivery";
}

/** Whether issue `t` is a standalone ticket whose Delivery started: it leaves the Issues column for the stage columns, like a spec. */
export const standaloneOnStages = (t: Task, all: DeliverySummary[]) => {
  const d = deliveryOf(t, all);
  return !!d?.standalone && d.state !== "planned";
};

/** The Delivery waits for the user: its final review, or a standalone ticket (which shows no tickets) after too many rounds of changes. */
export const waitsForYou = (d: Pick<DeliverySummary, "state" | "standalone" | "needs_human"> | null) => d?.state === "needs_human" || (!!d?.standalone && !!d.needs_human);

/** A spec card's badge: its stage, and while In Delivery what it's at: the final review, fixes, needs you, or
 *  "Waiting for CI" in place of the stage when no agent is at work and only CI is left (the server's `ci` tone). */
export function badgeText(stage: Stage, d: Pick<DeliverySummary, "state" | "state_line" | "standalone" | "needs_human"> | null): string {
  const label = [...STAGES, DROPPED].find((s) => s.key === stage)!.label;
  if (stage !== "delivery") return label;
  if (d?.state_line?.tone === "ci") return d.state_line.text.startsWith("Waiting for Loft CI") ? "Waiting for Loft CI" : "Waiting for CI";
  const sub = d?.state === "final_review" ? " · final review" : d?.state === "final_fixes" ? " · fixing" : waitsForYou(d) ? ` · ${NEEDS_YOU_LABEL}` : "";
  return label + sub;
}

/** The spec panel's badge: where its Delivery stands, in the Delivery card's words while it runs (Running, Waiting for
 *  CI, Stalled, Paused, Needs you, Final review) and its tone; `live` pulses its dot. */
export function panelBadge(stage: Stage, d: Parameters<typeof deliveryStateLine>[0]): { text: string; tone: "accent" | "bad" | "warn" | "good" | "muted"; live: boolean } {
  if (stage === "planned") return { text: "Not started", tone: "muted", live: false };
  if (stage === "ready") return { text: "Ready to merge", tone: "warn", live: false };
  if (stage === "shipped") return { text: "Done", tone: "good", live: false };
  if (stage === "dropped") return { text: DROPPED.label, tone: "muted", live: false };
  const line = deliveryStateLine(d) ?? { tone: "running" as const, text: "" };
  const tone = ({ running: "accent", ci: "accent", final: "accent", stalled: "bad", paused: "muted", needs_you: "warn", done: "good" } as const)[line.tone];
  return { text: deliveryHeader(line).title, tone, live: line.tone === "running" };
}

/** Who delivers a spec, from its page's Delivery read (ADR 0008): you, as before; nobody, so it's open to the team and
 *  Start delivery makes you its Owner; or someone else, whose Loft delivers it, so this one offers no Start. Null while
 *  that isn't known (not read yet, an older server, or Loft doesn't know its user). */
export type SpecOwner = { kind: "yours" } | { kind: "open" } | { kind: "other"; login: string };
export function specOwner(d: Pick<IssueDelivery, "owner" | "owner_is_you"> | null | undefined): SpecOwner | null {
  if (!d || d.owner_is_you === undefined) return null;
  if (d.owner_is_you) return { kind: "yours" };
  return d.owner ? { kind: "other", login: d.owner } : { kind: "open" };
}

/** The panel of a spec someone else delivers: its progress and a row per ticket as GitHub has them, not this Loft's
 *  record. A closed ticket is done; one labelled `in-progress` is in progress, and its row's `owner` (the Owner's login)
 *  goes in the who column, as an agent does on your own Delivery's rows. */
export function githubProgress(login: string, tickets: GithubTicket[]): { done: number; total: number; segments: ("done" | "active" | "todo")[]; rows: (GithubTicket & { text: string; tone: "good" | "accent" | "muted"; owner: string | null })[] } {
  const rows = tickets.map((t) => ({ ...t, owner: t.state === "in_progress" ? login : null, ...(t.state === "closed" ? { text: "done", tone: "good" as const } : t.state === "in_progress" ? { text: "in progress", tone: "accent" as const } : { text: "open", tone: "muted" as const }) }));
  return {
    done: tickets.filter((t) => t.state === "closed").length,
    total: tickets.length,
    segments: tickets.map((t) => (t.state === "closed" ? "done" : t.state === "in_progress" ? "active" : "todo")),
    rows,
  };
}

/** Take over's confirmation on the panel of a spec `login` delivers today, before anything changes: who that is and
 *  what moves (the spec and its open tickets in the spec's repo on GitHub; open ones in another repo keep their Owner
 *  and closed ones stay as they are), from its tickets as GitHub has them (undefined when they couldn't be read).
 *  `mockups`: the warning when its UI grill's spec mockups are in another Loft (`mockups_elsewhere`), null otherwise. */
export function takeOverConfirm(login: string, tickets: GithubTicket[] | undefined, mockupsElsewhere: boolean | undefined): { text: string; mockups: string | null } {
  const opened = tickets?.filter((t) => t.state !== "closed");
  const open = opened ? opened.filter((t) => !t.repo).length : null;
  const kept = (opened ?? []).filter((t) => t.repo).map((t) => `${t.repo}#${t.number}`);
  const done = tickets ? tickets.length - (opened?.length ?? 0) : 0;
  const moving = open === null ? ", and of its open tickets" : open === 0 ? "" : open === 1 ? ", and of its open ticket" : `, and of its ${open} open tickets`;
  const elsewhere = kept.length === 0 ? "" : kept.length === 1 ? ` ${kept[0]} is in another repo, so it keeps its Owner.` : ` ${kept.slice(0, -1).join(", ")} and ${kept.at(-1)} are in other repos, so they keep their Owner.`;
  const staying = done === 0 ? "" : done === 1 ? " The done ticket stays as it is." : ` The ${done} done tickets stay as they are.`;
  return {
    text: `@${login} delivers this spec today. Take over makes you its Owner on GitHub${moving}, so this Loft delivers it and theirs pauses its Delivery.${elsewhere}${staying}`,
    mockups: mockupsElsewhere ? "Its UI grill ran in another Loft, which keeps its spec mockups: the Designer and the Dev here get its UI section as text only." : null,
  };
}

/** What the chat's issue card says about who delivers a spec: "Delivered by @x" for someone else's, "Open to the team"
 *  for one with no Owner, as the spec panel does; nothing for yours or while it isn't known. */
export const ownerFact = (o: SpecOwner | null) => (o?.kind === "other" ? `Delivered by @${o.login}` : o?.kind === "open" ? "Open to the team" : null);

/** A ticket built elsewhere, under its row on the spec panel: why it was skipped, sentence-cased. */
export const elsewhereNote = (skipped: string) => `${skipped.charAt(0).toUpperCase()}${skipped.slice(1)}: it counts as done when it closes.`;

/** The Delivery's "Needs you" (warn: the user acts), "Waiting for the Lead" (muted: the Lead acts) and "Waiting for the design" (muted: UI tickets wait for the
 *  mockup approved in the UI grill) lines; none when nobody waits. */
export function deliveryWaits(d: { waiting_on_you?: number[]; waiting_for_lead?: number[]; tickets?: { number: number; step?: string | null }[] } | null): { text: string; tone: "warn" | "muted" }[] {
  const list = (ns: number[]) => ns.map((n) => `#${n}`).join(", ");
  const design = d?.tickets?.filter((t) => t.step === "Design").map((t) => t.number) ?? [];
  const you = d?.waiting_on_you?.length ? [{ text: `${NEEDS_YOU_LABEL}: ${list(d.waiting_on_you)}`, tone: "warn" as const }] : [];
  const lead = d?.waiting_for_lead?.length ? [{ text: `Waiting for the Lead: ${list(d.waiting_for_lead)}`, tone: "muted" as const }] : [];
  const ui = design.length ? [{ text: `Waiting for the design: ${list(design)}`, tone: "muted" as const }] : [];
  return [...you, ...lead, ...ui];
}

/** A ticket's state in a few words and a tone: the one wording and colour for the board, the spec panel and the Delivery card. An open one waiting on tickets outside its spec says which (`owner/repo#n`); one in review whose reviewers all passed is waiting for CI.
 *  In a LoftFlow step it names the step first, then the state only when that adds something: "Build", "Build · fixing", "QA + Security · waiting for CI", "Design · waiting for your mockup approval". */
export function ticketState(t: { state: string; waiting?: string | null; waiting_on?: string[]; waiting_for_ci?: boolean; waiting_for_loft_ci?: boolean; waiting_for_lead?: boolean; step?: string | null }): { text: string; tone: "good" | "accent" | "warn" | "muted" } {
  const l = stateOnly(t);
  if (!t.step || t.state === "closed" || t.state === "needs_human") return l;
  if (t.step === "Design") return { text: "Design · waiting for your mockup approval", tone: "muted" };
  return { text: l.text === "building" || l.text === "in review" ? t.step : `${t.step} · ${l.text}`, tone: l.tone };
}

function stateOnly(t: Parameters<typeof ticketState>[0]): ReturnType<typeof ticketState> {
  const { state, waiting_on: waitingOn = [], waiting_for_ci: waitingForCi = false } = t;
  // A ticket its Dev reported waiting says so (what on is in its tooltip).
  if (t.waiting && state !== "closed") return { text: "waiting", tone: "muted" };
  if (state === "open" && waitingOn.length) return { text: `waiting on ${waitingOn.join(", ")}`, tone: "warn" };
  if (state === "review" && waitingForCi) return { text: t.waiting_for_loft_ci ? "waiting for Loft CI" : "waiting for CI", tone: "accent" };
  if (state === "open" && t.waiting_for_lead) return { text: "waiting for the Lead", tone: "muted" };
  switch (state) {
    case "closed": return { text: "done", tone: "good" };
    case "started": return { text: "building", tone: "accent" };
    case "review": return { text: "in review", tone: "accent" };
    case "changes": return { text: "fixing", tone: "accent" };
    case "closing": return { text: "closing", tone: "accent" };
    case "needs_human": return { text: NEEDS_YOU_LABEL, tone: "warn" };
    case "elsewhere": return { text: "elsewhere", tone: "muted" };
    default: return { text: "open", tone: "muted" };
  }
}

/** The Delivery card's last row, under its tickets: shown only once the final review asked for its CI run, or, with no
 *  review left, once Loft CI runs every check before the PR goes ready ("Every check"). Its state in a word and a tone,
 *  like a ticket's: done only once the PR is ready, and muted while the Delivery is stalled or paused, at the step it
 *  stopped at. An older server doesn't say whose run it is, nor that step. */
export function finalReviewRow(d: (Pick<DeliverySummary, "state" | "final_loft_ci_run" | "final_row"> & { tickets?: { state: string }[] }) | null | undefined): { run: CiRunBrief; name: string; text: string; tone: "good" | "accent" | "warn" | "muted" } | null {
  const run = d?.final_loft_ci_run;
  if (!run) return null;
  const every = d.final_row?.kind === "every_check";
  const row = { run, name: every ? "Every check" : "Final review" };
  const still = d.state === "stalled" || d.state === "paused";
  const tone = still ? "muted" : "accent";
  switch (still ? d.final_row?.step : d.state) {
    case "final_fixes": return { ...row, text: "fixing", tone };
    case "needs_human": return { ...row, text: NEEDS_YOU_LABEL, tone: "warn" };
    case "ready": return { ...row, text: "done", tone: "good" };
    // The PR closed before the run passed: nothing it says went well.
    case "settled":
    case "merged": return { ...row, text: "done", tone: run.state === "passed" ? "good" : "muted" };
    // A ticket joined the spec since: it is built first.
    case "running": if (!every || d.tickets?.some((t) => t.state !== "closed")) return { ...row, text: "waiting", tone: "muted" };
  }
  return { ...row, text: every ? "checking" : "reviewing", tone };
}

/** A review verdict as a chip: a pass, a reviewer who asked for changes (kept while the Dev fixes), or still reviewing. */
export function verdictChip(v: string): { mark: string; tone: "good" | "bad" | "muted" } {
  return v === "pass" ? { mark: "✓", tone: "good" } : v === "changes" ? { mark: "✗", tone: "bad" } : { mark: "…", tone: "muted" };
}

/** Who gave a verdict, as its chip names it: the key with dashes (`code-reviewer`, `loft-ci` for the CI run). */
export function verdictName(by: string): string {
  return by.replace(/_/g, "-");
}

/* ---------- the board's tickets ---------- */

export type BoardTicket = { key: string; number: number | null; title: string; state: string; skipped?: string; taskId: string | null; verdicts: Record<string, string>; current: boolean; agentId: string | null; waiting?: string | null; waiting_on?: string[]; waiting_for_ci?: boolean; waiting_for_loft_ci?: boolean; waiting_for_lead?: boolean; priority?: Task["priority"]; step?: string | null; change_rounds?: ChangeRound[]; loftCi?: CiRunBrief | null; loftCiError?: string | null };

/** A spec's tickets: its Delivery's when it has them, else its sub-issues in Loft. Each knows its own issue, to open it. */
export function ticketsOf(spec: Task, d: DeliverySummary | null, tasks: Task[]): BoardTicket[] {
  if (d?.tickets.length)
    return d.tickets.map((t) => {
      const own = t.id ? tasks.find((x) => x.id === t.id) : tasks.find((x) => !!spec.github && x.github?.repo === spec.github.repo && x.github.number === t.number);
      return { key: `${t.number}`, number: own?.github?.number ?? t.number, title: t.title, state: t.state, skipped: t.skipped, taskId: own?.id ?? null, verdicts: t.verdicts ?? {}, current: !!t.agent_id, agentId: t.agent_id ?? null, waiting: t.waiting, waiting_on: t.waiting_on, waiting_for_ci: !!t.waiting_for_ci, waiting_for_loft_ci: !!t.waiting_for_loft_ci, waiting_for_lead: !!d.waiting_for_lead?.includes(t.number), priority: own?.priority, step: t.step, change_rounds: t.change_rounds, loftCi: t.loft_ci_run ?? null, loftCiError: t.loft_ci_error ?? null };
    });
  return tasks
    .filter((x) => x.parent_id === spec.id && x.status !== "cancelled")
    .map((x) => ({ key: x.id, number: x.github?.number ?? null, title: x.title, state: x.status === "done" ? "closed" : x.status === "in_progress" ? "started" : ["blocked", "failed", "waiting_approval"].includes(x.status) ? "needs_human" : "open", taskId: x.id, verdicts: {}, current: false, agentId: null, priority: x.priority }));
}

/* ---------- the board's options, kept in the URL ---------- */

export type SortKey = "activity" | "progress";
/** Which columns show: the Issues column, the spec stages, or both. */
export type BoardType = "all" | "issues" | "specs";
export type BoardOptions = { type: BoardType; stages: Stage[]; hideShipped: boolean; showDropped: boolean; byProject: boolean; sort: SortKey; dense: boolean; needsMe: boolean };

export function parseBoard(p: URLSearchParams): BoardOptions {
  const stages = (p.get("stage") ?? "").split(",").filter((s): s is Stage => STAGES.some((x) => x.key === s));
  const type = p.get("type");
  return { type: type === "issues" || type === "specs" ? type : "all", stages, hideShipped: p.get("shipped") === "0", showDropped: p.get("dropped") === "1", byProject: p.get("by") === "project", sort: p.get("sort") === "progress" ? "progress" : "activity", dense: p.get("dense") === "1", needsMe: p.get("needsme") === "1" };
}

/** `p` with the changed options written (and the defaults removed); everything else in it is kept. */
export function withBoard(p: URLSearchParams, change: Partial<BoardOptions>): URLSearchParams {
  const o = { ...parseBoard(p), ...change }, n = new URLSearchParams(p);
  const set = (k: string, v: string | null) => (v === null ? n.delete(k) : n.set(k, v));
  set("type", o.type === "all" ? null : o.type);
  set("stage", o.stages.length ? o.stages.join(",") : null);
  set("shipped", o.hideShipped ? "0" : null);
  set("dropped", o.showDropped ? "1" : null);
  set("by", o.byProject ? "project" : null);
  set("sort", o.sort === "progress" ? "progress" : null);
  set("dense", o.dense ? "1" : null);
  set("needsme", o.needsMe ? "1" : null);
  return n;
}

/** `p` with the board's open pane set to issue `id` (`up`: the spec it was opened from, for the back arrow), or closed with null. */
export function withOpen(p: URLSearchParams, id: string | null, up?: string): URLSearchParams {
  const n = new URLSearchParams(p);
  n.delete("open");
  n.delete("up");
  if (id) n.set("open", id);
  if (id && up) n.set("up", up);
  return n;
}

/** Something the user must do on this spec: merge it, or a Delivery or ticket that needs a human. */
export const needsMe = (stage: Stage, d: DeliverySummary | null) => stage === "ready" || waitsForYou(d) || !!d?.tickets.some((t) => t.state === "needs_human");

/** Whether a spec is the agent's on the board: it owns the spec, or builds its Delivery. Any spec without an agent. */
export const specOfAgent = (spec: Task, deliveries: DeliverySummary[], agent: string) =>
  !agent || spec.agent_id === agent || deliveryOf(spec, deliveries)?.agent_id === agent;

/** The specs the options keep, in the order they ask for. */
export function arrange(specs: Task[], deliveries: DeliverySummary[], tasks: Task[], o: BoardOptions): Task[] {
  const info = (s: Task) => { const d = deliveryOf(s, deliveries); return { d, stage: stageOf(s, d) }; };
  const frac = (s: Task) => { const ts = ticketsOf(s, info(s).d, tasks); return ts.length ? ts.filter((t) => t.state === "closed").length / ts.length : 0; };
  return specs
    .filter((s) => {
      const { d, stage } = info(s);
      return (!o.stages.length || o.stages.includes(stage)) && !(o.hideShipped && stage === "shipped") && (o.showDropped || stage !== "dropped") && (!o.needsMe || needsMe(stage, d));
    })
    .sort((a, b) => (o.sort === "progress" ? frac(b) - frac(a) : 0) || b.updated_at.localeCompare(a.updated_at));
}

/* ---------- the Issues column ---------- */

/** Statuses that wait for the user. */
export const NEEDS_YOU: TaskStatus[] = ["waiting_approval", "blocked", "failed"];

/** A spec's ticket: it has a parent, names its spec in the template's `## Parent` section, or is in a spec's Delivery's tickets (a standalone ticket's has none). */
export const isSpecTicket = (t: Task, deliveries: DeliverySummary[]) =>
  !!t.parent_id || /^## Parent\s+#\d+/m.test(t.description) || deliveries.some((d) => d.tickets.some((x) => (x.id ? x.id === t.id : !!t.github && d.repo === t.github.repo && x.number === t.github.number)));

/** A spec's ticket waiting for the design, and for nothing else: its spec's Delivery and its number there, for Skip design
 *  on the ticket's own page (it frees only that ticket). Null when it doesn't wait, or the server doesn't say which wait. */
export function ticketDesignWait(t: Task, deliveries: DeliverySummary[]): { d: DeliverySummary; number: number } | null {
  for (const d of deliveries) {
    if (d.standalone || !d.design_wait?.numbers) continue;
    const x = d.tickets.find((x) => (x.id ? x.id === t.id : !!t.github && d.repo === t.github.repo && x.number === t.github.number));
    if (x && d.design_wait.numbers.includes(x.number)) return { d, number: x.number };
  }
  return null;
}

/** The Issues column: the issues (of `tasks`, already through the shared filters) that are no spec, no spec's ticket, no standalone ticket in Delivery (that one is in the stage columns) and no Follow-up (those have their own column, see boardFollowUps). Closed ones only when asked for, open ones first, then the most recently updated.
 * Whether an issue is a spec's ticket is only known once the Deliveries have loaded, so until then the column is empty. */
export function boardIssues(tasks: Task[], deliveries: DeliverySummary[], loaded: boolean, o: BoardOptions, showClosed: boolean): Task[] {
  if (!loaded) return [];
  const closed = (t: Task) => t.state === "closed";
  return tasks
    .filter((t) => !isFollowUp(t) && !t.labels.some((l) => l.toLowerCase() === "spec") && !isSpecTicket(t, deliveries) && !standaloneOnStages(t, deliveries) && (showClosed || !closed(t)) && (!o.needsMe || NEEDS_YOU.includes(t.status)))
    .sort((a, b) => Number(closed(a)) - Number(closed(b)) || b.updated_at.localeCompare(a.updated_at));
}

/** The Follow-ups column: the Follow-ups of `tasks` (already through the shared filters), closed ones only when asked for, by
 *  severity (high first) and then the most recently seen. It needs no Deliveries, so it doesn't wait for them. */
export function boardFollowUps(tasks: Task[], o: BoardOptions, showClosed: boolean): Task[] {
  return tasks.filter((t) => isFollowUp(t) && (showClosed || t.state !== "closed") && (!o.needsMe || NEEDS_YOU.includes(t.status))).sort(byFollowUpOrder);
}
