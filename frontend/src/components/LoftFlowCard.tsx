import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { api } from "../lib/api";
import { errorText, useAction } from "../lib/useAction";
import { cx } from "../lib/format";
import { fmtDateTime, relTime } from "../lib/time";
import { useWidth } from "../hooks/useWidth";
import { useMedia } from "../hooks/useMedia";
import {
  addCheckStep, addFinalReview, DESIGN, addRole, changeLine, describeChange, designerJobs, graphRows, labelWords, missingRoles, moveStep, plainWords,
  proposalChip, proposalFor, proposalReach, proposalRows, removeRole, removeStep, same, setDesign, setLabel, templateOf,
  type FlowRole, type FlowStep, type LoftFlowView, type Mark, type PlainStep, type StepKind, type Template,
} from "../lib/loftflow";
import { layout, type Box, type LaidNode, type LaidRow, type Layout } from "../lib/flowLayout";
import type { NeedsYouItem } from "../lib/needsYou";
import { SettingsCard } from "./SettingsCard";
import { Sticker } from "./Sticker";
import { ConfirmDialog, Dialog } from "./Dialog";
import { Describe, DraftingLine, Templates, type Drafting } from "./LoftFlowStart";
import { useServerEvents, type ServerEvent } from "../lib/events";
import { ErrorLine } from "./Callout";
import { FloatingBar, toast } from "./FloatingBar";
import { ActionButton } from "./ActionButton";
import { LeaveGuard } from "./LeaveGuard";
import { menuShift } from "../lib/tipPosition";
import { ArrowLeft, ChevronDown, X } from "lucide-react";
import { Link } from "react-router";
import { projectSettingsHref } from "../lib/projectPage";
import { chipsByRole, eventWords, nodeStates, sentToYou, type NodeState, type Tone } from "../lib/loftflowLive";
import { LivePane, roleOfAgent, tookText, useFlowLive } from "./LoftFlowLive";
import { ElasticPill } from "./ElasticPill";
import { RunTimer } from "./RunTimer";

/** How many change lines show before Show all. */
const SHOWN_CHANGES = 5;
/** What the loading canvas sketches. */
const DEFAULT_FLOW: FlowStep[] = [
  DESIGN,
  { kind: "build", roles: [{ role: "dev" }], on: true },
  { kind: "check", roles: [{ role: "qa" }, { role: "security" }, { role: "designer", label: "ui" }], on: true },
  { kind: "final_review", roles: [{ role: "code_reviewer" }], on: true },
];
const MARK: Record<Mark, { word: string; text: string; border: string }> = {
  new: { word: "New", text: "text-info border-info/45", border: "border-info" },
  changed: { word: "Changed", text: "text-warn border-warn/45", border: "border-warn" },
  removed: { word: "Removed", text: "text-bad border-bad/45", border: "border-bad border-dashed" },
};
/** The line under a node's name, by role (the Designer in the Design step draws the mockups). */
const LINE: Record<string, string> = { dev: "Builds it", qa: "Tests it like a user", security: "Looks for holes", designer: "Reviews the screens", code_reviewer: "Reads the whole change" };
const lineOf = (kind: StepKind, role: string) => (kind === "design" ? "Draws the mockups" : LINE[role]);
const DOES: Record<string, string> = {
  qa: "Tries the change like a user would.",
  security: "Looks for ways the change could be misused.",
  designer: "Compares the built screens with the design.",
  code_reviewer: "Reads the whole change once every check has passed.",
  dev: "Writes the code and opens the pull request.",
};
const FAILS = "Back to the Dev. Then every check runs again.";
const SENT = "on this ticket. Every check ran again.";
// A ticket whose last round went to the user.
const TO_YOU = <><span className="font-medium text-warn">Too many rounds.</span> Waits for you.</>;
const DONE = { approve: "LoftFlow updated", reject: "Proposal rejected" };

/** What's tapped: a role's node (`role`) or a check frame's caption (`role` null), by its step's kind and, for a check
 *  step, which one (`n`), so it follows its step through a move. The ghosts of a Design step or Code Review the flow
 *  doesn't have are their `design` and `final_review`. */
