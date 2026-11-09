# Orchestator Plan 2 — Telemetría de agentes, bus de eventos y robustez

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Que cada sesión de Claude Code lanzada desde Orchestator muestre en vivo sus tokens y su costo estimado (por sesión, día y semana), con un bus de eventos en el núcleo, "Continuar conversación", y cuatro arreglos de robustez: árbol de procesos en Windows, una sola instancia, versión de la BD y rutas.

**Architecture:** El núcleo gana:
- `AgentUsage`/`UsageTotals`;
- los puertos `TelemetrySource`, `PricingTable` y `UsageRepo`;
- un `EventBus` síncrono;
- un `TelemetryService` que sondea las fuentes.

Cada `AgentAdapter` puede aportar su fuente con `telemetry()`. El crate nuevo `orchestator-agent-claude-code` lanza `claude --session-id <id>` y lee de forma incremental su transcript JSONL y los de sus subagentes. SQLite guarda `agent_usage`, deduplicado por `message_id`. La app sondea cada 3 s y reenvía `UsageRecorded` a la UI como evento de Tauri.

**Tech Stack:** el de plan 1, más `toml` 1, `dirs` 7, `windows-sys` 0.61 (solo Windows) y `tauri-plugin-single-instance` 2.5.

**Spec:** `docs/superpowers/specs/2026-11-08-orchestator-plan2-telemetry-design.md` (sobre `docs/superpowers/specs/2026-11-08-orchestator-mvp-design.md`)

## Global Constraints

- `orchestator-core` sigue sin IO ni Tauri. Sus dependencias siguen siendo `chrono`, `serde`, `thiserror` y `uuid`.
- **Orden de locks en `SessionService`:** `persist` → `live` → `tracker`, nunca al revés.
  - Lo único que se llama con `live` tomado es `TelemetryService::register`, que nunca toma `live`.
  - `EventBus::publish` se llama siempre sin ningún lock de servicio.
  - En `TelemetryService` el orden es mapa de fuentes → fuente individual. Ninguno de los dos se tiene tomado durante el guardado ni la publicación.
- **Comandos de Claude:**
  - Nueva conversación: `claude --session-id <id>`.
  - Continuar: `claude --resume <anterior> --fork-session --session-id <id>`. Verificado el 2026-11-08: el fork copia el historial con los mismos `message.id`.
- **Codificación de la carpeta:** todo carácter que no sea `[A-Za-z0-9]` pasa a `-`.
- **Lectura del transcript:**
  - Raíz: `~/.claude/projects/<carpeta codificada>/<sessionId>.jsonl` más `<sessionId>/subagents/*.jsonl`.
  - Se cuenta solo la **primera** línea de cada `message.id`, porque todas las líneas de un mismo mensaje traen el mismo `usage`.
- **Deduplicación:** global en la BD (`agent_usage.message_id` es la clave primaria). Lo publicado cuenta solo lo realmente insertado.
- **Precios:**
  - Están en USD por millón de tokens, en `app_data_dir/pricing.toml`, que se crea con valores por defecto.
  - El costo se calcula al guardar.
  - Un modelo sin precio se guarda con `priced = false` y costo 0.
- **Tiempos y nombres:**
  - Sondeo de telemetría cada 3 s; flush de sesiones cada 30 s, sin cambios.
  - Evento Tauri: `usage://recorded` con payload `{ sessionId, projectId }`.
- **Calidad y commits:**
  - Textos de UI en español.
  - Al final de cada task: `cargo clippy --workspace --all-targets -- -D warnings` limpio y `cargo fmt --all --check` limpio.
  - Mensajes de commit convencionales, terminados en una línea `Co-Authored-By:` con el modelo que hizo el commit.
- **Desviaciones del spec:**
  - `TelemetryCtx` no lleva `started_at`, porque ningún adaptador lo necesita.
  - El conteo de llamadas a herramientas queda diferido, como ya recoge el spec.

## File Structure

```
crates/core/src/
  domain/usage.rs            AgentUsage, UsageTotals            (nuevo)
  domain/session.rs          + resumed_from
  ports/agent.rs             LaunchCtx, TelemetryCtx, TelemetrySource, AgentAdapter, AgentInfo
  ports/pricing.rs           PricingTable                       (nuevo)
  ports/repos.rs             + UsageRepo
  events.rs                  DomainEvent, EventBus              (nuevo)
  services/telemetry_service.rs                                 (nuevo)
  services/session_service.rs  integración telemetría/eventos/resume
  services/project_service.rs  same_path
  registry.rs                AgentInfo.supports_resume
  testing.rs                 StaticAgent ampliado, EventLog, FakeTelemetry, FakePricing, InMemoryUsageRepo, usage()
crates/adapter-sqlite/
  migrations/003_usage.sql   (nuevo)
  src/db.rs                  MIGRATIONS + guardia de versión
  src/sessions.rs            resumed_from
  src/usage.rs               SqliteUsageRepo                    (nuevo)
  tests/usage.rs             (nuevo)
crates/agent-generic/src/lib.rs  firma command(.., &LaunchCtx)
crates/agent-claude-code/        (crate nuevo)
  src/lib.rs, src/pricing.rs, src/transcript.rs, src/agent.rs
crates/adapter-pty/
  src/job.rs                 Job Object (Windows)               (nuevo)
  src/lib.rs                 asigna el hijo al Job; kill() termina el Job
  tests/job.rs               (nuevo)
app/src-tauri/src/
  state.rs                   composición: EventBus, pricing, usage repo, telemetría, ClaudeCodeAgent
  usage_events.rs            DomainEvent → evento Tauri         (nuevo)
  commands.rs                resume_from, session_usage, project_usage, SessionRow
  lib.rs                     single-instance, hilo de sondeo, reenvío de eventos
app/src/
  types.ts, api.ts, format.ts(+test)
  components/UsageLine.tsx   (nuevo)
  components/TerminalPane.tsx, TerminalTabs.tsx, MetricsPanel.tsx, App.tsx, styles.css
README.md
```

---

### Task 1: Dominio de uso y `Session.resumed_from`

**Files:**
- Create: `crates/core/src/domain/usage.rs`
- Modify: `crates/core/src/domain/mod.rs`, `crates/core/src/domain/session.rs`, `crates/adapter-sqlite/src/sessions.rs` (solo para que compile)

**Interfaces:**
- Produces:
  - `AgentUsage { session_id: SessionId, message_id: String, model: String, input: i64, output: i64, cache_read: i64, cache_write_5m: i64, cache_write_1h: i64, sidechain: bool, cost_usd: f64, priced: bool, ts: DateTime<Utc> }`.
  - `UsageTotals { input, output, cache_read, cache_write_5m, cache_write_1h: i64, cost_usd: f64, messages: i64, unpriced_messages: i64 }`, con `add(&AgentUsage)` y `from_usages(&[AgentUsage])`. Implementa `Copy + Default + PartialEq`.
  - `Session.resumed_from: Option<SessionId>`, serializado como `resumedFrom`. `Session::start` lo deja en `None`.

- [ ] **Step 1: Tests (fallan)**

`crates/core/src/domain/usage.rs`, por ahora solo con los tests:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn u(id: &str, input: i64, priced: bool, cost: f64) -> AgentUsage {
        AgentUsage {
            session_id: SessionId::new(),
            message_id: id.into(),
            model: "m".into(),
            input,
            output: 2,
            cache_read: 3,
            cache_write_5m: 4,
            cache_write_1h: 5,
            sidechain: false,
            cost_usd: cost,
            priced,
            ts: DateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn totals_sum_every_field_and_count_unpriced() {
        let t = UsageTotals::from_usages(&[u("a", 10, true, 1.5), u("b", 1, false, 0.0)]);
        assert_eq!(
            t,
            UsageTotals {
                input: 11,
                output: 4,
                cache_read: 6,
                cache_write_5m: 8,
                cache_write_1h: 10,
                cost_usd: 1.5,
                messages: 2,
                unpriced_messages: 1,
            }
        );
    }

    #[test]
    fn empty_totals_are_zero() {
        assert_eq!(UsageTotals::from_usages(&[]), UsageTotals::default());
    }

    #[test]
    fn serializes_camel_case() {
        let v = serde_json::to_value(UsageTotals::default()).unwrap();
        assert!(v.get("cacheWrite5m").is_some());
        assert!(v.get("unpricedMessages").is_some());
        let v = serde_json::to_value(u("a", 1, true, 0.0)).unwrap();
        assert!(v.get("messageId").is_some());
    }
}
```

Añadir al final del `mod tests` de `crates/core/src/domain/session.rs`:
```rust
    #[test]
    fn start_has_no_resumed_from_and_serializes_it() {
        let s = Session::start(ProjectId::new(), "x".into(), Utc::now());
        assert_eq!(s.resumed_from, None);
        let v = serde_json::to_value(&s).unwrap();
        assert!(v.get("resumedFrom").unwrap().is_null());
    }
```

En `crates/core/src/domain/mod.rs`, añadir `mod usage;` y `pub use usage::*;`.

Ejecutar `cargo test -p orchestator-core`. Debe fallar con un error de compilación porque `AgentUsage` y `resumed_from` todavía no existen.

- [ ] **Step 2: Implementación**

Encima de los tests de `usage.rs`:
```rust
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::SessionId;

/// Uso de un mensaje del agente. `cost_usd`/`priced` los fija el núcleo al guardar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsage {
    pub session_id: SessionId,
    pub message_id: String,
    pub model: String,
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write_5m: i64,
    pub cache_write_1h: i64,
    pub sidechain: bool,
    pub cost_usd: f64,
    pub priced: bool,
    pub ts: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotals {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write_5m: i64,
    pub cache_write_1h: i64,
    pub cost_usd: f64,
    pub messages: i64,
    pub unpriced_messages: i64,
}

impl UsageTotals {
    pub fn add(&mut self, u: &AgentUsage) {
        self.input += u.input;
        self.output += u.output;
        self.cache_read += u.cache_read;
        self.cache_write_5m += u.cache_write_5m;
        self.cache_write_1h += u.cache_write_1h;
        self.cost_usd += u.cost_usd;
        self.messages += 1;
        if !u.priced {
            self.unpriced_messages += 1;
        }
    }

    pub fn from_usages(usages: &[AgentUsage]) -> Self {
        let mut totals = Self::default();
        for u in usages {
            totals.add(u);
        }
        totals
    }
}
```

En `session.rs`:
- añadir el campo `#[serde(default)] pub resumed_from: Option<SessionId>,` tras `exit_code`;
- en `Session::start`, añadir `resumed_from: None,`.

En `crates/adapter-sqlite/src/sessions.rs`, dentro de `row_to_session`, añadir `resumed_from: None,` tras `exit_code: r.get(7)?,`, con el comentario `// columna real en la migración 003 (Task 5)`.

- [ ] **Step 3: Verificar**

`cargo test --workspace` pasa. Clippy y fmt quedan limpios.

- [ ] **Step 4: Commit**
```bash
git add crates/core crates/adapter-sqlite
git commit -m "feat(core): AgentUsage, UsageTotals and Session.resumed_from"
```

---

### Task 2: Puertos de telemetría, precios y uso, y nueva firma de `AgentAdapter`

**Files:**
- Create: `crates/core/src/ports/pricing.rs`
- Modify:
  - core: `ports/agent.rs`, `ports/mod.rs`, `ports/repos.rs`, `registry.rs`, `testing.rs`, `services/session_service.rs`;
  - otros crates: `crates/agent-generic/src/lib.rs`.

**Interfaces:**
- Consumes: `AgentUsage`, `UsageTotals` (Task 1).
- Produces:
  - `LaunchCtx { session_id: SessionId, resume_from: Option<SessionId> }`, que es `Copy`.
  - `TelemetryCtx { session_id: SessionId, project_path: PathBuf }`.
  - `trait TelemetrySource: Send { fn poll(&mut self) -> CoreResult<Vec<AgentUsage>>; }`.
  - `trait AgentAdapter` con `command(&self, &Project, &LaunchCtx)`, `supports_resume() -> bool` (por defecto `false`) y `telemetry(&self, &TelemetryCtx) -> Option<Box<dyn TelemetrySource>>` (por defecto `None`).
  - `AgentInfo { id, name, supports_resume }`.
  - `trait PricingTable: Send + Sync { fn price(&self, &AgentUsage) -> Option<f64>; }`.
  - `trait UsageRepo: Send + Sync { record(&[AgentUsage]) -> CoreResult<Vec<AgentUsage>>; session_totals(&SessionId) -> CoreResult<UsageTotals>; project_totals(&ProjectId, DateTime<Utc>) -> CoreResult<UsageTotals>; }`.
  - `StaticAgent::new(id, program).resumable()`. `StaticAgent::command` devuelve `args = ["--session", <id>]`, más `["--resume", <prev>]` si hay `resume_from`.
  - `SessionService::start` crea la sesión **antes** de pedir el comando y le pasa `LaunchCtx { session_id: session.id, resume_from: None }`. Su firma pública todavía no cambia.

- [ ] **Step 1: Tests (fallan)**

Añadir al `mod tests` de `crates/core/src/registry.rs`:
```rust
    #[test]
    fn list_reports_resume_support() {
        let mut r = AgentRegistry::new();
        r.register(Arc::new(StaticAgent::new("a", "a"))).unwrap();
        r.register(Arc::new(StaticAgent::new("b", "b").resumable())).unwrap();
        let flags: Vec<bool> = r.list().into_iter().map(|a| a.supports_resume).collect();
        assert_eq!(flags, vec![false, true]);
    }
```

Añadir al `mod tests` de `crates/core/src/services/session_service.rs`:
```rust
    #[test]
    fn spec_receives_the_session_id() {
        let f = fx();
        let s = start(&f);
        assert_eq!(
            f.pty.last().spec.args,
            vec!["--session".to_string(), s.id.to_string()]
        );
    }
```

En `crates/agent-generic/src/lib.rs`, dentro de `mod tests`:
- añadir el helper
  ```rust
      fn ctx() -> LaunchCtx {
          LaunchCtx { session_id: SessionId::new(), resume_from: None }
      }
  ```
  con `use orchestator_core::domain::SessionId;` en los imports del módulo de test;
- cambiar cada `.command(&project_at(...))` por `.command(&project_at(...), &ctx())`.

Ejecutar `cargo test --workspace`. Debe fallar con errores de compilación.

- [ ] **Step 2: Puertos**

Reemplazar `crates/core/src/ports/agent.rs` por:
```rust
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::CoreResult;
use crate::domain::{AgentUsage, Project, SessionId};
use crate::ports::CommandSpec;

/// Datos de la sesión que se va a lanzar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchCtx {
    pub session_id: SessionId,
    /// Sesión cuya conversación se continúa (solo si `supports_resume`).
    pub resume_from: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryCtx {
    pub session_id: SessionId,
    pub project_path: PathBuf,
}

/// Fuente de uso (tokens) de una sesión. Sin hilos propios: el núcleo la sondea.
pub trait TelemetrySource: Send {
    /// Devuelve solo lo nuevo desde la llamada anterior, sin precio
    /// (`cost_usd = 0.0`, `priced = false`).
    fn poll(&mut self) -> CoreResult<Vec<AgentUsage>>;
}

/// Punto de extensión: cada agente (Claude Code, shell, Codex…) es un adaptador.
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    /// Construye el comando a lanzar para `project`. Debe fallar con
    /// `CoreError::Agent` si el ejecutable no existe.
    fn command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec>;
    /// Si el agente puede continuar una conversación anterior (`ctx.resume_from`).
    fn supports_resume(&self) -> bool {
        false
    }
    /// Fuente de telemetría de la sesión, si el agente la ofrece.
    fn telemetry(&self, _ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub supports_resume: bool,
}
```

`crates/core/src/ports/pricing.rs`:
```rust
use crate::domain::AgentUsage;

/// Tabla de precios: costo en USD de un mensaje, o `None` si el modelo no tiene precio.
pub trait PricingTable: Send + Sync {
    fn price(&self, usage: &AgentUsage) -> Option<f64>;
}
```

En `ports/mod.rs`, añadir `mod pricing;` y `pub use pricing::*;`.

En `ports/repos.rs`:
- ampliar el `use crate::domain::{...}` con `AgentUsage` y `UsageTotals`;
- añadir al final:
```rust
pub trait UsageRepo: Send + Sync {
    /// Inserta ignorando los `message_id` ya existentes. Devuelve los insertados de verdad.
    fn record(&self, usages: &[AgentUsage]) -> CoreResult<Vec<AgentUsage>>;
    fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals>;
    /// Suma del uso de las sesiones del proyecto con `started_at >= since`.
    fn project_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<UsageTotals>;
}
```

En `registry.rs`, `list()` construye `AgentInfo { id: ..., name: ..., supports_resume: a.supports_resume() }`.

- [ ] **Step 3: Adaptadores y servicio**

En `testing.rs`, reemplazar `StaticAgent` y su impl por:
```rust
/// Agente que devuelve siempre `program` sin tocar el sistema de archivos.
/// Sus argumentos reflejan el `LaunchCtx`: `--session <id> [--resume <prev>]`.
pub struct StaticAgent {
    pub id: String,
    pub program: String,
    resumable: bool,
}

impl StaticAgent {
    pub fn new(id: &str, program: &str) -> Self {
        Self {
            id: id.into(),
            program: program.into(),
            resumable: false,
        }
    }

    pub fn resumable(mut self) -> Self {
        self.resumable = true;
        self
    }
}

impl AgentAdapter for StaticAgent {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.id
    }
    fn command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
        let mut args = vec!["--session".to_string(), ctx.session_id.to_string()];
        if let Some(prev) = ctx.resume_from {
            args.extend(["--resume".to_string(), prev.to_string()]);
        }
        Ok(CommandSpec {
            program: self.program.clone(),
            args,
            cwd: project.path.clone(),
            env: vec![],
        })
    }
    fn supports_resume(&self) -> bool {
        self.resumable
    }
}
```
Añadir `LaunchCtx` al `use crate::ports::{...}` de `testing.rs`.

En `session_service.rs`, `start`:
- eliminar la línea `let spec = agent.command(&project)?;`;
- tras `let session = Session::start(...)`, añadir:
```rust
        let spec = agent.command(
            &project,
            &LaunchCtx {
                session_id: session.id,
                resume_from: None,
            },
        )?;
```
- añadir `LaunchCtx` al `use crate::ports::{...}`.

En `crates/agent-generic/src/lib.rs`:
- cambiar la firma a `fn command(&self, project: &Project, _ctx: &LaunchCtx) -> CoreResult<CommandSpec>`;
- importar `LaunchCtx` desde `orchestator_core::ports`.

- [ ] **Step 4: Verificar**

`cargo test --workspace` pasa, incluidos los dos tests nuevos. Clippy y fmt quedan limpios.

- [ ] **Step 5: Commit**
```bash
git add crates
git commit -m "feat(core): telemetry/pricing/usage ports and LaunchCtx for agents"
```

---

### Task 3: `EventBus`

**Files:**
- Create: `crates/core/src/events.rs`
- Modify: `crates/core/src/lib.rs`, `crates/core/src/testing.rs`

**Interfaces:**
- Produces:
  - `enum DomainEvent { SessionStarted(Session), SessionEnded(Session), UsageRecorded { session_id: SessionId, project_id: ProjectId, added: UsageTotals } }`, con `Debug + Clone + PartialEq`.
  - `EventBus::new()`, `subscribe(impl Fn(&DomainEvent) + Send + Sync + 'static)` y `publish(&DomainEvent)`.
  - `testing::EventLog` (`Clone + Default`), con `attach(&EventBus)` y `events() -> Vec<DomainEvent>`.

- [ ] **Step 1: Tests (fallan)**

`crates/core/src/events.rs`, por ahora solo con los tests:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn ended() -> DomainEvent {
        DomainEvent::SessionEnded(Session::start(ProjectId::new(), "a".into(), chrono::Utc::now()))
    }

    #[test]
    fn delivers_to_every_subscriber_in_order() {
        let bus = EventBus::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        for tag in ["a", "b"] {
            let seen = seen.clone();
            bus.subscribe(move |_| seen.lock().unwrap().push(tag));
        }
        bus.publish(&ended());
        bus.publish(&ended());
        assert_eq!(*seen.lock().unwrap(), vec!["a", "b", "a", "b"]);
    }

    #[test]
    fn publish_without_subscribers_is_a_no_op() {
        EventBus::new().publish(&ended());
    }
}
```
Añadir `pub mod events;` en `lib.rs`. Ejecutar `cargo test -p orchestator-core events`: debe fallar al compilar.

- [ ] **Step 2: Implementación**

Encima de los tests:
```rust
//! Bus de eventos de dominio: el punto de extensión para observar lo que pasa
//! en el núcleo (UI en vivo, plugins, futura orquestación).
use std::sync::RwLock;

