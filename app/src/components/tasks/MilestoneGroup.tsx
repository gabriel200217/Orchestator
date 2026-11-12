import { useState } from "react";
import { api } from "../../api";
import type { TaskGroup } from "../../tasks";
import type { MilestoneView, RepoDto, TaskView } from "../../types";
import { MilestoneForm } from "./MilestoneForm";
import { ProgressBar } from "./ProgressBar";
import { TaskRow } from "./TaskRow";

interface Props {
  projectId: string;
  group: TaskGroup;
  allTasks: TaskView[];
  milestones: MilestoneView[];
  repos: RepoDto[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
}

export function MilestoneGroup({ projectId, group, allTasks, milestones, repos, run }: Props) {
  const m = group.milestone;
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const total = allTasks.filter((t) => t.milestoneId === (m?.id ?? null)).length;

  return (
    <section className="milestone">
      {editing && m ? (
        <MilestoneForm
          initialTitle={m.title}
          initialDue={m.due}
          onSubmit={(title, due) => run(() => api.updateMilestone({ id: m.id, title, due }))}
          onCancel={() => setEditing(false)}
        />
      ) : (
        <header className="row milestone-header">
          <h4>{m ? m.title : "Sin hito"}</h4>
          {m?.due && <span className="muted">vence {m.due}</span>}
          {m?.overdue && <span className="overdue">vencido</span>}
          {m && <ProgressBar progress={m.progress} />}
          <span className="spacer" />
          {m && <button onClick={() => setEditing(true)}>Editar</button>}
          {m && (
            <button
              onClick={() => {
                if (confirm(`¿Borrar el hito "${m.title}"? Sus ${total} tareas pasarán a Sin hito.`)) {
                  run(() => api.deleteMilestone(m.id));
                }
              }}
            >
              Borrar
            </button>
          )}
        </header>
      )}
      <ul className="task-list">
        {group.tasks.map((t, i) => (
          <TaskRow key={t.id} task={t} tasks={allTasks} milestones={milestones} repos={repos} first={i === 0} last={i === group.tasks.length - 1} run={run} />
        ))}
      </ul>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (draft.trim() === "") return;
          const ok = await run(() => api.createTask({ projectId, milestoneId: m?.id ?? null, title: draft, body: "", repoId: null }));
          if (ok) setDraft("");
        }}
      >
        <input className="new-task" placeholder="Nueva tarea… (Enter)" value={draft} onChange={(e) => setDraft(e.target.value)} />
      </form>
    </section>
  );
}
