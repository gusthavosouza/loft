import { test } from "node:test";
import assert from "node:assert/strict";
import { ciMark, commandMark, commandTime, skippedNote, skippedWhy, isErrorLine, logTail, openedCommand, placeText, runHead, runNote, slowCommand, startsIn, waitLine, type CiCommand, type CiQueue, type CiRun, type CiRunBrief, parseSlots, queueHref, queueName, queueOf, suggestionText, type CiQueueRun, lostParts } from "../src/lib/loftCi.ts";
import { finalReviewRow, ticketsOf, type DeliverySummary } from "../src/lib/specViews.ts";
import type { Task } from "../src/lib/api.ts";

const NOW = Date.parse("2026-12-15T12:00:00Z");
const brief = (o: Partial<CiRunBrief>): CiRunBrief => ({ id: "r1", state: "passed", sha: "a41c9e2ffff", commit: "a41c9e2ffff", ...o });
const cmd = (name: string, state: string, o: Partial<CiCommand> = {}): CiCommand => ({ phase: "check", name, run: `pnpm ${name}`, timeout: "5m", state, ...o });
const run = (o: Partial<CiRun>): CiRun => ({ id: "r1", project: "kiln", state: "passed", sha: "a41c9e2ffff", commands: [], ...o });

test("a ticket's loft-ci mark says each state of its CI run in a word or a mark, with its tone", () => {
  assert.deepEqual(ciMark(brief({ state: "queued" }), null, NOW), { text: "loft-ci queued", tone: "muted", live: false });
  assert.deepEqual(ciMark(brief({ state: "running", started_at: "2026-12-15T11:58:48Z" }), null, NOW), { text: "loft-ci 1m 12s", tone: "muted", live: true }, "running: the live dot and the time running");
  assert.deepEqual(ciMark(brief({ state: "passed" }), null, NOW), { text: "loft-ci ✓", tone: "good", live: false });
  assert.deepEqual(ciMark(brief({ state: "failed" }), null, NOW), { text: "loft-ci ✗", tone: "bad", live: false });
  assert.deepEqual(ciMark(brief({ state: "passed", flaky: ["test"] }), null, NOW), { text: "loft-ci ✓ flaky", tone: "warn", live: false }, "failed, then passed on the retry");
  for (const b of [brief({ state: "failed", environment: "`test` ran a command this machine doesn't have" }), brief({ state: "error", error: "git failed" })])
    assert.deepEqual(ciMark(b, null, NOW), { text: "loft-ci can't run", tone: "bad", live: false }, b.state);
  assert.deepEqual(ciMark(null, "Couldn't fetch", NOW)?.text, "loft-ci can't run", "Loft couldn't even ask for it");
  // Without Loft CI there's no mark: the ticket keeps GitHub's ci verdict.
  assert.equal(ciMark(null, null, NOW), null);
});

test("a ticket with a CI run carries it from the Delivery to its row", () => {
  const spec = { id: "s1", state: "open", github: { repo: "o/r", number: 9 } } as unknown as Task;
  const d = { state: "running", repo: "o/r", spec: 9, spec_id: "", local: false, tickets: [{ number: 10, title: "T", state: "review", skipped: "", loft_ci_run: brief({ state: "running" }), loft_ci_error: null }, { number: 11, title: "U", state: "open", skipped: "" }] } as unknown as DeliverySummary;
  const [a, b] = ticketsOf(spec, d, []);
  assert.equal(a.loftCi?.state, "running");
  assert.equal(b.loftCi, null, "no CI run, no mark");
});

test("an open CI run's top line says its state, commit, duration and when", () => {
  const failed = run({ state: "failed", duration_ms: 228_000, ended_at: "2026-12-15T11:54:00Z" });
  assert.deepEqual(runHead(failed, brief({ state: "failed" }), NOW), { word: "failed", tone: "bad", rest: "a41c9e2 · 3m 48s · 6m ago" });
  assert.deepEqual(runHead(run({ state: "running", started_at: "2026-12-15T11:58:48Z", sha: "b7d03f1aa" }), null, NOW), { word: "running · 1m 12s", tone: "live", rest: "b7d03f1" });
  assert.deepEqual(runHead(run({ state: "queued", sha: "e02c5a8bb" }), null, NOW), { word: "queued", tone: "muted", rest: "e02c5a8" });
  assert.equal(runHead(run({ state: "failed", environment: { command: 0, why: "x" } }), null, NOW).word, "can't run");
});