use crate::domain::{ProjectId, Session, SessionId, UsageTotals};

#[derive(Debug, Clone, PartialEq)]
pub enum DomainEvent {
    SessionStarted(Session),
    SessionEnded(Session),
    UsageRecorded {
        session_id: SessionId,
        project_id: ProjectId,
        added: UsageTotals,
    },
}

type Subscriber = Box<dyn Fn(&DomainEvent) + Send + Sync>;

/// Bus síncrono en proceso. Contrato:
/// - los suscriptores no deben bloquear ni llamar a `subscribe`;
/// - quien publica no debe tener tomado ningún lock de un servicio.
#[derive(Default)]
pub struct EventBus {
    subscribers: RwLock<Vec<Subscriber>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, subscriber: impl Fn(&DomainEvent) + Send + Sync + 'static) {
        self.subscribers.write().unwrap().push(Box::new(subscriber));
    }

    pub fn publish(&self, event: &DomainEvent) {
        for subscriber in self.subscribers.read().unwrap().iter() {
            subscriber(event);
        }
    }
}
```

Añadir al final de `testing.rs`:
```rust
use crate::events::{DomainEvent, EventBus};

/// Registra todos los eventos publicados en un bus.
#[derive(Clone, Default)]
pub struct EventLog(Arc<Mutex<Vec<DomainEvent>>>);

impl EventLog {
    pub fn attach(&self, bus: &EventBus) {
        let log = self.0.clone();
        bus.subscribe(move |e| log.lock().unwrap().push(e.clone()));
    }
    pub fn events(&self) -> Vec<DomainEvent> {
        self.0.lock().unwrap().clone()
    }
}
```

- [ ] **Step 3: Verificar**

`cargo test -p orchestator-core` pasa. Clippy y fmt quedan limpios.

- [ ] **Step 4: Commit**
```bash
git add crates/core
git commit -m "feat(core): in-process EventBus with domain events"
```

---

### Task 4: `TelemetryService` y sus fakes

**Files:**
- Create: `crates/core/src/services/telemetry_service.rs`
- Modify: `crates/core/src/services/mod.rs`, `crates/core/src/testing.rs`

**Interfaces:**
- Consumes: `TelemetrySource`, `PricingTable`, `UsageRepo`, `EventBus`, `DomainEvent`, `UsageTotals`.
- Produces:
  - `TelemetryService::new(Arc<dyn UsageRepo>, Arc<dyn PricingTable>, Arc<EventBus>) -> Self`.
  - Métodos:
    - `register(SessionId, ProjectId, Box<dyn TelemetrySource>)`;
    - `poll_all() -> CoreResult<()>`, que sigue con las demás fuentes si una falla y devuelve el primer error;
    - `finish(&SessionId) -> CoreResult<()>`, que hace una última lectura y después quita la fuente; si no estaba registrada, no hace nada;
    - `active_count() -> usize`;
    - `session_totals(&SessionId)` y `project_totals(&ProjectId, DateTime<Utc>)`.
  - Fakes:
    - `testing::usage(SessionId, &str, i64, i64) -> AgentUsage`, con modelo `"fake-model"` y `ts` en epoch.
    - `FakePricing { per_token: f64 }`: devuelve `None` para el modelo `"unpriced"`.
    - `InMemoryUsageRepo`, con `link(SessionId, ProjectId)` y `rows()`.
    - `FakeTelemetry` (`Clone + Default`), con `push(Vec<AgentUsage>)`, `polls()` y `source()`.
  - `StaticAgent::with_telemetry(FakeTelemetry)`: con eso, su `telemetry()` devuelve `Some(fake.source())`.

- [ ] **Step 1: Fakes**

Añadir al final de `testing.rs`:
```rust
use std::collections::VecDeque;
use std::sync::atomic::AtomicUsize;

use crate::domain::{AgentUsage, UsageTotals};
use crate::ports::{PricingTable, TelemetrySource, UsageRepo};

pub fn usage(session_id: SessionId, message_id: &str, input: i64, output: i64) -> AgentUsage {
    AgentUsage {
        session_id,
        message_id: message_id.into(),
        model: "fake-model".into(),
        input,
        output,
        cache_read: 0,
        cache_write_5m: 0,
        cache_write_1h: 0,
        sidechain: false,
        cost_usd: 0.0,
        priced: false,
        ts: DateTime::UNIX_EPOCH,
    }
}

/// Precio = (input + output) × `per_token`; sin precio para el modelo "unpriced".
pub struct FakePricing {
    pub per_token: f64,
}

impl PricingTable for FakePricing {
    fn price(&self, u: &AgentUsage) -> Option<f64> {
        (u.model != "unpriced").then(|| (u.input + u.output) as f64 * self.per_token)
    }
}

/// Repo de uso en memoria. `project_totals` filtra por `ts >= since` (aproximación
/// del criterio real, que usa `started_at` de la sesión).
#[derive(Default)]
pub struct InMemoryUsageRepo {
    rows: Mutex<Vec<AgentUsage>>,
    projects: Mutex<HashMap<SessionId, ProjectId>>,
}

impl InMemoryUsageRepo {
    pub fn link(&self, session_id: SessionId, project_id: ProjectId) {
        self.projects.lock().unwrap().insert(session_id, project_id);
    }
    pub fn rows(&self) -> Vec<AgentUsage> {
        self.rows.lock().unwrap().clone()
    }
}

impl UsageRepo for InMemoryUsageRepo {
    fn record(&self, usages: &[AgentUsage]) -> CoreResult<Vec<AgentUsage>> {
        let mut rows = self.rows.lock().unwrap();
        let mut inserted = Vec::new();
        for u in usages {
            if !rows.iter().any(|r| r.message_id == u.message_id) {
                rows.push(u.clone());
                inserted.push(u.clone());
            }
        }
        Ok(inserted)
    }
    fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals> {
        let rows = self.rows.lock().unwrap();
        let mine: Vec<AgentUsage> = rows.iter().filter(|u| &u.session_id == session_id).cloned().collect();
        Ok(UsageTotals::from_usages(&mine))
    }
    fn project_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<UsageTotals> {
        let projects = self.projects.lock().unwrap();
        let rows = self.rows.lock().unwrap();
        let mine: Vec<AgentUsage> = rows
            .iter()
            .filter(|u| projects.get(&u.session_id) == Some(project_id) && u.ts >= since)
            .cloned()
            .collect();
        Ok(UsageTotals::from_usages(&mine))
    }
}

/// Fuente de telemetría controlada por el test: cada `poll` devuelve el siguiente lote.
#[derive(Clone, Default)]
pub struct FakeTelemetry {
    queue: Arc<Mutex<VecDeque<Vec<AgentUsage>>>>,
    polls: Arc<AtomicUsize>,
}

