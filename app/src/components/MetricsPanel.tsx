import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatCost, formatDuration, formatTokens, totalTokens } from "../format";
import { formatGitCell } from "../git";
import { multiRepo, repoName } from "../repos";
import type { RepoDto, Session, SessionGit, SessionRow } from "../types";
import { GitPanel } from "./GitPanel";
import { ToolTable } from "./ToolTable";

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="stat">
      <div className="label">{label}</div>
      <div className="value">{value}</div>
    </div>
  );
}

function status(s: Session): string {
  if (!s.endedAt) return "en curso";
  return s.exitCode == null ? "cerrada" : `salió (${s.exitCode})`;
}

export function MetricsPanel({ projectId, repos }: { projectId: string; repos: RepoDto[] }) {
  const time = useQuery({ queryKey: ["time", projectId], queryFn: () => api.projectTime(projectId), refetchInterval: 30_000 });
  const usage = useQuery({ queryKey: ["usage", "project", projectId], queryFn: () => api.projectUsage(projectId), refetchInterval: 30_000 });
  const sessions = useQuery({ queryKey: ["sessions", projectId], queryFn: () => api.projectSessions(projectId), refetchInterval: 30_000 });
  const git = useQuery({ queryKey: ["git", "sessions", projectId], queryFn: () => api.sessionGit(projectId), refetchInterval: 30_000 });
  const gitById = new Map((git.data ?? []).map((g) => [g.sessionId, g]));
  const showGit = (git.data ?? []).some((g) => g.hasRepo);
  const showRepo = multiRepo(repos);
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.listAgents });
  const withTelemetry = new Set((agents.data ?? []).filter((a) => a.hasTelemetry).map((a) => a.id));
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (id: string) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const t = time.data;
  const u = usage.data;
  const error = time.error ?? usage.error ?? sessions.error;

  return (
    <section className="metrics">
      <div className="stats">
        <Stat label="Hoy · activo" value={formatDuration(t?.today.activeSecs ?? 0)} />
        <Stat label="Hoy · total" value={formatDuration(t?.today.totalSecs ?? 0)} />
        <Stat label="Hoy · tokens" value={formatTokens(u ? totalTokens(u.today) : 0)} />
        <Stat label="Hoy · costo" value={formatCost(u?.today.costUsd ?? 0)} />
        <Stat label="Semana · activo" value={formatDuration(t?.week.activeSecs ?? 0)} />
        <Stat label="Semana · total" value={formatDuration(t?.week.totalSecs ?? 0)} />
        <Stat label="Semana · tokens" value={formatTokens(u ? totalTokens(u.week) : 0)} />
        <Stat label="Semana · costo" value={formatCost(u?.week.costUsd ?? 0)} />
        <Stat label="Sesiones (semana)" value={String(t?.week.sessions ?? 0)} />
      </div>
      {u && u.week.unpricedMessages > 0 && (
        <p className="warn-text">Precio desconocido en {u.week.unpricedMessages} mensaje(s) esta semana: revisa pricing.toml.</p>
      )}
      {error && <p className="error">{String(error)}</p>}
      <GitPanel projectId={projectId} repos={repos} />
      <table className="sessions">
        <thead>
          <tr><th aria-label="Herramientas" /><th>Inicio</th><th>Agente</th>{showRepo && <th>Repo</th>}<th>Activo</th><th>Total</th><th>Tokens</th><th>Costo</th>{showGit && <th>Git</th>}<th>Estado</th></tr>
        </thead>
        <tbody>
          {(sessions.data ?? []).map((s) => (
            <SessionRows key={s.id} s={s} git={gitById.get(s.id)} showGit={showGit} repos={showRepo ? repos : null} expandable={withTelemetry.has(s.agentId)} open={open.has(s.id)} onToggle={() => toggle(s.id)} />
          ))}
        </tbody>
      </table>
    </section>
  );
}

function SessionTools({ id }: { id: string }) {
  const q = useQuery({ queryKey: ["tools", "session", id], queryFn: () => api.sessionTools(id) });
  if (q.isPending) return <p className="muted">Cargando…</p>;
  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (q.data.length === 0) return <p className="muted">Sin llamadas a herramientas.</p>;
  return <ToolTable stats={q.data} />;
}

interface RowsProps {
  s: SessionRow;
  git: SessionGit | undefined;
  showGit: boolean;
  /** Repos del proyecto si se muestra la columna Repo; null si no. */
  repos: RepoDto[] | null;
  expandable: boolean;
  open: boolean;
  onToggle: () => void;
}

function SessionRows({ s, git, showGit, repos, expandable, open, onToggle }: RowsProps) {
  const cell = formatGitCell(git);
  return (
    <>
      <tr>
        <td>
          {expandable && (
            <button className="expand" aria-expanded={open} aria-label={open ? "Ocultar herramientas" : "Ver herramientas"} onClick={onToggle}>
              {open ? "▾" : "▸"}
            </button>
          )}
        </td>
        <td>{new Date(s.startedAt).toLocaleString()}</td>
        <td>{s.agentId}{s.resumedFrom ? " ↻" : ""}</td>
        {repos && <td>{s.allRepos ? "Todos" : repoName(repos, s.repoId)}</td>}
        <td>{formatDuration(s.activeSecs)}</td>
        <td>{formatDuration(s.totalSecs)}</td>
        <td>{s.usage.messages > 0 ? formatTokens(totalTokens(s.usage)) : "—"}</td>
        <td>{s.usage.messages > 0 ? formatCost(s.usage.costUsd) : "—"}</td>
        {showGit && <td title={cell.title}>{cell.text}</td>}
        <td>{status(s)}</td>
      </tr>
      {open && (
        <tr className="tools-row">
          <td colSpan={8 + (showGit ? 1 : 0) + (repos ? 1 : 0)}>
            <SessionTools id={s.id} />
          </td>
        </tr>
      )}
    </>
  );
}
