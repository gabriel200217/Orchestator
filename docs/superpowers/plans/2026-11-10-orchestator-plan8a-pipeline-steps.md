# Orchestator — Plan 8a: Pipeline de pasos con mattpocock/skills — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un pipeline de 9 pasos por proyecto (de `/setup-matt-pocock-skills` a `/triage`), donde cada paso lanza Claude Code con su skill como prompt inicial, solo se puede lanzar cuando sus dependencias están hechas o saltadas, pasa a "Por revisar" al cerrarse su sesión y lo marca como hecho el usuario. Orchestator detecta si falta el plugin y ofrece instalarlo en una Shell.

**Architecture:**
- `core`: dominio puro `domain/steps.rs` (plantilla, bloqueo, transiciones), puerto `StepRepo`, `StepService` (casos de uso + suscriptor de `SessionStarted`/`SessionEnded`), evento `StepsChanged`.
- Sesiones: `Session.step_id`, `LaunchCtx.initial_prompt`, `SessionService::start_with(LaunchOptions)`; `ClaudeCodeAgent` pasa el prompt como último argumento.
- SQLite: migración `008` con `steps`, `step_deps` y `sessions.step_id`.
- `agent-claude-code/src/skills.rs`: detección del plugin y del setup del repo.
- App: comandos de pasos, `steps://changed`. UI: subpestaña Pipeline.

**Tech Stack:** Rust 2024 (workspace), rusqlite, chrono, serde/serde_json, Tauri 2, React 19 + TS + TanStack Query, vitest.

**Spec:** `docs/superpowers/specs/2026-11-10-orchestator-plan8a-pipeline-steps-design.md`

## Global Constraints

- **Dependencias:** `core` no depende de ningún adaptador. No se añaden dependencias externas nuevas (ni Rust ni npm).
- **Estados de paso:** se serializan como `pending`, `in_progress`, `review`, `done`, `skipped`. Etiquetas: Pendiente · En curso · Por revisar · Hecho · Saltado. `done` y `skipped` desbloquean.
- **Plantilla:** keys `setup`, `grill`, `research`, `spec`, `tickets`, `implement`, `code_review`, `pr`, `verify`, en cadena lineal, agente `claude-code`, prompts exactos de la tabla del spec.
- **Mensajes de validación exactos** (`CoreError::Validation`):
  - `"el paso ya está en curso"`, `"el paso ya está hecho"`, `"el paso está saltado"`
  - `"bloqueado por: <títulos separados por \", \">"`
  - `"solo se puede marcar como hecho un paso por revisar"`
  - `"solo se puede saltar un paso pendiente"`, `"el paso no está saltado"`
  - `"el paso está en curso"` (editar prompt), `"el prompt no puede estar vacío"`
  - `"el proyecto ya tiene pipeline"`, `"el proyecto '<nombre>' está archivado"`
- **Bus de eventos:** `StepsChanged { project_id }` se publica tras guardar en `create_default`, `set_prompt`, `mark_done`, `skip`, `unskip` y `recover`. **El suscriptor de sesiones no publica** (`EventBus::publish` mantiene su `RwLock` de lectura durante la entrega; publicar desde un suscriptor lo re-entraría). La UI refresca los pasos con los `onStarted`/`onExit` de las terminales.
- **`SessionEnded` puede llegar antes que `SessionStarted`** (proceso que sale al instante). El `StepService` lo cubre con un conjunto de sesiones terminadas antes de empezar, y serializa sus dos manejadores con un mismo `Mutex`.
- **Prompt inicial:** no se pasa al continuar una conversación (`resume_from`). Un prompt vacío o solo espacios cuenta como ninguno.
- **Instalación:** `claude plugin install mattpocock-skills@claude-plugins-official`, escrito en una pestaña Shell con `\r` al final.
- **Fechas:** epoch ms en SQLite (`time::to_ms` / `from_ms`).
- **Textos:** toda la UI en español.
- **Verificación al final de cada task:** siempre `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --all -- --check`; en las tasks de frontend, además `pnpm -C app test` y `pnpm -C app build`.
- **Commits:** terminan con la línea `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Se trabaja en la rama `plan8a-steps`.

## Mapa de archivos

| Archivo | Cambio |
|---|---|
| `crates/core/src/domain/ids.rs` | `StepId`. |
| `crates/core/src/domain/steps.rs` | Nuevo. `StepStatus`, `Step`, `StepDep`, `StepView`, `ProjectPipeline`, `LaunchPlan`, plantilla, `instantiate_pipeline`, `blocked_by`, transiciones. |
| `crates/core/src/domain/mod.rs` | Registra `steps`. |
| `crates/core/src/domain/session.rs` | `Session.step_id`. |
| `crates/core/src/ports/steps.rs` | Nuevo. `StepRepo`. |
| `crates/core/src/ports/agent.rs` | `LaunchCtx.initial_prompt` (sin `Copy`). |
| `crates/core/src/events.rs` | `StepsChanged`. |
| `crates/core/src/testing.rs` | `InMemoryStepRepo`; `StaticAgent` refleja el prompt. |
| `crates/core/src/services/session_service.rs` | `LaunchOptions`, `start_with`. |
| `crates/core/src/services/step_service.rs` | Nuevo. `StepService`. |
| `crates/adapter-sqlite/migrations/008_steps.sql` | Nuevo. |
| `crates/adapter-sqlite/src/steps.rs` | Nuevo. `SqliteStepRepo`. |
| `crates/adapter-sqlite/src/{db,lib,sessions}.rs` | Migración 008, export, columna `step_id`. |
| `crates/adapter-sqlite/tests/steps.rs` | Nuevo. |
| `crates/agent-claude-code/src/{agent,skills,lib}.rs` | Prompt posicional; detección. |
| `crates/agent-generic/src/lib.rs` | Literal de `LaunchCtx` en tests. |
| `app/src-tauri/src/{commands,state,usage_events,lib}.rs` | Comandos, composición, `steps://changed`. |
| `app/src/{types,api,pipeline,terminals}.ts` (+ tests) | Tipos, API, lógica pura. |
| `app/src/components/TerminalPane.tsx`, `App.tsx`, `ProjectView.tsx` | Prompt/paso/entrada inicial, subpestaña Pipeline. |
| `app/src/components/pipeline/*` | Nuevo. `PipelinePanel`, `StepRow`, `SkillsBanner`, `useStepRun`. |
| `app/src/styles.css` | Estilos del pipeline. |

---

### Task 0: Rama

- [ ] **Step 1:** Comprueba con `git status` que el árbol esté limpio y que estás en `master`. Luego `git checkout -b plan8a-steps`.

---

### Task 1: Dominio de pasos (funciones puras)

**Files:**
- Modify: `crates/core/src/domain/ids.rs`, `crates/core/src/domain/mod.rs`
- Create: `crates/core/src/domain/steps.rs`

**Interfaces:**
- Produces (todo `pub` en `orchestator_core::domain`): `StepId`; `StepStatus` (`ALL`, `as_str`, `unblocks`, `FromStr`); `Step` y sus métodos `check_launch(&self, blockers: &[String]) -> CoreResult<()>`, `mark_done(&mut self, now)`, `skip(&mut self, now)`, `unskip(&mut self, now)`, `set_prompt(&mut self, raw: &str, now)` (los cuatro `-> CoreResult<()>`), `started(&mut self, session: SessionId, now)`, `ended(&mut self, now) -> bool`; `StepDep { step_id, depends_on }`; `StepTemplate`; `PIPELINE_AGENT`; `DEFAULT_PIPELINE: [StepTemplate; 9]`; `instantiate_pipeline(project_id, setup_done, now) -> (Vec<Step>, Vec<StepDep>)`; `blocked_by(step_id, deps: &[StepDep], steps: &[Step]) -> Vec<StepId>`; `StepView { step, blocked_by }`; `ProjectPipeline { steps }`; `LaunchPlan { step_id, project_id, agent_id, prompt }`.

- [ ] **Step 1: Añadir el id.** Al final de `crates/core/src/domain/ids.rs`: `id_type!(StepId);`

- [ ] **Step 2: Registrar el módulo.** En `crates/core/src/domain/mod.rs` añade `mod steps;` después de `mod session;` y `pub use steps::*;` después de `pub use session::*;`.

- [ ] **Step 3: Escribir el dominio con sus tests.** Crea `crates/core/src/domain/steps.rs`:

