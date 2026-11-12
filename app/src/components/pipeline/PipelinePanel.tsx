import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { INSTALL_COMMAND } from "../../pipeline";
import { stepTabTitle } from "../../repos";
import type { OpenExtra } from "../../terminals";
import type { ProjectDto, StepView } from "../../types";
import { SkillsBanner } from "./SkillsBanner";
import { StepRow } from "./StepRow";
import { useStepRun } from "./useStepRun";

interface Props {
  project: ProjectDto;
  onOpenAgent: (project: ProjectDto, agentId: string, extra?: OpenExtra) => void;
}

export function PipelinePanel({ project, onOpenAgent }: Props) {
  const q = useQuery({ queryKey: ["steps", project.id], queryFn: () => api.stepsPipeline(project.id) });
  const { run, error } = useStepRun(project.id);

  const install = () =>
    onOpenAgent(project, "shell", {
      title: `${project.name} · Instalar skills`,
      initialInput: `${INSTALL_COMMAND}\r`,
    });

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
      <SkillsBanner projectId={project.id} onInstall={install} />
      {error && <p className="error">{error}</p>}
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
            <StepRow key={s.id} step={s} steps={steps} repos={project.repos} run={run} onLaunch={launch} />
          ))}
        </ol>
      )}
    </div>
  );
}
