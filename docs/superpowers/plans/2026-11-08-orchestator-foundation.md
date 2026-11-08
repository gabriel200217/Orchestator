# Orchestator Foundation (Plan 1: fases 1–4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** App de escritorio Tauri donde registras proyectos, abres varias terminales embebidas (shell o `claude`) por proyecto en pestañas, y se mide tiempo total y activo por sesión/proyecto.

**Architecture:** Workspace Cargo hexagonal. `orchestator-core` (dominio + puertos + servicios, sin IO ni Tauri) define traits; los crates adaptadores (`orchestator-sqlite`, `orchestator-pty`, `orchestator-agent-generic`) los implementan; `orchestator-app` (Tauri 2) es la raíz de composición y expone comandos + `Channel` a una UI React + xterm.js.

**Tech Stack:** Rust 1.92 (edition 2024), Tauri 2.12, rusqlite 0.41 (bundled), portable-pty 0.9, which 8, chrono 0.4, uuid 1, thiserror 2; React 19, Vite 8, TypeScript 5.9, @xterm/xterm 6, @tanstack/react-query 5, vitest 5, pnpm 10.

**Spec:** `docs/superpowers/specs/2026-11-08-orchestator-mvp-design.md`

**Fuera de este plan (planes siguientes):** Plan 2 — `agent-claude-code` (telemetría JSONL, pricing.toml) + `EventBus` + `AgentAdapter::telemetry` (método con impl por defecto `None`, no rompe adaptadores existentes). Plan 3 — `adapter-git` + snapshots. Plan 4 — tareas/hitos. Plan 5 — dashboard global.

## Global Constraints

- `orchestator-core` NO depende de Tauri, rusqlite, portable-pty, which ni de ningún crate de IO. Deps permitidas: `chrono`, `serde`, `thiserror`, `uuid`.
- Cada adaptador depende solo de `orchestator-core` (+ sus libs externas). Solo `orchestator-app` conoce a todos.
- Edition 2024, `resolver = "3"`. Todas las versiones de deps en `[workspace.dependencies]` del `Cargo.toml` raíz.
- Timestamps: `chrono::DateTime<Utc>`; en SQLite como INTEGER milisegundos epoch. `SystemClock` trunca a milisegundos.
- Serde de tipos expuestos a la UI: `#[serde(rename_all = "camelCase")]`; IDs serializados como string UUID.
- Umbral de inactividad por defecto: 5 minutos. Flush periódico: cada 30 s.
- IDs de agentes registrados: `"shell"` y `"claude-code"`.
- Textos de UI en español.
- Sin `React.StrictMode` (el doble montaje lanzaría dos PTYs).
- Commits: mensajes convencionales, terminados con la línea `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Verificación global antes de cerrar cada task de Rust: `cargo clippy --workspace --all-targets -- -D warnings` limpio.
- Si una versión exacta de npm/crate no resuelve, usar la última compatible de la misma mayor y anotarlo en el commit.

## File Structure

```
Cargo.toml                         workspace + versiones
.gitignore
crates/core/
  Cargo.toml
  src/lib.rs                       módulos + re-exports
  src/error.rs                     CoreError, CoreResult
  src/domain/{mod,ids,project,session}.rs
  src/ports/{mod,clock,repos,terminal,agent}.rs
  src/services/{mod,project_service,activity_tracker,session_service}.rs
  src/registry.rs                  AgentRegistry
  src/testing.rs                   fakes (feature "testing")
crates/adapter-sqlite/
  Cargo.toml, migrations/{001_projects,002_sessions}.sql
  src/{lib,db,time,projects,sessions}.rs
  tests/{projects,sessions}.rs
crates/adapter-pty/
  Cargo.toml, src/lib.rs, tests/spawn.rs
crates/agent-generic/
  Cargo.toml, src/lib.rs
app/                               frontend (layout estándar de Tauri)
  package.json, index.html, vite.config.ts, tsconfig.json, app-icon.svg
  src/main.tsx, src/App.tsx, src/styles.css, src/types.ts, src/api.ts
  src/format.ts, src/format.test.ts
  src/components/{ProjectSidebar,ProjectForm,ProjectView,TerminalTabs,TerminalPane,MetricsPanel,ProjectTimeBadge}.tsx
app/src-tauri/
  Cargo.toml, build.rs, tauri.conf.json, capabilities/default.json, icons/ (generados)
  src/main.rs, src/lib.rs          run(): setup, flush ticker, exit hook
  src/state.rs                     AppState::init (composición)
  src/commands.rs                  comandos Tauri
  src/term_sink.rs                 TermEvent + ChannelSink
  src/utf8_stream.rs               decodificador UTF-8 incremental
  src/periods.rs                   inicio de día/semana local
```

---

### Task 1: Workspace + dominio del núcleo

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `crates/core/Cargo.toml`, `crates/core/src/lib.rs`, `crates/core/src/error.rs`, `crates/core/src/domain/mod.rs`, `crates/core/src/domain/ids.rs`, `crates/core/src/domain/project.rs`, `crates/core/src/domain/session.rs`

**Interfaces:**
- Produces: `CoreError::{NotFound, Validation, Storage, Terminal, Agent}(String)`, `CoreResult<T>`; `ProjectId`, `SessionId` (`new()`, `Display`, `FromStr`, serde transparent); `Project { id, name, path: PathBuf, default_agent: String, tags: Vec<String>, created_at, archived }` con `Project::create(NewProject, DateTime<Utc>) -> CoreResult<Project>` y `validate()`; `NewProject { name, path, default_agent, tags }`; `Session { id, project_id, agent_id, started_at, ended_at: Option<_>, total_secs: i64, active_secs: i64, exit_code: Option<i32> }` con `Session::start(ProjectId, String, DateTime<Utc>)`; `ActivitySegment { start, end }` con `secs()`; `TimeTotals { total_secs, active_secs, sessions }`.

- [ ] **Step 1: Crear workspace y crate**

`Cargo.toml`:
```toml
[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.package]
version = "0.1.0"
edition = "2024"
license = "MIT"

[workspace.dependencies]
orchestator-core = { path = "crates/core" }
orchestator-sqlite = { path = "crates/adapter-sqlite" }
orchestator-pty = { path = "crates/adapter-pty" }
orchestator-agent-generic = { path = "crates/agent-generic" }
chrono = { version = "0.4.45", features = ["serde"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
uuid = { version = "1.29", features = ["v4", "serde"] }
rusqlite = { version = "0.41", features = ["bundled"] }
portable-pty = "0.9"
which = "8"
tempfile = "3"
tauri = { version = "2.12", features = [] }
tauri-build = { version = "2.7", features = [] }
```

`.gitignore`:
```
/target
/app/node_modules
/app/dist
/app/src-tauri/gen/schemas
```

`crates/core/Cargo.toml`:
```toml
[package]
name = "orchestator-core"
version.workspace = true
edition.workspace = true
license.workspace = true

[features]
testing = []

[dependencies]
chrono.workspace = true
serde.workspace = true
thiserror.workspace = true
uuid.workspace = true

[dev-dependencies]
serde_json.workspace = true
```

`crates/core/src/lib.rs`:
```rust
//! Núcleo de Orchestator: dominio, puertos (traits) y casos de uso. Sin IO.
pub mod domain;
pub mod error;

pub use error::{CoreError, CoreResult};
```

`crates/core/src/error.rs`:
```rust
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    #[error("no encontrado: {0}")]
    NotFound(String),
    #[error("validación: {0}")]
    Validation(String),
    #[error("almacenamiento: {0}")]
    Storage(String),
    #[error("terminal: {0}")]
    Terminal(String),
    #[error("agente: {0}")]
    Agent(String),
}

pub type CoreResult<T> = Result<T, CoreError>;
```

`crates/core/src/domain/mod.rs`:
```rust
mod ids;
mod project;
mod session;

pub use ids::*;
pub use project::*;
pub use session::*;
```

`crates/core/src/domain/ids.rs`:
```rust
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CoreError;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl FromStr for $name {
            type Err = CoreError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Uuid::parse_str(s)
                    .map(Self)
                    .map_err(|e| CoreError::Validation(format!("id inválido '{s}': {e}")))
            }
        }
    };
}

id_type!(ProjectId);
id_type!(SessionId);
```

- [ ] **Step 2: Escribir los tests de dominio (fallan: tipos no existen)**

Al final de `crates/core/src/domain/project.rs` (el archivo empieza solo con este bloque de tests por ahora):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn input(name: &str) -> NewProject {
        NewProject {
            name: name.into(),
            path: std::env::temp_dir().join("demo"),
            default_agent: "shell".into(),
            tags: vec![" Rust ".into(), "rust".into(), "".into(), "CLI".into()],
        }
    }

    #[test]
    fn create_trims_and_normalizes() {
        let now = Utc::now();
        let p = Project::create(input("  Demo "), now).unwrap();
        assert_eq!(p.name, "Demo");
        assert_eq!(p.tags, vec!["cli", "rust"]);
        assert!(!p.archived);
        assert_eq!(p.created_at, now);
    }

    #[test]
    fn empty_name_rejected() {
        assert!(matches!(
            Project::create(input("   "), Utc::now()),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn relative_path_rejected() {
        let mut i = input("x");
        i.path = PathBuf::from("relative/dir");
        assert!(matches!(Project::create(i, Utc::now()), Err(CoreError::Validation(_))));
    }

    #[test]
    fn empty_agent_rejected() {
        let mut i = input("x");
        i.default_agent = "  ".into();
        assert!(matches!(Project::create(i, Utc::now()), Err(CoreError::Validation(_))));
    }

    #[test]
    fn ids_roundtrip_through_string() {
        let id = ProjectId::new();
        let parsed: ProjectId = id.to_string().parse().unwrap();
        assert_eq!(id, parsed);
        assert!("nope".parse::<ProjectId>().is_err());
    }

    #[test]
    fn serializes_camel_case() {
        let p = Project::create(input("Demo"), Utc::now()).unwrap();
        let v = serde_json::to_value(&p).unwrap();
        assert!(v.get("defaultAgent").is_some());
        assert!(v.get("createdAt").is_some());
        assert!(v.get("id").unwrap().is_string());
    }
}
```

Al final de `crates/core/src/domain/session.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};

    #[test]
    fn start_initialises_counters() {
        let now = Utc::now();
        let pid = ProjectId::new();
        let s = Session::start(pid, "shell".into(), now);
        assert_eq!(s.project_id, pid);
        assert_eq!(s.agent_id, "shell");
        assert_eq!(s.started_at, now);
        assert_eq!(s.ended_at, None);
        assert_eq!((s.total_secs, s.active_secs, s.exit_code), (0, 0, None));
    }

    #[test]
    fn segment_secs() {
        let t = Utc::now();
        let seg = ActivitySegment { start: t, end: t + Duration::seconds(90) };
        assert_eq!(seg.secs(), 90);
    }
}
```

- [ ] **Step 3: Ejecutar para verificar que fallan**

Run: `cargo test -p orchestator-core`
Expected: FAIL de compilación (`cannot find type Project`, `Session`, …).

- [ ] **Step 4: Implementar el dominio**

Encima del bloque de tests de `crates/core/src/domain/project.rs`:
```rust
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::ProjectId;
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub path: PathBuf,
    pub default_agent: String,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProject {
    pub name: String,
    pub path: PathBuf,
    pub default_agent: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Project {
    pub fn create(input: NewProject, now: DateTime<Utc>) -> CoreResult<Self> {
        let project = Self {
            id: ProjectId::new(),
            name: input.name.trim().to_string(),
            path: input.path,
            default_agent: input.default_agent.trim().to_string(),
            tags: normalize_tags(input.tags),
            created_at: now,
            archived: false,
        };
        project.validate()?;
        Ok(project)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation("el nombre del proyecto no puede estar vacío".into()));
        }
        if !self.path.is_absolute() {
            return Err(CoreError::Validation(format!(
                "la ruta del proyecto debe ser absoluta: {}",
                self.path.display()
            )));
        }
        if self.default_agent.trim().is_empty() {
            return Err(CoreError::Validation("el agente por defecto no puede estar vacío".into()));
        }
        Ok(())
    }
}

pub(crate) fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    out.sort();
    out.dedup();
    out
}
```

Encima del bloque de tests de `crates/core/src/domain/session.rs`:
```rust
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{ProjectId, SessionId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: SessionId,
    pub project_id: ProjectId,
    pub agent_id: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub total_secs: i64,
    pub active_secs: i64,
    pub exit_code: Option<i32>,
}

impl Session {
    pub fn start(project_id: ProjectId, agent_id: String, now: DateTime<Utc>) -> Self {
        Self {
            id: SessionId::new(),
            project_id,
            agent_id,
            started_at: now,
            ended_at: None,
            total_secs: 0,
            active_secs: 0,
            exit_code: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivitySegment {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

impl ActivitySegment {
    pub fn secs(&self) -> i64 {
        (self.end - self.start).num_seconds()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeTotals {
    pub total_secs: i64,
    pub active_secs: i64,
    pub sessions: i64,
}
```

- [ ] **Step 5: Ejecutar tests**

Run: `cargo test -p orchestator-core` → Expected: 8 tests PASS.
Run: `cargo clippy --workspace --all-targets -- -D warnings` → sin warnings.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml .gitignore crates/core
git commit -m "feat(core): workspace and domain types (Project, Session, ids)"
```

---

### Task 2: Puertos de repositorio/reloj + ProjectService

**Files:**
- Create: `crates/core/src/ports/mod.rs`, `crates/core/src/ports/clock.rs`, `crates/core/src/ports/repos.rs`, `crates/core/src/services/mod.rs`, `crates/core/src/services/project_service.rs`, `crates/core/src/testing.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Consumes: Task 1 domain types.
- Produces: `trait Clock { fn now(&self) -> DateTime<Utc> }`, `SystemClock`; `trait ProjectRepo { insert(&Project), update(&Project) /*NotFound si no existe*/, get(&ProjectId) -> CoreResult<Option<Project>>, list(include_archived: bool) -> CoreResult<Vec<Project>> /*orden por nombre sin mayúsculas*/ }`; `ProjectService::new(Arc<dyn ProjectRepo>, Arc<dyn Clock>)` con `create(NewProject)`, `update(Project)`, `archive(&ProjectId)`, `get(&ProjectId)`, `list(bool)`; `testing::{FakeClock, InMemoryProjectRepo}`.

- [ ] **Step 1: Escribir puertos y fakes**

`crates/core/src/ports/clock.rs`:
```rust
use chrono::{DateTime, SubsecRound, Utc};

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

/// Reloj real. Trunca a milisegundos para que los valores sobrevivan
/// intactos el roundtrip por SQLite (que guarda epoch ms).
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now().trunc_subsecs(3)
    }
}
```

`crates/core/src/ports/repos.rs`:
```rust
use crate::CoreResult;
use crate::domain::{Project, ProjectId};

pub trait ProjectRepo: Send + Sync {
    fn insert(&self, project: &Project) -> CoreResult<()>;
    /// Devuelve `CoreError::NotFound` si el id no existe.
    fn update(&self, project: &Project) -> CoreResult<()>;
    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>>;
    /// Ordenados por nombre, sin distinguir mayúsculas.
    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>>;
}
```

`crates/core/src/ports/mod.rs`:
```rust
mod clock;
mod repos;

pub use clock::*;
pub use repos::*;
```

`crates/core/src/testing.rs`:
```rust
//! Fakes en memoria para tests (de este crate y de otros, vía feature "testing").
use std::sync::Mutex;

use chrono::{DateTime, Duration, Utc};

use crate::domain::{Project, ProjectId};
use crate::ports::{Clock, ProjectRepo};
use crate::{CoreError, CoreResult};

pub struct FakeClock {
    now: Mutex<DateTime<Utc>>,
}

impl FakeClock {
    pub fn new(now: DateTime<Utc>) -> Self {
        Self { now: Mutex::new(now) }
    }
    pub fn advance(&self, secs: i64) {
        *self.now.lock().unwrap() += Duration::seconds(secs);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

#[derive(Default)]
pub struct InMemoryProjectRepo {
    items: Mutex<Vec<Project>>,
}

impl ProjectRepo for InMemoryProjectRepo {
    fn insert(&self, project: &Project) -> CoreResult<()> {
        self.items.lock().unwrap().push(project.clone());
        Ok(())
    }
    fn update(&self, project: &Project) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|p| p.id == project.id)
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", project.id)))?;
        *slot = project.clone();
        Ok(())
    }
    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>> {
        Ok(self.items.lock().unwrap().iter().find(|p| &p.id == id).cloned())
    }
    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>> {
        let mut out: Vec<Project> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|p| include_archived || !p.archived)
            .cloned()
            .collect();
        out.sort_by_key(|p| p.name.to_lowercase());
        Ok(out)
    }
}
```

