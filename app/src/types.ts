export interface Project {
  id: string;
  name: string;
  path: string;
  defaultAgent: string;
  tags: string[];
  createdAt: string;
  archived: boolean;
}
export interface ProjectDto extends Project {
  pathExists: boolean;
}
export interface NewProject {
  name: string;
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
export interface ProjectGit extends GitTotals {
  projectId: string;
  name: string;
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