```rust
//! Pasos del pipeline: un agente que arranca con una skill (prompt inicial) y que
//! solo se puede lanzar cuando sus dependencias están hechas o saltadas.
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{ProjectId, SessionId, StepId};
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    InProgress,
    Review,
    Done,
    Skipped,
}

impl StepStatus {
    pub const ALL: [StepStatus; 5] = [
        StepStatus::Pending,
        StepStatus::InProgress,
        StepStatus::Review,
        StepStatus::Done,
        StepStatus::Skipped,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            StepStatus::Pending => "pending",
            StepStatus::InProgress => "in_progress",
            StepStatus::Review => "review",
            StepStatus::Done => "done",
            StepStatus::Skipped => "skipped",
        }
    }

    /// Ya no bloquea a los pasos que dependen de él.
    pub fn unblocks(self) -> bool {
        matches!(self, StepStatus::Done | StepStatus::Skipped)
    }
}

impl FromStr for StepStatus {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        StepStatus::ALL
            .into_iter()
            .find(|st| st.as_str() == s)
            .ok_or_else(|| CoreError::Validation(format!("estado de paso inválido: {s}")))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: StepId,
    pub project_id: ProjectId,
    /// Estable dentro del proyecto (`setup`, `grill`, …).
    pub key: String,
    pub title: String,
    pub prompt: String,
    pub agent_id: String,
    pub status: StepStatus,
    pub position: i64,
    pub last_session_id: Option<SessionId>,
    pub updated_at: DateTime<Utc>,
}

/// `step_id` no se puede lanzar hasta que `depends_on` esté hecho o saltado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepDep {
    pub step_id: StepId,
    pub depends_on: StepId,
}

pub struct StepTemplate {
    pub key: &'static str,
    pub title: &'static str,
    pub prompt: &'static str,
    pub depends_on: &'static [&'static str],
}

/// Agente de todos los pasos de la plantilla.
pub const PIPELINE_AGENT: &str = "claude-code";

pub const DEFAULT_PIPELINE: [StepTemplate; 9] = [
    StepTemplate { key: "setup", title: "Configurar repo", prompt: "/setup-matt-pocock-skills", depends_on: &[] },
    StepTemplate { key: "grill", title: "Inicio", prompt: "/grill-with-docs", depends_on: &["setup"] },
    StepTemplate { key: "research", title: "Elegir herramientas", prompt: "/research", depends_on: &["grill"] },
    StepTemplate { key: "spec", title: "Spec", prompt: "/to-spec", depends_on: &["research"] },
    StepTemplate { key: "tickets", title: "Tickets", prompt: "/to-tickets", depends_on: &["spec"] },
    StepTemplate { key: "implement", title: "Implementación", prompt: "/implement", depends_on: &["tickets"] },
    StepTemplate { key: "code_review", title: "Test y revisión", prompt: "/code-review", depends_on: &["implement"] },
    StepTemplate { key: "pr", title: "Despliegue", prompt: "/pr", depends_on: &["code_review"] },
    StepTemplate { key: "verify", title: "Verificación", prompt: "/triage", depends_on: &["pr"] },
];

/// Copia la plantilla para un proyecto. Con `setup_done`, el paso `setup` nace hecho.
pub fn instantiate_pipeline(
    project_id: ProjectId,
    setup_done: bool,
    now: DateTime<Utc>,
) -> (Vec<Step>, Vec<StepDep>) {
    let steps: Vec<Step> = DEFAULT_PIPELINE
        .iter()
        .enumerate()
        .map(|(i, t)| Step {
            id: StepId::new(),
            project_id,
            key: t.key.into(),
            title: t.title.into(),
            prompt: t.prompt.into(),
            agent_id: PIPELINE_AGENT.into(),
            status: if setup_done && t.key == "setup" {
                StepStatus::Done
            } else {
                StepStatus::Pending
            },
            position: i as i64,
            last_session_id: None,
            updated_at: now,
        })
        .collect();
    let id_of = |key: &str| {
        steps
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.id)
            .expect("dependencia que no está en la plantilla")
    };
    let deps = DEFAULT_PIPELINE
        .iter()
        .flat_map(|t| t.depends_on.iter().map(move |d| (t.key, *d)))
        .map(|(key, dep)| StepDep {
            step_id: id_of(key),
            depends_on: id_of(dep),
        })
        .collect();
    (steps, deps)
}

/// Dependencias de `step_id` que todavía no están hechas ni saltadas.
pub fn blocked_by(step_id: StepId, deps: &[StepDep], steps: &[Step]) -> Vec<StepId> {
    deps.iter()
        .filter(|d| d.step_id == step_id)
        .filter(|d| {
            steps
                .iter()
                .find(|s| s.id == d.depends_on)
                .is_some_and(|s| !s.status.unblocks())
        })
        .map(|d| d.depends_on)
        .collect()
}

fn invalid(msg: &str) -> CoreError {
    CoreError::Validation(msg.into())
}

impl Step {
    /// Se puede lanzar desde `pending` o `review` si no hay dependencias abiertas.
    /// `blockers` son los títulos de esas dependencias.
    pub fn check_launch(&self, blockers: &[String]) -> CoreResult<()> {
        match self.status {
            StepStatus::InProgress => Err(invalid("el paso ya está en curso")),
            StepStatus::Done => Err(invalid("el paso ya está hecho")),
            StepStatus::Skipped => Err(invalid("el paso está saltado")),
            StepStatus::Pending | StepStatus::Review if !blockers.is_empty() => Err(
                CoreError::Validation(format!("bloqueado por: {}", blockers.join(", "))),
            ),
            StepStatus::Pending | StepStatus::Review => Ok(()),
        }
    }

    pub fn mark_done(&mut self, now: DateTime<Utc>) -> CoreResult<()> {
        if self.status != StepStatus::Review {
            return Err(invalid("solo se puede marcar como hecho un paso por revisar"));
        }
        self.status = StepStatus::Done;
        self.updated_at = now;
        Ok(())
    }

    pub fn skip(&mut self, now: DateTime<Utc>) -> CoreResult<()> {
        if self.status != StepStatus::Pending {
            return Err(invalid("solo se puede saltar un paso pendiente"));
        }
        self.status = StepStatus::Skipped;
        self.updated_at = now;
        Ok(())
    }

    pub fn unskip(&mut self, now: DateTime<Utc>) -> CoreResult<()> {
        if self.status != StepStatus::Skipped {
            return Err(invalid("el paso no está saltado"));
        }
        self.status = StepStatus::Pending;
        self.updated_at = now;
        Ok(())
    }

    pub fn set_prompt(&mut self, raw: &str, now: DateTime<Utc>) -> CoreResult<()> {
        if self.status == StepStatus::InProgress {
            return Err(invalid("el paso está en curso"));
        }
        let prompt = raw.trim();
        if prompt.is_empty() {
            return Err(invalid("el prompt no puede estar vacío"));
        }
        self.prompt = prompt.to_string();
        self.updated_at = now;
        Ok(())
    }

    /// Se abrió una sesión de este paso.
    pub fn started(&mut self, session: SessionId, now: DateTime<Utc>) {
        self.status = StepStatus::InProgress;
        self.last_session_id = Some(session);
        self.updated_at = now;
    }

    /// Se cerró una sesión de este paso: de `in_progress` a `review`. Devuelve si cambió.
    pub fn ended(&mut self, now: DateTime<Utc>) -> bool {
        if self.status != StepStatus::InProgress {
            return false;
        }
        self.status = StepStatus::Review;
        self.updated_at = now;
        true
    }
}

/// Un paso con sus dependencias abiertas, para la UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    #[serde(flatten)]
    pub step: Step,
    pub blocked_by: Vec<StepId>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPipeline {
    /// Por `position`. Vacío si el proyecto no tiene pipeline.
    pub steps: Vec<StepView>,
}

/// Lo que la UI necesita para abrir la pestaña de un paso.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPlan {
    pub step_id: StepId,
    pub project_id: ProjectId,
    pub agent_id: String,
    pub prompt: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    fn pipeline(setup_done: bool) -> (Vec<Step>, Vec<StepDep>) {
        instantiate_pipeline(ProjectId::new(), setup_done, now())
    }

    fn by_key<'a>(steps: &'a mut [Step], key: &str) -> &'a mut Step {
        steps.iter_mut().find(|s| s.key == key).unwrap()
    }

    #[test]
    fn template_is_a_linear_chain_of_nine_claude_steps() {
        let (steps, deps) = pipeline(false);
        let keys: Vec<&str> = steps.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(
            keys,
            ["setup", "grill", "research", "spec", "tickets", "implement", "code_review", "pr", "verify"]
        );
        assert!(steps.iter().enumerate().all(|(i, s)| s.position == i as i64));
        assert!(steps.iter().all(|s| s.agent_id == "claude-code" && s.status == StepStatus::Pending));
        assert_eq!(steps[0].prompt, "/setup-matt-pocock-skills");
        assert_eq!(steps[8].prompt, "/triage");
        assert_eq!(deps.len(), 8);
        for (i, d) in deps.iter().enumerate() {
            assert_eq!((d.step_id, d.depends_on), (steps[i + 1].id, steps[i].id));
        }
    }

    #[test]
    fn setup_done_marks_only_the_setup_step() {
        let (steps, _) = pipeline(true);
        assert_eq!(steps[0].status, StepStatus::Done);
        assert!(steps[1..].iter().all(|s| s.status == StepStatus::Pending));
    }

    #[test]
    fn done_and_skipped_dependencies_unblock() {
        let (mut steps, deps) = pipeline(false);
        let grill = steps[1].id;
        assert_eq!(blocked_by(grill, &deps, &steps), vec![steps[0].id]);
        steps[0].status = StepStatus::Done;
        assert!(blocked_by(grill, &deps, &steps).is_empty());
        steps[0].status = StepStatus::Skipped;
        assert!(blocked_by(grill, &deps, &steps).is_empty());
        steps[0].status = StepStatus::Review;
        assert_eq!(blocked_by(grill, &deps, &steps).len(), 1);
        assert!(blocked_by(steps[0].id, &deps, &steps).is_empty());
    }

    #[test]
    fn launch_rules_and_messages() {
        let (mut steps, _) = pipeline(false);
        let s = by_key(&mut steps, "spec");
        assert!(s.check_launch(&[]).is_ok());
        let blocked = s.check_launch(&["Inicio".into(), "Elegir herramientas".into()]);
        assert_eq!(
            blocked.unwrap_err().to_string(),
            CoreError::Validation("bloqueado por: Inicio, Elegir herramientas".into()).to_string()
        );
        for (status, msg) in [
            (StepStatus::InProgress, "el paso ya está en curso"),
            (StepStatus::Done, "el paso ya está hecho"),
            (StepStatus::Skipped, "el paso está saltado"),
        ] {
            s.status = status;
            assert_eq!(
                s.check_launch(&[]).unwrap_err().to_string(),
                CoreError::Validation(msg.into()).to_string()
            );
        }
        s.status = StepStatus::Review;
        assert!(s.check_launch(&[]).is_ok());
    }

    #[test]
    fn session_lifecycle_moves_to_review() {
        let (mut steps, _) = pipeline(false);
        let s = by_key(&mut steps, "grill");
        let sid = SessionId::new();
        assert!(!s.ended(now()));
        s.started(sid, now());
        assert_eq!((s.status, s.last_session_id), (StepStatus::InProgress, Some(sid)));
        assert!(s.ended(now()));
        assert_eq!(s.status, StepStatus::Review);
        assert!(!s.ended(now()));
    }

    #[test]
    fn manual_transitions() {
        let (mut steps, _) = pipeline(false);
        let s = by_key(&mut steps, "research");
        assert!(s.mark_done(now()).is_err());
        assert!(s.unskip(now()).is_err());
        s.skip(now()).unwrap();
        assert_eq!(s.status, StepStatus::Skipped);
        assert!(s.skip(now()).is_err());
        s.unskip(now()).unwrap();
        assert_eq!(s.status, StepStatus::Pending);
        s.status = StepStatus::Review;
        s.mark_done(now()).unwrap();
        assert_eq!(s.status, StepStatus::Done);
        assert_eq!(
            s.skip(now()).unwrap_err().to_string(),
            CoreError::Validation("solo se puede saltar un paso pendiente".into()).to_string()
        );
    }

    #[test]
    fn prompt_is_trimmed_not_empty_and_locked_while_running() {
        let (mut steps, _) = pipeline(false);
        let s = by_key(&mut steps, "spec");
        s.set_prompt("  /to-spec login  ", now()).unwrap();
        assert_eq!(s.prompt, "/to-spec login");
        assert!(s.set_prompt("   ", now()).is_err());
        s.started(SessionId::new(), now());
        assert_eq!(
            s.set_prompt("/x", now()).unwrap_err().to_string(),
            CoreError::Validation("el paso está en curso".into()).to_string()
        );
    }

    #[test]
    fn status_round_trips_as_text() {
        for st in StepStatus::ALL {
            assert_eq!(st.as_str().parse::<StepStatus>().unwrap(), st);
        }
        assert!("nope".parse::<StepStatus>().is_err());
        assert_eq!(serde_json::to_string(&StepStatus::InProgress).unwrap(), "\"in_progress\"");
    }
}
```

- [ ] **Step 4: Ejecutar los tests.** Run: `cargo test -p orchestator-core domain::steps` → PASS (8 tests).

- [ ] **Step 5: Verificar y hacer commit.** `cargo fmt --all` (la plantilla quedará en varias líneas), luego las comprobaciones de las Global Constraints. Commit: `feat(core): dominio de pasos del pipeline con plantilla, bloqueo y transiciones`

---

### Task 2: Puerto, evento y fake en memoria

**Files:**
- Create: `crates/core/src/ports/steps.rs`
- Modify: `crates/core/src/ports/mod.rs`, `crates/core/src/events.rs`, `crates/core/src/testing.rs`

**Interfaces:**
- Consumes: `Step`, `StepDep`, `StepId`, `StepStatus` (Task 1).
- Produces: trait `StepRepo` (abajo); `DomainEvent::StepsChanged { project_id: ProjectId }`; `testing::InMemoryStepRepo` (`Default`).

- [ ] **Step 1: Escribir el puerto.** Crea `crates/core/src/ports/steps.rs`:

```rust
use chrono::{DateTime, Utc};

use crate::CoreResult;
use crate::domain::{ProjectId, Step, StepDep, StepId};

pub trait StepRepo: Send + Sync {
    /// Por `position`.
    fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<Step>>;
    /// Dependencias entre pasos del proyecto.
    fn deps(&self, project_id: &ProjectId) -> CoreResult<Vec<StepDep>>;
    fn get(&self, id: &StepId) -> CoreResult<Option<Step>>;
    /// Inserta pasos y dependencias en una sola transacción.
    fn insert_pipeline(&self, steps: &[Step], deps: &[StepDep]) -> CoreResult<()>;
    /// Todo menos `id`, `project_id` y `key`. NotFound si no existe.
    fn update(&self, step: &Step) -> CoreResult<()>;
    /// Pasa a `review` los pasos `in_progress`; devuelve los proyectos afectados (sin repetir).
    fn reset_in_progress(&self, now: DateTime<Utc>) -> CoreResult<Vec<ProjectId>>;
}
```

  En `crates/core/src/ports/mod.rs` añade `mod steps;` (después de `mod repos;`) y `pub use steps::*;` (después de `pub use repos::*;`).

- [ ] **Step 2: Añadir el evento.** En `crates/core/src/events.rs`, al final de `DomainEvent`:

```rust
    /// Cambió algún paso del pipeline del proyecto (no se publica al abrir o
    /// cerrar sus sesiones: la UI ya refresca entonces).
    StepsChanged {
        project_id: ProjectId,
    },
```

- [ ] **Step 3: Escribir el fake y su test en rojo.** Al final de `crates/core/src/testing.rs` (añade `Step, StepDep, StepId, StepStatus` al `use crate::domain::{…}` del archivo y `StepRepo` al `use crate::ports::{…}`; `DateTime`/`Utc` de `chrono` si no están importados):

