import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import type { ProjectSummary } from "../../types";
import { ToolTable } from "../ToolTable";

interface Props {
  days: number;
  projects: ProjectSummary[];
}

export function ToolsSection({ days, projects }: Props) {
  const [projectId, setProjectId] = useState<string | null>(null);
  const q = useQuery({
    queryKey: ["tools", "stats", days, projectId],
    queryFn: () => api.toolStats(days, projectId),
    refetchInterval: 60_000,
  });
  return (
    <section className="tools-section">
      <header className="dashboard-header">
        <h3>Herramientas</h3>
        <select aria-label="Proyecto" value={projectId ?? ""} onChange={(e) => setProjectId(e.target.value || null)}>
          <option value="">Todos los proyectos</option>
          {projects.map((p) => (
            <option key={p.projectId} value={p.projectId}>
              {p.name}
            </option>
          ))}
        </select>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className="error">{String(q.error)}</p>}
      {q.data && (q.data.length === 0 ? <p className="muted">Aún no hay llamadas a herramientas en este rango.</p> : <ToolTable stats={q.data} limit={15} />)}
    </section>
  );
}
