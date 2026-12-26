// Run with `pnpm test` (Node's own test runner; Node strips the types).
import { test } from "node:test";
import type { Loses, RepoLoses } from "../src/lib/api.ts";
import assert from "node:assert/strict";
import { afterSafeCheck, anywayIntro, anywayLines, anywayOffer, cleanProgress, statusTone, unticksAfter, chosenRows, tickable, canCheck, checkedLock, cleanState, filterClean, inBatches, initialTicks, selectable, unlockToCheck, cleanLineText, cleanNow, followLog, gitCheckText, oneLine, sizesAge, userClean, withSizes } from "../src/lib/clean.ts";

const item = (o: Partial<{ label: string; blocked: string; opens: boolean; ticked: boolean; to_check: boolean; path: string; doubt: boolean; loses: Loses | null }> = {}) => ({
  agent: "a", path: "/s/a/loft", rel: "loft", name: "loft", kind: "clone" as const, bytes: 1, changed: "", command: "rm -rf /s/a/loft",
  label: "", note: "", warning: "", ticked: false, blocked: "", opens: false, doubt: false, loses: null as Loses | null, ...o,
});

/** What a Check found a clone loses: one repo, with `o` in it. */
const loses = (o: Partial<RepoLoses> = {}, lends = false): Loses => ({
  repos: [{ repo: "", commits: [], files: [], files_count: 0, stashes: 0, tags: [], ignored: [], worktrees: [], unreachable: null, unchecked: null, ...o }],
  lends,
});

test("log lines read past tense, like their header", () => {
  const line = { agent: "a", path: "/s/a/old", rel: "old", bytes: 2_200_000_000, error: null, command: "rm -rf /s/a/old" };
  assert.equal(cleanLineText(line), "Removed /s/a/old (2.2 GB)");
  assert.equal(cleanLineText({ ...line, error: "Permission denied" }), "failed /s/a/old: Permission denied");
});

test("a Delete anyway's log line says what was lost, or why nothing was deleted", () => {
  const line = { agent: "a", path: "/s/a/kiln-2", rel: "kiln-2", bytes: 729_000_000, error: null, command: "rm -rf /s/a/kiln-2", anyway: "4 commits (fix/retry-backoff, main), 2 uncommitted files, 1 stash, ignored .env.local" };
  assert.equal(cleanLineText(line), "Deleted anyway kiln-2 (729 MB): lost 4 commits (fix/retry-backoff, main), 2 uncommitted files, 1 stash, ignored .env.local");
  const refused = { ...line, rel: "kiln", bytes: 0, anyway: "", error: "the Check now finds 1 commit not pushed on main, which you didn't confirm. Look at it in Clean and delete anyway again." };
  assert.equal(cleanLineText(refused), "Not deleted: kiln: the Check now finds 1 commit not pushed on main, which you didn't confirm. Look at it in Clean and delete anyway again.");
});

test("Simulator device and process lines say what was done to which one", () => {
  const line = { agent: "a", path: "/sim/U", rel: "Loft Dev 93543007", bytes: 2_000_000_000, error: null, command: "xcrun simctl delete U", done: "Deleted Simulator device" };
  assert.equal(cleanLineText(line), "Deleted Simulator device Loft Dev 93543007 (2.0 GB)");
  assert.equal(cleanLineText({ ...line, rel: "Loft Dev (Loft)", bytes: 0, done: "Shut down Simulator device" }), "Shut down Simulator device Loft Dev (Loft)");
  assert.equal(cleanLineText({ ...line, bytes: 0, error: "busy" }), "failed: Deleted Simulator device Loft Dev 93543007: busy");
  assert.equal(cleanLineText({ ...line, path: "pid 42", rel: "node vite --port 20070", bytes: 0, command: "kill 42", done: "Stopped process" }), "Stopped process node vite --port 20070");
});

test("the daily sweep's git cleanup line says what it freed, nothing too, or why it stopped", () => {
  const gc = { agent: "a", path: "/s/a/loft", rel: "loft", bytes: 0, error: null, command: "git -C /s/a/loft gc", done: "Cleaned up git in" };
  assert.equal(cleanLineText({ ...gc, bytes: 367e6 }), "Cleaned up git in loft (367 MB)");
  assert.equal(cleanLineText(gc), "Cleaned up git in loft (0 bytes)");
  assert.equal(cleanLineText({ ...gc, error: "stopped after 5 min: past its time limit" }), "failed: Cleaned up git in loft: stopped after 5 min: past its time limit");
});

test("a name keeps to its one line in Copy commands", () => {
  assert.equal(oneLine("Deleted agent \nrm -r ~\r\t\u0085x"), "Deleted agent rm -r ~x");
  assert.equal(oneLine("Loft Dev"), "Loft Dev");
});

