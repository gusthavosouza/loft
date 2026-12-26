// Settings → Disk and Clean while they load (#901), in jsdom with `api` stubbed: skeleton bars at once, each part filling in
// as its own answer arrives, one status line on Clean instead of a spinner per row.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, useState, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/settings", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} disconnect() {} } });
// Only /api/info goes out: the server says it offers the Simulator.
globalThis.fetch = (async () => new Response(JSON.stringify({ platform: "macos", features: ["simulator"] }), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let api: any;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ api } = await vite.ssrLoadModule("/src/lib/api.ts"));
  // No disk writes (diskWrites.test.ts has them).
  api.diskWrites = async () => null;
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
});
after(() => vite.close());

/** A promise and its resolve and reject, to answer a request when the test says. */
function later<T>() {
  let resolve!: (v: T) => void, reject!: (e: Error) => void;
  const promise = new Promise<T>((res, rej) => ((resolve = res), (reject = rej)));
  return { promise, resolve, reject };
}
const flush = () => act(async () => {});
/** What Loft keeps on disk, as `GET /api/workspaces` says it on a Mac: 40 GB in nine categories, one empty. */
const LOFT = {
  total_bytes: 40e9,
  categories: [
    { key: "devices", bytes: 16e9 }, { key: "clones", bytes: 8e9 }, { key: "scratch", bytes: 5e9 }, { key: "transcripts", bytes: 4e9 },
    { key: "models", bytes: 3e9 }, { key: "other_lofts", bytes: 2e9 }, { key: "derived", bytes: 1e9 }, { key: "build", bytes: 1e9 }, { key: "notes", bytes: 0 },
  ],
};
const sizes = (agents = 2) => ({ agents: Array.from({ length: agents }, (_, n) => ({ id: `a${n}`, name: `Agent ${n}`, bytes: 1, busy: false, processes: 0, notes_bytes: 0 })), free_bytes: 50e9, low_disk_bytes: 10e9, notes_warn_bytes: 1e9, loft: LOFT, loft_warn_bytes: 30e9, sccache: { installed: false, bytes: 0, limit_bytes: 0 } });
const row = (div: Element, label: string) => div.querySelector(`[data-disk-row="${label}"]`)!;

async function render(el: ReactNode) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, {}, el)));
  return { div, unmount: () => act(() => root.unmount()) };
}

test("Disk shows its rows with skeleton bars at once, fills each as its own answer arrives, and an error only where it failed", async () => {
  const [ws, log] = [later<object>(), later<object>()];
  api.workspaces = () => ws.promise;
  api.cleanLog = () => log.promise;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { div, unmount } = await render(h(DiskSettings, { idleHours: 4, onIdleHours() {}, buildDays: 7, savedBuildDays: 7, onBuildDays() {}, cloneDays: 14, savedCloneDays: 14, onCloneDays() {}, transcriptDays: 14, savedTranscriptDays: 14, onTranscriptDays() {}, notesMb: 500, onNotesMb() {}, loftGb: 30, onLoftGb() {} }));
  await flush();
  for (const label of ["Free space", "Loft uses", "Last clean"]) assert.ok(row(div, label).querySelector(".skeleton"), `${label} waits with a skeleton bar`);
  assert.equal(div.querySelector("[data-split-bar]"), null, "no bar while it loads");
  assert.match(div.textContent!, /Measuring workspaces…/);
  // #723: the agents' Simulator devices are in Clean now, not a row of their own.
  assert.equal(div.querySelector('[data-disk-row="Simulators"]'), null);

  await act(async () => ws.resolve(sizes()));
  assert.match(row(div, "Free space").textContent!, /50 GB free/);
  assert.ok(row(div, "Last clean").querySelector(".skeleton"), "the log's row waits for its own answer");
  assert.doesNotMatch(div.textContent!, /Measuring workspaces…/);

  // The log fails: its row says so, the others stay.
  await act(async () => log.reject(new Error("log unreadable")));
  assert.match(row(div, "Last clean").querySelector("[role=alert]")!.textContent!, /log unreadable/);
  assert.match(row(div, "Free space").textContent!, /free/);

  // The sweep's numbers are folded until opened.
  assert.equal(div.querySelectorAll("input[type=number]").length, 0);
  const fold = [...div.querySelectorAll("button")].find((b) => b.textContent === "Automatic cleanup settings")!;
  assert.equal(fold.getAttribute("aria-expanded"), "false");
  await act(async () => fold.click());
  assert.equal(div.querySelectorAll("input[type=number]").length, 6);
  unmount();
});

