use std::path::Path;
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
            .any(|p| p.id != project.id && same_path(&p.path, &project.path));
        if taken {
            return Err(CoreError::Validation(format!(
                "ya existe un proyecto activo en {}",
                project.path.display()
            )));
        }
        Ok(())
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeClock, InMemoryProjectRepo};
    use chrono::Utc;
    use std::path::{Path, PathBuf};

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
        assert!(same_path(
            Path::new(r"E:\Orchestator"),
            Path::new(r"e:\orchestator\")
        ));
        assert!(same_path(Path::new(r"E:\a\b"), Path::new("E:/a/b")));
    }

    #[test]
    fn duplicate_path_with_trailing_separator_is_rejected() {
        let svc = service();
        svc.create(input("A", "same")).unwrap();
        let mut dup = input("B", "same");
        dup.path = PathBuf::from(format!(
            "{}{}",
            dup.path.display(),
            std::path::MAIN_SEPARATOR
        ));
        assert!(matches!(svc.create(dup), Err(CoreError::Validation(_))));
    }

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
        let svc = service();
        svc.create(input("A", "same")).unwrap();
        assert!(matches!(
            svc.create(input("B", "same")),
            Err(CoreError::Validation(_))
        ));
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
