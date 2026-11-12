import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { isGitUnavailable } from "../git";
import { loadPref, savePref } from "../prefs";
import { activeRepoFilter, activeRepos, multiRepo } from "../repos";
import type { RepoDto } from "../types";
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

export function GitPanel({ projectId, repos }: { projectId: string; repos: RepoDto[] }) {
  const [days, setDays] = useState<Range>(() => loadPref(KEY, RANGES, 7));
  const [picked, setPicked] = useState<string | null>(null);
  const multi = multiRepo(repos);
  // Si el repo filtrado se archiva, vuelve a "Todos los repos".
  const repoId = activeRepoFilter(repos, picked);
  const q = useQuery({
    queryKey: ["git", "stats", days, projectId, repoId],
    queryFn: () => api.gitStats(days, projectId, repoId),
    refetchInterval: 60_000,
  });
  const r = q.data;
  const totals = r?.byProject[0];

  return (
    <section className="git-panel">
      <header className="dashboard-header">
        <h3>Git</h3>
        <div className="row">
          {multi && (
            <select value={repoId ?? ""} onChange={(e) => setPicked(e.target.value === "" ? null : e.target.value)} aria-label="Repo de git">
              <option value="">Todos los repos</option>
              {activeRepos(repos).map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
            </select>
          )}
          <div className="segmented" role="group" aria-label="Rango de git">
            {RANGES.map((d) => (
              <button key={d} className={d === days ? "active" : ""} aria-pressed={d === days} onClick={() => { setDays(d); savePref(KEY, d); }}>
                {d} días
              </button>
            ))}
          </div>
        </div>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className={isGitUnavailable(q.error) ? "muted" : "error"}>{isGitUnavailable(q.error) ? "git no disponible" : String(q.error)}</p>}
      {r && r.withoutRepo > 0 && (
        <p className="muted">
          {repoId !== null
            ? "Este repo no es un repositorio git."
            : multi
              ? "Ningún repo de este proyecto es un repositorio git."
              : "Este proyecto no es un repositorio git."}
        </p>
      )}
      {/* Con varios repos, un proyecto puede traer un error por repo. */}
      {r?.errors.map((e) => <p key={`${e.projectId}:${e.name}`} className="error">{e.message}</p>)}
      {totals && r && (
        <>
          <div className="stats">
            <Stat label="Commits" value={String(totals.commits)} />
            <Stat label="Archivos" value={String(totals.files)} />
            <Stat label="+líneas" value={String(totals.added)} />
            <Stat label="−líneas" value={String(totals.removed)} />
          </div>
          {totals.repos.length > 1 && (
            <table className="tools">
              <thead>
                <tr><th>Repo</th><th>Commits</th><th>Archivos</th><th>+</th><th>−</th></tr>
              </thead>
              <tbody>
                {totals.repos.map((x) => (
                  <tr key={x.repoId}>
                    <td>{x.name}</td>
                    <td>{x.commits}</td>
                    <td>{x.files}</td>
                    <td className="git-add">+{x.added}</td>
                    <td className="git-del">−{x.removed}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {r.byAuthor.length === 0 ? <p className="muted">Sin commits en este rango.</p> : <GitAuthorTable stats={r.byAuthor} />}
        </>
      )}
    </section>
  );
}
