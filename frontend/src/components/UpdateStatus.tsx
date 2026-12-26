import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { api, type UpdateStatus as Status } from "../lib/api";
import { useServerEvents, type ServerEvent } from "../lib/events";
import { cx } from "../lib/format";
import { Link } from "react-router";
import { endsSent, heldRuns, restartDisabled, restartHeld, restartOffered } from "../lib/restartButton";
import { updateStep, updateView } from "../lib/updateFrom";
import { usePoll } from "../hooks/usePoll";
import { useAction } from "../lib/useAction";
import { ActionButton } from "./ActionButton";
import { ErrorLine } from "./Callout";
import { toast } from "./FloatingBar";
import { RunTimer } from "./RunTimer";

/** Auto-update's status (LOFT_AUTO_UPDATE), kept current: read on (re)connect, as a restart after an update drops the
 *  event stream, then from `update` events. */
export function useUpdateStatus(live: boolean): Status | null {
  const [s, setS] = useState<Status | null>(null);
  const read = useCallback(() => {
    const at = Date.now();
    api.update().then((got) => (readAt.set(got, at), settleUpdate(got), setS(got))).catch(() => {});
  }, []);
  useEffect(() => {
    if (live) read();
  }, [live, read]);
  // While a restart is due (or after a restart on its own) the page can't be told: ask again until it changes.
  usePoll(s?.phase === "restart" ? read : null, 3000);
  useServerEvents(
    useCallback((e: ServerEvent) => {
      if (e.type === "update") setS((readAt.set(e.status, Date.now()), settleUpdate(e.status), e.status));
    }, []),
  );
  return s;
}

/** When the read of each status began: a sent restart ends only on a read that began after it (`endsSent`). */
const readAt = new WeakMap<Status, number>();

type Sent = { at: number; previous: Status };
/** The restart asked for, until a later status says how it went: kept here rather than in UpdateRow, which unmounts
 *  when the status menu closes, so reopening the menu doesn't turn Restart back on. */
let sentRestart: Sent | null = null;

/** Why a waiting build hasn't restarted, as the Mac's Settings says it; null while a held restart says what it waits
 *  for instead. Shown under the status menu's Update row, in place of the menu foot's usual line. */
export const restartNote = (s: Status) =>
  (s.phase === "restart" && !restartHeld(s) && s.why && s.why.charAt(0).toUpperCase() + s.why.slice(1) + heldRuns(s.held_runs)) || null;

/** The status menu's Update row: its state, the commit's subject when it waits for Update to, and the branch it follows;
 *  Restart when a build waits, and while a sweep, a clean, runs or CI runs hold the restart, the run indicator with a link
 *  to the sweep's or clean's log (beside CI runs, Restart too), or the step an update is on. Nothing when it's off. */
export function UpdateRow({ s, live }: { s: Status; live: boolean }) {
  const ask = useAction();
  // Asked, until a later status says how it went: the request returns before the restart happens.
  const [sent, setSentState] = useState(sentRestart);
  const setSent = (v: Sent | null) => setSentState((sentRestart = v));
  const restarting = s.phase === "restart";
  useEffect(() => {
    if (sent && endsSent(s, sent.previous, sent.at, readAt.get(s) ?? 0)) setSent(null);
  }, [s, sent]);
  useEffect(() => settleUpdate(s), [s]);
  // Hidden when disabled, and for anything unexpected (e.g. an older backend without /api/update).
  const view = updateView(s);
  if (!view) return null;

  // Sweeping or waiting for a sweep, a clean or runs, with the build on disk, or an update's step: the run indicator.
  const step = updateStep(s);
  const held = restartHeld(s) ?? step;
  const note = restartNote(s);
  // An update's step only moves with the event stream: while it's down, no ticking time that may be stale.
  const stale = held === step && !live;
  const restart = () => ask.run(async () => {
    const previous = s;
    await api.restart();
    setSent({ at: Date.now(), previous });
  });
  const working = ask.busy || !!sent;
  const restartButton = (title?: string) => (
    <ActionButton type="button" variant="link" className="hit-44" title={title} pending={working} pendingLabel="Restarting…" disabled={restartDisabled(s, working)} onClick={restart}>
      Restart
    </ActionButton>
  );
  return (
    // The state gets the whole width and wraps rather than being cut (the timer, Restart and Update to stay whole, on a
    // line of their own when they don't fit beside it), and the branch goes on its own line under it: the menu is where
    // the state is read in full, and a Delivery's branch is long.
    <div data-update className="grid grid-cols-[74px_1fr] items-start gap-x-2.5 border-t border-line px-3 py-2 text-[12.5px]" title={view.title}>
      <span className="text-fg-3">Update</span>
      {held ? (
        <span className="flex min-w-0 items-baseline gap-1.5 text-fg-2">
          <span className={cx("text-[13px] leading-none text-accent", !stale && "motion-safe:animate-star")} aria-hidden="true">✻</span>
          {!stale && <RunTimer startedAt={held.since} />}
          {/* The text and its log link run on as one sentence, wrapping under it rather than in a narrow column. */}
          <span className="min-w-0 whitespace-normal">
            <span role="status">{held.text}</span>
            {held.log && <> <Link to={held.log} className="text-accent hover:underline">log</Link></>}
          </span>
        </span>
      ) : (
        <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 text-fg-2">
          <span className={cx("size-1.5 shrink-0 rounded-full", view.dot)} />
          <span data-update-label className="min-w-0 whitespace-normal">{view.state}</span>
          {s.phase === "available" && <UpdateToButton s={s} bar />}
          {restarting && restartButton()}
        </span>
      )}
      {/* Under the text, never beside it: there it would squeeze the sentence into a narrow column. */}
      {restartOffered(s) && <span className="col-start-2">{restartButton("Restart now: it ends the CI runs running")}</span>}
      {/* Why a waiting build hasn't restarted, as the Mac's Settings says it: a failed restart in failure ink, the agents
          it waits for in the usual one. A held restart says what it waits for above. break-words: an unbroken token (a
          path, a hash) wraps too, so the clamp ends in "…". */}
      {note && (
        <span data-restart-note className={cx("col-start-2 line-clamp-3 min-w-0 whitespace-normal break-words text-[11px]", note.startsWith("Restart failed") ? "text-bad" : "text-fg-2")}>{note}</span>
      )}
      {/* Two lines, not one: it's what to read before the click, and a phone has no hover title. The top bar is nowrap. */}
      {s.phase === "available" && s.subject && <span data-subject className="col-start-2 line-clamp-2 min-w-0 whitespace-normal text-[11px] text-fg-2">{s.subject}</span>}
      {s.branch && <span data-branch className="col-start-2 truncate font-mono text-[11px] text-fg-2">{s.branch}</span>}
      <ErrorLine error={ask.error && `Couldn't restart: ${ask.error}`} className="col-span-2 text-[11px]" />
    </div>
  );
}

