# Orchestator — Plan 6: Tareas e hitos — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Hitos y tareas por proyecto, con estados al estilo `triage`, dependencias sin ciclos, % de avance (por proyecto y por hito) y una columna Avance en el dashboard.

**Architecture:**
- Toda la lógica vive en `core`:
  - funciones puras en `domain/tasks.rs`;
  - dos puertos, `MilestoneRepo` y `TaskRepo`;
  - un `TaskService` que hace cumplir la regla de bloqueo y publica `TaskCompleted` y `TasksChanged`.
- SQLite guarda tres tablas nuevas, creadas en la migración `007`.
- La app expone comandos síncronos y reenvía `TasksChanged` como `tasks://changed`.
- La UI añade la pestaña Tareas en la vista de proyecto.

**Tech Stack:** Rust 2024 (workspace), rusqlite, chrono, serde, Tauri 2, React + TS + TanStack Query, vitest.

**Spec:** `docs/superpowers/specs/2026-11-10-orchestator-plan6-tasks-design.md`

## Global Constraints

- **Dependencias del núcleo:** `core` no depende de ningún adaptador, y no se añaden dependencias externas nuevas (ni Rust ni npm).
- **Estados:** se serializan exactamente como `backlog`, `needs_info`, `ready`, `in_progress`, `review`, `done` y `wontfix`.
  - `requires_unblocked()` es verdadero para `in_progress`, `review` y `done`.
  - Una dependencia en `done` o `wontfix` no bloquea.
- **Asignado:** `agent` o `human`. Es opcional.
- **Mensajes de validación exactos** (`CoreError::Validation`):
  - `"el título no puede estar vacío"`
  - `"bloqueada por: <títulos separados por \", \">"`
  - `"una tarea no puede depender de sí misma"`
  - `"las tareas son de proyectos distintos"`
  - `"esa dependencia formaría un ciclo"`
  - `"el hito es de otro proyecto"`
- **Avance:** `counted = total − wontfix`. El porcentaje es `floor(done * 100 / counted)`, y si `counted = 0` se muestra "—".
- **Fechas:**
  - Las fechas con hora se guardan en epoch ms (`time::to_ms` / `from_ms`).
  - `due` se guarda como texto `YYYY-MM-DD`.
  - "Hoy" es la fecha local (`Local::now().date_naive()` en la app).
- **Bus de eventos:** cada operación que modifica datos publica `DomainEvent::TasksChanged { project_id }` después de guardar. Los suscriptores no bloquean.
- **Textos:** toda la UI en español.
- **Verificación al final de cada task:**
  - siempre: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --all -- --check`;
  - en las tasks de frontend, además: `pnpm -C app test` y `pnpm -C app build`.
- **Commits:** terminan con la línea `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Se trabaja en la rama `plan6-tasks`.

## Mapa de archivos

| Archivo | Responsabilidad |
|---|---|
| `crates/core/src/domain/ids.rs` | `MilestoneId` y `TaskId`. |
| `crates/core/src/domain/tasks.rs` (nuevo) | Tipos (`TaskStatus`, `Assignee`, `Milestone`, `Task`, `TaskDep`, `Progress` y las vistas) y funciones puras (`clean_title`, `blockers`, `would_cycle`, `progress`). |
| `crates/core/src/ports/tasks.rs` (nuevo) | `MilestoneRepo` y `TaskRepo`. |
| `crates/core/src/events.rs` | `TaskCompleted` y `TasksChanged`. |
| `crates/core/src/testing.rs` | `InMemoryTaskStore`, que implementa los dos puertos. |
| `crates/core/src/services/task_service.rs` (nuevo) | Casos de uso y `project_tasks`. |
| `crates/core/src/domain/dashboard.rs` y `services/dashboard_service.rs` | `ProjectSummary.progress`. |
| `crates/adapter-sqlite/migrations/007_tasks.sql`, `src/tasks.rs` (nuevos) y `tests/tasks.rs` | Esquema y repos SQLite. |
| `app/src-tauri/src/{state,commands,lib,usage_events}.rs` | Composición, comandos y evento `tasks://changed`. |
| `app/src/{types,api}.ts` | DTOs, wrappers y `onTasksChanged`. |
| `app/src/tasks.ts` y `tasks.test.ts` (nuevos) | Etiquetas, formato del avance, `wouldCycle` y `groupByMilestone`. |
| `app/src/components/tasks/*` (nuevos) | `TasksPanel`, `MilestoneGroup`, `MilestoneForm`, `TaskRow`, `TaskEditor`, `ProgressBar` y `useRun`. |
| `app/src/components/ProjectView.tsx` | Pestañas Tareas \| Métricas. |
| `app/src/components/dashboard/SummaryTable.tsx` | Columna Avance. |
| `app/src/App.tsx` y `styles.css` | Invalidación en vivo y estilos. |

---

### Task 0: Rama

- [ ] **Step 1:** `git checkout -b plan6-tasks`. Antes, comprueba con `git status` que el árbol esté limpio.

---

### Task 1: Dominio de tareas (funciones puras)

**Files:**
- Modify: `crates/core/src/domain/ids.rs` (al final)
- Create: `crates/core/src/domain/tasks.rs`
- Modify: `crates/core/src/domain/mod.rs`

**Interfaces:**
- Produces:
  - `MilestoneId` y `TaskId`;
  - `TaskStatus { Backlog, NeedsInfo, Ready, InProgress, Review, Done, WontFix }`, con `ALL`, `as_str()`, `FromStr`, `requires_unblocked()` e `is_closed()`;
  - `Assignee { Agent, Human }`, con `as_str()` y `FromStr`;
  - `Milestone`, `NewMilestone`, `MilestonePatch`, `Task`, `NewTask`, `TaskPatch` y `TaskDep`;
  - `Progress { done: u32, counted: u32 }` y `Progress::percent() -> Option<u32>`;
  - `MilestoneView`, `TaskView` y `ProjectTasks`;
  - `clean_title(&str) -> CoreResult<String>`;
  - `Milestone::create(NewMilestone, DateTime<Utc>) -> CoreResult<Milestone>` y `Milestone::overdue(&self, NaiveDate, &[Task]) -> bool`;
  - `Task::create(NewTask, i64, DateTime<Utc>) -> CoreResult<Task>` y `Task::set_status(&mut self, TaskStatus, DateTime<Utc>)`;
  - `blockers(TaskId, &[TaskDep], &[Task]) -> Vec<TaskId>`, `would_cycle(&[TaskDep], TaskId, TaskId) -> bool` y `progress<'a>(impl IntoIterator<Item = &'a Task>) -> Progress`.

- [ ] **Step 1: Añadir los ids.** Al final de `crates/core/src/domain/ids.rs`:

```rust
id_type!(MilestoneId);
id_type!(TaskId);
```

- [ ] **Step 2: Registrar el módulo.** En `crates/core/src/domain/mod.rs`, añade `mod tasks;` (en orden alfabético, después de `mod session;`) y `pub use tasks::*;`.

- [ ] **Step 3: Escribir el dominio y los tests en rojo.** Crea `crates/core/src/domain/tasks.rs` con este contenido completo:

```rust
//! Tareas e hitos: estados al estilo `triage`, dependencias ("bloqueada por") y avance.
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{MilestoneId, ProjectId, TaskId};
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Backlog,
    NeedsInfo,
    Ready,
    InProgress,
    Review,
    Done,
    #[serde(rename = "wontfix")]
    WontFix,
}

impl TaskStatus {
    pub const ALL: [TaskStatus; 7] = [
        TaskStatus::Backlog,
        TaskStatus::NeedsInfo,
        TaskStatus::Ready,
        TaskStatus::InProgress,
        TaskStatus::Review,
        TaskStatus::Done,
        TaskStatus::WontFix,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TaskStatus::Backlog => "backlog",
            TaskStatus::NeedsInfo => "needs_info",
            TaskStatus::Ready => "ready",
            TaskStatus::InProgress => "in_progress",
            TaskStatus::Review => "review",
            TaskStatus::Done => "done",
            TaskStatus::WontFix => "wontfix",
        }
    }

    /// Estados a los que no puede pasar una tarea con dependencias abiertas.
    pub fn requires_unblocked(self) -> bool {
        matches!(
            self,
            TaskStatus::InProgress | TaskStatus::Review | TaskStatus::Done
        )
    }

    /// Terminada: ni bloquea a otras ni cuenta como pendiente.
    pub fn is_closed(self) -> bool {
        matches!(self, TaskStatus::Done | TaskStatus::WontFix)
    }
}

impl FromStr for TaskStatus {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        TaskStatus::ALL
            .into_iter()
            .find(|st| st.as_str() == s)
            .ok_or_else(|| CoreError::Validation(format!("estado de tarea inválido: {s}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Assignee {
    Agent,
    Human,
}

impl Assignee {
    pub fn as_str(self) -> &'static str {
        match self {
            Assignee::Agent => "agent",
            Assignee::Human => "human",
        }
    }
}

impl FromStr for Assignee {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "agent" => Ok(Assignee::Agent),
            "human" => Ok(Assignee::Human),
            _ => Err(CoreError::Validation(format!("asignado inválido: {s}"))),
        }
    }
}

/// Recorta el título; vacío es un error de validación.
pub fn clean_title(raw: &str) -> CoreResult<String> {
    let title = raw.trim();
    if title.is_empty() {
        return Err(CoreError::Validation("el título no puede estar vacío".into()));
    }
    Ok(title.to_string())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Milestone {
    pub id: MilestoneId,
    pub project_id: ProjectId,
    pub title: String,
    pub due: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMilestone {
    pub project_id: ProjectId,
    pub title: String,
    pub due: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MilestonePatch {
    pub id: MilestoneId,
    pub title: String,
    pub due: Option<NaiveDate>,
}

impl Milestone {
    pub fn create(input: NewMilestone, now: DateTime<Utc>) -> CoreResult<Self> {
        Ok(Self {
            id: MilestoneId::new(),
            project_id: input.project_id,
            title: clean_title(&input.title)?,
            due: input.due,
            created_at: now,
        })
    }

    /// Vencido: la fecha ya pasó y le quedan tareas sin terminar.
    pub fn overdue(&self, today: NaiveDate, tasks: &[Task]) -> bool {
        self.due.is_some_and(|d| d < today)
            && tasks
                .iter()
                .any(|t| t.milestone_id == Some(self.id) && !t.status.is_closed())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: TaskId,
    pub project_id: ProjectId,
    pub milestone_id: Option<MilestoneId>,
    pub title: String,
    pub body: String,
    pub status: TaskStatus,
    pub assignee: Option<Assignee>,
    pub position: i64,
    pub created_at: DateTime<Utc>,
    pub done_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub project_id: ProjectId,
    pub milestone_id: Option<MilestoneId>,
    pub title: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskPatch {
    pub id: TaskId,
    pub title: String,
    pub body: String,
    pub milestone_id: Option<MilestoneId>,
    pub assignee: Option<Assignee>,
}

impl Task {
    pub fn create(input: NewTask, position: i64, now: DateTime<Utc>) -> CoreResult<Self> {
        Ok(Self {
            id: TaskId::new(),
            project_id: input.project_id,
            milestone_id: input.milestone_id,
            title: clean_title(&input.title)?,
            body: input.body,
            status: TaskStatus::Backlog,
            assignee: None,
            position,
            created_at: now,
            done_at: None,
        })
    }

    /// Cambia el estado y mantiene `done_at` (se fija al entrar en Done y se borra al salir).
    pub fn set_status(&mut self, status: TaskStatus, now: DateTime<Utc>) {
        if status == TaskStatus::Done {
            if self.status != TaskStatus::Done {
                self.done_at = Some(now);
            }
        } else {
            self.done_at = None;
        }
        self.status = status;
    }
}

/// `task_id` está bloqueada por `blocked_by`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDep {
    pub task_id: TaskId,
    pub blocked_by: TaskId,
}

/// Dependencias de `task_id` que todavía no están terminadas (ni Done ni WontFix).
pub fn blockers(task_id: TaskId, deps: &[TaskDep], tasks: &[Task]) -> Vec<TaskId> {
    let status: HashMap<TaskId, TaskStatus> = tasks.iter().map(|t| (t.id, t.status)).collect();
    deps.iter()
        .filter(|d| d.task_id == task_id)
        .filter(|d| status.get(&d.blocked_by).is_some_and(|s| !s.is_closed()))
        .map(|d| d.blocked_by)
        .collect()
}

/// ¿Añadir "`task_id` bloqueada por `blocked_by`" formaría un ciclo?
/// Sí si `blocked_by` ya depende (de forma transitiva) de `task_id`, o si son la misma.
pub fn would_cycle(deps: &[TaskDep], task_id: TaskId, blocked_by: TaskId) -> bool {
    let mut stack = vec![blocked_by];
    let mut seen = HashSet::new();
    while let Some(cur) = stack.pop() {
        if cur == task_id {
            return true;
        }
        if !seen.insert(cur) {
            continue;
        }
        stack.extend(
            deps.iter()
                .filter(|d| d.task_id == cur)
                .map(|d| d.blocked_by),
        );
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: u32,
    /// Total menos las descartadas.
    pub counted: u32,
}

impl Progress {
    pub fn percent(&self) -> Option<u32> {
        (self.counted > 0).then(|| self.done * 100 / self.counted)
    }
}

pub fn progress<'a>(tasks: impl IntoIterator<Item = &'a Task>) -> Progress {
    let mut p = Progress::default();
    for t in tasks {
        match t.status {
            TaskStatus::WontFix => {}
            TaskStatus::Done => {
                p.done += 1;
                p.counted += 1;
            }
            _ => p.counted += 1,
        }
    }
    p
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MilestoneView {
    #[serde(flatten)]
    pub milestone: Milestone,
    pub progress: Progress,
    pub overdue: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskView {
    #[serde(flatten)]
    pub task: Task,
    /// Todas sus dependencias.
    pub depends_on: Vec<TaskId>,
    /// Solo las dependencias abiertas.
    pub blocked_by: Vec<TaskId>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTasks {
    pub milestones: Vec<MilestoneView>,
    pub tasks: Vec<TaskView>,
    pub progress: Progress,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    fn task(status: TaskStatus) -> Task {
        let mut t = Task::create(
            NewTask {
                project_id: ProjectId::new(),
                milestone_id: None,
                title: "t".into(),
                body: String::new(),
            },
            0,
            now(),
        )
        .unwrap();
        t.status = status;
        t
    }

    fn dep(task_id: TaskId, blocked_by: TaskId) -> TaskDep {
        TaskDep {
            task_id,
            blocked_by,
        }
    }

    #[test]
    fn status_strings_roundtrip_and_serde_matches() {
        for st in TaskStatus::ALL {
            assert_eq!(st.as_str().parse::<TaskStatus>().unwrap(), st);
            assert_eq!(
                serde_json::to_value(st).unwrap(),
                serde_json::Value::String(st.as_str().into())
            );
        }
        assert!("nope".parse::<TaskStatus>().is_err());
        assert_eq!("human".parse::<Assignee>().unwrap(), Assignee::Human);
    }

    #[test]
    fn title_is_trimmed_and_required() {
        assert_eq!(clean_title("  a  ").unwrap(), "a");
        assert_eq!(
            clean_title("   "),
            Err(CoreError::Validation("el título no puede estar vacío".into()))
        );
    }

    #[test]
    fn set_status_manages_done_at() {
        let mut t = task(TaskStatus::Ready);
        t.set_status(TaskStatus::Done, now());
        assert_eq!(t.done_at, Some(now()));
        let later = now() + chrono::Duration::seconds(5);
        t.set_status(TaskStatus::Done, later);
        assert_eq!(t.done_at, Some(now()), "volver a Done no mueve done_at");
        t.set_status(TaskStatus::Review, later);
        assert_eq!(t.done_at, None);
    }

    #[test]
    fn blockers_ignore_done_and_wontfix() {
        let a = task(TaskStatus::Done);
        let b = task(TaskStatus::WontFix);
        let c = task(TaskStatus::Ready);
        let x = task(TaskStatus::Backlog);
        let deps = [dep(x.id, a.id), dep(x.id, b.id), dep(x.id, c.id)];
        let tasks = [a, b, c.clone(), x.clone()];
        assert_eq!(blockers(x.id, &deps, &tasks), vec![c.id]);
    }

    #[test]
    fn cycle_detection() {
        let (a, b, c, d) = (TaskId::new(), TaskId::new(), TaskId::new(), TaskId::new());
        assert!(would_cycle(&[], a, a), "consigo misma");
        // b depende de a: añadir "a depende de b" es un ciclo directo.
        assert!(would_cycle(&[dep(b, a)], a, b));
        // c→b→a: "a depende de c" es un ciclo transitivo.
        assert!(would_cycle(&[dep(c, b), dep(b, a)], a, c));
        // Diamante: d→b, d→c, b→a, c→a. "d depende de a" no es ciclo.
        let diamond = [dep(d, b), dep(d, c), dep(b, a), dep(c, a)];
        assert!(!would_cycle(&diamond, d, a));
        assert!(would_cycle(&diamond, a, d));
    }

    #[test]
    fn progress_counts() {
        assert_eq!(progress(&[]), Progress::default());
        assert_eq!(Progress::default().percent(), None);
        let only_wontfix = [task(TaskStatus::WontFix)];
        assert_eq!(progress(&only_wontfix).percent(), None);
        let mixed = [
            task(TaskStatus::Done),
            task(TaskStatus::Ready),
            task(TaskStatus::InProgress),
            task(TaskStatus::WontFix),
        ];
        let p = progress(&mixed);
        assert_eq!(p, Progress { done: 1, counted: 3 });
        assert_eq!(p.percent(), Some(33));
    }

    #[test]
    fn overdue_rules() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 10).unwrap();
        let yesterday = today.pred_opt().unwrap();
        let mut m = Milestone::create(
            NewMilestone {
                project_id: ProjectId::new(),
                title: "M".into(),
                due: None,
            },
            now(),
        )
        .unwrap();
        let mut open = task(TaskStatus::Ready);
        open.milestone_id = Some(m.id);
        assert!(!m.overdue(today, &[open.clone()]), "sin fecha");
        m.due = Some(today);
        assert!(!m.overdue(today, &[open.clone()]), "vence hoy: aún no");
        m.due = Some(yesterday);
        assert!(m.overdue(today, &[open.clone()]));
        open.status = TaskStatus::Done;
        assert!(!m.overdue(today, &[open]), "todo terminado");
        assert!(!m.overdue(today, &[]), "sin tareas");
    }
}
```

