// A spec's page shows the design wait (#1124) only on a spec this Loft delivers, not on one another Owner does (#650, #1130),
// with one Skip design beside its UI grill for every ticket that waits (#681), in jsdom against a fake API.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia", "getComputedStyle"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} unobserve() {} disconnect() {} } });

// Who owns spec #60 on GitHub, as the spec's Delivery read says.
let owner: { owner: string | null; owner_is_you: boolean } = { owner: "pedro", owner_is_you: false };
const designWait = { tickets: ["octo/loft#61"], designer: { agent_id: "des", agent_name: "Designer" } };
const posted: string[] = [];
let refuse: string | null = null;
let postHeld: Promise<void> | undefined;
// What the spec's own Delivery read adds (#739): the Follow-ups it left, which the board's summary never carries.
let issueExtra: object = {};
// The CI runs of Loft CI the fake has, by id; the reads of them, as asked; and a read held until the test lets it go.
const ciRuns: Record<string, object> = {};
const ciReads: string[] = [];
const ciHeld: Record<string, Promise<void>> = {};
globalThis.fetch = (async (url: string, init?: RequestInit) => {
  if (init?.method === "POST") {
    posted.push(url);
    await postHeld;
    if (refuse) return new Response(JSON.stringify({ error: refuse }), { status: 400 });
    return new Response(JSON.stringify({ ok: true, message: "Skipped.", state: "planned", started: false }), { status: 200 });
  }
  const run = url.match(/\/loft-ci\/runs\/([^/?]+)(?:\?logs=([\d,]*))?$/);
  if (run) {
    ciReads.push(url.slice(url.indexOf("/loft-ci/")));
    const held = ciRuns[run[1]] as { commands?: { log?: string }[] } | undefined;
    await ciHeld[run[1]];
    // Only the logs asked for, as the server sends them.
    const only = run[2]?.split(",").filter(Boolean).map(Number);
    const sent = held && only ? { ...held, commands: held.commands?.map((c, i) => (only.includes(i) ? c : { ...c, log: undefined })) } : held;
    return new Response(JSON.stringify({ run: sent }), { status: 200 });
  }
  const body = url.endsWith("/issues/spec-6/delivery") ? { state: "planned", started: false, ...owner, github_tickets: [], design_wait: designWait, ...issueExtra } : [];
  return new Response(JSON.stringify(body), { status: 200 });
}) as typeof fetch;

let vite: ViteDevServer;
let SpecPanel: (p: object) => ReactNode;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ SpecPanel } = await vite.ssrLoadModule("/src/pages/SpecViews.tsx"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
});
after(() => vite.close());

const spec = {
  id: "spec-6", title: "Empty states", description: "", labels: ["spec"], owner: "", state: "open", kind: "work", status: "todo", priority: "normal",
  github: { repo: "octo/loft", number: 60, url: "", state: "open", updated_at: "", sub_total: 1 }, project: "loft", agent_id: null, parent_id: null,
  depends_on: [], due_at: null, created_by: "user", note: "", summary: "", error: "", created_at: "", updated_at: "", started_at: null, completed_at: null,
};
const summary = {
  repo: "octo/loft", spec: 60, spec_id: "spec-6", local: false, state: "planned", started: false, design_wait: designWait,
  tickets: [{ number: 61, title: "Empty state", state: "open", skipped: "" }],
};
const settle = () => act(() => new Promise((r) => setTimeout(r, 150)));
async function render(s: object = summary, sp: object = spec) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  const props = (deliveries: object[]) => ({ spec: sp, tasks: [], deliveries, agentById: new Map(), openTicket: () => {}, reload: () => reloads.push(rerender) });
  // The page's reload reads the summaries again: here, the Delivery as the fake now has it.
  const reloads: (() => void)[] = [];
  let now: object = s;
  const rerender = () => act(() => root.render(h(MemoryRouter as any, {}, h(SpecPanel as any, props([now])))));
  rerender();
  await settle();
  return { div, unmount: () => act(() => root.unmount()), reloads, set: (x: object) => (now = x) };
}
const button = (el: Element, text: string) => [...el.querySelectorAll("button")].some((b) => b.textContent === text);

