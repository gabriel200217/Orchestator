//! Raíz de composición: el único lugar que conoce núcleo + adaptadores.
use std::path::Path;
use std::sync::Arc;

use chrono::Duration;
use orchestator_agent_claude_code::{ClaudeCodeAgent, TomlPricing};
use orchestator_agent_generic::CommandAgent;
use orchestator_core::CoreResult;
use orchestator_core::events::EventBus;
use orchestator_core::ports::{Clock, SessionRepo, SystemClock, ToolServer};
use orchestator_core::registry::AgentRegistry;
use orchestator_core::services::{
    DashboardService, DocDeps, DocService, GitDeps, GitService, ProjectService, RepoDeps,
    RepoService, RoleDeps, RoleService, SessionDeps, SessionService, StepDeps, StepService,
    TaskDeps, TaskService, TelemetryService, ToolService, TrackerDeps, TrackerService,
};
use orchestator_git::GitCli;
use orchestator_mcp::McpServer;
use orchestator_pty::PortablePtySpawner;
use orchestator_sqlite::{
    Db, SqliteActivityRepo, SqliteCommentRepo, SqliteDocRepo, SqliteMilestoneRepo,
    SqliteProjectRepo, SqliteRepoRepo, SqliteRolePromptRepo, SqliteSessionPendingRepo,
    SqliteSessionRepo, SqliteStepRepo, SqliteTaskRepo, SqliteToolCallRepo, SqliteUsageRepo,
};

pub const IDLE_MINUTES: i64 = 5;
pub const DB_FILE: &str = "orchestator.db";
pub const PRICING_FILE: &str = "pricing.toml";
/// Carpeta (en los datos de la app) de los archivos de cada sesión: MCP y rol.
pub const RUNTIME_DIR: &str = "runtime";
/// Carpeta de esos archivos hasta el plan 8c-1; se borra al arrancar.
pub const LEGACY_MCP_DIR: &str = "mcp";

pub struct AppState {
    pub dashboard: DashboardService,
    pub projects: ProjectService,
    pub repos: RepoService,
    pub sessions: Arc<SessionService>,
    pub agents: Arc<AgentRegistry>,
    pub telemetry: Arc<TelemetryService>,
    pub events: Arc<EventBus>,
    pub tools: Arc<ToolService>,
    pub git: Arc<GitService>,
    pub tasks: Arc<TaskService>,
    pub docs: Arc<DocService>,
    pub roles: Arc<RoleService>,
    pub steps: Arc<StepService>,
}

