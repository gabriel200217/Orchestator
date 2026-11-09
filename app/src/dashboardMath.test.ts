import { describe, expect, it } from "vitest";
import { colorMap, dateRange, labelEvery, niceScale, PALETTE, showLabel, stackDays } from "./dashboardMath";
import type { Dashboard, PeriodTotals } from "./types";

const zero: PeriodTotals = { activeSecs: 0, totalSecs: 0, costUsd: 0, sessions: 0 };
function dash(partial: Partial<Dashboard>): Dashboard {
  return { from: "2026-11-07", to: "2026-11-09", days: [], projects: [], today: zero, week: zero, month: zero, ...partial };
}

describe("dateRange", () => {
  it("incluye ambos extremos y cruza meses", () => {
    expect(dateRange("2026-10-30", "2026-11-02")).toEqual(["2026-10-30", "2026-10-31", "2026-11-01", "2026-11-02"]);
  });
  it("un solo día", () => {
    expect(dateRange("2026-11-09", "2026-11-09")).toEqual(["2026-11-09"]);
  });
});

describe("stackDays", () => {
  const d = dash({
    days: [
      { date: "2026-11-07", projectId: "b", activeSecs: 1800, totalSecs: 3600, costUsd: 1 },
      { date: "2026-11-07", projectId: "a", activeSecs: 3600, totalSecs: 3600, costUsd: 2 },
      { date: "2026-11-09", projectId: "a", activeSecs: 0, totalSecs: 60, costUsd: 0.5 },
    ],
  });

  it("rellena días vacíos y apila en el orden dado (horas)", () => {
    const s = stackDays(d, "hours", ["a", "b"]);
    expect(s.map((x) => x.date)).toEqual(["2026-11-07", "2026-11-08", "2026-11-09"]);
    expect(s[0].segments).toEqual([
      { projectId: "a", value: 1, y0: 0, y1: 1 },
      { projectId: "b", value: 0.5, y0: 1, y1: 1.5 },
    ]);
    expect(s[0].total).toBe(1.5);
    expect(s[1]).toEqual({ date: "2026-11-08", total: 0, segments: [] });
    // Activo 0 → sin segmento en modo horas.
    expect(s[2].segments).toEqual([]);
  });

  it("modo costo", () => {
    const s = stackDays(d, "cost", ["a", "b"]);
    expect(s[0].total).toBe(3);
    expect(s[2].segments).toEqual([{ projectId: "a", value: 0.5, y0: 0, y1: 0.5 }]);
  });
});

describe("niceScale", () => {
  it.each([
    [7, 8, [0, 2, 4, 6, 8]],
    [10, 10, [0, 2.5, 5, 7.5, 10]],
    [0.3, 0.3, [0, 0.1, 0.2, 0.3]],
    [0, 1, [0, 1]],
  ])("max %s → %s", (max, top, ticks) => {
    expect(niceScale(max)).toEqual({ max: top, ticks });
  });
});

describe("etiquetas del eje X", () => {
  it("cada cuánto", () => {
    expect([labelEvery(7), labelEvery(30), labelEvery(90)]).toEqual([1, 5, 7]);
  });
  it("hoy siempre lleva etiqueta", () => {
    expect(showLabel(29, 30, 5)).toBe(true);
    expect(showLabel(24, 30, 5)).toBe(true);
    expect(showLabel(25, 30, 5)).toBe(false);
  });
});

describe("colorMap", () => {
  it("asigna la paleta en orden y la repite", () => {
    const ids = Array.from({ length: PALETTE.length + 1 }, (_, i) => `p${i}`);
    const m = colorMap(ids);
    expect(m.get("p0")).toBe(PALETTE[0]);
    expect(m.get(`p${PALETTE.length}`)).toBe(PALETTE[0]);
  });
});
