// Settings › This Mac's Loft CI card (#837), in jsdom with `api` stubbed: the CI slots saved on their own, a refused
// number put back with why, and the whole queue, live.
import { after, afterEach, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/settings/mac", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "requestAnimationFrame", "cancelAnimationFrame"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} disconnect() {} }, IntersectionObserver: class { observe() {} disconnect() {} } });
let platform = "macos";
globalThis.fetch = (async () => new Response(JSON.stringify({ platform, features: [] }), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let api: any;
let createRoot: typeof import("react-dom/client").createRoot;
/** The server's CI slots, its queue and what was sent to it. */
let slots = 2;
let line: { running: object[]; waiting: object[] } = { running: [], waiting: [] };
let sent: any[] = [];
/** What the server suggests while the CI slots are the ones it was worked out for. */
let suggested: { for: number; ci_slots: number; [why: string]: unknown } | null = null;
const settings = () => ({ settings: { projects_dir: "~/dev", claude_bin: "claude", ssh_host: "", auto_update: true, ci_slots: slots }, github_token_set: false, restart_fields: [], pending_restart: [], running_agents: 0 });
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ api } = await vite.ssrLoadModule("/src/lib/api.ts"));
  for (const k of Object.keys(api)) if (typeof api[k] === "function" && k !== "info") api[k] = () => new Promise(() => {});
  api.org = async () => ({ on: false });
  api.settings = async () => settings();
});
after(() => vite.close());
// Also after a test that failed: a queue row left mounted ticks each second, and the run would never end.
const mounted: (() => unknown)[] = [];
afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
});

const ago = (s: number) => new Date(Date.now() - s * 1000).toISOString();
const inMin = (m: number) => new Date(Date.now() + m * 60_000 - 5000).toISOString();
const q = (position: number, text: string, starts_at: string | null = null) => ({ position, in_line: "", wait: "slot", lock: null, text, starts_at });
const RUNNING = [
  { id: "a", project: "kiln", kind: "ticket", number: 417, title: "Retry queue for offline edits", issue_id: "i-417", started_at: ago(372) },
  { id: "b", project: "atlas", kind: "final_review", number: 88, title: "Search filters", issue_id: "spec-80", started_at: ago(125) },
];
const WAITING = [
  { id: "c", project: "kiln", kind: "ticket", number: 421, title: "Show the sync state", issue_id: "i-421", queue: q(1, "Waits for kiln's own CI run: #417 is running.", inMin(3)) },
  { id: "d", project: "orbit", kind: "ticket", number: 12, title: "Import a calendar file", issue_id: null, url: "https://github.com/octo/orbit/issues/12", queue: q(2, "Waits for a CI slot.", inMin(12)) },
  { id: "e", project: "loom", kind: "recipe_try", number: null, title: null, agent_id: "lead-1", agent_name: "Loom Lead", queue: q(3, "Waits for the CI lock `port:5432`: atlas #88 is using it.") },
];

