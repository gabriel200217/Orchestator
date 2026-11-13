//! Fakes en memoria para tests (de este crate y de otros, vía feature "testing").
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};

use crate::domain::{ActivitySegment, Project, ProjectId, Session, SessionId};
use crate::ports::{
    AgentAdapter, Clock, CommandSpec, LaunchCtx, OutputSink, ProjectRepo, PtyHandle, PtySize,
    PtySpawner, SessionRepo,
};
use crate::{CoreError, CoreResult};

pub struct FakeClock {
    now: Mutex<DateTime<Utc>>,
}

impl FakeClock {
    pub fn new(now: DateTime<Utc>) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }
    pub fn advance(&self, secs: i64) {
        *self.now.lock().unwrap() += Duration::seconds(secs);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

#[derive(Default)]
pub struct InMemoryProjectRepo {
    items: Mutex<Vec<Project>>,
}

impl ProjectRepo for InMemoryProjectRepo {
    fn insert(&self, project: &Project) -> CoreResult<()> {
        self.items.lock().unwrap().push(project.clone());
        Ok(())
    }
    fn update(&self, project: &Project) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|p| p.id == project.id)
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", project.id)))?;
        *slot = project.clone();
        Ok(())
    }
    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .iter()
            .find(|p| &p.id == id)
            .cloned())
    }
    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>> {
        let mut out: Vec<Project> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|p| include_archived || !p.archived)
            .cloned()
            .collect();
        out.sort_by_key(|p| p.name.to_lowercase());
        Ok(out)
    }
}

/// Agente que devuelve siempre `program` sin tocar el sistema de archivos.
/// Sus argumentos reflejan el `LaunchCtx`:
/// `[--add-dir <d>]… [--mcp <token>] [--role <texto>] --session <id> [--resume <prev>] [--prompt <p>]`.
pub struct StaticAgent {
    pub id: String,
    pub program: String,
    resumable: bool,
    telemetry: Option<FakeTelemetry>,
    /// Sesiones sin conversación guardada (como un transcript que nunca se creó).
    empty: Arc<Mutex<HashSet<SessionId>>>,
    tools: bool,
    cleanups: Arc<Mutex<Vec<SessionId>>>,
    roles: bool,
}

impl StaticAgent {
    pub fn new(id: &str, program: &str) -> Self {
        Self {
            id: id.into(),
            program: program.into(),
            resumable: false,
            telemetry: None,
            empty: Arc::default(),
            tools: false,
            cleanups: Arc::default(),
            roles: false,
        }
    }

    /// Las sesiones de `empty` no tendrán conversación guardada.
    pub fn with_empty_sessions(mut self, empty: Arc<Mutex<HashSet<SessionId>>>) -> Self {
        self.empty = empty;
        self
    }

    pub fn resumable(mut self) -> Self {
        self.resumable = true;
        self
    }

    pub fn with_telemetry(mut self, telemetry: FakeTelemetry) -> Self {
        self.telemetry = Some(telemetry);
        self
    }

    /// Acepta el servidor de herramientas; anota en `cleanups` cada limpieza.
    pub fn with_tools(mut self, cleanups: Arc<Mutex<Vec<SessionId>>>) -> Self {
        self.tools = true;
        self.cleanups = cleanups;
        self
    }

    /// Admite roles: el prompt de sistema llega como `--role <texto>`.
    pub fn with_roles(mut self) -> Self {
        self.roles = true;
        self
    }
}

impl AgentAdapter for StaticAgent {
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.id
    }
    fn command(&self, _project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
        let mut args = Vec::new();
        for d in &ctx.extra_dirs {
            args.extend(["--add-dir".to_string(), d.to_string_lossy().into_owned()]);
        }
        if let Some(t) = &ctx.tools {
            args.extend(["--mcp".to_string(), t.token.clone()]);
        }
        if let Some(p) = &ctx.system_prompt {
            args.extend(["--role".to_string(), p.clone()]);
        }
        args.extend(["--session".to_string(), ctx.session_id.to_string()]);
        if let Some(prev) = ctx.resume_from {
            args.extend(["--resume".to_string(), prev.to_string()]);
        }
        if let Some(prompt) = &ctx.initial_prompt {
            args.extend(["--prompt".to_string(), prompt.clone()]);
        }
        Ok(CommandSpec {
            program: self.program.clone(),
            args,
            cwd: ctx.cwd.clone(),
            env: vec![],
        })
    }
    fn supports_resume(&self) -> bool {
        self.resumable
    }
    fn has_conversation(&self, _cwd: &Path, session_id: SessionId) -> bool {
        !self.empty.lock().unwrap().contains(&session_id)
    }
    fn telemetry(&self, _ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
        self.telemetry.as_ref().map(FakeTelemetry::source)
    }
    fn has_telemetry(&self) -> bool {
        self.telemetry.is_some()
    }
    fn supports_tools(&self) -> bool {
        self.tools
    }
    fn supports_roles(&self) -> bool {
        self.roles
    }
    fn cleanup(&self, session_id: SessionId) {
        self.cleanups.lock().unwrap().push(session_id);
    }
}

/// Control de un PTY falso lanzado por `FakePtySpawner`.
#[derive(Clone)]
pub struct FakePty {
    pub spec: CommandSpec,
    sink: Arc<dyn OutputSink>,
    written: Arc<Mutex<Vec<u8>>>,
    sizes: Arc<Mutex<Vec<PtySize>>>,
    killed: Arc<AtomicBool>,
}

impl FakePty {
    /// Simula salida del proceso (llamar desde el test, nunca dentro de spawn).
    pub fn emit(&self, data: &[u8]) {
        self.sink.on_output(data);
    }
    pub fn exit(&self, code: Option<i32>) {
        self.sink.on_exit(code);
    }
    pub fn written(&self) -> Vec<u8> {
        self.written.lock().unwrap().clone()
    }
    pub fn sizes(&self) -> Vec<PtySize> {
        self.sizes.lock().unwrap().clone()
    }
    pub fn killed(&self) -> bool {
        self.killed.load(Ordering::SeqCst)
    }
}

struct FakeHandle {
    written: Arc<Mutex<Vec<u8>>>,
    sizes: Arc<Mutex<Vec<PtySize>>>,
    killed: Arc<AtomicBool>,
}

