// Settings → Disk and Clean while they load (#901), in jsdom with `api` stubbed: skeleton bars at once, each part filling in
// as its own answer arrives, one status line on Clean instead of a spinner per row.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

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
const sizes = (agents = 2) => ({ agents: Array.from({ length: agents }, (_, n) => ({ id: `a${n}`, name: `Agent ${n}`, bytes: 1, busy: false, processes: 0, notes_bytes: 0 })), free_bytes: 50e9, low_disk_bytes: 10e9, notes_warn_bytes: 1e9, sccache: { installed: false, bytes: 0, limit_bytes: 0 } });
const row = (div: Element, label: string) => div.querySelector(`[data-disk-row="${label}"]`)!;

async function render(el: ReactNode) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, {}, el)));
  return { div, unmount: () => act(() => root.unmount()) };
}

test("Disk shows its rows with skeleton bars at once, fills each as its own answer arrives, and an error only where it failed", async () => {
  const [ws, log, devs] = [later<object>(), later<object>(), later<object>()];
  api.workspaces = () => ws.promise;
  api.cleanLog = () => log.promise;
  api.agentDevices = () => devs.promise;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { div, unmount } = await render(h(DiskSettings, { idleHours: 4, onIdleHours() {}, buildDays: 7, savedBuildDays: 7, onBuildDays() {}, cloneDays: 14, savedCloneDays: 14, onCloneDays() {}, notesMb: 500, onNotesMb() {} }));
  await flush();
  for (const label of ["Free space", "Last clean", "Simulators"]) assert.ok(row(div, label).querySelector(".skeleton"), `${label} waits with a skeleton bar`);
  assert.match(div.textContent!, /Measuring workspaces…/);

  // The devices answer first: only their row fills in.
  await act(async () => devs.resolve({ devices: [] }));
  assert.equal(row(div, "Simulators").querySelector(".skeleton"), null);
  assert.match(row(div, "Simulators").textContent!, /None/);
  assert.ok(row(div, "Free space").querySelector(".skeleton"));

  await act(async () => ws.resolve(sizes()));
  assert.match(row(div, "Free space").textContent!, /50 GB free/);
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
  assert.equal(div.querySelectorAll("input[type=number]").length, 4);
  unmount();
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
  const status = () => div.querySelector("h1 + [role=status]")!.textContent;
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
  const status = () => div.querySelector("h1 + [role=status]")!.textContent;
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
  assert.match(div.textContent!, /Workspace 21 GB/);
  const link = [...div.querySelectorAll("a")].find((a) => a.textContent === "Clean workspace")!;
  assert.equal(link.getAttribute("href"), "/settings/clean?agent=agent%201");
  unmount();
});

