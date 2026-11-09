# Orchestator Plan 4 — Llamadas a herramientas: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Registrar cada llamada a herramienta de Claude Code (nombre, detalle corto, duración, error) desde sus transcripts, en vivo y rellenando el histórico, y mostrar agregados por sesión y en el dashboard.

**Architecture:** `TelemetrySource::poll` devuelve un `TelemetryBatch { usage, tools }`; el adaptador de Claude Code extrae `tool_use`/`tool_result` en la misma lectura. `TelemetryService` guarda los eventos en un `ToolCallRepo` (idempotente) y publica `ToolsRecorded`. `ToolService` rellena el histórico una vez por sesión y agrega llamadas crudas en `ToolStats`. La UI los muestra con un `ToolTable` compartido.

**Tech Stack:** Rust 2024 (serde_json, chrono, rusqlite), Tauri 2, React 19 + TanStack Query 5, Vitest. Sin dependencias nuevas (`serde_json` pasa de dev a normal en `core`; ya está en el workspace).

**Spec:** `docs/superpowers/specs/2026-11-09-orchestator-plan4-tool-calls-design.md`

## Global Constraints

- Nunca se guarda ni se expone el `input` ni el resultado de una herramienta. Solo `name`, `server`, `detail` (≤ 80 caracteres), `sidechain`, tiempos y `is_error`.
- Detalle solo en: `Skill` → `input.skill`; `Agent`/`Task` → `input.subagent_type`. MCP `mcp__srv__tool` → `name = tool`, `server = srv`.
- Rangos válidos: `7`, `30`, `90` (constante existente `DASHBOARD_RANGES`).
- Textos de UI y errores en español; serialización camelCase.
- Al final de cada task con Rust: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` limpios. Con frontend: `pnpm -C app test` y `pnpm -C app build`.
- Commits con la línea final `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

### Desviaciones respecto al spec
1. El repo no agrega: expone `session_calls` y `range_calls` (filas crudas `ToolCall`) y la agregación la hace `aggregate_tools` en `core`. Así la lógica existe una sola vez y se prueba sin SQL.
2. `ToolBackfillService` se llama `ToolService` y, además de `backfill()`, ofrece `session_stats` y `stats` (con validación del rango y cálculo de fechas locales en `core`).

---

## Mapa de archivos

| Archivo | Responsabilidad |
|---|---|
| `crates/core/Cargo.toml` | `serde_json` como dependencia normal |
| `crates/core/src/domain/tools.rs` (nuevo) | `ToolEvent`, `ToolCall`, `ToolStats`, `classify_tool`, `aggregate_tools` |
| `crates/core/src/domain/periods.rs` | `day_range` |
| `crates/core/src/ports/agent.rs` | `TelemetryBatch`, `poll` nuevo, `has_telemetry`, `AgentInfo.has_telemetry` |
| `crates/core/src/ports/repos.rs` | `ToolCallRepo` |
| `crates/core/src/events.rs` | `DomainEvent::ToolsRecorded` |
| `crates/core/src/registry.rs` | rellenar `has_telemetry` |
| `crates/core/src/testing.rs` | `FakeTelemetry` con lotes y fallo, `StaticAgent::has_telemetry`, `InMemoryToolCallRepo` |
| `crates/core/src/services/telemetry_service.rs` | guardar herramientas, evento, marcar al finalizar |
| `crates/core/src/services/tool_service.rs` (nuevo) | relleno del histórico y consultas |
| `crates/adapter-sqlite/migrations/005_tool_calls.sql`, `src/tools.rs` (nuevos) | esquema y `SqliteToolCallRepo` |
| `crates/agent-claude-code/src/transcript.rs`, `agent.rs` | extraer herramientas; `has_telemetry` |
| `app/src-tauri/src/{state,lib,commands,usage_events}.rs` | cableado, hilo de relleno, comandos, reenvío |
| `app/src/{types,api,tools}.ts`, `tools.test.ts` | tipos, API, lógica pura |
| `app/src/components/ToolTable.tsx` (nuevo), `MetricsPanel.tsx`, `dashboard/Dashboard.tsx`, `dashboard/ToolsSection.tsx` (nuevo), `App.tsx`, `styles.css` | UI |

---

### Task 1: Dominio de herramientas y `day_range`

**Files:**
- Modify: `crates/core/Cargo.toml`
- Create: `crates/core/src/domain/tools.rs`
- Modify: `crates/core/src/domain/mod.rs`, `crates/core/src/domain/periods.rs`

**Interfaces:**
- Produces (en `orchestator_core::domain`):
  - `enum ToolEvent { Started { tool_use_id: String, session_id: SessionId, name: String, server: Option<String>, detail: Option<String>, sidechain: bool, ts: DateTime<Utc> }, Finished { tool_use_id: String, ts: DateTime<Utc>, is_error: bool } }`
  - `struct ToolCall { tool_use_id, session_id, name, server, detail, sidechain, started_at: DateTime<Utc>, ended_at: Option<DateTime<Utc>>, is_error: Option<bool> }`
  - `struct ToolStats { name: String, server: Option<String>, detail: Option<String>, calls: i64, errors: i64, unfinished: i64, total_ms: i64, avg_ms: i64 }` (Serialize camelCase)
  - `fn classify_tool(raw_name: &str, input: &serde_json::Value) -> (String, Option<String>, Option<String>)`
  - `fn aggregate_tools(calls: &[ToolCall]) -> Vec<ToolStats>`
  - `periods::day_range<Tz: TimeZone>(now: &DateTime<Tz>, days: u32) -> (DateTime<Utc>, DateTime<Utc>)`

- [ ] **Step 1: Dependencia**

En `crates/core/Cargo.toml` mover `serde_json.workspace = true` de `[dev-dependencies]` a `[dependencies]` (y quitarlo de dev; si `[dev-dependencies]` queda vacío, borra la sección).

- [ ] **Step 2: `crates/core/src/domain/tools.rs` (código y tests)**

```rust
use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::domain::SessionId;

/// Longitud máxima del detalle guardado (en caracteres).
pub const DETAIL_MAX: usize = 80;

/// Evento de herramienta extraído de un transcript. Nunca lleva el `input`.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolEvent {
    Started {
        tool_use_id: String,
        session_id: SessionId,
        name: String,
        server: Option<String>,
        detail: Option<String>,
        sidechain: bool,
        ts: DateTime<Utc>,
    },
    Finished {
        tool_use_id: String,
        ts: DateTime<Utc>,
        is_error: bool,
    },
}

/// Llamada guardada. `ended_at = None` = sin resultado.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub tool_use_id: String,
    pub session_id: SessionId,
    pub name: String,
    pub server: Option<String>,
    pub detail: Option<String>,
    pub sidechain: bool,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub is_error: Option<bool>,
}

/// Agregado por (servidor, nombre, detalle). Duraciones solo de llamadas con resultado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStats {
    pub name: String,
    pub server: Option<String>,
    pub detail: Option<String>,
    pub calls: i64,
    pub errors: i64,
    pub unfinished: i64,
    pub total_ms: i64,
    pub avg_ms: i64,
}

/// `(name, server, detail)` a partir del nombre crudo y el `input` del `tool_use`.
pub fn classify_tool(raw_name: &str, input: &Value) -> (String, Option<String>, Option<String>) {
    if let Some(rest) = raw_name.strip_prefix("mcp__")
        && let Some((server, tool)) = rest.split_once("__")
        && !server.is_empty()
        && !tool.is_empty()
    {
        return (tool.to_owned(), Some(server.to_owned()), None);
    }
    let key = match raw_name {
        "Skill" => Some("skill"),
        "Agent" | "Task" => Some("subagent_type"),
        _ => None,
    };
    let detail = key
        .and_then(|k| input.get(k))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(DETAIL_MAX).collect());
    (raw_name.to_owned(), None, detail)
}

/// Agrupa por (servidor, nombre, detalle); orden: más llamadas primero, luego nombre.
pub fn aggregate_tools(calls: &[ToolCall]) -> Vec<ToolStats> {
    type Key = (Option<String>, String, Option<String>);
    let mut groups: HashMap<Key, ToolStats> = HashMap::new();
    for c in calls {
        let key = (c.server.clone(), c.name.clone(), c.detail.clone());
        let s = groups.entry(key).or_insert_with(|| ToolStats {
            name: c.name.clone(),
            server: c.server.clone(),
            detail: c.detail.clone(),
            calls: 0,
            errors: 0,
            unfinished: 0,
            total_ms: 0,
            avg_ms: 0,
        });
        s.calls += 1;
        match c.ended_at {
            None => s.unfinished += 1,
            Some(end) => {
                s.total_ms += (end - c.started_at).num_milliseconds().max(0);
                if c.is_error == Some(true) {
                    s.errors += 1;
                }
            }
        }
    }
    let mut out: Vec<ToolStats> = groups
        .into_values()
        .map(|mut s| {
            let finished = s.calls - s.unfinished;
            s.avg_ms = if finished > 0 { s.total_ms / finished } else { 0 };
            s
        })
        .collect();
    out.sort_by(|a, b| {
        b.calls
            .cmp(&a.calls)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.server.cmp(&b.server))
            .then_with(|| a.detail.cmp(&b.detail))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};
    use serde_json::json;

    #[test]
    fn plain_tools_have_no_detail() {
        assert_eq!(
            classify_tool("Bash", &json!({ "command": "rm -rf secreto" })),
            ("Bash".into(), None, None)
        );
    }

    #[test]
    fn skill_and_subagents_keep_a_short_detail() {
        assert_eq!(
            classify_tool("Skill", &json!({ "skill": "superpowers:brainstorming" })),
            ("Skill".into(), None, Some("superpowers:brainstorming".into()))
        );
        assert_eq!(
            classify_tool("Agent", &json!({ "subagent_type": "Explore", "prompt": "x" })).2,
            Some("Explore".into())
        );
        assert_eq!(
            classify_tool("Task", &json!({ "subagent_type": "Plan" })).2,
            Some("Plan".into())
        );
    }

    #[test]
    fn mcp_tools_split_server_and_tool() {
        assert_eq!(
            classify_tool("mcp__claude_ai_Canva__authenticate", &json!({})),
            ("authenticate".into(), Some("claude_ai_Canva".into()), None)
        );
        // Sin segundo `__` no es un nombre MCP válido: se deja entero.
        assert_eq!(
            classify_tool("mcp__raro", &json!({})),
            ("mcp__raro".into(), None, None)
        );
    }

    #[test]
    fn odd_inputs_give_no_detail() {
        assert_eq!(classify_tool("Skill", &json!("texto")).2, None);
        assert_eq!(classify_tool("Skill", &Value::Null).2, None);
        assert_eq!(classify_tool("Skill", &json!({ "skill": 3 })).2, None);
        assert_eq!(classify_tool("Skill", &json!({ "skill": "  " })).2, None);
    }

    #[test]
    fn detail_is_cut_by_characters() {
        let long = "ñ".repeat(100);
        let detail = classify_tool("Skill", &json!({ "skill": long })).2.unwrap();
        assert_eq!(detail.chars().count(), DETAIL_MAX);
    }

    fn call(id: &str, name: &str, start: i64, end: Option<i64>, error: Option<bool>) -> ToolCall {
        let t0 = Utc.with_ymd_and_hms(2026, 11, 9, 10, 0, 0).unwrap();
        ToolCall {
            tool_use_id: id.into(),
            session_id: SessionId::new(),
            name: name.into(),
            server: None,
            detail: None,
            sidechain: false,
            started_at: t0 + Duration::milliseconds(start),
            ended_at: end.map(|e| t0 + Duration::milliseconds(e)),
            is_error: error,
        }
    }

    #[test]
    fn aggregates_counts_errors_and_durations() {
        let stats = aggregate_tools(&[
            call("a", "Bash", 0, Some(100), Some(false)),
            call("b", "Bash", 0, Some(300), Some(true)),
            call("c", "Bash", 0, None, None),
            call("d", "Read", 0, Some(50), Some(false)),
        ]);
        assert_eq!(
            stats,
            vec![
                ToolStats {
                    name: "Bash".into(),
                    server: None,
                    detail: None,
                    calls: 3,
                    errors: 1,
                    unfinished: 1,
                    total_ms: 400,
                    avg_ms: 200
                },
                ToolStats {
                    name: "Read".into(),
                    server: None,
                    detail: None,
                    calls: 1,
                    errors: 0,
                    unfinished: 0,
                    total_ms: 50,
                    avg_ms: 50
                },
            ]
        );
    }

    #[test]
    fn groups_by_detail_and_handles_all_unfinished() {
        let mut a = call("a", "Skill", 0, None, None);
        a.detail = Some("x".into());
        let mut b = call("b", "Skill", 0, None, None);
        b.detail = Some("y".into());
        let stats = aggregate_tools(&[a, b]);
        assert_eq!(stats.len(), 2);
        assert!(stats.iter().all(|s| s.avg_ms == 0 && s.unfinished == 1));
        assert_eq!(stats[0].detail.as_deref(), Some("x"));
    }

    #[test]
    fn serializes_camel_case() {
        let s = &aggregate_tools(&[call("a", "Bash", 0, Some(1), Some(false))])[0];
        let v = serde_json::to_value(s).unwrap();
        assert!(v.get("totalMs").is_some() && v.get("avgMs").is_some());
    }
}
```

