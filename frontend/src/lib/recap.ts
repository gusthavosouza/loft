// Loft Recap (#1291, v0 #1287): the story's cards from `GET /api/recap`. Counts and names only.

/** The user's work on GitHub in the ticked projects' repos (#1295). */
export type Github = {
  commits: number;
  prs_opened: number;
  prs_merged: number;
  /** Others' PRs the user reviewed, of those opened in the period. */
  reviews: number;
  /** Up to 3, the most merged PRs first, under the names they show as. */
  top_repos: { name: string; count: number }[];
};

/** An agent's sticker (#1293): its avatar's SVG, and whether it wears the Lead's hat. Loft's default one for an agent with
 *  none or on a private project. */
export type Face = { svg: string; lead: boolean };

export type Period = "2w" | "month" | "year";

export type Recap = {
  period: Period;
  from: string;
  to: string;
  runs: number;
  /** Where runs start counting: `from`, or later when the run ledger doesn't reach back to it. */
  runs_from: string;
  busiest_day: { date: string; runs: number } | null;
  prs_opened: number;
  prs_merged: number;
  issues_done: number;
  memories: number;
  agents: number;
  teams: number;
  top_agent: { name: string; count: number; sticker: Face } | null;
  /** Every agent of `agents`, the most runs first. */
  stickers: Face[];
  top_project: { name: string; count: number } | null;
  /** Null when GitHub couldn't be reached: the Recap plays Loft's own cards and says GitHub's are missing. */
  github: Github | null;
};

export const PERIODS: [Period, string][] = [
  ["2w", "Last 2 weeks"],
  ["month", "This month"],
  ["year", "This year"],
];

/** One of the user's Loft projects in the checklist (`GET /api/recap/projects`). Private: on GitHub, or with no GitHub repo. */
export type RecapProject = { name: string; private: boolean; org: boolean };

/** The user's choice for one project, remembered in this browser: ticked or not, and for a private one the name it shows as. */
export type Choice = { on: boolean; as?: string };

/** What a ticked private project shows as when the user gives it no name (the API's default too). */
export const PRIVATE_NAME = "a private project";

const CHOICES_KEY = "loft.recap.projects";

/** The choices remembered in this browser, by project. */
export function savedChoices(): Record<string, Choice> {
  try {
    const v = JSON.parse(localStorage.getItem(CHOICES_KEY) ?? "{}");
    return v && typeof v === "object" ? v : {};
  } catch {
    return {};
  }
}

export function saveChoices(c: Record<string, Choice>) {
  try {
    localStorage.setItem(CHOICES_KEY, JSON.stringify(c));
  } catch {
    // Storage full or off: the choice holds until the page closes.
  }
}

/** A project's choice: the one remembered, else ticked only when it's public and not an organisation's. */
export const choiceOf = (p: RecapProject, saved: Record<string, Choice>): Choice => saved[p.name] ?? { on: !p.private && !p.org };

/** What `GET /api/recap` counts: the ticked projects, a private one with the name the user gave it. */
export function picks(projects: RecapProject[], saved: Record<string, Choice>): { name: string; as?: string }[] {
  return projects.flatMap((p) => {
    const c = choiceOf(p, saved);
    if (!c.on) return [];
    const as = p.private ? c.as?.trim() : undefined;
    return [as ? { name: p.name, as } : { name: p.name }];
  });
}

/** One card: a big number (counted up) or a name, the lines around it, the stickers above it, and how long it shows (`ms`). */
export type Card = { key: string; value: number | string; line: string; sub?: string; stickers?: Face[]; ms: number };

/** How long a card shows: time to read it, about 3 s for a short card and 5 s for one with a project or agent name. */
export const SHORT_MS = 3000;
export const NAMED_MS = 5000;

const plural = (n: number, one: string, many: string) => (n === 1 ? one : many);

/** A count as every card writes it: 1,204. */
export const num = (n: number) => n.toLocaleString("en-US");

const shortDate = (d: Date) => d.toLocaleDateString("en-US", { month: "short", day: "numeric" });

/** A YYYY-MM-DD local date as "Tuesday, Dec 15". */
export function dayName(date: string): string {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString("en-US", { weekday: "long", month: "short", day: "numeric" });
}