`crates/core/src/lib.rs`:
```rust
//! Núcleo de Orchestator: dominio, puertos (traits) y casos de uso. Sin IO.
pub mod domain;
pub mod error;
pub mod ports;
pub mod services;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::{CoreError, CoreResult};
```

`crates/core/src/services/mod.rs`:
```rust
mod project_service;

pub use project_service::*;
```

- [ ] **Step 2: Escribir tests de ProjectService (fallan)**

`crates/core/src/services/project_service.rs` (por ahora solo tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeClock, InMemoryProjectRepo};
    use chrono::Utc;

    fn service() -> ProjectService {
        ProjectService::new(
            Arc::new(InMemoryProjectRepo::default()),
            Arc::new(FakeClock::new(Utc::now())),
        )
    }

    fn input(name: &str, dir: &str) -> NewProject {
        NewProject {
            name: name.into(),
            path: std::env::temp_dir().join(dir),
            default_agent: "shell".into(),
            tags: vec![],
        }
    }

    #[test]
    fn create_persists_and_lists() {
        let svc = service();
        let p = svc.create(input("Beta", "b")).unwrap();
        svc.create(input("alpha", "a")).unwrap();
        let names: Vec<String> = svc.list(false).unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, vec!["alpha", "Beta"]);
        assert_eq!(svc.get(&p.id).unwrap(), p);
    }

    #[test]
    fn duplicate_active_path_rejected() {
        let svc = service();
        svc.create(input("A", "same")).unwrap();
        assert!(matches!(svc.create(input("B", "same")), Err(CoreError::Validation(_))));
    }

    #[test]
    fn archived_path_can_be_reused() {
        let svc = service();
        let a = svc.create(input("A", "same")).unwrap();
        svc.archive(&a.id).unwrap();
        assert!(svc.create(input("B", "same")).is_ok());
    }

    #[test]
    fn update_keeps_created_at_and_validates() {
        let svc = service();
        let p = svc.create(input("A", "a")).unwrap();
        let mut changed = p.clone();
        changed.name = "Renamed".into();
        changed.created_at = Utc::now() + chrono::Duration::days(1);
        let saved = svc.update(changed).unwrap();
        assert_eq!(saved.name, "Renamed");
        assert_eq!(saved.created_at, p.created_at);

        let mut bad = saved.clone();
        bad.name = " ".into();
        assert!(matches!(svc.update(bad), Err(CoreError::Validation(_))));
    }

    #[test]
    fn update_unknown_is_not_found() {
        let svc = service();
        let p = Project::create(input("A", "a"), Utc::now()).unwrap();
        assert!(matches!(svc.update(p), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn update_normalizes_tags() {
        let svc = service();
        let mut p = svc.create(input("A", "a")).unwrap();
        p.tags = vec![" Web".into(), "web".into()];
        assert_eq!(svc.update(p).unwrap().tags, vec!["web"]);
    }

    #[test]
    fn archive_hides_from_default_list() {
        let svc = service();
        let p = svc.create(input("A", "a")).unwrap();
        svc.archive(&p.id).unwrap();
        assert!(svc.list(false).unwrap().is_empty());
        assert_eq!(svc.list(true).unwrap().len(), 1);
    }
}
```

- [ ] **Step 3: Verificar que fallan**

Run: `cargo test -p orchestator-core project_service`
Expected: FAIL de compilación (`ProjectService` no existe).

- [ ] **Step 4: Implementar ProjectService**

Encima de los tests en `crates/core/src/services/project_service.rs`:
```rust
use std::sync::Arc;

use crate::domain::{NewProject, Project, ProjectId, normalize_tags};
use crate::ports::{Clock, ProjectRepo};
use crate::{CoreError, CoreResult};

pub struct ProjectService {
    repo: Arc<dyn ProjectRepo>,
    clock: Arc<dyn Clock>,
}

impl ProjectService {
    pub fn new(repo: Arc<dyn ProjectRepo>, clock: Arc<dyn Clock>) -> Self {
        Self { repo, clock }
    }

    pub fn create(&self, input: NewProject) -> CoreResult<Project> {
        let project = Project::create(input, self.clock.now())?;
        self.ensure_path_free(&project)?;
        self.repo.insert(&project)?;
        Ok(project)
    }

    pub fn update(&self, project: Project) -> CoreResult<Project> {
        let existing = self.get(&project.id)?;
        let project = Project {
            name: project.name.trim().to_string(),
            default_agent: project.default_agent.trim().to_string(),
            tags: normalize_tags(project.tags),
            created_at: existing.created_at,
            ..project
        };
        project.validate()?;
        self.ensure_path_free(&project)?;
        self.repo.update(&project)?;
        Ok(project)
    }

    pub fn archive(&self, id: &ProjectId) -> CoreResult<()> {
        let mut project = self.get(id)?;
        project.archived = true;
        self.repo.update(&project)
    }

    pub fn get(&self, id: &ProjectId) -> CoreResult<Project> {
        self.repo
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {id}")))
    }

    pub fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>> {
        self.repo.list(include_archived)
    }

    fn ensure_path_free(&self, project: &Project) -> CoreResult<()> {
        let taken = self
            .repo
            .list(false)?
            .into_iter()
            .any(|p| p.id != project.id && p.path == project.path);
        if taken {
            return Err(CoreError::Validation(format!(
                "ya existe un proyecto activo en {}",
                project.path.display()
            )));
        }
        Ok(())
    }
}
```

- [ ] **Step 5: Ejecutar tests**

Run: `cargo test -p orchestator-core` → Expected: todos PASS (8 + 7).
Run: `cargo clippy --workspace --all-targets -- -D warnings` → limpio.

- [ ] **Step 6: Commit**

```bash
git add crates/core
git commit -m "feat(core): repository/clock ports and ProjectService"
```

---

### Task 3: Adaptador SQLite — Db, migraciones y SqliteProjectRepo

**Files:**
- Create: `crates/adapter-sqlite/Cargo.toml`, `crates/adapter-sqlite/migrations/001_projects.sql`, `crates/adapter-sqlite/src/lib.rs`, `crates/adapter-sqlite/src/db.rs`, `crates/adapter-sqlite/src/time.rs`, `crates/adapter-sqlite/src/projects.rs`
- Test: `crates/adapter-sqlite/tests/projects.rs`

**Interfaces:**
- Consumes: `ProjectRepo`, `Project`, `CoreError`.
- Produces: `Db::open(&Path) -> CoreResult<Arc<Db>>`, `Db::open_in_memory() -> CoreResult<Arc<Db>>`, `Db::schema_version() -> CoreResult<i64>`, `orchestator_sqlite::latest_version() -> i64`; `SqliteProjectRepo::new(Arc<Db>)` implementa `ProjectRepo`. Internos de crate: `Db::conn()`, `storage(e)`, `conv_err(idx, e)`, `time::{to_ms, from_ms}`.

- [ ] **Step 1: Crear crate y migración**

`crates/adapter-sqlite/Cargo.toml`:
```toml
[package]
name = "orchestator-sqlite"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
orchestator-core.workspace = true
rusqlite.workspace = true
chrono.workspace = true
serde_json.workspace = true

[dev-dependencies]
tempfile.workspace = true
```

`crates/adapter-sqlite/migrations/001_projects.sql`:
```sql
CREATE TABLE projects (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL,
    path          TEXT NOT NULL,
    default_agent TEXT NOT NULL,
    tags          TEXT NOT NULL DEFAULT '[]',
    created_at    INTEGER NOT NULL,
    archived      INTEGER NOT NULL DEFAULT 0
);
```

- [ ] **Step 2: Escribir tests de integración (fallan)**

`crates/adapter-sqlite/tests/projects.rs`:
```rust
use chrono::{TimeZone, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{NewProject, Project};
use orchestator_core::ports::ProjectRepo;
use orchestator_sqlite::{Db, SqliteProjectRepo, latest_version};

fn project(name: &str, dir: &str) -> Project {
    let at = Utc.with_ymd_and_hms(2026, 11, 8, 10, 0, 0).unwrap();
    Project::create(
        NewProject {
            name: name.into(),
            path: std::env::temp_dir().join(dir),
            default_agent: "shell".into(),
            tags: vec!["rust".into(), "cli".into()],
        },
        at,
    )
    .unwrap()
}

#[test]
fn migrations_set_schema_version() {
    let db = Db::open_in_memory().unwrap();
    assert_eq!(db.schema_version().unwrap(), latest_version());
}

#[test]
fn insert_get_roundtrip() {
    let repo = SqliteProjectRepo::new(Db::open_in_memory().unwrap());
    let p = project("Demo", "demo");
    repo.insert(&p).unwrap();
    assert_eq!(repo.get(&p.id).unwrap(), Some(p));
}

#[test]
fn list_orders_by_name_and_filters_archived() {
    let repo = SqliteProjectRepo::new(Db::open_in_memory().unwrap());
    let mut b = project("beta", "b");
    repo.insert(&project("Alpha", "a")).unwrap();
    repo.insert(&b).unwrap();
    repo.insert(&project("Gamma", "g")).unwrap();
    b.archived = true;
    repo.update(&b).unwrap();

    let names = |v: Vec<Project>| v.into_iter().map(|p| p.name).collect::<Vec<_>>();
    assert_eq!(names(repo.list(false).unwrap()), vec!["Alpha", "Gamma"]);
    assert_eq!(names(repo.list(true).unwrap()), vec!["Alpha", "beta", "Gamma"]);
}

#[test]
fn update_unknown_is_not_found() {
    let repo = SqliteProjectRepo::new(Db::open_in_memory().unwrap());
    assert!(matches!(repo.update(&project("X", "x")), Err(CoreError::NotFound(_))));
}

#[test]
fn file_db_persists_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    let p = project("Demo", "demo");
    {
        let repo = SqliteProjectRepo::new(Db::open(&path).unwrap());
        repo.insert(&p).unwrap();
    }
    let db = Db::open(&path).unwrap();
    assert_eq!(db.schema_version().unwrap(), latest_version());
    assert_eq!(SqliteProjectRepo::new(db).get(&p.id).unwrap(), Some(p));
}
```

- [ ] **Step 3: Verificar que fallan**

Run: `cargo test -p orchestator-sqlite` → Expected: FAIL de compilación (no existe `Db`).

- [ ] **Step 4: Implementar**

`crates/adapter-sqlite/src/lib.rs`:
```rust
//! Adaptador de persistencia SQLite para los repositorios del núcleo.
mod db;
mod projects;
mod time;

pub use db::{Db, latest_version};
pub use projects::SqliteProjectRepo;
```

`crates/adapter-sqlite/src/db.rs`:
```rust
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use orchestator_core::{CoreError, CoreResult};
use rusqlite::Connection;

/// Migraciones en orden. El índice + 1 es el `user_version` resultante.
const MIGRATIONS: &[&str] = &[include_str!("../migrations/001_projects.sql")];

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &Path) -> CoreResult<Arc<Self>> {
        let conn = Connection::open(path).map_err(storage)?;
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))
            .map_err(storage)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> CoreResult<Arc<Self>> {
        Self::init(Connection::open_in_memory().map_err(storage)?)
    }

    fn init(mut conn: Connection) -> CoreResult<Arc<Self>> {
        conn.pragma_update(None, "foreign_keys", "ON").map_err(storage)?;
        migrate(&mut conn)?;
        Ok(Arc::new(Self { conn: Mutex::new(conn) }))
    }

    pub fn schema_version(&self) -> CoreResult<i64> {
        self.conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(storage)
    }

    pub(crate) fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().expect("sqlite mutex poisoned")
    }
}

pub fn latest_version() -> i64 {
    MIGRATIONS.len() as i64
}

fn migrate(conn: &mut Connection) -> CoreResult<()> {
    let current: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(storage)?;
    for (idx, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction().map_err(storage)?;
        tx.execute_batch(sql).map_err(storage)?;
        tx.pragma_update(None, "user_version", (idx + 1) as i64)
            .map_err(storage)?;
        tx.commit().map_err(storage)?;
    }
    Ok(())
}

pub(crate) fn storage(e: impl std::fmt::Display) -> CoreError {
    CoreError::Storage(e.to_string())
}

pub(crate) fn conv_err<E>(idx: usize, e: E) -> rusqlite::Error
where
    E: std::error::Error + Send + Sync + 'static,
{
    rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e))
}
```

`crates/adapter-sqlite/src/time.rs`:
```rust
use chrono::{DateTime, Utc};

pub(crate) fn to_ms(t: DateTime<Utc>) -> i64 {
    t.timestamp_millis()
}

pub(crate) fn from_ms(ms: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(ms).unwrap_or_default()
}
```

`crates/adapter-sqlite/src/projects.rs`:
```rust
use std::path::PathBuf;
use std::sync::Arc;

use orchestator_core::domain::{Project, ProjectId};
use orchestator_core::ports::ProjectRepo;
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

const COLS: &str = "id, name, path, default_agent, tags, created_at, archived";

pub struct SqliteProjectRepo {
    db: Arc<Db>,
}

impl SqliteProjectRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_project(r: &Row<'_>) -> rusqlite::Result<Project> {
    let id: String = r.get(0)?;
    let path: String = r.get(2)?;
    let tags: String = r.get(4)?;
    Ok(Project {
        id: id.parse().map_err(|e| conv_err(0, e))?,
        name: r.get(1)?,
        path: PathBuf::from(path),
        default_agent: r.get(3)?,
        tags: serde_json::from_str(&tags).map_err(|e| conv_err(4, e))?,
        created_at: from_ms(r.get(5)?),
        archived: r.get(6)?,
    })
}

impl ProjectRepo for SqliteProjectRepo {
    fn insert(&self, p: &Project) -> CoreResult<()> {
        let tags = serde_json::to_string(&p.tags).map_err(storage)?;
        self.db
            .conn()
            .execute(
                &format!("INSERT INTO projects ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"),
                params![
                    p.id.to_string(),
                    p.name,
                    p.path.to_string_lossy().into_owned(),
                    p.default_agent,
                    tags,
                    to_ms(p.created_at),
                    p.archived
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, p: &Project) -> CoreResult<()> {
        let tags = serde_json::to_string(&p.tags).map_err(storage)?;
        let changed = self
            .db
            .conn()
            .execute(
                "UPDATE projects SET name = ?2, path = ?3, default_agent = ?4, tags = ?5, archived = ?6 WHERE id = ?1",
                params![
                    p.id.to_string(),
                    p.name,
                    p.path.to_string_lossy().into_owned(),
                    p.default_agent,
                    tags,
                    p.archived
                ],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("proyecto {}", p.id)));
        }
        Ok(())
    }

    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {COLS} FROM projects WHERE id = ?1"),
                [id.to_string()],
                row_to_project,
            )
            .optional()
            .map_err(storage)
    }

    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM projects WHERE (?1 OR archived = 0) ORDER BY name COLLATE NOCASE"
            ))
            .map_err(storage)?;
        let projects = stmt
            .query_map([include_archived], row_to_project)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(projects)
    }
}
```

- [ ] **Step 5: Ejecutar tests**

Run: `cargo test -p orchestator-sqlite` → Expected: 5 PASS.
Run: `cargo clippy --workspace --all-targets -- -D warnings` → limpio.

- [ ] **Step 6: Commit**

```bash
git add crates/adapter-sqlite
git commit -m "feat(sqlite): Db with migrations and SqliteProjectRepo"
```

---

### Task 4: ActivityTracker (tiempo activo)

**Files:**
- Create: `crates/core/src/services/activity_tracker.rs`
- Modify: `crates/core/src/services/mod.rs`

**Interfaces:**
- Produces: `ActivityTracker::new(idle: chrono::Duration)`, `record(&mut self, at: DateTime<Utc>)`, `segments(&self) -> &[ActivitySegment]`, `active_secs(&self) -> i64`. Regla: un evento a ≤ `idle` del final del último segmento lo extiende; si no, abre un segmento nuevo; eventos ≤ final del último segmento se ignoran.

- [ ] **Step 1: Escribir tests (fallan)**

`crates/core/src/services/activity_tracker.rs` (solo tests por ahora):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone, Utc};

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap()
    }
    fn at(secs: i64) -> DateTime<Utc> {
        t0() + Duration::seconds(secs)
    }
    fn tracker() -> ActivityTracker {
        ActivityTracker::new(Duration::minutes(5))
    }

    #[test]
    fn empty_is_zero() {
        assert_eq!(tracker().active_secs(), 0);
        assert!(tracker().segments().is_empty());
    }

    #[test]
    fn close_events_merge_into_one_segment() {
        let mut t = tracker();
        for s in [0, 60, 120] {
            t.record(at(s));
        }
        assert_eq!(t.segments().len(), 1);
        assert_eq!(t.active_secs(), 120);
    }

    #[test]
    fn gap_over_idle_splits_segments() {
        let mut t = tracker();
        t.record(at(0));
        t.record(at(60));
        t.record(at(60 + 6 * 60));
        t.record(at(60 + 6 * 60 + 30));
        assert_eq!(t.segments().len(), 2);
        assert_eq!(t.active_secs(), 90);
    }

    #[test]
    fn gap_exactly_idle_still_merges() {
        let mut t = tracker();
        t.record(at(0));
        t.record(at(300));
        assert_eq!(t.segments().len(), 1);
        assert_eq!(t.active_secs(), 300);
    }

    #[test]
    fn out_of_order_events_are_ignored() {
        let mut t = tracker();
        t.record(at(100));
        t.record(at(50));
        t.record(at(100));
        assert_eq!(t.segments(), &[ActivitySegment { start: at(100), end: at(100) }]);
    }
}
```

