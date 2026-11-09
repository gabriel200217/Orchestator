use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::CoreResult;
use orchestator_core::domain::{ProjectId, Session, SessionId, ToolCall, ToolEvent};
use orchestator_core::ports::ToolCallRepo;
use rusqlite::{Row, params};

use crate::db::{Db, conv_err, storage};
use crate::sessions::{COLS, row_to_session};
use crate::time::{from_ms, to_ms};

const TOOL_COLS: &str = "t.tool_use_id, t.session_id, t.name, t.server, t.detail, \
    t.sidechain, t.started_at, t.ended_at, t.is_error";

pub struct SqliteToolCallRepo {
    db: Arc<Db>,
}

impl SqliteToolCallRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_call(r: &Row<'_>) -> rusqlite::Result<ToolCall> {
    let session_id: String = r.get(1)?;
    let ended: Option<i64> = r.get(7)?;
    let is_error: Option<bool> = r.get(8)?;
    Ok(ToolCall {
        tool_use_id: r.get(0)?,
        session_id: session_id.parse().map_err(|e| conv_err(1, e))?,
        name: r.get(2)?,
        server: r.get(3)?,
        detail: r.get(4)?,
        sidechain: r.get(5)?,
        started_at: from_ms(r.get(6)?),
        ended_at: ended.map(from_ms),
        is_error,
    })
}

impl ToolCallRepo for SqliteToolCallRepo {
    fn record(&self, events: &[ToolEvent]) -> CoreResult<usize> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let mut changed = 0;
        for e in events {
            changed += match e {
                ToolEvent::Started {
                    tool_use_id,
                    session_id,
                    name,
                    server,
                    detail,
                    sidechain,
                    ts,
                } => tx.execute(
                    "INSERT OR IGNORE INTO tool_calls \
                     (tool_use_id, session_id, name, server, detail, sidechain, started_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        tool_use_id,
                        session_id.to_string(),
                        name,
                        server,
                        detail,
                        sidechain,
                        to_ms(*ts)
                    ],
                ),
                ToolEvent::Finished {
                    tool_use_id,
                    ts,
                    is_error,
                } => tx.execute(
                    "UPDATE tool_calls SET ended_at = ?2, is_error = ?3 \
                     WHERE tool_use_id = ?1 AND ended_at IS NULL",
                    params![tool_use_id, to_ms(*ts), is_error],
                ),
            }
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
        Ok(changed)
    }

    fn session_calls(&self, session_id: &SessionId) -> CoreResult<Vec<ToolCall>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {TOOL_COLS} FROM tool_calls t WHERE t.session_id = ?1 ORDER BY t.started_at"
            ))
            .map_err(storage)?;
        let calls = stmt
            .query_map([session_id.to_string()], row_to_call)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(calls)
    }

    fn range_calls(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<Vec<ToolCall>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {TOOL_COLS} FROM tool_calls t JOIN sessions s ON s.id = t.session_id \
                 WHERE t.started_at >= ?1 AND t.started_at < ?2 \
                 AND (?3 IS NULL OR s.project_id = ?3) ORDER BY t.started_at"
            ))
            .map_err(storage)?;
        let calls = stmt
            .query_map(
                params![to_ms(from), to_ms(to), project_id.map(|p| p.to_string())],
                row_to_call,
            )
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(calls)
    }

    fn unscanned_sessions(&self) -> CoreResult<Vec<Session>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM sessions \
                 WHERE ended_at IS NOT NULL AND tools_scanned = 0 ORDER BY started_at"
            ))
            .map_err(storage)?;
        let sessions = stmt
            .query_map([], row_to_session)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(sessions)
    }

    fn mark_scanned(&self, session_id: &SessionId) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "UPDATE sessions SET tools_scanned = 1 WHERE id = ?1",
                [session_id.to_string()],
            )
            .map_err(storage)?;
        Ok(())
    }
}
