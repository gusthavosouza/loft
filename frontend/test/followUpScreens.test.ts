// Follow-ups on the web (#738), in jsdom against a fake API: their own column on the Issues board, with the severity, who
// found them, the ticket and the sightings on each card; the Follow-ups chip that hides and shows the column, remembered in
// the browser; and the Issue page's Follow-up panel: severity, Dismiss (with its reason) and Reopen. Start delivery (#740):
// the Lead checking it and writing the ticket, its question, its "no longer happens", and the ticket it becomes. Fix in this
// Delivery (#741): offered while a spec of the project has its PR open, its dialog, and the Lead adding it to the spec.
import { after, afterEach, before, mock, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia", "getComputedStyle"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} unobserve() {} disconnect() {} } });

/** The time of the whole file: `before` stops the clock at it, so the ages read the same however long Vite takes to start. */
const NOW = Date.now();
const ago = (min: number) => new Date(NOW - min * 60_000).toISOString();
const task = (id: string, o: object) => ({
  id, title: id, description: "", labels: [], owner: "", state: "open", github: null, kind: "todo", status: "inbox", priority: "normal",
  project: "kiln", agent_id: null, parent_id: null, depends_on: [], due_at: null, created_by: "user", note: "", summary: "", error: "",
  created_at: ago(60), updated_at: ago(60), started_at: null, completed_at: null, ...o,
});
const fu = (o: object) => ({ severity: "low", found_by: "qa", found_by_name: "Kiln QA", role: "qa", ticket: 417, ticket_title: "", spec_id: "", seen: 1, seen_again: [], closed: null, ...o });
const sighting = (ticket: number, min: number) => ({ by: "qa", by_name: "Kiln QA", role: "qa", ticket, ticket_title: "", at: ago(min) });
const SPEC = task("spec", { title: "Offline sync", labels: ["spec"] });
const HIGH = task("fu-high", { title: "Session token written in plain text", labels: ["follow-up"], created_by: "sec", created_at: ago(40),
  follow_up: fu({ severity: "high", found_by: "sec", found_by_name: "Kiln Security", role: "security", ticket: 416, spec_id: "spec", seen: 3, seen_again: [sighting(418, 30), sighting(419, 12)] }) });
const MEDIUM = task("fu-medium", { title: "Retry test fails at midnight", labels: ["follow-up"], created_by: "qa", created_at: ago(120), follow_up: fu({ severity: "medium", seen: 4, seen_again: [sighting(418, 50)] }) });
const LOW = task("fu-low", { title: "Settings sheet clips long names", labels: ["follow-up"], created_at: ago(5), follow_up: fu({ severity: "low", found_by: "des", role: "designer", ticket: 418 }) });
const PLAIN = task("plain", { title: "Crash when the export folder is missing" });
const agent = (id: string, name: string, role: string) => ({ id, name, project: "kiln", group: "kiln", role, avatar: { svg: "<svg/>" }, status: "idle", status_text: "", running: false, interval_minutes: 0 });
const AGENTS = [agent("sec", "Kiln Security", "security"), agent("qa", "Kiln QA", "qa"), agent("des", "Kiln Designer", "designer"), agent("lead", "Kiln Lead", "lead"), agent("dev", "Kiln Dev", "dev")];
/** HIGH after Start delivery: the Lead has it since 72s ago. */
const REWRITE = { lead: "lead", lead_name: "Kiln Lead", at: new Date(NOW - 72_000).toISOString() };
const WORKING = { ...HIGH, status: "in_progress", agent_id: "lead", follow_up: { ...HIGH.follow_up, rewrite: REWRITE } };
/** The specs Fix in this Delivery offers (#741): the one that found HIGH, running, and a done one whose PR isn't merged. */
const CHOICES = [
  { repo: "octo/kiln", spec: 412, title: "Offline sync", pr: 413, line: "#412 · In Delivery · 3 of 5 tickets", found_it: true, reopens: false },
  { repo: "octo/kiln", spec: 420, title: "Export to CSV", pr: 425, line: "#420 · Done, PR #425 not merged · Loft reopens it", found_it: false, reopens: true },
];
/** HIGH after Fix in this Delivery into spec #420. */
const FIXING = { ...WORKING, follow_up: { ...HIGH.follow_up, rewrite: { ...REWRITE, repo: "octo/kiln", spec: 420, spec_title: "Export to CSV" } } };

let calls: { method: string; url: string; body: any }[] = [];
let refuse: string | null = null;
/** Holds the next POST's answer until it's called: what the screen shows while the server works. */
let hold: { release: () => void; wait: Promise<void> } | null = null;
const holdNext = () => {
  let release = () => {};
  const wait = new Promise<void>((r) => (release = r));
  hold = { release, wait };
  return hold;
};
/** Issues `GET /api/issues` gives besides the usual ones, and the issue page's Delivery (`/delivery`). */
let extra: object[] = [];
let delivery: object | null = null;
/** `GET /api/repos`: the projects with a GitHub repo. */
let repos: object[] = [];
/** `GET /api/issues/{id}/fix-choices`: the specs Fix in this Delivery offers. */
let fixChoices: object[] = [];
/** How many times fix-choices was read. */
let choiceReads = 0;
globalThis.fetch = (async (url: string, init?: RequestInit) => {
  const method = init?.method ?? "GET", body = init?.body ? JSON.parse(String(init.body)) : undefined;
  if (method !== "GET") calls.push({ method, url, body });
  if (hold && method !== "GET") { const h = hold; hold = null; await h.wait; }
  if (refuse && method !== "GET") return new Response(JSON.stringify({ error: refuse }), { status: 500 });
  const out = /\/api\/agents$/.test(url) ? AGENTS
    : /\/api\/issues$/.test(url) ? [SPEC, HIGH, MEDIUM, LOW, PLAIN, ...extra]
    : /\/start-delivery$/.test(url) ? { ok: true, duplicate: false, rewriting: true, agent_id: "lead", agent_name: "Kiln Lead", task: WORKING }
    : /\/fix-choices$/.test(url) ? (choiceReads++, { choices: fixChoices })
    : /\/fix-in-delivery$/.test(url) ? { ok: true, duplicate: false, rewriting: true, agent_id: "lead", agent_name: "Kiln Lead", task: FIXING }
    : /\/delivery$/.test(url) ? delivery
    : /\/api\/repos$/.test(url) ? repos
    : /\/api\/deliveries\/summary$/.test(url) || /\/comments(\?|$)/.test(url) ? []
    : /\/dismiss$/.test(url) ? { ...HIGH, state: "closed", status: "cancelled" }
    : {};
  return new Response(JSON.stringify(out), { status: 200 });
}) as typeof fetch;

let vite: ViteDevServer;
let MemoryRouter: (p: object) => ReactNode;
let FollowUpPanel: (p: object) => ReactNode;
before(async () => {
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
  ({ FollowUpPanel } = await vite.ssrLoadModule("/src/pages/FollowUpPanel.tsx"));
  mock.timers.enable({ apis: ["Date"], now: NOW });
});
after(() => { vite.close(); dom.window.close(); });
afterEach(() => { calls = []; refuse = null; hold = null; extra = []; delivery = null; repos = []; fixChoices = []; choiceReads = 0; document.body.innerHTML = ""; localStorage.clear(); });

/** The Issues page at `url`. The issues are read again: the live list keeps them across tests. */
async function page(url: string) {
  const { createRoot } = await import("react-dom/client");
  const { tasksList } = await vite.ssrLoadModule("/src/hooks/lists.ts");
  await act(() => tasksList.reload());
  const { Routes, Route } = await vite.ssrLoadModule("/test/withRouter.ts");
  const { default: TasksPage } = await vite.ssrLoadModule("/src/pages/Tasks.tsx");
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter, { initialEntries: [url] }, h(Routes, null, h(Route, { path: "/issues", element: h(TasksPage) })))));
  await act(() => new Promise((r) => setTimeout(r, 100)));
  return { div, done: () => act(() => root.unmount()) };
}

