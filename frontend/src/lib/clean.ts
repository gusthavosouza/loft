import type { CleanItem, CleanLog, DiskCategoryKey, GitCheck, LoftDisk, Loses, MeasuredSizes, WorkspaceSizes } from "./api";
import { fmtBytes } from "./format.ts";
import { relTime } from "./time.ts";

/** Clean: a main clone itself (labelled, opens, at the top) can't be ticked, nor can a blocked item; folders inside one can. */
export function canTick(i: CleanItem, depth: number): boolean {
  return !i.blocked && !(i.opens && depth === 0 && !!i.label);
}

/** `s` without control characters, so a name stays on its one line (Clean's `# <agent>` in Copy commands). */
export function oneLine(s: string): string {
  return s.replace(/[\u0000-\u001f\u007f-\u009f]/g, "");
}

/** Clean: whether a row gets a Check button (a clone or worktree at the top of a workspace). */
export function canCheck(i: CleanItem, depth: number): boolean {
  return depth === 0 && (i.kind === "clone" || i.kind === "worktree");
}

/** Clean: what a Check found, after its sign: "✅ Clean, all pushed: safe to delete" or "⚠️ 2 commits not pushed (main) · …". */
export function gitCheckText(c: GitCheck): string {
  return `${c.state === "safe" ? "✅" : c.state === "unsafe" ? "⚠️" : "❔"} ${c.lines.join(" · ")}`;
}

/** Clean: the preview locks a clone ("Checking git…", `to_check`) until it is checked, for a client that doesn't check;
 * this page does, row by row, so it takes the lock off and `selectable` waits for a safe check instead. */
export function unlockToCheck(items: CleanItem[]): CleanItem[] {
  return items.map((i) => (i.to_check ? { ...i, blocked: "" } : i));
}

/** What the daily sweep's git cleanup of a clone says it did (sweep.rs). */
const GIT_CLEANUP = "Cleaned up git in";

/** Clean: a log line, past tense like its header: "Removed /path (2.2 GB)" or "failed /path: why"; a Delete anyway
 * says what it lost ("Deleted anyway kiln (729 MB): lost 1 stash"), or why nothing was deleted. A git cleanup always
 * says what it freed, nothing too. */
export function cleanLineText(l: CleanLog["lines"][number]): string {
  if (l.anyway != null) return l.error ? `Not deleted: ${l.rel}: ${l.error}` : `Deleted anyway ${l.rel} (${fmtBytes(l.bytes)}): lost ${l.anyway}`;
  if (l.done) return l.error ? `failed: ${l.done} ${l.rel}: ${l.error}` : `${l.done} ${l.rel}${l.bytes || l.done === GIT_CLEANUP ? ` (${fmtBytes(l.bytes)})` : ""}`;
  return l.error ? `failed ${l.path}: ${l.error}` : `Removed ${l.path} (${fmtBytes(l.bytes)})`;
}

/** The log on screen, updated by `l` only when `l` is the same kind of run: a sweep's log never replaces the user's
 *  clean's, nor the other way round. */
export function followLog(cur: CleanLog | null, l: CleanLog): CleanLog | null {
  return cur && !!cur.sweep === !!l.sweep ? l : cur;
}

/** The user's own clean from Clean, not a sweep. */
export function userClean(l: Pick<CleanLog, "what">): boolean {
  return l.what === "Clean" || l.what === "Clean all";
}

/** What a running clean or sweep did last, and the counts it was read at. */
export type CleanNow = { lines: number; skipped: number; text: string };

/** The running log's latest step, for its run line: whichever list grew since `prev`, else what `prev` said. The
 *  first read takes the last removal: a sweep starts with its plan's skips all at once. */
export function cleanNow(log: Pick<CleanLog, "lines" | "skipped">, prev: CleanNow | null): CleanNow {
  const at = { lines: log.lines.length, skipped: log.skipped.length };
  const line = log.lines.at(-1);
  const skip = log.skipped.at(-1);
  let text = prev?.text ?? "";
  if (prev && at.skipped > prev.skipped && skip) text = `Skipped ${oneLine(skip.rel || skip.agent)}`;
  if ((!prev || at.lines > prev.lines) && line) text = cleanLineText(line);
  return { ...at, text: text || "Checking…" };
}

/** Clean's table: what the Status column says about an item ("Working", "Kept: main clone of loft", "Deletable"),
 * and whether it is locked (can't be ticked). */
