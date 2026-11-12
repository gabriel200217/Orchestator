import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import type { AgentInfo, Project } from "../types";

interface Props {
  agents: AgentInfo[];
  initial?: Project;
  onDone: () => void;
  onCancel: () => void;
}

export function ProjectForm({ agents, initial, onDone, onCancel }: Props) {
  const qc = useQueryClient();
  const [name, setName] = useState(initial?.name ?? "");
  const [path, setPath] = useState("");
  const [defaultAgent, setDefaultAgent] = useState(initial?.defaultAgent ?? agents[0]?.id ?? "shell");
  const [tags, setTags] = useState((initial?.tags ?? []).join(", "));

  const mutation = useMutation({
    mutationFn: async () => {
      const tagList = tags.split(",").map((t) => t.trim()).filter(Boolean);
      if (initial) return api.updateProject({ ...initial, name, defaultAgent, tags: tagList });
      return api.createProject({ name, path, defaultAgent, tags: tagList });
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["projects"] });
      onDone();
    },
  });

  return (
    <form className="form" onSubmit={(e) => { e.preventDefault(); mutation.mutate(); }}>
      <label>Nombre<input value={name} onChange={(e) => setName(e.target.value)} required /></label>
      {!initial && (
        <label>Ruta absoluta<input value={path} onChange={(e) => setPath(e.target.value)} placeholder="E:\mi-proyecto" required /></label>
      )}
      <label>
        Agente por defecto
        <select value={defaultAgent} onChange={(e) => setDefaultAgent(e.target.value)}>
          {agents.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
        </select>
      </label>
      <label>Etiquetas (separadas por coma)<input value={tags} onChange={(e) => setTags(e.target.value)} placeholder="rust, cliente-x" /></label>
      {mutation.error && <p className="error">{String(mutation.error)}</p>}
      <div className="row">
        <button type="submit" className="primary" disabled={mutation.isPending}>{initial ? "Guardar" : "Crear"}</button>
        <button type="button" onClick={onCancel}>Cancelar</button>
      </div>
    </form>
  );
}
