use chrono::{DateTime, Utc};

use crate::CoreResult;
use crate::domain::{
    ActivitySegment, AgentUsage, Project, ProjectId, Repo, RepoId, Session, SessionId, ToolCall,
    ToolEvent, UsageTotals,
};

pub trait ProjectRepo: Send + Sync {
    fn insert(&self, project: &Project) -> CoreResult<()>;
    /// Devuelve `CoreError::NotFound` si el id no existe.
    fn update(&self, project: &Project) -> CoreResult<()>;
    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>>;
    /// Ordenados por nombre, sin distinguir mayúsculas.
    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>>;
}

pub trait RepoRepo: Send + Sync {
    fn insert(&self, repo: &Repo) -> CoreResult<()>;
    /// Todo menos `id` y `project_id`. NotFound si no existe.
    fn update(&self, repo: &Repo) -> CoreResult<()>;
    fn get(&self, id: &RepoId) -> CoreResult<Option<Repo>>;
    /// Por `position`.
    fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>>;
    /// Repos no archivados de todos los proyectos (archivados o no).
    fn list_all_active(&self) -> CoreResult<Vec<Repo>>;
    /// Intercambia `position` en una transacción.
    fn swap_positions(&self, a: &RepoId, b: &RepoId) -> CoreResult<()>;
}

pub trait SessionRepo: Send + Sync {
    fn insert(&self, session: &Session) -> CoreResult<()>;
    /// Actualiza ended_at, total_secs, active_secs y exit_code. NotFound si no existe.
    fn update(&self, session: &Session) -> CoreResult<()>;
    fn find(&self, id: &SessionId) -> CoreResult<Option<Session>>;
    fn replace_segments(&self, id: &SessionId, segments: &[ActivitySegment]) -> CoreResult<()>;
    fn segments(&self, id: &SessionId) -> CoreResult<Vec<ActivitySegment>>;
    /// Más recientes primero.
    fn list_by_project(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<Session>>;
    /// Cierra sesiones que quedaron abiertas por un crash:
    /// `ended_at = started_at + total_secs`. Devuelve cuántas cerró.
    fn close_dangling(&self) -> CoreResult<usize>;
}

pub trait UsageRepo: Send + Sync {
    /// Inserta ignorando los `message_id` ya existentes. Devuelve los insertados de verdad.
    fn record(&self, usages: &[AgentUsage]) -> CoreResult<Vec<AgentUsage>>;
    fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals>;
    /// Suma del uso del proyecto en mensajes con `ts >= since`.
    fn project_totals(
        &self,
        project_id: &ProjectId,
        since: DateTime<Utc>,
    ) -> CoreResult<UsageTotals>;
}

/// Segmento activo de una sesión, con el proyecto al que pertenece.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveSpan {
    pub project_id: ProjectId,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

/// Sesión contable (no incluye arranques fallidos). `ended_at = None` = en curso.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSpan {
    pub project_id: ProjectId,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

/// Costo de un mensaje en el instante en que ocurrió.
#[derive(Debug, Clone, PartialEq)]
pub struct UsagePoint {
    pub project_id: ProjectId,
    pub ts: DateTime<Utc>,
    pub cost_usd: f64,
}

/// Lecturas crudas por rango para agregaciones (dashboard).
pub trait ActivityRepo: Send + Sync {
    /// Segmentos activos que se solapan con `[from, to)`.
    fn active_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<ActiveSpan>>;
    /// Sesiones contables que se solapan con `[from, to)`. Excluye arranques
    /// fallidos (`ended_at` presente, `total_secs = 0` y sin código de salida).
    fn session_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>)
    -> CoreResult<Vec<SessionSpan>>;
    /// Mensajes con uso cuyo `ts` está en `[from, to)`.
    fn usage_points(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<UsagePoint>>;
}

pub trait ToolCallRepo: Send + Sync {
    /// `Started` → inserta si no existe; `Finished` → completa si seguía sin resultado.
    /// Devuelve cuántas filas cambiaron.
    fn record(&self, events: &[ToolEvent]) -> CoreResult<usize>;
    /// Llamadas de una sesión, por hora de inicio.
    fn session_calls(&self, session_id: &SessionId) -> CoreResult<Vec<ToolCall>>;
    /// Llamadas con `started_at` en `[from, to)`, opcionalmente de un proyecto.
    fn range_calls(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<Vec<ToolCall>>;
    /// Sesiones cerradas cuyas herramientas aún no se leyeron.
    fn unscanned_sessions(&self) -> CoreResult<Vec<Session>>;
    fn mark_scanned(&self, session_id: &SessionId) -> CoreResult<()>;
}