impl FakeTelemetry {
    pub fn push(&self, batch: Vec<AgentUsage>) {
        self.queue.lock().unwrap().push_back(batch);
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
    fn poll(&mut self) -> CoreResult<Vec<AgentUsage>> {
        self.0.polls.fetch_add(1, Ordering::SeqCst);
        Ok(self.0.queue.lock().unwrap().pop_front().unwrap_or_default())
    }
}
```

En `StaticAgent`:
- añadir el campo `telemetry: Option<FakeTelemetry>`, con `telemetry: None` en `new`;
- añadir el método
```rust
    pub fn with_telemetry(mut self, telemetry: FakeTelemetry) -> Self {
        self.telemetry = Some(telemetry);
        self
    }
```
- añadir a su `impl AgentAdapter`:
```rust
    fn telemetry(&self, _ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
        self.telemetry.as_ref().map(FakeTelemetry::source)
    }
```
Añadir `TelemetryCtx` a los imports de `crate::ports`.

- [ ] **Step 2: Tests (fallan)**

`crates/core/src/services/telemetry_service.rs`, por ahora solo con los tests:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;
    use chrono::DateTime;

    struct Fx {
        svc: TelemetryService,
        repo: Arc<InMemoryUsageRepo>,
        log: EventLog,
        tel: FakeTelemetry,
        sid: SessionId,
        pid: ProjectId,
    }

    fn fx() -> Fx {
        let repo = Arc::new(InMemoryUsageRepo::default());
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        let svc = TelemetryService::new(repo.clone(), Arc::new(FakePricing { per_token: 0.5 }), events);
        let tel = FakeTelemetry::default();
        let (sid, pid) = (SessionId::new(), ProjectId::new());
        repo.link(sid, pid);
        svc.register(sid, pid, tel.source());
        Fx { svc, repo, log, tel, sid, pid }
    }

    #[test]
    fn poll_all_prices_records_and_publishes() {
        let f = fx();
        f.tel.push(vec![usage(f.sid, "m1", 10, 2), usage(f.sid, "m2", 4, 4)]);
        f.svc.poll_all().unwrap();
        let rows = f.repo.rows();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|u| u.priced));
        assert_eq!(rows[0].cost_usd, 6.0);
        match f.log.events().as_slice() {
            [DomainEvent::UsageRecorded { session_id, project_id, added }] => {
                assert_eq!((*session_id, *project_id), (f.sid, f.pid));
                assert_eq!((added.input, added.output, added.messages), (14, 6, 2));
                assert_eq!(added.cost_usd, 10.0);
            }
            other => panic!("eventos inesperados: {other:?}"),
        }
    }

    #[test]
    fn duplicates_are_not_recorded_or_published_twice() {
        let f = fx();
        f.tel.push(vec![usage(f.sid, "m1", 1, 1)]);
        f.tel.push(vec![usage(f.sid, "m1", 1, 1)]);
        f.svc.poll_all().unwrap();
        f.svc.poll_all().unwrap();
        f.svc.poll_all().unwrap();
        assert_eq!(f.repo.rows().len(), 1);
        assert_eq!(f.log.events().len(), 1);
    }

    #[test]
    fn unpriced_model_is_flagged() {
        let f = fx();
        let mut u = usage(f.sid, "m1", 5, 5);
        u.model = "unpriced".into();
        f.tel.push(vec![u]);
        f.svc.poll_all().unwrap();
        let row = &f.repo.rows()[0];
        assert!(!row.priced);
        assert_eq!(row.cost_usd, 0.0);
        assert_eq!(f.svc.session_totals(&f.sid).unwrap().unpriced_messages, 1);
    }

    #[test]
    fn finish_polls_once_more_and_unregisters() {
        let f = fx();
        f.tel.push(vec![usage(f.sid, "m1", 1, 1)]);
        f.svc.finish(&f.sid).unwrap();
        assert_eq!(f.repo.rows().len(), 1);
        assert_eq!(f.svc.active_count(), 0);
        assert_eq!(f.tel.polls(), 1);
        f.svc.poll_all().unwrap();
        assert_eq!(f.tel.polls(), 1);
        f.svc.finish(&f.sid).unwrap();
    }

    struct FailingSource;

    impl TelemetrySource for FailingSource {
        fn poll(&mut self) -> CoreResult<Vec<AgentUsage>> {
            Err(CoreError::Agent("fuente rota".into()))
        }
    }

    #[test]
    fn a_failing_source_does_not_stop_the_others() {
        let f = fx();
        f.svc.register(SessionId::new(), f.pid, Box::new(FailingSource));
        f.tel.push(vec![usage(f.sid, "m1", 1, 1)]);
        assert!(f.svc.poll_all().is_err());
        assert_eq!(f.repo.rows().len(), 1);
    }

    #[test]
    fn project_totals_delegates_to_the_repo() {
        let f = fx();
        f.tel.push(vec![usage(f.sid, "m1", 2, 3)]);
        f.svc.poll_all().unwrap();
        let t = f.svc.project_totals(&f.pid, DateTime::UNIX_EPOCH).unwrap();
        assert_eq!((t.messages, t.input, t.output), (1, 2, 3));
    }
}
```
En `services/mod.rs`, añadir `mod telemetry_service;` y `pub use telemetry_service::*;`. Ejecutar `cargo test -p orchestator-core telemetry`: debe fallar al compilar.

- [ ] **Step 3: Implementación**

Encima de los tests:
```rust
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};

use crate::domain::{AgentUsage, ProjectId, SessionId, UsageTotals};
use crate::events::{DomainEvent, EventBus};
use crate::CoreResult;
use crate::ports::{PricingTable, TelemetrySource, UsageRepo};

struct Tracked {
    project_id: ProjectId,
    source: Box<dyn TelemetrySource>,
}

/// Sondea las fuentes de telemetría de las sesiones vivas, pone precio, guarda
/// (deduplicando por `message_id`) y publica `UsageRecorded` con lo realmente nuevo.
/// Locks: mapa → fuente; ninguno se tiene tomado al guardar ni al publicar.
pub struct TelemetryService {
    usage: Arc<dyn UsageRepo>,
    pricing: Arc<dyn PricingTable>,
    events: Arc<EventBus>,
    sources: Mutex<HashMap<SessionId, Arc<Mutex<Tracked>>>>,
}

impl TelemetryService {
    pub fn new(usage: Arc<dyn UsageRepo>, pricing: Arc<dyn PricingTable>, events: Arc<EventBus>) -> Self {
        Self {
            usage,
            pricing,
            events,
            sources: Mutex::new(HashMap::new()),
        }
    }

    pub fn register(&self, session_id: SessionId, project_id: ProjectId, source: Box<dyn TelemetrySource>) {
        self.sources
            .lock()
            .unwrap()
            .insert(session_id, Arc::new(Mutex::new(Tracked { project_id, source })));
    }

    pub fn active_count(&self) -> usize {
        self.sources.lock().unwrap().len()
    }

    /// Sondea todas las fuentes. Un fallo no impide sondear las demás; se devuelve el primero.
    pub fn poll_all(&self) -> CoreResult<()> {
        let tracked: Vec<(SessionId, Arc<Mutex<Tracked>>)> = self
            .sources
            .lock()
            .unwrap()
            .iter()
            .map(|(id, t)| (*id, t.clone()))
            .collect();
        let mut first_err = None;
        for (session_id, tracked) in tracked {
            let (project_id, batch) = {
                let mut t = tracked.lock().unwrap();
                (t.project_id, t.source.poll())
            };
            if let Err(err) = batch.and_then(|b| self.ingest(session_id, project_id, b)) {
                first_err.get_or_insert(err);
            }
        }
        first_err.map_or(Ok(()), Err)
    }

    /// Última lectura de la fuente y baja del registro. Sin fuente registrada no hace nada.
    pub fn finish(&self, session_id: &SessionId) -> CoreResult<()> {
        let Some(tracked) = self.sources.lock().unwrap().remove(session_id) else {
            return Ok(());
        };
        let (project_id, batch) = {
            let mut t = tracked.lock().unwrap();
            (t.project_id, t.source.poll())
        };
        self.ingest(*session_id, project_id, batch?)
    }

    pub fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals> {
        self.usage.session_totals(session_id)
    }

    pub fn project_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<UsageTotals> {
        self.usage.project_totals(project_id, since)
    }

    fn ingest(&self, session_id: SessionId, project_id: ProjectId, batch: Vec<AgentUsage>) -> CoreResult<()> {
        if batch.is_empty() {
            return Ok(());
        }
        let priced: Vec<AgentUsage> = batch
            .into_iter()
            .map(|mut u| {
                match self.pricing.price(&u) {
                    Some(cost) => {
                        u.cost_usd = cost;
                        u.priced = true;
                    }
                    None => {
                        u.cost_usd = 0.0;
                        u.priced = false;
                    }
                }
                u
            })
            .collect();
        let inserted = self.usage.record(&priced)?;
        if !inserted.is_empty() {
            self.events.publish(&DomainEvent::UsageRecorded {
                session_id,
                project_id,
                added: UsageTotals::from_usages(&inserted),
            });
        }
        Ok(())
    }
}
```
El código principal no usa `CoreError`. Añade `use crate::CoreError;` al módulo de tests, porque lo usa `FailingSource`.

- [ ] **Step 4: Verificar**

`cargo test -p orchestator-core` pasa. Clippy y fmt quedan limpios.

- [ ] **Step 5: Commit**
```bash
git add crates/core
git commit -m "feat(core): TelemetryService polling sources, pricing, dedup and events"
```

---

### Task 5: SQLite — migración 003, `resumed_from`, `SqliteUsageRepo` y guardia de versión

**Files:**
- Create: `crates/adapter-sqlite/migrations/003_usage.sql`, `crates/adapter-sqlite/src/usage.rs`, `crates/adapter-sqlite/tests/usage.rs`
- Modify: `crates/adapter-sqlite/src/db.rs`, `src/sessions.rs`, `src/lib.rs`, `tests/sessions.rs`, `tests/projects.rs`

**Interfaces:**
- Consumes: `UsageRepo`, `AgentUsage`, `UsageTotals`, `Session.resumed_from`.
- Produces:
  - `SqliteUsageRepo::new(Arc<Db>)`, que implementa `UsageRepo`.
  - `migrate()` devuelve `CoreError::Storage` con un mensaje que contiene `"más nueva"` si `user_version` es mayor que `latest_version()`, y `"inválida"` si es menor que 0.
  - `sessions.resumed_from` se guarda y se lee.

- [ ] **Step 1: Migración**

`crates/adapter-sqlite/migrations/003_usage.sql`:
```sql
ALTER TABLE sessions ADD COLUMN resumed_from TEXT;

CREATE TABLE agent_usage (
    message_id     TEXT PRIMARY KEY,
    session_id     TEXT NOT NULL REFERENCES sessions(id),
    model          TEXT NOT NULL,
    input          INTEGER NOT NULL,
    output         INTEGER NOT NULL,
    cache_read     INTEGER NOT NULL,
    cache_write_5m INTEGER NOT NULL,
    cache_write_1h INTEGER NOT NULL,
    sidechain      INTEGER NOT NULL,
    cost_usd       REAL NOT NULL,
    priced         INTEGER NOT NULL,
    ts             INTEGER NOT NULL
);
CREATE INDEX idx_usage_session ON agent_usage(session_id);
```
Añadir `include_str!("../migrations/003_usage.sql"),` a `MIGRATIONS` en `db.rs`.

- [ ] **Step 2: Tests (fallan)**

`crates/adapter-sqlite/tests/usage.rs`:
```rust
use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{AgentUsage, NewProject, Project, Session, SessionId, UsageTotals};
use orchestator_core::ports::{ProjectRepo, SessionRepo, UsageRepo};
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo, SqliteUsageRepo};

fn t(secs: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap() + Duration::seconds(secs)
}

struct Fx {
    usage: SqliteUsageRepo,
    sessions: SqliteSessionRepo,
    project: Project,
}

fn fx() -> Fx {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let project = Project::create(
        NewProject {
            name: "Demo".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        t(0),
    )
    .unwrap();
    SqliteProjectRepo::new(db.clone()).insert(&project).unwrap();
    Fx {
        usage: SqliteUsageRepo::new(db.clone()),
        sessions: SqliteSessionRepo::new(db),
        project,
    }
}

fn session(f: &Fx, start: i64) -> Session {
    let s = Session::start(f.project.id, "claude-code".into(), t(start));
    f.sessions.insert(&s).unwrap();
    s
}

fn u(session_id: SessionId, id: &str, input: i64, cost: f64, priced: bool) -> AgentUsage {
    AgentUsage {
        session_id,
        message_id: id.into(),
        model: "claude-opus-5-5".into(),
        input,
        output: 10,
        cache_read: 100,
        cache_write_5m: 1,
        cache_write_1h: 2,
        sidechain: false,
        cost_usd: cost,
        priced,
        ts: t(1),
    }
}

#[test]
fn record_ignores_existing_message_ids_and_returns_inserted() {
    let f = fx();
    let s = session(&f, 0);
    let first = f.usage.record(&[u(s.id, "m1", 5, 1.0, true), u(s.id, "m2", 5, 1.0, true)]).unwrap();
    assert_eq!(first.len(), 2);
    let again = f.usage.record(&[u(s.id, "m2", 5, 1.0, true), u(s.id, "m3", 7, 0.5, true)]).unwrap();
    assert_eq!(again.iter().map(|x| x.message_id.as_str()).collect::<Vec<_>>(), vec!["m3"]);
}

#[test]
fn session_totals_sum_and_count_unpriced() {
    let f = fx();
    let s = session(&f, 0);
    f.usage.record(&[u(s.id, "m1", 5, 1.25, true), u(s.id, "m2", 3, 0.0, false)]).unwrap();
    assert_eq!(
        f.usage.session_totals(&s.id).unwrap(),
        UsageTotals {
            input: 8,
            output: 20,
            cache_read: 200,
            cache_write_5m: 2,
            cache_write_1h: 4,
            cost_usd: 1.25,
            messages: 2,
            unpriced_messages: 1,
        }
    );
    assert_eq!(f.usage.session_totals(&SessionId::new()).unwrap(), UsageTotals::default());
}

#[test]
fn project_totals_filter_by_session_start() {
    let f = fx();
    let old = session(&f, 0);
    let new = session(&f, 1000);
    f.usage.record(&[u(old.id, "a", 1, 1.0, true), u(new.id, "b", 2, 2.0, true)]).unwrap();
    assert_eq!(f.usage.project_totals(&f.project.id, t(0)).unwrap().messages, 2);
    let recent = f.usage.project_totals(&f.project.id, t(500)).unwrap();
    assert_eq!((recent.messages, recent.input, recent.cost_usd), (1, 2, 2.0));
}

#[test]
fn unknown_session_violates_foreign_key() {
    let f = fx();
    assert!(matches!(
        f.usage.record(&[u(SessionId::new(), "x", 1, 0.0, false)]),
        Err(CoreError::Storage(_))
    ));
}

#[test]
fn migrates_a_version_2_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v2.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../migrations/001_projects.sql")).unwrap();
        conn.execute_batch(include_str!("../migrations/002_sessions.sql")).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
    }
    let db = Db::open(&path).unwrap();
    assert_eq!(db.schema_version().unwrap(), orchestator_sqlite::latest_version());
}
```

Añadir a `tests/sessions.rs`:
```rust
#[test]
fn resumed_from_roundtrips() {
    let (repo, p) = setup();
    let first = session(&p, 0, 0, 0);
    repo.insert(&first).unwrap();
    let mut second = session(&p, 10, 0, 0);
    second.resumed_from = Some(first.id);
    repo.insert(&second).unwrap();
    let list = repo.list_by_project(&p.id, 10).unwrap();
    assert_eq!(list[0].resumed_from, Some(first.id));
    assert_eq!(list[1].resumed_from, None);
}
```

Añadir a `tests/projects.rs`:
```rust
#[test]
fn newer_schema_version_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    drop(Db::open(&path).unwrap());
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    let err = Db::open(&path).err().expect("debía rechazar la BD");
    assert!(
        matches!(&err, orchestator_core::CoreError::Storage(m) if m.contains("más nueva")),
        "{err}"
    );
}
```
Ejecutar `cargo test -p orchestator-sqlite`. Debe fallar al compilar porque `SqliteUsageRepo` no existe.

- [ ] **Step 3: Implementación**

En `db.rs`, dentro de `migrate()`, justo después de leer `current`:
```rust
    let latest = MIGRATIONS.len() as i64;
    if current < 0 {
        return Err(CoreError::Storage(format!(
            "versión de esquema inválida (v{current})"
        )));
    }
    if current > latest {
        return Err(CoreError::Storage(format!(
            "la base de datos fue creada por una versión más nueva de Orchestator (v{current} > v{latest})"
        )));
    }
```

En `sessions.rs`:
- `COLS` pasa a terminar en `..., exit_code, resumed_from`;
- el `INSERT` usa `?1..?9`, añadiendo `s.resumed_from.map(|id| id.to_string())`;
- en `row_to_session`, sustituir el `resumed_from: None` temporal por:
```rust
    let resumed: Option<String> = r.get(8)?;
    // ...
        resumed_from: resumed
            .map(|s| s.parse().map_err(|e| conv_err(8, e)))
            .transpose()?,
```

`crates/adapter-sqlite/src/usage.rs`:
```rust
use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::CoreResult;
use orchestator_core::domain::{AgentUsage, ProjectId, SessionId, UsageTotals};
use orchestator_core::ports::UsageRepo;
use rusqlite::{Row, params};

use crate::db::{Db, storage};
use crate::time::to_ms;

const SUMS: &str = "COALESCE(SUM(u.input), 0), COALESCE(SUM(u.output), 0), \
    COALESCE(SUM(u.cache_read), 0), COALESCE(SUM(u.cache_write_5m), 0), \
    COALESCE(SUM(u.cache_write_1h), 0), COALESCE(SUM(u.cost_usd), 0.0), \
    COUNT(u.message_id), COALESCE(SUM(CASE WHEN u.priced = 0 THEN 1 ELSE 0 END), 0)";

pub struct SqliteUsageRepo {
    db: Arc<Db>,
}

impl SqliteUsageRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_totals(r: &Row<'_>) -> rusqlite::Result<UsageTotals> {
    Ok(UsageTotals {
        input: r.get(0)?,
        output: r.get(1)?,
        cache_read: r.get(2)?,
        cache_write_5m: r.get(3)?,
        cache_write_1h: r.get(4)?,
        cost_usd: r.get(5)?,
        messages: r.get(6)?,
        unpriced_messages: r.get(7)?,
    })
}

impl UsageRepo for SqliteUsageRepo {
    fn record(&self, usages: &[AgentUsage]) -> CoreResult<Vec<AgentUsage>> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let mut inserted = Vec::new();
        for u in usages {
            let n = tx
                .execute(
                    "INSERT OR IGNORE INTO agent_usage (message_id, session_id, model, input, output, \
                     cache_read, cache_write_5m, cache_write_1h, sidechain, cost_usd, priced, ts) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        u.message_id,
                        u.session_id.to_string(),
                        u.model,
                        u.input,
                        u.output,
                        u.cache_read,
                        u.cache_write_5m,
                        u.cache_write_1h,
                        u.sidechain,
                        u.cost_usd,
                        u.priced,
                        to_ms(u.ts)
                    ],
                )
                .map_err(storage)?;
            if n == 1 {
                inserted.push(u.clone());
            }
        }
        tx.commit().map_err(storage)?;
        Ok(inserted)
    }

    fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {SUMS} FROM agent_usage u WHERE u.session_id = ?1"),
                [session_id.to_string()],
                row_to_totals,
            )
            .map_err(storage)
    }

    fn project_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<UsageTotals> {
        self.db
            .conn()
            .query_row(
                &format!(
                    "SELECT {SUMS} FROM agent_usage u JOIN sessions s ON s.id = u.session_id \
                     WHERE s.project_id = ?1 AND s.started_at >= ?2"
                ),
                params![project_id.to_string(), to_ms(since)],
                row_to_totals,
            )
            .map_err(storage)
    }
}
```

En `lib.rs`, añadir `mod usage;` y `pub use usage::SqliteUsageRepo;`.

- [ ] **Step 4: Verificar**

`cargo test -p orchestator-sqlite` pasa, y también `cargo test --workspace`. Clippy y fmt quedan limpios.

- [ ] **Step 5: Commit**
```bash
git add crates/adapter-sqlite
git commit -m "feat(sqlite): agent_usage table, resumed_from and schema version guard"
```

---

### Task 6: Crate `agent-claude-code` — precios (`TomlPricing`)

**Files:**
- Create: `crates/agent-claude-code/Cargo.toml`, `crates/agent-claude-code/src/lib.rs`, `crates/agent-claude-code/src/pricing.rs`
- Modify: `Cargo.toml` (raíz)

**Interfaces:**
- Consumes: `PricingTable`, `AgentUsage`.
- Produces:
  - `TomlPricing::parse(&str) -> CoreResult<TomlPricing>`, `TomlPricing::defaults()` y `TomlPricing::load_or_create(&Path) -> TomlPricing`, que nunca falla.
  - `ModelPrice { input, output, cache_write_5m, cache_write_1h, cache_read: f64 }`.
  - `DEFAULT_PRICING_TOML: &str`.
  - Búsqueda: primero el id exacto, después el prefijo más largo de las claves que terminan en `*`.

- [ ] **Step 1: Crate**

En el `Cargo.toml` raíz:
- en `[workspace.dependencies]`, añadir `orchestator-agent-claude-code = { path = "crates/agent-claude-code" }`, `toml = "1"` y `dirs = "7"`.

`crates/agent-claude-code/Cargo.toml`:
```toml
[package]
name = "orchestator-agent-claude-code"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
orchestator-core.workspace = true
which.workspace = true
serde.workspace = true
serde_json.workspace = true
toml.workspace = true
dirs.workspace = true
chrono.workspace = true

[dev-dependencies]
tempfile.workspace = true
```

`crates/agent-claude-code/src/lib.rs`:
```rust
//! Adaptador de Claude Code: lanzamiento con `--session-id`, lectura de sus
//! transcripts JSONL y tabla de precios editable.
mod pricing;

pub use pricing::{DEFAULT_PRICING_TOML, ModelPrice, TomlPricing};
```

- [ ] **Step 2: Tests (fallan)**

`crates/agent-claude-code/src/pricing.rs`, por ahora solo con los tests:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use orchestator_core::domain::SessionId;

