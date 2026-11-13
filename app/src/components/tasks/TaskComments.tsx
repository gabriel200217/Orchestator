import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../../api";

export function TaskComments({ taskId }: { taskId: string }) {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ["comments", taskId], queryFn: () => api.taskComments(taskId) });
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);

  const add = async () => {
    setError(null);
    try {
      await api.addTaskComment(taskId, draft);
      setDraft("");
    } catch (e) {
      setError(String(e));
    } finally {
      qc.invalidateQueries({ queryKey: ["comments", taskId] });
    }
  };

  return (
    <div className="comments">
      <strong>Comentarios</strong>
      {q.error && <p className="error">{String(q.error)}</p>}
      {q.data && q.data.length === 0 && <p className="muted">Sin comentarios.</p>}
      <ul>
        {(q.data ?? []).map((c) => (
          <li key={c.id} className="comment">
            <span title={c.author === "agent" ? `Agente · sesión ${c.sessionId ?? "?"}` : "Persona"}>
              {c.author === "agent" ? "🤖" : "👤"}
            </span>{" "}
            <span className="muted">{new Date(c.createdAt).toLocaleString()}</span>
            <div className="comment-body">{c.body}</div>
          </li>
        ))}
      </ul>
      <textarea
        rows={2}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        placeholder="Escribe un comentario…"
        aria-label="Nuevo comentario"
      />
      <div className="row">
        <button onClick={add} disabled={draft.trim() === ""}>Comentar</button>
        {error && <span className="error">{error}</span>}
      </div>
    </div>
  );
}
