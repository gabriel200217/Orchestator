import type { ToolStats } from "./types";

export type ToolSortKey = "calls" | "errors" | "totalMs";

export function toolLabel(t: ToolStats): string {
  const base = t.server ? `${t.server} › ${t.name}` : t.name;
  return t.detail ? `${base} · ${t.detail}` : base;
}

/** Fracción de llamadas con resultado que fallaron. */
export function errorRate(t: ToolStats): number {
  const finished = t.calls - t.unfinished;
  return finished > 0 ? t.errors / finished : 0;
}

export function formatMs(ms: number): string {
  const v = Math.max(0, Math.round(ms));
  if (v < 1000) return `${v} ms`;
  const tenths = Math.round(v / 100) / 10;
  if (tenths < 60) return `${tenths.toFixed(1)} s`;
  const secs = Math.round(v / 1000);
  return `${Math.floor(secs / 60)}m ${String(secs % 60).padStart(2, "0")}s`;
}

export function sortStats(list: ToolStats[], key: ToolSortKey): ToolStats[] {
  return [...list].sort((a, b) => b[key] - a[key] || toolLabel(a).localeCompare(toolLabel(b)));
}
