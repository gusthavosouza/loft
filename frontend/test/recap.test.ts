// Loft Recap (#1291, v0 #1287): the story's cards from the counts, and the page in jsdom with `api` stubbed: the period
// picker, Play, the halves that go back and on, the progress bars, Play again, the empty card, holding a card, reduced
// motion, card timing, the fixed layout, focus, Save video's dialog, and GitHub's cards (#1295).
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/recap", pretendToBeVisual: true });
// Reduced motion by default: the numbers show at once, so the cards can be read straight away. A test turns it off.
let reduce = true;
Object.assign(dom.window, { matchMedia: (q: string) => ({ matches: q.includes("reduce") && reduce, addEventListener() {}, removeEventListener() {} }) });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia", "requestAnimationFrame", "cancelAnimationFrame"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} disconnect() {} } });
globalThis.fetch = (async () => new Response(JSON.stringify({ platform: "macos", features: [] }), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let api: any;
let lib: typeof import("../src/lib/recap.ts");
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ api } = await vite.ssrLoadModule("/src/lib/api.ts"));
  lib = (await vite.ssrLoadModule("/src/lib/recap.ts")) as typeof lib;
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
  api.recapProjects = async () => [];
});
after(() => vite.close());

/** Made-up stickers, told apart by their colour; the second is the Lead's. */
const face = (i: number) => ({ svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="40" fill="#${String(i).padStart(6, "0")}"/></svg>`, lead: i === 1 });
const team = (n: number) => Array.from({ length: n }, (_, i) => face(i));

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
  top_agent: { name: "Kiln Dev", count: 140, sticker: face(0) },
  stickers: team(9),
  top_project: { name: "kiln", count: 33 },
  github: null,
};
/** The user's work on GitHub (#1295): a private repo's PRs under the name the user picked for it, "Side gig". */
const G = { commits: 1204, prs_opened: 80, prs_merged: 66, reviews: 23, top_repos: [{ name: "kiln", count: 40 }, { name: "Side gig", count: 20 }, { name: "notes", count: 6 }] };
const EMPTY = { ...W, runs: 0, busiest_day: null, prs_opened: 0, prs_merged: 0, issues_done: 0, memories: 0, top_agent: null, top_project: null };

test("the cards play runs, the busiest day, PRs, issues, memories, the team, the top agent, the top project, then the summary", () => {
  const c = lib.cards(W);
  assert.deepEqual(c.map((x) => x.key), ["runs", "busiest", "prs", "issues", "memories", "team", "top-agent", "project", "summary"]);
  assert.deepEqual(c.map((x) => [x.value, x.line]).slice(0, 8), [
    [412, "agent runs"],
    [58, "runs on Tuesday, Dec 15"],
    [64, "pull requests tracked"],
    [37, "Loft issues done"],
    [120, "memories saved"],
    [9, "agents in 2 teams"],
    ["Kiln Dev", "your top agent"],
    ["kiln", "your top project"],
  ]);
  assert.equal(c[2].sub, "51 merged.");
  assert.equal(c[5].sub, undefined, "the top agent has a card of its own");
  assert.equal(c[6].sub, "140 runs.");
  assert.equal(lib.cards({ ...W, top_agent: { ...W.top_agent, count: 1 } })[6].sub, "1 run.");
  assert.equal(c[8].value, "That's the recap");
  // The top agent's card has its sticker and the last one everyone's, in the API's order; no other card has any.
  assert.deepEqual(c.filter((x) => x.stickers).map((x) => [x.key, x.stickers]), [["top-agent", [face(0)]], ["summary", W.stickers]]);
  // A card with a project or agent name stays 5 s, the others 3 s.
  assert.deepEqual(c.map((x) => x.ms), [3000, 3000, 3000, 3000, 3000, 3000, 5000, 5000, 3000]);
  // No top agent: no card for it, and the last card still lines everyone up.
  const none = lib.cards({ ...W, top_agent: null });
  assert.deepEqual([none.some((x) => x.key === "top-agent"), none.at(-1)!.stickers], [false, W.stickers]);
  // Without a busiest day or a top project there are seven; runs counted from later than the period say since when.
  const few = lib.cards({ ...W, busiest_day: null, top_project: null, runs_from: "2026-12-10T12:00:00+00:00" });
  assert.equal(few.length, 7);
  assert.match(few[0].sub!, /^Counted since Dec 1[01]\.$/);
  assert.deepEqual(lib.cards(EMPTY).map((x) => [x.key, x.stickers]), [["empty", undefined]]);
});

async function render(el: ReactNode) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, {}, el)));
  await act(async () => {});
  return { div, unmount: () => act(() => root.unmount()) };
}

const click = (el: Element | null | undefined) => act(async () => (el as HTMLElement).click());
/** The click a mouse or a finger makes on release: a browser gives it a detail of 1, a keyboard's click 0. */
const pointerClick = (el: Element) => act(async () => void el.dispatchEvent(new window.MouseEvent("click", { bubbles: true, detail: 1 })));

test("Play runs the story: the right half goes on, the left half back, the bars follow, and the last card plays again", async () => {
  const asked: string[] = [];
  api.recap = async (p: string) => (asked.push(p), p === "month" ? { ...W, period: "month", runs: 1200 } : W);
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  const q = (s: string) => div.querySelector(s);
  const play = [...div.querySelectorAll("button")].find((b) => b.textContent!.includes("Play"))!;
  assert.deepEqual([...div.querySelectorAll('[role=group][aria-label="Period"] button')].map((b) => b.textContent), ["Last 2 weeks", "This month", "This year"]);
  await click(play);
  const card = () => [q("[data-card]")!.getAttribute("data-card"), q("[data-value]")!.textContent, q("[data-line]")!.textContent];
  const bars = () => [...div.querySelectorAll("[data-bar]")].map((b) => ({ done: "■", now: "▶", next: "□" })[b.getAttribute("data-bar")!]).join("");
  assert.deepEqual(card(), ["runs", "412", "agent runs"]);
  assert.equal(bars(), "▶□□□□□□□□");
  await click(q('[aria-label="Next card"]'));
  assert.deepEqual(card(), ["busiest", "58", "runs on Tuesday, Dec 15"]);
  assert.equal(bars(), "■▶□□□□□□□");
  await click(q('[aria-label="Previous card"]'));
  assert.equal(card()[0], "runs");
  for (let i = 0; i < 8; i++) await click(q('[aria-label="Next card"]'));
  assert.equal(card()[0], "summary");
  assert.deepEqual([...q("[data-line]")!.querySelectorAll(".whitespace-nowrap")].map((p) => p.textContent), ["412 runs", "51 merged", "37 issues done"], "the summary's line breaks only between its parts");
  assert.equal(q('[aria-label="Next card"]'), null, "nothing after the last card");
  await click([...div.querySelectorAll("button")].find((b) => b.textContent!.includes("Play again")));
  assert.equal(card()[0], "runs");
  await click(q('[aria-label="Close"]'));
  assert.equal(q("[data-recap-story]"), null);
  // Another period reads its own numbers.
  await click([...div.querySelectorAll("button")].find((b) => b.textContent === "This month"));
  await click(play);
  assert.deepEqual(asked, ["2w", "month"]);
  assert.equal(card()[1], "1,200");
  for (let i = 0; i < 8; i++) await click(q('[aria-label="Next card"]'));
  assert.equal(q("[data-line]")!.textContent, "1,200 runs · 51 merged · 37 issues done", "the summary writes counts as the cards do");
  unmount();
});

/** Types into a React input as a user would. */
const type = (el: Element, text: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, "value")!.set!.call(el, text);
    el.dispatchEvent(new window.Event("input", { bubbles: true }));
  });
/** Leaves a field, as Tab or a click elsewhere does. */
const leave = (el: Element) => act(async () => void el.dispatchEvent(new dom.window.FocusEvent("focusout", { bubbles: true })));

test("the checklist ticks public projects, leaves private and organisation ones out, asks a ticked private one's name, and remembers", async () => {
  localStorage.clear();
  const asked: unknown[] = [];
  api.recapProjects = async () => [
    { name: "kiln", private: false, org: false },
    { name: "acme-site", private: false, org: true },
    { name: "secret-sauce", private: true, org: true },
  ];
  api.recap = async (_p: string, projects: unknown) => (asked.push(projects), W);
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  let { div, unmount } = await render(h(RecapPage));
  const row = (name: string) => div.querySelector(`[data-project="${name}"]`)!;
  const box = (name: string) => row(name).querySelector('input[type="checkbox"]') as HTMLInputElement;
  const named = (name: string) => row(name).querySelector("input.input") as HTMLInputElement | null;
  const last = () => asked[asked.length - 1];
  // Public is ticked, an organisation's and a private one aren't; each says why.
  assert.deepEqual(["kiln", "acme-site", "secret-sauce"].map((n) => box(n).checked), [true, false, false]);
  assert.deepEqual(["kiln", "acme-site", "secret-sauce"].map((n) => row(n).querySelector(".chip")?.textContent ?? null), [null, "Organisation", "Private"]);
  assert.deepEqual(last(), [{ name: "kiln" }]);
  assert.equal(named("secret-sauce"), null, "no name field while unticked");
  // Ticked, the private one asks for its name, "a private project" until one is typed.
  await click(box("secret-sauce"));
  assert.equal(named("secret-sauce")!.placeholder, "a private project");
  assert.deepEqual(last(), [{ name: "kiln" }, { name: "secret-sauce" }]);
  await type(named("secret-sauce")!, "Side gig");
  await leave(named("secret-sauce")!);
  assert.deepEqual(last(), [{ name: "kiln" }, { name: "secret-sauce", as: "Side gig" }]);
  // A public project never sends a name; unticking one takes it out.
  assert.equal(named("kiln"), null);
  await click(box("kiln"));
  assert.deepEqual(last(), [{ name: "secret-sauce", as: "Side gig" }]);
  unmount();
  // Opened again, the page keeps every choice.
  ({ div, unmount } = await render(h(RecapPage)));
  assert.deepEqual(["kiln", "acme-site", "secret-sauce"].map((n) => box(n).checked), [false, false, true]);
  assert.equal(named("secret-sauce")!.value, "Side gig");
  assert.deepEqual(last(), [{ name: "secret-sauce", as: "Side gig" }]);
  unmount();
  api.recapProjects = async () => [];
  localStorage.clear();
});

test("typing a private project's name keeps the numbers and Play on screen, and asks for them again once typing pauses", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  localStorage.setItem("loft.recap.projects", JSON.stringify({ "secret-sauce": { on: true } }));
  api.recapProjects = async () => [{ name: "secret-sauce", private: true, org: false }];
  const asked: unknown[] = [];
  api.recap = async (_p: string, projects: unknown) => (asked.push(projects), W);
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  const field = div.querySelector('[data-project="secret-sauce"] input.input')!;
  assert.equal(asked.length, 1);
  for (const typed of ["S", "Si", "Sid", "Side", "Side ", "Side g", "Side gi", "Side gig"]) {
    await type(field, typed);
    await act(async () => t.mock.timers.tick(100));
    assert.equal(asked.length, 1, `no new request while typing "${typed}"`);
    assert.equal(div.querySelector("[data-counting]"), null, "the numbers stay on screen");
    assert.ok(!find(div, "Play").disabled, "Play stays on");
  }
  await act(async () => t.mock.timers.tick(500));
  assert.deepEqual(asked, [[{ name: "secret-sauce" }], [{ name: "secret-sauce", as: "Side gig" }]], "one request, once typing pauses");
  unmount();
  api.recapProjects = async () => [];
  localStorage.clear();
});

test("when the numbers for a new name don't load, Play and Save video wait: no card keeps the old name", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  localStorage.setItem("loft.recap.projects", JSON.stringify({ "secret-sauce": { on: true, as: "Acme Corp" } }));
  api.recapProjects = async () => [{ name: "secret-sauce", private: true, org: false }];
  let fail = false;
  api.recap = async (_p: string, projects: { as?: string }[]) => {
    if (fail) throw new Error("offline");
    const name = projects[0].as ?? "a private project";
    return { ...W, top_agent: { name: `An agent on ${name}`, count: 140 }, top_project: { name, count: 33 } };
  };
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  assert.ok(!find(div, "Play").disabled, "the numbers for Acme Corp are in");
  fail = true;
  await type(div.querySelector('[data-project="secret-sauce"] input.input')!, "Side gig");
  await act(async () => t.mock.timers.tick(600));
  assert.match(div.textContent!, /Couldn't load the numbers: offline/);
  assert.ok(find(div, "Play").disabled && find(div, "Save video").disabled, "nothing to play under the name typed before");
  unmount();
  api.recapProjects = async () => [];
  localStorage.clear();
});

test("while a new name's numbers are on their way, Save video waits; Play still plays the ones on screen", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  localStorage.setItem("loft.recap.projects", JSON.stringify({ "secret-sauce": { on: true, as: "Acme Corp" } }));
  api.recapProjects = async () => [{ name: "secret-sauce", private: true, org: false }];
  let land: (() => void) | null = null;
  api.recap = async (_p: string, projects: { as?: string }[]) => {
    const name = projects[0].as ?? "a private project";
    const answer = { ...W, top_agent: { name: `An agent on ${name}`, count: 140 }, top_project: { name, count: 33 } };
    if (name === "Acme Corp") return answer;
    return new Promise((r) => (land = () => r(answer)));
  };
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  assert.ok(!find(div, "Save video").disabled, "the numbers for Acme Corp are in");
  await type(div.querySelector('[data-project="secret-sauce"] input.input')!, "Side gig");
  assert.ok(find(div, "Save video").disabled, "off while typing pauses");
  assert.ok(!find(div, "Play").disabled, "Play stays on");
  await act(async () => t.mock.timers.tick(600));
  assert.ok(land, "the new name was sent");
  assert.ok(find(div, "Save video").disabled, "off while the answer is on its way");
  await act(async () => land!());
  assert.ok(!find(div, "Save video").disabled, "on again once the numbers for Side gig are in");
  unmount();
  api.recapProjects = async () => [];
  localStorage.clear();
});

test("with no project ticked the page says to tick one, and Play waits", async () => {
  localStorage.setItem("loft.recap.projects", JSON.stringify({ kiln: { on: false } }));
  api.recapProjects = async () => [{ name: "kiln", private: false, org: false }];
  let asked = 0;
  api.recap = async () => (asked++, W);
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  assert.equal(div.querySelector("[data-none]")!.textContent, "Tick at least one project to make a Recap.");
  assert.equal(div.querySelector("[data-counting]"), null);
  assert.ok(find(div, "Play").disabled && find(div, "Save video").disabled);
  assert.equal(asked, 0, "nothing to count");
  // Ticking one brings the numbers and Play back.
  await click(div.querySelector('[data-project="kiln"] input[type="checkbox"]'));
  assert.equal(div.querySelector("[data-none]"), null);
  assert.ok(!find(div, "Play").disabled);
  unmount();
  api.recapProjects = async () => [];
  localStorage.clear();
});

test("when the projects don't load the page says so, and Try again loads them", async () => {
  let fail = true;
  api.recapProjects = async () => {
    if (fail) throw new Error("offline");
    return [{ name: "kiln", private: false, org: false }];
  };
  api.recap = async () => W;
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  const alert = div.querySelector('[role="alert"]')!;
  assert.match(alert.textContent!, /^Couldn't load your projects: offline/);
  assert.ok(find(div, "Play").disabled);
  fail = false;
  await click(find(alert, "Try again"));
  assert.equal(div.querySelector('[role="alert"]'), null);
  assert.ok(div.querySelector('[data-project="kiln"]'));
  assert.ok(!find(div, "Play").disabled);
  unmount();
  api.recapProjects = async () => [];
});

/** The colour each sticker on the card is drawn with, whether it wears the hat, and its size. */
const drawn = (div: Element) =>
  [...div.querySelectorAll<HTMLImageElement>("[data-stickers] img")].map((i) => {
    const svg = decodeURIComponent(i.src);
    return { fill: svg.match(/r="40" fill="(#\d{6})"/)![1], lead: svg.includes("rotate(-9 50 6)"), size: i.width, alt: i.alt };
  });

test("the top agent's card shows its sticker large, and the last card everyone's, the Lead's with its hat", async () => {
  api.recap = async () => W;
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  await click(find(div, "Play"));
  const next = () => click(div.querySelector('[aria-label="Next card"]'));
  const card = () => div.querySelector("[data-card]")!.getAttribute("data-card");
  const seen: Record<string, ReturnType<typeof drawn>> = {};
  for (let i = 0; i < 9; i++) {
    seen[card()!] = drawn(div);
    if (card() === "top-agent") {
      assert.deepEqual([div.querySelector("[data-value]")!.textContent, div.querySelector("[data-said]")!.textContent], ["Kiln Dev", "7 of 9. Kiln Dev your top agent. 140 runs."]);
      assert.ok(div.querySelector("[data-value]")!.className.includes("text-accent"), "the name in the accent");
      assert.ok(div.querySelector("[data-body]")!.className.includes("grid-cols-[minmax(0,1fr)]") && div.querySelector("[data-value] span")!.className.includes("min-w-0"), "a name that's one long word breaks instead of widening the card");
      assert.ok(div.querySelector("[data-stickers]")!.className.includes("pointer-events-none"), "no tilt on hover, and taps reach the halves");
    }
    if (i < 8) await next();
  }
  assert.deepEqual(seen["top-agent"], [{ fill: "#000000", lead: false, size: 168, alt: "" }]);
  assert.deepEqual(seen.summary, W.stickers.map((_, i) => ({ fill: `#${String(i).padStart(6, "0")}`, lead: i === 1, size: 84, alt: "" })), "everyone, most runs first");
  assert.deepEqual(Object.keys(seen).filter((k) => seen[k].length), ["top-agent", "summary"], "stickers only on those two");
  assert.ok(find(div, "Play again"), "Play again stays");
  unmount();
});

