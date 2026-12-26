import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent, type RefObject } from "react";
import { Download, Play, RotateCcw, X } from "lucide-react";
import { api } from "../lib/api";
import { cx } from "../lib/format";
import { errorText } from "../lib/useAction";
import { cards, choiceOf, namePx, num, PERIODS, picks, placeStickers, PRIVATE_NAME, saveChoices, savedChoices, type Card, type Choice, type Period, type Recap, type RecapProject } from "../lib/recap";
import { useCountUp } from "../hooks/useCountUp";
import { recordRecap, SQUARE, STORY, videoMs } from "../lib/recapVideo";
import { Dialog, useDialogKeys } from "../components/Dialog";
import { PageHeader } from "../components/PageHeader";
import { Sticker } from "../components/Sticker";
import { Segmented } from "./home/StatCharts";

/** A press longer than this holds the card; its release doesn't also go back or on. */
const HOLD_MS = 250;

const reducedMotion = () => !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

/** Loft Recap (#1291, v0 #1287): pick a period and the projects (#1294), press Play, and a short story of Loft's own
 *  numbers and the user's work on GitHub (#1295) plays card by card. */
export default function RecapPage() {
  const [period, setPeriod] = useState<Period>("2w");
  const [projects, setProjects] = useState<RecapProject[] | null>(null);
  const [projectsErr, setProjectsErr] = useState<string | null>(null);
  const [choices, setChoices] = useState(savedChoices);
  // The choices the numbers are asked for: a tick at once, a typed name once typing pauses or the field is left.
  const [sent, setSent] = useState(choices);
  // The numbers, the period and ticked projects they're for, and the names they were counted under.
  const [data, setData] = useState<{ key: string; counted: string; recap: Recap } | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [playing, setPlaying] = useState(false);
  const [saving, setSaving] = useState(false);
  const play = useRef<HTMLButtonElement>(null);
  const played = useRef(false);
  const loadProjects = () => {
    setProjectsErr(null);
    api
      .recapProjects()
      .then(setProjects)
      .catch((e) => setProjectsErr(errorText(e)));
  };
  useEffect(loadProjects, []);
  useEffect(() => {
    const t = setTimeout(() => setSent(choices), 500);
    return () => clearTimeout(t);
  }, [choices]);
  // The ticked projects, as the API takes them: the numbers are read again when they change. Only a new period or a
  // new tick makes the numbers on screen stale: a new name changes no count.
  const picked = projects && picks(projects, sent);
  const counted = picked && JSON.stringify(picked);
  const key = picked && `${period} ${picked.map((p) => p.name).join("\n")}`;
  const none = !!projects?.length && picked?.length === 0;
  useEffect(() => {
    if (!counted || none) return;
    let live = true;
    setErr(null);
    api
      .recap(period, JSON.parse(counted))
      .then((w) => live && setData({ key: key!, counted, recap: w }))
      .catch((e) => {
        if (!live) return;
        // The numbers on screen may be for a name typed before: they're no longer what the user asked for.
        setData(null);
        setErr(errorText(e));
      });
    return () => {
      live = false;
    };
  }, [period, counted]);
  const recap = data && data.key === key && !none ? data.recap : null;
  // One list for both, so the recording doesn't start again when the page draws again.
  const story = useMemo(() => recap && cards(recap), [recap]);
  // Play may show the name before while a new one is on its way, but a video keeps it: Save waits for the numbers
  // counted under the names on screen.
  const savable = !!story && data!.counted === JSON.stringify(picks(projects!, choices));
  const shown = PERIODS.find(([p]) => p === period)![1];
  const choose = (name: string, c: Choice) => {
    const next = { ...choices, [name]: c };
    saveChoices(next);
    setChoices(next);
    if (c.on !== choiceOf(projects!.find((p) => p.name === name)!, choices).on) setSent(next);
  };
  // Focus goes back to Play when the story closes, also where a click doesn't focus the button (Safari).
  useEffect(() => {
    if (playing) played.current = true;
    else if (played.current) play.current?.focus();
  }, [playing]);
  return (
    <div className="mx-auto flex w-full max-w-[900px] flex-col gap-4 px-4 pb-8 sm:px-5">
      <PageHeader
        title="Loft Recap"
        back={{ to: "/stats", label: "Stats" }}
        subtitle="A short story of what you and your agents did in Loft and on GitHub. Counts only: no spend."
        actions={
          <div className="flex gap-2">
            <button type="button" className="btn inline-flex items-center gap-1.5" disabled={!savable} onClick={() => setSaving(true)}>
              <Download className="size-3.5" aria-hidden /> Save video
            </button>
            <button ref={play} type="button" className="btn btn-primary inline-flex items-center gap-1.5" disabled={!story} onClick={() => setPlaying(true)}>
              <Play className="size-3.5" aria-hidden /> Play
            </button>
          </div>
        }
      />
      <div className="self-start">
        <Segmented label="Period" value={period} onChange={(p) => setPeriod(p)} options={PERIODS} />
      </div>
      {projects && projects.length > 0 && <Checklist projects={projects} choices={choices} onChange={choose} onLeave={() => setSent(choices)} />}
      {projectsErr ? (
        <div role="alert" className="flex flex-wrap items-center gap-3 text-[13px] text-bad">
          Couldn't load your projects: {projectsErr}
          <button type="button" className="btn" onClick={loadProjects}>
            Try again
          </button>
        </div>
      ) : none ? (
        <p data-none className="text-[13px] text-fg-2">Tick at least one project to make a Recap.</p>
      ) : err ? (
        <p className="text-[13px] text-bad">Couldn't load the numbers: {err}</p>
      ) : !recap ? (
        <p data-counting className="text-[13px] text-fg-3">Counting…</p>
      ) : (
        recap.github === null && <p data-github-missing className="text-[13px] text-fg-2">GitHub numbers are missing: Loft couldn't reach GitHub, so the Recap plays Loft's own. Open it again later to add them.</p>
      )}
      {playing && story && <Story key={period} cards={story} period={shown} onClose={() => setPlaying(false)} />}
      {saving && story && <SaveVideo cards={story} period={shown} name={`loft-recap-${period}`} onClose={() => setSaving(false)} />}
    </div>
  );
}

