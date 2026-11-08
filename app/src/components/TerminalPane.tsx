import { useEffect, useRef } from "react";
import { Channel } from "@tauri-apps/api/core";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { api } from "../api";
import type { Session, TermEvent } from "../types";

export interface TerminalTab {
  key: string;
  projectId: string;
  agentId: string;
  title: string;
  exited: boolean;
}

interface Props {
  tab: TerminalTab;
  active: boolean;
  onStarted: (key: string, session: Session) => void;
  onExit: (key: string, code: number | null) => void;
}

export function TerminalPane({ tab, active, onStarted, onExit }: Props) {
  const hostRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const sessionIdRef = useRef<string | null>(null);

  // Ciclo de vida: una sesión PTY por montaje de pestaña (key).
  useEffect(() => {
    const term = new Terminal({
      cursorBlink: true,
      fontFamily: "'Cascadia Mono', Consolas, monospace",
      fontSize: 13,
      theme: { background: "#0f1115" },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(hostRef.current!);
    fit.fit();
    termRef.current = term;
    fitRef.current = fit;

    let disposed = false;
    const channel = new Channel<TermEvent>();
    channel.onmessage = (ev) => {
      if (ev.type === "output") {
        term.write(ev.data);
      } else {
        const suffix = ev.code != null ? ` (código ${ev.code})` : "";
        term.write(`\r\n\x1b[90m[proceso terminado${suffix}]\x1b[0m\r\n`);
        sessionIdRef.current = null;
        onExit(tab.key, ev.code);
      }
    };

    api
      .startSession(tab.projectId, tab.agentId, term.cols, term.rows, channel)
      .then((s) => {
        if (disposed) {
          api.closeSession(s.id).catch(() => {});
          return;
        }
        sessionIdRef.current = s.id;
        onStarted(tab.key, s);
      })
      .catch((e) => {
        term.write(`\x1b[31m${String(e)}\x1b[0m\r\n`);
        onExit(tab.key, null);
      });

    const dataSub = term.onData((d) => {
      const id = sessionIdRef.current;
      if (id) api.writeSession(id, d).catch(() => {});
    });
    const resizeSub = term.onResize(({ cols, rows }) => {
      const id = sessionIdRef.current;
      if (id) api.resizeSession(id, cols, rows).catch(() => {});
    });

    return () => {
      disposed = true;
      dataSub.dispose();
      resizeSub.dispose();
      const id = sessionIdRef.current;
      if (id) api.closeSession(id).catch(() => {});
      term.dispose();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab.key]);

  // Ajuste de tamaño solo cuando la pestaña es visible (oculta mide 0).
  useEffect(() => {
    const host = hostRef.current;
    if (!active || !host) return;
    const refit = () => {
      if (host.clientWidth > 0 && host.clientHeight > 0) fitRef.current?.fit();
    };
    const ro = new ResizeObserver(refit);
    ro.observe(host);
    refit();
    termRef.current?.focus();
    return () => ro.disconnect();
  }, [active]);

  return <div ref={hostRef} className="terminal-host" style={{ display: active ? "block" : "none" }} />;
}
