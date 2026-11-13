//! Tareas e hitos: estados al estilo `triage`, dependencias ("bloqueada por") y avance.
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{MilestoneId, ProjectId, RepoId, SessionId, TaskId};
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

/// De dónde salió una tarea. El plan 10 añadirá `Meeting`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskOrigin {
    #[default]
    Manual,
    Agent,
}

impl TaskOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskOrigin::Manual => "manual",
            TaskOrigin::Agent => "agent",
        }
    }
}

impl FromStr for TaskOrigin {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "manual" => Ok(TaskOrigin::Manual),
            "agent" => Ok(TaskOrigin::Agent),
            _ => Err(CoreError::Validation(format!(
                "origen de tarea inválido: {s}"
            ))),
        }
    }
}

/// Recorta el título; vacío es un error de validación.
pub fn clean_title(raw: &str) -> CoreResult<String> {
    let title = raw.trim();
    if title.is_empty() {
        return Err(CoreError::Validation(
            "el título no puede estar vacío".into(),
        ));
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
    /// None = todo el proyecto.
    #[serde(default)]
    pub repo_id: Option<RepoId>,
    /// `Agent` si la creó un agente por MCP.
    #[serde(default)]
    pub origin: TaskOrigin,
    /// Sesión del agente que la creó.
    #[serde(default)]
    pub created_by_session: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub project_id: ProjectId,
    pub milestone_id: Option<MilestoneId>,
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// None = todo el proyecto.
    #[serde(default)]
    pub repo_id: Option<RepoId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskPatch {
    pub id: TaskId,
    pub title: String,
    pub body: String,
    pub milestone_id: Option<MilestoneId>,
    pub assignee: Option<Assignee>,
    /// None = todo el proyecto.
    #[serde(default)]
    pub repo_id: Option<RepoId>,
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
            repo_id: input.repo_id,
            origin: TaskOrigin::Manual,
            created_by_session: None,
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
    /// Cuántos comentarios tiene.
    pub comment_count: usize,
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
                repo_id: None,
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
    fn origin_strings_roundtrip_and_default_is_manual() {
        for o in [TaskOrigin::Manual, TaskOrigin::Agent] {
            assert_eq!(o.as_str().parse::<TaskOrigin>().unwrap(), o);
            assert_eq!(
                serde_json::to_value(o).unwrap(),
                serde_json::Value::String(o.as_str().into())
            );
        }
        assert!("meeting".parse::<TaskOrigin>().is_err());
        let t = task(TaskStatus::Backlog);
        assert_eq!((t.origin, t.created_by_session), (TaskOrigin::Manual, None));
        // Un JSON de antes del 8c-1 (sin los campos nuevos) se sigue leyendo.
        let mut json = serde_json::to_value(&t).unwrap();
        let obj = json.as_object_mut().unwrap();
        obj.remove("origin");
        obj.remove("createdBySession");
        let back: Task = serde_json::from_value(json).unwrap();
        assert_eq!(back.origin, TaskOrigin::Manual);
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
            Err(CoreError::Validation(
                "el título no puede estar vacío".into()
            ))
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
        assert_eq!(
            p,
            Progress {
                done: 1,
                counted: 3
            }
        );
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