impl PtyHandle for FakeHandle {
    fn write(&self, data: &[u8]) -> CoreResult<()> {
        self.written.lock().unwrap().extend_from_slice(data);
        Ok(())
    }
    fn resize(&self, size: PtySize) -> CoreResult<()> {
        self.sizes.lock().unwrap().push(size);
        Ok(())
    }
    fn kill(&self) -> CoreResult<()> {
        self.killed.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Default)]
pub struct FakePtySpawner {
    spawned: Mutex<Vec<FakePty>>,
    fail_next: AtomicBool,
}

impl FakePtySpawner {
    pub fn fail_next(&self) {
        self.fail_next.store(true, Ordering::SeqCst);
    }
    pub fn last(&self) -> FakePty {
        self.spawned
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("no PTY spawned")
    }
    pub fn count(&self) -> usize {
        self.spawned.lock().unwrap().len()
    }
}

impl PtySpawner for FakePtySpawner {
    fn spawn(
        &self,
        spec: &CommandSpec,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Box<dyn PtyHandle>> {
        if self.fail_next.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Terminal("spawn falló (fake)".into()));
        }
        let pty = FakePty {
            spec: spec.clone(),
            sink,
            written: Arc::default(),
            sizes: Arc::new(Mutex::new(vec![size])),
            killed: Arc::default(),
        };
        let handle = FakeHandle {
            written: pty.written.clone(),
            sizes: pty.sizes.clone(),
            killed: pty.killed.clone(),
        };
        self.spawned.lock().unwrap().push(pty);
        Ok(Box::new(handle))
    }
}

#[derive(Default)]
pub struct RecordingSink {
    output: Mutex<Vec<u8>>,
    exits: Mutex<Vec<Option<i32>>>,
}

impl RecordingSink {
    pub fn output(&self) -> Vec<u8> {
        self.output.lock().unwrap().clone()
    }
    pub fn exits(&self) -> Vec<Option<i32>> {
        self.exits.lock().unwrap().clone()
    }
}

impl OutputSink for RecordingSink {
    fn on_output(&self, data: &[u8]) {
        self.output.lock().unwrap().extend_from_slice(data);
    }
    fn on_exit(&self, code: Option<i32>) {
        self.exits.lock().unwrap().push(code);
    }
}

#[derive(Default)]
pub struct InMemorySessionRepo {
    sessions: Mutex<HashMap<SessionId, Session>>,
    segments: Mutex<HashMap<SessionId, Vec<ActivitySegment>>>,
}

impl InMemorySessionRepo {
    pub fn get(&self, id: &SessionId) -> Option<Session> {
        self.sessions.lock().unwrap().get(id).cloned()
    }
}

impl SessionRepo for InMemorySessionRepo {
    fn insert(&self, s: &Session) -> CoreResult<()> {
        self.sessions.lock().unwrap().insert(s.id, s.clone());
        Ok(())
    }
    fn find(&self, id: &SessionId) -> CoreResult<Option<Session>> {
        Ok(self.get(id))
    }
    fn update(&self, s: &Session) -> CoreResult<()> {
        let mut map = self.sessions.lock().unwrap();
        let slot = map
            .get_mut(&s.id)
            .ok_or_else(|| CoreError::NotFound(format!("sesión {}", s.id)))?;
        *slot = s.clone();
        Ok(())
    }
    fn replace_segments(&self, id: &SessionId, segs: &[ActivitySegment]) -> CoreResult<()> {
        self.segments.lock().unwrap().insert(*id, segs.to_vec());
        Ok(())
    }
    fn segments(&self, id: &SessionId) -> CoreResult<Vec<ActivitySegment>> {
        Ok(self
            .segments
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .unwrap_or_default())
    }
    fn list_by_project(&self, pid: &ProjectId, limit: usize) -> CoreResult<Vec<Session>> {
        let mut out: Vec<Session> = self
            .sessions
            .lock()
            .unwrap()
            .values()
            .filter(|s| &s.project_id == pid)
            .filter(|s| !(s.ended_at.is_some() && s.total_secs == 0 && s.exit_code.is_none()))
            .cloned()
            .collect();
        out.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        out.truncate(limit);
        Ok(out)
    }
    fn close_dangling(&self) -> CoreResult<usize> {
        let mut n = 0;
        for s in self.sessions.lock().unwrap().values_mut() {
            if s.ended_at.is_none() {
                s.ended_at = Some(s.started_at + Duration::seconds(s.total_secs));
                n += 1;
            }
        }
        Ok(n)
    }
}

use crate::events::{DomainEvent, EventBus};

/// Registra todos los eventos publicados en un bus.
#[derive(Clone, Default)]
pub struct EventLog(Arc<Mutex<Vec<DomainEvent>>>);

impl EventLog {
    pub fn attach(&self, bus: &EventBus) {
        let log = self.0.clone();
        bus.subscribe(move |e| log.lock().unwrap().push(e.clone()));
    }
    pub fn events(&self) -> Vec<DomainEvent> {
        self.0.lock().unwrap().clone()
    }
}

use std::collections::VecDeque;
use std::sync::atomic::AtomicUsize;

use crate::domain::{AgentUsage, UsageTotals};
use crate::ports::{PricingTable, TelemetryBatch, TelemetryCtx, TelemetrySource, UsageRepo};

pub fn usage(session_id: SessionId, message_id: &str, input: i64, output: i64) -> AgentUsage {
    AgentUsage {
        session_id,
        message_id: message_id.into(),
        model: "fake-model".into(),
        input,
        output,
        cache_read: 0,
        cache_write_5m: 0,
        cache_write_1h: 0,
        sidechain: false,
        cost_usd: 0.0,
        priced: false,
        ts: DateTime::UNIX_EPOCH,
    }
}

/// Precio = (input + output) × `per_token`; sin precio para el modelo "unpriced".
pub struct FakePricing {
    pub per_token: f64,
}

impl PricingTable for FakePricing {
    fn price(&self, u: &AgentUsage) -> Option<f64> {
        (u.model != "unpriced").then(|| (u.input + u.output) as f64 * self.per_token)
    }
}

