import type { ArchiveImpact, RepoDto } from "./types";

/** Repos no archivados, por posición. No modifica la lista recibida. */
export function activeRepos(repos: RepoDto[]): RepoDto[] {
  return repos.filter((r) => !r.archived).sort((a, b) => a.position - b.position);
}

/** El primer repo activo: donde se abre lo que no elige repo. */
export function defaultRepo(repos: RepoDto[]): RepoDto | undefined {
  return activeRepos(repos)[0];
}

/** Más de un repo activo: la UI muestra selectores y columnas de repo. */
export function multiRepo(repos: RepoDto[]): boolean {
  return activeRepos(repos).length > 1;
}

/** null → "Todo el proyecto"; un id desconocido → "—". Incluye archivados. */
export function repoName(repos: RepoDto[], id: string | null): string {
  if (id === null) return "Todo el proyecto";
  return repos.find((r) => r.id === id)?.name ?? "—";
}

/** "Proyecto · repo · Agente" con varios repos; "Proyecto · Agente" con uno. */
export function tabTitle(projectName: string, repos: RepoDto[], repoId: string | null, agentName: string): string {
  if (!multiRepo(repos)) return `${projectName} · ${agentName}`;
  const repo = repoId === null ? defaultRepo(repos) : repos.find((r) => r.id === repoId);
  return `${projectName} · ${repo?.name ?? "—"} · ${agentName}`;
}

/** "Proyecto · repo · Paso" si el paso tiene repo y hay varios; si no, "Proyecto · Paso". */
export function stepTabTitle(projectName: string, repos: RepoDto[], repoId: string | null, stepTitle: string): string {
  if (repoId === null || !multiRepo(repos)) return `${projectName} · ${stepTitle}`;
  return `${projectName} · ${repoName(repos, repoId)} · ${stepTitle}`;
}

/** El filtro por repo si sigue siendo válido (varios repos y ese activo); si no, null = todos. */
export function activeRepoFilter(repos: RepoDto[], repoId: string | null): string | null {
  if (repoId === null || !multiRepo(repos)) return null;
  return activeRepos(repos).some((r) => r.id === repoId) ? repoId : null;
}

/** Texto para confirmar un archivado: qué tareas y pasos se quedan sin repo. */
export function archiveImpactText(i: ArchiveImpact): string {
  const parts: string[] = [];
  if (i.openTasks > 0) parts.push(`${i.openTasks} tarea${i.openTasks === 1 ? "" : "s"}`);
  if (i.openSteps > 0) parts.push(`${i.openSteps} paso${i.openSteps === 1 ? "" : "s"}`);
  if (parts.length === 0) return "";
  const one = i.openTasks + i.openSteps === 1;
  return `${parts.join(" y ")} ${one ? "pasará" : "pasarán"} a Sin repo.`;
}