- [ ] **Step 4: Ejecutar los tests.** Run: `cargo test -p orchestator-core domain::tasks`
  Expected: PASS (7 tests). Si `serde_json` no es dev-dependency de `orchestator-core`, añádelo en `[dev-dependencies]` copiando la versión que use el workspace (`grep serde_json Cargo.toml crates/*/Cargo.toml`).

- [ ] **Step 5: Verificar y hacer commit.**
  Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`
  Commit: `feat(core): dominio de tareas e hitos con estados, dependencias y avance`

---

### Task 2: Puertos, eventos y fake en memoria

**Files:**
- Create: `crates/core/src/ports/tasks.rs`
- Modify: `crates/core/src/ports/mod.rs`, `crates/core/src/events.rs`, `crates/core/src/testing.rs`

**Interfaces:**
- Consumes: los tipos de la Task 1.
- Produces:
  - `trait MilestoneRepo`: `insert(&Milestone)`, `update(&Milestone)`, `delete(&MilestoneId)`, `get(&MilestoneId) -> Option<Milestone>` y `list_by_project(&ProjectId) -> Vec<Milestone>`.
  - `trait TaskRepo`: `insert(&Task)`, `update(&Task)`, `delete(&TaskId)`, `get(&TaskId) -> Option<Task>`, `list_by_project(&ProjectId) -> Vec<Task>`, `max_position(&ProjectId, Option<&MilestoneId>) -> Option<i64>`, `swap_positions(&TaskId, &TaskId)`, `deps_by_project(&ProjectId) -> Vec<TaskDep>`, `add_dep(&TaskDep)`, `remove_dep(&TaskDep)` y `progress_by_project() -> Vec<(ProjectId, Progress)>`.
  - Todos los métodos devuelven `CoreResult`.
  - `DomainEvent::TaskCompleted { task_id, project_id }` y `DomainEvent::TasksChanged { project_id }`.
  - `testing::InMemoryTaskStore`, que implementa los dos traits.

- [ ] **Step 1: Escribir los puertos.** Crea `crates/core/src/ports/tasks.rs`:

```rust
use crate::CoreResult;
use crate::domain::{Milestone, MilestoneId, Progress, ProjectId, Task, TaskDep, TaskId};

pub trait MilestoneRepo: Send + Sync {
    fn insert(&self, m: &Milestone) -> CoreResult<()>;
    /// NotFound si no existe.
    fn update(&self, m: &Milestone) -> CoreResult<()>;
    /// NotFound si no existe. Sus tareas quedan sin hito.
    fn delete(&self, id: &MilestoneId) -> CoreResult<()>;
    fn get(&self, id: &MilestoneId) -> CoreResult<Option<Milestone>>;
    /// Por `due` (sin fecha al final) y luego por `created_at`.
    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Milestone>>;
}

pub trait TaskRepo: Send + Sync {
    fn insert(&self, t: &Task) -> CoreResult<()>;
    /// Actualiza todos los campos menos `id`, `project_id` y `created_at`. NotFound si no existe.
    fn update(&self, t: &Task) -> CoreResult<()>;
    /// NotFound si no existe. Borra sus dependencias en ambos sentidos.
    fn delete(&self, id: &TaskId) -> CoreResult<()>;
    fn get(&self, id: &TaskId) -> CoreResult<Option<Task>>;
    /// Por `position` y luego por `created_at`.
    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Task>>;
    /// Mayor `position` del grupo (`None` = sin hito). `None` si el grupo está vacío.
    fn max_position(
        &self,
        project_id: &ProjectId,
        milestone_id: Option<&MilestoneId>,
    ) -> CoreResult<Option<i64>>;
    /// Intercambia las posiciones de dos tareas en una sola transacción.
    fn swap_positions(&self, a: &TaskId, b: &TaskId) -> CoreResult<()>;
    fn deps_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<TaskDep>>;
    /// Idempotente.
    fn add_dep(&self, dep: &TaskDep) -> CoreResult<()>;
    fn remove_dep(&self, dep: &TaskDep) -> CoreResult<()>;
    /// Solo proyectos con al menos una tarea.
    fn progress_by_project(&self) -> CoreResult<Vec<(ProjectId, Progress)>>;
}
```

  En `ports/mod.rs`, añade `mod tasks;` y `pub use tasks::*;`.

- [ ] **Step 2: Añadir los eventos.** En `crates/core/src/events.rs`, cambia el import por `use crate::domain::{ProjectId, Session, SessionId, TaskId, UsageTotals};` y añade estas variantes al final de `DomainEvent`:

```rust
    /// Una tarea entró en `done`.
    TaskCompleted {
        task_id: TaskId,
        project_id: ProjectId,
    },
    /// Cambió cualquier tarea, hito o dependencia del proyecto.
    TasksChanged { project_id: ProjectId },
```

- [ ] **Step 3: Escribir el fake y su test en rojo.** Al final de `crates/core/src/testing.rs`:

```rust
use crate::domain::{Milestone, MilestoneId, Progress, Task, TaskDep, TaskId, progress};
use crate::ports::{MilestoneRepo, TaskRepo};

/// Hitos, tareas y dependencias en memoria; imita las FK de SQLite
/// (borrar un hito deja sus tareas sin hito; borrar una tarea borra sus dependencias).
#[derive(Default)]
pub struct InMemoryTaskStore {
    milestones: Mutex<Vec<Milestone>>,
    tasks: Mutex<Vec<Task>>,
    deps: Mutex<Vec<TaskDep>>,
}

impl MilestoneRepo for InMemoryTaskStore {
    fn insert(&self, m: &Milestone) -> CoreResult<()> {
        self.milestones.lock().unwrap().push(m.clone());
        Ok(())
    }
    fn update(&self, m: &Milestone) -> CoreResult<()> {
        let mut items = self.milestones.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|x| x.id == m.id)
            .ok_or_else(|| CoreError::NotFound(format!("hito {}", m.id)))?;
        *slot = m.clone();
        Ok(())
    }
    fn delete(&self, id: &MilestoneId) -> CoreResult<()> {
        let mut items = self.milestones.lock().unwrap();
        let before = items.len();
        items.retain(|x| x.id != *id);
        if items.len() == before {
            return Err(CoreError::NotFound(format!("hito {id}")));
        }
        for t in self.tasks.lock().unwrap().iter_mut() {
            if t.milestone_id == Some(*id) {
                t.milestone_id = None;
            }
        }
        Ok(())
    }
    fn get(&self, id: &MilestoneId) -> CoreResult<Option<Milestone>> {
        Ok(self.milestones.lock().unwrap().iter().find(|x| x.id == *id).cloned())
    }
    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Milestone>> {
        let mut out: Vec<Milestone> = self
            .milestones
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.project_id == *project_id)
            .cloned()
            .collect();
        out.sort_by_key(|m| (m.due.is_none(), m.due, m.created_at));
        Ok(out)
    }
}

impl TaskRepo for InMemoryTaskStore {
    fn insert(&self, t: &Task) -> CoreResult<()> {
        self.tasks.lock().unwrap().push(t.clone());
        Ok(())
    }
    fn update(&self, t: &Task) -> CoreResult<()> {
        let mut items = self.tasks.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|x| x.id == t.id)
            .ok_or_else(|| CoreError::NotFound(format!("tarea {}", t.id)))?;
        *slot = t.clone();
        Ok(())
    }
    fn delete(&self, id: &TaskId) -> CoreResult<()> {
        let mut items = self.tasks.lock().unwrap();
        let before = items.len();
        items.retain(|x| x.id != *id);
        if items.len() == before {
            return Err(CoreError::NotFound(format!("tarea {id}")));
        }
        self.deps
            .lock()
            .unwrap()
            .retain(|d| d.task_id != *id && d.blocked_by != *id);
        Ok(())
    }
    fn get(&self, id: &TaskId) -> CoreResult<Option<Task>> {
        Ok(self.tasks.lock().unwrap().iter().find(|x| x.id == *id).cloned())
    }
    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Task>> {
        let mut out: Vec<Task> = self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.project_id == *project_id)
            .cloned()
            .collect();
        out.sort_by_key(|t| (t.position, t.created_at));
        Ok(out)
    }
    fn max_position(
        &self,
        project_id: &ProjectId,
        milestone_id: Option<&MilestoneId>,
    ) -> CoreResult<Option<i64>> {
        Ok(self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.project_id == *project_id && t.milestone_id.as_ref() == milestone_id)
            .map(|t| t.position)
            .max())
    }
    fn swap_positions(&self, a: &TaskId, b: &TaskId) -> CoreResult<()> {
        let mut items = self.tasks.lock().unwrap();
        let pa = items.iter().find(|t| t.id == *a).map(|t| t.position);
        let pb = items.iter().find(|t| t.id == *b).map(|t| t.position);
        let (Some(pa), Some(pb)) = (pa, pb) else {
            return Err(CoreError::NotFound("tarea".into()));
        };
        for t in items.iter_mut() {
            if t.id == *a {
                t.position = pb;
            } else if t.id == *b {
                t.position = pa;
            }
        }
        Ok(())
    }
    fn deps_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<TaskDep>> {
        let tasks = self.tasks.lock().unwrap();
        let ids: HashSet<TaskId> = tasks
            .iter()
            .filter(|t| t.project_id == *project_id)
            .map(|t| t.id)
            .collect();
        Ok(self
            .deps
            .lock()
            .unwrap()
            .iter()
            .filter(|d| ids.contains(&d.task_id))
            .copied()
            .collect())
    }
    fn add_dep(&self, dep: &TaskDep) -> CoreResult<()> {
        let mut deps = self.deps.lock().unwrap();
        if !deps.contains(dep) {
            deps.push(*dep);
        }
        Ok(())
    }
    fn remove_dep(&self, dep: &TaskDep) -> CoreResult<()> {
        self.deps.lock().unwrap().retain(|d| d != dep);
        Ok(())
    }
    fn progress_by_project(&self) -> CoreResult<Vec<(ProjectId, Progress)>> {
        let tasks = self.tasks.lock().unwrap();
        let mut by: HashMap<ProjectId, Vec<&Task>> = HashMap::new();
        for t in tasks.iter() {
            by.entry(t.project_id).or_default().push(t);
        }
        Ok(by
            .into_iter()
            .map(|(pid, ts)| (pid, progress(ts)))
            .collect())
    }
}

