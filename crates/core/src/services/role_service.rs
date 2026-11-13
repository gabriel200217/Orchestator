//! Instrucciones de los roles por proyecto: las del catálogo o las que editó el usuario.
use std::sync::Arc;

use crate::domain::{
    ProjectId, ROLES, RoleDef, RoleKey, RolePrompt, RoleView, clean_role_body,
    compose_system_prompt, role_def,
};
use crate::ports::{Clock, ProjectRepo, RolePromptRepo, RoleSource};
use crate::{CoreError, CoreResult};

pub struct RoleDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub prompts: Arc<dyn RolePromptRepo>,
    pub clock: Arc<dyn Clock>,
}

pub struct RoleService {
    deps: RoleDeps,
}

impl RoleService {
    pub fn new(deps: RoleDeps) -> Self {
        Self { deps }
    }

    fn ensure_project(&self, id: &ProjectId) -> CoreResult<()> {
        self.deps
            .projects
            .get(id)?
            .map(|_| ())
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {id}")))
    }

    fn view(&self, project_id: &ProjectId, def: &RoleDef) -> CoreResult<RoleView> {
        let custom = self.deps.prompts.get(project_id, def.key)?;
        Ok(RoleView {
            key: def.key,
            title: def.title.into(),
            source: def.source.into(),
            initial_prompt: def.initial_prompt.into(),
            customized: custom.is_some(),
            body: custom.map_or_else(|| def.body.to_string(), |c| c.body),
        })
    }

    /// Los 8 roles, en el orden del catálogo.
    pub fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<RoleView>> {
        self.ensure_project(project_id)?;
        ROLES.iter().map(|d| self.view(project_id, d)).collect()
    }

    pub fn get(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<RoleView> {
        self.ensure_project(project_id)?;
        self.view(project_id, role_def(role))
    }

    pub fn set_body(
        &self,
        project_id: &ProjectId,
        role: RoleKey,
        body: &str,
    ) -> CoreResult<RoleView> {
        self.ensure_project(project_id)?;
        let body = clean_role_body(body)?;
        self.deps.prompts.set(&RolePrompt {
            project_id: *project_id,
            role,
            body,
            updated_at: self.deps.clock.now(),
        })?;
        self.view(project_id, role_def(role))
    }

    /// Vuelve a las instrucciones del catálogo.
    pub fn reset(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<RoleView> {
        self.ensure_project(project_id)?;
        self.deps.prompts.delete(project_id, role)?;
        self.view(project_id, role_def(role))
    }
}

impl RoleSource for RoleService {
    fn system_prompt(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<String> {
        Ok(compose_system_prompt(&self.get(project_id, role)?.body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{COMMON_RULES, NewProject, Project};
    use crate::testing::{FakeClock, InMemoryProjectRepo, InMemoryRolePromptRepo};
    use chrono::{DateTime, Utc};

    struct Fx {
        svc: RoleService,
        pid: ProjectId,
        other: ProjectId,
    }

    fn fx() -> Fx {
        let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let projects = Arc::new(InMemoryProjectRepo::default());
        let new = |name: &str| {
            Project::create(
                NewProject {
                    name: name.into(),
                    path: std::env::temp_dir(),
                    default_agent: "shell".into(),
                    tags: vec![],
                },
                now,
            )
            .unwrap()
        };
        let (p, q) = (new("Demo"), new("Otro"));
        projects.insert(&p).unwrap();
        projects.insert(&q).unwrap();
        Fx {
            svc: RoleService::new(RoleDeps {
                projects,
                prompts: Arc::new(InMemoryRolePromptRepo::default()),
                clock: Arc::new(FakeClock::new(now)),
            }),
            pid: p.id,
            other: q.id,
        }
    }

    #[test]
    fn defaults_come_from_the_catalog() {
        let f = fx();
        let list = f.svc.list(&f.pid).unwrap();
        assert_eq!(list.len(), 8);
        for (view, def) in list.iter().zip(ROLES.iter()) {
            assert_eq!((view.key, view.title.as_str()), (def.key, def.title));
            assert_eq!(view.body, def.body);
            assert_eq!(view.initial_prompt, def.initial_prompt);
            assert!(!view.customized);
        }
        assert!(matches!(
            f.svc.list(&ProjectId::new()),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn set_body_overrides_per_project_and_reset_restores() {
        let f = fx();
        let v = f
            .svc
            .set_body(&f.pid, RoleKey::Spec, "  Nuevo texto  ")
            .unwrap();
        assert_eq!((v.body.as_str(), v.customized), ("Nuevo texto", true));
        assert_eq!(f.svc.get(&f.pid, RoleKey::Spec).unwrap(), v);
        let customized: Vec<RoleKey> = f
            .svc
            .list(&f.pid)
            .unwrap()
            .into_iter()
            .filter(|r| r.customized)
            .map(|r| r.key)
            .collect();
        assert_eq!(customized, vec![RoleKey::Spec]);
        assert!(!f.svc.get(&f.other, RoleKey::Spec).unwrap().customized);
        let back = f.svc.reset(&f.pid, RoleKey::Spec).unwrap();
        assert_eq!(
            (back.body.as_str(), back.customized),
            (role_def(RoleKey::Spec).body, false)
        );
        assert!(f.svc.reset(&f.pid, RoleKey::Spec).is_ok());
    }

    #[test]
    fn set_body_validates() {
        let f = fx();
        assert_eq!(
            f.svc.set_body(&f.pid, RoleKey::Pr, " \n "),
            Err(CoreError::Validation(
                "las instrucciones del rol no pueden estar vacías".into()
            ))
        );
        assert!(matches!(
            f.svc.set_body(&ProjectId::new(), RoleKey::Pr, "x"),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn the_system_prompt_is_the_common_rules_plus_the_body() {
        let f = fx();
        assert_eq!(
            f.svc.system_prompt(&f.pid, RoleKey::Triage).unwrap(),
            compose_system_prompt(role_def(RoleKey::Triage).body)
        );
        f.svc.set_body(&f.pid, RoleKey::Triage, "Mío").unwrap();
        let p = f.svc.system_prompt(&f.pid, RoleKey::Triage).unwrap();
        assert!(p.starts_with(COMMON_RULES.trim_end()) && p.ends_with("\n\nMío"));
    }
}