- [ ] **Step 3: Registrar y `day_range`**

En `domain/mod.rs`: `mod tools;` y `pub use tools::*;` (orden alfabético).

En `domain/periods.rs` añadir (tras `start_of_month`) y su test:

```rust
/// `[medianoche de hace days-1 días, medianoche de mañana)` en hora local, en UTC.
pub fn day_range<Tz: TimeZone>(now: &DateTime<Tz>, days: u32) -> (DateTime<Utc>, DateTime<Utc>) {
    let tz = now.timezone();
    let today = now.date_naive();
    let first = today - Days::new(u64::from(days.saturating_sub(1)));
    (local_midnight(&tz, first), local_midnight(&tz, today + Days::new(1)))
}
```

```rust
    #[test]
    fn day_range_covers_whole_local_days() {
        let (from, to) = day_range(&bogota(2026, 11, 9, 15, 30), 7);
        assert_eq!((from, to), (utc(2026, 11, 3, 5), utc(2026, 11, 10, 5)));
    }
```

- [ ] **Step 4: Verificar**

Run: `cargo test -p orchestator-core tools` y `cargo test -p orchestator-core periods` → PASS. Workspace, clippy, fmt.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat(core): dominio de llamadas a herramientas y rango de días"
```

---

### Task 2: Puertos, evento, registro y fakes

**Files:**
- Modify: `crates/core/src/ports/agent.rs`, `ports/repos.rs`, `events.rs`, `registry.rs`, `testing.rs`
- Modify: `crates/core/src/services/telemetry_service.rs` (solo adaptar a `TelemetryBatch`)
- Modify: `crates/agent-claude-code/src/transcript.rs`, `agent.rs` (solo adaptar)

**Interfaces:**
- Produces:
  - `#[derive(Debug, Clone, Default, PartialEq)] pub struct TelemetryBatch { pub usage: Vec<AgentUsage>, pub tools: Vec<ToolEvent> }`
  - `TelemetrySource::poll(&mut self) -> CoreResult<TelemetryBatch>`
  - `AgentAdapter::has_telemetry(&self) -> bool { false }`
  - `AgentInfo { id, name, supports_resume, has_telemetry }`
  - `trait ToolCallRepo: Send + Sync { record(&self, &[ToolEvent]) -> CoreResult<usize>; session_calls(&self, &SessionId) -> CoreResult<Vec<ToolCall>>; range_calls(&self, from: DateTime<Utc>, to: DateTime<Utc>, project_id: Option<&ProjectId>) -> CoreResult<Vec<ToolCall>>; unscanned_sessions(&self) -> CoreResult<Vec<Session>>; mark_scanned(&self, &SessionId) -> CoreResult<()>; }`
  - `DomainEvent::ToolsRecorded { session_id: SessionId, project_id: ProjectId }`
  - `testing`: `FakeTelemetry::push_batch(TelemetryBatch)`, `FakeTelemetry::fail_next()`, `InMemoryToolCallRepo` (`link`, `add_session`, `calls`, `is_scanned`).

- [ ] **Step 1: `ports/agent.rs`**

Imports: añadir `ToolEvent` al `use crate::domain::{...}`. Añadir antes de `TelemetrySource`:

```rust
/// Lo nuevo que encontró una fuente de telemetría en un sondeo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TelemetryBatch {
    /// Uso sin precio (`cost_usd = 0.0`, `priced = false`).
    pub usage: Vec<AgentUsage>,
    pub tools: Vec<ToolEvent>,
}
```

Cambiar `TelemetrySource`:

```rust
pub trait TelemetrySource: Send {
    /// Devuelve solo lo nuevo desde la llamada anterior.
    fn poll(&mut self) -> CoreResult<TelemetryBatch>;
}
```

En `AgentAdapter`, tras `telemetry`:

```rust
    /// Si `telemetry` devuelve una fuente (para la UI, sin crearla).
    fn has_telemetry(&self) -> bool {
        false
    }
```

En `AgentInfo` añadir el campo `pub has_telemetry: bool,`.

- [ ] **Step 2: `ports/repos.rs`**

Añadir `Session` y `ToolCall`, `ToolEvent` a los imports del dominio si faltan, y al final:

```rust
pub trait ToolCallRepo: Send + Sync {
    /// `Started` → inserta si no existe; `Finished` → completa si seguía sin resultado.
    /// Devuelve cuántas filas cambiaron.
    fn record(&self, events: &[ToolEvent]) -> CoreResult<usize>;
    /// Llamadas de una sesión, por hora de inicio.
    fn session_calls(&self, session_id: &SessionId) -> CoreResult<Vec<ToolCall>>;
    /// Llamadas con `started_at` en `[from, to)`, opcionalmente de un proyecto.
    fn range_calls(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<Vec<ToolCall>>;
    /// Sesiones cerradas cuyas herramientas aún no se leyeron.
    fn unscanned_sessions(&self) -> CoreResult<Vec<Session>>;
    fn mark_scanned(&self, session_id: &SessionId) -> CoreResult<()>;
}
```

- [ ] **Step 3: `events.rs`**

Añadir la variante:

```rust
    /// Se guardaron llamadas a herramientas nuevas o se completaron resultados.
    ToolsRecorded {
        session_id: SessionId,
        project_id: ProjectId,
    },
```

- [ ] **Step 4: `registry.rs`**

En `list`, añadir `has_telemetry: a.has_telemetry(),`. Añadir test:

```rust
    #[test]
    fn list_reports_telemetry_support() {
        let mut r = AgentRegistry::new();
        r.register(Arc::new(StaticAgent::new("a", "a"))).unwrap();
        r.register(Arc::new(
            StaticAgent::new("b", "b").with_telemetry(crate::testing::FakeTelemetry::default()),
        ))
        .unwrap();
        let flags: Vec<bool> = r.list().into_iter().map(|a| a.has_telemetry).collect();
        assert_eq!(flags, vec![false, true]);
    }
```

- [ ] **Step 5: `testing.rs`**

a) `StaticAgent` en `impl AgentAdapter`: añadir

```rust
    fn has_telemetry(&self) -> bool {
        self.telemetry.is_some()
    }
```

b) Reemplazar `FakeTelemetry` y `FakeSource` por:

