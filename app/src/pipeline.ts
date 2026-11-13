import type { RoleView, Step, StepStatus, StepView } from "./types";

export const STEP_LABEL: Record<StepStatus, string> = {
  pending: "Pendiente",
  in_progress: "En curso",
  review: "Por revisar",
  done: "Hecho",
  skipped: "Saltado",
};

export type StepAction = "launch" | "relaunch" | "done" | "skip" | "unskip" | "edit";

const ACTIONS: Record<StepStatus, StepAction[]> = {
  pending: ["launch", "skip", "edit"],
  in_progress: [],
  review: ["done", "relaunch", "edit"],
  done: ["edit"],
  skipped: ["unskip"],
};

export function stepActions(status: StepStatus): StepAction[] {
  return ACTIONS[status];
}

/** Texto del 🔒 o null si el paso no está bloqueado. */
export function blockedTitle(step: StepView, steps: StepView[]): string | null {
  if (step.blockedBy.length === 0) return null;
  const titles = step.blockedBy.map((id) => steps.find((s) => s.id === id)?.title ?? id);
  return `Bloqueado por: ${titles.join(", ")}`;
}

/** Chip del rol de un paso: título y si el proyecto editó sus instrucciones; null sin rol. */
export function roleChip(step: Step, roles: RoleView[]): { title: string; customized: boolean } | null {
  if (step.role === null) return null;
  const role = roles.find((r) => r.key === step.role);
  return role ? { title: role.title, customized: role.customized } : { title: step.role, customized: false };
}
