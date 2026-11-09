import { formatCost } from "./format";
import type { Dashboard, DayBucket } from "./types";

export type ChartMode = "hours" | "cost";
export const RANGES = [7, 30, 90] as const;
export type Range = (typeof RANGES)[number];

/** Paleta para tema oscuro; se asigna por orden de proyecto. */
export const PALETTE = ["#6ea8fe", "#f0b429", "#5fd3a5", "#ff8fa3", "#b39dfa", "#4fd1e8", "#ffa94d", "#a3d977"];

const DAY_MS = 86_400_000;

/** Fechas ISO de `from` a `to`, ambas incluidas. */
export function dateRange(from: string, to: string): string[] {
  const out: string[] = [];
  const end = Date.parse(`${to}T00:00:00Z`);
  for (let t = Date.parse(`${from}T00:00:00Z`); t <= end; t += DAY_MS) {
    out.push(new Date(t).toISOString().slice(0, 10));
  }
  return out;
}

export function bucketValue(b: DayBucket, mode: ChartMode): number {
  return mode === "hours" ? b.activeSecs / 3600 : b.costUsd;
}

export interface StackSegment {
  projectId: string;
  value: number;
  y0: number;
  y1: number;
}
export interface StackedDay {
  date: string;
  total: number;
  segments: StackSegment[];
}

/** Un elemento por día del eje, con segmentos apilados en el orden `order`. */
export function stackDays(d: Dashboard, mode: ChartMode, order: string[]): StackedDay[] {
  const byDate = new Map<string, DayBucket[]>();
  for (const b of d.days) {
    const list = byDate.get(b.date);
    if (list) list.push(b);
    else byDate.set(b.date, [b]);
  }
  return dateRange(d.from, d.to).map((date) => {
    const buckets = byDate.get(date) ?? [];
    const segments: StackSegment[] = [];
    let y = 0;
    for (const projectId of order) {
      const b = buckets.find((x) => x.projectId === projectId);
      if (!b) continue;
      const value = bucketValue(b, mode);
      if (value <= 0) continue;
      segments.push({ projectId, value, y0: y, y1: y + value });
      y += value;
    }
    return { date, total: y, segments };
  });
}

const round = (v: number) => Number(v.toFixed(10));

/** Escala con pasos 1/2/2.5/5 × 10^k y unas `target` divisiones. */
export function niceScale(max: number, target = 4): { max: number; ticks: number[] } {
  if (!(max > 0)) return { max: 1, ticks: [0, 1] };
  const raw = max / target;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? 10 * mag;
  const n = Math.ceil(round(max / step));
  return { max: round(n * step), ticks: Array.from({ length: n + 1 }, (_, i) => round(i * step)) };
}

export function labelEvery(days: number): number {
  if (days <= 7) return 1;
  if (days <= 30) return 5;
  return 7;
}

/** Cuenta desde el final para que el último día (hoy) siempre tenga etiqueta. */
export function showLabel(index: number, count: number, every: number): boolean {
  return (count - 1 - index) % every === 0;
}

export function colorMap(projectIds: string[]): Map<string, string> {
  return new Map(projectIds.map((id, i) => [id, PALETTE[i % PALETTE.length]]));
}

export function formatAxis(value: number, mode: ChartMode): string {
  if (mode === "cost") return formatCost(value);
  if (value > 0 && value < 1) return `${Math.round(value * 60)}m`;
  return `${value}h`;
}

/** "9 nov" (corto) o "lunes, 9 de noviembre" (largo), sin desplazar por zona horaria. */
export function formatDay(iso: string, long = false): string {
  const d = new Date(`${iso}T00:00:00Z`);
  const opts: Intl.DateTimeFormatOptions = long
    ? { weekday: "long", day: "numeric", month: "long", timeZone: "UTC" }
    : { day: "numeric", month: "short", timeZone: "UTC" };
  return d.toLocaleDateString("es", opts);
}
