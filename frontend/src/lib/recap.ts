// Loft Recap (#1291, v0 #1287): the story's cards from `GET /api/recap`. Counts and names only.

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
  top_agent: { name: string; count: number } | null;
  top_project: { name: string; count: number } | null;
};

export const PERIODS: [Period, string][] = [
  ["2w", "Last 2 weeks"],
  ["month", "This month"],
  ["year", "This year"],
];

/** One card: a big number (counted up) or a name, the lines around it, and how long it shows (`ms`). */
export type Card = { key: string; value: number | string; line: string; sub?: string; ms: number };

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
  if (w.runs + w.prs_opened + w.prs_merged + w.issues_done + w.memories === 0) {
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
    sub: w.top_agent ? `${w.top_agent.name} ran the most: ${num(w.top_agent.count)} ${plural(w.top_agent.count, "run", "runs")}.` : undefined,
    ms: w.top_agent ? NAMED_MS : SHORT_MS,
  });
  if (w.top_project) out.push({ key: "project", value: w.top_project.name, line: "your top project", sub: `${num(w.top_project.count)} pull ${plural(w.top_project.count, "request", "requests")} merged.`, ms: NAMED_MS });
  out.push({ key: "summary", value: "That's the recap", line: `${num(w.runs)} ${plural(w.runs, "run", "runs")} · ${num(w.prs_merged)} merged · ${num(w.issues_done)} ${plural(w.issues_done, "issue", "issues")} done`, ms: SHORT_MS });
  return out;
}