test("Disk's cleanup settings have the transcripts' days right after the clones', 14 by default, with the refusal under the field (#724)", async () => {
  api.workspaces = async () => sizes();
  api.cleanLog = async () => ({ at: null });
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { TRANSCRIPT_DAYS } = await vite.ssrLoadModule("/src/lib/format.ts");
  assert.equal(TRANSCRIPT_DAYS.default, 14);
  const typed: number[] = [];
  const props = { idleHours: 4, onIdleHours() {}, buildDays: 3, savedBuildDays: 3, onBuildDays() {}, cloneDays: 7, savedCloneDays: 7, onCloneDays() {}, transcriptDays: TRANSCRIPT_DAYS.default, savedTranscriptDays: 14, onTranscriptDays: (v: number) => typed.push(v), notesMb: 500, onNotesMb() {}, loftGb: 30, onLoftGb() {} };
  const { div, unmount } = await render(h(DiskSettings, props));
  await flush();
  const fold = [...div.querySelectorAll("button")].find((b) => b.textContent === "Automatic cleanup settings")!;
  await act(async () => fold.click());
  const labels = [...div.querySelectorAll("label")].map((l) => l.textContent);
  assert.deepEqual(labels, ["Idle timeout (hours)", "Delete build output untouched for (days)", "Delete clones untouched for (days)", "Delete transcripts untouched for (days)", "Warn when an agent's notes/ + scratch/ pass (MB)", "Warn when Loft's total passes (GB)"]);
  const label = [...div.querySelectorAll("label")].find((l) => l.textContent === "Delete transcripts untouched for (days)")!;
  const input = dom.window.document.getElementById(label.htmlFor) as HTMLInputElement;
  assert.equal(input.value, "14");
  const field = label.closest(".space-y-1\\.5")!;
  assert.match(field.textContent!, /The daily sweep removes them\. An agent's current session always stays\./);
  const set = Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    set.call(input, "30");
    input.dispatchEvent(new dom.window.Event("input", { bubbles: true }));
  });
  assert.deepEqual(typed, [30]);
  unmount();

  // A refused number opens the fold, and says why under its own field.
  const bad = await render(h(DiskSettings, { ...props, transcriptDays: 0 }));
  await flush();
  const badLabel = [...bad.div.querySelectorAll("label")].find((l) => l.textContent === "Delete transcripts untouched for (days)")!;
  assert.equal(badLabel.closest(".space-y-1\\.5")!.querySelector(".text-bad")!.textContent, "Transcript days must be a whole number from 1 to 365");
  assert.equal(bad.div.querySelectorAll(".text-bad").length, 1);
  bad.unmount();
});

test("Disk shows what Loft uses after Free space: the total, a bar segment per category with space, and a legend line each leading to Clean filtered, Models to nothing (#726)", async () => {
  api.workspaces = async () => ({ ...sizes(), measured_at: new Date(Date.now() - 4 * 60e3).toISOString(), measuring: true });
  api.cleanLog = async () => ({ at: null });
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const props = { idleHours: 4, onIdleHours() {}, buildDays: 7, savedBuildDays: 7, onBuildDays() {}, cloneDays: 14, savedCloneDays: 14, onCloneDays() {}, transcriptDays: 14, savedTranscriptDays: 14, onTranscriptDays() {}, notesMb: 500, onNotesMb() {}, loftGb: 30, onLoftGb() {} };
  const { div, unmount } = await render(h(DiskSettings, props));
  await flush();
  const rows = [...div.querySelectorAll("[data-disk-row]")].map((r) => r.getAttribute("data-disk-row"));
  assert.deepEqual(rows.slice(0, 2), ["Free space", "Loft uses"]);
  const uses = row(div, "Loft uses");
  assert.match(uses.querySelector(".font-mono")!.textContent!, /^40 GB$/);
  const bar = uses.querySelector("[data-split-bar]")!;
  const segments = [...bar.children] as HTMLElement[];
  assert.deepEqual(segments.map((s) => s.className), ["bg-chart-1", "bg-chart-2", "bg-chart-3", "bg-chart-4", "bg-chart-5", "bg-chart-other", "bg-chart-other", "bg-chart-other"], "an empty category has no segment");
  assert.deepEqual(segments.map((s) => s.style.flex.split(" ")[0]), ["16000000000", "8000000000", "5000000000", "4000000000", "3000000000", "2000000000", "1000000000", "1000000000"]);
  const lines = [...uses.querySelectorAll("[data-split-part]")];
  assert.deepEqual(lines.map((l) => l.textContent), ["Simulator devices16 GB", "Clones8.0 GB", "scratch/5.0 GB", "Transcripts4.0 GB", "Models · not deletable3.0 GB", "Other Lofts' data2.0 GB", "DerivedData1.0 GB", "Build output1.0 GB", "notes/ and uploads0 bytes"]);
  const href = (key: string) => uses.querySelector(`[data-split-part="${key}"] a`)?.getAttribute("href") ?? null;
  assert.equal(href("clones"), "/settings/mac/clean?category=clones");
  assert.equal(href("devices"), "/settings/mac/clean?category=devices");
  assert.equal(href("notes"), "/settings/mac/clean?category=notes");
  assert.equal(href("models"), null, "the models lead nowhere");
  assert.match(div.textContent!, /Sizes measured 4m ago · measuring again…/);
  assert.ok([...div.querySelectorAll("a")].some((a) => a.textContent === "Check space"));
  unmount();

  // Off the Mac the server sends neither devices nor DerivedData: no line for them.
  api.workspaces = async () => ({ ...sizes(), loft: { total_bytes: 3e9, categories: [{ key: "clones", bytes: 2e9 }, { key: "models", bytes: 1e9 }] } });
  const off = await render(h(DiskSettings, props));
  await flush();
  assert.deepEqual([...off.div.querySelectorAll("[data-split-part]")].map((l) => l.getAttribute("data-split-part")), ["clones", "models"]);
  off.unmount();

  // The sizes fail: the row says so, like the others, with no bar.
  api.workspaces = async () => { throw new Error("storage unreadable"); };
  const bad = await render(h(DiskSettings, props));
  await flush();
  assert.match(row(bad.div, "Loft uses").querySelector("[role=alert]")!.textContent!, /storage unreadable/);
  assert.equal(bad.div.querySelector("[data-split-bar]"), null);
  bad.unmount();
});