test("only a clone or worktree at the top of a workspace gets Check", () => {
  assert.equal(canCheck(item(), 0), true);
  assert.equal(canCheck({ ...item(), kind: "worktree" }, 0), true);
  assert.equal(canCheck({ ...item(), kind: "folder" }, 0), false);
  assert.equal(canCheck(item(), 1), false);
});

test("a check reads as its sign and lines", () => {
  assert.equal(gitCheckText({ state: "safe", lines: ["Clean, all pushed: safe to delete", "the agent clones it again on its next ticket"] }), "✅ Clean, all pushed: safe to delete · the agent clones it again on its next ticket");
  assert.equal(gitCheckText({ state: "unsafe", lines: ["2 commits not pushed (main)", "Uncommitted changes (1 file)"] }), "⚠️ 2 commits not pushed (main) · Uncommitted changes (1 file)");
  assert.equal(gitCheckText({ state: "unknown", lines: ["Can't check: unusual git config"] }), "❔ Can't check: unusual git config");
});

test("status says Working, why a row is locked, or Deletable", async () => {
  const { cleanStatus, cleanType } = await import("../src/lib/clean.ts");
  assert.deepEqual(cleanStatus(item({ blocked: "Working" }), 0), { text: "Working", locked: true });
  assert.deepEqual(cleanStatus(item({ blocked: "symlink" }), 0), { text: "Locked: symlink", locked: true });
  assert.deepEqual(cleanStatus(item({ opens: true, note: "Clean, all pushed: safe to delete" }), 0), { text: "Deletable", locked: false }, "a main clone git says is safe");
  assert.deepEqual(cleanStatus(item({ opens: true, blocked: "1 commit not pushed (main)" }), 0), { text: "Locked: 1 commit not pushed (main)", locked: true });
  assert.deepEqual(cleanStatus(item({ label: "main clone of loft", opens: true }), 0), { text: "Kept: main clone of loft", locked: true });
  const doubt = "Can't confirm 1 commit is pushed (detached HEAD) · Couldn't ask GitHub: run gh auth login";
  assert.deepEqual(cleanStatus(item({ blocked: doubt, doubt: true }), 0), { text: `❔ ${doubt}`, locked: true }, "a doubt, not a loss");
  assert.deepEqual(cleanStatus(item({ blocked: `${doubt} · 1 tag not pushed (v1)` }), 0), { text: `Locked: ${doubt} · 1 tag not pushed (v1)`, locked: true }, "with work it is sure of, locked");
  assert.deepEqual(cleanStatus(item(), 0), { text: "Deletable", locked: false });
  assert.equal(cleanType(item()), "git clone");
  assert.equal(cleanType({ ...item(), kind: "build" }), "build output");
  assert.equal(cleanType({ ...item(), kind: "mockups" }), "spec mockups");
  assert.equal(cleanType({ ...item(), kind: "derived" }), "Xcode DerivedData");
  // A spec's mockups, locked while its spec is open.
  assert.deepEqual(cleanStatus({ ...item({ blocked: "spec #40 in progress" }), kind: "mockups" as const, agent: "" }, 0), { text: "Locked: spec #40 in progress", locked: true });
});

test("Loft CI's checkout is its own type, Loft's row: deletable but unticked during a Delivery, locked while a CI run uses it (#708)", async () => {
  const { cleanStatus, cleanType, cleanOwner, filterClean, initialTicks, DISK_CATEGORIES } = await import("../src/lib/clean.ts");
  const checkout = { ...item({ ticked: true }), kind: "loft_ci" as const, agent: "", name: "Loft CI checkout of kiln", rel: "loft-ci/checkouts/kiln-1a2b3c4d", path: "/d/loft-ci/checkouts/kiln-1a2b3c4d", category: "loft_ci" };
  const during = { ...checkout, path: "/d/loft-ci/checkouts/app-5e6f7a8b", ticked: false, label: "Delivery of app under way" };
  const used = { ...checkout, path: "/d/loft-ci/checkouts/web-9c0d1e2f", ticked: false, blocked: "a CI run is using it" };
  assert.equal(cleanType(checkout), "Loft CI checkout");
  assert.equal(cleanOwner([], checkout.agent), "Loft");
  assert.deepEqual(cleanStatus(checkout, 0), { text: "Deletable", locked: false });
  assert.deepEqual(cleanStatus(during, 0), { text: "Deletable", locked: false }, "Disposable: the user may delete it during a Delivery");
  assert.deepEqual(cleanStatus(used, 0), { text: "Locked: a CI run is using it", locked: true });
  assert.deepEqual([...initialTicks([checkout, during, used])], [checkout.path], "ticked only with no Delivery under way");
  assert.deepEqual(filterClean([checkout, { ...item(), category: "clones" }], { agent: "", type: "", category: "loft_ci", deletable: false }).map((i) => i.name), ["Loft CI checkout of kiln"]);
  assert.equal(DISK_CATEGORIES.loft_ci, "Loft CI");
});

