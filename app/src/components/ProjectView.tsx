import { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import type { AgentInfo, ProjectDto } from "../types";
import { ProjectForm } from "./ProjectForm";
import { MetricsPanel } from "./MetricsPanel";

interface Props {
  project: ProjectDto;
  agents: AgentInfo[];
  onOpenAgent: (project: ProjectDto, agentId: string) => void;
  onArchived: () => void;
}

export function ProjectView({ project, agents, onOpenAgent, onArchived }: Props) {
  const qc = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [agentId, setAgentId] = useState(project.defaultAgent);
  useEffect(() => setAgentId(project.defaultAgent), [project.id, project.defaultAgent]);

  const archive = useMutation({
    mutationFn: () => api.archiveProject(project.id),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["projects"] });
      onArchived();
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
          <code>{project.path}</code>
          {!project.pathExists && <span className="error"> — la ruta no existe</span>}
          <div className="tags">{project.tags.map((t) => <span key={t} className="tag">{t}</span>)}</div>
        </div>
        <div className="row">
          <select value={agentId} onChange={(e) => setAgentId(e.target.value)}>
            {agents.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
          </select>
          <button className="primary" disabled={!project.pathExists} onClick={() => onOpenAgent(project, agentId)}>
            Abrir agente
          </button>
          <button onClick={() => setEditing(true)}>Editar</button>
          <button onClick={() => archive.mutate()}>Archivar</button>
        </div>
      </header>
      {archive.error && <p className="error">{String(archive.error)}</p>}
      <MetricsPanel projectId={project.id} />
    </section>
  );
}
