use std::collections::HashMap;

use crate::CoreResult;
use crate::domain::{ProjectId, TaskComment, TaskId};

pub trait CommentRepo: Send + Sync {
    fn add(&self, c: &TaskComment) -> CoreResult<()>;
    /// Por `created_at` y, a igualdad, por orden de alta.
    fn list_for_task(&self, task_id: &TaskId) -> CoreResult<Vec<TaskComment>>;
    /// Comentarios por tarea; solo aparecen las que tienen alguno.
    fn counts_for_project(&self, project_id: &ProjectId) -> CoreResult<HashMap<TaskId, usize>>;
}
