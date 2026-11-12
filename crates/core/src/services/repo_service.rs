//! Repos de un proyecto: alta, renombrar, ordenar, archivar y recuperar.
use std::path::Path;
use std::sync::Arc;

use crate::domain::{
    ArchiveImpact, NewRepo, ProjectId, Repo, RepoId, Session, clean_repo_name, paths_overlap,
    same_path,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{ProjectRepo, RepoRepo, StepRepo, TaskRepo};
use crate::services::Direction;
use crate::{CoreError, CoreResult};

/// Cuenta las terminales vivas abiertas en un repo (lo implementa `SessionService`).
pub trait LiveSessionCounter: Send + Sync {
    fn live_in_repo(&self, repo_id: &RepoId) -> usize;
}

pub struct RepoDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub repos: Arc<dyn RepoRepo>,
    pub tasks: Arc<dyn TaskRepo>,
    pub steps: Arc<dyn StepRepo>,
    pub live: Arc<dyn LiveSessionCounter>,
    pub events: Arc<EventBus>,
}

pub struct RepoService {
    deps: RepoDeps,
}

impl RepoService {
    pub fn new(deps: RepoDeps) -> Self {
        Self { deps }
    }

    fn repo(&self, id: &RepoId) -> CoreResult<Repo> {
        self.deps
            .repos
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("repo {id}")))
    }

    fn check(
        &self,
        project_id: &ProjectId,
        name: &str,
        path: &Path,
        except: Option<&RepoId>,
    ) -> CoreResult<()> {
        check_repo_free(
            self.deps.projects.as_ref(),
            self.deps.repos.as_ref(),
            project_id,
            name,
            path,
            except,
        )
    }

    pub fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>> {
        self.deps.repos.list(project_id, include_archived)
    }

    pub fn add(&self, input: NewRepo) -> CoreResult<Repo> {
        self.deps
            .projects
            .get(&input.project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", input.project_id)))?;
        let position = self
            .deps
            .repos
            .list(&input.project_id, true)?
            .last()
            .map_or(0, |r| r.position + 1);
        let repo = Repo::create(input, position)?;
        self.check(&repo.project_id, &repo.name, &repo.path, None)?;
        self.deps.repos.insert(&repo)?;
        Ok(repo)
    }

    pub fn rename(&self, id: &RepoId, name: &str) -> CoreResult<Repo> {
        let mut repo = self.repo(id)?;
        if name.trim().is_empty() {
            return Err(CoreError::Validation(
                "el nombre del repo no puede estar vacío".into(),
            ));
        }
        repo.name = clean_repo_name(name, &repo.path)?;
        if !repo.archived {
            self.check(&repo.project_id, &repo.name, &repo.path, Some(id))?;
        }
        self.deps.repos.update(&repo)?;
        Ok(repo)
    }

    /// Intercambia el repo con su vecino activo. En los extremos no hace nada.
    pub fn move_repo(&self, id: &RepoId, dir: Direction) -> CoreResult<()> {
        let repo = self.repo(id)?;
        let active = self.deps.repos.list(&repo.project_id, false)?;
        let Some(idx) = active.iter().position(|r| r.id == *id) else {
            return Ok(());
        };
        let other = match dir {
            Direction::Up => idx.checked_sub(1),
            Direction::Down => (idx + 1 < active.len()).then_some(idx + 1),
        };
        if let Some(o) = other {
            self.deps.repos.swap_positions(id, &active[o].id)?;
        }
        Ok(())
    }

    pub fn archive_impact(&self, id: &RepoId) -> CoreResult<ArchiveImpact> {
        let repo = self.repo(id)?;
        let open_tasks = self
            .deps
            .tasks
            .list_by_project(&repo.project_id)?
            .iter()
            .filter(|t| t.repo_id == Some(*id) && !t.status.is_closed())
            .count();
        let open_steps = self
            .deps
            .steps
            .list(&repo.project_id)?
            .iter()
            .filter(|s| s.repo_id == Some(*id) && !s.status.unblocks())
            .count();
        Ok(ArchiveImpact {
            open_tasks,
            open_steps,
            live_sessions: self.deps.live.live_in_repo(id),
        })
    }

    /// Archiva el repo. Sus tareas y pasos abiertos pasan a "sin repo"; si algo
    /// falla a medias, el repo sigue activo y solo se perdió esa asignación.
    pub fn archive(&self, id: &RepoId) -> CoreResult<()> {
        let mut repo = self.repo(id)?;
        if repo.archived {
            return Ok(());
        }
        if self.deps.repos.list(&repo.project_id, false)?.len() <= 1 {
            return Err(CoreError::Validation(
                "no se puede quitar el último repo del proyecto".into(),
            ));
        }
        let live = self.deps.live.live_in_repo(id);
        if live > 0 {
            return Err(CoreError::Validation(format!(
                "el repo '{}' tiene {live} terminal(es) abierta(s): ciérralas antes",
                repo.name
            )));
        }
        let mut tasks_changed = false;
        for mut t in self.deps.tasks.list_by_project(&repo.project_id)? {
            if t.repo_id == Some(*id) && !t.status.is_closed() {
                t.repo_id = None;
                self.deps.tasks.update(&t)?;
                tasks_changed = true;
            }
        }
        let mut steps_changed = false;
        for mut s in self.deps.steps.list(&repo.project_id)? {
            if s.repo_id == Some(*id) && !s.status.unblocks() {
                s.repo_id = None;
                self.deps.steps.update(&s)?;
                steps_changed = true;
            }
        }
        repo.archived = true;
        self.deps.repos.update(&repo)?;
        let project_id = repo.project_id;
        if tasks_changed {
            self.deps
                .events
                .publish(&DomainEvent::TasksChanged { project_id });
        }
        if steps_changed {
            self.deps
                .events
                .publish(&DomainEvent::StepsChanged { project_id });
        }
        Ok(())
    }

    /// Recupera un repo archivado: vuelve a comprobar nombre y ruta y queda al final.
    pub fn restore(&self, id: &RepoId) -> CoreResult<Repo> {
        let mut repo = self.repo(id)?;
        if !repo.archived {
            return Ok(repo);
        }
        self.check(&repo.project_id, &repo.name, &repo.path, Some(id))?;
        repo.position = self
            .deps
            .repos
            .list(&repo.project_id, true)?
            .iter()
            .map(|r| r.position)
            .max()
            .map_or(0, |p| p + 1);
        repo.archived = false;
        self.deps.repos.update(&repo)?;
        Ok(repo)
    }
}