#[cfg(test)]
mod task_store_tests {
    use super::*;
    use crate::domain::{NewMilestone, NewTask};

    #[test]
    fn deleting_milestone_and_task_mimics_foreign_keys() {
        let store = InMemoryTaskStore::default();
        let pid = ProjectId::new();
        let now = Utc::now();
        let m = Milestone::create(
            NewMilestone { project_id: pid, title: "M".into(), due: None },
            now,
        )
        .unwrap();
        MilestoneRepo::insert(&store, &m).unwrap();
        let new = |title: &str| NewTask {
            project_id: pid,
            milestone_id: Some(m.id),
            title: title.into(),
            body: String::new(),
        };
        let a = Task::create(new("a"), 0, now).unwrap();
        let b = Task::create(new("b"), 1, now).unwrap();
        TaskRepo::insert(&store, &a).unwrap();
        TaskRepo::insert(&store, &b).unwrap();
        store.add_dep(&TaskDep { task_id: b.id, blocked_by: a.id }).unwrap();
        store.add_dep(&TaskDep { task_id: b.id, blocked_by: a.id }).unwrap();
        assert_eq!(store.deps_by_project(&pid).unwrap().len(), 1);

        MilestoneRepo::delete(&store, &m.id).unwrap();
        assert!(TaskRepo::get(&store, &a.id).unwrap().unwrap().milestone_id.is_none());
        TaskRepo::delete(&store, &a.id).unwrap();
        assert!(store.deps_by_project(&pid).unwrap().is_empty());
        assert!(TaskRepo::delete(&store, &a.id).is_err());
    }
}
```

  Si `use` en mitad del archivo choca con nombres que ya están importados arriba (`HashMap`, `HashSet`, `Utc`, `Mutex`, `ProjectId` y `CoreError`, que ya están en la cabecera), no los repitas. Solo hay que importar lo nuevo.

- [ ] **Step 4: Ejecutar los tests.** Run: `cargo test -p orchestator-core task_store_tests` → PASS. Run: `cargo test --workspace` → PASS. Los `match` sobre `DomainEvent` que ya existen tienen `_ =>`, así que las variantes nuevas no los rompen.

- [ ] **Step 5: Verificar y hacer commit.**
  Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`
  Commit: `feat(core): puertos MilestoneRepo/TaskRepo, eventos de tareas y fake en memoria`

---

### Task 3: Persistencia SQLite (migración 007 y repos)

**Files:**
- Create: `crates/adapter-sqlite/migrations/007_tasks.sql`, `crates/adapter-sqlite/src/tasks.rs` y `crates/adapter-sqlite/tests/tasks.rs`
- Modify: `crates/adapter-sqlite/src/db.rs` (`MIGRATIONS`), `crates/adapter-sqlite/src/lib.rs` y `crates/adapter-sqlite/tests/pending.rs` (test `migration_006_is_the_latest`)

**Interfaces:**
- Consumes: `MilestoneRepo` y `TaskRepo` de la Task 2.
- Produces: `orchestator_sqlite::SqliteMilestoneRepo::new(Arc<Db>)` y `orchestator_sqlite::SqliteTaskRepo::new(Arc<Db>)`.

- [ ] **Step 1: Crear la migración.** Crea `crates/adapter-sqlite/migrations/007_tasks.sql`:

```sql
CREATE TABLE milestones (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id),
    title       TEXT NOT NULL,
    due         TEXT,
    created_at  INTEGER NOT NULL
);
CREATE INDEX idx_milestones_project ON milestones(project_id);

CREATE TABLE tasks (
    id            TEXT PRIMARY KEY,
    project_id    TEXT NOT NULL REFERENCES projects(id),
    milestone_id  TEXT REFERENCES milestones(id) ON DELETE SET NULL,
    title         TEXT NOT NULL,
    body          TEXT NOT NULL DEFAULT '',
    status        TEXT NOT NULL DEFAULT 'backlog',
    assignee      TEXT,
    position      INTEGER NOT NULL,
    created_at    INTEGER NOT NULL,
    done_at       INTEGER
);
CREATE INDEX idx_tasks_project ON tasks(project_id);

CREATE TABLE task_deps (
    task_id     TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    blocked_by  TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, blocked_by)
);
```

  En `db.rs`, añade `include_str!("../migrations/007_tasks.sql"),` al final de `MIGRATIONS`. En `tests/pending.rs`, renombra el test a `migration_007_is_the_latest` y haz que compruebe `assert_eq!(latest_version(), 7);`.

- [ ] **Step 2: Escribir los tests de integración en rojo.** Crea `crates/adapter-sqlite/tests/tasks.rs`:

```rust
use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use orchestator_core::domain::{
    Milestone, NewMilestone, NewProject, NewTask, Progress, Project, ProjectId, Task, TaskDep,
    TaskStatus,
};
use orchestator_core::ports::{MilestoneRepo, ProjectRepo, TaskRepo};
use orchestator_sqlite::{Db, SqliteMilestoneRepo, SqliteProjectRepo, SqliteTaskRepo};

struct Fx {
    milestones: SqliteMilestoneRepo,
    tasks: SqliteTaskRepo,
    pid: ProjectId,
}

fn setup() -> Fx {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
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
    Fx {
        milestones: SqliteMilestoneRepo::new(db.clone()),
        tasks: SqliteTaskRepo::new(db),
        pid: p.id,
    }
}

impl Fx {
    fn milestone(&self, title: &str, due: Option<NaiveDate>) -> Milestone {
        let m = Milestone::create(
            NewMilestone { project_id: self.pid, title: title.into(), due },
            Utc::now(),
        )
        .unwrap();
        self.milestones.insert(&m).unwrap();
        m
    }
    fn task(&self, title: &str, milestone: Option<&Milestone>, position: i64) -> Task {
        let t = Task::create(
            NewTask {
                project_id: self.pid,
                milestone_id: milestone.map(|m| m.id),
                title: title.into(),
                body: "cuerpo\nlínea 2".into(),
            },
            position,
            Utc::now(),
        )
        .unwrap();
        self.tasks.insert(&t).unwrap();
        t
    }
}

#[test]
fn milestones_crud_and_order() {
    let f = setup();
    let d = |m, d| NaiveDate::from_ymd_opt(2026, m, d);
    let late = f.milestone("tarde", d(12, 1));
    let none = f.milestone("sin fecha", None);
    let early = f.milestone("pronto", d(11, 20));
    let ids: Vec<_> = f.milestones.list_by_project(&f.pid).unwrap().iter().map(|m| m.id).collect();
    assert_eq!(ids, vec![early.id, late.id, none.id]);

    let mut edited = late.clone();
    edited.title = "renombrado".into();
    edited.due = None;
    f.milestones.update(&edited).unwrap();
    assert_eq!(f.milestones.get(&late.id).unwrap().unwrap(), edited);
    f.milestones.delete(&early.id).unwrap();
    assert!(f.milestones.get(&early.id).unwrap().is_none());
    assert!(f.milestones.delete(&early.id).is_err());
}

#[test]
fn tasks_roundtrip_update_and_order() {
    let f = setup();
    let m = f.milestone("M", None);
    let b = f.task("b", Some(&m), 1);
    let a = f.task("a", Some(&m), 0);
    let loose = f.task("suelta", None, 0);
    let got: Vec<_> = f.tasks.list_by_project(&f.pid).unwrap().iter().map(|t| t.id).collect();
    assert_eq!(got.len(), 3);
    assert_eq!(f.tasks.get(&a.id).unwrap().unwrap(), a);

    let mut done = b.clone();
    done.set_status(TaskStatus::Done, Utc::now());
    done.assignee = Some(orchestator_core::domain::Assignee::Agent);
    f.tasks.update(&done).unwrap();
    let back = f.tasks.get(&b.id).unwrap().unwrap();
    assert_eq!(back.status, TaskStatus::Done);
    assert_eq!(back.assignee, done.assignee);
    assert!(back.done_at.is_some());

    assert_eq!(f.tasks.max_position(&f.pid, Some(&m.id)).unwrap(), Some(1));
    assert_eq!(f.tasks.max_position(&f.pid, None).unwrap(), Some(0));
    f.tasks.swap_positions(&a.id, &b.id).unwrap();
    assert_eq!(f.tasks.get(&a.id).unwrap().unwrap().position, 1);
    assert_eq!(f.tasks.get(&b.id).unwrap().unwrap().position, 0);
    let _ = loose;
}

#[test]
fn foreign_keys_set_null_and_cascade() {
    let f = setup();
    let m = f.milestone("M", None);
    let a = f.task("a", Some(&m), 0);
    let b = f.task("b", Some(&m), 1);
    let dep = TaskDep { task_id: b.id, blocked_by: a.id };
    f.tasks.add_dep(&dep).unwrap();
    f.tasks.add_dep(&dep).unwrap();
    assert_eq!(f.tasks.deps_by_project(&f.pid).unwrap(), vec![dep]);

    f.milestones.delete(&m.id).unwrap();
    assert!(f.tasks.get(&a.id).unwrap().unwrap().milestone_id.is_none());

    f.tasks.delete(&a.id).unwrap();
    assert!(f.tasks.deps_by_project(&f.pid).unwrap().is_empty());
    assert!(f.tasks.delete(&a.id).is_err());

    let c = f.task("c", None, 2);
    let dep2 = TaskDep { task_id: c.id, blocked_by: b.id };
    f.tasks.add_dep(&dep2).unwrap();
    f.tasks.remove_dep(&dep2).unwrap();
    assert!(f.tasks.deps_by_project(&f.pid).unwrap().is_empty());
}

#[test]
fn progress_by_project_counts_done_and_excludes_wontfix() {
    let f = setup();
    for (i, st) in [TaskStatus::Done, TaskStatus::Ready, TaskStatus::WontFix].into_iter().enumerate() {
        let mut t = f.task(&format!("t{i}"), None, i as i64);
        t.set_status(st, Utc::now());
        f.tasks.update(&t).unwrap();
    }
    assert_eq!(
        f.tasks.progress_by_project().unwrap(),
        vec![(f.pid, Progress { done: 1, counted: 2 })]
    );
}
```

  Run: `cargo test -p orchestator-sqlite --test tasks`. Expected: FAIL, porque `SqliteMilestoneRepo` no existe.

- [ ] **Step 3: Implementar los repos.** Crea `crates/adapter-sqlite/src/tasks.rs`:

