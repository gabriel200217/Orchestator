import { describe, expect, it } from "vitest";
import type { RoleKey, RoleView, StepStatus, StepView } from "./types";
import { blockedTitle, roleChip, STEP_LABEL, stepActions } from "./pipeline";

function step(id: string, title: string, status: StepStatus, blockedBy: string[] = []): StepView {
  return {
    id,
    projectId: "p",
    key: id,
    title,
    prompt: `Empieza ${id}.`,
    agentId: "claude-code",
    status,
    position: 0,
    lastSessionId: null,
    updatedAt: "2026-11-10T00:00:00Z",
    repoId: null,
    role: null,
    blockedBy,
  };
}

function role(key: RoleKey, title: string, customized: boolean): RoleView {
  return { key, title, source: "skills/engineering/x", initialPrompt: "Empieza.", body: "# Rol", customized };
}

describe("STEP_LABEL", () => {
  it("tiene una etiqueta en español por estado", () => {
    expect(STEP_LABEL).toEqual({
      pending: "Pendiente",
      in_progress: "En curso",
      review: "Por revisar",
      done: "Hecho",
      skipped: "Saltado",
    });
  });
});

describe("stepActions", () => {
  it("muestra solo las acciones válidas de cada estado", () => {
    expect(stepActions("pending")).toEqual(["launch", "skip", "edit"]);
    expect(stepActions("in_progress")).toEqual([]);
    expect(stepActions("review")).toEqual(["done", "relaunch", "edit"]);
    expect(stepActions("done")).toEqual(["edit"]);
    expect(stepActions("skipped")).toEqual(["unskip"]);
  });
});

describe("blockedTitle", () => {
  const steps = [step("a", "Inicio", "pending"), step("b", "Spec", "pending"), step("c", "Tickets", "pending", ["a", "b"])];
  it("nombra las dependencias abiertas", () => {
    expect(blockedTitle(steps[2], steps)).toBe("Bloqueado por: Inicio, Spec");
  });
  it("sin bloqueos devuelve null", () => {
    expect(blockedTitle(steps[0], steps)).toBeNull();
  });
});

describe("roleChip", () => {
  const roles = [role("spec", "Spec", false), role("review", "Revisión", true)];
  it("da el título del rol y si el proyecto lo editó", () => {
    expect(roleChip({ ...step("s", "Spec", "pending"), role: "spec" }, roles)).toEqual({ title: "Spec", customized: false });
    expect(roleChip({ ...step("r", "Test y revisión", "pending"), role: "review" }, roles)).toEqual({
      title: "Revisión",
      customized: true,
    });
  });
  it("sin rol no hay chip; sin la lista de roles, la clave", () => {
    expect(roleChip(step("x", "X", "pending"), roles)).toBeNull();
    expect(roleChip({ ...step("t", "Tickets", "pending"), role: "tickets" }, [])).toEqual({ title: "tickets", customized: false });
  });
});
