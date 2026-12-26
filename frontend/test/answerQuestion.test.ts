// The comment box of an issue an agent on its Delivery's step asked the user about (#862), in jsdom: the reply names the
// question it was begun on, so the server refuses it once that one was answered, and never takes it for another's answer.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, getComputedStyle: dom.window.getComputedStyle.bind(dom.window), IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "HTMLTextAreaElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} unobserve() {} disconnect() {} } });

const CLOSED = "That question was already answered, or its step moved on. Nothing was sent.";
let sent: Record<string, unknown>[] = [];
/** The question the server has open. */
let open = "";
globalThis.fetch = (async (_url: string, init?: RequestInit) => {
  if (init?.method !== "POST") return new Response("[]", { status: 200 });
  const body = JSON.parse(String(init.body));
  sent.push(body);
  if (body.question && body.question !== open) return new Response(JSON.stringify({ error: CLOSED }), { status: 409 });
  return new Response(JSON.stringify({ comment: null, delivered_to: body.send ? "sec" : null }), { status: 201 });
}) as typeof fetch;

let vite: ViteDevServer;
let CommentBox: (p: object) => ReactNode;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ CommentBox } = await vite.ssrLoadModule("/src/pages/TaskActions.tsx"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
});
after(() => vite.close());

const agents = [{ id: "qa", name: "QA", role: "qa", project: "app", projects: ["app"] }, { id: "sec", name: "Security", role: "security", project: "app", projects: ["app"] }];
const issue = (asked?: { by: string; item: string }) => ({ id: "t1", title: "Store", project: "app", labels: [], status: asked ? "blocked" : "inbox", state: "open", agent_id: null, github: { repo: "octo/app", number: 41, state: "open" }, ...(asked ? { asked: { ...asked, status: "inbox" } } : {}) });

function box() {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  const area = () => div.querySelector("textarea")!;
  return {
    div,
    area,
    show: (asked?: { by: string; item: string }) => act(() => root.render(h(MemoryRouter as any, {}, h(CommentBox as any, { task: issue(asked), agent: agents.find((a) => a.id === asked?.by), agents })))),
    type: (text: string) =>
      act(() => {
        Object.getOwnPropertyDescriptor(dom.window.HTMLTextAreaElement.prototype, "value")!.set!.call(area(), text);
        area().dispatchEvent(new dom.window.Event("input", { bubbles: true }));
      }),
    send: async () => {
      act(() => void area().dispatchEvent(new dom.window.KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true })));
      await act(() => new Promise((r) => setTimeout(r, 50)));
    },
    unmount: () => act(() => root.unmount()),
  };
}

test("a reply begun on one question is refused, not sent as the answer to the one that took its place", async () => {
  sent = [];
  open = "asks:b";
  const b = box();
  b.show({ by: "qa", item: "asks:a" });
  b.type("Yes.");
  b.show({ by: "sec", item: "asks:b" });
  await b.send();
  assert.deepEqual([sent[0].question, sent[0].send], ["asks:a", true]);
  assert.ok(b.div.textContent!.includes(CLOSED), b.div.textContent!);
  assert.equal(b.area().value, "Yes.", "the text stays");
  // Sent again, it answers the question on the page now.
  await b.send();
  assert.equal(sent[1].question, "asks:b");
  assert.equal(b.area().value, "");
  assert.ok(b.div.textContent!.includes("Sent to Security."), b.div.textContent!);
  b.unmount();
});

test("a reply whose question went meanwhile is refused, not kept as a comment", async () => {
  sent = [];
  open = "";
  const b = box();
  b.show({ by: "qa", item: "asks:a" });
  b.type("Yes.");
  b.show();
  await b.send();
  assert.deepEqual([sent[0].question, sent[0].send], ["asks:a", true]);
  assert.ok(b.div.textContent!.includes(CLOSED));
  // Any other comment names no question.
  await b.send();
  assert.deepEqual([sent[1].question, sent[1].send], [undefined, false]);
  b.unmount();
});
