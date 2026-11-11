import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";

export function SkillsBanner({ projectId, onInstall }: { projectId: string; onInstall: () => void }) {
  const q = useQuery({ queryKey: ["skills", projectId], queryFn: () => api.skillsStatus(projectId) });
  if (!q.data || q.data.plugin) return null;
  return (
    <div className="banner row">
      <span>mattpocock/skills no está instalado.</span>
      <span className="spacer" />
      <button className="primary" onClick={onInstall}>Instalar</button>
    </div>
  );
}