test("a CI run's CI output is its own type in the Loft CI category, deletable but unticked while its ticket is open (#859)", async () => {
  const { cleanStatus, cleanType, cleanOwner, filterClean, initialTicks } = await import("../src/lib/clean.ts");
  const output = { ...item({ ticked: true }), kind: "ci_output" as const, agent: "", name: "CI output of kiln", rel: "loft-ci/outputs/7f3a", path: "/d/loft-ci/outputs/7f3a", category: "loft_ci" };
  const open = { ...output, path: "/d/loft-ci/outputs/9b1c", ticked: false, label: "CI run of #41, still open" };
  assert.equal(cleanType(output), "CI output");
  assert.equal(cleanOwner([], output.agent), "Loft");
  assert.deepEqual(cleanStatus(open, 0), { text: "Deletable", locked: false });
  assert.deepEqual([...initialTicks([output, open])], [output.path]);
  assert.equal(filterClean([output, { ...item(), category: "clones" }], { agent: "", type: "CI output", category: "loft_ci", deletable: false }).length, 1);
});

test("an agent's Simulator device is its own type, a filter value of its own, unticked and locked while the agent works", async () => {
  const { cleanStatus, cleanType, filterClean, initialTicks, cleanLineText } = await import("../src/lib/clean.ts");
  const device = { ...item({ note: "Erases its data; the device stays." }), kind: "device" as const, agent: "qa", name: "Kiln QA (Loft)", rel: "Kiln QA (Loft)", path: "/sim/A1", command: "xcrun simctl erase A1" };
  const working = { ...device, agent: "dev", name: "Kiln Dev (Loft)", path: "/sim/B2", blocked: "Working" };
  assert.equal(cleanType(device), "Simulator device");
  const all = { agent: "", type: "", category: "", deletable: false };
  const rows = [device, working, { ...item(), name: "loft" }];
  assert.deepEqual([...new Set(rows.map(cleanType))], ["Simulator device", "git clone"], "the Type filter offers it");
  assert.deepEqual(filterClean(rows, { ...all, type: "Simulator device" }).map((i) => i.name), ["Kiln QA (Loft)", "Kiln Dev (Loft)"]);
  assert.deepEqual(cleanStatus(device, 0), { text: "Deletable", locked: false });
  assert.deepEqual(cleanStatus(working, 0), { text: "Working", locked: true });
  assert.equal(initialTicks([device, working]).size, 0, "unticked at first");
  const erased = { agent: "qa", path: "/sim/A1", rel: "Kiln QA (Loft)", bytes: 4.88e9, error: null, command: "xcrun simctl erase A1", done: "Erased Simulator device" };
  assert.equal(cleanLineText(erased), "Erased Simulator device Kiln QA (Loft) (4.9 GB)");
});

test("an agent's transcripts are one row of their own type, a filter value of their own, unticked and locked while the agent works (#724)", async () => {
  const { cleanStatus, cleanType, filterClean, initialTicks, cleanLineText } = await import("../src/lib/clean.ts");
  const fern = { ...item({ note: "21 sessions · the current one stays" }), kind: "transcripts" as const, agent: "fern", name: "transcripts", rel: "transcripts", path: "/claude/projects/-ws-fern" };
  const kiln = { ...fern, agent: "kiln", path: "/claude/projects/-ws-kiln", blocked: "Working" };
  assert.equal(cleanType(fern), "transcripts");
  const all = { agent: "", type: "", category: "", deletable: false };
  const rows = [fern, kiln, { ...item(), name: "loft" }];
  assert.deepEqual([...new Set(rows.map(cleanType))], ["transcripts", "git clone"], "the Type filter offers it");
  assert.deepEqual(filterClean(rows, { ...all, type: "transcripts" }).map((i) => i.agent), ["fern", "kiln"]);
  assert.deepEqual(cleanStatus(fern, 0), { text: "Deletable", locked: false });
  assert.deepEqual(cleanStatus(kiln, 0), { text: "Working", locked: true });
  assert.equal(initialTicks([fern, kiln]).size, 0, "unticked at first");
  const deleted = { agent: "fern", path: fern.path, rel: "transcripts", bytes: 6.4e8, error: null, command: "cd /claude/projects/-ws-fern && rm -rf a.jsonl", done: "Deleted 21 sessions from" };
  assert.equal(cleanLineText(deleted), "Deleted 21 sessions from transcripts (640 MB)");
  assert.equal(cleanLineText({ ...deleted, bytes: 0, done: "Deleted 0 of 21 sessions from", error: "agent started working" }), "failed: Deleted 0 of 21 sessions from transcripts: agent started working");
});