`crates/core/src/services/mod.rs`:
```rust
mod activity_tracker;
mod project_service;

pub use activity_tracker::*;
pub use project_service::*;
```

- [ ] **Step 2: Verificar que fallan**

Run: `cargo test -p orchestator-core activity_tracker` → FAIL de compilación.

- [ ] **Step 3: Implementar**

Encima de los tests:
```rust
use chrono::{DateTime, Duration, Utc};

use crate::domain::ActivitySegment;

/// Convierte una secuencia de heartbeats (input/output) en segmentos de
/// actividad. Huecos mayores que `idle` parten el segmento. Puro: no lee el reloj.
#[derive(Debug, Clone)]
pub struct ActivityTracker {
    idle: Duration,
    segments: Vec<ActivitySegment>,
}

impl ActivityTracker {
    pub fn new(idle: Duration) -> Self {
        Self { idle, segments: Vec::new() }
    }

    pub fn record(&mut self, at: DateTime<Utc>) {
        if let Some(last) = self.segments.last_mut() {
            if at <= last.end {
                return;
            }
            if at - last.end <= self.idle {
                last.end = at;
                return;
            }
        }
        self.segments.push(ActivitySegment { start: at, end: at });
    }

    pub fn segments(&self) -> &[ActivitySegment] {
        &self.segments
    }

    pub fn active_secs(&self) -> i64 {
        self.segments.iter().map(ActivitySegment::secs).sum()
    }
}
```

- [ ] **Step 4: Ejecutar tests**

Run: `cargo test -p orchestator-core` → todos PASS. Clippy limpio.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat(core): ActivityTracker for active-time segments"
```

---

### Task 5: Puertos de terminal y agente, AgentRegistry y agent-generic

**Files:**
- Create: `crates/core/src/ports/terminal.rs`, `crates/core/src/ports/agent.rs`, `crates/core/src/registry.rs`, `crates/agent-generic/Cargo.toml`, `crates/agent-generic/src/lib.rs`
- Modify: `crates/core/src/ports/mod.rs`, `crates/core/src/lib.rs`, `crates/core/src/testing.rs`

**Interfaces:**
- Produces (core): `CommandSpec { program: String, args: Vec<String>, cwd: PathBuf, env: Vec<(String, String)> }`; `PtySize { cols: u16, rows: u16 }`; `trait PtyHandle { write(&[u8]), resize(PtySize), kill() }`; `trait OutputSink { on_output(&[u8]), on_exit(Option<i32>) }`; `trait PtySpawner { spawn(&CommandSpec, PtySize, Arc<dyn OutputSink>) -> CoreResult<Box<dyn PtyHandle>> }`; `trait AgentAdapter { id() -> &str, name() -> &str, command(&Project) -> CoreResult<CommandSpec> }`; `AgentInfo { id, name }`; `AgentRegistry::{new, register(Arc<dyn AgentAdapter>) -> CoreResult<()>, get(&str) -> Option<Arc<dyn AgentAdapter>>, list() -> Vec<AgentInfo>}`; `testing::StaticAgent::new(id, program)`.
- Produces (agent-generic): `CommandAgent::new(id, name, program, args: Vec<String>)`, `CommandAgent::default_shell()` (id `"shell"`).

- [ ] **Step 1: Escribir puertos**

`crates/core/src/ports/terminal.rs`:
```rust
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::CoreResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
}

pub trait PtyHandle: Send + Sync {
    fn write(&self, data: &[u8]) -> CoreResult<()>;
    fn resize(&self, size: PtySize) -> CoreResult<()>;
    fn kill(&self) -> CoreResult<()>;
}

/// Receptor de la salida de un proceso.
/// Contrato: las implementaciones de `PtySpawner` NO deben invocar estos
/// métodos de forma síncrona dentro de `spawn()`; solo desde otro hilo.
pub trait OutputSink: Send + Sync {
    fn on_output(&self, data: &[u8]);
    fn on_exit(&self, code: Option<i32>);
}

pub trait PtySpawner: Send + Sync {
    fn spawn(
        &self,
        spec: &CommandSpec,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Box<dyn PtyHandle>>;
}
```

`crates/core/src/ports/agent.rs`:
```rust
use serde::{Deserialize, Serialize};

use crate::CoreResult;
use crate::domain::Project;
use crate::ports::CommandSpec;

/// Punto de extensión: cada agente (Claude Code, shell, Codex…) es un adaptador.
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    /// Construye el comando a lanzar para `project`. Debe fallar con
    /// `CoreError::Agent` si el ejecutable no existe.
    fn command(&self, project: &Project) -> CoreResult<CommandSpec>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
}
```

`crates/core/src/ports/mod.rs`:
```rust
mod agent;
mod clock;
mod repos;
mod terminal;

pub use agent::*;
pub use clock::*;
pub use repos::*;
pub use terminal::*;
```

En `crates/core/src/lib.rs` añadir `pub mod registry;` tras `pub mod ports;`.

Añadir al final de `crates/core/src/testing.rs`:
```rust
use crate::ports::{AgentAdapter, CommandSpec};

/// Agente que devuelve siempre `program` sin tocar el sistema de archivos.
pub struct StaticAgent {
    pub id: String,
    pub program: String,
}

impl StaticAgent {
    pub fn new(id: &str, program: &str) -> Self {
        Self { id: id.into(), program: program.into() }
    }
}

impl AgentAdapter for StaticAgent {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.id
    }
    fn command(&self, project: &Project) -> CoreResult<CommandSpec> {
        Ok(CommandSpec {
            program: self.program.clone(),
            args: vec![],
            cwd: project.path.clone(),
            env: vec![],
        })
    }
}
```

- [ ] **Step 2: Tests del registry (fallan)**

`crates/core/src/registry.rs` (solo tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::StaticAgent;

    #[test]
    fn register_get_and_list_in_order() {
        let mut r = AgentRegistry::new();
        r.register(Arc::new(StaticAgent::new("shell", "sh"))).unwrap();
        r.register(Arc::new(StaticAgent::new("claude-code", "claude"))).unwrap();
        assert_eq!(r.get("claude-code").unwrap().id(), "claude-code");
        assert!(r.get("nope").is_none());
        let ids: Vec<String> = r.list().into_iter().map(|a| a.id).collect();
        assert_eq!(ids, vec!["shell", "claude-code"]);
    }

    #[test]
    fn duplicate_id_rejected() {
        let mut r = AgentRegistry::new();
        r.register(Arc::new(StaticAgent::new("shell", "sh"))).unwrap();
        assert!(matches!(
            r.register(Arc::new(StaticAgent::new("shell", "bash"))),
            Err(CoreError::Validation(_))
        ));
    }
}
```

Run: `cargo test -p orchestator-core registry` → FAIL de compilación.

- [ ] **Step 3: Implementar el registry**

Encima de los tests de `crates/core/src/registry.rs`:
```rust
use std::sync::Arc;

use crate::ports::{AgentAdapter, AgentInfo};
use crate::{CoreError, CoreResult};

/// Registro de agentes disponibles. La raíz de composición registra
/// adaptadores; el núcleo solo los consulta por id.
#[derive(Default)]
pub struct AgentRegistry {
    agents: Vec<Arc<dyn AgentAdapter>>,
}

impl AgentRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, agent: Arc<dyn AgentAdapter>) -> CoreResult<()> {
        if self.get(agent.id()).is_some() {
            return Err(CoreError::Validation(format!(
                "el agente '{}' ya está registrado",
                agent.id()
            )));
        }
        self.agents.push(agent);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn AgentAdapter>> {
        self.agents.iter().find(|a| a.id() == id).cloned()
    }

    pub fn list(&self) -> Vec<AgentInfo> {
        self.agents
            .iter()
            .map(|a| AgentInfo { id: a.id().to_string(), name: a.name().to_string() })
            .collect()
    }
}
```

Run: `cargo test -p orchestator-core` → PASS.

- [ ] **Step 4: Crate agent-generic con tests (fallan)**

`crates/agent-generic/Cargo.toml`:
```toml
[package]
name = "orchestator-agent-generic"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
orchestator-core.workspace = true
which.workspace = true

[dev-dependencies]
chrono.workspace = true
tempfile.workspace = true
```