type Picked = { kind: StepKind; n: number; role: string | null };
const pickKey = (p: Picked) => `${p.kind}:${p.n}:${p.role ?? ""}`;
const sentence = (s: string) => s[0].toUpperCase() + s.slice(1);
const listed = (names: string[]) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`);

// Tailwind's xl: the panel sits beside the canvas at or above it, as a sheet below it. Under md (a phone), Live opens
// on the list of tickets.
const XL = "(min-width: 80rem)";
const MD = "(min-width: 48rem)";

/** The index in `steps` of the step a pick is about, or -1 (the Design step's or the Code Review's ghost, a step gone). */
function stepOf(steps: FlowStep[], p: Picked): number {
  if (p.kind !== "check") return steps.findIndex((s) => s.kind === p.kind);
  let n = -1;
  return steps.findIndex((s) => s.kind === "check" && ++n === p.n);
}

/** The project's LoftFlow in Project settings, drawn as its agent graph: how every ticket travels, top to bottom, one
 *  node per role with its sticker, the checks that run together in a frame, a label condition in words on its edge
 *  and the dashed red loop from a failed check back to the Dev. Tapping a node, a frame's caption or an edge's words
 *  opens its panel: beside the canvas at xl, a bottom sheet below. Edits and template picks change a draft (#1186):
 *  the bar at the bottom says what changed, with Discard and Save, and leaving asks first. Live shows the saved flow.
 *  A Lead's proposal waiting in Needs you takes the graph's place, read-only, with its New, Changed and Removed marks,
 *  until it's approved or rejected here; one that comes during a draft waits behind a line until it's saved or
 *  discarded. A flow never changed opens on the templates and "Describe how you want work checked" (#1033); later the
 *  templates open from the card's button and the box sits under the graph. A template over unsaved hand edits asks
 *  first. A description wakes the project's Lead, and the graph says it's drafting until its proposal comes back marked.
 *  With `group` (#1187) it's the group's flow in the Agents page's pane: its own head with no Live, the projects that
 *  follow it, Save naming how many, and Remove at the foot of Changes. Its first Save asks about the projects with their
 *  own flow, and its templates can copy one of theirs (#1188). A project with no flow of its own that a group's flow
 *  reaches follows it (#1188): the card says so and draws it read-only, with Edit <group>'s flow and Change for this
 *  project only (a draft copied from it); a project with its own flow can go back to its group's. */
export function LoftFlowCard({ project = "", group }: { project?: string; group?: string }) {
  const [view, setView] = useState<LoftFlowView | null>(null);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  // The draft: what the editor shows and Save writes. `view.flow` is the saved flow.
  const [steps, setSteps] = useState<FlowStep[]>([]);
  // What each edit of the draft did, in words, for the bar.
  const [edits, setEdits] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  const [fail, setFail] = useState<string | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  // Opened from an edge's words: focus goes to "Checks".
  const [toChecks, setToChecks] = useState(false);
  const [proposal, setProposal] = useState<NeedsYouItem | null>(null);
  const [said, setSaid] = useState("");
  // The templates' section: open on a flow never changed, until the user closes it or picks one.
  const [start, setStart] = useState<boolean | null>(null);
  const [ask, setAsk] = useState<Fill | null>(null);
  const [drafting, setDrafting] = useState<Drafting | null>(null);
  const xl = useMedia(XL);
  const phone = !useMedia(MD);
  const [mode, setMode] = useState<"edit" | "live">("edit");
  const [removing, setRemoving] = useState(false);
  // A following project's draft copied from a group's flow (Change for this project only): that group. And which group's flow a
  // project in two groups shows.
  const [forking, setForking] = useState<string | null>(null);
  const [whose, setWhose] = useState(0);
  const [useGroup, setUseGroup] = useState(false);
  const [firstSave, setFirstSave] = useState(false);
  const canvas = useWidth<HTMLDivElement>();
  const shown = useRef<FlowStep[]>([]);
  shown.current = steps;

  const findProposal = useCallback(() => {
    api.needsYouList().then((l) => setProposal(l.items.find((i) => proposalFor(i.loftflow, project, group)) ?? null)).catch(() => {});
  }, [project, group]);
  const load = useCallback(() => {
    setView(null);
    setLoadErr(null);
    setProposal(null);
    setEdits([]);
    setForking(null);
    (group ? api.groupLoftflow(group) : api.loftflow(project)).then((v) => (setView(v), setSteps(v.flow.steps))).catch((e) => setLoadErr(errorText(e)));
    // A Lead's proposal for this project (or group), if one waits: it shows in the graph's place.
    findProposal();
  }, [project, group, findProposal]);
  useEffect(load, [load]);

  const roles = view?.roles ?? [];
  const role = (r: string): FlowRole => roles.find((x) => x.role === r) ?? { role: r, label: r, agent: null };
  const name = (r: string) => role(r).label;
  const saved = view?.flow.steps ?? [];
  const groupFlows = group ? [] : (view?.group_flows ?? []);
  const following = !!view && !view.own_flow && groupFlows.length > 0 && !forking;
  const followed = following ? groupFlows[Math.min(whose, groupFlows.length - 1)] : null;
  // Whose flow it follows, or goes back to: a project in two groups follows each one's.
  const teams = groupFlows.length > 1 ? "its team's" : `${groupFlows[0]?.group}'s`;
  // A group with no flow yet: any pick or edit is a draft, even of the default's shape (Careful), so Save gives it one.
  const first = !!group && !!view?.default;
  const dirty = !!view && (!!forking || !same(steps, saved) || (first && edits.length > 0));

  /** Puts `next` in the draft; `say`: the edit in words, when `describeChange`'s aren't the ones. `fresh`: it replaces
   *  the edits before it (a template). Back at the saved flow, there's nothing to say, except on a group's first. */
  const edit = (next: FlowStep[], say?: string, fresh = false) => {
    const was = shown.current;
    if (same(next, was) && !(first && fresh)) return;
    shown.current = next;
    setSteps(next);
    setFail(null);
    const words = say ?? describeChange(was, next, name);
    setEdits((l) => (same(next, saved) && !forking && !first ? [] : fresh ? [words] : [...l, words]));
  };
  /** Change for this project only: a draft copied from the group's flow it shows; Save gives the project its own. */
  const fork = () => {
    const f = followed!;
    shown.current = f.flow.steps;
    setSteps(f.flow.steps);
    setEdits([`copied ${f.group}'s flow`]);
    setForking(f.group);
    setMode("edit");
  };

  const discard = () => {
    shown.current = saved;
    setSteps(saved);
    setEdits([]);
    setFail(null);
    setForking(null);
  };
  /** Writes the draft: one entry in Changes. A failure keeps the draft and says why in the bar. `follow`: the group's
   *  projects with their own flow that follow it from now on (its first Save asks). */
  const saveDraft = (follow: string[] = []) => {
    const sent = steps;
    setSaving(true);
    setFail(null);
    (group ? api.setGroupLoftflow(group, sent, follow) : api.setLoftflow(project, sent, forking ?? undefined))
      .then((v) => {
        setView(v);
        setForking(null);
        // An edit made while it saved stays a draft.
        if (same(shown.current, sent)) {
          shown.current = v.flow.steps;
          setSteps(v.flow.steps);
          setEdits([]);
        }
        // A proposal that waited behind the draft shows now, stale after this save.
        if (proposal) findProposal();
      })
      .catch((e) => setFail(errorText(e)))
      .finally(() => (setSaving(false), setFirstSave(false)));
  };
  // A group's first Save asks first when some of its projects have their own flow.
  const save = () => (group && view?.default && view.own?.length ? setFirstSave(true) : saveDraft());

  const live = mode === "live";
  // During a draft a proposal waits behind its line: it would replace what the user is editing.
  const p = live || dirty ? null : (proposal?.loftflow ?? null);
  // What the graph draws: a following project's group's flow, read-only, else the draft.
  const drawn = followed ? followed.flow.steps : steps;
  const rows = p ? proposalRows(p.now.steps, p.proposed.steps) : graphRows(view ? drawn : DEFAULT_FLOW);
  const editable = !!view && !p && !live && !following;
  const laid = canvas.width ? layout(rows, canvas.width, editable) : null;
  // The flow drawn, in plain words: a proposal's when one shows.
  const plain = view && <PlainWords steps={plainWords(p ? p.proposed.steps : drawn, roles, group)} />;
  const foot = followed
    ? `This project follows ${teams} flow. Edit it for every ${followed.group} project, or change it for this project only.`
    : "Tap anything on the flow to change it.";

  // A pick whose role or step is gone closes the panel.
  const at = picked ? stepOf(steps, picked) : -1;
  const open = editable && picked && (picked.kind === "final_review" || picked.kind === "design" || (at >= 0 && (picked.role === null || steps[at].roles.some((r) => r.role === picked.role)))) ? picked : null;
  useEffect(() => {
    if (picked && !open) setPicked(null);
  }, [picked, open]);

  const use = (f: Fill) => (setAsk(null), setStart(false), edit(f.steps, f.words, true));
  // It asks only over unsaved hand edits: a draft that is another template loses nothing of the user's.
  const fill = (f: Fill) => (dirty && !templateOf(steps) ? setAsk(f) : use(f));
  const pickTemplate = (t: Template) => fill({ title: `Use the ${t.name} template?`, label: `Use ${t.name}`, steps: t.steps, words: `used the ${t.name} template` });
  // Copy from a project (a group's): its own flow fills the draft like a template.
  const copyFrom = (from: string) =>
    api
      .loftflow(from)
      .then((v) => fill({ title: `Use ${from}'s flow?`, label: `Use ${from}'s flow`, steps: v.flow.steps, words: `copied ${from}'s flow` }))
      .catch((e) => toast(`Couldn't copy ${from}'s flow: ${errorText(e)}.`));

  // The Lead's draft: it's back when a new proposal for this project waits in Needs you. A run that ends without one
  // (after a moment, in case another run of the Lead's follows) stopped without a draft.
  const draftRef = useRef(drafting);
  draftRef.current = drafting;
  const idle = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(idle.current), []);
  const sendDraft = async (text: string) => {
    const { lead } = await (group ? api.draftGroupLoftflow(group, text) : api.draftLoftflow(project, text));
    setStart(false);
    setDrafting({ lead, since: new Date().toISOString(), before: proposal?.loftflow?.id ?? null });
  };
  const checkDraft = useCallback(
    (ended: boolean) => {
      const stop = (d: Drafting | null) => d && { ...d, failed: `${d.lead.name} stopped without a draft.` };
      api
        .needsYouList()
        .then((l) => {
          const d = draftRef.current;
          const item = l.items.find((i) => proposalFor(i.loftflow, project, group));
          if (!d || d.failed) return;
          if (item && item.loftflow!.id !== d.before) {
            setDrafting(null);
            setProposal(item);
          } else if (ended) setDrafting(stop);
        })
        .catch(() => ended && setDrafting(stop));
    },
    [project, group],
  );
  useServerEvents(
    useCallback(
      (e: ServerEvent) => {
        const d = draftRef.current;
        if (!d || d.failed) return;
        if (e.type === "needs_you") checkDraft(false);
        if (e.type === "agent_updated" && e.agent.id === d.lead.id) {
          clearTimeout(idle.current);
          if (!e.agent.running) idle.current = setTimeout(() => checkDraft(true), 2000);
        }
      },
      [checkDraft],
    ),
  );

  const pick = (q: Picked, checks = false) => {
    setToChecks(checks);
    setPicked(q);
  };
  // Where focus goes once a removal has drawn: what opened the panel is gone.
  const [focusTo, setFocusTo] = useState<string | null>(null);
  useEffect(() => {
    if (!focusTo) return;
    (document.querySelector<HTMLElement>(focusTo) ?? document.querySelector<HTMLElement>("[data-add-step] button"))?.focus();
    setFocusTo(null);
  }, [focusTo]);
  /** `to`: where focus goes when what opened the panel is gone (a removed role or step), else back to it. */
  const close = useCallback((to?: string) => {
    if (to) setFocusTo(to);
    setPicked((was) => {
      // Back to what opened it (the sheet's dialog does this itself).
      if (!to && was && xl) requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-pick="${pickKey(was)}"]`)?.focus());
      return null;
    });
  }, [xl]);

  const panel = open && (
    <Panel
      steps={steps}
      picked={open}
      role={role}
      projects={group ? [...(view?.follows ?? []), ...(view?.own ?? [])] : [project]}
      focusChecks={toChecks}
      save={edit}
      onMove={(n) => (setPicked({ ...open, n }), setSaid(`Check moved to step ${n + 1} of ${steps.filter((s) => s.kind === "check").length}.`))}
      onClose={close}
    />
  );

  // A project a group's flow reaches doesn't open on the templates: it follows that flow, or was copied from it.
  const starting = !!view && !p && !following && (start ?? (view.default && !groupFlows.length));
  const current = templateOf(steps)?.name ?? null;
  // A group with no Lead has nobody to draft: no box at all.
  const describe = view && !(group && !view.lead) && !following && <Describe lead={view.lead} start={starting} drafting={drafting} blocked={dirty} onSend={sendDraft} />;
  const templatesButton = view && !p && !following && (
    <button type="button" className="btn shrink-0" aria-expanded={starting} onClick={() => setStart(!starting)}>
      {current ?? "Templates"}
      <ChevronDown aria-hidden className={cx("size-3.5 transition-transform", starting && "rotate-180")} />
    </button>
  );

  const follows = view?.follows ?? [];
  const removeFlow = () => {
    // The pane opens on the templates again.
    const back = (v: LoftFlowView) => (setView(v), (shown.current = v.flow.steps), setSteps(v.flow.steps), setEdits([]), setStart(null), setRemoving(false));
    return api.removeGroupLoftflow(group!).then(back);
  };
  // Use <group>'s flow: the project's own flow goes and it follows again.
  const followAgain = () =>
    api.removeLoftflow(project).then((v) => (setView(v), (shown.current = v.flow.steps), setSteps(v.flow.steps), setEdits([]), setUseGroup(false)));

  const content = loadErr ? (
    <div className="flex flex-wrap items-center gap-3">
      <p role="alert" className="min-w-0 flex-1 text-[13.5px] text-bad [overflow-wrap:anywhere]">Couldn't load the LoftFlow: {loadErr}.</p>
      <button type="button" className="btn" onClick={load}>Try again</button>
    </div>
  ) : (
    <>
      {live && view ? (
        <>
          <Live project={project} steps={followed ? followed.flow.steps : saved} role={role} xl={xl} phone={phone} />
          {dirty && <p className="text-[12.5px] text-fg-3">Showing the saved flow. Your changes aren't saved yet.</p>}
        </>
      ) : (
      <>
      {/* Removing the flow, or following the group's again, would drop the draft: not while there's one. */}
      {!group && view?.own_flow && groupFlows.length > 0 && !dirty && (
        <div data-own-flow className="-mt-2 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[12.5px] text-fg-2">
          This project has its own flow.
          <button type="button" className="btn py-1 text-[12.5px]" onClick={() => setUseGroup(true)}>Use {teams} flow</button>
        </div>
      )}
      {p && proposal && <ProposalBanner item={proposal} onDone={load} />}
      {dirty && proposal && <ProposalWaits item={proposal} />}
      {drafting && !drafting.failed && <DraftingLine drafting={drafting} />}
      {starting && (
        <div data-start className="space-y-4">
          {group && view.default && <p className="text-[13.5px] text-fg-2">{group}'s projects run their own flow or Loft's default until you save one.</p>}
          <Templates current={current} role={role} onPick={pickTemplate} />
          {group && !!view.own?.length && <CopyFrom projects={view.own} onPick={copyFrom} />}
          {describe}
        </div>
      )}
      <div className="border-line max-sm:-mx-5 max-sm:border-y sm:rounded-xl sm:border xl:grid xl:grid-cols-[minmax(0,1fr)_320px]">
        <div
          ref={canvas.ref}
          aria-busy={!view || undefined}
          aria-label={!view ? "Loading the LoftFlow" : undefined}
          className="relative bg-ink-900 bg-[radial-gradient(rgba(255,255,255,.08)_1px,transparent_1.3px)] bg-[length:22px_22px] sm:rounded-xl xl:rounded-r-none"
          style={{ minHeight: laid?.height ?? 480 }}
        >
          {laid && (view ? (
            <Graph laid={laid} role={role} steps={drawn} switches={!following} picked={open} editable={editable} onPick={pick} onAdd={(r) => edit(addCheckStep(steps, r))} onAddRole={(i, r) => edit(addRole(steps, i, r))} />
          ) : (
            <Skeleton laid={laid} />
          ))}
        </div>
        {xl && view && (
          <div className="border-l border-line bg-ink-850 p-[18px] xl:rounded-r-xl">
            {panel || (p ? (
              <div>
                <div className="text-[16px] font-medium leading-tight">A change is waiting</div>
                <p className="mt-1.5 text-[12.5px] text-fg-3">This is the flow the Lead proposes. Approve or reject it above, then tap anything to change the flow.</p>
                <div className="mt-5">{plain}</div>
              </div>
            ) : (
              <div>
                {plain}
                <p data-plain-foot className="mt-4 border-t border-line pt-3 text-[12px] text-fg-3">{foot}</p>
              </div>
            ))}
          </div>
        )}
      </div>
      {view && laid && !laid.note && laid.loop.length > 0 && <Legend />}
      {group && view && <Followers follows={follows} own={view.own ?? []} />}
      {!xl && plain && (
        <div className="max-w-[560px]">
          {plain}
          {followed && <p data-plain-foot className="mt-4 border-t border-line pt-3 text-[12px] text-fg-3">{foot}</p>}
        </div>
      )}
      {!starting && describe}
      {view && <Changes view={view} name={name} />}
      {group && view && !view.default && !dirty && (
        <button type="button" className="-ml-2.5 rounded-lg px-2.5 py-1.5 text-[13px] text-bad hover:underline" onClick={() => setRemoving(true)}>Remove {group}'s flow</button>
      )}
      {removing && group && <RemoveFlow group={group} count={follows.length} onRemove={removeFlow} onClose={() => setRemoving(false)} />}
      {useGroup && <FollowAgain teams={teams} groups={groupFlows.map((g) => g.group)} project={project} onUse={followAgain} onClose={() => setUseGroup(false)} />}
      {firstSave && group && view && (
        <FirstSave group={group} follows={follows.length} own={view.own ?? []} saving={saving} onSave={saveDraft} onClose={() => setFirstSave(false)} />
      )}
      {ask && (
        <ConfirmDialog
          title={ask.title}
          body="It replaces your unsaved changes."
          confirmLabel={ask.label}
          onConfirm={() => use(ask)}
          onClose={() => setAsk(null)}
        />
      )}
      {!xl && panel && (
        <Dialog title={open.role ? role(open.role).label : "Check"} size="sheet" onClose={() => close()} className="px-[18px] pb-[max(26px,env(safe-area-inset-bottom))] pt-2">
          <div aria-hidden className="mx-auto mb-3 h-1 w-[38px] rounded-full bg-ink-600" />
          {panel}
        </Dialog>
      )}
      </>
      )}
      <p aria-live="polite" className="sr-only">{said}</p>
      {/* The bar, announced once when it appears. */}
      <p aria-live="polite" className="sr-only" data-draft-said>{dirty ? "Unsaved changes." : ""}</p>
      {dirty && <DraftBar edits={edits.length ? edits : [describeChange(saved, steps, name)]} phone={phone} saving={saving} fail={fail} saveLabel={group && follows.length ? `Save for ${follows.length} project${follows.length === 1 ? "" : "s"}` : "Save"} onDiscard={discard} onSave={save} />}
      <LeaveGuard when={dirty} />
    </>
  );

  if (group) {
    // An unknown group in the URL: the pane's empty state, not an error.
    if (loadErr?.startsWith("No group called")) return <p className="py-10 text-center text-[13.5px] text-fg-2">No group called {group}.</p>;
    return (
      <section aria-label={`${group}'s LoftFlow`} className="space-y-4">
        <div className="flex items-start gap-3 max-sm:flex-col">
          <div className="min-w-0 flex-1">
            <h2 className="text-[17px] font-medium tracking-tight [overflow-wrap:anywhere]">{group} · LoftFlow</h2>
            <p className="mt-1 text-[12.5px] text-fg-2">How every ticket travels in {group}'s Deliveries.{p ? "" : " Tap anything to change it."}</p>
          </div>
          {templatesButton}
        </div>
        {content}
      </section>
    );
  }

  return (
    <SettingsCard
      wide
      stackAction
      title="LoftFlow"
      description={following ? (
        <span className="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-fg-2">
          {groupFlows.length > 1 ? "Follows its team's flow." : `Follows ${followed!.group}'s flow.`}
          {groupFlows.length > 1 && (
            <span role="group" aria-label="Whose flow" className="relative inline-flex shrink-0 items-center rounded-full border border-line bg-ink-900 p-0.5">
              <ElasticPill className="inset-y-0.5 bg-white/10" />
              {groupFlows.map((g, i) => (
                <button key={g.group} type="button" data-tab aria-pressed={followed === g} onClick={() => setWhose(i)} className={cx("hit-44 relative rounded-full px-[13px] py-[3px] text-[12.5px] transition-colors", followed === g ? "text-fg" : "text-fg-3 hover:text-fg")}>
                  {g.group}
                </button>
              ))}
            </span>
          )}
        </span>
      ) : `How every ticket travels on this project.${p || live ? "" : " Tap anything to change it."}`}
      action={view && (
        <div className="flex shrink-0 flex-wrap items-center justify-end gap-2">
          {followed && !live && (
            <>
              <Link to={`/agents/groups/${encodeURIComponent(followed.group)}/flow`} className="btn shrink-0">Edit {followed.group}'s flow</Link>
              <button type="button" className="btn shrink-0" onClick={fork}>Change for this project only</button>
            </>
          )}
          {!live && templatesButton}
          <div role="group" aria-label="LoftFlow view" className="relative inline-flex shrink-0 items-center rounded-full border border-line bg-ink-900 p-0.5">
            <ElasticPill className="inset-y-0.5 bg-white/10" />
            {(["edit", "live"] as const).map((m) => (
              <button key={m} type="button" data-tab aria-pressed={mode === m} onClick={() => (setMode(m), setPicked(null))} className={cx("hit-44 rounded-full px-[13px] py-[3px] text-[12.5px] transition-colors", mode === m ? "text-fg" : "text-fg-3 hover:text-fg")}>
                {m === "live" ? "Live" : following ? "Flow" : "Edit"}
              </button>
            ))}
          </div>
        </div>
      )}
    >
      {content}
    </SettingsCard>
  );
}

