import { useState } from "react";
import { errorRate, formatMs, sortStats, toolLabel, type ToolSortKey } from "../tools";
import type { ToolStats } from "../types";

interface Props {
  stats: ToolStats[];
  limit?: number;
}

export function ToolTable({ stats, limit }: Props) {
  const [sort, setSort] = useState<ToolSortKey>("calls");
  const [showAll, setShowAll] = useState(false);
  const sorted = sortStats(stats, sort);
  const shown = limit && !showAll ? sorted.slice(0, limit) : sorted;

  const head = (key: ToolSortKey, label: string) => (
    <th>
      <button className="th-sort" aria-pressed={sort === key} onClick={() => setSort(key)}>
        {label}
        {sort === key ? " ▾" : ""}
      </button>
    </th>
  );

  return (
    <div className="tool-table">
      <table className="tools">
        <thead>
          <tr>
            <th>Herramienta</th>
            {head("calls", "Llamadas")}
            {head("errors", "Errores")}
            <th>Sin resultado</th>
            <th>Duración media</th>
            {head("totalMs", "Tiempo total")}
          </tr>
        </thead>
        <tbody>
          {shown.map((t) => (
            <tr key={toolLabel(t)}>
              <td>{toolLabel(t)}</td>
              <td>{t.calls}</td>
              <td className={t.errors > 0 ? "warn-text" : ""} title={`${(errorRate(t) * 100).toFixed(1)}% de las llamadas con resultado`}>
                {t.errors}
              </td>
              <td>{t.unfinished}</td>
              <td>{formatMs(t.avgMs)}</td>
              <td>{formatMs(t.totalMs)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {limit != null && !showAll && sorted.length > limit && (
        <button className="show-all" onClick={() => setShowAll(true)}>
          Ver todas ({sorted.length})
        </button>
      )}
    </div>
  );
}