test("another Loft's data is Loft's row of its own type, unticked, never picked by Select all, and its deletion is warned (#725)", async () => {
  const { cleanOwner, cleanStatus, cleanType, filterClean, initialTicks, otherLoftWarnings, OTHER_LOFT_LOSES, selectable } = await import("../src/lib/clean.ts");
  const other = { ...item({ note: "Another Loft's data. It may still be in use and hold work." }), kind: "other_loft" as const, agent: "", name: "loft-7c1e9a04", rel: "loft-7c1e9a04", path: "/d/loft/loft-7c1e9a04", command: "rm -rf /d/loft/loft-7c1e9a04" };
  const scratch = { ...item({ ticked: true, path: "/s/a/scratch/589r2" }), kind: "folder" as const, name: "scratch/589r2", rel: "scratch/589r2" };
  assert.equal(cleanType(other), "other Loft");
  assert.equal(cleanOwner([{ id: "a", name: "Dev" }], other.agent), "Loft");
  const rows = [other, scratch];
  assert.deepEqual([...new Set(rows.map(cleanType))], ["other Loft", "folder"], "the Type filter offers it");
  assert.deepEqual(filterClean(rows, { agent: "", type: "other Loft", deletable: false }).map((i) => i.name), ["loft-7c1e9a04"]);
  assert.deepEqual(cleanStatus(other, 0), { text: "Deletable", locked: false });
  assert.deepEqual([...initialTicks(rows)], ["/s/a/scratch/589r2"], "unticked at first");
  assert.deepEqual(selectable(rows, new Map()).map((i) => i.path), ["/s/a/scratch/589r2"], "Select all leaves it");
  assert.deepEqual(otherLoftWarnings([scratch]), []);
  assert.deepEqual(otherLoftWarnings([other, scratch, { ...other, name: "root-0355ed88", path: "/d/loft/root-0355ed88" }]), ["loft-7c1e9a04", "root-0355ed88"], "one warning per folder");
  assert.equal(`${otherLoftWarnings([other])[0]} ${OTHER_LOFT_LOSES}`, "loft-7c1e9a04 is another Loft's data. If that Loft is still in use, it loses its settings, chats and the agents' workspaces, with any work in them.");
});

test("a row no agent owns, like a spec's mockups, is Loft's", async () => {
  const { cleanOwner } = await import("../src/lib/clean.ts");
  const agents = [{ id: "a1b2c3d4e5", name: "Dev" }];
  assert.equal(cleanOwner(agents, "a1b2c3d4e5"), "Dev");
  assert.equal(cleanOwner(agents, ""), "Loft");
  assert.equal(cleanOwner(undefined, ""), "Loft");
  assert.equal(cleanOwner(agents, "ffffffff99"), "Deleted agent ffffffff");
});

test("the table sorts by size, agent or last change, either way", async () => {
  const { sortClean } = await import("../src/lib/clean.ts");
  const a = { ...item(), agent: "b", name: "x", bytes: 5, changed: "2026-01-02T00:00:00Z" };
  const b = { ...item(), agent: "a", name: "y", bytes: 9, changed: "2026-01-01T00:00:00Z" };
  const c = { ...item(), agent: "a", name: "z", bytes: 1, changed: "2026-01-03T00:00:00Z" };
  const names = (s: "size" | "agent" | "changed", desc: boolean) => sortClean([a, b, c], { by: s, desc }, (id) => id).map((i) => i.name).join("");
  assert.equal(names("size", true), "yxz");
  assert.equal(names("size", false), "zxy");
  assert.equal(names("agent", false), "yzx");
  assert.equal(names("changed", true), "zxy");
});

test("an empty or invalid last change sorts as the oldest, not as NaN", async () => {
  const { sortClean } = await import("../src/lib/clean.ts");
  const at = (name: string, changed: string) => ({ ...item(), name, bytes: 1, changed });
  const rows = [at("a", "2026-01-02T00:00:00Z"), at("b", ""), at("c", "not a date"), at("d", "2026-01-01T00:00:00Z")];
  const names = (desc: boolean) => sortClean(rows, { by: "changed", desc }, (id) => id).map((i) => i.name).join("");
  assert.equal(names(false), "bcda");
  assert.equal(names(true), "adbc");
});

