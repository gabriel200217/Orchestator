import { describe, expect, it } from "vitest";
import { formatCost, formatDuration, formatTokens, totalTokens } from "./format";

describe("formatDuration", () => {
  it.each([
    [0, "0m"],
    [59, "0m"],
    [60, "1m"],
    [3599, "59m"],
    [3600, "1h 00m"],
    [3900, "1h 05m"],
    [-5, "0m"],
  ])("%i s -> %s", (secs, expected) => {
    expect(formatDuration(secs)).toBe(expected);
  });
});

describe("formatTokens", () => {
  it.each([
    [0, "0"],
    [999, "999"],
    [1000, "1.0k"],
    [15_300, "15k"],
    [1_234_567, "1.23M"],
    [12_345_678, "12.3M"],
    [-4, "0"],
  ])("%i -> %s", (n, expected) => {
    expect(formatTokens(n)).toBe(expected);
  });
});

describe("formatCost", () => {
  it.each([
    [0, "$0.00"],
    [1.234, "$1.23"],
    [-1, "$0.00"],
  ])("%f -> %s", (usd, expected) => {
    expect(formatCost(usd)).toBe(expected);
  });
});

describe("totalTokens", () => {
  it("suma entrada, salida y caché", () => {
    expect(
      totalTokens({
        input: 1,
        output: 2,
        cacheRead: 3,
        cacheWrite5m: 4,
        cacheWrite1h: 5,
        costUsd: 0,
        messages: 1,
        unpricedMessages: 0,
      }),
    ).toBe(15);
  });
});
