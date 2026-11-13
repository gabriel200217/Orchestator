import type { Session } from "../types";
import { visibleTabs } from "../terminals";
import { TerminalPane, type TerminalTab } from "./TerminalPane";
import { UsageLine } from "./UsageLine";

export type ReopenMode = "new" | "continue";

interface Props {
  /** Todas las pestañas, de todos los proyectos: sus panes nunca se desmontan al cambiar de vista. */
  tabs: TerminalTab[];
  /** Proyecto seleccionado; null en el Dashboard (panel oculto). */
  projectId: string | null;
  activeKey: string | null;
  onSelect: (key: string) => void;
  onClose: (key: string) => void;
  onReopen: (key: string, mode: ReopenMode) => void;
  onStarted: (key: string, session: Session) => void;
  onExit: (key: string, code: number | null) => void;
  /** Pliega el panel del proyecto para que la terminal ocupe toda la altura; sin él, no hay botón. */
  onExpand?: () => void;
}

export function TerminalTabs({ tabs, projectId, activeKey, onSelect, onClose, onReopen, onStarted, onExit, onExpand }: Props) {
  const visible = visibleTabs(tabs, projectId);
  const active = visible.find((t) => t.key === activeKey);
  return (
    <div className="terminals" hidden={projectId === null}>
      {visible.length === 0 ? (
        <p className="muted empty">Sin terminales abiertas. Usa “Abrir agente”.</p>
      ) : (
        <div className="tabbar">
          {visible.map((t) => (
            <div
              key={t.key}
              className={`tab ${t.key === activeKey ? "active" : ""} ${t.exited ? "exited" : ""}`}
              onClick={() => onSelect(t.key)}
            >
              {t.title}
              <button className="close" title="Cerrar" onClick={(e) => { e.stopPropagation(); onClose(t.key); }}>✕</button>
            </div>
          ))}
          {onExpand && (
            <button className="tab-expand" title="Expandir terminal" aria-label="Expandir terminal" onClick={onExpand}>
              ⤢
            </button>
          )}
        </div>
      )}
      {active?.sessionId && <UsageLine sessionId={active.sessionId} />}
      <div className="terminal-body">
        {active?.exited && (
          <div className="reopen-actions">
            <button className="primary" onClick={() => onReopen(active.key, "new")}>Nueva conversación</button>
            {active.supportsResume && active.sessionId && (
              <button onClick={() => onReopen(active.key, "continue")}>Continuar conversación</button>
            )}
          </div>
        )}
        {tabs.map((t) => (
          <TerminalPane key={t.key} tab={t} active={t.key === activeKey} onStarted={onStarted} onExit={onExit} />
        ))}
      </div>
    </div>
  );
}
