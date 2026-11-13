import { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import type { AgentInfo, ProjectDto } from "../types";
import { ProjectForm } from "./ProjectForm";
import { ReposPanel } from "./ReposPanel";
import { MetricsPanel } from "./MetricsPanel";
import { TasksPanel } from "./tasks/TasksPanel";
import { PipelinePanel } from "./pipeline/PipelinePanel";
import { DocsPanel } from "./docs/DocsPanel";
import { loadPref, savePref } from "../prefs";
import { archivePrompt, type OpenExtra } from "../terminals";
import { activeRepos, defaultRepo, multiRepo } from "../repos";

interface Props {
  project: ProjectDto;
  agents: AgentInfo[];
  liveTerminals: number;
  onOpenAgent: (project: ProjectDto, agentId: string, extra?: OpenExtra) => void;
  onArchived: (projectId: string) => void;
}

export function ProjectView({ project, agents, liveTerminals, onOpenAgent, onArchived }: Props) {
  const qc = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [agentId, setAgentId] = useState(project.defaultAgent);
  useEffect(() => setAgentId(project.defaultAgent), [project.id, project.defaultAgent]);
  const active = activeRepos(project.repos);
  const firstRepo = defaultRepo(project.repos)?.id ?? null;
  const [repoId, setRepoId] = useState<string | null>(firstRepo);
  useEffect(() => setRepoId(firstRepo), [project.id, firstRepo]);
  // Si el elegido se archivó, vuelve al primero.
  const chosen = active.find((r) => r.id === repoId) ?? defaultRepo(project.repos);
  const [tab, setTab] = useState(() => loadPref("project.tab", ["tasks", "pipeline", "docs", "metrics"] as const, "tasks"));
  const pick = (t: "tasks" | "pipeline" | "docs" | "metrics") => {
    setTab(t);
    savePref("project.tab", t);
  };

  const archive = useMutation({
    mutationFn: () => api.archiveProject(project.id),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["projects"] });
      onArchived(project.id);
    },
  });

  if (editing) {
    return (
      <section className="project-view">
        <ProjectForm agents={agents} initial={project} onDone={() => setEditing(false)} onCancel={() => setEditing(false)} />
      </section>
    );
  }

  return (
    <section className="project-view">
      <header>
        <div>
          <h2>{project.name}</h2>
          <div className="tags">{project.tags.map((t) => <span key={t} className="tag">{t}</span>)}</div>
        </div>
        <div className="row">
          <select value={agentId} onChange={(e) => setAgentId(e.target.value)} aria-label="Agente">
            {agents.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
          </select>
          {multiRepo(project.repos) && (
            <select value={chosen?.id ?? ""} onChange={(e) => setRepoId(e.target.value)} aria-label="Repo">
              {active.map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
            </select>
          )}
          <button
            className="primary"
            disabled={!(chosen?.exists ?? false)}
            title={chosen && !chosen.exists ? `La carpeta de «${chosen.name}» no existe` : undefined}
            onClick={() => onOpenAgent(project, agentId, { repoId: chosen?.id ?? null })}
          >
            Abrir agente
          </button>
          <button onClick={() => setEditing(true)}>Editar</button>
          <button onClick={() => { if (confirm(archivePrompt(project.name, liveTerminals))) archive.mutate(); }}>Archivar</button>
        </div>
      </header>
      {archive.error && <p className="error">{String(archive.error)}</p>}
      <ReposPanel project={project} />
      <nav className="subtabs" role="tablist">
        <button role="tab" aria-selected={tab === "tasks"} className={tab === "tasks" ? "active" : ""} onClick={() => pick("tasks")}>Tareas</button>
        <button role="tab" aria-selected={tab === "pipeline"} className={tab === "pipeline" ? "active" : ""} onClick={() => pick("pipeline")}>Pipeline</button>
        <button role="tab" aria-selected={tab === "docs"} className={tab === "docs" ? "active" : ""} onClick={() => pick("docs")}>Documentos</button>
        <button role="tab" aria-selected={tab === "metrics"} className={tab === "metrics" ? "active" : ""} onClick={() => pick("metrics")}>Métricas</button>
      </nav>
      {tab === "tasks" && <TasksPanel projectId={project.id} repos={project.repos} />}
      {tab === "pipeline" && <PipelinePanel project={project} onOpenAgent={onOpenAgent} />}
      {tab === "docs" && <DocsPanel project={project} />}
      {tab === "metrics" && <MetricsPanel projectId={project.id} repos={project.repos} />}
    </section>
  );
}
