// The Live view in jsdom (#982, #983): one team with a card in each state, kept live, and the Settings switch that offers it.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "CustomEvent", "localStorage", "getComputedStyle", "requestAnimationFrame", "cancelAnimationFrame"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
const matchMedia = (query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
Object.assign(dom.window, { matchMedia });
Object.assign(globalThis, { matchMedia, EventSource: class { onopen: (() => void) | null = null; constructor() { setTimeout(() => this.onopen?.(), 0); } addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class {
  cb: () => void;
  constructor(cb: () => void) { this.cb = cb; }
  observe(el: Element) { observed.push([el, this.cb]); }
  unobserve() {}
  disconnect() { observed = observed.filter(([, cb]) => cb !== this.cb); }
} });
// What each ResizeObserver watches, so a test can resize one element and see who redraws.
let observed: [Element, () => void][] = [];
const resized = (el: Element) => observed.filter(([e]) => e === el).forEach(([, cb]) => cb());

const at = new Date(Date.now() - 12 * 60_000).toISOString();
const asked = new Date(Date.now() - 5 * 60_000).toISOString();
const agent = (id: string, over: object = {}) => ({ id, name: id, project: "loft", group: "loft", role: "dev", avatar: { svg: "<svg/>" }, status: "idle", status_text: "", last_run_at: at, interval_minutes: 0, ...over });
const AGENTS = [
  agent("Lead", { role: "lead", status_text: "Planning" }),
  agent("Idler", { status_text: "Done for now" }),
  agent("Asker", { status: "waiting", status_text: "Needs Bash permission" }),
  agent("Builder", { running: true, status: "running", status_text: "Building #982" }),
  agent("Waiter", { running: true, status: "running", waiting_on: ["CI"], status_text: "Waiting on CI" }),
  agent("Failer", { status: "error", status_text: "Last run failed" }),
  agent("Submitter", { status_text: "Submitted #979" }),
  agent("Outsider", { group: "acme" }),
];
const stepAt = new Date(Date.now() - 3 * 60_000).toISOString();
const ciAt = new Date(Date.now() - 8 * 60_000).toISOString();
// Live work: Builder's run is on #977's Build step; Submitter waits on #979's CI. Only the first test sends it.
const LIVE_WORK = {
  deliveries: [{ steps: [{ agent_id: "Builder", agent_name: "Builder", ticket: 977, title: "Quiet fold", what: null, step: "Build", since: stepAt }], waiting: [{ agent_id: "Submitter", agent_name: "Submitter", ticket: 979, title: "Export agent", on: "ci", since: ciAt }] }],
  outside: [],
  idle: [],
};
let liveWork: object | null = null;
const nyItem = (id: string) => ({ id, type: "permission", urgency: 3, agent: { id: "Asker", name: "Asker" }, task_id: null, title: `Asker asks (${id})`, reason: "", text: "", created_at: asked, age_seconds: 0, links: [], actions: [], project: null, seen: true });
let showLiveView = false;
let showSimulator = false;
let settingsFail = false;
let settingsReads = 0;
// GET /api/system: null is a Mac with no reading yet. `systemReads` counts the readings the page has read.
let system: object | null = null;
let systemReads = 0;
globalThis.fetch = (async (url: string) => {
  if (url.includes("/api/agents")) return new Response(JSON.stringify(AGENTS));
  if (url.includes("/api/permissions")) return new Response(JSON.stringify([{ id: "p1", agent_id: "Asker", source: "prompt", tool_name: "Bash", input: {}, reason: "", rule: "", status: "pending", created_at: asked }]));
  if (url.includes("/api/settings") && settingsFail) throw new Error("offline");
  if (url.includes("/api/settings") && ++settingsReads) return new Response(JSON.stringify({ settings: { show_live_view: showLiveView, show_simulator: showSimulator } }));
  if (url.includes("/api/system") && system) return { ok: true, json: async () => (systemReads++, system) } as unknown as Response;
  if (url.includes("/api/info")) return new Response(JSON.stringify({ platform: "macos", features: ["simulator"] }));
  if (url.includes("/api/deliveries/live") && liveWork) return new Response(JSON.stringify(liveWork));
  if (url.includes("/api/needs-you/seen")) return new Response("{}");
  if (url.includes("/api/needs-you")) return new Response(JSON.stringify({ version: 1, count: 2, urgent: 2, new: 0, new_urgent: 0, generated_at: asked, items: [nyItem("permission:p0"), nyItem("permission:p1")] }));
  return new Promise(() => {});
}) as typeof fetch;

let vite: ViteDevServer;
let mod: (path: string) => Promise<Record<string, any>>;
before(async () => {
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  mod = (p) => vite.ssrLoadModule(p);
});
after(() => { vite.close(); dom.window.close(); });

const settle = () => act(() => new Promise((r) => setTimeout(r, 100)));
async function render(node: (MemoryRouter: any) => ReactNode) {
  const { createRoot } = await import("react-dom/client");
  const { MemoryRouter } = await mod("/test/withRouter.ts");
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  act(() => root.render(node(MemoryRouter)));
  await settle();
  return { div, done: () => { act(() => root.unmount()); div.remove(); } };
}

test("one team: the Lead as the hub and a card in each state, in order, Idle dimmed, each opening its chat or Needs you item", async () => {
  localStorage.clear();
  liveWork = LIVE_WORK;
  const { default: LiveViewPage } = await mod("/src/pages/LiveView.tsx");
  const { div, done } = await render((R) => h(R, null, h(LiveViewPage)));
  try {
    const hub = div.querySelector('a[aria-label^="Lead, Lead"]')!;
    assert.ok(hub, "the Lead is the hub");
    assert.equal(hub.getAttribute("href"), "/agents/Lead");
    // From sm up the hub is a column: its text takes the card's width, so a long Lead name truncates and the status
    // line clamps inside the card instead of sizing the block to its text (min-w-0 does nothing on a column's cross axis).
    assert.match(hub.querySelector(".eyebrow")!.parentElement!.className, /(^| )sm:w-full( |$)/);
    const cards = [...div.querySelectorAll("li a")];
    assert.deepEqual(cards.map((c) => c.getAttribute("data-state")), ["needs_you", "error", "working", "waiting", "waiting", "idle"]);
    assert.deepEqual(cards.map((c) => c.getAttribute("href")), ["/needs-you?item=permission%3Ap1", "/agents/Failer", "/agents/Builder", "/agents/Submitter", "/agents/Waiter", "/agents/Idler"]);
    assert.match(cards[0].textContent!, /Needs you.*5m.*Needs Bash permission/, "since the ask, not the run");
    assert.match(cards[1].textContent!, /Error.*Last run failed/);
    assert.doesNotMatch(cards[1].textContent!, /\d+m/, "when the run failed isn't known");
    assert.match(cards[2].textContent!, /Working.*3m.*#977 Quiet fold · Build/, "its Delivery step, since that step");
    assert.match(cards[3].textContent!, /Waiting.*8m.*#979 Export agent · Waiting for CI/);
    // The step keeps its place and the title is what gets cut: they are two spans, the title's truncating, the step's not.
    const [title, stepSpan] = [...cards[2].querySelectorAll("div > span")].slice(-2);
    assert.deepEqual([title.textContent, title.className, stepSpan.textContent, stepSpan.className], ["#977 Quiet fold", "min-w-0 truncate", " · Build", "shrink-0 whitespace-pre"]);
    assert.match(cards[4].textContent!, /Waiting/);
    assert.doesNotMatch(cards[5].textContent!, /\d+m/, "an Idle card has no since: when its run ended isn't known");
    assert.ok(cards[5].className.includes("opacity-50") && !cards[0].className.includes("opacity-50"), "only Idle is dimmed");
    assert.ok(!div.textContent!.includes("Outsider"), "only the picked team");

    // Live: an agent starting a run moves up without a reload.
    const { agentsList } = await mod("/src/hooks/lists.ts");
    act(() => agentsList.set((as: any[]) => as.map((a) => (a.id === "Idler" ? { ...a, running: true, status: "running", status_text: "Picked up #983" } : a))));
    await settle();
    const now = [...div.querySelectorAll("li a")];
    assert.deepEqual(now.map((c) => c.getAttribute("href")), ["/needs-you?item=permission%3Ap1", "/agents/Failer", "/agents/Builder", "/agents/Idler", "/agents/Submitter", "/agents/Waiter"]);
    assert.match(now[3].textContent!, /Working.*Picked up #983/);

    // Chips: only Needs you and Error carry a status colour, each with its word; Waiting is neutral with a hollow dot.
    assert.match(cards[0].querySelector(".chip")!.className, /text-warn/);
    assert.match(cards[1].querySelector(".chip")!.className, /text-bad/);
    assert.match(cards[1].className, /border-bad\/35/);
    assert.doesNotMatch(cards[3].querySelector(".chip")!.className, /text-(warn|info|bad|good)/);

    // The switcher: a menu of the teams with their agent counts and a check on the current one.
    const button = div.querySelector('button[aria-label^="Team:"]') as HTMLElement;
    assert.equal(button.getAttribute("aria-label"), "Team: loft");
    act(() => button.click());
    const items = [...div.querySelectorAll('[role="menuitemradio"]')] as HTMLElement[];
    assert.deepEqual(items.map((i) => [i.textContent, i.getAttribute("aria-checked")]), [["acme1", "false"], ["loft7", "true"]]);
    act(() => items[0].click());
    assert.equal(div.querySelector('[role="menu"]'), null, "the menu closes on a pick");
    assert.match(div.querySelector('section[aria-label="Team"]')!.textContent!, /acme.*No Lead · 1 agent/);
    assert.equal(localStorage.getItem("loft:live-view-team"), "acme");

    // On a phone the grid's one column is minmax(0,1fr), not sized to its content: a long team, Lead or status line
    // then truncates inside the hub and the cards instead of scrolling the page sideways (jsdom has no layout).
    const grid = div.querySelector('section[aria-label="Team"]')!.parentElement!;
    assert.match(grid.className, /(^| )grid-cols-\[minmax\(0,1fr\)\]( |$)/);
    assert.match(div.querySelector('section[aria-label="Team"] .eyebrow')!.parentElement!.className, /(^| )sm:w-full( |$)/, "the no-Lead hub's name too");
  } finally {
    done();
    liveWork = null;
  }
});

test("lines from the hub: one to each Working and Needs you card in its colour, none to Waiting or Idle, redrawn live, hidden from screen readers and phones", async () => {
  localStorage.clear();
  liveWork = LIVE_WORK;
  // jsdom has no layout: the hub is 260 wide with its sticker 32–120 down, and each card is 52 tall, 60 apart, from x 500.
  const proto = dom.window.Element.prototype;
  const real = proto.getBoundingClientRect;
  let tall = false;
  const rect = (left: number, top: number, width: number, height: number) => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON() {} }) as DOMRect;
  proto.getBoundingClientRect = function (this: Element) {
    if (this.hasAttribute("data-hub")) return rect(0, 0, 260, 240);
    if (this.parentElement?.hasAttribute("data-hub") && this === this.parentElement.firstElementChild) return rect(86, 32, 88, 88);
    const li = this.closest("li");
    // A card with a second line (`tall`) is 18 taller and pushes the ones under it down.
    if (li && this.hasAttribute("data-state")) {
      const i = [...li.parentElement!.children].indexOf(li);
      return rect(500, i * 60 + (tall && i > 0 ? 18 : 0), 600, tall && i === 0 ? 70 : 52);
    }
    return rect(0, 0, 0, 0);
  };
  const { agentsList } = await mod("/src/hooks/lists.ts");
  agentsList.set(() => AGENTS); // the first test started Idler's run
  const { default: LiveViewPage } = await mod("/src/pages/LiveView.tsx");
  const { div, done } = await render((R) => h(R, null, h(LiveViewPage)));
  try {
    const svg = div.querySelector("ul")!.parentElement!.querySelector(":scope > svg")!;
    assert.equal(svg.getAttribute("aria-hidden"), "true", "decoration: screen readers skip it");
    assert.match(svg.getAttribute("class")!, /(^| )max-sm:hidden( |$)/, "no lines below 640px");
    assert.match(svg.getAttribute("class")!, /(^| )-z-10( |$)/, "under the hub and the cards");
    const lines = () => [...svg.querySelectorAll("path")].map((p) => [p.getAttribute("data-tone"), p.getAttribute("class"), p.getAttribute("d")]);
    // Cards: Needs you, Error, Working, Waiting, Waiting, Idle. From the hub's right edge, level with its sticker, to each card's left edge.
    assert.deepEqual(lines(), [
      ["warn", "stroke-warn", "M260 76 C392 76 368 26 500 26"],
      ["bad", "stroke-bad", "M260 76 C392 76 368 86 500 86"],
      ["line", "stroke-line-strong", "M260 76 C392 76 368 146 500 146"],
    ]);

    // Live: Idler starts a run and moves up to the Working cards; Asker gets its answer and goes Idle.
    act(() => agentsList.set((as: any[]) => as.map((a) => (a.id === "Idler" ? { ...a, running: true, status: "running" } : a.id === "Asker" ? { ...a, status: "idle" } : a))));
    await settle();
    assert.deepEqual([...div.querySelectorAll("li a")].map((c) => c.getAttribute("data-state")), ["error", "working", "working", "waiting", "waiting", "idle"]);
    assert.deepEqual(lines(), [
      ["bad", "stroke-bad", "M260 76 C392 76 368 26 500 26"],
      ["line", "stroke-line-strong", "M260 76 C392 76 368 86 500 86"],
      ["line", "stroke-line-strong", "M260 76 C392 76 368 146 500 146"],
    ]);

    // The first card gains a second line, same state and order: in a short team the grid keeps the hub's height and
    // doesn't resize, so it's the card's own resize that redraws the lines onto the cards' new middles.
    tall = true;
    act(() => resized(div.querySelector("li")!));
    assert.deepEqual(lines(), [
      ["bad", "stroke-bad", "M260 76 C392 76 368 35 500 35"],
      ["line", "stroke-line-strong", "M260 76 C392 76 368 104 500 104"],
      ["line", "stroke-line-strong", "M260 76 C392 76 368 164 500 164"],
    ]);
  } finally {
    tall = false;
    proto.getBoundingClientRect = real;
    done();
    liveWork = null;
  }
});

test("a Needs you card's link opens Needs you on its item: scrolled to and ringed", async () => {
  const { default: NeedsYouPage } = await mod("/src/pages/NeedsYou.tsx");
  const { div, done } = await render((R) => h(R, { initialEntries: ["/needs-you?item=permission%3Ap1"] }, h(NeedsYouPage)));
  try {
    const items = [...div.querySelectorAll("li[data-needs-you]")];
    assert.deepEqual(items.map((i) => i.getAttribute("data-picked")), [null, "true"]);
    assert.match(items[1].className, /ring-fg-3/);
    assert.doesNotMatch(items[1].className, /opacity-60/, "picked, a seen item isn't faded");
  } finally {
    done();
  }
});

for (const on of [false, true]) {
  test(`with the setting ${on ? "on" : "off"}, the navbar ${on ? "shows" : "has no"} Live view and /live ${on ? "opens it" : "isn't offered"}`, async () => {
    showLiveView = on;
    const { default: App } = await mod("/src/App.tsx");
    const { div, done } = await render((R) => h(R, { initialEntries: ["/live"] }, h(App)));
    try {
      assert.equal(!!div.querySelector('header a[aria-label="Live view"]'), on);
      // The only two-word tab: it never wraps to "Live / view" when the bar is tight (jsdom has no layout).
      if (on) assert.match(div.querySelector('header a[aria-label="Live view"]')!.className, /(^| )whitespace-nowrap( |$)/);
      // Its page open, the tab is one the nav's sliding pill finds, as every other tab is.
      if (on) assert.ok(div.querySelector('header a[aria-label="Live view"]')!.hasAttribute("data-tab"));
      assert.equal(!!div.querySelector("main h1")?.textContent?.includes("Live view"), on);
      if (!on) assert.ok(!div.querySelector("main h1")?.textContent?.includes("Live view") && div.querySelector('[aria-label="Live work"]'), "/live goes Home");
    } finally {
      done();
    }
  });
}

test("/live with the settings unreadable goes Home instead of a blank page; Home and the navbar read them once", async () => {
  settingsFail = true;
  const { default: App } = await mod("/src/App.tsx");
  const first = await render((R) => h(R, { initialEntries: ["/live"] }, h(App)));
  try {
    assert.ok(first.div.querySelector('[aria-label="Live work"]'), "Home, not an empty page");
    assert.equal(first.div.querySelector('header a[aria-label="Live view"]'), null, "and no tab");
  } finally {
    first.done();
    settingsFail = false;
  }
  showLiveView = true;
  const before = settingsReads;
  const home = await render((R) => h(R, { initialEntries: ["/"] }, h(App)));
  try {
    assert.equal(home.div.querySelector('section[aria-label="Live work"] a[href="/live"]')?.textContent, "Open live view");
    assert.equal(settingsReads - before, 1, "one settings request for the navbar's two switches and Home's link");
  } finally {
    home.done();
    showLiveView = false;
  }
});

test("with Live view and Simulator both on, the tab labels hide below lg and the bar tightens below 27rem, so six tabs fit a tablet's and a phone's bar", async () => {
  const labels = async (sim: boolean) => {
    showLiveView = true;
    showSimulator = sim;
    const { default: App } = await mod("/src/App.tsx");
    const { div, done } = await render((R) => h(R, { initialEntries: ["/live"] }, h(App)));
    try {
      const tabs = [...div.querySelectorAll("header nav a[data-tab]")];
      // And the bar tightens at 27rem instead of 24rem, so six icons fit a 390 px phone with a permission pending.
      const tight = (c: string) => [...c.matchAll(/max-\[(\d+)rem\]:px-1(\.5)?( |$)/g)].map((m) => m[1]).join(",");
      return [tabs.map((t) => t.getAttribute("aria-label")), [...new Set(tabs.map((t) => t.querySelector("span:last-child")!.className))], [...new Set(tabs.map((t) => tight(t.className)))], div.querySelector("header nav")!.className.match(/max-\[(\d+)rem\]:gap-0/)?.[1]];
    } finally {
      done();
      showSimulator = false;
    }
  };
  assert.deepEqual(await labels(true), [["Projects", "Agents", "Issues", "Saved", "Live view", "Simulator"], ["max-lg:hidden"], ["27,24"], "27"]);
  assert.deepEqual(await labels(false), [["Projects", "Agents", "Issues", "Saved", "Live view"], ["max-md:hidden"], ["24"], "24"], "five tabs keep main's breakpoints");
});

test("with five or six tabs the clock makes way below 1440 px, and with six RAM and temperature too, so 'Update to <sha>' fits a 1280 bar (#1011, #1052)", async () => {
  const clock = async (sim: boolean, reading: object | null) => {
    showLiveView = true;
    showSimulator = sim;
    system = reading;
    const { default: App } = await mod("/src/App.tsx");
    systemReads = 0;
    const { div, done } = await render((R) => h(R, { initialEntries: ["/live"] }, h(App)));
    try {
      const findTime = () => [...div.querySelectorAll("header span.tabular-nums")].find((e) => /\d:\d\d:\d\d/.test(e.textContent!));
      // Until the bar shows its clock and has read the reading, if there is one; then one more turn for it to render.
      for (let i = 0; i < 400 && !(findTime() && (!reading || systemReads)); i++) await act(() => new Promise((r) => setTimeout(r, 5)));
      await act(() => new Promise((r) => setTimeout(r, 0)));
      const time = findTime()!;
      const group = time.closest("header")!.querySelector(".max-xl\\:hidden")!;
      const temp = [...group.children].find((e) => /RAM/.test(e.textContent!));
      return [div.querySelectorAll("header nav a[data-tab]").length, time.parentElement!.className, temp?.classList.contains("max-[90rem]:hidden") ?? null, [...group.children].filter((e) => !e.textContent).length];
    } finally {
      done();
      showSimulator = false;
      showLiveView = false;
      system = null;
    }
  };
  const reading = { cpu_temp_c: 61, level: "nominal", mem_used_bytes: 8 * 2 ** 30, mem_total_bytes: 16 * 2 ** 30, mem_level: "nominal", sampled_at: null };
  assert.deepEqual(await clock(true, reading), [6, "max-[90rem]:hidden", true, 0]);
  assert.deepEqual(await clock(false, reading), [5, "max-[90rem]:hidden", false, 0], "five tabs keep RAM and temperature");
  // No reading: no empty box beside the meters to take a 16 px gap (#1067).
  assert.deepEqual(await clock(true, null), [6, "max-[90rem]:hidden", null, 0]);
  assert.deepEqual(await clock(true, { ...reading, cpu_temp_c: null, mem_used_bytes: null, level: null, mem_level: null }), [6, "max-[90rem]:hidden", null, 0], "a reading with neither");
});

test("the Settings switch shows and hides Home's Open live view link as it saves", async () => {
  const { SETTINGS_SAVED } = await mod("/src/pages/Settings.tsx");
  const { useNavSetting } = await mod("/src/hooks/useNavSetting.ts");
  const { LiveWork } = await mod("/src/pages/home/LiveWork.tsx");
  showLiveView = false;
  function Probe() {
    return h("span", { id: "probe" }, useNavSetting("show_live_view") ? "on" : "off");
  }
  const { div, done } = await render((R) => h(R, null, h(Probe), h(LiveWork)));
  try {
    assert.equal(div.querySelector("#probe")!.textContent, "off");
    assert.equal(div.querySelector('a[href="/live"]'), null, "no Open live view while it's off");
    act(() => window.dispatchEvent(new CustomEvent(SETTINGS_SAVED, { detail: { show_live_view: true } })));
    assert.equal(div.querySelector("#probe")!.textContent, "on");
    assert.equal(div.querySelector('a[href="/live"]')!.textContent, "Open live view");
  } finally {
    done();
  }
});
