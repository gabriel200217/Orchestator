//! Puente DomainEvent → eventos de Tauri para la UI.
use orchestator_core::domain::{ProjectId, SessionId};
use orchestator_core::events::{DomainEvent, EventBus};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const USAGE_EVENT: &str = "usage://recorded";
pub const TASKS_EVENT: &str = "tasks://changed";
pub const STEPS_EVENT: &str = "steps://changed";
pub const DOCS_EVENT: &str = "docs://changed";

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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TasksEvent {
    pub project_id: ProjectId,
}

pub fn tasks_event(event: &DomainEvent) -> Option<TasksEvent> {
    match event {
        DomainEvent::TasksChanged { project_id } => Some(TasksEvent {
            project_id: *project_id,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepsEvent {
    pub project_id: ProjectId,
}

pub fn steps_event(event: &DomainEvent) -> Option<StepsEvent> {
    match event {
        DomainEvent::StepsChanged { project_id } => Some(StepsEvent {
            project_id: *project_id,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocsEvent {
    pub project_id: ProjectId,
}

pub fn docs_event(event: &DomainEvent) -> Option<DocsEvent> {
    match event {
        DomainEvent::DocsChanged { project_id } => Some(DocsEvent {
            project_id: *project_id,
        }),
        _ => None,
    }
}

/// Reenvía `UsageRecorded`, `ToolsRecorded` y `GitRecorded` como `usage://recorded`,
/// `TasksChanged` como `tasks://changed`, `StepsChanged` como `steps://changed` y
/// `DocsChanged` como `docs://changed`, a la UI.
pub fn forward(bus: &EventBus, app: AppHandle) {
    bus.subscribe(move |event| {
        if let Some(payload) = usage_event(event)
            && let Err(e) = app.emit(USAGE_EVENT, payload)
        {
            eprintln!("no se pudo emitir {USAGE_EVENT}: {e}");
        }
        if let Some(payload) = tasks_event(event)
            && let Err(e) = app.emit(TASKS_EVENT, payload)
        {
            eprintln!("no se pudo emitir {TASKS_EVENT}: {e}");
        }
        if let Some(payload) = steps_event(event)
            && let Err(e) = app.emit(STEPS_EVENT, payload)
        {
            eprintln!("no se pudo emitir {STEPS_EVENT}: {e}");
        }
        if let Some(payload) = docs_event(event)
            && let Err(e) = app.emit(DOCS_EVENT, payload)
        {
            eprintln!("no se pudo emitir {DOCS_EVENT}: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::domain::{Session, UsageTotals};

    #[test]
    fn docs_changed_is_forwarded_on_its_own_channel() {
        let pid = ProjectId::new();
        let ev = DomainEvent::DocsChanged { project_id: pid };
        assert!(
            usage_event(&ev).is_none() && tasks_event(&ev).is_none() && steps_event(&ev).is_none()
        );
        let payload = docs_event(&ev).unwrap();
        assert_eq!(payload.project_id, pid);
        assert!(
            serde_json::to_value(&payload)
                .unwrap()
                .get("projectId")
                .is_some()
        );
        assert!(docs_event(&DomainEvent::TasksChanged { project_id: pid }).is_none());
    }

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

    #[test]
    fn tasks_changed_is_forwarded_on_its_own_channel() {
        let pid = ProjectId::new();
        let ev = DomainEvent::TasksChanged { project_id: pid };
        assert!(usage_event(&ev).is_none());
        let payload = tasks_event(&ev).unwrap();
        assert_eq!(payload.project_id, pid);
        let json = serde_json::to_value(&payload).unwrap();
        assert!(json.get("projectId").is_some());
        let done = DomainEvent::TaskCompleted {
            task_id: orchestator_core::domain::TaskId::new(),
            project_id: pid,
        };
        assert!(tasks_event(&done).is_none());
    }

    #[test]
    fn steps_changed_is_forwarded_on_its_own_channel() {
        let pid = ProjectId::new();
        let ev = DomainEvent::StepsChanged { project_id: pid };
        assert!(usage_event(&ev).is_none() && tasks_event(&ev).is_none());
        let payload = steps_event(&ev).unwrap();
        assert_eq!(payload.project_id, pid);
        let json = serde_json::to_value(&payload).unwrap();
        assert!(json.get("projectId").is_some());
        assert!(steps_event(&DomainEvent::TasksChanged { project_id: pid }).is_none());
    }
}