```rust
/// Fuente de telemetría controlada por el test: cada `poll` devuelve el siguiente lote.
#[derive(Clone, Default)]
pub struct FakeTelemetry {
    queue: Arc<Mutex<VecDeque<TelemetryBatch>>>,
    polls: Arc<AtomicUsize>,
    fail: Arc<AtomicBool>,
}

impl FakeTelemetry {
    /// Lote solo de uso.
    pub fn push(&self, usage: Vec<AgentUsage>) {
        self.push_batch(TelemetryBatch {
            usage,
            tools: vec![],
        });
    }
    pub fn push_batch(&self, batch: TelemetryBatch) {
        self.queue.lock().unwrap().push_back(batch);
    }
    /// El siguiente `poll` falla.
    pub fn fail_next(&self) {
        self.fail.store(true, Ordering::SeqCst);
    }
    pub fn polls(&self) -> usize {
        self.polls.load(Ordering::SeqCst)
    }
    pub fn source(&self) -> Box<dyn TelemetrySource> {
        Box::new(FakeSource(self.clone()))
    }
}

struct FakeSource(FakeTelemetry);

impl TelemetrySource for FakeSource {
    fn poll(&mut self) -> CoreResult<TelemetryBatch> {
        self.0.polls.fetch_add(1, Ordering::SeqCst);
        if self.0.fail.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Agent("fuente falsa rota".into()));
        }
        Ok(self.0.queue.lock().unwrap().pop_front().unwrap_or_default())
    }
}
```

Añadir `TelemetryBatch` al `use crate::ports::{PricingTable, TelemetryCtx, TelemetrySource, UsageRepo};`.

c) Al final, el repo en memoria:

```rust
use std::collections::HashSet;

use crate::domain::{ToolCall, ToolEvent};
use crate::ports::ToolCallRepo;

/// Repo de llamadas en memoria con la misma semántica idempotente que el real.
#[derive(Default)]
pub struct InMemoryToolCallRepo {
    calls: Mutex<Vec<ToolCall>>,
    projects: Mutex<HashMap<SessionId, ProjectId>>,
    sessions: Mutex<Vec<Session>>,
    scanned: Mutex<HashSet<SessionId>>,
}

impl InMemoryToolCallRepo {
    pub fn link(&self, session_id: SessionId, project_id: ProjectId) {
        self.projects.lock().unwrap().insert(session_id, project_id);
    }
    /// Registra una sesión (para `unscanned_sessions`) y su proyecto.
    pub fn add_session(&self, session: Session) {
        self.link(session.id, session.project_id);
        self.sessions.lock().unwrap().push(session);
    }
    pub fn calls(&self) -> Vec<ToolCall> {
        self.calls.lock().unwrap().clone()
    }
    pub fn is_scanned(&self, id: &SessionId) -> bool {
        self.scanned.lock().unwrap().contains(id)
    }
}

impl ToolCallRepo for InMemoryToolCallRepo {
    fn record(&self, events: &[ToolEvent]) -> CoreResult<usize> {
        let mut calls = self.calls.lock().unwrap();
        let mut changed = 0;
        for e in events {
            match e {
                ToolEvent::Started {
                    tool_use_id,
                    session_id,
                    name,
                    server,
                    detail,
                    sidechain,
                    ts,
                } => {
                    if !calls.iter().any(|c| &c.tool_use_id == tool_use_id) {
                        calls.push(ToolCall {
                            tool_use_id: tool_use_id.clone(),
                            session_id: *session_id,
                            name: name.clone(),
                            server: server.clone(),
                            detail: detail.clone(),
                            sidechain: *sidechain,
                            started_at: *ts,
                            ended_at: None,
                            is_error: None,
                        });
                        changed += 1;
                    }
                }
                ToolEvent::Finished {
                    tool_use_id,
                    ts,
                    is_error,
                } => {
                    if let Some(c) = calls
                        .iter_mut()
                        .find(|c| &c.tool_use_id == tool_use_id && c.ended_at.is_none())
                    {
                        c.ended_at = Some(*ts);
                        c.is_error = Some(*is_error);
                        changed += 1;
                    }
                }
            }
        }
        Ok(changed)
    }
    fn session_calls(&self, session_id: &SessionId) -> CoreResult<Vec<ToolCall>> {
        let mut out: Vec<ToolCall> = self
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| &c.session_id == session_id)
            .cloned()
            .collect();
        out.sort_by_key(|c| c.started_at);
        Ok(out)
    }
    fn range_calls(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<Vec<ToolCall>> {
        let projects = self.projects.lock().unwrap();
        let mut out: Vec<ToolCall> = self
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.started_at >= from && c.started_at < to)
            .filter(|c| project_id.is_none_or(|p| projects.get(&c.session_id) == Some(p)))
            .cloned()
            .collect();
        out.sort_by_key(|c| c.started_at);
        Ok(out)
    }
    fn unscanned_sessions(&self) -> CoreResult<Vec<Session>> {
        let scanned = self.scanned.lock().unwrap();
        let mut out: Vec<Session> = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.ended_at.is_some() && !scanned.contains(&s.id))
            .cloned()
            .collect();
        out.sort_by_key(|s| s.started_at);
        Ok(out)
    }
    fn mark_scanned(&self, session_id: &SessionId) -> CoreResult<()> {
        self.scanned.lock().unwrap().insert(*session_id);
        Ok(())
    }
}
```

- [ ] **Step 6: Adaptar los usuarios de `poll` (sin cambiar comportamiento)**

- `telemetry_service.rs`: en `poll_all` y `finish`, donde se llama `t.source.poll()`, pasar el uso al `ingest` actual: en `poll_all` `batch.and_then(|b| self.ingest(session_id, project_id, b.usage))`; en `finish` `self.ingest(*session_id, project_id, batch?.usage)`. En el test, `FailingSource::poll` pasa a devolver `CoreResult<TelemetryBatch>` (añade `TelemetryBatch` al `use crate::ports::...` del módulo de tests o usa la ruta completa).
- `agent-claude-code/src/transcript.rs`: en `impl TelemetrySource`, firma `fn poll(&mut self) -> CoreResult<TelemetryBatch>` y al final `Ok(TelemetryBatch { usage: out, tools: vec![] })`; importar `TelemetryBatch`. En los tests, reemplazar cada `f.source.poll().unwrap()` por `f.source.poll().unwrap().usage` (sirve para `.is_empty()`, `.len()` y el índice).
- `agent-claude-code/src/agent.rs`: en el test `telemetry_reads_the_session_transcript_under_the_root`, `source.poll().unwrap().usage.len()`.

- [ ] **Step 7: Verificar**

Run: `cargo test --workspace` → PASS (incluye `list_reports_telemetry_support`). Clippy (si avisa de `AgentInfo` sin `has_telemetry` en algún literal, añádelo) y fmt.

- [ ] **Step 8: Commit**

```bash
git add crates
git commit -m "feat(core): lotes de telemetría con herramientas, ToolCallRepo y evento ToolsRecorded"
```

---

### Task 3: Repo SQLite de llamadas

**Files:**
- Create: `crates/adapter-sqlite/migrations/005_tool_calls.sql`, `crates/adapter-sqlite/src/tools.rs`, `crates/adapter-sqlite/tests/tools.rs`
- Modify: `crates/adapter-sqlite/src/db.rs`, `src/lib.rs`, `src/sessions.rs` (hacer `COLS` y `row_to_session` `pub(crate)`)

**Interfaces:**
- Consumes: `ToolCallRepo`, `ToolEvent`, `ToolCall` (Tasks 1–2).
- Produces: `orchestator_sqlite::SqliteToolCallRepo::new(db: Arc<Db>) -> Self`.

- [ ] **Step 1: Tests que fallan — `crates/adapter-sqlite/tests/tools.rs`**