test("a locked reason splits into its lines, and the filters keep one agent, one type, or what can be ticked", async () => {
  const { reasonLines, filterClean } = await import("../src/lib/clean.ts");
  assert.deepEqual(reasonLines("2 commits not pushed (main) · Stashed changes · Uncommitted changes (3 files)"), ["2 commits not pushed (main)", "Stashed changes", "Uncommitted changes (3 files)"]);
  assert.deepEqual(reasonLines(""), []);
  const a = { ...item(), agent: "a", name: "x" };
  const b = { ...item(), agent: "b", name: "y", kind: "build", blocked: "Working" };
  const all = { agent: "", type: "", category: "", deletable: false };
  assert.equal(filterClean([a, b], all).length, 2);
  assert.deepEqual(filterClean([a, b], { ...all, agent: "b" }).map((i) => i.name), ["y"]);
  assert.deepEqual(filterClean([a, b], { ...all, type: "build output" }).map((i) => i.name), ["y"]);
  assert.deepEqual(filterClean([a, b], { ...all, deletable: true }).map((i) => i.name), ["x"]);
});

test("the Agent filter's Loft keeps only the rows no agent owns, not every row", async () => {
  const { filterClean, cleanFilterAgent } = await import("../src/lib/clean.ts");
  const mine = { ...item(), agent: "a", name: "x" };
  const loft = { ...item(), agent: "", name: "spec-1", kind: "mockups" };
  const all = { agent: "", type: "", category: "", deletable: false };
  assert.notEqual(cleanFilterAgent(""), "");
  assert.equal(cleanFilterAgent("a"), "a");
  assert.deepEqual(filterClean([mine, loft], { ...all, agent: cleanFilterAgent("") }).map((i) => i.name), ["spec-1"]);
  assert.deepEqual(filterClean([mine, loft], { ...all, agent: cleanFilterAgent("a") }).map((i) => i.name), ["x"]);
  assert.equal(filterClean([mine, loft], all).length, 2);
});

test("a clone is Deletable only after a clean check; select all skips unchecked and locked rows", () => {
  const clone = item({});
  const folder = { ...item(), path: "/s/a/out", kind: "build" as const };
  const working = { ...item(), path: "/s/b/x", blocked: "Working" };
  assert.equal(cleanState(clone, 0).text, "Check git first");
  assert.equal(cleanState(clone, 0, null).text, "Checking git…");
  assert.equal(cleanState(clone, 0, { state: "unsafe", lines: ["1 commit not pushed (main)", "Stashed changes"] }).text, "1 commit not pushed (main) · Stashed changes");
  assert.equal(cleanState(clone, 0, { state: "unknown", lines: ["Can't check: x"] }).text, "❔ Can't check: x");
  assert.equal(cleanState(clone, 0, { state: "safe", lines: [] }).text, "Deletable · checked");
  assert.equal(cleanState(folder, 0).text, "Deletable");
  const checks = new Map<string, any>();
  assert.deepEqual(selectable([clone, folder, working], checks).map((i) => i.path), ["/s/a/out"]);
  checks.set(clone.path, { state: "safe", lines: [] });
  checks.set(working.path, { state: "safe", lines: [] });
  assert.deepEqual(selectable([clone, folder, working], checks).map((i) => i.path), ["/s/a/loft", "/s/a/out"]);
  // Only what the filters show is offered.
  const shown = filterClean([clone, folder, { ...folder, path: "/s/z", agent: "z" }], { agent: "a", type: "", category: "", deletable: false });
  assert.equal(selectable(shown, checks).length, 2);
});

test("a check that can't confirm reads after ❔ and the clone can't be ticked; one sure of a loss has no sign", () => {
  const clone = item();
  const doubt = { state: "unknown" as const, lines: ["Can't confirm 1 commit is pushed (detached HEAD)", "Couldn't ask GitHub: run gh auth login"] };
  assert.equal(cleanState(clone, 0, doubt).text, "❔ Can't confirm 1 commit is pushed (detached HEAD) · Couldn't ask GitHub: run gh auth login");
  assert.equal(tickable(clone, doubt), false);
  assert.equal(cleanState(clone, 0, { state: "unsafe", lines: ["1 commit not pushed (main)"] }).text, "1 commit not pushed (main)");
});

test("Delete anyway is offered on every row a check locks, except a Working one", () => {
  const ahead = loses({ commits: [{ branch: "main", count: 1, tip: "abc", doubt: false }] });
  const locked = item({ blocked: "1 commit not pushed (main)", loses: ahead });
  assert.deepEqual(anywayOffer(locked, 0), ahead, "commits, from the listing");
  const folder = { ...item({ blocked: "demo: 1 commit not pushed (main)", loses: loses({ repo: "demo" }) }), kind: "folder" as const };
  assert.deepEqual(anywayOffer(folder, 0), folder.loses, "a folder of repos");
  assert.equal(anywayOffer(item({ blocked: "Working", loses: ahead }), 0), null);
  assert.equal(anywayOffer(item({ blocked: "symlink" }), 0), null, "not locked by a check");
  assert.equal(anywayOffer(locked, 1), null);
  // Its own Check, once it ran, decides.
  assert.equal(anywayOffer(locked, 0, null), null, "while it runs");
  assert.deepEqual(anywayOffer(item(), 0, { state: "unknown", lines: ["Can't check: remote origin can't be reached"], loses: ahead }), ahead);
  assert.equal(anywayOffer(locked, 0, { state: "safe", lines: [] }), null);
  // A main clone ("Kept") gets it only once its Check found something: Check git comes first.
  const main = item({ label: "main clone of loft", opens: true });
  assert.equal(anywayOffer(main, 0), null, "a main clone not checked yet");
  assert.equal(anywayOffer(main, 0, { state: "safe", lines: [] }), null, "nothing at risk");
  assert.deepEqual(anywayOffer(main, 0, { state: "unsafe", lines: ["1 commit not pushed (main)"], loses: ahead }), ahead);
  assert.equal(anywayOffer(item(), 0), null, "a clone the round will check");
});

