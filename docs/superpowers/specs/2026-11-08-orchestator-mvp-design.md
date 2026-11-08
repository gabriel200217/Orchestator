# Orchestator — Diseño + Plan del MVP

## Contexto
Quieres una app de escritorio de productividad que:
- liste los proyectos que tienes en marcha (registro manual),
- abra terminales embebidas con un agente (Claude Code primero; cualquier CLI después), varias a la vez en pestañas,
- mida el **tiempo** (total + activo) y el **progreso** (git + tareas/hitos manuales + tokens/costo del agente),
- tenga un núcleo con **arquitectura hexagonal** al que se le añadan capacidades **sin tocar el núcleo**, como base de una futura **software factory**.

`E:\Orchestator` está vacío. Tienes cargo/rustc, node y pnpm. Ya comprobé que Claude Code guarda los transcripts en `~/.claude/projects/<ruta-codificada>/<session-uuid>.jsonl` (por ejemplo, `E:\Orchestator` → `E--Orchestator`: `:` y `\` se convierten en `-`). Cada mensaje del assistant trae `message.id`, `message.model` y `message.usage`, que es la fuente de tokens y costo.

Decisiones tomadas: Tauri 2 + React/TS + xterm.js · el núcleo es una librería embebida en Tauri y no depende de Tauri · las extensiones son crates internos ahora y WASM después · varias sesiones simultáneas · se mide el tiempo activo y el total.

## Arquitectura

```
orchestator/                      (workspace Cargo + pnpm)
  crates/
    core/                 dominio + puertos (traits) + casos de uso. Sin IO, sin Tauri.
      domain/   Project, Session, ActivitySegment, AgentUsage, GitActivity, Task/Milestone
      ports/    ProjectRepo, SessionRepo, MetricsRepo, TaskRepo,
                PtySpawner/PtyHandle, AgentAdapter, TelemetrySource,
                VcsProvider, Clock, EventBus
      services/ ProjectService, SessionService, ActivityTracker, ProgressService
      registry  AgentRegistry (id -> Arc<dyn AgentAdapter>)
    adapter-sqlite/       repos con rusqlite + migraciones propias (PRAGMA user_version). DB en %APPDATA%/orchestator
    adapter-pty/          portable-pty (ConPTY en Windows)
    adapter-git/          gix/git2: commits, archivos y líneas +/- desde una fecha
    agent-claude-code/    AgentAdapter + TelemetrySource (tail de JSONL con `notify`)
    agent-generic/        cualquier comando; solo mide el tiempo
  app/
    src-tauri/            raíz de composición: conecta los adaptadores y expone comandos/Channels de Tauri
    src/                  UI: React + Vite + TS (layout estándar Tauri: app/package.json + app/src), xterm.js (+ fit addon), TanStack Query, Recharts
```

**Regla de dependencias:** `core` no depende de nadie. Cada adaptador depende solo de `core`. `src-tauri` es el único que conoce a todos. Añadir un agente o una fuente de métricas consiste en crear un crate nuevo que implementa un trait y registrarlo en la raíz de composición, sin editar `core`.

**Puntos de extensión** (más adelante serán el contrato del host WASM):
- `AgentAdapter { id, name, command(&Project) -> CommandSpec, telemetry(&SessionCtx) -> Option<Box<dyn TelemetrySource>> }`
- `TelemetrySource`: emite `AgentUsage { model, input, output, cache_read, cache_write, cost, prompts, tool_calls }`
- `VcsProvider`, para soportar otros VCS o servicios como GitHub.
- `EventBus`, con los eventos de dominio `SessionStarted / Activity / UsageRecorded / SessionEnded / TaskCompleted`. Los plugins se suscriben aquí; es la base de la orquestación de la software factory.

## Flujos clave
1. **Abrir sesión:** la UI invoca `session_start(project_id, agent_id)`. SessionService pide el `CommandSpec` al adaptador, lanza la PTY con `cwd = project.path` y abre un `tauri::ipc::Channel<bytes>` hacia la pestaña de xterm. El input va por `session_write(id, bytes)` y el redimensionado por `session_resize(id, cols, rows)`.
2. **Tiempo:** ActivityTracker registra un heartbeat en cada input u output, sin guardar el contenido. Un tick de 30 s cierra o extiende los `activity_segments`; un hueco mayor que `idle_threshold` (5 min, configurable) parte el segmento. Cada 30 s se persiste `total_secs/active_secs`, para que un crash no pierda datos. Al cerrar la sesión se marca `ended_at`.
3. **Tokens/costo (Claude Code):** se vigila `~/.claude/projects/<encode(path)>/`. Se asocian a la sesión los `.jsonl` creados o modificados después de `started_at`. Se leen de forma incremental (guardando el offset), se deduplican por `message.id` y se agregan por sesión. El costo sale de una tabla de precios editable (`pricing.toml`, por modelo).
4. **Git:** ProgressService consulta `VcsProvider::activity(path, since)` al cerrar la sesión y bajo demanda (commits, archivos, +/-).
5. **Tareas/hitos:** CRUD por proyecto. El % de avance es tareas completadas / total, y el % de un hito se calcula a partir de sus tareas.

## Modelo de datos (SQLite)
`projects(id, name, path, agent_default, tags, created_at, archived)` ·
`sessions(id, project_id, agent_id, started_at, ended_at, total_secs, active_secs, exit_code)` ·
`activity_segments(session_id, start, end)` ·
`agent_usage(session_id, message_id UNIQUE, model, in, out, cache_r, cache_w, cost_usd, ts)` ·
`git_snapshots(project_id, session_id?, commits, files, added, removed, ts)` ·
`milestones(id, project_id, title, due)` · `tasks(id, project_id, milestone_id?, title, done, done_at)`

## UI (MVP)
- **Sidebar:** proyectos (añadir, editar, archivar) con el tiempo de hoy y de la semana.
- **Vista de proyecto:** botón "Abrir agente" (con selector de agente), pestañas de terminales, lista de tareas e hitos y panel de métricas (tiempo activo/total por día, tokens/costo, commits y +/-).
- **Dashboard global:** horas por proyecto, costo acumulado y progreso de tareas.

## Errores
- Si la PTY muere, la sesión se cierra con `exit_code` y la pestaña muestra "terminada" con opción de reabrir.
- Si no se encuentra el comando del agente (`claude` fuera del PATH), se muestra un error claro antes de lanzar.
- Si una línea JSONL es inválida o el formato cambia, se registra un warning y esa línea se ignora, sin romper la sesión.
- Si la ruta del proyecto no existe, el proyecto se marca como inválido en la UI.

## Fases de implementación
0. `git init`. Spec en `docs/superpowers/specs/2026-11-08-orchestator-mvp-design.md` (este diseño) y commit. Después, el plan detallado con el skill writing-plans.
1. **Esqueleto:** workspace Cargo, `core` con dominio y traits, Tauri 2 + React y un comando `ping`, y CI local (`cargo test`, `clippy`, `pnpm build`).
2. **Proyectos:** `adapter-sqlite` con migraciones, ProjectService y la UI de sidebar y CRUD.
3. **Terminal:** `adapter-pty` + `agent-generic`, streaming por Channel hacia xterm, varias pestañas y redimensionado.
4. **Tiempo:** ActivityTracker con persistencia periódica y su UI de métricas.
5. **Claude Code:** `agent-claude-code` con el watcher JSONL, pricing.toml y la UI de tokens/costo.
6. **Git:** `adapter-git` y snapshots.
7. **Tareas/hitos:** CRUD y % de progreso.
8. **Dashboard global.**

Fuera del MVP (YAGNI por ahora): host de plugins WASM, daemon/headless, orquestación multi-agente, sincronización remota.

## Verificación
- `cargo test --workspace`: los servicios de `core` se prueban con adaptadores falsos (Clock falso para ActivityTracker, PTY en memoria, fixtures JSONL reales, recortados, para el parser de Claude Code). Se aplica TDD.
- Tests de integración: `adapter-sqlite` con una DB temporal y `adapter-git` con un repo temporal.
- E2E manual con `pnpm tauri dev`: crear el proyecto `E:\Orchestator`, abrir la pestaña de Claude Code, interactuar y luego estar 6 min inactivo, y comprobar que active < total. Cerrar la sesión y comprobar que los tokens coinciden con los `usage` del JSONL de esa sesión y que aparecen los commits hechos durante ella.
