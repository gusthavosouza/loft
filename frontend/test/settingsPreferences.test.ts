// Settings → Preferences (#901), in jsdom with `api` stubbed: its toggles, Show Simulator only where the server
// offers it, and "On this page" lists Preferences, and Hand-offs only in an org.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/settings", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} disconnect() {} }, IntersectionObserver: class { observe() {} disconnect() {} } });
// Only /api/info goes out: whether the server offers the Simulator is up to the test.
let features: string[] = [];
globalThis.fetch = (async () => new Response(JSON.stringify({ platform: "macos", features }), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let api: any;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ api } = await vite.ssrLoadModule("/src/lib/api.ts"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
  // Every other request waits forever: only the settings, the org and /api/info answer.
  for (const k of Object.keys(api)) if (typeof api[k] === "function" && k !== "info") api[k] = () => new Promise(() => {});
  api.settings = async () => ({ settings: { projects_dir: "~/dev", claude_bin: "claude", ssh_host: "", auto_update: true, messaging_rules: false, show_simulator: false }, github_token_set: false, restart_fields: [], pending_restart: [], running_agents: 0 });
  api.org = async () => ({ on: false });
});
after(() => vite.close());

const flush = () => act(async () => {});
async function render() {
  const { default: SettingsPage } = await vite.ssrLoadModule("/src/pages/Settings.tsx");
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, {}, h(SettingsPage))));
  await flush();
  return { div, unmount: () => act(() => root.unmount()) };
}
const switches = (div: Element) => [...div.querySelectorAll("#preferences [role=switch]")].map((s) => document.getElementById(s.getAttribute("aria-labelledby")!)!.textContent);
const onThisPage = (div: Element) => [...div.querySelectorAll("nav[aria-label='On this page'] a")].map((a) => a.getAttribute("href"));

test("Preferences shows its toggles, Show Simulator only where the server offers it, and comes after General", async () => {
  const { reloadInfo } = await vite.ssrLoadModule("/src/hooks/useOffered.ts");
  let { div, unmount } = await render();
  assert.deepEqual(switches(div), ["Install updates automatically", "Messaging rules for agents", "Lead starts and resumes Deliveries", "Show Live view"]);
  assert.equal((div.querySelector("#preferences [role=switch]") as HTMLElement).getAttribute("aria-checked"), "true");
  assert.deepEqual(onThisPage(div).slice(0, 2), ["#general", "#preferences"]);
  assert.ok(!onThisPage(div).includes("#handoffs"), "no Hand-offs outside an org");
  unmount();

  features = ["simulator"];
  await act(async () => void (await reloadInfo()));
  ({ div, unmount } = await render());
  assert.deepEqual(switches(div), ["Install updates automatically", "Messaging rules for agents", "Lead starts and resumes Deliveries", "Show Simulator", "Show Live view"]);
  unmount();
});

test("in an org, On this page lists Hand-offs", async () => {
  const { refreshOrg } = await vite.ssrLoadModule("/src/lib/org.ts");
  api.org = async () => ({ on: true, me: "m", owner: true, members: [], auto_approve: "low", handoffs: [] });
  await act(async () => refreshOrg());
  const { div, unmount } = await render();
  assert.ok(onThisPage(div).includes("#handoffs"));
  unmount();
});

test("the readings' Bar/Menu control starts on Menu, and saving Bar sends it", async () => {
  const sent: any[] = [];
  api.saveSettings = async (s: any) => (sent.push(s), { settings: { ...s, github_token: "" }, github_token_set: false, restart_fields: [], pending_restart: [], running_agents: 0 });
  const { div, unmount } = await render();
  const group = div.querySelector("#preferences [role=group][aria-labelledby=readings-label]")!;
  const pressed = () => [...group.querySelectorAll("button[aria-pressed=true]")].map((b) => b.textContent);
  assert.equal(document.getElementById("readings-label")!.textContent, "Session, week, RAM and temperature");
  assert.deepEqual(pressed(), ["Menu"], "Menu by default, as the server leaves it out");
  await act(async () => [...group.querySelectorAll("button")].find((b) => b.textContent === "Bar")!.click());
  assert.deepEqual(pressed(), ["Bar"]);
  const save = [...div.querySelectorAll("button")].find((b) => b.textContent === "Save")!;
  await act(async () => save.click());
  await flush();
  assert.equal(sent.at(-1).readings_in_bar, true);
  unmount();
});