/** "In plain words" (#1049): the flow drawn, one numbered item per step in order, read only. A step that's off (the
 *  Design step, no Code Review) stays, dimmed with an Off chip and no number. A role nobody on the team has is its
 *  own line under its step. */
function PlainWords({ steps }: { steps: PlainStep[] }) {
  return (
    <div data-plain>
      <div className="eyebrow">In plain words</div>
      <ol className="mt-3 space-y-3.5">
        {steps.map((s, i) => (
          <li key={i} className="relative flex gap-3">
            {i < steps.length - 1 && <span aria-hidden className="absolute -bottom-3.5 left-[9.5px] top-5 w-px bg-line-strong" />}
            <span aria-hidden className={cx("flex size-5 shrink-0 items-center justify-center rounded-full border border-line-strong font-mono text-[11px] text-fg-2", !s.on && "border-dashed")}>{s.on ? s.n : ""}</span>
            <div className="min-w-0">
              <div className={cx("flex items-center gap-2 text-[13.5px] font-medium leading-5", s.on ? "text-fg" : "text-fg-3")}>
                {s.name}
                {!s.on && <span className="chip py-0">Off</span>}
              </div>
              <p className={cx("mt-0.5 text-[12.5px] leading-[1.45]", s.on ? "text-fg-2" : "text-fg-3")}>
                {s.text.map((t, j) => (typeof t === "string" ? t : <span key={j} className="chip py-0">{t.label}</span>))}
              </p>
              {s.skipped.map((x) => (
                <p key={x} className="mt-1 flex items-baseline gap-2 text-[12.5px] leading-[1.45] text-fg-2">
                  <span aria-hidden className="size-1.5 shrink-0 -translate-y-px rounded-full bg-warn" />
                  {x}
                </p>
              ))}
            </div>
          </li>
        ))}
      </ol>
    </div>
  );
}

