// A project's LoftFlow (ADR 0009) and the editor's list operations on it. Each operation returns a new list of steps
// and keeps the fixed shape the backend checks: the Design step first, the Build, the check steps, the Code Review last.
import type { Avatar } from "./api";

export type StepKind = "design" | "build" | "check" | "final_review";
export type StepRole = { role: string; label?: string };
export type FlowStep = { kind: StepKind; roles: StepRole[]; on: boolean };
/** A role a step can have, as the user sees it, with the team's agent in it (null: a step skips it). */
export type FlowRole = { role: string; label: string; agent: { id: string; name: string; avatar: Avatar } | null };
/** `note`: an approved Lead's proposal's reason (`by` is "lead"). */
export type FlowLogEntry = { at: string; by: string; before: { steps: FlowStep[] } | null; after: { steps: FlowStep[] } | null; note?: string };
export type LoftFlowView = { project: string; flow: { steps: FlowStep[] }; default: boolean; log: FlowLogEntry[]; roles: FlowRole[] };

/** The roles a check step takes. */
export const CHECK_ROLES = ["qa", "security", "designer", "code_reviewer"];

const NAME: Record<StepKind, string> = { design: "Design", build: "Build", check: "Check", final_review: "Code Review" };

export const stepName = (s: FlowStep) => NAME[s.kind];

/** The first and last index check steps can take: right after the Build, up to before the Code Review. */
export function checkRange(steps: FlowStep[]): [number, number] {
  const first = steps.findIndex((s) => s.kind === "build") + 1;
  const end = steps[steps.length - 1]?.kind === "final_review" ? steps.length - 2 : steps.length - 1;
  return [first, end];
}

const at = (steps: FlowStep[], i: number, f: (s: FlowStep) => FlowStep) => steps.map((s, j) => (j === i ? f(s) : s));

export const setDesign = (steps: FlowStep[], on: boolean) => steps.map((s) => (s.kind === "design" ? { ...s, on } : s));

/** Moves the check step at `from` to `to`, kept among the check steps. */
export function moveStep(steps: FlowStep[], from: number, to: number): FlowStep[] {
  const [first, last] = checkRange(steps);
  if (steps[from]?.kind !== "check") return steps;
  to = Math.min(Math.max(to, first), last);
  const next = [...steps];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/** Removes a check step or the Code Review; the Design and the Build stay. */
export const removeStep = (steps: FlowStep[], i: number) => (steps[i] && ["check", "final_review"].includes(steps[i].kind) ? steps.filter((_, j) => j !== i) : steps);

/** A new check step after the others, starting with `role`, so a step is never empty. */
export function addCheckStep(steps: FlowStep[], role: string): FlowStep[] {
  const [, last] = checkRange(steps);
  const next = [...steps];
  next.splice(last + 1, 0, { kind: "check", roles: [{ role }], on: true });
  return next;
}

export const addFinalReview = (steps: FlowStep[]): FlowStep[] =>
  steps.some((s) => s.kind === "final_review") ? steps : [...steps, { kind: "final_review", roles: [{ role: "code_reviewer" }], on: true }];

export const addRole = (steps: FlowStep[], i: number, role: string) =>
  at(steps, i, (s) => (s.roles.some((r) => r.role === role) ? s : { ...s, roles: [...s.roles, { role }] }));

/** Removes `role` from the check step at `i`; its last role removes the step. */
export function removeRole(steps: FlowStep[], i: number, role: string): FlowStep[] {
  if (steps[i]?.kind !== "check") return steps;
  const roles = steps[i].roles.filter((r) => r.role !== role);
  return roles.length ? at(steps, i, (s) => ({ ...s, roles })) : removeStep(steps, i);
}

/** Limits `role` in the step at `i` to tickets labelled `label`; none runs it on every ticket. */
export const setLabel = (steps: FlowStep[], i: number, role: string, label: string | null) =>
  at(steps, i, (s) => ({ ...s, roles: s.roles.map((r) => (r.role !== role ? r : label ? { role, label } : { role })) }));

/** The roles a step can still take: the check roles not in it yet. */
export const missingRoles = (step: FlowStep | null) => CHECK_ROLES.filter((r) => !step?.roles.some((x) => x.role === r));

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** What one change did, as "added Designer to Check": the editor saves one change at a time. */
export function describeChange(before: FlowStep[], after: FlowStep[], roleName: (role: string) => string = (r) => r): string {
  const list = (s: FlowStep) => s.roles.map((r) => roleName(r.role)).join(", ");
  const design = (f: FlowStep[]) => f.find((s) => s.kind === "design")?.on ?? false;
  if (design(before) !== design(after)) return `turned the Design step ${design(after) ? "on" : "off"}`;
  const review = (f: FlowStep[]) => f.some((s) => s.kind === "final_review");
  if (review(before) !== review(after)) return review(after) ? "added the Code Review" : "removed the Code Review";
  const b = before.filter((s) => s.kind === "check");
  const a = after.filter((s) => s.kind === "check");
  const differs = (i: number) => !same(b[i], a[i]);
  if (a.length === b.length + 1) {
    const i = a.findIndex((_, j) => differs(j));
    return `added a check step with ${list(a[i])}`;
  }
  if (a.length === b.length - 1) {
    const i = b.findIndex((_, j) => differs(j));
    return `removed the check step with ${list(b[i])}`;
  }
  if (a.length === b.length) {
    const sorted = (f: FlowStep[]) => f.map((s) => JSON.stringify(s)).sort();
    if (same(sorted(a), sorted(b)) && !same(a, b)) return "reordered the check steps";
    const i = a.findIndex((_, j) => differs(j));
    if (i >= 0) {
      const added = a[i].roles.filter((r) => !b[i].roles.some((x) => x.role === r.role));
      const removed = b[i].roles.filter((r) => !a[i].roles.some((x) => x.role === r.role));
      if (added.length === 1 && !removed.length) return `added ${roleName(added[0].role)} to Check`;
      if (removed.length === 1 && !added.length) return `removed ${roleName(removed[0].role)} from Check`;
      const relabelled = a[i].roles.find((r) => b[i].roles.some((x) => x.role === r.role && x.label !== r.label));
      if (relabelled && !added.length && !removed.length) {
        return relabelled.label ? `put ${roleName(relabelled.role)} in Check only on ${relabelled.label} tickets` : `put ${roleName(relabelled.role)} in Check on every ticket`;
      }
    }
  }
  return "changed the LoftFlow";
}

/** A line of the change log: who did what. */
export function changeLine(e: FlowLogEntry, roleName?: (role: string) => string): string {
  if (e.by === "lead") return `Lead's proposal, approved by you: "${e.note ?? ""}"`;
  const who = e.by === "user" ? "You" : e.by;
  return `${who} ${describeChange(e.before?.steps ?? [], e.after?.steps ?? [], roleName)}`;
}

/** A Lead's proposed LoftFlow, as its Needs you item carries it: the flow now, the proposed one, and whether the user
 *  changed the flow after the Lead proposed. */
export type FlowProposal = { id: number; project: string; now: { steps: FlowStep[] }; proposed: { steps: FlowStep[] }; stale: boolean; roles: FlowRole[]; lead_avatar: Avatar | null };

/** The steps a read-only list shows: those that run (the Design step only when it's on). */
export const runningSteps = (steps: FlowStep[]) => steps.filter((s) => s.on);
