use std::sync::Arc;

use chrono::{DateTime, TimeZone};

use crate::domain::periods::day_range;
use crate::domain::{ProjectId, SessionId, ToolStats, aggregate_tools};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{RepoRepo, TelemetryCtx, ToolCallRepo};
use crate::registry::AgentRegistry;
use crate::services::{DASHBOARD_RANGES, session_repo};
use crate::{CoreError, CoreResult};

/// Consultas de herramientas y relleno único del histórico desde los transcripts.
pub struct ToolService {
    repos: Arc<dyn RepoRepo>,
    tools: Arc<dyn ToolCallRepo>,
    agents: Arc<AgentRegistry>,
    events: Arc<EventBus>,
}

impl ToolService {
    pub fn new(
        repos: Arc<dyn RepoRepo>,
        tools: Arc<dyn ToolCallRepo>,
        agents: Arc<AgentRegistry>,
        events: Arc<EventBus>,
    ) -> Self {
        Self {
            repos,
            tools,
            agents,
            events,
        }
    }

    pub fn session_stats(&self, session_id: &SessionId) -> CoreResult<Vec<ToolStats>> {
        Ok(aggregate_tools(&self.tools.session_calls(session_id)?))
    }

    pub fn stats<Tz: TimeZone>(
        &self,
        now: &DateTime<Tz>,
        days: u32,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<Vec<ToolStats>> {
        if !DASHBOARD_RANGES.contains(&days) {
            return Err(CoreError::Validation(format!(
                "rango de días no válido: {days} (usa 7, 30 o 90)"
            )));
        }
        let (from, to) = day_range(now, days);
        Ok(aggregate_tools(
            &self.tools.range_calls(from, to, project_id)?,
        ))
    }

    /// Lee una vez las herramientas de cada sesión cerrada sin leer. Devuelve
    /// cuántas sesiones aportaron llamadas. Un fallo en una sesión se registra
    /// y la sesión queda sin marcar para reintentarla en el próximo arranque.
    pub fn backfill(&self) -> CoreResult<usize> {
        let mut filled = 0;
        let mut last = None;
        for session in self.tools.unscanned_sessions()? {
            // El transcript está bajo el cwd de la sesión, aunque su repo esté archivado.
            let repo = match session_repo(self.repos.as_ref(), &session) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("relleno de herramientas: sesión {}: {e}", session.id);
                    continue;
                }
            };
            let source = match (self.agents.get(&session.agent_id), repo) {
                (Some(agent), Some(repo)) => agent.telemetry(&TelemetryCtx {
                    session_id: session.id,
                    cwd: repo.path,
                }),
                _ => None,
            };
            let Some(mut source) = source else {
                self.tools.mark_scanned(&session.id)?;
                continue;
            };
            match source.poll().and_then(|b| self.tools.record(&b.tools)) {
                Ok(changed) => {
                    self.tools.mark_scanned(&session.id)?;
                    if changed > 0 {
                        filled += 1;
                        last = Some((session.id, session.project_id));
                    }
                }
                Err(e) => eprintln!("relleno de herramientas: sesión {}: {e}", session.id),
            }
        }
        if let Some((session_id, project_id)) = last {
            self.events.publish(&DomainEvent::ToolsRecorded {
                session_id,
                project_id,
            });
        }
        Ok(filled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project, Session, ToolEvent};
    use crate::ports::TelemetryBatch;
    use crate::testing::*;
    use chrono::{Duration, FixedOffset, Utc};

    struct Fx {
        svc: ToolService,
        tools: Arc<InMemoryToolCallRepo>,
        tel: FakeTelemetry,
        log: EventLog,
        project: Project,
    }