/// Repo de uso en memoria. `project_totals` filtra por `ts >= since`, como el real.
#[derive(Default)]
pub struct InMemoryUsageRepo {
    rows: Mutex<Vec<AgentUsage>>,
    projects: Mutex<HashMap<SessionId, ProjectId>>,
}

impl InMemoryUsageRepo {
    pub fn link(&self, session_id: SessionId, project_id: ProjectId) {
        self.projects.lock().unwrap().insert(session_id, project_id);
    }
    pub fn rows(&self) -> Vec<AgentUsage> {
        self.rows.lock().unwrap().clone()
    }
}

impl UsageRepo for InMemoryUsageRepo {
    fn record(&self, usages: &[AgentUsage]) -> CoreResult<Vec<AgentUsage>> {
        let mut rows = self.rows.lock().unwrap();
        let mut inserted = Vec::new();
        for u in usages {
            if !rows.iter().any(|r| r.message_id == u.message_id) {
                rows.push(u.clone());
                inserted.push(u.clone());
            }
        }
        Ok(inserted)
    }
    fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals> {
        let rows = self.rows.lock().unwrap();
        let mine: Vec<AgentUsage> = rows
            .iter()
            .filter(|u| &u.session_id == session_id)
            .cloned()
            .collect();
        Ok(UsageTotals::from_usages(&mine))
    }
    fn project_totals(
        &self,
        project_id: &ProjectId,
        since: DateTime<Utc>,
    ) -> CoreResult<UsageTotals> {
        let projects = self.projects.lock().unwrap();
        let rows = self.rows.lock().unwrap();
        let mine: Vec<AgentUsage> = rows
            .iter()
            .filter(|u| projects.get(&u.session_id) == Some(project_id) && u.ts >= since)
            .cloned()
            .collect();
        Ok(UsageTotals::from_usages(&mine))
    }
}

/// Fuente de telemetría controlada por el test: cada `poll` devuelve el siguiente lote.
#[derive(Clone, Default)]
pub struct FakeTelemetry {
    queue: Arc<Mutex<VecDeque<TelemetryBatch>>>,
    polls: Arc<AtomicUsize>,
    fail: Arc<AtomicBool>,
}

impl FakeTelemetry {
    /// Lote solo de uso.
    pub fn push(&self, usage: Vec<AgentUsage>) {
        self.push_batch(TelemetryBatch {
            usage,
            tools: vec![],
        });
    }
    pub fn push_batch(&self, batch: TelemetryBatch) {
        self.queue.lock().unwrap().push_back(batch);
    }
    /// El siguiente `poll` falla.
    pub fn fail_next(&self) {
        self.fail.store(true, Ordering::SeqCst);
    }
    pub fn polls(&self) -> usize {
        self.polls.load(Ordering::SeqCst)
    }
    pub fn source(&self) -> Box<dyn TelemetrySource> {
        Box::new(FakeSource(self.clone()))
    }
}

struct FakeSource(FakeTelemetry);

impl TelemetrySource for FakeSource {
    fn poll(&mut self) -> CoreResult<TelemetryBatch> {
        self.0.polls.fetch_add(1, Ordering::SeqCst);
        if self.0.fail.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Agent("fuente falsa rota".into()));
        }
        Ok(self.0.queue.lock().unwrap().pop_front().unwrap_or_default())
    }
}

use crate::ports::{ActiveSpan, ActivityRepo, SessionSpan, UsagePoint};

/// Repo de actividad en memoria. Aplica los mismos filtros de rango que el real;
/// la exclusión de arranques fallidos es cosa del repo real (aquí no hay sesiones).
#[derive(Default)]
pub struct FakeActivityRepo {
    pub spans: Mutex<Vec<ActiveSpan>>,
    pub sessions: Mutex<Vec<SessionSpan>>,
    pub usage: Mutex<Vec<UsagePoint>>,
}

impl ActivityRepo for FakeActivityRepo {
    fn active_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<ActiveSpan>> {
        Ok(self
            .spans
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.end > from && s.start < to)
            .cloned()
            .collect())
    }
    fn session_spans(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> CoreResult<Vec<SessionSpan>> {
        Ok(self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.started_at < to && s.ended_at.is_none_or(|e| e > from))
            .cloned()
            .collect())
    }
    fn usage_points(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<UsagePoint>> {
        Ok(self
            .usage
            .lock()
            .unwrap()
            .iter()
            .filter(|u| u.ts >= from && u.ts < to)
            .cloned()
            .collect())
    }
}

use crate::domain::{ToolCall, ToolEvent};
use crate::ports::ToolCallRepo;

/// Repo de llamadas en memoria con la misma semántica idempotente que el real.
#[derive(Default)]
pub struct InMemoryToolCallRepo {
    calls: Mutex<Vec<ToolCall>>,
    projects: Mutex<HashMap<SessionId, ProjectId>>,
    sessions: Mutex<Vec<Session>>,
    scanned: Mutex<HashSet<SessionId>>,
}

impl InMemoryToolCallRepo {
    pub fn link(&self, session_id: SessionId, project_id: ProjectId) {
        self.projects.lock().unwrap().insert(session_id, project_id);
    }
    /// Registra una sesión (para `unscanned_sessions`) y su proyecto.
    pub fn add_session(&self, session: Session) {
        self.link(session.id, session.project_id);
        self.sessions.lock().unwrap().push(session);
    }
    pub fn calls(&self) -> Vec<ToolCall> {
        self.calls.lock().unwrap().clone()
    }
    pub fn is_scanned(&self, id: &SessionId) -> bool {
        self.scanned.lock().unwrap().contains(id)
    }
}

