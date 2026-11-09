import { useState } from "react";
import type { AgentInfo, ProjectDto } from "../types";
import { ProjectForm } from "./ProjectForm";
import { ProjectTimeBadge } from "./ProjectTimeBadge";

interface Props {
  projects: ProjectDto[];
  agents: AgentInfo[];
  selectedId: string | null;
  onSelect: (id: string | null) => void;
}

export function ProjectSidebar({ projects, agents, selectedId, onSelect }: Props) {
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
              {!p.pathExists && <span className="warn" title="La ruta no existe">⚠</span>}
              <ProjectTimeBadge projectId={p.id} />
            </button>
          </li>
        ))}
      </ul>
      {projects.length === 0 && !adding && <p className="muted">Añade tu primer proyecto.</p>}
    </aside>
  );
}
