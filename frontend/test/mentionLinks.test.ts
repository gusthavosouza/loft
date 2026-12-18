// The agents named under an @-mention (#1267): "→ also sent to …", "→ sent to …" and "mentioned in X's chat" link to
// each agent's chat; an agent that was deleted since stays plain text.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "localStorage", "matchMedia", "getComputedStyle"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} unobserve() {} disconnect() {} } });
globalThis.fetch = (async (url: string) => new Response(JSON.stringify(/\/api\/(issues|agents|repos|deliveries\/summary)$/.test(url) ? [] : { ok: true }), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let MessageRow: (p: object) => ReactNode;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ MessageRow } = await vite.ssrLoadModule("/src/pages/agents/Chat.tsx"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
});
after(() => vite.close());

const agent = (id: string, name: string) => ({ id, name, avatar: { svg: "" }, role: "dev", project: "shop" });
const dev = agent("dev", "Kiln Dev");
const qa = agent("qa", "Kiln QA");
const noop = () => {};

function row(meta: object) {
  const m = { id: 7, agent_id: "dev", role: "user", kind: "text", content: "@Kiln QA check the cart", meta, created_at: "2026-12-18T09:30:00Z" };
  const div = document.body.appendChild(document.createElement("div"));
  act(() => createRoot(div).render(h(MemoryRouter, null, h(MessageRow, { m, agent: dev, agents: [dev, qa], grill: null, onClearWith: async () => {}, onReply: noop, onCopy: noop, onJump: noop }))));
  return div;
}

const line = (div: HTMLElement, start: string) => [...div.querySelectorAll("div")].find((d) => d.textContent?.startsWith(start))!;

test("each agent in 'also sent to' links to its chat; a deleted one stays plain text", () => {
  const l = line(row({ mentions: [{ id: "qa", name: "Kiln QA" }, { id: "gone", name: "Old Bot" }] }), "→ also sent to");
  assert.equal(l.textContent, "→ also sent to Kiln QA, Old Bot");
  const links = [...l.querySelectorAll("a")];
  assert.deepEqual(links.map((a) => [a.textContent, a.getAttribute("href")]), [["Kiln QA", "/agents/qa"]]);
});

test("'sent to' links the agent too", () => {
  const l = line(row({ mentions: [{ id: "qa", name: "Kiln QA" }], mentions_only: true }), "→ sent to");
  assert.equal(l.querySelector("a")?.getAttribute("href"), "/agents/qa");
});

test("'mentioned in X's chat' links X's chat, unless X was deleted", () => {
  const l = line(row({ mentioned_in: { id: "qa", name: "Kiln QA" } }), "mentioned in");
  assert.equal(l.textContent, "mentioned in Kiln QA's chat");
  assert.equal(l.querySelector("a")?.getAttribute("href"), "/agents/qa");
  const gone = line(row({ mentioned_in: { id: "gone", name: "Old Bot" } }), "mentioned in");
  assert.equal(gone.textContent, "mentioned in Old Bot's chat");
  assert.equal(gone.querySelector("a"), null);
});