impl ToolCallRepo for InMemoryToolCallRepo {
    fn record(&self, events: &[ToolEvent]) -> CoreResult<usize> {
        let mut calls = self.calls.lock().unwrap();
        let mut changed = 0;
        for e in events {
            match e {
                ToolEvent::Started {
                    tool_use_id,
                    session_id,
                    name,
                    server,
                    detail,
                    sidechain,
                    ts,
                } => {
                    if !calls.iter().any(|c| &c.tool_use_id == tool_use_id) {
                        calls.push(ToolCall {
                            tool_use_id: tool_use_id.clone(),
                            session_id: *session_id,
                            name: name.clone(),
                            server: server.clone(),
                            detail: detail.clone(),
                            sidechain: *sidechain,
                            started_at: *ts,
                            ended_at: None,
                            is_error: None,
                        });
                        changed += 1;
                    }
                }
                ToolEvent::Finished {
                    tool_use_id,
                    ts,
                    is_error,
                } => {
                    if let Some(c) = calls
                        .iter_mut()
                        .find(|c| &c.tool_use_id == tool_use_id && c.ended_at.is_none())
                    {
                        c.ended_at = Some(*ts);
                        c.is_error = Some(*is_error);
                        changed += 1;
                    }
                }
            }
        }
        Ok(changed)
    }
    fn session_calls(&self, session_id: &SessionId) -> CoreResult<Vec<ToolCall>> {
        let mut out: Vec<ToolCall> = self
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| &c.session_id == session_id)
            .cloned()
            .collect();
        out.sort_by_key(|c| c.started_at);
        Ok(out)
    }
    fn range_calls(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<Vec<ToolCall>> {
        let projects = self.projects.lock().unwrap();
        let mut out: Vec<ToolCall> = self
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.started_at >= from && c.started_at < to)
            .filter(|c| project_id.is_none_or(|p| projects.get(&c.session_id) == Some(p)))
            .cloned()
            .collect();
        out.sort_by_key(|c| c.started_at);
        Ok(out)
    }
    fn unscanned_sessions(&self) -> CoreResult<Vec<Session>> {
        let scanned = self.scanned.lock().unwrap();
        let mut out: Vec<Session> = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.ended_at.is_some() && !scanned.contains(&s.id))
            .cloned()
            .collect();
        out.sort_by_key(|s| s.started_at);
        Ok(out)
    }
    fn mark_scanned(&self, session_id: &SessionId) -> CoreResult<()> {
        self.scanned.lock().unwrap().insert(*session_id);
        Ok(())
    }
}

use std::path::{Path, PathBuf};

use crate::domain::{Commit, FileChange, LineDelta, PendingSnapshot};
use crate::ports::{GIT_UNAVAILABLE, SessionPendingRepo, VcsProvider};

pub fn commit(hash: &str, email: &str, ts: DateTime<Utc>, files: &[(&str, u64, u64)]) -> Commit {
    Commit {
        hash: hash.into(),
        author_name: email.split('@').next().unwrap_or(email).into(),
        author_email: email.into(),
        ts,
        files: files
            .iter()
            .map(|(p, a, r)| FileChange {
                path: p.to_string(),
                added: *a,
                removed: *r,
            })
            .collect(),
    }
}

/// VCS controlado por el test. `pending` devuelve las fotos encoladas en orden
/// (vacía si no quedan): primero las de esa ruta y luego las globales. Los commits
/// sin ruta valen para cualquier ruta. Cuenta las llamadas a `pending`.
#[derive(Default)]
pub struct FakeVcs {
    repos: Mutex<HashSet<PathBuf>>,
    commits: Mutex<Vec<(Option<PathBuf>, Commit)>>,
    snapshots: Mutex<VecDeque<PendingSnapshot>>,
    snapshots_at: Mutex<HashMap<PathBuf, VecDeque<PendingSnapshot>>>,
    pending_calls: AtomicUsize,
    unavailable: AtomicBool,
    fail_commits: AtomicBool,
    fail_pending: AtomicBool,
}

impl FakeVcs {
    pub fn add_repo(&self, path: &Path) {
        self.repos.lock().unwrap().insert(path.to_path_buf());
    }
    pub fn push_commit(&self, c: Commit) {
        self.commits.lock().unwrap().push((None, c));
    }
    /// Commit que solo ve `path`.
    pub fn push_commit_at(&self, path: &Path, c: Commit) {
        self.commits
            .lock()
            .unwrap()
            .push((Some(path.to_path_buf()), c));
    }
    pub fn push_pending(&self, s: PendingSnapshot) {
        self.snapshots.lock().unwrap().push_back(s);
    }
    /// Foto que solo devuelve `pending(path)`.
    pub fn push_pending_at(&self, path: &Path, s: PendingSnapshot) {
        self.snapshots_at
            .lock()
            .unwrap()
            .entry(path.to_path_buf())
            .or_default()
            .push_back(s);
    }
    pub fn set_unavailable(&self) {
        self.unavailable.store(true, Ordering::SeqCst);
    }
    pub fn fail_commits(&self) {
        self.fail_commits.store(true, Ordering::SeqCst);
    }
    pub fn fail_pending(&self) {
        self.fail_pending.store(true, Ordering::SeqCst);
    }
    pub fn pending_calls(&self) -> usize {
        self.pending_calls.load(Ordering::SeqCst)
    }
}

impl VcsProvider for FakeVcs {
    fn is_repo(&self, path: &Path) -> CoreResult<bool> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(CoreError::Vcs(GIT_UNAVAILABLE.into()));
        }
        Ok(self.repos.lock().unwrap().contains(path))
    }
    fn commits(
        &self,
        path: &Path,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> CoreResult<Vec<Commit>> {
        if self.fail_commits.load(Ordering::SeqCst) {
            return Err(CoreError::Vcs("log roto".into()));
        }
        Ok(self
            .commits
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, c)| p.as_deref().is_none_or(|p| p == path) && c.ts >= from && c.ts < to)
            .map(|(_, c)| c.clone())
            .collect())
    }
    fn pending(&self, path: &Path) -> CoreResult<PendingSnapshot> {
        self.pending_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_pending.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Vcs("diff roto".into()));
        }
        if let Some(s) = self
            .snapshots_at
            .lock()
            .unwrap()
            .get_mut(path)
            .and_then(VecDeque::pop_front)
        {
            return Ok(s);
        }
        Ok(self
            .snapshots
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_default())
    }
}

#[derive(Default)]
pub struct InMemorySessionPendingRepo {
    rows: Mutex<HashMap<SessionId, LineDelta>>,
}

impl InMemorySessionPendingRepo {
    pub fn get(&self, id: &SessionId) -> Option<LineDelta> {
        self.rows.lock().unwrap().get(id).copied()
    }
}

