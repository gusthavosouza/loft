import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link } from "react-router";
import { Check, ChevronDown, Users } from "lucide-react";
import { useAgents, usePermissions } from "../hooks/lists";
import { useLiveWork } from "../hooks/useLiveWork";
import { cx } from "../lib/format";
import { fmtDateTime, relTimeShort } from "../lib/time";
import { useNow } from "../lib/useNow";
import { deliveryWork, LINE_TONE, linePath, liveTeam, loadTeam, pendingAsks, pickTeam, saveTeam, teamsOf, type LineTone, type LiveCard, type LiveState, type LiveTeam } from "../lib/liveView";
import { teamOf } from "../lib/team";
import { Sticker } from "../components/Sticker";
import { Count, PageHeader } from "../components/PageHeader";

/** The title's counts: who works, and who needs you when anyone does, the Lead (the hub) included. "0 working" isn't
 *  drawn in the accent: it marks only the active thing. */
export function LiveCounts({ view }: { view: LiveTeam }) {
  const all = "lead" in view.hub ? [view.hub.lead, ...view.cards] : view.cards;
  const working = all.filter((c) => c.state === "working").length;
  const needs = all.filter((c) => c.state === "needs_you").length;
  return (
    <>
      <Count tone={working > 0 ? "accent" : undefined}>{working} working</Count>
      {needs > 0 && <Count tone="warn">{needs} needs you</Count>}
    </>
  );
}

/** Each state's chip. Only Needs you and Error carry a status colour, next to their word; Working's dot is the live dot;
 *  Waiting has a hollow dot and Idle none. */
const TONE: Record<LiveState, { chip: string; dot: string | null }> = {
  needs_you: { chip: "border-warn/30 text-warn", dot: "bg-warn animate-pulse-soft" },
  error: { chip: "border-bad/30 text-bad", dot: "bg-bad" },
  working: { chip: "text-fg-2", dot: "bg-accent animate-pulse-soft" },
  waiting: { chip: "text-fg-2", dot: "border-[1.5px] border-fg-3" },
  idle: { chip: "text-fg-3", dot: null },
};

/**
 * The Live view: one team at a glance. Its hub (the Lead, or the team's name) and a card per agent, Needs you first and
 * Idle last, dimmed; an agent in a Delivery shows its ticket and step from Live work. The agents list and Live work
 * follow the event stream, so the page never needs a reload. From 640px a line joins the hub to each Working or Needs you
 * card; below it the hub sits on top and the cards are a list under it, with no lines.
 */
export default function LiveViewPage() {
  const agents = useAgents().items;
  const permissions = usePermissions().items;
  const [picked, setPicked] = useState<string | null>(() => loadTeam());
  const now = useNow(30_000);
  const teams = useMemo(() => teamsOf(agents ?? []), [agents]);
  const counts = useMemo(() => countByTeam(agents ?? []), [agents]);
  const team = agents ? pickTeam(agents, picked) : null;
  const asks = useMemo(() => pendingAsks(permissions ?? []), [permissions]);
  const { work: live } = useLiveWork(agents);
  const work = useMemo(() => deliveryWork(live), [live]);
  const view = useMemo(() => (agents && team !== null ? liveTeam(agents, team, asks, work) : null), [agents, team, asks, work]);
  const pick = (t: string) => {
    setPicked(t);
    saveTeam(t);
  };

  return (
    <div className="mx-auto max-w-[1600px] px-5 pb-6 max-sm:px-4">
      <PageHeader
        back={{ to: "/agents", label: "Agents" }}
        title="Live view"
        counts={view && <LiveCounts view={view} />}
        subtitle="One team at a glance: who is working, who is waiting and who needs you. Open a card for that agent's chat."
        actions={teams.length > 0 && team !== null && <TeamSwitcher teams={teams} counts={counts} value={team} onChange={pick} />}
      />

      {!agents && (
        <div className="grid grid-cols-[minmax(0,1fr)] gap-6 sm:grid-cols-[260px_minmax(0,1fr)]" aria-busy="true" aria-label="Loading the Live view">
          <div className="skeleton h-48 rounded-2xl" />
          <div className="space-y-2">
            {[0, 1, 2, 3].map((i) => <div key={i} className="skeleton h-16 rounded-2xl" />)}
          </div>
        </div>
      )}

      {agents && !view && (
        <div className="panel flex flex-col items-center gap-1.5 px-5 py-10 text-center">
          <Users className="mb-2 size-6 text-fg-2" aria-hidden />
          <p className="text-[13.5px] text-fg-2">No team yet.</p>
          <p className="text-[12.5px] text-fg-3">Give agents a group in their settings: each group shows here as a team.</p>
        </div>
      )}

      {view && (
        <div className="relative isolate grid grid-cols-[minmax(0,1fr)] items-start gap-6 sm:grid-cols-[260px_0px_minmax(0,1fr)] lg:grid-cols-[260px_minmax(0,1fr)_minmax(0,4fr)]">
          <HubLines cards={view.cards} />
          <Hub hub={view.hub} count={view.cards.length} now={now} />
          {view.cards.length ? (
            <ul className="space-y-2 sm:col-start-3" aria-label={`${view.team}'s agents`}>
              {view.cards.map((c) => (
                <li key={c.agent.id}>
                  <Card card={c} now={now} />
                </li>
              ))}
            </ul>
          ) : (
            <p className="panel px-5 py-6 text-[13px] text-fg-3 sm:col-start-3">No agents in this team yet.</p>
          )}
        </div>
      )}
    </div>
  );
}

