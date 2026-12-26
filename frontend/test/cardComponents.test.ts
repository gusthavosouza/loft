// The pull requests, issue card and quote Components in a chat reply (#1143): an agent placed them with `show`, and
// Chat draws today's cards from the message's meta, with no extra guessed card for what it placed.
import { after, before, beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h, type ReactNode } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "MouseEvent", "localStorage", "matchMedia", "getComputedStyle"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} }, ResizeObserver: class { observe() {} unobserve() {} disconnect() {} } });

const task = (id: string, o: object) => ({
  id, title: id, description: "", labels: ["ticket"], owner: "", state: "open", github: null, kind: "work", status: "in_progress", priority: "normal",
  project: "shop", agent_id: null, parent_id: null, depends_on: [], due_at: null, created_by: "user", note: "", summary: "", error: "",
  created_at: "", updated_at: "", started_at: null, completed_at: null, ...o,
});
const TICKET = task("t-128", { title: "Refund webhooks retry on a 5xx", github: { repo: "Kiln/Shop", number: 128, url: "", state: "open", updated_at: "" } });

let calls: { method: string; url: string }[] = [];
globalThis.fetch = (async (url: string, init?: RequestInit) => {
  calls.push({ method: init?.method ?? "GET", url });
  const body = url.endsWith("/api/issues") ? [TICKET] : /\/api\/(agents|repos|deliveries\/summary)$/.test(url) ? [] : {};
  return new Response(JSON.stringify(body), { status: 200 });
}) as typeof fetch;
beforeEach(() => (calls = []));

let vite: ViteDevServer;
let MessageRow: (p: object) => ReactNode;
let PrsContext: any;
let MemoryRouter: (p: object) => ReactNode;
let createRoot: typeof import("react-dom/client").createRoot;
before(async () => {
  ({ createRoot } = await import("react-dom/client"));
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
  ({ MessageRow } = await vite.ssrLoadModule("/src/pages/agents/Chat.tsx"));
  ({ PrsContext } = await vite.ssrLoadModule("/src/pages/agents/TaggedPrs.tsx"));
  ({ MemoryRouter } = await vite.ssrLoadModule("/test/withRouter.ts"));
});
after(() => vite.close());

const dev = { id: "dev", name: "Kiln Dev", avatar: { svg: "" }, role: "dev", project: "shop" };
const noop = () => {};

// Tracked and checked just now, however long Vite takes to start, so no row asks the server to catch up.
const pr = (number: number, more: object = {}) => ({
  id: `p${number}`, agent_id: "dev", slug: "kiln/shop", number, title: `Title ${number}`, url: `https://github.com/kiln/shop/pull/${number}`,
  state: "open", draft: false, mergeable: true, mergeable_state: "clean", head_ref: `b${number}`, base_ref: "main",
  checked_at: "9999-01-01T00:00:00Z", checks: null, labels: [], merge_method: "squash", merge_methods: ["squash"],
  additions: 5, deletions: 2, changed_files: 1, commits: 1, comments: 0, behind_by: 0, merged_by: null, merged_at: null, closed_at: null, error: null,
  ...more,
});
const TRACKED = [pr(41), pr(42), pr(43, { draft: true })];
const link = (n: number, repo = "kiln/shop") => `https://github.com/${repo}/pull/${n}`;

/** A reply whose text ends with each Component's text version, as the backend stores it. */
function reply(text: string, components: { name: string; data: object; text?: string }[]) {
  const list = components.map((c) => ({ text: `TEXT VERSION ${c.name}`, ...c }));
  const content = [text, ...list.map((c) => c.text)].filter(Boolean).join("\n\n");
  return { id: 1, agent_id: "dev", role: "assistant", kind: "text", content, meta: { components: list }, created_at: "2026-12-09T14:14:00Z" };
}

function draw(m: object, prs: object[] = TRACKED) {
  const div = document.body.appendChild(document.createElement("div"));
  const row = h(MessageRow, { m, agent: dev, agents: [dev], grill: null, onClearWith: async () => {}, onReply: noop, onCopy: noop, onJump: noop });
  act(() => createRoot(div).render(h(MemoryRouter, null, h(PrsContext.Provider, { value: prs }, row))));
  return div;
}

const settle = () => act(() => new Promise((r) => setTimeout(r, 100)));
const click = (el: Element) => act(() => void el.dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true })));
const toggles = (div: Element) => [...div.querySelectorAll("button[aria-expanded]")].map((b) => b.getAttribute("aria-label"));