test("a CI run says which checks it skipped by their paths and why, and that the final review runs them all", () => {
  const skipped = (name: string, ...unchanged: string[]) => cmd(name, "skipped", { unchanged });
  const one = run({ duration_ms: 112_000, ended_at: "2026-12-15T11:54:00Z", commands: [cmd("install", "passed", { phase: "prepare" }), cmd("web tests", "passed"), skipped("backend tests", "backend/**", "Cargo.lock")] });
  assert.deepEqual(runHead(one, null, NOW), { word: "passed · 1 check skipped", tone: "good", rest: "a41c9e2 · 1m 52s · 6m ago" });
  assert.equal(skippedNote(one), "The final review runs every check.");
  const c = one.commands[2];
  assert.deepEqual([commandMark(c), skippedWhy(c), commandTime(c, NOW)], ["dash", "nothing changed in backend/**, Cargo.lock", "skipped"]);
  const all = run({ commands: [cmd("install", "passed", { phase: "prepare" }), skipped("web tests", "web/**"), skipped("backend tests", "backend/**")] });
  assert.equal(runHead(all, null, NOW).word, "passed · every check skipped");
  assert.equal(skippedNote(all), "Nothing this branch changed is in a path the checks cover. The final review runs every check.");
  assert.equal(runHead(run({ commands: [cmd("lint", "passed"), skipped("a", "a"), skipped("b", "b")] }), null, NOW).word, "passed · 2 checks skipped");
  assert.equal(runHead({ ...one, flaky: ["web tests"] }, null, NOW).word, "passed · flaky · 1 check skipped");
  // The ticket's mark stays a pass.
  assert.equal(ciMark(brief({ state: "passed" }), null, NOW)?.text, "loft-ci ✓");
  // One skipped by a failed prepare command or a cancel is as before.
  const cut = cmd("lint", "skipped");
  assert.deepEqual([commandMark(cut), skippedWhy(cut), commandTime(cut, NOW)], ["ring", null, ""]);
  assert.equal(skippedNote(run({ state: "failed", commands: [cmd("lint", "failed"), skipped("a", "a")] })), null);
  assert.equal(skippedNote(run({ commands: [cmd("lint", "passed")] })), null);
});

test("a CI run reused from another commit with the same content says so, and leads with the ticket's commit", () => {
  const reused = run({ state: "passed", sha: "7f2a9b4cc", duration_ms: 271_000, ended_at: "2026-12-15T10:00:00Z" });
  const b = brief({ state: "passed", sha: "7f2a9b4cc", commit: "c9e11d0dd", reused: true });
  assert.deepEqual(runHead(reused, b, NOW), { word: "passed", tone: "good", rest: "c9e11d0 · 4m 31s" });
  assert.deepEqual(runNote(reused, b, NOW), { kind: "reused", text: "Reused: the same code passed on 7f2a9b4, 2h ago. Nothing ran again." });
  assert.equal(ciMark(b, null, NOW)?.text, "loft-ci ✓", "the mark stays a pass");
  assert.equal(runNote(reused, brief({ reused: false }), NOW), null, "its own commit's run says nothing");
});

test("the note under an open CI run: why it waits, that it ran twice, why the machine failed", () => {
  assert.deepEqual(runNote(run({ state: "queued", queue: null }), null, NOW), { kind: "wait", text: "Waits for its turn." }, "its place not told");
  assert.equal(runNote(run({ state: "failed", first: [] }), null, NOW)?.text, "Ran twice: the retry from scratch failed too.");
  assert.equal(runNote(run({ state: "failed" }), null, NOW), null, "a failure not run again says nothing");
  assert.equal(runNote(run({ state: "failed", environment: { command: 1, why: "`test` ran past its timeout of 5m" } }), null, NOW)?.kind, "machine");
});

