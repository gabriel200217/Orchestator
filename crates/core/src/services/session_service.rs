use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use chrono::{DateTime, Duration, Utc};

use crate::domain::{
    ActivitySegment, Project, ProjectId, Repo, RepoId, RoleKey, Session, SessionId, StepId,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{
    AgentAdapter, AgentCaller, Clock, LaunchCtx, OutputSink, ProjectRepo, PtyHandle, PtySize,
    PtySpawner, RepoRepo, RoleSource, SessionRepo, TelemetryCtx, ToolGrant, ToolServer,
};
use crate::registry::AgentRegistry;
use crate::services::{ActivityTracker, TelemetryService, session_repo};
use crate::{CoreError, CoreResult};

pub struct SessionDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub repos: Arc<dyn RepoRepo>,
    pub sessions: Arc<dyn SessionRepo>,
    pub agents: Arc<AgentRegistry>,
    pub pty: Arc<dyn PtySpawner>,
    pub clock: Arc<dyn Clock>,
    pub idle: Duration,
    pub telemetry: Arc<TelemetryService>,
    pub events: Arc<EventBus>,
    /// Servidor de herramientas de Orchestator; None = sesiones sin herramientas.
    pub tool_server: Option<Arc<dyn ToolServer>>,
    /// Instrucciones de los roles (prompt de sistema de los pasos).
    pub roles: Arc<dyn RoleSource>,
}

/// Opciones de lanzamiento de una sesión.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    /// Sesión cuya conversación se continúa.
    pub resume_from: Option<SessionId>,
    /// Prompt inicial; se ignora si se continúa una conversación o está en blanco.
    pub prompt: Option<String>,
    /// Paso del pipeline que lanza la sesión.
    pub step_id: Option<StepId>,
    /// Repo donde se abre. `None` = el primero; con `step_id`, todo el proyecto.
    /// Se ignora al continuar (se usa el repo de la sesión original).
    pub repo_id: Option<RepoId>,
    /// Rol con el que se lanza. Se ignora al continuar (se usa el de la sesión original).
    pub role: Option<RoleKey>,
}

struct LiveSession {
    session: Session,
    handle: Arc<dyn PtyHandle>,
    tracker: Arc<Mutex<ActivityTracker>>,
}

/// Orquesta sesiones de agente: lanza el PTY, mide actividad y persiste.
/// Orden de locks: `persist` → `live` → `tracker`. Nunca al revés.
/// Telemetría y eventos quedan fuera del orden de locks: lo único que se llama con
/// `live` tomado es `TelemetryService::register` (que nunca toma `live`), y
/// `EventBus::publish` se llama siempre sin locks.
pub struct SessionService {
    deps: SessionDeps,
    live: Mutex<HashMap<SessionId, LiveSession>>,
    /// Serializa las escrituras al repo de sesiones (`flush`, `finalize` y el
    /// fallo de spawn). Garantía: una sesión se quita de `live` *antes* de que
    /// `finalize` tome `persist`, y `flush` (que retiene `persist` toda su
    /// pasada) vuelve a comprobar `live` justo antes de escribir cada sesión.
    /// Así, o bien flush escribe antes de que finalize adquiera `persist` (y
    /// finalize la sobrescribe con los datos finales), o bien flush ve que ya
    /// no está viva y la omite: una sesión finalizada nunca queda "en curso".
    /// Nunca tomar `persist` teniendo `live` o un `tracker` bloqueado.
    persist: Mutex<()>,
}

impl SessionService {
    pub fn new(deps: SessionDeps) -> Arc<Self> {
        Arc::new(Self {
            deps,
            live: Mutex::new(HashMap::new()),
            persist: Mutex::new(()),
        })
    }

    /// Primera sesión con conversación guardada, yendo hacia atrás por
    /// `resumed_from` desde `from`. Una sesión que se cerró sin mandar ningún
    /// mensaje no deja conversación (Claude Code no crea su transcript) y
    /// continuarla fallaría: se salta y se continúa la anterior.
    fn saved_conversation(
        &self,
        agent: &dyn crate::ports::AgentAdapter,
        cwd: &std::path::Path,
        from: SessionId,
    ) -> CoreResult<SessionId> {
        let mut seen = std::collections::HashSet::new();
        let mut current = Some(from);
        while let Some(id) = current {
            if !seen.insert(id) {
                break;
            }
            if agent.has_conversation(cwd, id) {
                return Ok(id);
            }
            current = self.deps.sessions.find(&id)?.and_then(|s| s.resumed_from);
        }
        Err(CoreError::Validation(
            "No hay conversación guardada que continuar".into(),
        ))
    }

    /// Repo y `all_repos` de un lanzamiento nuevo (sin `resume_from`).
    fn launch_repo(&self, project: &Project, opts: &LaunchOptions) -> CoreResult<(Repo, bool)> {
        let repo = match opts.repo_id {
            Some(id) => {
                let repo = self
                    .deps
                    .repos
                    .get(&id)?
                    .ok_or_else(|| CoreError::NotFound(format!("repo {id}")))?;
                if repo.project_id != project.id {
                    return Err(CoreError::Validation("el repo es de otro proyecto".into()));
                }
                repo
            }
            None => self
                .deps
                .repos
                .list(&project.id, false)?
                .into_iter()
                .next()
                .ok_or_else(|| {
                    CoreError::Validation(format!("el proyecto '{}' no tiene repos", project.name))
                })?,
        };
        let all =
            (opts.repo_id.is_none() && opts.step_id.is_some()) || project.agents_see_all_repos;
        Ok((repo, all))
    }

    /// Repo y `all_repos` de la sesión que se continúa.
    fn resumed_repo(&self, from: &SessionId) -> CoreResult<(Repo, bool)> {
        let orig = self
            .deps
            .sessions
            .find(from)?
            .ok_or_else(|| CoreError::NotFound(format!("sesión {from}")))?;
        let repo = session_repo(self.deps.repos.as_ref(), &orig)?.ok_or_else(|| {
            CoreError::Validation("No hay conversación guardada que continuar".into())
        })?;
        Ok((repo, orig.all_repos))
    }

