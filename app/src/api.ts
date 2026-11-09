import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AgentInfo,
  Dashboard,
  GitReport,
  NewProject,
  Project,
  ProjectDto,
  Session,
  SessionGit,
  SessionRow,
  TermEvent,
  TimeSummary,
  ToolStats,
  UsageEvent,
  UsageSummary,
  UsageTotals,
} from "./types";

export const USAGE_EVENT = "usage://recorded";

export const api = {
  listProjects: (includeArchived = false) => invoke<ProjectDto[]>("project_list", { includeArchived }),
  createProject: (input: NewProject) => invoke<Project>("project_create", { input }),
  updateProject: (project: Project) => invoke<Project>("project_update", { project }),
  archiveProject: (id: string) => invoke<void>("project_archive", { id }),
  listAgents: () => invoke<AgentInfo[]>("agent_list"),
  startSession: (
    projectId: string,
    agentId: string | null,
    resumeFrom: string | null,
    cols: number,
    rows: number,
    onEvent: Channel<TermEvent>,
  ) => invoke<Session>("session_start", { projectId, agentId, resumeFrom, cols, rows, onEvent }),
  writeSession: (id: string, data: string) => invoke<void>("session_write", { id, data }),
  resizeSession: (id: string, cols: number, rows: number) => invoke<void>("session_resize", { id, cols, rows }),
  closeSession: (id: string) => invoke<Session>("session_close", { id }),
  projectTime: (projectId: string) => invoke<TimeSummary>("project_time", { projectId }),
  projectSessions: (projectId: string) => invoke<SessionRow[]>("project_sessions", { projectId }),
  sessionUsage: (id: string) => invoke<UsageTotals>("session_usage", { id }),
  projectUsage: (projectId: string) => invoke<UsageSummary>("project_usage", { projectId }),
  dashboard: (days: number) => invoke<Dashboard>("dashboard", { days }),
  sessionTools: (id: string) => invoke<ToolStats[]>("session_tools", { id }),
  toolStats: (days: number, projectId: string | null) => invoke<ToolStats[]>("tool_stats", { days, projectId }),
  sessionGit: (projectId: string) => invoke<SessionGit[]>("session_git", { projectId }),
  gitStats: (days: number, projectId: string | null) => invoke<GitReport>("git_stats", { days, projectId }),
};

export function onUsage(handler: (e: UsageEvent) => void): Promise<UnlistenFn> {
  return listen<UsageEvent>(USAGE_EVENT, (event) => handler(event.payload));
}
