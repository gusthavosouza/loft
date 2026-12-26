import { Link } from "react-router";
import type { IssueDelivery } from "../lib/api";
import { cx } from "../lib/format";
import { deliveryStateLine, lineTick, stateDot, type StateDot } from "../lib/deliveryState";
import { useIssueClick } from "../lib/openIssue";
import { measuresLine } from "../lib/measures";
import { useNow } from "../lib/useNow";
import { MeasuresLine } from "./MeasuresLine";

const DOT: Record<StateDot, string> = { accent: "bg-accent", bad: "bg-bad", muted: "bg-fg-3", warn: "bg-warn", good: "bg-good", merged: "bg-merged" };

type Live = Parameters<typeof deliveryStateLine>[0] & Pick<IssueDelivery, "can_reopen" | "measures" | "actions_minutes" | "actions_weighted">;

/** A started Delivery's live state line on a chat card, as on its spec's page: a dot of its state's colour and the
 *  server's words. With `issueId` (the grill's end card) it opens the spec's issue, in the chat's modal when there is
 *  one; without (the issue card, which opens the issue itself) it's plain text. Its measures line goes under it. */
export function DeliveryStateLine({ live, issueId }: { live: NonNullable<Live>; issueId?: string | null }) {
  const now = useNow(lineTick(live), live.state_line?.tone === "ci");
  const click = useIssueClick(issueId ?? "");
  const line = deliveryStateLine(live, now);
  if (!line) return null;
  // Right after the button, on its own row when it doesn't fit.
  const cls = "flex min-w-0 max-w-[30rem] items-start gap-1.5 text-[12.5px] text-fg-2";
  const inner = (
    <>
      <span className={cx("mt-[6px] size-1.5 shrink-0 rounded-full", DOT[stateDot(live, line.tone)])} />
      <span className="min-w-0">{line.text}</span>
    </>
  );
  const state = issueId ? (
    <Link to={`/issues/${issueId}`} onClick={click} className={cx(cls, "hover:text-fg hover:underline")} data-delivery-state={line.tone} title="Open the spec">
      {inner}
    </Link>
  ) : (
    <span className={cls} data-delivery-state={line.tone}>{inner}</span>
  );
  // Its measures under it, at the text after the dot.
  if (!measuresLine(live)) return state;
  return (
    <div className="grid min-w-0 max-w-[30rem] gap-0.5">
      {state}
      <MeasuresLine d={live} className="pl-3" />
    </div>
  );
}