impl SessionPendingRepo for InMemorySessionPendingRepo {
    fn save(&self, id: &SessionId, delta: &LineDelta) -> CoreResult<()> {
        self.rows.lock().unwrap().insert(*id, *delta);
        Ok(())
    }
    fn get_many(&self, ids: &[SessionId]) -> CoreResult<HashMap<SessionId, LineDelta>> {
        let rows = self.rows.lock().unwrap();
        Ok(ids
            .iter()
            .filter_map(|id| rows.get(id).map(|d| (*id, *d)))
            .collect())
    }
}

#[cfg(test)]
mod git_fake_tests {
    use super::*;
    use crate::ports::VcsProvider;
    use chrono::TimeZone;

    #[test]
    fn fake_vcs_filters_commits_by_half_open_range_and_pops_snapshots() {
        let vcs = FakeVcs::default();
        let dir = std::env::temp_dir();
        vcs.add_repo(&dir);
        let t0 = Utc.with_ymd_and_hms(2026, 11, 9, 12, 0, 0).unwrap();
        vcs.push_commit(commit("1", "a@x", t0, &[("a.rs", 1, 0)]));
        vcs.push_commit(commit("2", "a@x", t0 + Duration::seconds(60), &[]));
        assert!(vcs.is_repo(&dir).unwrap());
        let got = vcs.commits(&dir, t0, t0 + Duration::seconds(60)).unwrap();
        assert_eq!(got.len(), 1);
        vcs.push_pending([("a.rs".to_string(), (1, 0))].into());
        assert_eq!(vcs.pending(&dir).unwrap().len(), 1);
        assert!(vcs.pending(&dir).unwrap().is_empty());
        let other = dir.join("otro");
        vcs.push_commit_at(&other, commit("3", "a@x", t0, &[]));
        assert_eq!(
            vcs.commits(&other, t0, t0 + Duration::seconds(1))
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            vcs.commits(&dir, t0, t0 + Duration::seconds(1))
                .unwrap()
                .len(),
            1
        );
        vcs.push_pending([("g.rs".to_string(), (1, 0))].into());
        vcs.push_pending_at(&other, [("o.rs".to_string(), (2, 0))].into());
        assert!(vcs.pending(&other).unwrap().contains_key("o.rs"));
        assert!(vcs.pending(&other).unwrap().contains_key("g.rs"));
        vcs.set_unavailable();
        assert_eq!(
            vcs.is_repo(&dir),
            Err(CoreError::Vcs(GIT_UNAVAILABLE.into()))
        );
    }
}
use crate::domain::{
    Milestone, MilestoneId, Progress, Task, TaskComment, TaskDep, TaskId, progress,
};
use crate::ports::{CommentRepo, MilestoneRepo, TaskRepo};

/// Hitos, tareas y dependencias en memoria; imita las FK de SQLite
/// (borrar un hito deja sus tareas sin hito; borrar una tarea borra sus dependencias
/// y sus comentarios).
#[derive(Default)]
pub struct InMemoryTaskStore {
    milestones: Mutex<Vec<Milestone>>,
    tasks: Mutex<Vec<Task>>,
    deps: Mutex<Vec<TaskDep>>,
    comments: Mutex<Vec<TaskComment>>,
}

impl MilestoneRepo for InMemoryTaskStore {
    fn insert(&self, m: &Milestone) -> CoreResult<()> {
        self.milestones.lock().unwrap().push(m.clone());
        Ok(())
    }
    fn update(&self, m: &Milestone) -> CoreResult<()> {
        let mut items = self.milestones.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|x| x.id == m.id)
            .ok_or_else(|| CoreError::NotFound(format!("hito {}", m.id)))?;
        *slot = m.clone();
        Ok(())
    }
    fn delete(&self, id: &MilestoneId) -> CoreResult<()> {
        let mut items = self.milestones.lock().unwrap();
        let before = items.len();
        items.retain(|x| x.id != *id);
        if items.len() == before {
            return Err(CoreError::NotFound(format!("hito {id}")));
        }
        for t in self.tasks.lock().unwrap().iter_mut() {
            if t.milestone_id == Some(*id) {
                t.milestone_id = None;
            }
        }
        Ok(())
    }
    fn get(&self, id: &MilestoneId) -> CoreResult<Option<Milestone>> {
        Ok(self
            .milestones
            .lock()
            .unwrap()
            .iter()
            .find(|x| x.id == *id)
            .cloned())
    }
    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Milestone>> {
        let mut out: Vec<Milestone> = self
            .milestones
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.project_id == *project_id)
            .cloned()
            .collect();
        out.sort_by_key(|m| (m.due.is_none(), m.due, m.created_at));
        Ok(out)
    }
}

