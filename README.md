# Orchestator

App de escritorio (Tauri 2 + React) para gestionar proyectos en marcha, abrir
terminales con agentes (Claude Code, shell, cualquier CLI) y medir tiempo de uso.

## Arquitectura (hexagonal)

- `crates/core` — dominio, puertos (traits) y servicios. Sin IO.
- `crates/adapter-sqlite` — repositorios SQLite (`%APPDATA%/dev.orchestator.app/orchestator.db`).
- `crates/adapter-pty` — PTY vía portable-pty (ConPTY en Windows).
- `crates/agent-generic` — agente "cualquier comando del PATH".
- `crates/agent-claude-code` — Claude Code: `--session-id`/`--resume --fork-session`, lectura de transcripts y `pricing.toml`.
- `app/src-tauri` — raíz de composición + comandos Tauri.
- `app/src` — UI React + xterm.js.

Para añadir un agente: crea un crate que implemente `orchestator_core::ports::AgentAdapter`
y regístralo en `app/src-tauri/src/state.rs`. El núcleo no se modifica.

## Telemetría de agentes

- Los tokens de Claude Code salen de `~/.claude/projects/<carpeta>/<sesión>.jsonl` (más los subagentes)
  y se muestran en vivo en la pestaña y en el panel de métricas.
- El costo es un **equivalente estimado a precio de API**, calculado con
  `%APPDATA%/dev.orchestator.app/pricing.toml` (se crea la primera vez; edítalo para ajustar precios).
- Para que un agente nuevo reporte uso, su adaptador implementa `AgentAdapter::telemetry()`
  devolviendo un `TelemetrySource`. El núcleo no se modifica.
- Los eventos de dominio (`SessionStarted`, `SessionEnded`, `UsageRecorded`) se publican en
  `orchestator_core::events::EventBus`.

## Desarrollo

```bash
pnpm -C app install
pnpm -C app tauri dev          # app en modo desarrollo
cargo test --workspace         # tests Rust
pnpm -C app test               # tests frontend
cargo clippy --workspace --all-targets -- -D warnings
```
