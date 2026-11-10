import { useState } from "react";
import { api } from "../../api";
import { STATUSES, STATUS_LABEL, isClosed } from "../../tasks";
import type { MilestoneView, TaskStatus, TaskView } from "../../types";
import { TaskEditor } from "./TaskEditor";

interface Props {
  task: TaskView;
  tasks: TaskView[];
  milestones: MilestoneView[];
  first: boolean;
  last: boolean;
  run: (action: () => Promise<unknown>) => Promise<boolean>;
}

export function TaskRow({ task, tasks, milestones, first, last, run }: Props) {
  const [editing, setEditing] = useState(false);
  const titles = task.blockedBy.map((id) => tasks.find((t) => t.id === id)?.title ?? id);
  return (
    <li className={`task-row${isClosed(task.status) ? " closed" : ""}`}>
      <div className="row">
        <button className="link task-title" onClick={() => setEditing((v) => !v)}>{task.title}</button>
        {task.blockedBy.length > 0 && <span title={`Bloqueada por: ${titles.join(", ")}`}>🔒</span>}
        {task.assignee && <span className="chip" title={task.assignee === "agent" ? "Agente" : "Humano"}>{task.assignee === "agent" ? "🤖" : "👤"}</span>}
        <span className="spacer" />
        <select
          value={task.status}
          aria-label="Estado"
          onChange={(e) => run(() => api.setTaskStatus(task.id, e.target.value as TaskStatus))}
        >
          {STATUSES.map((s) => <option key={s} value={s}>{STATUS_LABEL[s]}</option>)}
        </select>
        <button aria-label="Subir" disabled={first} onClick={() => run(() => api.moveTask(task.id, "up"))}>↑</button>
        <button aria-label="Bajar" disabled={last} onClick={() => run(() => api.moveTask(task.id, "down"))}>↓</button>
      </div>
      {editing && <TaskEditor task={task} tasks={tasks} milestones={milestones} run={run} onClose={() => setEditing(false)} />}
    </li>
  );
}