test("a main clone's Status says what its Check found when it isn't safe, after Locked or ❔, and stays locked", () => {
  const main = item({ label: "main clone of kiln", opens: true });
  assert.deepEqual(cleanState(main, 0), { text: "Kept: main clone of kiln", locked: true }, "before its Check");
  assert.deepEqual(cleanState(main, 0, null), { text: "Kept: main clone of kiln", locked: true }, "while it runs");
  const ahead = { state: "unsafe" as const, lines: ["3 commits not pushed (fix/retry-backoff)", "1 stash"] };
  assert.deepEqual(cleanState(main, 0, ahead), { text: "Locked: 3 commits not pushed (fix/retry-backoff) · 1 stash", locked: true });
  assert.equal(checkedLock(main, 0, ahead), "3 commits not pushed (fix/retry-backoff) · 1 stash", "its lines, for Show all");
  assert.deepEqual(cleanState(main, 0, { state: "unknown", lines: ["Couldn't reach the remote"] }), { text: "❔ Couldn't reach the remote", locked: true });
  assert.equal(checkedLock(item(), 0, ahead), "", "any other clone keeps its own Status");
  assert.equal(checkedLock(main, 0, { state: "safe", lines: [] }), "");
});

test("Select all never ticks a row a check locks: Delete anyway is one row at a time", () => {
  const ahead = loses({ commits: [{ branch: "main", count: 1, tip: "abc", doubt: false }] });
  const rows = [item({ path: "/s/a/ahead", blocked: "1 commit not pushed (main)", loses: ahead }), item({ path: "/s/a/safe" }), item({ path: "/s/a/checked" })];
  const checks = new Map([["/s/a/safe", { state: "safe" as const, lines: [] }], ["/s/a/checked", { state: "unsafe" as const, lines: ["Stashed changes"], loses: loses({ stashes: 1 }) }]]);
  assert.deepEqual(selectable(rows, checks).map((i) => i.path), ["/s/a/safe"]);
});

test("Delete anyway's confirmation lists what is lost by kind, counts only", () => {
  const l = loses({
    commits: [{ branch: "fix/retry-backoff", count: 3, tip: "a", doubt: false }, { branch: "main", count: 1, tip: "b", doubt: false }],
    files: ["src/queue.ts", "src/retry.ts"], files_count: 2, stashes: 1, tags: ["v1"], ignored: [".env.local"],
  });
  assert.deepEqual(anywayLines(l), [
    { text: "3 commits not pushed on ", mono: "fix/retry-backoff" },
    { text: "1 commit not pushed on ", mono: "main" },
    { text: "2 uncommitted files", sub: "src/queue.ts · src/retry.ts" },
    { text: "1 stash" },
    { text: "1 tag not pushed", sub: "v1" },
    { text: "Ignored files", sub: ".env.local" },
  ]);
  assert.equal(anywayIntro(item(), l), "The Check found work that exists only in this clone. Deleting it loses:");
  assert.equal(anywayIntro({ ...item(), kind: "worktree" }, l), "The Check found work that exists only in this worktree. Deleting it loses:");
  assert.equal(anywayIntro({ ...item(), kind: "folder" }, l), "The Check found work that exists only in this folder. Deleting it loses:");
  // Past 20 names, how many more.
  const many = Array.from({ length: 25 }, (_, n) => `f${n}`);
  assert.equal(anywayLines(loses({ files: many, files_count: 30 }))[0].sub, [...many.slice(0, 20), "and 10 more"].join(" · "));
  // A folder's repos are named.
  assert.deepEqual(anywayLines(loses({ repo: "demo", stashes: 2 }, true)), [{ text: "demo: 2 stashes" }, { text: "The git objects a repo outside it borrows: that repo stops working" }]);
});

