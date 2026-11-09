//! Raíz de composición: el único lugar que conoce núcleo + adaptadores.
use std::path::Path;
use std::sync::Arc;

use chrono::Duration;
use orchestator_agent_claude_code::{ClaudeCodeAgent, TomlPricing};
use orchestator_agent_generic::CommandAgent;
use orchestator_core::CoreResult;
use orchestator_core::events::EventBus;
use orchestator_core::ports::{Clock, SessionRepo, SystemClock};
use orchestator_core::registry::AgentRegistry;
use orchestator_core::services::{ProjectService, SessionDeps, SessionService, TelemetryService};
use orchestator_pty::PortablePtySpawner;
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo, SqliteUsageRepo};

pub const IDLE_MINUTES: i64 = 5;
pub const DB_FILE: &str = "orchestator.db";
pub const PRICING_FILE: &str = "pricing.toml";

pub struct AppState {
    pub projects: ProjectService,
    pub sessions: Arc<SessionService>,
    pub agents: Arc<AgentRegistry>,
    pub telemetry: Arc<TelemetryService>,
    // Temporal: lo lee `usage_events::forward` (Task 10).
    #[allow(dead_code)]
    pub events: Arc<EventBus>,
}

impl AppState {
    pub fn init(data_dir: &Path) -> CoreResult<Self> {
        let db = Db::open(&data_dir.join(DB_FILE))?;
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let project_repo = Arc::new(SqliteProjectRepo::new(db.clone()));
        let usage_repo = Arc::new(SqliteUsageRepo::new(db.clone()));
        let session_repo = Arc::new(SqliteSessionRepo::new(db));
        session_repo.close_dangling()?;

        let events = Arc::new(EventBus::new());
        let pricing = Arc::new(TomlPricing::load_or_create(&data_dir.join(PRICING_FILE)));
        let telemetry = Arc::new(TelemetryService::new(usage_repo, pricing, events.clone()));

        let claude_root =
            ClaudeCodeAgent::default_root().unwrap_or_else(|| data_dir.join("claude-projects"));
        let mut agents = AgentRegistry::new();
        agents.register(Arc::new(CommandAgent::default_shell()))?;
        agents.register(Arc::new(ClaudeCodeAgent::new(claude_root)))?;
        let agents = Arc::new(agents);

        let sessions = SessionService::new(SessionDeps {
            projects: project_repo.clone(),
            sessions: session_repo,
            agents: agents.clone(),
            pty: Arc::new(PortablePtySpawner),
            clock: clock.clone(),
            idle: Duration::minutes(IDLE_MINUTES),
            telemetry: telemetry.clone(),
            events: events.clone(),
        });

        Ok(Self {
            projects: ProjectService::new(project_repo, clock),
            sessions,
            agents,
            telemetry,
            events,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::domain::NewProject;

    #[test]
    fn init_creates_db_pricing_and_registers_agents() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::init(dir.path()).unwrap();
        let agents = state.agents.list();
        let ids: Vec<&str> = agents.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["shell", "claude-code"]);
        assert!(agents[1].supports_resume);
        assert!(dir.path().join(PRICING_FILE).is_file());

        let p = state
            .projects
            .create(NewProject {
                name: "Demo".into(),
                path: dir.path().to_path_buf(),
                default_agent: "shell".into(),
                tags: vec![],
            })
            .unwrap();
        assert_eq!(state.projects.list(false).unwrap(), vec![p]);
        assert_eq!(state.sessions.live_count(), 0);
        assert_eq!(state.telemetry.active_count(), 0);
    }
}
