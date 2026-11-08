import { Channel, invoke } from "@tauri-apps/api/core";
import type { AgentInfo, NewProject, Project, ProjectDto, Session, TermEvent, TimeSummary } from "./types";

// Contrato completo con el backend. Los comandos de sesión (Task 11) y
// métricas (Task 12) se registran en Rust en esas tasks.
export const api = {
  listProjects: (includeArchived = false) => invoke<ProjectDto[]>("project_list", { includeArchived }),
  createProject: (input: NewProject) => invoke<Project>("project_create", { input }),
  updateProject: (project: Project) => invoke<Project>("project_update", { project }),
  archiveProject: (id: string) => invoke<void>("project_archive", { id }),
  listAgents: () => invoke<AgentInfo[]>("agent_list"),
  startSession: (projectId: string, agentId: string | null, cols: number, rows: number, onEvent: Channel<TermEvent>) =>
    invoke<Session>("session_start", { projectId, agentId, cols, rows, onEvent }),
  writeSession: (id: string, data: string) => invoke<void>("session_write", { id, data }),
  resizeSession: (id: string, cols: number, rows: number) => invoke<void>("session_resize", { id, cols, rows }),
  closeSession: (id: string) => invoke<Session>("session_close", { id }),
  projectTime: (projectId: string) => invoke<TimeSummary>("project_time", { projectId }),
  projectSessions: (projectId: string) => invoke<Session[]>("project_sessions", { projectId }),
};
