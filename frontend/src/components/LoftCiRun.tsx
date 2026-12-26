import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, ChevronRight, Repeat, TriangleAlert, X } from "lucide-react";
import { api } from "../lib/api";
import { cx } from "../lib/format";
import { errorText } from "../lib/useAction";
import { useNow } from "../lib/useNow";
import { useRunAgain } from "../lib/useRunAgain";
import { ActionButton } from "./ActionButton";
import { ErrorLine } from "./Callout";
import { ciMark, commandMark, commandTime, isErrorLine, logTail, openedCommand, runHead, runNote, skippedNote, skippedWhy, slowCommand, waitLine, type CiCommand, type CiRun, type CiRunBrief, type Tone } from "../lib/loftCi";

const TONE: Record<Tone, string> = { muted: "text-fg-3", good: "text-good", bad: "text-bad", warn: "text-warn" };

/** A CI run's text with its names in backticks (a CI lock, a command) in the mono face. */
export function CiText({ text }: { text: string }) {
  return <>{text.split("`").map((t, i) => (i % 2 ? <span key={i} className="font-mono text-fg-2">{t}</span> : t))}</>;
}

/** The line under a ticket (or the final review) whose CI run waits in line, while the run is closed: why it waits and
 *  who is ahead, in `{colors.fg-3}`. Nothing when it doesn't wait. */
export function LoftCiWaitLine({ run, className }: { run: CiRunBrief | null | undefined; className?: string }) {
  const text = waitLine(run);
  if (!text) return null;
  return <span className={cx("text-[12px] text-fg-3 [overflow-wrap:anywhere]", className)} data-loft-ci-wait><CiText text={text} /></span>;
}

/** The warning of a CI run's slow command, in `{colors.warn}`, with **Cancel and run again**: under a ticket (or the final
 *  review) while the run is closed, at the top of the run once it's open (`open`: the button at the right). On a phone the
 *  button has a line of its own, 44px high. Nothing while no command is slow. */
export function LoftCiSlowLine({ run, open, className }: { run: CiRunBrief | CiRun | null | undefined; open?: boolean; className?: string }) {
  const now = useNow(1000, run?.state === "running" && !!run.pace);
  const slow = slowCommand(run, now);
  if (!run || !slow) return null;
  return <SlowCommand id={run.id} text={slow.text} open={open} className={className} />;
}

function SlowCommand({ id, text, open, className }: { id: string; text: string; open?: boolean; className?: string }) {
  const again = useRunAgain(id);
  return (
    // Above the title's whole-row link, so the button takes its own clicks.
    <div className={cx("relative z-10 flex flex-wrap items-center gap-x-2.5 gap-y-1.5", className)} data-loft-ci-slow>
      <span className={cx("inline-flex min-w-0 items-start gap-1.5 text-[12.5px] text-warn max-md:basis-full", open && "md:flex-1")}>
        <TriangleAlert className="mt-[3px] size-3.5 shrink-0" aria-hidden />
        <span className="min-w-0 tabular-nums [overflow-wrap:anywhere]">{text}</span>
      </span>
      <ActionButton
        type="button"
        variant="secondary"
        className={cx("shrink-0 px-2.5 py-1 text-[12px] max-md:h-11 max-md:px-3 max-md:text-[13px]", again.busy && "animate-breathe")}
        pending={again.busy}
        pendingLabel="Cancelling…"
        onClick={again.run}
      >
        Cancel and run again
      </ActionButton>
      <ErrorLine error={again.error} className={open ? "basis-full" : undefined} />
    </div>
  );
}

/** The live dot: `{colors.accent}`, 6px, pulsing. */
export const LiveDot = () => <span className="size-1.5 shrink-0 rounded-full bg-accent shadow-[0_0_0_3px_rgb(200_242_109/0.18)] motion-safe:animate-[pulse-soft_1.8s_ease-in-out_infinite]" aria-hidden />;

/** A ticket's `loft-ci` verdict in its row: its CI run's state in a word or a mark, a button that opens the run under
 *  the row. Above the title's whole-row link (`relative z-10`); running, its time runs. */