```rust
use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use orchestator_core::domain::{NewProject, Project, Session, SessionId, ToolEvent};
use orchestator_core::ports::{ProjectRepo, SessionRepo, ToolCallRepo};
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo, SqliteToolCallRepo};

fn t(secs: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 9, 9, 0, 0).unwrap() + Duration::seconds(secs)
}

struct Fx {
    tools: SqliteToolCallRepo,
    sessions: SqliteSessionRepo,
    projects: SqliteProjectRepo,
    project: Project,
}

fn project(name: &str) -> Project {
    Project::create(
        NewProject {
            name: name.into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        t(0),
    )
    .unwrap()
}

fn fx() -> Fx {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let projects = SqliteProjectRepo::new(db.clone());
    let p = project("Demo");
    projects.insert(&p).unwrap();
    Fx {
        tools: SqliteToolCallRepo::new(db.clone()),
        sessions: SqliteSessionRepo::new(db),
        projects,
        project: p,
    }
}

fn session(f: &Fx, p: &Project, start: i64, ended: bool) -> Session {
    let mut s = Session::start(p.id, "claude-code".into(), t(start));
    f.sessions.insert(&s).unwrap();
    if ended {
        s.ended_at = Some(t(start + 60));
        s.total_secs = 60;
        s.exit_code = Some(0);
        f.sessions.update(&s).unwrap();
    }
    s
}

fn started(id: &str, s: SessionId, name: &str, at: i64) -> ToolEvent {
    ToolEvent::Started {
        tool_use_id: id.into(),
        session_id: s,
        name: name.into(),
        server: None,
        detail: None,
        sidechain: false,
        ts: t(at),
    }
}

fn finished(id: &str, at: i64, is_error: bool) -> ToolEvent {
    ToolEvent::Finished {
        tool_use_id: id.into(),
        ts: t(at),
        is_error,
    }
}

#[test]
fn record_is_idempotent_and_ignores_orphans() {
    let f = fx();
    let s = session(&f, &f.project, 0, false);
    let first = f
        .tools
        .record(&[started("a", s.id, "Bash", 1), started("a", s.id, "Bash", 1), finished("a", 3, true)])
        .unwrap();
    assert_eq!(first, 2); // un inicio + un final
    // Final repetido y final huérfano: no cambian nada.
    assert_eq!(f.tools.record(&[finished("a", 9, false), finished("zz", 9, false)]).unwrap(), 0);
    let calls = f.tools.session_calls(&s.id).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].started_at, calls[0].ended_at, calls[0].is_error), (t(1), Some(t(3)), Some(true)));
    assert_eq!(calls[0].name, "Bash");
}

#[test]
fn keeps_server_detail_and_sidechain() {
    let f = fx();
    let s = session(&f, &f.project, 0, false);
    f.tools
        .record(&[ToolEvent::Started {
            tool_use_id: "m".into(),
            session_id: s.id,
            name: "authenticate".into(),
            server: Some("canva".into()),
            detail: Some("d".into()),
            sidechain: true,
            ts: t(1),
        }])
        .unwrap();
    let c = &f.tools.session_calls(&s.id).unwrap()[0];
    assert_eq!((c.server.as_deref(), c.detail.as_deref(), c.sidechain), (Some("canva"), Some("d"), true));
    assert_eq!((c.ended_at, c.is_error), (None, None));
}

#[test]
fn range_calls_filter_by_time_and_project() {
    let f = fx();
    let other = project("Otro");
    f.projects.insert(&other).unwrap();
    let s1 = session(&f, &f.project, 0, false);
    let s2 = session(&f, &other, 0, false);
    f.tools
        .record(&[started("a", s1.id, "Bash", 10), started("b", s1.id, "Read", 500), started("c", s2.id, "Bash", 20)])
        .unwrap();
    let ids = |v: Vec<orchestator_core::domain::ToolCall>| -> Vec<String> {
        v.into_iter().map(|c| c.tool_use_id).collect()
    };
    assert_eq!(ids(f.tools.range_calls(t(0), t(100), None).unwrap()), vec!["a", "c"]);
    assert_eq!(ids(f.tools.range_calls(t(0), t(1000), Some(&f.project.id)).unwrap()), vec!["a", "b"]);
    assert!(f.tools.range_calls(t(600), t(700), None).unwrap().is_empty());
}

#[test]
fn unscanned_sessions_and_mark_scanned() {
    let f = fx();
    let open = session(&f, &f.project, 0, false);
    let a = session(&f, &f.project, 10, true);
    let b = session(&f, &f.project, 20, true);
    let ids: Vec<SessionId> = f.tools.unscanned_sessions().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![a.id, b.id]);
    assert!(!ids.contains(&open.id));
    f.tools.mark_scanned(&a.id).unwrap();
    let ids: Vec<SessionId> = f.tools.unscanned_sessions().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![b.id]);
}
```

Run: `cargo test -p orchestator-sqlite --test tools` → no compila (`SqliteToolCallRepo` no existe).

- [ ] **Step 2: Migración**

`crates/adapter-sqlite/migrations/005_tool_calls.sql`:

```sql
CREATE TABLE tool_calls (
    tool_use_id TEXT PRIMARY KEY,
    session_id  TEXT NOT NULL REFERENCES sessions(id),
    name        TEXT NOT NULL,
    server      TEXT,
    detail      TEXT,
    sidechain   INTEGER NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    is_error    INTEGER
);
CREATE INDEX idx_tool_calls_session ON tool_calls(session_id);
CREATE INDEX idx_tool_calls_started ON tool_calls(started_at);
ALTER TABLE sessions ADD COLUMN tools_scanned INTEGER NOT NULL DEFAULT 0;
```

En `db.rs` añadir `include_str!("../migrations/005_tool_calls.sql"),` a `MIGRATIONS`.

- [ ] **Step 3: `src/sessions.rs`**

Cambiar `const COLS` a `pub(crate) const COLS` y `fn row_to_session` a `pub(crate) fn row_to_session`.

- [ ] **Step 4: `src/tools.rs`**

```rust
use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::CoreResult;
use orchestator_core::domain::{ProjectId, Session, SessionId, ToolCall, ToolEvent};
use orchestator_core::ports::ToolCallRepo;
use rusqlite::{Row, params};

use crate::db::{Db, conv_err, storage};
use crate::sessions::{COLS, row_to_session};
use crate::time::{from_ms, to_ms};

const TOOL_COLS: &str = "t.tool_use_id, t.session_id, t.name, t.server, t.detail, \
    t.sidechain, t.started_at, t.ended_at, t.is_error";

pub struct SqliteToolCallRepo {
    db: Arc<Db>,
}

impl SqliteToolCallRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_call(r: &Row<'_>) -> rusqlite::Result<ToolCall> {
    let session_id: String = r.get(1)?;
    let ended: Option<i64> = r.get(7)?;
    let is_error: Option<bool> = r.get(8)?;
    Ok(ToolCall {
        tool_use_id: r.get(0)?,
        session_id: session_id.parse().map_err(|e| conv_err(1, e))?,
        name: r.get(2)?,
        server: r.get(3)?,
        detail: r.get(4)?,
        sidechain: r.get(5)?,
        started_at: from_ms(r.get(6)?),
        ended_at: ended.map(from_ms),
        is_error,
    })
}

impl ToolCallRepo for SqliteToolCallRepo {
    fn record(&self, events: &[ToolEvent]) -> CoreResult<usize> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let mut changed = 0;
        for e in events {
            changed += match e {
                ToolEvent::Started {
                    tool_use_id,
                    session_id,
                    name,
                    server,
                    detail,
                    sidechain,
                    ts,
                } => tx.execute(
                    "INSERT OR IGNORE INTO tool_calls \
                     (tool_use_id, session_id, name, server, detail, sidechain, started_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        tool_use_id,
                        session_id.to_string(),
                        name,
                        server,
                        detail,
                        sidechain,
                        to_ms(*ts)
                    ],
                ),
                ToolEvent::Finished {
                    tool_use_id,
                    ts,
                    is_error,
                } => tx.execute(
                    "UPDATE tool_calls SET ended_at = ?2, is_error = ?3 \
                     WHERE tool_use_id = ?1 AND ended_at IS NULL",
                    params![tool_use_id, to_ms(*ts), is_error],
                ),
            }
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        Ok(changed)
    }

    fn session_calls(&self, session_id: &SessionId) -> CoreResult<Vec<ToolCall>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {TOOL_COLS} FROM tool_calls t WHERE t.session_id = ?1 ORDER BY t.started_at"
            ))
            .map_err(storage)?;
        let calls = stmt
            .query_map([session_id.to_string()], row_to_call)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(calls)
    }

    fn range_calls(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<Vec<ToolCall>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {TOOL_COLS} FROM tool_calls t JOIN sessions s ON s.id = t.session_id \
                 WHERE t.started_at >= ?1 AND t.started_at < ?2 \
                 AND (?3 IS NULL OR s.project_id = ?3) ORDER BY t.started_at"
            ))
            .map_err(storage)?;
        let calls = stmt
            .query_map(
                params![to_ms(from), to_ms(to), project_id.map(|p| p.to_string())],
                row_to_call,
            )
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(calls)
    }

    fn unscanned_sessions(&self) -> CoreResult<Vec<Session>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM sessions \
                 WHERE ended_at IS NOT NULL AND tools_scanned = 0 ORDER BY started_at"
            ))
            .map_err(storage)?;
        let sessions = stmt
            .query_map([], row_to_session)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(sessions)
    }

    fn mark_scanned(&self, session_id: &SessionId) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "UPDATE sessions SET tools_scanned = 1 WHERE id = ?1",
                [session_id.to_string()],
            )
            .map_err(storage)?;
        Ok(())
    }
}
```

En `lib.rs`: `mod tools;` y `pub use tools::SqliteToolCallRepo;`.

- [ ] **Step 5: Verificar**

Run: `cargo test -p orchestator-sqlite` → PASS (incluye los tests de versión de esquema, ahora v5). Workspace, clippy, fmt.

- [ ] **Step 6: Commit**

```bash
git add crates/adapter-sqlite
git commit -m "feat(sqlite): tabla tool_calls y repo idempotente de llamadas"
```

---

### Task 4: `TelemetryService` guarda herramientas

**Files:**
- Modify: `crates/core/src/services/telemetry_service.rs`
- Modify: `crates/core/src/services/session_service.rs` (fixture de tests)
- Modify: `app/src-tauri/src/state.rs`

**Interfaces:**
- Consumes: `ToolCallRepo`, `TelemetryBatch`, `DomainEvent::ToolsRecorded`, `InMemoryToolCallRepo`, `SqliteToolCallRepo`.
- Produces: `TelemetryService::new(usage: Arc<dyn UsageRepo>, tools: Arc<dyn ToolCallRepo>, pricing: Arc<dyn PricingTable>, events: Arc<EventBus>)`.

- [ ] **Step 1: Tests que fallan**

En el módulo de tests de `telemetry_service.rs`:
- `Fx` gana `tools: Arc<InMemoryToolCallRepo>`; en `fx()` crear `let tools = Arc::new(InMemoryToolCallRepo::default());` y pasar `tools.clone()` como segundo argumento de `TelemetryService::new`.
- Tests nuevos:

```rust
    fn started(id: &str, sid: SessionId) -> ToolEvent {
        ToolEvent::Started {
            tool_use_id: id.into(),
            session_id: sid,
            name: "Bash".into(),
            server: None,
            detail: None,
            sidechain: false,
            ts: DateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn tools_are_recorded_and_published_only_when_something_changed() {
        let f = fx();
        let batch = TelemetryBatch {
            usage: vec![],
            tools: vec![
                started("t1", f.sid),
                ToolEvent::Finished {
                    tool_use_id: "t1".into(),
                    ts: DateTime::UNIX_EPOCH,
                    is_error: false,
                },
            ],
        };
        f.tel.push_batch(batch.clone());
        f.tel.push_batch(batch);
        f.svc.poll_all().unwrap();
        f.svc.poll_all().unwrap();
        assert_eq!(f.tools.calls().len(), 1);
        assert!(f.tools.calls()[0].ended_at.is_some());
        assert_eq!(
            f.log.events(),
            vec![DomainEvent::ToolsRecorded {
                session_id: f.sid,
                project_id: f.pid
            }]
        );
    }

    #[test]
    fn finish_marks_the_session_as_scanned() {
        let f = fx();
        f.tel.push_batch(TelemetryBatch {
            usage: vec![],
            tools: vec![started("t1", f.sid)],
        });
        f.svc.finish(&f.sid).unwrap();
        assert!(f.tools.is_scanned(&f.sid));
        assert_eq!(f.tools.calls().len(), 1);
    }
```

