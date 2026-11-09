/** Altura mínima del panel de arriba (dashboard o proyecto), en px. */
export const MIN_TOP = 80;
/** Altura mínima reservada a las terminales, en px. */
export const MIN_BOTTOM = 150;
/** Fracción del contenedor que ocupa el panel de arriba por defecto. */
export const DEFAULT_RATIO = 0.4;
/** Paso al mover el divisor con el teclado, en px. */
export const KEY_STEP = 24;

/** Acota la altura del panel de arriba para que ningún panel desaparezca. */
export function clampSplit(top: number, container: number): number {
  return Math.round(Math.max(MIN_TOP, Math.min(top, container - MIN_BOTTOM)));
}

export function defaultSplit(container: number): number {
  return clampSplit(container * DEFAULT_RATIO, container);
}