```rust
/// Pasos y dependencias en memoria; imita `UNIQUE(project_id, key)` y la transacción.
#[derive(Default)]
pub struct InMemoryStepRepo {
    steps: Mutex<Vec<Step>>,
    deps: Mutex<Vec<StepDep>>,
}

impl StepRepo for InMemoryStepRepo {
    fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<Step>> {
        let mut out: Vec<Step> = self
            .steps
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.project_id == *project_id)
            .cloned()
            .collect();
        out.sort_by_key(|s| s.position);
        Ok(out)
    }
    fn deps(&self, project_id: &ProjectId) -> CoreResult<Vec<StepDep>> {
        let ids: Vec<StepId> = self.list(project_id)?.iter().map(|s| s.id).collect();
        Ok(self
            .deps
            .lock()
            .unwrap()
            .iter()
            .filter(|d| ids.contains(&d.step_id))
            .copied()
            .collect())
    }
    fn get(&self, id: &StepId) -> CoreResult<Option<Step>> {
        Ok(self.steps.lock().unwrap().iter().find(|s| s.id == *id).cloned())
    }
    fn insert_pipeline(&self, steps: &[Step], deps: &[StepDep]) -> CoreResult<()> {
        let mut items = self.steps.lock().unwrap();
        let clash = steps.iter().any(|n| {
            items
                .iter()
                .any(|s| s.project_id == n.project_id && s.key == n.key)
        });
        if clash {
            return Err(CoreError::Storage("UNIQUE constraint failed: steps.project_id, steps.key".into()));
        }
        items.extend(steps.iter().cloned());
        self.deps.lock().unwrap().extend_from_slice(deps);
        Ok(())
    }
    fn update(&self, step: &Step) -> CoreResult<()> {
        let mut items = self.steps.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|s| s.id == step.id)
            .ok_or_else(|| CoreError::NotFound(format!("paso {}", step.id)))?;
        *slot = step.clone();
        Ok(())
    }
    fn reset_in_progress(&self, now: DateTime<Utc>) -> CoreResult<Vec<ProjectId>> {
        let mut out = Vec::new();
        for s in self.steps.lock().unwrap().iter_mut() {
            if s.status == StepStatus::InProgress {
                s.status = StepStatus::Review;
                s.updated_at = now;
                if !out.contains(&s.project_id) {
                    out.push(s.project_id);
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod step_store_tests {
    use super::*;
    use crate::domain::instantiate_pipeline;

    #[test]
    fn stores_pipelines_per_project_and_resets_running_steps() {
        let repo = InMemoryStepRepo::default();
        let now = Utc::now();
        let (a, b) = (ProjectId::new(), ProjectId::new());
        let (sa, da) = instantiate_pipeline(a, false, now);
        let (sb, db) = instantiate_pipeline(b, false, now);
        repo.insert_pipeline(&sa, &da).unwrap();
        repo.insert_pipeline(&sb, &db).unwrap();
        assert!(repo.insert_pipeline(&sa, &da).is_err());
        assert_eq!(repo.list(&a).unwrap().len(), 9);
        assert_eq!(repo.deps(&a).unwrap(), da);

        let mut s = repo.get(&sa[1].id).unwrap().unwrap();
        s.started(SessionId::new(), now);
        repo.update(&s).unwrap();
        assert_eq!(repo.reset_in_progress(now).unwrap(), vec![a]);
        assert_eq!(repo.get(&s.id).unwrap().unwrap().status, StepStatus::Review);
        assert!(repo.reset_in_progress(now).unwrap().is_empty());
    }
}
```

- [ ] **Step 4: Ejecutar los tests.** Run: `cargo test -p orchestator-core step_store_tests` → PASS. Run: `cargo test --workspace` → PASS. Los `match` sobre `DomainEvent` existentes tienen `_ =>`, así que la variante nueva no los rompe.

- [ ] **Step 5: Verificar y hacer commit.** Commit: `feat(core): puerto StepRepo, evento StepsChanged y fake en memoria`

---

### Task 3: Persistencia SQLite (migración 008 y repo de pasos)

**Files:**
- Create: `crates/adapter-sqlite/migrations/008_steps.sql`, `crates/adapter-sqlite/src/steps.rs`, `crates/adapter-sqlite/tests/steps.rs`
- Modify: `crates/adapter-sqlite/src/db.rs`, `crates/adapter-sqlite/src/lib.rs`, `crates/adapter-sqlite/tests/pending.rs`

**Interfaces:**
- Consumes: `StepRepo` (Task 2), `instantiate_pipeline` (Task 1).
- Produces: `orchestator_sqlite::SqliteStepRepo::new(db: Arc<Db>)`; la columna `sessions.step_id` (la usa la Task 4).

- [ ] **Step 1: Crear la migración.** Crea `crates/adapter-sqlite/migrations/008_steps.sql`:

```sql
CREATE TABLE steps (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES projects(id),
    key             TEXT NOT NULL,
    title           TEXT NOT NULL,
    prompt          TEXT NOT NULL,
    agent_id        TEXT NOT NULL,
    status          TEXT NOT NULL,
    position        INTEGER NOT NULL,
    last_session_id TEXT,
    updated_at      INTEGER NOT NULL,
    UNIQUE (project_id, key)
);
CREATE INDEX idx_steps_project ON steps(project_id, position);

CREATE TABLE step_deps (
    step_id    TEXT NOT NULL REFERENCES steps(id) ON DELETE CASCADE,
    depends_on TEXT NOT NULL REFERENCES steps(id) ON DELETE CASCADE,
    PRIMARY KEY (step_id, depends_on)
);

ALTER TABLE sessions ADD COLUMN step_id TEXT REFERENCES steps(id);
```

  En `crates/adapter-sqlite/src/db.rs`, añade al final de `MIGRATIONS`: `include_str!("../migrations/008_steps.sql"),`

- [ ] **Step 2: Escribir los tests de integración en rojo.** Crea `crates/adapter-sqlite/tests/steps.rs`:

```rust
use std::sync::Arc;

use chrono::{DateTime, SubsecRound, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{
    NewProject, Project, ProjectId, SessionId, StepStatus, instantiate_pipeline,
};
use orchestator_core::ports::{ProjectRepo, StepRepo};
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteStepRepo, latest_version};

/// Como `SystemClock`: SQLite guarda epoch ms.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(3)
}

fn project(db: &Arc<Db>) -> ProjectId {
    let p = Project::create(
        NewProject {
            name: "Demo".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        Utc::now(),
    )
    .unwrap();
    SqliteProjectRepo::new(db.clone()).insert(&p).unwrap();
    p.id
}

fn setup() -> (Arc<Db>, SqliteStepRepo, ProjectId) {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let pid = project(&db);
    (db.clone(), SqliteStepRepo::new(db), pid)
}

#[test]
fn migration_008_is_the_latest() {
    assert_eq!(latest_version(), 8);
}

#[test]
fn pipeline_round_trips_in_order_with_its_deps() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, true, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    assert_eq!(repo.list(&pid).unwrap(), steps);
    assert_eq!(repo.deps(&pid).unwrap().len(), 8);
    for d in &deps {
        assert!(repo.deps(&pid).unwrap().contains(d));
    }
    assert_eq!(repo.get(&steps[0].id).unwrap().unwrap().status, StepStatus::Done);
    assert!(repo.list(&ProjectId::new()).unwrap().is_empty());
}

#[test]
fn a_second_pipeline_for_the_same_project_fails_atomically() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, false, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let (again, again_deps) = instantiate_pipeline(pid, false, now());
    assert!(matches!(
        repo.insert_pipeline(&again, &again_deps),
        Err(CoreError::Storage(_))
    ));
    assert_eq!(repo.list(&pid).unwrap().len(), 9);
}

#[test]
fn update_persists_changes_and_unknown_is_not_found() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, false, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let mut s = steps[3].clone();
    s.set_prompt("/to-spec login", now()).unwrap();
    s.started(SessionId::new(), now());
    repo.update(&s).unwrap();
    assert_eq!(repo.get(&s.id).unwrap().unwrap(), s);

    let mut ghost = s.clone();
    ghost.id = orchestator_core::domain::StepId::new();
    assert!(matches!(repo.update(&ghost), Err(CoreError::NotFound(_))));
}

#[test]
fn reset_in_progress_moves_running_steps_to_review() {
    let (db, repo, a) = setup();
    let b = project(&db);
    for pid in [a, b] {
        let (steps, deps) = instantiate_pipeline(pid, false, now());
        repo.insert_pipeline(&steps, &deps).unwrap();
    }
    let mut s = repo.list(&a).unwrap()[1].clone();
    s.started(SessionId::new(), now());
    repo.update(&s).unwrap();

    assert_eq!(repo.reset_in_progress(now()).unwrap(), vec![a]);
    assert_eq!(repo.get(&s.id).unwrap().unwrap().status, StepStatus::Review);
    assert!(repo.reset_in_progress(now()).unwrap().is_empty());
}
```

  En `crates/adapter-sqlite/tests/pending.rs`, borra el test `migration_007_is_the_latest` (ahora vive en `tests/steps.rs` con el 8) y, si `latest_version` queda sin usar en ese archivo, quítalo de su `use`.

- [ ] **Step 3: Implementar el repo.** Crea `crates/adapter-sqlite/src/steps.rs`:

```rust
use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::domain::{ProjectId, Step, StepDep, StepId};
use orchestator_core::ports::StepRepo;
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

const COLS: &str =
    "id, project_id, key, title, prompt, agent_id, status, position, last_session_id, updated_at";

pub struct SqliteStepRepo {
    db: Arc<Db>,
}

impl SqliteStepRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn parse<T: std::str::FromStr>(idx: usize, s: String) -> rusqlite::Result<T>
where
    T::Err: std::error::Error + Send + Sync + 'static,
{
    s.parse().map_err(|e| conv_err(idx, e))
}

fn row_to_step(r: &Row<'_>) -> rusqlite::Result<Step> {
    let last: Option<String> = r.get(8)?;
    Ok(Step {
        id: parse(0, r.get(0)?)?,
        project_id: parse(1, r.get(1)?)?,
        key: r.get(2)?,
        title: r.get(3)?,
        prompt: r.get(4)?,
        agent_id: r.get(5)?,
        status: parse(6, r.get(6)?)?,
        position: r.get(7)?,
        last_session_id: last.map(|s| parse(8, s)).transpose()?,
        updated_at: from_ms(r.get(9)?),
    })
}

impl StepRepo for SqliteStepRepo {
    fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<Step>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM steps WHERE project_id = ?1 ORDER BY position"
            ))
            .map_err(storage)?;
        stmt.query_map([project_id.to_string()], row_to_step)
            .map_err(storage)?
            .collect::<Result<_, _>>()
            .map_err(storage)
    }

    fn deps(&self, project_id: &ProjectId) -> CoreResult<Vec<StepDep>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT d.step_id, d.depends_on FROM step_deps d \
                 JOIN steps s ON s.id = d.step_id WHERE s.project_id = ?1",
            )
            .map_err(storage)?;
        stmt.query_map([project_id.to_string()], |r| {
            Ok(StepDep {
                step_id: parse(0, r.get(0)?)?,
                depends_on: parse(1, r.get(1)?)?,
            })
        })
        .map_err(storage)?
        .collect::<Result<_, _>>()
        .map_err(storage)
    }

    fn get(&self, id: &StepId) -> CoreResult<Option<Step>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {COLS} FROM steps WHERE id = ?1"),
                [id.to_string()],
                row_to_step,
            )
            .optional()
            .map_err(storage)
    }

    fn insert_pipeline(&self, steps: &[Step], deps: &[StepDep]) -> CoreResult<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        for s in steps {
            tx.execute(
                &format!(
                    "INSERT INTO steps ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
                ),
                params![
                    s.id.to_string(),
                    s.project_id.to_string(),
                    s.key,
                    s.title,
                    s.prompt,
                    s.agent_id,
                    s.status.as_str(),
                    s.position,
                    s.last_session_id.map(|id| id.to_string()),
                    to_ms(s.updated_at)
                ],
            )
            .map_err(storage)?;
        }
        for d in deps {
            tx.execute(
                "INSERT INTO step_deps (step_id, depends_on) VALUES (?1, ?2)",
                params![d.step_id.to_string(), d.depends_on.to_string()],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }

    fn update(&self, s: &Step) -> CoreResult<()> {
        let changed = self
            .db
            .conn()
            .execute(
                "UPDATE steps SET title = ?2, prompt = ?3, agent_id = ?4, status = ?5, \
                 position = ?6, last_session_id = ?7, updated_at = ?8 WHERE id = ?1",
                params![
                    s.id.to_string(),
                    s.title,
                    s.prompt,
                    s.agent_id,
                    s.status.as_str(),
                    s.position,
                    s.last_session_id.map(|id| id.to_string()),
                    to_ms(s.updated_at)
                ],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("paso {}", s.id)));
        }
        Ok(())
    }

    fn reset_in_progress(&self, now: DateTime<Utc>) -> CoreResult<Vec<ProjectId>> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let projects: Vec<ProjectId> = {
            let mut stmt = tx
                .prepare("SELECT DISTINCT project_id FROM steps WHERE status = 'in_progress'")
                .map_err(storage)?;
            stmt.query_map([], |r| parse(0, r.get(0)?))
                .map_err(storage)?
                .collect::<Result<_, _>>()
                .map_err(storage)?
        };
        tx.execute(
            "UPDATE steps SET status = 'review', updated_at = ?1 WHERE status = 'in_progress'",
            [to_ms(now)],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(projects)
    }
}
```

  En `crates/adapter-sqlite/src/lib.rs`: añade `mod steps;` (después de `mod sessions;`) y `pub use steps::SqliteStepRepo;` (después de `pub use sessions::SqliteSessionRepo;`).

  Si `tx.commit().map_err(storage)` no compila como último valor de `insert_pipeline` porque `commit` devuelve `Result<(), rusqlite::Error>`, déjalo como `tx.commit().map_err(storage)?; Ok(())`.