const flush = () => act(async () => new Promise((r) => setTimeout(r, 15)));
async function render() {
  sent = [];
  api.loftCiQueue = async () => ({ ci_slots: slots, ...line, suggestion: suggested?.for === slots ? suggested : null });
  api.saveCiSlots = async (n: number) => {
    sent.push(n);
    if (n > 64) throw new Error("CI slots must be a whole number from 1 to 64: how many CI runs run at once on this machine");
    slots = n;
    return settings();
  };
  const { MemoryRouter, Routes, Route } = await vite.ssrLoadModule("/test/withRouter.ts");
  const { default: SettingsPage } = await vite.ssrLoadModule("/src/pages/Settings.tsx");
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  mounted.push(() => act(() => root.unmount()));
  await act(async () => root.render(h(MemoryRouter, { initialEntries: ["/settings/mac"] }, h(Routes, null, h(Route, { path: "/settings/:page", element: h(SettingsPage) })))));
  await flush();
  const card = () => div.querySelector<HTMLElement>("#loft-ci")!;
  const input = () => card().querySelector<HTMLInputElement>("input")!;
  const type = (v: string) =>
    act(async () => {
      Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, "value")!.set!.call(input(), v);
      input().dispatchEvent(new dom.window.Event("input", { bubbles: true }));
    });
  const enter = async () => {
    await act(async () => void input().dispatchEvent(new dom.window.KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    await flush();
  };
  const leave = async () => {
    await act(async () => void input().dispatchEvent(new dom.window.FocusEvent("focusout", { bubbles: true })));
    await flush();
  };
  const heads = () => [...card().querySelectorAll(".eyebrow")].map((e) => e.textContent);
  const bar = () => /Unsaved changes/.test(div.textContent!);
  return { div, card, input, type, enter, leave, heads, bar, unmount: () => act(() => root.unmount()) };
}
/** The server says the queue moved. */
const moved = async () => {
  const { announce } = await vite.ssrLoadModule("/src/lib/events.ts");
  await act(async () => announce({ type: "loft_ci" }));
  await flush();
};

test("the card shows the CI slots, and Enter or leaving the field saves a new number at once, apart from the page's Save", async () => {
  slots = 2;
  line = { running: RUNNING, waiting: WAITING };
  const c = await render();
  assert.equal(c.input().value, "2");
  assert.equal(c.input().closest("label")!.textContent, "CI slots", "the label names the field");
  await c.type("3");
  assert.deepEqual(sent, [], "nothing sent while typing");
  assert.equal(c.bar(), false, "no Save bar for it");
  await c.enter();
  assert.deepEqual(sent, [3]);
  assert.equal(c.input().value, "3");
  assert.equal(c.heads()[0], "Running · 2 of 3");
  assert.equal(c.bar(), false, "nor once it's saved");
  await c.leave();
  assert.deepEqual(sent, [3], "leaving the field after Enter sends nothing more");
  await c.type("1");
  await c.leave();
  assert.deepEqual(sent, [3, 1]);
  assert.equal(c.heads()[0], "Running · 2 of 1", "both runs go on: the count says so");
  // Changed in another tab: the field follows.
  slots = 4;
  await moved();
  assert.equal(c.input().value, "4");
  assert.equal(c.bar(), false);
  c.unmount();
});

test("saving another setting never sends the CI slots", async () => {
  slots = 2;
  line = { running: [], waiting: [] };
  const c = await render();
  const saved: any[] = [];
  api.saveSettings = async (s: any) => (saved.push(JSON.parse(JSON.stringify(s))), settings());
  await c.type("3");
  await c.enter();
  await act(async () => [...c.div.querySelectorAll("button")].find((b) => b.textContent!.includes("Automatic cleanup settings"))!.click());
  const disk = c.div.querySelector<HTMLInputElement>("#workspaces input[type=number]")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, "value")!.set!.call(disk, "9");
    disk.dispatchEvent(new dom.window.Event("input", { bubbles: true }));
  });
  assert.equal(c.bar(), true);
  await act(async () => [...c.div.querySelectorAll("button")].find((b) => b.textContent === "Save")!.click());
  await flush();
  assert.equal(saved.length, 1);
  assert.equal("ci_slots" in saved[0], false, "the draft's older number never undoes the card's");
  c.unmount();
});

test("a number refused says why and the one before comes back", async () => {
  slots = 2;
  line = { running: [], waiting: [] };
  const c = await render();
  const why = () => c.card().querySelector("[role=alert]")?.textContent;
  for (const bad of ["0", "-1", "1.5", ""]) {
    await c.type(bad);
    await c.enter();
    assert.equal(why(), "CI slots is a whole number, 1 or more.", bad);
    assert.equal(c.input().value, "2", bad);
  }
  assert.ok(c.card().querySelector("[role=alert]")!.classList.contains("text-bad"));
  await c.leave();
  assert.equal(why(), "CI slots is a whole number, 1 or more.", "leaving the field keeps the reason");
  assert.deepEqual(sent, [], "none was sent");
  // One the server refuses.
  await c.type("100");
  assert.equal(why(), undefined, "typing again clears it");
  await c.enter();
  assert.match(why()!, /^CI slots must be a whole number from 1 to 64/);
  assert.equal(c.input().value, "2");
  assert.equal(slots, 2);
  c.unmount();
});

