import type { MilestoneView, Progress, ProjectTasks, TaskStatus, TaskView } from "./types";

export const STATUSES: TaskStatus[] = ["backlog", "needs_info", "ready", "in_progress", "review", "done", "wontfix"];

export const STATUS_LABEL: Record<TaskStatus, string> = {
  backlog: "Backlog",
  needs_info: "Falta info",
  ready: "Lista",
  in_progress: "En curso",
  review: "En revisión",
  done: "Hecha",
  wontfix: "Descartada",
};

export function isClosed(status: TaskStatus): boolean {
  return status === "done" || status === "wontfix";
}

/** "12/20 · 60 %", o "—" si no hay tareas contadas (total − descartadas). */
export function formatProgress(p: Progress): string {
  if (p.counted === 0) return "—";
  return `${p.done}/${p.counted} · ${Math.floor((p.done * 100) / p.counted)} %`;
}

export function progressRatio(p: Progress): number {
  return p.counted === 0 ? 0 : p.done / p.counted;
}

/** ¿"taskId depende de candidate" cerraría un ciclo? (Misma regla que el backend.) */
export function wouldCycle(tasks: TaskView[], taskId: string, candidate: string): boolean {
  const deps = new Map(tasks.map((t) => [t.id, t.dependsOn]));
  const stack = [candidate];
  const seen = new Set<string>();
  while (stack.length > 0) {
    const cur = stack.pop()!;
    if (cur === taskId) return true;
    if (seen.has(cur)) continue;
    seen.add(cur);
    stack.push(...(deps.get(cur) ?? []));
  }
  return false;
}

export interface TaskGroup {
  milestone: MilestoneView | null;
  tasks: TaskView[];
}

/** Un grupo por hito (en el orden del backend) y "Sin hito" al final, siempre presente. */
export function groupByMilestone(data: ProjectTasks, hideClosed: boolean): TaskGroup[] {
  const visible = data.tasks.filter((t) => !hideClosed || !isClosed(t.status));
  const groups: TaskGroup[] = data.milestones.map((m) => ({
    milestone: m,
    tasks: visible.filter((t) => t.milestoneId === m.id),
  }));
  groups.push({ milestone: null, tasks: visible.filter((t) => t.milestoneId === null) });
  return groups;
}