test("the note under an open CI run run again alone: waiting for the runs running, then how its second run ended (#835)", () => {
  assert.deepEqual(runNote(run({ state: "running", alone: true, beside: true }), null, NOW), { kind: "wait", text: "Ran beside another CI run: waits for the CI runs running to finish, to run again alone." });
  assert.equal(runNote(run({ state: "running", alone: true, first: [cmd("test", "timed_out")] }), null, NOW), null, "running again: the run says so");
  const first = [cmd("lint", "passed"), cmd("test", "timed_out")];
  assert.deepEqual(runNote(run({ state: "passed", alone: true, first }), null, NOW), { kind: "twice", text: "Ran twice: test timed out beside another CI run, then passed alone." });
  assert.equal(runNote(run({ state: "failed", alone: true, first }), null, NOW)?.text, "Ran twice: test timed out beside another CI run, then failed alone.");
  assert.equal(runNote(run({ state: "failed", alone: true, first: [cmd("test", "failed")] }), null, NOW)?.text, "Ran twice: the retry from scratch, alone, failed too.");
  // Timed out again, alone: the machine's failure, as before.
  assert.equal(runNote(run({ state: "failed", alone: true, first, environment: { command: 1, why: "`test` ran past its timeout of 5m, even when Loft ran it again alone on this machine" } }), null, NOW)?.kind, "machine");
});

test("the command that failed, or the one running, opens its log with the run", () => {
  const cmds = [cmd("install", "passed", { phase: "prepare" }), cmd("lint", "passed"), cmd("test", "failed"), cmd("types", "failed")];
  assert.equal(openedCommand(run({ state: "failed", commands: cmds })), 2);
  assert.equal(openedCommand(run({ state: "running", commands: [cmd("lint", "passed"), cmd("types", "running"), cmd("test", "waiting")] })), 1);
  assert.equal(openedCommand(run({ state: "failed", commands: cmds, environment: { command: 3, why: "x" } })), 3, "the machine's failure");
  assert.equal(openedCommand(run({ state: "passed", commands: [cmd("lint", "passed")] })), null, "a green run opens nothing");
  assert.deepEqual(["passed", "failed", "timed_out", "running", "waiting", "skipped"].map((s) => commandMark(cmd("x", s))), ["pass", "fail", "fail", "live", "ring", "ring"]);
});

test("a command's log shows its last lines, with Full log when there are more, and its error lines stand out", () => {
  const log = Array.from({ length: 40 }, (_, i) => `line ${i + 1}`).join("\n") + "\n";
  const t = logTail(log, 30);
  assert.equal(t.lines.length, 30);
  assert.equal(t.lines[0], "line 11");
  assert.equal(t.more, true);
  assert.deepEqual(logTail("a\nb\n", 30), { lines: ["a", "b"], more: false });
  assert.deepEqual(logTail(""), { lines: [], more: false });
  for (const l of [" ✗ src/retry.test.ts > backs off after a 503", "   AssertionError: expected 3 to be 4", " Test Files  1 failed | 11 passed (12)", "error[E0308]: mismatched types", "thread 'x' panicked at src/a.rs"]) assert.ok(isErrorLine(l), l);
  for (const l of [" ✓ src/queue.test.ts (12)", "test result: ok. 12 passed; 0 failed", "   Duration  2m 08s"]) assert.ok(!isErrorLine(l), l);
});

const inLine = (o: Partial<CiQueue> = {}): CiQueue => ({ position: 2, in_line: "2nd in line", wait: "slot", lock: null, text: "Waits for a CI slot: kiln #417 is next, and atlas #88 is running.", starts_at: "2026-12-15T12:09:00Z", ...o });

test("a CI run waiting in line says its place on the mark, and why under its row while it's closed", () => {
  assert.deepEqual(ciMark(brief({ state: "queued", queue: inLine() }), null, NOW), { text: "loft-ci 2nd in line", tone: "muted", live: false });
  assert.equal(ciMark(brief({ state: "queued", queue: inLine({ position: 1, in_line: "next in line" }) }), null, NOW)?.text, "loft-ci next in line");
  // Waiting to run again alone, it runs on the server but waits in line.
  assert.equal(ciMark(brief({ state: "running", started_at: "2026-12-15T11:58:48Z", queue: inLine({ position: 1, in_line: "next in line", wait: "alone" }) }), null, NOW)?.text, "loft-ci next in line");
  assert.equal(waitLine(brief({ state: "queued", queue: inLine() })), "Waits for a CI slot: kiln #417 is next, and atlas #88 is running.");
  assert.equal(waitLine(brief({ state: "running" })), null, "nothing under a run that doesn't wait");
  assert.equal(waitLine(null), null);
});

