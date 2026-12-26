/** Loft CI on the web: a ticket's CI run (its `loft-ci` mark and the run under its row) and the Project page's Loft CI
 *  panel. Pure, so the marks and lines the tests check are the ones the page shows. */
import { fmtDuration, fmtSpan, relTime } from "./time.ts";
import { projectHref } from "./projectPage.ts";

/** Where a CI run waits in Loft CI's queue: its place from 1 (`in_line`, "2nd in line"), why (`wait`: every CI slot
 *  holds a run, a run of its project or one that lists its CI lock `lock` is before it, a run runs again alone, or Loft
 *  restarts into an update), the reason and who is ahead as the user reads it (`text`, a CI lock's name in backticks), and when it
 *  should start (`starts_at`), null when that can't be told. */
export type CiQueue = {
  position: number;
  in_line: string;
  wait: "slot" | "project" | "lock" | "alone" | "update" | string;
  lock?: string | null;
  text: string;
  starts_at?: string | null;
};

/** The command a CI run runs, against its usual time in the project: when it started, and when it is slow (`slow_at`,
 *  the server's rule), unless it ends before. */
export type CiPace = { command: number; name: string; started_at: string; usual_ms: number; slow_at: string };

/** A ticket's CI run as its row in the Delivery has it (`loft_ci_run`). */
export type CiRunBrief = {
  id: string;
  /** `queued`, `running`, `passed`, `failed`, `error` or `cancelled`. */
  state: string;
  sha: string;
  error?: string | null;
  started_at?: string | null;
  ended_at?: string | null;
  duration_ms?: number | null;
  /** The check commands that failed, then passed when Loft ran the recipe again from scratch. */
  flaky?: string[];
  /** Why it failed for the machine rather than the code. */
  environment?: string | null;
  /** It is the run of another commit with the same content: nothing ran again. */
  reused?: boolean;
  /** The commit Loft asked it for: the ticket's last one, or the branch's newest when that one is behind the base. */
  commit?: string | null;
  /** While it waits in Loft CI's queue: where, and why. */
  queue?: CiQueue | null;
  /** The command it runs, null when none runs or it has no usual time. */
  pace?: CiPace | null;
};

/** One command of a CI run (`GET /api/loft-ci/runs/{id}`). */
export type CiCommand = {
  phase: "prepare" | "check" | string;
  name: string;
  run: string;
  timeout: string;
  /** `waiting`, `running`, `passed`, `failed`, `timed_out`, `cancelled` or `skipped`. */
  state: string;
  exit_code?: number | null;
  started_at?: string | null;
  duration_ms?: number | null;
  log?: string;
  log_truncated?: boolean;
  /** Its log went 7 days after the run ended. */
  log_deleted?: boolean;
  /** Its usual time in the project, null without one. */
  usual_ms?: number | null;
  /** A check its run skips: its paths, in which the branch changed nothing. */
  unchanged?: string[];
};

/** A CI run with its commands and their logs. */
export type CiRun = Omit<CiRunBrief, "flaky" | "environment" | "reused" | "commit" | "queue"> & {
  project: string;
  commands: CiCommand[];
  /** A check that failed, run again from scratch, or a command past its timeout beside another CI run, run again
   *  alone: its commands the first time. */
  first?: CiCommand[] | null;
  /** It ran beside another CI run at some point. */
  beside?: boolean;
  /** Loft runs it again alone, or did; without `first` yet, it waits for the CI runs running to finish. */
  alone?: boolean;
  flaky?: string[];
  environment?: { command: number; why: string } | null;
  /** While it waits in Loft CI's queue (queued, or waiting to run again alone): where, and why. */
  queue?: CiQueue | null;
};

/** A step of the recipe on the base branch (`GET /api/loft-ci/recipe`). */
export type RecipeStep = {
  name: string;
  run: string;
  timeout: string;
  /** The paths a check covers: absent for one that always runs. */
  paths?: string[];
};

/** The project's Loft CI as its Project page shows it: whether its base branch has a CI recipe, and that recipe (or
 *  what's wrong with it); whether Loft CI is on, and the CI mode the next Delivery starts with. On without a recipe,
 *  `ask_lead` is the Lead to ask for one (null without a Lead). */
export type CiRecipe = {
  file: string;
  has_recipe: boolean;
  loft_ci: boolean;
  mode: string;
  branch?: string;
  prepare?: RecipeStep[];
  check?: RecipeStep[];
  invalid?: string;
  why?: string;
  ask_lead?: { agent_id: string; agent_name: string; message: string } | null;
};

