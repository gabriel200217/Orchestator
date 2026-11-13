use crate::CoreResult;
use crate::domain::{ProjectId, RoleKey, RolePrompt};

/// Instrucciones de los roles editadas por proyecto.
pub trait RolePromptRepo: Send + Sync {
    fn get(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<Option<RolePrompt>>;
    /// Crea o sustituye las del par (proyecto, rol).
    fn set(&self, prompt: &RolePrompt) -> CoreResult<()>;
    /// No falla si no existen.
    fn delete(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<()>;
}

/// De dónde saca `SessionService` el prompt de sistema de un rol.
pub trait RoleSource: Send + Sync {
    fn system_prompt(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<String>;
}