(añade `use crate::domain::ToolEvent;` y `use crate::ports::TelemetryBatch;` al módulo de tests si `use super::*` no los trae).

Run: `cargo test -p orchestator-core telemetry_service` → no compila (firma de `new`).

- [ ] **Step 2: Implementación**

- Struct: añadir campo `tools: Arc<dyn ToolCallRepo>`; `new(usage, tools, pricing, events)`.
- Imports: `ToolCallRepo`, `TelemetryBatch` de `crate::ports`.
- `poll_all`: `batch.and_then(|b| self.ingest(session_id, project_id, b))`.
- `finish`:

```rust
        let (project_id, batch) = {
            let mut t = tracked.lock().unwrap();
            (t.project_id, t.source.poll())
        };
        self.ingest(*session_id, project_id, batch?)?;
        self.tools.mark_scanned(session_id)
```

- `ingest` recibe `batch: TelemetryBatch`:

```rust
    fn ingest(
        &self,
        session_id: SessionId,
        project_id: ProjectId,
        batch: TelemetryBatch,
    ) -> CoreResult<()> {
        let TelemetryBatch { usage, tools } = batch;
        if !usage.is_empty() {
            // … cuerpo actual de precios + record + UsageRecorded, usando `usage` …
        }
        if !tools.is_empty() && self.tools.record(&tools)? > 0 {
            self.events.publish(&DomainEvent::ToolsRecorded {
                session_id,
                project_id,
            });
        }
        Ok(())
    }
```

(Mueve el cuerpo actual de `ingest` dentro del `if !usage.is_empty()`, sustituyendo `batch` por `usage`; elimina el `return Ok(())` temprano.)

- [ ] **Step 3: Otros constructores**

- `session_service.rs` (fixture `fx`): `TelemetryService::new(usage.clone(), Arc::new(InMemoryToolCallRepo::default()), Arc::new(FakePricing { per_token: 0.0 }), events.clone())`.
- `app/src-tauri/src/state.rs`: importar `SqliteToolCallRepo`; antes de `session_repo`: `let tool_repo = Arc::new(SqliteToolCallRepo::new(db.clone()));`; `TelemetryService::new(usage_repo, tool_repo.clone(), pricing, events.clone())`. (`tool_repo` se usará en la Task 6; si clippy avisa de variable sin uso tras el clone, pásalo directamente sin `.clone()` en esta task.)

- [ ] **Step 4: Verificar**

Run: `cargo test --workspace` → PASS. Clippy, fmt.

- [ ] **Step 5: Commit**

```bash
git add crates app/src-tauri/src/state.rs
git commit -m "feat(core): TelemetryService guarda llamadas a herramientas y publica ToolsRecorded"
```

---

### Task 5: Extraer herramientas de los transcripts de Claude Code

**Files:**
- Modify: `crates/agent-claude-code/src/transcript.rs`, `src/agent.rs`

**Interfaces:**
- Consumes: `classify_tool`, `ToolEvent`, `TelemetryBatch`.
- Produces: `ClaudeTranscriptSource::poll` devuelve uso y herramientas; `ClaudeCodeAgent::has_telemetry() == true`.

- [ ] **Step 1: Tests que fallan (en `transcript.rs`)**

```rust
    fn tool_use_line(msg: &str, id: &str, name: &str, input: serde_json::Value, ts: &str) -> String {
        json!({
            "type": "assistant",
            "timestamp": ts,
            "message": {
                "id": msg,
                "model": "claude-opus-5-5",
                "content": [{ "type": "tool_use", "id": id, "name": name, "input": input, "caller": {} }],
                "usage": { "input_tokens": 1, "output_tokens": 1 }
            }
        })
        .to_string()
    }

    fn tool_result_line(id: &str, ts: &str, is_error: Option<bool>) -> String {
        let mut block = json!({ "type": "tool_result", "tool_use_id": id, "content": "salida secreta" });
        if let Some(e) = is_error {
            block["is_error"] = json!(e);
        }
        json!({ "type": "user", "timestamp": ts, "message": { "role": "user", "content": [block] } })
            .to_string()
    }

    #[test]
    fn extracts_tool_calls_once_and_their_results() {
        let mut f = fx();
        let text = [
            tool_use_line("m1", "t1", "Bash", json!({ "command": "echo secreto" }), "2026-11-09T10:00:00Z"),
            // El mismo bloque repetido en otra línea del mismo mensaje.
            tool_use_line("m1", "t1", "Bash", json!({ "command": "echo secreto" }), "2026-11-09T10:00:00Z"),
            tool_result_line("t1", "2026-11-09T10:00:02Z", Some(true)),
            tool_use_line("m2", "t2", "Skill", json!({ "skill": "brainstorming" }), "2026-11-09T10:00:03Z"),
            tool_result_line("t2", "2026-11-09T10:00:04Z", None),
        ]
        .join("\n")
            + "\n";
        append(&main_file(&f), &text);
        let batch = f.source.poll().unwrap();
        assert_eq!(batch.usage.len(), 2);
        let started: Vec<(&str, &str, Option<&str>)> = batch
            .tools
            .iter()
            .filter_map(|e| match e {
                ToolEvent::Started { tool_use_id, name, detail, .. } => {
                    Some((tool_use_id.as_str(), name.as_str(), detail.as_deref()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(started, vec![("t1", "Bash", None), ("t2", "Skill", Some("brainstorming"))]);
        let finished: Vec<(&str, bool)> = batch
            .tools
            .iter()
            .filter_map(|e| match e {
                ToolEvent::Finished { tool_use_id, is_error, .. } => Some((tool_use_id.as_str(), *is_error)),
                _ => None,
            })
            .collect();
        assert_eq!(finished, vec![("t1", true), ("t2", false)]);
        // Nada del input ni del resultado llega al lote.
        assert!(!format!("{:?}", batch.tools).contains("secret"));
        assert!(f.source.poll().unwrap().tools.is_empty());
    }

    #[test]
    fn tool_calls_in_subagents_are_sidechain() {
        let mut f = fx();
        let sub = f.dir.join(f.id.to_string()).join("subagents").join("agent-a1.jsonl");
        append(&sub, &format!("{}\n", tool_use_line("s1", "t9", "Read", json!({}), "2026-11-09T10:00:00Z")));
        let batch = f.source.poll().unwrap();
        match batch.tools.as_slice() {
            [ToolEvent::Started { sidechain, session_id, .. }] => {
                assert!(*sidechain);
                assert_eq!(*session_id, f.id);
            }
            other => panic!("inesperado: {other:?}"),
        }
    }

    #[test]
    fn user_lines_without_blocks_yield_nothing() {
        let parsed = parse_line(&user_line(), SessionId::new(), false).unwrap();
        assert!(parsed.usage.is_none() && parsed.tools.is_empty());
    }
```

Actualizar el test existente `missing_cache_breakdown_counts_as_5m`: `parse_line(&line, SessionId::new(), false).unwrap().usage.unwrap()`.

Run: `cargo test -p orchestator-agent-claude-code` → no compila (`ToolEvent` no importado / `parse_line` devuelve `Option`).

- [ ] **Step 2: Implementación**

Imports: `use orchestator_core::domain::{AgentUsage, SessionId, ToolEvent, classify_tool};` y `use orchestator_core::ports::{TelemetryBatch, TelemetrySource};`.

`ClaudeTranscriptSource` gana `emitted_tools: HashSet<String>` (inicializado en `new`).

`poll`:

```rust
    fn poll(&mut self) -> CoreResult<TelemetryBatch> {
        let mut out = TelemetryBatch::default();
        for (path, sidechain) in self.files() {
            let lines = match self.read_new_lines(&path) {
                Ok(lines) => lines,
                Err(e) => {
                    eprintln!("telemetría: no se pudo leer {}: {e}", path.display());
                    continue;
                }
            };
            for line in lines.iter().filter(|l| !l.trim().is_empty()) {
                match parse_line(line, self.session_id, sidechain) {
                    Ok(parsed) => {
                        if let Some(usage) = parsed.usage
                            && self.emitted.insert(usage.message_id.clone())
                        {
                            out.usage.push(usage);
                        }
                        for event in parsed.tools {
                            let fresh = match &event {
                                ToolEvent::Started { tool_use_id, .. } => {
                                    self.emitted_tools.insert(tool_use_id.clone())
                                }
                                // El repo ignora finales repetidos.
                                ToolEvent::Finished { .. } => true,
                            };
                            if fresh {
                                out.tools.push(event);
                            }
                        }
                    }
                    Err(e) => eprintln!("telemetría: línea inválida en {}: {e}", path.display()),
                }
            }
        }
        Ok(out)
    }
```

`parse_line` y helpers (reemplazan a la función actual):

