// The Project page in jsdom, with `api` stubbed: the Overview shows what the repo drawer did, a panel that fails says so
// with Try again while the others keep working, and the header's Settings button opens the Project settings.
import { after, afterEach, before, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { createServer, type ViteDevServer } from "vite";
import { act, createElement as h } from "react";

const dom = new JSDOM("<!doctype html><body></body>", { url: "http://localhost/projects/harbor", pretendToBeVisual: true });
Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true });
for (const k of ["HTMLElement", "Node", "Event", "requestAnimationFrame", "cancelAnimationFrame"]) Object.assign(globalThis, { [k]: (dom.window as any)[k] });
Object.assign(globalThis, { EventSource: class { addEventListener() {} removeEventListener() {} close() {} } });

let vite: ViteDevServer;
before(async () => {
  vite = await createServer({ logLevel: "silent", appType: "custom", server: { middlewareMode: true, hmr: false } });
});
after(() => vite.close());
// Also after a test that failed: a queue row left mounted ticks each second, and the run would never end.
const mounted: (() => unknown)[] = [];
afterEach(async () => {
  for (const unmount of mounted.splice(0)) await unmount();
});

const repo = {
  name: "harbor", path: "~/projects/harbor", branch: "main", remote: "git@github.com:octo/harbor.git", github: "octo/harbor",
  ahead: 2, behind: 0, staged: 0, modified: 1, untracked: 0, stashes: 0, branches: 3, total_commits: 400, last_commit: null,
  daily: Array(182).fill(1), languages: [["TypeScript", 71], ["Swift", 18]], contributors: [],
  sites: [{ name: "harbor-preview", url: "http://box:20261", description: null, group: null, private: false }], error: null,
};

const noHistory = { runs: 0, lost: { slot_ms: null, project_ms: null, lock_ms: null, unrecorded_ms: 0, cancelled_ms: 0, again_ms: 0 }, flaky: [], usual: {} };

async function render(path: string, stub: (api: any) => void, go?: (to: (path: string) => Promise<void>) => void) {
  const { createRoot } = await import("react-dom/client");
  const { api } = await vite.ssrLoadModule("/src/lib/api.ts");
  for (const k of Object.keys(api)) api[k] = () => Promise.resolve(null);
  // Another project too, for a page that moves to it: the list is shared by every page, so every test has it.
  api.repos = () => Promise.resolve([repo, { ...repo, name: "kiln", path: "~/projects/kiln", github: "octo/kiln", remote: "git@github.com:octo/kiln.git" }]);
  api.tasks = () => Promise.resolve([]);
  api.deliverySummaries = () => Promise.resolve([]);
  api.github = () => Promise.resolve({ harbor: { slug: "octo/harbor", stars: 1, forks: 0, watchers: 0, default_branch: "main", description: "A small chat app with voice notes.", error: null,
    pulls: [{ number: 212, title: "Voice notes in chat", author: "dev-agent", url: "https://github.com/octo/harbor/pull/212", draft: false, labels: [], comments: 0, created_at: "", updated_at: new Date().toISOString() }], issues: [] } });
  api.projectActions = () => Promise.resolve({ project: "harbor", repo: null, why: "Not on GitHub." });
  api.loftCiRecipe = () => Promise.resolve({ on: false, file: "loft-ci.toml", why: "harbor has no Loft CI: there's no loft-ci.toml on `main`.", ask_lead: null });
  api.loftCiQueue = () => Promise.resolve({ ci_slots: 1, running: [], waiting: [] });
  api.loftCiHistory = () => Promise.resolve(noHistory);
  stub(api);
  const { createMemoryRouter, RouterProvider } = await vite.ssrLoadModule("/test/withRouter.ts");
  const { default: ProjectPage } = await vite.ssrLoadModule("/src/pages/ProjectPage.tsx");
  const div = document.body.appendChild(document.createElement("div"));
  const router = createMemoryRouter([{ path: "/projects/:name", element: h(ProjectPage) }], { initialEntries: [path] });
  go?.(async (to) => {
    await act(async () => router.navigate(to));
    await act(async () => new Promise((r) => setTimeout(r, 20)));
  });
  const root = createRoot(div);
  mounted.push(() => act(() => root.unmount()));
  await act(async () => root.render(h(RouterProvider, { router })));
  await act(async () => new Promise((r) => setTimeout(r, 20)));
  return div;
}