export function cleanStatus(i: CleanItem, depth: number): { text: string; locked: boolean } {
  if (i.blocked && i.doubt) return { text: `❔ ${i.blocked}`, locked: true };
  if (i.blocked) return { text: i.blocked === "Working" ? "Working" : `Locked: ${i.blocked}`, locked: true };
  if (!canTick(i, depth)) return { text: `Kept: ${i.label}`, locked: true };
  return { text: "Deletable", locked: false };
}

/** What locks a main clone ("Kept") once its Check found it isn't safe: the Check's lines, joined like a listing's
 * locked reason; "" before a Check, while it runs, when safe, or for any other row. */
export function checkedLock(i: CleanItem, depth: number, check?: GitCheck | null): string {
  return check && check.state !== "safe" && canCheck(i, depth) && !i.blocked && !canTick(i, depth) ? check.lines.join(" · ") : "";
}

/** Clean's Status once git is known: a clone or worktree is "Deletable · checked" only after a clean Check; it says
 * "Checking git…" while the check runs, what the check found when it isn't safe (after ❔ when it can't tell), and "Check git first" before any. A main clone stays
 * kept, and once its Check finds something says what, like any locked row. Locked items and plain folders keep `cleanStatus`. */
export function cleanState(i: CleanItem, depth: number, check?: GitCheck | null): { text: string; locked: boolean } {
  const s = cleanStatus(i, depth);
  const lock = checkedLock(i, depth, check);
  if (lock) return { text: check?.state === "unknown" ? `❔ ${lock}` : `Locked: ${lock}`, locked: true };
  if (s.locked || !canCheck(i, depth)) return s;
  if (check === null) return { text: "Checking git…", locked: false };
  if (!check) return { text: "Check git first", locked: false };
  return { text: check.state === "safe" ? "Deletable · checked" : `${check.state === "unknown" ? "❔ " : ""}${check.lines.join(" · ")}`, locked: false };
}

/** A clone a Check found safe is deletable, even a main clone: its "main clone of X" label, which keeps it from being
 * ticked, goes (the agent clones it again). The API does the same for a client that doesn't defer the check. */
export function afterSafeCheck(i: CleanItem, check?: GitCheck | null): CleanItem {
  return canCheck(i, 0) && check?.state === "safe" && i.label ? { ...i, label: "" } : i;
}

/** Whether a finished Check unticks its row: only a result that isn't safe does. A safe one leaves the tick as the user
 * left it (a tick made while other checks still ran must not be reset by a later result). */
export function unticksAfter(c: GitCheck): boolean {
  return c.state !== "safe";
}

/** Clean's Status colour: good only when deletable (a clone once found safe); locked is warn, and a clone not yet
 * found safe (checking, unsafe, unknown) is neutral. */
export function statusTone(i: CleanItem, locked: boolean, check?: GitCheck | null): "warn" | "neutral" | "good" {
  if (locked) return "warn";
  return canCheck(i, 0) && check?.state !== "safe" ? "neutral" : "good";
}

/** Clean's select all: the visible rows that may be ticked (not locked, and a clone only once checked safe), never
 * another Loft's data, which may still be in use: it is ticked only one by one. */
export function selectable(items: CleanItem[], checks: Map<string, GitCheck | null>): CleanItem[] {
  return items.filter((i) => i.kind !== "other_loft" && !cleanStatus(i, 0).locked && tickable(i, checks.get(i.path)));
}

/** Delete selected's confirmation: one warning per other Loft's data folder chosen, after its name. */
export function otherLoftWarnings(chosen: CleanItem[]): string[] {
  return chosen.filter((i) => i.kind === "other_loft").map((i) => i.name);
}

/** What the warning says after the folder's name. */
export const OTHER_LOFT_LOSES = "is another Loft's data. If that Loft is still in use, it loses its settings, chats and the agents' workspaces, with any work in them.";

/** Clean's starting ticks: what the API marks ticked (test output, closed scratch) and the table may tick. A clone
 * isn't, whatever the API says, until a Check git finds it safe. */
export function initialTicks(items: CleanItem[]): Set<string> {
  return new Set(items.filter((i) => i.ticked && !cleanStatus(i, 0).locked && !canCheck(i, 0)).map((i) => i.path));
}