/** The Follow-up panel of `t`; `again(t)` shows it as the issue changed (what the server's event does on the page). */
async function panel(t: object) {
  const { createRoot } = await import("react-dom/client");
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  const agentById = new Map(AGENTS.map((a) => [a.id, a]));
  const show = (t: object) => act(async () => root.render(h(MemoryRouter, null, h(FollowUpPanel, { task: t, tasks: [SPEC, HIGH], agentById }))));
  await show(t);
  // Its Fix in this Delivery choices are read once it's shown.
  await act(() => new Promise((r) => setTimeout(r, 10)));
  return { div, again: show, done: () => act(() => root.unmount()) };
}

const column = (div: Element, name: string) => div.querySelector(`section[aria-label='${name}']`);
const buttons = (el: Element | Document) => [...el.querySelectorAll("button")];
const button = (el: Element | Document, name: RegExp) => buttons(el).find((b) => name.test(b.textContent ?? ""))!;
const click = (el: Element) => act(async () => el.dispatchEvent(new window.MouseEvent("click", { bubbles: true })));
/** What `el` reads, its text nodes joined by spaces as a screen lays them out, no space before punctuation. */
function text(el: Element | null): string {
  if (!el) return "";
  const w = document.createTreeWalker(el, 4), parts: string[] = [];
  for (let n = w.nextNode(); n; n = w.nextNode()) parts.push(n.textContent ?? "");
  return parts.join(" ").replace(/\s+/g, " ").replace(/ ([.,:”])/g, "$1").trim();
}

