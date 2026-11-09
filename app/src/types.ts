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