/** The fail loop's words under the canvas, when the canvas is too narrow for them beside it. */
function Legend({ loops = 0, toYou = false }: { loops?: number; toYou?: boolean }) {
  return (
    <p className="flex items-center gap-2 text-[12px] text-fg-2">
      <span aria-hidden className="w-[18px] shrink-0 border-t-2 border-dashed border-bad" />
      <span>{toYou ? TO_YOU : loops ? <><span className="text-bad">Sent back {loops}×</span> {SENT}</> : <><span className="text-bad">Didn't pass?</span> {FAILS}</>}</span>
    </p>
  );
}

/** Live (#1034): the same graph, each node saying what its agent does on the picked ticket, with a running clock (with
 *  every ticket, which tickets it's on), beside the list of tickets in Delivery or the picked ticket's thread. Tapping
 *  a line of the thread shows the flow at that moment, its node lit. On a phone it opens on the list; a ticket shows
 *  its graph and its thread under it. */
function Live({ project, steps, role, xl, phone }: { project: string; steps: FlowStep[]; role: (r: string) => FlowRole; xl: boolean; phone: boolean }) {
  const { tickets, err, load } = useFlowLive(project);
  const [selN, setSel] = useState<number | null>(null);
  const [at, setAt] = useState<number | null>(null);
  const canvas = useWidth<HTMLDivElement>();
  const sel = (tickets && [...tickets.moving, ...tickets.finished].find((t) => t.number === selN)) || null;
  const roleOf = roleOfAgent(role);
  const pick = (n: number | null) => (setSel(n), setAt(null));
  const states = sel && nodeStates(sel, roleOf, at, steps.filter((s) => s.kind === "check").flatMap((s) => s.roles.map((r) => r.role)));
  const chips = !sel && tickets ? chipsByRole(tickets.moving, roleOf) : null;
  const lit = sel && at !== null ? sel.log[at]?.by : null;
  const live = (kind: StepKind, r: string): NodeLive | undefined => {
    // The Designer's sketch before the build isn't a round of the ticket's.
    if (kind === "design") return undefined;
    if (chips) return chips.has(r) ? { chips: chips.get(r) } : undefined;
    return { state: states?.get(r), lit: lit === r };
  };
  const loops = sel ? sel.log.slice(0, (at ?? sel.log.length - 1) + 1).filter((e) => e.what === "changes").length : 0;
  const toYou = !!sel && sentToYou(sel) && (at === null || at === sel.log.length - 1);
  // Below xl the thread sits under the graph: a tapped line brings its node (or the graph) into view when it's off
  // screen.
  const box = useRef<HTMLDivElement>(null);
  const show = (a: number | null) => {
    setAt(a);
    if (xl) return;
    requestAnimationFrame(() => {
      const lit = box.current?.querySelector("[data-lit]");
      const to = lit ?? box.current;
      const r = to?.getBoundingClientRect();
      if (!to || !r || (r.top >= 0 && r.bottom <= window.innerHeight)) return;
      const smooth = !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      to.scrollIntoView?.({ behavior: smooth ? "smooth" : "auto", block: lit ? "center" : "start" });
    });
  };
  const laid = canvas.width ? layout(graphRows(steps), canvas.width) : null;
  const graph = !phone || !!sel;
  const pane = <LivePane tickets={tickets} err={err} onRetry={load} sel={sel} onSel={pick} at={at} onAt={show} role={role} phone={phone} />;
  return (
    <>
      {phone && sel && (
        <button type="button" className="btn-ghost -ml-2.5 inline-flex items-center gap-1.5" onClick={() => pick(null)}>
          <ArrowLeft className="size-3.5" aria-hidden />
          All tickets
        </button>
      )}
      {graph && (
        <div ref={box} className="border-line max-sm:-mx-5 max-sm:border-y sm:rounded-xl sm:border xl:grid xl:grid-cols-[minmax(0,1fr)_320px]">
          {/* At least the graph's height: beside a taller pane the dotted canvas fills the column. */}
          <div ref={canvas.ref} className="relative bg-ink-900 bg-[radial-gradient(rgba(255,255,255,.08)_1px,transparent_1.3px)] bg-[length:22px_22px] sm:rounded-xl xl:rounded-r-none" style={{ minHeight: laid?.height ?? 480 }}>
            {laid && <Graph laid={laid} role={role} steps={steps} picked={null} editable={false} onPick={() => {}} onAdd={() => {}} onAddRole={() => {}} live={live} loops={loops} toYou={toYou} />}
          </div>
          {xl && <div className="border-l border-line bg-ink-850 p-[18px] xl:rounded-r-xl">{pane}</div>}
        </div>
      )}
      {graph && laid && !laid.note && laid.loop.length > 0 && <Legend loops={loops} toYou={toYou} />}
      {!xl && pane}
    </>
  );
}

const changes = (n: number) => `${n} change${n === 1 ? "" : "s"}`;

/** The draft's bar at the bottom: what changed in words (over three, how many; on a phone, always how many), Discard
 *  and Save. A failed save says why, whole, on its own lines above them. On body, last: the card would hold a fixed bar inside it, and Discard
 *  and Save come after the editor in Tab order. */
function DraftBar({ edits, phone, saving, fail, saveLabel, onDiscard, onSave }: { edits: string[]; phone: boolean; saving: boolean; fail: string | null; saveLabel: string; onDiscard: () => void; onSave: () => void }) {
  const words = phone ? changes(edits.length) : `Unsaved changes · ${edits.length > 3 ? changes(edits.length) : sentence(edits.join(", "))}`;
  return createPortal(
    <FloatingBar at="bottom" stacked={!!fail}>
      {fail ? (
        // The whole reason, on its own lines above the buttons: a phone has no hover to read a cut one.
        <p role="alert" className="basis-full pr-2.5 text-bad [overflow-wrap:anywhere]">Couldn't save: {fail}</p>
      ) : (
        <span className="min-w-0 truncate text-fg-2" title={words}>{words}</span>
      )}
      <button type="button" className={cx("btn-ghost shrink-0", fail && "ml-auto")} disabled={saving} onClick={onDiscard}>Discard</button>
      <ActionButton className="shrink-0" pending={saving} pendingLabel="Saving…" onClick={onSave}>{saveLabel}</ActionButton>
    </FloatingBar>,
    document.body,
  );
}

/** A Lead's proposal that came during a draft: one line until the draft is saved or discarded. */
function ProposalWaits({ item }: { item: NeedsYouItem }) {
  const avatar = item.loftflow?.lead_avatar;
  return (
    <div data-proposal-waits className="flex items-center gap-2.5 rounded-xl border border-line-strong bg-ink-850 px-3 py-2 text-[13px] text-fg-2">
      {avatar && <Sticker avatar={avatar} lead size={22} />}
      <span className="min-w-0 [overflow-wrap:anywhere]"><span className="text-fg">{item.agent?.name ?? "The Lead"} proposed a change.</span> Save or discard yours to see it.</span>
    </div>
  );
}

const place = (b: Box, o = { x: 0, y: 0 }) => ({ left: b.x - b.w / 2 - o.x, top: b.y - b.h / 2 - o.y, width: b.w, height: b.h });
const PILL = "absolute flex items-center justify-center rounded-full border border-line-strong bg-ink-900 text-[12px] text-fg-2";
const ADD = "hit-44 whitespace-nowrap rounded-full border border-dashed border-line-strong bg-ink-900 px-[9px] py-px text-[11.5px] text-fg-2 hover:text-fg";

/** The loading canvas: skeleton blocks where the default flow's nodes go, and its frame. No edges. */
function Skeleton({ laid }: { laid: Layout }) {
  return (
    <div aria-hidden>
      {[laid.start, laid.end].map((b, i) => <div key={i} className="skeleton absolute rounded-full" style={place(b)} />)}
      {laid.rows.map((r, i) =>
        r.frame ? (
          <div key={i}>
            <div className="absolute rounded-2xl border border-dashed border-line-strong" style={{ left: r.frame[0], top: r.frame[1], width: r.frame[2] - r.frame[0], height: r.frame[3] - r.frame[1] }} />
            {r.nodes.map((n, j) => <div key={j} className="skeleton absolute rounded-xl" style={place(n)} />)}
          </div>
        ) : (
          <div key={i} className="skeleton absolute rounded-xl" style={place(r.nodes[0])} />
        ),
      )}
    </div>
  );
}

/** The graph over the canvas: the edges and the loop (decoration), and the flow as an ordered list, one item per
 *  step, a frame's roles a list inside it, in reading and Tab order. */
function Graph({ laid, role, steps, picked, editable, onPick, onAdd, onAddRole, live, loops = 0, toYou = false, switches = true }: {
  laid: Layout;
  /** An off step's node shows its switch; not on a following project's group flow (#1188), where it's no control. */
  switches?: boolean;
  /** In Live, what each node says. */
  live?: (kind: StepKind, role: string) => NodeLive | undefined;
  /** In Live, how many times the picked ticket was sent back: the loop's caption says so. */
  loops?: number;
  /** In Live, the picked ticket's last round went to the user: the caption says so. */
  toYou?: boolean;
  role: (r: string) => FlowRole;
  steps: FlowStep[];
  picked: Picked | null;
  editable: boolean;
  onPick: (p: Picked, checks?: boolean) => void;
  onAdd: (role: string) => void;
  onAddRole: (step: number, role: string) => void;
}) {
  const checks = laid.rows.filter((r) => r.kind === "check" && r.n >= 0).length;
  return (
    <>
      <svg aria-hidden focusable="false" className="pointer-events-none absolute inset-0 size-full overflow-visible">
        <defs>
          <marker id="loftflow-n" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto"><path d="M0 1L10 5L0 9z" className="fill-fg-3" /></marker>
          <marker id="loftflow-r" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto"><path d="M0 1L10 5L0 9z" className="fill-bad" /></marker>
        </defs>
        {laid.edges.map((e, i) => <path key={i} d={e.d} fill="none" strokeWidth={1.6} className="stroke-fg-3/70" markerEnd={e.arrow ? "url(#loftflow-n)" : undefined} />)}
        {laid.loop.map((d, i) => <path key={i} d={d} data-loop fill="none" strokeWidth={1.6} strokeDasharray="5 4" className="stroke-bad opacity-70" markerEnd={i === 0 ? "url(#loftflow-r)" : undefined} />)}
      </svg>
      <span className={PILL} style={place(laid.start)}>Ticket ready</span>
      <ol aria-label="LoftFlow">
        {laid.rows.map((r, i) => {
          const node = (n: LaidNode, o?: { x: number; y: number }) => {
            const q = { kind: r.kind, n: r.n, role: n.role };
            return <Node key={n.role} node={n} row={r} role={role(n.role)} origin={o} picked={!!picked && pickKey(picked) === pickKey(q)} onPick={editable ? (checks) => onPick(q, checks) : undefined} live={r.on ? live?.(r.kind, n.role) : undefined} switches={switches} />;
          };
          if (!r.frame) return <li key={i} data-kind={r.kind}>{node(r.nodes[0])}</li>;
          const [x1, y1, x2, y2] = r.frame;
          const step = stepOf(steps, { kind: "check", n: r.n, role: null });
          const caption = r.roles.length > 1 ? "Check · all at once" : "Check";
          const mark = r.mark && MARK[r.mark];
          const q = { kind: "check" as const, n: r.n, role: null };
          return (
            <li key={i} data-kind={r.kind} className={cx("absolute rounded-2xl border border-dashed bg-white/[0.018]", mark ? mark.border : "border-line-strong", r.mark === "removed" && "opacity-55")} style={{ left: x1, top: y1, width: x2 - x1, height: y2 - y1 }}>
              {editable ? (
                <button type="button" data-pick={pickKey(q)} aria-expanded={!!picked && pickKey(picked) === pickKey(q)} aria-label={`Check step ${r.n + 1} of ${checks}. Change.`} onClick={() => onPick(q)} className="hit-44 absolute left-3.5 top-0 -translate-y-1/2 whitespace-nowrap bg-ink-900 px-[7px] font-mono text-[10.5px] text-fg focus-visible:outline-2 focus-visible:outline-accent">
                  {caption}
                </button>
              ) : (
                <span className="absolute left-3.5 top-0 flex -translate-y-1/2 items-center gap-1.5 whitespace-nowrap bg-ink-900 px-[7px] font-mono text-[10.5px] text-fg-3">
                  {caption}
                  {mark && <span className={cx("rounded-full border bg-ink-950 px-1.5 text-[10px]", mark.text)}>{mark.word}</span>}
                </span>
              )}
              <ul aria-label={mark ? `${caption}, ${mark.word.toLowerCase()}` : caption}>{r.nodes.map((n) => <li key={n.role}>{node(n, { x: x1, y: y1 })}</li>)}</ul>
              {editable && step >= 0 && missingRoles(steps[step]).length > 0 && (
                <span className="absolute bottom-0 right-3.5 translate-y-1/2 has-[[aria-expanded=true]]:z-30">
                  <RoleMenuButton roles={missingRoles(steps[step]).map(role)} onPick={(x) => onAddRole(step, x)} label="+ Add a check" className={ADD} />
                </span>
              )}
            </li>
          );
        })}
      </ol>
      <span className={PILL} style={place(laid.end)}>Ready to merge</span>
      {laid.add && (
        <span data-add-step className="absolute -translate-x-1/2 -translate-y-1/2 has-[[aria-expanded=true]]:z-30" style={{ left: laid.add.x, top: laid.add.y }}>
          <RoleMenuButton roles={missingRoles(null).map(role)} onPick={onAdd} label="+ Add a check step" className={ADD} />
        </span>
      )}
      {laid.note && (
        <p className="absolute w-40 text-[12.5px] leading-[1.4] text-fg-2" style={{ left: laid.note.x, top: laid.note.y }}>
          {toYou ? TO_YOU : loops ? <><span className="font-medium text-bad">Sent back {loops}×</span> {SENT}</> : <><span className="font-medium text-bad">Didn't pass?</span> {FAILS}</>}
        </p>
      )}
    </>
  );
}

/** One role's node: its sticker, its name and what it does, a proposal's mark, and the label pill on the edge into it.
 *  A button opening its panel when the flow is editable. A ghost (an optional step that's off) shows its switch off. */
function Node({ node, row, role, origin = { x: 0, y: 0 }, picked, onPick, live, switches = true }: {
  node: LaidNode;
  switches?: boolean;
  row: LaidRow;
  role: FlowRole;
  origin?: { x: number; y: number };
  picked: boolean;
  onPick?: (checks?: boolean) => void;
  live?: NodeLive;
}) {
  const ghost = !row.on;
  const nobody = !role.agent;
  const mark = node.mark && MARK[node.mark];
  const words = node.label ? labelWords(node.label) : "";
  // In a wrapped frame no edge reaches the node, so its label is its line.
  const asLine = !!row.wrapped && !!words;
  // Skipped never rests on the dimmed look alone: its words show even in a node too narrow for other lines.
  const skipped = !asLine && !ghost && nobody;
  const line = asLine ? words : ghost ? (row.kind === "design" ? "Off · no mockups" : "Off · final read") : skipped ? (node.stacked ? "Skipped" : "No agent · skipped") : lineOf(row.kind, node.role);
  const size = node.stacked ? 28 : ghost ? 26 : 32;
  const tone = live?.chips ? "run" : live?.state?.tone;
  const liveLine = live?.chips ? (
    <span className="flex flex-wrap gap-1">{live.chips.map((n) => <span key={n} className="rounded-full bg-accent px-1.5 font-mono text-[10.5px] font-medium text-ink-950">#{n}</span>)}</span>
  ) : live?.state && <StateLine role={node.role} state={live.state} short={node.stacked} />;
  const look = cx(
    "absolute flex items-center rounded-xl border-[1.5px] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent",
    // A stacked node keeps its padding small: at 320 "Reviews the screens" needs all but 2px of it.
    node.stacked ? "flex-col justify-center gap-0.5 px-0.5 py-1.5 text-center" : "gap-[9px] px-2.5 text-left",
    ghost ? "border-dashed bg-ink-900" : "bg-ink-800",
    picked ? "border-accent ring-4 ring-accent/15" : mark ? mark.border : tone ? TONE[tone] : "border-line-strong",
    live?.lit && "ring-4 ring-accent/15",
    (ghost || nobody || node.mark === "removed" || tone === "skip") && "opacity-55",
  );
  const body = (
    <>
      {role.agent ? <Sticker avatar={role.agent.avatar} size={size} /> : <span className="shrink-0 rounded-full border border-dashed border-fg-3/60" style={{ width: size, height: size }} />}
      <span className={cx("min-w-0", node.stacked ? "w-full" : "flex-1")}>
        <b className={cx("block font-medium leading-tight text-fg", node.stacked ? "text-[12.5px]" : "text-[13.5px]", node.bare ? "line-clamp-2 [overflow-wrap:break-word]" : "truncate", node.mark === "removed" && "line-through decoration-fg-3")}>{role.label}</b>
        {liveLine && !skipped ? <span className={cx("block truncate leading-snug", node.stacked ? "text-[10.5px]" : "text-[11.5px]")}>{liveLine}</span>
        : (asLine || skipped || !node.bare) && line && <span className={cx("block leading-snug", asLine ? "line-clamp-2 font-mono text-fg-2" : "truncate text-fg-3", node.stacked ? "text-[10.5px]" : "text-[11.5px]")}>{line}</span>}
      </span>
      {ghost && switches && <span aria-hidden className="relative h-[18px] w-[30px] shrink-0 rounded-full bg-ink-600 after:absolute after:left-0.5 after:top-0.5 after:size-3.5 after:rounded-full after:bg-fg-2 after:content-['']" />}
      {mark && <span className={cx("absolute right-2 top-0 -translate-y-1/2 rounded-full border bg-ink-950 px-1.5 font-mono text-[10px] leading-4", mark.text)}>{mark.word}</span>}
    </>
  );
  const now = live?.chips ? `on ${live.chips.map((n) => `#${n}`).join(", ")}` : live?.state && eventWords(node.role, live.state.what).toLowerCase();
  const label = [role.label, ghost ? "off" : nobody ? "no one on the team, skipped" : role.agent?.name, asLine && words, mark?.word.toLowerCase(), now].filter(Boolean).join(", ");
  const at = node.tag && { left: node.tag.x - origin.x, top: node.tag.y - node.tag.h / 2 - origin.y };
  const TAG = "absolute -translate-x-1/2 whitespace-nowrap rounded-full border bg-ink-900 px-[7px] font-mono text-[10.5px] leading-4";
  const tag = at && (
    onPick && row.kind === "check" ? (
      <button type="button" aria-label={`${role.label} checks ${words}. Change.`} title={words} onClick={() => onPick(true)} className={cx(TAG, "hit-44 border-line-strong text-fg focus-visible:outline-2 focus-visible:outline-accent")} style={at}>
        {words}
      </button>
    ) : (
      <span title={words} className={cx(TAG, node.mark === "changed" ? "border-warn/45 text-fg" : "border-line-strong text-fg-2")} style={at}>{words}</span>
    )
  );
  return (
    <>
      {tag}
      {onPick ? (
        <button type="button" data-pick={pickKey({ kind: row.kind, n: row.n, role: node.role })} aria-haspopup="dialog" aria-expanded={picked} aria-label={label} onClick={() => onPick()} className={cx(look, "scroll-mt-24 transition-colors hover:bg-ink-700")} style={place(node, origin)}>
          {body}
        </button>
      ) : (
        <div role="group" aria-label={label} data-lit={live?.lit || undefined} className={look} style={place(node, origin)}>{body}</div>
      )}
    </>
  );
}

/** What a node says in Live: the tickets its agent is on now (every ticket), or what it did on the picked one. `lit`:
 *  the thread's picked line is its. */
type NodeLive = { chips?: number[]; state?: NodeState; lit?: boolean };
const TONE: Record<Tone, string> = { run: "border-accent", ok: "border-good", fail: "border-bad", skip: "border-line-strong" };

/** A node's live line: "Working · 2m 14s" with its clock, "Passed · 4m", "Asked for changes"; on a narrow node, shorter. */
function StateLine({ role, state, short }: { role: string; state: NodeState; short: boolean }) {
  if (state.tone === "run") {
    return <span className="text-accent">{!short && "Working · "}<RunTimer startedAt={state.since} /></span>;
  }
  if (state.tone === "skip") return <span className="text-fg-3">Skipped</span>;
  const words = short ? (state.tone === "fail" ? "Changes" : role === "dev" ? "Built" : "Passed") : eventWords(role, state.what);
  // A changes verdict's words fill the line: no time after them.
  const t = !short && state.tone !== "fail" && tookText(state.took);
  return <span className={state.tone === "fail" ? "text-bad" : "text-good"}>{words}{t && ` · ${t}`}</span>;
}

/** Scrolls `el` to the top of its nearest scroll box, and nothing else: `scrollIntoView` also scrolls the boxes around
 *  it, even an `overflow-hidden` one, which shifted the whole Agents page (#1198). */
function toTop(el: HTMLElement) {
  let box = el.parentElement;
  while (box && !/auto|scroll/.test(window.getComputedStyle(box).overflowY)) box = box.parentElement;
  const to = box ?? document.scrollingElement;
  if (to) to.scrollTop += el.getBoundingClientRect().top - (box?.getBoundingClientRect().top ?? 0);
}

/** A node's or a frame's panel: what the step does and its edits, by what was tapped. Beside the canvas at xl, in the
 *  sheet below. */
function Panel({ steps, picked, role, projects, focusChecks, save, onMove, onClose }: {
  steps: FlowStep[];
  picked: Picked;
  role: (r: string) => FlowRole;
  /** Whose repo labels Checks offers: the project's, or every project of a group. */
  projects: string[];
  focusChecks: boolean;
  save: (next: FlowStep[]) => void;
  onMove: (n: number) => void;
  onClose: (to?: string) => void;
}) {
  const i = stepOf(steps, picked);
  const s: FlowStep | undefined = steps[i];
  const r = picked.role ? role(picked.role) : null;
  const heading = useRef<HTMLHeadingElement>(null);
  const checksBox = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLElement>(null);
  const key = pickKey(picked);
  const xl = useMedia(XL);
  useEffect(() => {
    (focusChecks ? checksBox.current?.querySelector<HTMLElement>("input:checked") : heading.current)?.focus({ preventScroll: true });
    // In the sheet, the tapped node shows above it.
    const node = document.querySelector<HTMLElement>(`[data-pick="${key}"]`);
    if (!xl && node) toTop(node);
  }, [key, focusChecks, xl]);
  // Esc closes the side panel; the sheet's dialog has its own.
  useEffect(() => {
    const el = box.current;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    el?.addEventListener("keydown", esc);
    return () => el?.removeEventListener("keydown", esc);
  }, [onClose]);

  const checks = steps.filter((x) => x.kind === "check").length;
  const others = s?.roles.filter((x) => x.role !== picked.role).map((x) => role(x.role).label) ?? [];
  const sub =
    picked.kind === "check" ? (r ? `Check step${others.length ? `, with ${listed(others)}` : ""}` : `Check step ${picked.n + 1} of ${checks}`)
    : { design: "Design step", build: "Build step", final_review: "Final review step" }[picked.kind];
  const title = r?.label ?? (s && s.roles.length > 1 ? "Check · all at once" : "Check");
  const here = s?.roles.find((x) => x.role === picked.role);

  const row = (label: string, body: ReactNode) => (
    <div className="mt-4">
      <div className="eyebrow mb-[5px]">{label}</div>
      <div className="text-[13.5px] text-fg-2">{body}</div>
    </div>
  );
  // The Designer's panel says where it works in this flow, the tapped node's job lit.
  const jobs = r?.role === "designer" ? designerJobs(steps) : [];
  const does = (text?: string) =>
    jobs.length ? row("In this flow", (
      <ul className="space-y-1.5">
        {jobs.map((j) => {
          const lit = j.kind === picked.kind;
          return (
            <li key={j.kind} className="flex items-baseline gap-2">
              <span aria-hidden className={cx("size-[7px] shrink-0 rounded-full", lit ? "bg-accent" : "border border-fg-3")} />
              <span>{j.text} <span className={lit ? "text-fg" : undefined}>{j.does}</span></span>
            </li>
          );
        })}
      </ul>
    )) : text && row("Does", text);
  const fails = row("If it doesn't pass", <span className="flex items-baseline gap-2"><span className="size-[7px] shrink-0 rounded-full bg-bad" />{FAILS}</span>);
  // Focus goes to the step's caption, or to "+ Add a check step" when the whole step went.
  const remove = (text: string, next: FlowStep[], to: string) => (
    <button type="button" className="mt-[18px] w-full border-t border-line pt-3 text-left text-[13px] text-bad hover:underline" onClick={() => (save(next), onClose(to))}>{text}</button>
  );
  const toggle = (label: string, on: boolean, text: string, next: FlowStep[]) => (
    <span className="flex items-center gap-2.5">
      <button type="button" role="switch" aria-checked={on} aria-label={label} onClick={() => save(next)} className={cx("hit-44 flex h-5 w-9 shrink-0 items-center rounded-full p-0.5 transition-colors", on ? "bg-accent" : "bg-ink-700")}>
        <span className={cx("size-4 rounded-full bg-ink-950 transition-transform", on && "translate-x-4")} />
      </button>
      {text}
    </span>
  );

  return (
    <section ref={box} aria-label={title} className="motion-safe:animate-rise">
      <div className="flex items-center gap-3">
        {r && (r.agent ? <Sticker avatar={r.agent.avatar} size={40} /> : <span className="size-10 shrink-0 rounded-full border border-dashed border-fg-3/60" />)}
        <div className="min-w-0">
          <h2 ref={heading} tabIndex={-1} className="truncate text-[16px] font-medium leading-tight outline-none">{title}</h2>
          <div className="text-[12.5px] text-fg-3">{sub}</div>
        </div>
        <button type="button" aria-label="Close" onClick={() => onClose()} className="hit-44 -mr-1 ml-auto self-start rounded-full p-1 text-fg-3 hover:text-fg"><X className="size-4" /></button>
      </div>

      {picked.kind === "build" && (
        <>
          {row("Does", DOES.dev)}
          {row("When a check fails", "The ticket comes back here. The Dev fixes it and every check runs again.")}
          <p className="mt-4 text-[12px] text-fg-3">Always in the flow.</p>
        </>
      )}

      {picked.kind === "design" && (
        <>
          {does("Draws the mockups before anything is built.")}
          {row("Design step", toggle("Design step", !!s?.on, "Draw the mockups for UI tickets before the Dev builds them.", setDesign(steps, !s?.on)))}
        </>
      )}

      {picked.kind === "final_review" && (
        <>
          {row("Does", DOES.code_reviewer)}
          {s && fails}
          {row("Final review", toggle("Final review", !!s, "Read every change once every check has passed.", s ? removeStep(steps, i) : addFinalReview(steps)))}
        </>
      )}

      {picked.kind === "check" && s && r && (
        <>
          {does(DOES[r.role])}
          <div ref={checksBox}>
            <Checks projects={projects} role={r} label={here?.label} onPick={(l) => save(setLabel(steps, i, r.role, l))} />
          </div>
          {fails}
          {remove("Remove from Check", removeRole(steps, i, r.role), `[data-pick="${pickKey({ kind: "check", n: picked.n, role: null })}"]`)}
        </>
      )}

      {picked.kind === "check" && s && !r && (
        <>
          {row("Agents", (
            <span className="flex flex-wrap items-center gap-2">
              {s.roles.map((x) => <RoleChip key={x.role} role={role(x.role)} label={x.label} />)}
              <RoleMenuButton roles={missingRoles(s).map(role)} onPick={(x) => save(addRole(steps, i, x))} label="+ Add a check" className="hit-44 rounded-full border border-dashed border-line-strong px-2.5 py-0.5 text-[12.5px] text-fg-2 hover:text-fg" />
            </span>
          ))}
          {checks > 1 && (
            <div className="mt-4 flex flex-wrap gap-2">
              {([["Move earlier", -1], ["Move later", 1]] as const).map(([text, by]) => (
                <button key={text} type="button" className="btn" disabled={by < 0 ? picked.n === 0 : picked.n === checks - 1} onClick={() => (save(moveStep(steps, i, i + by)), onMove(picked.n + by))}>{text}</button>
              ))}
            </div>
          )}
          {remove("Remove this step", removeStep(steps, i), "[data-add-step] button")}
        </>
      )}
    </section>
  );
}

/** Which tickets a role checks: every ticket, or only those with one of the repos' labels. One tap picks. */
function Checks({ projects, role, label, onPick }: { projects: string[]; role: FlowRole; label?: string; onPick: (l: string | null) => void }) {
  const [labels, setLabels] = useState<{ list: string[] } | { err: string } | null>(null);
  const key = projects.join("\n");
  useEffect(() => {
    Promise.all(key.split("\n").filter(Boolean).map((p) => api.projectLabels(p)))
      .then((vs) => setLabels({ list: [...new Set(vs.flatMap((v) => v.labels))] }))
      .catch((e) => setLabels({ err: errorText(e) }));
  }, [key]);
  const list = labels && "list" in labels ? (label && !labels.list.includes(label) ? [label, ...labels.list] : labels.list) : label ? [label] : [];
  const radio = (on: boolean, text: ReactNode, l: string | null) => (
    <label key={l ?? ""} className="flex cursor-pointer items-center gap-2 py-1 text-[13.5px] text-fg-2">
      <input type="radio" name={`checks-${role.role}`} checked={on} onChange={() => onPick(l)} className="peer sr-only" />
      <span aria-hidden className={cx("size-3.5 shrink-0 rounded-full peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-accent", on ? "border-4 border-accent" : "border-[1.5px] border-fg-3")} />
      {text}
    </label>
  );
  return (
    <div className="mt-4" role="radiogroup" aria-label={`${role.label} checks`}>
      <div className="eyebrow mb-[5px]">Checks</div>
      {radio(!label, "Every ticket", null)}
      <div className="pt-1 text-[13.5px] text-fg-2">Only tickets labelled</div>
      <div className="max-h-60 overflow-y-auto pl-1">
        {list.map((l) => radio(l === label, <span className="rounded-full border border-line-strong px-[7px] font-mono text-[11px] text-fg">{l}</span>, l))}
        {labels === null && <div className="my-1.5 h-5 w-32 skeleton rounded-lg" />}
        {labels && "err" in labels && <p className="py-1.5 text-[12px] text-bad [overflow-wrap:anywhere]">Couldn't read the repo's labels: {labels.err}</p>}
      </div>
    </div>
  );
}

/** A Lead's proposal waiting for this project or group, above its marked graph: what approving reaches, its reason,
 *  Approve or Reject (as in Needs you). */
function ProposalBanner({ item, onDone }: { item: NeedsYouItem; onDone: () => void }) {
  const p = item.loftflow!;
  const act = useAction();
  const [doing, setDoing] = useState<keyof typeof DONE | null>(null);
  const send = (d: keyof typeof DONE) => {
    setDoing(d);
    act.run(async () => {
      await api.decideLoftflow(p.id, d);
      toast(DONE[d]);
      onDone();
    });
  };
  const button = (d: keyof typeof DONE, label: string, primary: boolean) => (
    <button type="button" className={cx(primary ? "btn-primary" : "btn", act.busy && doing === d && "animate-breathe disabled:opacity-100")} disabled={act.busy} aria-busy={act.busy && doing === d} onClick={() => send(d)}>
      {label}
    </button>
  );
  return (
    <div className="space-y-3 rounded-2xl border border-info/40 bg-ink-850 p-4" data-loftflow-proposal>
      <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
        {p.lead_avatar && <Sticker avatar={p.lead_avatar} lead size={24} />}
        <span className="text-[14px] text-fg">{item.agent?.name ?? "Lead"}</span>
        <span className="chip border-warn/40 text-warn">{proposalChip(p)}</span>
      </div>
      <div className="space-y-1">
        <h3 className="text-[15px] font-medium [overflow-wrap:anywhere]">{item.title}</h3>
        {proposalReach(p) && <p className="text-[13px] text-fg-3" data-loftflow-reach>{proposalReach(p)}</p>}
      </div>
      {(item.text || item.reason) && <blockquote className="border-l-2 border-line-strong pl-3 text-[13.5px] text-fg-2 [overflow-wrap:anywhere]">{item.text || item.reason}</blockquote>}
      {p.stale && <p className="text-[13px] text-warn">You changed the LoftFlow after the Lead proposed this. Approving replaces your change with the Proposed flow.</p>}
      <div className="flex flex-wrap items-center gap-2">
        {button("approve", "Approve", true)}
        {button("reject", "Reject", false)}
      </div>
      <ErrorLine error={act.error} />
    </div>
  );
}

/** A role, read-only: its agent's sticker, its name and its label. */
export function RoleChip({ role, label }: { role: FlowRole; label?: string }) {
  return (
    <span className="inline-flex max-w-full min-w-0 items-center gap-1.5 whitespace-nowrap rounded-full border border-line-strong bg-ink-850 py-0.5 pl-1 pr-3 text-[13px]" title={role.agent?.name}>
      {role.agent ? <Sticker avatar={role.agent.avatar} size={20} /> : <span className="size-5 shrink-0 rounded-full border border-dashed border-fg-3/60" />}
      <span className="shrink-0 text-[13px] text-fg">{role.label}</span>
      {label && <span className="chip block min-w-0 truncate py-0 text-[10.5px]" title={label}>{label}</span>}
    </span>
  );
}

/** A button that opens the menu of roles to add: each with its agent, or dimmed when the team has no one in it. */
function RoleMenuButton({ roles, onPick, label, className }: { roles: FlowRole[]; onPick: (role: string) => void; label: ReactNode; className: string }) {
  const [open, setOpen] = useState(false);
  if (roles.length === 0) return null;
  return (
    <Popover open={open} onClose={() => setOpen(false)} menu={
      <div role="menu" aria-label="Add a role" className="p-1">
        {roles.map((r) => (
          <button key={r.role} type="button" role="menuitem" onClick={() => (setOpen(false), onPick(r.role))} className="flex w-full items-center gap-3 rounded-lg px-2.5 py-2 text-left hover:bg-white/5 focus-visible:bg-white/5 focus-visible:outline-none">
            {r.agent ? <Sticker avatar={r.agent.avatar} size={28} /> : <span className="size-7 shrink-0 rounded-full border border-dashed border-fg-3/60" />}
            <span className={cx("min-w-0", !r.agent && "opacity-60")}>
              <span className="block text-[13.5px] text-fg">{r.label}</span>
              <span className="block text-[11.5px] text-fg-3">{r.agent ? r.agent.name : "No one on the team: the step skips it"}</span>
            </span>
          </button>
        ))}
      </div>
    }>
      <button type="button" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)} className={className}>
        {label}
      </button>
    </Popover>
  );
}

/** A menu under its button, closed by a click outside or Escape. */
function Popover({ open, onClose, menu, children }: { open: boolean; onClose: () => void; menu: ReactNode; children: ReactNode }) {
  const box = useRef<HTMLSpanElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  // Opened near a phone's right edge, the menu moves left to stay on screen.
  const [shift, setShift] = useState(0);
  useLayoutEffect(() => {
    if (!open || !pop.current || !box.current) return setShift(0);
    setShift(menuShift(box.current.getBoundingClientRect().left, pop.current.offsetWidth, document.documentElement.clientWidth));
  }, [open]);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => !box.current?.contains(e.target as Node) && onClose();
    const esc = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
    };
  }, [open, onClose]);
  return (
    <span ref={box} className="relative inline-flex">
      {children}
      {open && (
        <div ref={pop} style={{ left: shift }} className="absolute top-full z-30 mt-1.5 w-72 max-w-[calc(100vw-2rem)] rounded-xl border border-line-strong bg-ink-800 shadow-xl">
          {menu}
        </div>
      )}
    </span>
  );
}

