//! Servidor de herramientas (MCP) de Orchestator que reciben los agentes al lanzarse.
use crate::CoreResult;
use crate::domain::{ProjectId, RepoId, SessionId, StepId};

/// Quién llama a las herramientas: la sesión dueña del token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCaller {
    pub session_id: SessionId,
    pub project_id: ProjectId,
    /// Repo donde arrancó la sesión.
    pub repo_id: Option<RepoId>,
    /// La sesión ve todos los repos del proyecto (`--add-dir`).
    pub all_repos: bool,
    pub step_id: Option<StepId>,
}

/// Lo que el agente necesita para conectarse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolGrant {
    /// Nombre del servidor en la configuración del agente (`orchestator`).
    pub name: String,
    pub url: String,
    pub token: String,
}

pub trait ToolServer: Send + Sync {
    /// Da un token nuevo a la sesión de `caller`.
    fn grant(&self, caller: AgentCaller) -> CoreResult<ToolGrant>;
    /// Quita los tokens de la sesión. Idempotente.
    fn revoke(&self, session_id: &SessionId);
}
