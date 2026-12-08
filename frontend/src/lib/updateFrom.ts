import type { UpdateStatus } from "./api";

/** What Update from suggests: the default branch and develop. Any other branch of origin can be typed. */
export const UPDATE_BRANCHES = ["main", "develop"];

/** "follows main · runs abc1234": the branch Loft follows and the commit it runs, which is on another branch while a
 * switch waits or after its build failed. Just the commit when it follows none (detached). */
export function runningOn(s: Pick<UpdateStatus, "branch" | "current">): string {
  return [s.branch && `follows ${s.branch}`, `runs ${s.current}`].filter(Boolean).join(" · ");
}

/** The Update status as a dot, a short label (the top bar's pill), its state as the status menu says it, and the
 * sentence behind it; null when off, or for a phase this app doesn't know. */
export function updateView(s: UpdateStatus): { dot: string; label: string; state: string; title: string } | null {
  const agents = `${s.running_agents} agent${s.running_agents === 1 ? "" : "s"}`;
  const from = s.branch ? ` from ${s.branch}` : "";
  const views: Partial<Record<string, [string, string, string, string]>> = {
    up_to_date: ["bg-good", "up to date", "Up to date", `Running ${s.current}${from}, the latest commit.`],
    waiting: ["bg-warn animate-pulse-soft", "update waiting", `Waiting for ${agents}`, `${s.latest}${from} is available. Installs once ${agents} finish.`],
    updating: ["bg-warn animate-pulse-soft", "updating…", "Updating…", `Building ${s.latest}${from}; loft restarts when done.`],
    restart: ["bg-warn animate-pulse-soft", "restart to update", "Restart to update", s.why ?? "A newer build is on disk than the one running."],
    error: ["bg-bad", "update failed", "Failed", s.error ?? "Update failed."],
    blocked: ["bg-warn", "can't update", "Can't update", s.why ?? "Loft's checkout can't be updated."],
  };
  const v = views[s.phase];
  return v ? { dot: v[0], label: v[1], state: v[2], title: v[3] } : null;
}

/** Shown before a switch is saved. It names no branch: it is an alert, and would be read again on each keystroke. */
export const SWITCH_WARNING = "Saving switches Loft to this branch: it rebuilds and restarts once no agent runs. An older branch may not read data a newer build wrote.";

/** Whether saving `value` (the draft) switches Loft off the branch it follows now (`following`). */
export function switches(value: string, following: string): boolean {
  const to = value.trim();
  return !!to && to !== following;
}
