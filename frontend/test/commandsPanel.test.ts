// The Inspector's Commands tab, in jsdom against a fake API.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "localStorage"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });

const ONLY = "It runs only in its own terminal app.";
const COMMANDS = [
  { name: "/clear", description: "Clear the context", tag: "loft", reason: null },
  { name: "/compact", description: "Summarize it", tag: "terminal", reason: "It compacts on its own." },
  { name: "/diff", description: "Show the git diff", tag: "terminal", reason: ONLY },
  { name: "/vim", description: "Toggle Vim mode", tag: "terminal", reason: ONLY },
  { name: "/tidy", description: "Tidy the imports", tag: "passthrough", reason: null },
];
globalThis.fetch = (async () => new Response(JSON.stringify(COMMANDS), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let CommandsPanel: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ CommandsPanel } = await vite.ssrLoadModule("/src/pages/agents/CommandsPanel.tsx"));
});
after(() => vite.close());

async function render(harness: string) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  act(() => root.render(h(CommandsPanel as any, { agent: { id: "a1", harness, model: "" } })));
  await act(() => new Promise((r) => setTimeout(r, 50)));
  const text = div.textContent!;
  const heading = div.querySelector("h3")?.textContent;
  act(() => root.unmount());
  return { text, heading };
}

test("a Codex agent's terminal-only commands go last under one heading, each described, a reason only when it's its own", async () => {
  const { text, heading } = await render("codex");
  assert.equal(heading, "Terminal only");
  const [working, terminal] = text.split("Terminal only");
  assert.ok(working.includes("/tidyCodexTidy the imports") && working.includes("/clear") && !working.includes("/diff"), working);
  for (const said of ["/diffShow the git diff", "/vimToggle Vim mode", "/compactSummarize itIt compacts on its own."]) assert.ok(terminal.includes(said), `${said}: ${terminal}`);
  assert.ok(!text.includes(ONLY), "the shared reason isn't on each row");
});

test("a Claude Code agent's list keeps its order, tags and reasons", async () => {
  const { text, heading } = await render("");
  assert.equal(heading, undefined);
  assert.ok(text.endsWith(`/clearLoftClear the context/compactterminal onlyIt compacts on its own./diffterminal only${ONLY}/vimterminal only${ONLY}/tidyClaude CodeTidy the imports`), text);
});
