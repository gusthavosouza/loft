import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Check, ChevronDown } from "lucide-react";
import { api, harnessOf, type Agent, type Harness } from "../../lib/api";
import { canEditShared, useOrg } from "../../lib/org";
import { formatCombo, loadCombo } from "../../lib/shortcuts";
import { errorText } from "../../lib/useAction";
import { cx } from "../../lib/format";
import { effortLabel, harnessIn, modelIn, modelsWith, useHarnesses } from "../../hooks/useHarnesses";
import { ElasticPill } from "../../components/ElasticPill";
import { Tip } from "../../components/HoverTip";

const LOCKED = "Shared with your org: only whoever shared it, or an owner, changes its model";

/** At the right end of the row under the chat box: a button with the agent's model and effort, opening a panel above it with the harness (Claude
 *  Code or Codex), that harness's models and the model's efforts. Each pick is saved at once and applies from the next
 *  run; a new harness starts a new session. The panel stays open for the next pick; Escape, Tab or a click outside
 *  closes it. ⌥M (Shortcuts.tsx) clicks the button. */
export function ModelPicker({ agent, onError }: { agent: Agent; onError: (e: string | null) => void }) {
  const harnesses = useHarnesses();
  const org = useOrg();
  // What was just picked, shown until the saved agent comes back with it.
  const [pending, setPending] = useState<Partial<Agent>>({});
  const [open, setOpen] = useState(false);
  const [maxH, setMaxH] = useState<number>();
  const box = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const btn = useRef<HTMLButtonElement>(null);
  // Where the focus was when the panel opened: the chat box, for ⌥M while typing.
  const from = useRef<HTMLElement | null>(null);
  const saving = useRef({ last: Promise.resolve(), left: 0 });

  const shown = { ...agent, ...pending };
  const harness = harnessIn(harnesses, harnessOf(shown));
  const model = modelIn(harness, shown.model);
  const effort = model.efforts.includes(shown.effort) ? shown.effort : "";
  const locked = !canEditShared(org, agent.shared_by);

  const close = () => {
    setOpen(false);
    (from.current?.isConnected ? from.current : btn.current)?.focus();
  };
  const toggle = () => {
    if (locked) return;
    if (open) return close();
    const at = document.activeElement;
    from.current = at instanceof HTMLElement && at !== document.body ? at : null;
    // The room between the page's header and the button, so a long list of models scrolls inside the screen.
    setMaxH(Math.max(160, (btn.current?.getBoundingClientRect().top ?? 0) - 80));
    setOpen(true);
  };
  useEffect(() => {
    if (!open) return;
    panel.current?.querySelector<HTMLElement>('[data-models] [aria-checked="true"]')?.focus();
    const outside = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    document.addEventListener("mousedown", outside);
    return () => document.removeEventListener("mousedown", outside);
  }, [open]);

  // One save at a time, in the order they were picked: the server checks an effort against the model it has.
  const save = (patch: Partial<Agent>, look = patch) => {
    const s = saving.current;
    setPending((p) => ({ ...p, ...look }));
    onError(null);
    s.left++;
    s.last = s.last
      .then(() => api.updateAgent(agent.id, patch))
      .then(() => {})
      .catch((e) => {
        onError(errorText(e));
        // The error shows under the chat box, behind the panel.
        setOpen(false);
      })
      .finally(() => {
        if (--s.left === 0) setPending({});
      });
  };
  const pickHarness = (h: Harness) => h.installed && h.id !== harness.id && save({ harness: h.id }, { harness: h.id, model: h.models[0]?.id ?? "" });

  // ↑ ↓ go from row to row, ← → along the harness and effort rows; Enter is the button's own click.
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      return close();
    }
    const rows = [...panel.current!.querySelectorAll("[data-row]")].map((r) => [...r.querySelectorAll<HTMLElement>("button")]);
    const row = rows.findIndex((r) => r.includes(document.activeElement as HTMLElement));
    const col = rows[row]?.indexOf(document.activeElement as HTMLElement) ?? 0;
    const enter = (r: HTMLElement[] | undefined) => (r?.find((b) => b.getAttribute("aria-checked") === "true") ?? r?.[0])?.focus();
    if (e.key === "ArrowDown") enter(rows[(row + 1) % rows.length]);
    else if (e.key === "ArrowUp") enter(rows.at(row <= 0 ? -1 : row - 1));
    else if (e.key === "Home") enter(rows[0]);
    else if (e.key === "End") enter(rows.at(-1));
    else if (e.key === "ArrowRight") rows[row]?.[(col + 1) % rows[row].length].focus();
    else if (e.key === "ArrowLeft") rows[row]?.at(col - 1)?.focus();
    else return;
    e.preventDefault();
  };

  return (
    <div ref={box} className="relative ml-auto max-w-full shrink-0 font-sans">
      <Tip up name={locked ? LOCKED : "Model and effort"} keys={locked ? undefined : formatCombo(loadCombo("model"))} off={open} className="max-w-full">
        <button
          ref={btn}
          type="button"
          data-model-button
          aria-haspopup="menu"
          aria-expanded={open}
          aria-disabled={locked || undefined}
          aria-label={`Model: ${model.label}${model.efforts.length ? `, ${effortLabel(effort)} effort` : ""}, ${harness.label}`}
          aria-description={locked ? LOCKED : undefined}
          onClick={toggle}
          className={cx("btn hit-44 min-w-0 py-1 text-[12.5px]", locked && "cursor-default opacity-60 hover:bg-ink-800")}
        >
          <span className="flex min-w-0 gap-1">
            <span className="truncate">{model.label}</span>
            {effort && <span className="shrink-0 text-fg-3">·</span>}
            {effort && <span className="shrink-0 text-fg-3">{effortLabel(effort)}</span>}
          </span>
          <ChevronDown aria-hidden className={cx("size-3.5 shrink-0 text-fg-3 transition-transform motion-reduce:transition-none", open && "rotate-180")} />
        </button>
      </Tip>
      {open && (
        // A menu, not a dialog: Needs you and the shortcuts look for open dialogs by role.
        <div
          ref={panel}
          role="menu"
          aria-label="Model"
          // A click between the choices keeps the focus in the panel, so the keys still work.
          tabIndex={-1}
          onKeyDown={onKeyDown}
          // `/` takes the focus to the chat box.
          onBlur={(e) => e.relatedTarget && !box.current?.contains(e.relatedTarget) && setOpen(false)}
          style={{ maxHeight: maxH }}
          className="absolute bottom-full right-0 z-50 mb-2 w-[22rem] overflow-y-auto overscroll-contain rounded-2xl border border-line-strong bg-ink-800/95 p-2 text-fg shadow-xl outline-none backdrop-blur max-sm:w-[calc(100vw-3rem)]"
        >
          <Group label="Harness">
            <Segments>
              {harnesses.map((h) => (
                <Segment key={h.id} on={h.id === harness.id} off={!h.installed && h.id !== harness.id} onPick={() => pickHarness(h)}>
                  {h.label}{!h.installed && <span className="text-[11px]"> · not installed</span>}
                </Segment>
              ))}
            </Segments>
          </Group>
          <Group label="Model">
            <div data-models>
              {modelsWith(harness, model.id).map((m) => (
                <div key={m.id} data-row>
                  <button
                    type="button"
                    role="menuitemradio"
                    aria-checked={m.id === model.id}
                    tabIndex={-1}
                    onClick={() => m.id !== model.id && save({ model: m.id })}
                    className="flex w-full items-center gap-3 rounded-xl px-2.5 py-1.5 text-left hover:bg-white/5 focus-visible:bg-white/[0.08] focus-visible:outline-none max-md:min-h-11"
                  >
                    <span className="min-w-0 flex-1">
                      <span className="block break-words text-[13.5px]">{m.label}</span>
                      {m.description && <span className="block break-words text-[12px] leading-snug text-fg-3">{m.description}</span>}
                    </span>
                    {m.id === model.id && <Check aria-hidden className="size-4 shrink-0 text-accent" />}
                  </button>
                </div>
              ))}
            </div>
          </Group>
          {model.efforts.length > 0 && (
            <Group label="Effort">
              {/* A new row for other efforts: the pill only moves when the picked one's place in the row changes. */}
              <Segments key={model.efforts.join()}>
                {["", ...model.efforts].map((e) => (
                  <Segment key={e} on={e === effort} onPick={() => e !== effort && save({ effort: e })}>{effortLabel(e)}</Segment>
                ))}
              </Segments>
            </Group>
          )}
        </div>
      )}
    </div>
  );
}

function Group({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div role="group" aria-label={label} className="pb-2 last:pb-0">
      <div aria-hidden className="eyebrow px-2.5 pb-1.5 pt-1">{label}</div>
      {children}
    </div>
  );
}

/** A `segmented` row as wide as the panel. */
function Segments({ children }: { children: ReactNode }) {
  return (
    <div data-row className="relative flex rounded-full border border-line bg-ink-900 p-0.5">
      <ElasticPill className="inset-y-0.5 bg-white/10" />
      {children}
    </div>
  );
}

function Segment({ on, off, onPick, children }: { on: boolean; off?: boolean; onPick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      data-tab
      role="menuitemradio"
      aria-checked={on}
      aria-disabled={off || undefined}
      tabIndex={-1}
      onClick={onPick}
      className={cx(
        "relative flex-auto whitespace-nowrap rounded-full px-1.5 py-1 text-[12.5px] transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent max-md:min-h-11 max-[24rem]:px-0.5 max-[24rem]:text-[12px]",
        on ? "text-fg" : "text-fg-3", off ? "opacity-60" : !on && "hover:text-fg",
      )}
    >
      {children}
    </button>
  );
}
