import { useState } from "react";
import { formatCost, formatDuration } from "../../format";
import { formatAxis, formatDay, labelEvery, niceScale, showLabel, stackDays, type ChartMode } from "../../dashboardMath";
import type { Dashboard } from "../../types";

const W = 760;
const H = 220;
const M = { top: 8, right: 8, bottom: 24, left: 48 };

interface Props {
  dashboard: Dashboard;
  mode: ChartMode;
  colors: Map<string, string>;
  names: Map<string, string>;
}

export function DailyChart({ dashboard, mode, colors, names }: Props) {
  const [hover, setHover] = useState<number | null>(null);
  const order = dashboard.projects.map((p) => p.projectId);
  const days = stackDays(dashboard, mode, order);
  const scale = niceScale(Math.max(0, ...days.map((d) => d.total)));
  const iw = W - M.left - M.right;
  const ih = H - M.top - M.bottom;
  const slot = iw / days.length;
  const bw = Math.max(1, slot * 0.7);
  const y = (v: number) => M.top + ih - (v / scale.max) * ih;
  const every = labelEvery(days.length);
  const fmt = (v: number) => (mode === "hours" ? formatDuration(v * 3600) : formatCost(v));
  const shown = hover == null ? null : days[hover];
  const used = order.filter((id) => days.some((d) => d.segments.some((s) => s.projectId === id)));

  return (
    <div className="chart">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={mode === "hours" ? "Horas activas por día" : "Costo por día"} onMouseLeave={() => setHover(null)}>
        {scale.ticks.map((t) => (
          <g key={t}>
            <line className="grid" x1={M.left} x2={W - M.right} y1={y(t)} y2={y(t)} />
            <text className="axis" x={M.left - 6} y={y(t)} textAnchor="end" dominantBaseline="middle">
              {formatAxis(t, mode)}
            </text>
          </g>
        ))}
        {days.map((day, i) => {
          const x0 = M.left + i * slot;
          return (
            <g
              key={day.date}
              tabIndex={0}
              aria-label={`${formatDay(day.date, true)}: ${fmt(day.total)}`}
              onMouseEnter={() => setHover(i)}
              onFocus={() => setHover(i)}
              onBlur={() => setHover(null)}
            >
              <rect className="hit" x={x0} y={M.top} width={slot} height={ih} />
              {day.segments.map((s) => (
                <rect key={s.projectId} x={x0 + (slot - bw) / 2} width={bw} y={y(s.y1)} height={Math.max(0, y(s.y0) - y(s.y1))} fill={colors.get(s.projectId)} />
              ))}
              {showLabel(i, days.length, every) && (
                <text className="axis" x={x0 + slot / 2} y={H - 6} textAnchor="middle">
                  {formatDay(day.date)}
                </text>
              )}
            </g>
          );
        })}
      </svg>
      {shown && hover != null && (
        <div className="chart-tip" style={{ left: `${((M.left + (hover + 0.5) * slot) / W) * 100}%` }}>
          <strong>{formatDay(shown.date, true)}</strong>
          {[...shown.segments].reverse().map((s) => (
            <div key={s.projectId}>
              <span className="dot" style={{ background: colors.get(s.projectId) }} />
              {names.get(s.projectId)}: {fmt(s.value)}
            </div>
          ))}
          <div className="muted">Total: {fmt(shown.total)}</div>
        </div>
      )}
      <div className="legend">
        {used.map((id) => (
          <span key={id}>
            <span className="dot" style={{ background: colors.get(id) }} />
            {names.get(id)}
          </span>
        ))}
      </div>
    </div>
  );
}