`crates/agent-generic/src/lib.rs` (solo tests por ahora):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use orchestator_core::domain::NewProject;
    use std::path::{Path, PathBuf};

    fn project_at(path: PathBuf) -> Project {
        Project::create(
            NewProject { name: "p".into(), path, default_agent: "shell".into(), tags: vec![] },
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn resolves_program_and_uses_project_dir() {
        let dir = tempfile::tempdir().unwrap();
        let agent = CommandAgent::new("cargo", "Cargo", "cargo", vec!["--version".into()]);
        let spec = agent.command(&project_at(dir.path().to_path_buf())).unwrap();
        assert!(Path::new(&spec.program).is_absolute());
        assert_eq!(spec.args, vec!["--version"]);
        assert_eq!(spec.cwd, dir.path());
    }

    #[test]
    fn missing_program_is_agent_error() {
        let dir = tempfile::tempdir().unwrap();
        let agent = CommandAgent::new("x", "X", "definitely-not-a-real-binary-orch", vec![]);
        assert!(matches!(
            agent.command(&project_at(dir.path().to_path_buf())),
            Err(CoreError::Agent(_))
        ));
    }

    #[test]
    fn missing_project_dir_is_validation_error() {
        let agent = CommandAgent::new("cargo", "Cargo", "cargo", vec![]);
        let missing = std::env::temp_dir().join("orchestator-missing-dir-7f3a");
        assert!(matches!(agent.command(&project_at(missing)), Err(CoreError::Validation(_))));
    }

    #[test]
    fn default_shell_is_registered_as_shell() {
        let shell = CommandAgent::default_shell();
        assert_eq!(shell.id(), "shell");
        assert_eq!(shell.name(), "Shell");
    }
}
```

Run: `cargo test -p orchestator-agent-generic` → FAIL de compilación.

- [ ] **Step 5: Implementar CommandAgent**

Encima de los tests:
```rust
//! Agente genérico: lanza cualquier ejecutable del PATH en la carpeta del proyecto.
use orchestator_core::domain::Project;
use orchestator_core::ports::{AgentAdapter, CommandSpec};
use orchestator_core::{CoreError, CoreResult};

pub struct CommandAgent {
    id: String,
    name: String,
    program: String,
    args: Vec<String>,
}

impl CommandAgent {
    pub fn new(id: &str, name: &str, program: &str, args: Vec<String>) -> Self {
        Self { id: id.into(), name: name.into(), program: program.into(), args }
    }

    /// PowerShell en Windows; `$SHELL` (o /bin/bash) en el resto.
    pub fn default_shell() -> Self {
        if cfg!(windows) {
            Self::new("shell", "Shell", "powershell.exe", vec!["-NoLogo".into()])
        } else {
            let sh = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
            Self::new("shell", "Shell", &sh, vec![])
        }
    }
}

impl AgentAdapter for CommandAgent {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn command(&self, project: &Project) -> CoreResult<CommandSpec> {
        if !project.path.is_dir() {
            return Err(CoreError::Validation(format!(
                "la carpeta del proyecto no existe: {}",
                project.path.display()
            )));
        }
        let program = which::which(&self.program).map_err(|_| {
            CoreError::Agent(format!("no se encontró '{}' en el PATH", self.program))
        })?;
        Ok(CommandSpec {
            program: program.to_string_lossy().into_owned(),
            args: self.args.clone(),
            cwd: project.path.clone(),
            env: vec![],
        })
    }
}
```

- [ ] **Step 6: Ejecutar tests**

Run: `cargo test --workspace` → PASS. Clippy limpio.

- [ ] **Step 7: Commit**

```bash
git add crates/core crates/agent-generic
git commit -m "feat(core): terminal/agent ports, AgentRegistry; add agent-generic"
```

---

### Task 6: SessionService (ciclo de vida de sesiones + tiempo)

**Files:**
- Create: `crates/core/src/services/session_service.rs`
- Modify: `crates/core/src/ports/repos.rs`, `crates/core/src/services/mod.rs`, `crates/core/src/testing.rs`

**Interfaces:**
- Consumes: `ProjectRepo`, `AgentRegistry`, `PtySpawner`, `OutputSink`, `Clock`, `ActivityTracker`.
- Produces: `trait SessionRepo { insert(&Session), update(&Session) /*NotFound*/, replace_segments(&SessionId, &[ActivitySegment]), segments(&SessionId) -> Vec<ActivitySegment>, list_by_project(&ProjectId, limit: usize) -> Vec<Session> /*más recientes primero*/, time_totals(&ProjectId, since: DateTime<Utc>) -> TimeTotals /*sesiones con started_at >= since*/, close_dangling() -> usize /*ended_at = started_at + total_secs donde ended_at IS NULL*/ }`; `SessionDeps { projects, sessions, agents, pty, clock, idle }`; `SessionService::new(SessionDeps) -> Arc<SessionService>` con `start(self: &Arc<Self>, &ProjectId, Option<&str>, PtySize, Arc<dyn OutputSink>) -> CoreResult<Session>`, `write(&SessionId, &[u8])`, `resize(&SessionId, PtySize)`, `close(&SessionId) -> CoreResult<Session>`, `close_all()`, `flush() -> CoreResult<()>`, `live_count() -> usize`, `time_totals(&ProjectId, DateTime<Utc>) -> CoreResult<TimeTotals>`, `history(&ProjectId, usize) -> CoreResult<Vec<Session>>`. Fakes: `InMemorySessionRepo` (+ `get(&SessionId) -> Option<Session>`), `FakePtySpawner` (`fail_next()`, `last() -> FakePty`, `count()`), `FakePty` (`emit`, `exit`, `written`, `killed`, `spec`), `RecordingSink` (`output()`, `exits()`).

- [ ] **Step 1: Añadir SessionRepo al puerto**

Reemplazar `crates/core/src/ports/repos.rs` por:
```rust
use chrono::{DateTime, Utc};

use crate::CoreResult;
use crate::domain::{ActivitySegment, Project, ProjectId, Session, SessionId, TimeTotals};

pub trait ProjectRepo: Send + Sync {
    fn insert(&self, project: &Project) -> CoreResult<()>;
    /// Devuelve `CoreError::NotFound` si el id no existe.
    fn update(&self, project: &Project) -> CoreResult<()>;
    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>>;
    /// Ordenados por nombre, sin distinguir mayúsculas.
    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>>;
}

pub trait SessionRepo: Send + Sync {
    fn insert(&self, session: &Session) -> CoreResult<()>;
    /// Actualiza ended_at, total_secs, active_secs y exit_code. NotFound si no existe.
    fn update(&self, session: &Session) -> CoreResult<()>;
    fn replace_segments(&self, id: &SessionId, segments: &[ActivitySegment]) -> CoreResult<()>;
    fn segments(&self, id: &SessionId) -> CoreResult<Vec<ActivitySegment>>;
    /// Más recientes primero.
    fn list_by_project(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<Session>>;
    /// Suma de las sesiones del proyecto con `started_at >= since`.
    fn time_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<TimeTotals>;
    /// Cierra sesiones que quedaron abiertas por un crash:
    /// `ended_at = started_at + total_secs`. Devuelve cuántas cerró.
    fn close_dangling(&self) -> CoreResult<usize>;
}
```

- [ ] **Step 2: Añadir fakes**

Añadir al final de `crates/core/src/testing.rs`:
```rust
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::domain::{ActivitySegment, Session, SessionId, TimeTotals};
use crate::ports::{OutputSink, PtyHandle, PtySize, PtySpawner, SessionRepo};

#[derive(Default)]
pub struct InMemorySessionRepo {
    sessions: Mutex<HashMap<SessionId, Session>>,
    segments: Mutex<HashMap<SessionId, Vec<ActivitySegment>>>,
}

impl InMemorySessionRepo {
    pub fn get(&self, id: &SessionId) -> Option<Session> {
        self.sessions.lock().unwrap().get(id).cloned()
    }
}

impl SessionRepo for InMemorySessionRepo {
    fn insert(&self, s: &Session) -> CoreResult<()> {
        self.sessions.lock().unwrap().insert(s.id, s.clone());
        Ok(())
    }
    fn update(&self, s: &Session) -> CoreResult<()> {
        let mut map = self.sessions.lock().unwrap();
        let slot = map
            .get_mut(&s.id)
            .ok_or_else(|| CoreError::NotFound(format!("sesión {}", s.id)))?;
        *slot = s.clone();
        Ok(())
    }
    fn replace_segments(&self, id: &SessionId, segs: &[ActivitySegment]) -> CoreResult<()> {
        self.segments.lock().unwrap().insert(*id, segs.to_vec());
        Ok(())
    }
    fn segments(&self, id: &SessionId) -> CoreResult<Vec<ActivitySegment>> {
        Ok(self.segments.lock().unwrap().get(id).cloned().unwrap_or_default())
    }
    fn list_by_project(&self, pid: &ProjectId, limit: usize) -> CoreResult<Vec<Session>> {
        let mut out: Vec<Session> = self
            .sessions
            .lock()
            .unwrap()
            .values()
            .filter(|s| &s.project_id == pid)
            .cloned()
            .collect();
        out.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        out.truncate(limit);
        Ok(out)
    }
    fn time_totals(&self, pid: &ProjectId, since: DateTime<Utc>) -> CoreResult<TimeTotals> {
        let map = self.sessions.lock().unwrap();
        let mut t = TimeTotals::default();
        for s in map.values().filter(|s| &s.project_id == pid && s.started_at >= since) {
            t.total_secs += s.total_secs;
            t.active_secs += s.active_secs;
            t.sessions += 1;
        }
        Ok(t)
    }
    fn close_dangling(&self) -> CoreResult<usize> {
        let mut n = 0;
        for s in self.sessions.lock().unwrap().values_mut() {
            if s.ended_at.is_none() {
                s.ended_at = Some(s.started_at + Duration::seconds(s.total_secs));
                n += 1;
            }
        }
        Ok(n)
    }
}

/// Control de un PTY falso lanzado por `FakePtySpawner`.
#[derive(Clone)]
pub struct FakePty {
    pub spec: CommandSpec,
    sink: Arc<dyn OutputSink>,
    written: Arc<Mutex<Vec<u8>>>,
    sizes: Arc<Mutex<Vec<PtySize>>>,
    killed: Arc<AtomicBool>,
}

impl FakePty {
    /// Simula salida del proceso (llamar desde el test, nunca dentro de spawn).
    pub fn emit(&self, data: &[u8]) {
        self.sink.on_output(data);
    }
    pub fn exit(&self, code: Option<i32>) {
        self.sink.on_exit(code);
    }
    pub fn written(&self) -> Vec<u8> {
        self.written.lock().unwrap().clone()
    }
    pub fn sizes(&self) -> Vec<PtySize> {
        self.sizes.lock().unwrap().clone()
    }
    pub fn killed(&self) -> bool {
        self.killed.load(Ordering::SeqCst)
    }
}

struct FakeHandle {
    written: Arc<Mutex<Vec<u8>>>,
    sizes: Arc<Mutex<Vec<PtySize>>>,
    killed: Arc<AtomicBool>,
}

impl PtyHandle for FakeHandle {
    fn write(&self, data: &[u8]) -> CoreResult<()> {
        self.written.lock().unwrap().extend_from_slice(data);
        Ok(())
    }
    fn resize(&self, size: PtySize) -> CoreResult<()> {
        self.sizes.lock().unwrap().push(size);
        Ok(())
    }
    fn kill(&self) -> CoreResult<()> {
        self.killed.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Default)]
pub struct FakePtySpawner {
    spawned: Mutex<Vec<FakePty>>,
    fail_next: AtomicBool,
}

impl FakePtySpawner {
    pub fn fail_next(&self) {
        self.fail_next.store(true, Ordering::SeqCst);
    }
    pub fn last(&self) -> FakePty {
        self.spawned.lock().unwrap().last().cloned().expect("no PTY spawned")
    }
    pub fn count(&self) -> usize {
        self.spawned.lock().unwrap().len()
    }
}

impl PtySpawner for FakePtySpawner {
    fn spawn(
        &self,
        spec: &CommandSpec,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Box<dyn PtyHandle>> {
        if self.fail_next.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Terminal("spawn falló (fake)".into()));
        }
        let pty = FakePty {
            spec: spec.clone(),
            sink,
            written: Arc::default(),
            sizes: Arc::new(Mutex::new(vec![size])),
            killed: Arc::default(),
        };
        let handle = FakeHandle {
            written: pty.written.clone(),
            sizes: pty.sizes.clone(),
            killed: pty.killed.clone(),
        };
        self.spawned.lock().unwrap().push(pty);
        Ok(Box::new(handle))
    }
}

#[derive(Default)]
pub struct RecordingSink {
    output: Mutex<Vec<u8>>,
    exits: Mutex<Vec<Option<i32>>>,
}

impl RecordingSink {
    pub fn output(&self) -> Vec<u8> {
        self.output.lock().unwrap().clone()
    }
    pub fn exits(&self) -> Vec<Option<i32>> {
        self.exits.lock().unwrap().clone()
    }
}

impl OutputSink for RecordingSink {
    fn on_output(&self, data: &[u8]) {
        self.output.lock().unwrap().extend_from_slice(data);
    }
    fn on_exit(&self, code: Option<i32>) {
        self.exits.lock().unwrap().push(code);
    }
}
```

`crates/core/src/services/mod.rs`:
```rust
mod activity_tracker;
mod project_service;
mod session_service;

pub use activity_tracker::*;
pub use project_service::*;
pub use session_service::*;
```

- [ ] **Step 3: Escribir tests de SessionService (fallan)**

`crates/core/src/services/session_service.rs` (solo tests por ahora):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project};
    use crate::testing::*;
    use chrono::{TimeZone, Utc};

    struct Fx {
        svc: Arc<SessionService>,
        clock: Arc<FakeClock>,
        pty: Arc<FakePtySpawner>,
        repo: Arc<InMemorySessionRepo>,
        projects: Arc<InMemoryProjectRepo>,
        project: Project,
        sink: Arc<RecordingSink>,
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
        let mut agents = AgentRegistry::new();
        agents.register(Arc::new(StaticAgent::new("fake", "fake-agent"))).unwrap();
        let pty = Arc::new(FakePtySpawner::default());
        let repo = Arc::new(InMemorySessionRepo::default());
        let svc = SessionService::new(SessionDeps {
            projects: projects.clone(),
            sessions: repo.clone(),
            agents: Arc::new(agents),
            pty: pty.clone(),
            clock: clock.clone(),
            idle: Duration::minutes(5),
        });
        Fx { svc, clock, pty, repo, projects, project, sink: Arc::new(RecordingSink::default()) }
    }

    fn start(f: &Fx) -> Session {
        f.svc.start(&f.project.id, None, SIZE, f.sink.clone()).unwrap()
    }

    #[test]
    fn start_persists_session_and_spawns_in_project_dir() {
        let f = fx();
        let s = start(&f);
        assert_eq!(s.agent_id, "fake");
        assert_eq!(f.pty.last().spec.program, "fake-agent");
        assert_eq!(f.pty.last().spec.cwd, f.project.path);
        assert_eq!(f.repo.get(&s.id).unwrap().ended_at, None);
        assert_eq!(f.svc.live_count(), 1);
    }

    #[test]
    fn unknown_agent_is_error_and_spawns_nothing() {
        let f = fx();
        let r = f.svc.start(&f.project.id, Some("nope"), SIZE, f.sink.clone());
        assert!(matches!(r, Err(CoreError::Agent(_))));
        assert_eq!(f.pty.count(), 0);
    }

    #[test]
    fn archived_project_is_rejected() {
        let f = fx();
        let mut p = f.project.clone();
        p.archived = true;
        f.projects.update(&p).unwrap();
        let r = f.svc.start(&p.id, None, SIZE, f.sink.clone());
        assert!(matches!(r, Err(CoreError::Validation(_))));
    }

    #[test]
    fn output_is_forwarded_and_counts_as_activity() {
        let f = fx();
        let s = start(&f);
        f.clock.advance(60);
        f.pty.last().emit(b"hola");
        f.clock.advance(60);
        f.pty.last().emit(b" mundo");
        f.clock.advance(480);
        let closed = f.svc.close(&s.id).unwrap();
        assert_eq!(f.sink.output(), b"hola mundo");
        assert_eq!(closed.total_secs, 600);
        assert_eq!(closed.active_secs, 120);
        assert_eq!(f.repo.segments(&s.id).unwrap().len(), 1);
        assert_eq!(f.repo.get(&s.id).unwrap(), closed);
    }

    #[test]
    fn write_forwards_and_records_activity() {
        let f = fx();
        let s = start(&f);
        f.clock.advance(30);
        f.svc.write(&s.id, b"ls\r").unwrap();
        f.svc.resize(&s.id, PtySize { cols: 100, rows: 30 }).unwrap();
        let closed = f.svc.close(&s.id).unwrap();
        assert_eq!(f.pty.last().written(), b"ls\r");
        assert_eq!(f.pty.last().sizes().last(), Some(&PtySize { cols: 100, rows: 30 }));
        assert_eq!(closed.active_secs, 30);
    }

    #[test]
    fn process_exit_finalizes_with_exit_code() {
        let f = fx();
        let s = start(&f);
        f.clock.advance(10);
        f.pty.last().exit(Some(3));
        let stored = f.repo.get(&s.id).unwrap();
        assert_eq!(stored.exit_code, Some(3));
        assert_eq!(stored.total_secs, 10);
        assert!(stored.ended_at.is_some());
        assert_eq!(f.sink.exits(), vec![Some(3)]);
        assert_eq!(f.svc.live_count(), 0);
        assert!(matches!(f.svc.write(&s.id, b"x"), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn close_kills_and_later_exit_is_harmless() {
        let f = fx();
        let s = start(&f);
        f.svc.close(&s.id).unwrap();
        assert!(f.pty.last().killed());
        f.pty.last().exit(Some(1));
        assert_eq!(f.repo.get(&s.id).unwrap().exit_code, None);
        assert!(matches!(f.svc.close(&s.id), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn flush_persists_running_totals() {
        let f = fx();
        let s = start(&f);
        f.clock.advance(30);
        f.pty.last().emit(b"x");
        f.clock.advance(60);
        f.svc.flush().unwrap();
        let stored = f.repo.get(&s.id).unwrap();
        assert_eq!((stored.total_secs, stored.active_secs), (90, 30));
        assert_eq!(stored.ended_at, None);
        assert_eq!(f.repo.segments(&s.id).unwrap().len(), 1);
    }

    #[test]
    fn spawn_failure_marks_session_ended() {
        let f = fx();
        f.pty.fail_next();
        assert!(matches!(
            f.svc.start(&f.project.id, None, SIZE, f.sink.clone()),
            Err(CoreError::Terminal(_))
        ));
        let history = f.svc.history(&f.project.id, 10).unwrap();
        assert_eq!(history.len(), 1);
        assert!(history[0].ended_at.is_some());
        assert_eq!(f.svc.live_count(), 0);
    }

    #[test]
    fn close_all_and_time_totals() {
        let f = fx();
        let since = f.clock.now();
        start(&f);
        start(&f);
        f.clock.advance(120);
        f.svc.close_all();
        assert_eq!(f.svc.live_count(), 0);
        let totals = f.svc.time_totals(&f.project.id, since).unwrap();
        assert_eq!(totals, TimeTotals { total_secs: 240, active_secs: 0, sessions: 2 });
    }
}
```

Run: `cargo test -p orchestator-core session_service` → FAIL de compilación.

- [ ] **Step 4: Implementar SessionService**

Encima de los tests en `crates/core/src/services/session_service.rs`:
```rust
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use chrono::{DateTime, Duration, Utc};

use crate::domain::{ProjectId, Session, SessionId, TimeTotals};
use crate::ports::{Clock, OutputSink, ProjectRepo, PtyHandle, PtySize, PtySpawner, SessionRepo};
use crate::registry::AgentRegistry;
use crate::services::ActivityTracker;
use crate::{CoreError, CoreResult};

pub struct SessionDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub sessions: Arc<dyn SessionRepo>,
    pub agents: Arc<AgentRegistry>,
    pub pty: Arc<dyn PtySpawner>,
    pub clock: Arc<dyn Clock>,
    pub idle: Duration,
}

struct LiveSession {
    session: Session,
    handle: Box<dyn PtyHandle>,
    tracker: Arc<Mutex<ActivityTracker>>,
}

/// Orquesta sesiones de agente: lanza el PTY, mide actividad y persiste.
/// Orden de locks: `live` → `tracker`. Nunca al revés.
pub struct SessionService {
    deps: SessionDeps,
    live: Mutex<HashMap<SessionId, LiveSession>>,
}

impl SessionService {
    pub fn new(deps: SessionDeps) -> Arc<Self> {
        Arc::new(Self { deps, live: Mutex::new(HashMap::new()) })
    }

    pub fn start(
        self: &Arc<Self>,
        project_id: &ProjectId,
        agent_id: Option<&str>,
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
        let spec = agent.command(&project)?;

        let now = self.deps.clock.now();
        let session = Session::start(project.id, agent.id().to_string(), now);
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
                live.insert(session.id, LiveSession { session: session.clone(), handle, tracker });
                Ok(session)
            }
            Err(err) => {
                drop(live);
                let mut failed = session;
                failed.ended_at = Some(now);
                self.deps.sessions.update(&failed)?;
                Err(err)
            }
        }
    }

    pub fn write(&self, id: &SessionId, data: &[u8]) -> CoreResult<()> {
        let live = self.live.lock().unwrap();
        let entry = live.get(id).ok_or_else(|| not_live(id))?;
        entry.tracker.lock().unwrap().record(self.deps.clock.now());
        entry.handle.write(data)
    }

    pub fn resize(&self, id: &SessionId, size: PtySize) -> CoreResult<()> {
        let live = self.live.lock().unwrap();
        live.get(id).ok_or_else(|| not_live(id))?.handle.resize(size)
    }

    pub fn close(&self, id: &SessionId) -> CoreResult<Session> {
        let entry = self.live.lock().unwrap().remove(id).ok_or_else(|| not_live(id))?;
        let _ = entry.handle.kill();
        self.finalize(entry, None)
    }

    pub fn close_all(&self) {
        let entries: Vec<LiveSession> =
            self.live.lock().unwrap().drain().map(|(_, e)| e).collect();
        for entry in entries {
            let _ = entry.handle.kill();
            let _ = self.finalize(entry, None);
        }
    }

    /// Persiste totales parciales de las sesiones vivas (llamar periódicamente).
    pub fn flush(&self) -> CoreResult<()> {
        let now = self.deps.clock.now();
        let mut live = self.live.lock().unwrap();
        for entry in live.values_mut() {
            let tracker = entry.tracker.lock().unwrap();
            entry.session.total_secs = secs_between(entry.session.started_at, now);
            entry.session.active_secs = tracker.active_secs();
            self.deps.sessions.replace_segments(&entry.session.id, tracker.segments())?;
            self.deps.sessions.update(&entry.session)?;
        }
        Ok(())
    }

    pub fn live_count(&self) -> usize {
        self.live.lock().unwrap().len()
    }

    pub fn time_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<TimeTotals> {
        self.deps.sessions.time_totals(project_id, since)
    }

    pub fn history(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<Session>> {
        self.deps.sessions.list_by_project(project_id, limit)
    }

    fn finish(&self, id: &SessionId, exit_code: Option<i32>) {
        let entry = self.live.lock().unwrap().remove(id);
        if let Some(entry) = entry {
            let _ = self.finalize(entry, exit_code);
        }
    }

    fn finalize(&self, entry: LiveSession, exit_code: Option<i32>) -> CoreResult<Session> {
        let now = self.deps.clock.now();
        let tracker = entry.tracker.lock().unwrap();
        let mut s = entry.session.clone();
        s.ended_at = Some(now);
        s.total_secs = secs_between(s.started_at, now);
        s.active_secs = tracker.active_secs();
        s.exit_code = exit_code;
        self.deps.sessions.replace_segments(&s.id, tracker.segments())?;
        self.deps.sessions.update(&s)?;
        Ok(s)
    }
}

/// Envuelve el sink de la UI: registra actividad en cada salida y
/// finaliza la sesión cuando el proceso termina.
struct TrackingSink {
    session_id: SessionId,
    inner: Arc<dyn OutputSink>,
    tracker: Arc<Mutex<ActivityTracker>>,
    clock: Arc<dyn Clock>,
    service: Weak<SessionService>,
}

impl OutputSink for TrackingSink {
    fn on_output(&self, data: &[u8]) {
        self.tracker.lock().unwrap().record(self.clock.now());
        self.inner.on_output(data);
    }

    fn on_exit(&self, code: Option<i32>) {
        if let Some(service) = self.service.upgrade() {
            service.finish(&self.session_id, code);
        }
        self.inner.on_exit(code);
    }
}

fn secs_between(start: DateTime<Utc>, end: DateTime<Utc>) -> i64 {
    (end - start).num_seconds().max(0)
}

fn not_live(id: &SessionId) -> CoreError {
    CoreError::NotFound(format!("sesión activa {id}"))
}
```

- [ ] **Step 5: Ejecutar tests**

Run: `cargo test -p orchestator-core` → todos PASS. Clippy limpio.

- [ ] **Step 6: Commit**

```bash
git add crates/core
git commit -m "feat(core): SessionService with activity tracking and SessionRepo port"
```

---

### Task 7: SqliteSessionRepo + migración 002

**Files:**
- Create: `crates/adapter-sqlite/migrations/002_sessions.sql`, `crates/adapter-sqlite/src/sessions.rs`
- Modify: `crates/adapter-sqlite/src/db.rs` (`MIGRATIONS`), `crates/adapter-sqlite/src/lib.rs`
- Test: `crates/adapter-sqlite/tests/sessions.rs`

**Interfaces:**
- Consumes: `SessionRepo` (Task 6), `Db`, `storage`, `conv_err`, `to_ms`, `from_ms` (Task 3).
- Produces: `SqliteSessionRepo::new(Arc<Db>)` implementa `SessionRepo`.

- [ ] **Step 1: Migración**

`crates/adapter-sqlite/migrations/002_sessions.sql`:
```sql
CREATE TABLE sessions (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id),
    agent_id    TEXT NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    total_secs  INTEGER NOT NULL DEFAULT 0,
    active_secs INTEGER NOT NULL DEFAULT 0,
    exit_code   INTEGER
);
CREATE INDEX idx_sessions_project_started ON sessions(project_id, started_at);

CREATE TABLE activity_segments (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    start_ms   INTEGER NOT NULL,
    end_ms     INTEGER NOT NULL
);
CREATE INDEX idx_segments_session ON activity_segments(session_id);
```

En `crates/adapter-sqlite/src/db.rs` cambiar `MIGRATIONS` a:
```rust
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_projects.sql"),
    include_str!("../migrations/002_sessions.sql"),
];
```

- [ ] **Step 2: Tests (fallan)**

`crates/adapter-sqlite/tests/sessions.rs`:
```rust
use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{ActivitySegment, NewProject, Project, ProjectId, Session, TimeTotals};
use orchestator_core::ports::{ProjectRepo, SessionRepo};
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo};

fn t(secs: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap() + Duration::seconds(secs)
}

fn setup() -> (SqliteSessionRepo, Project) {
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
    (SqliteSessionRepo::new(db), project)
}

fn session(p: &Project, start: i64, total: i64, active: i64) -> Session {
    let mut s = Session::start(p.id, "shell".into(), t(start));
    s.total_secs = total;
    s.active_secs = active;
    s
}

#[test]
fn insert_update_and_list_newest_first() {
    let (repo, p) = setup();
    let a = session(&p, 0, 0, 0);
    let mut b = session(&p, 100, 0, 0);
    repo.insert(&a).unwrap();
    repo.insert(&b).unwrap();
    b.ended_at = Some(t(160));
    b.total_secs = 60;
    b.active_secs = 20;
    b.exit_code = Some(0);
    repo.update(&b).unwrap();

    let list = repo.list_by_project(&p.id, 10).unwrap();
    assert_eq!(list, vec![b.clone(), a]);
    assert_eq!(repo.list_by_project(&p.id, 1).unwrap(), vec![b]);
}

#[test]
fn update_unknown_is_not_found() {
    let (repo, p) = setup();
    assert!(matches!(repo.update(&session(&p, 0, 0, 0)), Err(CoreError::NotFound(_))));
}

#[test]
fn unknown_project_violates_foreign_key() {
    let (repo, _) = setup();
    let orphan = Session::start(ProjectId::new(), "shell".into(), t(0));
    assert!(matches!(repo.insert(&orphan), Err(CoreError::Storage(_))));
}

#[test]
fn replace_segments_overwrites() {
    let (repo, p) = setup();
    let s = session(&p, 0, 0, 0);
    repo.insert(&s).unwrap();
    repo.replace_segments(&s.id, &[ActivitySegment { start: t(0), end: t(10) }]).unwrap();
    let new = [
        ActivitySegment { start: t(0), end: t(20) },
        ActivitySegment { start: t(400), end: t(430) },
    ];
    repo.replace_segments(&s.id, &new).unwrap();
    assert_eq!(repo.segments(&s.id).unwrap(), new.to_vec());
}

#[test]
fn time_totals_respects_since() {
    let (repo, p) = setup();
    repo.insert(&session(&p, 0, 100, 40)).unwrap();
    repo.insert(&session(&p, 1000, 50, 10)).unwrap();
    assert_eq!(
        repo.time_totals(&p.id, t(0)).unwrap(),
        TimeTotals { total_secs: 150, active_secs: 50, sessions: 2 }
    );
    assert_eq!(
        repo.time_totals(&p.id, t(500)).unwrap(),
        TimeTotals { total_secs: 50, active_secs: 10, sessions: 1 }
    );
    assert_eq!(repo.time_totals(&ProjectId::new(), t(0)).unwrap(), TimeTotals::default());
}

#[test]
fn close_dangling_uses_total_secs() {
    let (repo, p) = setup();
    let s = session(&p, 0, 90, 30);
    repo.insert(&s).unwrap();
    assert_eq!(repo.close_dangling().unwrap(), 1);
    assert_eq!(repo.list_by_project(&p.id, 1).unwrap()[0].ended_at, Some(t(90)));
    assert_eq!(repo.close_dangling().unwrap(), 0);
}
```

Run: `cargo test -p orchestator-sqlite` → FAIL de compilación (`SqliteSessionRepo`).

- [ ] **Step 3: Implementar**

`crates/adapter-sqlite/src/lib.rs`:
```rust
//! Adaptador de persistencia SQLite para los repositorios del núcleo.
mod db;
mod projects;
mod sessions;
mod time;

pub use db::{Db, latest_version};
pub use projects::SqliteProjectRepo;
pub use sessions::SqliteSessionRepo;
```

`crates/adapter-sqlite/src/sessions.rs`:
```rust
use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::domain::{ActivitySegment, ProjectId, Session, SessionId, TimeTotals};
use orchestator_core::ports::SessionRepo;
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

const COLS: &str =
    "id, project_id, agent_id, started_at, ended_at, total_secs, active_secs, exit_code";

pub struct SqliteSessionRepo {
    db: Arc<Db>,
}

impl SqliteSessionRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_session(r: &Row<'_>) -> rusqlite::Result<Session> {
    let id: String = r.get(0)?;
    let project_id: String = r.get(1)?;
    let ended: Option<i64> = r.get(4)?;
    Ok(Session {
        id: id.parse().map_err(|e| conv_err(0, e))?,
        project_id: project_id.parse().map_err(|e| conv_err(1, e))?,
        agent_id: r.get(2)?,
        started_at: from_ms(r.get(3)?),
        ended_at: ended.map(from_ms),
        total_secs: r.get(5)?,
        active_secs: r.get(6)?,
        exit_code: r.get(7)?,
    })
}

impl SessionRepo for SqliteSessionRepo {
    fn insert(&self, s: &Session) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!("INSERT INTO sessions ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
                params![
                    s.id.to_string(),
                    s.project_id.to_string(),
                    s.agent_id,
                    to_ms(s.started_at),
                    s.ended_at.map(to_ms),
                    s.total_secs,
                    s.active_secs,
                    s.exit_code
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, s: &Session) -> CoreResult<()> {
        let changed = self
            .db
            .conn()
            .execute(
                "UPDATE sessions SET ended_at = ?2, total_secs = ?3, active_secs = ?4, exit_code = ?5 WHERE id = ?1",
                params![
                    s.id.to_string(),
                    s.ended_at.map(to_ms),
                    s.total_secs,
                    s.active_secs,
                    s.exit_code
                ],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("sesión {}", s.id)));
        }
        Ok(())
    }

    fn replace_segments(&self, id: &SessionId, segments: &[ActivitySegment]) -> CoreResult<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        tx.execute("DELETE FROM activity_segments WHERE session_id = ?1", [id.to_string()])
            .map_err(storage)?;
        for seg in segments {
            tx.execute(
                "INSERT INTO activity_segments (session_id, start_ms, end_ms) VALUES (?1, ?2, ?3)",
                params![id.to_string(), to_ms(seg.start), to_ms(seg.end)],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }

    fn segments(&self, id: &SessionId) -> CoreResult<Vec<ActivitySegment>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT start_ms, end_ms FROM activity_segments WHERE session_id = ?1 ORDER BY start_ms",
            )
            .map_err(storage)?;
        let segments = stmt
            .query_map([id.to_string()], |r| {
                Ok(ActivitySegment { start: from_ms(r.get(0)?), end: from_ms(r.get(1)?) })
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(segments)
    }

    fn list_by_project(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<Session>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM sessions WHERE project_id = ?1 ORDER BY started_at DESC LIMIT ?2"
            ))
            .map_err(storage)?;
        let sessions = stmt
            .query_map(params![project_id.to_string(), limit as i64], row_to_session)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(sessions)
    }

    fn time_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<TimeTotals> {
        self.db
            .conn()
            .query_row(
                "SELECT COALESCE(SUM(total_secs), 0), COALESCE(SUM(active_secs), 0), COUNT(*)
                 FROM sessions WHERE project_id = ?1 AND started_at >= ?2",
                params![project_id.to_string(), to_ms(since)],
                |r| Ok(TimeTotals { total_secs: r.get(0)?, active_secs: r.get(1)?, sessions: r.get(2)? }),
            )
            .map_err(storage)
    }

    fn close_dangling(&self) -> CoreResult<usize> {
        self.db
            .conn()
            .execute(
                "UPDATE sessions SET ended_at = started_at + total_secs * 1000 WHERE ended_at IS NULL",
                [],
            )
            .map_err(storage)
    }
}
```

- [ ] **Step 4: Ejecutar tests**

Run: `cargo test -p orchestator-sqlite` → 11 PASS (5 + 6). Clippy limpio.

- [ ] **Step 5: Commit**

```bash
git add crates/adapter-sqlite
git commit -m "feat(sqlite): SqliteSessionRepo with sessions and activity segments"
```

---

### Task 8: Adaptador PTY (portable-pty / ConPTY)

**Files:**
- Create: `crates/adapter-pty/Cargo.toml`, `crates/adapter-pty/src/lib.rs`
- Test: `crates/adapter-pty/tests/spawn.rs`

**Interfaces:**
- Consumes: `PtySpawner`, `PtyHandle`, `OutputSink`, `CommandSpec`, `PtySize`.
- Produces: `orchestator_pty::PortablePtySpawner` (unit struct) implementa `PtySpawner`. Un hilo lector reenvía la salida; un hilo waiter llama `on_exit` al terminar el proceso (en Windows ConPTY no da EOF hasta cerrar el master, por eso el exit no depende del lector).

- [ ] **Step 1: Crate y tests (fallan)**

`crates/adapter-pty/Cargo.toml`:
```toml
[package]
name = "orchestator-pty"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
orchestator-core.workspace = true
portable-pty.workspace = true
```

`crates/adapter-pty/tests/spawn.rs`:
```rust
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orchestator_core::ports::{CommandSpec, OutputSink, PtySize, PtySpawner};
use orchestator_pty::PortablePtySpawner;

#[derive(Default)]
struct Collect {
    out: Mutex<Vec<u8>>,
    exit: Mutex<Option<Option<i32>>>,
}

impl Collect {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned()
    }
    fn exited(&self) -> Option<Option<i32>> {
        *self.exit.lock().unwrap()
    }
}

impl OutputSink for Collect {
    fn on_output(&self, data: &[u8]) {
        self.out.lock().unwrap().extend_from_slice(data);
    }
    fn on_exit(&self, code: Option<i32>) {
        *self.exit.lock().unwrap() = Some(code);
    }
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    cond()
}

fn shell(args: &[&str]) -> CommandSpec {
    let program = if cfg!(windows) {
        std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into())
    } else {
        "/bin/sh".into()
    };
    CommandSpec {
        program,
        args: args.iter().map(|s| s.to_string()).collect(),
        cwd: std::env::temp_dir(),
        env: vec![],
    }
}

const SIZE: PtySize = PtySize { cols: 80, rows: 24 };
const NL: &str = if cfg!(windows) { "\r\n" } else { "\n" };

#[test]
fn one_shot_command_outputs_and_exits_zero() {
    let sink = Arc::new(Collect::default());
    let args: &[&str] = if cfg!(windows) { &["/C", "echo hello-pty"] } else { &["-c", "echo hello-pty"] };
    let _handle = PortablePtySpawner.spawn(&shell(args), SIZE, sink.clone()).unwrap();
    assert!(wait_until(Duration::from_secs(10), || sink.exited().is_some()), "no exit");
    assert_eq!(sink.exited(), Some(Some(0)));
    assert!(wait_until(Duration::from_secs(5), || sink.text().contains("hello-pty")), "output: {}", sink.text());
}

#[test]
fn interactive_write_resize_and_exit() {
    let sink = Arc::new(Collect::default());
    let handle = PortablePtySpawner.spawn(&shell(&[]), SIZE, sink.clone()).unwrap();
    handle.resize(PtySize { cols: 120, rows: 40 }).unwrap();
    let cmd = if cfg!(windows) { "set /a 40+2" } else { "echo $((40+2))" };
    handle.write(format!("{cmd}{NL}").as_bytes()).unwrap();
    assert!(wait_until(Duration::from_secs(10), || sink.text().contains("42")), "output: {}", sink.text());
    handle.write(format!("exit{NL}").as_bytes()).unwrap();
    assert!(wait_until(Duration::from_secs(10), || sink.exited().is_some()), "no exit");
}

#[test]
fn kill_terminates_process() {
    let sink = Arc::new(Collect::default());
    let handle = PortablePtySpawner.spawn(&shell(&[]), SIZE, sink.clone()).unwrap();
    handle.kill().unwrap();
    assert!(wait_until(Duration::from_secs(10), || sink.exited().is_some()), "no exit after kill");
}
```

Run: `cargo test -p orchestator-pty` → FAIL de compilación.

- [ ] **Step 2: Implementar**

`crates/adapter-pty/src/lib.rs`:
```rust
//! Adaptador PTY basado en portable-pty (ConPTY en Windows).
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use orchestator_core::ports::{CommandSpec, OutputSink, PtyHandle, PtySize, PtySpawner};
use orchestator_core::{CoreError, CoreResult};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize as NativeSize, native_pty_system};

pub struct PortablePtySpawner;

struct PortablePtyHandle {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
}

fn term_err(e: impl std::fmt::Display) -> CoreError {
    CoreError::Terminal(e.to_string())
}

fn native(size: PtySize) -> NativeSize {
    NativeSize { rows: size.rows, cols: size.cols, pixel_width: 0, pixel_height: 0 }
}

impl PtySpawner for PortablePtySpawner {
    fn spawn(
        &self,
        spec: &CommandSpec,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Box<dyn PtyHandle>> {
        let pair = native_pty_system().openpty(native(size)).map_err(term_err)?;

        let mut cmd = CommandBuilder::new(&spec.program);
        cmd.args(&spec.args);
        cmd.cwd(&spec.cwd);
        for (key, value) in &spec.env {
            cmd.env(key, value);
        }

        let mut child = pair.slave.spawn_command(cmd).map_err(term_err)?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(term_err)?;
        let writer = pair.master.take_writer().map_err(term_err)?;
        let killer = child.clone_killer();

        let out_sink = sink.clone();
        std::thread::Builder::new()
            .name("pty-reader".into())
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => out_sink.on_output(&buf[..n]),
                    }
                }
            })
            .map_err(term_err)?;

        std::thread::Builder::new()
            .name("pty-waiter".into())
            .spawn(move || {
                let code = child.wait().ok().map(|s| s.exit_code() as i32);
                sink.on_exit(code);
            })
            .map_err(term_err)?;

        Ok(Box::new(PortablePtyHandle {
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            killer: Mutex::new(killer),
        }))
    }
}

impl PtyHandle for PortablePtyHandle {
    fn write(&self, data: &[u8]) -> CoreResult<()> {
        let mut writer = self.writer.lock().unwrap();
        writer.write_all(data).map_err(term_err)?;
        writer.flush().map_err(term_err)
    }

    fn resize(&self, size: PtySize) -> CoreResult<()> {
        self.master.lock().unwrap().resize(native(size)).map_err(term_err)
    }

    fn kill(&self) -> CoreResult<()> {
        self.killer.lock().unwrap().kill().map_err(term_err)
    }
}
```

- [ ] **Step 3: Ejecutar tests**

Run: `cargo test -p orchestator-pty -- --test-threads=1` → 3 PASS.
Si `interactive_write_resize_and_exit` falla en Windows por el eco de ConPTY, imprime `sink.text()` (ya incluido en el mensaje) y ajusta solo el comando de prueba, no el adaptador.
Clippy limpio.

- [ ] **Step 4: Commit**

```bash
git add crates/adapter-pty
git commit -m "feat(pty): PortablePtySpawner adapter with reader and waiter threads"
```

---

### Task 9: Esqueleto Tauri 2 + React (comando `ping`)

**Files:**
- Create: `app/package.json`, `app/index.html`, `app/vite.config.ts`, `app/tsconfig.json`, `app/app-icon.svg`, `app/src/main.tsx`, `app/src/App.tsx`, `app/src/styles.css`, `app/src/format.ts`, `app/src/format.test.ts`, `app/src-tauri/Cargo.toml`, `app/src-tauri/build.rs`, `app/src-tauri/tauri.conf.json`, `app/src-tauri/capabilities/default.json`, `app/src-tauri/src/main.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/commands.rs`
- Modify: `Cargo.toml` (members)

**Interfaces:**
- Produces: comando Tauri `ping() -> "pong"`; `formatDuration(totalSecs: number): string` en `app/src/format.ts`; clases CSS usadas por las tasks 10–12.

- [ ] **Step 1: Frontend**

`app/package.json`:
```json
{
  "name": "orchestator-ui",
  "private": true,
  "version": "0.1.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "test": "vitest run",
    "tauri": "tauri"
  },
  "dependencies": {
    "@tanstack/react-query": "^5.107.1",
    "@tauri-apps/api": "^2.12.4",
    "@xterm/addon-fit": "^0.11.0",
    "@xterm/xterm": "^6.0.0",
    "react": "^19.3.1",
    "react-dom": "^19.3.1"
  },
  "devDependencies": {
    "@tauri-apps/cli": "^2.12.4",
    "@types/react": "^19.3.0",
    "@types/react-dom": "^19.3.0",
    "@vitejs/plugin-react": "^6.2.1",
    "typescript": "~5.9.3",
    "vite": "^8.3.6",
    "vitest": "^5.1.0"
  }
}
```

`app/index.html`:
```html
<!doctype html>
<html lang="es">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Orchestator</title>
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
```

`app/vite.config.ts`:
```ts
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  test: { environment: "node" },
});
```

`app/tsconfig.json`:
```json
{
  "compilerOptions": {
    "target": "ES2022",
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "module": "ESNext",
    "moduleResolution": "bundler",
    "jsx": "react-jsx",
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "isolatedModules": true,
    "skipLibCheck": true,
    "noEmit": true,
    "types": ["vite/client"]
  },
  "include": ["src", "vite.config.ts"]
}
```

`app/app-icon.svg`:
```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
  <rect width="512" height="512" rx="96" fill="#1b1f2a"/>
  <circle cx="256" cy="256" r="150" fill="none" stroke="#6ea8fe" stroke-width="36"/>
  <circle cx="256" cy="256" r="48" fill="#6ea8fe"/>
</svg>
```

`app/src/main.tsx`:
```tsx
import { createRoot } from "react-dom/client";
import App from "./App";
import "./styles.css";

// Sin StrictMode: su doble montaje en dev lanzaría dos procesos PTY por pestaña.
createRoot(document.getElementById("root")!).render(<App />);
```

`app/src/App.tsx`:
```tsx
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export default function App() {
  const [status, setStatus] = useState("conectando…");
  useEffect(() => {
    invoke<string>("ping")
      .then(setStatus)
      .catch((e) => setStatus(`error: ${String(e)}`));
  }, []);
  return (
    <main className="boot">
      <h1>Orchestator</h1>
      <p>núcleo: {status}</p>
    </main>
  );
}
```

`app/src/styles.css`:
```css
:root {
  --bg: #0f1115; --panel: #161a22; --border: #262c38; --text: #d8dee9;
  --muted: #8a93a6; --accent: #6ea8fe; --error: #ff6b6b; --warn: #f0b429;
  font-family: "Segoe UI", system-ui, sans-serif; font-size: 14px;
  color: var(--text); background: var(--bg);
}
* { box-sizing: border-box; }
body { margin: 0; height: 100vh; overflow: hidden; }
#root { height: 100%; }
button, input, select { font: inherit; color: inherit; background: var(--panel); border: 1px solid var(--border); border-radius: 6px; padding: 4px 10px; }
button { cursor: pointer; }
button:disabled { opacity: .5; cursor: default; }
button.primary { background: var(--accent); color: #0b0d12; border-color: var(--accent); }
code { color: var(--muted); }
.boot { padding: 32px; }
.muted { color: var(--muted); }
.error { color: var(--error); }
.warn { color: var(--warn); margin-left: 6px; }
.row { display: flex; gap: 8px; align-items: center; }
.layout { display: grid; grid-template-columns: 280px 1fr; height: 100%; }
.sidebar { border-right: 1px solid var(--border); background: var(--panel); padding: 12px; overflow-y: auto; }
.sidebar header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 12px; }
.sidebar h1 { font-size: 16px; margin: 0; }
.project-list { list-style: none; margin: 0; padding: 0; }
.project-list li { display: flex; align-items: center; gap: 6px; padding: 8px; border-radius: 6px; cursor: pointer; }
.project-list li:hover { background: #1d2330; }
.project-list li.selected { background: #22314d; }
.project-list .name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.badge { font-size: 12px; color: var(--muted); }
.form { display: flex; flex-direction: column; gap: 8px; margin-bottom: 12px; }
.form label { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--muted); }
.main { display: flex; flex-direction: column; min-width: 0; height: 100%; overflow: hidden; }
.empty { padding: 32px; }
.project-view { padding: 12px 16px; border-bottom: 1px solid var(--border); overflow-y: auto; max-height: 45%; }
.project-view header { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
.project-view h2 { margin: 0 0 4px; }
.tags { margin-top: 6px; display: flex; gap: 4px; flex-wrap: wrap; }
.tag { font-size: 11px; background: #22314d; padding: 2px 6px; border-radius: 4px; }
.metrics { margin-top: 12px; }
.stats { display: flex; gap: 12px; flex-wrap: wrap; }
.stat { background: var(--panel); border: 1px solid var(--border); border-radius: 8px; padding: 8px 12px; min-width: 120px; }
.stat .label { font-size: 11px; color: var(--muted); }
.stat .value { font-size: 18px; font-weight: 600; }
table.sessions { width: 100%; border-collapse: collapse; margin-top: 12px; font-size: 12px; }
table.sessions th, table.sessions td { text-align: left; padding: 4px 6px; border-bottom: 1px solid var(--border); }
.terminals { flex: 1; display: flex; flex-direction: column; min-height: 0; }
.tabbar { display: flex; gap: 2px; background: var(--panel); border-bottom: 1px solid var(--border); overflow-x: auto; }
.tab { display: flex; align-items: center; gap: 6px; padding: 6px 10px; border: none; border-radius: 0; background: transparent; white-space: nowrap; }
.tab.active { background: var(--bg); border-bottom: 2px solid var(--accent); }
.tab.exited { color: var(--muted); font-style: italic; }
.tab .close { padding: 0 4px; border: none; background: transparent; }
.terminal-body { flex: 1; position: relative; min-height: 0; }
.terminal-host { position: absolute; inset: 0; padding: 4px; }
.terminal-exited { position: absolute; right: 12px; top: 8px; z-index: 2; }
```

`app/src/format.test.ts`:
```ts
import { describe, expect, it } from "vitest";
import { formatDuration } from "./format";

describe("formatDuration", () => {
  it.each([
    [0, "0m"],
    [59, "0m"],
    [60, "1m"],
    [3599, "59m"],
    [3600, "1h 00m"],
    [3900, "1h 05m"],
    [-5, "0m"],
  ])("%i s -> %s", (secs, expected) => {
    expect(formatDuration(secs)).toBe(expected);
  });
});
```

Run: `pnpm -C app install` y luego `pnpm -C app test` → FAIL (`./format` no existe).

`app/src/format.ts`:
```ts
export function formatDuration(totalSecs: number): string {
  const secs = Math.max(0, Math.floor(totalSecs));
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (h === 0) return `${m}m`;
  return `${h}h ${String(m).padStart(2, "0")}m`;
}
```

Run: `pnpm -C app test` → 7 PASS.

- [ ] **Step 2: Backend Tauri**

En `Cargo.toml` raíz: `members = ["crates/*", "app/src-tauri"]`.

`app/src-tauri/Cargo.toml`:
```toml
[package]
name = "orchestator-app"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
name = "orchestator_app_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build.workspace = true

[dependencies]
tauri.workspace = true
serde.workspace = true
serde_json.workspace = true
```

`app/src-tauri/build.rs`:
```rust
fn main() {
    tauri_build::build()
}
```

`app/src-tauri/tauri.conf.json`:
```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "Orchestator",
  "version": "0.1.0",
  "identifier": "dev.orchestator.app",
  "build": {
    "beforeDevCommand": "pnpm dev",
    "devUrl": "http://localhost:1420",
    "beforeBuildCommand": "pnpm build",
    "frontendDist": "../dist"
  },
  "app": {
    "windows": [
      { "label": "main", "title": "Orchestator", "width": 1280, "height": 820, "minWidth": 900, "minHeight": 600 }
    ],
    "security": { "csp": null }
  },
  "bundle": {
    "active": true,
    "targets": "all",
    "icon": ["icons/32x32.png", "icons/128x128.png", "icons/128x128@2x.png", "icons/icon.icns", "icons/icon.ico"]
  }
}
```

`app/src-tauri/capabilities/default.json`:
```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Permisos por defecto de la ventana principal",
  "windows": ["main"],
  "permissions": ["core:default"]
}
```

`app/src-tauri/src/main.rs`:
```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    orchestator_app_lib::run()
}
```

`app/src-tauri/src/commands.rs`:
```rust
#[tauri::command]
pub fn ping() -> &'static str {
    "pong"
}
```

`app/src-tauri/src/lib.rs`:
```rust
mod commands;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![commands::ping])
        .run(tauri::generate_context!())
        .expect("error al ejecutar Orchestator");
}
```

- [ ] **Step 3: Iconos y build**

Run: `pnpm -C app tauri icon app-icon.svg` → genera `app/src-tauri/icons/*`.
Run: `pnpm -C app build` → crea `app/dist`.
Run: `cargo build -p orchestator-app` → compila sin errores.
Run: `cargo clippy --workspace --all-targets -- -D warnings` → limpio.

- [ ] **Step 4: Verificación manual**

Run (desde `app/`): `pnpm tauri dev`
Expected: se abre la ventana "Orchestator" mostrando `núcleo: pong`. Cerrar la ventana.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml app
git commit -m "feat(app): Tauri 2 + React skeleton with ping command"
```

---

### Task 10: Composición + comandos de proyectos + UI de proyectos

**Files:**
- Create: `app/src-tauri/src/state.rs`, `app/src/types.ts`, `app/src/api.ts`, `app/src/components/ProjectSidebar.tsx`, `app/src/components/ProjectForm.tsx`, `app/src/components/ProjectView.tsx`
- Modify: `app/src-tauri/Cargo.toml`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/commands.rs`, `app/src/App.tsx`

**Interfaces:**
- Consumes: `ProjectService`, `SessionService`, `SessionDeps`, `AgentRegistry`, `SystemClock`, `Db`, `SqliteProjectRepo`, `SqliteSessionRepo`, `PortablePtySpawner`, `CommandAgent`.
- Produces: `AppState { projects: ProjectService, sessions: Arc<SessionService>, agents: Arc<AgentRegistry> }` con `AppState::init(&Path) -> CoreResult<AppState>`; `commands::err(CoreError) -> String`; comandos `project_list(include_archived) -> Vec<ProjectDto>`, `project_create(input: NewProject) -> Project`, `project_update(project: Project) -> Project`, `project_archive(id: ProjectId)`, `agent_list() -> Vec<AgentInfo>`; `ProjectDto` = `Project` aplanado + `pathExists: bool`. En TS: `types.ts` y `api.ts` con el contrato completo (incluye sesiones y métricas que implementan las tasks 11–12).

- [ ] **Step 1: Dependencias y test de composición (falla)**

En `app/src-tauri/Cargo.toml` reemplazar `[dependencies]` por y añadir dev-deps:
```toml
[dependencies]
tauri.workspace = true
serde.workspace = true
serde_json.workspace = true
chrono.workspace = true
orchestator-core.workspace = true
orchestator-sqlite.workspace = true
orchestator-pty.workspace = true
orchestator-agent-generic.workspace = true

[dev-dependencies]
tempfile.workspace = true
```

`app/src-tauri/src/state.rs` (solo tests por ahora):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::domain::NewProject;

    #[test]
    fn init_creates_db_and_registers_agents() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::init(&dir.path().join("t.db")).unwrap();
        let ids: Vec<String> = state.agents.list().into_iter().map(|a| a.id).collect();
        assert_eq!(ids, vec!["shell", "claude-code"]);

        let p = state
            .projects
            .create(NewProject {
                name: "Demo".into(),
                path: dir.path().to_path_buf(),
                default_agent: "shell".into(),
                tags: vec![],
            })
            .unwrap();
        let listed = state.projects.list(false).unwrap();
        assert_eq!(listed, vec![p]);
        assert_eq!(state.sessions.live_count(), 0);
    }
}
```

En `app/src-tauri/src/lib.rs` añadir `mod state;` debajo de `mod commands;`.

Run: `cargo test -p orchestator-app` → FAIL de compilación (`AppState`).

- [ ] **Step 2: Implementar AppState**

Encima de los tests en `app/src-tauri/src/state.rs`:
```rust
//! Raíz de composición: el único lugar que conoce núcleo + adaptadores.
use std::path::Path;
use std::sync::Arc;

