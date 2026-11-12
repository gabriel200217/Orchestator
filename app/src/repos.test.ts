import { describe, expect, it } from "vitest";
import { activeRepos, activeRepoFilter, archiveImpactText, defaultRepo, multiRepo, repoName, stepTabTitle, tabTitle } from "./repos";
import type { RepoDto } from "./types";

const repo = (id: string, position: number, archived = false): RepoDto => ({
  id,
  projectId: "p",
  name: id,
  path: `E:\\${id}`,
  position,
  archived,
  exists: true,
});

describe("repos", () => {
  const list = [repo("front", 1), repo("old", 0, true), repo("back", 0)];

  it("activos por posición", () => {
    expect(activeRepos(list).map((r) => r.id)).toEqual(["back", "front"]);
    expect(defaultRepo(list)?.id).toBe("back");
    expect(multiRepo(list)).toBe(true);
    expect(multiRepo([repo("a", 0)])).toBe(false);
    expect(multiRepo([repo("a", 0), repo("b", 1, true)])).toBe(false);
    expect(defaultRepo([])).toBeUndefined();
  });

  it("no reordena la lista original", () => {
    const copy = [...list];
    activeRepos(list);
    expect(list).toEqual(copy);
  });

  it("nombre del repo", () => {
    expect(repoName(list, null)).toBe("Todo el proyecto");
    expect(repoName(list, "old")).toBe("old");
    expect(repoName(list, "zzz")).toBe("—");
  });

  it("título de pestaña", () => {
    expect(tabTitle("BE", [repo("a", 0)], null, "Shell")).toBe("BE · Shell");
    expect(tabTitle("BE", [repo("a", 0)], "a", "Shell")).toBe("BE · Shell");
    expect(tabTitle("BE", list, "front", "Shell")).toBe("BE · front · Shell");
    expect(tabTitle("BE", list, null, "Shell")).toBe("BE · back · Shell");
  });

  it("título de pestaña de un paso", () => {
    expect(stepTabTitle("BE", [repo("a", 0)], "a", "Spec")).toBe("BE · Spec");
    expect(stepTabTitle("BE", list, null, "Spec")).toBe("BE · Spec");
    expect(stepTabTitle("BE", list, "front", "Spec")).toBe("BE · front · Spec");
  });

  it("filtro de repo activo", () => {
    expect(activeRepoFilter(list, null)).toBeNull();
    expect(activeRepoFilter(list, "front")).toBe("front");
    // Archivado o desconocido: vuelve a todos.
    expect(activeRepoFilter(list, "old")).toBeNull();
    expect(activeRepoFilter(list, "zzz")).toBeNull();
    // Con un solo repo activo no hay selector: tampoco filtro.
    expect(activeRepoFilter([repo("a", 0), repo("b", 1, true)], "a")).toBeNull();
  });

  it("aviso al archivar", () => {
    expect(archiveImpactText({ openTasks: 0, openSteps: 0, liveSessions: 0 })).toBe("");
    expect(archiveImpactText({ openTasks: 1, openSteps: 0, liveSessions: 0 })).toBe("1 tarea pasará a Sin repo.");
    expect(archiveImpactText({ openTasks: 3, openSteps: 1, liveSessions: 0 })).toBe("3 tareas y 1 paso pasarán a Sin repo.");
    expect(archiveImpactText({ openTasks: 0, openSteps: 2, liveSessions: 0 })).toBe("2 pasos pasarán a Sin repo.");
  });
});