/** Under a group's graph: the projects that follow its flow, each a link to its settings, and those with their own. */
function Followers({ follows, own }: { follows: string[]; own: string[] }) {
  const links = (ps: string[]) => ps.map((p, i) => (
    <span key={p}>{i > 0 && ", "}<Link to={projectSettingsHref(p, "team")} className="text-fg hover:underline">{p}</Link></span>
  ));
  return (
    <p data-followers className="text-[13px] text-fg-2 [overflow-wrap:anywhere]">
      {follows.length ? <><span className="font-medium text-fg">{follows.length} project{follows.length === 1 ? " follows" : "s follow"} it:</span> {links(follows)}.</> : "No project follows it yet."}
      {own.length > 0 && <> {links(own)} {own.length === 1 ? "has its" : "have their"} own flow.</>}
    </p>
  );
}

/** What a template or Copy from a project puts in the draft, and how it asks over unsaved hand edits. */
type Fill = { title: string; label: string; steps: FlowStep[]; words: string };

/** Copy from a project, after a group's templates (#1188): a menu of its projects with their own flow. */
function CopyFrom({ projects, onPick }: { projects: string[]; onPick: (project: string) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <div data-copy-from className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
      <Popover open={open} onClose={() => setOpen(false)} menu={
        <div role="menu" aria-label="Copy from a project" className="p-1">
          {projects.map((p) => (
            <button key={p} type="button" role="menuitem" onClick={() => (setOpen(false), onPick(p))} className="flex w-full rounded-lg px-2.5 py-2 text-left text-[13.5px] text-fg hover:bg-white/5 focus-visible:bg-white/5 focus-visible:outline-none [overflow-wrap:anywhere]">
              {p}
            </button>
          ))}
        </div>
      }>
        <button type="button" className="btn" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
          Copy from a project
          <ChevronDown aria-hidden className={cx("size-3.5 transition-transform", open && "rotate-180")} />
        </button>
      </Popover>
      <span className="text-[12.5px] text-fg-3">Start from a project's own flow.</span>
    </div>
  );
}

