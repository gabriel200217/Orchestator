//! Fachada del tracker para agentes: lo que una sesión puede leer y escribir por MCP.
//! Reglas: solo el proyecto de la sesión, nunca `done` y nunca borrar.
use std::sync::Arc;

use crate::domain::{
    Doc, DocId, DocListItem, DocOut, MilestoneId, MilestoneRef, ProjectRef, ProjectTasks, Repo,
    RepoId, RepoInfo, RepoRef, StepRef, TaskDetail, TaskFilter, TaskId, TaskSummary,
    TrackerContext,
};
use crate::ports::{AgentCaller, Clock, ProjectRepo, RepoRepo, StepRepo};
use crate::services::{DocService, TaskService};
use crate::{CoreError, CoreResult};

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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        Author, NewDoc, NewMilestone, NewProject, NewTask, Project, Task, TaskPatch, TaskStatus,
        instantiate_pipeline,
    };
    use crate::testing::{TrackerFx, tracker_fx};
    use chrono::Utc;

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
}