use chrono::Duration;
use orchestator_agent_generic::CommandAgent;
use orchestator_core::CoreResult;
use orchestator_core::ports::{Clock, SessionRepo, SystemClock};
use orchestator_core::registry::AgentRegistry;
use orchestator_core::services::{ProjectService, SessionDeps, SessionService};
use orchestator_pty::PortablePtySpawner;
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo};

pub const IDLE_MINUTES: i64 = 5;

pub struct AppState {
    pub projects: ProjectService,
    pub sessions: Arc<SessionService>,
    pub agents: Arc<AgentRegistry>,
}

impl AppState {
    pub fn init(db_path: &Path) -> CoreResult<Self> {
        let db = Db::open(db_path)?;
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let project_repo = Arc::new(SqliteProjectRepo::new(db.clone()));
        let session_repo = Arc::new(SqliteSessionRepo::new(db));
        session_repo.close_dangling()?;

        let mut agents = AgentRegistry::new();
        agents.register(Arc::new(CommandAgent::default_shell()))?;
        // Plan 2 sustituye esto por el adaptador completo `agent-claude-code`.
        agents.register(Arc::new(CommandAgent::new("claude-code", "Claude Code", "claude", vec![])))?;
        let agents = Arc::new(agents);

        let sessions = SessionService::new(SessionDeps {
            projects: project_repo.clone(),
            sessions: session_repo,
            agents: agents.clone(),
            pty: Arc::new(PortablePtySpawner),
            clock: clock.clone(),
            idle: Duration::minutes(IDLE_MINUTES),
        });

        Ok(Self { projects: ProjectService::new(project_repo, clock), sessions, agents })
    }
}
```

Run: `cargo test -p orchestator-app` → PASS.

- [ ] **Step 3: Comandos de proyectos**

`app/src-tauri/src/commands.rs`:
```rust
use orchestator_core::CoreError;
use orchestator_core::domain::{NewProject, Project, ProjectId};
use orchestator_core::ports::AgentInfo;
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

