import { useState } from "react";
import { api } from "../../api";
import { wouldCycle } from "../../tasks";
import type { Assignee, MilestoneView, TaskView } from "../../types";

interface Props {
  task: TaskView;
  tasks: TaskView[];
  milestones: MilestoneView[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  onClose: () => void;
}

export function TaskEditor({ task, tasks, milestones, run, onClose }: Props) {
  const [title, setTitle] = useState(task.title);
  const [body, setBody] = useState(task.body);
  const [milestoneId, setMilestoneId] = useState(task.milestoneId ?? "");
  const [assignee, setAssignee] = useState<Assignee | "">(task.assignee ?? "");
  const byId = new Map(tasks.map((t) => [t.id, t]));
  const candidates = tasks.filter((t) => t.id !== task.id && !task.dependsOn.includes(t.id));

  const save = async () => {
    const ok = await run(() =>
      api.updateTask({
        id: task.id,
        title,
        body,
        milestoneId: milestoneId === "" ? null : milestoneId,
        assignee: assignee === "" ? null : assignee,
        repoId: task.repoId,
      }),
    );
    if (ok) onClose();
  };

  return (
    <div className="task-editor">
      <input value={title} onChange={(e) => setTitle(e.target.value)} aria-label="Título" />
      <textarea rows={5} value={body} onChange={(e) => setBody(e.target.value)} placeholder="Descripción y criterios de aceptación" />
      <div className="row">
        <label>
          Hito{" "}
          <select value={milestoneId} onChange={(e) => setMilestoneId(e.target.value)}>
            <option value="">Sin hito</option>
            {milestones.map((m) => <option key={m.id} value={m.id}>{m.title}</option>)}
          </select>
        </label>
        <label>
          Asignado{" "}
          <select value={assignee} onChange={(e) => setAssignee(e.target.value as Assignee | "")}>
            <option value="">Nadie</option>
            <option value="agent">🤖 Agente</option>
            <option value="human">👤 Humano</option>
          </select>
        </label>
      </div>
      <div className="deps">
        <strong>Depende de</strong>
        {task.dependsOn.length === 0 && <span className="muted"> ninguna</span>}
        <ul>
          {task.dependsOn.map((id) => (
            <li key={id}>
              {task.blockedBy.includes(id) ? "🔒 " : "✓ "}
              {byId.get(id)?.title ?? id}{" "}
              <button aria-label="Quitar dependencia" onClick={() => run(() => api.removeDep(task.id, id))}>✕</button>
            </li>
          ))}
        </ul>
        {candidates.length > 0 && (
          <select
            value=""
            onChange={(e) => {
              const id = e.target.value;
              if (id) run(() => api.addDep(task.id, id));
            }}
          >
            <option value="">Añadir dependencia…</option>
            {candidates.map((t) => {
              const cycle = wouldCycle(tasks, task.id, t.id);
              return (
                <option key={t.id} value={t.id} disabled={cycle}>
                  {t.title}{cycle ? " (ciclo)" : ""}
                </option>
              );
            })}
          </select>
        )}
      </div>
      <div className="row">
        <button className="primary" onClick={save}>Guardar</button>
        <button onClick={onClose}>Cancelar</button>
        <button
          className="danger"
          onClick={async () => {
            if (confirm(`¿Borrar la tarea "${task.title}"?`) && (await run(() => api.deleteTask(task.id)))) onClose();
          }}
        >
          Borrar tarea
        </button>
      </div>
    </div>
  );
}
