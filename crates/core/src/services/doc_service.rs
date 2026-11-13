//! Casos de uso de los documentos del proyecto.
use std::sync::Arc;

use crate::domain::{Doc, DocId, DocSummary, NewDoc, ProjectId, check_doc_body, clean_doc_title};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, DocRepo, ProjectRepo, RepoRepo};
use crate::services::check_assignable_repo;
use crate::{CoreError, CoreResult};

pub struct DocDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub docs: Arc<dyn DocRepo>,
    pub repos: Arc<dyn RepoRepo>,
    pub clock: Arc<dyn Clock>,
    pub events: Arc<EventBus>,
}

pub struct DocService {
    deps: DocDeps,
}

impl DocService {
    pub fn new(deps: DocDeps) -> Self {
        Self { deps }
    }

    fn changed(&self, project_id: ProjectId) {
        self.deps
            .events
            .publish(&DomainEvent::DocsChanged { project_id });
    }

    pub fn create(&self, input: NewDoc) -> CoreResult<Doc> {
        self.deps
            .projects
            .get(&input.project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", input.project_id)))?;
        check_assignable_repo(self.deps.repos.as_ref(), &input.project_id, input.repo_id)?;
        let d = Doc::create(input, self.deps.clock.now())?;
        self.deps.docs.insert(&d)?;
        self.changed(d.project_id);
        Ok(d)
    }

    /// Solo cambia lo que se pasa; siempre mueve `updated_at`.
    pub fn update(
        &self,
        id: &DocId,
        title: Option<String>,
        body: Option<String>,
    ) -> CoreResult<Doc> {
        let mut d = self.get(id)?;
        if let Some(t) = title {
            d.title = clean_doc_title(&t)?;
        }
        if let Some(b) = body {
            check_doc_body(&b)?;
            d.body = b;
        }
        d.updated_at = self.deps.clock.now();
        self.deps.docs.update(&d)?;
        self.changed(d.project_id);
        Ok(d)
    }

    pub fn get(&self, id: &DocId) -> CoreResult<Doc> {
        self.deps
            .docs
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("documento {id}")))
    }

    pub fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<DocSummary>> {
        self.deps.docs.list_for_project(project_id)
    }

    pub fn delete(&self, id: &DocId) -> CoreResult<()> {
        let d = self.get(id)?;
        self.deps.docs.delete(id)?;
        self.changed(d.project_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project};
    use crate::events::DomainEvent;
    use crate::testing::{
        EventLog, FakeClock, InMemoryDocRepo, InMemoryProjectRepo, InMemoryRepoRepo, seed_repo,
    };
    use chrono::{DateTime, Utc};

    struct Fx {
        svc: DocService,
        clock: Arc<FakeClock>,
        log: EventLog,
        project: Project,
        repos: Arc<InMemoryRepoRepo>,
    }

    fn fx() -> Fx {
        let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock = Arc::new(FakeClock::new(now));
        let projects = Arc::new(InMemoryProjectRepo::default());
        let project = Project::create(
            NewProject {
                name: "Demo".into(),
                path: std::env::temp_dir(),
                default_agent: "shell".into(),
                tags: vec![],
            },
            now,
        )
        .unwrap();
        projects.insert(&project).unwrap();
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        let repos = Arc::new(InMemoryRepoRepo::default());
        Fx {
            svc: DocService::new(DocDeps {
                projects,
                docs: Arc::new(InMemoryDocRepo::default()),
                repos: repos.clone(),
                clock: clock.clone(),
                events,
            }),
            clock,
            log,
            project,
            repos,
        }
    }

    fn new_doc(f: &Fx, title: &str) -> NewDoc {
        NewDoc {
            project_id: f.project.id,
            repo_id: None,
            title: title.into(),
            body: "texto".into(),
            session_id: None,
        }
    }

    fn changed(f: &Fx) -> usize {
        f.log
            .events()
            .iter()
            .filter(|e| matches!(e, DomainEvent::DocsChanged { .. }))
            .count()
    }

    #[test]
    fn create_validates_and_publishes() {
        let f = fx();
        let d = f.svc.create(new_doc(&f, " Spec ")).unwrap();
        assert_eq!(d.title, "Spec");
        assert_eq!(f.svc.get(&d.id).unwrap(), d);
        assert_eq!(changed(&f), 1);
        assert_eq!(
            f.svc.create(new_doc(&f, " ")),
            Err(CoreError::Validation(
                "el título del documento no puede estar vacío".into()
            ))
        );
        let ghost = NewDoc {
            project_id: ProjectId::new(),
            ..new_doc(&f, "x")
        };
        assert!(matches!(f.svc.create(ghost), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn archived_or_foreign_repos_are_rejected() {
        let f = fx();
        let mut r = seed_repo(
            f.repos.as_ref(),
            f.project.id,
            "front",
            std::env::temp_dir(),
        );
        let ok = NewDoc {
            repo_id: Some(r.id),
            ..new_doc(&f, "a")
        };
        assert!(f.svc.create(ok.clone()).is_ok());
        r.archived = true;
        f.repos.update(&r).unwrap();
        assert!(matches!(f.svc.create(ok), Err(CoreError::Validation(_))));
    }

    #[test]
    fn update_changes_only_what_is_given_and_moves_to_the_top() {
        let f = fx();
        let a = f.svc.create(new_doc(&f, "A")).unwrap();
        f.clock.advance(5);
        let b = f.svc.create(new_doc(&f, "B")).unwrap();
        let titles = || -> Vec<String> {
            f.svc
                .list(&f.project.id)
                .unwrap()
                .into_iter()
                .map(|d| d.title)
                .collect()
        };
        assert_eq!(titles(), vec!["B", "A"]);
        f.clock.advance(5);
        let a2 = f.svc.update(&a.id, None, Some("v2".into())).unwrap();
        assert_eq!((a2.title.as_str(), a2.body.as_str()), ("A", "v2"));
        assert!(a2.updated_at > a.updated_at && a2.created_at == a.created_at);
        assert_eq!(titles(), vec!["A", "B"]);
        let b2 = f.svc.update(&b.id, Some(" B2 ".into()), None).unwrap();
        assert_eq!((b2.title.as_str(), b2.body.as_str()), ("B2", "texto"));
        assert!(matches!(
            f.svc.update(&b.id, Some("".into()), None),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn delete_and_missing_docs() {
        let f = fx();
        let d = f.svc.create(new_doc(&f, "A")).unwrap();
        f.svc.delete(&d.id).unwrap();
        assert_eq!(changed(&f), 2);
        assert_eq!(
            f.svc.get(&d.id),
            Err(CoreError::NotFound(format!("documento {}", d.id)))
        );
        assert!(matches!(f.svc.delete(&d.id), Err(CoreError::NotFound(_))));
    }
}