- [ ] **Step 4: Ejecutar los tests.** Run: `cargo test -p orchestator-sqlite` → PASS. La migración 008 corre sobre bases con datos de los planes anteriores (es la misma ruta que prueban los demás tests).

- [ ] **Step 5: Verificar y hacer commit.** Commit: `feat(sqlite): migración 008 y repo de pasos del pipeline`

---

### Task 4: Prompt inicial y enlace sesión → paso

**Files:**
- Modify: `crates/core/src/domain/session.rs`, `crates/core/src/ports/agent.rs`, `crates/core/src/services/session_service.rs`, `crates/core/src/testing.rs`
- Modify: `crates/adapter-sqlite/src/sessions.rs`, `crates/adapter-sqlite/tests/steps.rs`
- Modify: `crates/agent-claude-code/src/agent.rs`, `crates/agent-generic/src/lib.rs`

**Interfaces:**
- Consumes: `StepId` (Task 1), columna `sessions.step_id` (Task 3).
- Produces: `Session.step_id: Option<StepId>`; `LaunchCtx.initial_prompt: Option<String>`; `orchestator_core::services::LaunchOptions { resume_from: Option<SessionId>, prompt: Option<String>, step_id: Option<StepId> }` (`Default`); `SessionService::start_with(self: &Arc<Self>, project_id: &ProjectId, agent_id: Option<&str>, opts: LaunchOptions, size: PtySize, sink: Arc<dyn OutputSink>) -> CoreResult<Session>`. `SessionService::start` sigue con la misma firma.

- [ ] **Step 1: Escribir los tests en rojo.**
  - En el `mod tests` de `crates/core/src/services/session_service.rs`, añade (importa `crate::domain::StepId` si hace falta):

```rust
    #[test]
    fn start_with_prompt_and_step_saves_the_step_and_passes_the_prompt() {
        let f = fx();
        let step = StepId::new();
        let s = f
            .svc
            .start_with(
                &f.project.id,
                None,
                LaunchOptions {
                    prompt: Some("/to-spec".into()),
                    step_id: Some(step),
                    ..Default::default()
                },
                SIZE,
                f.sink.clone(),
            )
            .unwrap();
        assert_eq!(s.step_id, Some(step));
        assert_eq!(f.repo.get(&s.id).unwrap().step_id, Some(step));
        let args = f.pty.last().spec.args;
        assert_eq!(args[args.len() - 2..], ["--prompt".to_string(), "/to-spec".into()]);
        assert!(f.log.events().iter().any(
            |e| matches!(e, DomainEvent::SessionStarted(x) if x.step_id == Some(step))
        ));
    }

    #[test]
    fn resuming_or_blank_prompt_does_not_send_a_prompt() {
        let f = fx();
        let first = start(&f);
        f.svc.close(&first.id).unwrap();
        f.svc
            .start_with(
                &f.project.id,
                None,
                LaunchOptions {
                    resume_from: Some(first.id),
                    prompt: Some("/to-spec".into()),
                    step_id: None,
                },
                SIZE,
                f.sink.clone(),
            )
            .unwrap();
        assert!(!f.pty.last().spec.args.contains(&"--prompt".to_string()));
        f.svc
            .start_with(
                &f.project.id,
                None,
                LaunchOptions {
                    prompt: Some("   ".into()),
                    ..Default::default()
                },
                SIZE,
                f.sink.clone(),
            )
            .unwrap();
        assert!(!f.pty.last().spec.args.contains(&"--prompt".to_string()));
    }
```

  (Si `f.repo.get` devuelve `Option<Session>` en vez de `Session`, usa `.unwrap()` como en el test de `resumed_from` que ya existe y que hace `f.repo.get(&second.id).unwrap().resumed_from`.)

  - En el `mod tests` de `crates/agent-claude-code/src/agent.rs`, añade:

```rust
    #[test]
    fn the_initial_prompt_goes_last() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = LaunchCtx {
            session_id: SessionId::new(),
            resume_from: None,
            initial_prompt: Some("/to-tickets".into()),
        };
        let spec = agent(dir.path())
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        assert_eq!(
            spec.args,
            vec![
                "--session-id".to_string(),
                ctx.session_id.to_string(),
                "/to-tickets".into()
            ]
        );
    }
```

  - Al final de `crates/adapter-sqlite/tests/steps.rs`, añade (y amplía sus imports con `Session`, `SessionRepo` y `SqliteSessionRepo`):

```rust
#[test]
fn sessions_keep_the_step_that_launched_them() {
    let (db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, false, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let sessions = SqliteSessionRepo::new(db);
    let mut s = Session::start(pid, "claude-code".into(), now());
    s.step_id = Some(steps[2].id);
    sessions.insert(&s).unwrap();
    let plain = Session::start(pid, "shell".into(), now());
    sessions.insert(&plain).unwrap();
    assert_eq!(sessions.find(&s.id).unwrap().unwrap().step_id, Some(steps[2].id));
    assert_eq!(sessions.find(&plain.id).unwrap().unwrap().step_id, None);
}
```

- [ ] **Step 2: Ver que no compila.** Run: `cargo test --workspace` → error de compilación (`step_id`, `initial_prompt`, `start_with` y `LaunchOptions` no existen). Es el rojo esperado.

- [ ] **Step 3: `Session.step_id`.** En `crates/core/src/domain/session.rs`: importa `StepId` (`use crate::domain::{…, StepId}`), añade al final del struct:

```rust
    /// Paso del pipeline que lanzó la sesión, si lo hubo.
    #[serde(default)]
    pub step_id: Option<StepId>,
```

  y `step_id: None,` al final de `Session::start`.

- [ ] **Step 4: Columna en SQLite.** En `crates/adapter-sqlite/src/sessions.rs`:
  - `COLS` termina en `, resumed_from, step_id`;
  - en `row_to_session`, lee `let step: Option<String> = r.get(9)?;` y añade `step_id: step.map(|s| s.parse().map_err(|e| conv_err(9, e))).transpose()?,`;
  - en `insert`, el `VALUES` pasa a `(?1, …, ?10)` y añade `s.step_id.map(|id| id.to_string())` como último parámetro. `update` no cambia (el paso no se edita).

- [ ] **Step 5: `LaunchCtx`.** En `crates/core/src/ports/agent.rs`, cambia el derive a `#[derive(Debug, Clone, PartialEq, Eq)]` (sin `Copy`) y añade:

```rust
    /// Prompt con el que arranca el agente (p. ej. `/to-spec`). No se usa al continuar.
    pub initial_prompt: Option<String>,
```

  Añade `initial_prompt: None,` en todos los literales de `LaunchCtx` existentes: los tres tests de `crates/agent-claude-code/src/agent.rs` y `ctx()` en `crates/agent-generic/src/lib.rs`.

- [ ] **Step 6: Agentes.**
  - `ClaudeCodeAgent::command` (`agent.rs`), justo después de `args.extend(["--session-id".to_string(), ctx.session_id.to_string()]);`:

```rust
        if let Some(prompt) = &ctx.initial_prompt {
            args.push(prompt.clone());
        }
```

  - `StaticAgent::command` (`testing.rs`), antes del `Ok(CommandSpec { … })`, y actualiza su doc a `--session <id> [--resume <prev>] [--prompt <p>]`:

```rust
        if let Some(prompt) = &ctx.initial_prompt {
            args.extend(["--prompt".to_string(), prompt.clone()]);
        }
```

  `CommandAgent` no cambia: ignora el prompt.

- [ ] **Step 7: `start_with`.** En `crates/core/src/services/session_service.rs`:
  - encima de `pub struct SessionService` (o junto a `SessionDeps`):

```rust
/// Opciones de lanzamiento de una sesión.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    /// Sesión cuya conversación se continúa.
    pub resume_from: Option<SessionId>,
    /// Prompt inicial; se ignora si se continúa una conversación o está en blanco.
    pub prompt: Option<String>,
    /// Paso del pipeline que lanza la sesión.
    pub step_id: Option<StepId>,
}
```

  - renombra la función `start` actual a `start_with`, cambia su parámetro `resume_from: Option<SessionId>` por `opts: LaunchOptions` y añade como primera línea del cuerpo `let resume_from = opts.resume_from;`;
  - después de `session.resumed_from = resume_from;` añade `session.step_id = opts.step_id;`;
  - en el literal de `LaunchCtx`, añade:

```rust
                initial_prompt: if resume_from.is_some() {
                    None
                } else {
                    opts.prompt.filter(|p| !p.trim().is_empty())
                },
```

  - añade de nuevo `start` como envoltorio, para no tocar a sus llamadores:

```rust
    pub fn start(
        self: &Arc<Self>,
        project_id: &ProjectId,
        agent_id: Option<&str>,
        resume_from: Option<SessionId>,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Session> {
        let opts = LaunchOptions {
            resume_from,
            ..Default::default()
        };
        self.start_with(project_id, agent_id, opts, size, sink)
    }
```

  Importa `StepId` en el `use crate::domain::{…}` del archivo.

- [ ] **Step 8: Ejecutar los tests.** Run: `cargo test --workspace` → PASS (incluye los tres tests nuevos y los de siempre de `ClaudeCodeAgent` y `SessionService`).

- [ ] **Step 9: Verificar y hacer commit.** Commit: `feat(core): prompt inicial en LaunchCtx y paso de origen en cada sesión`

---

### Task 5: `StepService`

**Files:**
- Create: `crates/core/src/services/step_service.rs`
- Modify: `crates/core/src/services/mod.rs`

**Interfaces:**
- Consumes: Tasks 1, 2 y 4 (`Session.step_id`).
- Produces: `StepDeps { projects: Arc<dyn ProjectRepo>, steps: Arc<dyn StepRepo>, clock: Arc<dyn Clock>, events: Arc<EventBus> }`; `StepService::new(StepDeps)`; métodos `pipeline(&ProjectId) -> CoreResult<ProjectPipeline>`, `create_default(&ProjectId, setup_done: bool) -> CoreResult<ProjectPipeline>`, `prepare_launch(&StepId) -> CoreResult<LaunchPlan>`, `set_prompt(&StepId, &str) -> CoreResult<Step>`, `mark_done(&StepId) -> CoreResult<Step>`, `skip(&StepId) -> CoreResult<Step>`, `unskip(&StepId) -> CoreResult<Step>`, `subscribe(self: &Arc<Self>, &EventBus)`, `recover() -> CoreResult<()>`, y `on_session_started(&Session)` / `on_session_ended(&Session)` (públicos para los tests).

- [ ] **Step 1: Escribir el servicio y sus tests.** Crea `crates/core/src/services/step_service.rs` y añade `mod step_service;` / `pub use step_service::*;` en `services/mod.rs` (en orden alfabético, después de `session_service`):

