import type { GitStats, GitTotals, SessionGit } from "./types";

export function sumStats(list: GitStats[]): GitTotals {
  return list.reduce(
    (t, s) => ({ commits: t.commits + s.commits, files: t.files + s.files, added: t.added + s.added, removed: t.removed + s.removed }),
    { commits: 0, files: 0, added: 0, removed: 0 },
  );
}

export function formatLines(added: number, removed: number): string {
  return `+${added} −${removed}`;
}

function commitsLabel(n: number): string {
  return `${n} commit${n === 1 ? "" : "s"}`;
}

/** Texto compacto de la celda Git del historial y su desglose por autor. */
export function formatGitCell(g: SessionGit | undefined): { text: string; title: string } {
  if (!g || !g.hasRepo) return { text: "—", title: "" };
  const t = sumStats(g.commits);
  const parts: string[] = [];
  if (t.commits > 0) parts.push(`${commitsLabel(t.commits)} · ${formatLines(t.added, t.removed)}`);
  if (g.pending == null) {
    if (parts.length > 0) parts.push("sin commit ?");
  } else if (g.pending.added + g.pending.removed > 0) {
    parts.push(`sin commit ${formatLines(g.pending.added, g.pending.removed)}`);
  }
  return {
    text: parts.length > 0 ? parts.join(" · ") : "—",
    title: g.commits.map((a) => `${a.authorName}: ${commitsLabel(a.commits)}, ${formatLines(a.added, a.removed)}`).join("\n"),
  };
}

export function isGitUnavailable(error: unknown): boolean {
  return String(error).includes("git no disponible");
}
