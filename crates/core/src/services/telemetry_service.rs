use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};

use crate::CoreResult;
use crate::domain::{AgentUsage, ProjectId, SessionId, UsageTotals};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{PricingTable, TelemetryBatch, TelemetrySource, ToolCallRepo, UsageRepo};

struct Tracked {
    project_id: ProjectId,
    source: Box<dyn TelemetrySource>,
}

/// Sondea las fuentes de telemetría de las sesiones vivas, pone precio, guarda
/// (deduplicando por `message_id`) y publica `UsageRecorded` con lo realmente nuevo.
/// Las llamadas a herramientas se guardan igual (idempotente) y publican `ToolsRecorded`.
/// Locks: mapa → fuente; ninguno se tiene tomado al guardar ni al publicar.
pub struct TelemetryService {
    usage: Arc<dyn UsageRepo>,
    tools: Arc<dyn ToolCallRepo>,
    pricing: Arc<dyn PricingTable>,
    events: Arc<EventBus>,
    sources: Mutex<HashMap<SessionId, Arc<Mutex<Tracked>>>>,
}

impl TelemetryService {
    pub fn new(
        usage: Arc<dyn UsageRepo>,
        tools: Arc<dyn ToolCallRepo>,
        pricing: Arc<dyn PricingTable>,
        events: Arc<EventBus>,
    ) -> Self {
        Self {
            usage,
            tools,
            pricing,
            events,
            sources: Mutex::new(HashMap::new()),
        }
    }

    pub fn register(
        &self,
        session_id: SessionId,
        project_id: ProjectId,
        source: Box<dyn TelemetrySource>,
    ) {
        self.sources.lock().unwrap().insert(
            session_id,
            Arc::new(Mutex::new(Tracked { project_id, source })),
        );
    }

    pub fn active_count(&self) -> usize {
        self.sources.lock().unwrap().len()
    }

    /// Sondea todas las fuentes. Un fallo no impide sondear las demás; se devuelve el primero.
    pub fn poll_all(&self) -> CoreResult<()> {
        let tracked: Vec<(SessionId, Arc<Mutex<Tracked>>)> = self
            .sources
            .lock()
            .unwrap()
            .iter()
            .map(|(id, t)| (*id, t.clone()))
            .collect();
        let mut first_err = None;
        for (session_id, tracked) in tracked {
            let (project_id, batch) = {
                let mut t = tracked.lock().unwrap();
                (t.project_id, t.source.poll())
            };
            if let Err(err) = batch.and_then(|b| self.ingest(session_id, project_id, b)) {
                first_err.get_or_insert(err);
            }
        }
        first_err.map_or(Ok(()), Err)
    }

    /// Última lectura de la fuente y baja del registro. Sin fuente registrada no hace nada.
    pub fn finish(&self, session_id: &SessionId) -> CoreResult<()> {
        let Some(tracked) = self.sources.lock().unwrap().remove(session_id) else {
            return Ok(());
        };
        let (project_id, batch) = {
            let mut t = tracked.lock().unwrap();
            (t.project_id, t.source.poll())
        };
        self.ingest(*session_id, project_id, batch?)?;
        self.tools.mark_scanned(session_id)
    }

    pub fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals> {
        self.usage.session_totals(session_id)
    }

    pub fn project_totals(
        &self,
        project_id: &ProjectId,
        since: DateTime<Utc>,
    ) -> CoreResult<UsageTotals> {
        self.usage.project_totals(project_id, since)
    }

    fn ingest(
        &self,
        session_id: SessionId,
        project_id: ProjectId,
        batch: TelemetryBatch,
    ) -> CoreResult<()> {
        let TelemetryBatch { usage, tools } = batch;
        self.record_usage(session_id, project_id, usage)?;
        if !tools.is_empty() && self.tools.record(&tools)? > 0 {
            self.events.publish(&DomainEvent::ToolsRecorded {
                session_id,
                project_id,
            });
        }
        Ok(())
    }