test("Follow-ups have their own column after Issues, high first, each card with its severity, who found it, the ticket and the sightings", async () => {
  const { div, done } = await page("/issues");
  try {
    const names = [...div.querySelectorAll("section[aria-label]")].map((s) => s.getAttribute("aria-label"));
    assert.deepEqual(names.slice(0, 2), ["Issues", "Follow-ups"]);
    // Each column keeps its 240px, so when they don't fit the board scrolls sideways instead of overlapping (6 columns here).
    assert.match(div.querySelector("section[aria-label=Issues]")!.parentElement!.className, /grid-cols-\[repeat\(6,minmax\(240px,1fr\)\)\]/);
    const col = column(div, "Follow-ups")!;
    assert.match(text(col.firstElementChild), /^Follow-ups 3$/i);
    const cards = [...col.querySelectorAll("[data-follow-up]")];
    assert.deepEqual(cards.map((c) => c.getAttribute("data-follow-up")), ["fu-high", "fu-medium", "fu-low"]);
    // The severity leads the title, as a word.
    assert.deepEqual(cards.map((c) => text(c.querySelector("[data-severity]"))), ["High", "Medium", "Low"]);
    assert.equal(text(cards[0]), "High Session token written in plain text Follow-up · kiln · 40m Security on #416 · seen 3×");
    assert.equal(text(cards[1]), "Medium Retry test fails at midnight Follow-up · kiln · 2h QA on #417 · seen 4×");
    assert.equal(text(cards[2]), "Low Settings sheet clips long names Follow-up · kiln · 5m Designer on #418", "seen once: no count");
    assert.equal(cards[0].querySelectorAll("img").length, 1, "the finder's sticker");
    // The Issues column keeps the other issues, their card unchanged.
    const issues = column(div, "Issues")!;
    assert.deepEqual([...issues.querySelectorAll("button")].map((b) => b.querySelector("span")?.textContent), ["Crash when the export folder is missing"]);
    assert.equal(issues.querySelector("[data-severity]"), null);
    assert.match(text(issues), /Loft kiln .* Inbox/);
  } finally { await done(); }
});

test("the severities differ by their word, not only by colour", async () => {
  const { div, done } = await page("/issues");
  try {
    for (const chip of div.querySelectorAll("[data-severity]")) {
      const s = chip.getAttribute("data-severity")!;
      assert.equal(chip.textContent, s[0].toUpperCase() + s.slice(1));
      assert.ok(chip.querySelector("[aria-hidden]"), "with its dot");
    }
    const cls = (s: string) => div.querySelector(`[data-severity=${s}]`)!.className;
    assert.match(cls("high"), /text-bad border-bad\/45/);
    assert.match(cls("medium"), /text-warn border-warn\/45/);
    assert.match(cls("low"), /text-fg-2 border-line-strong/);
  } finally { await done(); }
});

test("the Follow-ups chip hides and shows the column, keeps the count, and the board remembers it on the next visit", async () => {
  let p = await page("/issues");
  const chip = () => button(p.div, /^Follow-ups/);
  try {
    assert.equal(chip().getAttribute("aria-pressed"), "true", "on at first");
    assert.match(chip().className, /border-accent\/40 text-accent/);
    // Beside Needs you, before it.
    assert.match(chip().nextElementSibling!.textContent!, /^Needs you$/);
    await click(chip());
    assert.equal(column(p.div, "Follow-ups"), null);
    assert.equal(text(chip()), "Follow-ups 3", "it keeps the count");
    assert.equal(chip().getAttribute("aria-pressed"), "false");
    assert.ok(column(p.div, "Issues"));
    await p.done();

    p = await page("/issues");
    assert.equal(column(p.div, "Follow-ups"), null, "remembered");
    await click(chip());
    assert.ok(column(p.div, "Follow-ups"));
    await p.done();
    p = await page("/issues");
    assert.ok(column(p.div, "Follow-ups"), "shown again, remembered too");
  } finally { await p.done(); }
});

