import { useState } from "react";
import { api } from "../../api";
import { blockedTitle, roleChip, STEP_LABEL, stepActions } from "../../pipeline";
import { activeRepos, multiRepo, repoName } from "../../repos";
import type { RepoDto, RoleView, StepView } from "../../types";
import { RoleEditor } from "./RoleEditor";

interface Props {
  projectId: string;
  step: StepView;
  steps: StepView[];
  repos: RepoDto[];
  roles: RoleView[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  onLaunch: (step: StepView) => void;
}

export function StepRow({ projectId, step, steps, repos, roles, run, onLaunch }: Props) {
  const [editing, setEditing] = useState(false);
  const [editingRole, setEditingRole] = useState(false);
  const [draft, setDraft] = useState(step.prompt);
  const blocked = blockedTitle(step, steps);
  const actions = stepActions(step.status);
  const active = activeRepos(repos);
  // Pasos hechos o saltados conservan un repo ya archivado.
  const archivedRepo = step.repoId !== null && !active.some((r) => r.id === step.repoId);
  const chip = roleChip(step, roles);
  const role = roles.find((r) => r.key === step.role) ?? null;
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
        {chip && (
          <span className="chip" title={`Rol: ${chip.title}`}>
            {chip.title}
            {chip.customized ? " · editado" : ""}
          </span>
        )}
        <span className="muted step-prompt" title={step.prompt}>{step.prompt}</span>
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
        {role && <button onClick={() => setEditingRole((v) => !v)}>Editar rol</button>}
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
      {editingRole && role && <RoleEditor projectId={projectId} role={role} onClose={() => setEditingRole(false)} />}
    </li>
  );
}