test("the team photo wraps and shrinks to fit the phone's card, the 9:16 frame and the square one, and leaves nobody out", () => {
  const photo = (n: number, w: number, h: number) => {
    const p = lib.placeStickers({ key: "summary", value: "", line: "", stickers: team(n), ms: 3000 }, w, h);
    return { ...p, rows: new Set(p.at.map((a) => a.y)).size };
  };
  // The free row above the title: 342 × 246 on a 390 × 693 phone card, 379.5 × 272 in the 9:16 frame, 492 × 162 square.
  const PHONE = [342, 246.75] as const;
  for (const [n, size, rows] of [[3, 112, 1], [9, 84, 2], [24, 52, 3]]) {
    const p = photo(n, ...PHONE);
    assert.deepEqual([p.size, p.rows], [size, rows], `${n} agents on the phone card`);
  }
  assert.deepEqual([photo(9, 492, 162.25).size, photo(9, 492, 162.25).rows], [84, 2], "9 in the square frame");
  for (const [w, h] of [PHONE, [379.5, 272.25], [492, 162.25], [800, 80]])
    for (const n of [1, 2, 8, 9, 16, 24, 40, 60, 90, 150]) {
      const { size, at } = photo(n, w, h);
      assert.equal(at.length, n, "everyone shows");
      // The drawing's own margin may cross the edges; the faces (100 of its 128 units) don't.
      const room = (size * 14) / 128;
      for (const a of at) assert.ok(a.x + room >= -0.01 && a.x + size - room <= w + 0.01 && a.y >= -0.01 && a.y + size <= h + 0.01, `${n} in ${w}×${h}: ${JSON.stringify(a)} at ${size}`);
      assert.equal(new Set(at.map((a) => `${a.x} ${a.y}`)).size, n, "each in a place of its own");
    }
  // The top agent's: 168 px (140 in the square cut), smaller only when a long name leaves no room.
  const top = { key: "top-agent", value: "", line: "", stickers: team(1), ms: 5000 };
  assert.deepEqual([lib.placeStickers(top, ...PHONE).size, lib.placeStickers(top, 492, 162, 140).size, lib.placeStickers(top, 342, 114).size], [168, 140, 114]);
});

