import type { IssueDelivery } from "./api";
import { startsIn } from "./loftCi.ts";
import { fmtDuration } from "./time.ts";

/** The tone of a Delivery card's state line: running, waiting for CI, stalled, paused, needs you, final review or done. */
export type DeliveryTone = "running" | "ci" | "stalled" | "paused" | "needs_you" | "final" | "done";

const TONES: DeliveryTone[] = ["running", "ci", "stalled", "paused", "needs_you", "final", "done"];

/** Why a Delivery stalled, as the card says it (only for an older server that sends no `state_line`). */
function stallWhy(reason: string | null | undefined): string {
  switch (reason) {
    case "usage_limit":
      return "the plan's usage limit was reached";
    case "api_error":
      return "the Claude API failed (overloaded, 529 or a server error) while the run Loft woke for its step was working";
    case "run_failed":
      return "the run Loft woke for its step failed";
    case "restart":
      return "its run was lost when Loft restarted";
    default:
      return "the run Loft woke for its step ended without its call";
  }
}

/** The state line's text at `now`: when a CI run in line should start counts down from the server's `starts_at`, as in
 *  the open run, instead of the minutes it had when the server wrote it; gone once that time passed. */
function countedDown(line: { text: string; starts_at?: string | null }, now: number): string {
  if (!line.starts_at) return line.text;
  const starts = startsIn(line, now);
  return line.text.replace(/, starts in about \d+ min$/, starts ? `, starts in ${starts}` : "");
}

/** How often a Delivery's state line is worded again: each second while it counts down to a CI run's start, as the open
 *  run does, so the two never disagree. */
export const lineTick = (d: Pick<IssueDelivery, "state_line"> | null | undefined) => (d?.state_line?.starts_at ? 1000 : 30_000);

/** A Delivery card's state line, or null before it started: the server's `state_line` as is (a tone it names
 *  that this build doesn't know shows as running). Waiting for CI adds how long since the server's `ci_since`
 *  (its earliest ticket waiting, at `now`), and links to the Checks tab on GitHub; stalled by a Billing block, it links
 *  to the owner's billing page. An older server sends none, so it's worded here:
 *  waiting for the user (a ticket after too many changes rounds, or the final review) wins over running. */
export function deliveryStateLine(
  d: Pick<IssueDelivery, "state" | "started" | "stall_reason" | "needs_human" | "state_line" | "checks_url" | "ci_since" | "billing_url"> | null,
  now = Date.now(),
): { tone: DeliveryTone; text: string; href?: string } | null {
  if (!d || !d.started) return null;
  if (d.state_line !== undefined) {
    if (!d.state_line) return null;
    const tone = TONES.find((t) => t === d.state_line?.tone) ?? "running";
    if (tone === "stalled" && d.billing_url) return { tone, text: d.state_line.text, href: d.billing_url };
    if (tone !== "ci") return { tone, text: d.state_line.text };
    const since = d.ci_since ? Date.parse(d.ci_since) : NaN;
    // Waiting for Loft CI isn't on GitHub: no link to its checks.
    const checks = d.checks_url && !d.state_line.text.startsWith("Waiting for Loft CI") ? { href: d.checks_url } : {};
    const text = countedDown(d.state_line, now);
    return { tone, text: Number.isNaN(since) ? text : `${text} · ${fmtDuration(now - since)}`, ...checks };
  }
  switch (d.state) {
    case "stalled":
      return { tone: "stalled", text: `Stalled: ${stallWhy(d.stall_reason)}.` };
    case "paused":
      return { tone: "paused", text: "Paused: Loft sends no wakes until you resume it." };
    case "needs_human":
      return { tone: "needs_you", text: "Needs you: too many rounds of changes in the final review." };
    case "final_review":
      return { tone: "final", text: "Final review: the Code reviewer is reviewing the whole PR." };
    case "final_fixes":
      return { tone: "final", text: "Final review: the Dev is fixing what the Code reviewer found." };
    case "ready":
    case "settled":
    case "merged":
      return { tone: "done", text: "Done: every review passed." };
  }
  if (d.needs_human) return { tone: "needs_you", text: "Needs you: a ticket had too many rounds of changes." };
  return { tone: "running", text: "Running." };
}

/** The buttons a started Delivery's card shows, each only when the server says it applies: Pause while it runs
 *  (final review included), Resume when it's stalled or paused, or a ticket or final review waits for the user,
 *  and Reopen delivery when it's done and tickets published since are open. */
