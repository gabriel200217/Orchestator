use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use serde::Deserialize;

use crate::domain::{
    Author, Milestone, MilestoneId, MilestonePatch, MilestoneView, NewMilestone, NewTask,
    ProjectId, ProjectTasks, SessionId, Task, TaskComment, TaskDep, TaskId, TaskOrigin, TaskPatch,
    TaskStatus, TaskView, blockers, clean_title, progress, would_cycle,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, CommentRepo, MilestoneRepo, ProjectRepo, RepoRepo, TaskRepo};
use crate::services::check_assignable_repo;
use crate::{CoreError, CoreResult};

pub struct TaskDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub milestones: Arc<dyn MilestoneRepo>,
    pub tasks: Arc<dyn TaskRepo>,
    pub comments: Arc<dyn CommentRepo>,
    pub repos: Arc<dyn RepoRepo>,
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
        self.create_task_from(input, TaskOrigin::Manual, None)
    }

    /// Como `create_task`, pero apunta de dónde sale (lo usa el tracker de agentes).
    pub fn create_task_from(
        &self,
        input: NewTask,
        origin: TaskOrigin,
        session: Option<SessionId>,
    ) -> CoreResult<Task> {
        self.ensure_project(&input.project_id)?;
        self.check_milestone(&input.project_id, input.milestone_id)?;
        check_assignable_repo(self.deps.repos.as_ref(), &input.project_id, input.repo_id)?;
        let pos = self.next_position(&input.project_id, input.milestone_id)?;
        let mut t = Task::create(input, pos, self.deps.clock.now())?;
        t.origin = origin;
        t.created_by_session = session;
        self.deps.tasks.insert(&t)?;
        self.changed(t.project_id);
        Ok(t)
    }

    pub fn get_task(&self, id: &TaskId) -> CoreResult<Task> {
        self.task(id)
    }

    pub fn add_comment(
        &self,
        task_id: &TaskId,
        author: Author,
        session_id: Option<SessionId>,
        body: &str,
    ) -> CoreResult<TaskComment> {
        let t = self.task(task_id)?;
        let c = TaskComment::create(t.id, author, session_id, body, self.deps.clock.now())?;
        self.deps.comments.add(&c)?;
        self.changed(t.project_id);
        Ok(c)
    }

    pub fn comments(&self, task_id: &TaskId) -> CoreResult<Vec<TaskComment>> {
        self.task(task_id)?;
        self.deps.comments.list_for_task(task_id)
    }

    /// Cambia todo menos el estado. Si cambia de hito, va al final del nuevo.
    /// El repo solo se valida si cambia: una tarea que apunta a un repo ya
    /// archivado se puede editar sin tocarlo.
    pub fn update_task(&self, patch: TaskPatch) -> CoreResult<Task> {
        let mut t = self.task(&patch.id)?;
        self.check_milestone(&t.project_id, patch.milestone_id)?;
        if patch.repo_id != t.repo_id {
            check_assignable_repo(self.deps.repos.as_ref(), &t.project_id, patch.repo_id)?;
            t.repo_id = patch.repo_id;
        }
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
    pub fn project_tasks(
        &self,
        project_id: &ProjectId,
        today: NaiveDate,
    ) -> CoreResult<ProjectTasks> {
        self.ensure_project(project_id)?;
        let milestones = self.deps.milestones.list_by_project(project_id)?;
        let tasks = self.deps.tasks.list_by_project(project_id)?;
        let deps = self.deps.tasks.deps_by_project(project_id)?;
        let counts = self.deps.comments.counts_for_project(project_id)?;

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
                comment_count: counts.get(&t.id).copied().unwrap_or(0),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Assignee, NewProject, Progress, Project};
    use crate::events::DomainEvent;
    use crate::ports::ProjectRepo;
    use crate::testing::{
        EventLog, FakeClock, InMemoryProjectRepo, InMemoryRepoRepo, InMemoryTaskStore, seed_repo,
    };
    use chrono::{DateTime, NaiveDate, Utc};

    struct Fx {
        svc: TaskService,
        log: EventLog,
        pid: ProjectId,
        repos: Arc<InMemoryRepoRepo>,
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
        let repos = Arc::new(InMemoryRepoRepo::default());
        Fx {
            svc: TaskService::new(TaskDeps {
                projects,
                milestones: store.clone(),
                comments: store.clone(),
                tasks: store,
                repos: repos.clone(),
                clock: Arc::new(FakeClock::new(now)),
                events,
            }),
            log,
            pid: p.id,
            repos,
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
                    repo_id: None,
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
    fn comments_are_validated_ordered_counted_and_publish_tasks_changed() {
        let f = fx();
        let a = f.task("a", None);
        let before = f.changed();
        f.svc
            .add_comment(&a.id, Author::Human, None, "  primero  ")
            .unwrap();
        let sid = SessionId::new();
        f.svc
            .add_comment(&a.id, Author::Agent, Some(sid), "segundo")
            .unwrap();
        assert_eq!(f.changed(), before + 2);
        let list = f.svc.comments(&a.id).unwrap();
        let bodies: Vec<&str> = list.iter().map(|c| c.body.as_str()).collect();
        assert_eq!(bodies, vec!["primero", "segundo"]);
        assert_eq!(
            (list[1].author, list[1].session_id),
            (Author::Agent, Some(sid))
        );
        assert_eq!(
            f.svc.add_comment(&a.id, Author::Human, None, "  "),
            Err(CoreError::Validation(
                "el comentario no puede estar vacío".into()
            ))
        );
        assert!(matches!(
            f.svc.add_comment(&TaskId::new(), Author::Human, None, "x"),
            Err(CoreError::NotFound(_))
        ));
        assert!(matches!(
            f.svc.comments(&TaskId::new()),
            Err(CoreError::NotFound(_))
        ));
        let board = f.svc.project_tasks(&f.pid, Fx::today()).unwrap();
        assert_eq!(board.tasks[0].comment_count, 2);
    }

    #[test]
    fn create_task_from_records_origin_and_session() {
        let f = fx();
        let sid = SessionId::new();
        let t = f
            .svc
            .create_task_from(
                NewTask {
                    project_id: f.pid,
                    milestone_id: None,
                    title: "de agente".into(),
                    body: String::new(),
                    repo_id: None,
                },
                TaskOrigin::Agent,
                Some(sid),
            )
            .unwrap();
        let stored = f.svc.get_task(&t.id).unwrap();
        assert_eq!(
            (stored.origin, stored.created_by_session),
            (TaskOrigin::Agent, Some(sid))
        );
        assert_eq!(f.task("manual", None).origin, TaskOrigin::Manual);
        assert!(matches!(
            f.svc.get_task(&TaskId::new()),
            Err(CoreError::NotFound(_))
        ));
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
                repo_id: None,
            })
            .unwrap_err();
        assert_eq!(
            err,
            CoreError::Validation("el hito es de otro proyecto".into())
        );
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
        assert_eq!(
            f.svc.set_status(&b.id, TaskStatus::Ready).unwrap().status,
            TaskStatus::Ready
        );
        f.svc.set_status(&a.id, TaskStatus::WontFix).unwrap();
        assert!(
            f.svc.set_status(&b.id, TaskStatus::Done).is_ok(),
            "descartada no bloquea"
        );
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
            vec![DomainEvent::TaskCompleted {
                task_id: a.id,
                project_id: f.pid
            }]
        );
        assert!(
            f.svc
                .set_status(&a.id, TaskStatus::Review)
                .unwrap()
                .done_at
                .is_none()
        );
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
        assert!(matches!(
            f.svc.add_dep(&a.id, &x.id).unwrap_err(),
            CoreError::NotFound(_)
        ));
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
                repo_id: None,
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
            f.svc
                .project_tasks(&f.pid, Fx::today())
                .unwrap()
                .tasks
                .iter()
                .map(|t| t.task.id)
                .collect()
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
                repo_id: None,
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
        assert_eq!(
            view.progress,
            Progress {
                done: 1,
                counted: 2
            }
        );
        assert_eq!(
            view.milestones[0].progress,
            Progress {
                done: 1,
                counted: 2
            }
        );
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
            .update_milestone(MilestonePatch {
                id: m.id,
                title: "M2".into(),
                due: None,
            })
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

    #[test]
    fn task_repo_is_validated_on_create_and_update() {
        let f = fx();
        let r = seed_repo(
            f.repos.as_ref(),
            f.pid,
            "back",
            std::env::temp_dir().join("t-back"),
        );
        let t = f
            .svc
            .create_task(NewTask {
                project_id: f.pid,
                milestone_id: None,
                title: "a".into(),
                body: String::new(),
                repo_id: Some(r.id),
            })
            .unwrap();
        assert_eq!(t.repo_id, Some(r.id));
        let foreign = seed_repo(
            f.repos.as_ref(),
            ProjectId::new(),
            "x",
            std::env::temp_dir().join("t-x"),
        );
        let patch = |repo_id| TaskPatch {
            id: t.id,
            title: "a".into(),
            body: String::new(),
            milestone_id: None,
            assignee: None,
            repo_id,
        };
        assert_eq!(
            f.svc.update_task(patch(Some(foreign.id))).unwrap_err(),
            CoreError::Validation("el repo es de otro proyecto".into())
        );
        assert_eq!(f.svc.update_task(patch(None)).unwrap().repo_id, None);
        let err = f
            .svc
            .create_task(NewTask {
                project_id: f.pid,
                milestone_id: None,
                title: "b".into(),
                body: String::new(),
                repo_id: Some(foreign.id),
            })
            .unwrap_err();
        assert_eq!(
            err,
            CoreError::Validation("el repo es de otro proyecto".into())
        );
    }

    #[test]
    fn a_task_in_an_archived_repo_can_be_edited_without_moving_it() {
        let f = fx();
        let mut r = seed_repo(
            f.repos.as_ref(),
            f.pid,
            "front",
            std::env::temp_dir().join("t-front"),
        );
        let t = f
            .svc
            .create_task(NewTask {
                project_id: f.pid,
                milestone_id: None,
                title: "a".into(),
                body: String::new(),
                repo_id: Some(r.id),
            })
            .unwrap();
        r.archived = true;
        f.repos.update(&r).unwrap();
        let patch = |title: &str, repo_id| TaskPatch {
            id: t.id,
            title: title.into(),
            body: String::new(),
            milestone_id: None,
            assignee: None,
            repo_id,
        };
        // Mismo repo (archivado): se guarda sin validarlo.
        let saved = f.svc.update_task(patch("renombrada", Some(r.id))).unwrap();
        assert_eq!(
            (saved.title.as_str(), saved.repo_id),
            ("renombrada", Some(r.id))
        );
        // Pasar a "todo el proyecto" y volver al archivado no se permite.
        assert_eq!(f.svc.update_task(patch("a", None)).unwrap().repo_id, None);
        assert_eq!(
            f.svc.update_task(patch("a", Some(r.id))).unwrap_err(),
            CoreError::Validation("el repo 'front' está archivado".into())
        );
    }
}