test("Disk's warning on Loft's total is last in the cleanup settings, 30 GB by default, with its hint and refusal (#726)", async () => {
  api.workspaces = async () => sizes();
  api.cleanLog = async () => ({ at: null });
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const typed: number[] = [];
  const props = { idleHours: 4, onIdleHours() {}, buildDays: 3, savedBuildDays: 3, onBuildDays() {}, cloneDays: 7, savedCloneDays: 7, onCloneDays() {}, transcriptDays: 14, savedTranscriptDays: 14, onTranscriptDays() {}, notesMb: 500, onNotesMb() {}, loftGb: 30, onLoftGb: (v: number) => typed.push(v) };
  const { div, unmount } = await render(h(DiskSettings, props));
  await flush();
  await act(async () => [...div.querySelectorAll("button")].find((b) => b.textContent === "Automatic cleanup settings")!.click());
  const label = [...div.querySelectorAll("label")].at(-1)!;
  assert.equal(label.textContent, "Warn when Loft's total passes (GB)");
  const input = dom.window.document.getElementById(label.htmlFor) as HTMLInputElement;
  assert.equal(input.value, "30");
  assert.match(label.closest(".space-y-1\\.5")!.textContent!, /Needs you says so\. Nothing is deleted for it\./);
  const set = Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    set.call(input, "45");
    input.dispatchEvent(new dom.window.Event("input", { bubbles: true }));
  });
  assert.deepEqual(typed, [45]);
  unmount();
  const bad = await render(h(DiskSettings, { ...props, loftGb: 0 }));
  await flush();
  assert.equal(bad.div.querySelector(".text-bad")!.textContent, "Loft's total warning must be a whole number of GB from 1 to 100000");
  bad.unmount();
});

test("Clean's header counts Loft's whole total, and Clean opened from a category shows only its rows until its chip is cleared (#726)", async () => {
  const item = (rel: string, kind: string, category: string) => ({ agent: "a0", path: `/s/a0/${rel}`, rel, name: rel, kind, bytes: 1e6, changed: "", command: "", label: "", note: "", warning: "", ticked: false, blocked: "", opens: false, doubt: false, ignored: [], category });
  api.workspaces = async () => sizes(1);
  api.leftRunning = async () => ({});
  api.cleanPreview = async () => ({ items: [item("loft", "folder", "clones"), item("wt", "folder", "clones"), item("notes", "folder", "notes"), item("scratch/12", "folder", "scratch")], measured_at: null, measuring: false });
  const { default: CleanPage } = await vite.ssrLoadModule("/src/pages/Clean.tsx");
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, { initialEntries: ["/settings/mac/clean?category=clones"] }, h(CleanPage))));
  await flush();
  await flush();
  assert.match(div.querySelector("header")!.textContent!, /Clean up\s*40 GB/);
  assert.match(div.querySelector("header")!.textContent!, /Everything Loft keeps on disk and what can go\. A lock protects work that isn't pushed; Delete anyway overrides it\./);
  const names = () => [...div.querySelectorAll("tbody tr")].map((r) => r.textContent).filter((t) => /loft|wt|notes|scratch/.test(t!)).map((t) => t!.match(/loft|wt|notes|scratch\/12/)![0]);
  assert.deepEqual(names(), ["loft", "wt"]);
  const chip = div.querySelector("[data-clean-category]")!;
  assert.match(chip.textContent!, /Clones/);
  await act(async () => (chip.querySelector("button") as HTMLButtonElement).click());
  assert.equal(div.querySelector("[data-clean-category]"), null);
  assert.deepEqual(names().sort(), ["loft", "notes", "scratch/12", "wt"]);
  await act(async () => root.unmount());
});