/** Clean's Delete anyway on a row a git check locks, never one whose agent is Working: what its confirmation lists
 * (per its row's Check when that ran, else the listing's), or null when there's nothing to override (safe, not locked
 * by a check, a check running, or a main clone not checked yet: Check git comes first). */
export function anywayOffer(i: CleanItem, depth: number, check?: GitCheck | null): Loses | null {
  if (depth !== 0 || i.blocked === "Working" || check === null) return null;
  if (check) return check.state === "safe" ? null : (check.loses ?? null);
  return i.loses ?? null;
}

/** One line of what Delete anyway loses: `text`, then `mono` (a branch or remote, in mono), then `after`; `sub`
 * under it (file names, git's error). */
export type LostLine = { text: string; mono?: string; after?: string; sub?: string };

/** Past this many names, a line of Delete anyway says how many more. */
const NAMES = 20;

/** `names`, the first NAMES of `count` (their number when not given), separated by " · ". */
function names(xs: string[], count = xs.length): string {
  const more = count - Math.min(xs.length, NAMES);
  return [...xs.slice(0, NAMES), ...(more > 0 ? [`and ${more} more`] : [])].join(" · ");
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Delete anyway's confirmation: one line per kind of thing deleting the item loses, each repo of a folder named
 * first ("demo: 1 commit not pushed on main"). */
export function anywayLines(l: Loses): LostLine[] {
  const out: LostLine[] = [];
  for (const r of l.repos) {
    const at = r.repo ? `${r.repo}: ` : "";
    if (r.unchecked) out.push({ text: `${at}Anything in it: the Check couldn't look`, sub: r.unchecked });
    if (r.unreachable) out.push({ text: `${at}Anything not on `, mono: r.unreachable.remote, after: ": the Check couldn't compare", sub: r.unreachable.error });
    for (const c of r.commits) {
      out.push(c.doubt ? { text: `${at}${plural(c.count, "commit")} Loft can't confirm ${c.count === 1 ? "is" : "are"} pushed, on `, mono: c.branch } : { text: `${at}${plural(c.count, "commit")} not pushed on `, mono: c.branch });
    }
    if (r.files_count > 0) out.push({ text: `${at}${plural(r.files_count, "uncommitted file")}`, sub: names(r.files, r.files_count) });
    if (r.stashes > 0) out.push({ text: `${at}${plural(r.stashes, "stash", "stashes")}` });
    if (r.tags.length > 0) out.push({ text: `${at}${plural(r.tags.length, "tag")} not pushed`, sub: names(r.tags) });
    if (r.ignored.length > 0) out.push({ text: `${at}Ignored files`, sub: names(r.ignored) });
    if (r.worktrees.length > 0) out.push({ text: `${at}The git of ${plural(r.worktrees.length, "worktree")}`, sub: names(r.worktrees) });
  }
  if (l.lends) out.push({ text: "The git objects a repo outside it borrows: that repo stops working" });
  return out;
}

/** Delete anyway's sentence before the list: "in this clone", "in this worktree" or "in this folder"; when a remote
 * couldn't be reached or the Check couldn't look, it may lose them rather than surely. */
export function anywayIntro(i: CleanItem, l: Loses): string {
  const where = i.kind === "clone" ? "clone" : i.kind === "worktree" ? "worktree" : "folder";
  if (l.repos.some((r) => r.unreachable)) return "Loft couldn't reach the remote, so it can't confirm what is pushed. Deleting it may lose:";
  if (l.repos.some((r) => r.unchecked)) return `The Check couldn't look at everything in this ${where}. Deleting it may lose:`;
  return `The Check found work that exists only in this ${where}. Deleting it loses:`;
}

/** What Delete anyway's confirmation says under the list. */
export const ANYWAY_NOTE = "Loft checks again just before. If it finds anything not on this list, nothing is deleted.";

/** Whether a clone's checkbox can be used: only once its Check found it safe (not while it runs, not when unsafe). */
export function tickable(i: CleanItem, check?: GitCheck | null): boolean {
  return !canCheck(i, 0) || check?.state === "safe";
}

/** What Delete selected removes: the ticked rows the table shows, and the folders opened inside them. A row the
 * filters hide is never removed unseen, even if a late Check ticked it. */
export function chosenRows(shown: CleanItem[], inside: Map<string, CleanItem[] | null>, ticked: Set<string>): CleanItem[] {
  return shown.flatMap((i) => [i, ...(inside.get(i.path) ?? [])]).filter((i) => ticked.has(i.path));
}

/** Clean's one status line, top right: "Measuring 8 workspaces…" until the table is there (`workspaces` null while
 * their number isn't known yet), then "Checking git on 3 of 5 clones" while git checks run, then nothing. */
export function cleanProgress(measuring: boolean, workspaces: number | null, git: { done: number; total: number } | null): string {
  if (measuring) return workspaces === null ? "Measuring workspaces…" : `Measuring ${workspaces} workspace${workspaces === 1 ? "" : "s"}…`;
  if (!git || git.done >= git.total) return "";
  return `Checking git on ${Math.min(git.done + 1, git.total)} of ${git.total} clone${git.total === 1 ? "" : "s"}`;
}

/** How old the sizes shown are, e.g. "Sizes measured 5m ago · measuring again…". */
export function sizesAge(m: MeasuredSizes | null): string {
  if (!m) return "";
  return `Sizes measured ${relTime(m.measured_at ?? new Date())}${m.measuring ? " · measuring again…" : ""}`;
}

/** `items` with the sizes and last changes of `fresh`, by path: the rows, their ticks and checks stay. Display only:
 * the server measures each ticked item again before it removes it, whatever the table showed. */
export function withSizes(items: CleanItem[], fresh: CleanItem[]): CleanItem[] {
  const by = new Map(fresh.map((i) => [i.path, i]));
  return items.map((i) => {
    const f = by.get(i.path);
    return f ? { ...i, bytes: f.bytes, changed: f.changed } : i;
  });
}

/** Runs `fn` over `xs`, at most `limit` at a time; `onDone(n)` after each finishes. `fn` must not throw. */
export async function inBatches<T>(xs: T[], limit: number, fn: (x: T) => Promise<void>, onDone: (n: number) => void = () => {}): Promise<void> {
  let next = 0;
  let done = 0;
  const worker = async () => {
    while (next < xs.length) {
      await fn(xs[next++]);
      onDone(++done);
    }
  };
  await Promise.all(Array.from({ length: Math.min(limit, xs.length) }, worker));
}

/** Clean's Type column: a clone says "git clone", build output says "build output", a spec's mockups "spec mockups", an
 * agent's entry in Xcode's DerivedData "Xcode DerivedData", an agent's Simulator device "Simulator device", another
 * Loft's data "other Loft", Loft CI's checkout "Loft CI checkout", the files a CI run kept "CI output"; any other its kind, like "transcripts". */
export function cleanType(i: CleanItem): string {
  return i.kind === "clone" ? "git clone" : i.kind === "build" ? "build output" : i.kind === "mockups" ? "spec mockups" : i.kind === "derived" ? "Xcode DerivedData" : i.kind === "device" ? "Simulator device" : i.kind === "other_loft" ? "other Loft" : i.kind === "loft_ci" ? "Loft CI checkout" : i.kind === "ci_output" ? "CI output" : i.kind;
}

/** Clean's owner of a row: the agent's name, "Loft" for what no agent owns (spec mockups, `agent` empty), or a
 * deleted agent's short id. */
export function cleanOwner(agents: { id: string; name: string }[] | undefined, id: string): string {
  if (!id) return "Loft";
  return agents?.find((a) => a.id === id)?.name ?? `Deleted agent ${id.slice(0, 8)}`;
}

export type CleanSort = { by: "size" | "agent" | "changed"; desc: boolean };

/** Clean's table order: by size, agent name or last change; ties go biggest first, then by name. */
export function sortClean(items: CleanItem[], sort: CleanSort, agentName: (id: string) => string): CleanItem[] {
  const key = (i: CleanItem) => (sort.by === "size" ? i.bytes : sort.by === "changed" ? new Date(i.changed).getTime() || 0 : agentName(i.agent).toLowerCase());
  const dir = sort.desc ? -1 : 1;
  return [...items].sort((a, b) => {
    const ka = key(a);
    const kb = key(b);
    return (ka < kb ? -dir : ka > kb ? dir : 0) || b.bytes - a.bytes || a.name.localeCompare(b.name);
  });
}

/** A locked reason is the git check's lines joined with " · ": the first one, and how many more there are. */
export function reasonLines(blocked: string): string[] {
  return blocked.split(" · ").filter(Boolean);
}

/** `category`: the Settings → Disk category it opened with ("" is all), which only its rows are in. */
export type CleanFilter = { agent: string; type: string; category: string; deletable: boolean };

/** The Agent filter's value for rows no agent owns (Loft's, like a spec's mockups): "" already means all agents, and no
 * agent id starts with a colon. */
export const CLEAN_LOFT = ":loft";

/** A row's value in the Agent filter: its agent, or CLEAN_LOFT when no agent owns it. */
export function cleanFilterAgent(id: string): string {
  return id || CLEAN_LOFT;
}

/** The Clean table's filters: one agent (CLEAN_LOFT for Loft's own rows), one type ("" is all), one Settings → Disk
 * category ("" is all), and only what can be ticked. */
export function filterClean(items: CleanItem[], f: CleanFilter): CleanItem[] {
  return items.filter((i) => (!f.agent || cleanFilterAgent(i.agent) === f.agent) && (!f.type || cleanType(i) === f.type) && (!f.category || i.category === f.category) && (!f.deletable || !cleanStatus(i, 0).locked));
}

/** Clean: the agents whose notes/ + scratch/ are past Settings → Disk's warning, with what they take. */
export function notesOver(sizes: WorkspaceSizes | null): Map<string, number> {
  if (!sizes) return new Map();
  return new Map(sizes.agents.filter((a) => a.notes_bytes > sizes.notes_warn_bytes).map((a) => [a.id, a.notes_bytes]));
}

/** Clean: what the line above an agent past the warning says. */
export function notesWarnText(name: string, bytes: number, warnBytes: number): string {
  return `${name}: notes/ + scratch/ take ${fmtBytes(bytes)}, over the ${fmtBytes(warnBytes)} warning in Settings → Disk. Nothing is deleted for it: tick what to delete.`;
}

/** Clean: whether a row is the notes/ or a scratch/ entry (listed one by one, `scratch/412`) of an agent past the
 * warning, shown highlighted. */
export function notesHighlight(i: CleanItem, depth: number, over: Map<string, number>): boolean {
  return depth === 0 && over.has(i.agent) && (i.rel === "notes" || i.rel === "scratch" || i.rel.startsWith("scratch/"));
}

/** Clean's filters on opening: the agent `?agent=<id>` names (Needs you links there for an agent past the warning), and
 * the category `?category=<key>` names (Settings → Disk's legend links there), else all. A key Clean has no rows of
 * (the models) or doesn't know shows all. */
export function initialFilter(search: string): CleanFilter {
  const q = new URLSearchParams(search);
  const category = q.get("category") ?? "";
  return { agent: q.get("agent") ?? "", type: "", category: category in DISK_CATEGORIES && category !== "models" ? category : "", deletable: false };
}

/** Settings → Disk's categories by key, as it and Clean's filter say them. */
export const DISK_CATEGORIES: Record<DiskCategoryKey, string> = {
  devices: "Simulator devices",
  clones: "Clones",
  scratch: "scratch/",
  transcripts: "Transcripts",
  models: "Models",
  other_lofts: "Other Lofts' data",
  derived: "DerivedData",
  build: "Build output",
  loft_ci: "Loft CI",
  notes: "notes/ and uploads",
};

/** One line of Settings → Disk's legend, and its segment of the bar: its name, size, colour (by size: the five
 * biggest `chart-1` to `chart-5`, the others `chart-other`) and where it leads, Clean with only its rows (`null` for the
 * models, which Clean doesn't list and nothing deletes). */
export type DiskCategory = { key: DiskCategoryKey; name: string; bytes: number; color: string; to: string | null };

/** `{colors.chart-1}` to `{colors.chart-5}` in that order, written out whole so the stylesheet has them. */
const CHART = ["bg-chart-1", "bg-chart-2", "bg-chart-3", "bg-chart-4", "bg-chart-5"];

/** Settings → Disk's legend, biggest first as the server sends it. */
export function diskCategories(d: LoftDisk): DiskCategory[] {
  return d.categories.map((c, n) => ({
    key: c.key,
    name: DISK_CATEGORIES[c.key] ?? c.key,
    bytes: c.bytes,
    color: CHART[n] ?? "bg-chart-other",
    to: c.key === "models" ? null : `/settings/mac/clean?category=${c.key}`,
  }));
}
