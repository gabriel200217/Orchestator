use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::CoreResult;
use crate::domain::{AgentUsage, Project, SessionId};
use crate::ports::CommandSpec;

/// Datos de la sesión que se va a lanzar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchCtx {
    pub session_id: SessionId,
    /// Sesión cuya conversación se continúa (solo si `supports_resume`).
    pub resume_from: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryCtx {
    pub session_id: SessionId,
    pub project_path: PathBuf,
}

/// Fuente de uso (tokens) de una sesión. Sin hilos propios: el núcleo la sondea.
pub trait TelemetrySource: Send {
    /// Devuelve solo lo nuevo desde la llamada anterior, sin precio
    /// (`cost_usd = 0.0`, `priced = false`).
    fn poll(&mut self) -> CoreResult<Vec<AgentUsage>>;
}

/// Punto de extensión: cada agente (Claude Code, shell, Codex…) es un adaptador.
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    /// Construye el comando a lanzar para `project`. Debe fallar con
    /// `CoreError::Agent` si el ejecutable no existe.
    fn command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec>;
    /// Si el agente puede continuar una conversación anterior (`ctx.resume_from`).
    fn supports_resume(&self) -> bool {
        false
    }
    /// Fuente de telemetría de la sesión, si el agente la ofrece.
    fn telemetry(&self, _ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub supports_resume: bool,
}