test("Clean shows a skeleton table and one status line, then each clone's git result in its row, with no spinners", async () => {
  const preview = later<object>();
  const checks = new Map<string, ReturnType<typeof later<object>>>();
  const clone = (n: number) => ({ agent: "a0", path: `/s/a0/c${n}`, rel: `c${n}`, name: `c${n}`, kind: "clone", bytes: 1e6, changed: "", command: "", label: "", note: "", warning: "", ticked: false, blocked: "", opens: false, doubt: false, ignored: [], to_check: true });
  api.workspaces = () => Promise.resolve(sizes(8));
  api.leftRunning = () => Promise.resolve({});
  api.cleanPreview = () => preview.promise;
  api.cleanCheck = (_: string, rel: string) => {
    checks.set(rel, later<object>());
    return checks.get(rel)!.promise;
  };
  const { default: CleanPage } = await vite.ssrLoadModule("/src/pages/Clean.tsx");
  const { div, unmount } = await render(h(CleanPage));
  await flush();
  const status = () => div.querySelector("header [role=status]")!.textContent;
  assert.equal(status(), "Measuring 8 workspaces…");
  assert.equal(div.querySelectorAll("tbody tr").length, 5);
  assert.equal(div.querySelectorAll("tbody .skeleton").length, 20);
  assert.equal(div.querySelector(".animate-spin"), null);
  assert.equal((div.querySelector("select[aria-label=Agent]") as HTMLSelectElement).disabled, true);

  await act(async () => preview.resolve({ items: [clone(1), clone(2)] }));
  await flush();
  assert.equal(status(), "Checking git on 1 of 2 clones · Sizes measured just now");
  const checkAll = () => [...div.querySelectorAll("button")].find((b) => b.textContent === "Check git on all")!;
  assert.equal(checkAll().disabled, true, "Check git on all waits for the first round");
  assert.doesNotMatch(div.textContent!, /Checking git…/);
  assert.equal(div.querySelector(".animate-spin"), null);

  await act(async () => checks.get("c1")!.resolve({ state: "safe", lines: [] }));
  assert.equal(status(), "Checking git on 2 of 2 clones · Sizes measured just now");
  assert.match(div.textContent!, /Deletable · checked/);
  await act(async () => checks.get("c2")!.resolve({ state: "unsafe", lines: ["1 commit not pushed (main)"] }));
  assert.equal(status(), "Sizes measured just now", "once git is done, the line says how old the sizes are");
  assert.equal(checkAll().disabled, false);
  assert.match(div.textContent!, /1 commit not pushed \(main\)/);
  unmount();
});

test("Clean shows old sizes at once with their age, then the new ones in the same rows, ticks and git results kept", async () => {
  const clone = (n: number, bytes: number) => ({ agent: "a0", path: `/s/a0/c${n}`, rel: `c${n}`, name: `c${n}`, kind: "clone", bytes, changed: "", command: "", label: "", note: "", warning: "", ticked: false, blocked: "", opens: false, doubt: false, ignored: [], to_check: true });
  const old = new Date(Date.now() - 2 * 3600e3).toISOString();
  let measuring = true;
  let checked = 0;
  api.workspaces = () => Promise.resolve({ ...sizes(1), measured_at: old, measuring });
  api.leftRunning = () => Promise.resolve({});
  api.cleanPreview = () => Promise.resolve(measuring ? { items: [clone(1, 5e9)], measured_at: old, measuring: true } : { items: [clone(1, 2e9)], measured_at: null, measuring: false });
  api.cleanCheck = () => (checked++, Promise.resolve({ state: "safe", lines: [] }));
  const { default: CleanPage } = await vite.ssrLoadModule("/src/pages/Clean.tsx");
  const { div, unmount } = await render(h(CleanPage));
  await flush();
  await flush();
  const status = () => div.querySelector("header [role=status]")!.textContent;
  assert.equal(status(), "Sizes measured 2h ago · measuring again…");
  assert.match(div.textContent!, /5.0 GB/);
  assert.equal(checked, 1);
  const box = div.querySelector("input[aria-label='Select Agent 0 c1']") as HTMLInputElement;
  await act(async () => box.click());
  assert.equal(box.checked, true);

  // The background walk ends: the next poll fills in the new size.
  measuring = false;
  await act(async () => void (await new Promise((r) => setTimeout(r, 3100))));
  await flush();
  assert.match(div.textContent!, /2.0 GB/);
  assert.doesNotMatch(div.textContent!, /5.0 GB/);
  assert.equal(status(), "Sizes measured just now");
  assert.equal(checked, 1, "new sizes don't check git again");
  assert.equal((div.querySelector("input[aria-label='Select Agent 0 c1']") as HTMLInputElement).checked, true, "the tick stays");
  unmount();
});