test("a period with nothing in it plays one friendly card, not zeros", async () => {
  api.recap = async () => EMPTY;
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  await click([...div.querySelectorAll("button")].find((b) => b.textContent!.includes("Play")));
  assert.equal(div.querySelector("[data-card]")!.getAttribute("data-card"), "empty");
  assert.equal(div.querySelector("[data-value]")!.textContent, "Quiet so far");
  assert.equal(div.querySelector("[data-stickers]"), null);
  assert.ok(!/\b0\b/.test(div.querySelector("[data-recap-story]")!.textContent!));
  unmount();
});

test("GitHub's cards play commits, PRs opened and merged, reviews and the top repos after Loft's, under the names given", () => {
  const c = lib.cards({ ...W, github: G });
  assert.deepEqual(c.map((x) => x.key), ["runs", "busiest", "prs", "issues", "memories", "team", "top-agent", "project", "commits", "github-prs", "reviews", "repos", "summary"]);
  assert.deepEqual(c.slice(8, 12).map((x) => [x.value, x.line, x.sub, x.ms]), [
    [1204, "commits on GitHub", undefined, 3000],
    [80, "pull requests opened on GitHub", "66 merged.", 3000],
    [23, "pull requests reviewed", undefined, 3000],
    ["kiln", "your top repo on GitHub", "40 pull requests merged. Then Side gig (20) and notes (6).", 5000],
  ]);
  assert.equal(lib.cards({ ...W, github: { ...G, top_repos: [{ name: "kiln", count: 1 }] } })[11].sub, "1 pull request merged.");
  // A GitHub number with nothing to tell has no card of its own; nothing on GitHub, no GitHub cards. Only GitHub work:
  // not a quiet period.
  assert.deepEqual(lib.cards({ ...W, github: { commits: 0, prs_opened: 2, prs_merged: 0, reviews: 0, top_repos: [] } }).slice(8).map((x) => x.key), ["github-prs", "summary"]);
  assert.deepEqual(lib.cards({ ...W, github: { commits: 5, prs_opened: 0, prs_merged: 0, reviews: 1, top_repos: [] } }).slice(8).map((x) => x.key), ["commits", "reviews", "summary"]);
  assert.deepEqual(lib.cards({ ...W, github: { commits: 0, prs_opened: 0, prs_merged: 0, reviews: 0, top_repos: [] } }).map((x) => x.key), lib.cards(W).map((x) => x.key));
  assert.deepEqual(lib.cards({ ...EMPTY, github: { ...G, top_repos: [] } }).map((x) => x.key), ["runs", "prs", "issues", "memories", "team", "commits", "github-prs", "reviews", "summary"]);
  // No cost or spend on any card.
  assert.ok(!/\$|cost|spend|token/i.test(JSON.stringify(c)));
});

