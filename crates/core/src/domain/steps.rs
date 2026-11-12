//! Pasos del pipeline: un agente que arranca con una skill (prompt inicial) y que
//! solo se puede lanzar cuando sus dependencias están hechas o saltadas.
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{ProjectId, RepoId, SessionId, StepId};
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    InProgress,
    Review,
    Done,
    Skipped,
}

impl StepStatus {
    pub const ALL: [StepStatus; 5] = [
        StepStatus::Pending,
        StepStatus::InProgress,
        StepStatus::Review,
        StepStatus::Done,
        StepStatus::Skipped,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            StepStatus::Pending => "pending",
            StepStatus::InProgress => "in_progress",
            StepStatus::Review => "review",
            StepStatus::Done => "done",
            StepStatus::Skipped => "skipped",
        }
    }

    /// Ya no bloquea a los pasos que dependen de él.
    pub fn unblocks(self) -> bool {
        matches!(self, StepStatus::Done | StepStatus::Skipped)
    }
}

impl FromStr for StepStatus {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        StepStatus::ALL
            .into_iter()
            .find(|st| st.as_str() == s)
            .ok_or_else(|| CoreError::Validation(format!("estado de paso inválido: {s}")))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: StepId,
    pub project_id: ProjectId,
    /// Estable dentro del proyecto (`setup`, `grill`, …).
    pub key: String,
    pub title: String,
    pub prompt: String,
    pub agent_id: String,
    pub status: StepStatus,
    pub position: i64,
    pub last_session_id: Option<SessionId>,
    pub updated_at: DateTime<Utc>,
    /// None = todo el proyecto.
    #[serde(default)]
    pub repo_id: Option<RepoId>,
}

/// `step_id` no se puede lanzar hasta que `depends_on` esté hecho o saltado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepDep {
    pub step_id: StepId,
    pub depends_on: StepId,
}

pub struct StepTemplate {
    pub key: &'static str,
    pub title: &'static str,
    pub prompt: &'static str,
    pub depends_on: &'static [&'static str],
}

/// Agente de todos los pasos de la plantilla.
pub const PIPELINE_AGENT: &str = "claude-code";

pub const DEFAULT_PIPELINE: [StepTemplate; 9] = [
    StepTemplate {
        key: "setup",
        title: "Configurar repo",
        prompt: "/setup-matt-pocock-skills",
        depends_on: &[],
    },
    StepTemplate {
        key: "grill",
        title: "Inicio",
        prompt: "/grill-with-docs",
        depends_on: &["setup"],
    },
    StepTemplate {
        key: "research",
        title: "Elegir herramientas",
        prompt: "/research",
        depends_on: &["grill"],
    },
    StepTemplate {
        key: "spec",
        title: "Spec",
        prompt: "/to-spec",
        depends_on: &["research"],
    },
    StepTemplate {
        key: "tickets",
        title: "Tickets",
        prompt: "/to-tickets",
        depends_on: &["spec"],
    },
    StepTemplate {
        key: "implement",
        title: "Implementación",
        prompt: "/implement",
        depends_on: &["tickets"],
    },
    StepTemplate {
        key: "code_review",
        title: "Test y revisión",
        prompt: "/code-review",
        depends_on: &["implement"],
    },
    StepTemplate {
        key: "pr",
        title: "Despliegue",
        prompt: "/pr",
        depends_on: &["code_review"],
    },
    StepTemplate {
        key: "verify",
        title: "Verificación",
        prompt: "/triage",
        depends_on: &["pr"],
    },
];

/// Copia la plantilla para un proyecto. Con `setup_done`, el paso `setup` nace hecho.
pub fn instantiate_pipeline(
    project_id: ProjectId,
    setup_done: bool,
    now: DateTime<Utc>,
) -> (Vec<Step>, Vec<StepDep>) {
    let steps: Vec<Step> = DEFAULT_PIPELINE
        .iter()
        .enumerate()
        .map(|(i, t)| Step {
            id: StepId::new(),
            project_id,
            key: t.key.into(),
            title: t.title.into(),
            prompt: t.prompt.into(),
            agent_id: PIPELINE_AGENT.into(),
            status: if setup_done && t.key == "setup" {
                StepStatus::Done
            } else {
                StepStatus::Pending
            },
            position: i as i64,
            last_session_id: None,
            updated_at: now,
            repo_id: None,
        })
        .collect();
    let id_of = |key: &str| {
        steps
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.id)
            .expect("dependencia que no está en la plantilla")
    };
    let deps = DEFAULT_PIPELINE
        .iter()
        .flat_map(|t| t.depends_on.iter().map(move |d| (t.key, *d)))
        .map(|(key, dep)| StepDep {
            step_id: id_of(key),
            depends_on: id_of(dep),
        })
        .collect();
    (steps, deps)
}

