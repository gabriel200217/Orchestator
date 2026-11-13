import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { stepTabTitle } from "../../repos";
import type { OpenExtra } from "../../terminals";
import type { ProjectDto, StepView } from "../../types";
import { StepRow } from "./StepRow";
import { useStepRun } from "./useStepRun";

interface Props {
  project: ProjectDto;
  onOpenAgent: (project: ProjectDto, agentId: string, extra?: OpenExtra) => void;
}

export function PipelinePanel({ project, onOpenAgent }: Props) {
  const q = useQuery({ queryKey: ["steps", project.id], queryFn: () => api.stepsPipeline(project.id) });
  const roles = useQuery({ queryKey: ["roles", project.id], queryFn: () => api.projectRoles(project.id) });
  const { run, error } = useStepRun(project.id);

  const launch = (step: StepView) =>
    run(async () => {
      const plan = await api.prepareLaunch(step.id);
      onOpenAgent(project, plan.agentId, {
        title: stepTabTitle(project.name, project.repos, plan.repoId, step.title),
        prompt: plan.prompt,
        stepId: plan.stepId,
        // null = todo el proyecto: abre en el primer repo y ve los demás.
        repoId: plan.repoId,
      });
    });

  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  const steps = q.data.steps;

  return (
    <div className="pipeline-panel">
      {error && <p className="error">{error}</p>}
      {roles.error && <p className="error">{String(roles.error)}</p>}
      {steps.length === 0 ? (
        <div className="row">
          <span className="muted">Este proyecto aún no tiene pipeline.</span>
          <button className="primary" onClick={() => run(() => api.createDefaultPipeline(project.id))}>
            Crear pipeline por defecto
          </button>
        </div>
      ) : (
        <ol className="step-list">
          {steps.map((s) => (
            <StepRow
              key={s.id}
              projectId={project.id}
              step={s}
              steps={steps}
              repos={project.repos}
              roles={roles.data ?? []}
              run={run}
              onLaunch={launch}
            />
          ))}
        </ol>
      )}
    </div>
  );
}