pub fn err(e: CoreError) -> String {
    e.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    #[serde(flatten)]
    pub project: Project,
    pub path_exists: bool,
}

#[tauri::command]
pub fn ping() -> &'static str {
    "pong"
}

#[tauri::command]
pub fn project_list(state: State<'_, AppState>, include_archived: bool) -> Result<Vec<ProjectDto>, String> {
    let projects = state.projects.list(include_archived).map_err(err)?;
    Ok(projects
        .into_iter()
        .map(|project| ProjectDto { path_exists: project.path.is_dir(), project })
        .collect())
}

#[tauri::command]
pub fn project_create(state: State<'_, AppState>, input: NewProject) -> Result<Project, String> {
    state.projects.create(input).map_err(err)
}

#[tauri::command]
pub fn project_update(state: State<'_, AppState>, project: Project) -> Result<Project, String> {
    state.projects.update(project).map_err(err)
}

#[tauri::command]
pub fn project_archive(state: State<'_, AppState>, id: ProjectId) -> Result<(), String> {
    state.projects.archive(&id).map_err(err)
}

#[tauri::command]
pub fn agent_list(state: State<'_, AppState>) -> Vec<AgentInfo> {
    state.agents.list()
}
```

`app/src-tauri/src/lib.rs`:
```rust
mod commands;
mod state;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let state = state::AppState::init(&dir.join("orchestator.db"))?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::project_list,
            commands::project_create,
            commands::project_update,
            commands::project_archive,
            commands::agent_list,
        ])
        .run(tauri::generate_context!())
        .expect("error al ejecutar Orchestator");
}
```

Run: `cargo build -p orchestator-app` → OK.

- [ ] **Step 4: Contrato TS**

`app/src/types.ts`:
```ts
export interface Project {
  id: string;
  name: string;
  path: string;
  defaultAgent: string;
  tags: string[];
  createdAt: string;
  archived: boolean;
}
export interface ProjectDto extends Project {
  pathExists: boolean;
}
export interface NewProject {
  name: string;
  path: string;
  defaultAgent: string;
  tags: string[];
}
export interface AgentInfo {
  id: string;
  name: string;
}
export interface Session {
  id: string;
  projectId: string;
  agentId: string;
  startedAt: string;
  endedAt: string | null;
  totalSecs: number;
  activeSecs: number;
  exitCode: number | null;
}
export interface TimeTotals {
  totalSecs: number;
  activeSecs: number;
  sessions: number;
}
export interface TimeSummary {
  today: TimeTotals;
  week: TimeTotals;
}
export type TermEvent = { type: "output"; data: string } | { type: "exit"; code: number | null };
```

`app/src/api.ts`:
```ts
import { Channel, invoke } from "@tauri-apps/api/core";
import type { AgentInfo, NewProject, Project, ProjectDto, Session, TermEvent, TimeSummary } from "./types";