test("the queue lists the runs running and those waiting, each leading to its ticket, its spec or its Lead, and follows the server", async () => {
  slots = 2;
  line = { running: RUNNING, waiting: WAITING };
  const c = await render();
  assert.deepEqual(c.heads(), ["Running · 2 of 2", "Waiting · 3"]);
  const rows = () =>
    [...c.card().querySelectorAll("li")].map((li) => {
      const [place, name] = [...li.querySelector("a")!.children].map((e) => e.textContent);
      return [place, name, li.querySelector("[data-loft-ci-when]")!.textContent!.replace(/ \d+s$/, ""), li.querySelector("[data-loft-ci-wait]")?.textContent ?? "", li.querySelector("a")!.getAttribute("href")];
    });
  assert.deepEqual(rows(), [
    ["Running", "kiln #417 Retry queue for offline edits", "6m", "", "/issues/i-417"],
    ["Running", "atlas #88 Final review", "2m", "", "/issues/spec-80"],
    ["Place 1", "kiln #421 Show the sync state", "in about 3 min", "Waits for kiln's own CI run: #417 is running.", "/issues/i-421"],
    ["Place 2", "orbit #12 Import a calendar file", "in about 12 min", "Waits for a CI slot.", "https://github.com/octo/orbit/issues/12"],
    ["Place 3", "loom recipe try by Loom Lead", "", "Waits for the CI lock port:5432: atlas #88 is using it.", "/agents/lead-1"],
  ]);
  // One ends and the next starts: the card follows while it's open.
  line = { running: [RUNNING[1], { ...WAITING[0], queue: null, started_at: ago(0) }], waiting: [] };
  await moved();
  assert.deepEqual(c.heads(), ["Running · 2 of 2"]);
  assert.deepEqual(rows().map((r) => r[1]), ["atlas #88 Final review", "kiln #421 Show the sync state"]);
  c.unmount();
});