/** How long the status may keep offering a clicked commit before Update to turns back on and says the update hasn't
 *  started: the loop answers a click at its next check, and a check's fetch gives up after 30 seconds. */
export const UPDATE_START_MS = 90_000;
export const UPDATE_NOT_STARTED = "Loft hasn't started this update yet. Try again in a moment.";

/** The Update to click sent (the full sha), until the status stops offering that commit; `late` once it kept offering it
 *  past UPDATE_START_MS. One for every Update to button, Settings' and the status menu's, kept here rather than in the
 *  button, which unmounts when the menu closes or the page changes (as Restart's `sentRestart`). */
type SentUpdate = { sha: string; bar: boolean; late: boolean };
let sentUpdate: SentUpdate | null = null;
let lateTimer: ReturnType<typeof setTimeout> | undefined;
const sentListeners = new Set<() => void>();
const subscribeSent = (l: () => void) => (sentListeners.add(l), () => void sentListeners.delete(l));
function setSentUpdate(v: SentUpdate | null) {
  clearTimeout(lateTimer);
  sentUpdate = v;
  sentListeners.forEach((l) => l());
  if (v && !v.late) {
    lateTimer = setTimeout(() => {
      if (sentUpdate !== v) return;
      setSentUpdate({ ...v, late: true });
      // The status menu may have closed meanwhile: a toast says so wherever the page is. Settings says so under its button.
      if (v.bar) toast(UPDATE_NOT_STARTED);
    }, UPDATE_START_MS);
  }
}

/** Ends a sent Update to once `s` no longer offers its commit: the update started (waiting, updating, restart), failed
 *  (error, blocked) or the branch moved on. */
export function settleUpdate(s: Status) {
  if (sentUpdate && !(s.phase === "available" && s.latest_sha === sentUpdate.sha)) setSentUpdate(null);
}

/** "Update to <sha>": an update from a branch other than the default one waits for this click, and installs the commit it
 * names. Busy, in every Update to button at once, until the status stops offering that commit, or until UPDATE_START_MS
 * passed with no answer from the loop: then it's on again and says the update hasn't started. If the branch moved since,
 * it says so and the status offers the new commit. In the top `bar` it's a link and its messages toasts; in Settings a
 * secondary button with its messages under it. */
export function UpdateToButton({ s, bar = false }: { s: Status; bar?: boolean }) {
  const ask = useAction();
  const sent = useSyncExternalStore(subscribeSent, () => sentUpdate);
  const sha = s.latest ?? "";
  // The server installs only the exact commit it offers: the full sha, never a 7-character prefix.
  const full = s.latest_sha ?? "";
  const mine = sent?.sha === full ? sent : null;
  const update = () => ask.run(async () => {
    const v = { sha: full, bar, late: false };
    setSentUpdate(v);
    try {
      await api.installUpdate(full);
    } catch (e) {
      if (sentUpdate === v) setSentUpdate(null);
      throw e;
    }
  });
  // The server's refusals are whole sentences ("Not installed: develop moved on. …").
  useEffect(() => {
    if (bar && ask.error) toast(ask.error);
  }, [bar, ask.error]);
  const title = s.subject ? `${full}\n${s.subject}` : full;
  // Without the full sha (an older server) a click could only be refused.
  if (!full) return null;
  return (
    <>
      <ActionButton
        type="button"
        variant={bar ? "link" : "secondary"}
        className={bar ? "hit-44" : "hit-44 shrink-0 text-[12px]"}
        title={title}
        pending={ask.busy || (!!mine && !mine.late)}
        pendingLabel="Updating…"
        onClick={update}
      >
        {/* One child, so the button's gap doesn't add to the space before the sha. */}
        <span>Update to <span className="font-mono">{sha}</span></span>
      </ActionButton>
      {!bar && mine?.late && !ask.busy && <p data-not-started className="basis-full text-[12px] text-fg-2">{UPDATE_NOT_STARTED}</p>}
      {!bar && <ErrorLine error={ask.error} className="basis-full text-[12px]" />}
    </>
  );
}