```rust
/// Lo que aporta una línea del transcript.
#[derive(Debug, Default)]
pub(crate) struct ParsedLine {
    pub usage: Option<AgentUsage>,
    pub tools: Vec<ToolEvent>,
}

pub(crate) fn parse_line(
    line: &str,
    session_id: SessionId,
    sidechain: bool,
) -> Result<ParsedLine, serde_json::Error> {
    let v: Value = serde_json::from_str(line)?;
    let sidechain = sidechain
        || v.get("isSidechain")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    let ts = line_ts(&v);
    let blocks: &[Value] = v["message"]
        .get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    Ok(match v.get("type").and_then(Value::as_str) {
        Some("assistant") => ParsedLine {
            usage: usage_of(&v, session_id, sidechain, ts),
            tools: blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_use"))
                .filter_map(|b| {
                    let id = b.get("id").and_then(Value::as_str)?;
                    let raw = b.get("name").and_then(Value::as_str)?;
                    let (name, server, detail) =
                        classify_tool(raw, b.get("input").unwrap_or(&Value::Null));
                    Some(ToolEvent::Started {
                        tool_use_id: id.to_owned(),
                        session_id,
                        name,
                        server,
                        detail,
                        sidechain,
                        ts,
                    })
                })
                .collect(),
        },
        Some("user") => ParsedLine {
            usage: None,
            tools: blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
                .filter_map(|b| {
                    let id = b.get("tool_use_id").and_then(Value::as_str)?;
                    Some(ToolEvent::Finished {
                        tool_use_id: id.to_owned(),
                        ts,
                        is_error: b.get("is_error").and_then(Value::as_bool) == Some(true),
                    })
                })
                .collect(),
        },
        _ => ParsedLine::default(),
    })
}

fn line_ts(v: &Value) -> DateTime<Utc> {
    v.get("timestamp")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now)
}

/// Uso de un mensaje del asistente, si trae `id` y `usage`.
fn usage_of(v: &Value, session_id: SessionId, sidechain: bool, ts: DateTime<Utc>) -> Option<AgentUsage> {
    let message = &v["message"];
    let id = message.get("id").and_then(Value::as_str)?;
    let usage = message.get("usage")?;
    let n = |value: &Value, key: &str| value.get(key).and_then(Value::as_i64).unwrap_or(0);
    let (cache_write_5m, cache_write_1h) = match usage.get("cache_creation") {
        Some(c) if c.is_object() => (
            n(c, "ephemeral_5m_input_tokens"),
            n(c, "ephemeral_1h_input_tokens"),
        ),
        _ => (n(usage, "cache_creation_input_tokens"), 0),
    };
    Some(AgentUsage {
        session_id,
        message_id: id.to_owned(),
        model: message
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned(),
        input: n(usage, "input_tokens"),
        output: n(usage, "output_tokens"),
        cache_read: n(usage, "cache_read_input_tokens"),
        cache_write_5m,
        cache_write_1h,
        sidechain,
        cost_usd: 0.0,
        priced: false,
        ts,
    })
}
```

En `agent.rs` (`impl AgentAdapter for ClaudeCodeAgent`):

```rust
    fn has_telemetry(&self) -> bool {
        true
    }
```

y en el test `identity_and_resume_support` añadir `assert!(a.has_telemetry());`.

- [ ] **Step 3: Verificar**

Run: `cargo test -p orchestator-agent-claude-code` → PASS (tests viejos + 3 nuevos). Workspace, clippy, fmt.

- [ ] **Step 4: Commit**

```bash
git add crates/agent-claude-code
git commit -m "feat(claude-code): extraer llamadas a herramientas y resultados del transcript"
```

---

### Task 6: `ToolService`, relleno del histórico y comandos

**Files:**
- Create: `crates/core/src/services/tool_service.rs`
- Modify: `crates/core/src/services/mod.rs`
- Modify: `app/src-tauri/src/state.rs`, `lib.rs`, `commands.rs`, `usage_events.rs`

**Interfaces:**
- Consumes: `ToolCallRepo`, `ProjectRepo`, `AgentRegistry`, `EventBus`, `aggregate_tools`, `day_range`, `DASHBOARD_RANGES`.
- Produces:
  - `ToolService::new(projects: Arc<dyn ProjectRepo>, tools: Arc<dyn ToolCallRepo>, agents: Arc<AgentRegistry>, events: Arc<EventBus>) -> Self`
  - `backfill(&self) -> CoreResult<usize>`
  - `session_stats(&self, id: &SessionId) -> CoreResult<Vec<ToolStats>>`
  - `stats<Tz: TimeZone>(&self, now: &DateTime<Tz>, days: u32, project_id: Option<&ProjectId>) -> CoreResult<Vec<ToolStats>>`
  - Tauri: `session_tools(id)`, `tool_stats(days, project_id)`.

- [ ] **Step 1: Servicio con tests**

`crates/core/src/services/tool_service.rs`:

```rust
use std::sync::Arc;

use chrono::{DateTime, TimeZone};

use crate::domain::periods::day_range;
use crate::domain::{ProjectId, SessionId, ToolStats, aggregate_tools};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{ProjectRepo, TelemetryCtx, ToolCallRepo};
use crate::registry::AgentRegistry;
use crate::services::DASHBOARD_RANGES;
use crate::{CoreError, CoreResult};

/// Consultas de herramientas y relleno único del histórico desde los transcripts.
pub struct ToolService {
    projects: Arc<dyn ProjectRepo>,
    tools: Arc<dyn ToolCallRepo>,
    agents: Arc<AgentRegistry>,
    events: Arc<EventBus>,
}

impl ToolService {
    pub fn new(
        projects: Arc<dyn ProjectRepo>,
        tools: Arc<dyn ToolCallRepo>,
        agents: Arc<AgentRegistry>,
        events: Arc<EventBus>,
    ) -> Self {
        Self {
            projects,
            tools,
            agents,
            events,
        }
    }

    pub fn session_stats(&self, session_id: &SessionId) -> CoreResult<Vec<ToolStats>> {
        Ok(aggregate_tools(&self.tools.session_calls(session_id)?))
    }

    pub fn stats<Tz: TimeZone>(
        &self,
        now: &DateTime<Tz>,
        days: u32,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<Vec<ToolStats>> {
        if !DASHBOARD_RANGES.contains(&days) {
            return Err(CoreError::Validation(format!(
                "rango de días no válido: {days} (usa 7, 30 o 90)"
            )));
        }
        let (from, to) = day_range(now, days);
        Ok(aggregate_tools(&self.tools.range_calls(from, to, project_id)?))
    }

    /// Lee una vez las herramientas de cada sesión cerrada sin leer. Devuelve
    /// cuántas sesiones aportaron llamadas. Un fallo en una sesión se registra
    /// y la sesión queda sin marcar para reintentarla en el próximo arranque.
    pub fn backfill(&self) -> CoreResult<usize> {
        let mut filled = 0;
        let mut last = None;
        for session in self.tools.unscanned_sessions()? {
            let project = match self.projects.get(&session.project_id) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("relleno de herramientas: sesión {}: {e}", session.id);
                    continue;
                }
            };
            let source = match (self.agents.get(&session.agent_id), project) {
                (Some(agent), Some(project)) => agent.telemetry(&TelemetryCtx {
                    session_id: session.id,
                    project_path: project.path.clone(),
                }),
                _ => None,
            };
            let Some(mut source) = source else {
                self.tools.mark_scanned(&session.id)?;
                continue;
            };
            match source.poll().and_then(|b| self.tools.record(&b.tools)) {
                Ok(changed) => {
                    self.tools.mark_scanned(&session.id)?;
                    if changed > 0 {
                        filled += 1;
                        last = Some((session.id, session.project_id));
                    }
                }
                Err(e) => eprintln!("relleno de herramientas: sesión {}: {e}", session.id),
            }
        }
        if let Some((session_id, project_id)) = last {
            self.events.publish(&DomainEvent::ToolsRecorded {
                session_id,
                project_id,
            });
        }
        Ok(filled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project, Session, ToolEvent};
    use crate::ports::TelemetryBatch;
    use crate::testing::*;
    use chrono::{Duration, FixedOffset, Utc};

    struct Fx {
        svc: ToolService,
        tools: Arc<InMemoryToolCallRepo>,
        tel: FakeTelemetry,
        log: EventLog,
        project: Project,
    }

    fn fx() -> Fx {
        let projects = Arc::new(InMemoryProjectRepo::default());
        let project = Project::create(
            NewProject {
                name: "Demo".into(),
                path: std::env::temp_dir(),
                default_agent: "fake".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap();
        projects.insert(&project).unwrap();
        let tel = FakeTelemetry::default();
        let mut agents = AgentRegistry::new();
        agents
            .register(Arc::new(StaticAgent::new("fake", "f").with_telemetry(tel.clone())))
            .unwrap();
        agents
            .register(Arc::new(StaticAgent::new("plain", "p")))
            .unwrap();
        let tools = Arc::new(InMemoryToolCallRepo::default());
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        Fx {
            svc: ToolService::new(projects, tools.clone(), Arc::new(agents), events),
            tools,
            tel,
            log,
            project,
        }
    }

    fn ended(f: &Fx, agent: &str, project_id: ProjectId) -> Session {
        let mut s = Session::start(project_id, agent.into(), Utc::now());
        s.ended_at = Some(s.started_at + Duration::seconds(60));
        f.tools.add_session(s.clone());
        s
    }

    fn started(id: &str, s: &Session, name: &str) -> ToolEvent {
        ToolEvent::Started {
            tool_use_id: id.into(),
            session_id: s.id,
            name: name.into(),
            server: None,
            detail: None,
            sidechain: false,
            ts: s.started_at,
        }
    }

    #[test]
    fn backfill_records_tools_marks_and_publishes_once() {
        let f = fx();
        let s = ended(&f, "fake", f.project.id);
        f.tel.push_batch(TelemetryBatch {
            usage: vec![usage(s.id, "m1", 1, 1)],
            tools: vec![started("t1", &s, "Bash")],
        });
        assert_eq!(f.svc.backfill().unwrap(), 1);
        assert_eq!(f.tools.calls().len(), 1);
        assert!(f.tools.is_scanned(&s.id));
        assert_eq!(
            f.log.events(),
            vec![DomainEvent::ToolsRecorded {
                session_id: s.id,
                project_id: f.project.id
            }]
        );
        // Ya marcada: un segundo relleno no la vuelve a leer.
        assert_eq!(f.svc.backfill().unwrap(), 0);
        assert_eq!(f.tel.polls(), 1);
    }

    #[test]
    fn sessions_without_telemetry_agent_or_project_are_marked_without_reading() {
        let f = fx();
        let plain = ended(&f, "plain", f.project.id);
        let unknown_agent = ended(&f, "nope", f.project.id);
        let unknown_project = ended(&f, "fake", ProjectId::new());
        assert_eq!(f.svc.backfill().unwrap(), 0);
        assert_eq!(f.tel.polls(), 0);
        for s in [&plain, &unknown_agent, &unknown_project] {
            assert!(f.tools.is_scanned(&s.id));
        }
        assert!(f.log.events().is_empty());
    }

    #[test]
    fn a_failing_session_is_retried_next_time() {
        let f = fx();
        let s = ended(&f, "fake", f.project.id);
        f.tel.fail_next();
        assert_eq!(f.svc.backfill().unwrap(), 0);
        assert!(!f.tools.is_scanned(&s.id));
        assert_eq!(f.svc.backfill().unwrap(), 0); // lote vacío: se marca
        assert!(f.tools.is_scanned(&s.id));
    }

    #[test]
    fn stats_validate_range_and_filter_by_project() {
        let f = fx();
        let now = FixedOffset::west_opt(5 * 3600)
            .unwrap()
            .from_utc_datetime(&Utc::now().naive_utc());
        let s = ended(&f, "fake", f.project.id);
        f.tools
            .record(&[started("a", &s, "Bash"), started("b", &s, "Bash"), started("c", &s, "Read")])
            .unwrap();
        assert!(matches!(f.svc.stats(&now, 14, None), Err(CoreError::Validation(_))));
        let all = f.svc.stats(&now, 7, None).unwrap();
        assert_eq!(
            all.iter().map(|t| (t.name.as_str(), t.calls)).collect::<Vec<_>>(),
            vec![("Bash", 2), ("Read", 1)]
        );
        assert!(f.svc.stats(&now, 7, Some(&ProjectId::new())).unwrap().is_empty());
        assert_eq!(f.svc.session_stats(&s.id).unwrap().len(), 2);
    }
}
```

