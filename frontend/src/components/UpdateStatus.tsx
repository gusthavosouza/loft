import { useCallback, useEffect, useState } from "react";
import { api, type UpdateStatus as Status } from "../lib/api";
import { useServerEvents, type ServerEvent } from "../lib/events";
import { cx } from "../lib/format";
import { Link } from "react-router";
import { restartDisabled, restartHeld } from "../lib/restartButton";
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
  useEffect(() => {
    if (live) api.update().then(setS).catch(() => {});
  }, [live]);
  // While a restart is due (or after a restart on its own) the page can't be told: ask again until it changes.
  usePoll(s?.phase === "restart" ? () => api.update().then(setS).catch(() => {}) : null, 3000);
  useServerEvents(
    useCallback((e: ServerEvent) => {
      if (e.type === "update") setS(e.status);
    }, []),
  );
  return s;
}

/** The status menu's Update row: its state, the commit's subject when it waits for Update to, and the branch it follows;
 *  Restart when a build waits, and while a sweep, a clean or runs hold the restart, the run indicator with a link to the
 *  sweep's or clean's log, or the step an update is on. Nothing when it's off. */
export function UpdateRow({ s, live }: { s: Status; live: boolean }) {
  const ask = useAction();
  // Asked, until the phase changes: the request returns before the restart happens.
  const [sent, setSent] = useState(false);
  const restarting = s.phase === "restart";
  useEffect(() => {
    if (!restarting) setSent(false);
  }, [restarting]);
  // Hidden when disabled, and for anything unexpected (e.g. an older backend without /api/update).
  const view = updateView(s);
  if (!view) return null;

  // Sweeping or waiting for a sweep, a clean or runs, with the build on disk, or an update's step: the run indicator.
  const step = updateStep(s);
  const held = restartHeld(s) ?? step;
  // An update's step only moves with the event stream: while it's down, no ticking time that may be stale.
  const stale = held === step && !live;
  const restart = () => ask.run(async () => {
    await api.restart();
    setSent(true);
  });
  const working = ask.busy || (sent && !s.why?.startsWith("restart failed"));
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
          {restarting && (
            <ActionButton type="button" variant="link" className="hit-44" pending={working} pendingLabel="Restarting…" disabled={restartDisabled(s, working)} onClick={restart}>
              Restart
            </ActionButton>
          )}
        </span>
      )}
      {/* Two lines, not one: it's what to read before the click, and a phone has no hover title. The top bar is nowrap. */}
      {s.phase === "available" && s.subject && <span data-subject className="col-start-2 line-clamp-2 min-w-0 whitespace-normal text-[11px] text-fg-2">{s.subject}</span>}
      {s.branch && <span data-branch className="col-start-2 truncate font-mono text-[11px] text-fg-2">{s.branch}</span>}
      <ErrorLine error={ask.error && `Couldn't restart: ${ask.error}`} className="col-span-2 text-[11px]" />
    </div>
  );
}

/** "Update to <sha>": an update from a branch other than the default one waits for this click, and installs the commit it
 * names. Busy until the status moves on; if the branch moved since, it says so and the status offers the new commit.
 * In the top `bar` it's a link and its error a toast; in Settings a secondary button with its error under it. */
export function UpdateToButton({ s, bar = false }: { s: Status; bar?: boolean }) {
  const ask = useAction();
  const [sent, setSent] = useState<string | null>(null);
  const sha = s.latest ?? "";
  // The server installs only the exact commit it offers: the full sha, never a 7-character prefix.
  const full = s.latest_sha ?? "";
  const update = () => ask.run(async () => {
    await api.installUpdate(full);
    setSent(full);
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
        pending={ask.busy || sent === full}
        pendingLabel="Updating…"
        onClick={update}
      >
        {/* One child, so the button's gap doesn't add to the space before the sha. */}
        <span>Update to <span className="font-mono">{sha}</span></span>
      </ActionButton>
      {!bar && <ErrorLine error={ask.error} className="basis-full text-[12px]" />}
    </>
  );
}
