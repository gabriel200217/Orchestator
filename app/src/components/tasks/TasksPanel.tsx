import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { loadPref, savePref } from "../../prefs";
import { groupByMilestone } from "../../tasks";
import { MilestoneForm } from "./MilestoneForm";
import { MilestoneGroup } from "./MilestoneGroup";
import { ProgressBar } from "./ProgressBar";
import { useRun } from "./useRun";

const HIDE_KEY = "tasks.hideClosed";

export function TasksPanel({ projectId }: { projectId: string }) {
  const q = useQuery({ queryKey: ["tasks", projectId], queryFn: () => api.projectTasks(projectId) });
  const { run, error } = useRun(projectId);
  const [hide, setHide] = useState(() => loadPref(HIDE_KEY, ["0", "1"] as const, "0") === "1");
  const [adding, setAdding] = useState(false);

  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  const data = q.data;

  return (
    <div className="tasks-panel">
      <header className="row tasks-header">
        <strong>Avance</strong>
        <ProgressBar progress={data.progress} />
        <span className="spacer" />
        <label className="row">
          <input
            type="checkbox"
            checked={hide}
            onChange={(e) => {
              setHide(e.target.checked);
              savePref(HIDE_KEY, e.target.checked ? "1" : "0");
            }}
          />
          Ocultar terminadas
        </label>
        <button onClick={() => setAdding(true)}>+ Hito</button>
      </header>
      {adding && (
        <MilestoneForm
          onSubmit={(title, due) => run(() => api.createMilestone({ projectId, title, due }))}
          onCancel={() => setAdding(false)}
        />
      )}
      {error && <p className="error">{error}</p>}
      {groupByMilestone(data, hide).map((g) => (
        <MilestoneGroup
          key={g.milestone?.id ?? "none"}
          projectId={projectId}
          group={g}
          allTasks={data.tasks}
          milestones={data.milestones}
          run={run}
        />
      ))}
    </div>
  );
}
