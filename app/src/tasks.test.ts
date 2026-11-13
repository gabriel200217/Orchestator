import { describe, expect, it } from "vitest";
import { formatProgress, groupByMilestone, progressRatio, wouldCycle } from "./tasks";
import type { MilestoneView, ProjectTasks, TaskStatus, TaskView } from "./types";

function task(id: string, status: TaskStatus = "backlog", milestoneId: string | null = null, dependsOn: string[] = []): TaskView {
  return {
    id, projectId: "p", milestoneId, title: id, body: "", status, assignee: null,
    position: 0, createdAt: "", doneAt: null, dependsOn, blockedBy: [], repoId: null,
    origin: "manual", createdBySession: null, commentCount: 0,
  };
}
function milestone(id: string): MilestoneView {
  return { id, projectId: "p", title: id, due: null, createdAt: "", progress: { done: 0, counted: 0 }, overdue: false };
}

describe("formatProgress", () => {
  it("muestra guion sin tareas contadas", () => {
    expect(formatProgress({ done: 0, counted: 0 })).toBe("—");
    expect(progressRatio({ done: 0, counted: 0 })).toBe(0);
  });
  it("redondea hacia abajo", () => {
    expect(formatProgress({ done: 1, counted: 3 })).toBe("1/3 · 33 %");
    expect(formatProgress({ done: 12, counted: 20 })).toBe("12/20 · 60 %");
    expect(progressRatio({ done: 1, counted: 4 })).toBe(0.25);
  });
});

describe("wouldCycle", () => {
  const tasks = [task("a"), task("b", "backlog", null, ["a"]), task("c", "backlog", null, ["b"])];
  it("detecta la misma tarea y ciclos transitivos", () => {
    expect(wouldCycle(tasks, "a", "a")).toBe(true);
    expect(wouldCycle(tasks, "a", "c")).toBe(true);
    expect(wouldCycle(tasks, "a", "b")).toBe(true);
  });
  it("permite dependencias que no cierran un ciclo", () => {
    expect(wouldCycle(tasks, "c", "a")).toBe(false);
  });
});

describe("groupByMilestone", () => {
  const data: ProjectTasks = {
    milestones: [milestone("m1"), milestone("m2")],
    tasks: [task("x", "done", "m1"), task("y", "ready", "m1"), task("z", "wontfix", null), task("w", "backlog", null)],
    progress: { done: 1, counted: 3 },
  };
  it("respeta el orden de hitos y deja Sin hito al final", () => {
    const groups = groupByMilestone(data, false);
    expect(groups.map((g) => g.milestone?.id ?? null)).toEqual(["m1", "m2", null]);
    expect(groups[0].tasks.map((t) => t.id)).toEqual(["x", "y"]);
    expect(groups[1].tasks).toEqual([]);
    expect(groups[2].tasks.map((t) => t.id)).toEqual(["z", "w"]);
  });
  it("oculta las terminadas si se pide", () => {
    const groups = groupByMilestone(data, true);
    expect(groups[0].tasks.map((t) => t.id)).toEqual(["y"]);
    expect(groups[2].tasks.map((t) => t.id)).toEqual(["w"]);
  });
});
