import { useEffect, useState } from "react";
import { Link } from "react-router";
import { api, type DiskWrites } from "../lib/api";
import { dayLine } from "../lib/diskWrites";

/** The disk's total, in the This Mac menu and as Settings → Disk's value: "96 GB in 24 h", `className` on its size. */
export function DayTotal({ w, className }: { w: NonNullable<DiskWrites>; className: string }) {
  const [size, span] = dayLine(w, new Date());
  return <><span className={`font-mono ${className}`}>{size}</span> {span}</>;
}

/** The This Mac menu's disk writes line (#1271), the whole disk's total, read when the menu opens, leading to the
 *  breakdown in Settings → Disk. Nothing where the server can't read it. */
export function DiskWritesRow({ onOpen }: { onOpen: () => void }) {
  const [w, setW] = useState<DiskWrites>(null);
  useEffect(() => {
    api.diskWrites().then(setW).catch(() => {});
  }, []);
  if (!w) return null;
  return (
    <Link to="/settings/mac#disk-writes" onClick={onOpen} data-disk-writes className="grid grid-cols-[74px_minmax(0,1fr)] items-center gap-2.5 border-t border-line px-3 py-2 text-[12.5px] hover:bg-white/[0.04]">
      <span className="text-fg-3">Disk writes</span>
      <span className="whitespace-nowrap text-right text-[12px] text-fg-2"><DayTotal w={w} className="text-[11px] tabular-nums" /></span>
    </Link>
  );
}