```rust
use std::sync::Arc;

use chrono::NaiveDate;
use orchestator_core::domain::{
    Milestone, MilestoneId, Progress, ProjectId, Task, TaskDep, TaskId,
};
use orchestator_core::ports::{MilestoneRepo, TaskRepo};
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

const M_COLS: &str = "id, project_id, title, due, created_at";
const T_COLS: &str =
    "id, project_id, milestone_id, title, body, status, assignee, position, created_at, done_at";

pub struct SqliteMilestoneRepo {
    db: Arc<Db>,
}

impl SqliteMilestoneRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

pub struct SqliteTaskRepo {
    db: Arc<Db>,
}

impl SqliteTaskRepo {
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

fn row_to_milestone(r: &Row<'_>) -> rusqlite::Result<Milestone> {
    let due: Option<String> = r.get(3)?;
    Ok(Milestone {
        id: parse(0, r.get(0)?)?,
        project_id: parse(1, r.get(1)?)?,
        title: r.get(2)?,
        due: due
            .map(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").map_err(|e| conv_err(3, e)))
            .transpose()?,
        created_at: from_ms(r.get(4)?),
    })
}

fn row_to_task(r: &Row<'_>) -> rusqlite::Result<Task> {
    let milestone: Option<String> = r.get(2)?;
    let assignee: Option<String> = r.get(6)?;
    let done_at: Option<i64> = r.get(9)?;
    Ok(Task {
        id: parse(0, r.get(0)?)?,
        project_id: parse(1, r.get(1)?)?,
        milestone_id: milestone.map(|m| parse(2, m)).transpose()?,
        title: r.get(3)?,
        body: r.get(4)?,
        status: parse(5, r.get(5)?)?,
        assignee: assignee.map(|a| parse(6, a)).transpose()?,
        position: r.get(7)?,
        created_at: from_ms(r.get(8)?),
        done_at: done_at.map(from_ms),
    })
}

fn due_str(d: Option<NaiveDate>) -> Option<String> {
    d.map(|d| d.format("%Y-%m-%d").to_string())
}

impl MilestoneRepo for SqliteMilestoneRepo {
    fn insert(&self, m: &Milestone) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!("INSERT INTO milestones ({M_COLS}) VALUES (?1, ?2, ?3, ?4, ?5)"),
                params![
                    m.id.to_string(),
                    m.project_id.to_string(),
                    m.title,
                    due_str(m.due),
                    to_ms(m.created_at)
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, m: &Milestone) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute(
                "UPDATE milestones SET title = ?2, due = ?3 WHERE id = ?1",
                params![m.id.to_string(), m.title, due_str(m.due)],
            )
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("hito {}", m.id)));
        }
        Ok(())
    }

    fn delete(&self, id: &MilestoneId) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute("DELETE FROM milestones WHERE id = ?1", [id.to_string()])
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("hito {id}")));
        }
        Ok(())
    }

    fn get(&self, id: &MilestoneId) -> CoreResult<Option<Milestone>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {M_COLS} FROM milestones WHERE id = ?1"),
                [id.to_string()],
                row_to_milestone,
            )
            .optional()
            .map_err(storage)
    }

    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Milestone>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {M_COLS} FROM milestones WHERE project_id = ?1 \
                 ORDER BY due IS NULL, due, created_at"
            ))
            .map_err(storage)?;
        let rows = stmt
            .query_map([project_id.to_string()], row_to_milestone)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }
}

impl TaskRepo for SqliteTaskRepo {
    fn insert(&self, t: &Task) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!(
                    "INSERT INTO tasks ({T_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
                ),
                params![
                    t.id.to_string(),
                    t.project_id.to_string(),
                    t.milestone_id.map(|m| m.to_string()),
                    t.title,
                    t.body,
                    t.status.as_str(),
                    t.assignee.map(|a| a.as_str()),
                    t.position,
                    to_ms(t.created_at),
                    t.done_at.map(to_ms)
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, t: &Task) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute(
                "UPDATE tasks SET milestone_id = ?2, title = ?3, body = ?4, status = ?5, \
                 assignee = ?6, position = ?7, done_at = ?8 WHERE id = ?1",
                params![
                    t.id.to_string(),
                    t.milestone_id.map(|m| m.to_string()),
                    t.title,
                    t.body,
                    t.status.as_str(),
                    t.assignee.map(|a| a.as_str()),
                    t.position,
                    t.done_at.map(to_ms)
                ],
            )
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("tarea {}", t.id)));
        }
        Ok(())
    }

    fn delete(&self, id: &TaskId) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute("DELETE FROM tasks WHERE id = ?1", [id.to_string()])
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("tarea {id}")));
        }
        Ok(())
    }

    fn get(&self, id: &TaskId) -> CoreResult<Option<Task>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {T_COLS} FROM tasks WHERE id = ?1"),
                [id.to_string()],
                row_to_task,
            )
            .optional()
            .map_err(storage)
    }

    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Task>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {T_COLS} FROM tasks WHERE project_id = ?1 ORDER BY position, created_at"
            ))
            .map_err(storage)?;
        let rows = stmt
            .query_map([project_id.to_string()], row_to_task)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }

    fn max_position(
        &self,
        project_id: &ProjectId,
        milestone_id: Option<&MilestoneId>,
    ) -> CoreResult<Option<i64>> {
        self.db
            .conn()
            .query_row(
                "SELECT MAX(position) FROM tasks WHERE project_id = ?1 AND milestone_id IS ?2",
                params![project_id.to_string(), milestone_id.map(|m| m.to_string())],
                |r| r.get(0),
            )
            .map_err(storage)
    }

    fn swap_positions(&self, a: &TaskId, b: &TaskId) -> CoreResult<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let pos = |id: &TaskId| -> CoreResult<i64> {
            tx.query_row(
                "SELECT position FROM tasks WHERE id = ?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or_else(|| CoreError::NotFound(format!("tarea {id}")))
        };
        let (pa, pb) = (pos(a)?, pos(b)?);
        tx.execute(
            "UPDATE tasks SET position = ?2 WHERE id = ?1",
            params![a.to_string(), pb],
        )
        .map_err(storage)?;
        tx.execute(
            "UPDATE tasks SET position = ?2 WHERE id = ?1",
            params![b.to_string(), pa],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)
    }

    fn deps_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<TaskDep>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT d.task_id, d.blocked_by FROM task_deps d \
                 JOIN tasks t ON t.id = d.task_id WHERE t.project_id = ?1",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map([project_id.to_string()], |r| {
                Ok(TaskDep {
                    task_id: parse(0, r.get(0)?)?,
                    blocked_by: parse(1, r.get(1)?)?,
                })
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }

    fn add_dep(&self, dep: &TaskDep) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "INSERT OR IGNORE INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
                params![dep.task_id.to_string(), dep.blocked_by.to_string()],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn remove_dep(&self, dep: &TaskDep) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "DELETE FROM task_deps WHERE task_id = ?1 AND blocked_by = ?2",
                params![dep.task_id.to_string(), dep.blocked_by.to_string()],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn progress_by_project(&self) -> CoreResult<Vec<(ProjectId, Progress)>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT project_id, SUM(status = 'done'), SUM(status != 'wontfix') \
                 FROM tasks GROUP BY project_id",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                let (done, counted): (i64, i64) = (r.get(1)?, r.get(2)?);
                Ok((
                    parse(0, r.get(0)?)?,
                    Progress {
                        done: done as u32,
                        counted: counted as u32,
                    },
                ))
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }
}
```

  En `lib.rs`, añade `mod tasks;` y `pub use tasks::{SqliteMilestoneRepo, SqliteTaskRepo};`.
  Si el borrow checker rechaza el cierre `pos` (préstamo de `tx` mientras luego se llama a `tx.execute`), cambia el cierre por una función libre `fn position(tx: &rusqlite::Transaction<'_>, id: &TaskId) -> CoreResult<i64>`.

- [ ] **Step 4: Ejecutar los tests.** Run: `cargo test -p orchestator-sqlite` → PASS. Esto incluye `tests/tasks.rs` y `migration_007_is_the_latest`. Las migraciones se aplican en orden, así que la 007 corre sobre bases que ya tienen datos del plan 5 (es la misma ruta que prueban los demás tests).

- [ ] **Step 5: Verificar y hacer commit.**
  Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`
  Commit: `feat(sqlite): migración 007 y repos de hitos, tareas y dependencias`

---

### Task 4: `TaskService`

**Files:**
- Create: `crates/core/src/services/task_service.rs`
- Modify: `crates/core/src/services/mod.rs`

**Interfaces:**
- Consumes: Tasks 1 y 2, `ProjectRepo`, `Clock` y `EventBus`.
- Produces:
  - `TaskDeps { projects, milestones, tasks, clock, events }`, con todos los campos públicos y de tipo `Arc<dyn …>` o `Arc<EventBus>`.
  - `Direction { Up, Down }`, que se deserializa como `"up"` / `"down"`.
  - `TaskService::new(TaskDeps)`.
  - Métodos de `TaskService`:
    - `create_milestone(NewMilestone) -> Milestone`, `update_milestone(MilestonePatch) -> Milestone` y `delete_milestone(&MilestoneId)`;
    - `create_task(NewTask) -> Task`, `update_task(TaskPatch) -> Task`, `move_task(&TaskId, Direction)`, `set_status(&TaskId, TaskStatus) -> Task` y `delete_task(&TaskId)`;
    - `add_dep(&TaskId, &TaskId)` y `remove_dep(&TaskId, &TaskId)`, donde el primer argumento es la tarea y el segundo `blocked_by`;
    - `project_tasks(&ProjectId, NaiveDate) -> ProjectTasks`.
  - Todos devuelven `CoreResult`.

- [ ] **Step 1: Escribir los tests en rojo.** Crea `crates/core/src/services/task_service.rs` con el bloque de tests de abajo y un `TaskService` vacío para que compile hasta el punto de fallar. Añade `mod task_service;` y `pub use task_service::*;` en `services/mod.rs`.

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project};
    use crate::events::DomainEvent;
    use crate::ports::ProjectRepo;
    use crate::testing::{EventLog, FakeClock, InMemoryProjectRepo, InMemoryTaskStore};
    use chrono::{DateTime, NaiveDate, Utc};

    struct Fx {
        svc: TaskService,
        log: EventLog,
        pid: ProjectId,
    }

    fn fx() -> Fx {
        let projects = Arc::new(InMemoryProjectRepo::default());
        let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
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
        let store = Arc::new(InMemoryTaskStore::default());
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        Fx {
            svc: TaskService::new(TaskDeps {
                projects,
                milestones: store.clone(),
                tasks: store,
                clock: Arc::new(FakeClock::new(now)),
                events,
            }),
            log,
            pid: p.id,
        }
    }

    impl Fx {
        fn task(&self, title: &str, milestone: Option<MilestoneId>) -> Task {
            self.svc
                .create_task(NewTask {
                    project_id: self.pid,
                    milestone_id: milestone,
                    title: title.into(),
                    body: String::new(),
                })
                .unwrap()
        }
        fn milestone(&self, title: &str) -> Milestone {
            self.svc
                .create_milestone(NewMilestone {
                    project_id: self.pid,
                    title: title.into(),
                    due: None,
                })
                .unwrap()
        }
        fn today() -> NaiveDate {
            NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()
        }
        fn changed(&self) -> usize {
            self.log
                .events()
                .iter()
                .filter(|e| matches!(e, DomainEvent::TasksChanged { .. }))
                .count()
        }
    }

    #[test]
    fn create_task_goes_last_in_its_group() {
        let f = fx();
        let m = f.milestone("M");
        assert_eq!(f.task("a", Some(m.id)).position, 0);
        assert_eq!(f.task("b", Some(m.id)).position, 1);
        assert_eq!(f.task("suelta", None).position, 0);
        assert_eq!(f.task("x", None).status, TaskStatus::Backlog);
    }

    #[test]
    fn unknown_project_is_rejected() {
        let f = fx();
        let err = f
            .svc
            .create_milestone(NewMilestone {
                project_id: ProjectId::new(),
                title: "x".into(),
                due: None,
            })
            .unwrap_err();
        assert!(matches!(err, CoreError::NotFound(_)));
    }

    #[test]
    fn milestone_from_another_project_in_same_store() {
        let f = fx();
        let m = f.milestone("M");
        // Segundo proyecto en el mismo repo de proyectos.
        let p2 = Project::create(
            NewProject {
                name: "Otro".into(),
                path: std::env::temp_dir().join("otro"),
                default_agent: "shell".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap();
        f.svc.deps.projects.insert(&p2).unwrap();
        let err = f
            .svc
            .create_task(NewTask {
                project_id: p2.id,
                milestone_id: Some(m.id),
                title: "t".into(),
                body: String::new(),
            })
            .unwrap_err();
        assert_eq!(err, CoreError::Validation("el hito es de otro proyecto".into()));
    }

    #[test]
    fn blocked_task_cannot_progress() {
        let f = fx();
        let a = f.task("Alfa", None);
        let b = f.task("Beta", None);
        f.svc.add_dep(&b.id, &a.id).unwrap();
        let err = f.svc.set_status(&b.id, TaskStatus::InProgress).unwrap_err();
        assert_eq!(err, CoreError::Validation("bloqueada por: Alfa".into()));
        // Pasar a Ready sí se permite.
        assert_eq!(f.svc.set_status(&b.id, TaskStatus::Ready).unwrap().status, TaskStatus::Ready);
        f.svc.set_status(&a.id, TaskStatus::WontFix).unwrap();
        assert!(f.svc.set_status(&b.id, TaskStatus::Done).is_ok(), "descartada no bloquea");
    }

    #[test]
    fn done_publishes_task_completed_once_and_manages_done_at() {
        let f = fx();
        let a = f.task("a", None);
        let done = f.svc.set_status(&a.id, TaskStatus::Done).unwrap();
        assert!(done.done_at.is_some());
        let before = f.log.events().len();
        f.svc.set_status(&a.id, TaskStatus::Done).unwrap();
        assert_eq!(f.log.events().len(), before, "mismo estado: no publica");
        let completed: Vec<_> = f
            .log
            .events()
            .into_iter()
            .filter(|e| matches!(e, DomainEvent::TaskCompleted { .. }))
            .collect();
        assert_eq!(
            completed,
            vec![DomainEvent::TaskCompleted { task_id: a.id, project_id: f.pid }]
        );
        assert!(f.svc.set_status(&a.id, TaskStatus::Review).unwrap().done_at.is_none());
    }

    #[test]
    fn add_dep_validations() {
        let f = fx();
        let a = f.task("a", None);
        let b = f.task("b", None);
        assert_eq!(
            f.svc.add_dep(&a.id, &a.id).unwrap_err(),
            CoreError::Validation("una tarea no puede depender de sí misma".into())
        );
        f.svc.add_dep(&b.id, &a.id).unwrap();
        f.svc.add_dep(&b.id, &a.id).unwrap();
        assert_eq!(
            f.svc.add_dep(&a.id, &b.id).unwrap_err(),
            CoreError::Validation("esa dependencia formaría un ciclo".into())
        );
        let other = fx();
        let x = other.task("x", None);
        // x no existe en el store de f: NotFound.
        assert!(matches!(f.svc.add_dep(&a.id, &x.id).unwrap_err(), CoreError::NotFound(_)));
        let view = f.svc.project_tasks(&f.pid, Fx::today()).unwrap();
        let vb = view.tasks.iter().find(|t| t.task.id == b.id).unwrap();
        assert_eq!(vb.depends_on, vec![a.id]);
        assert_eq!(vb.blocked_by, vec![a.id]);
        f.svc.remove_dep(&b.id, &a.id).unwrap();
        let view = f.svc.project_tasks(&f.pid, Fx::today()).unwrap();
        assert!(view.tasks.iter().all(|t| t.depends_on.is_empty()));
    }

    #[test]
    fn deps_across_projects_are_rejected() {
        let f = fx();
        let a = f.task("a", None);
        let p2 = Project::create(
            NewProject {
                name: "Otro".into(),
                path: std::env::temp_dir().join("otro2"),
                default_agent: "shell".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap();
        f.svc.deps.projects.insert(&p2).unwrap();
        let x = f
            .svc
            .create_task(NewTask {
                project_id: p2.id,
                milestone_id: None,
                title: "x".into(),
                body: String::new(),
            })
            .unwrap();
        assert_eq!(
            f.svc.add_dep(&a.id, &x.id).unwrap_err(),
            CoreError::Validation("las tareas son de proyectos distintos".into())
        );
    }

    #[test]
    fn move_task_swaps_with_neighbour_and_ignores_edges() {
        let f = fx();
        let a = f.task("a", None);
        let b = f.task("b", None);
        f.svc.move_task(&a.id, Direction::Up).unwrap();
        f.svc.move_task(&b.id, Direction::Down).unwrap();
        let order = |f: &Fx| -> Vec<TaskId> {
            f.svc.project_tasks(&f.pid, Fx::today()).unwrap().tasks.iter().map(|t| t.task.id).collect()
        };
        assert_eq!(order(&f), vec![a.id, b.id]);
        f.svc.move_task(&b.id, Direction::Up).unwrap();
        assert_eq!(order(&f), vec![b.id, a.id]);
    }

    #[test]
    fn update_task_moving_milestone_goes_last() {
        let f = fx();
        let m = f.milestone("M");
        f.task("ya", Some(m.id));
        let t = f.task("suelta", None);
        let moved = f
            .svc
            .update_task(TaskPatch {
                id: t.id,
                title: "  nueva  ".into(),
                body: "b".into(),
                milestone_id: Some(m.id),
                assignee: Some(Assignee::Human),
            })
            .unwrap();
        assert_eq!(moved.title, "nueva");
        assert_eq!(moved.position, 1);
        assert_eq!(moved.assignee, Some(Assignee::Human));
        assert_eq!(moved.status, TaskStatus::Backlog);
    }

    #[test]
    fn project_tasks_progress_overdue_and_delete_milestone() {
        let f = fx();
        let m = f
            .svc
            .create_milestone(NewMilestone {
                project_id: f.pid,
                title: "M".into(),
                due: NaiveDate::from_ymd_opt(2027, 1, 14),
            })
            .unwrap();
        let a = f.task("a", Some(m.id));
        f.task("b", Some(m.id));
        f.svc.set_status(&a.id, TaskStatus::Done).unwrap();
        let view = f.svc.project_tasks(&f.pid, Fx::today()).unwrap();
        assert_eq!(view.progress, Progress { done: 1, counted: 2 });
        assert_eq!(view.milestones[0].progress, Progress { done: 1, counted: 2 });
        assert!(view.milestones[0].overdue);

        f.svc.delete_milestone(&m.id).unwrap();
        let view = f.svc.project_tasks(&f.pid, Fx::today()).unwrap();
        assert!(view.milestones.is_empty());
        assert!(view.tasks.iter().all(|t| t.task.milestone_id.is_none()));
    }

    #[test]
    fn every_mutation_publishes_tasks_changed() {
        let f = fx();
        let m = f.milestone("M"); // 1
        f.svc
            .update_milestone(MilestonePatch { id: m.id, title: "M2".into(), due: None })
            .unwrap(); // 2
        let a = f.task("a", None); // 3
        let b = f.task("b", None); // 4
        f.svc.add_dep(&b.id, &a.id).unwrap(); // 5
        f.svc.remove_dep(&b.id, &a.id).unwrap(); // 6
        f.svc.set_status(&a.id, TaskStatus::Ready).unwrap(); // 7
        f.svc.move_task(&b.id, Direction::Up).unwrap(); // 8
        f.svc.delete_task(&a.id).unwrap(); // 9
        f.svc.delete_milestone(&m.id).unwrap(); // 10
        assert_eq!(f.changed(), 10);
        assert!(f.svc.project_tasks(&ProjectId::new(), Fx::today()).is_err());
    }
}
```

  Para que el campo `deps` sea accesible desde los tests (`f.svc.deps.projects`), decláralo sin `pub`. Los tests están en el mismo módulo, así que pueden leerlo.

  Run: `cargo test -p orchestator-core task_service`. Expected: FAIL (no compila o los métodos no existen).