test("Delete anyway with a remote that couldn't be reached says it can't confirm what is pushed", () => {
  const l = loses({ unreachable: { remote: "origin", error: "git@github.com: Could not resolve host" } });
  assert.equal(anywayIntro(item(), l), "Loft couldn't reach the remote, so it can't confirm what is pushed. Deleting it may lose:");
  assert.deepEqual(anywayLines(l), [{ text: "Anything not on ", mono: "origin", after: ": the Check couldn't compare", sub: "git@github.com: Could not resolve host" }]);
});

test("inBatches runs at most `limit` at once and reports progress", async () => {
  let live = 0, peak = 0;
  const seen: number[] = [];
  await inBatches([1, 2, 3, 4, 5, 6, 7], 3, async () => { peak = Math.max(peak, ++live); await new Promise((r) => setTimeout(r, 5)); live--; }, (n) => seen.push(n));
  assert.equal(peak, 3);
  assert.deepEqual(seen, [1, 2, 3, 4, 5, 6, 7]);
});

test("Clean starts with the rows the API ticks, but not clones, locked rows or what the API leaves unticked", () => {
  const out = { ...item(), path: "/s/a/dev.log", kind: "file" as const, ticked: true };
  const open = { ...item(), path: "/s/a/scratch/413", kind: "folder" as const, ticked: false };
  const clone = { ...item(), ticked: true };
  const working = { ...out, path: "/s/b/x.log", blocked: "Working" };
  assert.deepEqual([...initialTicks([out, open, clone, working])], ["/s/a/dev.log"]);
});

test("a clone's checkbox works only after a safe check: not before, while it runs, or when unsafe", () => {
  const clone = item({});
  const folder = { ...item(), path: "/s/a/out", kind: "build" as const };
  assert.equal(tickable(clone, undefined), false);
  assert.equal(tickable(clone, null), false);
  assert.equal(tickable(clone, { state: "unsafe", lines: [] }), false);
  assert.equal(tickable(clone, { state: "unknown", lines: [] }), false);
  assert.equal(tickable(clone, { state: "safe", lines: [] }), true);
  assert.equal(tickable(folder, undefined), true);
});

test("Delete selected takes only ticked rows the filters show, folders opened inside them included", () => {
  const a = { ...item(), path: "/s/a/x" };
  const hidden = { ...item(), path: "/s/b/y" };
  const child = { ...item(), path: "/s/a/x/out", rel: "x/out" };
  const ticked = new Set(["/s/a/x", "/s/b/y", "/s/a/x/out"]);
  assert.deepEqual(chosenRows([a], new Map([[a.path, [child]]]), ticked).map((i) => i.path), ["/s/a/x", "/s/a/x/out"]);
  assert.equal(chosenRows([a], new Map(), ticked).some((i) => i.path === hidden.path), false);
});

test("a deferred preview's clone is locked until its check: the page unlocks it, and only a safe check makes it selectable", () => {
  const waiting = item({ blocked: "Checking git…", to_check: true });
  const log = { ...item({ path: "/s/a/dev.log", ticked: true }), kind: "file" as const };
  // Left as the API sent it (an older client), it can't be ticked or selected.
  assert.equal(cleanState(waiting, 0).locked, true);
  assert.deepEqual(initialTicks([waiting, log]).size, 1);
  // The page takes the lock off; the row is not ticked and not selectable until the check says safe.
  const [open, other] = unlockToCheck([waiting, log]);
  assert.equal(open.blocked, "");
  assert.equal(other, log);
  assert.equal(initialTicks([open]).size, 0);
  const checks = new Map<string, { state: "safe" | "unsafe" | "unknown"; lines: string[] } | null>([[open.path, null]]);
  assert.equal(selectable([open], checks).length, 0, "while the check is pending");
  checks.set(open.path, { state: "unsafe", lines: [] });
  assert.equal(selectable([open], checks).length, 0, "when it finds unpushed work");
  checks.set(open.path, { state: "safe", lines: [] });
  assert.equal(selectable([open], checks).length, 1);
});

test("a main clone found safe becomes selectable and tickable; before, or when unsafe, it stays kept", () => {
  const main = item({ label: "main clone of loft", opens: true });
  const safe = { state: "safe" as const, lines: [] };
  assert.equal(cleanState(main, 0, safe).locked, true, "kept until checked");
  assert.equal(selectable([main], new Map([[main.path, safe]])).length, 0);
  const after = afterSafeCheck(main, safe);
  assert.equal(cleanState(after, 0, safe).locked, false);
  assert.equal(cleanState(after, 0, safe).text, "Deletable · checked");
  assert.deepEqual(selectable([after], new Map([[main.path, safe]])).map((i) => i.path), [main.path]);
  assert.equal(afterSafeCheck(main, { state: "unsafe", lines: [] }), main);
  assert.equal(afterSafeCheck(main, null), main);
  assert.equal(afterSafeCheck(main), main);
});

