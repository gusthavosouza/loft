// Disk writes (#1271, #854) and SSD wear (#856): the This Mac menu's line, and Settings → Disk's breakdown of the disk's total, its last 7
// days and the warning's line, in jsdom with `api` stubbed. Where the server can't read them (null) none of it shows.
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
  // An hour before the real clock: the components render with it, so "since …" holds on any date.
  since: new Date(Date.now() - 3600_000).toISOString(),
  day: { total: 96e9, loft: 3.4e9, agents: 21e9, top: [{ id: "a1", name: "Kiln Dev", bytes: 12e9 }, { id: "a2", name: null, bytes: 5e9 }, { id: "a3", name: "Kiln QA", bytes: 3e9 }], loft_ci: [{ project: "loft", bytes: 8e9 }, { project: "work/kiln", bytes: 1.6e9 }], unattributed: 62e9 },
  days: [{ date: "2026-12-20", total: 90e9, loft: 3e9, agents: 20e9, loft_ci: 9e9, unattributed: 58e9 }, { date: "2026-12-19", total: 312e9, loft: 5e9, agents: 200e9, loft_ci: 40e9, unattributed: 67e9 }],
  line_gb: 250,
  default_line_gb: 250,
  wear: null as import("../src/lib/api.ts").SsdWear | null,
};
const WEAR = { used_percent: 7, written: 22e12, projection: { years: 4.04, at_least: false, bytes_per_day: 200e9, days: 7 }, warn_years: 5 };

async function render(el: ReactNode) {
  const div = document.body.appendChild(document.createElement("div"));
  const root = createRoot(div);
  await act(async () => root.render(h(MemoryRouter as any, {}, el)));
  await flush();
  return { div, rerender: (el: ReactNode) => act(async () => root.render(h(MemoryRouter as any, {}, el))), unmount: () => act(() => root.unmount()) };
}

test("the line is the disk's total in 24 h, or since when Loft started reading after that", () => {
  const old = { ...WRITES, since: at(15).toISOString().replace("2026", "2025") };
  assert.deepEqual(lib.dayLine(old, at(15)), ["96 GB", "in 24 h"]);
  assert.equal(lib.dayLabel(old, at(15)), "Last 24 h");
  const late = { ...WRITES, since: at(14, 2).toISOString() };
  assert.match(lib.dayLine(late, at(15)).join(" "), /^96 GB since 2:02\sPM$/);
  assert.match(lib.dayLabel(late, at(15)), /^Since 2:02\sPM$/);
});

test("a day of the history is Today or its weekday and date, and is over the line only past it", () => {
  assert.equal(lib.dateLabel("2026-12-20", at(0), "en-US"), "Today");
  assert.equal(lib.dateLabel("2026-12-19", at(0), "en-US"), "Sat, Dec 19");
  assert.deepEqual([250e9, 251e9].map((t) => lib.overLine(WRITES, t)), [false, true]);
  assert.equal(lib.overLine({ ...WRITES, line_gb: 0 }, 900e9), false, "off");
});

test("the This Mac menu's line leads to the breakdown, and there is none where the server can't read writes", async () => {
  const { DiskWritesRow } = await vite.ssrLoadModule("/src/components/DiskWritesRow.tsx");
  api.diskWrites = async () => WRITES;
  const shown = await render(h(DiskWritesRow, { onOpen() {} }));
  const a = shown.div.querySelector<HTMLAnchorElement>("a[data-disk-writes]")!;
  assert.equal(a.getAttribute("href"), "/settings/mac#disk-writes");
  assert.match(a.textContent!, /^Disk writes96 GB since .+$/);
  assert.equal(a.querySelector(".font-mono")!.textContent, "96 GB", "the number is in mono, as the menu's others");
  shown.unmount();
  api.diskWrites = async () => null;
  const none = await render(h(DiskWritesRow, { onOpen() {} }));
  assert.equal(none.div.innerHTML, "");
  none.unmount();
});

const props = { idleHours: 4, onIdleHours() {}, buildDays: 3, savedBuildDays: 3, onBuildDays() {}, cloneDays: 7, savedCloneDays: 7, onCloneDays() {}, transcriptDays: 14, savedTranscriptDays: 14, onTranscriptDays() {}, notesMb: 500, onNotesMb() {}, loftGb: 30, onLoftGb() {}, writesGb: null, savedWritesGb: null, onWritesGb() {} };
const unfold = (div: Element) => act(async () => [...div.querySelectorAll("button")].find((b) => b.textContent === "Automatic cleanup settings")!.click());

