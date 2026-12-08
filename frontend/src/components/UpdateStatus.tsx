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
  return (
    <span className="flex min-w-0 items-center gap-1.5 whitespace-nowrap font-mono text-[11px] text-fg-3" title={`${title} Loft ${runningOn(s)}.`}>
      <span className={cx("size-1.5 shrink-0 rounded-full", dot)} />
      {/* The label gives way next, cut with an ellipsis; the tooltip has the full sentence. */}
      <span data-update-label className="min-w-0 truncate">{label}</span>
      {/* The branch gives way first when the bar is tight, with its dot; the tooltip has it in full. When it doesn't fit,
          it wraps past a zero-width space (which gives the first line its height) onto a line the box hides, rather
          than shrinking to "·…". Its box shrinks before the label does, and carries its own gap (-ml-1.5, then ml-1.5),
          so a hidden branch keeps no room. */}
      {s.branch && (
        <span className="-ml-1.5 flex h-[1lh] min-w-0 shrink-[999] flex-wrap overflow-hidden">
          <span aria-hidden="true">{"\u200b"}</span>
          <span data-branch className="ml-1.5 max-w-[22ch] truncate text-fg-2">· {s.branch}</span>
        </span>
      )}
      {s.phase === "restart" && (
        <ActionButton type="button" variant="link" pending={working} pendingLabel="Restarting…" disabled={restartDisabled(s, working)} onClick={restart}>
          Restart
        </ActionButton>
      )}
      <ErrorLine error={ask.error && `Couldn't restart: ${ask.error}`} className="text-[11px]" />
    </span>
  );
}
