use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::CoreResult;
use orchestator_core::domain::ProjectId;
use orchestator_core::ports::{ActiveSpan, ActivityRepo, SessionSpan, UsagePoint};
use rusqlite::{Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

/// Excluye arranques fallidos: cerrados, sin tiempo y sin código de salida.
pub(crate) const COUNTED: &str =
    "NOT (s.ended_at IS NOT NULL AND s.total_secs = 0 AND s.exit_code IS NULL)";

pub struct SqliteActivityRepo {
    db: Arc<Db>,
}

impl SqliteActivityRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    fn query<T>(
        &self,
        sql: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> CoreResult<Vec<T>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare(sql).map_err(storage)?;
        let rows = stmt
            .query_map(params![to_ms(from), to_ms(to)], map)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }
}

fn project_id(r: &Row<'_>) -> rusqlite::Result<ProjectId> {
    let raw: String = r.get(0)?;
    raw.parse().map_err(|e| conv_err(0, e))
}

impl ActivityRepo for SqliteActivityRepo {
    fn active_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<ActiveSpan>> {
        self.query(
            "SELECT s.project_id, a.start_ms, a.end_ms FROM activity_segments a \
             JOIN sessions s ON s.id = a.session_id \
             WHERE a.end_ms > ?1 AND a.start_ms < ?2 ORDER BY a.start_ms",
            from,
            to,
            |r| {
                Ok(ActiveSpan {
                    project_id: project_id(r)?,
                    start: from_ms(r.get(1)?),
                    end: from_ms(r.get(2)?),
                })
            },
        )
    }

    fn session_spans(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> CoreResult<Vec<SessionSpan>> {
        self.query(
            &format!(
                "SELECT s.project_id, s.started_at, s.ended_at FROM sessions s \
                 WHERE s.started_at < ?2 AND (s.ended_at IS NULL OR s.ended_at > ?1) AND {COUNTED}"
            ),
            from,
            to,
            |r| {
                let ended: Option<i64> = r.get(2)?;
                Ok(SessionSpan {
                    project_id: project_id(r)?,
                    started_at: from_ms(r.get(1)?),
                    ended_at: ended.map(from_ms),
                })
            },
        )
    }

    fn usage_points(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<UsagePoint>> {
        self.query(
            "SELECT s.project_id, u.ts, u.cost_usd FROM agent_usage u \
             JOIN sessions s ON s.id = u.session_id \
             WHERE u.ts >= ?1 AND u.ts < ?2",
            from,
            to,
            |r| {
                Ok(UsagePoint {
                    project_id: project_id(r)?,
                    ts: from_ms(r.get(1)?),
                    cost_usd: r.get(2)?,
                })
            },
        )
    }
}