impl TaskRepo for InMemoryTaskStore {
    fn insert(&self, t: &Task) -> CoreResult<()> {
        self.tasks.lock().unwrap().push(t.clone());
        Ok(())
    }
    fn update(&self, t: &Task) -> CoreResult<()> {
        let mut items = self.tasks.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|x| x.id == t.id)
            .ok_or_else(|| CoreError::NotFound(format!("tarea {}", t.id)))?;
        *slot = t.clone();
        Ok(())
    }
    fn delete(&self, id: &TaskId) -> CoreResult<()> {
        let mut items = self.tasks.lock().unwrap();
        let before = items.len();
        items.retain(|x| x.id != *id);
        if items.len() == before {
            return Err(CoreError::NotFound(format!("tarea {id}")));
        }
        self.deps
            .lock()
            .unwrap()
            .retain(|d| d.task_id != *id && d.blocked_by != *id);
        self.comments.lock().unwrap().retain(|c| c.task_id != *id);
        Ok(())
    }
    fn get(&self, id: &TaskId) -> CoreResult<Option<Task>> {
        Ok(self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .find(|x| x.id == *id)
            .cloned())
    }
    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Task>> {
        let mut out: Vec<Task> = self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.project_id == *project_id)
            .cloned()
            .collect();
        out.sort_by_key(|t| (t.position, t.created_at));
        Ok(out)
    }
    fn max_position(
        &self,
        project_id: &ProjectId,
        milestone_id: Option<&MilestoneId>,
    ) -> CoreResult<Option<i64>> {
        Ok(self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.project_id == *project_id && t.milestone_id.as_ref() == milestone_id)
            .map(|t| t.position)
            .max())
    }
    fn swap_positions(&self, a: &TaskId, b: &TaskId) -> CoreResult<()> {
        let mut items = self.tasks.lock().unwrap();
        let pa = items.iter().find(|t| t.id == *a).map(|t| t.position);
        let pb = items.iter().find(|t| t.id == *b).map(|t| t.position);
        let (Some(pa), Some(pb)) = (pa, pb) else {
            return Err(CoreError::NotFound("tarea".into()));
        };
        for t in items.iter_mut() {
            if t.id == *a {
                t.position = pb;
            } else if t.id == *b {
                t.position = pa;
            }
        }
        Ok(())
    }
    fn deps_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<TaskDep>> {
        let tasks = self.tasks.lock().unwrap();
        let ids: HashSet<TaskId> = tasks
            .iter()
            .filter(|t| t.project_id == *project_id)
            .map(|t| t.id)
            .collect();
        Ok(self
            .deps
            .lock()
            .unwrap()
            .iter()
            .filter(|d| ids.contains(&d.task_id))
            .copied()
            .collect())
    }
    fn add_dep(&self, dep: &TaskDep) -> CoreResult<()> {
        let mut deps = self.deps.lock().unwrap();
        if !deps.contains(dep) {
            deps.push(*dep);
        }
        Ok(())
    }
    fn remove_dep(&self, dep: &TaskDep) -> CoreResult<()> {
        self.deps.lock().unwrap().retain(|d| d != dep);
        Ok(())
    }
    fn progress_by_project(&self) -> CoreResult<Vec<(ProjectId, Progress)>> {
        let tasks = self.tasks.lock().unwrap();
        let mut by: HashMap<ProjectId, Vec<&Task>> = HashMap::new();
        for t in tasks.iter() {
            by.entry(t.project_id).or_default().push(t);
        }
        Ok(by
            .into_iter()
            .map(|(pid, ts)| (pid, progress(ts)))
            .collect())
    }
}

impl CommentRepo for InMemoryTaskStore {
    fn add(&self, c: &TaskComment) -> CoreResult<()> {
        self.comments.lock().unwrap().push(c.clone());
        Ok(())
    }
    fn list_for_task(&self, task_id: &TaskId) -> CoreResult<Vec<TaskComment>> {
        let mut out: Vec<TaskComment> = self
            .comments
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.task_id == *task_id)
            .cloned()
            .collect();
        out.sort_by_key(|c| c.created_at);
        Ok(out)
    }
    fn counts_for_project(&self, project_id: &ProjectId) -> CoreResult<HashMap<TaskId, usize>> {
        let ids: HashSet<TaskId> = self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.project_id == *project_id)
            .map(|t| t.id)
            .collect();
        let mut out = HashMap::new();
        for c in self.comments.lock().unwrap().iter() {
            if ids.contains(&c.task_id) {
                *out.entry(c.task_id).or_insert(0) += 1;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod task_store_tests {
    use super::*;
    use crate::domain::{NewMilestone, NewTask};

    #[test]
    fn deleting_milestone_and_task_mimics_foreign_keys() {
        let store = InMemoryTaskStore::default();
        let pid = ProjectId::new();
        let now = Utc::now();
        let m = Milestone::create(
            NewMilestone {
                project_id: pid,
                title: "M".into(),
                due: None,
            },
            now,
        )
        .unwrap();
        MilestoneRepo::insert(&store, &m).unwrap();
        let new = |title: &str| NewTask {
            project_id: pid,
            milestone_id: Some(m.id),
            title: title.into(),
            body: String::new(),
            repo_id: None,
        };
        let a = Task::create(new("a"), 0, now).unwrap();
        let b = Task::create(new("b"), 1, now).unwrap();
        TaskRepo::insert(&store, &a).unwrap();
        TaskRepo::insert(&store, &b).unwrap();
        store
            .add_dep(&TaskDep {
                task_id: b.id,
                blocked_by: a.id,
            })
            .unwrap();
        store
            .add_dep(&TaskDep {
                task_id: b.id,
                blocked_by: a.id,
            })
            .unwrap();
        assert_eq!(store.deps_by_project(&pid).unwrap().len(), 1);

        MilestoneRepo::delete(&store, &m.id).unwrap();
        assert!(
            TaskRepo::get(&store, &a.id)
                .unwrap()
                .unwrap()
                .milestone_id
                .is_none()
        );
        TaskRepo::delete(&store, &a.id).unwrap();
        assert!(store.deps_by_project(&pid).unwrap().is_empty());
        assert!(TaskRepo::delete(&store, &a.id).is_err());
    }
}

use crate::domain::{Step, StepDep, StepId, StepStatus};
use crate::ports::StepRepo;

/// Pasos y dependencias en memoria; imita `UNIQUE(project_id, key)` y la transacción.
#[derive(Default)]
pub struct InMemoryStepRepo {
    steps: Mutex<Vec<Step>>,
    deps: Mutex<Vec<StepDep>>,
}

impl StepRepo for InMemoryStepRepo {
    fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<Step>> {
        let mut out: Vec<Step> = self
            .steps
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.project_id == *project_id)
            .cloned()
            .collect();
        out.sort_by_key(|s| s.position);
        Ok(out)
    }
    fn deps(&self, project_id: &ProjectId) -> CoreResult<Vec<StepDep>> {
        let ids: Vec<StepId> = self.list(project_id)?.iter().map(|s| s.id).collect();
        Ok(self
            .deps
            .lock()
            .unwrap()
            .iter()
            .filter(|d| ids.contains(&d.step_id))
            .copied()
            .collect())
    }
    fn get(&self, id: &StepId) -> CoreResult<Option<Step>> {
        Ok(self
            .steps
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.id == *id)
            .cloned())
    }
    fn insert_pipeline(&self, steps: &[Step], deps: &[StepDep]) -> CoreResult<()> {
        let mut items = self.steps.lock().unwrap();
        let clash = steps.iter().any(|n| {
            items
                .iter()
                .any(|s| s.project_id == n.project_id && s.key == n.key)
        });
        if clash {
            return Err(CoreError::Storage(
                "UNIQUE constraint failed: steps.project_id, steps.key".into(),
            ));
        }
        items.extend(steps.iter().cloned());
        self.deps.lock().unwrap().extend_from_slice(deps);
        Ok(())
    }
    fn update(&self, step: &Step) -> CoreResult<()> {
        let mut items = self.steps.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|s| s.id == step.id)
            .ok_or_else(|| CoreError::NotFound(format!("paso {}", step.id)))?;
        *slot = step.clone();
        Ok(())
    }
    fn reset_in_progress(&self, now: DateTime<Utc>) -> CoreResult<Vec<ProjectId>> {
        let mut out = Vec::new();
        for s in self.steps.lock().unwrap().iter_mut() {
            if s.status == StepStatus::InProgress {
                s.status = StepStatus::Review;
                s.updated_at = now;
                if !out.contains(&s.project_id) {
                    out.push(s.project_id);
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod step_store_tests {
    use super::*;
    use crate::domain::instantiate_pipeline;

    #[test]
    fn stores_pipelines_per_project_and_resets_running_steps() {
        let repo = InMemoryStepRepo::default();
        let now = Utc::now();
        let (a, b) = (ProjectId::new(), ProjectId::new());
        let (sa, da) = instantiate_pipeline(a, now);
        let (sb, db) = instantiate_pipeline(b, now);
        repo.insert_pipeline(&sa, &da).unwrap();
        repo.insert_pipeline(&sb, &db).unwrap();
        assert!(repo.insert_pipeline(&sa, &da).is_err());
        assert_eq!(repo.list(&a).unwrap().len(), 8);
        assert_eq!(repo.deps(&a).unwrap(), da);

        let mut s = repo.get(&sa[1].id).unwrap().unwrap();
        s.started(SessionId::new(), now);
        repo.update(&s).unwrap();
        assert_eq!(repo.reset_in_progress(now).unwrap(), vec![a]);
        assert_eq!(repo.get(&s.id).unwrap().unwrap().status, StepStatus::Review);
        assert!(repo.reset_in_progress(now).unwrap().is_empty());
    }
}

// ---------------------------------------------------------------- Repos

use crate::domain::{NewRepo, Repo, RepoId};
use crate::ports::RepoRepo;

#[derive(Default)]
pub struct InMemoryRepoRepo {
    items: Mutex<Vec<Repo>>,
}

impl RepoRepo for InMemoryRepoRepo {
    fn insert(&self, repo: &Repo) -> CoreResult<()> {
        self.items.lock().unwrap().push(repo.clone());
        Ok(())
    }
    fn update(&self, repo: &Repo) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|r| r.id == repo.id)
            .ok_or_else(|| CoreError::NotFound(format!("repo {}", repo.id)))?;
        *slot = repo.clone();
        Ok(())
    }
    fn get(&self, id: &RepoId) -> CoreResult<Option<Repo>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.id == *id)
            .cloned())
    }
    fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>> {
        let mut out: Vec<Repo> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.project_id == *project_id && (include_archived || !r.archived))
            .cloned()
            .collect();
        out.sort_by_key(|r| r.position);
        Ok(out)
    }
    fn list_all_active(&self) -> CoreResult<Vec<Repo>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|r| !r.archived)
            .cloned()
            .collect())
    }
    fn swap_positions(&self, a: &RepoId, b: &RepoId) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let pa = items
            .iter()
            .position(|r| r.id == *a)
            .ok_or_else(|| CoreError::NotFound(format!("repo {a}")))?;
        let pb = items
            .iter()
            .position(|r| r.id == *b)
            .ok_or_else(|| CoreError::NotFound(format!("repo {b}")))?;
        let tmp = items[pa].position;
        items[pa].position = items[pb].position;
        items[pb].position = tmp;
        Ok(())
    }
}