- [ ] **Step 2: Implementar el servicio.** Encima del bloque de tests:

```rust
use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use serde::Deserialize;

use crate::domain::{
    Assignee, Milestone, MilestoneId, MilestonePatch, MilestoneView, NewMilestone, NewTask,
    Progress, ProjectId, ProjectTasks, Task, TaskDep, TaskId, TaskPatch, TaskStatus, TaskView,
    blockers, clean_title, progress, would_cycle,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, MilestoneRepo, ProjectRepo, TaskRepo};
use crate::{CoreError, CoreResult};

pub struct TaskDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub milestones: Arc<dyn MilestoneRepo>,
    pub tasks: Arc<dyn TaskRepo>,
    pub clock: Arc<dyn Clock>,
    pub events: Arc<EventBus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
}

/// Casos de uso de hitos, tareas y dependencias. Hace cumplir la regla de bloqueo.
pub struct TaskService {
    deps: TaskDeps,
}

impl TaskService {
    pub fn new(deps: TaskDeps) -> Self {
        Self { deps }
    }

    fn ensure_project(&self, id: &ProjectId) -> CoreResult<()> {
        self.deps
            .projects
            .get(id)?
            .map(|_| ())
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {id}")))
    }

    fn milestone(&self, id: &MilestoneId) -> CoreResult<Milestone> {
        self.deps
            .milestones
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("hito {id}")))
    }

    fn task(&self, id: &TaskId) -> CoreResult<Task> {
        self.deps
            .tasks
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("tarea {id}")))
    }

    fn check_milestone(&self, project_id: &ProjectId, m: Option<MilestoneId>) -> CoreResult<()> {
        if let Some(mid) = m
            && self.milestone(&mid)?.project_id != *project_id
        {
            return Err(CoreError::Validation("el hito es de otro proyecto".into()));
        }
        Ok(())
    }

    fn next_position(&self, project_id: &ProjectId, m: Option<MilestoneId>) -> CoreResult<i64> {
        Ok(self
            .deps
            .tasks
            .max_position(project_id, m.as_ref())?
            .map_or(0, |p| p + 1))
    }

    fn changed(&self, project_id: ProjectId) {
        self.deps
            .events
            .publish(&DomainEvent::TasksChanged { project_id });
    }

    pub fn create_milestone(&self, input: NewMilestone) -> CoreResult<Milestone> {
        self.ensure_project(&input.project_id)?;
        let m = Milestone::create(input, self.deps.clock.now())?;
        self.deps.milestones.insert(&m)?;
        self.changed(m.project_id);
        Ok(m)
    }

    pub fn update_milestone(&self, patch: MilestonePatch) -> CoreResult<Milestone> {
        let mut m = self.milestone(&patch.id)?;
        m.title = clean_title(&patch.title)?;
        m.due = patch.due;
        self.deps.milestones.update(&m)?;
        self.changed(m.project_id);
        Ok(m)
    }

    pub fn delete_milestone(&self, id: &MilestoneId) -> CoreResult<()> {
        let m = self.milestone(id)?;
        self.deps.milestones.delete(id)?;
        self.changed(m.project_id);
        Ok(())
    }

    pub fn create_task(&self, input: NewTask) -> CoreResult<Task> {
        self.ensure_project(&input.project_id)?;
        self.check_milestone(&input.project_id, input.milestone_id)?;
        let pos = self.next_position(&input.project_id, input.milestone_id)?;
        let t = Task::create(input, pos, self.deps.clock.now())?;
        self.deps.tasks.insert(&t)?;
        self.changed(t.project_id);
        Ok(t)
    }

    /// Cambia todo menos el estado. Si cambia de hito, va al final del nuevo.
    pub fn update_task(&self, patch: TaskPatch) -> CoreResult<Task> {
        let mut t = self.task(&patch.id)?;
        self.check_milestone(&t.project_id, patch.milestone_id)?;
        t.title = clean_title(&patch.title)?;
        t.body = patch.body;
        t.assignee = patch.assignee;
        if patch.milestone_id != t.milestone_id {
            t.position = self.next_position(&t.project_id, patch.milestone_id)?;
            t.milestone_id = patch.milestone_id;
        }
        self.deps.tasks.update(&t)?;
        self.changed(t.project_id);
        Ok(t)
    }

    /// Intercambia la posición con la vecina del mismo hito; en el extremo no hace nada.
    pub fn move_task(&self, id: &TaskId, dir: Direction) -> CoreResult<()> {
        let t = self.task(id)?;
        let siblings: Vec<Task> = self
            .deps
            .tasks
            .list_by_project(&t.project_id)?
            .into_iter()
            .filter(|x| x.milestone_id == t.milestone_id)
            .collect();
        let Some(idx) = siblings.iter().position(|x| x.id == t.id) else {
            return Ok(());
        };
        let neighbour = match dir {
            Direction::Up => idx.checked_sub(1),
            Direction::Down => Some(idx + 1).filter(|i| *i < siblings.len()),
        };
        if let Some(n) = neighbour {
            self.deps.tasks.swap_positions(&t.id, &siblings[n].id)?;
            self.changed(t.project_id);
        }
        Ok(())
    }

    pub fn set_status(&self, id: &TaskId, status: TaskStatus) -> CoreResult<Task> {
        let mut t = self.task(id)?;
        if t.status == status {
            return Ok(t);
        }
        if status.requires_unblocked() {
            let tasks = self.deps.tasks.list_by_project(&t.project_id)?;
            let deps = self.deps.tasks.deps_by_project(&t.project_id)?;
            let open = blockers(t.id, &deps, &tasks);
            if !open.is_empty() {
                let titles: Vec<&str> = tasks
                    .iter()
                    .filter(|x| open.contains(&x.id))
                    .map(|x| x.title.as_str())
                    .collect();
                return Err(CoreError::Validation(format!(
                    "bloqueada por: {}",
                    titles.join(", ")
                )));
            }
        }
        let was_done = t.status == TaskStatus::Done;
        t.set_status(status, self.deps.clock.now());
        self.deps.tasks.update(&t)?;
        if status == TaskStatus::Done && !was_done {
            self.deps.events.publish(&DomainEvent::TaskCompleted {
                task_id: t.id,
                project_id: t.project_id,
            });
        }
        self.changed(t.project_id);
        Ok(t)
    }

    pub fn delete_task(&self, id: &TaskId) -> CoreResult<()> {
        let t = self.task(id)?;
        self.deps.tasks.delete(id)?;
        self.changed(t.project_id);
        Ok(())
    }

    /// `task_id` pasa a estar bloqueada por `blocked_by`.
    pub fn add_dep(&self, task_id: &TaskId, blocked_by: &TaskId) -> CoreResult<()> {
        if task_id == blocked_by {
            return Err(CoreError::Validation(
                "una tarea no puede depender de sí misma".into(),
            ));
        }
        let a = self.task(task_id)?;
        let b = self.task(blocked_by)?;
        if a.project_id != b.project_id {
            return Err(CoreError::Validation(
                "las tareas son de proyectos distintos".into(),
            ));
        }
        let deps = self.deps.tasks.deps_by_project(&a.project_id)?;
        if would_cycle(&deps, a.id, b.id) {
            return Err(CoreError::Validation(
                "esa dependencia formaría un ciclo".into(),
            ));
        }
        self.deps.tasks.add_dep(&TaskDep {
            task_id: a.id,
            blocked_by: b.id,
        })?;
        self.changed(a.project_id);
        Ok(())
    }

    pub fn remove_dep(&self, task_id: &TaskId, blocked_by: &TaskId) -> CoreResult<()> {
        let a = self.task(task_id)?;
        self.deps.tasks.remove_dep(&TaskDep {
            task_id: a.id,
            blocked_by: *blocked_by,
        })?;
        self.changed(a.project_id);
        Ok(())
    }

    /// Todo lo que muestra la pestaña Tareas, ya calculado. `today` = fecha local.
    pub fn project_tasks(&self, project_id: &ProjectId, today: NaiveDate) -> CoreResult<ProjectTasks> {
        self.ensure_project(project_id)?;
        let milestones = self.deps.milestones.list_by_project(project_id)?;
        let tasks = self.deps.tasks.list_by_project(project_id)?;
        let deps = self.deps.tasks.deps_by_project(project_id)?;

        let mut depends: HashMap<TaskId, Vec<TaskId>> = HashMap::new();
        for d in &deps {
            depends.entry(d.task_id).or_default().push(d.blocked_by);
        }
        let milestone_views = milestones
            .into_iter()
            .map(|m| MilestoneView {
                progress: progress(tasks.iter().filter(|t| t.milestone_id == Some(m.id))),
                overdue: m.overdue(today, &tasks),
                milestone: m,
            })
            .collect();
        let task_views = tasks
            .iter()
            .map(|t| TaskView {
                depends_on: depends.get(&t.id).cloned().unwrap_or_default(),
                blocked_by: blockers(t.id, &deps, &tasks),
                task: t.clone(),
            })
            .collect();
        Ok(ProjectTasks {
            milestones: milestone_views,
            tasks: task_views,
            progress: progress(&tasks),
        })
    }
}
```

  Quita de los `use` lo que clippy marque como no usado (por ejemplo `Assignee` y `Progress`, que solo usan los tests: muévelos al `use` del módulo de tests).