const STROKE: Record<LineTone, string> = { line: "stroke-line-strong", warn: "stroke-warn", bad: "stroke-bad" };

/** The lines from the hub to each Working or Needs you card (`data-line`), measured from the grid they sit in: from the
 *  hub's right edge, level with its sticker (its first child), to the card's left edge. They lie in the gap between the
 *  two columns, under everything, so they never cover text; they are redrawn when the cards change state or order and
 *  when the grid or a card resizes (a short team's grid is the hub's height, so a card gaining a line doesn't resize
 *  it). Decoration only: screen readers skip them and the chips carry the meaning. None below 640px. */
function HubLines({ cards }: { cards: LiveCard[] }) {
  const svg = useRef<SVGSVGElement>(null);
  const [lines, setLines] = useState<{ d: string; tone: LineTone }[]>([]);
  const order = cards.map((c) => `${c.agent.id}:${c.state}`).join(" ");
  useLayoutEffect(() => {
    const grid = svg.current?.parentElement;
    if (!grid) return;
    const draw = () => {
      const box = grid.getBoundingClientRect();
      const hub = grid.querySelector("[data-hub]");
      const anchor = hub?.firstElementChild;
      if (!hub || !anchor) return setLines([]);
      const h = hub.getBoundingClientRect();
      const a = anchor.getBoundingClientRect();
      const x0 = h.right - box.left;
      const y0 = a.top + a.height / 2 - box.top;
      setLines(
        [...grid.querySelectorAll<HTMLElement>("[data-line]")].map((el) => {
          const r = el.getBoundingClientRect();
          return { d: linePath(x0, y0, r.left - box.left, r.top + r.height / 2 - box.top), tone: el.dataset.line as LineTone };
        }),
      );
    };
    draw();
    const ro = new ResizeObserver(draw);
    ro.observe(grid);
    grid.querySelectorAll("li").forEach((li) => ro.observe(li));
    return () => ro.disconnect();
  }, [order]);
  return (
    <svg ref={svg} aria-hidden="true" focusable="false" className="pointer-events-none absolute inset-0 -z-10 size-full overflow-visible max-sm:hidden">
      {lines.map((l, i) => (
        <path key={i} d={l.d} fill="none" strokeWidth={1.5} className={STROKE[l.tone]} data-tone={l.tone} />
      ))}
    </svg>
  );
}

/** The team picker: a `button-secondary` with the team's name that opens a menu of the teams, each with its agent count
 *  and a check on the current one. */
