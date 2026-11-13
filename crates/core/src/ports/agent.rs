use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::CoreResult;
use crate::domain::{AgentUsage, Project, SessionId, ToolEvent};
use crate::ports::{CommandSpec, ToolGrant};

/// Datos de la sesión que se va a lanzar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCtx {
    pub session_id: SessionId,
    /// Sesión cuya conversación se continúa (solo si `supports_resume`).
    pub resume_from: Option<SessionId>,
    /// Prompt con el que arranca el agente (p. ej. `/to-spec`). No se usa al continuar.
    pub initial_prompt: Option<String>,
    /// Carpeta donde arranca el agente (la del repo).
    pub cwd: PathBuf,
    /// Otras carpetas que el agente puede ver (`--add-dir`).
    pub extra_dirs: Vec<PathBuf>,
    /// Servidor de herramientas de Orchestator (solo si el agente lo admite).
    pub tools: Option<ToolGrant>,
    /// Prompt de sistema del rol (solo si el agente admite roles).
    pub system_prompt: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryCtx {
    pub session_id: SessionId,
    /// Carpeta donde se lanzó la sesión (Claude Code guarda los transcripts por `cwd`).
    pub cwd: PathBuf,
}

/// Lo nuevo que encontró una fuente de telemetría en un sondeo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TelemetryBatch {
    /// Uso sin precio (`cost_usd = 0.0`, `priced = false`).
    pub usage: Vec<AgentUsage>,
    pub tools: Vec<ToolEvent>,
}

/// Fuente de telemetría de una sesión. Sin hilos propios: el núcleo la sondea.
pub trait TelemetrySource: Send {
    /// Devuelve solo lo nuevo desde la llamada anterior.
    fn poll(&mut self) -> CoreResult<TelemetryBatch>;
}

/// Punto de extensión: cada agente (Claude Code, shell, Codex…) es un adaptador.
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    /// Construye el comando a lanzar en `ctx.cwd`. Debe fallar con
    /// `CoreError::Agent` si el ejecutable no existe.
    fn command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec>;
    /// Si el agente puede continuar una conversación anterior (`ctx.resume_from`).
    fn supports_resume(&self) -> bool {
        false
    }
    /// Si la sesión `session_id` dejó una conversación que se pueda continuar
    /// (Claude Code solo la guarda cuando se manda el primer mensaje).
    fn has_conversation(&self, _cwd: &Path, _session_id: SessionId) -> bool {
        true
    }
    /// Fuente de telemetría de la sesión, si el agente la ofrece.
    fn telemetry(&self, _ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
        None
    }
    /// Si `telemetry` devuelve una fuente (para la UI, sin crearla).
    fn has_telemetry(&self) -> bool {
        false
    }
    /// Si sabe conectarse al servidor de herramientas de Orchestator (`ctx.tools`).
    fn supports_tools(&self) -> bool {
        false
    }
    /// Si sabe recibir el prompt de sistema de un rol (`ctx.system_prompt`).
    fn supports_roles(&self) -> bool {
        false
    }
    /// Limpieza al cerrar la sesión (p. ej., borrar su configuración del MCP).
    fn cleanup(&self, _session_id: SessionId) {}
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub supports_resume: bool,
    pub has_telemetry: bool,
}
