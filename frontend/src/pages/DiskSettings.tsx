import { useEffect, useState, type ReactNode } from "react";
import { Link, useLocation } from "react-router";
import { ChevronRight, TriangleAlert } from "lucide-react";
import { api, type CleanLog, type DiskWrites, type SsdWear, type WorkspaceSizes } from "../lib/api";
import { SettingsCard } from "../components/SettingsCard";
import { SettingsField as Field } from "../components/SettingsField";
import { HelpHint } from "../components/HelpHint";
import { CleanLogView } from "../components/CleanLog";
import { DayTotal } from "../components/DiskWritesRow";
import { SplitBar } from "../components/SplitBar";
import { errorText } from "../lib/useAction";
import { BUILD_OUTPUT_DAYS, DISK_WRITES_DAY_GB, IDLE_CLONE_DAYS, LOFT_WARN_GB, NOTES_WARN_MB, TRANSCRIPT_DAYS, buildOutputDaysError, cx, daysText, diskWritesDayGbError, fmtBytes, idleCloneDaysError, loftWarnGbError, notesWarnMbError, transcriptDaysError } from "../lib/format";
import { projectHref } from "../lib/projectPage";
import { dateLabel, dayLabel, overLine, rateDays, yearsText } from "../lib/diskWrites";
import { cleanOwner, diskCategories, followLog, sizesAge, type DiskCategory } from "../lib/clean";
import { usePoll } from "../hooks/usePoll";
import { relTime } from "../lib/time";

export type DiskProps = {
  idleHours: number;
  onIdleHours: (v: number) => void;
  /** As typed, maybe not a whole number in range (NaN when empty); `savedBuildDays` is what the sweep goes by. */
  buildDays: number;
  savedBuildDays: number;
  onBuildDays: (v: number) => void;
  /** As for `buildDays`, the days until the sweep deletes an idle clone git says is safe. */
  cloneDays: number;
  savedCloneDays: number;
  onCloneDays: (v: number) => void;
  /** As for `buildDays`, the days until the daily sweep deletes an agent's session transcripts, never its current one. */
  transcriptDays: number;
  savedTranscriptDays: number;
  onTranscriptDays: (v: number) => void;
  /** As for `buildDays`, the MB an agent's notes/ + scratch/ pass for a warning in Needs you. */
  notesMb: number;
  onNotesMb: (v: number) => void;
  /** As for `buildDays`, the GB Loft's total passes for a warning in Needs you. */
  loftGb: number;
  onLoftGb: (v: number) => void;
  /** As for `buildDays`, the GB written to the disk in a day for a warning in Needs you where the SSD wear can't be read; 0 is off, null is half the disk's size. */
  writesGb: number | null;
  savedWritesGb: number | null;
  onWritesGb: (v: number | null) => void;
};

/** A whole number (of days, of MB) typed in a field, NaN when empty, its refusal under it. */
function DaysInput({ id, days, range, error, onDays }: { id: string; days: number; range: { min: number; max: number }; error: string | null; onDays: (v: number) => void }) {
  return (
    <div className="space-y-1">
      <input
        id={id}
        className="input w-24"
        type="number"
        min={range.min}
        max={range.max}
        step={1}
        value={Number.isNaN(days) ? "" : days}
        aria-invalid={!!error}
        onChange={(e) => onDays(e.target.value.trim() === "" ? NaN : Number(e.target.value))}
      />
      {error && <p className="text-[12.5px] text-bad">{error}</p>}
    </div>
  );
}

/** One row of the card: its label, and its value once its own request answered, a skeleton bar until then, or the
 * error of that request alone. */
function Row({ label, help, value, error, children }: { label: string; help?: string; value: ReactNode; error?: string | null; children?: ReactNode }) {
  return (
    <div className="py-2.5" data-disk-row={label}>
      <div className="flex items-center gap-3 text-[13px]">
        <span className="text-fg">{label}</span>
        {help && <HelpHint label={label}>{help}</HelpHint>}
        <span className="ml-auto min-w-0 text-right text-fg-2">
          {error ? (
            <span role="alert" className="inline-flex items-center gap-1.5 text-bad [overflow-wrap:anywhere]"><TriangleAlert className="size-3.5 shrink-0" />{error}</span>
          ) : value ?? <span aria-hidden className="skeleton inline-block h-3 w-24 rounded-md align-middle" />}
        </span>
      </div>
      {children}
    </div>
  );
}