impl AppState {
    pub fn init(data_dir: &Path) -> CoreResult<Self> {
        let db = Db::open(&data_dir.join(DB_FILE))?;
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let project_repo = Arc::new(SqliteProjectRepo::new(db.clone()));
        let usage_repo = Arc::new(SqliteUsageRepo::new(db.clone()));
        let tool_repo = Arc::new(SqliteToolCallRepo::new(db.clone()));
        let activity_repo = Arc::new(SqliteActivityRepo::new(db.clone()));
        let pending_repo = Arc::new(SqliteSessionPendingRepo::new(db.clone()));
        let task_repo = Arc::new(SqliteTaskRepo::new(db.clone()));
        let milestone_repo = Arc::new(SqliteMilestoneRepo::new(db.clone()));
        let step_repo = Arc::new(SqliteStepRepo::new(db.clone()));
        let repo_repo = Arc::new(SqliteRepoRepo::new(db.clone()));
        let comment_repo = Arc::new(SqliteCommentRepo::new(db.clone()));
        let doc_repo = Arc::new(SqliteDocRepo::new(db.clone()));
        let role_prompt_repo = Arc::new(SqliteRolePromptRepo::new(db.clone()));
        let session_repo = Arc::new(SqliteSessionRepo::new(db));
        session_repo.close_dangling()?;

        let events = Arc::new(EventBus::new());
        let git = GitService::new(GitDeps {
            vcs: Arc::new(GitCli::new()),
            projects: project_repo.clone(),
            repos: repo_repo.clone(),
            sessions: session_repo.clone(),
            pending: pending_repo,
            clock: clock.clone(),
            events: events.clone(),
        });
        git.subscribe(&events);
        let steps = Arc::new(StepService::new(StepDeps {
            projects: project_repo.clone(),
            steps: step_repo.clone(),
            repos: repo_repo.clone(),
            clock: clock.clone(),
            events: events.clone(),
        }));
        steps.subscribe(&events);
        // `close_dangling` ya cerró las sesiones de la ejecución anterior.
        steps.recover()?;
        let tasks = Arc::new(TaskService::new(TaskDeps {
            projects: project_repo.clone(),
            milestones: milestone_repo,
            tasks: task_repo.clone(),
            comments: comment_repo,
            repos: repo_repo.clone(),
            clock: clock.clone(),
            events: events.clone(),
        }));
        let docs = Arc::new(DocService::new(DocDeps {
            projects: project_repo.clone(),
            docs: doc_repo,
            repos: repo_repo.clone(),
            clock: clock.clone(),
            events: events.clone(),
        }));
        let tracker = Arc::new(TrackerService::new(TrackerDeps {
            tasks: tasks.clone(),
            docs: docs.clone(),
            projects: project_repo.clone(),
            repos: repo_repo.clone(),
            steps: step_repo.clone(),
            clock: clock.clone(),
        }));
        let roles = Arc::new(RoleService::new(RoleDeps {
            projects: project_repo.clone(),
            prompts: role_prompt_repo,
            clock: clock.clone(),
        }));
        // Sin servidor, la app funciona igual: las sesiones se abren sin herramientas.
        let tool_server: Option<Arc<dyn ToolServer>> = match McpServer::start(tracker) {
            Ok(server) => Some(server),
            Err(e) => {
                eprintln!("servidor MCP no disponible: {e}");
                None
            }
        };
        let pricing = Arc::new(TomlPricing::load_or_create(&data_dir.join(PRICING_FILE)));
        let telemetry = Arc::new(TelemetryService::new(
            usage_repo,
            tool_repo.clone(),
            pricing,
            events.clone(),
        ));

        let claude_root =
            ClaudeCodeAgent::default_root().unwrap_or_else(|| data_dir.join("claude-projects"));
        let mut agents = AgentRegistry::new();
        agents.register(Arc::new(CommandAgent::default_shell()))?;
        let claude = ClaudeCodeAgent::new(claude_root).with_runtime_dir(data_dir.join(RUNTIME_DIR));
        claude.sweep_runtime_dir();
        let _ = std::fs::remove_dir_all(data_dir.join(LEGACY_MCP_DIR));
        agents.register(Arc::new(claude))?;
        let agents = Arc::new(agents);
        let tools = Arc::new(ToolService::new(
            repo_repo.clone(),
            tool_repo,
            agents.clone(),
            events.clone(),
        ));

        let sessions = SessionService::new(SessionDeps {
            projects: project_repo.clone(),
            repos: repo_repo.clone(),
            sessions: session_repo,
            agents: agents.clone(),
            pty: Arc::new(PortablePtySpawner),
            clock: clock.clone(),
            idle: Duration::minutes(IDLE_MINUTES),
            telemetry: telemetry.clone(),
            events: events.clone(),
            tool_server,
            roles: roles.clone(),
        });

        let repos = RepoService::new(RepoDeps {
            projects: project_repo.clone(),
            repos: repo_repo.clone(),
            tasks: task_repo.clone(),
            steps: step_repo,
            live: sessions.clone(),
            events: events.clone(),
        });

        Ok(Self {
            tasks,
            docs,
            roles,
            dashboard: DashboardService::new(
                project_repo.clone(),
                activity_repo,
                task_repo.clone(),
            ),
            projects: ProjectService::new(project_repo, repo_repo, clock),
            repos,
            sessions,
            agents,
            telemetry,
            events,
            tools,
            git,
            steps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::domain::{NewProject, NewRepo};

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
        assert_eq!(state.projects.list(false).unwrap(), vec![p.clone()]);
        assert_eq!(state.sessions.live_count(), 0);
        assert_eq!(state.telemetry.active_count(), 0);

        let dash = state.dashboard.build(&chrono::Local::now(), 30).unwrap();
        assert_eq!(dash.projects.len(), 1);
        assert_eq!(dash.projects[0].project_id, p.id);
        let (today, _week) = state
            .dashboard
            .project_time(&p.id, &chrono::Local::now())
            .unwrap();
        assert_eq!(today.sessions, 0);
        assert!(agents[1].has_telemetry && !agents[0].has_telemetry);
        assert_eq!(state.tools.backfill().unwrap(), 0);
        // La carpeta temporal no es un repo: todo "sin git", sin errores.
        let report = state
            .git
            .git_stats(&chrono::Local::now(), 7, None, None)
            .unwrap();
        assert!(report.by_project.is_empty() && report.errors.is_empty());
        assert_eq!(report.without_repo, 1);
        let tasks = state
            .tasks
            .project_tasks(&p.id, chrono::Local::now().date_naive())
            .unwrap();
        assert!(tasks.tasks.is_empty() && tasks.milestones.is_empty());
        assert_eq!(dash.projects[0].progress.counted, 0);
        assert!(state.steps.pipeline(&p.id).unwrap().steps.is_empty());
        assert_eq!(state.steps.create_default(&p.id).unwrap().steps.len(), 8);
        state.git.drain();
        assert!(state.agents.get("claude-code").unwrap().supports_tools());
        assert!(state.docs.list(&p.id).unwrap().is_empty());
        assert!(state.agents.get("claude-code").unwrap().supports_roles());
        assert_eq!(state.roles.list(&p.id).unwrap().len(), 8);
    }

    #[test]
    fn init_sweeps_stale_session_files_and_the_legacy_mcp_dir() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join(RUNTIME_DIR);
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(runtime.join("vieja.json"), "{}").unwrap();
        std::fs::write(runtime.join("vieja.md"), "rol").unwrap();
        let legacy = dir.path().join(LEGACY_MCP_DIR);
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("x.json"), "{}").unwrap();
        let _state = AppState::init(dir.path()).unwrap();
        assert!(!runtime.join("vieja.json").exists());
        assert!(!runtime.join("vieja.md").exists());
        assert!(!legacy.exists());
    }

    #[test]
    fn project_has_one_repo_and_can_add_another() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::init(dir.path()).unwrap();
        let p = state
            .projects
            .create(NewProject {
                name: "P".into(),
                path: dir.path().join("back"),
                default_agent: "shell".into(),
                tags: vec![],
            })
            .unwrap();
        assert_eq!(state.repos.list(&p.id, false).unwrap().len(), 1);
        state
            .repos
            .add(NewRepo {
                project_id: p.id,
                name: "front".into(),
                path: dir.path().join("front"),
            })
            .unwrap();
        let names: Vec<String> = state
            .repos
            .list(&p.id, false)
            .unwrap()
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, vec!["back", "front"]);
    }
}
