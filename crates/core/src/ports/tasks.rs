use crate::CoreResult;
use crate::domain::{Milestone, MilestoneId, Progress, ProjectId, Task, TaskDep, TaskId};

pub trait MilestoneRepo: Send + Sync {
    fn insert(&self, m: &Milestone) -> CoreResult<()>;
    /// NotFound si no existe.
    fn update(&self, m: &Milestone) -> CoreResult<()>;
    /// NotFound si no existe. Sus tareas quedan sin hito.
    fn delete(&self, id: &MilestoneId) -> CoreResult<()>;
    fn get(&self, id: &MilestoneId) -> CoreResult<Option<Milestone>>;
    /// Por `due` (sin fecha al final) y luego por `created_at`.
    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Milestone>>;
}

pub trait TaskRepo: Send + Sync {
    fn insert(&self, t: &Task) -> CoreResult<()>;
    /// Actualiza todos los campos menos `id`, `project_id` y `created_at`. NotFound si no existe.
    fn update(&self, t: &Task) -> CoreResult<()>;
    /// NotFound si no existe. Borra sus dependencias en ambos sentidos.
    fn delete(&self, id: &TaskId) -> CoreResult<()>;
    fn get(&self, id: &TaskId) -> CoreResult<Option<Task>>;
    /// Por `position` y luego por `created_at`.
    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Task>>;
    /// Mayor `position` del grupo (`None` = sin hito). `None` si el grupo está vacío.
    fn max_position(
        &self,
        project_id: &ProjectId,
        milestone_id: Option<&MilestoneId>,
    ) -> CoreResult<Option<i64>>;
    /// Intercambia las posiciones de dos tareas en una sola transacción.
    fn swap_positions(&self, a: &TaskId, b: &TaskId) -> CoreResult<()>;
    fn deps_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<TaskDep>>;
    /// Idempotente.
    fn add_dep(&self, dep: &TaskDep) -> CoreResult<()>;
    fn remove_dep(&self, dep: &TaskDep) -> CoreResult<()>;
    /// Solo proyectos con al menos una tarea.
    fn progress_by_project(&self) -> CoreResult<Vec<(ProjectId, Progress)>>;
}