test("when GitHub can't be reached the page says GitHub numbers are missing and plays Loft's cards", async () => {
  api.recap = async () => W;
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  assert.match(div.querySelector("[data-github-missing]")!.textContent!, /^GitHub numbers are missing/);
  await click(find(div, "Play"));
  assert.equal(div.querySelectorAll("[data-bar]").length, lib.cards(W).length, "Loft's cards only");
  unmount();
  // With GitHub's numbers the line isn't there.
  api.recap = async () => ({ ...W, github: G });
  const again = await render(h(RecapPage));
  assert.equal(again.div.querySelector("[data-github-missing]"), null);
  assert.ok(!find(again.div, "Play").disabled);
  again.unmount();
});

test("while the numbers load the page says so, and Play waits", async () => {
  api.recap = () => new Promise(() => {});
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  assert.equal(div.querySelector("[data-counting]")!.textContent, "Counting…");
  assert.ok([...div.querySelectorAll("button")].find((b) => b.textContent!.includes("Play"))!.disabled);
  unmount();
});

const find = (div: Element, text: string) => [...div.querySelectorAll("button")].find((b) => b.textContent!.includes(text))!;
const key = (type: "keydown" | "keyup", k: string) => act(async () => void window.dispatchEvent(new window.KeyboardEvent(type, { key: k, bubbles: true, cancelable: true })));
const pointer = (el: Element, type: string) => act(async () => void el.dispatchEvent(new window.Event(type, { bubbles: true })));