/** A project's CI runs of the last 30 days (`GET /api/loft-ci/history`), without the recipes its Lead tried. */
export type CiHistory = {
  runs: number;
  lost: CiLost;
  /** The one that was most often flaky first. */
  flaky: CiFlakyCheck[];
  /** Each command's usual time by its name, only of those with one. */
  usual: Record<string, number>;
};

/** The time lost, in milliseconds. In the queue by reason (null when no run recorded it: absent, not zero) or with none
 *  recorded, in cancelled runs and in runs done again. */
export type CiLost = { slot_ms: number | null; project_ms: number | null; lock_ms: number | null; unrecorded_ms: number; cancelled_ms: number; again_ms: number };

/** A check that failed, then passed when Loft ran the recipe again from scratch, and those runs, newest first. */
export type CiFlakyCheck = { name: string; runs: CiFlakyRun[] };
export type CiFlakyRun = { id: string; sha: string; at: string; kind: "ticket" | "final_review" | "every_check" | "other" | string; number?: number | null };

/** The history's title: "Last 30 days · 42 CI runs". */
export const historyTitle = (h: CiHistory | null | undefined): string => (h?.runs ? `Last 30 days · ${h.runs} CI run${h.runs === 1 ? "" : "s"}` : "Last 30 days");

/** The parts of the time lost, in their order and each with its own colour whatever the others (the classes written out
 *  whole so the stylesheet has them). */
const LOST: { key: keyof CiLost; name: string; color: string }[] = [
  { key: "slot_ms", name: "Waiting for a CI slot", color: "bg-chart-1" },
  { key: "project_ms", name: "Waiting for its own project", color: "bg-chart-2" },
  { key: "lock_ms", name: "Waiting for a CI lock", color: "bg-chart-3" },
  { key: "cancelled_ms", name: "Cancelled runs", color: "bg-chart-4" },
  { key: "again_ms", name: "Runs done again", color: "bg-chart-5" },
  { key: "unrecorded_ms", name: "Waiting, reason not recorded", color: "bg-chart-other" },
];

/** The parts of the time lost that took some: one under a second reads as none. */
export const lostParts = (lost: CiLost) => LOST.map((p) => ({ ...p, ms: lost[p.key] ?? 0 })).filter((p) => p.ms >= 1000);

export const timesText = (n: number) => (n === 1 ? "once" : `${n} times`);

/** What a flaky check's run was for: "#417", "Final review #402", or nothing when that isn't known. */
export function flakyRunName(r: CiFlakyRun): string {
  const number = r.number != null ? `#${r.number}` : "";
  const what = r.kind === "final_review" ? "Final review " : r.kind === "every_check" ? "Every check " : "";
  return `${what}${number}`.trim();
}

export type Tone = "muted" | "good" | "bad" | "warn";

/** The ticket's `loft-ci` mark: its words, its tone and whether it carries the live dot and a running time. Null
 *  without a CI run (no Loft CI, or none asked for yet). */
export function ciMark(run: CiRunBrief | null | undefined, error: string | null | undefined, now = Date.now()): { text: string; tone: Tone; live: boolean } | null {
  if (!run) return error ? { text: "loft-ci can't run", tone: "bad", live: false } : null;
  if (error || run.environment) return { text: "loft-ci can't run", tone: "bad", live: false };
  // Waiting in line, queued or to run again alone: its place.
  if (run.queue) return { text: `loft-ci ${run.queue.in_line}`, tone: "muted", live: false };
  switch (run.state) {
    case "queued":
      return { text: "loft-ci queued", tone: "muted", live: false };
    case "running":
      return { text: `loft-ci ${fmtDuration(since(run.started_at, now))}`, tone: "muted", live: true };
    case "passed":
      return run.flaky?.length ? { text: "loft-ci ✓ flaky", tone: "warn", live: false } : { text: "loft-ci ✓", tone: "good", live: false };
    case "failed":
      return { text: "loft-ci ✗", tone: "bad", live: false };
    case "error":
      return { text: "loft-ci can't run", tone: "bad", live: false };
    default:
      // Cancelled, or stopped with Loft: a new one replaces it.
      return { text: "loft-ci …", tone: "muted", live: false };
  }
}

const since = (at: string | null | undefined, now: number) => (at ? now - new Date(at).getTime() : 0);

/** When a waiting CI run should start, as "about 9 min" (at least 1), or null without an estimate or once it has gone
 *  by. */