    fn usage(model: &str, input: i64, output: i64, read: i64, w5m: i64, w1h: i64) -> AgentUsage {
        AgentUsage {
            session_id: SessionId::new(),
            message_id: "m".into(),
            model: model.into(),
            input,
            output,
            cache_read: read,
            cache_write_5m: w5m,
            cache_write_1h: w1h,
            sidechain: false,
            cost_usd: 0.0,
            priced: false,
            ts: Utc::now(),
        }
    }

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn defaults_price_opus_5_5_exactly() {
        let p = TomlPricing::defaults();
        let cost = p
            .price(&usage("claude-opus-5-5", 1_000_000, 1_000_000, 1_000_000, 1_000_000, 1_000_000))
            .unwrap();
        assert!(approx(cost, 4.0 + 20.0 + 0.20 + 5.0 + 8.0), "{cost}");
    }

    #[test]
    fn falls_back_to_the_longest_matching_prefix() {
        let p = TomlPricing::parse(
            r#"
            [models."claude-*"]
            input = 1.0
            output = 1.0
            cache_write_5m = 1.0
            cache_write_1h = 1.0
            cache_read = 1.0
            [models."claude-opus-*"]
            input = 5.0
            output = 25.0
            cache_write_5m = 6.25
            cache_write_1h = 10.0
            cache_read = 0.5
            "#,
        )
        .unwrap();
        let opus = p.price(&usage("claude-opus-4-8", 1_000_000, 0, 0, 0, 0)).unwrap();
        assert!(approx(opus, 5.0));
        let other = p.price(&usage("claude-sonnet-5", 1_000_000, 0, 0, 0, 0)).unwrap();
        assert!(approx(other, 1.0));
    }

    #[test]
    fn unknown_model_has_no_price() {
        assert_eq!(TomlPricing::defaults().price(&usage("gpt-x", 10, 10, 0, 0, 0)), None);
    }

    #[test]
    fn invalid_toml_is_an_error() {
        assert!(TomlPricing::parse("models = 3").is_err());
    }

    #[test]
    fn load_or_create_writes_defaults_and_reads_custom_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pricing.toml");
        let created = TomlPricing::load_or_create(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DEFAULT_PRICING_TOML);
        assert!(created.price(&usage("claude-opus-5-5", 1, 0, 0, 0, 0)).is_some());

        std::fs::write(
            &path,
            "[models.\"x\"]\ninput = 2.0\noutput = 0.0\ncache_write_5m = 0.0\ncache_write_1h = 0.0\ncache_read = 0.0\n",
        )
        .unwrap();
        let custom = TomlPricing::load_or_create(&path);
        assert!(approx(custom.price(&usage("x", 1_000_000, 0, 0, 0, 0)).unwrap(), 2.0));
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pricing.toml");
        std::fs::write(&path, "esto no es toml [").unwrap();
        let p = TomlPricing::load_or_create(&path);
        assert!(p.price(&usage("claude-opus-5-5", 1, 0, 0, 0, 0)).is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "esto no es toml [");
    }
}
```
Ejecutar `cargo test -p orchestator-agent-claude-code`. Debe fallar al compilar.

- [ ] **Step 3: Implementación**

Encima de los tests:
```rust
use std::collections::BTreeMap;
use std::path::Path;

use orchestator_core::domain::AgentUsage;
use orchestator_core::ports::PricingTable;
use orchestator_core::{CoreError, CoreResult};
use serde::Deserialize;

/// Precios por defecto (USD por millón de tokens). Fuente: tabla de precios de la
/// API, caché del 2026-10-06. Los de caché de claude-haiku-5-5 son estimados.
pub const DEFAULT_PRICING_TOML: &str = r#"# Precios de Orchestator en USD por millón de tokens (equivalente API estimado).
# Edítalo para ajustarlos: los cambios se aplican a los tokens nuevos.
# Claves: id exacto del modelo, o un prefijo terminado en "*" (gana el más largo).
# Fuente: tabla de precios de la API (caché 2026-10-06). Los valores de caché de
# claude-haiku-5-5 son una estimación (1.25x / 2x / 0.1x la entrada).

[models."claude-fable-5-1"]
input = 10.0
output = 50.0
cache_write_5m = 12.5
cache_write_1h = 20.0
cache_read = 0.25

[models."claude-opus-5-5"]
input = 4.0
output = 20.0
cache_write_5m = 5.0
cache_write_1h = 8.0
cache_read = 0.20

[models."claude-opus-*"]
input = 5.0
output = 25.0
cache_write_5m = 6.25
cache_write_1h = 10.0
cache_read = 0.50

[models."claude-sonnet-5-5"]
input = 2.0
output = 10.0
cache_write_5m = 2.5
cache_write_1h = 4.0
cache_read = 0.20

[models."claude-sonnet-*"]
input = 3.0
output = 15.0
cache_write_5m = 3.75
cache_write_1h = 6.0
cache_read = 0.30

[models."claude-haiku-5-5"]
input = 0.10
output = 0.50
cache_write_5m = 0.125
cache_write_1h = 0.20
cache_read = 0.01

[models."claude-haiku-*"]
input = 1.0
output = 5.0
cache_write_5m = 1.25
cache_write_1h = 2.0
cache_read = 0.10
"#;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct ModelPrice {
    pub input: f64,
    pub output: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
    pub cache_read: f64,
}

#[derive(Deserialize)]
struct PricingFile {
    models: BTreeMap<String, ModelPrice>,
}

pub struct TomlPricing {
    models: BTreeMap<String, ModelPrice>,
}

impl TomlPricing {
    pub fn parse(text: &str) -> CoreResult<Self> {
        let file: PricingFile = toml::from_str(text)
            .map_err(|e| CoreError::Validation(format!("pricing.toml inválido: {e}")))?;
        Ok(Self { models: file.models })
    }

    pub fn defaults() -> Self {
        Self::parse(DEFAULT_PRICING_TOML).expect("la tabla de precios por defecto es válida")
    }

    /// Lee `path`. Si no existe lo crea con los valores por defecto; si está corrupto
    /// lo deja intacto y usa los valores por defecto. Nunca falla.
    pub fn load_or_create(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).unwrap_or_else(|e| {
                eprintln!("{e}; se usan los precios por defecto");
                Self::defaults()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Err(e) = std::fs::write(path, DEFAULT_PRICING_TOML) {
                    eprintln!("no se pudo crear {}: {e}", path.display());
                }
                Self::defaults()
            }
            Err(e) => {
                eprintln!("no se pudo leer {}: {e}; se usan los precios por defecto", path.display());
                Self::defaults()
            }
        }
    }

    fn lookup(&self, model: &str) -> Option<&ModelPrice> {
        if let Some(price) = self.models.get(model) {
            return Some(price);
        }
        self.models
            .iter()
            .filter_map(|(key, price)| {
                let prefix = key.strip_suffix('*')?;
                model.starts_with(prefix).then_some((prefix.len(), price))
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, price)| price)
    }
}

