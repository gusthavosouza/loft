import { useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { cx } from "../lib/format";
import { fmtSpan, relTime } from "../lib/time";
import { useNow } from "../lib/useNow";
import { flakyRunName, lostParts, short, timesText, type CiFlakyCheck, type CiFlakyRun, type CiHistory } from "../lib/loftCi";
import { LoftCiRunPanel } from "./LoftCiRun";
import { SplitBar } from "./SplitBar";

/** The last 30 days of a project's Loft CI: the time lost, split by what took it, and its flaky checks, each opening its
 *  runs. Only for reading: nothing here acts on a run. */
export function LoftCiHistory({ history }: { history: CiHistory }) {
  const parts = lostParts(history.lost);
  if (!history.runs) return <p className="text-[12.5px] text-fg-3">No CI run in the last 30 days. The time lost and the flaky checks show here once there are some.</p>;
  if (!parts.length && !history.flaky.length) return <p className="text-[12.5px] text-fg-2">No time lost and no flaky check.</p>;
  return (
    <>
      {parts.length > 0 && (
        <div data-loft-ci-lost>
          <div className="flex items-baseline justify-between gap-3">
            <span className="text-[12.5px] text-fg-2">Time lost</span>
            <span className="font-mono text-[12px] tabular-nums">{fmtSpan(parts.reduce((t, p) => t + p.ms, 0) / 1000)}</span>
          </div>
          <SplitBar parts={parts.map((p) => ({ key: p.key, name: p.name, color: p.color, size: p.ms, value: fmtSpan(p.ms / 1000) }))} />
        </div>
      )}
      {history.flaky.length > 0 && (
        <div className={parts.length ? "mt-3" : undefined} data-loft-ci-flaky>
          <div className="mb-0.5 text-[12.5px] text-fg-2">Flaky checks</div>
          <ul>
            {history.flaky.map((f) => <FlakyCheck key={f.name} check={f} />)}
          </ul>
        </div>
      )}
    </>
  );
}

const Chevron = ({ open }: { open: boolean }) => (open ? <ChevronDown className="size-3 text-fg-3" aria-hidden /> : <ChevronRight className="size-3 text-fg-3" aria-hidden />);

const ROW = "-mx-1.5 grid w-[calc(100%+12px)] grid-cols-[minmax(0,1fr)_auto_12px] items-center gap-2.5 rounded-lg px-1.5 py-[5px] text-left hover:bg-white/[0.04] focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent max-md:min-h-11";

/** A flaky check and how many times, in `{colors.warn}`: click it for its runs, and one of them for the run itself. */
function FlakyCheck({ check }: { check: CiFlakyCheck }) {
  const [open, setOpen] = useState(false);
  const [shown, setShown] = useState<string | null>(null);
  return (
    <li data-loft-ci-flaky-check={check.name}>
      <button type="button" className={cx(ROW, "text-[12.5px]")} aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="truncate text-warn" title={check.name}>{check.name}</span>
        <span className="font-mono text-[11px] text-fg-2">{timesText(check.runs.length)}</span>
        <Chevron open={open} />
      </button>
      {open && (
        <ul className="pl-3">
          {check.runs.map((r) => <FlakyRun key={r.id} run={r} open={shown === r.id} onToggle={() => setShown(shown === r.id ? null : r.id)} />)}
        </ul>
      )}
    </li>
  );
}

function FlakyRun({ run, open, onToggle }: { run: CiFlakyRun; open: boolean; onToggle: () => void }) {
  const now = useNow(60_000);
  const name = flakyRunName(run);
  return (
    <li data-loft-ci-flaky-run={run.id}>
      <button type="button" className={cx(ROW, "font-mono text-[11px]")} aria-expanded={open} onClick={onToggle}>
        <span className="truncate">{name && <>{name} </>}<span className="text-fg-3">{short(run.sha)}</span></span>
        <span className="text-fg-2 tabular-nums">{relTime(run.at, now)}</span>
        <Chevron open={open} />
      </button>
      {open && (
        <div className="@container mt-1 mb-1.5 -ml-3 min-w-0 rounded-xl border border-line bg-ink-900 p-2.5" role="group" aria-label={`CI run of ${name || short(run.sha)}`}>
          <LoftCiRunPanel id={run.id} brief={null} />
        </div>
      )}
    </li>
  );
}