test("a safe check result leaves the user's tick alone; only another result unticks; Status is warn, neutral or good", () => {
  assert.equal(unticksAfter({ state: "safe", lines: [] }), false);
  assert.equal(unticksAfter({ state: "unsafe", lines: [] }), true);
  assert.equal(unticksAfter({ state: "unknown", lines: [] }), true);
  const clone = item({});
  const log = { ...item(), kind: "file" as const };
  assert.equal(statusTone(clone, true), "warn");
  assert.equal(statusTone(clone, false, null), "neutral");
  assert.equal(statusTone(clone, false, { state: "unsafe", lines: [] }), "neutral");
  assert.equal(statusTone(clone, false, { state: "safe", lines: [] }), "good");
  assert.equal(statusTone(log, false), "good");
});

test("Clean's one status line counts the workspaces it measures, then the git checks, then says nothing", () => {
  assert.equal(cleanProgress(true, null, null), "Measuring workspaces…");
  assert.equal(cleanProgress(true, 8, null), "Measuring 8 workspaces…");
  assert.equal(cleanProgress(true, 1, null), "Measuring 1 workspace…");
  assert.equal(cleanProgress(false, 8, { done: 2, total: 5 }), "Checking git on 3 of 5 clones");
  assert.equal(cleanProgress(false, 8, { done: 0, total: 1 }), "Checking git on 1 of 1 clone");
  assert.equal(cleanProgress(false, 8, { done: 5, total: 5 }), "");
  assert.equal(cleanProgress(false, 8, null), "");
});

test("the sizes' age reads how long ago, and says when old ones are measured again", () => {
  assert.equal(sizesAge(null), "");
  assert.equal(sizesAge({ measured_at: null, measuring: false }), "Sizes measured just now");
  assert.equal(sizesAge({ measured_at: new Date(Date.now() - 5 * 60e3).toISOString(), measuring: true }), "Sizes measured 5m ago · measuring again…");
});

test("new sizes change only the size and last change of the rows they match", () => {
  const items = withSizes([item({ path: "/a", label: "kept" }), item({ path: "/b" })], [{ ...item({ path: "/a", label: "other" }), bytes: 9, changed: "new" }]);
  assert.deepEqual(items.map((i) => [i.path, i.bytes, i.changed, i.label]), [["/a", 9, "new", "kept"], ["/b", 1, "", ""]]);
});

test("a running log's run line says what it did last: the list that grew, else what it said before", () => {
  const line = (rel: string) => ({ agent: "a", path: `/s/a/${rel}`, rel, bytes: 1_000_000, error: null, command: "" });
  const skip = (rel: string) => ({ agent: "a", rel, reason: "kept: 1 commit not pushed" });
  // A sweep starts with its plan's skips all at once: not a step.
  let n = cleanNow({ lines: [], skipped: [skip("old-1"), skip("old-2")] }, null);
  assert.equal(n.text, "Checking…");
  n = cleanNow({ lines: [], skipped: [skip("old-1"), skip("old-2"), skip("loft-wt849")] }, n);
  assert.equal(n.text, "Skipped loft-wt849");
  n = cleanNow({ lines: [line("target")], skipped: [skip("old-1"), skip("old-2"), skip("loft-wt849")] }, n);
  assert.equal(n.text, "Removed /s/a/target (1.0 MB)");
  // Nothing new since: it still says the same.
  assert.equal(cleanNow({ lines: [line("target")], skipped: [skip("old-1"), skip("old-2"), skip("loft-wt849")] }, n).text, n.text);
  // A log opened mid-run starts at its last removal.
  assert.equal(cleanNow({ lines: [line("a"), line("b")], skipped: [skip("x")] }, null).text, "Removed /s/a/b (1.0 MB)");
});

test("only Clean's own runs are the user's clean, not a sweep's", () => {
  assert.deepEqual(["Clean", "Clean all", "Daily sweep", "Sweep before update"].map((what) => userClean({ what })), [true, true, false, false]);
});

test("the log on screen follows its own run: a sweep's never replaces the user's clean's, nor the other way round", () => {
  const log = (what: string, sweep: boolean | undefined, removed: number) => ({ at: null, what, running: true, sweep, lines: [], skipped: [], freed_bytes: 0, removed, failed: 0 });
  const sweep = log("Daily sweep", true, 1);
  const clean = log("Clean", false, 1);
  assert.equal(followLog(sweep, log("Daily sweep", true, 2))?.removed, 2);
  assert.equal(followLog(sweep, clean), sweep);
  assert.equal(followLog(clean, sweep), clean);
  assert.equal(followLog(null, sweep), null);
  // An older Loft sends no `sweep`: its one log is the user's clean.
  assert.equal(followLog(log("Clean", undefined, 1), log("Clean", false, 3))?.removed, 3);
});
