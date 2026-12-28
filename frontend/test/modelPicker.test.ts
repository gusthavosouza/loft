// The chat's model button and its panel in jsdom, and the agent's settings, with the server stubbed (#1332).
import { after, before, beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, localStorage: dom.window.localStorage, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Element", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
let stream: { onmessage?: (m: { data: string }) => void; onopen?: () => void };
Object.assign(globalThis, { EventSource: class { constructor() { stream = this as any; } addEventListener() {} removeEventListener() {} close() {} } });

const EFFORTS = ["low", "medium", "high", "xhigh", "max"];
const claude = (opus: string) => ({
  id: "claude", label: "Claude Code", installed: true, names: { "claude-opus-9-1": "Opus 9.1" },
  models: [
    { id: "sonnet", label: "Sonnet 9.2", description: "For simpler tasks", efforts: EFFORTS },
    { id: "opus", label: opus, description: "For complex work", efforts: EFFORTS },
  ],
});
const codex = (installed: boolean) => ({
  id: "codex", label: "Codex", installed, names: {},
  models: [{ id: "gpt-a", label: "GPT A", description: "", efforts: ["low", "high"] }, { id: "gpt-b", label: "GPT B", description: "", efforts: [] }],
});
let org: object = { on: false };
let harnesses: object[] = [];
let saved: object[] = [];
let refuse = false;
const json = (v: unknown, status = 200) => new Response(JSON.stringify(v), { status, headers: { "content-type": "application/json" } });
globalThis.fetch = (async (url: string, init?: RequestInit) => {
  if (init?.method === "PATCH") {
    saved.push(JSON.parse(String(init.body)));
    return refuse ? json({ error: "No such model" }, 400) : json({});
  }
  return json(url.endsWith("/harnesses") ? harnesses : url.includes("/org") ? org : []);
}) as typeof fetch;

let vite: ViteDevServer;
let mods: Record<string, any>;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  mods = Object.assign({}, ...await Promise.all(["/src/pages/agents/ModelPicker.tsx", "/src/pages/agents/Inspector.tsx", "/src/components/Shortcuts.tsx", "/src/lib/org.ts", "/test/withRouter.ts"].map((p) => vite.ssrLoadModule(p))));
});
after(() => vite.close());

const settle = () => act(async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r)); });
let unmount = () => {};
beforeEach(() => {
  unmount();
  saved = [];
  refuse = false;
});

async function mount(node: ReactNode) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  act(() => root.render(h(mods.MemoryRouter, null, node)));
  unmount = () => {
    act(() => root.unmount());
    div.remove();
  };
  await settle();
  // The list is shared by every test: what this one's server has comes as the event it sends.
  act(() => stream.onmessage?.({ data: JSON.stringify({ type: "harnesses", harnesses }) }));
  return div;
}
const agent = { id: "a1", name: "Moss", model: "opus", effort: "high", avatar: { svg: "<svg/>" }, group: "", projects: [], permission_mode: "auto", personality: "", prompt: "" };
/** The chat's bottom: a chat box, the model button and the app's shortcuts. */
async function chat(over: object = {}) {
  const errors: (string | null)[] = [];
  const div = await mount([
    h("textarea", { key: "t", "data-chat-input": true, defaultValue: "my draft" }),
    h(mods.ModelPicker, { key: "m", agent: { ...agent, ...over }, onError: (e: string | null) => errors.push(e) }),
    h(mods.Shortcuts, { key: "s" }),
  ]);
  const button = div.querySelector<HTMLButtonElement>("[data-model-button]")!;
  return { div, button, errors, box: div.querySelector("textarea")!, menu: () => div.querySelector('[role="menu"]') };
}
const press = (key: string, o: object = {}) => {
  const e = new dom.window.KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...o });
  act(() => void document.activeElement!.dispatchEvent(e));
  // jsdom doesn't click a button on Enter.
  if (key === "Enter" && !e.defaultPrevented) act(() => (document.activeElement as HTMLElement).click());
  return e;
};
const altM = () => press("µ", { code: "KeyM", altKey: true });
const focused = () => document.activeElement!.textContent;
const checked = (m: Element) => [...m.querySelectorAll('[aria-checked="true"]')].map((b) => b.querySelector(".block")?.textContent ?? b.textContent);