/** "Loft uses": what Loft keeps on disk by category, biggest first, each line leading to Clean with only its rows; the
 * models' leads nowhere, as nothing deletes them. */
function LoftUses({ categories }: { categories: DiskCategory[] }) {
  return <SplitBar parts={categories.map((c) => ({ key: c.key, name: c.name, size: c.bytes, color: c.color, value: fmtBytes(c.bytes), to: c.to, note: !c.to && " · not deletable" }))} />;
}

/** "Disk writes"' breakdown (#1271, #854): the last 24 h by Loft itself, its agents (the top ones under them, each
 * leading to its chat, and the others together), each project's Loft CI (leading to its page) and the rest, which add up to the disk's total; then each of the last 7
 * days' total, marked when it passed the warning. */
function WritesBreakdown({ w }: { w: NonNullable<DiskWrites> }) {
  const others = w.day.agents - w.day.top.reduce((t, a) => t + a.bytes, 0);
  const rows: { key: string; name: string; bytes: number; to?: string; agent?: boolean }[] = [
    { key: "loft", name: "Loft itself", bytes: w.day.loft },
    { key: "agents", name: "Agents", bytes: w.day.agents },
    ...w.day.top.map((a) => ({ key: a.id, name: a.name ?? "A deleted agent", bytes: a.bytes, to: a.name ? `/agents/${a.id}` : undefined, agent: true })),
    ...(others > 0 ? [{ key: "others", name: "Other agents", bytes: others, agent: true }] : []),
    ...w.day.loft_ci.map((c) => ({ key: `ci:${c.project}`, name: `Loft CI · ${c.project}`, bytes: c.bytes, to: projectHref(c.project) })),
    { key: "unattributed", name: "Not attributed · other programs, swap", bytes: w.day.unattributed },
  ];
  const now = new Date();
  const grid = "grid grid-cols-[minmax(0,1fr)_72px] items-center gap-2.5 rounded-lg px-1.5 py-[5px] text-[13px]";
  return (
    <div className="mt-1.5">
      <div className="text-[12px] text-fg-3">{dayLabel(w, now)} · the parts are approximate</div>
      <ul className="-mx-1.5 mt-1">
        {rows.map((r) => {
          const line = (
            <>
              <span title={r.name} className={cx("min-w-0 truncate", r.agent ? "pl-4 text-fg-2" : "text-fg")}>{r.name}</span>
              <span className={cx("text-right font-mono text-[12px] tabular-nums", r.agent ? "text-fg-2" : "text-fg")}>{fmtBytes(r.bytes)}</span>
            </>
          );
          return (
            <li key={r.key} data-writes-row={r.key}>
              {r.to ? <Link to={r.to} className={cx(grid, "hover:bg-white/[0.04]")}>{line}</Link> : <div className={grid}>{line}</div>}
            </li>
          );
        })}
      </ul>
      {w.days.length > 0 && (
        <>
          <div className="mt-2 text-[12px] text-fg-3">Last 7 days</div>
          <ul className="-mx-1.5 mt-1">
            {w.days.map((d) => {
              const over = overLine(w, d.total);
              return (
                <li key={d.date} data-writes-day={d.date} className={grid}>
                  <span className="min-w-0 truncate text-fg">
                    {dateLabel(d.date, now)}
                    {over && <span className="text-[12px] text-warn"> · over the warning</span>}
                  </span>
                  <span className={cx("text-right font-mono text-[12px] tabular-nums", over ? "text-warn" : "text-fg")}>{fmtBytes(d.total)}</span>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}

/** "SSD wear" (#856): the years left of the drive's rated life at the last days' rate, and under them what it says of
 * itself and that rate. "Not available" where Loft can't read it: Needs you warns there by the day's line, unless it is
 * off (`lineGb` 0). */
function WearRow({ wear, lineGb }: { wear: SsdWear | null; lineGb: number }) {
  const p = wear?.projection;
  const value = !wear ? "Not available" : !p ? "Projection after a day of readings" : (
    <span className={p.years < wear.warn_years ? "text-warn" : "text-fg"}>
      {yearsText(p).split(/([\d.]+)/).map((t, i) => (i % 2 ? <span key={i} className="font-mono">{t}</span> : t))}{p.years > 0 && " left"}
    </span>
  );
  const rows = wear ? [
    { key: "used", name: "Rated life used", value: `${wear.used_percent}%` },
    { key: "written", name: "Written since new", value: fmtBytes(wear.written) },
    ...(p ? [{ key: "rate", name: `Written a day, ${rateDays(p.days)}`, value: fmtBytes(p.bytes_per_day) }] : []),
  ] : [];
  const note = !wear ? `Loft can't read this disk's own health record${lineGb > 0 ? ", so Needs you warns by the day's total instead" : ""}.` : p && p.days < 7 ? "Loft has less than 7 days of Disk writes yet: the projection goes by the days it has." : null;
  return (
    <Row label="SSD wear" help={`What the drive's own health record says, read on macOS only for now, and how long its rated life would last at the rate of Disk writes of the last 7 days. The rated life is an estimate: what was written since new over the percentage used. While that is 0%, Loft takes a low guess and says "more than". A drive can outlive its rated life. Under ${wear?.warn_years ?? 5} years, Needs you warns.`} value={value}>
      {rows.length > 0 && (
        <ul className="-mx-1.5 mt-1">
          {rows.map((r) => (
            <li key={r.key} data-wear-row={r.key} className="grid grid-cols-[minmax(0,1fr)_72px] items-center gap-2.5 rounded-lg px-1.5 py-[5px] text-[13px]">
              <span className="min-w-0 truncate text-fg">{r.name}</span>
              <span className="text-right font-mono text-[12px] tabular-nums text-fg">{r.value}</span>
            </li>
          ))}
        </ul>
      )}
      {note && <p className="mt-1 text-[12px] text-fg-3">{note}</p>}
    </Row>
  );
}

/** Settings → Disk: the free space, what Loft uses by category, and the last clean, each filled in when its own request
 * answers; Check space opens Clean, which lists the agents' Simulator devices too. The sweep's numbers are folded under
 * Automatic cleanup settings. */
export function DiskSettings({ idleHours, onIdleHours, buildDays, savedBuildDays, onBuildDays, cloneDays, savedCloneDays, onCloneDays, transcriptDays, savedTranscriptDays, onTranscriptDays, notesMb, onNotesMb, loftGb, onLoftGb, writesGb, savedWritesGb, onWritesGb }: DiskProps) {
  const [s, setS] = useState<WorkspaceSizes | null>(null);
  const [sErr, setSErr] = useState<string | null>(null);
  const [last, setLast] = useState<CleanLog | null>(null);
  const [lastErr, setLastErr] = useState<string | null>(null);
  // The log on screen: live while cleaning, then the summary.
  const [shown, setShown] = useState<CleanLog | null>(null);
  const [open, setOpen] = useState(false);
  // Disk writes, where the server can read them: null hides their row and their warning.
  const [writes, setWrites] = useState<DiskWrites>(null);
  // Read again once a new line is saved: the days over it are marked by it.
  useEffect(() => {
    api.diskWrites().then(setWrites).catch(() => {});
  }, [savedWritesGb]);
  useEffect(() => {
    api.workspaces().then(setS).catch((e) => setSErr(errorText(e)));
    api.cleanLog().then(setLast).catch((e) => setLastErr(errorText(e)));
  }, []);
  // `?log=sweep` or `?log=clean` (the update status's link while a restart waits for one): that run's log, live. On
  // each visit to the link, also when Settings is already open.
  const location = useLocation();
  useEffect(() => {
    const log = new URLSearchParams(location.search).get("log");
    if (log === "sweep" || log === "clean") api.cleanLog(log === "sweep").then((l) => { setFails(0); setShown(l); }).catch(() => {});
  }, [location.key]); // eslint-disable-line react-hooks/exhaustive-deps
  // Old sizes are measured again in the background: the new ones show once done.
  usePoll(s?.measuring ? () => api.workspaces().then(setS).catch(() => {}) : null, 3000);
  // A sweep or clean that was running when the page loaded: the row and its log follow it until it ends.
  usePoll(last?.running ? () => api.cleanLog().then(setLast).catch(() => {}) : null, 2000);
  // The log on screen follows its own run, a sweep or the user's clean, never the other one. Three failed polls in a
  // row: it says it lost touch instead of spinning on.
  const [fails, setFails] = useState(0);
  usePoll(shown?.running ? () => api.cleanLog(!!shown.sweep).then((l) => { setFails(0); setShown((cur) => followLog(cur, l)); }).catch(() => setFails((n) => n + 1)) : null, 2000);
  const name = (id: string) => cleanOwner(s?.agents, id);
  const low = s?.free_bytes != null && s.free_bytes < s.low_disk_bytes;
  // The day's line warns only where the SSD wear can't be read.
  const dayLine = writes && !writes.wear;
  const errors = [buildOutputDaysError(buildDays), idleCloneDaysError(cloneDays), transcriptDaysError(transcriptDays), notesWarnMbError(notesMb), loftWarnGbError(loftGb), dayLine ? diskWritesDayGbError(writesGb) : null];
  // A refused number opens the fold, so the error under it shows.
  const unfolded = open || errors.some(Boolean);
  const free = s && (s.free_bytes == null ? "Unknown" : <span className={cx(low && "text-warn")}>{fmtBytes(s.free_bytes)} free{low && " · disk almost full"}</span>);
  const cleaned = last && (last.at ? (
    <>
      {relTime(last.at)} · freed {fmtBytes(last.freed_bytes)}
      {last.failed > 0 && <span className="text-bad"> · {last.failed} failed</span>}
      <button type="button" className="ml-2 text-accent hover:underline" onClick={() => { setFails(0); setShown(last); }}>View log</button>
    </>
  ) : "Never");
  return (
    <SettingsCard id="workspaces" title="Disk">
      <div className="divide-y divide-line border-t border-line">
        <Row label="Free space" value={free} error={sErr} />
        <Row label="Loft uses" value={s && <span className="font-mono text-fg">{fmtBytes(s.loft.total_bytes)}</span>} error={sErr}>
          {s && !sErr && <LoftUses categories={diskCategories(s.loft)} />}
        </Row>
        {writes && <div id="ssd-wear" className="scroll-mt-20"><WearRow wear={writes.wear} lineGb={writes.line_gb} /></div>}
        {writes && (
          <div id="disk-writes" className="scroll-mt-20">
            <Row label="Disk writes" help="Everything written to the disk Loft's data is on, by every program, from the system's own counter. Writes are what wear an SSD out. The total is exact. The parts are approximate: every few seconds Loft reads the processes it, its agents and Loft CI started, so what one wrote just before it ended can end up in Not attributed. So does what a service outside Loft writes, like a local database." value={<DayTotal w={writes} className="text-fg" />}>
              <WritesBreakdown w={writes} />
            </Row>
          </div>
        )}
        <Row label="Last clean" value={cleaned} error={lastErr} />
        <Row
          label="Rust build cache"
          help="sccache, shared by agents. Off unless a project turns it on in its Project settings. Install it with brew install sccache."
          value={s && (s.sccache.installed ? `${fmtBytes(s.sccache.bytes)} of ${fmtBytes(s.sccache.limit_bytes)}` : "Not installed")}
          error={sErr}
        />
        <div className="flex items-center gap-3 py-2.5">
          {!sErr && <span role="status" className="text-[12.5px] text-fg-3">{s ? sizesAge(s) : "Measuring workspaces…"}</span>}
          <Link to="/settings/mac/clean" className="btn ml-auto shrink-0">Check space</Link>
        </div>
        <div className="space-y-4 pt-2.5">
          <div className="flex items-center gap-2">
            <button type="button" aria-expanded={unfolded} className="inline-flex items-center gap-1 text-[13px] text-fg-2 hover:text-fg" onClick={() => setOpen(!unfolded)}>
              <ChevronRight className={cx("size-3.5 transition-transform", unfolded && "rotate-90")} />
              Automatic cleanup settings
            </button>
            <HelpHint label="Automatic cleanup">
              Check space lists what's in every agent's workspace, and on a Mac each agent's Simulator device; Delete selected removes what you tick (a device has its data erased, and stays). A clone, a main clone too, can be ticked once git says everything in it is pushed (the agent clones it again); notes and uploads stay unless you tick them. Loft also removes build output untouched for {daysText(savedBuildDays)}, daily and in the workspaces of a ticket's agents when it ends, and the same in Xcode's DerivedData from agents' builds (your projects' entries stay), a clone untouched for {daysText(savedCloneDays)} once git says everything in it is pushed (its DerivedData goes with it), a ticket's scratch folder when its Delivery closes the ticket (once the agent's run ends), or else a day after the ticket closes, whatever its repos hold (scratch is throwaway: no git check), and other scratch and test output in notes after 7 days. Daily, it also cleans up git in agents' clones (git gc), keeping everything a branch, tag, stash or reflog reaches. An agent's Simulator device has its data erased when a Delivery of its team ends (once its run ends), and after {daysText(savedCloneDays)} unused; the device stays, and your own devices are never touched. Agents' session transcripts untouched for {daysText(savedTranscriptDays)} go daily too, never an agent's current session, nor your own sessions in your projects. Notes and scratch past the warning are never deleted for it: Needs you tells you, and Clean marks the agent.
            </HelpHint>
          </div>
          {unfolded && (
            <>
              <Field label="Idle timeout (hours)" hint="Then Loft stops what the agent left running." help="That means processes like a dev server, and the agent's Simulator device is shut down. Devices left under an agent's old name, or of a deleted agent, are deleted. Your own devices are never touched.">
                {(id) => (
                  <input id={id} className="input w-24" type="number" min={1} value={idleHours} onChange={(e) => onIdleHours(Math.max(1, Math.round(Number(e.target.value)) || 1))} />
                )}
              </Field>
              <Field label="Delete build output untouched for (days)" hint="The daily sweep removes it, like target or node_modules." help={`Only folders a build tool makes again, beside the file that proves it, or outside clones holding the file their tool leaves (docs/sweep-rules.md). A working agent's folders and folders git tracks stay. ${BUILD_OUTPUT_DAYS.default} by default.`}>
                {(id) => <DaysInput id={id} days={buildDays} range={BUILD_OUTPUT_DAYS} error={errors[0]} onDays={onBuildDays} />}
              </Field>
              <Field label="Delete clones untouched for (days)" hint="Once git says everything in the clone is pushed." help={`The daily sweep deletes a clone or worktree in an agent's workspace. Git is checked again just before: anything uncommitted, unpushed, stashed or tagged only locally keeps the clone, and the log says why. A working agent's clones stay. The agent clones the project again on its next ticket. Scratch folders don't wait for these days: a ticket's goes when its Delivery closes it, or a day after it closes otherwise, with no git check. An agent's Simulator device unused this long has its data erased (the device stays). ${IDLE_CLONE_DAYS.default} by default.`}>
                {(id) => <DaysInput id={id} days={cloneDays} range={IDLE_CLONE_DAYS} error={errors[1]} onDays={onCloneDays} />}
              </Field>
              <Field label="Delete transcripts untouched for (days)" hint="The daily sweep removes them. An agent's current session always stays." help={`Claude Code's transcripts of the agents' past sessions, kept only to resume one. A working agent's stay, and so do your own sessions in your projects. Clean lists each agent's in one row. ${TRANSCRIPT_DAYS.default} by default.`}>
                {(id) => <DaysInput id={id} days={transcriptDays} range={TRANSCRIPT_DAYS} error={errors[2]} onDays={onTranscriptDays} />}
              </Field>
              <Field label="Warn when an agent's notes/ + scratch/ pass (MB)" hint="Needs you says so, and Clean marks the agent." help={`Measured when the agent's run ends and after each sweep or clean. A warning you dismissed shows again the next time they pass. Nothing is deleted for the warning: you pick what goes in Clean. ${NOTES_WARN_MB.default} by default.`}>
                {(id) => <DaysInput id={id} days={notesMb} range={NOTES_WARN_MB} error={errors[3]} onDays={onNotesMb} />}
              </Field>
              <Field label="Warn when Loft's total passes (GB)" hint="Needs you says so. Nothing is deleted for it." help={`Loft uses, above: everything Loft keeps on disk. Measured when Loft starts, after each sweep or clean, and when this page or Clean shows the sizes. A warning you dismissed shows again the next time the total passes. It isn't a cap: you pick what goes in Clean. ${LOFT_WARN_GB.default} by default.`}>
                {(id) => <DaysInput id={id} days={loftGb} range={LOFT_WARN_GB} error={errors[4]} onDays={onLoftGb} />}
              </Field>
              {dayLine && (
                <Field label="Warn when the disk writes of a day pass (GB)" hint="Needs you shows the total and its parts. 0 turns it off." help={`Disk writes, above, from midnight to midnight, by every program. A warning you dismissed shows again on the next day over it. It isn't a cap: Loft never holds a ticket or a CI run for it. ${writes.default_line_gb} by default, half the disk's size.`}>
                  {/* The default typed is the default kept: it follows the disk's size. */}
                  {(id) => <DaysInput id={id} days={writesGb ?? writes.default_line_gb} range={DISK_WRITES_DAY_GB} error={errors[5]} onDays={(v) => onWritesGb(v === writes.default_line_gb ? null : v)} />}
                </Field>
              )}
            </>
          )}
        </div>
      </div>
      {shown && <CleanLogView log={shown} name={name} lost={fails >= 3} onClose={() => setShown(null)} />}
    </SettingsCard>
  );
}