- [ ] **Step 3: Ejecutar los tests.** Run: `cargo test -p orchestator-core task_service` → PASS.

- [ ] **Step 4: Verificar y hacer commit.**
  Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`
  Commit: `feat(core): TaskService con regla de bloqueo, dependencias sin ciclos y eventos`

---

### Task 5: Avance en el dashboard (backend)

**Files:**
- Modify: `crates/core/src/domain/dashboard.rs` (`ProjectSummary`), `crates/core/src/services/dashboard_service.rs` y `app/src-tauri/src/state.rs` (constructor)

**Interfaces:**
- Consumes: `TaskRepo::progress_by_project` y `Progress`.
- Produces: `ProjectSummary.progress: Progress`, que en JSON es `progress: { done, counted }`. El constructor pasa a ser `DashboardService::new(projects, activity, tasks: Arc<dyn TaskRepo>)`.

- [ ] **Step 1: Escribir el test en rojo.** En el módulo de tests de `dashboard_service.rs`:
  - Añade `tasks: Arc<InMemoryTaskStore>` a `Fx` y construye el servicio con `DashboardService::new(projects.clone(), activity.clone(), tasks.clone())`.
  - Añade el test:

```rust
    #[test]
    fn summary_includes_task_progress() {
        let f = fx();
        let p = f.project("Con tareas", false);
        let q = f.project("Sin tareas", false);
        let now_utc = now().with_timezone(&Utc);
        for (i, st) in [TaskStatus::Done, TaskStatus::Ready, TaskStatus::WontFix].into_iter().enumerate() {
            let mut t = Task::create(
                NewTask { project_id: p, milestone_id: None, title: format!("t{i}"), body: String::new() },
                i as i64,
                now_utc,
            )
            .unwrap();
            t.status = st;
            TaskRepo::insert(f.tasks.as_ref(), &t).unwrap();
        }
        let dash = f.svc.build(&now(), 7).unwrap();
        let by = |id| dash.projects.iter().find(|s| s.project_id == id).unwrap().progress;
        assert_eq!(by(p), Progress { done: 1, counted: 2 });
        assert_eq!(by(q), Progress::default());
    }
```

  Importa en los tests `crate::domain::{NewTask, Progress, Task, TaskStatus}`, `crate::ports::TaskRepo` y `crate::testing::InMemoryTaskStore`.
  Run: `cargo test -p orchestator-core dashboard_service` → FAIL.

- [ ] **Step 2: Implementar.**
  - En `domain/dashboard.rs`, añade al final de `ProjectSummary` el campo `pub progress: Progress,` (importa `use crate::domain::Progress;`).
  - En `dashboard_service.rs`, añade el campo `tasks: Arc<dyn TaskRepo>` y el parámetro correspondiente en `new`.
  - En `build`, antes del bucle de proyectos:

```rust
        let progress: HashMap<ProjectId, Progress> =
            self.tasks.progress_by_project()?.into_iter().collect();
```

  y en `ProjectSummary { … }`: `progress: progress.get(&p.id).copied().unwrap_or_default(),`.

  En `app/src-tauri/src/state.rs`, importa `SqliteTaskRepo` y crea `let task_repo = Arc::new(SqliteTaskRepo::new(db.clone()));`. Esa línea tiene que ir antes de `let session_repo = Arc::new(SqliteSessionRepo::new(db));`, porque esa línea mueve `db`. Después, pasa `task_repo.clone()` como tercer argumento de `DashboardService::new`.

- [ ] **Step 3: Ejecutar los tests.** Run: `cargo test --workspace` → PASS.

- [ ] **Step 4: Verificar y hacer commit.**
  Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`
  Commit: `feat(dashboard): avance de tareas por proyecto en el resumen`

---

### Task 6: Integración en la app (Tauri)

**Files:**
- Modify: `app/src-tauri/src/state.rs`, `app/src-tauri/src/commands.rs`, `app/src-tauri/src/lib.rs` y `app/src-tauri/src/usage_events.rs`

**Interfaces:**
- Consumes: `TaskService`, `TaskDeps`, `Direction` y los repos SQLite.
- Produces:
  - comandos Tauri (los argumentos en JS van en camelCase): `project_tasks(projectId)`, `milestone_create(input)`, `milestone_update(patch)`, `milestone_delete(id)`, `task_create(input)`, `task_update(patch)`, `task_move(id, direction)`, `task_set_status(id, status)`, `task_delete(id)`, `task_dep_add(taskId, blockedBy)` y `task_dep_remove(taskId, blockedBy)`;
  - el evento `tasks://changed` con payload `{ projectId }`.

- [ ] **Step 1: Escribir el test de reenvío en rojo.** En el `mod tests` de `usage_events.rs`:

```rust
    #[test]
    fn tasks_changed_is_forwarded_on_its_own_channel() {
        let pid = ProjectId::new();
        let ev = DomainEvent::TasksChanged { project_id: pid };
        assert!(usage_event(&ev).is_none());
        let payload = tasks_event(&ev).unwrap();
        assert_eq!(payload.project_id, pid);
        let json = serde_json::to_value(&payload).unwrap();
        assert!(json.get("projectId").is_some());
        let done = DomainEvent::TaskCompleted { task_id: orchestator_core::domain::TaskId::new(), project_id: pid };
        assert!(tasks_event(&done).is_none());
    }
```

  Run: `cargo test -p orchestator-app usage_events` → FAIL. Comprueba el nombre del paquete con `grep name app/src-tauri/Cargo.toml`; según el plan 5 es `orchestator-app`.

- [ ] **Step 2: Implementar el evento.** En `usage_events.rs`:

```rust
pub const TASKS_EVENT: &str = "tasks://changed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TasksEvent {
    pub project_id: ProjectId,
}

pub fn tasks_event(event: &DomainEvent) -> Option<TasksEvent> {
    match event {
        DomainEvent::TasksChanged { project_id } => Some(TasksEvent {
            project_id: *project_id,
        }),
        _ => None,
    }
}
```

  En `forward`, dentro del mismo `subscribe`, después del bloque de `usage_event`:

```rust
        if let Some(payload) = tasks_event(event)
            && let Err(e) = app.emit(TASKS_EVENT, payload)
        {
            eprintln!("no se pudo emitir {TASKS_EVENT}: {e}");
        }
```

  Actualiza el doc-comment de `forward` para que mencione `TasksChanged` → `tasks://changed`. Si `app` se mueve dentro del primer `if`, no pasa nada: `emit` toma `&self`.

- [ ] **Step 3: Componer el servicio.** En `state.rs`:
  - importa `TaskDeps` y `TaskService` desde `orchestator_core::services`, y `SqliteMilestoneRepo` desde `orchestator_sqlite`;
  - crea `let milestone_repo = Arc::new(SqliteMilestoneRepo::new(db.clone()));` junto a `task_repo` (antes de que `db` se mueva a `SqliteSessionRepo`);
  - añade el campo `pub tasks: TaskService,` a `AppState`;
  - en `Ok(Self { … })`, añade esto antes de `projects: ProjectService::new(project_repo, clock)`, porque esa línea mueve `project_repo` y `clock`:

```rust
            tasks: TaskService::new(TaskDeps {
                projects: project_repo.clone(),
                milestones: milestone_repo,
                tasks: task_repo,
                clock: clock.clone(),
                events: events.clone(),
            }),
```

  El orden de los campos en el literal `Self { … }` importa para los movimientos: coloca `tasks:` antes de `dashboard:` y de `projects:`. Si `task_repo` ya se movió a `DashboardService`, usa allí `task_repo.clone()`.
  En el test `init_creates_db_pricing_and_registers_agents`, añade:

```rust
        let tasks = state.tasks.project_tasks(&p.id, chrono::Local::now().date_naive()).unwrap();
        assert!(tasks.tasks.is_empty() && tasks.milestones.is_empty());
        assert_eq!(dash.projects[0].progress.counted, 0);
```

- [ ] **Step 4: Añadir los comandos.** Al final de `commands.rs` (amplía el `use orchestator_core::domain::{…}` con `Milestone, MilestoneId, MilestonePatch, NewMilestone, NewTask, ProjectTasks, Task, TaskId, TaskPatch, TaskStatus`, y añade `use orchestator_core::services::Direction;`):

```rust
#[tauri::command]
pub fn project_tasks(state: State<'_, AppState>, project_id: ProjectId) -> Result<ProjectTasks, String> {
    state
        .tasks
        .project_tasks(&project_id, Local::now().date_naive())
        .map_err(err)
}

#[tauri::command]
pub fn milestone_create(state: State<'_, AppState>, input: NewMilestone) -> Result<Milestone, String> {
    state.tasks.create_milestone(input).map_err(err)
}

#[tauri::command]
pub fn milestone_update(state: State<'_, AppState>, patch: MilestonePatch) -> Result<Milestone, String> {
    state.tasks.update_milestone(patch).map_err(err)
}

#[tauri::command]
pub fn milestone_delete(state: State<'_, AppState>, id: MilestoneId) -> Result<(), String> {
    state.tasks.delete_milestone(&id).map_err(err)
}

#[tauri::command]
pub fn task_create(state: State<'_, AppState>, input: NewTask) -> Result<Task, String> {
    state.tasks.create_task(input).map_err(err)
}

#[tauri::command]
pub fn task_update(state: State<'_, AppState>, patch: TaskPatch) -> Result<Task, String> {
    state.tasks.update_task(patch).map_err(err)
}

#[tauri::command]
pub fn task_move(state: State<'_, AppState>, id: TaskId, direction: Direction) -> Result<(), String> {
    state.tasks.move_task(&id, direction).map_err(err)
}

#[tauri::command]
pub fn task_set_status(state: State<'_, AppState>, id: TaskId, status: TaskStatus) -> Result<Task, String> {
    state.tasks.set_status(&id, status).map_err(err)
}

#[tauri::command]
pub fn task_delete(state: State<'_, AppState>, id: TaskId) -> Result<(), String> {
    state.tasks.delete_task(&id).map_err(err)
}

#[tauri::command]
pub fn task_dep_add(state: State<'_, AppState>, task_id: TaskId, blocked_by: TaskId) -> Result<(), String> {
    state.tasks.add_dep(&task_id, &blocked_by).map_err(err)
}

#[tauri::command]
pub fn task_dep_remove(state: State<'_, AppState>, task_id: TaskId, blocked_by: TaskId) -> Result<(), String> {
    state.tasks.remove_dep(&task_id, &blocked_by).map_err(err)
}
```

  En `lib.rs`, registra los 11 comandos en `generate_handler!`, después de `commands::git_stats,`.

- [ ] **Step 5: Ejecutar los tests.** Run: `cargo test --workspace` → PASS. Run: `cargo build -p orchestator-app` → compila.

- [ ] **Step 6: Verificar y hacer commit.**
  Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`
  Commit: `feat(app): comandos de tareas e hitos y evento tasks://changed`

---

### Task 7: Frontend — tipos, API y lógica pura

**Files:**
- Modify: `app/src/types.ts` y `app/src/api.ts`
- Create: `app/src/tasks.ts` y `app/src/tasks.test.ts`

**Interfaces:**
- Consumes: los comandos de la Task 6.
- Produces:
  - tipos: `TaskStatus`, `Assignee`, `Progress`, `Milestone`, `MilestoneView`, `Task`, `TaskView`, `ProjectTasks`, `NewTask`, `TaskPatch`, `NewMilestone`, `MilestonePatch` y `TasksEvent`; además, `ProjectSummary.progress`;
  - en `api`: `projectTasks`, `createMilestone`, `updateMilestone`, `deleteMilestone`, `createTask`, `updateTask`, `moveTask`, `setTaskStatus`, `deleteTask`, `addDep` y `removeDep`;
  - `onTasksChanged(handler)`;
  - en `tasks.ts`: `STATUSES`, `STATUS_LABEL`, `isClosed`, `formatProgress`, `progressRatio`, `wouldCycle`, `groupByMilestone` y `TaskGroup`.

- [ ] **Step 1: Añadir los tipos.** Al final de `app/src/types.ts`:

```ts
export type TaskStatus = "backlog" | "needs_info" | "ready" | "in_progress" | "review" | "done" | "wontfix";
export type Assignee = "agent" | "human";
export interface Progress {
  done: number;
  counted: number;
}
export interface Milestone {
  id: string;
  projectId: string;
  title: string;
  due: string | null; // "YYYY-MM-DD"
  createdAt: string;
}
export interface MilestoneView extends Milestone {
  progress: Progress;
  overdue: boolean;
}
export interface Task {
  id: string;
  projectId: string;
  milestoneId: string | null;
  title: string;
  body: string;
  status: TaskStatus;
  assignee: Assignee | null;
  position: number;
  createdAt: string;
  doneAt: string | null;
}
export interface TaskView extends Task {
  dependsOn: string[];
  blockedBy: string[];
}
export interface ProjectTasks {
  milestones: MilestoneView[];
  tasks: TaskView[];
  progress: Progress;
}
export interface NewTask {
  projectId: string;
  milestoneId: string | null;
  title: string;
  body: string;
}
export interface TaskPatch {
  id: string;
  title: string;
  body: string;
  milestoneId: string | null;
  assignee: Assignee | null;
}
export interface NewMilestone {
  projectId: string;
  title: string;
  due: string | null;
}
export interface MilestonePatch {
  id: string;
  title: string;
  due: string | null;
}
export interface TasksEvent {
  projectId: string;
}
```

  Y en `ProjectSummary`, añade `progress: Progress;`.