test("a spec another Owner delivers shows no design wait nor UI grill on its page, as it shows no Start delivery", async () => {
  owner = { owner: "pedro", owner_is_you: false };
  const { div, unmount } = await render();
  try {
    assert.ok(div.querySelector('[data-spec-owner="other"]'), div.textContent!);
    assert.ok(!div.querySelector("[data-design-wait]"), div.textContent!);
    assert.ok(!button(div, "UI grill") && !button(div, "Start delivery"), div.textContent!);
  } finally {
    unmount();
  }
});

test("once it's yours (Take over, or no other Owner), the page shows the design wait and its UI grill", async () => {
  owner = { owner: "octo-me", owner_is_you: true };
  const { div, unmount } = await render();
  try {
    assert.ok(div.querySelector("[data-design-wait]"), div.textContent!);
    assert.ok(button(div, "UI grill") && button(div, "Start delivery"), div.textContent!);
  } finally {
    unmount();
  }
});

test("a spec's page has one Skip design beside UI grill, which skips every ticket that waits; the wait goes once read again", async () => {
  owner = { owner: "octo-me", owner_is_you: true };
  (posted.length = 0), (refuse = null);
  const waiting = { ...summary, design_wait: { ...designWait, tickets: ["octo/loft#61", "octo/loft#63"] }, tickets: [...summary.tickets, { number: 62, title: "Store", state: "open", skipped: "" }, { number: 63, title: "List", state: "open", skipped: "" }] };
  const { div, unmount, reloads, set } = await render(waiting);
  try {
    const line = div.querySelector("[data-design-wait]")!;
    assert.deepEqual([...line.querySelectorAll("button")].map((b) => b.textContent), ["UI grill", "Skip design"]);
    assert.equal(div.querySelectorAll("[data-skip-design]").length, 1, "no Skip design per ticket row");
    assert.equal(div.querySelector<HTMLButtonElement>("[data-skip-design]")!.title, "Builds them now, without mockups. The Designer still reviews them.");
    set({ ...waiting, design_wait: null });
    await act(async () => div.querySelector<HTMLButtonElement>("[data-skip-design]")!.click());
    await settle();
    assert.deepEqual(posted, ["/api/issues/spec-6/skip-design"]);
    reloads.forEach((r) => r());
    await settle();
    assert.equal(div.querySelector("[data-design-wait]"), null, div.textContent!);
  } finally {
    unmount();
  }
});