test("a refused Restart says why in a toast, not in the navbar (#1052, #1067)", async () => {
  api.update = async () => ({ phase: "restart", current: "abc", latest: null, running_agents: 0, error: null, why: null, branch: "develop" });
  api.restart = async () => {
    throw new Error("2 agents are running");
  };
  const { UpdateStatus } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const { Toaster } = await vite.ssrLoadModule("/src/components/FloatingBar.tsx");
  const { div, unmount } = await render(h("div", {}, h(UpdateStatus, { live: true }), h(Toaster)));
  await flush();
  const bar = div.firstElementChild!.firstElementChild!;
  const restart = [...bar.querySelectorAll("button")].find((b) => b.textContent === "Restart")!;
  await act(async () => void restart.click());
  assert.equal(div.querySelector("[role=status]")!.textContent, "Couldn't restart: 2 agents are running");
  assert.ok(!bar.contains(div.querySelector("[role=status]")), "the toast isn't in the bar");
  assert.doesNotMatch(bar.textContent!, /Couldn't restart/);
  assert.equal(bar.querySelector("[role=alert]"), null);
  unmount();
});

const sweepLog = { at: new Date().toISOString(), what: "Sweep before update", title: "Sweep before update…", running: true, ended_at: null, sweep: true, lines: [], skipped: [], freed_bytes: 0, removed: 0, failed: 0 };

test("while a restart sweeps, the navbar says so with the run indicator and links to the sweep's log; no Restart button", async () => {
  const since = new Date(Date.now() - 65_000).toISOString();
  api.update = async () => ({ phase: "restart", current: "abc", latest: null, running_agents: 0, error: null, why: null, before_restart: { what: "sweeping", since } });
  const { UpdateStatus } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const { div, unmount } = await render(h(UpdateStatus, { live: true }));
  await flush();
  assert.match(div.textContent!, /1m 5s/);
  assert.equal(div.querySelector("[role=status]")!.textContent, "Sweeping workspaces before the restart");
  assert.ok(div.querySelector(".motion-safe\\:animate-star"), "the run indicator's star turns");
  assert.equal(div.querySelector("a")!.getAttribute("href"), "/settings?log=sweep#workspaces");
  assert.equal([...div.querySelectorAll("button")].find((b) => b.textContent === "Restart"), undefined);
  unmount();
});

test("in a tight navbar the branch, then the label, is left out whole, never cut, and the button stays whole (#1052)", async () => {
  api.update = async () => ({ phase: "available", current: "abc", latest: "def5678", latest_sha: "def5678a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e", running_agents: 0, error: null, why: null, branch: "develop" });
  const { UpdateStatus } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const { div, unmount } = await render(h(UpdateStatus, { live: true }));
  await flush();
  const label = div.querySelector("[data-update-label]")!;
  const branch = div.querySelector("[data-branch]")!;
  assert.equal(branch.textContent, "· develop");
  // jsdom has no layout: the classes that do it. A one-line box that wraps and hides its other lines, with the dot
  // first, so the branch and then the label wrap out of sight whole; neither can shrink or be cut. Right-aligned, so
  // the dot stays beside the button once they're gone.
  const box = label.parentElement!;
  assert.ok(branch.parentElement === box, "label and branch share the wrapping box");
  for (const c of ["flex", "flex-wrap", "justify-end", "h-[1lh]", "overflow-hidden"]) assert.ok(box.classList.contains(c), c);
  assert.ok(box.firstElementChild!.querySelector(".rounded-full") && box.firstElementChild!.classList.contains("h-[1lh]"), "the dot keeps line one");
  assert.deepEqual([box.firstElementChild!.nextElementSibling, label.nextElementSibling], [label, branch], "the label, then the branch: the branch gives way first");
  for (const el of [label, branch]) for (const c of ["min-w-0", "truncate"]) assert.ok(!el.classList.contains(c), `${el.textContent}: no ${c}`);
  // The status is a grid whose only shrinking column is the box's, down to the dot: the button keeps its width, so it
  // never runs over the meter beside it.
  const root = div.firstElementChild!;
  for (const c of ["grid", "grid-cols-[minmax(0.375rem,max-content)]", "whitespace-nowrap"]) assert.ok(root.classList.contains(c), c);
  assert.ok(!root.classList.contains("min-w-0"), "the status can't shrink below the dot and the button");
  assert.equal(root.querySelector("button")!.textContent, "Update to def5678");
  unmount();
});

test("in a tight navbar a status keeps its full sentence in the tooltip; without a button its label stays, cut with an ellipsis (#1011, #1059)", async () => {
  const { UpdateStatus } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const since = new Date().toISOString();
  const cases = [
    [{ phase: "waiting", running_agents: 1 }, "update waiting for agents"],
    [{ phase: "restart" }, "restart to update"],
    [{ phase: "error", error: "cargo build failed" }, "update failed"],
    [{ phase: "restart", before_restart: { what: "runs", since }, running_agents: 3 }, "Waiting for 3 runs to finish before restarting"],
    [{ phase: "restart", before_restart: { what: "sweeping", since } }, "Sweeping workspaces before the restart"],
  ] as const;
  for (const [over, text] of cases) {
    api.update = async () => ({ current: "abc", latest: "def", running_agents: 0, error: null, why: null, branch: "develop", ...over });
    const { div, unmount } = await render(h(UpdateStatus, { live: true }));
    await flush();
    const label = div.querySelector("[data-update-label], [role=status]")!;
    assert.equal(label.textContent, text);
    const root = div.firstElementChild!;
    assert.ok(root.classList.contains("whitespace-nowrap"), `${text}: the status whitespace-nowrap`);
    assert.ok(root.getAttribute("title")!.length > 0, "the tooltip has it in full");
    if (label.getAttribute("role") === "status") {
      for (const c of ["min-w-0", "truncate"]) assert.ok(label.classList.contains(c), `${text}: ${c}`);
    } else if (over.phase === "restart") {
      // A button says the state: the label may leave whole, like the branch.
      const branch = div.querySelector("[data-branch]");
      assert.ok(branch?.parentElement === label.parentElement, `${text}: label and branch share the wrapping box`);
      assert.ok(!label.classList.contains("truncate"), `${text}: never cut`);
    } else {
      // No button: the label is the state, so it stays beside the dot, cut as the last resort (#1059).
      for (const c of ["min-w-0", "truncate"]) assert.ok(label.classList.contains(c), `${text}: ${c}`);
      assert.ok(label.previousElementSibling?.classList.contains("rounded-full"), `${text}: beside its dot`);
      assert.ok(div.querySelector("[data-branch]")?.parentElement === label.parentElement!.parentElement, `${text}: the branch still leaves whole`);
    }
    unmount();
  }
});

test("Settings → Disk opens the run's live log from ?log=, on load and from a link while it's already open", async () => {
  const asked: unknown[] = [];
  api.workspaces = async () => sizes();
  api.cleanLog = async (sweep?: boolean) => (asked.push(sweep), sweepLog);
  api.agentDevices = async () => ({ devices: [] });
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { Link } = await vite.ssrLoadModule("/test/withRouter.ts");
  const props = { idleHours: 4, onIdleHours() {}, buildDays: 7, savedBuildDays: 7, onBuildDays() {}, cloneDays: 14, savedCloneDays: 14, onCloneDays() {}, notesMb: 500, onNotesMb() {} };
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

test("an update from another branch waits for 'Update to <sha>' in the navbar; the click installs that commit (#1038)", async () => {
  const full = "def5678a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e";
  api.update = async () => ({ phase: "available", current: "abc1234", latest: "def5678", latest_sha: full, subject: "Add the Update click", running_agents: 0, error: null, why: null, branch: "develop" });
  const sent: string[] = [];
  let answer = later<{ ok: boolean }>();
  api.installUpdate = (sha: string) => (sent.push(sha), answer.promise);
  const { UpdateStatus } = await vite.ssrLoadModule("/src/components/UpdateStatus.tsx");
  const { Toaster } = await vite.ssrLoadModule("/src/components/FloatingBar.tsx");
  const { div, unmount } = await render(h("div", {}, h(UpdateStatus, { live: true }), h(Toaster)));
  await flush();
  const bar = div.querySelector("[title]")!;
  assert.equal(bar.querySelector("[data-update-label]")!.textContent, "update available");
  assert.match(bar.getAttribute("title")!, /^def5678 from develop is available: Add the Update click\. It installs only when you click Update to def5678\./);
  const button = () => bar.querySelector("button")!;
  assert.equal(button().textContent, "Update to def5678");
  assert.equal(button().title, `${full}\nAdd the Update click`, "the full sha and the subject on the button's own title (#1052)");
  // Refused: the branch moved on. It says so in a toast, not in the bar, and the button can be clicked again (#1052).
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
});
