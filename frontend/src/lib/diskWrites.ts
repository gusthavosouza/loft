import type { DiskWrites } from "./api";
import { fmtBytes } from "./format";
import { fmtClock } from "./time";

/** Since when "today" counts: midnight, or when Loft started reading after it (the history is in memory only). */
function from(w: NonNullable<DiskWrites>, now: Date): string {
  const since = w.since ? new Date(w.since) : null;
  const midnight = new Date(now);
  midnight.setHours(0, 0, 0, 0);
  return since && since > midnight ? `since ${fmtClock(since)}` : "today";
}

/** The This Mac menu's line: "Loft wrote 2.1 GB today · agents 1.8 GB". */
export function writesLine(w: NonNullable<DiskWrites>, now: Date): string {
  return `Loft wrote ${fmtBytes(w.today.loft)} ${from(w, now)} · agents ${fmtBytes(w.today.agents)}`;
}

/** The breakdown's heading: the last 24 h, or since Loft started reading when that's later. */
export function dayLabel(w: NonNullable<DiskWrites>, now: Date): string {
  const since = w.since ? new Date(w.since) : null;
  return since && now.getTime() - since.getTime() < 24 * 3600_000 ? `Since ${fmtClock(since)}` : "Last 24 h";
}
