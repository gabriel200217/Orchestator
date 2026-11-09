use std::collections::HashMap;
use std::path::Path;

use chrono::{DateTime, Utc};

use crate::CoreResult;
use crate::domain::{Commit, LineDelta, PendingSnapshot, SessionId};

/// Mensaje de `CoreError::Vcs` cuando no se encuentra el ejecutable de git.
pub const GIT_UNAVAILABLE: &str = "git no disponible";

/// Punto de extensión para el control de versiones (git hoy; otros VCS o GitHub después).
pub trait VcsProvider: Send + Sync {
    /// `Ok(false)` si la ruta no está dentro de un repo (o no existe).
    /// `Err(Vcs(GIT_UNAVAILABLE))` si no hay git.
    fn is_repo(&self, path: &Path) -> CoreResult<bool>;
    /// Commits de las ramas locales, sin merges, con fecha de autor en `[from, to)`,
    /// limitados a la carpeta `path`.
    fn commits(
        &self,
        path: &Path,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> CoreResult<Vec<Commit>>;
    /// Cambios sin commit (staged y no staged) frente a HEAD, limitados a `path`.
    fn pending(&self, path: &Path) -> CoreResult<PendingSnapshot>;
}

/// Delta sin commit guardado al cerrar cada sesión.
pub trait SessionPendingRepo: Send + Sync {
    /// Reemplaza la fila si ya existe.
    fn save(&self, session_id: &SessionId, delta: &LineDelta) -> CoreResult<()>;
    /// Solo devuelve las sesiones que tienen fila.
    fn get_many(&self, ids: &[SessionId]) -> CoreResult<HashMap<SessionId, LineDelta>>;
}
