use std::sync::Arc;

use crate::domain::{NewProject, NewRepo, Project, ProjectId, Repo, normalize_tags};
use crate::ports::{Clock, ProjectRepo, RepoRepo};
use crate::services::check_repo_free;
use crate::{CoreError, CoreResult};

pub struct ProjectService {
    repo: Arc<dyn ProjectRepo>,
    repos: Arc<dyn RepoRepo>,
    clock: Arc<dyn Clock>,
}

impl ProjectService {
    pub fn new(
        repo: Arc<dyn ProjectRepo>,
        repos: Arc<dyn RepoRepo>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { repo, repos, clock }
    }

    /// Crea el proyecto y su primer repo (`input.path`, con el nombre de la carpeta).
    pub fn create(&self, input: NewProject) -> CoreResult<Project> {
        let path = input.path.clone();
        let project = Project::create(input, self.clock.now())?;
        let repo = Repo::create(
            NewRepo {
                project_id: project.id,
                name: String::new(),
                path,
            },
            0,
        )?;
        check_repo_free(
            self.repo.as_ref(),
            self.repos.as_ref(),
            &project.id,
            &repo.name,
            &repo.path,
            None,
        )?;
        // Dos escrituras: el proyecto primero (FK de repos).
        self.repo.insert(&project)?;
        self.repos.insert(&repo)?;
        Ok(project)
    }

    /// Nombre, agente por defecto y etiquetas. Las rutas viven en los repos.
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
        self.repo.update(&project)?;
        Ok(project)
    }

    /// Si las sesiones en un repo concreto también ven los demás repos.
    pub fn set_see_all_repos(&self, id: &ProjectId, value: bool) -> CoreResult<Project> {
        let mut project = self.get(id)?;
        project.agents_see_all_repos = value;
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeClock, InMemoryProjectRepo, InMemoryRepoRepo};
    use chrono::Utc;
    use std::path::PathBuf;

    fn service() -> (ProjectService, Arc<InMemoryRepoRepo>) {
        let repos = Arc::new(InMemoryRepoRepo::default());
        (
            ProjectService::new(
                Arc::new(InMemoryProjectRepo::default()),
                repos.clone(),
                Arc::new(FakeClock::new(Utc::now())),
            ),
            repos,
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
    fn create_makes_first_repo_named_after_folder() {
        let (svc, repos) = service();
        let p = svc.create(input("A", "carpeta-a")).unwrap();
        let list = repos.list(&p.id, false).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "carpeta-a");
        assert_eq!(list[0].position, 0);
        assert_eq!(list[0].path, std::env::temp_dir().join("carpeta-a"));
    }

    #[test]
    fn duplicate_path_with_trailing_separator_is_rejected() {
        let (svc, _) = service();
        svc.create(input("A", "same")).unwrap();
        let mut dup = input("B", "same");
        dup.path = PathBuf::from(format!(
            "{}{}",
            dup.path.display(),
            std::path::MAIN_SEPARATOR
        ));
        assert!(matches!(svc.create(dup), Err(CoreError::Validation(_))));
        assert_eq!(svc.list(false).unwrap().len(), 1, "no guarda el proyecto");
    }

    #[test]
    fn relative_path_rejected_on_create() {
        let (svc, _) = service();
        let mut i = input("A", "x");
        i.path = PathBuf::from("rel");
        assert!(
            matches!(svc.create(i), Err(CoreError::Validation(m)) if m.starts_with("la ruta del repo debe ser absoluta"))
        );
    }

    #[test]
    fn set_see_all_repos_persists() {
        let (svc, _) = service();
        let p = svc.create(input("A", "x")).unwrap();
        assert!(!p.agents_see_all_repos);
        assert!(
            svc.set_see_all_repos(&p.id, true)
                .unwrap()
                .agents_see_all_repos
        );
        assert!(svc.get(&p.id).unwrap().agents_see_all_repos);
    }

    #[test]
    fn create_persists_and_lists() {
        let (svc, _) = service();
        let p = svc.create(input("Beta", "b")).unwrap();
        svc.create(input("alpha", "a")).unwrap();
        let names: Vec<String> = svc
            .list(false)
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(names, vec!["alpha", "Beta"]);
        assert_eq!(svc.get(&p.id).unwrap(), p);
    }

    #[test]
    fn duplicate_active_path_rejected() {
        let (svc, _) = service();
        svc.create(input("A", "same")).unwrap();
        assert!(matches!(
            svc.create(input("B", "same")),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn archived_path_can_be_reused() {
        let (svc, _) = service();
        let a = svc.create(input("A", "same")).unwrap();
        svc.archive(&a.id).unwrap();
        assert!(svc.create(input("B", "same")).is_ok());
    }

    #[test]
    fn update_keeps_created_at_and_validates() {
        let (svc, _) = service();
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
        let (svc, _) = service();
        let p = Project::create(input("A", "a"), Utc::now()).unwrap();
        assert!(matches!(svc.update(p), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn update_normalizes_tags() {
        let (svc, _) = service();
        let mut p = svc.create(input("A", "a")).unwrap();
        p.tags = vec![" Web".into(), "web".into()];
        assert_eq!(svc.update(p).unwrap().tags, vec!["web"]);
    }

    #[test]
    fn archive_hides_from_default_list() {
        let (svc, _) = service();
        let p = svc.create(input("A", "a")).unwrap();
        svc.archive(&p.id).unwrap();
        assert!(svc.list(false).unwrap().is_empty());
        assert_eq!(svc.list(true).unwrap().len(), 1);
    }
}