```rust
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};

use crate::domain::{
    LaunchPlan, ProjectId, ProjectPipeline, Session, SessionId, Step, StepId, StepView,
    blocked_by, instantiate_pipeline,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, ProjectRepo, StepRepo};
use crate::{CoreError, CoreResult};

pub struct StepDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub steps: Arc<dyn StepRepo>,
    pub clock: Arc<dyn Clock>,
    pub events: Arc<EventBus>,
}

/// Casos de uso del pipeline. Sigue a las sesiones de cada paso por el bus.
pub struct StepService {
    deps: StepDeps,
    /// Sesiones de paso cuyo `SessionEnded` llegó antes que su `SessionStarted`.
    /// El mismo lock serializa los dos manejadores de sesión.
    ended_early: Mutex<HashSet<SessionId>>,
}

impl StepService {
    pub fn new(deps: StepDeps) -> Self {
        Self {
            deps,
            ended_early: Mutex::default(),
        }
    }

    fn step(&self, id: &StepId) -> CoreResult<Step> {
        self.deps
            .steps
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("paso {id}")))
    }

    fn changed(&self, project_id: ProjectId) {
        self.deps
            .events
            .publish(&DomainEvent::StepsChanged { project_id });
    }

    pub fn pipeline(&self, project_id: &ProjectId) -> CoreResult<ProjectPipeline> {
        self.deps
            .projects
            .get(project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {project_id}")))?;
        let steps = self.deps.steps.list(project_id)?;
        let deps = self.deps.steps.deps(project_id)?;
        Ok(ProjectPipeline {
            steps: steps
                .iter()
                .map(|s| StepView {
                    blocked_by: blocked_by(s.id, &deps, &steps),
                    step: s.clone(),
                })
                .collect(),
        })
    }

    pub fn create_default(
        &self,
        project_id: &ProjectId,
        setup_done: bool,
    ) -> CoreResult<ProjectPipeline> {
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
        if !self.deps.steps.list(project_id)?.is_empty() {
            return Err(CoreError::Validation("el proyecto ya tiene pipeline".into()));
        }
        let (steps, deps) = instantiate_pipeline(*project_id, setup_done, self.deps.clock.now());
        self.deps.steps.insert_pipeline(&steps, &deps)?;
        self.changed(*project_id);
        self.pipeline(project_id)
    }

    /// Valida que el paso se pueda lanzar. No cambia su estado: eso lo hace `SessionStarted`.
    pub fn prepare_launch(&self, id: &StepId) -> CoreResult<LaunchPlan> {
        let step = self.step(id)?;
        let steps = self.deps.steps.list(&step.project_id)?;
        let deps = self.deps.steps.deps(&step.project_id)?;
        let titles: Vec<String> = blocked_by(step.id, &deps, &steps)
            .iter()
            .filter_map(|b| steps.iter().find(|s| s.id == *b))
            .map(|s| s.title.clone())
            .collect();
        step.check_launch(&titles)?;
        Ok(LaunchPlan {
            step_id: step.id,
            project_id: step.project_id,
            agent_id: step.agent_id,
            prompt: step.prompt,
        })
    }

    fn mutate(
        &self,
        id: &StepId,
        change: impl FnOnce(&mut Step, DateTime<Utc>) -> CoreResult<()>,
    ) -> CoreResult<Step> {
        let mut step = self.step(id)?;
        change(&mut step, self.deps.clock.now())?;
        self.deps.steps.update(&step)?;
        self.changed(step.project_id);
        Ok(step)
    }

    pub fn set_prompt(&self, id: &StepId, prompt: &str) -> CoreResult<Step> {
        self.mutate(id, |s, now| s.set_prompt(prompt, now))
    }

    pub fn mark_done(&self, id: &StepId) -> CoreResult<Step> {
        self.mutate(id, |s, now| s.mark_done(now))
    }

    pub fn skip(&self, id: &StepId) -> CoreResult<Step> {
        self.mutate(id, |s, now| s.skip(now))
    }

    pub fn unskip(&self, id: &StepId) -> CoreResult<Step> {
        self.mutate(id, |s, now| s.unskip(now))
    }

    fn save_quietly(&self, step: &Step) {
        if let Err(e) = self.deps.steps.update(step) {
            eprintln!("no se pudo guardar el paso {}: {e}", step.id);
        }
    }

    /// Manejador de `SessionStarted`. No publica (ver `subscribe`).
    pub fn on_session_started(&self, session: &Session) {
        let Some(step_id) = session.step_id else {
            return;
        };
        let mut early = self.ended_early.lock().unwrap();
        let Ok(Some(mut step)) = self.deps.steps.get(&step_id) else {
            return;
        };
        let now = self.deps.clock.now();
        step.started(session.id, now);
        if early.remove(&session.id) {
            step.ended(now);
        }
        self.save_quietly(&step);
    }

    /// Manejador de `SessionEnded`. No publica (ver `subscribe`).
    pub fn on_session_ended(&self, session: &Session) {
        let Some(step_id) = session.step_id else {
            return;
        };
        let mut early = self.ended_early.lock().unwrap();
        let Ok(Some(mut step)) = self.deps.steps.get(&step_id) else {
            return;
        };
        if step.ended(self.deps.clock.now()) {
            self.save_quietly(&step);
        } else {
            // Su `SessionStarted` todavía no llegó (proceso que salió al instante).
            early.insert(session.id);
        }
    }

    /// Sigue las sesiones de los pasos. Los manejadores no publican `StepsChanged`:
    /// `EventBus::publish` mantiene su lock durante la entrega y la UI ya refresca
    /// los pasos al abrir y cerrar cada terminal.
    pub fn subscribe(self: &Arc<Self>, bus: &EventBus) {
        let me = Arc::downgrade(self);
        bus.subscribe(move |event| {
            let Some(me) = me.upgrade() else {
                return;
            };
            match event {
                DomainEvent::SessionStarted(s) => me.on_session_started(s),
                DomainEvent::SessionEnded(s) => me.on_session_ended(s),
                _ => {}
            }
        });
    }

    /// Al arrancar la app no hay sesiones vivas: lo que quedó en curso pasa a revisión.
    pub fn recover(&self) -> CoreResult<()> {
        for project_id in self.deps.steps.reset_in_progress(self.deps.clock.now())? {
            self.changed(project_id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project, StepStatus};
    use crate::testing::{EventLog, FakeClock, InMemoryProjectRepo, InMemoryStepRepo};

    struct Fx {
        svc: Arc<StepService>,
        bus: Arc<EventBus>,
        log: EventLog,
        projects: Arc<InMemoryProjectRepo>,
        pid: ProjectId,
        now: DateTime<Utc>,
    }

    fn fx() -> Fx {
        let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let projects = Arc::new(InMemoryProjectRepo::default());
        let p = Project::create(
            NewProject {
                name: "Demo".into(),
                path: std::env::temp_dir(),
                default_agent: "shell".into(),
                tags: vec![],
            },
            now,
        )
        .unwrap();
        projects.insert(&p).unwrap();
        let bus = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&bus);
        let svc = Arc::new(StepService::new(StepDeps {
            projects: projects.clone(),
            steps: Arc::new(InMemoryStepRepo::default()),
            clock: Arc::new(FakeClock::new(now)),
            events: bus.clone(),
        }));
        svc.subscribe(&bus);
        Fx { svc, bus, log, projects, pid: p.id, now, }
    }

    impl Fx {
        fn steps(&self) -> Vec<StepView> {
            self.svc.pipeline(&self.pid).unwrap().steps
        }
        fn status(&self, i: usize) -> StepStatus {
            self.steps()[i].step.status
        }
        fn session(&self, step: StepId) -> Session {
            let mut s = Session::start(self.pid, "claude-code".into(), self.now);
            s.step_id = Some(step);
            s
        }
        fn changes(&self) -> usize {
            self.log
                .events()
                .iter()
                .filter(|e| matches!(e, DomainEvent::StepsChanged { project_id } if *project_id == self.pid))
                .count()
        }
        fn err(&self, r: CoreResult<impl std::fmt::Debug>) -> String {
            r.unwrap_err().to_string()
        }
    }

    fn validation(msg: &str) -> String {
        CoreError::Validation(msg.into()).to_string()
    }

    #[test]
    fn create_default_once_per_project() {
        let f = fx();
        assert!(f.steps().is_empty());
        let p = f.svc.create_default(&f.pid, false).unwrap();
        assert_eq!(p.steps.len(), 9);
        assert!(p.steps[0].blocked_by.is_empty());
        assert_eq!(p.steps[1].blocked_by, vec![p.steps[0].step.id]);
        assert_eq!(f.changes(), 1);
        assert_eq!(
            f.err(f.svc.create_default(&f.pid, false)),
            validation("el proyecto ya tiene pipeline")
        );
        assert!(matches!(
            f.svc.create_default(&ProjectId::new(), false),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn archived_projects_cannot_get_a_pipeline() {
        let f = fx();
        let mut p = f.projects.get(&f.pid).unwrap().unwrap();
        p.archived = true;
        f.projects.update(&p).unwrap();
        assert_eq!(
            f.err(f.svc.create_default(&f.pid, false)),
            validation("el proyecto 'Demo' está archivado")
        );
    }

    #[test]
    fn setup_done_unblocks_the_second_step() {
        let f = fx();
        let p = f.svc.create_default(&f.pid, true).unwrap();
        assert_eq!(p.steps[0].step.status, StepStatus::Done);
        assert!(p.steps[1].blocked_by.is_empty());
        let plan = f.svc.prepare_launch(&p.steps[1].step.id).unwrap();
        assert_eq!(
            (plan.agent_id.as_str(), plan.prompt.as_str(), plan.step_id),
            ("claude-code", "/grill-with-docs", p.steps[1].step.id)
        );
        assert_eq!(f.status(1), StepStatus::Pending, "preparar no cambia el estado");
    }

    #[test]
    fn launching_a_blocked_step_names_its_blockers() {
        let f = fx();
        let p = f.svc.create_default(&f.pid, false).unwrap();
        assert_eq!(
            f.err(f.svc.prepare_launch(&p.steps[1].step.id)),
            validation("bloqueado por: Configurar repo")
        );
        assert!(matches!(
            f.svc.prepare_launch(&StepId::new()),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn sessions_move_the_step_to_in_progress_and_then_review() {
        let f = fx();
        let id = f.svc.create_default(&f.pid, false).unwrap().steps[0].step.id;
        let before = f.changes();
        let s = f.session(id);
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        assert_eq!(f.status(0), StepStatus::InProgress);
        assert_eq!(f.steps()[0].step.last_session_id, Some(s.id));
        assert_eq!(
            f.err(f.svc.prepare_launch(&id)),
            validation("el paso ya está en curso")
        );
        f.bus.publish(&DomainEvent::SessionEnded(s));
        assert_eq!(f.status(0), StepStatus::Review);
        assert_eq!(f.changes(), before, "los manejadores de sesión no publican");

        f.svc.mark_done(&id).unwrap();
        assert_eq!(f.status(0), StepStatus::Done);
        assert!(f.steps()[1].blocked_by.is_empty());
    }

    #[test]
    fn an_end_that_arrives_before_the_start_still_ends_in_review() {
        let f = fx();
        let id = f.svc.create_default(&f.pid, false).unwrap().steps[0].step.id;
        let s = f.session(id);
        f.bus.publish(&DomainEvent::SessionEnded(s.clone()));
        assert_eq!(f.status(0), StepStatus::Pending);
        f.bus.publish(&DomainEvent::SessionStarted(s));
        assert_eq!(f.status(0), StepStatus::Review);
    }

    #[test]
    fn sessions_without_a_known_step_are_ignored() {
        let f = fx();
        f.svc.create_default(&f.pid, false).unwrap();
        let plain = Session::start(f.pid, "shell".into(), f.now);
        f.bus.publish(&DomainEvent::SessionStarted(plain.clone()));
        f.bus.publish(&DomainEvent::SessionEnded(plain));
        let ghost = f.session(StepId::new());
        f.bus.publish(&DomainEvent::SessionStarted(ghost.clone()));
        f.bus.publish(&DomainEvent::SessionEnded(ghost));
        assert!(f.steps().iter().all(|s| s.step.status == StepStatus::Pending));
    }

    #[test]
    fn skip_unblocks_and_unskip_restores() {
        let f = fx();
        let p = f.svc.create_default(&f.pid, true).unwrap();
        let grill = p.steps[1].step.id;
        f.svc.skip(&grill).unwrap();
        assert!(f.steps()[2].blocked_by.is_empty());
        assert_eq!(f.err(f.svc.prepare_launch(&grill)), validation("el paso está saltado"));
        f.svc.unskip(&grill).unwrap();
        assert_eq!(f.status(1), StepStatus::Pending);
        assert_eq!(f.steps()[2].blocked_by, vec![grill]);
        assert_eq!(
            f.err(f.svc.mark_done(&grill)),
            validation("solo se puede marcar como hecho un paso por revisar")
        );
    }

    #[test]
    fn set_prompt_saves_and_publishes() {
        let f = fx();
        let id = f.svc.create_default(&f.pid, false).unwrap().steps[3].step.id;
        let before = f.changes();
        let s = f.svc.set_prompt(&id, " /to-spec login ").unwrap();
        assert_eq!(s.prompt, "/to-spec login");
        assert_eq!(f.steps()[3].step.prompt, "/to-spec login");
        assert_eq!(f.changes(), before + 1);
        assert!(f.svc.set_prompt(&id, "").is_err());
    }

    #[test]
    fn recover_moves_running_steps_to_review_and_publishes() {
        let f = fx();
        let id = f.svc.create_default(&f.pid, false).unwrap().steps[0].step.id;
        f.bus.publish(&DomainEvent::SessionStarted(f.session(id)));
        let before = f.changes();
        f.svc.recover().unwrap();
        assert_eq!(f.status(0), StepStatus::Review);
        assert_eq!(f.changes(), before + 1);
    }
}
```

  Los tests llaman a `get`/`update`/`insert` del trait `ProjectRepo`: añade `use crate::ports::ProjectRepo;` al módulo de tests si `super::*` no lo trae ya.