// Contrato completo con el backend. Los comandos de sesión (Task 11) y
// métricas (Task 12) se registran en Rust en esas tasks.
export const api = {
  listProjects: (includeArchived = false) => invoke<ProjectDto[]>("project_list", { includeArchived }),
  createProject: (input: NewProject) => invoke<Project>("project_create", { input }),
  updateProject: (project: Project) => invoke<Project>("project_update", { project }),
  archiveProject: (id: string) => invoke<void>("project_archive", { id }),
  listAgents: () => invoke<AgentInfo[]>("agent_list"),
  startSession: (projectId: string, agentId: string | null, cols: number, rows: number, onEvent: Channel<TermEvent>) =>
    invoke<Session>("session_start", { projectId, agentId, cols, rows, onEvent }),
  writeSession: (id: string, data: string) => invoke<void>("session_write", { id, data }),
  resizeSession: (id: string, cols: number, rows: number) => invoke<void>("session_resize", { id, cols, rows }),
  closeSession: (id: string) => invoke<Session>("session_close", { id }),
  projectTime: (projectId: string) => invoke<TimeSummary>("project_time", { projectId }),
  projectSessions: (projectId: string) => invoke<Session[]>("project_sessions", { projectId }),
};
```

- [ ] **Step 5: Componentes de proyectos**

`app/src/components/ProjectForm.tsx`:
```tsx
import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import type { AgentInfo, Project } from "../types";

interface Props {
  agents: AgentInfo[];
  initial?: Project;
  onDone: () => void;
  onCancel: () => void;
}

export function ProjectForm({ agents, initial, onDone, onCancel }: Props) {
  const qc = useQueryClient();
  const [name, setName] = useState(initial?.name ?? "");
  const [path, setPath] = useState(initial?.path ?? "");
  const [defaultAgent, setDefaultAgent] = useState(initial?.defaultAgent ?? agents[0]?.id ?? "shell");
  const [tags, setTags] = useState((initial?.tags ?? []).join(", "));

  const mutation = useMutation({
    mutationFn: async () => {
      const tagList = tags.split(",").map((t) => t.trim()).filter(Boolean);
      if (initial) return api.updateProject({ ...initial, name, path, defaultAgent, tags: tagList });
      return api.createProject({ name, path, defaultAgent, tags: tagList });
    },
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["projects"] });
      onDone();
    },
  });

  return (
    <form className="form" onSubmit={(e) => { e.preventDefault(); mutation.mutate(); }}>
      <label>Nombre<input value={name} onChange={(e) => setName(e.target.value)} required /></label>
      <label>Ruta absoluta<input value={path} onChange={(e) => setPath(e.target.value)} placeholder="E:\mi-proyecto" required /></label>
      <label>
        Agente por defecto
        <select value={defaultAgent} onChange={(e) => setDefaultAgent(e.target.value)}>
          {agents.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
        </select>
      </label>
      <label>Etiquetas (separadas por coma)<input value={tags} onChange={(e) => setTags(e.target.value)} placeholder="rust, cliente-x" /></label>
      {mutation.error && <p className="error">{String(mutation.error)}</p>}
      <div className="row">
        <button type="submit" className="primary" disabled={mutation.isPending}>{initial ? "Guardar" : "Crear"}</button>
        <button type="button" onClick={onCancel}>Cancelar</button>
      </div>
    </form>
  );
}
```

`app/src/components/ProjectSidebar.tsx`:
```tsx
import { useState } from "react";
import type { AgentInfo, ProjectDto } from "../types";
import { ProjectForm } from "./ProjectForm";

interface Props {
  projects: ProjectDto[];
  agents: AgentInfo[];
  selectedId: string | null;
  onSelect: (id: string) => void;
}

export function ProjectSidebar({ projects, agents, selectedId, onSelect }: Props) {
  const [adding, setAdding] = useState(false);
  return (
    <aside className="sidebar">
      <header>
        <h1>Orchestator</h1>
        <button onClick={() => setAdding((a) => !a)}>+ Proyecto</button>
      </header>
      {adding && <ProjectForm agents={agents} onDone={() => setAdding(false)} onCancel={() => setAdding(false)} />}
      <ul className="project-list">
        {projects.map((p) => (
          <li key={p.id} className={p.id === selectedId ? "selected" : ""} onClick={() => onSelect(p.id)}>
            <span className="name">{p.name}</span>
            {!p.pathExists && <span className="warn" title="La ruta no existe">⚠</span>}
          </li>
        ))}
      </ul>
      {projects.length === 0 && !adding && <p className="muted">Añade tu primer proyecto.</p>}
    </aside>
  );
}
```

`app/src/components/ProjectView.tsx`:
```tsx
import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import type { AgentInfo, ProjectDto } from "../types";
import { ProjectForm } from "./ProjectForm";

interface Props {
  project: ProjectDto;
  agents: AgentInfo[];
  onArchived: () => void;
}

export function ProjectView({ project, agents, onArchived }: Props) {
  const qc = useQueryClient();
  const [editing, setEditing] = useState(false);
  const archive = useMutation({
    mutationFn: () => api.archiveProject(project.id),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["projects"] });
      onArchived();
    },
  });

  if (editing) {
    return (
      <section className="project-view">
        <ProjectForm agents={agents} initial={project} onDone={() => setEditing(false)} onCancel={() => setEditing(false)} />
      </section>
    );
  }

  return (
    <section className="project-view">
      <header>
        <div>
          <h2>{project.name}</h2>
          <code>{project.path}</code>
          {!project.pathExists && <span className="error"> — la ruta no existe</span>}
          <div className="tags">{project.tags.map((t) => <span key={t} className="tag">{t}</span>)}</div>
        </div>
        <div className="row">
          <button onClick={() => setEditing(true)}>Editar</button>
          <button onClick={() => archive.mutate()}>Archivar</button>
        </div>
      </header>
      {archive.error && <p className="error">{String(archive.error)}</p>}
    </section>
  );
}
```

`app/src/App.tsx`:
```tsx
import { useState } from "react";
import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { api } from "./api";
import { ProjectSidebar } from "./components/ProjectSidebar";
import { ProjectView } from "./components/ProjectView";

const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <Shell />
    </QueryClientProvider>
  );
}

function Shell() {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const projects = useQuery({ queryKey: ["projects"], queryFn: () => api.listProjects() });
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.listAgents });
  const list = projects.data ?? [];
  const agentList = agents.data ?? [];
  const selected = list.find((p) => p.id === selectedId) ?? null;

  return (
    <div className="layout">
      <ProjectSidebar projects={list} agents={agentList} selectedId={selectedId} onSelect={setSelectedId} />
      <main className="main">
        {projects.error && <p className="error">{String(projects.error)}</p>}
        {selected ? (
          <ProjectView project={selected} agents={agentList} onArchived={() => setSelectedId(null)} />
        ) : (
          <p className="muted empty">Selecciona o crea un proyecto.</p>
        )}
      </main>
    </div>
  );
}
```

- [ ] **Step 6: Verificar**

Run: `pnpm -C app build` → OK (typecheck incluido). `pnpm -C app test` → PASS.
Run: `cargo test --workspace` → PASS. Clippy limpio.
Manual (`pnpm tauri dev` en `app/`): crear proyecto "Orchestator" con ruta `E:\Orchestator` y agente Shell → aparece en el sidebar; editar nombre → se actualiza; crear otro con ruta inexistente → se muestra ⚠; archivar → desaparece; ruta relativa → error de validación visible en el formulario. Reiniciar la app → los proyectos persisten.

- [ ] **Step 7: Commit**

```bash
git add app
git commit -m "feat(app): composition root, project commands and project UI"
```

---

### Task 11: Terminales embebidas (sesiones + xterm en pestañas)

**Files:**
- Create: `app/src-tauri/src/utf8_stream.rs`, `app/src-tauri/src/term_sink.rs`, `app/src/components/TerminalPane.tsx`, `app/src/components/TerminalTabs.tsx`
- Modify: `app/src-tauri/src/lib.rs`, `app/src-tauri/src/commands.rs`, `app/src/components/ProjectView.tsx`, `app/src/App.tsx`

**Interfaces:**
- Consumes: `SessionService::{start, write, resize, close}`, `OutputSink`, `PtySize`, `api.startSession/writeSession/resizeSession/closeSession`, `TermEvent`.
- Produces: `Utf8Stream::push(&mut self, &[u8]) -> String`; `TermEvent` (serde `{"type":"output","data"}` / `{"type":"exit","code"}`); `ChannelSink::new(Channel<TermEvent>)`; comandos `session_start(project_id, agent_id: Option<String>, cols, rows, on_event: Channel<TermEvent>) -> Session`, `session_write(id, data: String)`, `session_resize(id, cols, rows)`, `session_close(id) -> Session`. En TS: `TerminalTab { key, projectId, agentId, title, exited }`.

- [ ] **Step 1: Tests de Utf8Stream (fallan)**

`app/src-tauri/src/utf8_stream.rs` (solo tests por ahora):
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_passes_through() {
        let mut s = Utf8Stream::default();
        assert_eq!(s.push(b"hola"), "hola");
    }

    #[test]
    fn multibyte_split_across_chunks() {
        let bytes = "é".as_bytes();
        let mut s = Utf8Stream::default();
        assert_eq!(s.push(&bytes[..1]), "");
        assert_eq!(s.push(&bytes[1..]), "é");
    }

    #[test]
    fn four_byte_char_split_in_three() {
        let bytes = "🦀".as_bytes();
        let mut s = Utf8Stream::default();
        assert_eq!(s.push(&bytes[..1]), "");
        assert_eq!(s.push(&bytes[1..3]), "");
        assert_eq!(s.push(&bytes[3..]), "🦀");
    }

    #[test]
    fn invalid_bytes_are_replaced() {
        let mut s = Utf8Stream::default();
        assert_eq!(s.push(&[b'a', 0xFF, b'b']), "a\u{FFFD}b");
    }
}
```

En `app/src-tauri/src/lib.rs` añadir `mod term_sink;` y `mod utf8_stream;`. Crear `term_sink.rs` vacío por ahora.

Run: `cargo test -p orchestator-app utf8` → FAIL de compilación.

- [ ] **Step 2: Implementar Utf8Stream y ChannelSink**

Encima de los tests en `app/src-tauri/src/utf8_stream.rs`:
```rust
/// Decodifica UTF-8 por trozos: guarda bytes incompletos del final hasta
/// el siguiente `push`, y reemplaza bytes inválidos por U+FFFD.
#[derive(Default)]
pub struct Utf8Stream {
    pending: Vec<u8>,
}

impl Utf8Stream {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut out = String::new();
        loop {
            match std::str::from_utf8(&self.pending) {
                Ok(s) => {
                    out.push_str(s);
                    self.pending.clear();
                    break;
                }
                Err(e) => {
                    let valid = e.valid_up_to();
                    out.push_str(std::str::from_utf8(&self.pending[..valid]).expect("prefijo válido"));
                    match e.error_len() {
                        Some(len) => {
                            out.push('\u{FFFD}');
                            self.pending.drain(..valid + len);
                        }
                        None => {
                            self.pending.drain(..valid);
                            break;
                        }
                    }
                }
            }
        }
        out
    }
}
```

`app/src-tauri/src/term_sink.rs`:
```rust
use std::sync::Mutex;

use orchestator_core::ports::OutputSink;
use serde::Serialize;
use tauri::ipc::Channel;

use crate::utf8_stream::Utf8Stream;

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TermEvent {
    Output { data: String },
    Exit { code: Option<i32> },
}

/// Reenvía la salida del PTY a la pestaña xterm por un Channel de Tauri.
pub struct ChannelSink {
    channel: Channel<TermEvent>,
    decoder: Mutex<Utf8Stream>,
}

impl ChannelSink {
    pub fn new(channel: Channel<TermEvent>) -> Self {
        Self { channel, decoder: Mutex::new(Utf8Stream::default()) }
    }
}

impl OutputSink for ChannelSink {
    fn on_output(&self, data: &[u8]) {
        let text = self.decoder.lock().unwrap().push(data);
        if !text.is_empty() {
            let _ = self.channel.send(TermEvent::Output { data: text });
        }
    }

    fn on_exit(&self, code: Option<i32>) {
        let _ = self.channel.send(TermEvent::Exit { code });
    }
}
```

Run: `cargo test -p orchestator-app` → PASS.

- [ ] **Step 3: Comandos de sesión**

Añadir a `app/src-tauri/src/commands.rs` (imports arriba, funciones al final):
```rust
use std::sync::Arc;

use orchestator_core::domain::{Session, SessionId};
use orchestator_core::ports::PtySize;
use tauri::ipc::Channel;

use crate::term_sink::{ChannelSink, TermEvent};

#[tauri::command]
pub fn session_start(
    state: State<'_, AppState>,
    project_id: ProjectId,
    agent_id: Option<String>,
    cols: u16,
    rows: u16,
    on_event: Channel<TermEvent>,
) -> Result<Session, String> {
    let sink = Arc::new(ChannelSink::new(on_event));
    state
        .sessions
        .start(&project_id, agent_id.as_deref(), PtySize { cols, rows }, sink)
        .map_err(err)
}

#[tauri::command]
pub fn session_write(state: State<'_, AppState>, id: SessionId, data: String) -> Result<(), String> {
    state.sessions.write(&id, data.as_bytes()).map_err(err)
}

#[tauri::command]
pub fn session_resize(state: State<'_, AppState>, id: SessionId, cols: u16, rows: u16) -> Result<(), String> {
    state.sessions.resize(&id, PtySize { cols, rows }).map_err(err)
}

#[tauri::command]
pub fn session_close(state: State<'_, AppState>, id: SessionId) -> Result<Session, String> {
    state.sessions.close(&id).map_err(err)
}
```

