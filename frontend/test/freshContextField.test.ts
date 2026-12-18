// The Inspector's Fresh context field in jsdom: a Lead that coordinates sees it again, saying it compacts, not clears (#1251).
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Element", "Node", "Event"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} } });

let vite: ViteDevServer;
let Inspector: (p: object) => ReactNode;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ Inspector } = await vite.ssrLoadModule("/src/pages/agents/Inspector.tsx"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
});
after(() => vite.close());

const base = { id: "a1", name: "Lead", builtin: false, avatar: { svg: "<svg viewBox=\"0 0 100 100\"></svg>" }, personality: "", prompt: "", model: "sonnet", effort: "", group: "team", projects: [], permission_mode: "auto", fresh_context: "above_80k" };
/** The Fresh context field's label and hint for `agent`, and the setting it shows; with `role`, once the draft's role is that. */
function field(agent: object, role?: string) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  act(() => root.render(h(MemoryRouter, null, h(Inspector, { agent: { ...base, ...agent }, groups: ["team"], projects: [], perms: [], lastOfTeam: false, onCleared: () => {} }))));
  if (role) {
    const roles = [...div.querySelectorAll("select")].find((s) => [...s.options].some((o) => o.value === "lead"))!;
    act(() => {
      roles.value = role;
      roles.dispatchEvent(new dom.window.Event("change", { bubbles: true }));
    });
  }
  const label = [...div.querySelectorAll("label, span, div")].find((e) => /^(Fresh context for each Delivery ticket|Compact context before a run)$/.test(e.textContent?.trim() ?? ""));
  const select = [...div.querySelectorAll("select")].find((s) => [...s.options].some((o) => o.value === "above_80k"));
  const text = div.textContent ?? "";
  act(() => root.unmount());
  div.remove();
  return { label: label?.textContent?.trim(), value: select?.value, text };
}

test("a Lead that coordinates sees the setting as compacting", () => {
  const f = field({ role: "lead", fresh_context_applies: false });
  assert.equal(f.label, "Compact context before a run");
  assert.equal(f.value, "above_80k");
  assert.match(f.text, /compacts its context instead of clearing it/);
});

test("a Dev, and a Lead that builds the tickets, keep the Fresh context field", () => {
  for (const agent of [{ role: "dev", fresh_context_applies: true }, { role: "lead", fresh_context_applies: true }]) {
    const f = field(agent);
    assert.equal(f.label, "Fresh context for each Delivery ticket", agent.role);
    assert.doesNotMatch(f.text, /compacts its context/);
  }
});

test("a Dev being made Lead shows no context field until it's saved", () => {
  const f = field({ role: "dev", fresh_context_applies: true }, "lead");
  assert.equal(f.label, undefined);
  assert.equal(f.value, undefined);
  assert.doesNotMatch(f.text, /Loft clears its context|compacts its context/);
});

test("a Codex Lead that coordinates shows no context field: Codex compacts on its own", () => {
  const f = field({ role: "lead", fresh_context_applies: false, harness: "codex", model: "" });
  assert.equal(f.label, undefined);
  assert.equal(f.value, undefined);
  assert.doesNotMatch(f.text, /Loft clears its context|compacts its context/);
  assert.equal(field({ role: "lead", fresh_context_applies: true, harness: "codex", model: "" }).label, "Fresh context for each Delivery ticket", "a Codex Lead that builds");
});