impl PricingTable for TomlPricing {
    fn price(&self, u: &AgentUsage) -> Option<f64> {
        let p = self.lookup(&u.model)?;
        let micro = u.input as f64 * p.input
            + u.output as f64 * p.output
            + u.cache_read as f64 * p.cache_read
            + u.cache_write_5m as f64 * p.cache_write_5m
            + u.cache_write_1h as f64 * p.cache_write_1h;
        Some(micro / 1_000_000.0)
    }
}
```

- [ ] **Step 4: Verificar**

`cargo test -p orchestator-agent-claude-code` pasa los 6 tests. Clippy y fmt quedan limpios.

- [ ] **Step 5: Commit**
```bash
git add Cargo.toml Cargo.lock crates/agent-claude-code
git commit -m "feat(claude-code): editable TOML pricing table with prefix fallback"
```

---

### Task 7: `ClaudeTranscriptSource` (lectura incremental del JSONL)

**Files:**
- Create: `crates/agent-claude-code/src/transcript.rs`
- Modify: `crates/agent-claude-code/src/lib.rs`

**Interfaces:**
- Consumes: `TelemetrySource`, `AgentUsage`, `SessionId`.
- Produces:
  - `encode_project_dir(&Path) -> String`.
  - `ClaudeTranscriptSource::new(projects_root: &Path, project_path: &Path, session_id: SessionId)`, que implementa `TelemetrySource`.
  - Lee `<root>/<enc>/<id>.jsonl` y `<root>/<enc>/<id>/subagents/*.jsonl`, estos últimos con `sidechain = true`.
  - Procesa solo líneas completas, terminadas en `\n`.
  - Emite la primera aparición de cada `message.id` de las líneas `type == "assistant"` que tienen `message.usage`.

- [ ] **Step 1: Tests (fallan)**

`crates/agent-claude-code/src/transcript.rs`, por ahora solo con los tests:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn assistant(id: &str, model: &str, input: i64, output: i64, read: i64, w5m: i64, w1h: i64, block: &str) -> String {
        json!({
            "type": "assistant",
            "timestamp": "2026-11-08T16:12:47.254Z",
            "message": {
                "id": id,
                "model": model,
                "content": [{ "type": block }],
                "usage": {
                    "input_tokens": input,
                    "output_tokens": output,
                    "cache_read_input_tokens": read,
                    "cache_creation_input_tokens": w5m + w1h,
                    "cache_creation": {
                        "ephemeral_5m_input_tokens": w5m,
                        "ephemeral_1h_input_tokens": w1h
                    }
                }
            }
        })
        .to_string()
    }

    fn user_line() -> String {
        json!({ "type": "user", "message": { "role": "user", "content": "x" } }).to_string()
    }

    struct Fx {
        _root: tempfile::TempDir,
        dir: PathBuf,
        id: SessionId,
        source: ClaudeTranscriptSource,
    }

    fn fx() -> Fx {
        let root = tempfile::tempdir().unwrap();
        let project = PathBuf::from(r"E:\Orchestator");
        let id = SessionId::new();
        let dir = root.path().join(encode_project_dir(&project));
        std::fs::create_dir_all(&dir).unwrap();
        let source = ClaudeTranscriptSource::new(root.path(), &project, id);
        Fx { _root: root, dir, id, source }
    }

    fn append(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    fn main_file(f: &Fx) -> PathBuf {
        f.dir.join(format!("{}.jsonl", f.id))
    }

    #[test]
    fn encodes_every_non_alphanumeric_char() {
        assert_eq!(encode_project_dir(Path::new(r"E:\Orchestator")), "E--Orchestator");
        assert_eq!(
            encode_project_dir(Path::new(r"C:\Users\gabi_\Temp\tmp.x")),
            "C--Users-gabi--Temp-tmp-x"
        );
        assert_eq!(encode_project_dir(Path::new("/home/a.b/c")), "-home-a-b-c");
    }

    #[test]
    fn missing_transcript_yields_nothing() {
        let mut f = fx();
        assert!(f.source.poll().unwrap().is_empty());
    }

    #[test]
    fn counts_each_message_once_and_maps_fields() {
        let mut f = fx();
        let text = [
            assistant("m1", "claude-opus-5-5", 2, 180, 32848, 0, 15719, "thinking"),
            user_line(),
            assistant("m1", "claude-opus-5-5", 2, 180, 32848, 0, 15719, "tool_use"),
            assistant("m2", "claude-opus-5-5", 3, 50, 100, 7, 0, "text"),
        ]
        .join("\n")
            + "\n";
        append(&main_file(&f), &text);
        let got = f.source.poll().unwrap();
        assert_eq!(got.len(), 2);
        let m1 = &got[0];
        assert_eq!(
            (m1.message_id.as_str(), m1.input, m1.output, m1.cache_read, m1.cache_write_5m, m1.cache_write_1h),
            ("m1", 2, 180, 32848, 0, 15719)
        );
        assert_eq!(m1.session_id, f.id);
        assert!(!m1.sidechain && !m1.priced);
        assert_eq!(m1.ts.to_rfc3339(), "2026-11-08T16:12:47.254+00:00");
        assert_eq!(got[1].cache_write_5m, 7);
        assert!(f.source.poll().unwrap().is_empty());
    }

    #[test]
    fn partial_lines_wait_for_their_newline() {
        let mut f = fx();
        let line = assistant("m1", "claude-opus-5-5", 1, 1, 0, 0, 0, "text");
        let (head, tail) = line.split_at(20);
        append(&main_file(&f), head);
        assert!(f.source.poll().unwrap().is_empty());
        append(&main_file(&f), &format!("{tail}\n"));
        assert_eq!(f.source.poll().unwrap().len(), 1);
    }

    #[test]
    fn reads_subagent_transcripts_as_sidechain() {
        let mut f = fx();
        let sub = f.dir.join(f.id.to_string()).join("subagents").join("agent-a1.jsonl");
        append(&sub, &format!("{}\n", assistant("s1", "claude-haiku-5-5", 4, 4, 0, 0, 0, "text")));
        let got = f.source.poll().unwrap();
        assert_eq!(got.len(), 1);
        assert!(got[0].sidechain);
        assert_eq!(got[0].model, "claude-haiku-5-5");
    }

    #[test]
    fn invalid_lines_are_skipped() {
        let mut f = fx();
        let text = format!(
            "esto no es json\n{}\n",
            assistant("m1", "claude-opus-5-5", 1, 1, 0, 0, 0, "text")
        );
        append(&main_file(&f), &text);
        assert_eq!(f.source.poll().unwrap().len(), 1);
    }

    #[test]
    fn missing_cache_breakdown_counts_as_5m() {
        let line = json!({
            "type": "assistant",
            "timestamp": "2026-11-08T16:12:47Z",
            "message": { "id": "m1", "model": "x", "usage": {
                "input_tokens": 1, "output_tokens": 1,
                "cache_read_input_tokens": 0, "cache_creation_input_tokens": 9
            } }
        })
        .to_string();
        let u = parse_line(&line, SessionId::new(), false).unwrap().unwrap();
        assert_eq!((u.cache_write_5m, u.cache_write_1h), (9, 0));
    }
}
```
En `lib.rs`, añadir `mod transcript;` y `pub use transcript::{ClaudeTranscriptSource, encode_project_dir};`. Ejecutar `cargo test -p orchestator-agent-claude-code transcript`: debe fallar al compilar.

- [ ] **Step 2: Implementación**

Encima de los tests:
```rust
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use orchestator_core::CoreResult;
use orchestator_core::domain::{AgentUsage, SessionId};
use orchestator_core::ports::TelemetrySource;
use serde_json::Value;

/// Carpeta de proyecto tal como la nombra Claude Code bajo `~/.claude/projects`:
/// cada carácter que no sea `[A-Za-z0-9]` se sustituye por `-`.
pub fn encode_project_dir(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Lee de forma incremental el transcript de una sesión y los de sus subagentes.
pub struct ClaudeTranscriptSource {
    session_id: SessionId,
    dir: PathBuf,
    offsets: HashMap<PathBuf, u64>,
    emitted: HashSet<String>,
}

impl ClaudeTranscriptSource {
    pub fn new(projects_root: &Path, project_path: &Path, session_id: SessionId) -> Self {
        Self {
            session_id,
            dir: projects_root.join(encode_project_dir(project_path)),
            offsets: HashMap::new(),
            emitted: HashSet::new(),
        }
    }

    fn files(&self) -> Vec<(PathBuf, bool)> {
        let id = self.session_id.to_string();
        let mut files = vec![(self.dir.join(format!("{id}.jsonl")), false)];
        if let Ok(entries) = std::fs::read_dir(self.dir.join(&id).join("subagents")) {
            let mut subs: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
                .collect();
            subs.sort();
            files.extend(subs.into_iter().map(|p| (p, true)));
        }
        files
    }

    /// Líneas completas nuevas desde el último desplazamiento guardado.
    fn read_new_lines(&mut self, path: &Path) -> io::Result<Vec<String>> {
        let mut file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut offset = self.offsets.get(path).copied().unwrap_or(0);
        if file.metadata()?.len() < offset {
            offset = 0; // el archivo se reescribió: releer (los ya emitidos se descartan)
        }
        file.seek(SeekFrom::Start(offset))?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;
        let complete = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        self.offsets.insert(path.to_path_buf(), offset + complete as u64);
        Ok(String::from_utf8_lossy(&buf[..complete])
            .lines()
            .map(str::to_owned)
            .collect())
    }
}

impl TelemetrySource for ClaudeTranscriptSource {
    fn poll(&mut self) -> CoreResult<Vec<AgentUsage>> {
        let mut out = Vec::new();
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
                    Ok(Some(usage)) => {
                        if self.emitted.insert(usage.message_id.clone()) {
                            out.push(usage);
                        }
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("telemetría: línea inválida en {}: {e}", path.display()),
                }
            }
        }
        Ok(out)
    }
}

/// Convierte una línea del transcript en uso, si es un mensaje del asistente con `usage`.
pub(crate) fn parse_line(
    line: &str,
    session_id: SessionId,
    sidechain: bool,
) -> Result<Option<AgentUsage>, serde_json::Error> {
    let v: Value = serde_json::from_str(line)?;
    if v.get("type").and_then(Value::as_str) != Some("assistant") {
        return Ok(None);
    }
    let message = &v["message"];
    let (Some(id), Some(usage)) = (message.get("id").and_then(Value::as_str), message.get("usage")) else {
        return Ok(None);
    };
    let n = |value: &Value, key: &str| value.get(key).and_then(Value::as_i64).unwrap_or(0);
    let (cache_write_5m, cache_write_1h) = match usage.get("cache_creation") {
        Some(c) if c.is_object() => (n(c, "ephemeral_5m_input_tokens"), n(c, "ephemeral_1h_input_tokens")),
        _ => (n(usage, "cache_creation_input_tokens"), 0),
    };
    let ts = v
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);
    Ok(Some(AgentUsage {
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
        sidechain: sidechain || v.get("isSidechain").and_then(Value::as_bool).unwrap_or(false),
        cost_usd: 0.0,
        priced: false,
        ts,
    }))
}
```
Si clippy marca `too_many_arguments` en el helper `assistant` de los tests, añade `#[allow(clippy::too_many_arguments)]` solo a ese helper.

- [ ] **Step 3: Verificar**

`cargo test -p orchestator-agent-claude-code` pasa (6 + 7 tests). Clippy y fmt quedan limpios.

- [ ] **Step 4: Commit**
```bash
git add crates/agent-claude-code
git commit -m "feat(claude-code): incremental transcript reader with subagents and dedup"
```

---

### Task 8: `ClaudeCodeAgent`

**Files:**
- Create: `crates/agent-claude-code/src/agent.rs`
- Modify: `crates/agent-claude-code/src/lib.rs`

**Interfaces:**
- Consumes: `AgentAdapter`, `LaunchCtx`, `TelemetryCtx`, `ClaudeTranscriptSource`.
- Produces:
  - `ClaudeCodeAgent::new(projects_root: PathBuf)` y `.with_program(&str)`, que es solo para tests.
  - `ClaudeCodeAgent::default_root() -> Option<PathBuf>`, que devuelve `~/.claude/projects`.
  - id `"claude-code"`, nombre `"Claude Code"`, `supports_resume() == true`.
  - `command`:
    - nueva conversación: `["--session-id", <id>]`;
    - continuar: `["--resume", <prev>, "--fork-session", "--session-id", <id>]`.
  - `telemetry`: `Some(ClaudeTranscriptSource)`.

- [ ] **Step 1: Tests (fallan)**

`crates/agent-claude-code/src/agent.rs`, por ahora solo con los tests:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use orchestator_core::domain::{NewProject, SessionId};
    use std::path::Path;

    fn project_at(path: PathBuf) -> Project {
        Project::create(
            NewProject {
                name: "p".into(),
                path,
                default_agent: "claude-code".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap()
    }

    fn agent(root: &Path) -> ClaudeCodeAgent {
        // `cargo` existe seguro en el PATH de quien compila; así no se depende de `claude`.
        ClaudeCodeAgent::new(root.to_path_buf()).with_program("cargo")
    }

    #[test]
    fn identity_and_resume_support() {
        let a = ClaudeCodeAgent::new(PathBuf::from("x"));
        assert_eq!((a.id(), a.name(), a.supports_resume()), ("claude-code", "Claude Code", true));
    }

    #[test]
    fn new_conversation_pins_the_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = LaunchCtx { session_id: SessionId::new(), resume_from: None };
        let spec = agent(dir.path()).command(&project_at(dir.path().to_path_buf()), &ctx).unwrap();
        assert!(Path::new(&spec.program).is_absolute());
        assert_eq!(spec.args, vec!["--session-id".to_string(), ctx.session_id.to_string()]);
        assert_eq!(spec.cwd, dir.path());
    }

    #[test]
    fn continuing_forks_the_previous_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let prev = SessionId::new();
        let ctx = LaunchCtx { session_id: SessionId::new(), resume_from: Some(prev) };
        let spec = agent(dir.path()).command(&project_at(dir.path().to_path_buf()), &ctx).unwrap();
        assert_eq!(
            spec.args,
            vec![
                "--resume".to_string(),
                prev.to_string(),
                "--fork-session".into(),
                "--session-id".into(),
                ctx.session_id.to_string()
            ]
        );
    }

    #[test]
    fn missing_program_or_dir_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = LaunchCtx { session_id: SessionId::new(), resume_from: None };
        let no_bin = ClaudeCodeAgent::new(dir.path().to_path_buf()).with_program("definitely-not-claude-orch");
        assert!(matches!(
            no_bin.command(&project_at(dir.path().to_path_buf()), &ctx),
            Err(CoreError::Agent(_))
        ));
        let missing = std::env::temp_dir().join("orchestator-missing-dir-c1a0");
        assert!(matches!(
            agent(dir.path()).command(&project_at(missing), &ctx),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn telemetry_reads_the_session_transcript_under_the_root() {
        let root = tempfile::tempdir().unwrap();
        let project = PathBuf::from(r"E:\Orchestator");
        let id = SessionId::new();
        let file = root
            .path()
            .join(crate::encode_project_dir(&project))
            .join(format!("{id}.jsonl"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"model\":\"claude-opus-5-5\",\"usage\":{\"input_tokens\":1,\"output_tokens\":2}}}\n",
        )
        .unwrap();
        let mut source = ClaudeCodeAgent::new(root.path().to_path_buf())
            .telemetry(&TelemetryCtx { session_id: id, project_path: project })
            .expect("claude-code ofrece telemetría");
        assert_eq!(source.poll().unwrap().len(), 1);
    }
}
```
En `lib.rs`, añadir `mod agent;` y `pub use agent::ClaudeCodeAgent;`. Ejecutar los tests: deben fallar al compilar.

- [ ] **Step 2: Implementación**

Encima de los tests:
```rust
use std::path::PathBuf;

use orchestator_core::domain::Project;
use orchestator_core::ports::{AgentAdapter, CommandSpec, LaunchCtx, TelemetryCtx, TelemetrySource};
use orchestator_core::{CoreError, CoreResult};

use crate::ClaudeTranscriptSource;

/// Claude Code: cada sesión de Orchestator fija el id de sesión de `claude`, así su
/// transcript queda en `<root>/<carpeta codificada>/<id>.jsonl`.
pub struct ClaudeCodeAgent {
    program: String,
    projects_root: PathBuf,
}

impl ClaudeCodeAgent {
    pub fn new(projects_root: PathBuf) -> Self {
        Self {
            program: "claude".into(),
            projects_root,
        }
    }

    /// Ejecutable alternativo (tests).
    pub fn with_program(mut self, program: &str) -> Self {
        self.program = program.into();
        self
    }

    /// `~/.claude/projects`, donde Claude Code guarda los transcripts.
    pub fn default_root() -> Option<PathBuf> {
        dirs::home_dir().map(|home| home.join(".claude").join("projects"))
    }
}

impl AgentAdapter for ClaudeCodeAgent {
    fn id(&self) -> &str {
        "claude-code"
    }

    fn name(&self) -> &str {
        "Claude Code"
    }

    fn command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
        if !project.path.is_dir() {
            return Err(CoreError::Validation(format!(
                "la carpeta del proyecto no existe: {}",
                project.path.display()
            )));
        }
        let program = which::which(&self.program).map_err(|_| {
            CoreError::Agent(format!("no se encontró '{}' en el PATH", self.program))
        })?;
        let mut args = Vec::new();
        if let Some(prev) = ctx.resume_from {
            args.extend(["--resume".to_string(), prev.to_string(), "--fork-session".into()]);
        }
        args.extend(["--session-id".to_string(), ctx.session_id.to_string()]);
        Ok(CommandSpec {
            program: program.to_string_lossy().into_owned(),
            args,
            cwd: project.path.clone(),
            env: vec![],
        })
    }

    fn supports_resume(&self) -> bool {
        true
    }

    fn telemetry(&self, ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
        Some(Box::new(ClaudeTranscriptSource::new(
            &self.projects_root,
            &ctx.project_path,
            ctx.session_id,
        )))
    }
}
```

- [ ] **Step 3: Verificar**

`cargo test -p orchestator-agent-claude-code` pasa (18 tests). Clippy y fmt quedan limpios.

- [ ] **Step 4: Commit**
```bash
git add crates/agent-claude-code
git commit -m "feat(claude-code): ClaudeCodeAgent with --session-id, fork-resume and telemetry"
```

---

### Task 9: `SessionService` con telemetría, eventos y continuar, más la composición en la app

**Files:**
- Modify: `crates/core/src/services/session_service.rs`, `app/src-tauri/Cargo.toml`, `app/src-tauri/src/state.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/commands.rs`

**Interfaces:**
- Consumes: todo lo anterior.
- Produces:
  - `SessionDeps` gana `telemetry: Arc<TelemetryService>` y `events: Arc<EventBus>`.
  - `SessionService::start(self: &Arc<Self>, &ProjectId, agent_id: Option<&str>, resume_from: Option<SessionId>, PtySize, Arc<dyn OutputSink>)`.
    - Si `resume_from` es `Some` y el agente no lo admite, devuelve `Validation`.
    - Registra la telemetría con `live` tomado y publica `SessionStarted` ya sin locks.
  - Al terminar una sesión por cualquier camino (`finish`, `close` o `close_all`):
    1. `finalize`;
    2. `telemetry.finish(id)`;
    3. `publish(SessionEnded)` si `finalize` fue bien.
  - `AppState` gana `telemetry` y `events`, y `AppState::init(data_dir: &Path)` usa `orchestator.db` y `pricing.toml` dentro de `data_dir`.
  - El hilo `telemetry-poll` llama a `poll_all()` cada 3 s.
  - `session_start` acepta `resume_from: Option<SessionId>`.

- [ ] **Step 1: Tests del núcleo (fallan)**

En el `mod tests` de `session_service.rs`:

1. Reemplazar el struct `Fx` y `fx()` por:
```rust
    struct Fx {
        svc: Arc<SessionService>,
        clock: Arc<FakeClock>,
        pty: Arc<FakePtySpawner>,
        repo: Arc<InMemorySessionRepo>,
        projects: Arc<InMemoryProjectRepo>,
        project: Project,
        sink: Arc<RecordingSink>,
        telemetry: Arc<TelemetryService>,
        usage: Arc<InMemoryUsageRepo>,
        tel: FakeTelemetry,
        log: EventLog,
    }

    const SIZE: PtySize = PtySize { cols: 80, rows: 24 };

    fn fx() -> Fx {
        let t0 = Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap();
        let clock = Arc::new(FakeClock::new(t0));
        let projects = Arc::new(InMemoryProjectRepo::default());
        let project = Project::create(
            NewProject {
                name: "Demo".into(),
                path: std::env::temp_dir(),
                default_agent: "fake".into(),
                tags: vec![],
            },
            t0,
        )
        .unwrap();
        projects.insert(&project).unwrap();
        let tel = FakeTelemetry::default();
        let mut agents = AgentRegistry::new();
        agents
            .register(Arc::new(
                StaticAgent::new("fake", "fake-agent")
                    .resumable()
                    .with_telemetry(tel.clone()),
            ))
            .unwrap();
        agents
            .register(Arc::new(StaticAgent::new("plain", "plain-agent")))
            .unwrap();
        let pty = Arc::new(FakePtySpawner::default());
        let repo = Arc::new(InMemorySessionRepo::default());
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        let usage = Arc::new(InMemoryUsageRepo::default());
        let telemetry = Arc::new(TelemetryService::new(
            usage.clone(),
            Arc::new(FakePricing { per_token: 0.0 }),
            events.clone(),
        ));
        let svc = SessionService::new(SessionDeps {
            projects: projects.clone(),
            sessions: repo.clone(),
            agents: Arc::new(agents),
            pty: pty.clone(),
            clock: clock.clone(),
            idle: Duration::minutes(5),
            telemetry: telemetry.clone(),
            events,
        });
        Fx {
            svc,
            clock,
            pty,
            repo,
            projects,
            project,
            sink: Arc::new(RecordingSink::default()),
            telemetry,
            usage,
            tel,
            log,
        }
    }
```

2. En todo el módulo de tests, **antes de añadir los tests nuevos del punto 4**, porque estos ya llevan el argumento extra:
   - sustituir `None, SIZE,` por `None, None, SIZE,`, que añade `resume_from = None` en cada llamada a `start`;
   - sustituir `Some("nope"), SIZE,` por `Some("nope"), None, SIZE,`.

3. En `flush_does_not_resurrect_a_finished_session`, añadir al `SessionDeps` que construye:
```rust
            telemetry: base.telemetry.clone(),
            events: Arc::new(EventBus::new()),
```

4. Añadir al final del módulo:
```rust
    #[test]
    fn start_registers_telemetry_and_publishes_started() {
        let f = fx();
        let s = start(&f);
        assert_eq!(f.telemetry.active_count(), 1);
        assert_eq!(f.log.events(), vec![DomainEvent::SessionStarted(s)]);
    }

    #[test]
    fn agents_without_telemetry_register_nothing() {
        let f = fx();
        f.svc
            .start(&f.project.id, Some("plain"), None, SIZE, f.sink.clone())
            .unwrap();
        assert_eq!(f.telemetry.active_count(), 0);
        assert_eq!(f.log.events().len(), 1);
    }

    #[test]
    fn exit_flushes_telemetry_and_publishes_ended() {
        let f = fx();
        let s = start(&f);
        f.tel.push(vec![usage(s.id, "m1", 3, 4)]);
        f.clock.advance(5);
        f.pty.last().exit(Some(0));
        assert_eq!(f.telemetry.active_count(), 0);
        assert_eq!(f.usage.rows().len(), 1);
        match f.log.events().last() {
            Some(DomainEvent::SessionEnded(ended)) => {
                assert_eq!(ended.id, s.id);
                assert_eq!(ended.exit_code, Some(0));
            }
            other => panic!("evento inesperado: {other:?}"),
        }
    }

    #[test]
    fn close_and_close_all_unregister_telemetry() {
        let f = fx();
        let a = start(&f);
        start(&f);
        f.svc.close(&a.id).unwrap();
        assert_eq!(f.telemetry.active_count(), 1);
        f.svc.close_all();
        assert_eq!(f.telemetry.active_count(), 0);
        let ended = f
            .log
            .events()
            .iter()
            .filter(|e| matches!(e, DomainEvent::SessionEnded(_)))
            .count();
        assert_eq!(ended, 2);
    }

    #[test]
    fn resume_from_reaches_the_agent_and_the_session() {
        let f = fx();
        let first = start(&f);
        f.svc.close(&first.id).unwrap();
        let second = f
            .svc
            .start(&f.project.id, None, Some(first.id), SIZE, f.sink.clone())
            .unwrap();
        assert_eq!(second.resumed_from, Some(first.id));
        assert_eq!(
            f.pty.last().spec.args,
            vec![
                "--session".to_string(),
                second.id.to_string(),
                "--resume".into(),
                first.id.to_string()
            ]
        );
        assert_eq!(f.repo.get(&second.id).unwrap().resumed_from, Some(first.id));
    }

    #[test]
    fn resume_is_rejected_for_agents_without_support() {
        let f = fx();
        let r = f.svc.start(
            &f.project.id,
            Some("plain"),
            Some(SessionId::new()),
            SIZE,
            f.sink.clone(),
        );
        assert!(matches!(r, Err(CoreError::Validation(_))));
        assert_eq!(f.pty.count(), 0);
    }
```
Ejecutar `cargo test -p orchestator-core session_service`. Debe fallar al compilar.

- [ ] **Step 2: Implementación del núcleo**

En `session_service.rs`, por encima de `#[cfg(test)]`:

- Imports:
```rust
use crate::events::{DomainEvent, EventBus};
use crate::ports::{
    Clock, LaunchCtx, OutputSink, ProjectRepo, PtyHandle, PtySize, PtySpawner, SessionRepo,
    TelemetryCtx,
};
use crate::services::{ActivityTracker, TelemetryService};
```
- `SessionDeps` añade `pub telemetry: Arc<TelemetryService>,` y `pub events: Arc<EventBus>,`.
- Añadir al doc-comment de `SessionService`:
  `/// Telemetría y eventos quedan fuera del orden de locks: lo único que se llama con`
  `/// `live` tomado es `TelemetryService::register` (que nunca toma `live`), y`
  `/// `EventBus::publish` se llama siempre sin locks.`
- Sustituir `start` por:
```rust
    pub fn start(
        self: &Arc<Self>,
        project_id: &ProjectId,
        agent_id: Option<&str>,
        resume_from: Option<SessionId>,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Session> {
        let project = self
            .deps
            .projects
            .get(project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {project_id}")))?;
        if project.archived {
            return Err(CoreError::Validation(format!(
                "el proyecto '{}' está archivado",
                project.name
            )));
        }
        let agent_id = agent_id.unwrap_or(project.default_agent.as_str());
        let agent = self
            .deps
            .agents
            .get(agent_id)
            .ok_or_else(|| CoreError::Agent(format!("agente desconocido '{agent_id}'")))?;
        if resume_from.is_some() && !agent.supports_resume() {
            return Err(CoreError::Validation(format!(
                "el agente '{}' no permite continuar conversaciones",
                agent.id()
            )));
        }

        let now = self.deps.clock.now();
        let mut session = Session::start(project.id, agent.id().to_string(), now);
        session.resumed_from = resume_from;
        let spec = agent.command(
            &project,
            &LaunchCtx {
                session_id: session.id,
                resume_from,
            },
        )?;
        let telemetry = agent.telemetry(&TelemetryCtx {
            session_id: session.id,
            project_path: project.path.clone(),
        });
        let tracker = Arc::new(Mutex::new(ActivityTracker::new(self.deps.idle)));
        tracker.lock().unwrap().record(now);
        self.deps.sessions.insert(&session)?;

        let tracking: Arc<dyn OutputSink> = Arc::new(TrackingSink {
            session_id: session.id,
            inner: sink,
            tracker: tracker.clone(),
            clock: self.deps.clock.clone(),
            service: Arc::downgrade(self),
        });

        // Mantener `live` bloqueado durante spawn+insert: si el proceso sale
        // muy rápido, `finish` (desde el hilo del PTY) espera a que exista la entrada.
        let mut live = self.live.lock().unwrap();
        match self.deps.pty.spawn(&spec, size, tracking) {
            Ok(handle) => {
                live.insert(
                    session.id,
                    LiveSession {
                        session: session.clone(),
                        handle: Arc::from(handle),
                        tracker,
                    },
                );
                // Registrar con `live` tomado: un `finish` inmediato espera a `live`
                // y encontrará la fuente registrada (no queda huérfana).
                if let Some(source) = telemetry {
                    self.deps.telemetry.register(session.id, project.id, source);
                }
                drop(live);
                // Con un proceso que termina al instante, `SessionEnded` puede
                // publicarse antes que `SessionStarted`.
                self.deps
                    .events
                    .publish(&DomainEvent::SessionStarted(session.clone()));
                Ok(session)
            }
            Err(err) => {
                drop(live);
                let mut failed = session;
                failed.ended_at = Some(now);
                let _persist = self.persist.lock().unwrap();
                self.deps.sessions.update(&failed)?;
                Err(err)
            }
        }
    }
```
- En `close`, `close_all` y `finish`, sustituir cada llamada `self.finalize(entry, X)` por `self.end(entry, X)`.
- Añadir este método justo antes de `finalize`:
```rust
    /// Finaliza (persistencia), cierra la telemetría (última lectura) y publica
    /// `SessionEnded`. Requiere que `entry` ya no esté en `live` y que no haya locks tomados.
    fn end(&self, entry: LiveSession, exit_code: Option<i32>) -> CoreResult<Session> {
        let id = entry.session.id;
        let result = self.finalize(entry, exit_code);
        if let Err(e) = self.deps.telemetry.finish(&id) {
            eprintln!("telemetría de la sesión {id}: {e}");
        }
        if let Ok(session) = &result {
            self.deps
                .events
                .publish(&DomainEvent::SessionEnded(session.clone()));
        }
        result
    }
```

Ejecutar `cargo test -p orchestator-core`: pasa.

- [ ] **Step 3: Composición en la app**

En `app/src-tauri/Cargo.toml` `[dependencies]`, añadir `orchestator-agent-claude-code.workspace = true`.

Reemplazar `app/src-tauri/src/state.rs` por:
```rust
//! Raíz de composición: el único lugar que conoce núcleo + adaptadores.
use std::path::Path;
use std::sync::Arc;

use chrono::Duration;
use orchestator_agent_claude_code::{ClaudeCodeAgent, TomlPricing};
use orchestator_agent_generic::CommandAgent;
use orchestator_core::CoreResult;
use orchestator_core::events::EventBus;
use orchestator_core::ports::{Clock, SessionRepo, SystemClock};
use orchestator_core::registry::AgentRegistry;
use orchestator_core::services::{ProjectService, SessionDeps, SessionService, TelemetryService};
use orchestator_pty::PortablePtySpawner;
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo, SqliteUsageRepo};

pub const IDLE_MINUTES: i64 = 5;
pub const DB_FILE: &str = "orchestator.db";
pub const PRICING_FILE: &str = "pricing.toml";

pub struct AppState {
    pub projects: ProjectService,
    pub sessions: Arc<SessionService>,
    pub agents: Arc<AgentRegistry>,
    pub telemetry: Arc<TelemetryService>,
    pub events: Arc<EventBus>,
}

impl AppState {
    pub fn init(data_dir: &Path) -> CoreResult<Self> {
        let db = Db::open(&data_dir.join(DB_FILE))?;
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let project_repo = Arc::new(SqliteProjectRepo::new(db.clone()));
        let usage_repo = Arc::new(SqliteUsageRepo::new(db.clone()));
        let session_repo = Arc::new(SqliteSessionRepo::new(db));
        session_repo.close_dangling()?;

        let events = Arc::new(EventBus::new());
        let pricing = Arc::new(TomlPricing::load_or_create(&data_dir.join(PRICING_FILE)));
        let telemetry = Arc::new(TelemetryService::new(usage_repo, pricing, events.clone()));

        let claude_root = ClaudeCodeAgent::default_root()
            .unwrap_or_else(|| data_dir.join("claude-projects"));
        let mut agents = AgentRegistry::new();
        agents.register(Arc::new(CommandAgent::default_shell()))?;
        agents.register(Arc::new(ClaudeCodeAgent::new(claude_root)))?;
        let agents = Arc::new(agents);

        let sessions = SessionService::new(SessionDeps {
            projects: project_repo.clone(),
            sessions: session_repo,
            agents: agents.clone(),
            pty: Arc::new(PortablePtySpawner),
            clock: clock.clone(),
            idle: Duration::minutes(IDLE_MINUTES),
            telemetry: telemetry.clone(),
            events: events.clone(),
        });

        Ok(Self {
            projects: ProjectService::new(project_repo, clock),
            sessions,
            agents,
            telemetry,
            events,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::domain::NewProject;

    #[test]
    fn init_creates_db_pricing_and_registers_agents() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::init(dir.path()).unwrap();
        let agents = state.agents.list();
        let ids: Vec<&str> = agents.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["shell", "claude-code"]);
        assert!(agents[1].supports_resume);
        assert!(dir.path().join(PRICING_FILE).is_file());

        let p = state
            .projects
            .create(NewProject {
                name: "Demo".into(),
                path: dir.path().to_path_buf(),
                default_agent: "shell".into(),
                tags: vec![],
            })
            .unwrap();
        assert_eq!(state.projects.list(false).unwrap(), vec![p]);
        assert_eq!(state.sessions.live_count(), 0);
        assert_eq!(state.telemetry.active_count(), 0);
    }
}
```

En `app/src-tauri/src/lib.rs`:
- sustituir `AppState::init(&dir.join("orchestator.db"))?` por `AppState::init(&dir)?`;
- añadir `const TELEMETRY_EVERY: Duration = Duration::from_secs(3);`;
- tras el hilo `session-flush`, añadir:
```rust
            let telemetry = app.state::<AppState>().telemetry.clone();
            std::thread::Builder::new()
                .name("telemetry-poll".into())
                .spawn(move || {
                    loop {
                        std::thread::sleep(TELEMETRY_EVERY);
                        if let Err(e) = telemetry.poll_all() {
                            eprintln!("sondeo de telemetría falló: {e}");
                        }
                    }
                })?;
```

En `commands.rs`, `session_start`:
- añadir el parámetro `resume_from: Option<SessionId>,` tras `agent_id`;
- pasar `resume_from` a `start` como cuarto argumento, después de `agent_id.as_deref()`.

- [ ] **Step 4: Verificar**

`cargo test --workspace` pasa. Clippy y fmt quedan limpios. `pnpm -C app build` sigue funcionando, porque la UI aún no envía `resumeFrom` y Tauri acepta un `Option` ausente.

- [ ] **Step 5: Commit**
```bash
git add crates/core app/src-tauri Cargo.lock
git commit -m "feat: wire telemetry, events and resume into sessions and the app"
```

---

### Task 10: Comandos de uso, reenvío de eventos a la UI y una sola instancia

**Files:**
- Create: `app/src-tauri/src/usage_events.rs`
- Modify: `Cargo.toml` (raíz), `app/src-tauri/Cargo.toml`, `app/src-tauri/src/commands.rs`, `app/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `AppState.telemetry`, `AppState.events`, `DomainEvent`.
- Produces:
  - `USAGE_EVENT = "usage://recorded"`.
  - `UsageEvent { session_id, project_id }` (camelCase) y `usage_event(&DomainEvent) -> Option<UsageEvent>`.
  - Comandos:
    - `session_usage(id) -> UsageTotals`;
    - `project_usage(project_id) -> UsageSummary { today, week }`;
    - `project_sessions` pasa a devolver `Vec<SessionRow>`, que es `Session` aplanado más `usage: UsageTotals`.
  - Plugin `tauri-plugin-single-instance`: al relanzar la app, enfoca la ventana `main`.

- [ ] **Step 1: Test (falla)**

`app/src-tauri/src/usage_events.rs`, por ahora solo con los tests:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::domain::{Session, UsageTotals};

    #[test]
    fn only_usage_events_are_forwarded() {
        let (sid, pid) = (SessionId::new(), ProjectId::new());
        let ev = DomainEvent::UsageRecorded {
            session_id: sid,
            project_id: pid,
            added: UsageTotals::default(),
        };
        let payload = usage_event(&ev).unwrap();
        assert_eq!((payload.session_id, payload.project_id), (sid, pid));
        let json = serde_json::to_value(&payload).unwrap();
        assert!(json.get("sessionId").is_some() && json.get("projectId").is_some());

        let ended = DomainEvent::SessionEnded(Session::start(pid, "x".into(), chrono::Utc::now()));
        assert!(usage_event(&ended).is_none());
    }
}
```
Añadir `mod usage_events;` en `lib.rs`. Ejecutar `cargo test -p orchestator-app usage_events`: debe fallar al compilar.

- [ ] **Step 2: Implementación**

Encima de los tests:
```rust
//! Puente DomainEvent → eventos de Tauri para la UI.
use orchestator_core::domain::{ProjectId, SessionId};
use orchestator_core::events::{DomainEvent, EventBus};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const USAGE_EVENT: &str = "usage://recorded";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageEvent {
    pub session_id: SessionId,
    pub project_id: ProjectId,
}

pub fn usage_event(event: &DomainEvent) -> Option<UsageEvent> {
    match event {
        DomainEvent::UsageRecorded {
            session_id,
            project_id,
            ..
        } => Some(UsageEvent {
            session_id: *session_id,
            project_id: *project_id,
        }),
        _ => None,
    }
}

/// Reenvía cada `UsageRecorded` como evento `usage://recorded` a la UI.
pub fn forward(bus: &EventBus, app: AppHandle) {
    bus.subscribe(move |event| {
        if let Some(payload) = usage_event(event)
            && let Err(e) = app.emit(USAGE_EVENT, payload)
        {
            eprintln!("no se pudo emitir {USAGE_EVENT}: {e}");
        }
    });
}
```

En el `Cargo.toml` raíz, añadir `tauri-plugin-single-instance = "2.5"` a `[workspace.dependencies]`. En `app/src-tauri/Cargo.toml`, añadir `tauri-plugin-single-instance.workspace = true`.

En `commands.rs`:
- ampliar los imports con `UsageTotals` desde `orchestator_core::domain`;
- añadir:
```rust
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSummary {
    pub today: UsageTotals,
    pub week: UsageTotals,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRow {
    #[serde(flatten)]
    pub session: Session,
    pub usage: UsageTotals,
}

#[tauri::command]
pub fn session_usage(state: State<'_, AppState>, id: SessionId) -> Result<UsageTotals, String> {
    state.telemetry.session_totals(&id).map_err(err)
}

#[tauri::command]
pub fn project_usage(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<UsageSummary, String> {
    let now = Local::now();
    Ok(UsageSummary {
        today: state
            .telemetry
            .project_totals(&project_id, start_of_day(&now))
            .map_err(err)?,
        week: state
            .telemetry
            .project_totals(&project_id, start_of_week(&now))
            .map_err(err)?,
    })
}
```
- sustituir `project_sessions` por:
```rust
#[tauri::command]
pub fn project_sessions(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<Vec<SessionRow>, String> {
    let sessions = state.sessions.history(&project_id, 20).map_err(err)?;
    sessions
        .into_iter()
        .map(|session| {
            Ok(SessionRow {
                usage: state.telemetry.session_totals(&session.id).map_err(err)?,
                session,
            })
        })
        .collect()
}
```

En `lib.rs`:
- añadir `.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| { ... }))` como primera llamada después de `tauri::Builder::default()`. El closure contiene:
```rust
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
```
- dentro de `setup`, justo después de `app.manage(state);`, añadir `usage_events::forward(&app.state::<AppState>().events, app.handle().clone());`;
- añadir `commands::session_usage, commands::project_usage,` al `generate_handler!`.

- [ ] **Step 3: Verificar**

`cargo test --workspace` pasa. Clippy y fmt quedan limpios. `cargo build -p orchestator-app` compila.

- [ ] **Step 4: Commit**
```bash
git add Cargo.toml Cargo.lock app/src-tauri
git commit -m "feat(app): usage commands, live usage events and single-instance"
```

---

### Task 11: UI — consumo en vivo, métricas de tokens/costo y "Continuar conversación"

**Files:**
- Create: `app/src/components/UsageLine.tsx`
- Modify: `app/src/types.ts`, `app/src/api.ts`, `app/src/format.ts`, `app/src/format.test.ts`, `app/src/components/TerminalPane.tsx`, `app/src/components/TerminalTabs.tsx`, `app/src/components/MetricsPanel.tsx`, `app/src/App.tsx`, `app/src/styles.css`

**Interfaces:**
- Consumes: los comandos `session_start` (con `resumeFrom`), `session_usage`, `project_usage` y `project_sessions` (devuelve `SessionRow[]`), y el evento `usage://recorded`.
- Produces:
  - `formatTokens(n)`, `formatCost(usd)` y `totalTokens(u)`.
  - `TerminalTab { key, projectId, agentId, title, exited, supportsResume, sessionId, resumeFrom }`.
  - Claves de React Query: `["usage","session",id]`, `["usage","project",id]`, `["sessions",id]` y `["time",id]`.

- [ ] **Step 1: Tests de formato (fallan)**

Añadir a `app/src/format.test.ts`:
```ts
import { formatCost, formatTokens, totalTokens } from "./format";

describe("formatTokens", () => {
  it.each([
    [0, "0"],
    [999, "999"],
    [1000, "1.0k"],
    [15_300, "15k"],
    [1_234_567, "1.23M"],
    [12_345_678, "12.3M"],
    [-4, "0"],
  ])("%i -> %s", (n, expected) => {
    expect(formatTokens(n)).toBe(expected);
  });
});

describe("formatCost", () => {
  it.each([
    [0, "$0.00"],
    [1.234, "$1.23"],
    [-1, "$0.00"],
  ])("%f -> %s", (usd, expected) => {
    expect(formatCost(usd)).toBe(expected);
  });
});

describe("totalTokens", () => {
  it("suma entrada, salida y caché", () => {
    expect(
      totalTokens({
        input: 1, output: 2, cacheRead: 3, cacheWrite5m: 4, cacheWrite1h: 5,
        costUsd: 0, messages: 1, unpricedMessages: 0,
      }),
    ).toBe(15);
  });
});
```
Ejecutar `pnpm -C app test`: debe fallar porque las funciones no existen.

- [ ] **Step 2: Contrato TS y formato**

En `types.ts`:
- `AgentInfo` añade `supportsResume: boolean;`;
- `Session` añade `resumedFrom: string | null;`;
- añadir:
```ts
export interface UsageTotals {
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite5m: number;
  cacheWrite1h: number;
  costUsd: number;
  messages: number;
  unpricedMessages: number;
}
export interface UsageSummary {
  today: UsageTotals;
  week: UsageTotals;
}
export interface SessionRow extends Session {
  usage: UsageTotals;
}
export interface UsageEvent {
  sessionId: string;
  projectId: string;
}
```

Reemplazar `api.ts` por:
```ts
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AgentInfo, NewProject, Project, ProjectDto, Session, SessionRow, TermEvent, TimeSummary,
  UsageEvent, UsageSummary, UsageTotals,
} from "./types";

export const USAGE_EVENT = "usage://recorded";

export const api = {
  listProjects: (includeArchived = false) => invoke<ProjectDto[]>("project_list", { includeArchived }),
  createProject: (input: NewProject) => invoke<Project>("project_create", { input }),
  updateProject: (project: Project) => invoke<Project>("project_update", { project }),
  archiveProject: (id: string) => invoke<void>("project_archive", { id }),
  listAgents: () => invoke<AgentInfo[]>("agent_list"),
  startSession: (
    projectId: string,
    agentId: string | null,
    resumeFrom: string | null,
    cols: number,
    rows: number,
    onEvent: Channel<TermEvent>,
  ) => invoke<Session>("session_start", { projectId, agentId, resumeFrom, cols, rows, onEvent }),
  writeSession: (id: string, data: string) => invoke<void>("session_write", { id, data }),
  resizeSession: (id: string, cols: number, rows: number) => invoke<void>("session_resize", { id, cols, rows }),
  closeSession: (id: string) => invoke<Session>("session_close", { id }),
  projectTime: (projectId: string) => invoke<TimeSummary>("project_time", { projectId }),
  projectSessions: (projectId: string) => invoke<SessionRow[]>("project_sessions", { projectId }),
  sessionUsage: (id: string) => invoke<UsageTotals>("session_usage", { id }),
  projectUsage: (projectId: string) => invoke<UsageSummary>("project_usage", { projectId }),
};

export function onUsage(handler: (e: UsageEvent) => void): Promise<UnlistenFn> {
  return listen<UsageEvent>(USAGE_EVENT, (event) => handler(event.payload));
}
```

Añadir a `format.ts`:
```ts
import type { UsageTotals } from "./types";

export function formatTokens(n: number): string {
  const v = Math.max(0, Math.round(n));
  if (v < 1000) return String(v);
  if (v < 1_000_000) return `${(v / 1000).toFixed(v < 10_000 ? 1 : 0)}k`;
  return `${(v / 1_000_000).toFixed(v < 10_000_000 ? 2 : 1)}M`;
}

export function formatCost(usd: number): string {
  return `$${Math.max(0, usd).toFixed(2)}`;
}

export function totalTokens(u: UsageTotals): number {
  return u.input + u.output + u.cacheRead + u.cacheWrite5m + u.cacheWrite1h;
}
```
Ejecutar `pnpm -C app test`: pasa.

- [ ] **Step 3: Componentes**

`app/src/components/UsageLine.tsx`:
```tsx
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatCost, formatTokens } from "../format";

/** Consumo en vivo de una sesión; no se muestra si el agente no reporta uso. */
export function UsageLine({ sessionId }: { sessionId: string }) {
  const usage = useQuery({
    queryKey: ["usage", "session", sessionId],
    queryFn: () => api.sessionUsage(sessionId),
  });
  const u = usage.data;
  if (!u || u.messages === 0) return null;
  const cache = u.cacheRead + u.cacheWrite5m + u.cacheWrite1h;
  return (
    <div className="usage-line" title="Costo estimado a precio de API">
      Entrada {formatTokens(u.input)} · Salida {formatTokens(u.output)} · Caché {formatTokens(cache)} ·{" "}
      {formatCost(u.costUsd)}
      {u.unpricedMessages > 0 && (
        <span className="warn-text"> · precio desconocido en {u.unpricedMessages} mensaje(s)</span>
      )}
    </div>
  );
}
```

En `TerminalPane.tsx`:
- `TerminalTab` pasa a ser:
```ts
export interface TerminalTab {
  key: string;
  projectId: string;
  agentId: string;
  title: string;
  exited: boolean;
  supportsResume: boolean;
  sessionId: string | null;
  resumeFrom: string | null;
}
```
- cambiar la llamada a `api.startSession(tab.projectId, tab.agentId, term.cols, term.rows, channel)` por `api.startSession(tab.projectId, tab.agentId, tab.resumeFrom, term.cols, term.rows, channel)`.

Reemplazar `TerminalTabs.tsx` por:
```tsx
import type { Session } from "../types";
import { TerminalPane, type TerminalTab } from "./TerminalPane";
import { UsageLine } from "./UsageLine";

