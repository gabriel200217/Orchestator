import { useCallback, useEffect, useRef, useState } from "react";
import { QueryClient, QueryClientProvider, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, onDocsChanged, onStepsChanged, onTasksChanged, onUsage } from "./api";
import { Dashboard } from "./components/dashboard/Dashboard";
import { Splitter } from "./components/Splitter";
import { clampSplit, defaultSplit } from "./layout";
import { loadPref, savePref } from "./prefs";
import { ProjectSidebar } from "./components/ProjectSidebar";
import { ProjectView } from "./components/ProjectView";
import { TerminalTabs, type ReopenMode } from "./components/TerminalTabs";
import { activeFor, liveCounts, newTab, reopenedTab, withoutProject, type OpenExtra } from "./terminals";
import { tabTitle } from "./repos";
import type { TerminalTab } from "./components/TerminalPane";
import type { ProjectDto, Session } from "./types";

const SPLIT_KEY = "layout.split";
/** Panel del proyecto abierto o plegado en una barra (terminal a toda altura). */
const PANEL_KEY = "layout.panel";
type PanelMode = "open" | "collapsed";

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
  // Pestaña activa recordada por proyecto (en memoria mientras la app esté abierta).
  const [activeByProject, setActiveByProject] = useState<Record<string, string>>({});
  const remember = (projectId: string, key: string) =>
    setActiveByProject((m) => ({ ...m, [projectId]: key }));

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
  const [panel, setPanel] = useState<PanelMode>(() => loadPref(PANEL_KEY, ["open", "collapsed"] as const, "open"));
  const changePanel = (mode: PanelMode) => {
    setPanel(mode);
    savePref(PANEL_KEY, mode);
  };

  const projects = useQuery({ queryKey: ["projects"], queryFn: () => api.listProjects() });
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.listAgents });
  const list = projects.data ?? [];
  const agentList = agents.data ?? [];
  const selected = list.find((p) => p.id === selectedId) ?? null;
  const activeKey = activeFor(tabs, activeByProject, selected?.id ?? null);
  const live = liveCounts(tabs);
  // El Dashboard no tiene terminales: plegar solo afecta a la vista de proyecto.
  const collapsed = selected !== null && panel === "collapsed";

  const refreshMetrics = useCallback(() => {
    qc.invalidateQueries({ queryKey: ["time"] });
    qc.invalidateQueries({ queryKey: ["sessions"] });
    qc.invalidateQueries({ queryKey: ["dashboard"] });
    qc.invalidateQueries({ queryKey: ["tools"] });
    qc.invalidateQueries({ queryKey: ["git"] });
    // Abrir o cerrar una terminal puede cambiar un paso o instalar el plugin.
    qc.invalidateQueries({ queryKey: ["steps"] });
    qc.invalidateQueries({ queryKey: ["skills"] });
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

  // Cambios de tareas y comentarios (desde la UI o desde agentes).
  useEffect(() => {
    const unlisten = onTasksChanged((e) => {
      qc.invalidateQueries({ queryKey: ["tasks", e.projectId] });
      qc.invalidateQueries({ queryKey: ["dashboard"] });
      qc.invalidateQueries({ queryKey: ["comments"] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);

  // Cambios del pipeline (crear, editar, marcar hecho, saltar).
  useEffect(() => {
    const unlisten = onStepsChanged((e) => {
      qc.invalidateQueries({ queryKey: ["steps", e.projectId] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);

  // Documentos creados o cambiados (normalmente por agentes, vía MCP).
  useEffect(() => {
    const unlisten = onDocsChanged((e) => {
      qc.invalidateQueries({ queryKey: ["docs", e.projectId] });
      qc.invalidateQueries({ queryKey: ["doc"] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);

  const openAgent = (project: ProjectDto, agentId: string, extra: OpenExtra = {}) => {
    const agent = agentList.find((a) => a.id === agentId);
    const key = crypto.randomUUID();
    const title = tabTitle(project.name, project.repos, extra.repoId ?? null, agent?.name ?? agentId);
    setTabs((t) => [...t, newTab(key, project.id, title, agent, agentId, extra)]);
    remember(project.id, key);
  };

  // La siguiente pestaña activa la resuelve `activeFor`.
  const closeTab = (key: string) => {
    setTabs((t) => t.filter((x) => x.key !== key));
    refreshMetrics();
  };

  // Las sesiones se cierran al desmontarse sus panes.
  const onArchived = (projectId: string) => {
    setTabs((t) => withoutProject(t, projectId));
    setSelectedId(null);
    refreshMetrics();
  };

  const selectTab = (key: string) => {
    const tab = tabs.find((x) => x.key === key);
    if (tab) remember(tab.projectId, key);
  };

  // Reabrir = nueva key → TerminalPane se vuelve a montar y lanza otra sesión.
  const reopenTab = (key: string, mode: ReopenMode) => {
    const fresh = crypto.randomUUID();
    setTabs((t) => t.map((x) => (x.key === key ? reopenedTab(x, fresh, mode) : x)));
    const tab = tabs.find((x) => x.key === key);
    if (tab) remember(tab.projectId, fresh);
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
      <ProjectSidebar projects={list} agents={agentList} selectedId={selectedId} onSelect={setSelectedId} liveCounts={live} />
      <main className="main" ref={mainRef}>
        {collapsed && selected && (
          <div className="panel-bar">
            <button
              className="panel-toggle"
              aria-label="Mostrar el panel del proyecto"
              aria-expanded={false}
              title="Mostrar el panel del proyecto"
              onClick={() => changePanel("open")}
            >
              ☰
            </button>
            <strong>{selected.name}</strong>
          </div>
        )}
        {/* Plegado se oculta sin desmontarse: conserva editores abiertos, subpestaña y scroll. */}
        <div
          className={`main-top${selected ? "" : " full"}`}
          hidden={collapsed}
          style={selected && mainHeight > 0 ? { height: topHeight } : undefined}
        >
          {projects.error && <p className="error">{String(projects.error)}</p>}
          {selected ? (
            <ProjectView key={selected.id} project={selected} agents={agentList} onOpenAgent={openAgent} liveTerminals={live[selected.id] ?? 0} onArchived={onArchived} />
          ) : (
            <Dashboard onSelect={setSelectedId} />
          )}
        </div>
        {selected && !collapsed && (
          <Splitter value={topHeight} max={mainHeight} onChange={changeSplit} onCommit={() => saveSplit(splitRef.current)} onReset={resetSplit} />
        )}
        <TerminalTabs
          tabs={tabs}
          projectId={selected?.id ?? null}
          activeKey={activeKey}
          onExpand={selected && !collapsed ? () => changePanel("collapsed") : undefined}
          onSelect={selectTab}
          onClose={closeTab}
          onReopen={reopenTab}
          onStarted={onStarted}
          onExit={onExit}
        />
      </main>
    </div>
  );
}
