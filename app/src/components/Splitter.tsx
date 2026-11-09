import { useRef } from "react";
import { KEY_STEP } from "../layout";

interface Props {
  /** Altura actual del panel de arriba, en px. */
  value: number;
  /** Altura del contenedor, para `aria-valuemax`. */
  max: number;
  /** Propone una nueva altura (sin acotar: el padre la acota). */
  onChange: (top: number) => void;
  /** Fin de un arrastre o de un ajuste con teclado: momento de guardar. */
  onCommit: () => void;
  /** Doble clic: volver al tamaño por defecto. */
  onReset: () => void;
}

/** Divisor horizontal arrastrable entre el panel de arriba y las terminales. */
export function Splitter({ value, max, onChange, onCommit, onReset }: Props) {
  const drag = useRef<{ startY: number; startTop: number } | null>(null);

  return (
    <div
      className="splitter"
      role="separator"
      aria-orientation="horizontal"
      aria-label="Redimensionar terminal"
      aria-valuenow={value}
      aria-valuemin={0}
      aria-valuemax={max}
      tabIndex={0}
      title="Arrastra para redimensionar · doble clic para restablecer"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { startY: e.clientY, startTop: value };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (d) onChange(d.startTop + e.clientY - d.startY);
      }}
      onPointerUp={(e) => {
        if (!drag.current) return;
        drag.current = null;
        e.currentTarget.releasePointerCapture(e.pointerId);
        onCommit();
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
      onDoubleClick={onReset}
      onKeyDown={(e) => {
        if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
        e.preventDefault();
        onChange(value + (e.key === "ArrowDown" ? KEY_STEP : -KEY_STEP));
        onCommit();
      }}
    />
  );
}
