import type { ReactNode } from "react";
import { Link } from "react-router";
import { ArrowLeft } from "lucide-react";
import { cx } from "../lib/format";

/** A count beside a page's title, in mono; `warn` and `accent` tint the ones that ask for attention. */
export function Count({ tone, children }: { tone?: "warn" | "accent"; children: ReactNode }) {
  return <span className={cx("font-mono text-[11px] tracking-normal", tone === "warn" ? "text-warn" : tone === "accent" ? "text-accent" : "text-fg-3")}>{children}</span>;
}

/**
 * Every page's header: an optional back link, the title with its counts beside it, one line saying what the page holds,
 * and the page's actions on the right. Below 768px the actions drop under the text.
 */
export function PageHeader({ title, counts, subtitle, actions, back }: {
  title: ReactNode;
  counts?: ReactNode;
  subtitle: ReactNode;
  actions?: ReactNode;
  back?: { to: string; label: string };
}) {
  return (
    <header className="grid grid-cols-[minmax(0,1fr)_auto] items-end gap-x-6 gap-y-2 pb-5 pt-7 max-md:grid-cols-[minmax(0,1fr)] max-md:pb-4 max-md:pt-5">
      {back && (
        <Link to={back.to} className="col-span-full inline-flex items-center gap-1.5 justify-self-start text-[12.5px] text-fg-3 hover:text-fg">
          <ArrowLeft className="size-3.5" aria-hidden /> {back.label}
        </Link>
      )}
      <div className="min-w-0">
        <h1 className="flex flex-wrap items-baseline gap-x-2.5 gap-y-1 text-[20px] font-medium leading-[1.3] tracking-[-0.01em] [overflow-wrap:anywhere]">
          {title}
          {counts}
        </h1>
        <p className="mt-[3px] max-w-[68ch] text-[13px] text-fg-2">{subtitle}</p>
      </div>
      {actions && <div className="flex min-w-0 flex-wrap items-center justify-end gap-2 max-md:justify-start">{actions}</div>}
    </header>
  );
}
