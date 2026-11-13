import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api } from "../../api";
import type { RoleView } from "../../types";

interface Props {
  projectId: string;
  role: RoleView;
  onClose: () => void;
}

export function RoleEditor({ projectId, role, onClose }: Props) {
  const qc = useQueryClient();
  const [draft, setDraft] = useState(role.body);
  const [error, setError] = useState<string | null>(null);

  const apply = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      await qc.invalidateQueries({ queryKey: ["roles", projectId] });
      onClose();
    } catch (e) {
      setError(String(e));
    }
  };

  const restore = () => {
    if (confirm(`¿Restaurar las instrucciones originales del rol «${role.title}»?`)) {
      apply(() => api.resetRole(projectId, role.key));
    }
  };

  return (
    <div className="role-editor">
      <p className="muted">Se aplica a todos los pasos con el rol «{role.title}» de este proyecto.</p>
      <textarea
        rows={18}
        value={draft}
        spellCheck={false}
        onChange={(e) => setDraft(e.target.value)}
        aria-label={`Instrucciones del rol ${role.title}`}
      />
      <p className="muted">Adaptado de mattpocock/skills (MIT) · {role.source}</p>
      <div className="row">
        <button className="primary" disabled={draft.trim() === ""} onClick={() => apply(() => api.setRole(projectId, role.key, draft))}>
          Guardar
        </button>
        {role.customized && <button onClick={restore}>Restaurar original</button>}
        <button onClick={onClose}>Cancelar</button>
        {error && <span className="error">{error}</span>}
      </div>
    </div>
  );
}
