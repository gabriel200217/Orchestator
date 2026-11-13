use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};

use crate::domain::{
    LaunchPlan, ProjectId, ProjectPipeline, RepoId, RoleKey, Session, SessionId, Step, StepId,
    StepView, blocked_by, instantiate_pipeline,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, ProjectRepo, RepoRepo, StepRepo};
use crate::services::check_assignable_repo;
use crate::{CoreError, CoreResult};

pub struct StepDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub steps: Arc<dyn StepRepo>,
    pub repos: Arc<dyn RepoRepo>,
    pub clock: Arc<dyn Clock>,
    pub events: Arc<EventBus>,
}

/// Casos de uso del pipeline. Sigue a las sesiones de cada paso por el bus.
pub struct StepService {
    deps: StepDeps,
    /// Sesiones de paso cuyo `SessionEnded` llegó antes que su `SessionStarted`.
    /// El mismo lock serializa los dos manejadores de sesión.
    ended_early: Mutex<HashSet<SessionId>>,
}

impl StepService {
    pub fn new(deps: StepDeps) -> Self {
        Self {
            deps,
            ended_early: Mutex::default(),
        }
    }

    fn step(&self, id: &StepId) -> CoreResult<Step> {
        self.deps
            .steps
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("paso {id}")))
    }

    fn changed(&self, project_id: ProjectId) {
        self.deps
            .events
            .publish(&DomainEvent::StepsChanged { project_id });
    }

    pub fn pipeline(&self, project_id: &ProjectId) -> CoreResult<ProjectPipeline> {
        self.deps
            .projects
            .get(project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {project_id}")))?;
        let steps = self.deps.steps.list(project_id)?;
        let deps = self.deps.steps.deps(project_id)?;
        Ok(ProjectPipeline {
            steps: steps
                .iter()
                .map(|s| StepView {
                    blocked_by: blocked_by(s.id, &deps, &steps),
                    step: s.clone(),
                })
                .collect(),
        })
    }

    pub fn create_default(&self, project_id: &ProjectId) -> CoreResult<ProjectPipeline> {
        let project = self
            .deps
            .projects
            .get(project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {project_id}")))?;
        if project.archived {
            return Err(CoreError::Validation(format!(
                "el proyecto '{}' está archivado",
                project.name
            )));
        }
        if !self.deps.steps.list(project_id)?.is_empty() {
            return Err(CoreError::Validation(
                "el proyecto ya tiene pipeline".into(),
            ));
        }
        let (steps, deps) = instantiate_pipeline(*project_id, self.deps.clock.now());
        self.deps.steps.insert_pipeline(&steps, &deps)?;
        self.changed(*project_id);
        self.pipeline(project_id)
    }

    /// Valida que el paso se pueda lanzar. No cambia su estado: eso lo hace `SessionStarted`.
    pub fn prepare_launch(&self, id: &StepId) -> CoreResult<LaunchPlan> {
        let step = self.step(id)?;
        let steps = self.deps.steps.list(&step.project_id)?;
        let deps = self.deps.steps.deps(&step.project_id)?;
        let titles: Vec<String> = blocked_by(step.id, &deps, &steps)
            .iter()
            .filter_map(|b| steps.iter().find(|s| s.id == *b))
            .map(|s| s.title.clone())
            .collect();
        step.check_launch(&titles)?;
        Ok(LaunchPlan {
            step_id: step.id,
            project_id: step.project_id,
            agent_id: step.agent_id,
            prompt: step.prompt,
            repo_id: step.repo_id,
        })
    }

    /// Rol del paso; `session_start` lo usa para lanzar con sus instrucciones.
    pub fn role_of(&self, id: &StepId) -> CoreResult<Option<RoleKey>> {
        Ok(self.step(id)?.role)
    }

    fn mutate(
        &self,
        id: &StepId,
        change: impl FnOnce(&mut Step, DateTime<Utc>) -> CoreResult<()>,
    ) -> CoreResult<Step> {
        let mut step = self.step(id)?;
        change(&mut step, self.deps.clock.now())?;
        self.deps.steps.update(&step)?;
        self.changed(step.project_id);
        Ok(step)
    }

    /// Repo donde se lanza el paso (`None` = todo el proyecto).
    pub fn set_repo(&self, id: &StepId, repo_id: Option<RepoId>) -> CoreResult<Step> {
        let step = self.step(id)?;
        check_assignable_repo(self.deps.repos.as_ref(), &step.project_id, repo_id)?;
        self.mutate(id, |s, now| {
            s.repo_id = repo_id;
            s.updated_at = now;
            Ok(())
        })
    }

    pub fn set_prompt(&self, id: &StepId, prompt: &str) -> CoreResult<Step> {
        self.mutate(id, |s, now| s.set_prompt(prompt, now))
    }

    pub fn mark_done(&self, id: &StepId) -> CoreResult<Step> {
        self.mutate(id, |s, now| s.mark_done(now))
    }

    pub fn skip(&self, id: &StepId) -> CoreResult<Step> {
        self.mutate(id, |s, now| s.skip(now))
    }

    pub fn unskip(&self, id: &StepId) -> CoreResult<Step> {
        self.mutate(id, |s, now| s.unskip(now))
    }

    fn save_quietly(&self, step: &Step) {
        if let Err(e) = self.deps.steps.update(step) {
            eprintln!("no se pudo guardar el paso {}: {e}", step.id);
        }
    }

    /// Manejador de `SessionStarted`. No publica (ver `subscribe`).
    pub fn on_session_started(&self, session: &Session) {
        let Some(step_id) = session.step_id else {
            return;
        };
        let mut early = self.ended_early.lock().unwrap();
        let Ok(Some(mut step)) = self.deps.steps.get(&step_id) else {
            return;
        };
        let now = self.deps.clock.now();
        step.started(session.id, now);
        if early.remove(&session.id) {
            step.ended(now);
        }
        self.save_quietly(&step);
    }

    /// Manejador de `SessionEnded`. No publica (ver `subscribe`).
    pub fn on_session_ended(&self, session: &Session) {
        let Some(step_id) = session.step_id else {
            return;
        };
        let mut early = self.ended_early.lock().unwrap();
        let Ok(Some(mut step)) = self.deps.steps.get(&step_id) else {
            return;
        };
        if step.ended(self.deps.clock.now()) {
            self.save_quietly(&step);
        } else {
            // Su `SessionStarted` todavía no llegó (proceso que salió al instante).
            early.insert(session.id);
        }
    }

    /// Sigue las sesiones de los pasos. Los manejadores no publican `StepsChanged`:
    /// `EventBus::publish` mantiene su lock durante la entrega y la UI ya refresca
    /// los pasos al abrir y cerrar cada terminal.
    pub fn subscribe(self: &Arc<Self>, bus: &EventBus) {
        let me = Arc::downgrade(self);
        bus.subscribe(move |event| {
            let Some(me) = me.upgrade() else {
                return;
            };
            match event {
                DomainEvent::SessionStarted(s) => me.on_session_started(s),
                DomainEvent::SessionEnded(s) => me.on_session_ended(s),
                _ => {}
            }
        });
    }

    /// Al arrancar la app no hay sesiones vivas: lo que quedó en curso pasa a revisión.
    pub fn recover(&self) -> CoreResult<()> {
        for project_id in self.deps.steps.reset_in_progress(self.deps.clock.now())? {
            self.changed(project_id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project, RoleKey, StepStatus, role_def};
    use crate::testing::{
        EventLog, FakeClock, InMemoryProjectRepo, InMemoryRepoRepo, InMemoryStepRepo, seed_repo,
    };

    struct Fx {
        svc: Arc<StepService>,
        bus: Arc<EventBus>,
        log: EventLog,
        projects: Arc<InMemoryProjectRepo>,
        repos: Arc<InMemoryRepoRepo>,
        pid: ProjectId,
        now: DateTime<Utc>,
    }

    fn fx() -> Fx {
        let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let projects = Arc::new(InMemoryProjectRepo::default());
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
        let bus = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&bus);
        let repos = Arc::new(InMemoryRepoRepo::default());
        let svc = Arc::new(StepService::new(StepDeps {
            projects: projects.clone(),
            steps: Arc::new(InMemoryStepRepo::default()),
            repos: repos.clone(),
            clock: Arc::new(FakeClock::new(now)),
            events: bus.clone(),
        }));
        svc.subscribe(&bus);
        Fx {
            svc,
            bus,
            log,
            projects,
            repos,
            pid: p.id,
            now,
        }
    }

    impl Fx {
        fn steps(&self) -> Vec<StepView> {
            self.svc.pipeline(&self.pid).unwrap().steps
        }
        fn status(&self, i: usize) -> StepStatus {
            self.steps()[i].step.status
        }
        fn session(&self, step: StepId) -> Session {
            let mut s = Session::start(self.pid, "claude-code".into(), self.now);
            s.step_id = Some(step);
            s
        }
        fn changes(&self) -> usize {
            self.log
                .events()
                .iter()
                .filter(|e| matches!(e, DomainEvent::StepsChanged { project_id } if *project_id == self.pid))
                .count()
        }
        fn err(&self, r: CoreResult<impl std::fmt::Debug>) -> String {
            r.unwrap_err().to_string()
        }
    }

    fn validation(msg: &str) -> String {
        CoreError::Validation(msg.into()).to_string()
    }

    #[test]
    fn create_default_once_per_project() {
        let f = fx();
        assert!(f.steps().is_empty());
        let p = f.svc.create_default(&f.pid).unwrap();
        assert_eq!(p.steps.len(), 8);
        assert!(p.steps[0].blocked_by.is_empty());
        assert_eq!(p.steps[1].blocked_by, vec![p.steps[0].step.id]);
        assert_eq!(f.changes(), 1);
        assert_eq!(
            f.err(f.svc.create_default(&f.pid)),
            validation("el proyecto ya tiene pipeline")
        );
        assert!(matches!(
            f.svc.create_default(&ProjectId::new()),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn archived_projects_cannot_get_a_pipeline() {
        let f = fx();
        let mut p = f.projects.get(&f.pid).unwrap().unwrap();
        p.archived = true;
        f.projects.update(&p).unwrap();
        assert_eq!(
            f.err(f.svc.create_default(&f.pid)),
            validation("el proyecto 'Demo' está archivado")
        );
    }

    #[test]
    fn the_first_step_launches_with_its_role() {
        let f = fx();
        let p = f.svc.create_default(&f.pid).unwrap();
        let first = p.steps[0].step.id;
        assert!(p.steps[0].blocked_by.is_empty());
        let plan = f.svc.prepare_launch(&first).unwrap();
        assert_eq!(
            (plan.agent_id.as_str(), plan.prompt.as_str(), plan.step_id),
            (
                "claude-code",
                role_def(RoleKey::Interview).initial_prompt,
                first
            )
        );
        assert_eq!(
            f.status(0),
            StepStatus::Pending,
            "preparar no cambia el estado"
        );
        assert_eq!(f.svc.role_of(&first).unwrap(), Some(RoleKey::Interview));
        assert!(matches!(
            f.svc.role_of(&StepId::new()),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn launching_a_blocked_step_names_its_blockers() {
        let f = fx();
        let p = f.svc.create_default(&f.pid).unwrap();
        assert_eq!(
            f.err(f.svc.prepare_launch(&p.steps[1].step.id)),
            validation("bloqueado por: Inicio")
        );
        assert!(matches!(
            f.svc.prepare_launch(&StepId::new()),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn sessions_move_the_step_to_in_progress_and_then_review() {
        let f = fx();
        let id = f.svc.create_default(&f.pid).unwrap().steps[0].step.id;
        let before = f.changes();
        let s = f.session(id);
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        assert_eq!(f.status(0), StepStatus::InProgress);
        assert_eq!(f.steps()[0].step.last_session_id, Some(s.id));
        assert_eq!(
            f.err(f.svc.prepare_launch(&id)),
            validation("el paso ya está en curso")
        );
        f.bus.publish(&DomainEvent::SessionEnded(s));
        assert_eq!(f.status(0), StepStatus::Review);
        assert_eq!(f.changes(), before, "los manejadores de sesión no publican");

        f.svc.mark_done(&id).unwrap();
        assert_eq!(f.status(0), StepStatus::Done);
        assert!(f.steps()[1].blocked_by.is_empty());
    }

    #[test]
    fn an_end_that_arrives_before_the_start_still_ends_in_review() {
        let f = fx();
        let id = f.svc.create_default(&f.pid).unwrap().steps[0].step.id;
        let s = f.session(id);
        f.bus.publish(&DomainEvent::SessionEnded(s.clone()));
        assert_eq!(f.status(0), StepStatus::Pending);
        f.bus.publish(&DomainEvent::SessionStarted(s));
        assert_eq!(f.status(0), StepStatus::Review);
    }

    #[test]
    fn sessions_without_a_known_step_are_ignored() {
        let f = fx();
        f.svc.create_default(&f.pid).unwrap();
        let plain = Session::start(f.pid, "shell".into(), f.now);
        f.bus.publish(&DomainEvent::SessionStarted(plain.clone()));
        f.bus.publish(&DomainEvent::SessionEnded(plain));
        let ghost = f.session(StepId::new());
        f.bus.publish(&DomainEvent::SessionStarted(ghost.clone()));
        f.bus.publish(&DomainEvent::SessionEnded(ghost));
        assert!(
            f.steps()
                .iter()
                .all(|s| s.step.status == StepStatus::Pending)
        );
    }

    #[test]
    fn skip_unblocks_and_unskip_restores() {
        let f = fx();
        let p = f.svc.create_default(&f.pid).unwrap();
        let grill = p.steps[0].step.id;
        f.svc.skip(&grill).unwrap();
        assert!(f.steps()[1].blocked_by.is_empty());
        assert_eq!(
            f.err(f.svc.prepare_launch(&grill)),
            validation("el paso está saltado")
        );
        f.svc.unskip(&grill).unwrap();
        assert_eq!(f.status(0), StepStatus::Pending);
        assert_eq!(f.steps()[1].blocked_by, vec![grill]);
        assert_eq!(
            f.err(f.svc.mark_done(&grill)),
            validation("solo se puede marcar como hecho un paso por revisar")
        );
    }

    #[test]
    fn set_prompt_saves_and_publishes() {
        let f = fx();
        let id = f.svc.create_default(&f.pid).unwrap().steps[3].step.id;
        let before = f.changes();
        let s = f.svc.set_prompt(&id, " /to-spec login ").unwrap();
        assert_eq!(s.prompt, "/to-spec login");
        assert_eq!(f.steps()[3].step.prompt, "/to-spec login");
        assert_eq!(f.changes(), before + 1);
        assert!(f.svc.set_prompt(&id, "").is_err());
    }

    #[test]
    fn recover_moves_running_steps_to_review_and_publishes() {
        let f = fx();
        let id = f.svc.create_default(&f.pid).unwrap().steps[0].step.id;
        f.bus.publish(&DomainEvent::SessionStarted(f.session(id)));
        let before = f.changes();
        f.svc.recover().unwrap();
        assert_eq!(f.status(0), StepStatus::Review);
        assert_eq!(f.changes(), before + 1);
    }

    #[test]
    fn set_repo_and_launch_plan_carry_repo() {
        let f = fx();
        let r = seed_repo(
            f.repos.as_ref(),
            f.pid,
            "front",
            std::env::temp_dir().join("s-front"),
        );
        let p = f.svc.create_default(&f.pid).unwrap();
        let first = p
            .steps
            .iter()
            .find(|s| s.blocked_by.is_empty() && s.step.status == StepStatus::Pending)
            .unwrap()
            .step
            .id;
        assert_eq!(f.svc.prepare_launch(&first).unwrap().repo_id, None);
        let before = f.changes();
        assert_eq!(
            f.svc.set_repo(&first, Some(r.id)).unwrap().repo_id,
            Some(r.id)
        );
        assert_eq!(f.changes(), before + 1);
        assert_eq!(f.svc.prepare_launch(&first).unwrap().repo_id, Some(r.id));
        let foreign = seed_repo(
            f.repos.as_ref(),
            ProjectId::new(),
            "x",
            std::env::temp_dir().join("s-x"),
        );
        assert_eq!(
            f.svc.set_repo(&first, Some(foreign.id)).unwrap_err(),
            CoreError::Validation("el repo es de otro proyecto".into())
        );
        let mut archived = r.clone();
        archived.archived = true;
        f.repos.update(&archived).unwrap();
        assert_eq!(
            f.svc.set_repo(&first, Some(r.id)).unwrap_err(),
            CoreError::Validation("el repo 'front' está archivado".into())
        );
        assert_eq!(f.svc.set_repo(&first, None).unwrap().repo_id, None);
    }
}