/// Crea y guarda un repo al final del proyecto. Para tests.
pub fn seed_repo(repos: &dyn RepoRepo, project_id: ProjectId, name: &str, path: PathBuf) -> Repo {
    let position = repos
        .list(&project_id, true)
        .unwrap()
        .last()
        .map_or(0, |r| r.position + 1);
    let repo = Repo::create(
        NewRepo {
            project_id,
            name: name.into(),
            path,
        },
        position,
    )
    .unwrap();
    repos.insert(&repo).unwrap();
    repo
}

#[cfg(test)]
mod repo_fake_tests {
    use super::*;

    #[test]
    fn list_orders_by_position_and_filters_archived() {
        let repos = InMemoryRepoRepo::default();
        let pid = ProjectId::new();
        let a = seed_repo(&repos, pid, "a", std::env::temp_dir().join("a"));
        let mut b = seed_repo(&repos, pid, "b", std::env::temp_dir().join("b"));
        repos.swap_positions(&a.id, &b.id).unwrap();
        let names: Vec<String> = repos
            .list(&pid, false)
            .unwrap()
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, vec!["b", "a"]);
        b.archived = true;
        b.position = 0;
        repos.update(&b).unwrap();
        assert_eq!(repos.list(&pid, false).unwrap().len(), 1);
        assert_eq!(repos.list(&pid, true).unwrap().len(), 2);
        assert_eq!(repos.list_all_active().unwrap().len(), 1);
    }
}

/// Contador de terminales vivas fijo.
pub struct FixedLive(pub usize);

impl crate::services::LiveSessionCounter for FixedLive {
    fn live_in_repo(&self, _repo_id: &RepoId) -> usize {
        self.0
    }
}

