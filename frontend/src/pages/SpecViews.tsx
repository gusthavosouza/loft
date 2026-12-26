import { Fragment, useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { Check, CircleDot, ExternalLink, GitPullRequest, Play, TriangleAlert, UserCheck } from "lucide-react";
import { api, type Agent, type IssueDelivery, type Task } from "../lib/api";
import { cx } from "../lib/format";
import { Sticker } from "../components/Sticker";
import { GithubUser } from "../components/GithubUser";
import { specProgress } from "../lib/issueOrder";
import { badgeText, deliveryWaits, deliveryOf, elsewhereNote, finalReviewRow, githubProgress, panelBadge, specOwner, stageOf, takeOverConfirm, ticketState, ticketsOf, verdictChip, verdictName, waitsForYou, type BoardTicket, type DeliverySummary, type Stage } from "../lib/specViews";
import { barSegments, deliveryHeader, deliveryStateLine, ticketRows, type Segment, type Who } from "../lib/deliveryState";
import { isDeliverableSpec } from "../lib/standaloneTicket";
import { startDeliveryLabel, startGroups, startStep } from "../lib/startDelivery";
import { uiGrillHold } from "../lib/uiGrill";
import { useAction } from "../lib/useAction";
import { DeliveryLine } from "../components/DeliveryLine";
import { MeasuresLine } from "../components/MeasuresLine";
import { flakyLine, roundsByWho, roundsText } from "../lib/measures";
import { asSeverity, leftOn } from "../lib/followUps";
import { SeverityChip } from "../components/SeverityChip";
import { ActionButton } from "../components/ActionButton";
import { Callout, ErrorLine } from "../components/Callout";
import { DesignWait } from "../components/DesignWait";
import { StartWarning } from "../components/StartWarning";
import { GroupChoice } from "../components/GroupChoice";
import { WorkflowLine } from "../components/WorkflowWarnings";
import { LoftCiMark, LoftCiRunPanel, LoftCiSlowLine, LoftCiWaitLine } from "../components/LoftCiRun";
import { AgentLink, announceIssueDelivery, DeliveryButtons, SaidLine, useDeliveryActions } from "./TaskActions";

/* Pieces shared by the Issues page's Specs board (./SpecBoard) and a spec's own page, which opens with its Delivery timeline (`SpecPanel`). */

export const STAGE_TONE: Record<Stage, string> = { planned: "text-fg-3", delivery: "text-accent", ready: "text-warn", shipped: "text-merged", dropped: "text-fg-3" };
/** The key the Final review row's open CI run goes by, beside the tickets' numbers. */
const FINAL = "final-review";

export const TONE_TEXT = { good: "text-good", accent: "text-accent", warn: "text-warn", muted: "text-fg-3" } as const;
/** A verdict chip's text colour by its tone. */
export const CHIP_TEXT = { good: "text-good", bad: "text-bad", muted: "text-fg-3" } as const;
export const TONE_BG = { good: "bg-good", accent: "bg-accent", warn: "bg-warn", muted: "bg-fg-3/40" } as const;

export type Ctx = { tasks: Task[]; deliveries: DeliverySummary[]; agentById: Map<string, Agent> };

/** Tickets done of all: the Delivery's own tickets when it has them (live), else the issue list's count. */
export function progressOf(spec: Task, d: DeliverySummary | null, tasks: Task[]) {
  // A standalone ticket's card is a ticket's: no progress bar.
  if (d?.standalone) return null;
  const ts = d?.tickets ?? [];
  return ts.length ? { done: ts.filter((t) => t.state === "closed").length, total: ts.length } : specProgress(spec, tasks);
}

export function Badge({ stage, d }: { stage: Stage; d: DeliverySummary | null }) {
  return <span className={cx("chip shrink-0 text-[11px]", STAGE_TONE[stage], stage === "delivery" && waitsForYou(d) && "text-warn")}>{badgeText(stage, d)}</span>;
}

export function Bar({ done, total, stage }: { done: number; total: number; stage: Stage }) {
  return (
    <div className="flex items-center gap-2">
      <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-white/[0.08]" role="progressbar" aria-valuenow={done} aria-valuemax={total} aria-label="Tickets done">
        <div className={cx("h-full rounded-full", stage === "shipped" ? "bg-merged" : stage === "dropped" ? "bg-fg-3" : stage === "ready" ? "bg-warn" : "bg-accent")} style={{ width: `${total ? Math.round((done / total) * 100) : 0}%` }} />
      </div>
      <span className="shrink-0 font-mono text-[10.5px] text-fg-2">{done}/{total}</span>
    </div>
  );
}

/** Under a spec's tickets: its Change rounds by who asked, its tickets' and final review's together, after a rule
 *  (only with a round), then a line per CI job that passed only on Loft's re-run, linked to its failed run, then after
 *  another rule the Follow-ups it left (only with one), highest severity first, each linked to its issue. */
export function RoundsDetail({ m }: { m: IssueDelivery["measures"] }) {
  const by = roundsByWho(m?.by);
  const flaky = (m?.flaky ?? []).map(flakyLine);
  const left = m?.follow_ups ?? [];
  if (!by.length && !flaky.length && !left.length) return null;
  return (
    <div className="grid gap-2.5">
      {by.length > 0 && (
        <div className="flex flex-wrap items-baseline gap-x-1.5 border-t border-line pt-2.5 text-[12.5px] text-fg-3" data-rounds-by>
          Change rounds by who asked
          {by.map((b) => (
            <Fragment key={b.who}>
              <span aria-hidden>·</span>
              <span>
                {b.who} <span className="font-mono text-[12px] text-fg-2 tabular-nums">{b.count}</span>
              </span>
            </Fragment>
          ))}
        </div>
      )}
      {flaky.length > 0 && (
        <ul className="grid gap-1 text-[12px] text-fg-3" aria-label="Flaky CI">
          {flaky.map((f, i) => (
            <li key={i} className="[overflow-wrap:anywhere]" data-flaky>
              <span className="text-warn">✓ flaky</span> <span className="font-mono text-fg-2">{f.job}</span> on <span className="font-mono">{f.head}</span> {f.of}{" "}
              {f.url && <a href={f.url} target="_blank" rel="noreferrer" className="whitespace-nowrap text-fg-2 hover:text-fg hover:underline">job ↗</a>}
            </li>
          ))}
        </ul>
      )}
      {left.length > 0 && (
        <div className="border-t border-line pt-2.5" data-follow-ups-left>
          <div className="mb-1.5 text-[12.5px] text-fg-3">Follow-ups it left · {left.length}</div>
          <ul className="grid gap-1.5" aria-label="Follow-ups it left">
            {left.map((f) => (
              <li key={f.id} className="flex min-w-0 flex-wrap items-center gap-x-2" data-closed={f.state === "closed" || undefined}>
                <SeverityChip value={asSeverity(f.severity)} />
                <Link to={`/issues/${encodeURIComponent(f.id)}`} className={cx("min-w-0 flex-1 basis-40 truncate text-[12.5px] hover:underline", f.state === "closed" ? "text-fg-3 line-through" : "text-accent")} title={f.title}>{f.title}</Link>
                <span className="min-w-0 font-mono text-[10.5px] text-fg-3 [overflow-wrap:anywhere]">{leftOn(f)}{f.state === "closed" && " · closed"}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

/** The "Needs you", "waiting for the Lead" and "waiting for the design" lines of a Delivery, the same on the spec panel and the Delivery card. */
export function DeliveryWaits({ d, className }: { d: Parameters<typeof deliveryWaits>[0]; className?: string }) {
  return <>{deliveryWaits(d).map((l) => <div key={l.text} className={cx("[overflow-wrap:anywhere]", TONE_TEXT[l.tone], className)}>{l.text}</div>)}</>;
}

export function Who({ d, agentById }: { d: DeliverySummary | null; agentById: Map<string, Agent> }) {
  // A standalone ticket's Delivery has no tickets: its Dev, while the Delivery runs and doesn't wait for the user.
  if (d?.standalone) {
    if (!d.agent_id || d.needs_human || !["running", "final_review", "final_fixes"].includes(d.state)) return null;
    const a = agentById.get(d.agent_id);
    return (
      <div className="flex min-w-0 items-center gap-1.5 text-[11.5px] text-fg-2">
        {a && <Sticker avatar={a.avatar} lead={a.role === "lead"} size={16} />}
        <span className="truncate"><span className="text-fg">{d.agent_name ?? "An agent"}</span> is on it</span>
      </div>
    );
  }
  const running = d?.tickets.filter((t) => t.agent_id) ?? [];
  // Waiting for CI: no agent is on it, Loft follows its CI on GitHub, or Loft CI runs its CI run.
  const onCi = d?.tickets.filter((t) => t.waiting_for_ci) ?? [];
  if (!d || (!running.length && !onCi.length && !deliveryWaits(d).length)) return null;
  return (
    <div className="space-y-0.5 text-[11.5px] text-fg-2">
      {running.map((t) => {
        const a = agentById.get(t.agent_id!);
        return (
          <div key={t.number} className="flex min-w-0 items-center gap-1.5">
            {a && <Sticker avatar={a.avatar} lead={a.role === "lead"} shared={!!a.shared_by} size={16} />}
            {/* A long name leaves 5rem to the number, so it always shows. */}
            <span className="flex min-w-0 flex-1" title={`${t.agent_name ?? "An agent"} on #${t.number} ${t.title}`}>
              <span className="max-w-[calc(100%-5rem)] shrink-0 truncate text-fg">{t.agent_name ?? "An agent"}</span>
              <span className="min-w-0 overflow-hidden text-ellipsis whitespace-pre"> on #{t.number} {t.title}</span>
            </span>
          </div>
        );
      })}
      {onCi.map((t) => {
        const l = ticketState(t);
        return (
          // The title gives way down to 8rem; with less room than that the state takes the next line, whole.
          <div key={t.number} className="flex min-w-0 flex-wrap items-center gap-x-1.5" data-on-ci>
            <span className="min-w-0 max-w-max grow basis-32 truncate" title={t.title}><span className="font-mono text-[10.5px] text-fg-3">#{t.number}</span> {t.title}</span>
            <span className="min-w-0 font-mono text-[10.5px] [overflow-wrap:anywhere]">
              <span className={TONE_TEXT[l.tone]} title={l.text}>{l.text}</span>{" "}
              {t.waiting_for_loft_ci ? <span className="text-[10px] whitespace-nowrap text-fg-3" title="loft-ci: pending">loft-ci …</span> : <span className="text-[10px] whitespace-nowrap text-fg-3" title="ci: pending">ci …</span>}
            </span>
          </div>
        );
      })}
      <DeliveryWaits d={d} />
    </div>
  );
}

/** A ticket's state in the spec panel's row. Its column is never narrower than its longest word: only a word over 12
 *  characters (a long `owner/repo#n` it waits on) breaks anywhere, so it can't push the row past the panel's border, and
 *  "Security" stays whole. */
function StateText({ text }: { text: string }) {
  return <>{text.split(/(\S{13,})/).map((w, i) => (i % 2 ? <span key={i} className="[overflow-wrap:anywhere]">{w}</span> : w))}</>;
}

const prUrl = (spec: Task, d: DeliverySummary | null) => (d?.pr && spec.github ? `https://github.com/${spec.github.repo}/pull/${d.pr}` : null);

const BADGE = { accent: "bg-accent/15 text-accent", bad: "bg-bad/15 text-bad", warn: "bg-warn/15 text-warn", good: "bg-good/15 text-good", muted: "bg-fg-3/15 text-fg-3" } as const;
const DOT = { accent: "bg-accent", bad: "bg-bad", warn: "bg-warn", good: "bg-good", muted: "bg-fg-3" } as const;
const SEGMENT: Record<Segment, string> = { done: "bg-good", active: "bg-accent", ci: "bg-accent/45", you: "bg-warn", todo: "bg-ink-600" };

/** The page's read of open spec `spec`'s Delivery, for who delivers it and, when that's someone else, its tickets on
 *  GitHub; undefined until it first answers for this spec. Read again when `key` changes (its Owner, its Delivery or
 *  its tickets moved), keeping the last answer meanwhile. */
function useSpecOwner(spec: Task, key: string, on: boolean) {
  const [v, setV] = useState<{ id: string; d: IssueDelivery | null } | undefined>(undefined);
  useEffect(() => {
    if (!on) return;
    let live = true;
    const id = spec.id;
    api.issueDelivery(id).then((d) => live && setV({ id, d })).catch(() => live && setV({ id, d: null }));
    return () => {
      live = false;
    };
  }, [spec.id, key, on]);
  return v?.id === spec.id ? v.d : undefined;
}

/** A spec's Delivery on its own page: where it stands, its buttons, a segment per ticket, then every ticket with its
 *  verdicts, its state and who has it, and the workflows warning. Pause, Resume, Reopen and Start delivery show on an
 *  open spec on GitHub, as the server allows them. A spec someone else owns shows "Delivered by @x" and its progress
 *  on GitHub instead, with Take over in place of Start (their Loft delivers it): after a confirmation saying who
 *  delivers it and what moves, it makes you the Owner, and Start delivery shows. One with no Owner says it's open to
 *  the team. When agents of more than one group work in its project and nobody planned it, Start delivery first asks
 *  which group delivers it. */
export function SpecPanel({ spec, openTicket, reload, ...c }: Ctx & { spec: Task; openTicket: (id: string) => void; reload: () => unknown }) {
  const d = deliveryOf(spec, c.deliveries), stage = stageOf(spec, d), url = prUrl(spec, d);
  const controls = isDeliverableSpec(spec);
  const children = c.tasks.filter((x) => x.parent_id === spec.id).map((x) => `${x.id}:${x.state}:${x.labels.join(",")}`).join(" ");
  // Take over reads it again: the issue list may not have heard of the new Owner yet.
  const [readAgain, setReadAgain] = useState(0);
  const info = useSpecOwner(spec, `${spec.owner}|${spec.updated_at}|${d?.state}|${children}|${readAgain}`, controls);
  const owner = controls ? specOwner(info) : null;
  const other = owner?.kind === "other" ? owner : null;
  const gh = other && info?.github_tickets ? githubProgress(other.login, info.github_tickets) : null;
  // Until the Owner is known, this Loft's record may say "Not started 0/14" of a spec someone else is delivering:
  // skeletons stand for the badge, the state line and the bar, and the rows show only their titles. A started
  // Delivery here is yours, so it shows at once.
  const reading = controls && info === undefined && !d?.started;
  // Someone else's spec counts GitHub's tickets, never this Loft's record of it.
  const p = gh ? { done: gh.done, total: gh.total } : other ? null : progressOf(spec, d, c.tasks);
  const own: BoardTicket[] = gh
    ? gh.rows.map((t) => {
        const task = c.tasks.find((x) => !!spec.github && x.github?.repo === spec.github.repo && x.github.number === t.number);
        return { key: `${t.number}`, number: t.number, title: t.title, state: t.state === "closed" ? "closed" : t.state === "in_progress" ? "started" : "open", taskId: task?.id ?? null, verdicts: {}, current: t.state === "in_progress", agentId: null };
      })
    : other ? [] : ticketsOf(spec, d, c.tasks); // d.tickets' order when it has them, else the spec's sub-issues
  const a = useDeliveryActions(spec, reload);
  // Skip design frees every ticket that waits at once: it breathes until the page has read the new state, and a refusal
  // (a state that moved on) is said under the wait line, beside what the page reads again.
  const skipDesign = async () => {
    await api.skipIssueDesign(spec.id).finally(() => {
      announceIssueDelivery(spec);
      return reload();
    });
  };
  const starting = useAction();
  // What Start asks before it starts: which group delivers it, then whether to start with tickets that wait.
  const [ask, setAsk] = useState<"group" | "warn" | null>(null);
  const [group, setGroup] = useState<string | null>(null);
  const groups = startGroups(info);
  const start = (g = group) => {
    // The group choice stays open while it starts, its group breathing.
    setAsk((was) => (was === "group" ? was : null));
    starting.run(async () => {
      try {
        await api.startIssueDelivery(spec.id, g ?? undefined);
      } finally {
        setAsk(null);
        reload();
      }
    });
  };
  const next = (g: string | null) => {
    setGroup(g);
    const step = startStep({ groups: info?.groups, waits_on: d?.waits_on }, g);
    if (step === "start") start(g);
    else setAsk(step);
  };
  // Take over: a confirmation first; Cancel changes nothing.
  const taking = useAction();
  const [confirm, setConfirm] = useState(false);
  // What Take over said: shown once the page reads the spec as yours.
  const [took, setTook] = useState<string | null>(null);
  // Keyboard focus follows the buttons that replace each other: into the confirmation (its Cancel) when it opens, back
  // to the header's Take over after Cancel, and to what Take over said once it worked.
  const cancelRef = useRef<HTMLButtonElement>(null);
  const takeRef = useRef<HTMLButtonElement>(null);
  const saidRef = useRef<HTMLDivElement>(null);
  const startRef = useRef<HTMLButtonElement>(null);
  const focusNext = useRef<"cancel" | "take" | "said" | "start" | null>(null);
  useEffect(() => {
    if (!focusNext.current) return;
    const el = { cancel: cancelRef, take: takeRef, said: saidRef, start: startRef }[focusNext.current].current;
    if (el) {
      el.focus();
      focusNext.current = null;
    }
  });
  const openConfirm = () => {
    focusNext.current = "cancel";
    setConfirm(true);
  };
  const cancelConfirm = () => {
    focusNext.current = "take";
    setConfirm(false);
  };
  const takeOver = () =>
    taking.run(async () => {
      try {
        const r = await api.takeOverSpec(spec.id);
        focusNext.current = "said";
        setConfirm(false);
        setTook(r.message);
      } finally {
        setReadAgain((n) => n + 1);
        reload();
      }
    });
  const asked = other && confirm ? takeOverConfirm(other.login, info?.github_tickets, info?.mockups_elsewhere) : null;
  const hold = uiGrillHold(d);
  const badge = panelBadge(stage, d);
  const line = deliveryStateLine(d);
  // A running Delivery's rows say what each ticket waits on: no reason line.
  const reason = line && line.tone !== "ci" && line.tone !== "running" && stage === "delivery" ? deliveryHeader(line).reason : "";
  const holds = !!(d?.design_wait?.holds && reason);
  const segments: Segment[] = gh ? gh.segments : other ? [] : d?.tickets.length ? barSegments(d) : p ? Array.from({ length: p.total }, (_, i) => (i < p.done ? "done" : "todo")) : [];
  // Paused or stalled, the tickets in play don't move.
  const still = ["paused", "stalled"].includes(d?.state_line?.tone ?? d?.state ?? "");
  const who = new Map(ticketRows(d).map((r) => [r.ticket.number, r.who]));
  // The tickets whose CI run is open under their row: each on its own, all closed when the page opens.
  const [openCi, setOpenCi] = useState<Set<string>>(new Set());
  const toggleCi = (key: string) => setOpenCi((s) => {
    const next = new Set(s);
    if (!next.delete(key)) next.add(key);
    return next;
  });
  // The final review's row, or every check's, once it has a CI run (never on another Loft's Delivery).
  const final = other ? null : finalReviewRow(d);
  const finalOpen = !!final && openCi.has(FINAL);
  const rows = own.map((x, i): { x: BoardTicket; who: Who | { kind: "owner"; login: string }; l?: { text: string; tone: keyof typeof TONE_TEXT } } => {
    const g = gh?.rows[i];
    if (g) return { x, who: g.owner ? { kind: "owner", login: g.owner } : null, l: g };
    return { x, who: d?.tickets[i] ? who.get(d.tickets[i].number) ?? null : null, l: reading ? { text: "", tone: "muted" } : undefined };
  });
  return (
    <section className="panel @container grid min-w-0 grid-cols-[minmax(0,1fr)] gap-3.5 p-4" aria-label="Delivery">
      <div className="flex items-start gap-2">
        <div className="flex min-h-[30px] min-w-0 flex-1 flex-wrap items-center gap-x-2 gap-y-1.5">
          <div className="eyebrow">Delivery</div>
          {reading ? (
            <div className="skeleton h-[22px] w-[92px] rounded-full" aria-busy="true" aria-label="Reading who delivers this spec" data-spec-owner="reading" />
          ) : other ? (
            <span className="inline-flex min-w-0 items-center gap-1.5 text-[12.5px] whitespace-nowrap text-fg-2" data-spec-owner="other">
              Delivered by
              <GithubUser login={other.login} size={18} bare title={`Owner: ${other.login}`} fallback={<></>} />
              <span className="truncate font-mono text-fg">@{other.login}</span>
            </span>
          ) : (
            <span className={cx("inline-flex items-center gap-1.5 rounded-full py-0.5 pr-2.5 pl-2 text-[12px] font-medium whitespace-nowrap", BADGE[badge.tone])} data-delivery-badge={badge.tone}>
              <span className={cx("size-[7px] rounded-full", DOT[badge.tone], badge.live && "motion-safe:animate-[pulse-soft_1.8s_ease-in-out_infinite]")} />
              {badge.text}
            </span>
          )}
          {url && <a href={url} target="_blank" rel="noreferrer" className="chip gap-1 text-[11px] whitespace-nowrap hover:text-fg"><GitPullRequest className="size-3" /> Spec PR #{d!.pr} <ExternalLink className="size-3" /></a>}
        </div>
        {/* One primary action: hidden while its confirmation is open, and once taken until the page reads it as yours. */}
        {controls && other && !confirm && !took && (
          <ActionButton ref={takeRef} icon={<UserCheck className="size-3.5" />} onClick={openConfirm} data-take-over>
            Take over
          </ActionButton>
        )}
        {/* The group choice holds the section's buttons while it's open. */}
        {controls && (d?.started ? <DeliveryButtons d={d} a={a} /> : other || ask === "group" ? null : reading ? <div className="skeleton h-[30px] w-[120px] shrink-0 rounded-full" aria-hidden /> : (
          <ActionButton ref={startRef} icon={<Play className="size-3.5" />} pending={starting.busy} pendingLabel={startDeliveryLabel(true)} disabled={!!hold} title={hold?.title} onClick={() => next(null)}>
            {startDeliveryLabel(false)}
          </ActionButton>
        ))}
      </div>
      {reading && !hold && <div className="skeleton -mt-1.5 h-[15px] w-full max-w-[340px] rounded" aria-hidden />}
      {other && <div className="-mt-1.5 text-[12.5px] text-fg-3" data-spec-owner-line>Progress as GitHub has it.</div>}
      {other && info?.github_error && <div className="text-[12.5px] text-warn">{info.github_error}. Its progress shows once GitHub answers.</div>}
      {stage === "planned" && !hold && !other && owner?.kind === "open" && <div className="-mt-1.5 text-[12.5px] text-fg-3" data-spec-owner-line>Open to the team: it has no Owner on GitHub. Start delivery makes you its Owner.</div>}
      {stage === "planned" && !hold && !other && !reading && owner?.kind !== "open" && <div className="-mt-1.5 text-[12.5px] text-fg-3">Not started: no ticket has been handed to an agent yet.</div>}
      {/* Another Owner's Loft runs its design, as it delivers it: none of it here until Take over. */}
      {d?.design_wait && !other && !holds && <DesignWait wait={d.design_wait} spec={spec.github?.number} started={d.started} onSkip={controls ? skipDesign : undefined} className="-mt-1.5" />}
      {controls && hold && (
        <Link to={`/agents/${hold.agent_id}`} title={hold.title} className="-mt-1.5 text-[12.5px] text-accent hover:underline" data-ui-grill-hold>
          {hold.label}
        </Link>
      )}
      {line?.tone === "ci" && stage === "delivery" && <DeliveryLine d={d} className="-mt-1.5" />}
      {reason && (
        <div className={cx("-mt-1.5 text-[12.5px]", line?.tone === "stalled" ? "text-bad" : line?.tone === "needs_you" ? "text-warn" : "text-fg-2")}>
          {line?.href ? <a href={line.href} target="_blank" rel="noreferrer" className="underline">{reason}</a> : reason}
        </div>
      )}
      {/* Only the design holds it: the reason line says who waits, and the wait's buttons go under it. */}
      {d?.design_wait && !other && holds && <DesignWait wait={d.design_wait} spec={spec.github?.number} started onSkip={controls ? skipDesign : undefined} text={false} className="-mt-1.5" />}
      {stage === "ready" && <div className="-mt-1.5 text-[12.5px] text-warn">{d?.can_reopen ? "Done, but tickets published since are open: Reopen delivery builds them." : "Marked ready: waiting for you to merge."}</div>}
      {asked && (
        <Callout tone="accent" icon={<UserCheck />} className="-mt-0.5">
          <div className="space-y-2" data-take-over-confirm>
            <div>{asked.text}</div>
            {asked.mockups && (
              <div className="flex items-start gap-1.5 text-warn" data-take-over-mockups>
                <TriangleAlert className="mt-0.5 size-3.5 shrink-0" />
                <span>{asked.mockups}</span>
              </div>
            )}
            <div className="flex flex-wrap gap-2">
              <ActionButton className="text-[12px]" pending={taking.busy} pendingLabel="Taking over…" onClick={takeOver}>Take over</ActionButton>
              <button ref={cancelRef} className="btn text-[12px]" disabled={taking.busy} onClick={cancelConfirm}>Cancel</button>
            </div>
            <ErrorLine error={taking.error} />
          </div>
        </Callout>
      )}
      {!other && took && (
        <div ref={saidRef} tabIndex={-1} className="outline-none">
          <SaidLine said={took} />
        </div>
      )}
      {ask === "group" && groups && !other && (
        <GroupChoice
          project={spec.project}
          groups={groups}
          what="spec"
          picked={group}
          pending={starting.busy}
          onPick={next}
          onCancel={() => {
            focusNext.current = "start";
            setAsk(null);
          }}
        />
      )}
      {ask === "warn" && !!d?.waits_on?.length && <StartWarning waits={d.waits_on} onStart={() => start()} startPending={starting.busy} onCancel={() => setAsk(null)} onStarted={reload} />}
      <SaidLine said={a.said} />
      <ErrorLine error={a.error ?? starting.error} />
      {d?.behind && <div className="text-[12.5px] text-warn" data-delivery-behind>{d.behind.count} behind {d.behind.base}: the Dev merges it in before submitting.</div>}
      {d?.draft_again && <div className={`text-[12.5px] ${d.draft_again.ok ? "text-fg-3" : "text-warn"}`} data-delivery-draft-again>{d.draft_again.text}</div>}
      {d?.no_ci?.map((l) => <div key={l} className="text-[12.5px] text-warn" data-delivery-no-ci>{l}</div>)}
      {reading && segments.length > 0 && (
        <div className="flex items-center gap-2" aria-hidden>
          <div className="skeleton h-1.5 flex-1 rounded-full" />
          <div className="skeleton h-3 w-7 shrink-0 rounded" />
        </div>
      )}
      {!reading && segments.length > 0 && (
        <div className="flex items-center gap-2">
          <div className="flex h-1.5 flex-1 gap-[3px]" role="img" aria-label={`${p?.done ?? 0} of ${segments.length} tickets done`}>
            {segments.map((x, i) => <i key={i} className={cx("flex-1 rounded-full", still && x === "active" ? "bg-fg-3" : SEGMENT[x])} />)}
          </div>
          <span className="shrink-0 font-mono text-[10.5px] text-fg-2">{p?.done ?? 0}/{segments.length}</span>
        </div>
      )}
      {!other && !reading && <MeasuresLine d={d} />}
      {rows.length > 0 && (
        <ol className="ml-2 grid grid-cols-[minmax(0,1fr)] border-l border-line pl-4">
          {rows.map(({ x, who, l: onGithub }) => {
            const l = onGithub ?? ticketState(x);
            // With a CI run, its mark stands for the `loft_ci` verdict, after the reviewers'.
            const ci = !other && (!!x.loftCi || !!x.loftCiError);
            const verdicts = Object.entries(x.verdicts).filter(([role]) => !(ci && role === "loft_ci"));
            const ciOpen = ci && !!x.loftCi && openCi.has(x.key);
            return (
              <Fragment key={x.key}>
              <li className="relative -ml-[25px] grid grid-cols-[16px_46px_minmax(0,1fr)_auto] items-center gap-x-2 gap-y-0.5 rounded-md px-1.5 py-1 text-[12.5px] hover:bg-white/[0.04] @min-[521px]:grid-cols-[16px_46px_minmax(10rem,1fr)_auto_auto_150px]">
                <span className={cx("grid size-4 place-items-center rounded-full", TONE_BG[l.tone], l.tone === "muted" ? "text-fg-3" : "text-ink-950")}>
                  {reading ? null : x.state === "closed" ? <Check className="size-3" /> : x.current ? <CircleDot className="size-3" /> : null}
                </span>
                <span className="font-mono text-[10.5px] text-fg-3">{x.number !== null && `#${x.number}`}</span>
                {x.taskId ? (
                  <button onClick={() => openTicket(x.taskId!)} className={cx("col-[3/-1] truncate text-left after:absolute after:inset-0 after:content-[''] @min-[521px]:col-auto", x.state === "closed" ? "text-fg-3" : "text-fg")}>{x.title}</button>
                ) : (
                  <span className={cx("col-[3/-1] truncate @min-[521px]:col-auto", x.state === "closed" ? "text-fg-3" : "text-fg")}>{x.title}</span>
                )}
                {(verdicts.length > 0 || ci) && (
                  <span className="col-[3/-1] flex flex-wrap items-center gap-x-2 font-mono text-[10px] @min-[521px]:col-auto">
                    {verdicts.map(([role, v]) => { const c = verdictChip(v); return <span key={role} className={cx("whitespace-nowrap", CHIP_TEXT[c.tone])} title={`${verdictName(role)}: ${v}`}>{verdictName(role)} {c.mark}</span>; })}
                    {ci && <LoftCiMark run={x.loftCi} error={x.loftCiError} open={ciOpen} onToggle={() => toggleCi(x.key)} />}
                  </span>
                )}
                <span className={cx("col-[3/-1] font-mono text-[10.5px] @min-[521px]:col-[5/6]", TONE_TEXT[still && l.tone === "accent" ? "muted" : l.tone])} title={x.waiting ?? undefined}><StateText text={l.text} /></span>
                <span className={cx("relative z-10 col-[3/-1] flex min-w-0 max-w-full justify-self-start @min-[521px]:col-start-6", !who && "hidden @min-[521px]:flex")}>
                  {who?.kind === "owner" && (
                    <span className="inline-flex min-w-0 items-center gap-1.5 text-[12px] text-fg-2" data-ticket-owner>
                      <GithubUser login={who.login} size={16} bare title={`Owner: ${who.login}`} fallback={<></>} />
                      <span className="truncate font-mono">@{who.login}</span>
                    </span>
                  )}
                  {who?.kind === "agent" && <AgentLink id={who.id} name={who.name} agentById={c.agentById} />}
                  {who?.kind === "ci" && who.loft && <span className="text-[12px] text-fg-3">Loft CI</span>}
                  {who?.kind === "ci" && !who.loft && (d?.checks_url ? <a href={d.checks_url} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1 text-[12px] whitespace-nowrap text-fg-3 hover:text-fg hover:underline">GitHub checks <ExternalLink className="size-3" /></a> : <span className="text-[12px] text-fg-3">GitHub checks</span>)}
                  {who?.kind === "you" && <span className="text-[12px] text-warn">You</span>}
                  {who?.kind === "lead" && <span className="text-[12px] text-fg-3">The Lead</span>}
                </span>
                {x.waiting && <span className="col-[3/-1] text-[12px] text-fg-3 [overflow-wrap:anywhere]">{x.waiting}</span>}
                {/* Why its CI run waits in line, and who is ahead: inside the run once it's open. */}
                {ci && !ciOpen && <LoftCiWaitLine run={x.loftCi} className="col-[3/-1]" />}
                {/* Its command that takes much longer than usual, and Cancel and run again: inside the run too once it's open. */}
                {ci && !ciOpen && <LoftCiSlowLine run={x.loftCi} className="col-[3/-1] my-0.5" />}
                {x.state === "elsewhere" && x.skipped && <span className="col-[3/-1] text-[12px] text-fg-3 [overflow-wrap:anywhere]">{elsewhereNote(x.skipped)}</span>}
                {!other && x.change_rounds?.length ? <span className="col-[3/-1] text-[12px] text-fg-3" data-ticket-rounds>{roundsText(x.change_rounds)}</span> : null}
              </li>
              {ciOpen && x.loftCi && (
                <li className="mt-0.5 mb-2.5 -ml-[25px] min-w-0 rounded-xl border border-line bg-ink-900 p-2.5 @min-[521px]:ml-[52px] @min-[521px]:px-3.5 @min-[521px]:py-3" aria-label={`CI run of #${x.number}`}>
                  <LoftCiRunPanel key={x.loftCi.id} id={x.loftCi.id} brief={x.loftCi} />
                </li>
              )}
              </Fragment>
            );
          })}
          {final && (
            <>
              {/* The final review's CI run, once it has one: after the tickets, under a line. */}
              <li className="relative -ml-[25px] mt-1.5 border-t border-line" aria-hidden />
              <li className="relative -ml-[25px] mt-1.5 grid grid-cols-[16px_46px_minmax(0,1fr)_auto] items-center gap-x-2 gap-y-0.5 rounded-md px-1.5 py-1 text-[12.5px] @min-[521px]:grid-cols-[16px_46px_minmax(10rem,1fr)_auto_auto_150px]" data-final-review>
                <span className={cx("grid size-4 place-items-center rounded-full text-ink-950", TONE_BG[final.tone])}>{final.tone === "good" && <Check className="size-3" />}</span>
                <span />
                <span className="col-[3/-1] truncate text-fg @min-[521px]:col-auto">{final.name}</span>
                <span className="col-[3/-1] flex flex-wrap items-center gap-x-2 font-mono text-[10px] @min-[521px]:col-auto">
                  <LoftCiMark run={final.run} error={null} open={finalOpen} onToggle={() => toggleCi(FINAL)} />
                </span>
                <span className={cx("col-[3/-1] font-mono text-[10.5px] @min-[521px]:col-[5/6]", TONE_TEXT[final.tone])}>{final.text}</span>
                {!finalOpen && <LoftCiWaitLine run={final.run} className="col-[3/-1]" />}
                {!finalOpen && <LoftCiSlowLine run={final.run} className="col-[3/-1] my-0.5" />}
              </li>
              {finalOpen && (
                <li className="mt-0.5 mb-2.5 -ml-[25px] min-w-0 rounded-xl border border-line bg-ink-900 p-2.5 @min-[521px]:ml-[52px] @min-[521px]:px-3.5 @min-[521px]:py-3" aria-label={`CI run of ${final.name === "Final review" ? "the final review" : "every check"}`}>
                  <LoftCiRunPanel key={final.run.id} id={final.run.id} brief={final.run} />
                </li>
              )}
            </>
          )}
        </ol>
      )}
      {/* The Follow-ups it left from the spec's own read, read again as it moves; the board's once the spec is closed. */}
      {!other && !reading && d?.started && <RoundsDetail m={d.measures && { ...d.measures, follow_ups: info?.measures?.follow_ups ?? d.measures.follow_ups }} />}
      {d?.workflows && <WorkflowLine check={d.workflows} />}
    </section>
  );
}
