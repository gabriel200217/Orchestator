use crate::CoreResult;
use crate::domain::{Project, ProjectId};

pub trait ProjectRepo: Send + Sync {
    fn insert(&self, project: &Project) -> CoreResult<()>;
    /// Devuelve `CoreError::NotFound` si el id no existe.
    fn update(&self, project: &Project) -> CoreResult<()>;
    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>>;
    /// Ordenados por nombre, sin distinguir mayúsculas.
    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>>;
}