test("The inspector's Clean workspace button opens Clean filtered to that agent", async () => {
  api.workspaceSize = async () => ({ bytes: 21e9 });
  const { WorkspaceSize } = await vite.ssrLoadModule("/src/pages/agents/Inspector.tsx");
  const { div, unmount } = await render(h(WorkspaceSize, { id: "agent 1" }));
  await flush();
  assert.match(div.textContent!, /Takes 21 GB on this Mac\./);
  const link = [...div.querySelectorAll("a")].find((a) => a.textContent === "Clean workspace")!;
  assert.equal(link.getAttribute("href"), "/settings/mac/clean?agent=agent%201");
  unmount();
});

test("a refused Restart says why under the status menu's Update row (#1052, #1067)", async () => {
  // The bar has no Update status since #1025: Restart is in the menu, which has room for the reason.
  api.restart = async () => {
    throw new Error("2 agents are running");
  };
  const s = { phase: "restart", current: "abc", latest: null, running_agents: 0, error: null, why: null, branch: "develop" };
  const { UpdateRow } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const { div, unmount } = await render(h(UpdateRow, { s, live: true }));
  await flush();
  const restart = [...div.querySelectorAll("button")].find((b) => b.textContent === "Restart")!;
  await act(async () => void restart.click());
  const row = div.querySelector("[data-update]")!;
  assert.equal(row.querySelector("[role=alert]")!.textContent, "Couldn't restart: 2 agents are running");
  unmount();
});

test("after a failed restart, two quick clicks send one restart: Restart stays off until a status read that began a second after the request (#1106)", async () => {
  const failed = { phase: "restart", current: "abc", latest: "def", running_agents: 0, error: null, why: "restart failed: exec: permission denied", branch: "develop" };
  let reads = 0;
  api.update = async () => (reads++, { ...failed });
  let posts = 0;
  let answer = later<{ ok: boolean }>();
  api.restart = () => (posts++, answer.promise);
  const realNow = Date.now;
  let now = realNow();
  Date.now = () => now;
  let page: Awaited<ReturnType<typeof render>> | undefined;
  try {
    const { UpdateRow, useUpdateStatus } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
    // A read on each reconnect: going offline and back starts one at `now`.
    let reconnect = async () => {};
    function Row() {
      const [live, setLive] = useState(true);
      reconnect = async () => {
        await act(async () => setLive(false));
        await act(async () => setLive(true));
        await flush();
      };
      const s = useUpdateStatus(live);
      return s && h(UpdateRow, { s, live });
    }
    page = await render(h(Row));
    await flush();
    const div = page.div;
    const button = () => div.querySelector<HTMLButtonElement>("[data-update] button")!;
    assert.equal(button().disabled, false, "the old failure leaves Restart on");
    await act(async () => void button().click());
    await act(async () => void button().click());
    // The request returns ~300 ms before the restart fails: the status still says the old failure.
    await act(async () => answer.resolve({ ok: true }));
    await flush();
    assert.equal(button().disabled, true, "not freed by the old failure");
    assert.equal(button().textContent, "Restarting…");
    await act(async () => void button().click());
    assert.equal(posts, 1, "one restart");
    // A read that began half a second after the request: it may still hold the old status.
    now += 500;
    const before = reads;
    await reconnect();
    assert.ok(reads > before, "read again");
    assert.equal(button().disabled, true);
    // A read that began a second after it: it failed again, and Restart is on.
    now += 600;
    await reconnect();
    assert.equal(button().disabled, false);
    answer = later();
    await act(async () => void button().click());
    assert.equal(posts, 2);
  } finally {
    // Unmounted even when it fails: the restart poll would keep the test running.
    await page?.unmount();
    Date.now = realNow;
  }
});