- [ ] **Step 2: Ejecutar los tests.** Run: `cargo test -p orchestator-core step_service` → PASS (10 tests). Run: `cargo test --workspace` → PASS.

- [ ] **Step 3: Verificar y hacer commit.** `cargo fmt --all` y las comprobaciones. Commit: `feat(core): StepService con plantilla por proyecto, bloqueo y seguimiento de sesiones`

---

### Task 6: Detección de mattpocock/skills

**Files:**
- Create: `crates/agent-claude-code/src/skills.rs`
- Modify: `crates/agent-claude-code/src/lib.rs`

**Interfaces:**
- Produces: `orchestator_agent_claude_code::{SkillsStatus, default_claude_home, skills_status}`; `SkillsStatus { plugin: bool, setup: bool }` (serde camelCase); `skills_status(claude_home: Option<&Path>, project_path: &Path) -> SkillsStatus` (con `None` el plugin cuenta como no instalado); `default_claude_home() -> Option<PathBuf>`.

- [ ] **Step 1: Escribir la detección y sus tests.** Crea `crates/agent-claude-code/src/skills.rs`:

```rust
//! Detección de mattpocock/skills: el plugin de Claude Code y el setup del repo.
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

/// Prefijo de las claves del plugin en `installed_plugins.json` (`<plugin>@<marketplace>`).
const PLUGIN_PREFIX: &str = "mattpocock-skills@";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsStatus {
    /// El plugin está instalado para el usuario o para este proyecto.
    pub plugin: bool,
    /// El repo ya pasó por `/setup-matt-pocock-skills`.
    pub setup: bool,
}

/// `~/.claude`.
pub fn default_claude_home() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".claude"))
}

pub fn skills_status(claude_home: Option<&Path>, project_path: &Path) -> SkillsStatus {
    SkillsStatus {
        plugin: claude_home.is_some_and(|home| plugin_installed(home, project_path)),
        setup: project_path
            .join("docs")
            .join("agents")
            .join("issue-tracker.md")
            .is_file(),
    }
}

/// Lee `plugins/installed_plugins.json`. Si falta o cambió de formato: no instalado.
fn plugin_installed(home: &Path, project: &Path) -> bool {
    let path = home.join("plugins").join("installed_plugins.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(json) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let Some(plugins) = json.get("plugins").and_then(Value::as_object) else {
        return false;
    };
    plugins
        .iter()
        .filter(|(key, _)| key.starts_with(PLUGIN_PREFIX))
        .filter_map(|(_, installs)| installs.as_array())
        .flatten()
        .any(|install| match install.get("scope").and_then(Value::as_str) {
            Some("user") => true,
            Some("local") | Some("project") => install
                .get("projectPath")
                .and_then(Value::as_str)
                .is_some_and(|p| same_path(Path::new(p), project)),
            _ => false,
        })
}

/// Misma ruta sin importar separadores ni barra final (y sin mayúsculas en Windows).
fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/');
        if cfg!(windows) {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    };
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home_with(json: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("plugins")).unwrap();
        std::fs::write(home.path().join("plugins").join("installed_plugins.json"), json).unwrap();
        home
    }

    fn installed(scope: &str, project_path: Option<&str>) -> String {
        let path = project_path
            .map(|p| format!(r#", "projectPath": {}"#, serde_json::to_string(p).unwrap()))
            .unwrap_or_default();
        format!(
            r#"{{"version": 2, "plugins": {{
                "superpowers@superpowers-marketplace": [{{"scope": "user"}}],
                "mattpocock-skills@claude-plugins-official": [{{"scope": "{scope}"{path}}}]
            }}}}"#
        )
    }

    #[test]
    fn user_scope_counts_for_every_project() {
        let home = home_with(&installed("user", None));
        let project = tempfile::tempdir().unwrap();
        assert!(skills_status(Some(home.path()), project.path()).plugin);
    }

    #[test]
    fn local_scope_counts_only_for_its_project() {
        let project = tempfile::tempdir().unwrap();
        let mine = format!("{}/", project.path().display());
        let home = home_with(&installed("local", Some(&mine)));
        assert!(skills_status(Some(home.path()), project.path()).plugin);
        let other = tempfile::tempdir().unwrap();
        assert!(!skills_status(Some(home.path()), other.path()).plugin);
    }

    #[test]
    fn other_plugins_missing_file_or_bad_json_mean_not_installed() {
        let project = tempfile::tempdir().unwrap();
        let only_other = home_with(r#"{"version": 2, "plugins": {"superpowers@x": [{"scope": "user"}]}}"#);
        assert!(!skills_status(Some(only_other.path()), project.path()).plugin);
        let broken = home_with("{ esto no es json");
        assert!(!skills_status(Some(broken.path()), project.path()).plugin);
        let empty = tempfile::tempdir().unwrap();
        assert!(!skills_status(Some(empty.path()), project.path()).plugin);
        assert!(!skills_status(None, project.path()).plugin);
    }

    #[test]
    fn setup_is_the_issue_tracker_doc() {
        let project = tempfile::tempdir().unwrap();
        assert!(!skills_status(None, project.path()).setup);
        let agents = project.path().join("docs").join("agents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(agents.join("issue-tracker.md"), "# Issue tracker\n").unwrap();
        assert!(skills_status(None, project.path()).setup);
    }

    #[test]
    fn status_serializes_in_camel_case() {
        let json = serde_json::to_value(SkillsStatus { plugin: true, setup: false }).unwrap();
        assert_eq!(json, serde_json::json!({ "plugin": true, "setup": false }));
    }
}
```

  En `crates/agent-claude-code/src/lib.rs`: añade `mod skills;` y `pub use skills::{SkillsStatus, default_claude_home, skills_status};`, y amplía el doc del crate con "y detección de mattpocock/skills".

- [ ] **Step 2: Ejecutar los tests.** Run: `cargo test -p orchestator-agent-claude-code skills` → PASS (5 tests).

- [ ] **Step 3: Verificar y hacer commit.** Commit: `feat(claude-code): detección del plugin mattpocock-skills y del setup del repo`

---

### Task 7: Integración en la app (Tauri)

**Files:**
- Modify: `app/src-tauri/src/state.rs`, `app/src-tauri/src/commands.rs`, `app/src-tauri/src/usage_events.rs`, `app/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `StepService`, `StepDeps`, `LaunchOptions` (Tasks 4–5), `SqliteStepRepo` (Task 3), `skills_status`/`default_claude_home`/`SkillsStatus` (Task 6).
- Produces (para el frontend):
  - `session_start` acepta además `prompt: string | null` y `stepId: string | null`;
  - comandos `steps_pipeline(projectId) -> ProjectPipeline`, `steps_create_default(projectId) -> ProjectPipeline`, `step_prepare_launch(id) -> LaunchPlan`, `step_set_prompt(id, prompt) -> Step`, `step_mark_done(id)`, `step_skip(id)`, `step_unskip(id)` (los tres `-> Step`), `skills_status(projectId) -> SkillsStatus`;
  - evento `steps://changed` con `{ projectId }`.

- [ ] **Step 1: Escribir el test de reenvío en rojo.** En el `mod tests` de `usage_events.rs`:

```rust
    #[test]
    fn steps_changed_is_forwarded_on_its_own_channel() {
        let pid = ProjectId::new();
        let ev = DomainEvent::StepsChanged { project_id: pid };
        assert!(usage_event(&ev).is_none() && tasks_event(&ev).is_none());
        let payload = steps_event(&ev).unwrap();
        assert_eq!(payload.project_id, pid);
        let json = serde_json::to_value(&payload).unwrap();
        assert!(json.get("projectId").is_some());
        assert!(steps_event(&DomainEvent::TasksChanged { project_id: pid }).is_none());
    }
```

- [ ] **Step 2: Implementar el evento.** En `usage_events.rs`:

```rust
pub const STEPS_EVENT: &str = "steps://changed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepsEvent {
    pub project_id: ProjectId,
}

pub fn steps_event(event: &DomainEvent) -> Option<StepsEvent> {
    match event {
        DomainEvent::StepsChanged { project_id } => Some(StepsEvent {
            project_id: *project_id,
        }),
        _ => None,
    }
}
```

  y en `forward`, después del bloque de `tasks_event` (actualiza también el doc de `forward` con "y `StepsChanged` como `steps://changed`"):

```rust
        if let Some(payload) = steps_event(event)
            && let Err(e) = app.emit(STEPS_EVENT, payload)
        {
            eprintln!("no se pudo emitir {STEPS_EVENT}: {e}");
        }
```

- [ ] **Step 3: Componer el servicio.** En `state.rs`:
  - imports: `StepDeps, StepService` en `orchestator_core::services::{…}` y `SqliteStepRepo` en `orchestator_sqlite::{…}`;
  - campo `pub steps: Arc<StepService>,` en `AppState`;
  - en `init`, junto a los demás repos (antes de `let session_repo = …`, que consume `db`): `let step_repo = Arc::new(SqliteStepRepo::new(db.clone()));`
  - después de `git.subscribe(&events);`:

```rust
        let steps = Arc::new(StepService::new(StepDeps {
            projects: project_repo.clone(),
            steps: step_repo,
            clock: clock.clone(),
            events: events.clone(),
        }));
        steps.subscribe(&events);
        // `close_dangling` ya cerró las sesiones de la ejecución anterior.
        steps.recover()?;
```

  - añade `steps,` al `Ok(Self { … })`;
  - en el test `init_creates_db_pricing_and_registers_agents`, antes de `state.git.drain();`:

```rust
        assert!(state.steps.pipeline(&p.id).unwrap().steps.is_empty());
        assert_eq!(state.steps.create_default(&p.id, false).unwrap().steps.len(), 9);
```

- [ ] **Step 4: Comandos.** En `commands.rs`:
  - amplía `use orchestator_core::domain::{…}` con `LaunchPlan, ProjectPipeline, Step, StepId`;
  - `use orchestator_core::services::{Direction, LaunchOptions};`
  - `use orchestator_agent_claude_code::{SkillsStatus, default_claude_home, skills_status as detect_skills};`
  - sustituye `session_start` por:

```rust
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn session_start(
    state: State<'_, AppState>,
    project_id: ProjectId,
    agent_id: Option<String>,
    resume_from: Option<SessionId>,
    prompt: Option<String>,
    step_id: Option<StepId>,
    cols: u16,
    rows: u16,
    on_event: Channel<TermEvent>,
) -> Result<Session, String> {
    let sink = Arc::new(ChannelSink::new(on_event));
    state
        .sessions
        .start_with(
            &project_id,
            agent_id.as_deref(),
            LaunchOptions {
                resume_from,
                prompt,
                step_id,
            },
            PtySize { cols, rows },
            sink,
        )
        .map_err(err)
}
```

  - al final del archivo:

```rust
fn project_skills(state: &AppState, project_id: &ProjectId) -> Result<SkillsStatus, String> {
    let project = state.projects.get(project_id).map_err(err)?;
    Ok(detect_skills(default_claude_home().as_deref(), &project.path))
}

#[tauri::command]
pub fn skills_status(state: State<'_, AppState>, project_id: ProjectId) -> Result<SkillsStatus, String> {
    project_skills(&state, &project_id)
}

#[tauri::command]
pub fn steps_pipeline(state: State<'_, AppState>, project_id: ProjectId) -> Result<ProjectPipeline, String> {
    state.steps.pipeline(&project_id).map_err(err)
}

#[tauri::command]
pub fn steps_create_default(state: State<'_, AppState>, project_id: ProjectId) -> Result<ProjectPipeline, String> {
    let setup = project_skills(&state, &project_id)?.setup;
    state.steps.create_default(&project_id, setup).map_err(err)
}

#[tauri::command]
pub fn step_prepare_launch(state: State<'_, AppState>, id: StepId) -> Result<LaunchPlan, String> {
    state.steps.prepare_launch(&id).map_err(err)
}

#[tauri::command]
pub fn step_set_prompt(state: State<'_, AppState>, id: StepId, prompt: String) -> Result<Step, String> {
    state.steps.set_prompt(&id, &prompt).map_err(err)
}

#[tauri::command]
pub fn step_mark_done(state: State<'_, AppState>, id: StepId) -> Result<Step, String> {
    state.steps.mark_done(&id).map_err(err)
}

#[tauri::command]
pub fn step_skip(state: State<'_, AppState>, id: StepId) -> Result<Step, String> {
    state.steps.skip(&id).map_err(err)
}

#[tauri::command]
pub fn step_unskip(state: State<'_, AppState>, id: StepId) -> Result<Step, String> {
    state.steps.unskip(&id).map_err(err)
}
```

  `ProjectService::get(&ProjectId) -> CoreResult<Project>` ya existe. Si clippy no se queja de `too_many_arguments`, quita el `#[allow]`.

