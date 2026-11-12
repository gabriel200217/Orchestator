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
  supportsResume: boolean;
  sessionId: string | null;
  resumeFrom: string | null;
  /** Prompt inicial del agente (pasos del pipeline). */
  prompt: string | null;
  /** Paso del pipeline que lanzó la pestaña. */
  stepId: string | null;
  /** Repo donde se abre (null = el primero, o todo el proyecto en pasos). */
  repoId: string | null;
  /** Texto que se escribe en la terminal en cuanto arranca (instalación de skills). */
  initialInput: string | null;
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
    let exited = false;
    // Entrada (o respuestas automáticas de xterm) antes de que la sesión exista.
    const pending: string[] = [];
    const channel = new Channel<TermEvent>();
    channel.onmessage = (ev) => {
      if (ev.type === "output") {
        term.write(ev.data);
      } else {
        exited = true;
        pending.length = 0;
        const suffix = ev.code != null ? ` (código ${ev.code})` : "";
        term.write(`\r\n\x1b[90m[proceso terminado${suffix}]\x1b[0m\r\n`);
        sessionIdRef.current = null;
        onExit(tab.key, ev.code);
      }
    };

    if (tab.initialInput) pending.push(tab.initialInput);
    api
      .startSession(tab.projectId, tab.agentId, tab.resumeFrom, tab.prompt, tab.stepId, tab.repoId, term.cols, term.rows, channel)
      .then((s) => {
        if (disposed) {
          api.closeSession(s.id).catch(() => {});
          return;
        }
        if (!exited) {
          sessionIdRef.current = s.id;
          for (const d of pending.splice(0)) api.writeSession(s.id, d).catch(() => {});
        }
        onStarted(tab.key, s);
      })
      .catch((e) => {
        exited = true;
        pending.length = 0;
        term.write(`\x1b[31m${String(e)}\x1b[0m\r\n`);
        onExit(tab.key, null);
      });

    const dataSub = term.onData((d) => {
      const id = sessionIdRef.current;
      if (id) api.writeSession(id, d).catch(() => {});
      else if (!exited) pending.push(d);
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
      // El Exit provocado por el kill llega después: no escribir en un xterm destruido.
      channel.onmessage = () => {};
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
