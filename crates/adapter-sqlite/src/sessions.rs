use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::domain::{ActivitySegment, ProjectId, Session, SessionId, TimeTotals};
use orchestator_core::ports::SessionRepo;
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{Row, params};

use crate::activity::COUNTED;
use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

const COLS: &str = "id, project_id, agent_id, started_at, ended_at, total_secs, active_secs, exit_code, resumed_from";

pub struct SqliteSessionRepo {
    db: Arc<Db>,
}

impl SqliteSessionRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_session(r: &Row<'_>) -> rusqlite::Result<Session> {
    let id: String = r.get(0)?;
    let project_id: String = r.get(1)?;
    let ended: Option<i64> = r.get(4)?;
    let resumed: Option<String> = r.get(8)?;
    Ok(Session {
        id: id.parse().map_err(|e| conv_err(0, e))?,
        project_id: project_id.parse().map_err(|e| conv_err(1, e))?,
        agent_id: r.get(2)?,
        started_at: from_ms(r.get(3)?),
        ended_at: ended.map(from_ms),
        total_secs: r.get(5)?,
        active_secs: r.get(6)?,
        exit_code: r.get(7)?,
        resumed_from: resumed
            .map(|s| s.parse().map_err(|e| conv_err(8, e)))
            .transpose()?,
    })
}

impl SessionRepo for SqliteSessionRepo {
    fn insert(&self, s: &Session) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!(
                    "INSERT INTO sessions ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
                ),
                params![
                    s.id.to_string(),
                    s.project_id.to_string(),
                    s.agent_id,
                    to_ms(s.started_at),
                    s.ended_at.map(to_ms),
                    s.total_secs,
                    s.active_secs,
                    s.exit_code,
                    s.resumed_from.map(|id| id.to_string())
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, s: &Session) -> CoreResult<()> {
        let changed = self
            .db
            .conn()
            .execute(
                "UPDATE sessions SET ended_at = ?2, total_secs = ?3, active_secs = ?4, exit_code = ?5 WHERE id = ?1",
                params![
                    s.id.to_string(),
                    s.ended_at.map(to_ms),
                    s.total_secs,
                    s.active_secs,
                    s.exit_code
                ],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("sesión {}", s.id)));
        }
        Ok(())
    }

    fn replace_segments(&self, id: &SessionId, segments: &[ActivitySegment]) -> CoreResult<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        tx.execute(
            "DELETE FROM activity_segments WHERE session_id = ?1",
            [id.to_string()],
        )
        .map_err(storage)?;
        for seg in segments {
            tx.execute(
                "INSERT INTO activity_segments (session_id, start_ms, end_ms) VALUES (?1, ?2, ?3)",
                params![id.to_string(), to_ms(seg.start), to_ms(seg.end)],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }

    fn segments(&self, id: &SessionId) -> CoreResult<Vec<ActivitySegment>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT start_ms, end_ms FROM activity_segments WHERE session_id = ?1 ORDER BY start_ms",
            )
            .map_err(storage)?;
        let segments = stmt
            .query_map([id.to_string()], |r| {
                Ok(ActivitySegment {
                    start: from_ms(r.get(0)?),
                    end: from_ms(r.get(1)?),
                })
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(segments)
    }

    fn list_by_project(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<Session>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM sessions s WHERE s.project_id = ?1 AND {COUNTED} \n                 ORDER BY s.started_at DESC LIMIT ?2"
            ))
            .map_err(storage)?;
        let sessions = stmt
            .query_map(
                params![project_id.to_string(), limit as i64],
                row_to_session,
            )
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(sessions)
    }

    fn time_totals(&self, project_id: &ProjectId, since: DateTime<Utc>) -> CoreResult<TimeTotals> {
        self.db
            .conn()
            .query_row(
                "SELECT COALESCE(SUM(total_secs), 0), COALESCE(SUM(active_secs), 0), COUNT(*)
                 FROM sessions WHERE project_id = ?1 AND started_at >= ?2",
                params![project_id.to_string(), to_ms(since)],
                |r| {
                    Ok(TimeTotals {
                        total_secs: r.get(0)?,
                        active_secs: r.get(1)?,
                        sessions: r.get(2)?,
                    })
                },
            )
            .map_err(storage)
    }

    fn close_dangling(&self) -> CoreResult<usize> {
        self.db
            .conn()
            .execute(
                "UPDATE sessions SET ended_at = started_at + total_secs * 1000 WHERE ended_at IS NULL",
                [],
            )
            .map_err(storage)
    }
}
