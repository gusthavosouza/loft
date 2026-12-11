// #1198: opening a step's panel in a group's LoftFlow pane scrolled every box around it, the Agents page's
// overflow-hidden grid too, and shifted the whole page. It may only scroll the pane's own scroll box, and only in the
// sheet (below xl). In jsdom against a fake API, the card in a hidden-overflow grid around a scrolling pane.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h } from "react";
import type { FlowStep, LoftFlowView } from "../src/lib/loftflow.ts";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "getComputedStyle", "requestAnimationFrame"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} unobserve() {} disconnect() {} } });
Object.defineProperty(dom.window.HTMLElement.prototype, "clientWidth", { get: () => 900 });
// Every scrollIntoView, and every scrollTop each element is given.
let intoView = 0;
const scrolled = new Map<Element, number>();
Object.assign(dom.window.HTMLElement.prototype, { scrollIntoView: () => void intoView++ });
Object.defineProperty(dom.window.Element.prototype, "scrollTop", {
  get() { return scrolled.get(this) ?? 0; },
  set(v: number) { scrolled.set(this, v); },
});
// Focus calls, with their options.
const focused: (FocusOptions | undefined)[] = [];
const focus = dom.window.HTMLElement.prototype.focus;
dom.window.HTMLElement.prototype.focus = function (o?: FocusOptions) { focused.push(o); focus.call(this, o); };
let wide = true;
const matchMedia = (q: string) => ({ get matches() { return q.includes("48rem") || (wide && q.includes("80rem")); }, media: q, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
Object.assign(dom.window, { matchMedia });
Object.assign(globalThis, { matchMedia });

const FLOW: FlowStep[] = [
  { kind: "design", roles: [{ role: "designer", label: "ui" }], on: false },
  { kind: "build", roles: [{ role: "dev" }], on: true },
  { kind: "check", roles: [{ role: "qa" }], on: true },
  { kind: "final_review", roles: [{ role: "code_reviewer" }], on: true },
];
const VIEW: LoftFlowView = {
  group: "Kiln", flow: { steps: FLOW }, default: false, lead: null, log: [], follows: ["api"], own: [],
  roles: ["dev", "qa", "designer", "code_reviewer"].map((role) => ({ role, label: role, agent: null })),
};
globalThis.fetch = (async (url: string) => new Response(JSON.stringify(url.includes("/projects/loftflow") ? VIEW : { items: [] }), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
before(async () => {
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
});
after(() => vite.close());

const settle = () => act(() => new Promise((r) => setTimeout(r, 50)));
const click = (el: Element) => act(async () => void el.dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true })));

/** The group's pane as the Agents page holds it: a scrolling box in an overflow-hidden grid. */
async function pane() {
  const { createRoot } = await import("react-dom/client");
  const { MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts");
  const { LoftFlowCard } = await vite.ssrLoadModule("/src/components/LoftFlowCard.tsx");
  const grid = document.body.appendChild(document.createElement("div"));
  grid.style.overflow = "hidden";
  const scroll = grid.appendChild(document.createElement("div"));
  scroll.style.overflowY = "auto";
  const root = createRoot(scroll);
  await act(async () => root.render(h(MemoryRouter, null, h(LoftFlowCard, { group: "Kiln" }))));
  await settle();
  // The QA node sits 600px down the pane, whose top is 60px down the page.
  scroll.getBoundingClientRect = () => ({ top: 60 }) as DOMRect;
  (scroll.querySelector('[data-pick="check:0:qa"]') as HTMLElement).getBoundingClientRect = () => ({ top: 660 }) as DOMRect;
  return { grid, scroll, unmount: () => act(() => (root.unmount(), (document.body.innerHTML = ""))) };
}

test("at xl a pick opens the side panel and scrolls nothing", async () => {
  (wide = true), (intoView = 0), scrolled.clear(), (focused.length = 0);
  const { unmount } = await pane();
  await click(document.querySelector('[data-pick="check:0:qa"]')!);
  assert.ok(focused.length > 0, "the panel's heading takes focus");
  assert.ok(focused.every((o) => o?.preventScroll), "without scrolling to it");
  assert.equal(intoView, 0);
  assert.equal(scrolled.size, 0, "no box scrolled");
  await unmount();
});

test("below xl the tapped node goes to the top of the pane's own scroll box, and nothing around it moves", async () => {
  (wide = false), (intoView = 0), scrolled.clear(), (focused.length = 0);
  const { grid, scroll, unmount } = await pane();
  await click(document.querySelector('[data-pick="check:0:qa"]')!);
  assert.equal(intoView, 0, "no scrollIntoView: it scrolls every box around");
  assert.equal(scroll.scrollTop, 600, "the pane brings the node to its top");
  assert.equal(scrolled.has(grid), false, "the grid around it stays");
  assert.equal(scrolled.has(document.documentElement), false, "the page stays");
  await unmount();
});