/** The page with motion on and setTimeout and Date mocked, playing W. */
async function playing(t: import("node:test").TestContext, calm = false) {
  reduce = calm;
  t.after(() => (reduce = true));
  t.mock.timers.enable({ apis: ["setTimeout", "Date"] });
  api.recap = async () => W;
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const r = await render(h(RecapPage));
  await click(find(r.div, "Play"));
  const at = () => r.div.querySelector("[data-card]")!.getAttribute("data-card");
  const tick = (ms: number) => act(async () => t.mock.timers.tick(ms));
  return { ...r, at, tick };
}

test("holding a card or pressing Space pauses it and its bar; letting go carries on, and the hold's release doesn't go on", async (t) => {
  const { div, at, tick, unmount } = await playing(t);
  const bar = () => (div.querySelector('[data-bar="now"] span') as HTMLElement).style;
  assert.equal(at(), "runs");
  await tick(1000);
  // Space holds it: the bar stops, and the card stays however long it's held.
  await key("keydown", " ");
  assert.equal(div.querySelector("[data-recap-story]")!.getAttribute("data-held"), "true");
  assert.equal(bar().animationPlayState, "paused");
  await tick(60_000);
  assert.equal(at(), "runs");
  // Released, it plays what was left of its 3 s.
  await key("keyup", " ");
  assert.equal(bar().animationPlayState, "running");
  await tick(1999);
  assert.equal(at(), "runs");
  await tick(1);
  assert.equal(at(), "busiest");
  // Press and hold on the card, on the right half: held while pressed, and the release's click doesn't skip a card.
  const right = div.querySelector('[aria-label="Next card"]')!;
  await pointer(right, "pointerdown");
  assert.equal(bar().animationPlayState, "paused");
  await tick(10_000);
  await pointer(right, "pointerup");
  await pointerClick(right);
  assert.equal(at(), "busiest");
  await tick(3000);
  assert.equal(at(), "prs");
  // A quick tap still goes on.
  await pointer(right, "pointerdown");
  await tick(100);
  await pointer(right, "pointerup");
  await pointerClick(right);
  assert.equal(at(), "issues");
  // A hold released on another element gets no click; Enter on Next card later still goes on, the first time.
  const left = div.querySelector('[aria-label="Previous card"]')!;
  await pointer(left, "pointerdown");
  await tick(400);
  await pointer(right, "pointerup");
  await click(right);
  assert.equal(at(), "memories");
  unmount();
});

