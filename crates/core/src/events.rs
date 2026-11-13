//! Bus de eventos de dominio: el punto de extensión para observar lo que pasa
//! en el núcleo (UI en vivo, plugins, futura orquestación).
use std::sync::RwLock;

use crate::domain::{ProjectId, Session, SessionId, TaskId, UsageTotals};

#[derive(Debug, Clone, PartialEq)]
pub enum DomainEvent {
    SessionStarted(Session),
    SessionEnded(Session),
    UsageRecorded {
        session_id: SessionId,
        project_id: ProjectId,
        added: UsageTotals,
    },
    /// Se guardaron llamadas a herramientas nuevas o se completaron resultados.
    ToolsRecorded {
        session_id: SessionId,
        project_id: ProjectId,
    },
    /// Se guardó el delta sin commit de una sesión cerrada.
    GitRecorded {
        session_id: SessionId,
        project_id: ProjectId,
    },
    /// Una tarea entró en `done`.
    TaskCompleted {
        task_id: TaskId,
        project_id: ProjectId,
    },
    /// Cambió cualquier tarea, hito o dependencia del proyecto.
    TasksChanged {
        project_id: ProjectId,
    },
    /// Cambió algún paso del pipeline del proyecto (no se publica al abrir o
    /// cerrar sus sesiones: la UI ya refresca entonces).
    StepsChanged {
        project_id: ProjectId,
    },
    /// Se creó, cambió o borró un documento del proyecto.
    DocsChanged {
        project_id: ProjectId,
    },
}

type Subscriber = Box<dyn Fn(&DomainEvent) + Send + Sync>;

/// Bus síncrono en proceso. Contrato:
/// - los suscriptores no deben bloquear ni llamar a `subscribe`;
/// - quien publica no debe tener tomado ningún lock de un servicio.
#[derive(Default)]
pub struct EventBus {
    subscribers: RwLock<Vec<Subscriber>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, subscriber: impl Fn(&DomainEvent) + Send + Sync + 'static) {
        self.subscribers.write().unwrap().push(Box::new(subscriber));
    }

    pub fn publish(&self, event: &DomainEvent) {
        for subscriber in self.subscribers.read().unwrap().iter() {
            subscriber(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn ended() -> DomainEvent {
        DomainEvent::SessionEnded(Session::start(
            ProjectId::new(),
            "a".into(),
            chrono::Utc::now(),
        ))
    }

    #[test]
    fn delivers_to_every_subscriber_in_order() {
        let bus = EventBus::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        for tag in ["a", "b"] {
            let seen = seen.clone();
            bus.subscribe(move |_| seen.lock().unwrap().push(tag));
        }
        bus.publish(&ended());
        bus.publish(&ended());
        assert_eq!(*seen.lock().unwrap(), vec!["a", "b", "a", "b"]);
    }

    #[test]
    fn publish_without_subscribers_is_a_no_op() {
        EventBus::new().publish(&ended());
    }
}
