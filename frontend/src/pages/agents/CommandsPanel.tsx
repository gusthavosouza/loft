import { useCommands } from "../../lib/useCommands";
import { terminalNote } from "../../lib/commands";
import { cx } from "../../lib/format";
import { harnessOf, type Agent } from "../../lib/api";

const TAG: Record<string, string> = { loft: "Loft", terminal: "terminal only" };

/** Every command the agent's CLI offers, and Loft's own, with how each runs. */
export function CommandsPanel({ agent }: { agent: Agent }) {
  const commands = useCommands(agent);
  const codex = harnessOf(agent) === "codex";
  // Codex has some 60 terminal-only commands, nearly all for one reason: they go last, under a heading that says it once.
  const terminal = codex ? commands.filter((c) => c.tag === "terminal") : [];
  const shared = terminal.find((c, i) => terminal.some((o, j) => j > i && o.reason === c.reason))?.reason;
  return (
    <div className="space-y-1 p-3">
      <p className="px-1 pb-2 text-[12px] text-fg-3">Type / in the chat to run one. The list refreshes with every run; {codex ? "your Codex skills and custom prompts" : "your own commands and skills from ~/.claude"} are in it.</p>
      {commands.filter((c) => !terminal.includes(c)).map((c) => (
        <div key={c.name} title={c.tag === "terminal" ? terminalNote(c) : undefined} className={cx("rounded-lg px-2 py-1.5", c.tag === "terminal" && "opacity-50")}>
          <div className="flex items-baseline gap-2">
            <span className="font-mono text-[12.5px] text-accent">{c.name}</span>
            <span className="ml-auto shrink-0 text-[11px] text-fg-3">{TAG[c.tag] ?? (codex ? "Codex" : "Claude Code")}</span>
          </div>
          {(c.description || c.reason) && <div className="text-[12px] text-fg-3">{c.tag === "terminal" ? c.reason : c.description}</div>}
        </div>
      ))}
      {terminal.length > 0 && (
        <section>
          <h3 className="px-2 pt-4 text-[12.5px] font-medium text-fg-2">Terminal only</h3>
          <p className="px-2 pb-2 text-[12px] text-fg-3">Codex runs these only in its own terminal app.</p>
          {terminal.map((c) => (
            <div key={c.name} title={terminalNote(c)} className="rounded-lg px-2 py-1 opacity-50">
              <div className="flex items-baseline gap-2">
                <span className="shrink-0 font-mono text-[12.5px] text-accent">{c.name}</span>
                <span className="min-w-0 truncate text-[12px] text-fg-3">{c.description}</span>
              </div>
              {c.reason !== shared && <div className="text-[12px] text-fg-3">{c.reason}</div>}
            </div>
          ))}
        </section>
      )}
    </div>
  );
}