test("Settings → Disk breaks the disk's total down: Loft itself, the agents, the top ones to their chats, Loft CI by project, and the rest not attributed", async () => {
  api.diskWrites = async () => WRITES;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { div, unmount } = await render(h(DiskSettings, props));
  const row = div.querySelector('#disk-writes [data-disk-row="Disk writes"]')!;
  assert.ok(row, "anchored for the menu's line and the Needs you item");
  assert.match(row.textContent!, /96 GB since /, "the value is the whole disk's, over the same 24 h as the list (here since Loft started reading)");
  const rows = [...row.querySelectorAll("[data-writes-row]")].map((r) => [r.getAttribute("data-writes-row"), r.textContent, r.querySelector("a")?.getAttribute("href") ?? null]);
  assert.deepEqual(rows, [
    ["loft", "Loft itself3.4 GB", null],
    ["agents", "Agents21 GB", null],
    ["a1", "Kiln Dev12 GB", "/agents/a1"],
    ["a2", "A deleted agent5.0 GB", null],
    ["a3", "Kiln QA3.0 GB", "/agents/a3"],
    ["others", "Other agents1.0 GB", null],
    ["ci:loft", "Loft CI · loft8.0 GB", "/projects/loft"],
    ["ci:work/kiln", "Loft CI · work/kiln1.6 GB", "/projects/work%2Fkiln"],
    ["unattributed", "Not attributed · other programs, swap62 GB", null],
  ]);
  const names = [...row.querySelectorAll("[data-writes-row] .truncate")].map((n) => n.getAttribute("title"));
  assert.deepEqual(names, ["Loft itself", "Agents", "Kiln Dev", "A deleted agent", "Kiln QA", "Other agents", "Loft CI · loft", "Loft CI · work/kiln", "Not attributed · other programs, swap"], "a cut-off name shows in full on hover");
  assert.ok(row.querySelector('[data-writes-row="ci:loft"] .truncate')!.classList.contains("text-fg"), "beside Loft and the agents, not under them");
  assert.match(row.textContent!, / · the parts are approximate/);
  const days = [...row.querySelectorAll("[data-writes-day]")].map((d) => d.textContent!);
  assert.equal(days.length, 2);
  assert.match(days[0], /90 GB$/);
  assert.match(days[1], /19.* · over the warning312 GB$/, "past the 250 GB line");
  unmount();
});

test("a new line saved marks the days over it at once, and 0 saved marks none", async () => {
  api.diskWrites = async () => WRITES;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { div, rerender, unmount } = await render(h(DiskSettings, props));
  const marked = () => [...div.querySelectorAll("[data-writes-day]")].filter((d) => d.textContent!.includes("over the warning")).map((d) => d.getAttribute("data-writes-day"));
  assert.deepEqual(marked(), ["2026-12-19"]);
  // Typed and not saved yet: the server's line is still the old one.
  api.diskWrites = async () => ({ ...WRITES, line_gb: 80 });
  await rerender(h(DiskSettings, { ...props, writesGb: 80 }));
  assert.deepEqual(marked(), ["2026-12-19"]);
  await rerender(h(DiskSettings, { ...props, writesGb: 80, savedWritesGb: 80 }));
  assert.deepEqual(marked(), ["2026-12-20", "2026-12-19"]);
  api.diskWrites = async () => ({ ...WRITES, line_gb: 0 });
  await rerender(h(DiskSettings, { ...props, writesGb: 0, savedWritesGb: 0 }));
  assert.deepEqual(marked(), []);
  unmount();
});

test("the warning's line follows Loft's total in the cleanup settings, half the disk by default, 0 turns it off, and a refusal shows", async () => {
  api.diskWrites = async () => WRITES;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const typed: (number | null)[] = [];
  const { div, unmount } = await render(h(DiskSettings, { ...props, onWritesGb: (v: number | null) => typed.push(v) }));
  await unfold(div);
  const labels = [...div.querySelectorAll("label")];
  assert.deepEqual(labels.slice(-2).map((l) => l.textContent), ["Warn when Loft's total passes (GB)", "Warn when the disk writes of a day pass (GB)"]);
  const label = labels.at(-1)!;
  const input = dom.window.document.getElementById(label.htmlFor) as HTMLInputElement;
  assert.equal(input.min, "0");
  assert.equal(input.value, "250");
  assert.match(label.closest(".space-y-1\\.5")!.textContent!, /Needs you shows the total and its parts\. 0 turns it off\./);
  const set = Object.getOwnPropertyDescriptor(dom.window.HTMLInputElement.prototype, "value")!.set!;
  const type = (el: HTMLInputElement, v: string) => act(async () => {
    set.call(el, v);
    el.dispatchEvent(new dom.window.Event("input", { bubbles: true }));
  });
  await type(input, "0");
  assert.deepEqual(typed, [0]);
  unmount();
  // The user's own line shows, and typing the default goes back to it.
  const own = await render(h(DiskSettings, { ...props, writesGb: 80, onWritesGb: (v: number | null) => typed.push(v) }));
  await unfold(own.div);
  const field = own.div.querySelector<HTMLInputElement>('input[max="100000"][min="0"]')!;
  assert.equal(field.value, "80");
  await type(field, "250");
  assert.deepEqual(typed, [0, null]);
  own.unmount();
  const bad = await render(h(DiskSettings, { ...props, writesGb: 1.5 }));
  assert.equal(bad.div.querySelector(".text-bad")!.textContent, "The disk writes warning must be a whole number of GB from 0 (off) to 100000");
  bad.unmount();
});