test("the Overview shows the project's details, and a failed panel offers Try again while the others work", async () => {
  let fail = true;
  const div = await render("/projects/harbor", (api) => {
    api.activity = () =>
      fail
        ? Promise.reject(new Error("git log failed"))
        : Promise.resolve({ commits: [{ hash: "a1c9f2e00", subject: "Record button states", author: "Rosa", login: "rosa-lima", timestamp: Date.now() / 1000 - 2400, insertions: null, deletions: null }],
            contributors: [{ name: "Rosa", login: "rosa-lima", commits: 96, last: Date.now() / 1000 - 2400, daily: Array(182).fill(0) }] });
  });
  const text = () => div.textContent ?? "";
  for (const s of ["harbor", "A small chat app with voice notes.", "Open repository", "Settings", "main", "~1 modified", "harbor-preview", "Pull requests · 1", "Voice notes in chat", "TypeScript", "No Delivery is running.", "Not on GitHub."]) {
    assert.ok(text().includes(s), `shows ${s}`);
  }
  assert.match(text(), /Couldn't read the commits: git log failed/);
  assert.equal(div.querySelectorAll('[aria-label="Loading the commits"]').length, 0, "not busy once they fail");
  assert.match(text(), /Couldn't read the contributors: git log failed/);
  const retry = [...div.querySelectorAll("button")].find((b) => b.textContent === "Try again")!;
  assert.ok(retry, "Try again");
  fail = false;
  await act(async () => retry.click());
  await act(async () => new Promise((r) => setTimeout(r, 20)));
  assert.doesNotMatch(text(), /Couldn't read/);
  assert.match(text(), /Record button states/);
  assert.match(text(), /rosa-lima · a1c9f2e/);
});

test("Recent commits shows a skeleton while the commits load, then the commits", async () => {
  let answer!: (v: unknown) => void;
  const div = await render("/projects/harbor", (api) => {
    api.activity = () => new Promise((r) => (answer = r));
  });
  // #936: the skeleton tells a screen reader the list is loading, as the #926 dialogs do.
  assert.ok(div.querySelector('[aria-busy="true"][aria-label="Loading the commits"] .skeleton'), "a busy skeleton while the commits load");
  await act(async () => answer({ commits: [{ hash: "b2d0e1f00", subject: "Ship the waveform", author: "Rosa", login: "rosa-lima", timestamp: Date.now() / 1000 - 60, insertions: null, deletions: null }], contributors: [] }));
  await act(async () => new Promise((r) => setTimeout(r, 20)));
  assert.equal(div.querySelectorAll('[aria-label="Loading the commits"], [aria-busy="true"]').length, 0, "not busy once they load");
  assert.match(div.textContent ?? "", /Ship the waveform/);
});

test("the header shows Settings, then Open repository, and no Overview / Settings switch", async () => {
  const div = await render("/projects/harbor", () => {});
  const actions = [...div.querySelectorAll("header a")].map((a) => [a.textContent?.trim(), a.getAttribute("href")]);
  assert.deepEqual(actions, [["Settings", "/projects/harbor/settings/delivery"], ["Open repository", "https://github.com/octo/harbor"]]);
  assert.equal(div.querySelector('nav[aria-label="Project page"]'), null, "no Overview / Settings switch");
  assert.doesNotMatch(div.textContent ?? "", /Overview/);
});

/** The Loft CI panel: the section whose eyebrow says so. */
const loftCiPanel = (div: HTMLElement) => [...div.querySelectorAll("section")].find((s) => s.querySelector(".eyebrow")?.textContent === "Loft CI")!;

test("the Loft CI panel shows it on, the recipe that counts with each command's timeout, and the project's CI mode", async () => {
  const recipe = { has_recipe: true, loft_ci: true, mode: "loft_ci", file: "loft-ci.toml", branch: "main", prepare: [{ name: "install", run: "pnpm install --frozen-lockfile", timeout: "10m" }], check: [{ name: "lint", run: "pnpm lint", timeout: "5m" }, { name: "test", run: "pnpm test", timeout: "20m" }] };
  let answer = recipe as Record<string, unknown>;
  const div = await render("/projects/harbor", (api) => {
    api.loftCiRecipe = () => Promise.resolve(answer);
  });
  const panel = loftCiPanel(div);
  assert.equal(panel.querySelector("[data-loft-ci]")?.textContent, "on");
  const text = panel.textContent ?? "";
  assert.match(text, /CI recipe on main · loft-ci\.toml/);
  assert.match(text, /Prepare/i);
  assert.deepEqual([...panel.querySelectorAll("[data-loft-ci-step]")].map((r) => [...r.children].map((c) => c.textContent)), [["install", "pnpm install --frozen-lockfile", "–", "10m"], ["lint", "pnpm lint", "–", "5m"], ["test", "pnpm test", "–", "20m"]]);
  assert.equal(panel.querySelector("[data-ci-mode-line]")?.textContent, "CI mode: Loft CI. GitHub runs once, on the ready PR. Change");
  assert.equal(panel.querySelector("[data-loft-ci-paths]"), null, "checks that always run have no second line");
  const change = [...panel.querySelectorAll("a")].find((a) => a.textContent === "Change")!;
  assert.equal(change.getAttribute("href"), "/projects/harbor/settings/delivery", "Change opens Project settings › Delivery");
  assert.equal(panel.querySelectorAll("input, [role=switch]").length, 0, "no toggle on the panel");

  // A check with paths says them on a second line, whole.
  answer = { ...recipe, check: [recipe.check[0], { ...recipe.check[1], paths: ["backend/**", "Cargo.lock"] }] };
  const byPath = loftCiPanel(await render("/projects/harbor", (api) => (api.loftCiRecipe = () => Promise.resolve(answer))));
  assert.deepEqual([...byPath.querySelectorAll("[data-loft-ci-paths]")].map((e) => [e.closest("[data-loft-ci-step]")!.getAttribute("data-loft-ci-step"), e.textContent]), [["test", "only for backend/**, Cargo.lock"]]);

  // Waiting for GitHub's CI on every ticket too; and a recipe that isn't valid says what's wrong in place of its commands.
  answer = { ...recipe, mode: "loft_ci_and_github" };
  const again = await render("/projects/harbor", (api) => (api.loftCiRecipe = () => Promise.resolve(answer)));
  assert.match(loftCiPanel(again).textContent ?? "", /CI mode: Loft CI and GitHub\. Each ticket also waits for GitHub's CI\./);
  answer = { has_recipe: true, loft_ci: true, mode: "loft_ci", file: "loft-ci.toml", invalid: "loft-ci.toml on `main` isn't a valid CI recipe: missing field `timeout`" };
  const bad = loftCiPanel(await render("/projects/harbor", (api) => (api.loftCiRecipe = () => Promise.resolve(answer))));
  assert.match(bad.querySelector("[data-loft-ci-invalid]")?.textContent ?? "", /isn't a valid CI recipe: missing field timeout/);
  assert.equal(bad.querySelectorAll("[data-loft-ci-step]").length, 0);
  // TOML's error is several lines, a caret under the column: they stay lines, and the branch stays on the top line.
  const why = "loft-ci.toml on `main` isn't a valid CI recipe: TOML parse error at line 1, column 1\n  |\n1 | [[check]]\n  | ^^^^^^^^^\nmissing field `run`";
  answer = { has_recipe: true, loft_ci: true, mode: "loft_ci", file: "loft-ci.toml", branch: "main", invalid: why };
  const toml = loftCiPanel(await render("/projects/harbor", (api) => (api.loftCiRecipe = () => Promise.resolve(answer))));
  assert.match(toml.textContent ?? "", /CI recipe on main · loft-ci\.toml/);
  const shown = toml.querySelector("[data-loft-ci-invalid]")!;
  assert.match(shown.querySelector("p")?.textContent ?? "", /^loft-ci\.toml on main isn't a valid CI recipe: TOML parse error at line 1, column 1$/);
  assert.equal(shown.querySelector("pre")?.textContent, "  |\n1 | [[check]]\n  | ^^^^^^^^^\nmissing field `run`");
});

test("on without a recipe the Loft CI panel waits for one and asks the Lead now; off it says where to turn it on", async () => {
  const sent: [string, string][] = [];
  let send!: () => void;
  const waiting = { has_recipe: false, loft_ci: true, mode: "loft_ci", file: "loft-ci.toml", why: "no recipe", ask_lead: { agent_id: "lead-1", agent_name: "Harbor Lead", message: "Set up Loft CI for harbor" } };
  const div = await render("/projects/harbor", (api) => {
    api.loftCiRecipe = () => Promise.resolve(waiting);
    api.send = (id: string, text: string) => {
      sent.push([id, text]);
      return new Promise<void>((r) => (send = r));
    };
  });
  const panel = loftCiPanel(div);
  assert.equal(panel.querySelector("[data-loft-ci]")?.textContent, "waiting for a recipe");
  assert.match(panel.textContent ?? "", /harbor has no CI recipe yet\. Until it applies, tickets wait for GitHub's CI\./);
  assert.match(panel.textContent ?? "", /If no one asks first, the next Delivery starts with Harbor Lead proposing it\./);
  assert.equal(panel.querySelector("[data-ci-mode-line]")?.textContent, "CI mode: Loft CI. GitHub runs once, on the ready PR. Change");
  const ask = panel.querySelector<HTMLButtonElement>("[data-ask-lead-recipe]")!;
  assert.equal(ask.textContent, "Ask Harbor Lead now");
  await act(async () => ask.click());
  assert.deepEqual(sent, [["lead-1", "Set up Loft CI for harbor"]]);
  assert.match(panel.querySelector("[data-ask-lead-recipe]")?.className ?? "", /animate-breathe/, "it breathes while it sends");
  await act(async () => send());
  await act(async () => new Promise((r) => setTimeout(r, 20)));
  assert.match(panel.textContent ?? "", /Sent to Harbor Lead · open its chat/);
  assert.equal([...panel.querySelectorAll("a")].find((a) => a.textContent === "Sent to Harbor Lead · open its chat")?.getAttribute("href"), "/agents/lead-1");

  // No Lead: how to add a recipe, in the button's place.
  const alone = loftCiPanel(await render("/projects/harbor", (api) => (api.loftCiRecipe = () => Promise.resolve({ ...waiting, ask_lead: null }))));
  assert.match(alone.textContent ?? "", /Add loft-ci\.toml to the base branch: docs\/loft-ci\.md has its format\./);
  assert.equal(alone.querySelector("[data-ask-lead-recipe]"), null);

  // Off without a recipe in At the end: it doesn't say every ticket waits for GitHub's CI, and asks no one.
  const off = loftCiPanel(await render("/projects/harbor", (api) => (api.loftCiRecipe = () => Promise.resolve({ has_recipe: false, loft_ci: false, mode: "at_the_end", file: "loft-ci.toml", why: "no recipe" }))));
  assert.equal(off.querySelector("[data-loft-ci]")?.textContent, "off");
  assert.match(off.textContent ?? "", /Off: Loft runs no CI recipe for harbor\. Turn it on in the CI mode\./);
  assert.equal(off.querySelector("[data-ci-mode-line]")?.textContent, "CI mode: At the end. No CI per ticket; GitHub runs once, on the ready PR. Change");
  assert.doesNotMatch(off.textContent ?? "", /every ticket|Loft ignores/);
  assert.equal(off.querySelector("[data-ask-lead-recipe]"), null, "turning it on is in Project settings");

  // Off with a recipe in the repo: Loft ignores it, and shows none of it.
  const ignored = loftCiPanel(await render("/projects/harbor", (api) => (api.loftCiRecipe = () => Promise.resolve({ has_recipe: true, loft_ci: false, mode: "per_ticket", file: "loft-ci.toml", branch: "main", prepare: [], check: [{ name: "test", run: "pnpm test", timeout: "20m" }] }))));
  assert.match(ignored.textContent ?? "", /Loft ignores loft-ci\.toml while off\./);
  assert.equal(ignored.querySelectorAll("[data-loft-ci-step]").length, 0);
  assert.equal(ignored.querySelector("[data-ci-mode-line]")?.textContent, "CI mode: GitHub per ticket. Each ticket waits for GitHub's CI. Change");
});

test("what was sent to one project's Lead never shows on another project's page (#703)", async () => {
  const asks: Record<string, object> = {
    harbor: { agent_id: "lead-1", agent_name: "Harbor Lead", message: "Set up Loft CI for harbor" },
    kiln: { agent_id: "lead-2", agent_name: "Kiln Lead", message: "Set up Loft CI for kiln" },
  };
  let to!: (path: string) => Promise<void>;
  const div = await render(
    "/projects/harbor",
    (api) => {
      api.loftCiRecipe = (project: string) => Promise.resolve({ has_recipe: false, loft_ci: true, mode: "loft_ci", file: "loft-ci.toml", why: "no recipe", ask_lead: asks[project] });
      api.send = () => Promise.resolve();
    },
    (go) => (to = go),
  );
  await act(async () => loftCiPanel(div).querySelector<HTMLButtonElement>("[data-ask-lead-recipe]")!.click());
  await act(async () => new Promise((r) => setTimeout(r, 20)));
  assert.match(loftCiPanel(div).textContent ?? "", /Sent to Harbor Lead/);
  await to("/projects/kiln");
  const panel = loftCiPanel(div);
  assert.doesNotMatch(panel.textContent ?? "", /Sent to/);
  assert.equal(panel.querySelector("[data-ask-lead-recipe]")?.textContent, "Ask Kiln Lead now");
});

test("the Loft CI panel starts with the project's own runs in the queue and leads to the whole queue in Settings", async () => {
  const run = (o: object) => ({ kind: "ticket", number: 417, title: "Retry queue for offline edits", issue_id: "i-417", started_at: null, queue: null, ...o });
  const place = (position: number, m: number) => ({ position, in_line: "", wait: "slot", text: "Waits for a CI slot.", starts_at: new Date(Date.now() + m * 60_000 - 5000).toISOString() });
  let queue: object = {
    ci_slots: 1,
    running: [run({ id: "a", project: "harbor", started_at: new Date(Date.now() - 372_000).toISOString() })],
    waiting: [run({ id: "b", project: "kiln", number: 9, title: "Another project's", queue: place(1, 2) }), run({ id: "c", project: "harbor", number: 421, title: "Show the sync state", issue_id: "i-421", queue: place(2, 3) })],
  };
  const div = await render("/projects/harbor", (api) => (api.loftCiQueue = () => Promise.resolve(queue)));
  const panel = loftCiPanel(div);
  const now = () => panel.querySelector("[data-loft-ci-now]");
  const rows = [...now()!.querySelectorAll("li a")].map((a) => [...[...a.children].map((c) => c.textContent!.replace(/ \d+s$/, "")), a.getAttribute("href")]);
  assert.deepEqual(rows, [
    ["Running", "#417 Retry queue for offline edits", "6m", "/issues/i-417"],
    ["Place 2", "#421 Show the sync state", "in about 3 min", "/issues/i-421"],
  ], "only its own, without its name, each at its place in the whole line");
  const link = () => [...panel.querySelectorAll("a")].filter((a) => a.textContent === "See the whole line →");
  assert.deepEqual(link().map((a) => [a.getAttribute("href"), !!a.closest("[data-loft-ci-now]")]), [["/settings/mac#loft-ci", true]]);
  const mode = panel.querySelector("[data-ci-mode-line]")!;
  assert.ok(now()!.compareDocumentPosition(mode) & dom.window.Node.DOCUMENT_POSITION_FOLLOWING, "above the rest of the panel");

  // Its runs end: that part goes, and the link moves to the foot.
  queue = { ci_slots: 1, running: [run({ id: "b", project: "orbit" })], waiting: [] };
  const { announce } = await vite.ssrLoadModule("/src/lib/events.ts");
  await act(async () => announce({ type: "loft_ci" }));
  await act(async () => new Promise((r) => setTimeout(r, 20)));
  assert.equal(now() === null, true, "that part goes");
  assert.equal(link().length, 1);
  assert.ok(mode.compareDocumentPosition(link()[0]) & dom.window.Node.DOCUMENT_POSITION_FOLLOWING, "at the panel's foot");
});

const recipeOn = { has_recipe: true, loft_ci: true, mode: "loft_ci", file: "loft-ci.toml", branch: "main", prepare: [{ name: "install", run: "pnpm install", timeout: "10m" }], check: [{ name: "lint", run: "pnpm lint", timeout: "5m" }, { name: "test", run: "pnpm test", timeout: "20m" }] };
const lastDays = (div: HTMLElement) => loftCiPanel(div).querySelector<HTMLElement>("[data-loft-ci-history]")!;

test("the recipe shows each command's usual time beside its limit, or a dash until 3 CI runs passed", async () => {
  const some = loftCiPanel(await render("/projects/harbor", (api) => {
    api.loftCiRecipe = () => Promise.resolve(recipeOn);
    api.loftCiHistory = () => Promise.resolve({ ...noHistory, runs: 4, usual: { install: 18_000, lint: 41_900, test: 540_000, gone: 1000 } });
  }));
  const steps = (panel: HTMLElement) => [...panel.querySelectorAll("[data-loft-ci-step]")].map((r) => [...r.children].slice(2).map((c) => c.textContent));
  assert.deepEqual(steps(some), [["18s", "10m"], ["41s", "5m"], ["9m", "20m"]]);
  assert.deepEqual([...some.querySelectorAll(".eyebrow")].map((e) => e.textContent).slice(1, 5), ["Prepare", "usual", "limit", "Check"]);
  assert.equal(some.querySelector("[data-loft-ci-no-usual]"), null);
  const few = loftCiPanel(await render("/projects/harbor", (api) => (api.loftCiRecipe = () => Promise.resolve(recipeOn))));
  assert.deepEqual(steps(few), [["–", "10m"], ["–", "5m"], ["–", "20m"]]);
  assert.equal(few.querySelector("[data-loft-ci-no-usual]")?.textContent, "The usual time shows after 3 CI runs that passed.");
  // Not read: nothing says there's none.
  const unread = loftCiPanel(await render("/projects/harbor", (api) => {
    api.loftCiRecipe = () => Promise.resolve(recipeOn);
    api.loftCiHistory = () => Promise.reject(new Error("no database"));
  }));
  assert.deepEqual(steps(unread), [["", "10m"], ["", "5m"], ["", "20m"]]);
  assert.equal(unread.querySelector("[data-loft-ci-no-usual]"), null);
});

test("the last 30 days sit after the recipe and before the CI mode: the time lost by what took it, in fixed colours", async () => {
  const div = await render("/projects/harbor", (api) => {
    api.loftCiRecipe = () => Promise.resolve(recipeOn);
    api.loftCiHistory = () => Promise.resolve({ ...noHistory, runs: 42, lost: { slot_ms: 72 * 60_000, project_ms: 0, lock_ms: null, cancelled_ms: 24 * 60_000, again_ms: 17 * 60_000, unrecorded_ms: 31 * 60_000 } });
  });
  const days = lastDays(div);
  assert.equal(days.querySelector(".eyebrow")?.textContent, "Last 30 days · 42 CI runs");
  const step = loftCiPanel(div).querySelector("[data-loft-ci-step]")!, mode = loftCiPanel(div).querySelector("[data-ci-mode-line]")!;
  assert.ok(step.compareDocumentPosition(days) & 4 && days.compareDocumentPosition(mode) & 4, "recipe, last 30 days, CI mode");
  assert.match(days.textContent!, /Time lost2h 24m/);
  assert.deepEqual([...days.querySelectorAll("[data-split-part]")].map((l) => l.textContent), ["Waiting for a CI slot1h 12m", "Cancelled runs24m", "Runs done again17m", "Waiting, reason not recorded31m"], "a part with no time, or not recorded, isn't there");
  assert.deepEqual([...days.querySelector("[data-split-bar]")!.children].map((s) => s.className), ["bg-chart-1", "bg-chart-4", "bg-chart-5", "bg-chart-other"], "each keeps its colour");
  assert.doesNotMatch(days.textContent!, /Flaky checks/);
});

test("with no CI run in 30 days, or nothing lost and nothing flaky, the last 30 days say so", async () => {
  const none = lastDays(await render("/projects/harbor", () => {}));
  assert.equal(none.textContent, "Last 30 daysNo CI run in the last 30 days. The time lost and the flaky checks show here once there are some.");
  const fine = lastDays(await render("/projects/harbor", (api) => (api.loftCiHistory = () => Promise.resolve({ ...noHistory, runs: 12 }))));
  assert.equal(fine.textContent, "Last 30 days · 12 CI runsNo time lost and no flaky check.");
});

test("a read of the last 30 days that fails offers Try again, with the recipe still there", async () => {
  let fail = true;
  const div = await render("/projects/harbor", (api) => {
    api.loftCiRecipe = () => Promise.resolve(recipeOn);
    api.loftCiHistory = () => (fail ? Promise.reject(new Error("no database")) : Promise.resolve({ ...noHistory, runs: 1 }));
  });
  assert.match(lastDays(div).textContent!, /Couldn't read the last 30 days: no database/);
  assert.equal(loftCiPanel(div).querySelectorAll("[data-loft-ci-step]").length, 3);
  fail = false;
  await act(async () => [...lastDays(div).querySelectorAll("button")].find((b) => b.textContent === "Try again")!.click());
  assert.equal(lastDays(div).textContent, "Last 30 days · 1 CI runNo time lost and no flaky check.");
});

test("a flaky check opens its runs, and a run opens its details there, a deleted log saying so", async () => {
  const ago = (days: number) => new Date(Date.now() - days * 86_400_000).toISOString();
  const read: string[] = [];
  const div = await render("/projects/harbor", (api) => {
    api.loftCiHistory = () => Promise.resolve({ ...noHistory, runs: 9, flaky: [
      { name: "backend", runs: [{ id: "r1", sha: "c19f04aaa", at: ago(9), kind: "ticket", number: 417 }, { id: "r2", sha: "e07b1d4aa", at: ago(19), kind: "final_review", number: 402 }, { id: "r3", sha: "7be20d1aa", at: ago(20), kind: "other", number: null }] },
      { name: "web", runs: [{ id: "r1", sha: "c19f04aaa", at: ago(9), kind: "ticket", number: 417 }] },
    ] });
    api.loftCiRun = (id: string) => {
      read.push(id);
      const c = { phase: "check", name: "backend", run: "cargo test", timeout: "45m", duration_ms: 542_000, log: "", log_deleted: true };
      return Promise.resolve({ run: { id, project: "harbor", sha: "c19f04aaa", state: "passed", ended_at: ago(9), duration_ms: 860_000, flaky: ["backend"], first: [{ ...c, state: "failed" }], commands: [{ ...c, state: "passed" }] } });
    };
  });
  const days = lastDays(div);
  const click = (b: Element | null | undefined) => act(async () => (b as HTMLButtonElement).click());
  const checks = [...days.querySelectorAll("[data-loft-ci-flaky-check]")];
  assert.deepEqual(checks.map((c) => c.textContent), ["backend3 times", "webonce"]);
  assert.ok(checks.every((c) => c.querySelector(".text-warn")));
  assert.equal(days.querySelector("[data-loft-ci-lost]"), null);

  await click(checks[0].querySelector("button"));
  const runs = [...checks[0].querySelectorAll("[data-loft-ci-flaky-run]")];
  assert.deepEqual(runs.map((r) => r.textContent), ["#417 c19f04a9d ago", "Final review #402 e07b1d419d ago", "7be20d120d ago"]);
  assert.deepEqual(read, [], "a run is read once it's open");

  await click(runs[0].querySelector("button"));
  assert.equal(read[0], "r1");
  const run = runs[0].querySelector("[data-loft-ci-run]")!;
  assert.match(run.textContent!, /passed · flaky.*Ran twice: backend failed, then passed on the retry from scratch\./);
  await click(run.querySelector("[data-loft-ci-command]"));
  assert.equal(run.querySelector("[data-loft-ci-log]")?.textContent, "backendIts log was deleted after 7 days.");
  await click(runs[0].querySelector("button"));
  assert.equal(runs[0].querySelector("[data-loft-ci-run]"), null, "a second click closes it");
});
