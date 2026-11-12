import type { TerminalTab } from "./components/TerminalPane";
import type { ReopenMode } from "./components/TerminalTabs";

/** Pestañas de un proyecto, en orden de apertura. En el Dashboard (null) no hay ninguna. */
export function visibleTabs(tabs: TerminalTab[], projectId: string | null): TerminalTab[] {
  if (projectId === null) return [];
  return tabs.filter((t) => t.projectId === projectId);
}

/** Terminales vivas (sin salir) por proyecto. Los proyectos sin vivas no aparecen. */
export function liveCounts(tabs: TerminalTab[]): Record<string, number> {
  const out: Record<string, number> = {};
  for (const t of tabs) {
    if (!t.exited) out[t.projectId] = (out[t.projectId] ?? 0) + 1;
  }
  return out;
}

/**
 * Pestaña activa de un proyecto: la recordada si sigue existiendo en él;
 * si no, la última del proyecto. En el Dashboard o sin pestañas, null.
 */
export function activeFor(
  tabs: TerminalTab[],
  activeByProject: Record<string, string>,
  projectId: string | null,
): string | null {
  const mine = visibleTabs(tabs, projectId);
  const remembered = projectId === null ? undefined : activeByProject[projectId];
  if (remembered !== undefined && mine.some((t) => t.key === remembered)) return remembered;
  return mine.at(-1)?.key ?? null;
}

export function withoutProject(tabs: TerminalTab[], projectId: string): TerminalTab[] {
  return tabs.filter((t) => t.projectId !== projectId);
}

export function liveTitle(n: number): string {
  return n === 1 ? "1 terminal en marcha" : `${n} terminales en marcha`;
}

export function archivePrompt(name: string, live: number): string {
  const base = `¿Archivar «${name}»?`;
  if (live === 0) return base;
  return live === 1 ? `${base} Se cerrará 1 terminal.` : `${base} Se cerrarán ${live} terminales.`;
}


/** Opciones al abrir una pestaña: título propio, prompt/paso del pipeline, repo o texto inicial. */
export interface OpenExtra {
  title?: string;
  prompt?: string | null;
  stepId?: string | null;
  repoId?: string | null;
  initialInput?: string | null;
}

/** `title` es el título por defecto ("Proyecto · repo · Agente"); `extra.title` lo sustituye. */
export function newTab(
  key: string,
  projectId: string,
  title: string,
  agent: { name: string; supportsResume: boolean } | undefined,
  agentId: string,
  extra: OpenExtra = {},
): TerminalTab {
  return {
    key,
    projectId,
    agentId,
    title: extra.title ?? title,
    exited: false,
    supportsResume: agent?.supportsResume ?? false,
    sessionId: null,
    resumeFrom: null,
    prompt: extra.prompt ?? null,
    stepId: extra.stepId ?? null,
    repoId: extra.repoId ?? null,
    initialInput: extra.initialInput ?? null,
  };
}

/** Reabrir = key nueva. La entrada inicial no se repite; el paso y el prompt sí. */
export function reopenedTab(tab: TerminalTab, fresh: string, mode: ReopenMode): TerminalTab {
  return {
    ...tab,
    key: fresh,
    exited: false,
    sessionId: null,
    resumeFrom: mode === "continue" ? tab.sessionId : null,
    initialInput: null,
  };
}