/// Dependencias de `step_id` que todavía no están hechas ni saltadas.
pub fn blocked_by(step_id: StepId, deps: &[StepDep], steps: &[Step]) -> Vec<StepId> {
    deps.iter()
        .filter(|d| d.step_id == step_id)
        .filter(|d| {
            steps
                .iter()
                .find(|s| s.id == d.depends_on)
                .is_some_and(|s| !s.status.unblocks())
        })
        .map(|d| d.depends_on)
        .collect()
}

fn invalid(msg: &str) -> CoreError {
    CoreError::Validation(msg.into())
}

impl Step {
    /// Se puede lanzar desde `pending` o `review` si no hay dependencias abiertas.
    /// `blockers` son los títulos de esas dependencias.
    pub fn check_launch(&self, blockers: &[String]) -> CoreResult<()> {
        match self.status {
            StepStatus::InProgress => Err(invalid("el paso ya está en curso")),
            StepStatus::Done => Err(invalid("el paso ya está hecho")),
            StepStatus::Skipped => Err(invalid("el paso está saltado")),
            StepStatus::Pending | StepStatus::Review if !blockers.is_empty() => Err(
                CoreError::Validation(format!("bloqueado por: {}", blockers.join(", "))),
            ),
            StepStatus::Pending | StepStatus::Review => Ok(()),
        }
    }

    pub fn mark_done(&mut self, now: DateTime<Utc>) -> CoreResult<()> {
        if self.status != StepStatus::Review {
            return Err(invalid(
                "solo se puede marcar como hecho un paso por revisar",
            ));
        }
        self.status = StepStatus::Done;
        self.updated_at = now;
        Ok(())
    }

    pub fn skip(&mut self, now: DateTime<Utc>) -> CoreResult<()> {
        if self.status != StepStatus::Pending {
            return Err(invalid("solo se puede saltar un paso pendiente"));
        }
        self.status = StepStatus::Skipped;
        self.updated_at = now;
        Ok(())
    }

    pub fn unskip(&mut self, now: DateTime<Utc>) -> CoreResult<()> {
        if self.status != StepStatus::Skipped {
            return Err(invalid("el paso no está saltado"));
        }
        self.status = StepStatus::Pending;
        self.updated_at = now;
        Ok(())
    }

    pub fn set_prompt(&mut self, raw: &str, now: DateTime<Utc>) -> CoreResult<()> {
        if self.status == StepStatus::InProgress {
            return Err(invalid("el paso está en curso"));
        }
        let prompt = raw.trim();
        if prompt.is_empty() {
            return Err(invalid("el prompt no puede estar vacío"));
        }
        self.prompt = prompt.to_string();
        self.updated_at = now;
        Ok(())
    }

    /// Se abrió una sesión de este paso.
    pub fn started(&mut self, session: SessionId, now: DateTime<Utc>) {
        self.status = StepStatus::InProgress;
        self.last_session_id = Some(session);
        self.updated_at = now;
    }

    /// Se cerró una sesión de este paso: de `in_progress` a `review`. Devuelve si cambió.
    pub fn ended(&mut self, now: DateTime<Utc>) -> bool {
        if self.status != StepStatus::InProgress {
            return false;
        }
        self.status = StepStatus::Review;
        self.updated_at = now;
        true
    }
}

/// Un paso con sus dependencias abiertas, para la UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    #[serde(flatten)]
    pub step: Step,
    pub blocked_by: Vec<StepId>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPipeline {
    /// Por `position`. Vacío si el proyecto no tiene pipeline.
    pub steps: Vec<StepView>,
}

