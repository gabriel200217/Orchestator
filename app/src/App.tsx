import { useState } from "react";
import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { api } from "./api";
import { ProjectSidebar } from "./components/ProjectSidebar";
import { ProjectView } from "./components/ProjectView";

const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <Shell />
    </QueryClientProvider>
  );
}

function Shell() {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const projects = useQuery({ queryKey: ["projects"], queryFn: () => api.listProjects() });
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.listAgents });
  const list = projects.data ?? [];
  const agentList = agents.data ?? [];
  const selected = list.find((p) => p.id === selectedId) ?? null;

  return (
    <div className="layout">
      <ProjectSidebar projects={list} agents={agentList} selectedId={selectedId} onSelect={setSelectedId} />
      <main className="main">
        {projects.error && <p className="error">{String(projects.error)}</p>}
        {selected ? (
          <ProjectView project={selected} agents={agentList} onArchived={() => setSelectedId(null)} />
        ) : (
          <p className="muted empty">Selecciona o crea un proyecto.</p>
        )}
      </main>
    </div>
  );
}
