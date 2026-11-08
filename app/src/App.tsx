import { useCallback, useState } from "react";
import { QueryClient, QueryClientProvider, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "./api";
import { ProjectSidebar } from "./components/ProjectSidebar";
import { ProjectView } from "./components/ProjectView";
import { TerminalTabs } from "./components/TerminalTabs";
import type { TerminalTab } from "./components/TerminalPane";
import type { ProjectDto } from "./types";

const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <Shell />
    </QueryClientProvider>
  );
}

function Shell() {
  const qc = useQueryClient();
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [tabs, setTabs] = useState<TerminalTab[]>([]);
  const [activeKey, setActiveKey] = useState<string | null>(null);

  const projects = useQuery({ queryKey: ["projects"], queryFn: () => api.listProjects() });
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.listAgents });
  const list = projects.data ?? [];
  const agentList = agents.data ?? [];
  const selected = list.find((p) => p.id === selectedId) ?? null;

  const refreshMetrics = useCallback(() => {
    qc.invalidateQueries({ queryKey: ["time"] });
    qc.invalidateQueries({ queryKey: ["sessions"] });
  }, [qc]);

  const openAgent = (project: ProjectDto, agentId: string) => {
    const agentName = agentList.find((a) => a.id === agentId)?.name ?? agentId;
    const key = crypto.randomUUID();
    setTabs((t) => [...t, { key, projectId: project.id, agentId, title: `${project.name} · ${agentName}`, exited: false }]);
    setActiveKey(key);
  };

  const closeTab = (key: string) => {
    const next = tabs.filter((x) => x.key !== key);
    setTabs(next);
    if (activeKey === key) setActiveKey(next.at(-1)?.key ?? null);
    refreshMetrics();
  };

  // Reabrir = nueva key → TerminalPane se vuelve a montar y lanza otra sesión.
  const reopenTab = (key: string) => {
    const fresh = crypto.randomUUID();
    setTabs((t) => t.map((x) => (x.key === key ? { ...x, key: fresh, exited: false } : x)));
    setActiveKey(fresh);
  };

  const onExit = useCallback((key: string) => {
    setTabs((t) => t.map((x) => (x.key === key ? { ...x, exited: true } : x)));
    refreshMetrics();
  }, [refreshMetrics]);

  return (
    <div className="layout">
      <ProjectSidebar projects={list} agents={agentList} selectedId={selectedId} onSelect={setSelectedId} />
      <main className="main">
        {projects.error && <p className="error">{String(projects.error)}</p>}
        {selected ? (
          <ProjectView key={selected.id} project={selected} agents={agentList} onOpenAgent={openAgent} onArchived={() => setSelectedId(null)} />
        ) : (
          <p className="muted empty">Selecciona o crea un proyecto.</p>
        )}
        <TerminalTabs
          tabs={tabs}
          activeKey={activeKey}
          onSelect={setActiveKey}
          onClose={closeTab}
          onReopen={reopenTab}
          onStarted={refreshMetrics}
          onExit={onExit}
        />
      </main>
    </div>
  );
}