test("a sent restart survives the status menu closing: reopened within the hold, Restart stays off (#1106)", async () => {
  const failed = { phase: "restart", current: "abc", latest: "def", running_agents: 0, error: null, why: "restart failed: exec: permission denied", branch: "develop" };
  api.update = async () => ({ ...failed });
  let posts = 0;
  api.restart = async () => (posts++, { ok: true });
  const realNow = Date.now;
  let now = realNow();
  Date.now = () => now;
  let page: Awaited<ReturnType<typeof render>> | undefined;
  try {
    const { UpdateRow, useUpdateStatus } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
    // The menu: UpdateRow unmounts when it closes, as the status menu does on a click outside.
    let setOpen: (v: boolean) => void = () => {};
    let reconnect = async () => {};
    function Menu() {
      const [open, set] = useState(true);
      const [live, setLive] = useState(true);
      setOpen = set;
      reconnect = async () => {
        await act(async () => setLive(false));
        await act(async () => setLive(true));
        await flush();
      };
      const s = useUpdateStatus(live);
      return s && open ? h(UpdateRow, { s, live }) : null;
    }
    page = await render(h(Menu));
    await flush();
    const div = page.div;
    const button = () => div.querySelector<HTMLButtonElement>("[data-update] button")!;
    await act(async () => void button().click());
    await flush();
    assert.equal(button().disabled, true);
    await act(async () => setOpen(false));
    await act(async () => setOpen(true));
    assert.equal(button().disabled, true, "reopened within the hold: still off");
    await act(async () => void button().click());
    assert.equal(posts, 1, "one restart");
    // A read that began a second after the request says it failed again: Restart is on.
    now += 1100;
    await reconnect();
    assert.equal(button().disabled, false);
  } finally {
    await page?.unmount();
    Date.now = realNow;
  }
});

const sweepLog = { at: new Date().toISOString(), what: "Sweep before update", title: "Sweep before update…", running: true, ended_at: null, sweep: true, lines: [], skipped: [], freed_bytes: 0, removed: 0, failed: 0 };

test("a failed restart says why under the status menu's Update row in failure ink, three lines at most, an unbroken token wrapping too; the agents it waits for in the usual ink (#1109, three since #1131)", async () => {
  const { UpdateRow } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const note = (div: Element) => div.querySelector("[data-restart-note]");
  const base = { phase: "restart", current: "abc", latest: null, error: null, branch: "develop" };
  let { div, unmount } = await render(h(UpdateRow, { s: { ...base, running_agents: 0, why: "restart failed: exec: permission denied" }, live: true }));
  await flush();
  assert.equal(note(div)!.textContent, "Restart failed: exec: permission denied");
  assert.ok(note(div)!.classList.contains("text-bad") && note(div)!.classList.contains("line-clamp-3"));
  assert.ok(note(div)!.classList.contains("break-words"), "a 120-character token wraps, so the clamp ends in …");
  unmount();
  ({ div, unmount } = await render(h(UpdateRow, { s: { ...base, running_agents: 2, why: "2 agents are running; restarts when they finish" }, live: true })));
  await flush();
  assert.equal(note(div)!.textContent, "2 agents are running; restarts when they finish");
  assert.ok(note(div)!.classList.contains("text-fg-2") && !note(div)!.classList.contains("text-bad"));
  unmount();
  // Nothing to say, or a held restart says what it waits for: no note.
  ({ div, unmount } = await render(h(UpdateRow, { s: { ...base, running_agents: 0, why: null }, live: true })));
  await flush();
  assert.equal(note(div), null);
  unmount();
  const held = { what: "sweeping", since: new Date().toISOString() };
  ({ div, unmount } = await render(h(UpdateRow, { s: { ...base, running_agents: 0, why: "restart failed: boom", before_restart: held }, live: true })));
  await flush();
  assert.equal(note(div), null);
  unmount();
});

test("while a restart sweeps, the status menu's Update row says so with the run indicator and links to the sweep's log; no Restart button", async () => {
  const since = new Date(Date.now() - 65_000).toISOString();
  const s = { phase: "restart", current: "abc", latest: null, running_agents: 0, error: null, why: null, before_restart: { what: "sweeping", since } };
  const { UpdateRow } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const { div, unmount } = await render(h(UpdateRow, { s, live: true }));
  await flush();
  assert.match(div.textContent!, /1m 5s/);
  assert.equal(div.querySelector("[role=status]")!.textContent, "Sweeping workspaces before the restart");
  assert.ok(div.querySelector(".motion-safe\\:animate-star"), "the run indicator's star turns");
  assert.equal(div.querySelector("a")!.getAttribute("href"), "/settings/mac?log=sweep#workspaces");
  // The text and its log link are one wrapping sentence, not a narrow column with "log" beside it.
  const sentence = div.querySelector("[role=status]")!.parentElement!;
  assert.ok(sentence.contains(div.querySelector("a")) && sentence.classList.contains("whitespace-normal"), "the log link runs on after the text");
  assert.equal([...div.querySelectorAll("button")].find((b) => b.textContent === "Restart"), undefined);
  unmount();
});

