import { Link } from "react-router";
import { cx } from "../lib/format";
import { fmtDuration } from "../lib/time";
import { useNow } from "../lib/useNow";
import { queueHref, queueName, startsIn, type CiQueueRun } from "../lib/loftCi";
import { CiText, LiveDot } from "./LoftCiRun";

/** Loft CI's queue on Settings › This Mac. */
export const LOFT_CI_CARD = "/settings/mac#loft-ci";

/** Runs of Loft CI's queue, one row each, leading to its ticket, its spec (the final review) or its Lead's chat (a
 *  recipe try). Running: the live dot and for how long. Waiting: its place, when it should start and, under it, why it
 *  waits; on a phone the start goes under the reason. `own`: on the project's page, without its name nor the reason. */
export function CiQueueRows({ runs, own }: { runs: CiQueueRun[]; own?: boolean }) {
  const now = useNow(1000, runs.length > 0);
  return (
    <ul>
      {runs.map((r) => {
        const { ref, rest } = queueName(r, own);
        const q = r.queue;
        const starts = startsIn(q, now);
        const why = !own && q?.text;
        const to = queueHref(r);
        const cls = "group -mx-2 grid grid-cols-[20px_minmax(0,1fr)_auto] items-baseline gap-x-2.5 gap-y-px rounded-md px-2 py-[9px] text-[13.5px] focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent max-sm:py-3";
        const row = (
          <>
            <span className="flex items-center self-center justify-self-center font-mono text-[11px] text-fg-3 tabular-nums">
              {q ? <><span className="sr-only">Place </span>{q.position}</> : <><LiveDot /><span className="sr-only">Running</span></>}
            </span>
            <span className={cx("truncate", why && "max-sm:col-span-2")} title={[ref, rest, ["final_review", "every_check"].includes(r.kind) && r.title].filter(Boolean).join(" · ")}>
              {ref && <><span className="font-mono text-[12px] group-hover:text-accent">{ref}</span> </>}
              <span className="text-fg-2">{rest}</span>
            </span>
            <span className={cx("text-right font-mono text-[11px] text-fg-2 tabular-nums", why && "max-sm:order-last max-sm:col-span-2 max-sm:col-start-2 max-sm:text-left", why && !starts && "max-sm:hidden")} data-loft-ci-when>
              {q ? starts && `in ${starts}` : r.started_at && fmtDuration(now - Date.parse(r.started_at))}
            </span>
            {why && <span className="col-span-2 col-start-2 text-[12.5px] text-fg-3 [overflow-wrap:anywhere]" data-loft-ci-wait><CiText text={why} /></span>}
          </>
        );
        return (
          <li key={r.id} className="border-t border-line first:border-0" data-loft-ci-queued={q ? "waiting" : "running"}>
            {to.startsWith("/") ? <Link to={to} className={cls}>{row}</Link> : <a href={to} target="_blank" rel="noreferrer" className={cls}>{row}</a>}
          </li>
        );
      })}
    </ul>
  );
}
