//! Fachada del tracker para agentes: lo que una sesión puede leer y escribir por MCP.
//! Reglas: solo el proyecto de la sesión, nunca `done` y nunca borrar.
use std::sync::Arc;

use crate::domain::{
    AgentDocPatch, AgentNewDoc, AgentNewTask, AgentTaskPatch, Author, CommentOut, Doc, DocId,
    DocListItem, DocOut, MilestoneId, MilestoneRef, NewDoc, NewTask, ProjectRef, ProjectTasks,
    Repo, RepoId, RepoInfo, RepoRef, StepRef, Task, TaskDetail, TaskFilter, TaskId, TaskOrigin,
    TaskPatch, TaskStatus, TaskSummary, TrackerContext,
};
use crate::ports::{AgentCaller, Clock, ProjectRepo, RepoRepo, StepRepo};
use crate::services::{DocService, TaskService};
use crate::{CoreError, CoreResult};

pub const DONE_BY_HUMAN: &str =
    "Solo una persona puede marcar una tarea como hecha: déjala en review.";

pub struct TrackerDeps {
    pub tasks: Arc<TaskService>,
    pub docs: Arc<DocService>,
    pub projects: Arc<dyn ProjectRepo>,
    pub repos: Arc<dyn RepoRepo>,
    pub steps: Arc<dyn StepRepo>,
    pub clock: Arc<dyn Clock>,
}

pub struct TrackerService {
    deps: TrackerDeps,
}

impl TrackerService {
    pub fn new(deps: TrackerDeps) -> Self {
        Self { deps }
    }

    fn board(&self, c: &AgentCaller) -> CoreResult<ProjectTasks> {
        self.deps
            .tasks
            .project_tasks(&c.project_id, self.deps.clock.now().date_naive())
    }

    /// Todos los repos del proyecto, archivados incluidos (para dar nombre a los ids).
    fn all_repos(&self, c: &AgentCaller) -> CoreResult<Vec<Repo>> {
        self.deps.repos.list(&c.project_id, true)
    }

    /// Repo por id o por nombre (sin distinguir mayúsculas). Por defecto, solo activos.
    fn resolve_repo(
        &self,
        c: &AgentCaller,
        text: &str,
        include_archived: bool,
    ) -> CoreResult<RepoId> {
        let wanted = text.trim();
        let repos = self.deps.repos.list(&c.project_id, include_archived)?;
        repos
            .iter()
            .find(|r| r.id.to_string() == wanted)
            .or_else(|| {
                repos
                    .iter()
                    .find(|r| r.name.to_lowercase() == wanted.to_lowercase())
            })
            .map(|r| r.id)
            .ok_or_else(|| CoreError::NotFound(format!("repo {wanted}")))
    }

    /// El documento, si es del proyecto de la sesión. Uno ajeno se trata como inexistente.
    /// La tarea, si es del proyecto de la sesión. Una ajena se trata como inexistente.
    fn own_task(&self, c: &AgentCaller, id: &TaskId) -> CoreResult<Task> {
        match self.deps.tasks.get_task(id) {
            Ok(t) if t.project_id == c.project_id => Ok(t),
            Ok(_) | Err(CoreError::NotFound(_)) => Err(CoreError::NotFound(format!("tarea {id}"))),
            Err(e) => Err(e),
        }
    }

    fn own_doc(&self, c: &AgentCaller, id: &DocId) -> CoreResult<Doc> {
        match self.deps.docs.get(id) {
            Ok(d) if d.project_id == c.project_id => Ok(d),
            Ok(_) | Err(CoreError::NotFound(_)) => {
                Err(CoreError::NotFound(format!("documento {id}")))
            }
            Err(e) => Err(e),
        }
    }