test("with no run the card says so and keeps the CI slots, and it says each project runs one at a time", async () => {
  slots = 1;
  line = { running: [], waiting: [] };
  const c = await render();
  assert.match(c.card().textContent!, /No CI run is running or waiting\. A ticket's CI run shows here when its Dev submits it\./);
  assert.equal(c.input().value, "1");
  assert.match(c.card().textContent!, /How many CI runs go at once on this Mac\. Each project runs one at a time, whatever the number\./);
  c.unmount();
});

test("on a machine that isn't a Mac the card and its page name the computer", async () => {
  const { reloadInfo } = await vite.ssrLoadModule("/src/hooks/useOffered.ts");
  platform = "linux";
  await act(async () => void (await reloadInfo()));
  const c = await render();
  assert.match(c.card().textContent!, /at once on this computer\./);
  assert.equal(c.div.querySelector("#settings-page")!.textContent, "This computer");
  assert.doesNotMatch(c.card().textContent!, /Mac/);
  c.unmount();
  platform = "macos";
  await act(async () => void (await reloadInfo()));
});

test("a queue that can't be read says so with Try again, the CI slots still there", async () => {
  slots = 2;
  line = { running: RUNNING, waiting: [] };
  const reading = render();
  // `render` stubs it before its first wait, so the card's first read is this one.
  api.loftCiQueue = async () => Promise.reject(new Error("Loft is restarting"));
  const d = await reading;
  assert.match(d.card().textContent!, /Couldn't read Loft CI's queue: Loft is restarting/);
  assert.equal(d.input().value, "2");
  api.loftCiQueue = async () => ({ ci_slots: slots, ...line });
  await act(async () => [...d.card().querySelectorAll("button")].find((b) => b.textContent === "Try again")!.click());
  await flush();
  assert.deepEqual(d.heads(), ["Running · 2 of 2"]);
  d.unmount();
});

const MORE = { for: 1, ci_slots: 2, more: { waited_ms: 72 * 60_000, cpu: 0.34 } };
const FEWER = { for: 2, ci_slots: 1, fewer: { memory: { free: 0.06, runs: 2 }, timed_out: 1 } };
/** The suggestion's box and its button, null when there is none. */
const box = (card: HTMLElement) => {
  const button = [...card.querySelectorAll("button")].find((b) => /^Use \d+ CI slots?$/.test(b.textContent!));
  return button ? { button, text: button.parentElement!.firstElementChild!.textContent, el: button.parentElement! } : null;
};

test("a suggestion shows between the CI slots and the queue, and only its button changes the number", async (t) => {
  t.after(() => (suggested = null));
  slots = 1;
  line = { running: [RUNNING[0]], waiting: [] };
  suggested = MORE;
  const c = await render();
  const b = box(c.card())!;
  assert.equal(b.text, "Try 2 CI slots. In the last 7 days, CI runs waited 1h 12m for a CI slot with the CPU at 34%, and there's memory for one more.");
  assert.deepEqual([...b.el.querySelectorAll(".font-mono")].map((e) => e.textContent), ["1h 12m", "34%"], "the numbers in mono");
  assert.equal(b.el.getAttribute("role"), "status", "a note, in accent");
  assert.ok(b.el.compareDocumentPosition(c.card().querySelector(".eyebrow")!) & dom.window.Node.DOCUMENT_POSITION_FOLLOWING, "above the queue");
  assert.deepEqual([sent, c.input().value], [[], "1"], "nothing changed by itself");

  // Pressed, it breathes until the server answers, and goes once the number changed.
  let answer = () => {};
  api.saveCiSlots = (n: number) => (sent.push(n), new Promise((r) => (answer = () => ((slots = n), r(settings())))));
  // The queue read meanwhile is slow: the old suggestion doesn't wait for it.
  api.loftCiQueue = () => new Promise(() => {});
  await act(async () => b.button.click());
  assert.deepEqual([sent, b.button.disabled, b.button.classList.contains("animate-breathe")], [[2], true, true]);
  await act(async () => answer());
  await flush();
  assert.equal(c.input().value, "2");
  assert.equal(box(c.card()), null);
  c.unmount();
});

test("one CI slot fewer is a warning, and it goes too when the number is typed in the field", async (t) => {
  t.after(() => (suggested = null));
  slots = 2;
  line = { running: [], waiting: [] };
  suggested = FEWER;
  const c = await render();
  const b = box(c.card())!;
  assert.equal(b.text, "Go back to 1 CI slot. In the last 7 days, free memory fell to 6% with 2 CI runs at once, and 1 run timed out beside another.");
  assert.ok(b.el.classList.contains("border-warn/30"));
  await c.type("3");
  assert.ok(box(c.card()), "still there while typing");
  await c.enter();
  assert.deepEqual(sent, [3]);
  assert.equal(box(c.card()), null);
  // The server has one again, for the new number: it shows as the queue moves.
  suggested = { ...FEWER, for: 3, ci_slots: 2 };
  await moved();
  assert.equal(box(c.card())!.button.textContent, "Use 2 CI slots");
  c.unmount();
});

test("a suggestion that couldn't be applied says why under the field and stays", async (t) => {
  t.after(() => (suggested = null));
  slots = 1;
  line = { running: [], waiting: [] };
  suggested = MORE;
  const c = await render();
  api.saveCiSlots = async () => Promise.reject(new Error("Loft is restarting"));
  await act(async () => box(c.card())!.button.click());
  await flush();
  assert.equal(c.card().querySelector("p[role=alert]")!.textContent, "Loft is restarting");
  const b = box(c.card())!;
  assert.deepEqual([b.button.disabled, b.button.classList.contains("animate-breathe"), c.input().value], [false, false, "1"]);
  c.unmount();
});

test("the CI slots changed, by the button or in the field, leave nothing unsaved on the page", async (t) => {
  t.after(() => (suggested = null));
  slots = 1;
  line = { running: [], waiting: [] };
  suggested = MORE;
  const c = await render();
  // As the server answers: with when the number changed, which it keeps itself.
  api.saveCiSlots = async (n: number) => {
    slots = n;
    const v = settings();
    return { ...v, settings: { ...v.settings, ci_slots_changed_at: new Date().toISOString() } };
  };
  await act(async () => box(c.card())!.button.click());
  await flush();
  assert.equal(c.input().value, "2");
  assert.equal(c.bar(), false, "no Save bar after the button");
  await c.type("3");
  await c.enter();
  assert.equal(c.input().value, "3");
  assert.equal(c.bar(), false, "nor after the field");
  c.unmount();
});
