import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { colorMap, RANGES, type ChartMode, type Range } from "../../dashboardMath";
import { DailyChart } from "./DailyChart";
import { SummaryTable } from "./SummaryTable";
import { ToolsSection } from "./ToolsSection";

const RANGE_KEY = "dashboard.range";
const MODE_KEY = "dashboard.mode";
const MODES: readonly ChartMode[] = ["hours", "cost"];

function load<T extends string | number>(key: string, allowed: readonly T[], fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return allowed.find((a) => String(a) === raw) ?? fallback;
  } catch {
    return fallback;
  }
}

function save(key: string, value: string | number) {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // Preferencia opcional: sin almacenamiento simplemente no se recuerda.
  }
}

export function Dashboard({ onSelect }: { onSelect: (projectId: string) => void }) {
  const [days, setDays] = useState<Range>(() => load(RANGE_KEY, RANGES, 30));
  const [mode, setMode] = useState<ChartMode>(() => load(MODE_KEY, MODES, "hours"));
  const q = useQuery({ queryKey: ["dashboard", days], queryFn: () => api.dashboard(days), refetchInterval: 60_000 });
  const d = q.data;
  const colors = colorMap((d?.projects ?? []).map((p) => p.projectId));
  const names = new Map((d?.projects ?? []).map((p) => [p.projectId, p.name]));

  return (
    <section className="dashboard">
      <header className="dashboard-header">
        <h2>Dashboard</h2>
        <div className="row">
          <div className="segmented" role="group" aria-label="Rango">
            {RANGES.map((r) => (
              <button key={r} className={r === days ? "active" : ""} aria-pressed={r === days} onClick={() => { setDays(r); save(RANGE_KEY, r); }}>
                {r} días
              </button>
            ))}
          </div>
          <div className="segmented" role="group" aria-label="Métrica del gráfico">
            {MODES.map((m) => (
              <button key={m} className={m === mode ? "active" : ""} aria-pressed={m === mode} onClick={() => { setMode(m); save(MODE_KEY, m); }}>
                {m === "hours" ? "Horas" : "Costo $"}
              </button>
            ))}
          </div>
        </div>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className="error">{String(q.error)}</p>}
      {d && (
        <>
          <SummaryTable dashboard={d} colors={colors} onSelect={onSelect} />
          {d.days.length === 0 ? (
            <p className="muted">Aún no hay actividad en este rango.</p>
          ) : (
            <DailyChart dashboard={d} mode={mode} colors={colors} names={names} />
          )}
          <ToolsSection days={days} projects={d.projects} />
        </>
      )}
    </section>
  );
}
