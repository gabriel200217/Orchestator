import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatCost, formatDuration, formatTokens, totalTokens } from "../format";
import type { Session } from "../types";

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

export function MetricsPanel({ projectId }: { projectId: string }) {
  const time = useQuery({ queryKey: ["time", projectId], queryFn: () => api.projectTime(projectId), refetchInterval: 30_000 });
  const usage = useQuery({ queryKey: ["usage", "project", projectId], queryFn: () => api.projectUsage(projectId), refetchInterval: 30_000 });
  const sessions = useQuery({ queryKey: ["sessions", projectId], queryFn: () => api.projectSessions(projectId), refetchInterval: 30_000 });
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
      <table className="sessions">
        <thead>
          <tr><th>Inicio</th><th>Agente</th><th>Activo</th><th>Total</th><th>Tokens</th><th>Costo</th><th>Estado</th></tr>
        </thead>
        <tbody>
          {(sessions.data ?? []).map((s) => (
            <tr key={s.id}>
              <td>{new Date(s.startedAt).toLocaleString()}</td>
              <td>{s.agentId}{s.resumedFrom ? " ↻" : ""}</td>
              <td>{formatDuration(s.activeSecs)}</td>
              <td>{formatDuration(s.totalSecs)}</td>
              <td>{s.usage.messages > 0 ? formatTokens(totalTokens(s.usage)) : "—"}</td>
              <td>{s.usage.messages > 0 ? formatCost(s.usage.costUsd) : "—"}</td>
              <td>{status(s)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
