// Loft Wrapped (#1287): the story's cards from the counts, and the page in jsdom with `api` stubbed: the period picker,
// Play, the halves that go back and on, the progress bars, Play again, and the empty card.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/wrapped", pretendToBeVisual: true });
// Reduced motion: the numbers show at once, so the cards can be read straight away.
Object.assign(dom.window, { matchMedia: (q: string) => ({ matches: q.includes("reduce"), addEventListener() {}, removeEventListener() {} }) });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} disconnect() {} } });
globalThis.fetch = (async () => new Response(JSON.stringify({ platform: "macos", features: [] }), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let api: any;
let lib: typeof import("../src/lib/wrapped.ts");
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ api } = await vite.ssrLoadModule("/src/lib/api.ts"));
  lib = (await vite.ssrLoadModule("/src/lib/wrapped.ts")) as typeof lib;
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
});
after(() => vite.close());

const W = {
  period: "2w" as const,
  from: "2026-12-07T15:00:00+00:00",
  to: "2026-12-21T15:00:00+00:00",
  runs: 412,
  runs_from: "2026-12-07T15:00:00+00:00",
  busiest_day: { date: "2026-12-15", runs: 58 },
  prs_opened: 64,
  prs_merged: 51,
  issues_done: 37,
  memories: 120,
  agents: 9,
  teams: 2,
  top_agent: { name: "Kiln Dev", count: 140 },
  top_project: { name: "kiln", count: 33 },
};
const EMPTY = { ...W, runs: 0, busiest_day: null, prs_opened: 0, prs_merged: 0, issues_done: 0, memories: 0, top_agent: null, top_project: null };

test("the cards play runs, the busiest day, PRs, issues, memories, the team, the top project, then the wrap", () => {
  const c = lib.cards(W);
  assert.deepEqual(c.map((x) => x.key), ["runs", "busiest", "prs", "issues", "memories", "team", "project", "summary"]);
  assert.deepEqual(c.map((x) => [x.value, x.line]).slice(0, 7), [
    [412, "agent runs"],
    [58, "runs on Tuesday, Dec 15"],
    [64, "pull requests tracked"],
    [37, "Loft issues done"],
    [120, "memories saved"],
    [9, "agents in 2 teams"],
    ["kiln", "your top project"],
  ]);
  assert.equal(c[2].sub, "51 merged.");
  assert.equal(c[5].sub, "Kiln Dev ran the most: 140 runs.");
  // Without a busiest day or a top project there are six; runs counted from later than the period say since when.
  const few = lib.cards({ ...W, busiest_day: null, top_project: null, runs_from: "2026-12-10T12:00:00+00:00" });
  assert.equal(few.length, 6);
  assert.match(few[0].sub!, /^Counted since Dec 1[01]\.$/);
  assert.deepEqual(lib.cards(EMPTY).map((x) => x.key), ["empty"]);
});

async function render(el: ReactNode) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, {}, el)));
  await act(async () => {});
  return { div, unmount: () => act(() => root.unmount()) };
}

const click = (el: Element | null | undefined) => act(async () => (el as HTMLElement).click());

test("Play runs the story: the right half goes on, the left half back, the bars follow, and the last card plays again", async () => {
  const asked: string[] = [];
  api.wrapped = async (p: string) => (asked.push(p), p === "month" ? { ...W, period: "month", runs: 1200 } : W);
  const { default: WrappedPage } = await vite.ssrLoadModule("/src/pages/Wrapped.tsx");
  const { div, unmount } = await render(h(WrappedPage));
  const q = (s: string) => div.querySelector(s);
  const play = [...div.querySelectorAll("button")].find((b) => b.textContent!.includes("Play"))!;
  assert.deepEqual([...div.querySelectorAll('[role=group][aria-label="Period"] button')].map((b) => b.textContent), ["Last 2 weeks", "This month", "This year"]);
  await click(play);
  const card = () => [q("[data-card]")!.getAttribute("data-card"), q("[data-value]")!.textContent, q("[data-line]")!.textContent];
  const bars = () => [...div.querySelectorAll("[data-bar]")].map((b) => ({ done: "■", now: "▶", next: "□" })[b.getAttribute("data-bar")!]).join("");
  assert.deepEqual(card(), ["runs", "412", "agent runs"]);
  assert.equal(bars(), "▶□□□□□□□");
  await click(q('[aria-label="Next card"]'));
  assert.deepEqual(card(), ["busiest", "58", "runs on Tuesday, Dec 15"]);
  assert.equal(bars(), "■▶□□□□□□");
  await click(q('[aria-label="Previous card"]'));
  assert.equal(card()[0], "runs");
  for (let i = 0; i < 7; i++) await click(q('[aria-label="Next card"]'));
  assert.equal(card()[0], "summary");
  assert.deepEqual([...q("[data-line]")!.querySelectorAll(".whitespace-nowrap")].map((p) => p.textContent), ["412 runs", "51 merged", "37 issues done"], "the wrap's line breaks only between its parts");
  assert.equal(q('[aria-label="Next card"]'), null, "nothing after the last card");
  await click([...div.querySelectorAll("button")].find((b) => b.textContent!.includes("Play again")));
  assert.equal(card()[0], "runs");
  await click(q('[aria-label="Close"]'));
  assert.equal(q("[data-wrapped-story]"), null);
  // Another period reads its own numbers.
  await click([...div.querySelectorAll("button")].find((b) => b.textContent === "This month"));
  await click(play);
  assert.deepEqual(asked, ["2w", "month"]);
  assert.equal(card()[1], "1,200");
  for (let i = 0; i < 7; i++) await click(q('[aria-label="Next card"]'));
  assert.equal(q("[data-line]")!.textContent, "1,200 runs · 51 merged · 37 issues done", "the wrap writes counts as the cards do");
  unmount();
});

test("a period with nothing in it plays one friendly card, not zeros", async () => {
  api.wrapped = async () => EMPTY;
  const { default: WrappedPage } = await vite.ssrLoadModule("/src/pages/Wrapped.tsx");
  const { div, unmount } = await render(h(WrappedPage));
  await click([...div.querySelectorAll("button")].find((b) => b.textContent!.includes("Play")));
  assert.equal(div.querySelector("[data-card]")!.getAttribute("data-card"), "empty");
  assert.equal(div.querySelector("[data-value]")!.textContent, "Quiet so far");
  assert.ok(!/\b0\b/.test(div.querySelector("[data-wrapped-story]")!.textContent!));
  unmount();
});

test("while the numbers load the page says so, and Play waits", async () => {
  api.wrapped = () => new Promise(() => {});
  const { default: WrappedPage } = await vite.ssrLoadModule("/src/pages/Wrapped.tsx");
  const { div, unmount } = await render(h(WrappedPage));
  assert.equal(div.querySelector("[data-counting]")!.textContent, "Counting…");
  assert.ok([...div.querySelectorAll("button")].find((b) => b.textContent!.includes("Play"))!.disabled);
  unmount();
});
