use chrono::{DateTime, Utc};

use crate::CoreResult;
use crate::domain::{
    ActivitySegment, AgentUsage, Project, ProjectId, Session, SessionId, TimeTotals, UsageTotals,
};

pub trait ProjectRepo: Send + Sync {
    fn insert(&self, project: &Project) -> CoreResult<()>;
    /// Devuelve `CoreError::NotFound` si el id no existe.
    fn update(&self, project: &Project) -> CoreResult<()>;
    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>>;
    /// Ordenados por nombre, sin distinguir mayúsculas.
    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>>;
}

pub trait SessionRepo: Send + Sync {
    fn insert(&self, session: &Session) -> CoreResult<()>;
    /// Actualiza ended_at, total_secs, active_secs y exit_code. NotFound si no existe.
    fn update(&self, session: &Session) -> CoreResult<()>;
    fn replace_segments(&self, id: &SessionId, segments: &[ActivitySegment]) -> CoreResult<()>;
    fn segments(&self, id: &SessionId) -> CoreResult<Vec<ActivitySegment>>;
    /// Más recientes primero.
    fn list_by_project(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<Session>>;
    /// Suma de las sesiones del proyecto con `started_at >= since`.
    fn time_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<TimeTotals>;
    /// Cierra sesiones que quedaron abiertas por un crash:
    /// `ended_at = started_at + total_secs`. Devuelve cuántas cerró.
    fn close_dangling(&self) -> CoreResult<usize>;
}

pub trait UsageRepo: Send + Sync {
    /// Inserta ignorando los `message_id` ya existentes. Devuelve los insertados de verdad.
    fn record(&self, usages: &[AgentUsage]) -> CoreResult<Vec<AgentUsage>>;
    fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals>;
    /// Suma del uso de las sesiones del proyecto con `started_at >= since`.
    fn project_totals(
        &self,
        project_id: &ProjectId,
        since: DateTime<Utc>,
    ) -> CoreResult<UsageTotals>;
}