test("an open CI run waiting in line leads with its place, when it should start and its commit, then why", () => {
  const waiting = run({ state: "queued", sha: "a41c9e2ffff", queue: inLine() });
  assert.deepEqual(runHead(waiting, null, NOW), { word: "2nd in line · starts in about 9 min", tone: "plain", rest: "a41c9e2" });
  assert.deepEqual(runNote(waiting, null, NOW), { kind: "wait", text: "Waits for a CI slot: kiln #417 is next, and atlas #88 is running." });
  // Without an estimate (or once it has gone by), only its place.
  assert.equal(runHead(run({ state: "queued", queue: inLine({ position: 1, in_line: "next in line", starts_at: null }) }), null, NOW).word, "next in line");
  assert.equal(runHead(run({ state: "queued", queue: inLine({ starts_at: "2026-12-15T11:59:00Z" }) }), null, NOW).word, "2nd in line");
  // A CI lock's name comes in backticks, for the mono face.
  const lock = inLine({ wait: "lock", lock: "port:5432", text: "Waits for the CI lock `port:5432`: atlas's final review of #88 is using it." });
  assert.equal(runNote(run({ state: "queued", queue: lock }), null, NOW)?.text, lock.text);
  // Waiting to run again alone: its place, and why it runs again.
  const alone = run({ state: "running", alone: true, beside: true, queue: inLine({ position: 1, in_line: "next in line", wait: "alone", starts_at: null, text: "Runs again alone: test timed out beside another CI run. Waits for atlas #88 to finish." }) });
  assert.deepEqual(runHead(alone, null, NOW), { word: "next in line", tone: "plain", rest: "a41c9e2" });
  assert.equal(runNote(alone, null, NOW)?.text, "Runs again alone: test timed out beside another CI run. Waits for atlas #88 to finish.");
});

test("when a waiting CI run should start reads in whole minutes, at least 1, and goes once it's gone by", () => {
  assert.equal(startsIn(inLine(), NOW), "about 9 min");
  assert.equal(startsIn(inLine({ starts_at: "2026-12-15T12:00:20Z" }), NOW), "about 1 min");
  assert.equal(startsIn(inLine({ starts_at: "2026-12-15T12:08:01Z" }), NOW), "about 9 min");
  assert.equal(startsIn(inLine({ starts_at: "2026-12-15T12:00:00Z" }), NOW), null);
  assert.equal(startsIn(inLine({ starts_at: null }), NOW), null);
  assert.equal(placeText(inLine(), NOW), "2nd in line · starts in about 9 min");
  assert.equal(placeText(inLine({ starts_at: null }), NOW), "2nd in line");
});

test("the Delivery card's Final review row shows only once the final review has a CI run, with its state", () => {
  const q = brief({ id: "f1", state: "queued", queue: inLine({ position: 1, in_line: "next in line" }) });
  assert.equal(finalReviewRow({ state: "final_review", final_loft_ci_run: null }), null);
  assert.equal(finalReviewRow({ state: "running" }), null, "an older server sends none");
  assert.deepEqual(finalReviewRow({ state: "final_review", final_loft_ci_run: q }), { run: q, name: "Final review", text: "reviewing", tone: "accent" });
  assert.equal(finalReviewRow({ state: "final_fixes", final_loft_ci_run: q })?.text, "fixing");
  assert.equal(finalReviewRow({ state: "ready", final_loft_ci_run: brief({ state: "passed" }) })?.text, "done");
  assert.equal(ciMark(finalReviewRow({ state: "final_review", final_loft_ci_run: q })?.run, null, NOW)?.text, "loft-ci next in line");
});