test("while a restart waits only for CI runs, the status menu's Update row says how many, with Restart, also while still updating (#842)", async () => {
  const { UpdateRow } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  for (const phase of ["restart", "updating"]) {
    const s = { phase, current: "abc", latest: null, running_agents: 0, ci_runs: 2, error: null, why: null, before_restart: { what: "ci_runs", since: new Date().toISOString() } };
    const { div, unmount } = await render(h(UpdateRow, { s, live: true }));
    await flush();
    assert.equal(div.querySelector("[role=status]")!.textContent, "Waiting for 2 CI runs to finish before restarting", phase);
    const buttons = [...div.querySelectorAll("button")].filter((b) => b.textContent === "Restart");
    assert.equal(buttons.length, 1, phase);
    assert.equal(buttons[0].disabled, false, phase);
    // Restart is under the text, not in its row, where it would squeeze the sentence into a narrow column.
    const row = div.querySelector("[role=status]")!.closest("[data-update] > *")!;
    assert.ok(!row.contains(buttons[0]) && buttons[0].closest("[data-update] > *")!.classList.contains("col-start-2"), phase);
    unmount();
  }
});

test("while an update builds, the status menu's Update row names its step with the run indicator and its time, not just 'Updating…' (#1043)", async () => {
  const { UpdateRow } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const since = new Date(Date.now() - 185_000).toISOString();
  const s = { phase: "updating", current: "abc", latest: "def5678", branch: "develop", running_agents: 0, error: null, why: null, step: "Building backend", step_since: since };
  const { div, unmount } = await render(h(UpdateRow, { s, live: true }));
  await flush();
  assert.equal(div.querySelector("[role=status]")!.textContent, "Building backend");
  assert.match(div.textContent!, /3m 5s/);
  assert.ok(div.querySelector(".motion-safe\\:animate-star"), "the run indicator's star turns");
  assert.doesNotMatch(div.textContent!, /Updating…/);
  // The tooltip keeps which commit and branch it builds.
  assert.equal(div.querySelector("[data-update]")!.getAttribute("title"), "Building def5678 from develop; loft restarts when done.");
  unmount();
  // The event stream is down: the step stays, with no ticking time and no turning star, which may be stale.
  let goOffline = () => {};
  function Row() {
    const [live, setLive] = useState(true);
    goOffline = () => setLive(false);
    return h(UpdateRow, { s, live });
  }
  const offline = await render(h(Row));
  await flush();
  assert.match(offline.div.textContent!, /3m 5s/);
  await act(async () => goOffline());
  assert.equal(offline.div.querySelector("[role=status]")!.textContent, "Building backend");
  assert.doesNotMatch(offline.div.textContent!, /\dm \d+s/);
  assert.equal(offline.div.querySelector(".motion-safe\\:animate-star"), null);
  offline.unmount();
  const state = async (over: object) => {
    const r = await render(h(UpdateRow, { s: { current: "abc", latest: "def5678", running_agents: 0, error: null, why: null, ...over }, live: true }));
    await flush();
    const text = r.div.querySelector("[data-update-label]")!.textContent;
    r.unmount();
    return text;
  };
  // A step without its start: the state, not a wrong time; an older server sends no step: the state as before.
  assert.equal(await state({ phase: "updating", step: "Building backend" }), "Updating…");
  assert.equal(await state({ phase: "updating" }), "Updating…");
  // A failed step names itself, state first; another error: "Failed" as before.
  assert.equal(await state({ phase: "error", error: "Building web failed: `pnpm run build` failed: error TS2304" }), "Failed building web");
  assert.equal(await state({ phase: "error", error: "`git fetch` failed: offline" }), "Failed");
});

test("in the status menu the Update row's state shows in full, wrapping, with the branch on its own line under it (#1025)", async () => {
  const { UpdateRow } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const since = new Date().toISOString();
  const cases = [
    [{ phase: "waiting", running_agents: 1 }, "Waiting for 1 agent"],
    [{ phase: "restart" }, "Restart to update"],
    [{ phase: "error", error: "cargo build failed" }, "Failed"],
    [{ phase: "restart", before_restart: { what: "runs", since }, running_agents: 3 }, "Waiting for 3 runs to finish before restarting"],
    [{ phase: "restart", before_restart: { what: "ci_runs", since }, ci_runs: 1 }, "Waiting for 1 CI run to finish before restarting"],
    [{ phase: "restart", before_restart: { what: "sweeping", since } }, "Sweeping workspaces before the restart"],
  ] as const;
  for (const [over, text] of cases) {
    const branch = "spec/1022-web-navigation-and-pages-redesign";
    const s = { current: "abc", latest: "def", running_agents: 0, error: null, why: null, branch, ...over };
    const { div, unmount } = await render(h(UpdateRow, { s, live: true }));
    await flush();
    // jsdom has no layout: the classes that do it. The menu is where the state is read, so it is never cut: it wraps
    // (the menu's bar sets nowrap), and a Delivery's long branch goes on its own line under it, cut there instead.
    const label = div.querySelector("[data-update-label], [role=status]")!;
    assert.equal(label.textContent, text);
    assert.ok(!label.classList.contains("truncate"), `${text}: not cut`);
    assert.ok(label.closest(".whitespace-normal")!.closest("[data-update]"), `${text}: wraps; only the state, so the timer and Restart stay whole`);
    assert.ok(label.parentElement!.classList.contains("min-w-0"), `${text}: its line wraps in its column`);
    const row = div.querySelector("[data-update]")!;
    assert.ok(row.classList.contains("grid-cols-[74px_1fr]"), `${text}: no third column for the branch`);
    assert.ok(row.getAttribute("title")!.length > 0, "the tooltip has it in full");
    const b = row.querySelector("[data-branch]")!;
    assert.equal(b.textContent, branch);
    for (const c of ["col-start-2", "truncate"]) assert.ok(b.classList.contains(c), `${text}: branch ${c}, on its own line`);
    unmount();
  }
});

