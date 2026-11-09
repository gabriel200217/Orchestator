use std::sync::Arc;

use crate::ports::{AgentAdapter, AgentInfo};
use crate::{CoreError, CoreResult};

/// Registro de agentes disponibles. La raíz de composición registra
/// adaptadores; el núcleo solo los consulta por id.
#[derive(Default)]
pub struct AgentRegistry {
    agents: Vec<Arc<dyn AgentAdapter>>,
}

impl AgentRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, agent: Arc<dyn AgentAdapter>) -> CoreResult<()> {
        if self.get(agent.id()).is_some() {
            return Err(CoreError::Validation(format!(
                "el agente '{}' ya está registrado",
                agent.id()
            )));
        }
        self.agents.push(agent);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn AgentAdapter>> {
        self.agents.iter().find(|a| a.id() == id).cloned()
    }

    pub fn list(&self) -> Vec<AgentInfo> {
        self.agents
            .iter()
            .map(|a| AgentInfo {
                id: a.id().to_string(),
                name: a.name().to_string(),
                supports_resume: a.supports_resume(),
                has_telemetry: a.has_telemetry(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::StaticAgent;

    #[test]
    fn register_get_and_list_in_order() {
        let mut r = AgentRegistry::new();
        r.register(Arc::new(StaticAgent::new("shell", "sh")))
            .unwrap();
        r.register(Arc::new(StaticAgent::new("claude-code", "claude")))
            .unwrap();
        assert_eq!(r.get("claude-code").unwrap().id(), "claude-code");
        assert!(r.get("nope").is_none());
        let ids: Vec<String> = r.list().into_iter().map(|a| a.id).collect();
        assert_eq!(ids, vec!["shell", "claude-code"]);
    }

    #[test]
    fn list_reports_resume_support() {
        let mut r = AgentRegistry::new();
        r.register(Arc::new(StaticAgent::new("a", "a"))).unwrap();
        r.register(Arc::new(StaticAgent::new("b", "b").resumable()))
            .unwrap();
        let flags: Vec<bool> = r.list().into_iter().map(|a| a.supports_resume).collect();
        assert_eq!(flags, vec![false, true]);
    }

    #[test]
    fn list_reports_telemetry_support() {
        let mut r = AgentRegistry::new();
        r.register(Arc::new(StaticAgent::new("a", "a"))).unwrap();
        r.register(Arc::new(
            StaticAgent::new("b", "b").with_telemetry(crate::testing::FakeTelemetry::default()),
        ))
        .unwrap();
        let flags: Vec<bool> = r.list().into_iter().map(|a| a.has_telemetry).collect();
        assert_eq!(flags, vec![false, true]);
    }

    #[test]
    fn duplicate_id_rejected() {
        let mut r = AgentRegistry::new();
        r.register(Arc::new(StaticAgent::new("shell", "sh")))
            .unwrap();
        assert!(matches!(
            r.register(Arc::new(StaticAgent::new("shell", "bash"))),
            Err(CoreError::Validation(_))
        ));
    }
}
