import { describe, expect, it } from "vitest";
import type { TerminalTab } from "./components/TerminalPane";
import { activeFor, archivePrompt, liveCounts, liveTitle, visibleTabs, withoutProject } from "./terminals";

function tab(key: string, projectId: string, exited = false): TerminalTab {
  return {
    key,
    projectId,
    agentId: "claude-code",
    title: `${projectId} · ${key}`,
    exited,
    supportsResume: true,
    sessionId: null,
    resumeFrom: null,
  };
}

const tabs = [tab("a1", "A"), tab("b1", "B"), tab("a2", "A", true), tab("a3", "A")];

describe("visibleTabs", () => {
  it("devuelve solo las del proyecto, en orden de apertura", () => {
    expect(visibleTabs(tabs, "A").map((t) => t.key)).toEqual(["a1", "a2", "a3"]);
  });
  it("en el Dashboard (null) no hay ninguna", () => {
    expect(visibleTabs(tabs, null)).toEqual([]);
  });
});

describe("liveCounts", () => {
  it("cuenta solo las vivas y omite los proyectos sin vivas", () => {
    const all = [...tabs, tab("c1", "C", true)];
    expect(liveCounts(all)).toEqual({ A: 2, B: 1 });
  });
});

describe("activeFor", () => {
  it("usa la pestaña recordada si sigue en el proyecto", () => {
    expect(activeFor(tabs, { A: "a1" }, "A")).toBe("a1");
  });
  it("sin recordada, toma la última del proyecto", () => {
    expect(activeFor(tabs, {}, "A")).toBe("a3");
  });
  it("si la recordada ya no existe, toma la última del proyecto", () => {
    expect(activeFor(tabs, { A: "cerrada" }, "A")).toBe("a3");
  });
  it("ignora una recordada que es de otro proyecto", () => {
    expect(activeFor(tabs, { A: "b1" }, "A")).toBe("a3");
  });
  it("proyecto sin pestañas o Dashboard → null", () => {
    expect(activeFor(tabs, {}, "Z")).toBeNull();
    expect(activeFor(tabs, { A: "a1" }, null)).toBeNull();
  });
});

describe("withoutProject", () => {
  it("quita solo las del proyecto indicado", () => {
    expect(withoutProject(tabs, "A").map((t) => t.key)).toEqual(["b1"]);
  });
});

describe("textos", () => {
  it("liveTitle en singular y plural", () => {
    expect(liveTitle(1)).toBe("1 terminal en marcha");
    expect(liveTitle(3)).toBe("3 terminales en marcha");
  });
  it("archivePrompt sin vivas, con una y con varias", () => {
    expect(archivePrompt("Web", 0)).toBe("¿Archivar «Web»?");
    expect(archivePrompt("Web", 1)).toBe("¿Archivar «Web»? Se cerrará 1 terminal.");
    expect(archivePrompt("Web", 2)).toBe("¿Archivar «Web»? Se cerrarán 2 terminales.");
  });
});
