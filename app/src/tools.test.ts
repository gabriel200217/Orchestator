import { describe, expect, it } from "vitest";
import { errorRate, formatMs, sortStats, toolLabel } from "./tools";
import type { ToolStats } from "./types";

function s(p: Partial<ToolStats>): ToolStats {
  return { name: "Bash", server: null, detail: null, calls: 1, errors: 0, unfinished: 0, totalMs: 0, avgMs: 0, ...p };
}

describe("toolLabel", () => {
  it.each([
    [s({}), "Bash"],
    [s({ name: "Skill", detail: "brainstorming" }), "Skill · brainstorming"],
    [s({ name: "authenticate", server: "claude_ai_Canva" }), "claude_ai_Canva › authenticate"],
  ])("%o → %s", (t, label) => {
    expect(toolLabel(t)).toBe(label);
  });
});

describe("errorRate", () => {
  it("solo cuenta llamadas con resultado", () => {
    expect(errorRate(s({ calls: 5, errors: 1, unfinished: 1 }))).toBe(0.25);
    expect(errorRate(s({ calls: 2, unfinished: 2 }))).toBe(0);
  });
});

describe("formatMs", () => {
  it.each([
    [0, "0 ms"],
    [120, "120 ms"],
    [999, "999 ms"],
    [3400, "3.4 s"],
    [59_940, "59.9 s"],
    [59_960, "1m 00s"],
    [125_000, "2m 05s"],
    [-5, "0 ms"],
  ])("%s → %s", (ms, text) => {
    expect(formatMs(ms)).toBe(text);
  });
});

describe("sortStats", () => {
  const list = [s({ name: "A", calls: 1, errors: 3, totalMs: 10 }), s({ name: "B", calls: 5, totalMs: 1 }), s({ name: "C", calls: 5, totalMs: 99 })];
  it("por llamadas y luego por nombre", () => {
    expect(sortStats(list, "calls").map((t) => t.name)).toEqual(["B", "C", "A"]);
  });
  it("por errores y por tiempo total", () => {
    expect(sortStats(list, "errors")[0].name).toBe("A");
    expect(sortStats(list, "totalMs")[0].name).toBe("C");
  });
  it("no muta la lista", () => {
    sortStats(list, "totalMs");
    expect(list[0].name).toBe("A");
  });
});
