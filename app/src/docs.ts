import { activeRepos, multiRepo, repoName } from "./repos";
import type { RepoDto, TaskOrigin } from "./types";

/** "hace un momento", "hace 5 min", "hace 3 h", "hace 2 d" o, desde 30 días, la fecha (AAAA-MM-DD). */
export function relativeTime(iso: string, now: Date): string {
  const secs = Math.floor((now.getTime() - new Date(iso).getTime()) / 1000);
  if (secs < 60) return "hace un momento";
  const mins = Math.floor(secs / 60);
  if (mins < 60) return `hace ${mins} min`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `hace ${hours} h`;
  const days = Math.floor(hours / 24);
  if (days < 30) return `hace ${days} d`;
  return iso.slice(0, 10);
}

/** Línea bajo el título de una tarea creada por un agente; null si la creó una persona. */
export function originText(
  origin: TaskOrigin,
  createdAt: string,
  fmt: (d: Date) => string = (d) => d.toLocaleString(),
): string | null {
  return origin === "agent" ? `Creada por un agente · ${fmt(new Date(createdAt))}` : null;
}

/** Repo de un documento para la lista: solo con varios repos; "(archivado)" si ya no está activo. */
export function docRepoLabel(repos: RepoDto[], repoId: string | null): string | null {
  if (repoId === null || !multiRepo(repos)) return null;
  const archived = !activeRepos(repos).some((r) => r.id === repoId);
  return `${repoName(repos, repoId)}${archived ? " (archivado)" : ""}`;
}