- [ ] **Step 5: Registrar los comandos.** En `lib.rs`, en `invoke_handler`, después de `commands::task_dep_remove,`:

```rust
            commands::skills_status,
            commands::steps_pipeline,
            commands::steps_create_default,
            commands::step_prepare_launch,
            commands::step_set_prompt,
            commands::step_mark_done,
            commands::step_skip,
            commands::step_unskip,
```

- [ ] **Step 6: Ejecutar los tests.** Run: `cargo test --workspace` → PASS. Run: `cargo build -p orchestator-app` → compila.

- [ ] **Step 7: Verificar y hacer commit.** Commit: `feat(app): comandos del pipeline, prompt y paso en session_start y evento steps://changed`

---

### Task 8: Frontend — tipos, API y lógica pura

**Files:**
- Modify: `app/src/types.ts`, `app/src/api.ts`, `app/src/terminals.ts`, `app/src/terminals.test.ts`
- Create: `app/src/pipeline.ts`, `app/src/pipeline.test.ts`

**Interfaces:**
- Consumes: los comandos y el evento de la Task 7.
- Produces:
  - tipos `StepStatus`, `Step`, `StepView`, `ProjectPipeline`, `LaunchPlan`, `SkillsStatus`, `StepsEvent`; `Session.stepId`;
  - `api.startSession(projectId, agentId, resumeFrom, prompt, stepId, cols, rows, onEvent)`; `api.stepsPipeline`, `api.createDefaultPipeline`, `api.prepareLaunch`, `api.setStepPrompt`, `api.markStepDone`, `api.skipStep`, `api.unskipStep`, `api.skillsStatus`; `onStepsChanged`;
  - `pipeline.ts`: `STEP_LABEL`, `StepAction`, `stepActions(status)`, `blockedTitle(step, steps)`, `INSTALL_COMMAND`;
  - `terminals.ts`: `OpenExtra`, `newTab(key, projectId, projectName, agent, agentId, extra)`, `reopenedTab(tab, fresh, mode)`.

- [ ] **Step 1: Tipos.** En `app/src/types.ts`:
  - en `interface Session`, añade `stepId: string | null;` después de `resumedFrom`;
  - al final:

```ts
export type StepStatus = "pending" | "in_progress" | "review" | "done" | "skipped";
export interface Step {
  id: string;
  projectId: string;
  key: string;
  title: string;
  prompt: string;
  agentId: string;
  status: StepStatus;
  position: number;
  lastSessionId: string | null;
  updatedAt: string;
}
export interface StepView extends Step {
  /** Dependencias todavía no hechas ni saltadas. */
  blockedBy: string[];
}
export interface ProjectPipeline {
  steps: StepView[];
}
export interface LaunchPlan {
  stepId: string;
  projectId: string;
  agentId: string;
  prompt: string;
}
export interface SkillsStatus {
  plugin: boolean;
  setup: boolean;
}
export interface StepsEvent {
  projectId: string;
}
```

  Si `tsc` (Step 6) se queja de algún fixture de `Session` sin `stepId`, añádele `stepId: null`.

- [ ] **Step 2: API.** En `app/src/api.ts`:
  - añade `LaunchPlan, ProjectPipeline, SkillsStatus, Step, StepsEvent` a los imports de tipos;
  - `export const STEPS_EVENT = "steps://changed";` junto a `TASKS_EVENT`;
  - sustituye `startSession` por:

```ts
  startSession: (
    projectId: string,
    agentId: string | null,
    resumeFrom: string | null,
    prompt: string | null,
    stepId: string | null,
    cols: number,
    rows: number,
    onEvent: Channel<TermEvent>,
  ) => invoke<Session>("session_start", { projectId, agentId, resumeFrom, prompt, stepId, cols, rows, onEvent }),
```

  - al final del objeto `api`:

```ts
  stepsPipeline: (projectId: string) => invoke<ProjectPipeline>("steps_pipeline", { projectId }),
  createDefaultPipeline: (projectId: string) => invoke<ProjectPipeline>("steps_create_default", { projectId }),
  prepareLaunch: (id: string) => invoke<LaunchPlan>("step_prepare_launch", { id }),
  setStepPrompt: (id: string, prompt: string) => invoke<Step>("step_set_prompt", { id, prompt }),
  markStepDone: (id: string) => invoke<Step>("step_mark_done", { id }),
  skipStep: (id: string) => invoke<Step>("step_skip", { id }),
  unskipStep: (id: string) => invoke<Step>("step_unskip", { id }),
  skillsStatus: (projectId: string) => invoke<SkillsStatus>("skills_status", { projectId }),
```

  - y al final del archivo:

```ts
export function onStepsChanged(handler: (e: StepsEvent) => void): Promise<UnlistenFn> {
  return listen<StepsEvent>(STEPS_EVENT, (event) => handler(event.payload));
}
```

  `TerminalPane.tsx` no compila hasta el Step 5 (su llamada a `startSession` tiene menos argumentos): no ejecutes `pnpm build` hasta el Step 7.

- [ ] **Step 3: Escribir los tests en rojo.**
  - Crea `app/src/pipeline.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import type { StepStatus, StepView } from "./types";
import { blockedTitle, INSTALL_COMMAND, STEP_LABEL, stepActions } from "./pipeline";

function step(id: string, title: string, status: StepStatus, blockedBy: string[] = []): StepView {
  return {
    id,
    projectId: "p",
    key: id,
    title,
    prompt: `/${id}`,
    agentId: "claude-code",
    status,
    position: 0,
    lastSessionId: null,
    updatedAt: "2026-11-10T00:00:00Z",
    blockedBy,
  };
}

describe("STEP_LABEL", () => {
  it("tiene una etiqueta en español por estado", () => {
    expect(STEP_LABEL).toEqual({
      pending: "Pendiente",
      in_progress: "En curso",
      review: "Por revisar",
      done: "Hecho",
      skipped: "Saltado",
    });
  });
});

describe("stepActions", () => {
  it("muestra solo las acciones válidas de cada estado", () => {
    expect(stepActions("pending")).toEqual(["launch", "skip", "edit"]);
    expect(stepActions("in_progress")).toEqual([]);
    expect(stepActions("review")).toEqual(["done", "relaunch", "edit"]);
    expect(stepActions("done")).toEqual(["edit"]);
    expect(stepActions("skipped")).toEqual(["unskip"]);
  });
});

describe("blockedTitle", () => {
  const steps = [step("a", "Inicio", "pending"), step("b", "Spec", "pending"), step("c", "Tickets", "pending", ["a", "b"])];
  it("nombra las dependencias abiertas", () => {
    expect(blockedTitle(steps[2], steps)).toBe("Bloqueado por: Inicio, Spec");
  });
  it("sin bloqueos devuelve null", () => {
    expect(blockedTitle(steps[0], steps)).toBeNull();
  });
});

it("el comando de instalación es el del plugin oficial", () => {
  expect(INSTALL_COMMAND).toBe("claude plugin install mattpocock-skills@claude-plugins-official");
});
```

  - En `app/src/terminals.test.ts`, añade `prompt: null, stepId: null, initialInput: null,` al objeto que devuelve `tab()`, amplía el import con `newTab, reopenedTab` y añade al final:

```ts
describe("newTab", () => {
  const agent = { name: "Claude Code", supportsResume: true };
  it("por defecto titula con proyecto y agente, sin prompt ni paso", () => {
    expect(newTab("k", "P", "Web", agent, "claude-code")).toEqual({
      key: "k",
      projectId: "P",
      agentId: "claude-code",
      title: "Web · Claude Code",
      exited: false,
      supportsResume: true,
      sessionId: null,
      resumeFrom: null,
      prompt: null,
      stepId: null,
      initialInput: null,
    });
  });
  it("acepta título, prompt, paso y entrada inicial", () => {
    const t = newTab("k", "P", "Web", undefined, "shell", {
      title: "Web · Instalar skills",
      initialInput: "claude plugin install x\r",
    });
    expect(t.title).toBe("Web · Instalar skills");
    expect(t.initialInput).toBe("claude plugin install x\r");
    expect(t.supportsResume).toBe(false);
    const s = newTab("k", "P", "Web", agent, "claude-code", { prompt: "/to-spec", stepId: "s1" });
    expect([s.prompt, s.stepId]).toEqual(["/to-spec", "s1"]);
  });
});

describe("reopenedTab", () => {
  const base = { ...tab("a1", "A", true), sessionId: "s-1", prompt: "/to-spec", stepId: "st", initialInput: "x\r" };
  it("una conversación nueva conserva prompt y paso, pero no la entrada inicial", () => {
    expect(reopenedTab(base, "n1", "new")).toMatchObject({
      key: "n1", exited: false, sessionId: null, resumeFrom: null, prompt: "/to-spec", stepId: "st", initialInput: null,
    });
  });
  it("continuar reanuda la sesión anterior", () => {
    expect(reopenedTab(base, "n2", "continue")).toMatchObject({ key: "n2", resumeFrom: "s-1", stepId: "st" });
  });
});
```

- [ ] **Step 4: Implementar.**
  - Crea `app/src/pipeline.ts`:

```ts
import type { StepStatus, StepView } from "./types";

export const STEP_LABEL: Record<StepStatus, string> = {
  pending: "Pendiente",
  in_progress: "En curso",
  review: "Por revisar",
  done: "Hecho",
  skipped: "Saltado",
};

export type StepAction = "launch" | "relaunch" | "done" | "skip" | "unskip" | "edit";

const ACTIONS: Record<StepStatus, StepAction[]> = {
  pending: ["launch", "skip", "edit"],
  in_progress: [],
  review: ["done", "relaunch", "edit"],
  done: ["edit"],
  skipped: ["unskip"],
};

export function stepActions(status: StepStatus): StepAction[] {
  return ACTIONS[status];
}

/** Texto del 🔒 o null si el paso no está bloqueado. */
export function blockedTitle(step: StepView, steps: StepView[]): string | null {
  if (step.blockedBy.length === 0) return null;
  const titles = step.blockedBy.map((id) => steps.find((s) => s.id === id)?.title ?? id);
  return `Bloqueado por: ${titles.join(", ")}`;
}

export const INSTALL_COMMAND = "claude plugin install mattpocock-skills@claude-plugins-official";
```

  - En `app/src/terminals.ts`, añade (`TerminalTab` ganará `prompt`, `stepId` e `initialInput` en la Task 9; `ReopenMode` se importa de `./components/TerminalTabs`):

```ts
import type { ReopenMode } from "./components/TerminalTabs";

/** Opciones al abrir una pestaña: título propio, prompt/paso del pipeline o texto inicial. */
export interface OpenExtra {
  title?: string;
  prompt?: string | null;
  stepId?: string | null;
  initialInput?: string | null;
}

export function newTab(
  key: string,
  projectId: string,
  projectName: string,
  agent: { name: string; supportsResume: boolean } | undefined,
  agentId: string,
  extra: OpenExtra = {},
): TerminalTab {
  return {
    key,
    projectId,
    agentId,
    title: extra.title ?? `${projectName} · ${agent?.name ?? agentId}`,
    exited: false,
    supportsResume: agent?.supportsResume ?? false,
    sessionId: null,
    resumeFrom: null,
    prompt: extra.prompt ?? null,
    stepId: extra.stepId ?? null,
    initialInput: extra.initialInput ?? null,
  };
}

/** Reabrir = key nueva. La entrada inicial no se repite; el paso y el prompt sí. */
export function reopenedTab(tab: TerminalTab, fresh: string, mode: ReopenMode): TerminalTab {
  return {
    ...tab,
    key: fresh,
    exited: false,
    sessionId: null,
    resumeFrom: mode === "continue" ? tab.sessionId : null,
    initialInput: null,
  };
}
```

- [ ] **Step 5: Ajustar `TerminalTab`.** En `app/src/components/TerminalPane.tsx`, añade al final de `interface TerminalTab`:

```ts
  /** Prompt inicial del agente (pasos del pipeline). */
  prompt: string | null;
  /** Paso del pipeline que lanzó la pestaña. */
  stepId: string | null;
  /** Texto que se escribe en la terminal en cuanto arranca (instalación de skills). */
  initialInput: string | null;
```

  y en el efecto de ciclo de vida, justo antes de `api.startSession(…)`:

