import { describe, expect, it } from "vitest";
import { docRepoLabel, originText, relativeTime } from "./docs";
import type { RepoDto } from "./types";

describe("docs", () => {
  const now = new Date("2026-11-12T12:00:00Z");

  it("tiempo relativo", () => {
    expect(relativeTime("2026-11-12T11:59:30Z", now)).toBe("hace un momento");
    expect(relativeTime("2026-11-12T12:00:30Z", now)).toBe("hace un momento");
    expect(relativeTime("2026-11-12T11:55:00Z", now)).toBe("hace 5 min");
    expect(relativeTime("2026-11-12T09:00:00Z", now)).toBe("hace 3 h");
    expect(relativeTime("2026-11-10T12:00:00Z", now)).toBe("hace 2 d");
    expect(relativeTime("2026-09-01T08:00:00Z", now)).toBe("2026-09-01");
  });

  it("texto de origen", () => {
    const fmt = () => "12/11 18:30";
    expect(originText("agent", "2026-11-12T17:30:00Z", fmt)).toBe("Creada por un agente · 12/11 18:30");
    expect(originText("manual", "2026-11-12T17:30:00Z", fmt)).toBeNull();
  });

  it("etiqueta del repo de un documento", () => {
    const repo = (id: string, position: number, archived = false): RepoDto => ({
      id, projectId: "p", name: id, path: `E:\\${id}`, position, archived, exists: true,
    });
    const two = [repo("back", 0), repo("front", 1), repo("old", 2, true)];
    expect(docRepoLabel(two, null)).toBeNull();
    expect(docRepoLabel(two, "front")).toBe("front");
    expect(docRepoLabel(two, "old")).toBe("old (archivado)");
    expect(docRepoLabel([repo("back", 0)], "back")).toBeNull();
  });
});