/// Lo que la UI necesita para abrir la pestaña de un paso.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPlan {
    pub step_id: StepId,
    pub project_id: ProjectId,
    pub agent_id: String,
    pub prompt: String,
    /// Repo del paso; `None` = todo el proyecto.
    pub repo_id: Option<RepoId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    fn pipeline(setup_done: bool) -> (Vec<Step>, Vec<StepDep>) {
        instantiate_pipeline(ProjectId::new(), setup_done, now())
    }

    fn by_key<'a>(steps: &'a mut [Step], key: &str) -> &'a mut Step {
        steps.iter_mut().find(|s| s.key == key).unwrap()
    }

    #[test]
    fn template_is_a_linear_chain_of_nine_claude_steps() {
        let (steps, deps) = pipeline(false);
        let keys: Vec<&str> = steps.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "setup",
                "grill",
                "research",
                "spec",
                "tickets",
                "implement",
                "code_review",
                "pr",
                "verify"
            ]
        );
        assert!(
            steps
                .iter()
                .enumerate()
                .all(|(i, s)| s.position == i as i64)
        );
        assert!(
            steps
                .iter()
                .all(|s| s.agent_id == "claude-code" && s.status == StepStatus::Pending)
        );
        assert_eq!(steps[0].prompt, "/setup-matt-pocock-skills");
        assert_eq!(steps[8].prompt, "/triage");
        assert_eq!(deps.len(), 8);
        for (i, d) in deps.iter().enumerate() {
            assert_eq!((d.step_id, d.depends_on), (steps[i + 1].id, steps[i].id));
        }
    }

    #[test]
    fn setup_done_marks_only_the_setup_step() {
        let (steps, _) = pipeline(true);
        assert_eq!(steps[0].status, StepStatus::Done);
        assert!(steps[1..].iter().all(|s| s.status == StepStatus::Pending));
    }

    #[test]
    fn done_and_skipped_dependencies_unblock() {
        let (mut steps, deps) = pipeline(false);
        let grill = steps[1].id;
        assert_eq!(blocked_by(grill, &deps, &steps), vec![steps[0].id]);
        steps[0].status = StepStatus::Done;
        assert!(blocked_by(grill, &deps, &steps).is_empty());
        steps[0].status = StepStatus::Skipped;
        assert!(blocked_by(grill, &deps, &steps).is_empty());
        steps[0].status = StepStatus::Review;
        assert_eq!(blocked_by(grill, &deps, &steps).len(), 1);
        assert!(blocked_by(steps[0].id, &deps, &steps).is_empty());
    }

    #[test]
    fn launch_rules_and_messages() {
        let (mut steps, _) = pipeline(false);
        let s = by_key(&mut steps, "spec");
        assert!(s.check_launch(&[]).is_ok());
        let blocked = s.check_launch(&["Inicio".into(), "Elegir herramientas".into()]);
        assert_eq!(
            blocked.unwrap_err().to_string(),
            CoreError::Validation("bloqueado por: Inicio, Elegir herramientas".into()).to_string()
        );
        for (status, msg) in [
            (StepStatus::InProgress, "el paso ya está en curso"),
            (StepStatus::Done, "el paso ya está hecho"),
            (StepStatus::Skipped, "el paso está saltado"),
        ] {
            s.status = status;
            assert_eq!(
                s.check_launch(&[]).unwrap_err().to_string(),
                CoreError::Validation(msg.into()).to_string()
            );
        }
        s.status = StepStatus::Review;
        assert!(s.check_launch(&[]).is_ok());
    }

    #[test]
    fn session_lifecycle_moves_to_review() {
        let (mut steps, _) = pipeline(false);
        let s = by_key(&mut steps, "grill");
        let sid = SessionId::new();
        assert!(!s.ended(now()));
        s.started(sid, now());
        assert_eq!(
            (s.status, s.last_session_id),
            (StepStatus::InProgress, Some(sid))
        );
        assert!(s.ended(now()));
        assert_eq!(s.status, StepStatus::Review);
        assert!(!s.ended(now()));
    }

    #[test]
    fn manual_transitions() {
        let (mut steps, _) = pipeline(false);
        let s = by_key(&mut steps, "research");
        assert!(s.mark_done(now()).is_err());
        assert!(s.unskip(now()).is_err());
        s.skip(now()).unwrap();
        assert_eq!(s.status, StepStatus::Skipped);
        assert!(s.skip(now()).is_err());
        s.unskip(now()).unwrap();
        assert_eq!(s.status, StepStatus::Pending);
        s.status = StepStatus::Review;
        s.mark_done(now()).unwrap();
        assert_eq!(s.status, StepStatus::Done);
        assert_eq!(
            s.skip(now()).unwrap_err().to_string(),
            CoreError::Validation("solo se puede saltar un paso pendiente".into()).to_string()
        );
    }

    #[test]
    fn prompt_is_trimmed_not_empty_and_locked_while_running() {
        let (mut steps, _) = pipeline(false);
        let s = by_key(&mut steps, "spec");
        s.set_prompt("  /to-spec login  ", now()).unwrap();
        assert_eq!(s.prompt, "/to-spec login");
        assert!(s.set_prompt("   ", now()).is_err());
        s.started(SessionId::new(), now());
        assert_eq!(
            s.set_prompt("/x", now()).unwrap_err().to_string(),
            CoreError::Validation("el paso está en curso".into()).to_string()
        );
    }

    #[test]
    fn status_round_trips_as_text() {
        for st in StepStatus::ALL {
            assert_eq!(st.as_str().parse::<StepStatus>().unwrap(), st);
        }
        assert!("nope".parse::<StepStatus>().is_err());
        assert_eq!(
            serde_json::to_string(&StepStatus::InProgress).unwrap(),
            "\"in_progress\""
        );
    }
}