test("the Specs view, which never shows the Follow-ups column, has no Follow-ups chip to flip", async () => {
  const p = await page("/issues?type=specs");
  try {
    assert.equal(buttons(p.div).find((b) => /^Follow-ups/.test(b.textContent ?? "")), undefined);
    assert.equal(column(p.div, "Follow-ups"), null);
    assert.ok(button(p.div, /^Needs you$/), "the other chips stay");
  } finally { await p.done(); }
  const all = await page("/issues");
  try { assert.ok(button(all.div, /^Follow-ups/)); } finally { await all.done(); }
});

test("on a phone the columns stack, Follow-ups after Issues, and a card's second line wraps", async () => {
  const { div, done } = await page("/issues");
  try {
    const grid = column(div, "Issues")!.parentElement!;
    assert.ok(["max-md:flex", "max-md:flex-col", "max-md:overflow-y-auto"].every((c) => grid.classList.contains(c)), grid.className);
    const col = column(div, "Follow-ups")!;
    assert.equal(col.previousElementSibling, column(div, "Issues"));
    assert.ok(col.classList.contains("max-md:shrink-0") && col.querySelector(".max-md\\:overflow-visible"));
    const line = col.querySelector("[data-follow-up] > div:nth-child(2)")!;
    assert.ok(line.classList.contains("flex-wrap"), line.className);
  } finally { await done(); }
});

test("a Follow-up's page: its chips, only Edit, Copy link and Delete, and the panel under the header before the description", async () => {
  const { done } = await page("/issues?open=fu-high");
  try {
    const d = document.querySelector("[role=dialog]")!;
    const header = d.querySelector("header")!;
    const chips = text(header.querySelector("h1 + div"));
    assert.match(chips, /^Open Follow-up kiln Only in Loft created by Kiln Security · 40 ?m(in)? ago$/);
    assert.doesNotMatch(chips, /Inbox|normal/);
    assert.doesNotMatch(text(header), /Labels/, "the follow-up label is the chip");
    const actions = buttons(header).map((b) => b.textContent!.trim() || b.getAttribute("title"));
    assert.deepEqual(actions, ["Edit", "Copy link", "Delete this issue"]);
    // The panel comes right after the header, and no hand-off card.
    const fuPanel = header.nextElementSibling!;
    assert.equal(fuPanel.getAttribute("aria-label"), "Follow-up");
    assert.ok(fuPanel.classList.contains("border-accent/25") && fuPanel.classList.contains("bg-accent/[0.05]"));
    assert.doesNotMatch(text(d), /Hand this issue to an agent|Run with/);
  } finally { await done(); }
});

test("a Follow-up's page keeps Publish to GitHub: it goes there only when the user asks", async () => {
  // Spec #733 (GitHub): a Follow-up is never published on its own, whatever the project's publish setting; it goes to
  // GitHub when the user presses Start delivery or Publish to GitHub. Until then its page says "Only in Loft".
  repos = [{ name: "kiln", github: "octo/kiln" }];
  const { reposList } = await vite.ssrLoadModule("/src/hooks/lists.ts");
  await act(() => reposList.reload());
  const p = await page("/issues?open=fu-high");
  try {
    const d = document.querySelector("[role=dialog]")!;
    assert.match(text(d), /Only in Loft/);
    assert.ok(!calls.some((c) => /\/publish$/.test(c.url)), "opening it publishes nothing");
    const publish = buttons(d).find((b) => /Publish to GitHub/.test(b.textContent ?? ""));
    assert.ok(publish, "the user can still publish it by hand");
    await click(publish!);
    assert.deepEqual(calls.filter((c) => /\/publish$/.test(c.url)).map((c) => c.url), ["/api/issues/fu-high/publish"]);
  } finally {
    await p.done();
    repos = [];
    await act(() => reposList.reload());
  }
});