    pub fn context(&self, c: &AgentCaller) -> CoreResult<TrackerContext> {
        let project = self
            .deps
            .projects
            .get(&c.project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", c.project_id)))?;
        let session_repo = match c.repo_id {
            Some(id) => self.deps.repos.get(&id)?.map(|r| RepoRef {
                id: r.id,
                name: r.name,
            }),
            None => None,
        };
        let step = match c.step_id {
            Some(id) => self.deps.steps.get(&id)?.map(|s| StepRef {
                id: s.id,
                title: s.title,
            }),
            None => None,
        };
        let repos = self
            .deps
            .repos
            .list(&c.project_id, false)?
            .into_iter()
            .map(|r| RepoInfo {
                current: Some(r.id) == c.repo_id,
                id: r.id,
                name: r.name,
                path: r.path.to_string_lossy().into_owned(),
            })
            .collect();
        let milestones = self
            .board(c)?
            .milestones
            .into_iter()
            .map(|m| MilestoneRef {
                id: m.milestone.id,
                title: m.milestone.title,
                due: m.milestone.due,
            })
            .collect();
        Ok(TrackerContext {
            project: ProjectRef {
                id: project.id,
                name: project.name,
            },
            session_repo,
            all_repos: c.all_repos,
            step,
            repos,
            milestones,
        })
    }

    pub fn list_tasks(&self, c: &AgentCaller, filter: TaskFilter) -> CoreResult<Vec<TaskSummary>> {
        let repo: Option<Option<RepoId>> = match filter.repo.as_deref() {
            None => None,
            Some("none") => Some(None),
            Some(text) => Some(Some(self.resolve_repo(c, text, true)?)),
        };
        let milestone: Option<Option<MilestoneId>> = match filter.milestone_id.as_deref() {
            None => None,
            Some("none") => Some(None),
            Some(text) => Some(Some(text.parse()?)),
        };
        let repos = self.all_repos(c)?;
        Ok(self
            .board(c)?
            .tasks
            .iter()
            .filter(|v| {
                filter
                    .status
                    .as_ref()
                    .is_none_or(|s| s.contains(&v.task.status))
            })
            .filter(|v| repo.is_none_or(|r| v.task.repo_id == r))
            .filter(|v| milestone.is_none_or(|m| v.task.milestone_id == m))
            .map(|v| TaskSummary::from_view(v, &repos))
            .collect())
    }

    pub fn get_task(&self, c: &AgentCaller, id: &TaskId) -> CoreResult<TaskDetail> {
        let view = self
            .board(c)?
            .tasks
            .into_iter()
            .find(|v| v.task.id == *id)
            .ok_or_else(|| CoreError::NotFound(format!("tarea {id}")))?;
        let comments = self.deps.tasks.comments(id)?;
        Ok(TaskDetail::build(view, &self.all_repos(c)?, comments))
    }

    pub fn list_docs(&self, c: &AgentCaller) -> CoreResult<Vec<DocListItem>> {
        let repos = self.all_repos(c)?;
        Ok(self
            .deps
            .docs
            .list(&c.project_id)?
            .into_iter()
            .map(|d| DocListItem::build(d, &repos))
            .collect())
    }

    pub fn get_doc(&self, c: &AgentCaller, id: &DocId) -> CoreResult<DocOut> {
        let d = self.own_doc(c, id)?;
        Ok(DocOut::build(d, &self.all_repos(c)?))
    }

    pub fn create_task(&self, c: &AgentCaller, input: AgentNewTask) -> CoreResult<TaskDetail> {
        // Todo se valida antes de crear: si algo falla, no queda nada a medias.
        let board = self.board(c)?;
        if let Some(m) = input.milestone_id
            && !board.milestones.iter().any(|x| x.milestone.id == m)
        {
            return Err(CoreError::NotFound(format!("hito {m}")));
        }
        let repo_id = input
            .repo
            .as_deref()
            .map(|text| self.resolve_repo(c, text, false))
            .transpose()?;
        let status = input.status.unwrap_or(TaskStatus::Backlog);
        if !matches!(
            status,
            TaskStatus::Backlog | TaskStatus::NeedsInfo | TaskStatus::Ready
        ) {
            return Err(CoreError::Validation(format!(
                "estado inicial inválido: {} (usa backlog, needs_info o ready)",
                status.as_str()
            )));
        }
        let mut deps: Vec<TaskId> = Vec::new();
        for d in input.depends_on {
            if !board.tasks.iter().any(|v| v.task.id == d) {
                return Err(CoreError::NotFound(format!("tarea {d}")));
            }
            if !deps.contains(&d) {
                deps.push(d);
            }
        }
        let t = self.deps.tasks.create_task_from(
            NewTask {
                project_id: c.project_id,
                milestone_id: input.milestone_id,
                title: input.title,
                body: input.body,
                repo_id,
            },
            TaskOrigin::Agent,
            Some(c.session_id),
        )?;
        // Una tarea recién creada no bloquea a nadie: estas dependencias no forman ciclos.
        for d in &deps {
            self.deps.tasks.add_dep(&t.id, d)?;
        }
        if input.assignee.is_some() {
            self.deps.tasks.update_task(TaskPatch {
                id: t.id,
                title: t.title.clone(),
                body: t.body.clone(),
                milestone_id: t.milestone_id,
                assignee: input.assignee,
                repo_id: t.repo_id,
            })?;
        }
        if status != TaskStatus::Backlog {
            self.deps.tasks.set_status(&t.id, status)?;
        }
        self.get_task(c, &t.id)
    }

    pub fn update_task(&self, c: &AgentCaller, patch: AgentTaskPatch) -> CoreResult<TaskDetail> {
        let t = self.own_task(c, &patch.id)?;
        let milestone_id = match patch.milestone_id {
            None => t.milestone_id,
            Some(None) => None,
            Some(Some(m)) => {
                if !self
                    .board(c)?
                    .milestones
                    .iter()
                    .any(|x| x.milestone.id == m)
                {
                    return Err(CoreError::NotFound(format!("hito {m}")));
                }
                Some(m)
            }
        };
        let repo_id = match patch.repo {
            None => t.repo_id,
            Some(None) => None,
            Some(Some(text)) => Some(self.resolve_repo(c, &text, false)?),
        };
        let assignee = patch.assignee.unwrap_or(t.assignee);
        self.deps.tasks.update_task(TaskPatch {
            id: t.id,
            title: patch.title.unwrap_or(t.title),
            body: patch.body.unwrap_or(t.body),
            milestone_id,
            assignee,
            repo_id,
        })?;
        self.get_task(c, &t.id)
    }

    pub fn set_task_status(
        &self,
        c: &AgentCaller,
        id: &TaskId,
        status: TaskStatus,
    ) -> CoreResult<TaskDetail> {
        if status == TaskStatus::Done {
            return Err(CoreError::Validation(DONE_BY_HUMAN.into()));
        }
        self.own_task(c, id)?;
        self.deps.tasks.set_status(id, status)?;
        self.get_task(c, id)
    }

    /// `task_id` queda bloqueada hasta que `blocked_by` termine.
    pub fn add_dependency(
        &self,
        c: &AgentCaller,
        task_id: &TaskId,
        blocked_by: &TaskId,
    ) -> CoreResult<TaskDetail> {
        self.own_task(c, task_id)?;
        self.own_task(c, blocked_by)?;
        self.deps.tasks.add_dep(task_id, blocked_by)?;
        self.get_task(c, task_id)
    }

    pub fn remove_dependency(
        &self,
        c: &AgentCaller,
        task_id: &TaskId,
        blocked_by: &TaskId,
    ) -> CoreResult<TaskDetail> {
        self.own_task(c, task_id)?;
        self.deps.tasks.remove_dep(task_id, blocked_by)?;
        self.get_task(c, task_id)
    }

    pub fn comment_task(
        &self,
        c: &AgentCaller,
        task_id: &TaskId,
        body: &str,
    ) -> CoreResult<CommentOut> {
        self.own_task(c, task_id)?;
        let comment =
            self.deps
                .tasks
                .add_comment(task_id, Author::Agent, Some(c.session_id), body)?;
        Ok(CommentOut::from(comment))
    }

    pub fn create_doc(&self, c: &AgentCaller, input: AgentNewDoc) -> CoreResult<DocOut> {
        let repo_id = input
            .repo
            .as_deref()
            .map(|text| self.resolve_repo(c, text, false))
            .transpose()?;
        let d = self.deps.docs.create(NewDoc {
            project_id: c.project_id,
            repo_id,
            title: input.title,
            body: input.body,
            session_id: Some(c.session_id),
        })?;
        Ok(DocOut::build(d, &self.all_repos(c)?))
    }

    pub fn update_doc(&self, c: &AgentCaller, patch: AgentDocPatch) -> CoreResult<DocOut> {
        self.own_doc(c, &patch.id)?;
        let d = self.deps.docs.update(&patch.id, patch.title, patch.body)?;
        Ok(DocOut::build(d, &self.all_repos(c)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        Assignee, Author, NewDoc, NewMilestone, NewProject, NewTask, Project, Task, TaskPatch,
        TaskStatus, instantiate_pipeline,
    };
    use crate::events::DomainEvent;
    use crate::testing::{TrackerFx, tracker_fx};
    use chrono::{NaiveDate, Utc};

    fn task(f: &TrackerFx, title: &str, repo: Option<RepoId>) -> Task {
        f.tasks
            .create_task(NewTask {
                project_id: f.project.id,
                milestone_id: None,
                title: title.into(),
                body: "cuerpo".into(),
                repo_id: repo,
            })
            .unwrap()
    }

    fn other_project(f: &TrackerFx) -> Project {
        let p = Project::create(
            NewProject {
                name: "Otro".into(),
                path: std::env::temp_dir().join("otro"),
                default_agent: "shell".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap();
        f.projects.insert(&p).unwrap();
        p
    }

    #[test]
    fn context_describes_the_session() {
        let f = tracker_fx();
        let m = f
            .tasks
            .create_milestone(NewMilestone {
                project_id: f.project.id,
                title: "M1".into(),
                due: None,
            })
            .unwrap();
        let ctx = f.tracker.context(&f.caller).unwrap();
        assert_eq!(ctx.project.name, "Demo");
        assert_eq!(
            ctx.session_repo.as_ref().map(|r| r.name.as_str()),
            Some("back")
        );
        assert!(!ctx.all_repos && ctx.step.is_none());
        let repos: Vec<(&str, bool)> = ctx
            .repos
            .iter()
            .map(|r| (r.name.as_str(), r.current))
            .collect();
        assert_eq!(repos, vec![("back", true), ("front", false)]);
        let ms: Vec<MilestoneId> = ctx.milestones.iter().map(|x| x.id).collect();
        assert_eq!(ms, vec![m.id]);
    }

    #[test]
    fn context_names_the_step() {
        let f = tracker_fx();
        let (steps, deps) = instantiate_pipeline(f.project.id, false, Utc::now());
        f.steps.insert_pipeline(&steps, &deps).unwrap();
        let caller = AgentCaller {
            step_id: Some(steps[3].id),
            repo_id: None,
            all_repos: true,
            ..f.caller.clone()
        };
        let ctx = f.tracker.context(&caller).unwrap();
        assert_eq!(ctx.step.map(|s| s.title), Some("Spec".to_string()));
        assert!(ctx.all_repos && ctx.session_repo.is_none());
    }

    #[test]
    fn list_tasks_filters_by_status_repo_and_milestone() {
        let f = tracker_fx();
        let m = f
            .tasks
            .create_milestone(NewMilestone {
                project_id: f.project.id,
                title: "M".into(),
                due: None,
            })
            .unwrap();
        let a = task(&f, "a", Some(f.front.id));
        let b = task(&f, "b", None);
        f.tasks
            .update_task(TaskPatch {
                id: b.id,
                title: "b".into(),
                body: String::new(),
                milestone_id: Some(m.id),
                assignee: None,
                repo_id: None,
            })
            .unwrap();
        f.tasks.set_status(&a.id, TaskStatus::Ready).unwrap();
        let titles = |filter: TaskFilter| -> Vec<String> {
            f.tracker
                .list_tasks(&f.caller, filter)
                .unwrap()
                .into_iter()
                .map(|t| t.title)
                .collect()
        };
        assert_eq!(titles(TaskFilter::default()), vec!["a", "b"]);
        let by =
            |status: Option<Vec<TaskStatus>>, repo: Option<&str>, milestone: Option<String>| {
                titles(TaskFilter {
                    status,
                    repo: repo.map(String::from),
                    milestone_id: milestone,
                })
            };
        assert_eq!(by(Some(vec![TaskStatus::Ready]), None, None), vec!["a"]);
        assert_eq!(by(None, Some("FRONT"), None), vec!["a"]);
        assert_eq!(by(None, Some("none"), None), vec!["b"]);
        assert_eq!(by(None, None, Some(m.id.to_string())), vec!["b"]);
        assert_eq!(by(None, None, Some("none".into())), vec!["a"]);
        let first = &f
            .tracker
            .list_tasks(&f.caller, TaskFilter::default())
            .unwrap()[0];
        assert_eq!(first.repo.as_ref().map(|r| r.name.as_str()), Some("front"));
        assert_eq!(
            f.tracker.list_tasks(
                &f.caller,
                TaskFilter {
                    repo: Some("nada".into()),
                    ..Default::default()
                }
            ),
            Err(CoreError::NotFound("repo nada".into()))
        );
    }

    #[test]
    fn get_task_has_deps_and_comments_and_hides_other_projects() {
        let f = tracker_fx();
        let a = task(&f, "a", None);
        let b = task(&f, "b", None);
        f.tasks.add_dep(&b.id, &a.id).unwrap();
        f.tasks
            .add_comment(&b.id, Author::Human, None, "ojo")
            .unwrap();
        let d = f.tracker.get_task(&f.caller, &b.id).unwrap();
        assert_eq!(
            (d.depends_on.clone(), d.blocked_by.clone()),
            (vec![a.id], vec![a.id])
        );
        let bodies: Vec<&str> = d.comments.iter().map(|c| c.body.as_str()).collect();
        assert_eq!((bodies, d.body.as_str()), (vec!["ojo"], "cuerpo"));
        let other = other_project(&f);
        let x = f
            .tasks
            .create_task(NewTask {
                project_id: other.id,
                milestone_id: None,
                title: "ajena".into(),
                body: String::new(),
                repo_id: None,
            })
            .unwrap();
        assert_eq!(
            f.tracker.get_task(&f.caller, &x.id),
            Err(CoreError::NotFound(format!("tarea {}", x.id)))
        );
    }

    #[test]
    fn docs_are_read_only_within_the_project() {
        let f = tracker_fx();
        let d = f
            .docs
            .create(NewDoc {
                project_id: f.project.id,
                repo_id: Some(f.front.id),
                title: "Spec".into(),
                body: "# Spec".into(),
                session_id: None,
            })
            .unwrap();
        let list = f.tracker.list_docs(&f.caller).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(
            list[0].repo.as_ref().map(|r| r.name.as_str()),
            Some("front")
        );
        assert_eq!(f.tracker.get_doc(&f.caller, &d.id).unwrap().body, "# Spec");
        let other = other_project(&f);
        let x = f
            .docs
            .create(NewDoc {
                project_id: other.id,
                repo_id: None,
                title: "Ajeno".into(),
                body: String::new(),
                session_id: None,
            })
            .unwrap();
        assert_eq!(
            f.tracker.get_doc(&f.caller, &x.id),
            Err(CoreError::NotFound(format!("documento {}", x.id)))
        );
    }

    fn base_task() -> AgentNewTask {
        AgentNewTask {
            title: "x".into(),
            body: String::new(),
            milestone_id: None,
            repo: None,
            status: None,
            assignee: None,
            depends_on: vec![],
        }
    }

    fn count(f: &TrackerFx) -> usize {
        f.tasks
            .project_tasks(&f.project.id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
            .unwrap()
            .tasks
            .len()
    }

    #[test]
    fn create_task_is_atomic_and_marks_the_agent() {
        let f = tracker_fx();
        let a = task(&f, "a", None);
        let m = f
            .tasks
            .create_milestone(NewMilestone {
                project_id: f.project.id,
                title: "M".into(),
                due: None,
            })
            .unwrap();
        let d = f
            .tracker
            .create_task(
                &f.caller,
                AgentNewTask {
                    title: "nueva".into(),
                    body: "b".into(),
                    milestone_id: Some(m.id),
                    repo: Some("front".into()),
                    status: Some(TaskStatus::Ready),
                    assignee: Some(Assignee::Agent),
                    depends_on: vec![a.id, a.id],
                },
            )
            .unwrap();
        assert_eq!(
            (d.status, d.assignee, d.origin, d.created_by_session),
            (
                TaskStatus::Ready,
                Some(Assignee::Agent),
                TaskOrigin::Agent,
                Some(f.caller.session_id)
            )
        );
        assert_eq!(d.repo.clone().map(|r| r.name), Some("front".to_string()));
        assert_eq!(
            (d.milestone_id, d.depends_on.clone()),
            (Some(m.id), vec![a.id])
        );
        assert_eq!(count(&f), 2);

        let ghost = TaskId::new();
        assert_eq!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    depends_on: vec![ghost],
                    ..base_task()
                }
            ),
            Err(CoreError::NotFound(format!("tarea {ghost}")))
        );
        let gm = MilestoneId::new();
        assert_eq!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    milestone_id: Some(gm),
                    ..base_task()
                }
            ),
            Err(CoreError::NotFound(format!("hito {gm}")))
        );
        assert_eq!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    status: Some(TaskStatus::InProgress),
                    ..base_task()
                }
            ),
            Err(CoreError::Validation(
                "estado inicial inválido: in_progress (usa backlog, needs_info o ready)".into()
            ))
        );
        assert_eq!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    repo: Some("nada".into()),
                    ..base_task()
                }
            ),
            Err(CoreError::NotFound("repo nada".into()))
        );
        assert!(matches!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    title: "  ".into(),
                    ..base_task()
                }
            ),
            Err(CoreError::Validation(_))
        ));
        assert_eq!(count(&f), 2, "ningún intento fallido crea nada");

        let plain = f.tracker.create_task(&f.caller, base_task()).unwrap();
        assert_eq!((plain.status, plain.repo), (TaskStatus::Backlog, None));
    }

    #[test]
    fn archived_repos_cannot_be_assigned() {
        let f = tracker_fx();
        let mut front = f.front.clone();
        front.archived = true;
        f.repos.update(&front).unwrap();
        for text in ["front".to_string(), front.id.to_string()] {
            assert_eq!(
                f.tracker.create_task(
                    &f.caller,
                    AgentNewTask {
                        repo: Some(text.clone()),
                        ..base_task()
                    }
                ),
                Err(CoreError::NotFound(format!("repo {text}")))
            );
        }
    }

    #[test]
    fn update_task_keeps_absent_fields_and_clears_nulls() {
        let f = tracker_fx();
        let t = f
            .tracker
            .create_task(
                &f.caller,
                AgentNewTask {
                    title: "t".into(),
                    body: "cuerpo".into(),
                    repo: Some("front".into()),
                    assignee: Some(Assignee::Human),
                    ..base_task()
                },
            )
            .unwrap();
        let patch: AgentTaskPatch = serde_json::from_value(
            serde_json::json!({ "id": t.id, "title": "nuevo", "repo": null }),
        )
        .unwrap();
        let d = f.tracker.update_task(&f.caller, patch).unwrap();
        assert_eq!(
            (
                d.title.as_str(),
                d.body.as_str(),
                d.repo.clone(),
                d.assignee
            ),
            ("nuevo", "cuerpo", None, Some(Assignee::Human))
        );
        let patch: AgentTaskPatch = serde_json::from_value(
            serde_json::json!({ "id": t.id, "repo": "back", "assignee": null }),
        )
        .unwrap();
        let d = f.tracker.update_task(&f.caller, patch).unwrap();
        assert_eq!(
            (d.repo.map(|r| r.name), d.assignee),
            (Some("back".to_string()), None)
        );
    }

    #[test]
    fn agents_cannot_mark_done_but_can_review_or_discard() {
        let f = tracker_fx();
        let t = task(&f, "t", None);
        assert_eq!(
            f.tracker
                .set_task_status(&f.caller, &t.id, TaskStatus::Done),
            Err(CoreError::Validation(DONE_BY_HUMAN.into()))
        );
        assert_eq!(
            DONE_BY_HUMAN,
            "Solo una persona puede marcar una tarea como hecha: déjala en review."
        );
        let review = f
            .tracker
            .set_task_status(&f.caller, &t.id, TaskStatus::Review);
        assert_eq!(review.unwrap().status, TaskStatus::Review);
        let discarded = f
            .tracker
            .set_task_status(&f.caller, &t.id, TaskStatus::WontFix);
        assert_eq!(discarded.unwrap().status, TaskStatus::WontFix);
    }

    #[test]
    fn dependencies_keep_the_blocking_and_cycle_rules() {
        let f = tracker_fx();
        let a = task(&f, "a", None);
        let b = task(&f, "b", None);
        let d = f.tracker.add_dependency(&f.caller, &b.id, &a.id).unwrap();
        assert_eq!(d.blocked_by, vec![a.id]);
        assert_eq!(
            f.tracker
                .set_task_status(&f.caller, &b.id, TaskStatus::InProgress),
            Err(CoreError::Validation("bloqueada por: a".into()))
        );
        assert_eq!(
            f.tracker.add_dependency(&f.caller, &a.id, &b.id),
            Err(CoreError::Validation(
                "esa dependencia formaría un ciclo".into()
            ))
        );
        let d = f
            .tracker
            .remove_dependency(&f.caller, &b.id, &a.id)
            .unwrap();
        assert!(d.depends_on.is_empty());
    }

    #[test]
    fn writes_never_reach_other_projects() {
        let f = tracker_fx();
        let mine = task(&f, "mía", None);
        let other = other_project(&f);
        let x = f
            .tasks
            .create_task(NewTask {
                project_id: other.id,
                milestone_id: None,
                title: "ajena".into(),
                body: String::new(),
                repo_id: None,
            })
            .unwrap();
        let nf = || Err::<TaskDetail, _>(CoreError::NotFound(format!("tarea {}", x.id)));
        assert_eq!(
            f.tracker
                .set_task_status(&f.caller, &x.id, TaskStatus::Review),
            nf()
        );
        assert_eq!(f.tracker.add_dependency(&f.caller, &mine.id, &x.id), nf());
        assert_eq!(
            f.tracker.remove_dependency(&f.caller, &x.id, &mine.id),
            nf()
        );
        let patch: AgentTaskPatch =
            serde_json::from_value(serde_json::json!({ "id": x.id, "title": "mía" })).unwrap();
        assert_eq!(f.tracker.update_task(&f.caller, patch), nf());
        assert!(matches!(
            f.tracker.comment_task(&f.caller, &x.id, "hola"),
            Err(CoreError::NotFound(_))
        ));
        assert_eq!(f.tasks.get_task(&x.id).unwrap().status, TaskStatus::Backlog);
    }

    #[test]
    fn comments_and_docs_carry_the_session() {
        let f = tracker_fx();
        let t = task(&f, "t", None);
        let c = f
            .tracker
            .comment_task(&f.caller, &t.id, "análisis hecho")
            .unwrap();
        assert_eq!(
            (c.author, c.session_id),
            (Author::Agent, Some(f.caller.session_id))
        );
        let d = f
            .tracker
            .create_doc(
                &f.caller,
                AgentNewDoc {
                    title: "Spec".into(),
                    body: "v1".into(),
                    repo: Some("front".into()),
                },
            )
            .unwrap();
        assert_eq!(
            (d.created_by_session, d.repo.clone().map(|r| r.name)),
            (Some(f.caller.session_id), Some("front".to_string()))
        );
        let d2 = f
            .tracker
            .update_doc(
                &f.caller,
                AgentDocPatch {
                    id: d.id,
                    title: None,
                    body: Some("v2".into()),
                },
            )
            .unwrap();
        assert_eq!((d2.title.as_str(), d2.body.as_str()), ("Spec", "v2"));
        assert!(
            f.log
                .events()
                .iter()
                .any(|e| matches!(e, DomainEvent::DocsChanged { .. }))
        );
        let other = other_project(&f);
        let x = f
            .docs
            .create(NewDoc {
                project_id: other.id,
                repo_id: None,
                title: "Ajeno".into(),
                body: String::new(),
                session_id: None,
            })
            .unwrap();
        assert_eq!(
            f.tracker.update_doc(
                &f.caller,
                AgentDocPatch {
                    id: x.id,
                    title: Some("mío".into()),
                    body: None
                }
            ),
            Err(CoreError::NotFound(format!("documento {}", x.id)))
        );
    }
}
