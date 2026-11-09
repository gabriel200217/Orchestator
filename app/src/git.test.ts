import { describe, expect, it } from "vitest";
import { formatGitCell, formatLines, isGitUnavailable, sumStats } from "./git";
import type { GitStats, SessionGit } from "./types";

function a(p: Partial<GitStats>): GitStats {
  return { authorName: "Ana", authorEmail: "ana@x", commits: 1, files: 1, added: 0, removed: 0, ...p };
}

function g(p: Partial<SessionGit>): SessionGit {
  return { sessionId: "s", hasRepo: true, commits: [], pending: { files: 0, added: 0, removed: 0 }, ...p };
}

describe("sumStats", () => {
  it("suma por autor", () => {
    expect(sumStats([a({ commits: 2, added: 3 }), a({ commits: 1, removed: 4, files: 2 })])).toEqual({
      commits: 3,
      files: 3,
      added: 3,
      removed: 4,
    });
  });
});

describe("formatLines", () => {
  it("usa signo menos tipográfico", () => expect(formatLines(120, 30)).toBe("+120 −30"));
});

describe("formatGitCell", () => {
  it("sin repo o sin datos: guion", () => {
    expect(formatGitCell(undefined).text).toBe("—");
    expect(formatGitCell(g({ hasRepo: false, pending: null })).text).toBe("—");
    expect(formatGitCell(g({})).text).toBe("—");
  });
  it("commits y pendiente", () => {
    const cell = formatGitCell(
      g({ commits: [a({ commits: 2, added: 120, removed: 30 })], pending: { files: 1, added: 40, removed: 5 } }),
    );
    expect(cell.text).toBe("2 commits · +120 −30 · sin commit +40 −5");
    expect(cell.title).toBe("Ana: 2 commits, +120 −30");
  });
  it("singular y pendiente desconocido", () => {
    expect(formatGitCell(g({ commits: [a({ added: 1 })], pending: null })).text).toBe("1 commit · +1 −0 · sin commit ?");
  });
  it("solo pendiente", () => {
    expect(formatGitCell(g({ pending: { files: 1, added: 3, removed: 0 } })).text).toBe("sin commit +3 −0");
  });
});

describe("isGitUnavailable", () => {
  it("reconoce el mensaje del backend", () => {
    expect(isGitUnavailable("git: git no disponible")).toBe(true);
    expect(isGitUnavailable("git: tiempo agotado")).toBe(false);
  });
});