export function LoftCiMark({ run, error, open, onToggle }: { run: CiRunBrief | null | undefined; error: string | null | undefined; open: boolean; onToggle: () => void }) {
  const now = useNow(1000, run?.state === "running");
  const m = ciMark(run, error, now);
  if (!m) return null;
  // Loft couldn't ask for a CI run: nothing to open.
  if (!run) return <span className={cx("whitespace-nowrap", TONE[m.tone])} data-loft-ci-mark="error">{m.text}</span>;
  return (
    <button
      type="button"
      className={cx(
        "hit-44 relative z-10 -mx-[5px] inline-flex items-center gap-[5px] rounded-full px-[5px] whitespace-nowrap",
        TONE[m.tone],
        open ? "bg-white/[0.06]" : "underline decoration-white/25 decoration-dotted underline-offset-[3px] hover:bg-white/[0.04]",
      )}
      aria-expanded={open}
      title={open ? "Close the CI run" : "Open the CI run"}
      onClick={onToggle}
      data-loft-ci-mark={run.state}
    >
      {m.live && <LiveDot />}
      <span className="tabular-nums">{m.text}</span>
      {open && <ChevronDown className="size-3" aria-hidden />}
    </button>
  );
}

/** Keeps a CI run read while it's open: read again when the Delivery moves (`brief` changing, its place in line too), and every few seconds
 *  while it runs, for the log of the command running. `logs`: the commands whose logs it shows (null: every one's, the
 *  first read, before it knows which open); a command shown with no log read yet reads the run again. Only the latest
 *  read counts, so a late answer never shows an older state. */
function useCiRun(id: string, brief: CiRunBrief | null | undefined, logs: number[] | null) {
  const [run, setRun] = useState<CiRun | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const live = useRef(true);
  const latest = useRef(0);
  const wanted = useRef(logs);
  wanted.current = logs;
  const read = useCallback(() => {
    const n = ++latest.current;
    api.loftCiRun(id, wanted.current).then(
      (r) => live.current && n === latest.current && r.run.id === id && (setRun(r.run), setFailed(null)),
      (e) => live.current && n === latest.current && setFailed(errorText(e)),
    );
  }, [id]);
  useEffect(() => {
    live.current = true;
    read();
    return () => {
      live.current = false;
    };
  }, [read, brief?.state, brief?.ended_at, brief?.queue?.text, brief?.queue?.position, brief?.queue?.starts_at]);
  const missing = run != null && (logs ?? []).some((i) => run.commands[i] && run.commands[i].log == null);
  useEffect(() => {
    if (missing) read();
  }, [missing, read]);
  const running = (run?.state ?? brief?.state) === "running";
  useEffect(() => {
    if (!running) return;
    const t = setInterval(read, 3000);
    return () => clearInterval(t);
  }, [running, read]);
  const retry = () => {
    setFailed(null);
    setRun(null);
    read();
  };
  return { run, failed, retry };
}

/** A ticket's CI run, open under its row: a line with its state, commit, duration and when; a note (why it waits,
 *  reused, ran twice); then its commands under PREPARE and CHECK, each opening its log. The command that failed, or
 *  the one running, opens its log by itself. Live while it's open. */