test("pull requests are drawn in the agent's order, an untracked one as a plain row, with Merge on each tracked row", async () => {
  const div = draw(reply("Three are up, plus one in another repo:", [{ name: "pull_requests", data: { pull_requests: [link(43), link(41), link(42), link(9, "kiln/api")] } }]));
  assert.ok(!div.textContent!.includes("TEXT VERSION"), "the text version isn't printed");
  assert.match(div.textContent!, /Pull requests4/, "the head counts every row, the untracked one too");
  assert.deepEqual(toggles(div), ["Show pull request #43", "Show pull request #41", "Show pull request #42"], "the agent's order, not the merge order, and no position");
  assert.equal(div.querySelector("button[aria-expanded]")!.firstElementChild!.tagName.toLowerCase(), "svg", "no position column: the chevron comes first");
  // #1159: a tracked row's `#number title` is its link, and there's no "Open on GitHub".
  const titled = div.querySelector(`a[href="${link(41)}"]`)!;
  assert.equal(titled.textContent, "#41 Title 41");
  assert.equal(titled.getAttribute("target"), "_blank");
  click(div.querySelector('[aria-label="Show pull request #41"]')!);
  assert.ok(!div.textContent!.includes("Open on GitHub"));
  const plain = div.querySelector(`a[href="${link(9, "kiln/api")}"]`)!;
  assert.equal(plain.textContent, "Open pull request", "#1159's wording, not the URL or \"Open on GitHub\"");
  assert.equal(plain.getAttribute("target"), "_blank");
  assert.match(plain.parentElement!.textContent!, /^kiln\/api#9/);
  // On a phone the link drops under the reference instead of shrinking out of reach.
  assert.ok(plain.parentElement!.className.includes("flex-wrap"), "the plain row wraps");
  assert.ok(plain.className.includes("max-w-full"), "the link keeps at most a whole line");
  assert.equal(div.querySelectorAll("button[aria-label^=Merge]").length, 3, "no Merge on the untracked row");
  assert.equal((div.querySelector('[aria-label="Merge #43"]') as HTMLButtonElement).disabled, true, "a draft can't merge");
  // Merge works as today: confirm, then the merge call.
  click(div.querySelector('[aria-label="Merge #41"]')!);
  click(div.querySelector('[aria-label="Confirm squash of #41"]')!);
  await settle();
  assert.deepEqual(calls.filter((c) => c.method === "POST").map((c) => c.url), ["/api/pull-requests/p41/merge"]);
});

test("one tracked pull request is its full card; one untracked is a plain row in the list", () => {
  const one = draw(reply("Up:", [{ name: "pull_requests", data: { pull_requests: [link(41)] } }]));
  assert.ok(one.querySelector('[aria-label="Refresh pull request status"]'), "the full card");
  assert.equal(toggles(one).length, 0, "not a list row");
  const none = draw(reply("Up:", [{ name: "pull_requests", data: { pull_requests: [link(9, "kiln/api")] } }]));
  assert.match(none.textContent!, /Pull requests1kiln\/api#9Open pull request/);
});

test("a pull request the reply places gets no guessed card too; one it only names still does", () => {
  const div = draw(reply("Merge #41 first, then #42.", [{ name: "pull_requests", data: { pull_requests: [link(41)] } }]));
  const titles = (n: number) => div.textContent!.split(`Title ${n}`).length - 1;
  assert.equal(titles(41), 1, "#41 once, as the placed card");
  assert.equal(titles(42), 1, "#42 still gets its guessed card");
  assert.equal(div.querySelectorAll('[aria-label="Refresh pull request status"]').length, 2, "two full cards: placed #41, guessed #42");
  const plain = draw(reply("Merge #41 first, then #42.", []));
  assert.deepEqual(toggles(plain), ["Show pull request #41, 1st to merge", "Show pull request #42, 2nd to merge"], "without show, today's guessed card");
});

test("an issue is drawn as its card, by its Loft link or the GitHub link it mirrors; an unknown one as a plain row", async () => {
  const loft = draw(reply("They belong to this ticket:", [{ name: "issue", data: { url: "/issues/t-128" } }]));
  const gh = draw(reply("They belong to this ticket:", [{ name: "issue", data: { url: "https://github.com/kiln/shop/issues/128" } }]));
  const unknown = draw(reply("And this one:", [{ name: "issue", data: { url: "https://github.com/kiln/api/issues/7" } }]));
  await settle();
  for (const div of [loft, gh]) {
    assert.ok(div.querySelector('[data-issue-card="t-128"]'), div.innerHTML);
    assert.equal(div.querySelector('[data-issue-card] a')!.getAttribute("href"), "/issues/t-128", "the card opens the issue");
    assert.ok(!div.textContent!.includes("TEXT VERSION"));
  }
  assert.equal(unknown.querySelector("[data-issue-card]"), null);
  assert.match(unknown.textContent!, /kiln\/api#7Open issue/);
  assert.equal(unknown.querySelector("a")!.getAttribute("href"), "https://github.com/kiln/api/issues/7");
});

test("an issue the reply places gets no guessed card too; without show the link still gets one", async () => {
  const placed = draw(reply("See [the ticket](/issues/t-128).", [{ name: "issue", data: { url: "https://github.com/kiln/shop/issues/128" } }]));
  const guessed = draw(reply("See [the ticket](/issues/t-128).", []));
  await settle();
  assert.equal(placed.querySelectorAll("[data-issue-card]").length, 1);
  assert.equal(guessed.querySelectorAll("[data-issue-card]").length, 1);
});

test("a quote shows who said it and where, the where as its link; it isn't a button and never jumps", () => {
  const div = draw(reply("I followed what the Lead asked for:", [{ name: "quote", data: { text: "Retry three times.", by: "Kiln Lead", where: "in #128", link: "/issues/t-128" } }]));
  const fig = div.querySelector("figure")!;
  assert.equal(fig.querySelector("figcaption")!.textContent, "Kiln Lead · in #128");
  assert.equal(fig.querySelector("figcaption a")!.getAttribute("href"), "/issues/t-128");
  assert.ok(!fig.querySelector("figcaption span")!.className.includes("truncate"), "the caption wraps on a phone, never cuts where");
  assert.equal(fig.querySelector("blockquote")!.textContent, "Retry three times.");
  assert.equal(fig.querySelector("button"), null, "nothing to click when it fits");
  assert.ok(fig.className.includes("w-full"));
  // A Loft path goes through the router (no page load); an https link opens in a new tab.
  const path = fig.querySelector("figcaption a")!;
  assert.equal(path.getAttribute("target"), null);
  assert.equal(path.dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true, cancelable: true, button: 0 })), false, "the router takes the click");
  const web = draw(reply("", [{ name: "quote", data: { text: "x", by: "Lead", where: "on GitHub", link: "https://github.com/kiln/shop/issues/128" } }]));
  assert.equal(web.querySelector("figcaption a")!.getAttribute("target"), "_blank");
  assert.equal(web.querySelector("figcaption a")!.getAttribute("rel"), "noopener noreferrer");
  // An issue Loft doesn't know, by its Loft path: its plain row's link goes through the router too.
  const unknown = draw(reply("", [{ name: "issue", data: { url: "/issues/gone-1" } }]));
  const row = unknown.querySelector('a[href="/issues/gone-1"]')!;
  assert.equal(row.getAttribute("target"), null);
  assert.equal(row.dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true, cancelable: true, button: 0 })), false);
  // A link Loft can't open safely leaves "where" as plain text.
  const bad = draw(reply("", [{ name: "quote", data: { text: "x", by: "Lead", where: "here", link: "javascript:alert(1)" } }]));
  assert.equal(bad.querySelector("figcaption a"), null);
  assert.equal(bad.querySelector("figcaption")!.textContent, "Lead · here");
  // #1171: a browser reads `\` as `/` and drops tabs and newlines, so each of these would open //evil.example.
  for (const link of ["/\\evil.example/x", "/\\/evil.example", "/\t/evil.example", "/\n/evil.example", "/issues/a\x7f"]) {
    const sneaky = draw(reply("", [{ name: "quote", data: { text: "x", by: "Lead", where: "here", link } }]));
    assert.equal(sneaky.querySelector("figcaption a"), null, JSON.stringify(link));
    assert.equal(sneaky.querySelector("figcaption")!.textContent, "Lead · here");
  }
});