test("the last row is Every check with no final review, and done with its tick only once the PR is ready", () => {
  const row = (state: string, run: string, step = state, kind = "every_check", tickets = [{ state: "closed" }]) => {
    const r = finalReviewRow({ state, tickets, final_row: { kind, step }, final_loft_ci_run: brief({ state: run }) });
    return [r?.name, r?.text, r?.tone];
  };
  for (const run of ["queued", "running", "failed", "passed"]) assert.deepEqual(row("running", run), ["Every check", "checking", "accent"], run);
  // Stopped: the word of the step it stopped at, whatever its run says.
  assert.deepEqual(row("stalled", "error", "running"), ["Every check", "checking", "muted"], "Loft CI couldn't run it");
  assert.deepEqual(row("paused", "cancelled", "running"), ["Every check", "checking", "muted"]);
  assert.deepEqual(row("stalled", "failed", "final_fixes"), ["Every check", "fixing", "muted"]);
  assert.deepEqual(row("final_fixes", "failed"), ["Every check", "fixing", "accent"]);
  assert.deepEqual(row("needs_human", "failed"), ["Every check", "Needs you", "warn"]);
  assert.deepEqual(row("ready", "passed"), ["Every check", "done", "good"]);
  assert.deepEqual(row("settled", "cancelled"), ["Every check", "done", "muted"], "its PR closed meanwhile");
  assert.deepEqual(row("paused", "cancelled", "final_review", "final_review"), ["Final review", "reviewing", "muted"]);
  assert.deepEqual(row("stalled", "failed", "final_fixes", "final_review"), ["Final review", "fixing", "muted"]);
  assert.deepEqual(row("ready", "passed", "ready", "final_review"), ["Final review", "done", "good"]);
  // A ticket added since is built before either.
  assert.deepEqual(row("running", "passed", "running", "every_check", [{ state: "started" }]), ["Every check", "waiting", "muted"]);
  assert.deepEqual(row("running", "passed", "running", "final_review", [{ state: "started" }]), ["Final review", "waiting", "muted"]);
});

const queued = (over: Partial<CiQueueRun> = {}): CiQueueRun => ({ id: "r", project: "kiln", kind: "ticket", number: 417, title: "Retry queue for offline edits", issue_id: "i-417", url: "https://github.com/octo/kiln/issues/417", ...over });

test("a run in the queue is named by its project and ticket, its final review or its Lead's recipe try, without the project on its own page", () => {
  assert.deepEqual(queueName(queued()), { ref: "kiln #417", rest: "Retry queue for offline edits" });
  assert.deepEqual(queueName(queued(), true), { ref: "#417", rest: "Retry queue for offline edits" });
  assert.deepEqual(queueName(queued({ project: "atlas", kind: "final_review", number: 88, title: "Search filters" })), { ref: "atlas #88", rest: "Final review" });
  assert.deepEqual(queueName(queued({ project: "atlas", kind: "every_check", number: 88, title: "Search filters" })), { ref: "atlas #88", rest: "Every check" });
  assert.deepEqual(queueName(queued({ project: "loom", kind: "recipe_try", number: null, title: null, agent_name: "Loom Lead" })), { ref: "loom recipe try", rest: "by Loom Lead" });
  assert.deepEqual(queueName(queued({ kind: "recipe_try", number: null, agent_name: null }), true), { ref: "recipe try", rest: "" }, "its Lead is gone");
  assert.deepEqual(queueName(queued({ kind: "other", number: null, title: null })), { ref: "kiln", rest: "CI run" });
  assert.deepEqual(queueName(queued({ kind: "other", number: null, title: null }), true), { ref: "", rest: "CI run" });
});

test("a run in the queue leads to its ticket, its spec or its Lead's chat, or to GitHub or the project's page without one", () => {
  assert.equal(queueHref(queued()), "/issues/i-417");
  assert.equal(queueHref(queued({ kind: "final_review", issue_id: "spec-80" })), "/issues/spec-80");
  assert.equal(queueHref(queued({ issue_id: null })), "https://github.com/octo/kiln/issues/417");
  assert.equal(queueHref(queued({ kind: "recipe_try", issue_id: null, url: null, agent_id: "lead-1" })), "/agents/lead-1");
  assert.equal(queueHref(queued({ kind: "other", issue_id: null, url: null, project: "work/isa" })), "/projects/work%2Fisa");
});

