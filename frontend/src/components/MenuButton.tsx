import { useEffect, useRef, useState, type ReactNode } from "react";
import { cx } from "../lib/format";

/** A toolbar button that opens a small panel of options under it (the Issues page's Filter and View). `set` is how many
 *  of its options differ from their default: the button then takes the "on" look and shows that count. The panel closes
 *  on a click outside or Escape. The panel hangs from the right edge of
 *  the nearest positioned parent (put the menus in a `relative` group on the page's right gutter); below 768px it spans
 *  the screen between the gutters. */
export function MenuButton({ label, icon, set, children }: { label: string; icon: ReactNode; set: number; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
    };
  }, [open]);
  return (
    <div ref={box}>
      <button
        type="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={set ? `${label}, ${set} set` : label}
        onClick={() => setOpen(!open)}
        className={cx("btn py-1 text-[12.5px]", set > 0 && "border-accent/40 text-accent")}
      >
        {icon} {label}
        {set > 0 && <span className="font-mono text-[11px]">{set}</span>}
      </button>
      {open && (
        <div role="dialog" aria-label={label} className="absolute right-0 top-full z-50 mt-2 flex w-64 flex-col gap-0.5 rounded-2xl border border-line-strong bg-ink-800/95 p-2 shadow-xl backdrop-blur max-md:w-[calc(100vw-2rem)]">
          <h4 className="px-2.5 pb-1 pt-0.5 font-mono text-[10.5px] uppercase tracking-wider text-fg-3">{label}</h4>
          {children}
        </div>
      )}
    </div>
  );
}

/** A row in a MenuButton's panel: the option's name, and its control on the right. */
export function MenuRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-2.5 rounded-lg px-2.5 py-1.5 text-[13px] text-fg-2">
      <span>{label}</span>
      {children}
    </div>
  );
}
