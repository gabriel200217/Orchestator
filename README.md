# Orchestator

App de escritorio (Tauri 2 + React) para gestionar proyectos en marcha, abrir
terminales con agentes (Claude Code, shell, cualquier CLI) y medir tiempo de uso.

## Arquitectura (hexagonal)

- `crates/core` — dominio, puertos (traits) y servicios. Sin IO.
- `crates/adapter-sqlite` — repositorios SQLite (`%APPDATA%/dev.orchestator.app/orchestator.db`).
- `crates/adapter-pty` — PTY vía portable-pty (ConPTY en Windows).
- `crates/agent-generic` — agente "cualquier comando del PATH".
- `app/src-tauri` — raíz de composición + comandos Tauri.
- `app/src` — UI React + xterm.js.

Para añadir un agente: crea un crate que implemente `orchestator_core::ports::AgentAdapter`
y regístralo en `app/src-tauri/src/state.rs`. El núcleo no se modifica.

## Desarrollo

```bash
pnpm -C app install
pnpm -C app tauri dev          # app en modo desarrollo
cargo test --workspace         # tests Rust
pnpm -C app test               # tests frontend
cargo clippy --workspace --all-targets -- -D warnings
```
