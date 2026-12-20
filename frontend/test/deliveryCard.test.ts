// A standalone ticket's Delivery card waits while its UI grill (`/grill-ui #N`) runs (#586), in jsdom against a fake API.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} } });

let delivery: object = {};
const posted: { url: string; body: any }[] = [];
// What Skip design answers: the Delivery after it, or a refusal; `held` keeps the answer until released.
let skipped: { status: number; body: object } = { status: 200, body: {} };
let held: Promise<void> | null = null;
globalThis.fetch = (async (url: string, init?: RequestInit) => {
  if (init?.method === "POST") {
    posted.push({ url, body: JSON.parse(String(init.body ?? "{}")) });
    if (url.endsWith("/skip-design")) {
      if (held) await held;
      return new Response(JSON.stringify(skipped.body), { status: skipped.status });
    }
    return new Response(JSON.stringify({ ok: true, agent_id: "d1" }), { status: 200 });
  }
  const body = url.endsWith("/issues/t41/delivery") ? delivery : [];
  return new Response(JSON.stringify(body), { status: 200 });
}) as typeof fetch;

let vite: ViteDevServer;
let DeliveryCard: (p: object) => ReactNode;
let TaskActions: (p: object) => ReactNode;
let handedBy: (t: object, thread: object[] | null, agentById: Map<string, object>) => { by: string } | undefined;
let announceIssueDelivery: (t: object) => void;
let designWaitText: (tickets: string[], started: boolean, standalone?: boolean, noDesigner?: boolean) => string;
let designWaiting: (tickets: string[], started: boolean) => string;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ DeliveryCard, announceIssueDelivery, TaskActions, handedBy } = await vite.ssrLoadModule("/src/pages/TaskActions.tsx"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
  ({ designWaitText, designWaiting } = await vite.ssrLoadModule("/src/components/DesignWait.tsx"));
});
after(() => vite.close());

const task = { id: "t41", title: "Empty state", project: "app", labels: ["ui"], github: { repo: "octo/app", number: 41 } };
const settle = () => act(() => new Promise((r) => setTimeout(r, 100)));
async function render(props: object = { task }) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  act(() => root.render(h(MemoryRouter as any, {}, h(DeliveryCard as any, props))));
  await settle();
  return { div, unmount: () => act(() => root.unmount()) };
}
const startButton = (div: Element) => [...div.querySelectorAll("button")].find((b) => /Start delivery/.test(b.textContent ?? ""))!;

test("while a standalone ticket's UI grill runs, Start delivery waits and links to the Designer's chat", async () => {
  delivery = { state: "planned", started: false, standalone: true, ui_grill: { agent_id: "d1", agent_name: "Iris" } };
  const { div, unmount } = await render();
  const button = startButton(div);
  assert.equal(button.disabled, true);
  assert.equal(button.title, "Start delivery waits for Iris's UI grill: it starts once that grill ends or is stopped.");
  const link = div.querySelector("[data-ui-grill-hold]")!;
  assert.equal(link.textContent, "UI grill in progress · open Iris's chat");
  assert.equal(link.getAttribute("href"), "/agents/d1");
  unmount();
});

test("with no UI grill running, Start delivery can be pressed", async () => {
  delivery = { state: "planned", started: false, standalone: true, ui_grill: null };
  const { div, unmount } = await render();
  assert.equal(startButton(div).disabled, false);
  assert.equal(div.querySelector("[data-ui-grill-hold]"), null);
  unmount();
});

// #1124: with the LoftFlow's Design step on, a UI ticket with no approved design waits for it: Start delivery still
// starts, and the card says so first and offers the UI grill on the Designer.
const wait = { tickets: ["#41"], designer: { agent_id: "d1", agent_name: "Iris" } };

