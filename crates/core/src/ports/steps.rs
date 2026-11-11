use chrono::{DateTime, Utc};

use crate::CoreResult;
use crate::domain::{ProjectId, Step, StepDep, StepId};

pub trait StepRepo: Send + Sync {
    /// Por `position`.
    fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<Step>>;
    /// Dependencias entre pasos del proyecto.
    fn deps(&self, project_id: &ProjectId) -> CoreResult<Vec<StepDep>>;
    fn get(&self, id: &StepId) -> CoreResult<Option<Step>>;
    /// Inserta pasos y dependencias en una sola transacción.
    fn insert_pipeline(&self, steps: &[Step], deps: &[StepDep]) -> CoreResult<()>;
    /// Todo menos `id`, `project_id` y `key`. NotFound si no existe.
    fn update(&self, step: &Step) -> CoreResult<()>;
    /// Pasa a `review` los pasos `in_progress`; devuelve los proyectos afectados (sin repetir).
    fn reset_in_progress(&self, now: DateTime<Utc>) -> CoreResult<Vec<ProjectId>>;
}