(El test `backfill_records_tools_marks_and_publishes_once` mete uso en el lote: el servicio no tiene repo de uso, así que ese uso se descarta por construcción.)

En `services/mod.rs`: `mod tool_service;` y `pub use tool_service::*;`.

Run: `cargo test -p orchestator-core tool_service` → 4 PASS.

- [ ] **Step 2: `AppState` y arranque**

`state.rs`:
- import `ToolService`.
- campo `pub tools: Arc<ToolService>,`.
- en `init`, tras crear `agents` (ya `Arc`) y antes de `ProjectService::new(project_repo, clock)` consuma `project_repo`:

```rust
        let tools = Arc::new(ToolService::new(
            project_repo.clone(),
            tool_repo,
            agents.clone(),
            events.clone(),
        ));
```

  (si en la Task 4 pasaste `tool_repo` sin clonar a `TelemetryService`, cámbialo a `tool_repo.clone()` allí).
- en `Ok(Self { ... })` añadir `tools,`.
- en el test `init_creates_db_pricing_and_registers_agents` añadir: `assert!(agents[1].has_telemetry && !agents[0].has_telemetry);` y `assert_eq!(state.tools.backfill().unwrap(), 0);`.

`lib.rs`, dentro de `setup` tras el hilo `telemetry-poll`:

```rust
            // Relleno único del histórico de herramientas, sin bloquear el arranque.
            let tools = app.state::<AppState>().tools.clone();
            std::thread::Builder::new()
                .name("tool-backfill".into())
                .spawn(move || match tools.backfill() {
                    Ok(0) => {}
                    Ok(n) => eprintln!("herramientas: rellenadas {n} sesiones del histórico"),
                    Err(e) => eprintln!("relleno de herramientas falló: {e}"),
                })?;
```

y registrar `commands::session_tools, commands::tool_stats,` en `generate_handler!`.

- [ ] **Step 3: Comandos (`commands.rs`)**

Añadir `ToolStats` al import del dominio y:

```rust
#[tauri::command]
pub fn session_tools(state: State<'_, AppState>, id: SessionId) -> Result<Vec<ToolStats>, String> {
    state.tools.session_stats(&id).map_err(err)
}

#[tauri::command]
pub fn tool_stats(
    state: State<'_, AppState>,
    days: u32,
    project_id: Option<ProjectId>,
) -> Result<Vec<ToolStats>, String> {
    state
        .tools
        .stats(&Local::now(), days, project_id.as_ref())
        .map_err(err)
}
```

- [ ] **Step 4: Reenvío del evento (`usage_events.rs`)**

En `usage_event`, añadir el brazo:

```rust
        DomainEvent::ToolsRecorded {
            session_id,
            project_id,
        } => Some(UsageEvent {
            session_id: *session_id,
            project_id: *project_id,
        }),
```

y en el test `only_usage_events_are_forwarded` (renómbralo `only_telemetry_events_are_forwarded`) añadir:

```rust
        let tools = DomainEvent::ToolsRecorded { session_id: sid, project_id: pid };
        assert_eq!(usage_event(&tools).unwrap().session_id, sid);
```

Actualiza el comentario de `forward`: "Reenvía `UsageRecorded` y `ToolsRecorded` como `usage://recorded`".

- [ ] **Step 5: Verificar**

Run: `cargo test --workspace` → PASS. Clippy, fmt.

- [ ] **Step 6: Commit**

```bash
git add crates/core/src/services app/src-tauri/src
git commit -m "feat(app): ToolService con relleno del histórico y comandos de herramientas"
```

---

### Task 7: Frontend: tipos, API y lógica pura

**Files:**
- Modify: `app/src/types.ts`, `app/src/api.ts`
- Create: `app/src/tools.ts`, `app/src/tools.test.ts`

**Interfaces:**
- Produces: `ToolStats` (TS), `AgentInfo.hasTelemetry`, `api.sessionTools(id)`, `api.toolStats(days, projectId)`, `toolLabel`, `errorRate`, `formatMs`, `sortStats`, `ToolSortKey`.

- [ ] **Step 1: Tipos y API**

`types.ts`: en `AgentInfo` añadir `hasTelemetry: boolean;`. Al final:

```ts
export interface ToolStats {
  name: string;
  server: string | null;
  detail: string | null;
  calls: number;
  errors: number;
  unfinished: number;
  totalMs: number;
  avgMs: number;
}
```

`api.ts`: importar `ToolStats` y añadir:

```ts
  sessionTools: (id: string) => invoke<ToolStats[]>("session_tools", { id }),
  toolStats: (days: number, projectId: string | null) => invoke<ToolStats[]>("tool_stats", { days, projectId }),
```

- [ ] **Step 2: Tests — `app/src/tools.test.ts`**

```ts
import { describe, expect, it } from "vitest";
import { errorRate, formatMs, sortStats, toolLabel } from "./tools";
import type { ToolStats } from "./types";

function s(p: Partial<ToolStats>): ToolStats {
  return { name: "Bash", server: null, detail: null, calls: 1, errors: 0, unfinished: 0, totalMs: 0, avgMs: 0, ...p };
}

describe("toolLabel", () => {
  it.each([
    [s({}), "Bash"],
    [s({ name: "Skill", detail: "brainstorming" }), "Skill · brainstorming"],
    [s({ name: "authenticate", server: "claude_ai_Canva" }), "claude_ai_Canva › authenticate"],
  ])("%o → %s", (t, label) => {
    expect(toolLabel(t)).toBe(label);
  });
});

describe("errorRate", () => {
  it("solo cuenta llamadas con resultado", () => {
    expect(errorRate(s({ calls: 5, errors: 1, unfinished: 1 }))).toBe(0.25);
    expect(errorRate(s({ calls: 2, unfinished: 2 }))).toBe(0);
  });
});

describe("formatMs", () => {
  it.each([
    [0, "0 ms"],
    [120, "120 ms"],
    [999, "999 ms"],
    [3400, "3.4 s"],
    [59_940, "59.9 s"],
    [59_960, "1m 00s"],
    [125_000, "2m 05s"],
    [-5, "0 ms"],
  ])("%s → %s", (ms, text) => {
    expect(formatMs(ms)).toBe(text);
  });
});

describe("sortStats", () => {
  const list = [s({ name: "A", calls: 1, errors: 3, totalMs: 10 }), s({ name: "B", calls: 5, totalMs: 1 }), s({ name: "C", calls: 5, totalMs: 99 })];
  it("por llamadas y luego por nombre", () => {
    expect(sortStats(list, "calls").map((t) => t.name)).toEqual(["B", "C", "A"]);
  });
  it("por errores y por tiempo total", () => {
    expect(sortStats(list, "errors")[0].name).toBe("A");
    expect(sortStats(list, "totalMs")[0].name).toBe("C");
  });
  it("no muta la lista", () => {
    sortStats(list, "totalMs");
    expect(list[0].name).toBe("A");
  });
});
```

Run: `pnpm -C app test` → FAIL (módulo no existe).

- [ ] **Step 3: `app/src/tools.ts`**

```ts
import type { ToolStats } from "./types";

export type ToolSortKey = "calls" | "errors" | "totalMs";

export function toolLabel(t: ToolStats): string {
  const base = t.server ? `${t.server} › ${t.name}` : t.name;
  return t.detail ? `${base} · ${t.detail}` : base;
}

/** Fracción de llamadas con resultado que fallaron. */
export function errorRate(t: ToolStats): number {
  const finished = t.calls - t.unfinished;
  return finished > 0 ? t.errors / finished : 0;
}

export function formatMs(ms: number): string {
  const v = Math.max(0, Math.round(ms));
  if (v < 1000) return `${v} ms`;
  const tenths = Math.round(v / 100) / 10;
  if (tenths < 60) return `${tenths.toFixed(1)} s`;
  const secs = Math.round(v / 1000);
  return `${Math.floor(secs / 60)}m ${String(secs % 60).padStart(2, "0")}s`;
}

export function sortStats(list: ToolStats[], key: ToolSortKey): ToolStats[] {
  return [...list].sort((a, b) => b[key] - a[key] || toolLabel(a).localeCompare(toolLabel(b)));
}
```

