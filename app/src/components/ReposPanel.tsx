import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import { activeRepos, archiveImpactText } from "../repos";
import type { ProjectDto, RepoDto } from "../types";

/** Editor de los repos del proyecto: añadir, renombrar, ordenar, quitar y recuperar. */
export function ReposPanel({ project }: { project: ProjectDto }) {
  const qc = useQueryClient();
  const [showArchived, setShowArchived] = useState(false);
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [error, setError] = useState<string | null>(null);
  const refresh = () => qc.invalidateQueries({ queryKey: ["projects"] });
  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      refresh();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    }
  };
  const seeAll = useMutation({
    mutationFn: (value: boolean) => api.setSeeAllRepos(project.id, value),
    onSuccess: refresh,
    onError: (e) => setError(String(e)),
  });

  const active = activeRepos(project.repos);
  const archived = project.repos.filter((r) => r.archived);

  const archive = async (r: RepoDto) => {
    setError(null);
    let impact;
    try {
      impact = await api.repoArchiveImpact(r.id);
    } catch (e) {
      setError(String(e));
      return;
    }
    if (impact.liveSessions > 0) {
      const n = impact.liveSessions;
      setError(`El repo «${r.name}» tiene ${n} terminal${n === 1 ? "" : "es"} abierta${n === 1 ? "" : "s"}: ciérralas antes de quitarlo.`);
      return;
    }
    const extra = archiveImpactText(impact);
    if (confirm(`¿Quitar el repo «${r.name}»? Su historial se conserva.${extra ? ` ${extra}` : ""}`)) {
      await run(() => api.archiveRepo(r.id));
    }
  };

  const rename = (r: RepoDto) => {
    const next = prompt("Nombre del repo", r.name);
    if (next !== null && next.trim() !== r.name) run(() => api.renameRepo(r.id, next));
  };

  return (
    <section className="repos-panel">
      <h3>Repos</h3>
      {error && <p className="error">{error}</p>}
      <ul className="repo-list">
        {active.map((r, i) => (
          <li key={r.id} className="row">
            <strong>{r.name}</strong>
            <code>{r.path}</code>
            {!r.exists && <span className="error">la ruta no existe</span>}
            <span className="spacer" />
            <button aria-label={`Renombrar ${r.name}`} title="Renombrar" onClick={() => rename(r)}>✎</button>
            <button aria-label={`Subir ${r.name}`} disabled={i === 0} onClick={() => run(() => api.moveRepo(r.id, "up"))}>↑</button>
            <button aria-label={`Bajar ${r.name}`} disabled={i === active.length - 1} onClick={() => run(() => api.moveRepo(r.id, "down"))}>↓</button>
            <button
              disabled={active.length <= 1}
              title={active.length <= 1 ? "Es el único repo del proyecto" : undefined}
              onClick={() => archive(r)}
            >
              Quitar
            </button>
          </li>
        ))}
      </ul>
      <form
        className="row"
        onSubmit={async (e) => {
          e.preventDefault();
          if (await run(() => api.addRepo({ projectId: project.id, name, path }))) {
            setName("");
            setPath("");
          }
        }}
      >
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Nombre (opcional)" aria-label="Nombre del repo" />
        <input value={path} onChange={(e) => setPath(e.target.value)} placeholder="E:\mi-proyecto\front" aria-label="Ruta absoluta del repo" required />
        <button className="primary" type="submit">Añadir repo</button>
      </form>
      <div className="row">
        <label className="row">
          <input
            type="checkbox"
            checked={project.agentsSeeAllRepos}
            disabled={seeAll.isPending}
            onChange={(e) => seeAll.mutate(e.target.checked)}
          />
          Los agentes ven todos los repos
        </label>
        {archived.length > 0 && (
          <button onClick={() => setShowArchived((v) => !v)}>
            {showArchived ? "Ocultar archivados" : `Mostrar archivados (${archived.length})`}
          </button>
        )}
      </div>
      {showArchived && (
        <ul className="repo-list muted">
          {archived.map((r) => (
            <li key={r.id} className="row">
              <span>{r.name}</span>
              <code>{r.path}</code>
              <span className="spacer" />
              <button onClick={() => run(() => api.restoreRepo(r.id))}>Recuperar</button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