    fn fx() -> Fx {
        let project = Project::create(
            NewProject {
                name: "Demo".into(),
                path: std::env::temp_dir(),
                default_agent: "fake".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap();
        let repos = Arc::new(InMemoryRepoRepo::default());
        seed_repo(repos.as_ref(), project.id, "demo", std::env::temp_dir());
        let tel = FakeTelemetry::default();
        let mut agents = AgentRegistry::new();
        agents
            .register(Arc::new(
                StaticAgent::new("fake", "f").with_telemetry(tel.clone()),
            ))
            .unwrap();
        agents
            .register(Arc::new(StaticAgent::new("plain", "p")))
            .unwrap();
        let tools = Arc::new(InMemoryToolCallRepo::default());
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        Fx {
            svc: ToolService::new(repos, tools.clone(), Arc::new(agents), events),
            tools,
            tel,
            log,
            project,
        }
    }

    fn ended(f: &Fx, agent: &str, project_id: ProjectId) -> Session {
        let mut s = Session::start(project_id, agent.into(), Utc::now());
        s.ended_at = Some(s.started_at + Duration::seconds(60));
        f.tools.add_session(s.clone());
        s
    }

    fn started(id: &str, s: &Session, name: &str) -> ToolEvent {
        ToolEvent::Started {
            tool_use_id: id.into(),
            session_id: s.id,
            name: name.into(),
            server: None,
            detail: None,
            sidechain: false,
            ts: s.started_at,
        }
    }

    #[test]
    fn backfill_records_tools_marks_and_publishes_once() {
        let f = fx();
        let s = ended(&f, "fake", f.project.id);
        f.tel.push_batch(TelemetryBatch {
            usage: vec![usage(s.id, "m1", 1, 1)],
            tools: vec![started("t1", &s, "Bash")],
        });
        assert_eq!(f.svc.backfill().unwrap(), 1);
        assert_eq!(f.tools.calls().len(), 1);
        assert!(f.tools.is_scanned(&s.id));
        assert_eq!(
            f.log.events(),
            vec![DomainEvent::ToolsRecorded {
                session_id: s.id,
                project_id: f.project.id
            }]
        );
        // Ya marcada: un segundo relleno no la vuelve a leer.
        assert_eq!(f.svc.backfill().unwrap(), 0);
        assert_eq!(f.tel.polls(), 1);
    }

    #[test]
    fn sessions_without_telemetry_agent_or_project_are_marked_without_reading() {
        let f = fx();
        let plain = ended(&f, "plain", f.project.id);
        let unknown_agent = ended(&f, "nope", f.project.id);
        let unknown_project = ended(&f, "fake", ProjectId::new());
        assert_eq!(f.svc.backfill().unwrap(), 0);
        assert_eq!(f.tel.polls(), 0);
        for s in [&plain, &unknown_agent, &unknown_project] {
            assert!(f.tools.is_scanned(&s.id));
        }
        assert!(f.log.events().is_empty());
    }

    #[test]
    fn a_failing_session_is_retried_next_time() {
        let f = fx();
        let s = ended(&f, "fake", f.project.id);
        f.tel.fail_next();
        assert_eq!(f.svc.backfill().unwrap(), 0);
        assert!(!f.tools.is_scanned(&s.id));
        assert_eq!(f.svc.backfill().unwrap(), 0); // lote vacío: se marca
        assert!(f.tools.is_scanned(&s.id));
    }

    #[test]
    fn stats_validate_range_and_filter_by_project() {
        let f = fx();
        let now = FixedOffset::west_opt(5 * 3600)
            .unwrap()
            .from_utc_datetime(&Utc::now().naive_utc());
        let s = ended(&f, "fake", f.project.id);
        f.tools
            .record(&[
                started("a", &s, "Bash"),
                started("b", &s, "Bash"),
                started("c", &s, "Read"),
            ])
            .unwrap();
        assert!(matches!(
            f.svc.stats(&now, 14, None),
            Err(CoreError::Validation(_))
        ));
        let all = f.svc.stats(&now, 7, None).unwrap();
        assert_eq!(
            all.iter()
                .map(|t| (t.name.as_str(), t.calls))
                .collect::<Vec<_>>(),
            vec![("Bash", 2), ("Read", 1)]
        );
        assert!(
            f.svc
                .stats(&now, 7, Some(&ProjectId::new()))
                .unwrap()
                .is_empty()
        );
        assert_eq!(f.svc.session_stats(&s.id).unwrap().len(), 2);
    }
}
