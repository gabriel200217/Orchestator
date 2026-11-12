import { describe, expect, it } from "vitest";
import type { StepStatus, StepView } from "./types";
import { blockedTitle, INSTALL_COMMAND, STEP_LABEL, stepActions } from "./pipeline";

function step(id: string, title: string, status: StepStatus, blockedBy: string[] = []): StepView {
  return {
    id,
    projectId: "p",
    key: id,
    title,
    prompt: `/${id}`,
    agentId: "claude-code",
    status,
    position: 0,
    lastSessionId: null,
    updatedAt: "2026-11-10T00:00:00Z",
    repoId: null,
    blockedBy,
  };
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

it("el comando de instalación es el del plugin oficial", () => {
  expect(INSTALL_COMMAND).toBe("claude plugin install mattpocock-skills@claude-plugins-official");
});
