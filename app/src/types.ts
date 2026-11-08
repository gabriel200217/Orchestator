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
export type TermEvent = { type: "output"; data: string } | { type: "exit"; code: number | null };
