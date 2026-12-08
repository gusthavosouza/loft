import { useCallback, useEffect, useState } from "react";
import { api, type UpdateStatus as Status } from "../lib/api";
import { useServerEvents, type ServerEvent } from "../lib/events";
import { cx } from "../lib/format";
import { Link } from "react-router";
import { restartDisabled, restartHeld } from "../lib/restartButton";
import { runningOn, updateView } from "../lib/updateFrom";
import { usePoll } from "../hooks/usePoll";
import { useAction } from "../lib/useAction";
import { ActionButton } from "./ActionButton";
import { ErrorLine } from "./Callout";
import { toast } from "./FloatingBar";
import { RunTimer } from "./RunTimer";

/** Navbar light for auto-update (LOFT_AUTO_UPDATE); hidden when it's off. */
export function UpdateStatus({ live }: { live: boolean }) {
  const [s, setS] = useState<Status | null>(null);
  const ask = useAction();
  // Asked, until the phase changes: the request returns before the restart happens.
  const [sent, setSent] = useState(false);
  // Refetch on (re)connect: a restart after an update drops the event stream.
  useEffect(() => {
    if (live) api.update().then(setS).catch(() => {});
  }, [live]);
  // While a restart is due (or after a restart on its own) the page can't be told: ask again until it changes.
  const restarting = s?.phase === "restart";
  useEffect(() => {
    if (!restarting) setSent(false);
  }, [restarting]);
  usePoll(restarting ? () => api.update().then(setS).catch(() => {}) : null, 3000);
  useServerEvents(
    useCallback((e: ServerEvent) => {
      if (e.type === "update") setS(e.status);
    }, []),
  );
  // In the bar an error is a toast: a sentence there would run over the meters and the clock.
  useEffect(() => {
    if (ask.error) toast(`Couldn't restart: ${ask.error}`);
  }, [ask.error]);
  if (!s) return null;

  // Hidden when disabled, and for anything unexpected (e.g. an older backend without /api/update).
  const view = updateView(s);
  if (!view) return null;
  const { dot, label, title } = view;

  // Sweeping or waiting for a sweep, a clean or runs, with the build on disk: the run indicator, and a link to a sweep's or clean's log.
  const held = restartHeld(s);
  if (held) {
    return (
      <span className="flex min-w-0 items-center gap-1.5 whitespace-nowrap font-mono text-[11px] text-fg-3" title={held.text}>
        <span className="text-[13px] leading-none text-accent motion-safe:animate-star" aria-hidden="true">✻</span>
        <RunTimer startedAt={held.since} />
        <span role="status" className="min-w-0 truncate">{held.text}</span>
        {held.log && <Link to={held.log} className="text-accent hover:underline">log</Link>}
      </span>
    );
  }

  const restart = () => ask.run(async () => {
    await api.restart();
    setSent(true);
  });
  const working = ask.busy || (sent && !s.why?.startsWith("restart failed"));
  const hasButton = s.phase === "available" || s.phase === "restart";
  // A grid, so only the first column gives way when the bar is tight (down to the dot): the button is always whole,
  // and never runs over the meter beside it.
  return (
    <span className="grid grid-flow-col grid-cols-[minmax(0.375rem,max-content)] items-center gap-x-1.5 whitespace-nowrap font-mono text-[11px] text-fg-3" title={`${title} Loft ${runningOn(s)}.`}>
      {/* The branch gives way first, then the label; the tooltip has both. The branch shows whole or not at all: in
          this wrapping box one that doesn't fit wraps onto a line the box hides. With a button, which says the state,
          the label does too, and the dot keeps line one, at its right end, beside the button. Without one the label is
          the state: it stays beside the dot, cut with an ellipsis as the last resort. */}
      <span className="flex h-[1lh] flex-wrap justify-end gap-x-1.5 overflow-hidden">
        {hasButton ? (
          <>
            <span className="flex h-[1lh] items-center" aria-hidden="true">
              <span className={cx("size-1.5 rounded-full", dot)} />
            </span>
            <span data-update-label>{label}</span>
          </>
        ) : (
          <span className="flex h-[1lh] min-w-0 items-center gap-x-1.5">
            <span className={cx("size-1.5 shrink-0 rounded-full", dot)} aria-hidden="true" />
            <span data-update-label className="min-w-0 truncate">{label}</span>
          </span>
        )}
        {s.branch && <span data-branch className="text-fg-2">· {s.branch}</span>}
      </span>
      {s.phase === "available" && <UpdateToButton s={s} bar />}
      {s.phase === "restart" && (
        <ActionButton type="button" variant="link" pending={working} pendingLabel="Restarting…" disabled={restartDisabled(s, working)} onClick={restart}>
          Restart
        </ActionButton>
      )}
    </span>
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
        className={bar ? undefined : "hit-44 shrink-0 text-[12px]"}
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