function TeamSwitcher({ teams, counts, value, onChange }: { teams: string[]; counts: Map<string, number>; value: string; onChange: (t: string) => void }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !box.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", close);
    };
  }, [open]);
  return (
    <div ref={box} className="relative min-w-0">
      <button type="button" className="btn max-w-full" aria-haspopup="menu" aria-expanded={open} aria-label={`Team: ${value}`} onClick={() => setOpen((o) => !o)}>
        <span className="truncate">{value}</span> <ChevronDown className="size-3.5 shrink-0 text-fg-3" aria-hidden />
      </button>
      {open && (
        <div role="menu" aria-label="Teams" className="absolute right-0 z-30 mt-1.5 max-h-80 w-60 max-w-[calc(100vw-2rem)] overflow-y-auto rounded-xl border border-line-strong bg-ink-800 p-1 shadow-xl shadow-black/40">
          {teams.map((t) => (
            <button
              key={t}
              type="button"
              role="menuitemradio"
              aria-checked={t === value}
              onClick={() => {
                onChange(t);
                setOpen(false);
              }}
              className={cx("flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[13px] text-fg transition-colors hover:bg-white/[0.06]", t === value && "bg-white/[0.06]")}
            >
              <span className="w-3.5 shrink-0">{t === value && <Check className="size-3.5 text-accent" aria-hidden />}</span>
              <span className="min-w-0 flex-1 truncate">{t}</span>
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-fg-3">{counts.get(t) ?? 0}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function StateChip({ card }: { card: LiveCard }) {
  const tone = TONE[card.state];
  return (
    <span className={cx("chip shrink-0", tone.chip)}>
      {tone.dot && <span className={cx("size-1.5 rounded-full", tone.dot)} aria-hidden />}
      {card.label}
    </span>
  );
}

function Since({ card, now }: { card: LiveCard; now: number }) {
  const t = relTimeShort(card.since, now);
  return t ? <span className="shrink-0 font-mono text-[11px] tabular-nums text-fg-3" title={card.since ? `${card.label} since ${fmtDateTime(card.since)}` : undefined}>{t}</span> : null;
}

/** The team's Lead, which opens its chat (or its Needs you item), or the team's name when it has none. */
function Hub({ hub, count, now }: { hub: ReturnType<typeof liveTeam>["hub"]; count: number; now: number }) {
  if ("name" in hub) {
    return (
      <section data-hub className="panel flex flex-col items-center gap-2 px-5 py-8 text-center max-sm:flex-row max-sm:py-4 max-sm:text-left" aria-label="Team">
        <span className="grid size-24 shrink-0 place-items-center rounded-full border border-dashed border-line-strong bg-ink-800 text-fg-2 max-sm:size-12">
          <Users className="size-8 max-sm:size-5" aria-hidden />
        </span>
        <div className="min-w-0 sm:w-full">
          <div className="eyebrow">Team</div>
          <div className="truncate text-[16px] font-medium tracking-[-0.01em]">{hub.name}</div>
          <div className="font-mono text-[11px] text-fg-3">No Lead · {count} agent{count === 1 ? "" : "s"}</div>
        </div>
      </section>
    );
  }
  const c = hub.lead;
  return (
    <Link to={c.href} data-hub className="panel flex flex-col items-center gap-3 px-5 py-8 text-center transition-colors hover:bg-ink-800 max-sm:flex-row max-sm:py-4 max-sm:text-left" aria-label={`${c.agent.name}, Lead: ${c.label}`}>
      <Sticker avatar={c.agent.avatar} lead size={88} className="max-sm:hidden" />
      <Sticker avatar={c.agent.avatar} lead size={48} className="sm:hidden" />
      <div className="min-w-0 flex-1 space-y-1.5 sm:w-full">
        <div className="eyebrow">Lead</div>
        <div className="truncate text-[16px] font-medium tracking-[-0.01em]">{c.agent.name}</div>
        <div className="flex items-center justify-center gap-2 max-sm:justify-start">
          <StateChip card={c} />
          <Since card={c} now={now} />
        </div>
        {c.line && <div className="line-clamp-2 text-[12.5px] text-fg-2">{c.step ? `${c.line} · ${c.step}` : c.line}</div>}
      </div>
    </Link>
  );
}

/** An agent's card: sticker, name, state, its Delivery ticket and step or its status line, and since when. On a phone the
 *  step goes under the ticket and wraps; from sm up they share a line, the title cut first (never below its number),
 *  then the step, whole in its tooltip; a wrapping step keeps each " · " on the word before it, so no line starts with
 *  a dot. It opens its Needs you item, or the agent's chat. Idle is dimmed. */
function Card({ card: c, now }: { card: LiveCard; now: number }) {
  return (
    <Link
      to={c.href}
      data-state={c.state}
      data-line={LINE_TONE[c.state]}
      className={cx(
        "group flex items-center gap-3 rounded-xl border bg-ink-850 py-2.5 pl-2.5 pr-3.5 transition-colors hover:bg-ink-800",
        c.state === "needs_you" ? "border-warn/35" : c.state === "error" ? "border-bad/35" : "border-line-strong",
        c.dim && "opacity-50 hover:opacity-100",
      )}
    >
      <Sticker avatar={c.agent.avatar} size={32} />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className="min-w-0 truncate text-[13.5px] text-fg group-hover:text-accent">{c.agent.name}</span>
          <span className="ml-auto flex shrink-0 items-center gap-2">
            <StateChip card={c} />
            <Since card={c} now={now} />
          </span>
        </div>
        {c.line && (
          <div className="flex text-[12.5px] text-fg-2 max-sm:flex-col">
            <span className="truncate sm:min-w-[6ch]">{c.line}</span>
            {c.step && (
              <span className="sm:max-w-[calc(100%-6ch)] sm:shrink-0 sm:truncate" title={c.step}>
                <span className="whitespace-pre max-sm:hidden"> · </span>
                {c.step.replaceAll(" · ", "\u00a0· ")}
              </span>
            )}
          </div>
        )}
      </div>
    </Link>
  );
}

/** How many agents each team has, for the switcher. */
function countByTeam(agents: Parameters<typeof teamsOf>[0]): Map<string, number> {
  const m = new Map<string, number>();
  for (const t of agents.map(teamOf)) if (t) m.set(t, (m.get(t) ?? 0) + 1);
  return m;
}
