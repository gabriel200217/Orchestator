//! Raíz de composición: el único lugar que conoce núcleo + adaptadores.
use std::path::Path;
use std::sync::Arc;

use chrono::Duration;
use orchestator_agent_generic::CommandAgent;
use orchestator_core::CoreResult;
use orchestator_core::ports::{Clock, SessionRepo, SystemClock};
use orchestator_core::registry::AgentRegistry;
use orchestator_core::services::{ProjectService, SessionDeps, SessionService};
use orchestator_pty::PortablePtySpawner;
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo};

pub const IDLE_MINUTES: i64 = 5;

pub struct AppState {
    pub projects: ProjectService,
    pub sessions: Arc<SessionService>,
    pub agents: Arc<AgentRegistry>,
}

impl AppState {
    pub fn init(db_path: &Path) -> CoreResult<Self> {
        let db = Db::open(db_path)?;
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let project_repo = Arc::new(SqliteProjectRepo::new(db.clone()));
        let session_repo = Arc::new(SqliteSessionRepo::new(db));
        session_repo.close_dangling()?;

        let mut agents = AgentRegistry::new();
        agents.register(Arc::new(CommandAgent::default_shell()))?;
        // Plan 2 sustituye esto por el adaptador completo `agent-claude-code`.
        agents.register(Arc::new(CommandAgent::new(
            "claude-code",
            "Claude Code",
            "claude",
            vec![],
        )))?;
        let agents = Arc::new(agents);

        let sessions = SessionService::new(SessionDeps {
            projects: project_repo.clone(),
            sessions: session_repo,
            agents: agents.clone(),
            pty: Arc::new(PortablePtySpawner),
            clock: clock.clone(),
            idle: Duration::minutes(IDLE_MINUTES),
        });

        Ok(Self {
            projects: ProjectService::new(project_repo, clock),
            sessions,
            agents,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::domain::NewProject;

    #[test]
    fn init_creates_db_and_registers_agents() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::init(&dir.path().join("t.db")).unwrap();
        let ids: Vec<String> = state.agents.list().into_iter().map(|a| a.id).collect();
        assert_eq!(ids, vec!["shell", "claude-code"]);

        let p = state
            .projects
            .create(NewProject {
                name: "Demo".into(),
                path: dir.path().to_path_buf(),
                default_agent: "shell".into(),
                tags: vec![],
            })
            .unwrap();
        let listed = state.projects.list(false).unwrap();
        assert_eq!(listed, vec![p]);
        assert_eq!(state.sessions.live_count(), 0);
    }
}