test("a UI ticket waiting for the design says so under Start delivery and offers the UI grill", async () => {
  delivery = { state: "planned", started: false, standalone: true, ui_grill: null, design_wait: wait };
  posted.length = 0;
  const { div, unmount } = await render();
  assert.equal(startButton(div).disabled, false, "Start delivery still starts it");
  const line = div.querySelector("[data-design-wait]")!;
  assert.match(line.textContent ?? "", /^This ticket waits for your design approval\.UI grillSkip design$/);
  assert.doesNotMatch(div.textContent ?? "", /blocked|published/);
  const grill = [...line.querySelectorAll("button")].find((b) => b.textContent?.includes("UI grill"))!;
  await act(async () => grill.click());
  await settle();
  assert.deepEqual(posted.map((p) => [p.url, p.body.topic]), [["/api/agents/d1/ui-grill", "#41"]]);
  const link = [...line.querySelectorAll("a")].find((a) => a.textContent === "UI grill started · open Iris's chat")!;
  assert.equal(link.getAttribute("href"), "/agents/d1");
  assert.deepEqual([...line.querySelectorAll("button")].map((b) => b.textContent), ["Skip design"], "the UI grill button goes once the grill started; Skip design stays");
  assert.equal(link.className, "text-[12.5px] text-accent hover:underline", "the hold link's look, so a refresh doesn't swap it");
  unmount();
});

test("the UI grill started link stays once the card reads the Delivery again with no Designer in it", async () => {
  delivery = { state: "planned", started: false, standalone: true, ui_grill: null, design_wait: wait };
  const { div, unmount } = await render();
  const grill = [...div.querySelectorAll("[data-design-wait] button")].find((b) => b.textContent?.includes("UI grill"))!;
  await act(async () => grill.click());
  await settle();
  // The grill started: the server names no Designer any more, and the card reads it again.
  delivery = { state: "planned", started: false, standalone: true, ui_grill: { agent_id: "d1", agent_name: "Iris" }, design_wait: { tickets: ["#41"], designer: null } };
  act(() => announceIssueDelivery(task));
  await settle();
  await settle();
  const link = [...div.querySelectorAll("[data-design-wait] a")].find((a) => a.textContent === "UI grill started · open Iris's chat");
  assert.equal(link?.getAttribute("href"), "/agents/d1");
  unmount();
});