/** The cards in the order they play, then the summary; a period with nothing in it has one empty card. */
export function cards(w: Recap): Card[] {
  const g = w.github;
  const onGithub = g ? g.commits + g.prs_opened + g.prs_merged + g.reviews : 0;
  if (w.runs + w.prs_opened + w.prs_merged + w.issues_done + w.memories + onGithub === 0) {
    return [{ key: "empty", value: "Quiet so far", line: "Nothing ran in this period yet.", sub: "Start an agent on something, and it shows up here.", ms: SHORT_MS }];
  }
  const late = new Date(w.runs_from).getTime() > new Date(w.from).getTime();
  const out: Card[] = [{ key: "runs", value: w.runs, line: `agent ${plural(w.runs, "run", "runs")}`, sub: late ? `Counted since ${shortDate(new Date(w.runs_from))}.` : undefined, ms: SHORT_MS }];
  if (w.busiest_day) out.push({ key: "busiest", value: w.busiest_day.runs, line: `${plural(w.busiest_day.runs, "run", "runs")} on ${dayName(w.busiest_day.date)}`, sub: "Your busiest day.", ms: SHORT_MS });
  // Loft has no GitHub open time: a PR counts from when Loft first tracked it.
  out.push({ key: "prs", value: w.prs_opened, line: `pull ${plural(w.prs_opened, "request", "requests")} tracked`, sub: `${num(w.prs_merged)} merged.`, ms: SHORT_MS });
  out.push({ key: "issues", value: w.issues_done, line: `Loft ${plural(w.issues_done, "issue", "issues")} done`, ms: SHORT_MS });
  out.push({ key: "memories", value: w.memories, line: `${plural(w.memories, "memory", "memories")} saved`, sub: "Things your agents will know next time.", ms: SHORT_MS });
  out.push({
    key: "team",
    value: w.agents,
    line: `${plural(w.agents, "agent", "agents")}${w.teams ? ` in ${num(w.teams)} ${plural(w.teams, "team", "teams")}` : ""}`,
    ms: SHORT_MS,
  });
  if (w.top_agent) out.push({ key: "top-agent", value: w.top_agent.name, line: "your top agent", sub: `${num(w.top_agent.count)} ${plural(w.top_agent.count, "run", "runs")}.`, stickers: [w.top_agent.sticker], ms: NAMED_MS });
  if (w.top_project) out.push({ key: "project", value: w.top_project.name, line: "your top project", sub: `${num(w.top_project.count)} pull ${plural(w.top_project.count, "request", "requests")} merged.`, ms: NAMED_MS });
  // GitHub's cards, each when there's work there to tell: someone working alone reviews no one's PRs.
  if (g) {
    if (g.commits) out.push({ key: "commits", value: g.commits, line: `${plural(g.commits, "commit", "commits")} on GitHub`, ms: SHORT_MS });
    if (g.prs_opened) out.push({ key: "github-prs", value: g.prs_opened, line: `pull ${plural(g.prs_opened, "request", "requests")} opened on GitHub`, sub: `${num(g.prs_merged)} merged.`, ms: SHORT_MS });
    if (g.reviews) out.push({ key: "reviews", value: g.reviews, line: `pull ${plural(g.reviews, "request", "requests")} reviewed`, ms: SHORT_MS });
    const [top, ...rest] = g.top_repos;
    if (top) {
      const then = rest.length ? ` Then ${rest.map((r) => `${r.name} (${num(r.count)})`).join(" and ")}.` : "";
      out.push({ key: "repos", value: top.name, line: "your top repo on GitHub", sub: `${num(top.count)} pull ${plural(top.count, "request", "requests")} merged.${then}`, ms: NAMED_MS });
    }
  }
  out.push({ key: "summary", value: "That's the recap", line: `${num(w.runs)} ${plural(w.runs, "run", "runs")} · ${num(w.prs_merged)} merged · ${num(w.issues_done)} ${plural(w.issues_done, "issue", "issues")} done`, stickers: w.stickers, ms: SHORT_MS });
  return out;
}

/** A name's (or a title's) size in px: 60, or the stat size for a top agent's too long to leave its sticker room ("An agent
 *  on" and up to 60 letters of a private project's picked name). */
export const namePx = (card: Card) => (card.key === "top-agent" && String(card.value).length > 40 ? 40 : 60);

/** The final card's sticker sizes, in px: the largest at which everyone fits. */
const PHOTO_SIZES = [112, 96, 84, 72, 52, 44];
/** The top agent's sticker, in px. */
export const FACE = 168;
/** A sticker's drawing has room around it for its border and shadow (Sticker.tsx): 14 of its 128 units a side. */
const ROOM = 14 / 128;

/** Where a card's stickers sit in the free row above its value, `w` × `h` px, the same in the app and in the video. Both
 *  start at the text's left edge and sit on the row's bottom. The top agent's is one, `face` px. The final card's are a
 *  team photo: each overlaps the one before by 30%, each row the one above by 18%, and everyone shows. */
export function placeStickers(card: Card, w: number, h: number, face = FACE): { size: number; at: { x: number; y: number }[] } {
  const n = card.stickers?.length ?? 0;
  if (card.key === "top-agent") {
    const size = Math.max(0, Math.min(face, h));
    return { size, at: [{ x: -size * ROOM, y: h - size * 0.94 }] };
  }
  const perRow = (s: number) => Math.max(1, 1 + Math.floor((w + s * ROOM - s) / (s * 0.7)));
  const fits = (s: number) => s + (Math.ceil(n / perRow(s)) - 1) * s * 0.82 <= h;
  // More than fit at the smallest size (a huge team, a low window): smaller still, so nobody is left out.
  let size = PHOTO_SIZES.find(fits) ?? PHOTO_SIZES.at(-1)!;
  while (size > 12 && !fits(size)) size -= 4;
  const cols = perRow(size);
  const rows = Math.ceil(n / cols);
  return { size, at: Array.from({ length: n }, (_, i) => ({ x: (i % cols) * size * 0.7 - size * ROOM, y: h - size - (rows - 1 - Math.floor(i / cols)) * size * 0.82 })) };
}