test("the panel says who found it, on which ticket of which spec, and how often; on a phone the sightings get their own line", async () => {
  const { div, again, done } = await panel(HIGH);
  try {
    const line = div.querySelector("section > div > div > div:nth-child(2)")!;
    assert.match(text(line), /^Found by Kiln Security on #416 of spec Offline sync · seen 3 times, last on #419 12 ?m(in)? ago$/);
    assert.equal(line.querySelectorAll("img").length, 1, "the finder's sticker");
    const seen = [...line.querySelectorAll("span")].find((s) => s.classList.contains("max-md:block"))!;
    assert.ok(seen.classList.contains("max-md:first-letter:uppercase") && /^seen 3 times/.test(text(seen)));
    // Severity and its control take their own row on a phone, one at each end; Dismiss is 44px tall.
    const sev = div.querySelector("[role=group]")!.parentElement!;
    assert.ok(sev.classList.contains("max-md:justify-between") && sev.parentElement!.classList.contains("max-md:w-full"), sev.className);
    assert.match(button(div, /Dismiss/).className, /max-md:h-11/);
    await again(task("x", { follow_up: fu({ found_by: "des", role: "designer", ticket: 418 }) }));
    assert.equal(text(div.querySelector("section > div > div > div:nth-child(2)")), "Found by Kiln Designer on #418", "seen once, no spec: it ends there");
  } finally { await done(); }
});

test("the severity saves at once, its word in its colour, and goes back if the save fails", async () => {
  const { div, done } = await panel(MEDIUM);
  try {
    const item = (w: string) => button(div.querySelector("[role=group]")!, new RegExp(`^${w}$`));
    assert.deepEqual(buttons(div.querySelector("[role=group]")!).map((b) => b.textContent), ["Low", "Medium", "High"]);
    assert.equal(item("Medium").getAttribute("aria-pressed"), "true");
    assert.match(item("Medium").className, /text-warn/);
    await click(item("High"));
    assert.deepEqual(calls, [{ method: "PATCH", url: "/api/issues/fu-medium", body: { severity: "high" } }]);
    assert.equal(item("High").getAttribute("aria-pressed"), "true");
    assert.match(item("High").className, /text-bad/);
    refuse = "it broke";
    await click(item("Low"));
    assert.equal(item("High").getAttribute("aria-pressed"), "true", "back to what it was");
    assert.match(text(div), /Couldn't save the severity: it broke\./);
  } finally { await done(); }
});

test("Dismiss asks why, sends the reason and closes the dialog; dismissed, the panel says so and Reopen opens it again", async () => {
  const { div, again, done } = await panel(HIGH);
  try {
    await click(button(div, /Dismiss/));
    const dlg = document.querySelector("[role=dialog]")!;
    assert.equal(text(dlg.querySelector("h3")), "Dismiss this Follow-up?");
    assert.match(text(dlg), /It closes as not planned and leaves Needs you\. You can reopen it\./);
    const why = dlg.querySelector("textarea")!;
    assert.equal(why.getAttribute("placeholder"), "Why (optional)");
    assert.equal(why.getAttribute("rows"), "2");
    assert.equal(document.activeElement, why, "the reason field has focus");
    assert.deepEqual(buttons(dlg).map((b) => b.textContent), ["Cancel", "Dismiss"]);
    await act(async () => {
      Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, "value")!.set!.call(why, "  Only debug builds log this. ");
      why.dispatchEvent(new window.Event("input", { bubbles: true }));
    });
    await click(button(dlg, /^Dismiss$/));
    assert.deepEqual(calls, [{ method: "POST", url: "/api/issues/fu-high/dismiss", body: { reason: "Only debug builds log this." } }]);
    assert.equal(document.querySelector("[role=dialog]"), null);

    const closed = { state: "closed", status: "cancelled", completed_at: ago(2 * 24 * 60) };
    await again({ ...HIGH, ...closed, follow_up: { ...HIGH.follow_up, closed: { by: "user", by_name: "", role: "", commit: "", reason: "Only debug builds log this.", at: ago(2 * 24 * 60) } } });
    const s = div.querySelector("section")!;
    assert.ok(s.classList.contains("panel"));
    assert.match(text(s), /^Follow-up · dismissed You dismissed it 2 ?d(ays)? ago: “Only debug builds log this\.” Reopen$/);
    calls = [];
    await click(button(div, /Reopen/));
    assert.deepEqual(calls, [{ method: "PATCH", url: "/api/issues/fu-high", body: { status: "inbox" } }]);

    await again({ ...HIGH, ...closed, follow_up: { ...HIGH.follow_up, closed: { by: "user", by_name: "", role: "", commit: "", reason: "", at: ago(2 * 24 * 60) } } });
    assert.match(text(div.querySelector("section")), /You dismissed it 2 ?d(ays)? ago\. Reopen$/);
    await again({ ...HIGH, state: "closed", status: "done", follow_up: { ...HIGH.follow_up, closed: { by: "qa", by_name: "Kiln QA", role: "qa", commit: "a1b2c3d4e5f6", reason: "", at: ago(5) } } });
    assert.equal(text(div.querySelector("section")), "Follow-up · closed Kiln QA says it no longer happens, at a1b2c3d. Reopen");
    // Reopened, the full panel is back.
    await again(HIGH);
    assert.ok(div.querySelector("section")!.classList.contains("border-accent/25") && button(div, /Dismiss/));
  } finally { await done(); }
});

test("a refused Dismiss keeps the dialog open with the error", async () => {
  const { div, done } = await panel(HIGH);
  try {
    await click(button(div, /Dismiss/));
    refuse = "This Follow-up is already closed (cancelled).";
    await click(button(document.querySelector("[role=dialog]")!, /^Dismiss$/));
    const dlg = document.querySelector("[role=dialog]")!;
    assert.ok(dlg);
    assert.match(text(dlg), /This Follow-up is already closed \(cancelled\)\./);
  } finally { await done(); }
});

test("Start delivery is one click: the button breathes while the server answers, then the Lead is writing the ticket", async () => {
  const { div, done } = await panel(HIGH);
  try {
    assert.match(text(div), /Start delivery: the Lead checks it still happens, rewrites it as a ticket and its Delivery starts\./);
    const startBtn = button(div, /Start delivery/);
    assert.match(startBtn.className, /btn-primary/);
    assert.ok(startBtn.querySelector("svg"), "its play icon");
    const h = holdNext();
    await click(startBtn);
    assert.deepEqual(calls, [{ method: "POST", url: "/api/issues/fu-high/start-delivery", body: undefined }], "no confirmation first");
    const waiting = button(div, /Starting…/);
    assert.ok(waiting.disabled && /animate-breathe/.test(waiting.className), waiting.className);
    await act(async () => { h.release(); await new Promise((r) => setTimeout(r, 10)); });
    const s = div.querySelector("section")!;
    assert.equal(s.getAttribute("data-rewrite"), "working");
    assert.match(text(s), /^Follow-up → ticket ✻ 1m \d{1,2} ?s · Kiln Lead is checking it still happens and writing the ticket… The Delivery starts on its own when the ticket is ready\.$/);
    assert.equal(buttons(div).length, 0, "nothing to press again");
  } finally { await done(); }
});

test("a refused Start delivery says what failed and the panel stays as it was", async () => {
  const { div, done } = await panel(HIGH);
  try {
    refuse = "kiln has no Lead to check it and rewrite it as a ticket: add a Lead to its team, or Dismiss it.";
    await click(button(div, /Start delivery/));
    assert.match(text(div), /kiln has no Lead to check it and rewrite it as a ticket: add a Lead to its team, or Dismiss it\./);
    assert.ok(button(div, /Start delivery/) && button(div, /Dismiss/), "the panel is back to normal");
    assert.equal(div.querySelector("[data-rewrite]"), null);
  } finally { await done(); }
});

test("the Lead's question: the panel needs you, with the question and Answer in Needs you, and the page has no Blocked card", async () => {
  const q = "redact only the token, or drop request logging?";
  const asking = { ...WORKING, status: "blocked", error: q };
  const { div, done } = await panel(asking);
  try {
    const s = div.querySelector("section")!;
    assert.equal(s.getAttribute("data-rewrite"), "asking");
    assert.ok(s.classList.contains("border-warn/35"), s.className);
    assert.equal(text(s), `Needs you Kiln Lead asks: ${q} Answer in Needs you`);
    assert.match(text(s).slice(0, 9), /Needs you/);
    assert.ok([...s.querySelectorAll("div")].some((d) => d.textContent === "Needs you" && d.classList.contains("text-warn")));
    const link = s.querySelector("a")!;
    assert.equal(link.getAttribute("href"), "/needs-you?item=task%3Afu-high%3Ablocked");
    assert.match(link.className, /\bbtn\b/);
  } finally { await done(); }
  extra = [{ ...asking, id: "fu-asking" }];
  const p = await page("/issues?open=fu-asking");
  try {
    const d = document.querySelector("[role=dialog]")!;
    assert.doesNotMatch(text(d), /Blocked|Send to…/, "one place to answer");
    assert.match(text(d), /Kiln Lead asks:/);
  } finally { await p.done(); }
});

test("closed by the Lead: Closed · not planned, the Lead's reason, and Reopen", async () => {
  const reason = "it no longer happens since #421 moved logging off the worker.";
  const closed = { ...HIGH, id: "fu-gone", state: "closed", status: "cancelled", agent_id: null, completed_at: ago(3), follow_up: { ...HIGH.follow_up, closed: { by: "lead", by_name: "Kiln Lead", role: "lead", commit: "", reason, at: ago(3) } } };
  const { div, done } = await panel(closed);
  try {
    const s = div.querySelector("section")!;
    assert.ok(s.classList.contains("panel"));
    assert.equal(text(s), `Follow-up · closed Kiln Lead: ${reason} Reopen`);
    assert.equal(s.querySelectorAll("img").length, 1, "the Lead's sticker");
    await click(button(div, /Reopen/));
    assert.deepEqual(calls, [{ method: "PATCH", url: "/api/issues/fu-gone", body: { status: "inbox" } }]);
  } finally { await done(); }
  extra = [closed];
  const p = await page("/issues?open=fu-gone");
  try {
    assert.match(text(document.querySelector("[role=dialog] header h1 + div")), /^Closed · not planned Follow-up/);
  } finally { await p.done(); }
});

test("rewritten as a ticket, the page is a Standalone ticket's: no Follow-up chip or panel, its started Delivery card", async () => {
  extra = [task("fu-ticket", { title: "Redact the session token in sync.log", labels: ["ready-for-agent"], created_by: "sec", follow_up: { ...HIGH.follow_up, rewrite: null } })];
  delivery = { state: "running", started: true, standalone: true, can_pause: true, state_line: { tone: "running", text: "Running." }, agent_id: "dev", agent_name: "Kiln Dev", pr: 431 };
  const { done } = await page("/issues?open=fu-ticket");
  try {
    const d = document.querySelector("[role=dialog]")!;
    assert.doesNotMatch(text(d.querySelector("header h1 + div")), /Follow-up/);
    assert.equal(d.querySelector("section[aria-label='Follow-up']"), null);
    assert.match(text(d), /with Kiln Dev/);
    assert.match(text(d), /PR # ?431/);
  } finally { await done(); }
});

test("Fix in this Delivery shows only while a spec of the project has its PR open, beside Start delivery", async () => {
  const none = await panel(HIGH);
  try {
    assert.deepEqual(buttons(none.div).map((b) => text(b)).slice(3), ["Start delivery", "Dismiss"], "no spec PR open: no Fix (after the severity's three)");
  } finally { await none.done(); }
  fixChoices = CHOICES;
  const { div, done } = await panel(HIGH);
  try {
    assert.deepEqual(buttons(div).map((b) => text(b)).slice(3), ["Start delivery", "Fix in this Delivery", "Dismiss"]);
    const fix = button(div, /Fix in this Delivery/);
    assert.match(fix.className, /^btn\b/, "button-secondary");
    assert.ok(!fix.querySelector("svg"), "no icon");
  } finally { await done(); }
});

test("Fix in this Delivery asks which spec: the one that found it first and picked, Adding… while it waits, then the Lead adds it to the spec", async () => {
  fixChoices = CHOICES;
  const { div, again, done } = await panel(HIGH);
  try {
    await click(button(div, /Fix in this Delivery/));
    assert.deepEqual(calls, [], "it asks first");
    const d = document.querySelector("[role=dialog]")!;
    assert.match(text(d), /^Fix in which Delivery\? The Lead checks it still happens and adds it as one more ticket of that spec\./);
    const rows = [...d.querySelectorAll("[data-fix-choice]")];
    assert.deepEqual(rows.map((r) => text(r)), ["Offline sync found it #412 · In Delivery · 3 of 5 tickets", "Export to CSV #420 · Done, PR #425 not merged · Loft reopens it"]);
    const radios = rows.map((r) => r.querySelector("input[type=radio]") as HTMLInputElement);
    assert.deepEqual(radios.map((r) => r.checked), [true, false], "the one that found it is picked");
    assert.match(rows[0].className, /border-accent\/50/);
    assert.ok(rows[0].querySelector(".chip"), "its found it chip");
    // Another spec: its border is the accent's now.
    await click(radios[1]);
    assert.deepEqual(radios.map((r) => r.checked), [false, true]);
    assert.match(rows[1].className, /border-accent\/50/);
    assert.doesNotMatch(rows[0].className, /border-accent/);
    assert.deepEqual(buttons(d).map((b) => text(b)), ["Cancel", "Fix in this Delivery"]);
    assert.match(button(d, /Cancel/).className, /btn-ghost/);
    const go = buttons(d).find((b) => text(b) === "Fix in this Delivery")!;
    assert.match(go.className, /btn-primary/);
    const h = holdNext();
    await click(go);
    assert.ok(button(d, /Adding…/).disabled, "Adding… while the server answers");
    await act(async () => { h.release(); await new Promise((r) => setTimeout(r, 10)); });
    assert.deepEqual(calls, [{ method: "POST", url: "/api/issues/fu-high/fix-in-delivery", body: { repo: "octo/kiln", spec: 420 } }]);
    assert.equal(document.querySelector("[role=dialog]"), null, "the dialog closes");
    // The Lead has it: the same working state as Start delivery, naming the spec.
    const s = div.querySelector("section")!;
    assert.equal(s.getAttribute("data-rewrite"), "working");
    assert.match(text(s), /^Follow-up → ticket ✻ 1m \d{1,2} ?s · Kiln Lead is checking it still happens and adding it to Export to CSV… The spec's Delivery builds it once the ticket is written\.$/);
    assert.equal(buttons(div).length, 0);
    // As the page reads it from the server, by its spec's number when it has no title.
    await again({ ...FIXING, follow_up: { ...FIXING.follow_up, rewrite: { ...FIXING.follow_up.rewrite, spec_title: "" } } });
    assert.match(text(div.querySelector("section")), /Kiln Lead is checking it still happens and adding it to spec #420…/);
  } finally { await done(); }
});

test("Fix in this Delivery's choices are read once: not again on the panel's own edits, nor when its dialog opens", async () => {
  fixChoices = CHOICES;
  const { div, again, done } = await panel(HIGH);
  try {
    assert.equal(choiceReads, 1);
    // A severity save comes back as a newer copy of the issue: nothing to read again.
    await again({ ...HIGH, updated_at: "2026-12-14T10:00:00Z", follow_up: { ...HIGH.follow_up, severity: "medium" } });
    assert.equal(choiceReads, 1);
    await click(button(div, /Fix in this Delivery/));
    assert.equal(choiceReads, 1, "the dialog starts from the panel's");
    assert.deepEqual([...document.querySelectorAll("[data-fix-choice] input")].map((r) => (r as HTMLInputElement).checked), [true, false]);
  } finally { await done(); }
});

test("a refused Fix in this Delivery (the spec PR merged meanwhile) keeps the dialog open with the server's reason, and the refused spec leaves", async () => {
  fixChoices = CHOICES;
  const { div, done } = await panel(HIGH);
  try {
    await click(button(div, /Fix in this Delivery/));
    refuse = "Spec PR #413 is merged, so spec #412 takes no more tickets. Start delivery makes this Follow-up a ticket of its own.";
    // Loft knows it from the refusal on: the server no longer lists #412.
    fixChoices = [CHOICES[1]];
    const d = document.querySelector("[role=dialog]")!;
    const go = () => buttons(d).find((b) => text(b) === "Fix in this Delivery")!;
    await click(go());
    await act(() => new Promise((r) => setTimeout(r, 10)));
    assert.ok(document.querySelector("[role=dialog]"), "the dialog stays");
    assert.match(text(d), /Spec PR #413 is merged, so spec #412 takes no more tickets\. Start delivery makes this Follow-up a ticket of its own\./);
    assert.equal(div.querySelector("[data-rewrite]"), null);
    // Read again: only #420 is left, and it isn't picked for the user.
    const rows = [...d.querySelectorAll("[data-fix-choice]")];
    assert.deepEqual(rows.map((r) => r.getAttribute("data-fix-choice")), ["420"]);
    assert.equal((rows[0].querySelector("input[type=radio]") as HTMLInputElement).checked, false);
    assert.ok(go().disabled, "nothing picked");
    // #420's PR merged too: no choice is left, and once the dialog is closed the panel no longer offers Fix.
    refuse = "Spec PR #425 is merged, so spec #420 takes no more tickets. Start delivery makes this Follow-up a ticket of its own.";
    fixChoices = [];
    await click(rows[0].querySelector("input[type=radio]")!);
    await click(go());
    await act(() => new Promise((r) => setTimeout(r, 10)));
    assert.match(text(d), /No spec of this project has its PR open any more\..*Spec PR #425 is merged/);
    await click(button(d, /Cancel/));
    assert.equal(document.querySelector("[role=dialog]"), null);
    assert.deepEqual(buttons(div).map((b) => text(b)).slice(3), ["Start delivery", "Dismiss"]);
  } finally { await done(); }
});