test("a quote past 6 lines shows Show all, which opens it in place", () => {
  const proto = dom.window.HTMLElement.prototype as any;
  Object.defineProperty(proto, "scrollHeight", { configurable: true, get() { return this.tagName === "BLOCKQUOTE" && this.className.includes("line-clamp-6") ? 300 : 0; } });
  try {
    const div = draw(reply("", [{ name: "quote", data: { text: "a long quote", by: "Lead" } }]));
    const words = div.querySelector("blockquote")!;
    assert.ok(words.className.includes("line-clamp-6"));
    const more = [...div.querySelectorAll("button")].find((b) => b.textContent === "Show all")!;
    assert.ok(more.className.includes("msg-act"));
    click(more);
    assert.ok(!div.querySelector("blockquote")!.className.includes("line-clamp-6"), "opened in place");
    assert.ok(![...div.querySelectorAll("button")].some((b) => b.textContent === "Show all"), "no Show less");
  } finally {
    delete proto.scrollHeight;
  }
});

test("data the web can't draw shows its text version as chat text", () => {
  const div = draw(reply("Here:", [{ name: "pull_requests", data: { pull_requests: ["#41"] }, text: "- #41 as text" }, { name: "quote", data: { text: 3 }, text: "> three" }]));
  assert.match(div.querySelector(".prose-chat")!.textContent!, /#41 as text/);
  assert.match(div.querySelector(".prose-chat")!.textContent!, /three/);
  assert.equal(div.querySelector("figure"), null);
});
