import { useState } from "react";

interface Props {
  initialTitle?: string;
  initialDue?: string | null;
  onSubmit: (title: string, due: string | null) => Promise<boolean>;
  onCancel: () => void;
}

export function MilestoneForm({ initialTitle = "", initialDue = null, onSubmit, onCancel }: Props) {
  const [title, setTitle] = useState(initialTitle);
  const [due, setDue] = useState(initialDue ?? "");
  return (
    <form
      className="row milestone-form"
      onSubmit={async (e) => {
        e.preventDefault();
        if (await onSubmit(title, due === "" ? null : due)) onCancel();
      }}
    >
      <input autoFocus placeholder="Título del hito" value={title} onChange={(e) => setTitle(e.target.value)} />
      <input type="date" value={due} onChange={(e) => setDue(e.target.value)} aria-label="Fecha límite" />
      <button className="primary" type="submit">Guardar</button>
      <button type="button" onClick={onCancel}>Cancelar</button>
    </form>
  );
}