export function deliveryButtons(d: Pick<IssueDelivery, "started" | "can_pause" | "can_resume" | "can_reopen"> | null): { pause: boolean; resume: boolean; reopen: boolean } {
  const started = !!d?.started;
  return { pause: started && !!d?.can_pause, resume: started && !!d?.can_resume, reopen: started && !!d?.can_reopen };
}

/** The one action a chat card offers for a Delivery (the grill's end card), the same as its spec's page: Start delivery
 *  before it started, Resume when it stopped, Reopen delivery when it's done and tickets published since are open.
 *  Null when none applies (running, done with nothing new, its spec PR merged): only its state line shows. `live` is
 *  the Delivery's summary, undefined before it's read and null when the server has none: what the card saw
 *  (`startedOnCard`) stands in. Pause stays on the spec's page. */
export function cardAction(live: Pick<IssueDelivery, "started" | "can_pause" | "can_resume" | "can_reopen"> | null | undefined, startedOnCard: boolean): "start" | "resume" | "reopen" | null {
  if (!(live ? live.started : startedOnCard)) return "start";
  const show = deliveryButtons(live ?? null);
  return show.reopen ? "reopen" : show.resume ? "resume" : null;
}

/** The action on a spec's issue card in the chat: [`cardAction`] from its Delivery as the card read it (`d`: undefined
 *  until read, null when it has none yet, so Start makes it). Nothing until it's read, and no Start on a spec someone
 *  else owns (`ownedElsewhere`), as on its page; once started, Resume or Reopen delivery whoever owns it. */
export function issueCardAction(d: Pick<IssueDelivery, "started" | "can_pause" | "can_resume" | "can_reopen"> | null | undefined, ownedElsewhere: boolean): "start" | "resume" | "reopen" | null {
  if (d === undefined) return null;
  const action = cardAction(d, false);
  return action === "start" && ownedElsewhere ? null : action;
}

/** The colour of the dot before a chat card's state line: its tone's, but `warn` when it's done with tickets to build
 *  (Reopen delivery waits on the user) and `merged` once its spec PR merged. */
export type StateDot = "accent" | "bad" | "muted" | "warn" | "good" | "merged";

export function stateDot(live: Pick<IssueDelivery, "state" | "can_reopen" | "pr_merged">, tone: DeliveryTone): StateDot {
  if (live.state === "merged" || live.pr_merged) return "merged";
  if (tone === "done") return live.can_reopen ? "warn" : "good";
  return ({ running: "accent", ci: "accent", final: "accent", stalled: "bad", paused: "muted", needs_you: "warn" } as const)[tone];
}

/** The title a started Delivery's card shows for each tone. */
export const TONE_TITLE: Record<DeliveryTone, string> = {
  running: "Running",
  ci: "Waiting for CI",
  stalled: "Stalled",
  paused: "Paused",
  needs_you: "Needs you",
  final: "Final review",
  done: "Done",
};

/** The labels the state line starts with, which the card's title already says. */
const LEADS = ["Done, but ", "Running. ", "Running.", "Stalled: ", "Paused: ", "Needs you: ", "Final review: ", "Final round: ", "Done: "];

/** A started Delivery card's header: the tone, its title ("CI queued, not started" keeps its own) and the reason
 *  under it, which is the state line without its leading label, sentence-cased. Waiting for CI has none: its time
 *  goes beside the title and the rows say which tickets (on the ready spec PR it says so, and waiting in Loft CI's
 *  queue it says where). */
export function deliveryHeader(line: { tone: DeliveryTone; text: string }): { title: string; reason: string } {
  // "CI queued, not started" and "Waiting for Loft CI" keep their own.
  const own = ["CI queued, not started", "Waiting for Loft CI"].find((t) => line.tone === "ci" && line.text.startsWith(t));
  const title = own ?? TONE_TITLE[line.tone];
  if (line.tone === "ci") {
    // Waiting on the ready spec PR says so; waiting on tickets doesn't (the rows name them), unless their CI run waits
    // in Loft CI's queue: then its place and when it should start ("on #501, 2nd in line, starts in about 9 min", or
    // with more tickets waiting "on #418, #419: #419 2nd in line").
    const ready = line.text.match(/ on the ready [^·]*/);
    const place = own === "Waiting for Loft CI" ? line.text.match(/^Waiting for Loft CI (on [^·]* (?:next|\d+[a-z]{2}) in line[^·]*)/) : null;
    return { title, reason: ready ? `On${ready[0].slice(3).trimEnd()}` : place ? place[1].trimEnd() : "" };
  }
  const lead = LEADS.find((l) => line.text.startsWith(l));
  const rest = lead ? line.text.slice(lead.length).trim() : line.text;
  return { title, reason: rest.charAt(0).toUpperCase() + rest.slice(1) };
}