test("a project's part of the queue keeps each run's place in the whole line", () => {
  const q = { ci_slots: 1, running: [queued({ id: "a", project: "atlas" })], waiting: [queued({ id: "b", project: "orbit", queue: inLine({ position: 1 }) }), queued({ id: "c", queue: inLine({ position: 2 }) })] };
  const mine = queueOf(q, "kiln");
  assert.deepEqual([mine.running.length, mine.waiting.map((r) => [r.id, r.queue?.position])], [0, [["c", 2]]]);
});

test("the CI slots typed are a whole number of at least 1", () => {
  assert.deepEqual(["1", " 3 ", "64"].map(parseSlots), [1, 3, 64]);
  assert.deepEqual(["0", "-1", "1.5", "", "  ", "two"].map(parseSlots), [null, null, null, null, null, null]);
});

test("a suggestion of CI slots says what to do, only the reasons that hold with their numbers, and what its button does", () => {
  assert.deepEqual(suggestionText({ ci_slots: 2, more: { waited_ms: 72 * 60_000, cpu: 0.34 } }), {
    head: "Try 2 CI slots.",
    why: "In the last 7 days, CI runs waited `1h 12m` for a CI slot with the CPU at `34%`, and there's memory for one more.",
    button: "Use 2 CI slots",
    tone: "accent",
  });
  assert.match(suggestionText({ ci_slots: 3, more: { waited_ms: 30 * 60_000, cpu: 0.499 } })!.why, /waited `30m` for a CI slot with the CPU at `49%`/, "under half never reads as half");
  const fewer = (memory: { free: number; runs: number } | null, timed_out: number, ci_slots = 1) => suggestionText({ ci_slots, fewer: { memory, timed_out } })!;
  assert.deepEqual(fewer({ free: 0.0625, runs: 2 }, 1), {
    head: "Go back to 1 CI slot.",
    why: "In the last 7 days, free memory fell to `6%` with 2 CI runs at once, and 1 run timed out beside another.",
    button: "Use 1 CI slot",
    tone: "warn",
  });
  assert.equal(fewer({ free: 0.0999, runs: 3 }, 0, 2).why, "In the last 7 days, free memory fell to `9%` with 3 CI runs at once.");
  assert.equal(fewer(null, 2, 2).why, "In the last 7 days, 2 runs timed out beside another.");
  assert.equal(fewer(null, 2, 2).button, "Use 2 CI slots");
});

test("a CI run's command past its slow time shows both times, and nothing before it, without a usual time or once it ended (#840)", () => {
  const pace = { command: 1, name: "test", started_at: "2026-12-15T11:35:58Z", usual_ms: 540_000, slow_at: "2026-12-15T11:53:58Z" };
  const running = brief({ state: "running", pace });
  assert.deepEqual(slowCommand(running, NOW), { command: 1, text: "test: 24m, usually 9m" });
  assert.equal(slowCommand(running, Date.parse("2026-12-15T11:53:57Z")), null, "not slow yet");
  assert.equal(slowCommand(running, Date.parse("2026-12-15T12:40:00Z"))?.text, "test: 1h 4m, usually 9m", "its time runs");
  assert.equal(slowCommand(brief({ state: "running", pace: null }), NOW), null, "no usual time, or nothing runs");
  assert.equal(slowCommand(brief({ state: "cancelled", pace }), NOW), null);
  assert.equal(slowCommand(null, NOW), null);
});

test("a command's time is what it took, or how long it has run", () => {
  assert.equal(commandTime(cmd("test", "running", { started_at: "2026-12-15T11:35:58Z" }), NOW), "24m 2s");
  assert.equal(commandTime(cmd("test", "running"), NOW), "", "an older Loft doesn't say when it started");
  assert.equal(commandTime(cmd("lint", "passed", { duration_ms: 41_000 }), NOW), "41s");
  assert.equal(commandTime(cmd("test", "waiting"), NOW), "");
  assert.equal(commandTime(cmd("test", "timed_out"), NOW), "timed out");
});

test("a part of the time lost is there only when it took a second or more, in a colour of its own", () => {
  const lost = { slot_ms: null, project_ms: 0, lock_ms: 999, cancelled_ms: 1000, again_ms: 5000, unrecorded_ms: 0 };
  assert.deepEqual(lostParts(lost).map((p) => [p.key, p.color, p.ms]), [["cancelled_ms", "bg-chart-4", 1000], ["again_ms", "bg-chart-5", 5000]]);
});
