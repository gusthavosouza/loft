import { Fragment, useEffect, useState } from "react";
import { Link } from "react-router";
import { api, type DiskWrites } from "../lib/api";
import { writesLine } from "../lib/diskWrites";

/** The This Mac menu's disk writes line (#1271), read when the menu opens, leading to the breakdown in Settings → Disk.
 *  Nothing where the server doesn't read them (Linux, Windows). */
export function DiskWritesRow({ onOpen }: { onOpen: () => void }) {
  const [w, setW] = useState<DiskWrites>(null);
  useEffect(() => {
    api.diskWrites().then(setW).catch(() => {});
  }, []);
  if (!w) return null;
  return (
    <Link to="/settings/mac#disk-writes" onClick={onOpen} data-disk-writes className="grid grid-cols-[74px_minmax(0,1fr)] items-center gap-2.5 border-t border-line px-3 py-2 text-[12.5px] hover:bg-white/[0.04]">
      <span className="text-fg-3">Disk writes</span>
      {/* Too long for one line beside the label: it breaks after the dot, never inside a size. */}
      <span className="whitespace-normal text-right text-[12px] text-fg-2">
        {writesLine(w, new Date()).split(" · ").map((part, i) => <Fragment key={i}>{i > 0 && " · "}<span className="whitespace-nowrap">{part}</span></Fragment>)}
      </span>
    </Link>
  );
}