/** Asks before a project's own flow goes: it follows its group's again (#1188). */
function FollowAgain({ teams, groups, project, onUse, onClose }: { teams: string; groups: string[]; project: string; onUse: () => Promise<unknown>; onClose: () => void }) {
  const act = useAction();
  return (
    <ConfirmDialog
      title={`Use ${teams} flow on ${project}?`}
      // In two groups, each one's Deliveries run that group's flow: say which.
      body={groups.length > 1 ? `Its own flow is removed. Each team's Deliveries run its own team's flow: ${groups.slice(0, -1).map((g) => `${g}'s`).join(", ")} or ${groups[groups.length - 1]}'s.` : "Its own flow is removed."}
      confirmLabel={`Use ${teams} flow`}
      pendingLabel="Saving…"
      pending={act.busy}
      error={act.error}
      onConfirm={() => act.run(onUse)}
      onClose={onClose}
    />
  );
}

/** A group's first Save when some of its projects have their own flow (#1188): each keeps it unless ticked. */
function FirstSave({ group, follows, own, saving, onSave, onClose }: { group: string; follows: number; own: string[]; saving: boolean; onSave: (follow: string[]) => void; onClose: () => void }) {
  const [ticked, setTicked] = useState<string[]>([]);
  const n = follows + ticked.length;
  const one = own.length === 1;
  return (
    <Dialog title={`Save ${group}'s flow?`} onClose={onClose} size="sm" className="space-y-4 p-5">
      <h3 className="text-[15px] font-medium [overflow-wrap:anywhere]">Save {group}'s flow?</h3>
      <p className="text-[13px] text-fg-2 [overflow-wrap:anywhere]">
        {follows} project{follows === 1 ? " starts" : "s start"} following it. {own.map((p, i) => <span key={p}>{i > 0 && (i === own.length - 1 ? " and " : ", ")}<span className="font-medium text-fg">{p}</span></span>)} {one ? "has its" : "have their"} own flow. Make {one ? "it" : "them"} follow {group}'s too?
      </p>
      <ul className="space-y-2">
        {own.map((p) => {
          const on = ticked.includes(p);
          return (
            <li key={p}>
              <label className="flex cursor-pointer items-center gap-2.5 rounded-xl border border-line bg-ink-900 px-3 py-2 text-[13.5px] max-md:min-h-11">
                <input type="checkbox" checked={on} onChange={() => setTicked((t) => (on ? t.filter((x) => x !== p) : [...t, p]))} className="accent-[var(--color-accent)]" />
                <span className="min-w-0 [overflow-wrap:anywhere]">{p}</span>
                <span className="ml-auto shrink-0 text-[12px] text-fg-3">{on ? "its own flow is removed" : "keeps its own flow"}</span>
              </label>
            </li>
          );
        })}
      </ul>
      <div className="flex flex-wrap justify-end gap-2">
        <button type="button" className="btn-ghost" onClick={onClose}>Cancel</button>
        <ActionButton pending={saving} pendingLabel="Saving…" onClick={() => onSave(ticked)}>Save for {n} project{n === 1 ? "" : "s"}</ActionButton>
      </div>
    </Dialog>
  );
}

/** Asks before a group's flow goes: its projects run the default again. */
function RemoveFlow({ group, count, onRemove, onClose }: { group: string; count: number; onRemove: () => Promise<unknown>; onClose: () => void }) {
  const act = useAction();
  const its = count ? `Its ${count} project${count === 1 ? " goes" : "s go"} back to Loft's default flow. ` : "";
  return (
    <ConfirmDialog
      title={`Remove ${group}'s flow?`}
      body={`${its}Projects with their own flow keep it.`}
      confirmLabel="Remove flow"
      pendingLabel="Removing…"
      danger
      pending={act.busy}
      error={act.error}
      onConfirm={() => act.run(onRemove)}
      onClose={onClose}
    />
  );
}

/** The change log: who changed the LoftFlow and when, newest first, the last 5 with Show all for the rest. */
function Changes({ view, name }: { view: LoftFlowView; name: (r: string) => string }) {
  const [all, setAll] = useState(false);
  // A group's flow starts from a template, and a project a group's flow reaches from that flow (#1188), not from a
  // project's Ticket reviewers.
  const first = view.group || view.group_flows?.length ? [] : [{ text: "Made from the Ticket reviewers setting", at: null }];
  const lines = [...view.log.map((e) => ({ text: changeLine(e, name), at: e.at as string | null })), ...first];
  if (!lines.length) return null;
  const shown = all ? lines : lines.slice(0, SHOWN_CHANGES);
  return (
    <div className="space-y-1">
      <div className="eyebrow pb-1">Changes</div>
      <ul className="divide-y divide-line border-t border-line">
        {shown.map((l, i) => (
          <li key={i} className="flex items-baseline gap-3 py-2 text-[13px] text-fg-2">
            <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">{l.text}</span>
            {l.at && <span className="shrink-0 font-mono text-[11px] text-fg-3" title={fmtDateTime(l.at)}>{relTime(l.at)}</span>}
          </li>
        ))}
      </ul>
      {!all && lines.length > SHOWN_CHANGES && (
        <button type="button" className="btn-ghost -ml-2.5" onClick={() => setAll(true)}>Show all</button>
      )}
    </div>
  );
}