export function startsIn(q: Pick<CiQueue, "starts_at"> | null | undefined, now = Date.now()): string | null {
  const at = q?.starts_at ? Date.parse(q.starts_at) : NaN;
  if (Number.isNaN(at) || at <= now) return null;
  return `about ${Math.max(1, Math.ceil((at - now) / 60_000))} min`;
}

/** A waiting CI run's place and when it should start: "2nd in line · starts in about 9 min", or only the place. */
export function placeText(q: CiQueue, now = Date.now()): string {
  const s = startsIn(q, now);
  return s ? `${q.in_line} · starts in ${s}` : q.in_line;
}

/** The line under a ticket (or the final review) whose CI run waits in line, while the run is closed: why it waits and
 *  who is ahead. Null when it doesn't wait. */
export function waitLine(run: CiRunBrief | null | undefined): string | null {
  return run?.queue?.text ?? null;
}

/** The slow command of a CI run and its warning, "test: 24m, usually 9m". Null while none is slow. */
export function slowCommand(run: Pick<CiRunBrief, "state" | "pace"> | null | undefined, now = Date.now()): { command: number; text: string } | null {
  const p = run?.state === "running" ? run.pace : null;
  if (!p || !(now >= Date.parse(p.slow_at))) return null;
  return { command: p.command, text: `${p.name}: ${fmtSpan(since(p.started_at, now) / 1000)}, usually ${fmtSpan(p.usual_ms / 1000)}` };
}

export const short = (sha: string | null | undefined) => (sha ?? "").slice(0, 7);

/** Why a CI run skips a check from the start, "nothing changed in backend/**, Cargo.lock": null for any other command,
 *  one skipped by a failed prepare command or a cancel too. */
export const skippedWhy = (c: CiCommand): string | null => (c.unchanged?.length ? `nothing changed in ${c.unchanged.join(", ")}` : null);

/** The checks a CI run skips by their paths, in words: "1 check skipped", "every check skipped". Null when it runs them
 *  all. */
export function skippedChecks(run: Pick<CiRun, "commands">): string | null {
  const checks = run.commands.filter((c) => c.phase === "check");
  const n = checks.filter(skippedWhy).length;
  if (!n) return null;
  return n === checks.length ? "every check skipped" : `${n} check${n === 1 ? "" : "s"} skipped`;
}

/** The top line of an open CI run: its state word and tone, then its commit, how long it took and when it ended
 *  (`failed · a41c9e2 · 3m 48s · 6m ago`). Running, the time runs since it started. */
export function runHead(run: CiRun, brief: CiRunBrief | null | undefined, now = Date.now()): { word: string; tone: Tone | "live" | "plain"; rest: string } {
  const commit = short(run.sha);
  const ended = run.ended_at ? relTime(run.ended_at, now) : "";
  const done = (word: string, tone: Tone) => ({ word, tone, rest: [commit, run.duration_ms != null ? fmtDuration(run.duration_ms) : "", ended].filter(Boolean).join(" · ") });
  // Reused, the commit it was asked for leads, and the note says which commit ran it.
  const reusedRest = (r: { word: string; tone: Tone }) => ({ ...r, rest: [short(brief?.commit), run.duration_ms != null ? fmtDuration(run.duration_ms) : ""].filter(Boolean).join(" · ") });
  // Waiting in line (queued, or to run again alone): its place and when it should start.
  if (run.queue) return { word: placeText(run.queue, now), tone: "plain", rest: commit };
  switch (run.state) {
    case "queued":
      return { word: "queued", tone: "muted", rest: commit };
    case "running":
      return { word: `running · ${fmtDuration(since(run.started_at, now))}`, tone: "live", rest: commit };
    case "passed": {
      const r = done(["passed", run.flaky?.length && "flaky", skippedChecks(run)].filter(Boolean).join(" · "), run.flaky?.length ? "warn" : "good");
      return brief?.reused ? reusedRest(r) : r;
    }
    case "failed":
      return done(run.environment ? "can't run" : "failed", "bad");
    case "error":
      return done("can't run", "bad");
    default:
      return done("cancelled", "muted");
  }
}

/** The line under an open CI run's top line, null with nothing to say: why it waits, that it was reused, that it ran
 *  twice, or why it couldn't run. */