En `app/src-tauri/src/lib.rs`, añadir al `generate_handler!`: `commands::session_start, commands::session_write, commands::session_resize, commands::session_close,`.

Run: `cargo build -p orchestator-app` → OK. Clippy limpio.

- [ ] **Step 4: Componentes de terminal**

`app/src/components/TerminalPane.tsx`:
```tsx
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
```

`app/src/components/TerminalTabs.tsx`:
```tsx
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
```

Reemplazar `app/src/components/ProjectView.tsx` por (añade selector de agente + "Abrir agente"):
```tsx
import { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import type { AgentInfo, ProjectDto } from "../types";
import { ProjectForm } from "./ProjectForm";

interface Props {
  project: ProjectDto;
  agents: AgentInfo[];
  onOpenAgent: (project: ProjectDto, agentId: string) => void;
  onArchived: () => void;
}

export function ProjectView({ project, agents, onOpenAgent, onArchived }: Props) {
  const qc = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [agentId, setAgentId] = useState(project.defaultAgent);
  useEffect(() => setAgentId(project.defaultAgent), [project.id, project.defaultAgent]);

  const archive = useMutation({
    mutationFn: () => api.archiveProject(project.id),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["projects"] });
      onArchived();
    },
  });

  if (editing) {
    return (
      <section className="project-view">
        <ProjectForm agents={agents} initial={project} onDone={() => setEditing(false)} onCancel={() => setEditing(false)} />
      </section>
    );
  }

  return (
    <section className="project-view">
      <header>
        <div>
          <h2>{project.name}</h2>
          <code>{project.path}</code>
          {!project.pathExists && <span className="error"> — la ruta no existe</span>}
          <div className="tags">{project.tags.map((t) => <span key={t} className="tag">{t}</span>)}</div>
        </div>
        <div className="row">
          <select value={agentId} onChange={(e) => setAgentId(e.target.value)}>
            {agents.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
          </select>
          <button className="primary" disabled={!project.pathExists} onClick={() => onOpenAgent(project, agentId)}>
            Abrir agente
          </button>
          <button onClick={() => setEditing(true)}>Editar</button>
          <button onClick={() => archive.mutate()}>Archivar</button>
        </div>
      </header>
      {archive.error && <p className="error">{String(archive.error)}</p>}
    </section>
  );
}
```

Reemplazar `app/src/App.tsx` por:
```tsx
import { useCallback, useState } from "react";
import { QueryClient, QueryClientProvider, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "./api";
import { ProjectSidebar } from "./components/ProjectSidebar";
import { ProjectView } from "./components/ProjectView";
import { TerminalTabs } from "./components/TerminalTabs";
import type { TerminalTab } from "./components/TerminalPane";
import type { ProjectDto } from "./types";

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
  const [activeKey, setActiveKey] = useState<string | null>(null);

  const projects = useQuery({ queryKey: ["projects"], queryFn: () => api.listProjects() });
  const agents = useQuery({ queryKey: ["agents"], queryFn: api.listAgents });
  const list = projects.data ?? [];
  const agentList = agents.data ?? [];
  const selected = list.find((p) => p.id === selectedId) ?? null;

  const refreshMetrics = useCallback(() => {
    qc.invalidateQueries({ queryKey: ["time"] });
    qc.invalidateQueries({ queryKey: ["sessions"] });
  }, [qc]);

  const openAgent = (project: ProjectDto, agentId: string) => {
    const agentName = agentList.find((a) => a.id === agentId)?.name ?? agentId;
    const key = crypto.randomUUID();
    setTabs((t) => [...t, { key, projectId: project.id, agentId, title: `${project.name} · ${agentName}`, exited: false }]);
    setActiveKey(key);
  };

  const closeTab = (key: string) => {
    const next = tabs.filter((x) => x.key !== key);
    setTabs(next);
    if (activeKey === key) setActiveKey(next.at(-1)?.key ?? null);
    refreshMetrics();
  };

  // Reabrir = nueva key → TerminalPane se vuelve a montar y lanza otra sesión.
  const reopenTab = (key: string) => {
    const fresh = crypto.randomUUID();
    setTabs((t) => t.map((x) => (x.key === key ? { ...x, key: fresh, exited: false } : x)));
    setActiveKey(fresh);
  };

  const onExit = useCallback((key: string) => {
    setTabs((t) => t.map((x) => (x.key === key ? { ...x, exited: true } : x)));
    refreshMetrics();
  }, [refreshMetrics]);

  return (
    <div className="layout">
      <ProjectSidebar projects={list} agents={agentList} selectedId={selectedId} onSelect={setSelectedId} />
      <main className="main">
        {projects.error && <p className="error">{String(projects.error)}</p>}
        {selected ? (
          <ProjectView project={selected} agents={agentList} onOpenAgent={openAgent} onArchived={() => setSelectedId(null)} />
        ) : (
          <p className="muted empty">Selecciona o crea un proyecto.</p>
        )}
        <TerminalTabs
          tabs={tabs}
          activeKey={activeKey}
          onSelect={setActiveKey}
          onClose={closeTab}
          onReopen={reopenTab}
          onStarted={refreshMetrics}
          onExit={onExit}
        />
      </main>
    </div>
  );
}
```

Nota: si TypeScript se queja de que `onStarted={refreshMetrics}` no coincide con `(key, session) => void`, es válido en TS (menos parámetros es compatible); no cambiar la firma.

- [ ] **Step 5: Verificar**

Run: `pnpm -C app build` → OK. `cargo test --workspace` → PASS. Clippy limpio.
Manual (`pnpm tauri dev`):
1. Proyecto `E:\Orchestator`, agente Shell → "Abrir agente" → aparece PowerShell en `E:\Orchestator` (`pwd` lo confirma).
2. Escribir `echo ñandú 🦀` → se ve correctamente (UTF-8).
3. Redimensionar la ventana → `$Host.UI.RawUI.WindowSize` cambia.
4. Abrir una segunda pestaña (otro proyecto o el mismo) → cambiar entre pestañas conserva el contenido de cada una.
5. Escribir `exit` → la pestaña muestra `[proceso terminado (código 0)]` y "Reabrir"; pulsarlo lanza una sesión nueva.
6. Seleccionar agente "Claude Code" → se abre `claude` en la carpeta del proyecto y responde con interacción normal.
7. Cerrar pestaña con ✕ → el proceso muere (verificar en el Administrador de tareas que no queda `powershell.exe` huérfano de esa pestaña).

- [ ] **Step 6: Commit**

```bash
git add app
git commit -m "feat(app): embedded multi-tab terminals via PTY sessions and xterm"
```

---

### Task 12: Métricas de tiempo (flush periódico, resumen día/semana, UI)

**Files:**
- Create: `app/src-tauri/src/periods.rs`, `app/src/components/MetricsPanel.tsx`, `app/src/components/ProjectTimeBadge.tsx`
- Modify: `app/src-tauri/src/lib.rs`, `app/src-tauri/src/commands.rs`, `app/src/components/ProjectView.tsx`, `app/src/components/ProjectSidebar.tsx`

**Interfaces:**
- Consumes: `SessionService::{flush, close_all, time_totals, history}`, `api.projectTime`, `api.projectSessions`, `formatDuration`.
- Produces: `periods::{start_of_day, start_of_week}<Tz: TimeZone>(&DateTime<Tz>) -> DateTime<Utc>` (semana empieza lunes); comandos `project_time(project_id) -> TimeSummary { today, week }` y `project_sessions(project_id) -> Vec<Session>` (últimas 20).

- [ ] **Step 1: Tests de periods (fallan)**

`app/src-tauri/src/periods.rs` (solo tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn bogota(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<FixedOffset> {
        FixedOffset::west_opt(5 * 3600).unwrap().with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
    }
    fn utc(y: i32, m: u32, d: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap()
    }

    #[test]
    fn start_of_day_is_local_midnight() {
        assert_eq!(start_of_day(&bogota(2026, 11, 8, 15, 30)), utc(2026, 11, 8, 5));
    }

    #[test]
    fn week_starts_on_monday() {
        // 2026-11-08 es domingo → lunes 2026-11-02.
        assert_eq!(start_of_week(&bogota(2026, 11, 8, 15, 30)), utc(2026, 11, 2, 5));
        // Un lunes es su propio inicio de semana.
        assert_eq!(start_of_week(&bogota(2026, 11, 9, 8, 0)), utc(2026, 11, 9, 5));
    }
}
```

En `app/src-tauri/src/lib.rs` añadir `mod periods;`.

Run: `cargo test -p orchestator-app periods` → FAIL de compilación.

- [ ] **Step 2: Implementar periods**

Encima de los tests:
```rust
use chrono::{DateTime, Datelike, Days, NaiveDate, TimeZone, Utc};

pub fn start_of_day<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    local_midnight(now, now.date_naive())
}

/// Lunes 00:00 local de la semana de `now`.
pub fn start_of_week<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    let back = u64::from(now.weekday().num_days_from_monday());
    local_midnight(now, now.date_naive() - Days::new(back))
}

fn local_midnight<Tz: TimeZone>(now: &DateTime<Tz>, date: NaiveDate) -> DateTime<Utc> {
    let midnight = date.and_hms_opt(0, 0, 0).expect("medianoche válida");
    now.timezone()
        .from_local_datetime(&midnight)
        .earliest()
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|| now.with_timezone(&Utc))
}
```

Run: `cargo test -p orchestator-app` → PASS.

- [ ] **Step 3: Comandos de métricas, flush y cierre**

Añadir a `app/src-tauri/src/commands.rs`:
```rust
use chrono::Local;
use orchestator_core::domain::TimeTotals;

use crate::periods::{start_of_day, start_of_week};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeSummary {
    pub today: TimeTotals,
    pub week: TimeTotals,
}

#[tauri::command]
pub fn project_time(state: State<'_, AppState>, project_id: ProjectId) -> Result<TimeSummary, String> {
    let now = Local::now();
    Ok(TimeSummary {
        today: state.sessions.time_totals(&project_id, start_of_day(&now)).map_err(err)?,
        week: state.sessions.time_totals(&project_id, start_of_week(&now)).map_err(err)?,
    })
}

#[tauri::command]
pub fn project_sessions(state: State<'_, AppState>, project_id: ProjectId) -> Result<Vec<Session>, String> {
    state.sessions.history(&project_id, 20).map_err(err)
}
```

Reemplazar `app/src-tauri/src/lib.rs` por:
```rust
mod commands;
mod periods;
mod state;
mod term_sink;
mod utf8_stream;

use std::time::Duration;

use tauri::Manager;

use crate::state::AppState;

const FLUSH_EVERY: Duration = Duration::from_secs(30);

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let state = AppState::init(&dir.join("orchestator.db"))?;
            let sessions = state.sessions.clone();
            app.manage(state);
            // Persistencia periódica: un crash pierde como mucho 30 s de datos.
            std::thread::Builder::new().name("session-flush".into()).spawn(move || loop {
                std::thread::sleep(FLUSH_EVERY);
                if let Err(e) = sessions.flush() {
                    eprintln!("flush de sesiones falló: {e}");
                }
            })?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::project_list,
            commands::project_create,
            commands::project_update,
            commands::project_archive,
            commands::agent_list,
            commands::session_start,
            commands::session_write,
            commands::session_resize,
            commands::session_close,
            commands::project_time,
            commands::project_sessions,
        ])
        .build(tauri::generate_context!())
        .expect("error al construir Orchestator")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app.try_state::<AppState>() {
                    state.sessions.close_all();
                }
            }
        });
}
```

Run: `cargo build -p orchestator-app` → OK. Clippy limpio (si clippy sugiere colapsar el `if let` anidado, aplicar su sugerencia con let-chains).

- [ ] **Step 4: UI de métricas**

`app/src/components/ProjectTimeBadge.tsx`:
```tsx
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatDuration } from "../format";

export function ProjectTimeBadge({ projectId }: { projectId: string }) {
  const time = useQuery({ queryKey: ["time", projectId], queryFn: () => api.projectTime(projectId), refetchInterval: 30_000 });
  if (!time.data) return null;
  return (
    <span className="badge" title="Tiempo activo hoy / semana">
      {formatDuration(time.data.today.activeSecs)} · {formatDuration(time.data.week.activeSecs)}
    </span>
  );
}
```

`app/src/components/MetricsPanel.tsx`:
```tsx
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { formatDuration } from "../format";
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
  const sessions = useQuery({ queryKey: ["sessions", projectId], queryFn: () => api.projectSessions(projectId), refetchInterval: 30_000 });
  const t = time.data;

  return (
    <section className="metrics">
      <div className="stats">
        <Stat label="Hoy · activo" value={formatDuration(t?.today.activeSecs ?? 0)} />
        <Stat label="Hoy · total" value={formatDuration(t?.today.totalSecs ?? 0)} />
        <Stat label="Semana · activo" value={formatDuration(t?.week.activeSecs ?? 0)} />
        <Stat label="Semana · total" value={formatDuration(t?.week.totalSecs ?? 0)} />
        <Stat label="Sesiones (semana)" value={String(t?.week.sessions ?? 0)} />
      </div>
      {(time.error || sessions.error) && <p className="error">{String(time.error ?? sessions.error)}</p>}
      <table className="sessions">
        <thead>
          <tr><th>Inicio</th><th>Agente</th><th>Activo</th><th>Total</th><th>Estado</th></tr>
        </thead>
        <tbody>
          {(sessions.data ?? []).map((s) => (
            <tr key={s.id}>
              <td>{new Date(s.startedAt).toLocaleString()}</td>
              <td>{s.agentId}</td>
              <td>{formatDuration(s.activeSecs)}</td>
              <td>{formatDuration(s.totalSecs)}</td>
              <td>{status(s)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
```

En `app/src/components/ProjectView.tsx`:
- añadir import: `import { MetricsPanel } from "./MetricsPanel";`
- sustituir la línea `{archive.error && <p className="error">{String(archive.error)}</p>}` por:
```tsx
      {archive.error && <p className="error">{String(archive.error)}</p>}
      <MetricsPanel projectId={project.id} />
```

En `app/src/components/ProjectSidebar.tsx`:
- añadir import: `import { ProjectTimeBadge } from "./ProjectTimeBadge";`
- sustituir `{!p.pathExists && <span className="warn" title="La ruta no existe">⚠</span>}` por:
```tsx
            {!p.pathExists && <span className="warn" title="La ruta no existe">⚠</span>}
            <ProjectTimeBadge projectId={p.id} />
```

- [ ] **Step 5: Verificar**

Run: `pnpm -C app build` y `pnpm -C app test` → OK. `cargo test --workspace` → PASS. Clippy limpio.
Manual (`pnpm tauri dev`):
1. Abrir Shell en un proyecto, teclear durante ~1 min → tras ≤30 s la tabla muestra la sesión "en curso" con activo/total creciendo.
2. Dejar la pestaña sin tocar 6 min (sin salida) y luego teclear algo → total ≈ tiempo real; activo excluye el hueco (active < total).
3. Cerrar la pestaña → estado "cerrada"; badge del sidebar actualizado.
4. Con una sesión abierta, matar la app desde el Administrador de tareas; reabrir → la sesión aparece cerrada con el total del último flush (no "en curso").

- [ ] **Step 6: Commit**

```bash
git add app
git commit -m "feat(app): time metrics with periodic flush, day/week summary and UI"
```

---

### Task 13: README + verificación end-to-end

**Files:**
- Create: `README.md`

- [ ] **Step 1: README**

`README.md`:
````markdown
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
````

- [ ] **Step 2: Verificación completa**

Run: `cargo test --workspace` → todo PASS (anotar número de tests).
Run: `cargo clippy --workspace --all-targets -- -D warnings` → limpio.
Run: `pnpm -C app test` y `pnpm -C app build` → OK.
Run: `pnpm -C app tauri build --debug` → genera el ejecutable sin errores.
Repetir el checklist manual de las Tasks 10, 11 y 12 sobre el build, con el proyecto `E:\Orchestator` y el agente Claude Code.

- [ ] **Step 3: Commit**

```bash
git add README.md
git commit -m "docs: README with architecture and dev commands"
```
