//! Puente DomainEvent → eventos de Tauri para la UI.
use orchestator_core::domain::{ProjectId, SessionId};
use orchestator_core::events::{DomainEvent, EventBus};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const USAGE_EVENT: &str = "usage://recorded";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageEvent {
    pub session_id: SessionId,
    pub project_id: ProjectId,
}

pub fn usage_event(event: &DomainEvent) -> Option<UsageEvent> {
    match event {
        DomainEvent::UsageRecorded {
            session_id,
            project_id,
            ..
        } => Some(UsageEvent {
            session_id: *session_id,
            project_id: *project_id,
        }),
        DomainEvent::ToolsRecorded {
            session_id,
            project_id,
        } => Some(UsageEvent {
            session_id: *session_id,
            project_id: *project_id,
        }),
        DomainEvent::GitRecorded {
            session_id,
            project_id,
        } => Some(UsageEvent {
            session_id: *session_id,
            project_id: *project_id,
        }),
        _ => None,
    }
}

/// Reenvía `UsageRecorded`, `ToolsRecorded` y `GitRecorded` como `usage://recorded` a la UI.
pub fn forward(bus: &EventBus, app: AppHandle) {
    bus.subscribe(move |event| {
        if let Some(payload) = usage_event(event)
            && let Err(e) = app.emit(USAGE_EVENT, payload)
        {
            eprintln!("no se pudo emitir {USAGE_EVENT}: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::domain::{Session, UsageTotals};

    #[test]
    fn only_telemetry_events_are_forwarded() {
        let (sid, pid) = (SessionId::new(), ProjectId::new());
        let ev = DomainEvent::UsageRecorded {
            session_id: sid,
            project_id: pid,
            added: UsageTotals::default(),
        };
        let payload = usage_event(&ev).unwrap();
        assert_eq!((payload.session_id, payload.project_id), (sid, pid));
        let json = serde_json::to_value(&payload).unwrap();
        assert!(json.get("sessionId").is_some() && json.get("projectId").is_some());

        let ended = DomainEvent::SessionEnded(Session::start(pid, "x".into(), chrono::Utc::now()));
        assert!(usage_event(&ended).is_none());
        let tools = DomainEvent::ToolsRecorded {
            session_id: sid,
            project_id: pid,
        };
        assert_eq!(usage_event(&tools).unwrap().session_id, sid);
    }

    #[test]
    fn git_recorded_is_forwarded() {
        let (sid, pid) = (SessionId::new(), ProjectId::new());
        let got = usage_event(&DomainEvent::GitRecorded {
            session_id: sid,
            project_id: pid,
        })
        .unwrap();
        assert_eq!((got.session_id, got.project_id), (sid, pid));
    }
}