/** The projects the Recap counts. Private and organisation ones start unticked; a ticked private one asks for the name it
 *  shows as on the cards. */
function Checklist({ projects, choices, onChange, onLeave }: { projects: RecapProject[]; choices: Record<string, Choice>; onChange: (name: string, c: Choice) => void; onLeave: () => void }) {
  return (
    <section data-recap-projects aria-labelledby="recap-projects" className="panel space-y-3 p-5">
      <div className="space-y-1">
        <h2 id="recap-projects" className="eyebrow">
          Projects
        </h2>
        <p className="text-[13px] text-fg-2">The Recap counts the ticked ones. A private project shows only under the name you give it.</p>
      </div>
      <ul className="space-y-2">
        {projects.map((p) => {
          const c = choiceOf(p, choices);
          return (
            <li key={p.name} data-project={p.name}>
              <label className="flex cursor-pointer items-center gap-2.5 rounded-xl border border-line bg-ink-900 px-3 py-2 text-[13.5px] max-md:min-h-11">
                <input type="checkbox" checked={c.on} onChange={() => onChange(p.name, { ...c, on: !c.on })} className="accent-[var(--color-accent)]" />
                <span className="min-w-0 [overflow-wrap:anywhere]">{p.name}</span>
                {(p.private || p.org) && <span className="chip ml-auto shrink-0">{p.private ? "Private" : "Organisation"}</span>}
              </label>
              {p.private && c.on && (
                <label className="mt-1.5 flex items-center gap-2 pl-8 text-[12.5px] text-fg-3">
                  <span className="shrink-0">Shows as</span>
                  <input className="input max-w-xs" value={c.as ?? ""} placeholder={PRIVATE_NAME} maxLength={60} onChange={(e) => onChange(p.name, { ...c, as: e.target.value })} onBlur={onLeave} />
                </label>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** Hands the video over: on a phone, the share sheet (Save Video to Photos, Save to Files); elsewhere, a download. */
function handOver(file: File) {
  if (window.matchMedia?.("(pointer: coarse)").matches && navigator.canShare?.({ files: [file] })) {
    navigator.share({ files: [file] }).catch(() => {});
    return;
  }
  const a = document.createElement("a");
  a.href = URL.createObjectURL(file);
  a.download = file.name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60_000);
}

/** Save video (#1296): records the story as it plays, onto a 1080×1920 canvas shown as it's drawn, or a 1080×1080 one for
 *  feeds (#1297), with a meter and the share done; Cancel (or Esc) stops it. Then Save hands the MP4 over; a phone's share
 *  sheet needs that tap. */
function SaveVideo({ cards, period, name, onClose }: { cards: Card[]; period: string; name: string; onClose: () => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [cut, setCut] = useState<"story" | "square">("story");
  const shape = cut === "square" ? SQUARE : STORY;
  const [done, setDone] = useState(0);
  const [file, setFile] = useState<File | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    // New cards record again: what the recording before showed (its file, its error) no longer applies.
    setFile(null);
    setErr(null);
    setDone(0);
    const stop = new AbortController();
    recordRecap(canvas.current!, cards, period, { onProgress: (k) => setDone(Math.floor(k * 100)), signal: stop.signal, shape })
      .then((b) => setFile(new File([b], `${name}${cut === "square" ? "-square" : ""}.mp4`, { type: "video/mp4" })))
      .catch((e) => stop.signal.aborted || setErr(errorText(e)));
    return () => stop.abort();
  }, [cards, period, name, cut]);
  const secs = Math.round(videoMs(cards) / 1000);
  return (
    <Dialog title="Save video" size="sm" onClose={onClose} data-recap-save className="flex flex-col items-center gap-4 p-5">
      <Segmented label="Shape" value={cut} onChange={setCut} options={[["story", "9:16"], ["square", "Square"]]} />
      <canvas ref={canvas} width={shape.w} height={shape.h} aria-hidden className={cx("rounded-xl border border-line bg-ink-850", cut === "square" ? "aspect-square h-[min(40vh,320px)]" : "aspect-[9/16] h-[min(50vh,400px)]")} />
      <div className="w-full space-y-2">
        {/* Announced when it lands: ready, or why it stopped. The meter isn't, or every percent would be read out. */}
        <div role="status" data-status>
          {err ? (
            <p className="text-[13px] text-bad">Couldn't record the video: {err}</p>
          ) : (
            file && (
              <p className="text-[13px] text-fg-2">
                Your video is ready: <span className="font-mono">{shape.w}×{shape.h}</span>, <span className="font-mono">{secs}s</span>, no sound.
              </p>
            )
          )}
        </div>
        {!err && !file && (
          <>
            <p className="text-[13px] text-fg-2">
              Recording the story as it plays… <span data-done className="font-mono">{done}%</span>
            </p>
            <div role="progressbar" aria-label="Recording" aria-valuenow={done} aria-valuemin={0} aria-valuemax={100} className="h-1.5 overflow-hidden rounded-full bg-ink-700">
              <div className="h-full bg-accent" style={{ width: `${done}%` }} />
            </div>
          </>
        )}
      </div>
      <div className="flex w-full justify-end gap-2">
        <button type="button" className="btn-ghost" onClick={onClose}>
          {file || err ? "Close" : "Cancel"}
        </button>
        {file && (
          <button type="button" className="btn btn-primary inline-flex items-center gap-1.5" onClick={() => handOver(file)}>
            <Download className="size-3.5" aria-hidden /> Save
          </button>
        )}
      </div>
    </Dialog>
  );
}

/** The story: a 9:16 dialog over the dimmed page, as tall as the window allows (full screen on a phone, held upright or
 *  sideways), progress bars on top; the right half goes on and the left half back. Pressing and holding, or Space, holds
 *  the card; under reduced motion cards wait for a tap or →. Only the card's content changes: bars and label stay put. */
function Story({ cards, period, onClose }: { cards: Card[]; period: string; onClose: () => void }) {
  const box = useRef<HTMLElement>(null);
  useDialogKeys(box, onClose);
  const [calm] = useState(reducedMotion);
  const [at, setAt] = useState(0);
  const [round, setRound] = useState(0);
  const [held, setHeld] = useState(false);
  // What's left of the card's time, and when the press that may hold it started.
  const left = useRef(cards[0].ms);
  const downAt = useRef<number | null>(null);
  const card = cards[at];
  const last = at === cards.length - 1;
  const go = (d: number) => setAt((i) => Math.max(0, Math.min(cards.length - 1, i + d)));
  useEffect(() => {
    left.current = cards[at].ms;
  }, [at, round, cards]);
  useEffect(() => {
    if (last || held || calm) return;
    const start = Date.now();
    const t = setTimeout(() => go(1), left.current);
    return () => {
      clearTimeout(t);
      left.current -= Date.now() - start;
    };
  }, [at, round, last, held, calm]);
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.key === "ArrowRight") go(1);
      else if (e.key === "ArrowLeft") go(-1);
      else if (e.key === " ") {
        // Space holds the card, and doesn't press the focused button.
        e.preventDefault();
        setHeld(true);
      }
    };
    const up = (e: KeyboardEvent) => {
      if (e.key !== " ") return;
      e.preventDefault();
      setHeld(false);
    };
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
    };
  }, []);
  const release = () => setHeld(false);
  const letGo = () => {
    downAt.current = null;
    setHeld(false);
  };
  // A tap goes back or on; the release of a hold doesn't. Only a pointer's click (detail > 0) can end a hold: a press
  // released elsewhere gets no click, so Enter or Space on a half later must not read its old start as a hold.
  const tap = (d: number) => (e: MouseEvent) => {
    const hold = e.detail > 0 && downAt.current !== null && Date.now() - downAt.current > HOLD_MS;
    downAt.current = null;
    if (!hold) go(d);
  };
  const said = `${at + 1} of ${cards.length}. ${typeof card.value === "number" ? num(card.value) : card.value} ${card.line}.${card.sub ? ` ${card.sub}` : ""}`;
  return (
    <section
      ref={box}
      role="dialog"
      aria-modal="true"
      aria-label="Loft Recap"
      tabIndex={-1}
      data-recap-story
      data-held={held || undefined}
      className="motion-calm fixed inset-0 z-50 flex items-center justify-center outline-none framed:bg-ink-950/80 framed:p-6 framed:backdrop-blur"
    >
      <div
        data-card={card.key}
        onPointerDown={() => {
          downAt.current = Date.now();
          setHeld(true);
        }}
        onPointerUp={release}
        onPointerCancel={letGo}
        onPointerLeave={letGo}
        onContextMenu={(e) => e.preventDefault()}
        className="relative flex h-full w-full select-none flex-col overflow-hidden bg-ink-850 p-6 text-fg framed:aspect-[9/16] framed:h-[min(100%,760px)] framed:w-auto framed:rounded-2xl framed:border framed:border-line framed:shadow-xl"
      >
        <div className="flex gap-1" aria-hidden>
          {cards.map((c, i) => (
            <span key={c.key} data-bar={i < at ? "done" : i === at ? "now" : "next"} className="h-[3px] flex-1 overflow-hidden rounded-full bg-current/25">
              {i < at && <span className="block h-full w-full bg-current" />}
              {i === at && <span key={round} className="recap-bar block h-full w-full bg-current" style={{ animationDuration: `${c.ms}ms`, animationPlayState: held ? "paused" : "running" }} />}
            </span>
          ))}
        </div>
        <div className="mt-3 flex items-center justify-between font-mono text-[11px] uppercase tracking-[0.12em] text-fg-3">
          <span data-label>Loft Recap · {period}</span>
          <button type="button" aria-label="Close" onClick={onClose} className="relative z-10 -m-2 p-2 hover:text-fg">
            <X className="size-4" aria-hidden />
          </button>
        </div>
        <CardBody key={`${round}-${at}`} card={card} />
        <p aria-live="polite" className="sr-only" data-said>
          {said}
        </p>
        {last && (
          <button type="button" onClick={() => { setAt(0); setRound((r) => r + 1); }} className="btn btn-primary absolute inset-x-0 bottom-6 z-10 mx-auto inline-flex w-fit items-center gap-1.5">
            <RotateCcw className="size-3.5" aria-hidden /> Play again
          </button>
        )}
        {/* The halves: back on the left, on to the next card on the right. */}
        <button type="button" aria-label="Previous card" onClick={tap(-1)} className="absolute inset-y-0 left-0 w-1/2 cursor-w-resize" />
        {!last && <button type="button" aria-label="Next card" onClick={tap(1)} className="absolute inset-y-0 right-0 w-1/2 cursor-e-resize" />}
      </div>
    </section>
  );
}

/** A card's stickers (#1293), in the free row above its value: decorative, and the taps on them are the halves'. A name
 *  of more lines than the value's box grows up into the row, so they sit above it. */
function Stickers({ card, value }: { card: Card; value: RefObject<HTMLSpanElement | null> }) {
  const row = useRef<HTMLDivElement>(null);
  // A phone's card until it's measured, before the first paint.
  const [box, setBox] = useState({ w: 342, h: 246 });
  useLayoutEffect(() => {
    const measure = () => {
      const { clientWidth: w, clientHeight: h } = row.current!;
      const over = Math.max(0, value.current!.offsetHeight - value.current!.parentElement!.clientHeight);
      if (w && h) setBox({ w, h: h - over });
    };
    measure();
    const seen = new ResizeObserver(measure);
    seen.observe(row.current!);
    seen.observe(value.current!);
    return () => seen.disconnect();
  }, [value]);
  const { size, at } = placeStickers(card, box.w, box.h);
  return (
    <div ref={row} data-stickers aria-hidden className="pointer-events-none relative row-start-1 mb-3 min-h-0">
      {card.stickers!.map((s, i) => (
        <div key={i} className="absolute" style={{ left: at[i].x, top: at[i].y }}>
          <Sticker avatar={s} lead={s.lead} size={size} />
        </div>
      ))}
    </div>
  );
}

/** A card on ink: its number (or name) big in the serif and the accent, the summary's and the empty card's title in `fg`.
 *  Both shrink in a low window (a phone held sideways). The number sits in the middle of the card at the same height on
 *  every card, its line and sub-line under it, so only the content changes; the number counts up, then holds. The one
 *  transition: the content slides in. */
function CardBody({ card }: { card: Card }) {
  const n = useCountUp(typeof card.value === "number" ? card.value : null);
  const big = typeof card.value === "number" ? num(n ?? 0) : card.value;
  const title = card.key === "summary" || card.key === "empty";
  const value = useRef<HTMLSpanElement>(null);
  return (
    <div data-body className="recap-in grid flex-1 grid-cols-[minmax(0,1fr)] grid-rows-[minmax(0,1fr)_auto_minmax(0,1fr)]">
      <div
        data-value
        className={cx(
          "row-start-2 flex h-[min(96px,20vh)] items-end break-words font-serif leading-[0.95] tabular-nums framed:h-[112px]",
          title ? "text-fg" : "text-accent",
          typeof card.value === "number" ? "text-[min(96px,20vh)] framed:text-[112px]" : namePx(card) === 40 ? "text-[40px]" : "text-[min(60px,12vh)]",
        )}
      >
        <span ref={value} className="min-w-0">
          {big}
        </span>
      </div>
      <div className="row-start-3 flex flex-col gap-3 pt-3">
        {/* A line with dots breaks between its parts, never inside one. */}
        <p data-line className="text-[22px] font-medium leading-tight">
          {card.line.split(" · ").map((part, i) => <Fragment key={i}>{i > 0 && " · "}<span className="whitespace-nowrap">{part}</span></Fragment>)}
        </p>
        {card.sub && <p className="text-[15px] leading-snug text-fg-2">{card.sub}</p>}
      </div>
      {/* After the value, whose lines it measures; the grid still puts it above. */}
      {!!card.stickers?.length && <Stickers card={card} value={value} />}
    </div>
  );
}
