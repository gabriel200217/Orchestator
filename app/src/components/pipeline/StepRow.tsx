import { useState } from "react";
import { api } from "../../api";
import { blockedTitle, STEP_LABEL, stepActions } from "../../pipeline";
import { activeRepos, multiRepo, repoName } from "../../repos";
import type { RepoDto, StepView } from "../../types";

interface Props {
  step: StepView;
  steps: StepView[];
  repos: RepoDto[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  onLaunch: (step: StepView) => void;
}

export function StepRow({ step, steps, repos, run, onLaunch }: Props) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(step.prompt);
  const blocked = blockedTitle(step, steps);
  const actions = stepActions(step.status);
  const active = activeRepos(repos);
  // Pasos hechos o saltados conservan un repo ya archivado.
  const archivedRepo = step.repoId !== null && !active.some((r) => r.id === step.repoId);
  return (
    <li className={`step-row status-${step.status}`}>
      <div className="row">
        <span className="step-num">{step.position + 1}</span>
        <strong>{step.title}</strong>
        {blocked && <span title={blocked}>🔒</span>}
        {multiRepo(repos) && (
          <select
            aria-label="Repo del paso"
            value={step.repoId ?? ""}
            disabled={step.status === "in_progress"}
            onChange={(e) => run(() => api.setStepRepo(step.id, e.target.value === "" ? null : e.target.value))}
          >
            <option value="">Todo el proyecto</option>
            {active.map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
            {archivedRepo && step.repoId && <option value={step.repoId}>{repoName(repos, step.repoId)} (archivado)</option>}
          </select>
        )}
        <span className="chip">{STEP_LABEL[step.status]}</span>
        <code className="step-prompt">{step.prompt}</code>
        <span className="spacer" />
        {actions.includes("launch") && (
          <button className="primary" disabled={blocked !== null} onClick={() => onLaunch(step)}>Lanzar</button>
        )}
        {actions.includes("done") && (
          <button className="primary" onClick={() => run(() => api.markStepDone(step.id))}>Hecho</button>
        )}
        {actions.includes("relaunch") && <button onClick={() => onLaunch(step)}>Relanzar</button>}
        {actions.includes("skip") && <button onClick={() => run(() => api.skipStep(step.id))}>Saltar</button>}
        {actions.includes("unskip") && <button onClick={() => run(() => api.unskipStep(step.id))}>Recuperar</button>}
        {actions.includes("edit") && (
          <button
            onClick={() => {
              setDraft(step.prompt);
              setEditing((v) => !v);
            }}
          >
            Editar prompt
          </button>
        )}
      </div>
      {editing && (
        <form
          className="row step-editor"
          onSubmit={async (e) => {
            e.preventDefault();
            if (await run(() => api.setStepPrompt(step.id, draft))) setEditing(false);
          }}
        >
          <input autoFocus value={draft} onChange={(e) => setDraft(e.target.value)} aria-label="Prompt inicial" />
          <button className="primary" type="submit">Guardar</button>
          <button type="button" onClick={() => setEditing(false)}>Cancelar</button>
        </form>
      )}
    </li>
  );
}