test("a card with a name stays 5 s, a short one 3 s, and the bar fills over that time", async (t) => {
  const { div, at, tick, unmount } = await playing(t);
  const duration = () => (div.querySelector('[data-bar="now"] span') as HTMLElement).style.animationDuration;
  assert.equal(duration(), "3000ms");
  for (let i = 0; i < 4; i++) await click(div.querySelector('[aria-label="Next card"]'));
  assert.equal(at(), "memories");
  await tick(3000);
  assert.equal(at(), "team");
  await tick(3000);
  assert.equal(at(), "top-agent", "Kiln Dev's card");
  assert.equal(duration(), "5000ms");
  await tick(4999);
  assert.equal(at(), "top-agent");
  await tick(1);
  assert.equal(at(), "project");
  await tick(5000);
  assert.equal(at(), "summary");
  // The last card waits for Play again or Close.
  await tick(60_000);
  assert.equal(at(), "summary");
  unmount();
});

test("under reduced motion a card stays until a tap or →", async (t) => {
  const { div, at, tick, unmount } = await playing(t, true);
  await tick(60_000);
  assert.equal(at(), "runs");
  await key("keydown", "ArrowRight");
  assert.equal(at(), "busiest");
  await tick(60_000);
  assert.equal(at(), "busiest");
  await click(div.querySelector('[aria-label="Next card"]'));
  assert.equal(at(), "prs");
  assert.equal(div.querySelector("[data-value]")!.textContent, "64", "the number shows its final value at once");
  unmount();
});

test("label, bars and number stay put while only the card's content changes; the number counts up, then holds", async (t) => {
  const { countUpAt } = await vite.ssrLoadModule("/src/hooks/useCountUp.ts");
  const { div, unmount } = await playing(t);
  const label = div.querySelector("[data-label]");
  const bars = div.querySelector("[data-bar]")!.parentElement;
  assert.equal(div.querySelector("[data-value]")!.textContent, "0", "with motion on, the number starts from 0");
  assert.ok(countUpAt(412, 350) < 412 && countUpAt(412, 700) === 412 && countUpAt(412, 3000) === 412, "it counts up in 0.7 s, then holds");
  const shape = () => {
    const v = div.querySelector("[data-value]")!;
    return [v.className.replace(/text-(accent|fg)\b|(framed:)?text-\[[^\]]+\]/g, "").replace(/\s+/g, " "), v.nextElementSibling!.contains(div.querySelector("[data-line]"))];
  };
  const first = shape();
  const seen = new Set<string>();
  for (let i = 0; i < 8; i++) {
    await click(div.querySelector('[aria-label="Next card"]'));
    assert.deepEqual(shape(), first, `card ${i + 2} lays out as the first`);
    // The frame isn't drawn again: only the content does, with the one transition.
    assert.equal(div.querySelector("[data-label]"), label);
    assert.equal(div.querySelector("[data-bar]")!.parentElement, bars);
    seen.add(div.querySelector("[data-body]")!.className.split(" ").filter((c) => c.startsWith("recap-")).join());
  }
  assert.deepEqual([...seen], ["recap-in"], "one transition between every card");
  assert.ok(first[0].includes("row-start-2") && first[0].includes("framed:h-[112px]"), "the number sits in the middle row at a fixed height");
  // A phone held sideways is wide but low: the 9:16 frame needs height too, and without it the number shrinks to the window.
  assert.ok(!/(^|\s)sm:/.test(div.querySelector("[data-card]")!.className) && first[0].includes(" h-[min(96px,20vh)]"), "no frame by width alone");
  unmount();
});

