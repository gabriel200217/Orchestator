import { formatCost, formatDuration } from "../../format";
import type { Dashboard, PeriodTotals } from "../../types";

function Cell({ t }: { t: PeriodTotals }) {
  return (
    <td title={`Total: ${formatDuration(t.totalSecs)}`}>
      {formatDuration(t.activeSecs)} · {formatCost(t.costUsd)}
    </td>
  );
}

interface Props {
  dashboard: Dashboard;
  colors: Map<string, string>;
  onSelect: (projectId: string) => void;
}

export function SummaryTable({ dashboard, colors, onSelect }: Props) {
  return (
    <table className="summary">
      <thead>
        <tr>
          <th>Proyecto</th>
          <th>Hoy</th>
          <th>Semana</th>
          <th>Mes</th>
          <th>Sesiones (mes)</th>
        </tr>
      </thead>
      <tbody>
        {dashboard.projects.map((p) => {
          // Los archivados no se pueden abrir desde la lista de proyectos activos.
          const open = p.archived ? undefined : () => onSelect(p.projectId);
          return (
            <tr
              key={p.projectId}
              className={p.archived ? "archived" : "clickable"}
              tabIndex={open ? 0 : undefined}
              onClick={open}
              onKeyDown={(e) => {
                if (open && (e.key === "Enter" || e.key === " ")) {
                  e.preventDefault();
                  open();
                }
              }}
            >
              <td>
                <span className="dot" style={{ background: colors.get(p.projectId) }} />
                {p.name}
                {p.archived && <span className="muted"> (archivado)</span>}
              </td>
              <Cell t={p.today} />
              <Cell t={p.week} />
              <Cell t={p.month} />
              <td>{p.month.sessions}</td>
            </tr>
          );
        })}
      </tbody>
      <tfoot>
        <tr>
          <th>Total</th>
          <Cell t={dashboard.today} />
          <Cell t={dashboard.week} />
          <Cell t={dashboard.month} />
          <td>{dashboard.month.sessions}</td>
        </tr>
      </tfoot>
    </table>
  );
}
