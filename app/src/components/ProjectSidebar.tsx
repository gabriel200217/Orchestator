import { useState } from "react";
import type { AgentInfo, ProjectDto } from "../types";
import { ProjectForm } from "./ProjectForm";
import { ProjectTimeBadge } from "./ProjectTimeBadge";
import { liveTitle } from "../terminals";

interface Props {
  projects: ProjectDto[];
  agents: AgentInfo[];
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  liveCounts: Record<string, number>;
}

export function ProjectSidebar({ projects, agents, selectedId, onSelect, liveCounts }: Props) {
  const [adding, setAdding] = useState(false);
  return (
    <aside className="sidebar">
      <header>
        <h1>Orchestator</h1>
        <button onClick={() => setAdding((a) => !a)}>+ Proyecto</button>
      </header>
      {adding && <ProjectForm agents={agents} onDone={() => setAdding(false)} onCancel={() => setAdding(false)} />}
      <button className={`nav-item${selectedId === null ? " selected" : ""}`} aria-current={selectedId === null ? "page" : undefined} onClick={() => onSelect(null)}>
        Dashboard
      </button>
      <ul className="project-list">
        {projects.map((p) => (
          <li key={p.id}>
            <button className={`project-item${p.id === selectedId ? " selected" : ""}`} aria-current={p.id === selectedId ? "page" : undefined} onClick={() => onSelect(p.id)}>
              <span className="name">{p.name}</span>
              {p.repos.some((r) => !r.archived && !r.exists) && (
                <span className="warn" title="La ruta de algún repo no existe">⚠</span>
              )}
              {(liveCounts[p.id] ?? 0) > 0 && (
                <span className="chip live" title={liveTitle(liveCounts[p.id])}>● {liveCounts[p.id]}</span>
              )}
              <ProjectTimeBadge projectId={p.id} />
            </button>
          </li>
        ))}
      </ul>
      {projects.length === 0 && !adding && <p className="muted">Añade tu primer proyecto.</p>}
    </aside>
  );
}
