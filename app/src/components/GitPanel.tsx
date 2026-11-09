import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { isGitUnavailable } from "../git";
import { loadPref, savePref } from "../prefs";
import { GitAuthorTable } from "./GitAuthorTable";

const RANGES = [7, 30, 90] as const;
type Range = (typeof RANGES)[number];
const KEY = "project.git.range";

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="stat">
      <div className="label">{label}</div>
      <div className="value">{value}</div>
    </div>
  );
}

export function GitPanel({ projectId }: { projectId: string }) {
  const [days, setDays] = useState<Range>(() => loadPref(KEY, RANGES, 7));
  const q = useQuery({
    queryKey: ["git", "stats", days, projectId],
    queryFn: () => api.gitStats(days, projectId),
    refetchInterval: 60_000,
  });
  const r = q.data;
  const totals = r?.byProject[0];

  return (
    <section className="git-panel">
      <header className="dashboard-header">
        <h3>Git</h3>
        <div className="segmented" role="group" aria-label="Rango de git">
          {RANGES.map((d) => (
            <button key={d} className={d === days ? "active" : ""} aria-pressed={d === days} onClick={() => { setDays(d); savePref(KEY, d); }}>
              {d} días
            </button>
          ))}
        </div>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className={isGitUnavailable(q.error) ? "muted" : "error"}>{isGitUnavailable(q.error) ? "git no disponible" : String(q.error)}</p>}
      {r && r.withoutRepo > 0 && <p className="muted">Este proyecto no es un repositorio git.</p>}
      {r?.errors.map((e) => <p key={e.projectId} className="error">{e.message}</p>)}
      {totals && r && (
        <>
          <div className="stats">
            <Stat label="Commits" value={String(totals.commits)} />
            <Stat label="Archivos" value={String(totals.files)} />
            <Stat label="+líneas" value={String(totals.added)} />
            <Stat label="−líneas" value={String(totals.removed)} />
          </div>
          {r.byAuthor.length === 0 ? <p className="muted">Sin commits en este rango.</p> : <GitAuthorTable stats={r.byAuthor} />}
        </>
      )}
    </section>
  );
}
