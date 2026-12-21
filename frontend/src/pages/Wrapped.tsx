import { Fragment, useEffect, useState } from "react";
import { Play, RotateCcw, X } from "lucide-react";
import { api } from "../lib/api";
import { cx } from "../lib/format";
import { errorText } from "../lib/useAction";
import { cards, num, PERIODS, type Card, type Period, type Wrapped } from "../lib/wrapped";
import { useCountUp } from "../hooks/useCountUp";
import { PageHeader } from "../components/PageHeader";
import { Segmented } from "./home/StatCharts";

/** How long a card shows before the next one plays. */
const CARD_MS = 5000;

/** Loft Wrapped (#1287): pick a period, press Play, and a short story of Loft's own numbers plays card by card. */
export default function WrappedPage() {
  const [period, setPeriod] = useState<Period>("2w");
  const [data, setData] = useState<Wrapped | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [playing, setPlaying] = useState(false);
  useEffect(() => {
    let live = true;
    setData(null);
    setErr(null);
    api
      .wrapped(period)
      .then((w) => live && setData(w))
      .catch((e) => live && setErr(errorText(e)));
    return () => {
      live = false;
    };
  }, [period]);
  return (
    <div className="mx-auto flex w-full max-w-[900px] flex-col gap-4 px-4 pb-8 sm:px-5">
      <PageHeader
        title="Loft Wrapped"
        back={{ to: "/stats", label: "Stats" }}
        subtitle="A short recap of what you and your agents did in Loft. Counts only: no spend."
        actions={
          <button type="button" className="btn btn-primary inline-flex items-center gap-1.5" disabled={!data} onClick={() => setPlaying(true)}>
            <Play className="size-3.5" aria-hidden /> Play
          </button>
        }
      />
      <div className="self-start">
        <Segmented label="Period" value={period} onChange={(p) => setPeriod(p)} options={PERIODS} />
      </div>
      {err && <p className="text-[13px] text-bad">Couldn't load the numbers: {err}</p>}
      {!data && !err && <p data-counting className="text-[13px] text-fg-3">Counting…</p>}
      {playing && data && <Story key={period} cards={cards(data)} period={PERIODS.find(([p]) => p === period)![1]} onClose={() => setPlaying(false)} />}
    </div>
  );
}

/** The story: a 9:16 frame over the dimmed page, as tall as the window allows (full screen on a phone), progress bars on
 *  top; the right half goes on and the left half back. */
function Story({ cards, period, onClose }: { cards: Card[]; period: string; onClose: () => void }) {
  const [at, setAt] = useState(0);
  const [round, setRound] = useState(0);
  const last = at === cards.length - 1;
  const go = (d: number) => setAt((i) => Math.max(0, Math.min(cards.length - 1, i + d)));
  useEffect(() => {
    if (last) return;
    const t = setTimeout(() => go(1), CARD_MS);
    return () => clearTimeout(t);
  }, [at, round, last]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "ArrowRight") go(1);
      else if (e.key === "ArrowLeft") go(-1);
      else if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onClose]);
  const card = cards[at];
  return (
    <section
      aria-label="Loft Wrapped story"
      data-wrapped-story
      className="motion-calm fixed inset-0 z-50 flex items-center justify-center sm:bg-ink-950/80 sm:p-6 sm:backdrop-blur"
    >
      <div key={`${round}-${at}`} data-card={card.key} className="wrapped-in relative flex h-full w-full flex-col overflow-hidden bg-ink-850 p-6 text-fg sm:aspect-[9/16] sm:h-[min(100%,760px)] sm:w-auto sm:rounded-2xl sm:border sm:border-line sm:shadow-xl">
        <div className="flex gap-1" aria-hidden>
          {cards.map((c, i) => (
            <span key={c.key} data-bar={i < at ? "done" : i === at ? "now" : "next"} className="h-[3px] flex-1 overflow-hidden rounded-full bg-current/25">
              {i < at && <span className="block h-full w-full bg-current" />}
              {i === at && <span className="wrapped-bar block h-full w-full bg-current" style={{ animationDuration: `${CARD_MS}ms` }} />}
            </span>
          ))}
        </div>
        <div className="mt-3 flex items-center justify-between font-mono text-[11px] uppercase tracking-[0.12em] text-fg-3">
          <span>Loft Wrapped · {period}</span>
          <button type="button" aria-label="Close" onClick={onClose} className="relative z-10 -m-2 p-2 hover:text-fg">
            <X className="size-4" aria-hidden />
          </button>
        </div>
        <CardBody card={card} />
        {last && (
          <button type="button" onClick={() => { setAt(0); setRound((r) => r + 1); }} className="btn btn-primary relative z-10 mx-auto inline-flex items-center gap-1.5">
            <RotateCcw className="size-3.5" aria-hidden /> Play again
          </button>
        )}
        {/* The halves: back on the left, on to the next card on the right. */}
        <button type="button" aria-label="Previous card" onClick={() => go(-1)} className="absolute inset-y-0 left-0 w-1/2 cursor-w-resize" />
        {!last && <button type="button" aria-label="Next card" onClick={() => go(1)} className="absolute inset-y-0 right-0 w-1/2 cursor-e-resize" />}
      </div>
    </section>
  );
}

/** A card on ink: its number (or name) big in the serif and the accent, the wrap's and the empty card's title in `fg`. */
function CardBody({ card }: { card: Card }) {
  const n = useCountUp(typeof card.value === "number" ? card.value : null);
  const big = typeof card.value === "number" ? num(n ?? 0) : card.value;
  const title = card.key === "summary" || card.key === "empty";
  return (
    <div className="flex flex-1 flex-col justify-center gap-3">
      <div data-value className={cx("break-words font-serif leading-[0.95] tabular-nums", title ? "text-fg" : "text-accent", typeof card.value === "number" ? "text-[112px] max-sm:text-[96px]" : "text-[60px]")}>
        {big}
      </div>
      {/* A line with dots breaks between its parts, never inside one. */}
      <p data-line className="text-[22px] font-medium leading-tight">
        {card.line.split(" · ").map((part, i) => <Fragment key={i}>{i > 0 && " · "}<span className="whitespace-nowrap">{part}</span></Fragment>)}
      </p>
      {card.sub && <p className="text-[15px] leading-snug text-fg-2">{card.sub}</p>}
    </div>
  );
}
