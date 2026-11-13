import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../../api";
import { docRepoLabel, relativeTime } from "../../docs";
import type { DocSummary, ProjectDto } from "../../types";

export function DocsPanel({ project }: { project: ProjectDto }) {
  const q = useQuery({ queryKey: ["docs", project.id], queryFn: () => api.projectDocs(project.id) });
  const [open, setOpen] = useState<string | null>(null);

  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  if (q.data.length === 0) {
    return (
      <p className="muted">
        Aún no hay documentos. Los agentes los crean con la herramienta <code>create_doc</code>.
      </p>
    );
  }
  const now = new Date();
  return (
    <ul className="docs-panel">
      {q.data.map((d) => (
        <DocRow
          key={d.id}
          doc={d}
          project={project}
          now={now}
          open={open === d.id}
          onToggle={() => setOpen(open === d.id ? null : d.id)}
        />
      ))}
    </ul>
  );
}

interface RowProps {
  doc: DocSummary;
  project: ProjectDto;
  now: Date;
  open: boolean;
  onToggle: () => void;
}

function DocRow({ doc, project, now, open, onToggle }: RowProps) {
  const qc = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const label = docRepoLabel(project.repos, doc.repoId);

  const remove = async () => {
    if (!confirm(`¿Borrar el documento «${doc.title}»?`)) return;
    setError(null);
    try {
      await api.deleteDoc(doc.id);
    } catch (e) {
      setError(String(e));
    } finally {
      qc.invalidateQueries({ queryKey: ["docs", project.id] });
    }
  };

  return (
    <li className="doc-row">
      <div className="row">
        <button className="link" aria-expanded={open} onClick={onToggle}>
          {open ? "▾" : "▸"} {doc.title}
        </button>
        {doc.sessionId && <span title={`Creado por un agente · sesión ${doc.sessionId}`}>🤖</span>}
        {label && <span className="chip">{label}</span>}
        <span className="muted">actualizado {relativeTime(doc.updatedAt, now)}</span>
        <span className="spacer" />
        <button onClick={remove}>Borrar</button>
      </div>
      {error && <p className="error">{error}</p>}
      {open && <DocBody id={doc.id} />}
    </li>
  );
}

function DocBody({ id }: { id: string }) {
  const q = useQuery({ queryKey: ["doc", id], queryFn: () => api.getDoc(id) });
  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  return <pre className="doc-body">{q.data.body}</pre>;
}
