export interface Project {
  id: string;
  name: string;
  defaultAgent: string;
  tags: string[];
  createdAt: string;
  archived: boolean;
  /** Las sesiones en un repo concreto también ven los demás. */
  agentsSeeAllRepos: boolean;
}
export interface Repo {
  id: string;
  projectId: string;
  name: string;
  path: string;
  position: number;
  archived: boolean;
}
export interface RepoDto extends Repo {
  /** La carpeta existe en disco. */
  exists: boolean;
}
export interface NewRepo {
  projectId: string;
  /** Vacío = el nombre de la carpeta. */
  name: string;
  path: string;
}
export interface ArchiveImpact {
  openTasks: number;
  openSteps: number;
  liveSessions: number;
}
export interface ProjectDto extends Project {
  /** Todos los repos (archivados incluidos), por posición. */
  repos: RepoDto[];
}
export interface NewProject {
  name: string;
  /** Ruta del primer repo. */
  path: string;
  defaultAgent: string;
  tags: string[];
}
export interface AgentInfo {
  id: string;
  name: string;
  supportsResume: boolean;
  hasTelemetry: boolean;
}
export interface Session {
  id: string;
  projectId: string;
  agentId: string;
  startedAt: string;
  endedAt: string | null;
  totalSecs: number;
  activeSecs: number;
  exitCode: number | null;
  resumedFrom: string | null;
  stepId: string | null;
  /** Repo usado como cwd. */
  repoId: string | null;
  /** Se lanzó viendo todos los repos del proyecto. */
  allRepos: boolean;
  /** Rol con el que se lanzó (pasos del pipeline). */
  role: RoleKey | null;
}
export interface TimeTotals {
  totalSecs: number;
  activeSecs: number;
  sessions: number;
}
export interface TimeSummary {
  today: TimeTotals;
  week: TimeTotals;
}
export interface UsageTotals {
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite5m: number;
  cacheWrite1h: number;
  costUsd: number;
  messages: number;
  unpricedMessages: number;
}
export interface UsageSummary {
  today: UsageTotals;
  week: UsageTotals;
}
export interface SessionRow extends Session {
  usage: UsageTotals;
}
export interface UsageEvent {
  sessionId: string;
  projectId: string;
}
export type TermEvent = { type: "output"; data: string } | { type: "exit"; code: number | null };
export interface PeriodTotals {
  activeSecs: number;
  totalSecs: number;
  costUsd: number;
  sessions: number;
}
export interface DayBucket {
  date: string; // "YYYY-MM-DD", día local
  projectId: string;
  activeSecs: number;
  totalSecs: number;
  costUsd: number;
}
export interface ProjectSummary {
  projectId: string;
  name: string;
  archived: boolean;
  today: PeriodTotals;
  week: PeriodTotals;
  month: PeriodTotals;
  progress: Progress;
}
export interface Dashboard {
  from: string;
  to: string;
  days: DayBucket[];
  projects: ProjectSummary[];
  today: PeriodTotals;
  week: PeriodTotals;
  month: PeriodTotals;
}
export interface ToolStats {
  name: string;
  server: string | null;
  detail: string | null;
  calls: number;
  errors: number;
  unfinished: number;
  totalMs: number;
  avgMs: number;
}
export interface LineDelta {
  files: number;
  added: number;
  removed: number;
}
export interface GitTotals {
  commits: number;
  files: number;
  added: number;
  removed: number;
}
export interface GitStats extends GitTotals {
  authorName: string;
  authorEmail: string;
}
export interface SessionGit {
  sessionId: string;
  hasRepo: boolean;
  commits: GitStats[];
  pending: LineDelta | null;
}
export interface RepoGit extends GitTotals {
  repoId: string;
  name: string;
}
export interface ProjectGit extends GitTotals {
  projectId: string;
  name: string;
  /** Repos con commits en el rango. */
  repos: RepoGit[];
}
export interface ProjectGitError {
  projectId: string;
  name: string;
  message: string;
}
export interface GitReport {
  byProject: ProjectGit[];
  byAuthor: GitStats[];
  withoutRepo: number;
  errors: ProjectGitError[];
}
export type TaskStatus = "backlog" | "needs_info" | "ready" | "in_progress" | "review" | "done" | "wontfix";
export type Assignee = "agent" | "human";
export type TaskOrigin = "manual" | "agent";
export interface Progress {
  done: number;
  counted: number;
}
export interface Milestone {
  id: string;
  projectId: string;
  title: string;
  due: string | null; // "YYYY-MM-DD"
  createdAt: string;
}
export interface MilestoneView extends Milestone {
  progress: Progress;
  overdue: boolean;
}
export interface Task {
  id: string;
  projectId: string;
  milestoneId: string | null;
  title: string;
  body: string;
  status: TaskStatus;
  assignee: Assignee | null;
  position: number;
  createdAt: string;
  doneAt: string | null;
  /** null = todo el proyecto. */
  repoId: string | null;
  origin: TaskOrigin;
  /** Sesión del agente que la creó. */
  createdBySession: string | null;
}
export interface TaskView extends Task {
  dependsOn: string[];
  blockedBy: string[];
  commentCount: number;
}
export interface ProjectTasks {
  milestones: MilestoneView[];
  tasks: TaskView[];
  progress: Progress;
}
export interface NewTask {
  projectId: string;
  milestoneId: string | null;
  title: string;
  body: string;
  repoId: string | null;
}
export interface TaskPatch {
  id: string;
  title: string;
  body: string;
  milestoneId: string | null;
  assignee: Assignee | null;
  repoId: string | null;
}
export interface NewMilestone {
  projectId: string;
  title: string;
  due: string | null;
}
export interface MilestonePatch {
  id: string;
  title: string;
  due: string | null;
}
export interface TasksEvent {
  projectId: string;
}

export type StepStatus = "pending" | "in_progress" | "review" | "done" | "skipped";
export interface Step {
  id: string;
  projectId: string;
  key: string;
  title: string;
  prompt: string;
  agentId: string;
  status: StepStatus;
  position: number;
  lastSessionId: string | null;
  updatedAt: string;
  /** null = todo el proyecto. */
  repoId: string | null;
  /** null = paso sin rol. */
  role: RoleKey | null;
}
export interface StepView extends Step {
  /** Dependencias todavía no hechas ni saltadas. */
  blockedBy: string[];
}
export interface ProjectPipeline {
  steps: StepView[];
}
export interface LaunchPlan {
  stepId: string;
  projectId: string;
  agentId: string;
  prompt: string;
  /** null = todo el proyecto. */
  repoId: string | null;
}
export interface StepsEvent {
  projectId: string;
}
export type Author = "human" | "agent";
export interface TaskComment {
  id: string;
  taskId: string;
  author: Author;
  sessionId: string | null;
  body: string;
  createdAt: string;
}
export interface DocSummary {
  id: string;
  /** null = todo el proyecto. */
  repoId: string | null;
  title: string;
  /** Sesión que lo creó; null = una persona. */
  sessionId: string | null;
  updatedAt: string;
}
export interface Doc extends DocSummary {
  projectId: string;
  body: string;
  createdAt: string;
}
export interface DocsEvent {
  projectId: string;
}
export type RoleKey = "interview" | "research" | "spec" | "tickets" | "implement" | "review" | "pr" | "triage";
export interface RoleView {
  key: RoleKey;
  title: string;
  /** Skills de mattpocock/skills de las que se adaptó. */
  source: string;
  initialPrompt: string;
  /** Las del proyecto si las editó; si no, las del catálogo. */
  body: string;
  customized: boolean;
}