test("the story is a dialog: focus moves into it, each card is announced, and focus goes back to Play on close", async () => {
  api.recap = async () => W;
  const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
  const { div, unmount } = await render(h(RecapPage));
  const play = find(div, "Play");
  await click(play);
  const story = div.querySelector("[data-recap-story]")!;
  assert.deepEqual([story.getAttribute("role"), story.getAttribute("aria-modal"), story.getAttribute("aria-label")], ["dialog", "true", "Loft Recap"]);
  assert.equal(document.activeElement, story, "focus moves into the story");
  const said = div.querySelector('[aria-live="polite"]')!;
  assert.equal(said.textContent, "1 of 9. 412 agent runs.");
  await click(div.querySelector('[aria-label="Next card"]'));
  assert.equal(said.textContent, "2 of 9. 58 runs on Tuesday, Dec 15. Your busiest day.");
  assert.equal(div.querySelector('[aria-live="polite"]'), said, "the same live region, so the change is announced");
  // Space on the focused Close button holds the card instead of closing the story.
  (div.querySelector('[aria-label="Close"]') as HTMLElement).focus();
  await key("keydown", " ");
  await key("keyup", " ");
  assert.ok(div.querySelector("[data-recap-story]"));
  await key("keydown", "Escape");
  assert.equal(div.querySelector("[data-recap-story]"), null);
  assert.equal(document.activeElement, play, "focus goes back to Play");
  unmount();
});

test("/wrapped, the v0's address, opens the Recap at /recap", async () => {
  api.recap = async () => W;
  // The app around the page lists agents and the rest: empty lists, and the info answer for anything else.
  const fetched = globalThis.fetch;
  globalThis.fetch = (async (url: string) => new Response(JSON.stringify(/\/api\/(info|features)/.test(String(url)) ? { platform: "macos", features: [] } : []), { status: 200 })) as typeof fetch;
  const { default: App } = await vite.ssrLoadModule("/src/App.tsx");
  const { useLocation } = await vite.ssrLoadModule("/test/withRouter.ts");
  let at = "";
  const Where = () => ((at = useLocation().pathname), null);
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, { initialEntries: ["/wrapped"] }, h(Where), h(App))));
  await act(async () => {});
  assert.equal(at, "/recap");
  assert.equal(div.querySelector("main h1")?.textContent, "Loft Recap");
  assert.ok(!/Wrapped/.test(div.textContent!), "no Wrapped on the page");
  act(() => root.unmount());
  globalThis.fetch = fetched;
});