export function runNote(run: CiRun, brief: CiRunBrief | null | undefined, now = Date.now()): { text: string; kind: "wait" | "reused" | "twice" | "flaky" | "machine" } | null {
  if (run.queue) return { kind: "wait", text: run.queue.text };
  if (run.state === "queued") return { kind: "wait", text: "Waits for its turn." };
  if (run.state === "running" && run.alone && !run.first) return { kind: "wait", text: "Ran beside another CI run: waits for the CI runs running to finish, to run again alone." };
  if (run.state === "passed" && brief?.reused) return { kind: "reused", text: `Reused: the same code passed on ${short(run.sha)}${run.ended_at ? `, ${relTime(run.ended_at, now)}` : ""}. Nothing ran again.` };
  if (run.environment) return { kind: "machine", text: `Failed for the machine, not the code: ${run.environment.why}.` };
  if (run.state === "error") return { kind: "machine", text: `Loft couldn't run it: ${(run.error ?? "it ended in an error").replace(/\.$/, "")}.` };
  const timedOut = (run.first ?? []).filter((c) => c.state === "timed_out").map((c) => c.name);
  if (run.first && timedOut.length && (run.state === "passed" || run.state === "failed"))
    return { kind: "twice", text: `Ran twice: ${timedOut.join(", ")} timed out beside another CI run, then ${run.state === "passed" ? "passed" : "failed"} alone.` };
  if (run.state === "failed" && run.first) return { kind: "twice", text: `Ran twice: the retry from scratch${run.alone ? ", alone," : ""} failed too.` };
  if (run.state === "passed" && run.flaky?.length) return { kind: "flaky", text: `Ran twice: ${run.flaky.join(", ")} failed, then passed on the retry from scratch.` };
  return null;
}

/** The command whose log opens with the run: the one running, or the first that failed (the machine's first). */
export function openedCommand(run: CiRun): number | null {
  if (run.state === "running") {
    const i = run.commands.findIndex((c) => c.state === "running");
    return i < 0 ? null : i;
  }
  if (run.environment) return run.environment.command;
  if (run.state === "failed" || run.state === "error") {
    const i = run.commands.findIndex((c) => c.state === "failed" || c.state === "timed_out");
    return i < 0 ? null : i;
  }
  return null;
}

/** The line of an open green CI run that skipped checks by their paths: where they run. Beside its note
 *  (`runNote`), which says how it got green. Null for any other run. */
export function skippedNote(run: CiRun): string | null {
  const skipped = run.state === "passed" ? skippedChecks(run) : null;
  if (!skipped) return null;
  const all = "The final review runs every check.";
  return skipped.startsWith("every") ? `Nothing this branch changed is in a path the checks cover. ${all}` : all;
}

/** A command's mark: ✓, ✗, the live dot while it runs, a dash for a check skipped by its paths, or an empty ring for one
 *  that hasn't run. */
export function commandMark(c: CiCommand): "pass" | "fail" | "live" | "dash" | "ring" {
  if (skippedWhy(c)) return "dash";
  if (c.state === "passed") return "pass";
  if (c.state === "failed" || c.state === "timed_out") return "fail";
  if (c.state === "running") return "live";
  return "ring";
}

/** The time beside a command: what it took, or, while it runs, how long it has run; "skipped" for a check skipped by its
 *  paths. */
export function commandTime(c: CiCommand, now = Date.now()): string {
  if (skippedWhy(c)) return "skipped";
  if (c.state === "running") return c.started_at ? fmtDuration(since(c.started_at, now)) : "";
  if (c.duration_ms != null && commandMark(c) !== "ring") return fmtDuration(c.duration_ms);
  return c.state === "timed_out" ? "timed out" : "";
}

/** Lines a command's log shows before Full log. */
export const TAIL_LINES = 30;

/** The end of a log: its last `n` lines, and whether there are more. */
export function logTail(log: string, n = TAIL_LINES): { lines: string[]; more: boolean } {
  const all = log.replace(/\s+$/, "").split("\n");
  if (all.length === 1 && all[0] === "") return { lines: [], more: false };
  return { lines: all.slice(-n), more: all.length > n };
}

/** A log line that reads as an error: shown in the bad tone. */
export function isErrorLine(line: string): boolean {
  return /\b(error|errors|failed|failure|fail|panicked|panic|exception)\b|✗|✘|×\s|AssertionError|FAILED|ERR!/i.test(line) && !/\b0 (failed|errors?)\b/i.test(line);
}

/** A CI run in Loft CI's queue (`GET /api/loft-ci/queue`), running or waiting: what it is for and where it leads. */
export type CiQueueRun = {
  id: string;
  project: string;
  kind: "ticket" | "final_review" | "every_check" | "recipe_try" | "other" | string;
  /** The ticket's number, or the final review's spec PR's. */
  number?: number | null;
  /** The ticket's title, or the spec's. */
  title?: string | null;
  /** The ticket's Loft issue, or the spec's; null without one. */
  issue_id?: string | null;
  /** The ticket's page on GitHub, or the spec PR's. */
  url?: string | null;
  /** A recipe try: the Lead that tried it. */
  agent_id?: string | null;
  agent_name?: string | null;
  started_at?: string | null;
  /** While it waits: its place, why (the whole queue being around it) and when it should start. */
  queue?: CiQueue | null;
};