export function LoftCiRunPanel({ id, brief }: { id: string; brief: CiRunBrief | null | undefined }) {
  // Which commands show their log: the user's choice, on top of the one the run opens by itself. Only their logs are
  // read again while it's open.
  const [toggled, setToggled] = useState<Map<number, boolean>>(new Map());
  const [shown, setShown] = useState<number[] | null>(null);
  const { run, failed, retry } = useCiRun(id, brief, shown);
  // Running, its time runs; waiting in line, when it should start counts down, with the card's state line.
  const now = useNow(1000, run?.state === "running" || !!run?.queue?.starts_at);
  const slow = slowCommand(run, now);
  const auto = run ? openedCommand(run) : null;
  // A command that ends in a failure opens its log as the run ends: a fresh choice of the run, over a running one's.
  const lastAuto = useRef<string>("");
  useEffect(() => {
    const key = `${run?.state}:${auto}`;
    if (run && key !== lastAuto.current) {
      lastAuto.current = key;
      if (auto !== null) setToggled((m) => (m.has(auto) ? new Map([...m].filter(([i]) => i !== auto)) : m));
    }
  }, [run, auto]);
  const isOpen = (i: number) => toggled.get(i) ?? i === auto;
  const toggle = (i: number) => setToggled((m) => new Map(m).set(i, !isOpen(i)));
  const openKey = run ? run.commands.flatMap((_, i) => (isOpen(i) ? [i] : [])).join(",") : null;
  useEffect(() => {
    if (openKey !== null) setShown(openKey ? openKey.split(",").map(Number) : []);
  }, [openKey]);

  if (failed && !run)
    return (
      <div className="flex flex-wrap items-center gap-3 text-[12.5px]" data-loft-ci-run="error">
        <span className="min-w-0 flex-1 text-bad">Couldn't read the CI run: {failed}</span>
        <button type="button" className="btn text-[12.5px]" onClick={retry}>Try again</button>
      </div>
    );
  if (!run)
    return (
      <div className="grid gap-2" aria-busy="true" aria-label="Loading the CI run" data-loft-ci-run="loading">
        <div className="skeleton h-4 w-56 rounded-lg" />
        {[0, 1, 2].map((n) => <div key={n} className="skeleton h-7 rounded-lg" />)}
      </div>
    );

  const head = runHead(run, brief, now);
  const note = runNote(run, brief, now);
  const skipped = skippedNote(run);
  const groups = (["prepare", "check"] as const).map((phase) => ({ phase, rows: run.commands.map((c, i) => ({ c, i })).filter(({ c }) => c.phase === phase) })).filter((g) => g.rows.length);
  return (
    <div data-loft-ci-run={run.state}>
      <div className="flex flex-wrap items-center gap-1.5 font-mono text-[11px]">
        {head.tone === "live" ? (
          <>
            <LiveDot />
            <span className="text-fg-2 tabular-nums">{head.word}</span>
          </>
        ) : head.tone === "plain" ? (
          <>
            <span className="text-fg-2 tabular-nums">{head.word}</span>
            <span className="text-fg-3" aria-hidden>·</span>
          </>
        ) : (
          <span className={cx("inline-flex items-center gap-1", TONE[head.tone])}>
            {head.tone === "good" || head.tone === "warn" ? <Check className="size-3.5" aria-hidden /> : head.tone === "bad" ? <X className="size-3.5" aria-hidden /> : null}
            {head.word}
          </span>
        )}
        {head.rest && <span className="text-fg-3 tabular-nums">{head.rest}</span>}
      </div>
      {note && (
        <div className={cx("mt-1 flex items-start gap-1.5", note.kind === "wait" ? "text-[12.5px] text-fg-2" : "text-[12px] text-fg-3")} data-loft-ci-note={note.kind}>
          {(note.kind === "twice" || note.kind === "flaky" || note.kind === "reused") && <Repeat className="mt-0.5 size-3 shrink-0" aria-hidden />}
          <span className="min-w-0 [overflow-wrap:anywhere]"><CiText text={note.text} /></span>
        </div>
      )}
      {skipped && <p className="mt-1 text-[12px] text-fg-3" data-loft-ci-skipped>{skipped}</p>}
      <LoftCiSlowLine run={run} open className="mt-1.5" />
      {failed && <div className="mt-1 text-[12px] text-bad">Couldn't read the CI run again: {failed}</div>}
      {groups.map((g) => (
        <div key={g.phase}>
          <div className="eyebrow mt-2.5 mb-0.5 ml-2">{g.phase}</div>
          <ul className="grid grid-cols-[minmax(0,1fr)] gap-0.5">
            {g.rows.map(({ c, i }) => (
              <li key={i} className="min-w-0">
                {skippedWhy(c) ? <SkippedRow c={c} why={skippedWhy(c)!} time={commandTime(c, now)} /> : <CommandRow c={c} time={commandTime(c, now)} slow={slow?.command === i} open={isOpen(i)} onToggle={() => toggle(i)} />}
                {isOpen(i) && <CommandLog c={c} live={c.state === "running"} />}
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

/** A command's row: its mark, name, command, time and arrow. The command has no column on a phone. */
const COMMAND_ROW = "grid w-full grid-cols-[18px_minmax(0,1fr)_auto_14px] items-center gap-x-2 rounded-xl px-2 py-1.5 text-left text-[12.5px] @min-[521px]:grid-cols-[18px_118px_minmax(0,1fr)_auto_14px]";

/** A check its run skipped by its paths, in its place in the list: a dash, its name in `{colors.fg-3}`, why in place of the
 *  command, under the name on a phone, and "skipped" for its time. It has no log to open. */
function SkippedRow({ c, why, time }: { c: CiCommand; why: string; time: string }) {
  return (
    <div className={cx(COMMAND_ROW, "text-fg-3")} data-loft-ci-command={c.name} data-loft-ci-command-skipped>
      <span className="text-center" aria-hidden>–</span>
      <span className="truncate" title={c.name}>{c.name}</span>
      <span className="font-mono text-[11.5px] [overflow-wrap:anywhere] col-span-2 col-start-2 row-start-2 @min-[521px]:col-auto @min-[521px]:row-auto">{why}</span>
      <span className="font-mono text-[11px]">{time}</span>
    </div>
  );
}

function CommandRow({ c, time, slow, open, onToggle }: { c: CiCommand; time: string; slow: boolean; open: boolean; onToggle: () => void }) {
  const mark = commandMark(c);
  return (
    <button
      type="button"
      className={cx(COMMAND_ROW, "hover:bg-white/[0.04]", open && "bg-white/[0.025]")}
      aria-expanded={open}
      onClick={onToggle}
      data-loft-ci-command={c.name}
    >
      <span className={cx("grid place-items-center", mark === "pass" ? "text-good" : mark === "fail" ? "text-bad" : "text-fg-3")} aria-label={c.state.replace("_", " ")}>
        {mark === "pass" ? <Check className="size-3.5" /> : mark === "fail" ? <X className="size-3.5" /> : mark === "live" ? <LiveDot /> : <span className="size-2.5 rounded-full border-[1.5px] border-fg-3" />}
      </span>
      <span className="truncate text-fg">{c.name}</span>
      <span className="hidden truncate font-mono text-[11.5px] text-fg-3 @min-[521px]:block" title={c.run}>{c.run}</span>
      <span className={cx("font-mono text-[11px] tabular-nums", slow ? "text-warn" : "text-fg-2")}>{time}</span>
      <span className="text-fg-3">{open ? <ChevronDown className="size-3" aria-hidden /> : <ChevronRight className="size-3" aria-hidden />}</span>
    </button>
  );
}

/** A command's log in a `code-block`: its last lines, error lines in the bad tone; Full log shows it all in place.
 *  It scrolls sideways and never wraps. */
function CommandLog({ c, live }: { c: CiCommand; live: boolean }) {
  const [full, setFull] = useState(false);
  const log = c.log ?? "";
  // Up to 1 MB each: split once a log, not on each second a running run re-renders.
  const tail = useMemo(() => logTail(log), [log]);
  const all = useMemo(() => (full ? log.replace(/\s+$/, "").split("\n") : null), [full, log]);
  const lines = all ?? tail.lines;
  return (
    <div className="code-block mt-1.5 mb-1 overflow-hidden rounded-xl border border-line bg-ink-950 @min-[521px]:ml-[34px]" data-loft-ci-log={c.name}>
      <div className="flex h-8 items-center gap-2 border-b border-line pr-1.5 pl-3 font-mono text-[11px] text-fg-3">
        <span className="min-w-0 truncate">
          {c.name}
          {!c.log_deleted && <> · {live ? "live" : full ? `${lines.length} lines` : tail.lines.length === 1 ? "last line" : `last ${tail.lines.length} lines`}</>}
        </span>
        {(tail.more || c.log_truncated) && !full && (
          <button type="button" className="msg-act ml-auto shrink-0" onClick={() => setFull(true)}>Full log</button>
        )}
      </div>
      <pre tabIndex={0} role="region" aria-label={`${c.name} log`} className="code-body overflow-x-auto px-3 py-2.5 font-mono text-[12px] leading-[1.6] whitespace-pre text-fg focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent">
        {lines.length === 0 ? (
          <span className="text-fg-3">{live || c.log == null ? "…" : c.log_deleted ? "Its log was deleted after 7 days." : "No output."}</span>
        ) : (
          // As wide as its longest line, so an error line's band runs under all of it when the log scrolls sideways.
          <span className="block w-max min-w-full" data-log-lines>
            {full && c.log_truncated && <span className="block text-fg-3">… the log's start is cut: it shows its last 1 MB.</span>}
            {lines.map((l, i) => (
              <span key={i} className={cx("block", isErrorLine(l) && "-mx-3 bg-bad/[0.09] px-3 text-bad")}>{l || " "}</span>
            ))}
            {live && <span className="block text-fg-3">…</span>}
          </span>
        )}
      </pre>
    </div>
  );
}
