import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatDuration } from "../format";

export function ProjectTimeBadge({ projectId }: { projectId: string }) {
  const time = useQuery({ queryKey: ["time", projectId], queryFn: () => api.projectTime(projectId), refetchInterval: 30_000 });
  if (!time.data) return null;
  return (
    <span className="badge" title="Tiempo activo hoy / semana">
      {formatDuration(time.data.today.activeSecs)} · {formatDuration(time.data.week.activeSecs)}
    </span>
  );
}
