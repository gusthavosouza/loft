// The Live view in jsdom (#982, #983, #1026): one team with a card in each state, kept live, and how it opens from Agents.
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
const agent = (id: string, over: object = {}) => ({ id, name: id, project: "loft", group: "loft", role: "dev", avatar: { svg: "<svg/>" }, status: "idle", status_text: "", last_run_at: at, interval_minutes: 0, total_cost_usd: 0, quiet_hours: [], ...over });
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
  deliveries: [{ steps: [{ agent_id: "Builder", agent_name: "Builder", ticket: 977, title: "Quiet fold", what: null, step: "Build", since: stepAt }], waiting: [{ agent_id: "Submitter", agent_name: "Submitter", ticket: 979, title: "Export agent", on: "ci", step: "QA + Security + Designer + Code Review", since: ciAt }] }],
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
    assert.match(cards[3].textContent!, /Waiting.*8m.*#979 Export agent · QA \+ Security \+ Designer \+ Code Review\u00a0· waiting for CI/);
    // A long step never pushes the ticket out (#1047): on a phone the step goes on its own line and wraps, without the
    // dot; from sm up the title is cut first but keeps its number (the step leaves it 6ch), then the step, whole in its
    // tooltip.
    const [title, stepSpan] = [...cards[3].querySelectorAll("div > span")].slice(-2);
    assert.match(title.parentElement!.className, /(^| )max-sm:flex-col( |$)/);
    assert.deepEqual([title.textContent, title.className], ["#979 Export agent", "truncate sm:min-w-[6ch]"]);
    assert.deepEqual([stepSpan.textContent, stepSpan.className, stepSpan.getAttribute("title")], [" · QA + Security + Designer + Code Review\u00a0· waiting for CI", "sm:max-w-[calc(100%-6ch)] sm:shrink-0 sm:truncate", "QA + Security + Designer + Code Review · waiting for CI"]);
    assert.equal(stepSpan.querySelector("span")!.className, "whitespace-pre max-sm:hidden", "the dot only on one line");
    // and a wrapping step keeps its dots on the word before them, so no phone line starts with "·" (#1047 QA)
    assert.doesNotMatch(stepSpan.textContent!.slice(3), / ·/);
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

// #1026: Live view has no tab or setting. A saved "Show Live view" either way is ignored; /live opens it with the Agents tab lit.
for (const saved of [false, true]) {
  test(`with "Show Live view" saved ${saved ? "on" : "off"} from before, /live opens Live view under a lit Agents tab, with no Live view tab and a back link`, async () => {
    showLiveView = saved;
    const { default: App } = await mod("/src/App.tsx");
    const { div, done } = await render((R) => h(R, { initialEntries: ["/live"] }, h(App)));
    try {
      assert.equal(div.querySelector('header a[aria-label="Live view"]'), null, "no Live view tab");
      assert.ok(div.querySelector("main h1")?.textContent?.includes("Live view"));
      const agents = div.querySelector('header nav a[aria-label="Agents"]')!;
      assert.equal(agents.getAttribute("aria-current"), "page", "the Agents tab is lit");
      assert.ok(agents.hasAttribute("data-tab"), "and the nav's sliding pill finds it");
      const back = div.querySelector('main a[href="/agents"]')!;
      assert.match(back.textContent!, /Agents/);
    } finally {
      done();
      showLiveView = false;
    }
  });
}

test("/live opens Live view even with the settings unreadable, and Home's Open live view always shows", async () => {
  settingsFail = true;
  const { default: App } = await mod("/src/App.tsx");
  const live = await render((R) => h(R, { initialEntries: ["/live"] }, h(App)));
  try {
    assert.ok(live.div.querySelector("main h1")?.textContent?.includes("Live view"));
  } finally {
    live.done();
  }
  const home = await render((R) => h(R, { initialEntries: ["/"] }, h(App)));
  try {
    assert.equal(home.div.querySelector('section[aria-label="Live work"] a[href="/live"]')?.textContent, "Open live view");
  } finally {
    home.done();
    settingsFail = false;
  }
});

test("the tab labels hide below lg and the bar tightens below 24rem, with or without the Simulator tab", async () => {
  const tabs = async (sim: boolean) => {
    showSimulator = sim;
    const { default: App } = await mod("/src/App.tsx");
    const { div, done } = await render((R) => h(R, { initialEntries: ["/"] }, h(App)));
    try {
      const ts = [...div.querySelectorAll("header nav a[data-tab]")];
      return [ts.map((t) => t.getAttribute("aria-label")), [...new Set(ts.map((t) => t.querySelector("span:last-child")!.className))], div.querySelector("header nav")!.className.match(/max-\[(\d+)rem\]:gap-0/)?.[1]];
    } finally {
      done();
      showSimulator = false;
    }
  };
  assert.deepEqual(await tabs(true), [["Home", "Projects", "Agents", "Issues", "Saved", "Simulator"], ["max-lg:hidden"], "24"]);
  assert.deepEqual(await tabs(false), [["Home", "Projects", "Agents", "Issues", "Saved"], ["max-lg:hidden"], "24"]);
});

test("the Agents header: its title, the total and working counts and the Live view link; on a phone the same line sits under the chat header", async () => {
  const { default: App } = await mod("/src/App.tsx");
  const { div, done } = await render((R) => h(R, { initialEntries: ["/agents"] }, h(App)));
  try {
    const aside = div.querySelector("main aside")!;
    assert.equal(aside.querySelector("h1")!.textContent, "Agents");
    assert.ok(aside.querySelector('button[aria-label="New agent"]'), "New agent stays");
    // 8 agents, some running (an earlier test starts one more): the working count is in the accent.
    const working = aside.textContent!.match(/8 total · (\d) working/)![1];
    assert.ok(+working > 0);
    assert.equal([...aside.querySelectorAll("span")].find((s) => s.textContent === `${working} working`)!.className, "text-accent");
    const link = aside.querySelector('a[href="/live"]')!;
    assert.equal(link.textContent!.trim(), "Live view");
    assert.ok(link.querySelector("svg"), "with the Live view icon");
    assert.match(link.parentElement!.className, /flex-wrap/, "it drops under the counts when the column is narrow");
    assert.equal(div.querySelector('header nav a[aria-label="Agents"]')!.getAttribute("aria-current"), "page");

    const phone = div.querySelector('[data-testid="phone-agent-counts"]')!;
    assert.ok(phone, "the phone's line");
    assert.match(phone.className, /(^| )md:hidden( |$)/, "only below 768 px");
    assert.ok(!phone.closest("aside"), "outside the roster a phone hides");
    assert.equal(phone.previousElementSibling?.querySelector('[data-testid="chat-header-actions"]') !== null, true, "right under the chat header");
    assert.match(phone.querySelector('a[href="/live"]')!.className, /hit-44/, "with a 44px hit area");
    assert.match(phone.textContent!, new RegExp(`8 total · ${working} working`));
  } finally {
    done();
  }
});

test("nobody working: the count isn't drawn in the accent", async () => {
  const { AgentCounts } = await mod("/src/pages/agents/AgentCounts.tsx");
  const { div, done } = await render((R) => h(R, null, h(AgentCounts, { total: 0, working: 0 })));
  try {
    assert.equal(div.textContent!.replace(/\s+/g, " ").trim(), "0 total · 0 working Live view");
    assert.equal([...div.querySelectorAll("span")].find((s) => s.textContent === "0 working")!.className, "");
  } finally {
    done();
  }
});