/** The CI slots Loft suggests instead, and the numbers behind it, of the last 7 days. `more`: how long CI runs waited
 *  for a CI slot, and the CPU meanwhile (from 0 to 1). `fewer`: the least free memory with CI runs at once, as a share of
 *  the machine's, and how many ran then (null when it didn't fall too low), and how many timed out beside another. */
export type CiSuggestion = {
  ci_slots: number;
  more?: { waited_ms: number; cpu: number };
  fewer?: { memory?: { free: number; runs: number } | null; timed_out: number };
};

/** Loft CI's whole queue, of every project: the runs running and those that wait, in the order they start. */
export type CiQueueView = { ci_slots: number; running: CiQueueRun[]; waiting: CiQueueRun[]; suggestion?: CiSuggestion | null };

const slotsText = (n: number) => `${n} CI slot${n === 1 ? "" : "s"}`;
// Never rounded up: what falls under a line never reads as the line.
const percent = (share: number) => `${Math.floor(share * 100 + 1e-9)}%`;

/** A suggestion as the card says it: what to do (`head`), why (`why`, its measures in backticks), the button's words and
 *  the tone. Only the reasons that hold are there. */
export function suggestionText(s: CiSuggestion): { head: string; why: string; button: string; tone: "accent" | "warn" } | null {
  const button = `Use ${slotsText(s.ci_slots)}`;
  if (s.more)
    return { head: `Try ${slotsText(s.ci_slots)}.`, why: `In the last 7 days, CI runs waited \`${fmtSpan(s.more.waited_ms / 1000)}\` for a CI slot with the CPU at \`${percent(s.more.cpu)}\`, and there's memory for one more.`, button, tone: "accent" };
  if (!s.fewer) return null;
  const { memory, timed_out } = s.fewer;
  const why = [
    memory && `free memory fell to \`${percent(memory.free)}\` with ${memory.runs} CI runs at once`,
    timed_out > 0 && `${timed_out} run${timed_out === 1 ? "" : "s"} timed out beside another`,
  ].filter(Boolean);
  return { head: `Go back to ${slotsText(s.ci_slots)}.`, why: `In the last 7 days, ${why.join(", and ")}.`, button, tone: "warn" };
}

/** How a run of the queue is named: its project and number in mono (`ref`), and what follows. `own`: on its project's
 *  page, without the project's name. */
export function queueName(r: CiQueueRun, own = false): { ref: string; rest: string } {
  const ref = (what: string) => [own ? "" : r.project, what].filter(Boolean).join(" ");
  const number = r.number != null ? `#${r.number}` : "";
  if (r.kind === "ticket") return { ref: ref(number), rest: r.title ?? "" };
  if (r.kind === "final_review") return { ref: ref(number), rest: "Final review" };
  if (r.kind === "every_check") return { ref: ref(number), rest: "Every check" };
  if (r.kind === "recipe_try") return { ref: ref("recipe try"), rest: r.agent_name ? `by ${r.agent_name}` : "" };
  return { ref: ref(""), rest: "CI run" };
}

/** Where a run of the queue leads: a ticket to its Loft issue, the final review to its spec's, a recipe try to its
 *  Lead's chat. Without that, the page on GitHub, or the project's page. */
export function queueHref(r: CiQueueRun): string {
  if (r.issue_id) return `/issues/${r.issue_id}`;
  if (r.agent_id) return `/agents/${r.agent_id}`;
  return r.url ?? projectHref(r.project);
}

/** The runs of `project` in the queue. */
export const queueOf = (q: CiQueueView, project: string): Pick<CiQueueView, "running" | "waiting"> => ({
  running: q.running.filter((r) => r.project === project),
  waiting: q.waiting.filter((r) => r.project === project),
});

/** Why a number of CI slots that isn't one is refused, before it's sent. */
export const CI_SLOTS_REFUSED = "CI slots is a whole number, 1 or more.";

/** The CI slots typed, or null when they aren't a whole number of at least 1. */
export function parseSlots(typed: string): number | null {
  const n = Number(typed);
  return typed.trim() !== "" && Number.isInteger(n) && n >= 1 ? n : null;
}
