import type { ReactNode } from "react";
import { Link } from "react-router";
import { ChevronRight } from "lucide-react";
import { cx } from "../lib/format";

/** A part of a `SplitBar`: its size in the bar, its colour (a `bg-chart-…` class) and its value as the legend says it.
 *  `to`: where its line leads; `note`: a few words after its name. */
export type SplitPart = { key: string; name: string; size: number; color: string; value: string; to?: string | null; note?: ReactNode };

/** A bar split in parts, a segment per part as big as it (2px apart), and under it the legend, in the same order: each
 *  part's colour, name and value, a link when it leads somewhere. */
export function SplitBar({ parts }: { parts: SplitPart[] }) {
  // Room for the chevrons only when a line leads somewhere.
  const grid = cx("grid items-center gap-2.5 rounded-lg px-1.5 py-[5px] text-[13px]", parts.some((p) => p.to) ? "grid-cols-[10px_minmax(0,1fr)_64px_14px]" : "grid-cols-[10px_minmax(0,1fr)_64px]");
  return (
    <>
      <div className="mt-2 flex h-2.5 gap-0.5 overflow-hidden rounded-full" aria-hidden data-split-bar>
        {parts.filter((p) => p.size > 0).map((p) => <i key={p.key} className={p.color} style={{ flex: p.size }} />)}
      </div>
      <ul className="-mx-1.5 mt-2">
        {parts.map((p) => {
          const line = (
            <>
              <span aria-hidden className={cx("size-[7px] rounded-full", p.color)} />
              <span className="min-w-0 truncate text-fg">
                {p.name}
                {p.note && <span className="text-[12px] text-fg-3">{p.note}</span>}
              </span>
              <span className="text-right font-mono text-[12px] tabular-nums text-fg">{p.value}</span>
              {p.to && <span className="text-fg-3"><ChevronRight className="size-3" /></span>}
            </>
          );
          return (
            <li key={p.key} data-split-part={p.key}>
              {p.to ? <Link to={p.to} className={cx(grid, "hover:bg-white/[0.04]")}>{line}</Link> : <div className={grid}>{line}</div>}
            </li>
          );
        })}
      </ul>
    </>
  );
}