test("the button reads the version and the effort, and follows an updated Claude Code", async () => {
  harnesses = [claude("Opus 9.2"), codex(true)];
  const { button } = await chat();
  assert.equal(button.textContent, "Opus 9.2·High");
  assert.equal(button.getAttribute("aria-label"), "Model: Opus 9.2, High effort, Claude Code");
  act(() => stream.onmessage?.({ data: JSON.stringify({ type: "harnesses", harnesses: [claude("Opus 9.3"), codex(true)] }) }));
  assert.match(button.textContent!, /^Opus 9\.3/, "with no reload");
});

test("a full model name reads as Claude Code names it, or raw when it doesn't know it", async () => {
  harnesses = [claude("Opus 9.2")];
  assert.match((await chat({ model: "claude-opus-9-1", effort: "" })).button.textContent!, /^Opus 9\.1$/);
  unmount();
  const { button, menu } = await chat({ model: "claude-mystery-1", effort: "" });
  assert.equal(button.textContent, "claude-mystery-1");
  act(() => button.click());
  assert.deepEqual(checked(menu()!), ["Claude Code", "claude-mystery-1", "Default"], "it's in the panel, picked");
  assert.deepEqual(saved, [], "nothing changed it");
});

test("⌥M opens it from the chat box; the arrows move, Enter picks, Escape goes back to the draft", async () => {
  harnesses = [claude("Opus 9.2"), codex(true)];
  const { box, menu } = await chat();
  box.focus();
  assert.ok(altM().defaultPrevented, "it types nothing");
  assert.match(focused()!, /^Opus 9\.2/, "starts on the current model");
  assert.deepEqual(checked(menu()!), ["Claude Code", "Opus 9.2", "High"]);
  press("ArrowUp");
  assert.match(focused()!, /^Sonnet 9\.2/);
  press("Enter");
  press("ArrowDown");
  press("ArrowDown");
  assert.equal(focused(), "High", "the effort row starts on the current one");
  press("ArrowRight");
  assert.equal(focused(), "Extra high");
  press("Enter");
  assert.deepEqual(checked(menu()!), ["Claude Code", "Sonnet 9.2", "Extra high"], "shown at once");
  press("ArrowDown");
  assert.equal(focused(), "Claude Code", "round to the first row");
  await settle();
  assert.deepEqual(saved, [{ model: "sonnet" }, { effort: "xhigh" }], "in the order they were picked");
  press("Escape");
  assert.equal(menu(), null);
  assert.equal(document.activeElement, box);
  assert.equal(box.value, "my draft");
});

test("⌥M again closes it, and a held key doesn't flicker", async () => {
  harnesses = [claude("Opus 9.2")];
  const { box, menu } = await chat();
  box.focus();
  altM();
  press("µ", { code: "KeyM", altKey: true, repeat: true });
  assert.ok(menu());
  altM();
  assert.equal(menu(), null);
  assert.equal(document.activeElement, box);
});

test("a click between the choices keeps the keys working, and / closes it for the chat box", async () => {
  harnesses = [claude("Opus 9.2")];
  const { button, box, menu } = await chat();
  act(() => button.click());
  act(() => (menu() as HTMLElement).focus());
  assert.equal(document.activeElement, menu(), "the panel itself takes the focus");
  press("ArrowDown");
  assert.equal(focused(), "Claude Code");
  press("/");
  assert.equal(document.activeElement, box);
  assert.equal(menu(), null);
});

test("Settings says when an older binding holds the model's keys", async () => {
  localStorage.setItem("loft:shortcut:next", "Alt+M");
  const { ShortcutSettings } = await vite.ssrLoadModule("/src/pages/Settings.tsx");
  const div = await mount(h(ShortcutSettings));
  assert.match(div.textContent!, /already does “Next agent that needs you”, so “Choose the model in a chat” has no keys/);
  localStorage.removeItem("loft:shortcut:next");
});