/** How long a Delivery has waited for CI, from the server's `ci_since`, or null when it doesn't say. */
export function ciWait(d: Pick<IssueDelivery, "ci_since"> | null, now = Date.now()): string | null {
  const since = d?.ci_since ? Date.parse(d.ci_since) : NaN;
  return Number.isNaN(since) ? null : fmtDuration(now - since);
}

/** An action's answer split at its first sentence: the card shows that, and the rest behind More. */
export function firstSentence(text: string): { head: string; rest: string } {
  const end = /[.!?]\s/g;
  for (let m = end.exec(text); m; m = end.exec(text)) {
    if (/\b(e\.g|i\.e|etc|vs|approx)$/i.test(text.slice(0, m.index))) continue;
    return { head: text.slice(0, m.index + 1), rest: text.slice(m.index + 2).trim() };
  }
  return { head: text, rest: "" };
}

type Ticket = NonNullable<IssueDelivery["tickets"]>[number];

/** A segment of the progress bar: done, in play, waiting for CI, needs you, or still to do (open, built elsewhere). */
export type Segment = "done" | "active" | "ci" | "you" | "todo";

/** One segment per ticket, in ticket order. A ticket waiting for the user's design approval needs them too. */
export function barSegments(d: Pick<IssueDelivery, "tickets" | "waiting_on_you" | "design_wait"> | null): Segment[] {
  return (d?.tickets ?? []).map((t) => {
    if (t.state === "closed") return "done";
    if (t.state === "needs_human" || d?.waiting_on_you?.includes(t.number) || d?.design_wait?.numbers?.includes(t.number)) return "you";
    if (t.waiting_for_ci) return "ci";
    if (["started", "review", "changes", "closing"].includes(t.state)) return "active";
    return "todo";
  });
}

/** Who has a ticket in play: its agent, the CI (GitHub's checks, or Loft CI when only its CI run is left), the user,
 *  or the Lead handing it out. */
export type Who = { kind: "agent"; id: string; name: string } | { kind: "ci"; loft?: boolean } | { kind: "you" } | { kind: "lead" } | null;

/** The card's rows: only the tickets in play, in ticket order, each with who has it. Done, not yet started and
 *  skipped tickets have no row: the bar counts them. */
export function ticketRows(d: Pick<IssueDelivery, "tickets" | "waiting_for_lead" | "waiting_on_you"> | null): { ticket: Ticket; who: Who; lead: boolean }[] {
  return (d?.tickets ?? []).flatMap((t) => {
    const you = t.state === "needs_human" || !!d?.waiting_on_you?.includes(t.number);
    const lead = t.state === "open" && !!d?.waiting_for_lead?.includes(t.number);
    const inPlay = ["started", "review", "changes", "closing"].includes(t.state) || !!t.waiting_for_ci;
    if (!you && !lead && !inPlay) return [];
    const who: Who = t.waiting_for_ci ? { kind: "ci", ...(t.waiting_for_loft_ci ? { loft: true } : {}) } : you ? { kind: "you" } : lead ? { kind: "lead" } : t.agent_id ? { kind: "agent", id: t.agent_id, name: t.agent_name ?? "An agent" } : null;
    return [{ ticket: t, who, lead }];
  });
}

/** The minutes on the card's measures line ("9 min of Actions"), with what they used up of the Billing account's Included usage as its tooltip when macOS or
 *  Windows jobs weigh more; null when the server sends none. */
export function actionsMinutes(d: Pick<IssueDelivery, "started" | "actions_minutes" | "actions_weighted"> | null): { text: string; title?: string } | null {
  if (!d?.started || typeof d.actions_minutes !== "number") return null;
  const weighted = typeof d.actions_weighted === "number" && d.actions_weighted > d.actions_minutes ? d.actions_weighted : null;
  return { text: `${d.actions_minutes} min of Actions`, ...(weighted !== null ? { title: `${weighted} of the Included usage (macOS and Windows jobs count by their runner's price)` } : {}) };
}

/** A warning's text split into prose and `code` spans; a span that is YAML (has `: ` or `{`) is a block of its own,
 *  and the full stop after one is dropped. */
export function codeParts(text: string): { kind: "text" | "code" | "block"; text: string }[] {
  const parts = text.split("`").map((part, i) => ({ kind: i % 2 ? (/: |\{/.test(part) ? "block" : "code") : "text", text: part }) as const);
  return parts.filter((p, i) => p.text.trim() !== "" && !(p.text.trim() === "." && parts[i - 1]?.kind === "block"));
}
