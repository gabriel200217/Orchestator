import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AgentInfo,
  ArchiveImpact,
  Dashboard,
  Doc,
  DocSummary,
  DocsEvent,
  GitReport,
  LaunchPlan,
  Milestone,
  MilestonePatch,
  NewMilestone,
  NewTask,
  NewProject,
  NewRepo,
  Project,
  ProjectDto,
  ProjectPipeline,
  ProjectTasks,
  Repo,
  RoleKey,
  RoleView,
  Session,
  SessionGit,
  SessionRow,
  Step,
  StepsEvent,
  Task,
  TaskComment,
  TaskPatch,
  TaskStatus,
  TasksEvent,
  TermEvent,
  TimeSummary,
  ToolStats,
  UsageEvent,
  UsageSummary,
  UsageTotals,
} from "./types";

export const USAGE_EVENT = "usage://recorded";
export const TASKS_EVENT = "tasks://changed";
export const STEPS_EVENT = "steps://changed";
export const DOCS_EVENT = "docs://changed";

export const api = {
  listProjects: (includeArchived = false) => invoke<ProjectDto[]>("project_list", { includeArchived }),
  createProject: (input: NewProject) => invoke<Project>("project_create", { input }),
  updateProject: (project: Project) => invoke<Project>("project_update", { project }),
  archiveProject: (id: string) => invoke<void>("project_archive", { id }),
  setSeeAllRepos: (id: string, value: boolean) => invoke<Project>("project_set_see_all_repos", { id, value }),
  addRepo: (input: NewRepo) => invoke<Repo>("repo_add", { input }),
  renameRepo: (id: string, name: string) => invoke<Repo>("repo_rename", { id, name }),
  moveRepo: (id: string, direction: "up" | "down") => invoke<void>("repo_move", { id, direction }),
  repoArchiveImpact: (id: string) => invoke<ArchiveImpact>("repo_archive_impact", { id }),
  archiveRepo: (id: string) => invoke<void>("repo_archive", { id }),
  restoreRepo: (id: string) => invoke<Repo>("repo_restore", { id }),
  listAgents: () => invoke<AgentInfo[]>("agent_list"),
  startSession: (
    projectId: string,
    agentId: string | null,
    resumeFrom: string | null,
    prompt: string | null,
    stepId: string | null,
    repoId: string | null,
    cols: number,
    rows: number,
    onEvent: Channel<TermEvent>,
  ) =>
    invoke<Session>("session_start", { projectId, agentId, resumeFrom, prompt, stepId, repoId, cols, rows, onEvent }),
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
  gitStats: (days: number, projectId: string | null, repoId: string | null = null) =>
    invoke<GitReport>("git_stats", { days, projectId, repoId }),
  projectTasks: (projectId: string) => invoke<ProjectTasks>("project_tasks", { projectId }),
  createMilestone: (input: NewMilestone) => invoke<Milestone>("milestone_create", { input }),
  updateMilestone: (patch: MilestonePatch) => invoke<Milestone>("milestone_update", { patch }),
  deleteMilestone: (id: string) => invoke<void>("milestone_delete", { id }),
  createTask: (input: NewTask) => invoke<Task>("task_create", { input }),
  updateTask: (patch: TaskPatch) => invoke<Task>("task_update", { patch }),
  moveTask: (id: string, direction: "up" | "down") => invoke<void>("task_move", { id, direction }),
  setTaskStatus: (id: string, status: TaskStatus) => invoke<Task>("task_set_status", { id, status }),
  deleteTask: (id: string) => invoke<void>("task_delete", { id }),
  addDep: (taskId: string, blockedBy: string) => invoke<void>("task_dep_add", { taskId, blockedBy }),
  removeDep: (taskId: string, blockedBy: string) => invoke<void>("task_dep_remove", { taskId, blockedBy }),
  taskComments: (taskId: string) => invoke<TaskComment[]>("task_comments", { taskId }),
  addTaskComment: (taskId: string, body: string) => invoke<TaskComment>("task_comment_add", { taskId, body }),
  projectDocs: (projectId: string) => invoke<DocSummary[]>("project_docs", { projectId }),
  getDoc: (id: string) => invoke<Doc>("doc_get", { id }),
  deleteDoc: (id: string) => invoke<void>("doc_delete", { id }),
  stepsPipeline: (projectId: string) => invoke<ProjectPipeline>("steps_pipeline", { projectId }),
  createDefaultPipeline: (projectId: string) => invoke<ProjectPipeline>("steps_create_default", { projectId }),
  prepareLaunch: (id: string) => invoke<LaunchPlan>("step_prepare_launch", { id }),
  setStepPrompt: (id: string, prompt: string) => invoke<Step>("step_set_prompt", { id, prompt }),
  setStepRepo: (id: string, repoId: string | null) => invoke<Step>("step_set_repo", { id, repoId }),
  markStepDone: (id: string) => invoke<Step>("step_mark_done", { id }),
  skipStep: (id: string) => invoke<Step>("step_skip", { id }),
  unskipStep: (id: string) => invoke<Step>("step_unskip", { id }),
  projectRoles: (projectId: string) => invoke<RoleView[]>("project_roles", { projectId }),
  setRole: (projectId: string, role: RoleKey, body: string) => invoke<RoleView>("role_set", { projectId, role, body }),
  resetRole: (projectId: string, role: RoleKey) => invoke<RoleView>("role_reset", { projectId, role }),
};

export function onUsage(handler: (e: UsageEvent) => void): Promise<UnlistenFn> {
  return listen<UsageEvent>(USAGE_EVENT, (event) => handler(event.payload));
}

export function onTasksChanged(handler: (e: TasksEvent) => void): Promise<UnlistenFn> {
  return listen<TasksEvent>(TASKS_EVENT, (event) => handler(event.payload));
}

export function onStepsChanged(handler: (e: StepsEvent) => void): Promise<UnlistenFn> {
  return listen<StepsEvent>(STEPS_EVENT, (event) => handler(event.payload));
}

export function onDocsChanged(handler: (e: DocsEvent) => void): Promise<UnlistenFn> {
  return listen<DocsEvent>(DOCS_EVENT, (event) => handler(event.payload));
}