- [ ] **Step 4: Verificar**

Run: `pnpm -C app test` → PASS; `pnpm -C app build` → OK.

- [ ] **Step 5: Commit**

```bash
git add app/src/types.ts app/src/api.ts app/src/tools.ts app/src/tools.test.ts
git commit -m "feat(ui): tipos, API y formato de las llamadas a herramientas"
```

---

### Task 8: UI por sesión y en el dashboard

**Files:**
- Create: `app/src/components/ToolTable.tsx`, `app/src/components/dashboard/ToolsSection.tsx`
- Modify: `app/src/components/MetricsPanel.tsx`, `app/src/components/dashboard/Dashboard.tsx`, `app/src/App.tsx`, `app/src/styles.css`

**Interfaces:**
- Consumes: Task 7.
- Produces: `ToolTable({ stats, limit? })`, `ToolsSection({ days, projects })`.

- [ ] **Step 1: `ToolTable.tsx`**

```tsx
import { useState } from "react";
import { errorRate, formatMs, sortStats, toolLabel, type ToolSortKey } from "../tools";
import type { ToolStats } from "../types";

interface Props {
  stats: ToolStats[];
  limit?: number;
}

export function ToolTable({ stats, limit }: Props) {
  const [sort, setSort] = useState<ToolSortKey>("calls");
  const [showAll, setShowAll] = useState(false);
  const sorted = sortStats(stats, sort);
  const shown = limit && !showAll ? sorted.slice(0, limit) : sorted;

  const head = (key: ToolSortKey, label: string) => (
    <th>
      <button className="th-sort" aria-pressed={sort === key} onClick={() => setSort(key)}>
        {label}
        {sort === key ? " ▾" : ""}
      </button>
    </th>
  );

  return (
    <div className="tool-table">
      <table className="tools">
        <thead>
          <tr>
            <th>Herramienta</th>
            {head("calls", "Llamadas")}
            {head("errors", "Errores")}
            <th>Sin resultado</th>
            <th>Duración media</th>
            {head("totalMs", "Tiempo total")}
          </tr>
        </thead>
        <tbody>
          {shown.map((t) => (
            <tr key={toolLabel(t)}>
              <td>{toolLabel(t)}</td>
              <td>{t.calls}</td>
              <td className={t.errors > 0 ? "warn-text" : ""} title={`${(errorRate(t) * 100).toFixed(1)}% de las llamadas con resultado`}>
                {t.errors}
              </td>
              <td>{t.unfinished}</td>
              <td>{formatMs(t.avgMs)}</td>
              <td>{formatMs(t.totalMs)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {limit != null && !showAll && sorted.length > limit && (
        <button className="show-all" onClick={() => setShowAll(true)}>
          Ver todas ({sorted.length})
        </button>
      )}
    </div>
  );
}
```

- [ ] **Step 2: Fila desplegable en `MetricsPanel.tsx`**

- imports: `useState` de `react`, `ToolTable` de `./ToolTable`.
- dentro del componente:

```tsx
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.listAgents });
  const withTelemetry = new Set((agents.data ?? []).filter((a) => a.hasTelemetry).map((a) => a.id));
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (id: string) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
```

- cabecera: añadir `<th aria-label="Herramientas" />` como primera columna.
- cuerpo: reemplazar el `.map` de filas por:

```tsx
          {(sessions.data ?? []).map((s) => (
            <SessionRows key={s.id} s={s} expandable={withTelemetry.has(s.agentId)} open={open.has(s.id)} onToggle={() => toggle(s.id)} />
          ))}
```

- y añadir en el mismo archivo:

```tsx
function SessionTools({ id }: { id: string }) {
  const q = useQuery({ queryKey: ["tools", "session", id], queryFn: () => api.sessionTools(id) });
  if (q.isPending) return <p className="muted">Cargando…</p>;
  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (q.data.length === 0) return <p className="muted">Sin llamadas a herramientas.</p>;
  return <ToolTable stats={q.data} />;
}

interface RowsProps {
  s: SessionRow;
  expandable: boolean;
  open: boolean;
  onToggle: () => void;
}

function SessionRows({ s, expandable, open, onToggle }: RowsProps) {
  return (
    <>
      <tr>
        <td>
          {expandable && (
            <button className="expand" aria-expanded={open} aria-label={open ? "Ocultar herramientas" : "Ver herramientas"} onClick={onToggle}>
              {open ? "▾" : "▸"}
            </button>
          )}
        </td>
        <td>{new Date(s.startedAt).toLocaleString()}</td>
        <td>{s.agentId}{s.resumedFrom ? " ↻" : ""}</td>
        <td>{formatDuration(s.activeSecs)}</td>
        <td>{formatDuration(s.totalSecs)}</td>
        <td>{s.usage.messages > 0 ? formatTokens(totalTokens(s.usage)) : "—"}</td>
        <td>{s.usage.messages > 0 ? formatCost(s.usage.costUsd) : "—"}</td>
        <td>{status(s)}</td>
      </tr>
      {open && (
        <tr className="tools-row">
          <td colSpan={8}>
            <SessionTools id={s.id} />
          </td>
        </tr>
      )}
    </>
  );
}
```

- import de tipos: `import type { Session, SessionRow } from "../types";`.

- [ ] **Step 3: `dashboard/ToolsSection.tsx`**

```tsx
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import type { ProjectSummary } from "../../types";
import { ToolTable } from "../ToolTable";

interface Props {
  days: number;
  projects: ProjectSummary[];
}

export function ToolsSection({ days, projects }: Props) {
  const [projectId, setProjectId] = useState<string | null>(null);
  const q = useQuery({
    queryKey: ["tools", "stats", days, projectId],
    queryFn: () => api.toolStats(days, projectId),
    refetchInterval: 60_000,
  });
  return (
    <section className="tools-section">
      <header className="dashboard-header">
        <h3>Herramientas</h3>
        <select aria-label="Proyecto" value={projectId ?? ""} onChange={(e) => setProjectId(e.target.value || null)}>
          <option value="">Todos los proyectos</option>
          {projects.map((p) => (
            <option key={p.projectId} value={p.projectId}>
              {p.name}
            </option>
          ))}
        </select>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className="error">{String(q.error)}</p>}
      {q.data && (q.data.length === 0 ? <p className="muted">Aún no hay llamadas a herramientas en este rango.</p> : <ToolTable stats={q.data} limit={15} />)}
    </section>
  );
}
```

En `Dashboard.tsx`: `import { ToolsSection } from "./ToolsSection";` y, dentro del bloque `{d && (<> … </>)}`, tras el gráfico (o el mensaje vacío), añadir `<ToolsSection days={days} projects={d.projects} />`.

- [ ] **Step 4: Refresco (`App.tsx`)**

Añadir `qc.invalidateQueries({ queryKey: ["tools"] });` en `refreshMetrics` y en el listener de `onUsage`.

- [ ] **Step 5: Estilos (al final de `styles.css`)**

```css
.tools-section { margin-top: 16px; }
.tools-section h3 { margin: 0; font-size: 14px; }
table.tools { width: 100%; border-collapse: collapse; font-size: 12px; }
table.tools th, table.tools td { text-align: left; padding: 4px 6px; border-bottom: 1px solid var(--border); white-space: nowrap; }
.th-sort { border: none; background: transparent; padding: 0; font-weight: 600; }
.th-sort[aria-pressed="true"] { color: var(--accent); }
.show-all { margin-top: 6px; }
.expand { border: none; background: transparent; padding: 0 4px; }
tr.tools-row > td { background: #12151c; padding: 6px 12px 10px; }
```

- [ ] **Step 6: Verificar**

Run: `pnpm -C app test` y `pnpm -C app build` → OK.

- [ ] **Step 7: Commit**

```bash
git add app/src
git commit -m "feat(ui): herramientas por sesión y sección de herramientas en el dashboard"
```

---

### Task 9: Verificación en la app y documentación

**Files:**
- Modify: `docs/next-steps.md`

- [ ] **Step 1: Suite completa**

Run: `cargo test --workspace`, clippy, fmt, `pnpm -C app test`, `pnpm -C app build` → todo limpio.

- [ ] **Step 2: Verificación manual (con el usuario)**

Run en segundo plano: `pnpm -C app tauri dev`. Pide al usuario:
1. Al arrancar, el dashboard muestra la sección "Herramientas" con datos del histórico (el relleno corre solo; la consola de `tauri dev` puede decir "herramientas: rellenadas N sesiones").
2. Abrir un proyecto: las sesiones de Claude Code tienen ▸; al desplegar se ve su tabla; las de Shell no tienen ▸.
3. Abrir Claude Code, pedirle algo que use herramientas (p. ej. "lista los archivos de este proyecto"): a los pocos segundos la sesión y el dashboard muestran las llamadas nuevas sin recargar.
4. Filtro por proyecto y rango 7/30/90 cambian la tabla; ordenar por Errores y por Tiempo total funciona; "Ver todas" aparece si hay más de 15.
5. Consola de DevTools sin errores ni violaciones de CSP.

- [ ] **Step 3: `docs/next-steps.md`**

- Estado: plan 4 (llamadas a herramientas) completado, con el hash final.
- Sección 2: siguiente plan recomendado **Actividad de git por proyecto** (mover desde la sección 3).
- Pruebas manuales: añadir los puntos 1–4 del Step 2.
- Mejoras menores: "Un `tool_result` cuyo `tool_use` está en otro transcript (sesión continuada) se ignora".

- [ ] **Step 4: Commit**

```bash
git add docs/next-steps.md
git commit -m "docs: next-steps tras el plan 4"
```
