/** Preferencias por equipo en localStorage; si no hay almacenamiento, se usa el valor por defecto. */
export function loadPref<T extends string | number>(key: string, allowed: readonly T[], fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return allowed.find((a) => String(a) === raw) ?? fallback;
  } catch {
    return fallback;
  }
}

export function savePref(key: string, value: string | number) {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // Preferencia opcional: sin almacenamiento simplemente no se recuerda.
  }
}