test("a harness that isn't installed says so and can't be picked; an installed one shows its models", async () => {
  harnesses = [claude("Opus 9.2"), codex(false)];
  const { button, menu } = await chat();
  act(() => button.click());
  const off = [...menu()!.querySelectorAll("button")].find((b) => b.textContent!.startsWith("Codex"))!;
  assert.equal(off.textContent, "Codex · not installed");
  assert.equal(off.getAttribute("aria-disabled"), "true");
  act(() => off.click());
  await settle();
  assert.deepEqual(saved, []);
  act(() => stream.onmessage?.({ data: JSON.stringify({ type: "harnesses", harnesses: [claude("Opus 9.2"), codex(true)] }) }));
  act(() => off.click());
  assert.deepEqual(checked(menu()!), ["Codex", "GPT A", "High"], "its first model");
  await settle();
  assert.deepEqual(saved, [{ harness: "codex" }]);
});

test("a Codex model with no effort shows no effort row", async () => {
  harnesses = [claude("Opus 9.2"), codex(true)];
  const { button, menu } = await chat({ harness: "codex", model: "gpt-b" });
  assert.equal(button.textContent, "GPT B");
  act(() => button.click());
  assert.equal(menu()!.querySelector('[aria-label="Effort"]'), null);
});

test("an agent shared by someone else shows its model and why it can't be changed", async () => {
  harnesses = [claude("Opus 9.2")];
  org = { on: true, me: "me", owner: false, members: [], auto_approve: "none", handoffs: [] };
  mods.refreshOrg();
  const { button, box, menu } = await chat({ shared_by: "ana" });
  assert.equal(button.textContent, "Opus 9.2·High");
  assert.equal(button.getAttribute("aria-disabled"), "true");
  assert.match(button.getAttribute("aria-description")!, /only whoever shared it, or an owner, changes its model/);
  act(() => button.click());
  box.focus();
  assert.ok(altM().defaultPrevented, "⌥M still types nothing");
  assert.equal(menu(), null);
  org = { on: false };
  mods.refreshOrg();
  await settle();
});

test("a refused pick goes back and closes the panel, so its error shows", async () => {
  harnesses = [claude("Opus 9.2")];
  refuse = true;
  const { button, menu, errors } = await chat();
  act(() => button.click());
  act(() => menu()!.querySelector<HTMLElement>("[data-models] button")!.click());
  assert.match(button.textContent!, /^Sonnet 9\.2/);
  await settle();
  assert.match(button.textContent!, /^Opus 9\.2/);
  assert.equal(menu(), null);
  assert.equal(errors.at(-1), "No such model");
});

test("the settings name the version, describe the model under the field and keep a full model name", async () => {
  harnesses = [claude("Opus 9.2")];
  const div = await mount(h(mods.Inspector, { agent: { ...agent, subagent_model: "claude-opus-9-1" }, groups: [], projects: [], perms: [], lastOfTeam: false, onCleared: () => {} }));
  const field = (name: string) => {
    const label = [...div.querySelectorAll("label")].find((l) => l.querySelector(".eyebrow")?.textContent === name)!;
    const select = label.querySelector("select")!;
    return { options: [...select.options].map((o) => o.text), shown: select.selectedOptions[0].text, text: label.textContent! };
  };
  assert.deepEqual(field("Model").options, ["Sonnet 9.2", "Opus 9.2"]);
  assert.equal(field("Model").shown, "Opus 9.2");
  assert.match(field("Model").text, /For complex work$/);
  assert.equal(field("Effort").shown, "High");
  assert.deepEqual(field("Subagent model").options, ["Default", "Sonnet 9.2", "Opus 9.2", "Opus 9.1"]);
  assert.equal(field("Subagent model").shown, "Opus 9.1");
});
