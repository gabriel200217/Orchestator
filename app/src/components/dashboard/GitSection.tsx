import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { isGitUnavailable } from "../../git";
import type { ProjectSummary } from "../../types";
import { GitAuthorTable } from "../GitAuthorTable";

interface Props {
  days: number;
  projects: ProjectSummary[];
  onSelect: (projectId: string) => void;
}

export function GitSection({ days, projects, onSelect }: Props) {
  const [projectId, setProjectId] = useState<string | null>(null);
  const q = useQuery({
    queryKey: ["git", "stats", days, projectId],
    queryFn: () => api.gitStats(days, projectId),
    refetchInterval: 60_000,
  });
  const r = q.data;

  return (
    <section className="git-section">
      <header className="dashboard-header">
        <h3>Git</h3>
        <select aria-label="Proyecto de git" value={projectId ?? ""} onChange={(e) => setProjectId(e.target.value || null)}>
          <option value="">Todos los proyectos</option>
          {projects.map((p) => (
            <option key={p.projectId} value={p.projectId}>
              {p.name}
            </option>
          ))}
        </select>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className={isGitUnavailable(q.error) ? "muted" : "error"}>{isGitUnavailable(q.error) ? "git no disponible" : String(q.error)}</p>}
      {r && (
        <>
          {r.byProject.length > 0 && (
            <table className="tools">
              <thead>
                <tr>
                  <th>Proyecto</th>
                  <th>Commits</th>
                  <th>Archivos</th>
                  <th>+</th>
                  <th>−</th>
                </tr>
              </thead>
              <tbody>
                {r.byProject.map((p) => (
                  <tr key={p.projectId}>
                    <td>
                      <button className="link" onClick={() => onSelect(p.projectId)}>{p.name}</button>
                    </td>
                    <td>{p.commits}</td>
                    <td>{p.files}</td>
                    <td className="git-add">+{p.added}</td>
                    <td className="git-del">−{p.removed}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {r.byAuthor.length > 0 ? <GitAuthorTable stats={r.byAuthor} /> : <p className="muted">Sin commits en este rango.</p>}
          {r.withoutRepo > 0 && <p className="muted">{r.withoutRepo} proyecto(s) sin git.</p>}
          {r.errors.map((e) => (
            <p key={e.projectId} className="error">
              {e.name}: {e.message}
            </p>
          ))}
        </>
      )}
    </section>
  );
}