    pub fn start(
        self: &Arc<Self>,
        project_id: &ProjectId,
        agent_id: Option<&str>,
        resume_from: Option<SessionId>,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Session> {
        let opts = LaunchOptions {
            resume_from,
            ..Default::default()
        };
        self.start_with(project_id, agent_id, opts, size, sink)
    }

    /// Pide un token si el agente lo admite. Un fallo no impide lanzar: se sigue sin herramientas.
    fn grant_tools(&self, agent: &dyn AgentAdapter, caller: AgentCaller) -> Option<ToolGrant> {
        if !agent.supports_tools() {
            return None;
        }
        let server = self.deps.tool_server.as_ref()?;
        match server.grant(caller) {
            Ok(grant) => Some(grant),
            Err(e) => {
                eprintln!("herramientas de Orchestator no disponibles: {e}");
                None
            }
        }
    }

    /// Revoca el token de la sesión y deja que el agente borre sus archivos (MCP y rol).
    fn release_runtime(&self, agent: &dyn AgentAdapter, id: &SessionId) {
        if agent.supports_tools()
            && let Some(server) = &self.deps.tool_server
        {
            server.revoke(id);
        }
        if agent.supports_tools() || agent.supports_roles() {
            agent.cleanup(*id);
        }
    }

    pub fn start_with(
        self: &Arc<Self>,
        project_id: &ProjectId,
        agent_id: Option<&str>,
        opts: LaunchOptions,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Session> {
        let resume_from = opts.resume_from;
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
        let agent_id = agent_id.unwrap_or(project.default_agent.as_str());
        let agent = self
            .deps
            .agents
            .get(agent_id)
            .ok_or_else(|| CoreError::Agent(format!("agente desconocido '{agent_id}'")))?;
        if resume_from.is_some() && !agent.supports_resume() {
            return Err(CoreError::Validation(format!(
                "el agente '{}' no permite continuar conversaciones",
                agent.id()
            )));
        }
        let (repo, all_repos) = match resume_from {
            Some(id) => self.resumed_repo(&id)?,
            None => self.launch_repo(&project, &opts)?,
        };
        if repo.archived {
            return Err(CoreError::Validation(format!(
                "el repo '{}' está archivado",
                repo.name
            )));
        }
        if !repo.path.is_dir() {
            return Err(CoreError::Validation(format!(
                "la carpeta del repo '{}' no existe: {}",
                repo.name,
                repo.path.display()
            )));
        }
        // Al continuar se usa el rol de la sesión original: Claude Code vuelve a generar
        // el prompt de sistema cuando compacta la conversación.
        let role = match resume_from {
            Some(id) => self.deps.sessions.find(&id)?.and_then(|s| s.role),
            None => opts.role,
        };
        if role.is_some() && !agent.supports_roles() {
            return Err(CoreError::Validation(format!(
                "el agente '{}' no admite roles",
                agent.id()
            )));
        }
        let system_prompt = role
            .map(|r| self.deps.roles.system_prompt(&project.id, r))
            .transpose()?;
        let extra_dirs: Vec<PathBuf> = if all_repos {
            self.deps
                .repos
                .list(&project.id, false)?
                .into_iter()
                .filter(|r| r.id != repo.id)
                .map(|r| r.path)
                .collect()
        } else {
            vec![]
        };
        // Claude Code busca el transcript por `cwd`: se continúa en el repo original.
        let resume_from = match resume_from {
            Some(id) => Some(self.saved_conversation(agent.as_ref(), &repo.path, id)?),
            None => None,
        };

        let now = self.deps.clock.now();
        let mut session = Session::start(project.id, agent.id().to_string(), now);
        session.resumed_from = resume_from;
        session.step_id = opts.step_id;
        session.repo_id = Some(repo.id);
        session.all_repos = all_repos;
        session.role = role;
        let tools = self.grant_tools(
            agent.as_ref(),
            AgentCaller {
                session_id: session.id,
                project_id: project.id,
                repo_id: Some(repo.id),
                all_repos,
                step_id: opts.step_id,
            },
        );
        let spec = match agent.command(
            &project,
            &LaunchCtx {
                session_id: session.id,
                resume_from,
                initial_prompt: if resume_from.is_some() {
                    None
                } else {
                    opts.prompt.filter(|p| !p.trim().is_empty())
                },
                cwd: repo.path.clone(),
                extra_dirs,
                tools,
                system_prompt,
            },
        ) {
            Ok(spec) => spec,
            Err(e) => {
                self.release_runtime(agent.as_ref(), &session.id);
                return Err(e);
            }
        };
        let telemetry = agent.telemetry(&TelemetryCtx {
            session_id: session.id,
            cwd: repo.path.clone(),
        });
        let tracker = Arc::new(Mutex::new(ActivityTracker::new(self.deps.idle)));
        tracker.lock().unwrap().record(now);
        if let Err(e) = self.deps.sessions.insert(&session) {
            self.release_runtime(agent.as_ref(), &session.id);
            return Err(e);
        }

        let tracking: Arc<dyn OutputSink> = Arc::new(TrackingSink {
            session_id: session.id,
            inner: sink,
            tracker: tracker.clone(),
            clock: self.deps.clock.clone(),
            service: Arc::downgrade(self),
        });

        // Mantener `live` bloqueado durante spawn+insert: si el proceso sale
        // muy rápido, `finish` (desde el hilo del PTY) espera a que exista la entrada.
        let mut live = self.live.lock().unwrap();
        match self.deps.pty.spawn(&spec, size, tracking) {
            Ok(handle) => {
                live.insert(
                    session.id,
                    LiveSession {
                        session: session.clone(),
                        handle: Arc::from(handle),
                        tracker,
                    },
                );
                // Registrar con `live` tomado: un `finish` inmediato espera a `live`
                // y encontrará la fuente registrada (no queda huérfana).
                if let Some(source) = telemetry {
                    self.deps.telemetry.register(session.id, project.id, source);
                }
                drop(live);
                // Con un proceso que termina al instante, `SessionEnded` puede
                // publicarse antes que `SessionStarted`.
                self.deps
                    .events
                    .publish(&DomainEvent::SessionStarted(session.clone()));
                Ok(session)
            }
            Err(err) => {
                drop(live);
                self.release_runtime(agent.as_ref(), &session.id);
                let mut failed = session;
                failed.ended_at = Some(now);
                let _persist = self.persist.lock().unwrap();
                self.deps.sessions.update(&failed)?;
                Err(err)
            }
        }
    }

    /// El IO del PTY ocurre fuera del lock `live` (se clona el `Arc` del handle).
    /// Nota: si `close`/`finish` corren a la vez, la última referencia al handle
    /// puede soltarse aquí, y el cierre del ConPTY ocurre en este hilo (raro).
    pub fn write(&self, id: &SessionId, data: &[u8]) -> CoreResult<()> {
        let handle = {
            let live = self.live.lock().unwrap();
            let entry = live.get(id).ok_or_else(|| not_live(id))?;
            entry.tracker.lock().unwrap().record(self.deps.clock.now());
            entry.handle.clone()
        };
        handle.write(data)
    }

    pub fn resize(&self, id: &SessionId, size: PtySize) -> CoreResult<()> {
        let handle = {
            let live = self.live.lock().unwrap();
            live.get(id).ok_or_else(|| not_live(id))?.handle.clone()
        };
        handle.resize(size)
    }

    pub fn close(&self, id: &SessionId) -> CoreResult<Session> {
        let entry = self
            .live
            .lock()
            .unwrap()
            .remove(id)
            .ok_or_else(|| not_live(id))?;
        let _ = entry.handle.kill();
        self.end(entry, None)
    }

    pub fn close_all(&self) {
        let entries: Vec<LiveSession> = self.live.lock().unwrap().drain().map(|(_, e)| e).collect();
        for entry in entries {
            let _ = entry.handle.kill();
            let _ = self.end(entry, None);
        }
    }

    /// Persiste totales parciales de las sesiones vivas (llamar periódicamente).
    pub fn flush(&self) -> CoreResult<()> {
        let _persist = self.persist.lock().unwrap();
        let now = self.deps.clock.now();
        // Tomar una instantánea bajo `live`; persistir sin él.
        let snapshots: Vec<(Session, Vec<ActivitySegment>)> = {
            let mut live = self.live.lock().unwrap();
            live.values_mut()
                .map(|entry| {
                    let tracker = entry.tracker.lock().unwrap();
                    entry.session.total_secs = secs_between(entry.session.started_at, now);
                    entry.session.active_secs = tracker.active_secs();
                    (entry.session.clone(), tracker.segments().to_vec())
                })
                .collect()
        };
        // Un fallo en una sesión no impide persistir las demás; se devuelve el primero.
        let mut first_err = None;
        for (session, segments) in snapshots {
            // Si ya no está viva, fue (o está siendo) finalizada: su escritura final gana.
            if !self.live.lock().unwrap().contains_key(&session.id) {
                continue;
            }
            let res = self
                .deps
                .sessions
                .replace_segments(&session.id, &segments)
                .and_then(|()| self.deps.sessions.update(&session));
            if let Err(err) = res {
                first_err.get_or_insert(err);
            }
        }
        first_err.map_or(Ok(()), Err)
    }

    pub fn live_count(&self) -> usize {
        self.live.lock().unwrap().len()
    }

    /// Terminales vivas que se abrieron en `repo_id`.
    pub fn live_in_repo(&self, repo_id: &RepoId) -> usize {
        self.live
            .lock()
            .unwrap()
            .values()
            .filter(|e| e.session.repo_id == Some(*repo_id))
            .count()
    }

    pub fn history(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<Session>> {
        self.deps.sessions.list_by_project(project_id, limit)
    }

    fn finish(&self, id: &SessionId, exit_code: Option<i32>) {
        let entry = self.live.lock().unwrap().remove(id);
        if let Some(entry) = entry {
            let _ = self.end(entry, exit_code);
        }
    }

    /// Finaliza (persistencia), cierra la telemetría (última lectura) y publica
    /// `SessionEnded`. Requiere que `entry` ya no esté en `live` y que no haya locks tomados.
    fn end(&self, entry: LiveSession, exit_code: Option<i32>) -> CoreResult<Session> {
        let id = entry.session.id;
        // Primero se corta el acceso del agente a las herramientas.
        if let Some(agent) = self.deps.agents.get(&entry.session.agent_id) {
            self.release_runtime(agent.as_ref(), &id);
        }
        let result = self.finalize(entry, exit_code);
        if let Err(e) = self.deps.telemetry.finish(&id) {
            eprintln!("telemetría de la sesión {id}: {e}");
        }
        if let Ok(session) = &result {
            self.deps
                .events
                .publish(&DomainEvent::SessionEnded(session.clone()));
        }
        result
    }

    /// Requiere que `entry` ya se haya quitado de `live` y que no se tenga `live` bloqueado.
    fn finalize(&self, entry: LiveSession, exit_code: Option<i32>) -> CoreResult<Session> {
        // `now` antes de esperar `persist`: `ended_at` refleja el cierre, no el fin del flush.
        let now = self.deps.clock.now();
        let _persist = self.persist.lock().unwrap();
        let tracker = entry.tracker.lock().unwrap();
        let mut s = entry.session.clone();
        s.ended_at = Some(now);
        s.total_secs = secs_between(s.started_at, now);
        s.active_secs = tracker.active_secs();
        s.exit_code = exit_code;
        self.deps
            .sessions
            .replace_segments(&s.id, tracker.segments())?;
        self.deps.sessions.update(&s)?;
        Ok(s)
    }
}

impl crate::services::LiveSessionCounter for SessionService {
    fn live_in_repo(&self, repo_id: &RepoId) -> usize {
        SessionService::live_in_repo(self, repo_id)
    }
}

/// Envuelve el sink de la UI: registra actividad en cada salida y
/// finaliza la sesión cuando el proceso termina.
struct TrackingSink {
    session_id: SessionId,
    inner: Arc<dyn OutputSink>,
    tracker: Arc<Mutex<ActivityTracker>>,
    clock: Arc<dyn Clock>,
    service: Weak<SessionService>,
}

impl OutputSink for TrackingSink {
    fn on_output(&self, data: &[u8]) {
        self.tracker.lock().unwrap().record(self.clock.now());
        self.inner.on_output(data);
    }

    fn on_exit(&self, code: Option<i32>) {
        if let Some(service) = self.service.upgrade() {
            service.finish(&self.session_id, code);
        }
        self.inner.on_exit(code);
    }
}

fn secs_between(start: DateTime<Utc>, end: DateTime<Utc>) -> i64 {
    (end - start).num_seconds().max(0)
}

fn not_live(id: &SessionId) -> CoreError {
    CoreError::NotFound(format!("sesión activa {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project, RoleKey};
    use crate::testing::*;
    use chrono::{TimeZone, Utc};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration as StdDuration;

    struct Fx {
        svc: Arc<SessionService>,
        clock: Arc<FakeClock>,
        pty: Arc<FakePtySpawner>,
        repo: Arc<InMemorySessionRepo>,
        projects: Arc<InMemoryProjectRepo>,
        project: Project,
        repos: Arc<InMemoryRepoRepo>,
        /// Primer repo del proyecto (`std::env::temp_dir()`).
        back: Repo,
        sink: Arc<RecordingSink>,
        telemetry: Arc<TelemetryService>,
        usage: Arc<InMemoryUsageRepo>,
        tel: FakeTelemetry,
        log: EventLog,
        empty: Arc<Mutex<std::collections::HashSet<SessionId>>>,
        tools: Arc<FakeToolServer>,
        cleanups: Arc<Mutex<Vec<SessionId>>>,
    }

    const SIZE: PtySize = PtySize { cols: 80, rows: 24 };

    fn fx() -> Fx {
        let t0 = Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap();
        let clock = Arc::new(FakeClock::new(t0));
        let projects = Arc::new(InMemoryProjectRepo::default());
        let project = Project::create(
            NewProject {
                name: "Demo".into(),
                path: std::env::temp_dir(),
                default_agent: "fake".into(),
                tags: vec![],
            },
            t0,
        )
        .unwrap();
        projects.insert(&project).unwrap();
        let repos = Arc::new(InMemoryRepoRepo::default());
        let back = seed_repo(repos.as_ref(), project.id, "back", std::env::temp_dir());
        let tel = FakeTelemetry::default();
        let empty = Arc::new(Mutex::new(std::collections::HashSet::new()));
        let mut agents = AgentRegistry::new();
        agents
            .register(Arc::new(
                StaticAgent::new("fake", "fake-agent")
                    .resumable()
                    .with_telemetry(tel.clone())
                    .with_empty_sessions(empty.clone()),
            ))
            .unwrap();
        agents
            .register(Arc::new(StaticAgent::new("plain", "plain-agent")))
            .unwrap();
        let cleanups: Arc<Mutex<Vec<SessionId>>> = Arc::default();
        agents
            .register(Arc::new(
                StaticAgent::new("mcp", "mcp-agent")
                    .with_tools(cleanups.clone())
                    .with_roles(),
            ))
            .unwrap();
        agents
            .register(Arc::new(
                StaticAgent::new("rol", "rol-agent")
                    .resumable()
                    .with_roles(),
            ))
            .unwrap();
        let tools = Arc::new(FakeToolServer::default());
        let pty = Arc::new(FakePtySpawner::default());
        let repo = Arc::new(InMemorySessionRepo::default());
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        let usage = Arc::new(InMemoryUsageRepo::default());
        let telemetry = Arc::new(TelemetryService::new(
            usage.clone(),
            Arc::new(InMemoryToolCallRepo::default()),
            Arc::new(FakePricing { per_token: 0.0 }),
            events.clone(),
        ));
        let svc = SessionService::new(SessionDeps {
            projects: projects.clone(),
            repos: repos.clone(),
            sessions: repo.clone(),
            agents: Arc::new(agents),
            pty: pty.clone(),
            clock: clock.clone(),
            idle: Duration::minutes(5),
            telemetry: telemetry.clone(),
            events,
            tool_server: Some(tools.clone()),
            roles: Arc::new(FakeRoleSource),
        });
        Fx {
            svc,
            clock,
            pty,
            repo,
            projects,
            project,
            repos,
            back,
            sink: Arc::new(RecordingSink::default()),
            telemetry,
            usage,
            tel,
            log,
            empty,
            tools,
            cleanups,
        }
    }

    fn start(f: &Fx) -> Session {
        f.svc
            .start(&f.project.id, None, None, SIZE, f.sink.clone())
            .unwrap()
    }

    fn launch_as(f: &Fx, agent: &str, opts: LaunchOptions) -> CoreResult<Session> {
        f.svc
            .start_with(&f.project.id, Some(agent), opts, SIZE, f.sink.clone())
    }

    fn with_role(role: RoleKey) -> LaunchOptions {
        LaunchOptions {
            role: Some(role),
            ..Default::default()
        }
    }

    /// Valor de `--role` en el último lanzamiento.
    fn role_arg(f: &Fx) -> Option<String> {
        let args = f.pty.last().spec.args;
        args.iter()
            .position(|a| a == "--role")
            .map(|i| args[i + 1].clone())
    }

    #[test]
    fn a_role_reaches_the_agent_and_the_session() {
        let f = fx();
        let s = launch_as(&f, "rol", with_role(RoleKey::Spec)).unwrap();
        assert_eq!(s.role, Some(RoleKey::Spec));
        assert_eq!(
            f.repo.find(&s.id).unwrap().unwrap().role,
            Some(RoleKey::Spec)
        );
        assert_eq!(role_arg(&f), Some("rol:spec".to_string()));
        launch_as(&f, "rol", LaunchOptions::default()).unwrap();
        assert_eq!(role_arg(&f), None);
    }

    #[test]
    fn continuing_reuses_the_original_role_without_initial_prompt() {
        let f = fx();
        let s = launch_as(
            &f,
            "rol",
            LaunchOptions {
                role: Some(RoleKey::Interview),
                prompt: Some("hola".into()),
                ..Default::default()
            },
        )
        .unwrap();
        f.svc.close(&s.id).unwrap();
        let again = launch_as(
            &f,
            "rol",
            LaunchOptions {
                resume_from: Some(s.id),
                role: Some(RoleKey::Pr),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(again.role, Some(RoleKey::Interview));
        assert_eq!(role_arg(&f), Some("rol:interview".to_string()));
        assert!(!f.pty.last().spec.args.contains(&"--prompt".to_string()));
    }

    #[test]
    fn an_agent_without_roles_rejects_a_role() {
        let f = fx();
        assert_eq!(
            launch_as(&f, "plain", with_role(RoleKey::Spec)).unwrap_err(),
            CoreError::Validation("el agente 'plain' no admite roles".into())
        );
    }

    #[test]
    fn role_and_tools_go_together_and_are_cleaned_up() {
        let f = fx();
        let s = launch_as(&f, "mcp", with_role(RoleKey::Review)).unwrap();
        assert!(f.pty.last().spec.args.contains(&"--mcp".to_string()));
        assert_eq!(role_arg(&f), Some("rol:review".to_string()));
        f.svc.close(&s.id).unwrap();
        assert_eq!(*f.cleanups.lock().unwrap(), vec![s.id]);
    }

    fn start_mcp(f: &Fx, opts: LaunchOptions) -> CoreResult<Session> {
        f.svc
            .start_with(&f.project.id, Some("mcp"), opts, SIZE, f.sink.clone())
    }

    #[test]
    fn agents_with_tools_get_a_grant_that_is_released_on_close() {
        let f = fx();
        let s = start_mcp(&f, LaunchOptions::default()).unwrap();
        assert_eq!(
            f.tools.grants(),
            vec![AgentCaller {
                session_id: s.id,
                project_id: f.project.id,
                repo_id: Some(f.back.id),
                all_repos: false,
                step_id: None,
            }]
        );
        let args = f.pty.last().spec.args;
        let at = args.iter().position(|a| a == "--mcp").unwrap();
        assert_eq!(args[at + 1], format!("tok-{}", s.id));
        assert!(f.tools.revoked().is_empty());
        f.svc.close(&s.id).unwrap();
        assert_eq!(f.tools.revoked(), vec![s.id]);
        assert_eq!(*f.cleanups.lock().unwrap(), vec![s.id]);
    }

    #[test]
    fn agents_without_tools_get_nothing() {
        let f = fx();
        let s = start(&f);
        assert!(f.tools.grants().is_empty());
        assert!(!f.pty.last().spec.args.contains(&"--mcp".to_string()));
        f.svc.close(&s.id).unwrap();
        assert!(f.tools.revoked().is_empty());
    }

    #[test]
    fn a_failed_spawn_or_an_exit_releases_the_grant() {
        let f = fx();
        f.pty.fail_next();
        assert!(start_mcp(&f, LaunchOptions::default()).is_err());
        let failed = f.tools.grants()[0].session_id;
        assert_eq!(f.tools.revoked(), vec![failed]);
        let s = start_mcp(&f, LaunchOptions::default()).unwrap();
        f.pty.last().exit(Some(0));
        assert_eq!(f.tools.revoked(), vec![failed, s.id]);
        assert_eq!(f.cleanups.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_failed_grant_launches_without_tools() {
        let f = fx();
        f.tools.fail_next();
        start_mcp(&f, LaunchOptions::default()).unwrap();
        assert!(!f.pty.last().spec.args.contains(&"--mcp".to_string()));
    }

    #[test]
    fn close_all_releases_every_grant() {
        let f = fx();
        let a = start_mcp(&f, LaunchOptions::default()).unwrap();
        let b = start_mcp(&f, LaunchOptions::default()).unwrap();
        f.svc.close_all();
        let mut revoked: Vec<String> = f.tools.revoked().iter().map(|id| id.to_string()).collect();
        let mut want = vec![a.id.to_string(), b.id.to_string()];
        revoked.sort();
        want.sort();
        assert_eq!(revoked, want);
    }

    #[test]
    fn a_step_without_repo_is_granted_with_all_repos() {
        let f = fx();
        let step = StepId::new();
        let s = start_mcp(
            &f,
            LaunchOptions {
                step_id: Some(step),
                ..Default::default()
            },
        )
        .unwrap();
        let g = &f.tools.grants()[0];
        assert_eq!(
            (g.session_id, g.step_id, g.all_repos),
            (s.id, Some(step), true)
        );
    }

    #[test]
    fn start_persists_session_and_spawns_in_project_dir() {
        let f = fx();
        let s = start(&f);
        assert_eq!(s.agent_id, "fake");
        assert_eq!(f.pty.last().spec.program, "fake-agent");
        assert_eq!(f.pty.last().spec.cwd, f.back.path);
        assert_eq!(f.repo.get(&s.id).unwrap().ended_at, None);
        assert_eq!(f.svc.live_count(), 1);
    }

    #[test]
    fn spec_receives_the_session_id() {
        let f = fx();
        let s = start(&f);
        assert_eq!(
            f.pty.last().spec.args,
            vec!["--session".to_string(), s.id.to_string()]
        );
    }

    #[test]
    fn unknown_agent_is_error_and_spawns_nothing() {
        let f = fx();
        let r = f
            .svc
            .start(&f.project.id, Some("nope"), None, SIZE, f.sink.clone());
        assert!(matches!(r, Err(CoreError::Agent(_))));
        assert_eq!(f.pty.count(), 0);
    }

    #[test]
    fn archived_project_is_rejected() {
        let f = fx();
        let mut p = f.project.clone();
        p.archived = true;
        f.projects.update(&p).unwrap();
        let r = f.svc.start(&p.id, None, None, SIZE, f.sink.clone());
        assert!(matches!(r, Err(CoreError::Validation(_))));
    }

    #[test]
    fn output_is_forwarded_and_counts_as_activity() {
        let f = fx();
        let s = start(&f);
        f.clock.advance(60);
        f.pty.last().emit(b"hola");
        f.clock.advance(60);
        f.pty.last().emit(b" mundo");
        f.clock.advance(480);
        let closed = f.svc.close(&s.id).unwrap();
        assert_eq!(f.sink.output(), b"hola mundo");
        assert_eq!(closed.total_secs, 600);
        assert_eq!(closed.active_secs, 120);
        assert_eq!(f.repo.segments(&s.id).unwrap().len(), 1);
        assert_eq!(f.repo.get(&s.id).unwrap(), closed);
    }

    #[test]
    fn write_forwards_and_records_activity() {
        let f = fx();
        let s = start(&f);
        f.clock.advance(30);
        f.svc.write(&s.id, b"ls\r").unwrap();
        f.svc
            .resize(
                &s.id,
                PtySize {
                    cols: 100,
                    rows: 30,
                },
            )
            .unwrap();
        let closed = f.svc.close(&s.id).unwrap();
        assert_eq!(f.pty.last().written(), b"ls\r");
        assert_eq!(
            f.pty.last().sizes().last(),
            Some(&PtySize {
                cols: 100,
                rows: 30
            })
        );
        assert_eq!(closed.active_secs, 30);
    }

    #[test]
    fn process_exit_finalizes_with_exit_code() {
        let f = fx();
        let s = start(&f);
        f.clock.advance(10);
        f.pty.last().exit(Some(3));
        let stored = f.repo.get(&s.id).unwrap();
        assert_eq!(stored.exit_code, Some(3));
        assert_eq!(stored.total_secs, 10);
        assert!(stored.ended_at.is_some());
        assert_eq!(f.sink.exits(), vec![Some(3)]);
        assert_eq!(f.svc.live_count(), 0);
        assert!(matches!(
            f.svc.write(&s.id, b"x"),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn write_and_resize_unknown_id_are_not_found() {
        let f = fx();
        let id = SessionId::new();
        assert!(matches!(
            f.svc.write(&id, b"x"),
            Err(CoreError::NotFound(_))
        ));
        assert!(matches!(
            f.svc.resize(&id, SIZE),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn close_kills_and_later_exit_is_harmless() {
        let f = fx();
        let s = start(&f);
        f.svc.close(&s.id).unwrap();
        assert!(f.pty.last().killed());
        f.pty.last().exit(Some(1));
        assert_eq!(f.repo.get(&s.id).unwrap().exit_code, None);
        assert!(matches!(f.svc.close(&s.id), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn flush_persists_running_totals() {
        let f = fx();
        let s = start(&f);
        f.clock.advance(30);
        f.pty.last().emit(b"x");
        f.clock.advance(60);
        f.svc.flush().unwrap();
        let stored = f.repo.get(&s.id).unwrap();
        assert_eq!((stored.total_secs, stored.active_secs), (90, 30));
        assert_eq!(stored.ended_at, None);
        assert_eq!(f.repo.segments(&s.id).unwrap().len(), 1);
    }

    #[test]
    fn spawn_failure_marks_session_ended() {
        let f = fx();
        f.pty.fail_next();
        assert!(matches!(
            f.svc.start(&f.project.id, None, None, SIZE, f.sink.clone()),
            Err(CoreError::Terminal(_))
        ));
        let history = f.svc.history(&f.project.id, 10).unwrap();
        // El arranque fallido queda guardado pero no cuenta como sesión.
        assert!(history.is_empty());
        assert_eq!(f.svc.live_count(), 0);
    }

    #[test]
    fn close_all_finalizes_every_session() {
        let f = fx();
        start(&f);
        start(&f);
        f.clock.advance(120);
        f.svc.close_all();
        assert_eq!(f.svc.live_count(), 0);
        let history = f.svc.history(&f.project.id, 10).unwrap();
        assert_eq!(history.len(), 2);
        assert!(
            history
                .iter()
                .all(|s| s.ended_at.is_some() && s.total_secs == 120)
        );
    }

    /// `SessionRepo` que delega en `InMemorySessionRepo` pero puede pausar
    /// el siguiente `update` hasta que el test lo libere.
    #[derive(Default)]
    struct GatedRepo {
        inner: InMemorySessionRepo,
        gate: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
    }

    impl GatedRepo {
        /// Arma la compuerta: el próximo `update` avisa por `entered` y espera `release`.
        fn arm(&self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
            let (entered_tx, entered_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel();
            *self.gate.lock().unwrap() = Some((entered_tx, release_rx));
            (entered_rx, release_tx)
        }
    }

    impl SessionRepo for GatedRepo {
        fn insert(&self, s: &Session) -> CoreResult<()> {
            self.inner.insert(s)
        }
        fn update(&self, s: &Session) -> CoreResult<()> {
            let gate = self.gate.lock().unwrap().take();
            if let Some((entered, release)) = gate {
                entered.send(()).unwrap();
                release
                    .recv_timeout(StdDuration::from_secs(10))
                    .map_err(|_| CoreError::Validation("compuerta no liberada".into()))?;
            }
            self.inner.update(s)
        }
        fn find(&self, id: &SessionId) -> CoreResult<Option<Session>> {
            self.inner.find(id)
        }
        fn replace_segments(&self, id: &SessionId, segs: &[ActivitySegment]) -> CoreResult<()> {
            self.inner.replace_segments(id, segs)
        }
        fn segments(&self, id: &SessionId) -> CoreResult<Vec<ActivitySegment>> {
            self.inner.segments(id)
        }
        fn list_by_project(&self, pid: &ProjectId, limit: usize) -> CoreResult<Vec<Session>> {
            self.inner.list_by_project(pid, limit)
        }
        fn close_dangling(&self) -> CoreResult<usize> {
            self.inner.close_dangling()
        }
    }

    #[test]
    fn flush_does_not_resurrect_a_finished_session() {
        let base = fx();
        let repo = Arc::new(GatedRepo::default());
        let mut agents = AgentRegistry::new();
        agents
            .register(Arc::new(StaticAgent::new("fake", "fake-agent")))
            .unwrap();
        let svc = SessionService::new(SessionDeps {
            projects: base.projects.clone(),
            repos: base.repos.clone(),
            sessions: repo.clone(),
            agents: Arc::new(agents),
            pty: base.pty.clone(),
            clock: base.clock.clone(),
            idle: Duration::minutes(5),
            telemetry: base.telemetry.clone(),
            events: Arc::new(EventBus::new()),
            tool_server: None,
            roles: Arc::new(FakeRoleSource),
        });
        let s = svc
            .start(&base.project.id, None, None, SIZE, base.sink.clone())
            .unwrap();
        base.clock.advance(30);
        base.pty.last().emit(b"x");
        base.clock.advance(30);

        // 1. flush se bloquea dentro de `update` con una instantánea "en curso".
        let (entered, release) = repo.arm();
        let (flush_tx, flush_rx) = mpsc::channel();
        let flusher = {
            let svc = svc.clone();
            thread::spawn(move || flush_tx.send(svc.flush()).unwrap())
        };
        entered
            .recv_timeout(StdDuration::from_secs(5))
            .expect("flush no llegó a update");

        // 2. El proceso termina mientras flush está a medio persistir.
        base.clock.advance(10);
        let (exit_tx, exit_rx) = mpsc::channel();
        let exiter = {
            let pty = base.pty.last();
            thread::spawn(move || {
                pty.exit(Some(0));
                exit_tx.send(()).unwrap();
            })
        };
        // Sin el arreglo, `finish` escribe el estado final aquí mismo; con el
        // arreglo queda esperando `persist`. Dar margen para cualquiera de los dos.
        let exited_early = exit_rx.recv_timeout(StdDuration::from_millis(300)).is_ok();

        // 3. Liberar flush (desde el hilo principal) y esperar a ambos.
        release.send(()).unwrap();
        flush_rx
            .recv_timeout(StdDuration::from_secs(5))
            .expect("flush no terminó")
            .unwrap();
        if !exited_early {
            exit_rx
                .recv_timeout(StdDuration::from_secs(5))
                .expect("finish no terminó");
        }
        flusher.join().unwrap();
        exiter.join().unwrap();

        let stored = repo.inner.get(&s.id).unwrap();
        assert!(
            stored.ended_at.is_some(),
            "flush resucitó la sesión: {stored:?}"
        );
        assert_eq!(stored.exit_code, Some(0));
        assert_eq!(stored.total_secs, 70);
        assert_eq!(svc.live_count(), 0);
    }

    #[test]
    fn start_registers_telemetry_and_publishes_started() {
        let f = fx();
        let s = start(&f);
        assert_eq!(f.telemetry.active_count(), 1);
        assert_eq!(f.log.events(), vec![DomainEvent::SessionStarted(s)]);
    }

    #[test]
    fn agents_without_telemetry_register_nothing() {
        let f = fx();
        f.svc
            .start(&f.project.id, Some("plain"), None, SIZE, f.sink.clone())
            .unwrap();
        assert_eq!(f.telemetry.active_count(), 0);
        assert_eq!(f.log.events().len(), 1);
    }

    #[test]
    fn exit_flushes_telemetry_and_publishes_ended() {
        let f = fx();
        let s = start(&f);
        f.tel.push(vec![usage(s.id, "m1", 3, 4)]);
        f.clock.advance(5);
        f.pty.last().exit(Some(0));
        assert_eq!(f.telemetry.active_count(), 0);
        assert_eq!(f.usage.rows().len(), 1);
        match f.log.events().last() {
            Some(DomainEvent::SessionEnded(ended)) => {
                assert_eq!(ended.id, s.id);
                assert_eq!(ended.exit_code, Some(0));
            }
            other => panic!("evento inesperado: {other:?}"),
        }
    }

    #[test]
    fn close_and_close_all_unregister_telemetry() {
        let f = fx();
        let a = start(&f);
        start(&f);
        f.svc.close(&a.id).unwrap();
        assert_eq!(f.telemetry.active_count(), 1);
        f.svc.close_all();
        assert_eq!(f.telemetry.active_count(), 0);
        let ended = f
            .log
            .events()
            .iter()
            .filter(|e| matches!(e, DomainEvent::SessionEnded(_)))
            .count();
        assert_eq!(ended, 2);
    }

    #[test]
    fn resume_from_reaches_the_agent_and_the_session() {
        let f = fx();
        let first = start(&f);
        f.svc.close(&first.id).unwrap();
        let second = f
            .svc
            .start(&f.project.id, None, Some(first.id), SIZE, f.sink.clone())
            .unwrap();
        assert_eq!(second.resumed_from, Some(first.id));
        assert_eq!(
            f.pty.last().spec.args,
            vec![
                "--session".to_string(),
                second.id.to_string(),
                "--resume".into(),
                first.id.to_string()
            ]
        );
        assert_eq!(f.repo.get(&second.id).unwrap().resumed_from, Some(first.id));
    }

    fn resume(f: &Fx, from: SessionId) -> CoreResult<Session> {
        f.svc
            .start(&f.project.id, None, Some(from), SIZE, f.sink.clone())
    }

    #[test]
    fn resume_skips_sessions_that_saved_no_conversation() {
        // a (con conversación) → b (cerrada sin mensajes) → c (cerrada sin mensajes).
        let f = fx();
        let a = start(&f);
        f.svc.close(&a.id).unwrap();
        let b = resume(&f, a.id).unwrap();
        f.svc.close(&b.id).unwrap();
        let c = resume(&f, b.id).unwrap();
        f.svc.close(&c.id).unwrap();
        f.empty.lock().unwrap().extend([b.id, c.id]);

        let d = resume(&f, c.id).unwrap();
        assert_eq!(d.resumed_from, Some(a.id));
        assert_eq!(f.repo.get(&d.id).unwrap().resumed_from, Some(a.id));
        assert_eq!(
            f.pty.last().spec.args,
            vec![
                "--session".to_string(),
                d.id.to_string(),
                "--resume".into(),
                a.id.to_string()
            ]
        );
    }

    #[test]
    fn resume_without_any_saved_conversation_is_a_clear_error() {
        let f = fx();
        let a = start(&f);
        f.svc.close(&a.id).unwrap();
        let b = resume(&f, a.id).unwrap();
        f.svc.close(&b.id).unwrap();
        f.empty.lock().unwrap().extend([a.id, b.id]);
        let spawned = f.pty.count();
        let sessions = f.repo.list_by_project(&f.project.id, 100).unwrap().len();

        match resume(&f, b.id) {
            Err(CoreError::Validation(msg)) => {
                assert_eq!(msg, "No hay conversación guardada que continuar")
            }
            other => panic!("se esperaba un error de validación: {other:?}"),
        }
        assert_eq!(f.pty.count(), spawned);
        assert_eq!(
            f.repo.list_by_project(&f.project.id, 100).unwrap().len(),
            sessions
        );
    }

    #[test]
    fn resume_is_rejected_for_agents_without_support() {
        let f = fx();
        let r = f.svc.start(
            &f.project.id,
            Some("plain"),
            Some(SessionId::new()),
            SIZE,
            f.sink.clone(),
        );
        assert!(matches!(r, Err(CoreError::Validation(_))));
        assert_eq!(f.pty.count(), 0);
    }

    #[test]
    fn start_with_prompt_and_step_saves_the_step_and_passes_the_prompt() {
        let f = fx();
        let step = StepId::new();
        let s = f
            .svc
            .start_with(
                &f.project.id,
                None,
                LaunchOptions {
                    prompt: Some("/to-spec".into()),
                    step_id: Some(step),
                    ..Default::default()
                },
                SIZE,
                f.sink.clone(),
            )
            .unwrap();
        assert_eq!(s.step_id, Some(step));
        assert_eq!(f.repo.get(&s.id).unwrap().step_id, Some(step));
        let args = f.pty.last().spec.args;
        assert_eq!(
            args[args.len() - 2..],
            ["--prompt".to_string(), "/to-spec".into()]
        );
        assert!(
            f.log
                .events()
                .iter()
                .any(|e| matches!(e, DomainEvent::SessionStarted(x) if x.step_id == Some(step)))
        );
    }

    #[test]
    fn resuming_or_blank_prompt_does_not_send_a_prompt() {
        let f = fx();
        let first = start(&f);
        f.svc.close(&first.id).unwrap();
        f.svc
            .start_with(
                &f.project.id,
                None,
                LaunchOptions {
                    resume_from: Some(first.id),
                    prompt: Some("/to-spec".into()),
                    ..Default::default()
                },
                SIZE,
                f.sink.clone(),
            )
            .unwrap();
        assert!(!f.pty.last().spec.args.contains(&"--prompt".to_string()));
        f.svc
            .start_with(
                &f.project.id,
                None,
                LaunchOptions {
                    prompt: Some("   ".into()),
                    ..Default::default()
                },
                SIZE,
                f.sink.clone(),
            )
            .unwrap();
        assert!(!f.pty.last().spec.args.contains(&"--prompt".to_string()));
    }

    fn second_repo(f: &Fx) -> Repo {
        let dir = std::env::temp_dir().join("orch-8b-front");
        std::fs::create_dir_all(&dir).unwrap();
        seed_repo(f.repos.as_ref(), f.project.id, "front", dir)
    }

    fn opts(repo_id: Option<RepoId>, step_id: Option<StepId>) -> LaunchOptions {
        LaunchOptions {
            repo_id,
            step_id,
            ..Default::default()
        }
    }

    fn launch(f: &Fx, o: LaunchOptions) -> CoreResult<Session> {
        f.svc
            .start_with(&f.project.id, Some("fake"), o, SIZE, f.sink.clone())
    }

    #[test]
    fn defaults_to_first_repo_without_extra_dirs() {
        let f = fx();
        second_repo(&f);
        let s = launch(&f, opts(None, None)).unwrap();
        assert_eq!(s.repo_id, Some(f.back.id));
        assert!(!s.all_repos);
        assert_eq!(f.repo.get(&s.id).unwrap().repo_id, Some(f.back.id));
        let spec = f.pty.last().spec;
        assert_eq!(spec.cwd, f.back.path);
        assert!(!spec.args.contains(&"--add-dir".to_string()));
    }

    #[test]
    fn requested_repo_is_used_and_counts_as_live_there() {
        let f = fx();
        let front = second_repo(&f);
        let s = launch(&f, opts(Some(front.id), None)).unwrap();
        assert_eq!(s.repo_id, Some(front.id));
        assert_eq!(f.pty.last().spec.cwd, front.path);
        assert_eq!(f.svc.live_in_repo(&front.id), 1);
        assert_eq!(f.svc.live_in_repo(&f.back.id), 0);
        f.svc.close(&s.id).unwrap();
        assert_eq!(f.svc.live_in_repo(&front.id), 0);
    }

    #[test]
    fn step_without_repo_sees_all_repos() {
        let f = fx();
        let front = second_repo(&f);
        let s = launch(&f, opts(None, Some(StepId::new()))).unwrap();
        assert!(s.all_repos);
        let spec = f.pty.last().spec;
        assert_eq!(spec.cwd, f.back.path);
        let i = spec.args.iter().position(|a| a == "--add-dir").unwrap();
        assert_eq!(spec.args[i + 1], front.path.to_string_lossy());
    }

    #[test]
    fn step_with_repo_sees_only_its_repo() {
        let f = fx();
        let front = second_repo(&f);
        let s = launch(&f, opts(Some(front.id), Some(StepId::new()))).unwrap();
        assert!(!s.all_repos);
        assert!(!f.pty.last().spec.args.contains(&"--add-dir".to_string()));
    }

    #[test]
    fn project_flag_makes_repo_sessions_see_all() {
        let f = fx();
        let front = second_repo(&f);
        let mut p = f.project.clone();
        p.agents_see_all_repos = true;
        f.projects.update(&p).unwrap();
        let s = launch(&f, opts(Some(front.id), None)).unwrap();
        assert!(s.all_repos);
        assert!(
            f.pty
                .last()
                .spec
                .args
                .contains(&f.back.path.to_string_lossy().into_owned())
        );
    }

    #[test]
    fn repo_of_other_project_or_archived_is_rejected() {
        let f = fx();
        let mut front = second_repo(&f);
        let foreign = seed_repo(
            f.repos.as_ref(),
            ProjectId::new(),
            "x",
            std::env::temp_dir().join("orch-8b-x"),
        );
        assert_eq!(
            launch(&f, opts(Some(foreign.id), None)).unwrap_err(),
            CoreError::Validation("el repo es de otro proyecto".into())
        );
        front.archived = true;
        f.repos.update(&front).unwrap();
        assert_eq!(
            launch(&f, opts(Some(front.id), None)).unwrap_err(),
            CoreError::Validation("el repo 'front' está archivado".into())
        );
        assert!(matches!(
            launch(&f, opts(Some(RepoId::new()), None)),
            Err(CoreError::NotFound(_))
        ));
        assert_eq!(f.pty.count(), 0);
    }

    #[test]
    fn missing_repo_folder_names_the_repo() {
        let f = fx();
        let gone = seed_repo(
            f.repos.as_ref(),
            f.project.id,
            "gone",
            std::env::temp_dir().join("orch-8b-no-existe"),
        );
        let err = launch(&f, opts(Some(gone.id), None)).unwrap_err();
        assert!(
            matches!(err, CoreError::Validation(m) if m.starts_with("la carpeta del repo 'gone' no existe"))
        );
    }

    #[test]
    fn project_without_repos_is_a_clear_error() {
        let f = fx();
        let mut back = f.back.clone();
        back.archived = true;
        f.repos.update(&back).unwrap();
        assert_eq!(
            launch(&f, opts(None, None)).unwrap_err(),
            CoreError::Validation("el proyecto 'Demo' no tiene repos".into())
        );
    }

    #[test]
    fn resume_uses_original_repo_and_all_repos() {
        let f = fx();
        let front = second_repo(&f);
        let first = launch(&f, opts(None, Some(StepId::new()))).unwrap();
        assert!(first.all_repos);
        f.pty.last().exit(Some(0));
        let mid = launch(&f, opts(Some(front.id), None)).unwrap();
        f.pty.last().exit(Some(0));
        let resumed = launch(
            &f,
            LaunchOptions {
                resume_from: Some(first.id),
                // Se ignora: se continúa en el repo de la sesión original.
                repo_id: Some(front.id),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(resumed.repo_id, Some(f.back.id));
        assert!(resumed.all_repos);
        assert_eq!(f.pty.last().spec.cwd, f.back.path);
        assert!(f.pty.last().spec.args.contains(&"--add-dir".to_string()));
        let again = launch(
            &f,
            LaunchOptions {
                resume_from: Some(mid.id),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(again.repo_id, Some(front.id));
        assert!(!again.all_repos);
        assert_eq!(f.pty.last().spec.cwd, front.path);
    }

    #[test]
    fn resume_in_an_archived_repo_is_rejected() {
        let f = fx();
        let mut front = second_repo(&f);
        let first = launch(&f, opts(Some(front.id), None)).unwrap();
        f.pty.last().exit(Some(0));
        front.archived = true;
        f.repos.update(&front).unwrap();
        let err = launch(
            &f,
            LaunchOptions {
                resume_from: Some(first.id),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(
            err,
            CoreError::Validation("el repo 'front' está archivado".into())
        );
    }
}
