import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatDuration } from "../format";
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
  const sessions = useQuery({ queryKey: ["sessions", projectId], queryFn: () => api.projectSessions(projectId), refetchInterval: 30_000 });
  const t = time.data;

  return (
    <section className="metrics">
      <div className="stats">
        <Stat label="Hoy · activo" value={formatDuration(t?.today.activeSecs ?? 0)} />
        <Stat label="Hoy · total" value={formatDuration(t?.today.totalSecs ?? 0)} />
        <Stat label="Semana · activo" value={formatDuration(t?.week.activeSecs ?? 0)} />
        <Stat label="Semana · total" value={formatDuration(t?.week.totalSecs ?? 0)} />
        <Stat label="Sesiones (semana)" value={String(t?.week.sessions ?? 0)} />
      </div>
      {(time.error || sessions.error) && <p className="error">{String(time.error ?? sessions.error)}</p>}
      <table className="sessions">
        <thead>
          <tr><th>Inicio</th><th>Agente</th><th>Activo</th><th>Total</th><th>Estado</th></tr>
        </thead>
        <tbody>
          {(sessions.data ?? []).map((s) => (
            <tr key={s.id}>
              <td>{new Date(s.startedAt).toLocaleString()}</td>
              <td>{s.agentId}</td>
              <td>{formatDuration(s.activeSecs)}</td>
              <td>{formatDuration(s.totalSecs)}</td>
              <td>{status(s)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