- [ ] **Step 2: Añadir la API.** En `app/src/api.ts`:
  - amplía el `import type` con `Assignee`, `Milestone`, `MilestonePatch`, `NewMilestone`, `NewTask`, `ProjectTasks`, `Task`, `TaskPatch`, `TaskStatus` y `TasksEvent` (`Assignee` no hace falta si no se usa: quítalo si `tsc` se queja);
  - añade `export const TASKS_EVENT = "tasks://changed";`;
  - dentro de `api`:

```ts
  projectTasks: (projectId: string) => invoke<ProjectTasks>("project_tasks", { projectId }),
  createMilestone: (input: NewMilestone) => invoke<Milestone>("milestone_create", { input }),
  updateMilestone: (patch: MilestonePatch) => invoke<Milestone>("milestone_update", { patch }),
  deleteMilestone: (id: string) => invoke<void>("milestone_delete", { id }),
  createTask: (input: NewTask) => invoke<Task>("task_create", { input }),
  updateTask: (patch: TaskPatch) => invoke<Task>("task_update", { patch }),
  moveTask: (id: string, direction: "up" | "down") => invoke<void>("task_move", { id, direction }),
  setTaskStatus: (id: string, status: TaskStatus) => invoke<Task>("task_set_status", { id, status }),
  deleteTask: (id: string) => invoke<void>("task_delete", { id }),
  addDep: (taskId: string, blockedBy: string) => invoke<void>("task_dep_add", { taskId, blockedBy }),
  removeDep: (taskId: string, blockedBy: string) => invoke<void>("task_dep_remove", { taskId, blockedBy }),
```

  y al final:

```ts
export function onTasksChanged(handler: (e: TasksEvent) => void): Promise<UnlistenFn> {
  return listen<TasksEvent>(TASKS_EVENT, (event) => handler(event.payload));
}
```

- [ ] **Step 3: Escribir los tests en rojo.** Crea `app/src/tasks.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import { formatProgress, groupByMilestone, progressRatio, wouldCycle } from "./tasks";
import type { MilestoneView, ProjectTasks, TaskStatus, TaskView } from "./types";

function task(id: string, status: TaskStatus = "backlog", milestoneId: string | null = null, dependsOn: string[] = []): TaskView {
  return {
    id, projectId: "p", milestoneId, title: id, body: "", status, assignee: null,
    position: 0, createdAt: "", doneAt: null, dependsOn, blockedBy: [],
  };
}
function milestone(id: string): MilestoneView {
  return { id, projectId: "p", title: id, due: null, createdAt: "", progress: { done: 0, counted: 0 }, overdue: false };
}

describe("formatProgress", () => {
  it("muestra guion sin tareas contadas", () => {
    expect(formatProgress({ done: 0, counted: 0 })).toBe("—");
    expect(progressRatio({ done: 0, counted: 0 })).toBe(0);
  });
  it("redondea hacia abajo", () => {
    expect(formatProgress({ done: 1, counted: 3 })).toBe("1/3 · 33 %");
    expect(formatProgress({ done: 12, counted: 20 })).toBe("12/20 · 60 %");
    expect(progressRatio({ done: 1, counted: 4 })).toBe(0.25);
  });
});

describe("wouldCycle", () => {
  const tasks = [task("a"), task("b", "backlog", null, ["a"]), task("c", "backlog", null, ["b"])];
  it("detecta la misma tarea y ciclos transitivos", () => {
    expect(wouldCycle(tasks, "a", "a")).toBe(true);
    expect(wouldCycle(tasks, "a", "c")).toBe(true);
    expect(wouldCycle(tasks, "a", "b")).toBe(true);
  });
  it("permite dependencias que no cierran un ciclo", () => {
    expect(wouldCycle(tasks, "c", "a")).toBe(false);
  });
});

describe("groupByMilestone", () => {
  const data: ProjectTasks = {
    milestones: [milestone("m1"), milestone("m2")],
    tasks: [task("x", "done", "m1"), task("y", "ready", "m1"), task("z", "wontfix", null), task("w", "backlog", null)],
    progress: { done: 1, counted: 3 },
  };
  it("respeta el orden de hitos y deja Sin hito al final", () => {
    const groups = groupByMilestone(data, false);
    expect(groups.map((g) => g.milestone?.id ?? null)).toEqual(["m1", "m2", null]);
    expect(groups[0].tasks.map((t) => t.id)).toEqual(["x", "y"]);
    expect(groups[1].tasks).toEqual([]);
    expect(groups[2].tasks.map((t) => t.id)).toEqual(["z", "w"]);
  });
  it("oculta las terminadas si se pide", () => {
    const groups = groupByMilestone(data, true);
    expect(groups[0].tasks.map((t) => t.id)).toEqual(["y"]);
    expect(groups[2].tasks.map((t) => t.id)).toEqual(["w"]);
  });
});
```

  Run: `pnpm -C app test` → FAIL (`./tasks` no existe).

- [ ] **Step 4: Implementar la lógica pura.** Crea `app/src/tasks.ts`:

```ts
import type { MilestoneView, Progress, ProjectTasks, TaskStatus, TaskView } from "./types";

export const STATUSES: TaskStatus[] = ["backlog", "needs_info", "ready", "in_progress", "review", "done", "wontfix"];

export const STATUS_LABEL: Record<TaskStatus, string> = {
  backlog: "Backlog",
  needs_info: "Falta info",
  ready: "Lista",
  in_progress: "En curso",
  review: "En revisión",
  done: "Hecha",
  wontfix: "Descartada",
};

export function isClosed(status: TaskStatus): boolean {
  return status === "done" || status === "wontfix";
}

/** "12/20 · 60 %", o "—" si no hay tareas contadas (total − descartadas). */
export function formatProgress(p: Progress): string {
  if (p.counted === 0) return "—";
  return `${p.done}/${p.counted} · ${Math.floor((p.done * 100) / p.counted)} %`;
}

export function progressRatio(p: Progress): number {
  return p.counted === 0 ? 0 : p.done / p.counted;
}

/** ¿"taskId depende de candidate" cerraría un ciclo? (Misma regla que el backend.) */
export function wouldCycle(tasks: TaskView[], taskId: string, candidate: string): boolean {
  const deps = new Map(tasks.map((t) => [t.id, t.dependsOn]));
  const stack = [candidate];
  const seen = new Set<string>();
  while (stack.length > 0) {
    const cur = stack.pop()!;
    if (cur === taskId) return true;
    if (seen.has(cur)) continue;
    seen.add(cur);
    stack.push(...(deps.get(cur) ?? []));
  }
  return false;
}

export interface TaskGroup {
  milestone: MilestoneView | null;
  tasks: TaskView[];
}

/** Un grupo por hito (en el orden del backend) y "Sin hito" al final, siempre presente. */
export function groupByMilestone(data: ProjectTasks, hideClosed: boolean): TaskGroup[] {
  const visible = data.tasks.filter((t) => !hideClosed || !isClosed(t.status));
  const groups: TaskGroup[] = data.milestones.map((m) => ({
    milestone: m,
    tasks: visible.filter((t) => t.milestoneId === m.id),
  }));
  groups.push({ milestone: null, tasks: visible.filter((t) => t.milestoneId === null) });
  return groups;
}
```

- [ ] **Step 5: Ejecutar los tests.** Run: `pnpm -C app test && pnpm -C app build` → PASS.

- [ ] **Step 6: Hacer commit.** Commit: `feat(ui): tipos, API y lógica pura de tareas`

---

### Task 8: Frontend — pestaña Tareas

**Files:**
- Create: en `app/src/components/tasks/`: `useRun.ts`, `ProgressBar.tsx`, `MilestoneForm.tsx`, `TaskEditor.tsx`, `TaskRow.tsx`, `MilestoneGroup.tsx` y `TasksPanel.tsx`
- Modify: `app/src/components/ProjectView.tsx`, `app/src/App.tsx` y `app/src/styles.css`

**Interfaces:**
- Consumes: `api.*`, `onTasksChanged` y `tasks.ts` (Task 7), además de `loadPref` y `savePref` (`prefs.ts`).
- Produces: `<TasksPanel projectId={string} />`.

- [ ] **Step 1: Crear `useRun.ts`.** Ejecuta una acción, muestra el error en línea y refresca los datos aunque la acción falle, para que un `select` rechazado vuelva a su valor.

```ts
import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";

export function useRun(projectId: string) {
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
      qc.invalidateQueries({ queryKey: ["tasks", projectId] });
      qc.invalidateQueries({ queryKey: ["dashboard"] });
    }
  };
  return { run, error };
}
```

- [ ] **Step 2: Crear `ProgressBar.tsx`.**

```tsx
import { formatProgress, progressRatio } from "../../tasks";
import type { Progress } from "../../types";

export function ProgressBar({ progress }: { progress: Progress }) {
  return (
    <span className="progress" title={formatProgress(progress)}>
      <span className="progress-track">
        <span className="progress-fill" style={{ width: `${progressRatio(progress) * 100}%` }} />
      </span>
      <span className="progress-label">{formatProgress(progress)}</span>
    </span>
  );
}
```

- [ ] **Step 3: Crear `MilestoneForm.tsx`.**

```tsx
import { useState } from "react";

interface Props {
  initialTitle?: string;
  initialDue?: string | null;
  onSubmit: (title: string, due: string | null) => Promise<boolean>;
  onCancel: () => void;
}

export function MilestoneForm({ initialTitle = "", initialDue = null, onSubmit, onCancel }: Props) {
  const [title, setTitle] = useState(initialTitle);
  const [due, setDue] = useState(initialDue ?? "");
  return (
    <form
      className="row milestone-form"
      onSubmit={async (e) => {
        e.preventDefault();
        if (await onSubmit(title, due === "" ? null : due)) onCancel();
      }}
    >
      <input autoFocus placeholder="Título del hito" value={title} onChange={(e) => setTitle(e.target.value)} />
      <input type="date" value={due} onChange={(e) => setDue(e.target.value)} aria-label="Fecha límite" />
      <button className="primary" type="submit">Guardar</button>
      <button type="button" onClick={onCancel}>Cancelar</button>
    </form>
  );
}
```

  `onCancel` también cierra el formulario cuando se guarda bien. Lo llama el propio formulario.

- [ ] **Step 4: Crear `TaskEditor.tsx`.**

```tsx
import { useState } from "react";
import { api } from "../../api";
import { wouldCycle } from "../../tasks";
import type { Assignee, MilestoneView, TaskView } from "../../types";

interface Props {
  task: TaskView;
  tasks: TaskView[];
  milestones: MilestoneView[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  onClose: () => void;
}

export function TaskEditor({ task, tasks, milestones, run, onClose }: Props) {
  const [title, setTitle] = useState(task.title);
  const [body, setBody] = useState(task.body);
  const [milestoneId, setMilestoneId] = useState(task.milestoneId ?? "");
  const [assignee, setAssignee] = useState<Assignee | "">(task.assignee ?? "");
  const byId = new Map(tasks.map((t) => [t.id, t]));
  const candidates = tasks.filter((t) => t.id !== task.id && !task.dependsOn.includes(t.id));

  const save = async () => {
    const ok = await run(() =>
      api.updateTask({
        id: task.id,
        title,
        body,
        milestoneId: milestoneId === "" ? null : milestoneId,
        assignee: assignee === "" ? null : assignee,
      }),
    );
    if (ok) onClose();
  };

  return (
    <div className="task-editor">
      <input value={title} onChange={(e) => setTitle(e.target.value)} aria-label="Título" />
      <textarea rows={5} value={body} onChange={(e) => setBody(e.target.value)} placeholder="Descripción y criterios de aceptación" />
      <div className="row">
        <label>
          Hito{" "}
          <select value={milestoneId} onChange={(e) => setMilestoneId(e.target.value)}>
            <option value="">Sin hito</option>
            {milestones.map((m) => <option key={m.id} value={m.id}>{m.title}</option>)}
          </select>
        </label>
        <label>
          Asignado{" "}
          <select value={assignee} onChange={(e) => setAssignee(e.target.value as Assignee | "")}>
            <option value="">Nadie</option>
            <option value="agent">🤖 Agente</option>
            <option value="human">👤 Humano</option>
          </select>
        </label>
      </div>
      <div className="deps">
        <strong>Depende de</strong>
        {task.dependsOn.length === 0 && <span className="muted"> ninguna</span>}
        <ul>
          {task.dependsOn.map((id) => (
            <li key={id}>
              {task.blockedBy.includes(id) ? "🔒 " : "✓ "}
              {byId.get(id)?.title ?? id}{" "}
              <button aria-label="Quitar dependencia" onClick={() => run(() => api.removeDep(task.id, id))}>✕</button>
            </li>
          ))}
        </ul>
        {candidates.length > 0 && (
          <select
            value=""
            onChange={(e) => {
              const id = e.target.value;
              if (id) run(() => api.addDep(task.id, id));
            }}
          >
            <option value="">Añadir dependencia…</option>
            {candidates.map((t) => {
              const cycle = wouldCycle(tasks, task.id, t.id);
              return (
                <option key={t.id} value={t.id} disabled={cycle}>
                  {t.title}{cycle ? " (ciclo)" : ""}
                </option>
              );
            })}
          </select>
        )}
      </div>
      <div className="row">
        <button className="primary" onClick={save}>Guardar</button>
        <button onClick={onClose}>Cancelar</button>
        <button
          className="danger"
          onClick={async () => {
            if (confirm(`¿Borrar la tarea "${task.title}"?`) && (await run(() => api.deleteTask(task.id)))) onClose();
          }}
        >
          Borrar tarea
        </button>
      </div>
    </div>
  );
}
```

- [ ] **Step 5: Crear `TaskRow.tsx`.**

