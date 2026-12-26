// A spec card's ticket lines stay inside a narrow card (#746), in jsdom. jsdom has no layout, so the rule is checked by
// what causes a leak: a text as long as the server makes it that neither shrinks nor wraps in its line.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "CustomEvent", "localStorage", "matchMedia", "getComputedStyle"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} } });
globalThis.fetch = (async () => new Response("[]", { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let Who: (p: object) => ReactNode;
let RoundsDetail: (p: object) => ReactNode;
let SpecPanel: (p: object) => ReactNode;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ Who, RoundsDetail, SpecPanel } = await vite.ssrLoadModule("/src/pages/SpecViews.tsx"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
});
after(() => vite.close());

async function render(el: ReactNode) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, {}, el)));
  return { div, unmount: () => act(() => root.unmount()) };
}
const has = (el: Element, c: string) => el.classList.contains(c);
/** The texts over 12 characters in `el` that keep their whole width in a line, whatever the card's: `shrink-0` with no
 *  `max-w-`, or on one line with nothing in it to cut it. */
const rigid = (el: Element) =>
  [...el.querySelectorAll("span, a, button")]
    .filter((x) => (x.textContent ?? "").length > 12)
    .filter((x) => (has(x, "shrink-0") && !/(^|\s)max-w-/.test(x.className)) || (/(^|\s)whitespace-(nowrap|pre)(\s|$)/.test(x.className) && !has(x, "text-ellipsis") && !x.querySelector(".truncate")))
    .map((x) => x.textContent);

const STATE = "QA + Security + Designer · waiting for CI";
const TITLE = "Fix a Follow-up inside this Delivery, picking the spec it goes to";
const onCi = { number: 741, title: TITLE, state: "review", skipped: "", waiting_for_ci: true, step: "QA + Security + Designer", verdicts: {} };
const building = { number: 744, title: TITLE, state: "started", skipped: "", agent_id: "a1", agent_name: "Release Engineering and Quality Agent", verdicts: {} };
const REF = "averylongorganizationname/another_long_repository_name_here#1234";
const elsewhere = { number: 747, title: TITLE, state: "elsewhere", skipped: `built in ${REF}`, verdicts: {} };
const WAIT = `needs the API of https://github.com/${REF.replace("#", "/issues/")}`;
const waiting = { number: 748, title: TITLE, state: "started", skipped: "", waiting: WAIT, verdicts: {} };
const delivery = { repo: "octo/loft", spec: 733, spec_id: "s1", local: false, state: "running", started: true, tickets: [onCi, building], waiting_for_lead: [744] };

test("on a narrow spec card, a ticket waiting for CI keeps its number, cuts its title and wraps its whole state inside the card", async () => {
  const { div, unmount } = await render(h(Who as any, { d: delivery, agentById: new Map() }));
  try {
    assert.deepEqual(rigid(div), [], "no text keeps its width past the card's border");
    const state = [...div.querySelectorAll("span")].find((x) => x.textContent === STATE)!;
    assert.equal(state.title, STATE, "its whole text on hover");
    const line = state.closest("div")!;
    assert.ok(has(line, "flex-wrap"), "with no room beside the title, the state takes the next line");
    const title = line.querySelector(`[title="${TITLE}"]`)!;
    assert.ok(title.textContent!.startsWith("#741 ") && has(title, "truncate"), "the number leads the title, which is what gets cut");
    // Room for the number and some of the title is kept, and a short title takes no more than its text.
    assert.ok(has(title, "basis-32") && has(title, "max-w-max"));
  } finally {
    unmount();
  }
});

test("on a narrow spec card, a long agent name gives way to its ticket's number", async () => {
  const { div, unmount } = await render(h(Who as any, { d: delivery, agentById: new Map() }));
  try {
    const whole = `${building.agent_name} on #744 ${TITLE}`;
    const line = div.querySelector(`[title="${whole}"]`)!;
    assert.equal(line.textContent, whole);
    const [name, rest] = line.children;
    assert.ok(name.textContent === building.agent_name && has(name, "truncate") && has(name, "max-w-[calc(100%-5rem)]"));
    assert.ok(rest.textContent!.startsWith(" on #744 ") && has(rest, "text-ellipsis"));
  } finally {
    unmount();
  }
});

test("the spec panel's ticket rows and the Follow-ups it left hold no text that can't shrink or wrap", async () => {
  const spec = {
    id: "s1", title: "Follow-ups", description: "", labels: ["spec"], owner: "", state: "open", kind: "work", status: "todo", priority: "normal",
    github: { repo: "octo/loft", number: 733, url: "", state: "open", updated_at: "", sub_total: 2 }, project: "loft", agent_id: null, parent_id: null,
    depends_on: [], due_at: null, created_by: "user", note: "", summary: "", error: "", created_at: "", updated_at: "", started_at: null, completed_at: null,
  };
  const panel = await render(h(SpecPanel as any, { spec, tasks: [], deliveries: [delivery], agentById: new Map(), openTicket: () => {}, reload: () => {} }));
  const held = await render(h(SpecPanel as any, { spec, tasks: [], deliveries: [{ ...delivery, tickets: [{ number: 746, title: TITLE, state: "open", skipped: "", waiting_on: [REF], verdicts: {} }, onCi, elsewhere, waiting] }], agentById: new Map(), openTicket: () => {}, reload: () => {} }));
  // Left from a ticket with no number: the label names it by its title.
  const left = { id: "f1", title: TITLE, severity: "low", state: "open", role: "qa", ticket: null, ticket_title: TITLE };
  const rounds = await render(h(RoundsDetail as any, { m: { by: {}, follow_ups: [left] } }));
  try {
    const rows = panel.div.querySelector("ol")!;
    assert.ok(rows.textContent!.includes(STATE));
    assert.deepEqual(rigid(rows), []);
    // The state's column is as wide as its longest word that can't break: only a long reference may, never "Security".
    const breaks = [...held.div.querySelectorAll("ol li > span span")].filter((x) => has(x, "[overflow-wrap:anywhere]"));
    assert.deepEqual(breaks.map((x) => x.textContent), [REF]);
    assert.equal(breaks[0].parentElement!.textContent, `waiting on ${REF}`);
    // A line that spans the columns would widen them the same way.
    const note = [...held.div.querySelectorAll("ol li > span")].find((x) => x.textContent!.includes("counts as done"))!;
    assert.ok(note.textContent!.includes(REF) && has(note, "[overflow-wrap:anywhere]"));
    const reason = [...held.div.querySelectorAll("ol li > span")].find((x) => x.textContent === WAIT)!;
    assert.ok(has(reason, "[overflow-wrap:anywhere]"), "why a ticket waits, with a long link");
    const row = rounds.div.querySelector("[data-follow-ups-left] li")!;
    assert.ok(row.textContent!.includes(`on “${TITLE}”`));
    assert.deepEqual(rigid(row), []);
    assert.ok(has(row, "flex-wrap"));
  } finally {
    panel.unmount();
    held.unmount();
    rounds.unmount();
  }
});