    fn record_usage(
        &self,
        session_id: SessionId,
        project_id: ProjectId,
        usage: Vec<AgentUsage>,
    ) -> CoreResult<()> {
        if usage.is_empty() {
            return Ok(());
        }
        let priced: Vec<AgentUsage> = usage
            .into_iter()
            .map(|mut u| {
                match self.pricing.price(&u) {
                    Some(cost) => {
                        u.cost_usd = cost;
                        u.priced = true;
                    }
                    None => {
                        u.cost_usd = 0.0;
                        u.priced = false;
                    }
                }
                u
            })
            .collect();
        let inserted = self.usage.record(&priced)?;
        if !inserted.is_empty() {
            self.events.publish(&DomainEvent::UsageRecorded {
                session_id,
                project_id,
                added: UsageTotals::from_usages(&inserted),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CoreError;
    use crate::domain::ToolEvent;
    use crate::testing::*;

    struct Fx {
        svc: TelemetryService,
        repo: Arc<InMemoryUsageRepo>,
        tools: Arc<InMemoryToolCallRepo>,
        log: EventLog,
        tel: FakeTelemetry,
        sid: SessionId,
        pid: ProjectId,
    }

    fn fx() -> Fx {
        let repo = Arc::new(InMemoryUsageRepo::default());
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        let tools = Arc::new(InMemoryToolCallRepo::default());
        let svc = TelemetryService::new(
            repo.clone(),
            tools.clone(),
            Arc::new(FakePricing { per_token: 0.5 }),
            events,
        );
        let tel = FakeTelemetry::default();
        let (sid, pid) = (SessionId::new(), ProjectId::new());
        repo.link(sid, pid);
        svc.register(sid, pid, tel.source());
        Fx {
            svc,
            repo,
            tools,
            log,
            tel,
            sid,
            pid,
        }
    }

    #[test]
    fn poll_all_prices_records_and_publishes() {
        let f = fx();
        f.tel
            .push(vec![usage(f.sid, "m1", 10, 2), usage(f.sid, "m2", 4, 4)]);
        f.svc.poll_all().unwrap();
        let rows = f.repo.rows();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|u| u.priced));
        assert_eq!(rows[0].cost_usd, 6.0);
        match f.log.events().as_slice() {
            [
                DomainEvent::UsageRecorded {
                    session_id,
                    project_id,
                    added,
                },
            ] => {
                assert_eq!((*session_id, *project_id), (f.sid, f.pid));
                assert_eq!((added.input, added.output, added.messages), (14, 6, 2));
                assert_eq!(added.cost_usd, 10.0);
            }
            other => panic!("eventos inesperados: {other:?}"),
        }
    }

    #[test]
    fn duplicates_are_not_recorded_or_published_twice() {
        let f = fx();
        f.tel.push(vec![usage(f.sid, "m1", 1, 1)]);
        f.tel.push(vec![usage(f.sid, "m1", 1, 1)]);
        f.svc.poll_all().unwrap();
        f.svc.poll_all().unwrap();
        f.svc.poll_all().unwrap();
        assert_eq!(f.repo.rows().len(), 1);
        assert_eq!(f.log.events().len(), 1);
    }

    #[test]
    fn unpriced_model_is_flagged() {
        let f = fx();
        let mut u = usage(f.sid, "m1", 5, 5);
        u.model = "unpriced".into();
        f.tel.push(vec![u]);
        f.svc.poll_all().unwrap();
        let row = &f.repo.rows()[0];
        assert!(!row.priced);
        assert_eq!(row.cost_usd, 0.0);
        assert_eq!(f.svc.session_totals(&f.sid).unwrap().unpriced_messages, 1);
    }

    #[test]
    fn finish_polls_once_more_and_unregisters() {
        let f = fx();
        f.tel.push(vec![usage(f.sid, "m1", 1, 1)]);
        f.svc.finish(&f.sid).unwrap();
        assert_eq!(f.repo.rows().len(), 1);
        assert_eq!(f.svc.active_count(), 0);
        assert_eq!(f.tel.polls(), 1);
        f.svc.poll_all().unwrap();
        assert_eq!(f.tel.polls(), 1);
        f.svc.finish(&f.sid).unwrap();
    }

    struct FailingSource;

    impl TelemetrySource for FailingSource {
        fn poll(&mut self) -> CoreResult<TelemetryBatch> {
            Err(CoreError::Agent("fuente rota".into()))
        }
    }

    #[test]
    fn a_failing_source_does_not_stop_the_others() {
        let f = fx();
        f.svc
            .register(SessionId::new(), f.pid, Box::new(FailingSource));
        f.tel.push(vec![usage(f.sid, "m1", 1, 1)]);
        assert!(f.svc.poll_all().is_err());
        assert_eq!(f.repo.rows().len(), 1);
    }

    #[test]
    fn project_totals_delegates_to_the_repo() {
        let f = fx();
        f.tel.push(vec![usage(f.sid, "m1", 2, 3)]);
        f.svc.poll_all().unwrap();
        let t = f.svc.project_totals(&f.pid, DateTime::UNIX_EPOCH).unwrap();
        assert_eq!((t.messages, t.input, t.output), (1, 2, 3));
    }

    fn started(id: &str, sid: SessionId) -> ToolEvent {
        ToolEvent::Started {
            tool_use_id: id.into(),
            session_id: sid,
            name: "Bash".into(),
            server: None,
            detail: None,
            sidechain: false,
            ts: DateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn tools_are_recorded_and_published_only_when_something_changed() {
        let f = fx();
        let batch = TelemetryBatch {
            usage: vec![],
            tools: vec![
                started("t1", f.sid),
                ToolEvent::Finished {
                    tool_use_id: "t1".into(),
                    ts: DateTime::UNIX_EPOCH,
                    is_error: false,
                },
            ],
        };
        f.tel.push_batch(batch.clone());
        f.tel.push_batch(batch);
        f.svc.poll_all().unwrap();
        f.svc.poll_all().unwrap();
        assert_eq!(f.tools.calls().len(), 1);
        assert!(f.tools.calls()[0].ended_at.is_some());
        assert_eq!(
            f.log.events(),
            vec![DomainEvent::ToolsRecorded {
                session_id: f.sid,
                project_id: f.pid
            }]
        );
    }

    #[test]
    fn finish_marks_the_session_as_scanned() {
        let f = fx();
        f.tel.push_batch(TelemetryBatch {
            usage: vec![],
            tools: vec![started("t1", f.sid)],
        });
        f.svc.finish(&f.sid).unwrap();
        assert!(f.tools.is_scanned(&f.sid));
        assert_eq!(f.tools.calls().len(), 1);
    }
}
