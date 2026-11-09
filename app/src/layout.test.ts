import { describe, expect, it } from "vitest";
import { clampSplit, defaultSplit, MIN_BOTTOM, MIN_TOP } from "./layout";

describe("clampSplit", () => {
  it("respeta el valor si cabe", () => {
    expect(clampSplit(300, 800)).toBe(300);
  });
  it("no deja el panel de arriba por debajo del mínimo", () => {
    expect(clampSplit(10, 800)).toBe(MIN_TOP);
  });
  it("deja siempre sitio a la terminal", () => {
    expect(clampSplit(790, 800)).toBe(800 - MIN_BOTTOM);
  });
  it("con un contenedor diminuto gana el mínimo de arriba", () => {
    expect(clampSplit(200, 100)).toBe(MIN_TOP);
  });
  it("redondea a píxeles enteros", () => {
    expect(clampSplit(300.6, 800)).toBe(301);
  });
});

describe("defaultSplit", () => {
  it("es el 40% del contenedor, acotado", () => {
    expect(defaultSplit(1000)).toBe(400);
    expect(defaultSplit(100)).toBe(MIN_TOP);
  });
});