test("once started, the card names the waiting ticket, keeps the button, and says no agent is gone", async () => {
  delivery = { state: "running", started: true, standalone: true, state_line: { tone: "running", text: "Running." }, agent_id: null, design_wait: wait };
  const { div, unmount } = await render();
  const line = div.querySelector("[data-design-wait]")!;
  assert.match(line.textContent ?? "", /^#41 waits for your design approval\./);
  assert.ok([...line.querySelectorAll("button")].some((b) => b.textContent?.includes("UI grill")));
  assert.doesNotMatch(div.textContent ?? "", /agent building it is gone/);
  unmount();
});

test("once the UI grill started, the line stays without its button, with Skip design", async () => {
  delivery = { state: "running", started: true, standalone: true, state_line: { tone: "running", text: "Running." }, agent_id: null, design_wait: { tickets: ["#41"], designer: null } };
  const { div, unmount } = await render();
  const line = div.querySelector("[data-design-wait]")!;
  assert.deepEqual([...line.querySelectorAll("button")].map((b) => b.textContent), ["Skip design"]);
  unmount();
});

test("the line counts the tickets before the press and names them after, with no second sentence", () => {
  assert.equal(designWaitText(["#41"], false), "1 ticket waits for your design approval.");
  assert.equal(designWaitText(["#41"], false, true), "This ticket waits for your design approval.");
  assert.equal(designWaitText(["#41", "#42"], false), "2 tickets wait for your design approval.");
  assert.equal(designWaitText(["#41", "#42", "#43"], true), "#41, #42 and #43 wait for your design approval.");
  assert.equal(designWaitText(["#41"], true), "#41 waits for your design approval.");
  // The end card's started link takes only who waits: a title with a full stop in it stays whole.
  assert.equal(designWaiting(["“Fix. Then ship”"], true), "“Fix. Then ship” waits for your design approval");
});

// #680: Skip design beside UI grill builds the ticket without a design, at once.
const skipButton = (div: Element) => div.querySelector<HTMLButtonElement>("[data-skip-design]");

test("Skip design sits beside UI grill as a ghost button, breathes until the server answers, and the wait goes", async () => {
  delivery = { state: "planned", started: false, standalone: true, ui_grill: null, design_wait: wait };
  posted.length = 0;
  let release = () => {};
  held = new Promise((r) => (release = r));
  skipped = { status: 200, body: { ok: true, message: "You skipped the design of #41: …", state: "planned", started: false, standalone: true, ui_grill: null } };
  const { div, unmount } = await render();
  const skip = skipButton(div)!;
  assert.equal(skip.className.split(" ")[0], "btn-ghost");
  assert.equal(skip.title, "Builds it now, without mockups. The Designer still reviews it.");
  const buttons = [...div.querySelectorAll("[data-design-wait] button")].map((b) => b.textContent);
  assert.deepEqual(buttons, ["UI grill", "Skip design"], "beside UI grill, after it");
  assert.ok(skip.className.includes("hit-44"));
  await act(async () => skip.click());
  assert.equal(skipButton(div)!.textContent, "Skipping…");
  assert.ok(skipButton(div)!.className.includes("animate-breathe"));
  assert.equal(skipButton(div)!.getAttribute("aria-busy"), "true");
  release();
  await settle();
  held = null;
  assert.deepEqual(posted.map((p) => p.url), ["/api/issues/t41/skip-design"]);
  assert.equal(div.querySelector("[data-design-wait]"), null, "the wait goes, with no toast");
  assert.equal(startButton(div).disabled, false);
  unmount();
});

test("a refused Skip design says why under the line", async () => {
  delivery = { state: "running", started: true, standalone: true, state_line: { tone: "running", text: "Running." }, agent_id: null, design_wait: wait };
  skipped = { status: 400, body: { error: "#41 is already being built, so its design can't be skipped any more." } };
  const { div, unmount } = await render();
  await act(async () => skipButton(div)!.click());
  await settle();
  const line = div.querySelector("[data-design-wait]")!;
  assert.match(line.textContent ?? "", /#41 is already being built, so its design can't be skipped any more\.$/);
  assert.equal(skipButton(div)!.textContent, "Skip design");
  unmount();
});

// #682: once started, with only the design holding it, the card's header says so (Needs you) and the wait's buttons
// take the card's own.
const holding = { state: "running", started: true, standalone: true, can_pause: true, agent_id: null, state_line: { tone: "needs_you", text: "Needs you: #41 waits for your design approval" }, design_wait: { ...wait, numbers: [41], holds: true } };

test("held only by the design, the started card says Needs you with UI grill and Skip design in place of Pause", async () => {
  delivery = holding;
  const { div, unmount } = await render();
  const card = div.querySelector("section[data-delivery-state]")!;
  assert.equal(card.getAttribute("data-delivery-state"), "needs_you");
  assert.equal(card.querySelector("h3")!.textContent, "Needs you");
  const reason = card.querySelector("h3")!.nextElementSibling!;
  assert.equal(reason.textContent, "#41 waits for your design approval");
  assert.ok(reason.className.includes("text-warn"));
  assert.ok(card.querySelector(".lucide-user-round"), "the UserRound tone icon");
  const buttons = [...card.querySelectorAll("button")];
  assert.deepEqual(buttons.map((b) => b.textContent), ["UI grill", "Skip design"], "no Pause");
  assert.equal(buttons[0].className.split(" ")[0], "btn", "button-secondary");
  assert.equal(buttons[1].className.split(" ")[0], "btn-ghost");
  assert.equal(div.querySelector("[data-design-wait]"), null, "no wait line saying it again");
  unmount();
});

test("held only by the design, a refused Skip design says why on the card", async () => {
  delivery = holding;
  skipped = { status: 400, body: { error: "#41 is already being built, so its design can't be skipped any more." } };
  const { div, unmount } = await render();
  await act(async () => skipButton(div)!.click());
  await settle();
  assert.match(div.querySelector("section")!.textContent ?? "", /#41 is already being built, so its design can't be skipped any more\./);
  unmount();
});

// #687: with no Designer in the team, Start delivery isn't refused: the line says the team has none, and asking the setup
// agent for one takes the UI grill's place, beside Skip design.
const setup = { agent_id: "loft", agent_name: "lofty", message: "Set up a Designer for the app project: it has none to run the UI grill ticket #41 waits for (#41)." };
const noDesigner = { tickets: ["#41"], numbers: [41], designer: null, no_designer: true, setup };

test("with no Designer, the line says so and asks the setup agent for one beside Skip design, and Start delivery starts", async () => {
  delivery = { state: "planned", started: false, standalone: true, ui_grill: null, design_wait: noDesigner };
  posted.length = 0;
  const { div, unmount } = await render();
  assert.equal(startButton(div).disabled, false, "Start delivery isn't refused");
  const line = div.querySelector("[data-design-wait]")!;
  assert.match(line.textContent ?? "", /^This ticket waits for your design approval, and the team has no Designer\.Ask lofty for a DesignerSkip design$/);
  const ask = line.querySelector<HTMLButtonElement>("[data-ask-designer]")!;
  assert.equal(ask.className.split(" ")[0], "btn", "button-secondary");
  assert.ok(ask.querySelector(".lucide-palette"));
  assert.equal(ask.title, setup.message);
  await act(async () => ask.click());
  await settle();
  assert.deepEqual(posted.map((p) => [p.url, p.body.text]), [["/api/agents/loft/messages", setup.message]]);
  const link = [...line.querySelectorAll("a")].find((a) => a.textContent === "Sent to lofty · open its chat")!;
  assert.equal(link.getAttribute("href"), "/agents/loft");
  assert.deepEqual([...line.querySelectorAll("button")].map((b) => b.textContent), ["Skip design"]);
  unmount();
});

test("with no Designer, once started and held only by the design, the card says Needs you with the ask and Skip design", async () => {
  delivery = { ...holding, state_line: { tone: "needs_you", text: "Needs you: #41 waits for your design approval, and the team has no Designer" }, design_wait: { ...noDesigner, holds: true } };
  const { div, unmount } = await render();
  const card = div.querySelector("section[data-delivery-state]")!;
  assert.equal(card.getAttribute("data-delivery-state"), "needs_you");
  assert.equal(card.querySelector("h3")!.nextElementSibling!.textContent, "#41 waits for your design approval, and the team has no Designer");
  const buttons = [...card.querySelectorAll("button")];
  assert.deepEqual(buttons.map((b) => b.textContent), ["Ask lofty for a Designer", "Skip design"]);
  assert.deepEqual(buttons.map((b) => b.className.split(" ")[0]), ["btn", "btn-ghost"]);
  // At every width the buttons take their own row under the reason, starting where the text starts (from `sm` up: a phone keeps the full width).
  const row = card.firstElementChild!.lastElementChild!;
  assert.ok(row.contains(buttons[0]) && row.contains(buttons[1]));
  assert.deepEqual(row.className.split(" ").filter((c) => /basis|pl-/.test(c)), ["basis-full", "sm:pl-9"]);
  unmount();
});

test("with a Designer, once started and held only by the design, the buttons stay in the header beside the reason", async () => {
  delivery = holding;
  const { div, unmount } = await render();
  const row = div.querySelector("section[data-delivery-state]")!.firstElementChild!.lastElementChild!;
  assert.ok(row.querySelector("button"));
  assert.deepEqual(row.className.split(" ").filter((c) => /basis|pl-/.test(c)), ["max-sm:basis-full"]);
  unmount();
});

test("the line says the team has no Designer when it has none", () => {
  assert.equal(designWaitText(["#971"], true, false, true), "#971 waits for your design approval, and the team has no Designer.");
  assert.equal(designWaitText(["#971"], false, false, true), "1 ticket waits for your design approval, and the team has no Designer.");
});

// #1272: a Lead handed the ticket to a Dev by message: the card says who has it, and Start asks before a second agent takes it.
test("a ticket a Dev got by message says who has it, and Start delivery asks first", async () => {
  delivery = { state: "planned", started: false, standalone: true };
  posted.length = 0;
  const agentById = new Map([["dev1", { id: "dev1", name: "Pixel Dev", avatar: { svg: "" } }]]);
  const { div, unmount } = await render({ task: { ...task, agent_id: "dev1", status: "in_progress" }, agentById, handed: { by: "Nova Lead" } });
  assert.equal(div.querySelector("[data-handed]")!.textContent, "With Pixel Dev · handed by Nova Lead");
  assert.equal(div.querySelector("[data-handed] a")!.getAttribute("href"), "/agents/dev1");
  const dialog = () => document.querySelector("[role=dialog]");
  const press = (label: RegExp) => act(() => [...dialog()!.querySelectorAll("button")].find((b) => label.test(b.textContent ?? ""))!.click());

  // An agent has it, so Start isn't the page's main action: a plain button, not the accent.
  assert.equal(startButton(div).classList.contains("btn"), true);
  // Leave it: nothing starts.
  act(() => startButton(div).click());
  assert.equal(dialog()!.textContent!.includes("Pixel Dev already has this ticket (handed by Nova Lead). The Delivery picks its own Dev."), true);
  press(/^Leave it$/);
  await settle();
  assert.equal(dialog(), null);
  assert.equal(posted.length, 0);

  // Start it anyway: the Delivery starts.
  act(() => startButton(div).click());
  press(/^Start delivery$/);
  await settle();
  assert.deepEqual(posted.map((p) => p.url), ["/api/issues/t41/start-delivery"]);
  unmount();
});

test("a ticket nobody was handed starts at once, with no line", async () => {
  delivery = { state: "planned", started: false, standalone: true };
  posted.length = 0;
  const { div, unmount } = await render();
  assert.equal(div.querySelector("[data-handed]"), null);
  assert.equal(startButton(div).classList.contains("btn-primary"), true);
  act(() => startButton(div).click());
  await settle();
  assert.equal(document.querySelector("[role=dialog]"), null);
  assert.equal(posted.length, 1);
  unmount();
});

// The page reads who handed it from the thread, by the server's rule: the newest status line that gave it to an agent.
test("an issue counts as handed while the newest status line that gave it to an agent is the hand-over to its agent", () => {
  const agents = new Map([["lead1", { id: "lead1", name: "Nova Lead" }]]);
  const t = { agent_id: "dev1", status: "in_progress" };
  const hand = { kind: "status", meta: { handed_by: "lead1", to_agent: "dev1", author_name: "Old Lead name" } };
  assert.deepEqual(handedBy(t, [hand], agents), { by: "Nova Lead" });
  assert.deepEqual(handedBy(t, [hand], new Map()), { by: "Old Lead name" }, "a deleted sender: its name then");
  assert.equal(handedBy(t, null, agents), undefined, "thread not loaded yet");
  // A note handed over with a later comment names the agent too: it isn't a status line, so it changes nothing.
  assert.deepEqual(handedBy(t, [hand, { kind: "comment", meta: { to_agent: "dev1" } }], agents), { by: "Nova Lead" });
  // Sent from Loft afterwards, even to the same agent: an ordinary running issue.
  assert.equal(handedBy(t, [hand, { kind: "status", meta: { to_agent: "dev1" } }], agents), undefined);
  // The hand-over named someone else, or it's no longer in progress.
  assert.equal(handedBy({ ...t, agent_id: "dev2" }, [hand], agents), undefined);
  assert.equal(handedBy({ ...t, status: "blocked" }, [hand], agents), undefined);
  assert.equal(handedBy(t, [{ kind: "status", meta: { status: "ready" } }], agents), undefined);
});

test("a handed issue in progress still offers Run with another agent…; another running issue offers no run", async () => {
  const dev = { id: "dev1", name: "Pixel Dev", avatar: { svg: "" }, projects: ["app"] };
  const running = { ...task, description: "", state: "open", status: "in_progress", agent_id: "dev1", depends_on: [] };
  const buttons = async (handed: boolean) => {
    const div = document.body.appendChild(document.createElement("div"));
    const root = createRoot(div);
    act(() => root.render(h(MemoryRouter as any, {}, h(TaskActions as any, { task: running, agents: [dev], handed }))));
    await settle();
    const labels = [...div.querySelectorAll("button")].map((b) => b.textContent?.trim());
    act(() => root.unmount());
    return labels;
  };
  assert.equal((await buttons(true)).includes("Run with another agent…"), true);
  assert.equal((await buttons(false)).some((l) => /^Run with/.test(l ?? "")), false);
});
