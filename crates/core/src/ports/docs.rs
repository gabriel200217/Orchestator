use crate::CoreResult;
use crate::domain::{Doc, DocId, DocSummary, ProjectId};

pub trait DocRepo: Send + Sync {
    fn insert(&self, d: &Doc) -> CoreResult<()>;
    /// Cambia `repo_id`, `title`, `body` y `updated_at`. NotFound si no existe.
    fn update(&self, d: &Doc) -> CoreResult<()>;
    fn get(&self, id: &DocId) -> CoreResult<Option<Doc>>;
    /// El más reciente primero (por `updated_at`; a igualdad, el último dado de alta).
    fn list_for_project(&self, project_id: &ProjectId) -> CoreResult<Vec<DocSummary>>;
    /// NotFound si no existe.
    fn delete(&self, id: &DocId) -> CoreResult<()>;
}