```ts
    if (tab.initialInput) pending.push(tab.initialInput);
```

  cambiando la llamada a `api.startSession(tab.projectId, tab.agentId, tab.resumeFrom, tab.prompt, tab.stepId, term.cols, term.rows, channel)`.

- [ ] **Step 6: Usar los helpers en `App.tsx`.**
  - import: `import { activeFor, liveCounts, newTab, reopenedTab, withoutProject, type OpenExtra } from "./terminals";`
  - sustituye `openAgent` por:

```tsx
  const openAgent = (project: ProjectDto, agentId: string, extra: OpenExtra = {}) => {
    const agent = agentList.find((a) => a.id === agentId);
    const key = crypto.randomUUID();
    setTabs((t) => [...t, newTab(key, project.id, project.name, agent, agentId, extra)]);
    remember(project.id, key);
  };
```

  - en `reopenTab`, sustituye el `setTabs(…)` por `setTabs((t) => t.map((x) => (x.key === key ? reopenedTab(x, fresh, mode) : x)));`
  - en `refreshMetrics`, añade `qc.invalidateQueries({ queryKey: ["steps"] });` y `qc.invalidateQueries({ queryKey: ["skills"] });` (al abrir y cerrar cada terminal se refrescan el pipeline y el estado del plugin).
  - en `ProjectView.tsx`, cambia el tipo de `onOpenAgent` a `(project: ProjectDto, agentId: string, extra?: OpenExtra) => void` e importa `type OpenExtra` de `../terminals`.

- [ ] **Step 7: Ejecutar los tests y el build.** Run: `pnpm -C app test && pnpm -C app build` → PASS.

- [ ] **Step 8: Hacer commit.** Commit: `feat(ui): tipos, API y lógica pura del pipeline; pestañas con prompt, paso y entrada inicial`

---

### Task 9: Frontend — pestaña Pipeline

**Files:**
- Create: `app/src/components/pipeline/useStepRun.ts`, `SkillsBanner.tsx`, `StepRow.tsx`, `PipelinePanel.tsx`
- Modify: `app/src/components/ProjectView.tsx`, `app/src/App.tsx`, `app/src/styles.css`

**Interfaces:**
- Consumes: Task 8 (`api.*`, `STEP_LABEL`, `stepActions`, `blockedTitle`, `INSTALL_COMMAND`, `OpenExtra`).
- Produces: `PipelinePanel({ project, onOpenAgent })`.

- [ ] **Step 1: `useStepRun.ts`.** Ejecuta una acción, muestra el error en línea y refresca el pipeline aunque falle:

```ts
import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";

export function useStepRun(projectId: string) {
  const qc = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const run = async (action: () => Promise<unknown>): Promise<boolean> => {
    setError(null);
    try {
      await action();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      qc.invalidateQueries({ queryKey: ["steps", projectId] });
    }
  };
  return { run, error };
}
```

- [ ] **Step 2: `SkillsBanner.tsx`.**

```tsx
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";

export function SkillsBanner({ projectId, onInstall }: { projectId: string; onInstall: () => void }) {
  const q = useQuery({ queryKey: ["skills", projectId], queryFn: () => api.skillsStatus(projectId) });
  if (!q.data || q.data.plugin) return null;
  return (
    <div className="banner row">
      <span>mattpocock/skills no está instalado.</span>
      <span className="spacer" />
      <button className="primary" onClick={onInstall}>Instalar</button>
    </div>
  );
}
```

- [ ] **Step 3: `StepRow.tsx`.**

```tsx
import { useState } from "react";
import { api } from "../../api";
import { blockedTitle, STEP_LABEL, stepActions } from "../../pipeline";
import type { StepView } from "../../types";

interface Props {
  step: StepView;
  steps: StepView[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  onLaunch: (step: StepView) => void;
}

export function StepRow({ step, steps, run, onLaunch }: Props) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(step.prompt);
  const blocked = blockedTitle(step, steps);
  const actions = stepActions(step.status);
  return (
    <li className={`step-row status-${step.status}`}>
      <div className="row">
        <span className="step-num">{step.position + 1}</span>
        <strong>{step.title}</strong>
        {blocked && <span title={blocked}>🔒</span>}
        <span className="chip">{STEP_LABEL[step.status]}</span>
        <code className="step-prompt">{step.prompt}</code>
        <span className="spacer" />
        {actions.includes("launch") && (
          <button className="primary" disabled={blocked !== null} onClick={() => onLaunch(step)}>Lanzar</button>
        )}
        {actions.includes("done") && (
          <button className="primary" onClick={() => run(() => api.markStepDone(step.id))}>Hecho</button>
        )}
        {actions.includes("relaunch") && <button onClick={() => onLaunch(step)}>Relanzar</button>}
        {actions.includes("skip") && <button onClick={() => run(() => api.skipStep(step.id))}>Saltar</button>}
        {actions.includes("unskip") && <button onClick={() => run(() => api.unskipStep(step.id))}>Recuperar</button>}
        {actions.includes("edit") && (
          <button
            onClick={() => {
              setDraft(step.prompt);
              setEditing((v) => !v);
            }}
          >
            Editar prompt
          </button>
        )}
      </div>
      {editing && (
        <form
          className="row step-editor"
          onSubmit={async (e) => {
            e.preventDefault();
            if (await run(() => api.setStepPrompt(step.id, draft))) setEditing(false);
          }}
        >
          <input autoFocus value={draft} onChange={(e) => setDraft(e.target.value)} aria-label="Prompt inicial" />
          <button className="primary" type="submit">Guardar</button>
          <button type="button" onClick={() => setEditing(false)}>Cancelar</button>
        </form>
      )}
    </li>
  );
}
```

- [ ] **Step 4: `PipelinePanel.tsx`.**

```tsx
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { INSTALL_COMMAND } from "../../pipeline";
import type { OpenExtra } from "../../terminals";
import type { ProjectDto, StepView } from "../../types";
import { SkillsBanner } from "./SkillsBanner";
import { StepRow } from "./StepRow";
import { useStepRun } from "./useStepRun";

interface Props {
  project: ProjectDto;
  onOpenAgent: (project: ProjectDto, agentId: string, extra?: OpenExtra) => void;
}

export function PipelinePanel({ project, onOpenAgent }: Props) {
  const q = useQuery({ queryKey: ["steps", project.id], queryFn: () => api.stepsPipeline(project.id) });
  const { run, error } = useStepRun(project.id);

  const install = () =>
    onOpenAgent(project, "shell", {
      title: `${project.name} · Instalar skills`,
      initialInput: `${INSTALL_COMMAND}\r`,
    });

  const launch = (step: StepView) =>
    run(async () => {
      const plan = await api.prepareLaunch(step.id);
      onOpenAgent(project, plan.agentId, {
        title: `${project.name} · ${step.title}`,
        prompt: plan.prompt,
        stepId: plan.stepId,
      });
    });

  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  const steps = q.data.steps;

  return (
    <div className="pipeline-panel">
      <SkillsBanner projectId={project.id} onInstall={install} />
      {error && <p className="error">{error}</p>}
      {steps.length === 0 ? (
        <div className="row">
          <span className="muted">Este proyecto aún no tiene pipeline.</span>
          <button className="primary" onClick={() => run(() => api.createDefaultPipeline(project.id))}>
            Crear pipeline por defecto
          </button>
        </div>
      ) : (
        <ol className="step-list">
          {steps.map((s) => (
            <StepRow key={s.id} step={s} steps={steps} run={run} onLaunch={launch} />
          ))}
        </ol>
      )}
    </div>
  );
}
```

- [ ] **Step 5: Subpestaña en `ProjectView.tsx`.**
  - import `import { PipelinePanel } from "./pipeline/PipelinePanel";`
  - el estado de la pestaña pasa a aceptar `"pipeline"`: `loadPref("project.tab", ["tasks", "pipeline", "metrics"] as const, "tasks")` y `pick = (t: "tasks" | "pipeline" | "metrics") => …`;
  - entre los botones Tareas y Métricas del `nav`:

```tsx
        <button role="tab" aria-selected={tab === "pipeline"} className={tab === "pipeline" ? "active" : ""} onClick={() => pick("pipeline")}>Pipeline</button>
```

  - sustituye la línea del contenido por:

```tsx
      {tab === "tasks" && <TasksPanel projectId={project.id} />}
      {tab === "pipeline" && <PipelinePanel project={project} onOpenAgent={onOpenAgent} />}
      {tab === "metrics" && <MetricsPanel projectId={project.id} />}
```

- [ ] **Step 6: Invalidación en vivo en `App.tsx`.** Importa `onStepsChanged` y añade, junto al `useEffect` de `onTasksChanged`:

```tsx
  useEffect(() => {
    const unlisten = onStepsChanged((e) => {
      qc.invalidateQueries({ queryKey: ["steps", e.projectId] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);
```

- [ ] **Step 7: Estilos.** Al final de `app/src/styles.css`:

```css
.banner { border: 1px solid var(--warn); border-radius: 8px; padding: 8px 10px; margin-bottom: 10px; }
.step-list { list-style: none; margin: 0; padding: 0; }
.step-row { border: 1px solid var(--border); border-radius: 8px; padding: 6px 10px; margin-bottom: 6px; }
.step-num { color: var(--muted); min-width: 1.5em; text-align: right; }
.step-prompt { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 260px; }
.step-row.status-done strong, .step-row.status-skipped strong { color: var(--muted); }
.step-row.status-skipped strong { text-decoration: line-through; }
.step-row.status-in_progress { border-color: var(--accent); }
.step-editor { margin-top: 6px; }
.step-editor input { flex: 1; }
```

- [ ] **Step 8: Ejecutar los tests y el build.** Run: `pnpm -C app test && pnpm -C app build` → PASS.

- [ ] **Step 9: Hacer commit.** Commit: `feat(ui): pestaña Pipeline con pasos, bloqueo, lanzamiento e instalación de skills`

---

### Task 10: Verificación en la app y documentación

- [ ] **Step 1: Ejecutar todas las comprobaciones.** Run: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `pnpm -C app test` y `pnpm -C app build` → todo limpio.

- [ ] **Step 2: Prueba manual.** Run en segundo plano: `pnpm -C app tauri dev`. Si falla con "Port 1420 is already in use", cierra el `node.exe` de Vite que quede vivo (`docs/next-steps.md`, nota de entorno). Pide al usuario que pruebe en un proyecto de prueba:
  1. Si el plugin no está instalado, el banner ofrece instalarlo; "Instalar" abre una Shell que ejecuta el comando; al cerrarla el banner desaparece. (Si ya está instalado, el banner no aparece.)
  2. "Crear pipeline por defecto" muestra los 9 pasos; en un repo con `docs/agents/issue-tracker.md` el paso 1 aparece Hecho.
  3. El paso 3 aparece con 🔒 y "Lanzar" deshabilitado mientras el 2 no esté Hecho/Saltado.
  4. Lanzar el paso 2 abre Claude Code con `/grill-with-docs` ya enviado y el paso pasa a En curso.
  5. Salir con `/exit`: el paso pasa a Por revisar; "Hecho" desbloquea el 3.
  6. Saltar el 3 desbloquea el 4; "Recuperar" lo devuelve a Pendiente.
  7. Editar el prompt del 4 y lanzarlo: Claude Code arranca con el prompt editado.
  8. Cerrar la app con un paso En curso y reabrirla: el paso aparece Por revisar.
  9. La consola no muestra errores ni violaciones de CSP.

  Si algo falla, usa superpowers:systematic-debugging antes de tocar código.

- [ ] **Step 3: Actualizar la documentación.** En `docs/next-steps.md`:
  - en "Estado", añade la línea del plan 8a (spec y plan en `docs/superpowers/specs|plans/2026-11-10-orchestator-plan8a-pipeline-steps*`);
  - en la sección 0, el siguiente paso pasa a ser el plan 8b (importar los tickets de `to-tickets` como tareas y `task_deps`);
  - en las pruebas manuales, añade los puntos 28–36 con lo verificado;
  - en la sección 3, marca la parte del plan 8 hecha y deja el 8b con lo que falta (importar `.scratch/<feature>/issues/*.md`, `**Blocked by:**` → `task_deps`, `**Status:** ready-for-agent` → `ready` con `assignee_kind = agent`);
  - en la sección 5 (mejoras menores), anota: "Pipeline: dos clics rápidos en Lanzar abren dos sesiones del mismo paso (cualquiera de las dos lo deja Por revisar)."

  Commit: `docs: next-steps tras el plan 8a`

- [ ] **Step 4: Cerrar la rama.** Usa superpowers:finishing-a-development-branch (merge a `master` cuando el usuario lo pida; el push, solo si lo pide).
