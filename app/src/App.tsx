import { useCallback, useEffect, useRef, useState } from "react";
import { QueryClient, QueryClientProvider, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, onTasksChanged, onUsage } from "./api";
import { Dashboard } from "./components/dashboard/Dashboard";
import { Splitter } from "./components/Splitter";
import { clampSplit, defaultSplit } from "./layout";
import { ProjectSidebar } from "./components/ProjectSidebar";
import { ProjectView } from "./components/ProjectView";
import { TerminalTabs, type ReopenMode } from "./components/TerminalTabs";
import type { TerminalTab } from "./components/TerminalPane";
import type { ProjectDto, Session } from "./types";

const SPLIT_KEY = "layout.split";

function loadSplit(): number | null {
  try {
    const n = Number(localStorage.getItem(SPLIT_KEY));
    return Number.isFinite(n) && n > 0 ? n : null;
  } catch {
    return null;
  }
}

function saveSplit(value: number | null) {
  try {
    if (value == null) localStorage.removeItem(SPLIT_KEY);
    else localStorage.setItem(SPLIT_KEY, String(value));
  } catch {
    // Preferencia opcional: sin almacenamiento simplemente no se recuerda.
  }
}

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

  // Divisor entre el panel de arriba y las terminales. `split` = altura elegida
  // (null = por defecto); se acota en cada render según la altura disponible.
  const mainRef = useRef<HTMLElement>(null);
  const [mainHeight, setMainHeight] = useState(0);
  const [split, setSplit] = useState<number | null>(loadSplit);
  const splitRef = useRef(split);
  useEffect(() => {
    const el = mainRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setMainHeight(el.clientHeight));
    ro.observe(el);
    setMainHeight(el.clientHeight);
    return () => ro.disconnect();
  }, []);
  const topHeight = split == null ? defaultSplit(mainHeight) : clampSplit(split, mainHeight);
  const changeSplit = (value: number) => {
    const next = clampSplit(value, mainHeight);
    splitRef.current = next;
    setSplit(next);
  };
  const resetSplit = () => {
    splitRef.current = null;
    setSplit(null);
    saveSplit(null);
  };

  const projects = useQuery({ queryKey: ["projects"], queryFn: () => api.listProjects() });
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.listAgents });
  const list = projects.data ?? [];
  const agentList = agents.data ?? [];
  const selected = list.find((p) => p.id === selectedId) ?? null;

  const refreshMetrics = useCallback(() => {
    qc.invalidateQueries({ queryKey: ["time"] });
    qc.invalidateQueries({ queryKey: ["sessions"] });
    qc.invalidateQueries({ queryKey: ["dashboard"] });
    qc.invalidateQueries({ queryKey: ["tools"] });
    qc.invalidateQueries({ queryKey: ["git"] });
  }, [qc]);

  // Consumo en vivo: cada evento invalida las consultas de uso y de sesiones.
  useEffect(() => {
    const unlisten = onUsage(() => {
      qc.invalidateQueries({ queryKey: ["usage"] });
      qc.invalidateQueries({ queryKey: ["sessions"] });
      qc.invalidateQueries({ queryKey: ["dashboard"] });
      qc.invalidateQueries({ queryKey: ["tools"] });
      qc.invalidateQueries({ queryKey: ["git"] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);

  // Cambios de tareas (desde la UI o, en el futuro, desde agentes).
  useEffect(() => {
    const unlisten = onTasksChanged((e) => {
      qc.invalidateQueries({ queryKey: ["tasks", e.projectId] });
      qc.invalidateQueries({ queryKey: ["dashboard"] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);

  const openAgent = (project: ProjectDto, agentId: string) => {
    const agent = agentList.find((a) => a.id === agentId);
    const key = crypto.randomUUID();
    setTabs((t) => [
      ...t,
      {
        key,
        projectId: project.id,
        agentId,
        title: `${project.name} · ${agent?.name ?? agentId}`,
        exited: false,
        supportsResume: agent?.supportsResume ?? false,
        sessionId: null,
        resumeFrom: null,
      },
    ]);
    setActiveKey(key);
  };

  const closeTab = (key: string) => {
    const next = tabs.filter((x) => x.key !== key);
    setTabs(next);
    if (activeKey === key) setActiveKey(next.at(-1)?.key ?? null);
    refreshMetrics();
  };

  // Reabrir = nueva key → TerminalPane se vuelve a montar y lanza otra sesión.
  const reopenTab = (key: string, mode: ReopenMode) => {
    const fresh = crypto.randomUUID();
    setTabs((t) =>
      t.map((x) =>
        x.key === key
          ? { ...x, key: fresh, exited: false, sessionId: null, resumeFrom: mode === "continue" ? x.sessionId : null }
          : x,
      ),
    );
    setActiveKey(fresh);
  };

  const onStarted = useCallback((key: string, session: Session) => {
    setTabs((t) => t.map((x) => (x.key === key ? { ...x, sessionId: session.id } : x)));
    refreshMetrics();
  }, [refreshMetrics]);

  const onExit = useCallback((key: string) => {
    setTabs((t) => t.map((x) => (x.key === key ? { ...x, exited: true } : x)));
    refreshMetrics();
  }, [refreshMetrics]);

  return (
    <div className="layout">
      <ProjectSidebar projects={list} agents={agentList} selectedId={selectedId} onSelect={setSelectedId} />
      <main className="main" ref={mainRef}>
        <div className="main-top" style={mainHeight > 0 ? { height: topHeight } : undefined}>
          {projects.error && <p className="error">{String(projects.error)}</p>}
          {selected ? (
            <ProjectView key={selected.id} project={selected} agents={agentList} onOpenAgent={openAgent} onArchived={() => setSelectedId(null)} />
          ) : (
            <Dashboard onSelect={setSelectedId} />
          )}
        </div>
        <Splitter value={topHeight} max={mainHeight} onChange={changeSplit} onCommit={() => saveSplit(splitRef.current)} onReset={resetSplit} />
        <TerminalTabs
          tabs={tabs}
          activeKey={activeKey}
          onSelect={setActiveKey}
          onClose={closeTab}
          onReopen={reopenTab}
          onStarted={onStarted}
          onExit={onExit}
        />
      </main>
    </div>
  );
}