export type ReopenMode = "new" | "continue";

interface Props {
  tabs: TerminalTab[];
  activeKey: string | null;
  onSelect: (key: string) => void;
  onClose: (key: string) => void;
  onReopen: (key: string, mode: ReopenMode) => void;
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
```

Reemplazar `MetricsPanel.tsx` por:
```tsx
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatCost, formatDuration, formatTokens, totalTokens } from "../format";
import type { Session } from "../types";

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="stat">
      <div className="label">{label}</div>
      <div className="value">{value}</div>
    </div>
  );
}

function status(s: Session): string {
  if (!s.endedAt) return "en curso";
  return s.exitCode == null ? "cerrada" : `salió (${s.exitCode})`;
}

export function MetricsPanel({ projectId }: { projectId: string }) {
  const time = useQuery({ queryKey: ["time", projectId], queryFn: () => api.projectTime(projectId), refetchInterval: 30_000 });
  const usage = useQuery({ queryKey: ["usage", "project", projectId], queryFn: () => api.projectUsage(projectId), refetchInterval: 30_000 });
  const sessions = useQuery({ queryKey: ["sessions", projectId], queryFn: () => api.projectSessions(projectId), refetchInterval: 30_000 });
  const t = time.data;
  const u = usage.data;
  const error = time.error ?? usage.error ?? sessions.error;

  return (
    <section className="metrics">
      <div className="stats">
        <Stat label="Hoy · activo" value={formatDuration(t?.today.activeSecs ?? 0)} />
        <Stat label="Hoy · total" value={formatDuration(t?.today.totalSecs ?? 0)} />
        <Stat label="Hoy · tokens" value={formatTokens(u ? totalTokens(u.today) : 0)} />
        <Stat label="Hoy · costo" value={formatCost(u?.today.costUsd ?? 0)} />
        <Stat label="Semana · activo" value={formatDuration(t?.week.activeSecs ?? 0)} />
        <Stat label="Semana · total" value={formatDuration(t?.week.totalSecs ?? 0)} />
        <Stat label="Semana · tokens" value={formatTokens(u ? totalTokens(u.week) : 0)} />
        <Stat label="Semana · costo" value={formatCost(u?.week.costUsd ?? 0)} />
        <Stat label="Sesiones (semana)" value={String(t?.week.sessions ?? 0)} />
      </div>
      {u && u.week.unpricedMessages > 0 && (
        <p className="warn-text">Precio desconocido en {u.week.unpricedMessages} mensaje(s) esta semana: revisa pricing.toml.</p>
      )}
      {error && <p className="error">{String(error)}</p>}
      <table className="sessions">
        <thead>
          <tr><th>Inicio</th><th>Agente</th><th>Activo</th><th>Total</th><th>Tokens</th><th>Costo</th><th>Estado</th></tr>
        </thead>
        <tbody>
          {(sessions.data ?? []).map((s) => (
            <tr key={s.id}>
              <td>{new Date(s.startedAt).toLocaleString()}</td>
              <td>{s.agentId}{s.resumedFrom ? " ↻" : ""}</td>
              <td>{formatDuration(s.activeSecs)}</td>
              <td>{formatDuration(s.totalSecs)}</td>
              <td>{s.usage.messages > 0 ? formatTokens(totalTokens(s.usage)) : "—"}</td>
              <td>{s.usage.messages > 0 ? formatCost(s.usage.costUsd) : "—"}</td>
              <td>{status(s)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
```

En `App.tsx`:
- Imports:
  - `import { useCallback, useEffect, useState } from "react";`
  - `import { api, onUsage } from "./api";`
  - `import { TerminalTabs, type ReopenMode } from "./components/TerminalTabs";`
  - `import type { ProjectDto, Session } from "./types";`
- Dentro de `Shell`, tras `refreshMetrics`:
```tsx
  // Consumo en vivo: cada evento invalida las consultas de uso y de sesiones.
  useEffect(() => {
    const unlisten = onUsage(() => {
      qc.invalidateQueries({ queryKey: ["usage"] });
      qc.invalidateQueries({ queryKey: ["sessions"] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);
```
- `openAgent` construye la pestaña con `supportsResume: agentList.find((a) => a.id === agentId)?.supportsResume ?? false, sessionId: null, resumeFrom: null` además de los campos actuales.
- Sustituir `reopenTab` por:
```tsx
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
```
- En `<TerminalTabs ...>`, sustituir `onStarted={refreshMetrics}` por `onStarted={onStarted}`.

Añadir a `styles.css`:
```css
.usage-line { padding: 4px 10px; font-size: 12px; color: var(--muted); background: var(--panel); border-bottom: 1px solid var(--border); }
.warn-text { color: var(--warn); }
.reopen-actions { position: absolute; right: 12px; top: 8px; z-index: 2; display: flex; gap: 8px; }
```

- [ ] **Step 4: Verificar**

- `pnpm -C app test` pasa (7 + 11 tests).
- `pnpm -C app build` compila, typecheck incluido.
- `cargo build -p orchestator-app` compila.
- Lanza `pnpm -C app tauri dev` en segundo plano unos 60 s y revisa que el log no tenga errores; después mata el árbol de procesos.
- Indica en el informe qué se comprobó y qué no.

- [ ] **Step 5: Commit**
```bash
git add app/src
git commit -m "feat(ui): live usage line, token/cost metrics and continue conversation"
```

---

### Task 12: Job Object en Windows (matar el árbol de procesos)

**Files:**
- Create: `crates/adapter-pty/src/job.rs`, `crates/adapter-pty/tests/job.rs`
- Modify: `Cargo.toml` (raíz), `crates/adapter-pty/Cargo.toml`, `crates/adapter-pty/src/lib.rs`

**Interfaces:**
- Produces:
  - `orchestator_pty::job::Job` (`#[cfg(windows)]`), con `Job::new()`, `assign_pid(u32)`, `terminate()` y `active_processes() -> u32`, todos `io::Result`. El Job lleva `KILL_ON_JOB_CLOSE`.
  - `PortablePtySpawner` asigna cada hijo a un Job nuevo. `kill()` llama primero a `terminate()` del Job y después al killer de portable-pty.

- [ ] **Step 1: Dependencias**

En el `Cargo.toml` raíz `[workspace.dependencies]`:
```toml
windows-sys = { version = "0.61", features = ["Win32_Foundation", "Win32_Security", "Win32_System_JobObjects", "Win32_System_Threading"] }
```
En `crates/adapter-pty/Cargo.toml`:
```toml
[target.'cfg(windows)'.dependencies]
windows-sys.workspace = true
```

- [ ] **Step 2: Test (falla)**

`crates/adapter-pty/tests/job.rs`:
```rust
#![cfg(windows)]
use std::process::Command;
use std::time::{Duration, Instant};

use orchestator_pty::job::Job;

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    cond()
}

#[test]
fn terminate_kills_the_whole_process_tree() {
    let job = Job::new().unwrap();
    // El primer ping da ~1 s para asignar el Job antes de que nazcan los nietos.
    let mut child = Command::new("cmd")
        .args([
            "/C",
            "ping -n 2 127.0.0.1 >NUL & start /B ping -n 30 127.0.0.1 >NUL & ping -n 30 127.0.0.1 >NUL",
        ])
        .spawn()
        .unwrap();
    job.assign_pid(child.id()).unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || job.active_processes().unwrap() >= 3),
        "procesos activos: {}",
        job.active_processes().unwrap()
    );
    job.terminate().unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || job.active_processes().unwrap() == 0),
        "quedan {} procesos",
        job.active_processes().unwrap()
    );
    let _ = child.wait();
}
```
En `lib.rs`, añadir `#[cfg(windows)] pub mod job;`. Ejecutar `cargo test -p orchestator-pty --test job`: debe fallar al compilar.

- [ ] **Step 3: Implementación**

`crates/adapter-pty/src/job.rs`:
```rust
//! Job Object de Windows: agrupa un proceso y sus descendientes para poder
//! terminarlos juntos (`KILL_ON_JOB_CLOSE` también los mata al cerrar el handle).
use std::ffi::c_void;
use std::io;
use std::mem::{size_of, zeroed};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

pub struct Job(HANDLE);

// SAFETY: un HANDLE de Job Object puede usarse desde cualquier hilo.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Job {
    pub fn new() -> io::Result<Self> {
        // SAFETY: llamadas Win32 con punteros válidos; el handle se cierra en Drop o en error.
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                let err = io::Error::last_os_error();
                CloseHandle(handle);
                return Err(err);
            }
            Ok(Self(handle))
        }
    }

    pub fn assign_pid(&self, pid: u32) -> io::Result<()> {
        // SAFETY: el handle del proceso se cierra siempre tras asignarlo.
        unsafe {
            let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if process.is_null() {
                return Err(io::Error::last_os_error());
            }
            let ok = AssignProcessToJobObject(self.0, process);
            let err = io::Error::last_os_error();
            CloseHandle(process);
            if ok == 0 {
                return Err(err);
            }
            Ok(())
        }
    }

    pub fn terminate(&self) -> io::Result<()> {
        // SAFETY: handle válido mientras viva `self`.
        if unsafe { TerminateJobObject(self.0, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn active_processes(&self) -> io::Result<u32> {
        // SAFETY: buffer del tamaño exacto de la estructura consultada.
        unsafe {
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = zeroed();
            let ok = QueryInformationJobObject(
                self.0,
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut c_void,
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            );
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(info.ActiveProcesses)
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: handle propio, se cierra una sola vez.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
```
Si alguna firma de `windows-sys` 0.61 difiere (por ejemplo, el tipo `BOOL` o `HANDLE`), ajusta lo mínimo para que compile sin cambiar el comportamiento, y anótalo.

En `crates/adapter-pty/src/lib.rs`:
- `PortablePtyHandle` gana el campo `#[cfg(windows)] job: Option<job::Job>,`;
- en `spawn`, justo después de `let mut child = pair.slave.spawn_command(cmd).map_err(term_err)?;`:
```rust
        #[cfg(windows)]
        let job = match (job::Job::new(), child.process_id()) {
            (Ok(job), Some(pid)) => match job.assign_pid(pid) {
                Ok(()) => Some(job),
                Err(e) => {
                    eprintln!("pty: no se pudo asignar el proceso al Job: {e}");
                    None
                }
            },
            (Err(e), _) => {
                eprintln!("pty: no se pudo crear el Job: {e}");
                None
            }
            (Ok(_), None) => None,
        };
```
- al construir `PortablePtyHandle`, añadir `#[cfg(windows)] job,`;
- en `kill()`, como primera instrucción:
```rust
        #[cfg(windows)]
        if let Some(job) = &self.job {
            let _ = job.terminate();
        }
```

- [ ] **Step 4: Verificar**

- `cargo test -p orchestator-pty -- --test-threads=1` pasa los 3 tests de PTY y el del Job. Repítelo dos veces.
- Clippy y fmt quedan limpios.

- [ ] **Step 5: Commit**
```bash
git add Cargo.toml Cargo.lock crates/adapter-pty
git commit -m "feat(pty): Windows Job Object so killing a session kills its process tree"
```

---

### Task 13: Comparación de rutas en Windows (`same_path`)

**Files:**
- Modify: `crates/core/src/services/project_service.rs`

**Interfaces:**
- Produces:
  - `pub fn same_path(a: &Path, b: &Path) -> bool`. Ignora las barras finales; en Windows ignora además mayúsculas y minúsculas y trata `/` como `\`.
  - `ProjectService::ensure_path_free` lo usa.

- [ ] **Step 1: Tests (fallan)**

Añadir al `mod tests` de `project_service.rs`:
```rust
    #[test]
    fn same_path_ignores_trailing_separators() {
        let base = std::env::temp_dir().join("demo");
        let with_slash = PathBuf::from(format!("{}{}", base.display(), std::path::MAIN_SEPARATOR));
        assert!(same_path(&base, &with_slash));
        assert!(!same_path(&base, &std::env::temp_dir().join("other")));
    }

    #[cfg(windows)]
    #[test]
    fn same_path_is_case_insensitive_on_windows() {
        assert!(same_path(Path::new(r"E:\Orchestator"), Path::new(r"e:\orchestator\")));
        assert!(same_path(Path::new(r"E:\a\b"), Path::new("E:/a/b")));
    }

    #[test]
    fn duplicate_path_with_trailing_separator_is_rejected() {
        let svc = service();
        svc.create(input("A", "same")).unwrap();
        let mut dup = input("B", "same");
        dup.path = PathBuf::from(format!("{}{}", dup.path.display(), std::path::MAIN_SEPARATOR));
        assert!(matches!(svc.create(dup), Err(CoreError::Validation(_))));
    }
```
Añade `use std::path::{Path, PathBuf};` al módulo de tests si falta. Ejecutar los tests: deben fallar al compilar.

- [ ] **Step 2: Implementación**

En `project_service.rs`, añadir `use std::path::Path;` y, al final, fuera del `impl`:
```rust
/// Igualdad de rutas de proyecto: sin separadores finales y, en Windows,
/// sin distinguir mayúsculas y tratando `/` como `\`.
pub fn same_path(a: &Path, b: &Path) -> bool {
    normalize(a) == normalize(b)
}

fn normalize(path: &Path) -> String {
    let text = path.to_string_lossy();
    let trimmed = text.trim_end_matches(['\\', '/']);
    if cfg!(windows) {
        trimmed.replace('/', "\\").to_lowercase()
    } else {
        trimmed.to_string()
    }
}
```
En `ensure_path_free`, sustituir `p.path == project.path` por `same_path(&p.path, &project.path)`.

- [ ] **Step 3: Verificar**

`cargo test -p orchestator-core` pasa. Clippy y fmt quedan limpios.

- [ ] **Step 4: Commit**
```bash
git add crates/core
git commit -m "fix(core): compare project paths ignoring case and trailing separators on Windows"
```

---

### Task 14: README y verificación completa

**Files:**
- Modify: `README.md`

- [ ] **Step 1: README**

En `README.md`:
- en la lista de "Arquitectura", añadir tras `crates/agent-generic`:
```markdown
- `crates/agent-claude-code` — Claude Code: `--session-id`/`--resume --fork-session`, lectura de transcripts y `pricing.toml`.
```
- añadir antes de "## Desarrollo":
```markdown
## Telemetría de agentes

- Los tokens de Claude Code salen de `~/.claude/projects/<carpeta>/<sesión>.jsonl` (más los subagentes)
  y se muestran en vivo en la pestaña y en el panel de métricas.
- El costo es un **equivalente estimado a precio de API**, calculado con
  `%APPDATA%/dev.orchestator.app/pricing.toml` (se crea la primera vez; edítalo para ajustar precios).
- Para que un agente nuevo reporte uso, su adaptador implementa `AgentAdapter::telemetry()`
  devolviendo un `TelemetrySource`. El núcleo no se modifica.
- Los eventos de dominio (`SessionStarted`, `SessionEnded`, `UsageRecorded`) se publican en
  `orchestator_core::events::EventBus`.
```

- [ ] **Step 2: Verificación completa**

Ejecutar y anotar los resultados con sus conteos:
- `cargo test --workspace`
- `cargo test -p orchestator-pty -- --test-threads=1`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo fmt --all --check`
- `pnpm -C app test`
- `pnpm -C app build`
- `pnpm -C app tauri build --debug --no-bundle`

Checklist manual para el usuario: el implementador no lo marca como hecho.
1. Abrir Claude Code en `E:\Orchestator` y enviar un mensaje. En ≤ 3 s aparece la línea "Entrada · Salida · Caché · $".
2. Comparar los totales de la sesión con la suma de `usage` de `~/.claude/projects/E--Orchestator/<id>.jsonl`, contando cada `message.id` una vez.
3. Salir de claude con `/exit`. Pulsar "Continuar conversación": `claude` recuerda la conversación y los tokens antiguos no se vuelven a sumar. En la tabla aparece ↻.
4. Cerrar la pestaña con ✕: en el Administrador de tareas no queda ningún `node.exe` ni `claude.exe` de esa sesión.
5. Con la app abierta, relanzar el ejecutable: se enfoca la ventana existente y no se abre una segunda.
6. Editar `pricing.toml` con un precio obvio y enviar un mensaje nuevo: el costo nuevo refleja el cambio.

- [ ] **Step 3: Commit**
```bash
git add README.md
git commit -m "docs: README telemetry section"
```