```tsx
import { useState } from "react";
import { api } from "../../api";
import { STATUSES, STATUS_LABEL, isClosed } from "../../tasks";
import type { MilestoneView, TaskStatus, TaskView } from "../../types";
import { TaskEditor } from "./TaskEditor";

interface Props {
  task: TaskView;
  tasks: TaskView[];
  milestones: MilestoneView[];
  first: boolean;
  last: boolean;
  run: (action: () => Promise<unknown>) => Promise<boolean>;
}

export function TaskRow({ task, tasks, milestones, first, last, run }: Props) {
  const [editing, setEditing] = useState(false);
  const titles = task.blockedBy.map((id) => tasks.find((t) => t.id === id)?.title ?? id);
  return (
    <li className={`task-row${isClosed(task.status) ? " closed" : ""}`}>
      <div className="row">
        <button className="link task-title" onClick={() => setEditing((v) => !v)}>{task.title}</button>
        {task.blockedBy.length > 0 && <span title={`Bloqueada por: ${titles.join(", ")}`}>🔒</span>}
        {task.assignee && <span className="chip" title={task.assignee === "agent" ? "Agente" : "Humano"}>{task.assignee === "agent" ? "🤖" : "👤"}</span>}
        <span className="spacer" />
        <select
          value={task.status}
          aria-label="Estado"
          onChange={(e) => run(() => api.setTaskStatus(task.id, e.target.value as TaskStatus))}
        >
          {STATUSES.map((s) => <option key={s} value={s}>{STATUS_LABEL[s]}</option>)}
        </select>
        <button aria-label="Subir" disabled={first} onClick={() => run(() => api.moveTask(task.id, "up"))}>↑</button>
        <button aria-label="Bajar" disabled={last} onClick={() => run(() => api.moveTask(task.id, "down"))}>↓</button>
      </div>
      {editing && <TaskEditor task={task} tasks={tasks} milestones={milestones} run={run} onClose={() => setEditing(false)} />}
    </li>
  );
}
```

  El `select` es controlado por `task.status`. Si el backend rechaza el cambio, `useRun` invalida la consulta y el valor vuelve al de verdad.

- [ ] **Step 6: Crear `MilestoneGroup.tsx`.**

```tsx
import { useState } from "react";
import { api } from "../../api";
import type { TaskGroup } from "../../tasks";
import type { MilestoneView, TaskView } from "../../types";
import { MilestoneForm } from "./MilestoneForm";
import { ProgressBar } from "./ProgressBar";
import { TaskRow } from "./TaskRow";

interface Props {
  projectId: string;
  group: TaskGroup;
  allTasks: TaskView[];
  milestones: MilestoneView[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
}

export function MilestoneGroup({ projectId, group, allTasks, milestones, run }: Props) {
  const m = group.milestone;
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const total = allTasks.filter((t) => t.milestoneId === (m?.id ?? null)).length;

  return (
    <section className="milestone">
      {editing && m ? (
        <MilestoneForm
          initialTitle={m.title}
          initialDue={m.due}
          onSubmit={(title, due) => run(() => api.updateMilestone({ id: m.id, title, due }))}
          onCancel={() => setEditing(false)}
        />
      ) : (
        <header className="row milestone-header">
          <h4>{m ? m.title : "Sin hito"}</h4>
          {m?.due && <span className="muted">vence {m.due}</span>}
          {m?.overdue && <span className="overdue">vencido</span>}
          {m && <ProgressBar progress={m.progress} />}
          <span className="spacer" />
          {m && <button onClick={() => setEditing(true)}>Editar</button>}
          {m && (
            <button
              onClick={() => {
                if (confirm(`¿Borrar el hito "${m.title}"? Sus ${total} tareas pasarán a Sin hito.`)) {
                  run(() => api.deleteMilestone(m.id));
                }
              }}
            >
              Borrar
            </button>
          )}
        </header>
      )}
      <ul className="task-list">
        {group.tasks.map((t, i) => (
          <TaskRow key={t.id} task={t} tasks={allTasks} milestones={milestones} first={i === 0} last={i === group.tasks.length - 1} run={run} />
        ))}
      </ul>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (draft.trim() === "") return;
          const ok = await run(() => api.createTask({ projectId, milestoneId: m?.id ?? null, title: draft, body: "" }));
          if (ok) setDraft("");
        }}
      >
        <input className="new-task" placeholder="Nueva tarea… (Enter)" value={draft} onChange={(e) => setDraft(e.target.value)} />
      </form>
    </section>
  );
}
```

  Las flechas ↑/↓ usan `first`/`last` de la lista visible. Con "Ocultar terminadas" activo pueden quedar habilitadas frente a una vecina oculta; el backend intercambia con la vecina real. Se acepta así, por YAGNI hasta el kanban.

- [ ] **Step 7: Crear `TasksPanel.tsx`.**

```tsx
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { loadPref, savePref } from "../../prefs";
import { groupByMilestone } from "../../tasks";
import { MilestoneForm } from "./MilestoneForm";
import { MilestoneGroup } from "./MilestoneGroup";
import { ProgressBar } from "./ProgressBar";
import { useRun } from "./useRun";

const HIDE_KEY = "tasks.hideClosed";

export function TasksPanel({ projectId }: { projectId: string }) {
  const q = useQuery({ queryKey: ["tasks", projectId], queryFn: () => api.projectTasks(projectId) });
  const { run, error } = useRun(projectId);
  const [hide, setHide] = useState(() => loadPref(HIDE_KEY, ["0", "1"] as const, "0") === "1");
  const [adding, setAdding] = useState(false);

  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  const data = q.data;

  return (
    <div className="tasks-panel">
      <header className="row tasks-header">
        <strong>Avance</strong>
        <ProgressBar progress={data.progress} />
        <span className="spacer" />
        <label className="row">
          <input
            type="checkbox"
            checked={hide}
            onChange={(e) => {
              setHide(e.target.checked);
              savePref(HIDE_KEY, e.target.checked ? "1" : "0");
            }}
          />
          Ocultar terminadas
        </label>
        <button onClick={() => setAdding(true)}>+ Hito</button>
      </header>
      {adding && (
        <MilestoneForm
          onSubmit={(title, due) => run(() => api.createMilestone({ projectId, title, due }))}
          onCancel={() => setAdding(false)}
        />
      )}
      {error && <p className="error">{error}</p>}
      {groupByMilestone(data, hide).map((g) => (
        <MilestoneGroup
          key={g.milestone?.id ?? "none"}
          projectId={projectId}
          group={g}
          allTasks={data.tasks}
          milestones={data.milestones}
          run={run}
        />
      ))}
    </div>
  );
}
```

- [ ] **Step 8: Pestañas en `ProjectView.tsx`.**
  - Importa `TasksPanel` y `loadPref`/`savePref`.
  - Añade el estado:

```tsx
  const [tab, setTab] = useState(() => loadPref("project.tab", ["tasks", "metrics"] as const, "tasks"));
  const pick = (t: "tasks" | "metrics") => {
    setTab(t);
    savePref("project.tab", t);
  };
```

  Sustituye `<MetricsPanel projectId={project.id} />` por:

```tsx
      <nav className="subtabs" role="tablist">
        <button role="tab" aria-selected={tab === "tasks"} className={tab === "tasks" ? "active" : ""} onClick={() => pick("tasks")}>Tareas</button>
        <button role="tab" aria-selected={tab === "metrics"} className={tab === "metrics" ? "active" : ""} onClick={() => pick("metrics")}>Métricas</button>
      </nav>
      {tab === "tasks" ? <TasksPanel projectId={project.id} /> : <MetricsPanel projectId={project.id} />}
```

- [ ] **Step 9: Invalidación en vivo en `App.tsx`.** Importa `onTasksChanged` y añade, junto al `useEffect` de `onUsage`:

```tsx
  // Cambios de tareas (desde la UI o, en el futuro, desde agentes).
  useEffect(() => {
    const unlisten = onTasksChanged((e) => {
      qc.invalidateQueries({ queryKey: ["tasks", e.projectId] });
      qc.invalidateQueries({ queryKey: ["dashboard"] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);
```

- [ ] **Step 10: Añadir los estilos.** Al final de `styles.css`:

```css
.spacer { flex: 1; }
.subtabs { display: flex; gap: 4px; border-bottom: 1px solid var(--border); margin: 12px 0; }
.subtabs button { border: none; border-bottom: 2px solid transparent; border-radius: 0; background: none; }
.subtabs button.active { border-bottom-color: var(--accent); color: var(--accent); }
.tasks-header { margin-bottom: 8px; flex-wrap: wrap; }
.progress { display: inline-flex; align-items: center; gap: 6px; }
.progress-track { width: 80px; height: 6px; background: var(--border); border-radius: 3px; overflow: hidden; }
.progress-fill { display: block; height: 100%; background: var(--accent); }
.progress-label { font-size: 12px; color: var(--muted); }
.milestone { border: 1px solid var(--border); border-radius: 8px; padding: 8px 10px; margin-bottom: 10px; }
.milestone-header h4 { margin: 0; }
.overdue { color: var(--error); font-size: 12px; font-weight: 600; }
.task-list { list-style: none; margin: 6px 0; padding: 0; }
.task-row { padding: 4px 0; border-bottom: 1px solid var(--border); }
.task-row.closed .task-title { color: var(--muted); text-decoration: line-through; }
button.link { background: none; border: none; padding: 0; text-align: left; }
.chip { font-size: 12px; }
.task-editor { display: flex; flex-direction: column; gap: 6px; padding: 8px 0 8px 12px; }
.task-editor textarea { font: inherit; color: inherit; background: var(--panel); border: 1px solid var(--border); border-radius: 6px; padding: 6px; }
.task-editor .deps ul { margin: 4px 0; padding-left: 18px; }
button.danger { border-color: var(--error); color: var(--error); }
.new-task { width: 100%; }
.milestone-form { margin-bottom: 8px; }
```

  Comprueba antes con `grep -n "\.spacer\|\.subtabs\|\.chip\|\.progress" app/src/styles.css` que esas clases no existan ya. Si alguna existe, reutilízala y no la dupliques.

- [ ] **Step 11: Ejecutar los tests y el build.** Run: `pnpm -C app test && pnpm -C app build` → PASS.

- [ ] **Step 12: Hacer commit.** Commit: `feat(ui): pestaña Tareas con hitos, estados, dependencias y avance`

---

### Task 9: Frontend — columna Avance en el dashboard

**Files:**
- Modify: `app/src/components/dashboard/SummaryTable.tsx`

- [ ] **Step 1: Añadir la columna.**
  - Importa `ProgressBar` desde `"../tasks/ProgressBar"`.
  - En el `<thead>`, añade `<th>Avance</th>` después de `<th>Sesiones (mes)</th>`.
  - En cada fila, después de `<td>{p.month.sessions}</td>`, añade `<td>{p.progress.counted === 0 ? <span className="muted">—</span> : <ProgressBar progress={p.progress} />}</td>`.
  - En el `<tfoot>`, añade una celda vacía `<td />` al final.

- [ ] **Step 2: Ejecutar los tests y el build.** Run: `pnpm -C app test && pnpm -C app build` → PASS. Si algún test o fixture de `dashboardMath.test.ts` construye `ProjectSummary` y `tsc` se queja de que falta `progress`, añade `progress: { done: 0, counted: 0 }` a esos fixtures.

- [ ] **Step 3: Hacer commit.** Commit: `feat(ui): columna Avance en el resumen del dashboard`

---

### Task 10: Verificación en la app y documentación

- [ ] **Step 1: Ejecutar todas las comprobaciones.** Run: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `pnpm -C app test` y `pnpm -C app build` → todo limpio.

- [ ] **Step 2: Prueba manual.** Run en segundo plano: `pnpm -C app tauri dev`. Si falla con "Port 1420 is already in use", cierra el `node.exe` de Vite que quede vivo (`docs/next-steps.md`, nota de entorno). Pide al usuario que pruebe en un proyecto cualquiera:
  1. Pestaña Tareas → **+ Hito** con fecha de ayer → crear las tareas A y B en ese hito → en el editor de B, añadir la dependencia A. Pasar B a "En curso" muestra "validación: bloqueada por: A", el selector vuelve a su valor y B muestra 🔒.
  2. Pasar A a "Hecha": B pierde el 🔒 y el hito muestra "vencido", porque B sigue abierta.
  3. Pasar B a "Descartada": el avance es "1/1 · 100 %" y "vencido" desaparece.
  4. En el editor de A, la opción B aparece como "(ciclo)", deshabilitada.
  5. Borrar el hito: la confirmación dice "Sus 2 tareas pasarán a Sin hito" y las tareas aparecen en "Sin hito".
  6. Las flechas ↑/↓ reordenan. "Ocultar terminadas" oculta A y B, y se recuerda al cambiar de proyecto.
  7. El dashboard muestra la columna Avance y "—" en los proyectos sin tareas.
  8. La consola no muestra errores ni violaciones de CSP.

  Si algo falla, usa superpowers:systematic-debugging antes de tocar código.

- [ ] **Step 3: Actualizar la documentación.** En `docs/next-steps.md`:
  - en "Estado", añade la línea del plan 6 (mergeado, spec y plan en `docs/superpowers/specs|plans/2026-11-10-orchestator-plan6-tasks*`);
  - en la sección 0, el siguiente paso pasa a ser el plan 7 (terminales por proyecto);
  - en las pruebas manuales, añade los puntos 14–20 con lo verificado;
  - en la sección 5 (mejoras menores), anota: "Tareas: con 'Ocultar terminadas', ↑/↓ pueden intercambiar con una tarea oculta."

  Commit: `docs: next-steps tras el plan 6`

- [ ] **Step 4: Cerrar la rama.** Usa superpowers:finishing-a-development-branch (merge a `master` cuando el usuario lo pida; el push, solo si lo pide).