test("a refused Skip design on a spec's page says why under the wait", async () => {
  owner = { owner: "octo-me", owner_is_you: true };
  (posted.length = 0), (refuse = "No ticket of spec #60 waits for the design, so there's nothing to skip.");
  const { div, unmount } = await render();
  try {
    await act(async () => div.querySelector<HTMLButtonElement>("[data-skip-design]")!.click());
    await settle();
    assert.match(div.querySelector("[data-design-wait]")!.textContent ?? "", /No ticket of spec #60 waits for the design, so there's nothing to skip\.$/);
  } finally {
    refuse = null;
    unmount();
  }
});

test("started and held only by the design, the page says so in warn with the wait's buttons under it, said once (#682)", async () => {
  owner = { owner: "octo-me", owner_is_you: true };
  const held = { ...summary, state: "running", started: true, can_pause: true, state_line: { tone: "needs_you", text: "Needs you: #61 waits for your design approval" }, design_wait: { ...designWait, tickets: ["#61"], numbers: [61], holds: true } };
  const { div, unmount } = await render(held);
  try {
    assert.equal(div.querySelector("[data-delivery-badge]")!.textContent, "Needs you");
    const reason = [...div.querySelectorAll(".text-warn")].find((e) => e.textContent === "#61 waits for your design approval");
    assert.ok(reason, div.textContent!);
    const wait = div.querySelector("[data-design-wait]")!;
    assert.equal(wait.getAttribute("data-design-wait"), "buttons");
    assert.deepEqual([...wait.querySelectorAll("button")].map((b) => b.textContent), ["UI grill", "Skip design"]);
    assert.ok(reason!.compareDocumentPosition(wait) & Node.DOCUMENT_POSITION_FOLLOWING, "the buttons go under the reason");
  } finally {
    unmount();
  }
});

test("a done Delivery's page lists the Follow-ups it left, which only the spec's own Delivery read carries (#739)", async () => {
  owner = { owner: "octo-me", owner_is_you: true };
  const measures = { started_at: "2026-12-14T12:00:00Z", ended_at: "2026-12-14T15:05:00Z", elapsed_secs: 11100, live: false, change_rounds: 2, by: { qa: 1, ci: 1 }, final: [], flaky: [] };
  const follow_ups = [
    { id: "fu-h", title: "Session token written in plain text to sync.log", severity: "high", role: "security", ticket: 61, ticket_title: "", state: "open" },
    { id: "fu-l", title: "Settings sheet clips long project names", severity: "low", role: "designer", ticket: 0, ticket_title: "", state: "open" },
  ];
  // As the server answers: GET /api/issues/<spec>/delivery adds measures.follow_ups; GET /api/deliveries/summary doesn't.
  issueExtra = { state: "ready", started: true, measures: { ...measures, follow_ups } };
  const done = { ...summary, state: "ready", started: true, design_wait: null, measures, tickets: [{ number: 61, title: "Empty state", state: "closed", skipped: "" }] };
  const { div, unmount } = await render(done);
  try {
    assert.match(div.textContent!, /Change rounds by who asked/);
    const box = div.querySelector("[data-follow-ups-left]");
    assert.ok(box, `no "Follow-ups it left" on the spec's page: ${div.textContent}`);
    assert.match(box!.textContent!, /Follow-ups it left · 2/);
    assert.deepEqual([...box!.querySelectorAll("li a")].map((a) => a.getAttribute("href")), ["/issues/fu-h", "/issues/fu-l"]);
  } finally {
    issueExtra = {};
    unmount();
  }
});

test("a merged spec's page still lists the Follow-ups its Delivery left, from the board's summary (#739)", async () => {
  // Once its spec PR is merged the spec is closed on GitHub: the page no longer reads its own Delivery, so the
  // Follow-ups come from GET /api/deliveries/summary, which carries them in measures.follow_ups.
  const merged = { ...spec, state: "closed", status: "done", github: { ...spec.github, state: "closed" } };
  const follow_ups = [{ id: "fu-m", title: "Retry test fails at midnight", severity: "medium", role: "qa", ticket: 61, ticket_title: "", state: "open" }];
  const measures = { started_at: "2026-12-14T12:00:00Z", ended_at: "2026-12-14T15:05:00Z", elapsed_secs: 11100, live: false, change_rounds: 1, by: { qa: 1 }, final: [], flaky: [], follow_ups };
  const shipped = { ...summary, state: "merged", started: true, design_wait: null, measures, tickets: [{ number: 61, title: "Empty state", state: "closed", skipped: "" }] };
  const { div, unmount } = await render(shipped, merged);
  try {
    const box = div.querySelector("[data-follow-ups-left]");
    assert.ok(box, `no "Follow-ups it left" on the merged spec's page: ${div.textContent}`);
    assert.match(box!.textContent!, /Follow-ups it left · 1/);
    assert.deepEqual([...box!.querySelectorAll("li a")].map((a) => a.getAttribute("href")), ["/issues/fu-m"]);
  } finally {
    unmount();
  }
});

test("with Loft CI each ticket's row shows its CI run as a loft-ci mark; a click opens it under the row, with each command and the failure's log; running, its time and its live log run (#713)", async () => {
  owner = { owner: "octo-me", owner_is_you: true };
  const ago = (s: number) => new Date(Date.now() - s * 1000).toISOString();
  const cmd = (phase: string, name: string, state: string, ms: number | null, log = "") => ({ phase, name, run: `pnpm ${name}`, timeout: "10m", state, duration_ms: ms, log });
  ciRuns.r1 = { id: "r1", project: "loft", state: "failed", sha: "a41c9e2ffff", ended_at: ago(360), duration_ms: 228_000, first: [], commands: [cmd("prepare", "install", "passed", 62_000, "ok"), cmd("check", "lint", "passed", 14_000), cmd("check", "test", "failed", 130_000, " ✓ src/queue.test.ts (12)\n ✗ src/retry.test.ts > backs off after a 503\n   AssertionError: expected 3 to be 4\n")] };
  ciRuns.r2 = { id: "r2", project: "loft", state: "passed", sha: "7f2a9b4cccc", ended_at: ago(7200), duration_ms: 271_000, commands: [cmd("check", "test", "passed", 200_000, "ok")] };
  const brief = (o: object) => ({ id: "r1", state: "failed", sha: "a41c9e2ffff", commit: "a41c9e2ffff", reused: false, flaky: [], environment: null, ...o });
  const started = (t61: object) => ({
    ...summary, state: "running", started: true, design_wait: null,
    tickets: [
      { number: 61, title: "Empty state", state: "changes", skipped: "", verdicts: { qa: "pass", loft_ci: "changes" }, ...t61 },
      { number: 62, title: "Reused", state: "closed", skipped: "", verdicts: { qa: "pass", loft_ci: "pass" }, loft_ci_run: brief({ id: "r2", state: "passed", sha: "7f2a9b4cccc", commit: "c9e11d0dddd", reused: true }) },
      { number: 63, title: "No Loft CI", state: "review", skipped: "", verdicts: { qa: "pass", ci: "pending" } },
    ],
  });
  const { div, unmount } = await render(started({ loft_ci_run: brief({}) }));
  try {
    const row = (n: number) => [...div.querySelectorAll("li")].find((l) => l.textContent?.includes(`#${n}`))!;
    const mark = (n: number) => row(n).querySelector<HTMLButtonElement>("button[data-loft-ci-mark]")!;
    // The mark is a verdict after the reviewers', its own button above the row's link, closed at first, even red.
    assert.equal(mark(61).textContent, "loft-ci ✗");
    assert.match(mark(61).className, /\brelative\b.*\bz-10\b|\bz-10\b.*\brelative\b/);
    assert.equal(mark(61).getAttribute("aria-expanded"), "false");
    assert.equal(row(61).textContent?.match(/loft-ci/g)?.length, 1, "no loft_ci verdict beside the mark");
    assert.ok(row(61).textContent!.indexOf("qa ✓") < row(61).textContent!.indexOf("loft-ci"), "after the reviewers");
    assert.ok(!div.querySelector("[data-loft-ci-run]"), "every CI run starts closed");
    // Without a CI run, GitHub's ci verdict as before.
    assert.equal(row(63).querySelector("[data-loft-ci-mark]"), null);
    assert.match(row(63).textContent!, /ci …/);

    // Open: its line, the note, the commands under PREPARE and CHECK with their durations, the failure's log open.
    await act(async () => mark(61).click());
    await settle();
    assert.equal(mark(61).getAttribute("aria-expanded"), "true");
    const open = div.querySelector<HTMLElement>('[data-loft-ci-run="failed"]')!;
    assert.match(open.textContent!, /failed.*a41c9e2 · 3m 48s · 6m ago/);
    assert.match(open.textContent!, /Ran twice: the retry from scratch failed too\./);
    assert.deepEqual([...open.querySelectorAll(".eyebrow")].map((e) => e.textContent), ["prepare", "check"]);
    assert.deepEqual([...open.querySelectorAll("[data-loft-ci-command]")].map((c) => [c.getAttribute("data-loft-ci-command"), c.textContent]), [["install", "installpnpm install1m 2s"], ["lint", "lintpnpm lint14s"], ["test", "testpnpm test2m 10s"]]);
    const log = open.querySelector('[data-loft-ci-log="test"]')!;
    assert.match(log.textContent!, /test · last 3 lines/);
    const errors = [...log.querySelectorAll("pre span.text-bad")].map((l) => l.textContent);
    assert.deepEqual(errors, [" ✗ src/retry.test.ts > backs off after a 503", "   AssertionError: expected 3 to be 4"], "the failure stands out");
    // The lines sit in one block as wide as the longest, so a band runs under all of its line when the log scrolls sideways.
    const lines = log.querySelector("pre > [data-log-lines]")!;
    assert.ok(lines.classList.contains("w-max") && lines.classList.contains("min-w-full"), lines.className);
    assert.equal(lines.querySelectorAll(":scope > span.text-bad").length, 2);
    // Another command's log opens and closes on a click.
    const lint = open.querySelector<HTMLButtonElement>('[data-loft-ci-command="lint"]')!;
    await act(async () => lint.click());
    assert.ok(open.querySelector('[data-loft-ci-log="lint"]'));
    await act(async () => lint.click());
    assert.ok(!open.querySelector('[data-loft-ci-log="lint"]'));

    // Reused from another commit: says so; both open at once.
    await act(async () => mark(62).click());
    await settle();
    const reused = div.querySelector<HTMLElement>('[data-loft-ci-run="passed"]')!;
    assert.match(reused.textContent!, /passed.*c9e11d0 · 4m 31s/);
    assert.match(reused.querySelector('[data-loft-ci-note="reused"]')!.textContent!, /^Reused: the same code passed on 7f2a9b4, 2h ago\. Nothing ran again\.$/);
    assert.equal(mark(62).textContent, "loft-ci ✓");
    assert.equal(div.querySelectorAll("[data-loft-ci-run]").length, 2);

    // Running: the mark's time runs, and opened, the command running has its live log open; a second click closes it.
    ciRuns.r3 = { id: "r3", project: "loft", state: "running", sha: "b7d03f1eeee", started_at: ago(72), commands: [cmd("check", "lint", "passed", 12_000), cmd("check", "test", "running", null, "> tsc --noEmit")] };
    const live = await render(started({ state: "review", verdicts: { qa: "pass", loft_ci: "pending" }, loft_ci_run: brief({ id: "r3", state: "running", sha: "b7d03f1eeee", started_at: ago(72) }) }));
    try {
      const r = [...live.div.querySelectorAll("li")].find((l) => l.textContent?.includes("#61"))!;
      const m = r.querySelector<HTMLButtonElement>("button[data-loft-ci-mark]")!;
      assert.match(m.textContent!, /^loft-ci 1m \d+s$/);
      await act(async () => m.click());
      await settle();
      const running = live.div.querySelector<HTMLElement>('[data-loft-ci-run="running"]')!;
      assert.match(running.textContent!, /running · 1m \d+s/);
      assert.match(running.querySelector('[data-loft-ci-log="test"]')!.textContent!, /test · live/, "the command running has its live log open");
      // Read again every few seconds while it runs: only the log it shows.
      ciReads.length = 0;
      await act(() => new Promise((r) => setTimeout(r, 3300)));
      assert.deepEqual(ciReads, ["/loft-ci/runs/r3?logs=1"]);
      assert.match(running.querySelector('[data-loft-ci-log="test"]')!.textContent!, /tsc --noEmit/);
      // Another command opened: its log is read then.
      await act(async () => running.querySelector<HTMLButtonElement>('[data-loft-ci-command="lint"]')!.click());
      await settle();
      assert.equal(ciReads.at(-1), "/loft-ci/runs/r3?logs=0,1");
      await act(async () => m.click());
      assert.ok(!live.div.querySelector("[data-loft-ci-run]"));
    } finally {
      live.unmount();
    }
  } finally {
    unmount();
  }
});

test("a CI run's panel shows the run it's for: an answer about the run before comes too late to count (#703)", async () => {
  const { LoftCiRunPanel } = await vite.ssrLoadModule("/src/components/LoftCiRun.tsx");
  const cmd = (name: string, log: string) => ({ phase: "check", name, run: name, timeout: "1m", state: "passed", duration_ms: 1000, log });
  ciRuns.old = { id: "old", project: "loft", state: "passed", sha: "0ld0000aaaa", commands: [cmd("old-check", "old")] };
  ciRuns.new = { id: "new", project: "loft", state: "queued", sha: "4e40000bbbb", commands: [cmd("new-check", "")] };
  let release!: () => void;
  ciHeld.old = new Promise((r) => (release = r));
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  const show = (id: string) => act(() => root.render(h(LoftCiRunPanel as any, { id, brief: null })));
  try {
    await show("old");
    // A round later the ticket has a new run, queued: the old run's read answers only now.
    await show("new");
    await settle();
    await act(async () => release());
    await settle();
    assert.ok(div.querySelector('[data-loft-ci-command="new-check"]'), div.innerHTML);
    assert.ok(!div.querySelector('[data-loft-ci-command="old-check"]'), "the old run never shows");
  } finally {
    delete ciHeld.old;
    act(() => root.unmount());
  }
});

test("a check skipped by its paths shows why in place of its command and opens no log (#843)", async () => {
  const { LoftCiRunPanel } = await vite.ssrLoadModule("/src/components/LoftCiRun.tsx");
  const cmd = (name: string, state: string, o: object = {}) => ({ phase: "check", name, run: `run ${name}`, timeout: "1m", state, duration_ms: state === "passed" ? 1000 : null, log: "", ...o });
  ciRuns.paths = { id: "paths", project: "loft", state: "passed", sha: "a41c9e2ffff", duration_ms: 112_000, commands: [cmd("web tests", "passed"), cmd("backend tests", "skipped", { unchanged: ["backend/**"] })] };
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  try {
    await act(() => root.render(h(LoftCiRunPanel as any, { id: "paths", brief: null })));
    await settle();
    assert.match(div.textContent!, /passed · 1 check skipped/);
    assert.equal(div.querySelector("[data-loft-ci-skipped]")!.textContent, "The final review runs every check.");
    const row = div.querySelector('[data-loft-ci-command="backend tests"]')!;
    assert.deepEqual([...row.children].map((c) => c.textContent), ["–", "backend tests", "nothing changed in backend/**", "skipped"]);
    assert.equal(row.closest("li")!.querySelector("button"), null, "nothing to open");
    assert.ok(div.querySelector('button[data-loft-ci-command="web tests"]'), "one that ran still opens");
  } finally {
    act(() => root.unmount());
  }
});

test("a slow command warns under its ticket with Cancel and run again; open, both move to the top of the run; a click cancels at once, refused it says why (#840)", async () => {
  owner = { owner: "octo-me", owner_is_you: true };
  const ago = (s: number) => new Date(Date.now() - s * 1000).toISOString();
  const pace = { command: 1, name: "test", started_at: ago(1442), usual_ms: 540_000, slow_at: ago(360) };
  const cmd = (name: string, state: string, o: object) => ({ phase: "check", name, run: `pnpm ${name}`, timeout: "45m", state, log: "", ...o });
  const running = { state: "running", sha: "a41c9e2ffff", started_at: ago(1600), pace };
  ciRuns.slow = { id: "slow", project: "loft", ...running, commands: [cmd("lint", "passed", { duration_ms: 41_000 }), cmd("test", "running", { started_at: pace.started_at })] };
  const ticket = (o: object) => ({ number: 61, title: "Empty state", state: "review", skipped: "", verdicts: { qa: "pass", loft_ci: "pending" }, waiting_for_ci: true, waiting_for_loft_ci: true, loft_ci_run: { id: "slow", ...running, ...o } });
  const started = (o: object = {}) => ({ ...summary, state: "running", started: true, design_wait: null, tickets: [ticket(o)] });
  const lines = (div: Element) => [...div.querySelectorAll<HTMLElement>("[data-loft-ci-slow]")];
  const button = (div: Element) => lines(div)[0].querySelector("button")!;

  for (const [o, why] of [[{ pace: null }, "nothing to compare with, or the command ended"], [{ pace: { ...pace, slow_at: new Date(Date.now() + 60_000).toISOString() } }, "not slow yet"]] as const) {
    const quiet = await render(started(o));
    assert.equal(lines(quiet.div).length, 0, why);
    quiet.unmount();
  }

  const { div, unmount } = await render(started());
  try {
    assert.equal(lines(div).length, 1);
    assert.match(lines(div)[0].textContent!, /^test: 24m, usually 9mCancel and run again$/);
    assert.ok(lines(div)[0].closest("li")!.textContent!.includes("#61"), "under its ticket, with the run closed");
    assert.match(lines(div)[0].className, /\bz-10\b/, "above the row's link");

    // Open: they are in the run only, and the command's time is in the same tone.
    const mark = div.querySelector<HTMLButtonElement>("button[data-loft-ci-mark]")!;
    await act(async () => mark.click());
    await settle();
    assert.equal(lines(div).length, 1);
    assert.ok(lines(div)[0].closest("[data-loft-ci-run]"), "inside the run");
    const time = (name: string) => div.querySelector(`[data-loft-ci-command="${name}"]`)!.querySelector(".tabular-nums")!;
    assert.match(time("test").textContent!, /^24m \d+s$/);
    assert.match(time("test").className, /text-warn/);
    assert.doesNotMatch(time("lint").className, /text-warn/);

    // The click acts at once, and takes no other until the server answers, wherever the button is.
    posted.length = 0;
    let answer!: () => void;
    postHeld = new Promise((r) => (answer = r));
    refuse = "Loft couldn't reach the repo";
    await act(async () => button(div).click());
    assert.deepEqual(posted.map((u) => u.slice(u.indexOf("/loft-ci/"))), ["/loft-ci/runs/slow/run-again"], "no dialog");
    assert.deepEqual([button(div).textContent, button(div).disabled], ["Cancelling…", true]);
    await act(async () => mark.click());
    assert.ok(!div.querySelector("[data-loft-ci-run]"));
    assert.deepEqual([button(div).textContent, button(div).disabled], ["Cancelling…", true], "closed meanwhile, it's still pending");
    await act(async () => button(div).click());
    assert.equal(posted.length, 1);

    // Refused: why, on the same line, and the button is back.
    await act(async () => answer());
    await settle();
    const alert = lines(div)[0].querySelector('[role="alert"]')!;
    assert.deepEqual([alert.textContent, /text-bad/.test(alert.className), button(div).textContent, button(div).disabled], ["Loft couldn't reach the repo", true, "Cancel and run again", false]);

  } finally {
    unmount();
    postHeld = undefined;
    refuse = null;
  }

  // Taken: it stays pending until the new run is on the row.
  const again = await render(started());
  try {
    await act(async () => button(again.div).click());
    await settle();
    assert.deepEqual([button(again.div).textContent, lines(again.div)[0].querySelector('[role="alert"]')], ["Cancelling…", null]);
  } finally {
    again.unmount();
  }
  const queue = { position: 1, in_line: "next in line", wait: "project", text: "Waits for this project's own CI run.", starts_at: null };
  const next = await render(started({ id: "new", state: "queued", pace: null, queue }));
  try {
    assert.equal(next.div.querySelector("[data-loft-ci-mark]")!.textContent, "loft-ci next in line");
    assert.equal(lines(next.div).length, 0);
  } finally {
    next.unmount();
  }
});

test("a PR with no final review ends with an Every check row, with no tick while its run holds the PR (#843)", async () => {
  const tickets = [{ number: 61, title: "Empty state", state: "closed", skipped: "" }];
  const run = { id: "fin", state: "failed", sha: "a41c9e2ffff", environment: "`api` ran a command this machine doesn't have" };
  const show = async (state: string, over: object) => {
    const { div, unmount } = await render({ ...summary, state, started: true, design_wait: null, tickets, final_loft_ci_run: { ...run, ...over }, final_row: { kind: "every_check", step: state === "stalled" ? "running" : state } });
    try {
      const row = div.querySelector("[data-final-review]")!;
      return [row.textContent, !!row.querySelector("svg")];
    } finally {
      unmount();
    }
  };
  assert.deepEqual(await show("stalled", {}), ["Every checkloft-ci can't runchecking", false]);
  assert.deepEqual(await show("ready", { state: "passed", environment: null }), ["Every checkloft-ci ✓done", true]);
});

test("the final review's row warns of its slow command too (#840)", async () => {
  const ago = (s: number) => new Date(Date.now() - s * 1000).toISOString();
  const pace = { command: 0, name: "test", started_at: ago(1442), usual_ms: 540_000, slow_at: ago(360) };
  const { div, unmount } = await render({ ...summary, state: "final_review", started: true, design_wait: null, tickets: [{ number: 61, title: "Empty state", state: "closed", skipped: "" }], final_loft_ci_run: { id: "fin", state: "running", sha: "a41c9e2ffff", started_at: ago(1600), pace } });
  try {
    assert.match(div.querySelector("[data-final-review] [data-loft-ci-slow]")?.textContent ?? "", /^test: 24m, usually 9mCancel and run again$/);
  } finally {
    unmount();
  }
});
