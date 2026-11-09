//! Fakes en memoria para tests (de este crate y de otros, vía feature "testing").
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};

use crate::domain::{ActivitySegment, Project, ProjectId, Session, SessionId, TimeTotals};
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
/// Sus argumentos reflejan el `LaunchCtx`: `--session <id> [--resume <prev>]`.
pub struct StaticAgent {
    pub id: String,
    pub program: String,
    resumable: bool,
}

impl StaticAgent {
    pub fn new(id: &str, program: &str) -> Self {
        Self {
            id: id.into(),
            program: program.into(),
            resumable: false,
        }
    }

    pub fn resumable(mut self) -> Self {
        self.resumable = true;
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
    fn command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
        let mut args = vec!["--session".to_string(), ctx.session_id.to_string()];
        if let Some(prev) = ctx.resume_from {
            args.extend(["--resume".to_string(), prev.to_string()]);
        }
        Ok(CommandSpec {
            program: self.program.clone(),
            args,
            cwd: project.path.clone(),
            env: vec![],
        })
    }
    fn supports_resume(&self) -> bool {
        self.resumable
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
            .cloned()
            .collect();
        out.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        out.truncate(limit);
        Ok(out)
    }
    fn time_totals(&self, pid: &ProjectId, since: DateTime<Utc>) -> CoreResult<TimeTotals> {
        let map = self.sessions.lock().unwrap();
        let mut t = TimeTotals::default();
        for s in map
            .values()
            .filter(|s| &s.project_id == pid && s.started_at >= since)
        {
            t.total_secs += s.total_secs;
            t.active_secs += s.active_secs;
            t.sessions += 1;
        }
        Ok(t)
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