test("the years left are never rounded up, and at 0 % they are \"More than\"", () => {
  const text = (years: number, at_least = false) => lib.yearsText({ years, at_least, bytes_per_day: 1, days: 7 });
  assert.deepEqual([4.99, 5, 9.99, 84.9, 0.04, 0].map((y) => text(y)), ["4.9 years", "5.0 years", "9.9 years", "84 years", "Under 0.1 years", "Past its rated life"]);
  assert.equal(text(84.9, true), "More than 84 years");
  assert.deepEqual([1, 3].map(lib.rateDays), ["last day", "last 3 days"]);
});

test("SSD wear shows the years left at the 7 days' rate with the drive's two numbers, and the line of a day is gone", async () => {
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const show = async (wear: typeof WRITES.wear, more = {}, line_gb = WRITES.line_gb) => {
    api.diskWrites = async () => ({ ...WRITES, wear, line_gb });
    const r = await render(h(DiskSettings, { ...props, ...more }));
    await unfold(r.div);
    const row = r.div.querySelector('#ssd-wear [data-disk-row="SSD wear"]')!;
    return { ...r, row, rows: [...row.querySelectorAll("[data-wear-row]")].map((l) => l.textContent) };
  };
  const hasLine = (div: Element) => [...div.querySelectorAll("label")].some((l) => l.textContent!.includes("disk writes of a day"));

  // A refused line can't hold the fold open or show: nothing takes it here.
  const under = await show(WEAR, { writesGb: NaN });
  assert.match(under.row.textContent!, /4\.0 years left/);
  assert.ok(under.row.querySelector(".text-warn"), "under 5 years");
  assert.deepEqual(under.rows, ["Rated life used7%", "Written since new22 TB", "Written a day, last 7 days200 GB"]);
  assert.doesNotMatch(under.row.textContent!, /less than 7 days/);
  assert.equal(hasLine(under.div), false);
  assert.equal(under.div.querySelector(".text-bad"), null);
  assert.doesNotMatch(under.div.querySelector("#disk-writes")!.textContent!, /over the warning/, "312 GB in a day warns no more");
  under.unmount();

  const fresh = await show({ ...WEAR, used_percent: 0, projection: { years: 84.7, at_least: true, bytes_per_day: 71e9, days: 3 } });
  assert.match(fresh.row.textContent!, /More than 84 years left/);
  assert.equal(fresh.row.querySelector(".text-warn"), null);
  assert.equal(fresh.rows[0], "Rated life used0%");
  assert.equal(fresh.rows[2], "Written a day, last 3 days71 GB");
  assert.match(fresh.row.textContent!, /less than 7 days of Disk writes yet: the projection goes by the days it has\./);
  fresh.unmount();

  const first = await show({ ...WEAR, projection: null });
  assert.match(first.row.textContent!, /Projection after a day of readings/);
  assert.equal(first.rows.length, 2);
  first.unmount();

  const none = await show(null);
  assert.match(none.row.textContent!, /Not available.*Needs you warns by the day's total instead\./);
  assert.deepEqual(none.rows, []);
  assert.equal(hasLine(none.div), true, "the line of a day still counts");
  none.unmount();

  // The line at 0 is off: Needs you warns about nothing, and the row doesn't say it does.
  const off = await show(null, {}, 0);
  assert.match(off.row.textContent!, /Not available.*Loft can't read this disk's own health record\.$/);
  assert.doesNotMatch(off.row.textContent!, /by the day's total/);
  assert.equal(hasLine(off.div), true, "the line can be turned on again");
  off.unmount();

  const past = await show({ ...WEAR, projection: { ...WEAR.projection, years: 0 } });
  assert.match(past.row.textContent!, /Past its rated life/);
  assert.doesNotMatch(past.row.textContent!, /life left/);
  past.unmount();
});

test("Needs you tags a drive wearing out Disk, and Open SSD wear is its primary action", async () => {
  const { kindTag, opensPrimary } = await vite.ssrLoadModule("/src/lib/needsYou.ts");
  assert.deepEqual(kindTag("ssd_wear"), { label: "Disk", tone: "warn" });
  assert.equal(opensPrimary("ssd_wear"), true);
});

test("where the server can't read writes, Settings → Disk has neither the row nor the warning, nor its refusal", async () => {
  api.diskWrites = async () => null;
  const { DiskSettings } = await vite.ssrLoadModule("/src/pages/DiskSettings.tsx");
  const { div, unmount } = await render(h(DiskSettings, { ...props, writesGb: NaN }));
  await unfold(div);
  assert.equal(div.querySelector("#disk-writes"), null);
  assert.ok(![...div.querySelectorAll("label")].some((l) => l.textContent!.includes("disk writes of a day")));
  assert.equal(div.querySelector(".text-bad"), null);
  unmount();
});
