import { useEffect, useState, type ReactNode } from "react";
import { Link, useLocation } from "react-router";
import { ChevronRight, TriangleAlert } from "lucide-react";
import { api, type CleanLog, type DiskWrites, type WorkspaceSizes } from "../lib/api";
import { SettingsCard } from "../components/SettingsCard";
import { SettingsField as Field } from "../components/SettingsField";
import { HelpHint } from "../components/HelpHint";
import { CleanLogView } from "../components/CleanLog";
import { errorText } from "../lib/useAction";
import { BUILD_OUTPUT_DAYS, DISK_WRITES_WARN_GB, IDLE_CLONE_DAYS, LOFT_WARN_GB, NOTES_WARN_MB, TRANSCRIPT_DAYS, buildOutputDaysError, cx, daysText, diskWritesWarnGbError, fmtBytes, idleCloneDaysError, loftWarnGbError, notesWarnMbError, transcriptDaysError } from "../lib/format";
import { dayLabel, writesLine } from "../lib/diskWrites";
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
  /** As for `buildDays`, the GB Loft and its agents write in 24 h for a warning in Needs you; 0 is off. */
  writesGb: number;
  onWritesGb: (v: number) => void;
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

/** "Loft uses": the bar of what Loft keeps on disk, a segment per category as big as it (2px apart), and under it the
 * legend, biggest first, each line leading to Clean with only its rows; the models' leads nowhere, as nothing deletes
 * them. */
function LoftUses({ categories }: { categories: DiskCategory[] }) {
  return (
    <>
      <div className="mt-2 flex h-2.5 gap-0.5 overflow-hidden rounded-full" aria-hidden data-disk-bar>
        {categories.filter((c) => c.bytes > 0).map((c) => <i key={c.key} className={c.color} style={{ flex: c.bytes }} />)}
      </div>
      <ul className="-mx-1.5 mt-2">
        {categories.map((c) => {
          const line = (
            <>
              <span aria-hidden className={cx("size-[7px] rounded-full", c.color)} />
              <span className="min-w-0 truncate text-fg">
                {c.name}
                {!c.to && <span className="text-[12px] text-fg-3"> · not deletable</span>}
              </span>
              <span className="text-right font-mono text-[12px] tabular-nums text-fg">{fmtBytes(c.bytes)}</span>
              <span className="text-fg-3">{c.to && <ChevronRight className="size-3" />}</span>
            </>
          );
          const grid = "grid grid-cols-[10px_minmax(0,1fr)_64px_14px] items-center gap-2.5 rounded-lg px-1.5 py-[5px] text-[13px]";
          return (
            <li key={c.key} data-disk-category={c.key}>
              {c.to ? <Link to={c.to} className={cx(grid, "hover:bg-white/[0.04]")}>{line}</Link> : <div className={grid}>{line}</div>}
            </li>
          );
        })}
      </ul>
    </>
  );
}

/** "Disk writes"' breakdown for the last 24 h (#1271): Loft itself, the top agents (each leading to its chat), the
 * other agents together, and the whole disk, every app's writes included. */
function WritesBreakdown({ w }: { w: NonNullable<DiskWrites> }) {
  const others = w.day.agents - w.day.top.reduce((t, a) => t + a.bytes, 0);
  const rows: { key: string; name: string; bytes: number; to?: string; muted?: boolean }[] = [
    { key: "loft", name: "Loft itself", bytes: w.day.loft },
    ...w.day.top.map((a) => ({ key: a.id, name: a.name ?? "A deleted agent", bytes: a.bytes, to: a.name ? `/agents/${a.id}` : undefined })),
    ...(others > 0 ? [{ key: "others", name: "Other agents", bytes: others }] : []),
    ...(w.day.disk != null ? [{ key: "disk", name: "Whole disk · every app", bytes: w.day.disk, muted: true }] : []),
  ];
  const grid = "grid grid-cols-[minmax(0,1fr)_72px] items-center gap-2.5 rounded-lg px-1.5 py-[5px] text-[13px]";
  return (
    <div className="mt-1.5">
      <div className="text-[12px] text-fg-3">{dayLabel(w, new Date())}</div>
      <ul className="-mx-1.5 mt-1">
        {rows.map((r) => {
          const line = (
            <>
              <span className={cx("min-w-0 truncate", r.muted ? "text-fg-3" : "text-fg")}>{r.name}</span>
              <span className={cx("text-right font-mono text-[12px] tabular-nums", r.muted ? "text-fg-3" : "text-fg")}>{fmtBytes(r.bytes)}</span>
            </>
          );
          return (
            <li key={r.key} data-writes-row={r.key}>
              {r.to ? <Link to={r.to} className={cx(grid, "hover:bg-white/[0.04]")}>{line}</Link> : <div className={grid}>{line}</div>}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

/** Settings → Disk: the free space, what Loft uses by category, and the last clean, each filled in when its own request
 * answers; Check space opens Clean, which lists the agents' Simulator devices too. The sweep's numbers are folded under
 * Automatic cleanup settings. */
export function DiskSettings({ idleHours, onIdleHours, buildDays, savedBuildDays, onBuildDays, cloneDays, savedCloneDays, onCloneDays, transcriptDays, savedTranscriptDays, onTranscriptDays, notesMb, onNotesMb, loftGb, onLoftGb, writesGb, onWritesGb }: DiskProps) {
  const [s, setS] = useState<WorkspaceSizes | null>(null);
  const [sErr, setSErr] = useState<string | null>(null);
  const [last, setLast] = useState<CleanLog | null>(null);
  const [lastErr, setLastErr] = useState<string | null>(null);
  // The log on screen: live while cleaning, then the summary.
  const [shown, setShown] = useState<CleanLog | null>(null);
  const [open, setOpen] = useState(false);
  // Disk writes, where the server reads them (macOS): null hides their row and their warning.
  const [writes, setWrites] = useState<DiskWrites>(null);
  useEffect(() => {
    api.diskWrites().then(setWrites).catch(() => {});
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
  const errors = [buildOutputDaysError(buildDays), idleCloneDaysError(cloneDays), transcriptDaysError(transcriptDays), notesWarnMbError(notesMb), loftWarnGbError(loftGb), writes ? diskWritesWarnGbError(writesGb) : null];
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
        {writes && (
          <div id="disk-writes" className="scroll-mt-20">
            <Row label="Disk writes" help="What Loft's own process and its agents' processes wrote, from macOS's counters, read once a minute. Writes are what wear an SSD out. Kept in memory only: after a restart they count again from then." value={writesLine(writes, new Date())}>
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
              {writes && (
                <Field label="Warn when Loft and its agents write more than (GB in 24 h)" hint="Needs you names the top writer. 0 turns it off." help={`Disk writes, above. Needs you also warns when Loft's own process writes over ten times its usual hourly rate in an hour (and at least 1 GB). One warning per spike: a dismissed one shows again at the next. Nothing is stopped for it. ${DISK_WRITES_WARN_GB.default} by default.`}>
                  {(id) => <DaysInput id={id} days={writesGb} range={DISK_WRITES_WARN_GB} error={errors[5]} onDays={onWritesGb} />}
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
