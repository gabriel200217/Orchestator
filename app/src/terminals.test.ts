import { describe, expect, it } from "vitest";
import type { TerminalTab } from "./components/TerminalPane";
import { activeFor, archivePrompt, liveCounts, liveTitle, newTab, reopenedTab, visibleTabs, withoutProject } from "./terminals";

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
    prompt: null,
    stepId: null,
    repoId: null,
    initialInput: null,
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

describe("newTab", () => {
  const agent = { name: "Claude Code", supportsResume: true };
  it("usa el título recibido, sin prompt, paso ni repo", () => {
    expect(newTab("k", "P", "Web · Claude Code", agent, "claude-code")).toEqual({
      key: "k",
      projectId: "P",
      agentId: "claude-code",
      title: "Web · Claude Code",
      exited: false,
      supportsResume: true,
      sessionId: null,
      resumeFrom: null,
      prompt: null,
      stepId: null,
      repoId: null,
      initialInput: null,
    });
  });
  it("acepta título, prompt, paso y entrada inicial", () => {
    const t = newTab("k", "P", "Web", undefined, "shell", {
      title: "Web · Instalar skills",
      initialInput: "claude plugin install x\r",
    });
    expect(t.title).toBe("Web · Instalar skills");
    expect(t.initialInput).toBe("claude plugin install x\r");
    expect(t.supportsResume).toBe(false);
    const s = newTab("k", "P", "Web", agent, "claude-code", { prompt: "/to-spec", stepId: "s1", repoId: "r1" });
    expect([s.prompt, s.stepId, s.repoId]).toEqual(["/to-spec", "s1", "r1"]);
  });
});

describe("reopenedTab", () => {
  const base = { ...tab("a1", "A", true), sessionId: "s-1", prompt: "/to-spec", stepId: "st", initialInput: "x\r" };
  it("una conversación nueva conserva prompt y paso, pero no la entrada inicial", () => {
    expect(reopenedTab(base, "n1", "new")).toMatchObject({
      key: "n1", exited: false, sessionId: null, resumeFrom: null, prompt: "/to-spec", stepId: "st", initialInput: null,
    });
  });
  it("continuar reanuda la sesión anterior", () => {
    expect(reopenedTab(base, "n2", "continue")).toMatchObject({ key: "n2", resumeFrom: "s-1", stepId: "st" });
  });
});
