import type { Session } from "../types";
import { TerminalPane, type TerminalTab } from "./TerminalPane";

interface Props {
  tabs: TerminalTab[];
  activeKey: string | null;
  onSelect: (key: string) => void;
  onClose: (key: string) => void;
  onReopen: (key: string) => void;
  onStarted: (key: string, session: Session) => void;
  onExit: (key: string, code: number | null) => void;
}

export function TerminalTabs({ tabs, activeKey, onSelect, onClose, onReopen, onStarted, onExit }: Props) {
  if (tabs.length === 0) {
    return <div className="terminals"><p className="muted empty">Sin terminales abiertas. Usa “Abrir agente”.</p></div>;
  }
  const active = tabs.find((t) => t.key === activeKey);
  return (
    <div className="terminals">
      <div className="tabbar">
        {tabs.map((t) => (
          <div
            key={t.key}
            className={`tab ${t.key === activeKey ? "active" : ""} ${t.exited ? "exited" : ""}`}
            onClick={() => onSelect(t.key)}
          >
            {t.title}
            <button className="close" title="Cerrar" onClick={(e) => { e.stopPropagation(); onClose(t.key); }}>✕</button>
          </div>
        ))}
      </div>
      <div className="terminal-body">
        {active?.exited && (
          <button className="terminal-exited primary" onClick={() => onReopen(active.key)}>Reabrir</button>
        )}
        {tabs.map((t) => (
          <TerminalPane key={t.key} tab={t} active={t.key === activeKey} onStarted={onStarted} onExit={onExit} />
        ))}
      </div>
    </div>
  );
}