/// Valida nombre y ruta frente a los repos activos de proyectos no archivados.
/// `except` = el repo que se edita.
pub fn check_repo_free(
    projects: &dyn ProjectRepo,
    repos: &dyn RepoRepo,
    project_id: &ProjectId,
    name: &str,
    path: &Path,
    except: Option<&RepoId>,
) -> CoreResult<()> {
    let active_projects = projects.list(false)?;
    let project_name = |pid: &ProjectId| {
        active_projects
            .iter()
            .find(|p| p.id == *pid)
            .map(|p| p.name.clone())
    };
    for other in repos.list_all_active()? {
        if Some(&other.id) == except {
            continue;
        }
        let Some(pname) = project_name(&other.project_id) else {
            continue; // proyecto archivado
        };
        if other.project_id == *project_id && other.name.to_lowercase() == name.to_lowercase() {
            return Err(CoreError::Validation(format!(
                "ya hay un repo llamado '{name}' en el proyecto"
            )));
        }
        if same_path(&other.path, path) {
            return Err(CoreError::Validation(format!(
                "la ruta {} ya está en el repo '{}' del proyecto '{pname}'",
                path.display(),
                other.name
            )));
        }
        if paths_overlap(&other.path, path) {
            return Err(CoreError::Validation(format!(
                "la ruta {} se solapa con el repo '{}' del proyecto '{pname}'",
                path.display(),
                other.name
            )));
        }
    }
    Ok(())
}

/// Un repo que se puede asignar a una tarea o un paso: existe, es del proyecto y no
/// está archivado. `None` (todo el proyecto) siempre vale.
pub fn check_assignable_repo(
    repos: &dyn RepoRepo,
    project_id: &ProjectId,
    repo_id: Option<RepoId>,
) -> CoreResult<()> {
    let Some(id) = repo_id else {
        return Ok(());
    };
    let repo = repos
        .get(&id)?
        .ok_or_else(|| CoreError::NotFound(format!("repo {id}")))?;
    if repo.project_id != *project_id {
        return Err(CoreError::Validation("el repo es de otro proyecto".into()));
    }
    if repo.archived {
        return Err(CoreError::Validation(format!(
            "el repo '{}' está archivado",
            repo.name
        )));
    }
    Ok(())
}

/// Repo usado como cwd por la sesión (el primero activo si no lo guardó).
pub fn session_repo(repos: &dyn RepoRepo, s: &Session) -> CoreResult<Option<Repo>> {
    if let Some(id) = s.repo_id {
        return repos.get(&id);
    }
    Ok(repos.list(&s.project_id, false)?.into_iter().next())
}

