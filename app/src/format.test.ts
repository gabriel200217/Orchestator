import { describe, expect, it } from "vitest";
import { formatDuration } from "./format";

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
