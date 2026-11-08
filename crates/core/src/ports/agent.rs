use serde::{Deserialize, Serialize};

use crate::CoreResult;
use crate::domain::Project;
use crate::ports::CommandSpec;

/// Punto de extensión: cada agente (Claude Code, shell, Codex…) es un adaptador.
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    /// Construye el comando a lanzar para `project`. Debe fallar con
    /// `CoreError::Agent` si el ejecutable no existe.
    fn command(&self, project: &Project) -> CoreResult<CommandSpec>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
}