/// Crea y guarda un proyecto con su primer repo en `path`. Para tests.
pub fn seed_project(
    projects: &dyn ProjectRepo,
    repos: &dyn RepoRepo,
    name: &str,
    path: PathBuf,
) -> (Project, Repo) {
    let project = Project::create(
        crate::domain::NewProject {
            name: name.into(),
            path: path.clone(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        Utc::now(),
    )
    .unwrap();
    projects.insert(&project).unwrap();
    let repo = seed_repo(repos, project.id, "", path);
    (project, repo)
}

// ---------------------------------------------------------------- Documentos

use crate::domain::{Doc, DocId, DocSummary};
use crate::ports::DocRepo;

#[derive(Default)]
pub struct InMemoryDocRepo {
    items: Mutex<Vec<Doc>>,
}

impl DocRepo for InMemoryDocRepo {
    fn insert(&self, d: &Doc) -> CoreResult<()> {
        self.items.lock().unwrap().push(d.clone());
        Ok(())
    }
    fn update(&self, d: &Doc) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|x| x.id == d.id)
            .ok_or_else(|| CoreError::NotFound(format!("documento {}", d.id)))?;
        *slot = d.clone();
        Ok(())
    }
    fn get(&self, id: &DocId) -> CoreResult<Option<Doc>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .iter()
            .find(|d| d.id == *id)
            .cloned())
    }
    fn list_for_project(&self, project_id: &ProjectId) -> CoreResult<Vec<DocSummary>> {
        let mut out: Vec<DocSummary> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|d| d.project_id == *project_id)
            .map(Doc::summary)
            .collect();
        // Como `ORDER BY updated_at DESC, rowid DESC`.
        out.reverse();
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }
    fn delete(&self, id: &DocId) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let before = items.len();
        items.retain(|d| d.id != *id);
        if items.len() == before {
            return Err(CoreError::NotFound(format!("documento {id}")));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- Servidor de herramientas

use crate::ports::{AgentCaller, ToolGrant, ToolServer};

/// Anota los permisos que da y los que revoca. Token: `tok-<session_id>`.
#[derive(Default)]
pub struct FakeToolServer {
    grants: Mutex<Vec<AgentCaller>>,
    revoked: Mutex<Vec<SessionId>>,
    fail_next: AtomicBool,
}

impl FakeToolServer {
    pub fn grants(&self) -> Vec<AgentCaller> {
        self.grants.lock().unwrap().clone()
    }
    pub fn revoked(&self) -> Vec<SessionId> {
        self.revoked.lock().unwrap().clone()
    }
    pub fn fail_next(&self) {
        self.fail_next.store(true, Ordering::SeqCst);
    }
}

impl ToolServer for FakeToolServer {
    fn grant(&self, caller: AgentCaller) -> CoreResult<ToolGrant> {
        if self.fail_next.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Agent("grant falló (fake)".into()));
        }
        let token = format!("tok-{}", caller.session_id);
        self.grants.lock().unwrap().push(caller);
        Ok(ToolGrant {
            name: "orchestator".into(),
            url: "http://fake/mcp".into(),
            token,
        })
    }
    fn revoke(&self, session_id: &SessionId) {
        self.revoked.lock().unwrap().push(*session_id);
    }
}

// ---------------------------------------------------------------- Tracker

use crate::services::{DocDeps, DocService, TaskDeps, TaskService, TrackerDeps, TrackerService};

/// Proyecto "Demo" con repos `back` y `front`, servicios en memoria y una sesión en `back`.
pub struct TrackerFx {
    pub tracker: Arc<TrackerService>,
    pub tasks: Arc<TaskService>,
    pub docs: Arc<DocService>,
    pub projects: Arc<InMemoryProjectRepo>,
    pub repos: Arc<InMemoryRepoRepo>,
    pub steps: Arc<InMemoryStepRepo>,
    pub log: EventLog,
    pub project: Project,
    pub back: Repo,
    pub front: Repo,
    pub caller: AgentCaller,
}

pub fn tracker_fx() -> TrackerFx {
    let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FakeClock::new(now));
    let projects = Arc::new(InMemoryProjectRepo::default());
    let project = Project::create(
        crate::domain::NewProject {
            name: "Demo".into(),
            path: std::env::temp_dir().join("tracker-back"),
            default_agent: "shell".into(),
            tags: vec![],
        },
        now,
    )
    .unwrap();
    projects.insert(&project).unwrap();
    let repos = Arc::new(InMemoryRepoRepo::default());
    let back = seed_repo(
        repos.as_ref(),
        project.id,
        "back",
        std::env::temp_dir().join("tracker-back"),
    );
    let front = seed_repo(
        repos.as_ref(),
        project.id,
        "front",
        std::env::temp_dir().join("tracker-front"),
    );
    let events = Arc::new(EventBus::new());
    let log = EventLog::default();
    log.attach(&events);
    let store = Arc::new(InMemoryTaskStore::default());
    let tasks = Arc::new(TaskService::new(TaskDeps {
        projects: projects.clone(),
        milestones: store.clone(),
        tasks: store.clone(),
        comments: store,
        repos: repos.clone(),
        clock: clock.clone(),
        events: events.clone(),
    }));
    let docs = Arc::new(DocService::new(DocDeps {
        projects: projects.clone(),
        docs: Arc::new(InMemoryDocRepo::default()),
        repos: repos.clone(),
        clock: clock.clone(),
        events,
    }));
    let steps = Arc::new(InMemoryStepRepo::default());
    let tracker = Arc::new(TrackerService::new(TrackerDeps {
        tasks: tasks.clone(),
        docs: docs.clone(),
        projects: projects.clone(),
        repos: repos.clone(),
        steps: steps.clone(),
        clock,
    }));
    let caller = AgentCaller {
        session_id: SessionId::new(),
        project_id: project.id,
        repo_id: Some(back.id),
        all_repos: false,
        step_id: None,
    };
    TrackerFx {
        tracker,
        tasks,
        docs,
        projects,
        repos,
        steps,
        log,
        project,
        back,
        front,
        caller,
    }
}

// ---------------------------------------------------------------- Roles

use crate::domain::{RoleKey, RolePrompt};
use crate::ports::{RolePromptRepo, RoleSource};

#[derive(Default)]
pub struct InMemoryRolePromptRepo {
    items: Mutex<Vec<RolePrompt>>,
}

impl RolePromptRepo for InMemoryRolePromptRepo {
    fn get(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<Option<RolePrompt>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.project_id == *project_id && p.role == role)
            .cloned())
    }
    fn set(&self, prompt: &RolePrompt) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        items.retain(|p| !(p.project_id == prompt.project_id && p.role == prompt.role));
        items.push(prompt.clone());
        Ok(())
    }
    fn delete(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<()> {
        self.items
            .lock()
            .unwrap()
            .retain(|p| !(p.project_id == *project_id && p.role == role));
        Ok(())
    }
}

/// Prompt de sistema predecible: `rol:<key>`.
#[derive(Default)]
pub struct FakeRoleSource;

impl RoleSource for FakeRoleSource {
    fn system_prompt(&self, _project_id: &ProjectId, role: RoleKey) -> CoreResult<String> {
        Ok(format!("rol:{}", role.as_str()))
    }
}
