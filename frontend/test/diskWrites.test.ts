// Disk writes (#1271): the This Mac menu's line, and Settings → Disk's breakdown for the last 24 h and the warning's
// line, in jsdom with `api` stubbed. Where the server doesn't read them (null: Linux, Windows) none of it shows.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/settings", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "KeyboardEvent", "CustomEvent", "localStorage", "matchMedia"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} disconnect() {} } });
globalThis.fetch = (async () => new Response(JSON.stringify({ platform: "macos", features: [] }), { status: 200 })) as typeof fetch;

let vite: ViteDevServer;
let api: any;
let lib: typeof import("../src/lib/diskWrites.ts");
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ api } = await vite.ssrLoadModule("/src/lib/api.ts"));
  lib = (await vite.ssrLoadModule("/src/lib/diskWrites.ts")) as typeof lib;
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
  api.workspaces = () => new Promise(() => {});
  api.cleanLog = () => new Promise(() => {});
});
after(() => vite.close());

const flush = () => act(async () => {});
const at = (h: number, m = 0) => new Date(2026, 11, 20, h, m);
const WRITES = {
  since: at(1).toISOString(),
  today: { loft: 2.1e9, agents: 1.8e9 },
  day: { loft: 3.4e9, agents: 21e9, top: [{ id: "a1", name: "Kiln Dev", bytes: 12e9 }, { id: "a2", name: null, bytes: 5e9 }, { id: "a3", name: "Kiln QA", bytes: 3e9 }], disk: 96e9 },
};

async function render(el: ReactNode) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, {}, el)));
  await flush();
  return { div, unmount: () => act(() => root.unmount()) };
}

test("the line says today from midnight, or since when Loft started reading after it", () => {
  const w = { ...WRITES, since: new Date(at(0).getTime() - 3600_000).toISOString() };
  assert.equal(lib.writesLine(w, at(15)), "Loft wrote 2.1 GB today · agents 1.8 GB");
  assert.equal(lib.dayLabel({ ...w, since: new Date(at(0).getTime() - 30 * 3600_000).toISOString() }, at(15)), "Last 24 h");
  const late = { ...WRITES, since: at(14, 2).toISOString() };
  assert.match(lib.writesLine(late, at(15)), /^Loft wrote 2\.1 GB since 2:02\sPM · agents 1\.8 GB$/);
  assert.match(lib.dayLabel(late, at(15)), /^Since 2:02\sPM$/);
});

test("the This Mac menu's line leads to the breakdown, and there is none where the server doesn't read writes", async () => {
  const { DiskWritesRow } = await vite.ssrLoadModule("/src/components/DiskWritesRow.tsx");
  api.diskWrites = async () => WRITES;
  const shown = await render(h(DiskWritesRow, { onOpen() {} }));
  const a = shown.div.querySelector<HTMLAnchorElement>("a[data-disk-writes]")!;
  assert.equal(a.getAttribute("href"), "/settings/mac#disk-writes");
  assert.match(a.textContent!, /^Disk writesLoft wrote 2\.1 GB (today|since .+) · agents 1\.8 GB$/);
  shown.unmount();
  api.diskWrites = async () => null;
  const none = await render(h(DiskWritesRow, { onOpen() {} }));
  assert.equal(none.div.innerHTML, "");
  none.unmount();
});

const props = { idleHours: 4, onIdleHours() {}, buildDays: 3, savedBuildDays: 3, onBuildDays() {}, cloneDays: 7, savedCloneDays: 7, onCloneDays() {}, transcriptDays: 14, savedTranscriptDays: 14, onTranscriptDays() {}, notesMb: 500, onNotesMb() {}, loftGb: 30, onLoftGb() {}, writesGb: 50, onWritesGb() {} };
const unfold = (div: Element) => act(async () => [...div.querySelectorAll("button")].find((b) => b.textContent === "Automatic cleanup settings")!.click());

test("Settings → Disk breaks the last 24 h down: Loft itself, the top agents to their chats, the others, then the whole disk", async () => {
  api.diskWrites = async () => WRITES;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { div, unmount } = await render(h(DiskSettings, props));
  const row = div.querySelector('#disk-writes [data-disk-row="Disk writes"]')!;
  assert.ok(row, "anchored for the menu's line and the Needs you item");
  const rows = [...row.querySelectorAll("[data-writes-row]")].map((r) => [r.getAttribute("data-writes-row"), r.textContent, r.querySelector("a")?.getAttribute("href") ?? null]);
  assert.deepEqual(rows, [
    ["loft", "Loft itself3.4 GB", null],
    ["a1", "Kiln Dev12 GB", "/agents/a1"],
    ["a2", "A deleted agent5.0 GB", null],
    ["a3", "Kiln QA3.0 GB", "/agents/a3"],
    ["others", "Other agents1.0 GB", null],
    ["disk", "Whole disk · every app96 GB", null],
  ]);
  unmount();
});

test("the warning's line follows Loft's total in the cleanup settings, 50 GB by default, 0 turns it off, and a refusal shows", async () => {
  api.diskWrites = async () => WRITES;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const typed: number[] = [];
  const { div, unmount } = await render(h(DiskSettings, { ...props, onWritesGb: (v: number) => typed.push(v) }));
  await unfold(div);
  const labels = [...div.querySelectorAll("label")];
  assert.deepEqual(labels.slice(-2).map((l) => l.textContent), ["Warn when Loft's total passes (GB)", "Warn when Loft and its agents write more than (GB in 24 h)"]);
  const label = labels.at(-1)!;
  const input = dom.window.document.getElementById(label.htmlFor) as HTMLInputElement;
  assert.equal(input.min, "0");
  assert.equal(input.value, "50");
  assert.match(label.closest(".space-y-1\\.5")!.textContent!, /Needs you names the top writer\. 0 turns it off\./);
  const set = Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    set.call(input, "0");
    input.dispatchEvent(new dom.window.Event("input", { bubbles: true }));
  });
  assert.deepEqual(typed, [0]);
  unmount();
  const bad = await render(h(DiskSettings, { ...props, writesGb: 1.5 }));
  assert.equal(bad.div.querySelector(".text-bad")!.textContent, "The disk writes warning must be a whole number of GB from 0 (off) to 100000");
  bad.unmount();
});

test("where the server doesn't read writes, Settings → Disk has neither the row nor the warning, nor its refusal", async () => {
  api.diskWrites = async () => null;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { div, unmount } = await render(h(DiskSettings, { ...props, writesGb: NaN }));
  await unfold(div);
  assert.equal(div.querySelector("#disk-writes"), null);
  assert.ok(![...div.querySelectorAll("label")].some((l) => l.textContent!.includes("write more than")));
  assert.equal(div.querySelector(".text-bad"), null);
  unmount();
});
