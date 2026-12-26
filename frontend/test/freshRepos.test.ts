// The dialogs that make an agent scan the projects folder when they open, and an agent's settings when its project field is focused, so a project just added can be picked. In jsdom.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia", "getComputedStyle"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} unobserve() {} disconnect() {} } });
let folder = ["old"];
const asked: string[] = [];
globalThis.fetch = (async (url: string) => {
  if (!String(url).includes("/api/repos")) return new Response("[]");
  asked.push(String(url));
  return new Response(JSON.stringify(folder.map((name) => ({ name }))));
}) as typeof fetch;

let vite: ViteDevServer;
let ImportAgentDialog: (p: object) => ReactNode;
let NewAgentDialog: (p: object) => ReactNode;
let Inspector: (p: object) => ReactNode;
let MemoryRouter: any;
let ProjectsField: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ ImportAgentDialog } = await vite.ssrLoadModule("/src/pages/agents/ImportAgentDialog.tsx"));
  ({ NewAgentDialog } = await vite.ssrLoadModule("/src/pages/agents/NewAgentDialog.tsx"));
  ({ Inspector } = await vite.ssrLoadModule("/src/pages/agents/Inspector.tsx"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
  ({ ProjectsField } = await vite.ssrLoadModule("/src/pages/agents/ProjectsField.tsx"));
});
after(() => vite.close());

const noop = () => {};
const show = async (el: ReactNode) => {
  const root = createRoot(document.body.appendChild(document.createElement("div")));
  await act(async () => {
    root.render(el);
    await new Promise((r) => setTimeout(r, 20));
  });
  return root;
};

test("New agent offers a project added since the list was read", async () => {
  // The list is already loaded, without the new project.
  const before = await show(h(ProjectsField as any, { value: [], projects: [], adding: "", onAdding: noop, onChange: noop }));
  assert.deepEqual(asked, ["/api/repos"]);
  act(() => before.unmount());

  folder = ["old", "brand-new"];
  const dialog = await show(h(NewAgentDialog as any, { groups: [], projects: [], onClose: noop, onImport: noop, onCreated: noop }));
  assert.equal(asked.at(-1), "/api/repos?refresh=true", "past the backend's cache");
  const choices = [...document.querySelectorAll("#agent-project-choices option")].map((o) => o.getAttribute("value"));
  assert.deepEqual(choices, ["brand-new", "old"]);
  act(() => dialog.unmount());
});

test("Import agent scans again too", async () => {
  asked.length = 0;
  const dialog = await show(h(ImportAgentDialog as any, { agents: [], groups: [], projects: [], onClose: noop, onCreated: noop }));
  assert.deepEqual(asked, ["/api/repos?refresh=true"]);
  act(() => dialog.unmount());
});

test("an agent's settings scan when its project field is focused, not when they open", async () => {
  asked.length = 0;
  folder = ["old", "brand-new", "newest"];
  const agent = { id: "a1", name: "Ada", avatar: { svg: "", emoji: "", color: "" }, role: "custom", group: "", projects: [], project: "", personality: "", prompt: "", model: "opus", effort: "", permission_mode: "default", allowed_tools: [], disallowed_tools: [] };
  const panel = await show(h(MemoryRouter, null, h(Inspector as any, { agent, groups: [], projects: [], perms: [], lastOfTeam: false, onCleared: noop })));
  assert.ok(!asked.includes("/api/repos?refresh=true"), "opening it doesn't scan");
  await act(async () => {
    document.querySelector<HTMLInputElement>('input[aria-label="Add a project"]')!.focus();
    await new Promise((r) => setTimeout(r, 20));
  });
  assert.equal(asked.at(-1), "/api/repos?refresh=true");
  const choices = [...document.querySelectorAll("#agent-project-choices option")].map((o) => o.getAttribute("value"));
  assert.deepEqual(choices, ["brand-new", "newest", "old"]);
  act(() => panel.unmount());
});