test("Save video shows the recording with a moving meter, Cancel stops it, and a finished one downloads as an MP4", async () => {
  // A new answer each time, as the API gives.
  api.recap = async () => ({ ...W });
  // A ticked private project, so a new name can bring new numbers while the dialog is open.
  localStorage.setItem("loft.recap.projects", JSON.stringify({ "secret-sauce": { on: true, as: "Acme Corp" } }));
  api.recapProjects = async () => [{ name: "secret-sauce", private: true, org: false }];
  const proto = dom.window.HTMLCanvasElement.prototype as any;
  const ctx = new Proxy({} as any, { get: (o, k) => (k in o ? o[k] : k === "measureText" ? () => ({ width: 10, fontBoundingBoxAscent: 8, fontBoundingBoxDescent: 2 }) : () => {}) });
  const stopped: string[] = [];
  const recorders: any[] = [];
  class FakeRecorder {
    static isTypeSupported = (t: string) => t === "video/mp4";
    state = "inactive";
    ondataavailable: any;
    onstop: any;
    constructor() {
      recorders.push(this);
    }
    start() {
      this.state = "recording";
    }
    stop() {
      this.state = "inactive";
      this.ondataavailable({ data: new Blob(["mp4"]) });
      this.onstop();
    }
  }
  const real = performance.now.bind(performance);
  let skew = 0;
  let hidden = false;
  Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
  const saved: string[] = [];
  const anchor = dom.window.HTMLAnchorElement.prototype;
  const anchorClick = anchor.click;
  const { getContext, captureStream } = proto;
  // Save revokes its download's URL a minute later: that timer mustn't keep the test run waiting.
  const timeout = globalThis.setTimeout;
  globalThis.setTimeout = ((f: () => void, ms?: number) => {
    const id = timeout(f, ms);
    if (ms === 60_000) id.unref();
    return id;
  }) as typeof setTimeout;
  Object.assign(proto, { getContext: () => ctx, captureStream: () => ({ getTracks: () => [{ stop: () => stopped.push("track") }] }) });
  Object.assign(globalThis, { getComputedStyle: dom.window.getComputedStyle });
  performance.now = () => real() + skew;
  anchor.click = function (this: HTMLAnchorElement) {
    saved.push(this.download);
  };
  const frames = () => act(() => new Promise((r) => setTimeout(r, 60)));
  try {
    const { default: RecapPage } = await vite.ssrLoadModule("/src/pages/Recap.tsx");
    const { div, unmount } = await render(h(RecapPage));
    const button = (text: string) => [...document.querySelectorAll("button")].find((b) => b.textContent!.trim() === text);
    const box = () => document.querySelector("[data-recap-save]");
    // A browser that records no MP4 says so.
    await click(button("Save video"));
    await frames();
    assert.match(box()!.querySelector('[role="status"]')!.textContent!, /^Couldn't record the video: This browser can't record an MP4 video\. Try Chrome or Safari\.$/, "announced");
    await click(button("Close"));
    Object.assign(globalThis, { MediaRecorder: FakeRecorder });
    await click(button("Save video"));
    await frames();
    assert.equal(box()!.getAttribute("role"), "dialog");
    assert.ok(box()!.querySelector("canvas"), "the video shows as it's drawn");
    const meter = () => box()!.querySelector('[role="progressbar"]')!.getAttribute("aria-valuenow");
    assert.equal(meter(), "0");
    skew += 7000; // 22% of the 31 s story
    await frames();
    assert.equal(meter(), "22", "the meter moves as the story records");
    assert.equal(box()!.querySelector("[data-done]")!.textContent, "22%");
    await click(button("Cancel"));
    assert.equal(box(), null, "Cancel closes it");
    assert.deepEqual([recorders[0].state, stopped], ["inactive", ["track"]], "and stops the recording");
    // Recorded to the end: Save hands the file over as a download on a desktop.
    await click(button("Save video"));
    await frames();
    skew += 60_000;
    await frames();
    assert.match(box()!.querySelector('[role="status"]')!.textContent!, /^Your video is ready: 1080×1920, 31s, no sound\.$/, "announced");
    await click(button("Save"));
    assert.deepEqual(saved, ["loft-recap-2w.mp4"]);
    // The square cut for feeds (#1297): the same story recorded again on a 1080×1080 canvas, saved under its own name.
    assert.equal(box()!.querySelector('[aria-label="Shape"] [aria-pressed="true"]')!.textContent, "9:16", "the story is the default");
    await click(button("Square"));
    await frames();
    assert.equal(recorders.at(-1).state, "recording", "Square records again");
    assert.equal(button("Save"), undefined, "no Save for the 9:16 file meanwhile");
    skew += 60_000;
    await frames();
    const canvas = box()!.querySelector("canvas")!;
    assert.deepEqual([canvas.width, canvas.height], [1080, 1080]);
    assert.match(box()!.querySelector('[role="status"]')!.textContent!, /^Your video is ready: 1080×1080, 31s, no sound\.$/);
    await click(button("Save"));
    assert.deepEqual(saved, ["loft-recap-2w.mp4", "loft-recap-2w-square.mp4"]);
    await click(button("Close"));
    // The page going to the background stops the recording: no file with a gap is offered.
    await click(button("Save video"));
    await frames();
    assert.equal(box()!.querySelector('[role="status"]')!.textContent, "", "the meter isn't announced");
    skew += 5000;
    await frames();
    hidden = true;
    await act(async () => void document.dispatchEvent(new window.Event("visibilitychange")));
    skew += 7000;
    hidden = false;
    await act(async () => void document.dispatchEvent(new window.Event("visibilitychange")));
    await frames();
    assert.equal(recorders.at(-1).state, "inactive", "the recorder stopped");
    assert.match(box()!.querySelector('[role="status"]')!.textContent!, /^Couldn't record the video: The recording stopped because the page went to the background\. Keep it open while it records\.$/);
    assert.equal(button("Save"), undefined, "no Save");
    assert.equal(box()!.querySelector('[role="progressbar"]'), null);
    await click(button("Close"));
    // Already in the background when it starts, so no visibilitychange will come: it doesn't record at all.
    hidden = true;
    const made = recorders.length;
    await click(button("Save video"));
    await frames();
    assert.equal(recorders.length, made, "no recorder started");
    assert.match(box()!.querySelector('[role="status"]')!.textContent!, /^Couldn't record the video: The recording stopped because the page went to the background\./);
    assert.equal(button("Save"), undefined, "no Save");
    await click(button("Close"));
    hidden = false;
    // New numbers while the dialog is open record again: the meter is back, and the file for the name before is gone.
    await click(button("Save video"));
    await frames();
    skew += 60_000;
    await frames();
    assert.ok(button("Save"), "the first recording finished");
    await type(div.querySelector('[data-project="secret-sauce"] input.input')!, "Side gig");
    await leave(div.querySelector('[data-project="secret-sauce"] input.input')!);
    // The new numbers, the fonts and the stickers load first: longer than a frame or two on a busy machine.
    for (let i = 0; i < 40 && recorders.at(-1).state !== "recording"; i++) await frames();
    assert.equal(recorders.at(-1).state, "recording", "recording again");
    assert.equal(box()!.querySelector('[role="status"]')!.textContent, "", "no \"ready\" for the old file");
    assert.ok(box()!.querySelector('[role="progressbar"]'), "the meter shows");
    assert.equal(button("Save"), undefined, "no Save for the old file");
    await click(button("Cancel"));
    unmount();
  } finally {
    api.recapProjects = async () => [];
    localStorage.clear();
    performance.now = real;
    globalThis.setTimeout = timeout;
    anchor.click = anchorClick;
    Object.assign(proto, { getContext, captureStream });
    delete (globalThis as any).MediaRecorder;
    delete (document as any).hidden;
  }
});