/// Repos que ve la sesión: el suyo, o todos los activos si `all_repos`.
pub fn visible_repos(repos: &dyn RepoRepo, s: &Session) -> CoreResult<Vec<Repo>> {
    let own = session_repo(repos, s)?;
    if !s.all_repos {
        return Ok(own.into_iter().collect());
    }
    let mut all = repos.list(&s.project_id, false)?;
    if let Some(own) = own
        && !all.iter().any(|r| r.id == own.id)
    {
        all.insert(0, own);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        NewProject, NewTask, Project, Step, Task, TaskStatus, instantiate_pipeline,
    };
    use crate::testing::*;
    use chrono::Utc;
    use std::path::PathBuf;

    struct Fx {
        svc: RepoService,
        projects: Arc<InMemoryProjectRepo>,
        repos: Arc<InMemoryRepoRepo>,
        tasks: Arc<InMemoryTaskStore>,
        steps: Arc<InMemoryStepRepo>,
        project: Project,
        first: Repo,
    }

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join("orch-8b").join(name)
    }

    fn new_project(name: &str, dir: &str) -> Project {
        Project::create(
            NewProject {
                name: name.into(),
                path: tmp(dir),
                default_agent: "shell".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap()
    }

    fn fx_with_live(live: usize) -> Fx {
        let projects = Arc::new(InMemoryProjectRepo::default());
        let repos = Arc::new(InMemoryRepoRepo::default());
        let tasks = Arc::new(InMemoryTaskStore::default());
        let steps = Arc::new(InMemoryStepRepo::default());
        let project = new_project("P", "back");
        projects.insert(&project).unwrap();
        let first = seed_repo(repos.as_ref(), project.id, "back", tmp("back"));
        let svc = RepoService::new(RepoDeps {
            projects: projects.clone(),
            repos: repos.clone(),
            tasks: tasks.clone(),
            steps: steps.clone(),
            live: Arc::new(FixedLive(live)),
            events: Arc::new(EventBus::new()),
        });
        Fx {
            svc,
            projects,
            repos,
            tasks,
            steps,
            project,
            first,
        }
    }

    fn fx() -> Fx {
        fx_with_live(0)
    }

    fn add(f: &Fx, name: &str, path: PathBuf) -> CoreResult<Repo> {
        f.svc.add(NewRepo {
            project_id: f.project.id,
            name: name.into(),
            path,
        })
    }

    fn msg(r: CoreResult<impl std::fmt::Debug>) -> String {
        match r {
            Err(CoreError::Validation(m)) => m,
            other => panic!("se esperaba Validation, llegó {other:?}"),
        }
    }

    #[test]
    fn add_goes_last_with_default_name() {
        let f = fx();
        let r = add(&f, "", tmp("front")).unwrap();
        assert_eq!(r.name, "front");
        assert_eq!(r.position, f.first.position + 1);
    }

    #[test]
    fn add_to_unknown_project_is_not_found() {
        let f = fx();
        let err = f
            .svc
            .add(NewRepo {
                project_id: ProjectId::new(),
                name: "x".into(),
                path: tmp("x"),
            })
            .unwrap_err();
        assert!(matches!(err, CoreError::NotFound(_)));
    }

    #[test]
    fn duplicate_name_is_case_insensitive() {
        let f = fx();
        assert_eq!(
            msg(add(&f, "BACK", tmp("otro"))),
            "ya hay un repo llamado 'BACK' en el proyecto"
        );
    }

    #[test]
    fn same_or_nested_path_rejected_even_in_other_project() {
        let f = fx();
        let other = new_project("Q", "q");
        f.projects.insert(&other).unwrap();
        let same = f.svc.add(NewRepo {
            project_id: other.id,
            name: "x".into(),
            path: tmp("back"),
        });
        assert!(msg(same).contains("ya está en el repo 'back' del proyecto 'P'"));
        let nested = add(&f, "sub", tmp("back").join("sub"));
        assert!(msg(nested).contains("se solapa con el repo 'back' del proyecto 'P'"));
        let parent = f.svc.add(NewRepo {
            project_id: other.id,
            name: "raiz".into(),
            path: tmp(""),
        });
        assert!(msg(parent).contains("se solapa con el repo 'back' del proyecto 'P'"));
    }

    #[test]
    fn siblings_allowed_and_archived_project_ignored() {
        let f = fx();
        assert!(add(&f, "front", tmp("front")).is_ok());
        let mut archived = new_project("Viejo", "viejo");
        archived.archived = true;
        f.projects.insert(&archived).unwrap();
        seed_repo(f.repos.as_ref(), archived.id, "v", tmp("viejo"));
        assert!(add(&f, "viejo", tmp("viejo")).is_ok());
    }

    #[test]
    fn rename_checks_name_but_not_itself() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        assert_eq!(f.svc.rename(&f.first.id, " Back ").unwrap().name, "Back");
        assert_eq!(
            msg(f.svc.rename(&front.id, "back")),
            "ya hay un repo llamado 'back' en el proyecto"
        );
        assert_eq!(
            msg(f.svc.rename(&front.id, "  ")),
            "el nombre del repo no puede estar vacío"
        );
    }

    #[test]
    fn move_swaps_with_neighbour_and_is_noop_at_edges() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        f.svc.move_repo(&f.first.id, Direction::Up).unwrap();
        f.svc.move_repo(&front.id, Direction::Down).unwrap();
        f.svc.move_repo(&front.id, Direction::Up).unwrap();
        let names: Vec<String> = f
            .svc
            .list(&f.project.id, false)
            .unwrap()
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, vec!["front", "back"]);
    }

    #[test]
    fn cannot_archive_last_repo() {
        let f = fx();
        assert_eq!(
            msg(f.svc.archive(&f.first.id)),
            "no se puede quitar el último repo del proyecto"
        );
    }

    #[test]
    fn cannot_archive_with_live_terminals() {
        let f = fx_with_live(2);
        add(&f, "front", tmp("front")).unwrap();
        assert_eq!(
            msg(f.svc.archive(&f.first.id)),
            "el repo 'back' tiene 2 terminal(es) abierta(s): ciérralas antes"
        );
        assert_eq!(f.svc.archive_impact(&f.first.id).unwrap().live_sessions, 2);
    }

    #[test]
    fn archive_moves_open_tasks_and_steps_to_no_repo() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        let now = Utc::now();
        let new = |title: &str| NewTask {
            project_id: f.project.id,
            milestone_id: None,
            title: title.into(),
            body: String::new(),
            repo_id: Some(front.id),
        };
        let open = Task::create(new("abierta"), 0, now).unwrap();
        let mut done = Task::create(new("hecha"), 1, now).unwrap();
        done.status = TaskStatus::Done;
        TaskRepo::insert(f.tasks.as_ref(), &open).unwrap();
        TaskRepo::insert(f.tasks.as_ref(), &done).unwrap();
        let (mut steps, deps): (Vec<Step>, _) = instantiate_pipeline(f.project.id, false, now);
        steps[0].repo_id = Some(front.id);
        f.steps.insert_pipeline(&steps, &deps).unwrap();

        let impact = f.svc.archive_impact(&front.id).unwrap();
        assert_eq!(
            impact,
            ArchiveImpact {
                open_tasks: 1,
                open_steps: 1,
                live_sessions: 0
            }
        );

        f.svc.archive(&front.id).unwrap();
        assert!(f.repos.get(&front.id).unwrap().unwrap().archived);
        assert_eq!(
            TaskRepo::get(f.tasks.as_ref(), &open.id)
                .unwrap()
                .unwrap()
                .repo_id,
            None
        );
        assert_eq!(
            TaskRepo::get(f.tasks.as_ref(), &done.id)
                .unwrap()
                .unwrap()
                .repo_id,
            Some(front.id)
        );
        assert_eq!(f.steps.get(&steps[0].id).unwrap().unwrap().repo_id, None);
    }

    #[test]
    fn archive_publishes_changes_only_when_something_moved() {
        let f = fx();
        let log = EventLog::default();
        log.attach(&f.svc.deps.events);
        let front = add(&f, "front", tmp("front")).unwrap();
        f.svc.archive(&front.id).unwrap();
        assert!(log.events().is_empty());
    }

    #[test]
    fn restore_rechecks_and_goes_last() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        f.svc.archive(&front.id).unwrap();
        add(&f, "front", tmp("front2")).unwrap();
        assert_eq!(
            msg(f.svc.restore(&front.id)),
            "ya hay un repo llamado 'front' en el proyecto"
        );
        f.svc.rename(&front.id, "front-viejo").unwrap();
        let r = f.svc.restore(&front.id).unwrap();
        assert!(!r.archived);
        // back 0, front 1 (archivado), front2 2 → vuelve al final.
        assert_eq!(r.position, 3);
    }

    #[test]
    fn visible_repos_follow_all_repos_flag() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        let mut s = Session::start(f.project.id, "shell".into(), Utc::now());
        assert_eq!(
            session_repo(f.repos.as_ref(), &s).unwrap().unwrap().id,
            f.first.id
        );
        s.repo_id = Some(front.id);
        assert_eq!(visible_repos(f.repos.as_ref(), &s).unwrap().len(), 1);
        s.all_repos = true;
        assert_eq!(visible_repos(f.repos.as_ref(), &s).unwrap().len(), 2);
    }
}
