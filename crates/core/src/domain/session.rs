use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{ProjectId, RepoId, RoleKey, SessionId, StepId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: SessionId,
    pub project_id: ProjectId,
    pub agent_id: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub total_secs: i64,
    pub active_secs: i64,
    pub exit_code: Option<i32>,
    /// Sesión cuya conversación continúa esta (si se reabrió con "continuar").
    #[serde(default)]
    pub resumed_from: Option<SessionId>,
    /// Paso del pipeline que lanzó la sesión, si lo hubo.
    #[serde(default)]
    pub step_id: Option<StepId>,
    /// Repo usado como cwd.
    #[serde(default)]
    pub repo_id: Option<RepoId>,
    /// Se lanzó viendo todos los repos del proyecto (--add-dir).
    #[serde(default)]
    pub all_repos: bool,
    /// Rol con el que se lanzó (pasos del pipeline).
    #[serde(default)]
    pub role: Option<RoleKey>,
}

impl Session {
    pub fn start(project_id: ProjectId, agent_id: String, now: DateTime<Utc>) -> Self {
        Self {
            id: SessionId::new(),
            project_id,
            agent_id,
            started_at: now,
            ended_at: None,
            total_secs: 0,
            active_secs: 0,
            exit_code: None,
            resumed_from: None,
            step_id: None,
            repo_id: None,
            all_repos: false,
            role: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivitySegment {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

impl ActivitySegment {
    pub fn secs(&self) -> i64 {
        (self.end - self.start).num_seconds()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeTotals {
    pub total_secs: i64,
    pub active_secs: i64,
    pub sessions: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};

    #[test]
    fn start_initialises_counters() {
        let now = Utc::now();
        let pid = ProjectId::new();
        let s = Session::start(pid, "shell".into(), now);
        assert_eq!(s.project_id, pid);
        assert_eq!(s.agent_id, "shell");
        assert_eq!(s.started_at, now);
        assert_eq!(s.ended_at, None);
        assert_eq!((s.total_secs, s.active_secs, s.exit_code), (0, 0, None));
    }

    #[test]
    fn segment_secs() {
        let t = Utc::now();
        let seg = ActivitySegment {
            start: t,
            end: t + Duration::seconds(90),
        };
        assert_eq!(seg.secs(), 90);
    }

    #[test]
    fn start_has_no_resumed_from_and_serializes_it() {
        let s = Session::start(ProjectId::new(), "x".into(), Utc::now());
        assert_eq!(s.resumed_from, None);
        let v = serde_json::to_value(&s).unwrap();
        assert!(v.get("resumedFrom").unwrap().is_null());
    }
}
