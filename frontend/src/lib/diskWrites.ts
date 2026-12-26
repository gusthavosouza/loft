import type { DiskWrites, SsdWear } from "./api";
import { fmtBytes } from "./format";
import { fmtClock } from "./time";

/** When Loft started reading, if that's less than 24 h ago: the last 24 h count from then. */
function daySince(w: NonNullable<DiskWrites>, now: Date): Date | null {
  const since = w.since ? new Date(w.since) : null;
  return since && now.getTime() - since.getTime() < 24 * 3600_000 ? since : null;
}

/** The breakdown's heading: the last 24 h, or since Loft started reading when that's later. */
export function dayLabel(w: NonNullable<DiskWrites>, now: Date): string {
  const since = daySince(w, now);
  return since ? `Since ${fmtClock(since)}` : "Last 24 h";
}

/** The disk's total and the time it covers: "96 GB", "in 24 h". */
export function dayLine(w: NonNullable<DiskWrites>, now: Date): [size: string, span: string] {
  const since = daySince(w, now);
  return [fmtBytes(w.day.total), since ? `since ${fmtClock(since)}` : "in 24 h"];
}

/** A day of the history, "2026-12-20", as "Today" or "Sun, Dec 20". */
export function dateLabel(date: string, now: Date, locale?: string): string {
  const [y, m, d] = date.split("-").map(Number);
  const day = new Date(y, m - 1, d);
  return day.toDateString() === now.toDateString() ? "Today" : day.toLocaleDateString(locale, { weekday: "short", month: "short", day: "numeric" });
}

/** Whether a day's total passed the line Needs you warns at. Never where the SSD wear is read: the projection warns
 * there, not the line. */
export function overLine(w: NonNullable<DiskWrites>, total: number): boolean {
  return !w.wear && w.line_gb > 0 && total > w.line_gb * 1e9;
}

/** The years the drive would last, as a row's value: "4.2 years", "More than 84 years". Never rounded up, so "more
 * than" holds and what warns never reads as the 5 it is under (as the Needs you item says it, disk_writes.rs). */
export function yearsText({ years, at_least }: NonNullable<SsdWear["projection"]>): string {
  if (years <= 0) return "Past its rated life";
  if (years < 0.1) return "Under 0.1 years";
  return `${at_least ? "More than " : ""}${years < 10 ? (Math.floor(years * 10) / 10).toFixed(1) : Math.floor(years)} years`;
}

/** The days a rate is of: "last 7 days", "last day". */
export function rateDays(days: number): string {
  return days === 1 ? "last day" : `last ${days} days`;
}