test("Settings → Disk opens the run's live log from ?log=, on load and from a link while it's already open", async () => {
  const asked: unknown[] = [];
  api.workspaces = async () => sizes();
  api.cleanLog = async (sweep?: boolean) => (asked.push(sweep), sweepLog);
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { Link } = await vite.ssrLoadModule("/test/withRouter.ts");
  const props = { idleHours: 4, onIdleHours() {}, buildDays: 7, savedBuildDays: 7, onBuildDays() {}, cloneDays: 14, savedCloneDays: 14, onCloneDays() {}, transcriptDays: 14, savedTranscriptDays: 14, onTranscriptDays() {}, notesMb: 500, onNotesMb() {}, loftGb: 30, onLoftGb() {} };
  const heading = () => document.querySelector("[role=dialog] h3, dialog h3")?.textContent;
  const mount = async (at: string) => {
    const div = document.body.appendChild(document.createElement("div"));
    const root = createRoot(div);
    await act(async () => root.render(h(MemoryRouter as any, { initialEntries: [at] }, h(Link, { to: "/settings?log=sweep" }, "log"), h(DiskSettings, props))));
    await flush();
    return { div, unmount: () => act(() => root.unmount()) };
  };

  // Opened with it.
  let page = await mount("/settings?log=sweep");
  assert.ok(asked.includes(true), "asked for the sweep's log");
  assert.equal(heading(), "Sweep before update");
  page.unmount();

  // Already on Settings: the link opens it too.
  asked.length = 0;
  page = await mount("/settings");
  assert.equal(heading(), undefined);
  await act(async () => (page.div.querySelector("a[href='/settings?log=sweep']") as HTMLElement).click());
  await flush();
  assert.ok(asked.includes(true), "the link asked for the sweep's log");
  assert.equal(heading(), "Sweep before update");
  page.unmount();
});

test("an update from another branch waits for 'Update to <sha>' in the status menu; the click installs that commit (#1038)", async () => {
  const full = "def5678a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e";
  const s = { phase: "available", current: "abc1234", latest: "def5678", latest_sha: full, subject: "Add the Update click", running_agents: 0, error: null, why: null, branch: "develop" };
  const sent: string[] = [];
  let answer = later<{ ok: boolean }>();
  api.installUpdate = (sha: string) => (sent.push(sha), answer.promise);
  const { UpdateRow, settleUpdate } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const { Toaster } = await vite.ssrLoadModule("/src/components/FloatingBar.tsx");
  const { div, unmount } = await render(h("div", {}, h(UpdateRow, { s, live: true }), h(Toaster)));
  await flush();
  const bar = div.querySelector("[data-update]")!;
  assert.equal(bar.querySelector("[data-update-label]")!.textContent, "Available");
  assert.match(bar.getAttribute("title")!, /^def5678 from develop is available: Add the Update click\. It installs only when you click Update to def5678\./);
  const button = () => bar.querySelector("button")!;
  assert.equal(button().textContent, "Update to def5678");
  assert.equal(button().title, `${full}\nAdd the Update click`, "the full sha and the subject on the button's own title (#1052)");
  // Refused: the branch moved on. It says so in a toast, not in the row, and the button can be clicked again (#1052).
  await act(async () => void button().click());
  await act(async () => answer.reject(new Error("Not installed: develop moved on. Loft now offers 9abcdef.")));
  assert.equal(div.querySelector("[role=status]")!.textContent, "Not installed: develop moved on. Loft now offers 9abcdef.");
  assert.doesNotMatch(bar.textContent!, /moved on/);
  answer = later();
  await act(async () => void button().click());
  await act(async () => answer.resolve({ ok: true }));
  assert.deepEqual(sent, [full, full], "exactly the commit it showed");
  assert.equal(button().getAttribute("aria-busy"), "true", "busy until the status moves on");
  assert.equal(button().textContent, "Updating…");
  unmount();
  // The update started: its timer for one that never does would hold the test's process for 90 seconds.
  settleUpdate({ ...s, phase: "updating" });
});
