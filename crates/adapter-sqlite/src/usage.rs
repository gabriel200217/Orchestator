use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::CoreResult;
use orchestator_core::domain::{AgentUsage, ProjectId, SessionId, UsageTotals};
use orchestator_core::ports::UsageRepo;
use rusqlite::{Row, params};

use crate::db::{Db, storage};
use crate::time::to_ms;

const SUMS: &str = "COALESCE(SUM(u.input), 0), COALESCE(SUM(u.output), 0), \
    COALESCE(SUM(u.cache_read), 0), COALESCE(SUM(u.cache_write_5m), 0), \
    COALESCE(SUM(u.cache_write_1h), 0), COALESCE(SUM(u.cost_usd), 0.0), \
    COUNT(u.message_id), COALESCE(SUM(CASE WHEN u.priced = 0 THEN 1 ELSE 0 END), 0)";

pub struct SqliteUsageRepo {
    db: Arc<Db>,
}

impl SqliteUsageRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_totals(r: &Row<'_>) -> rusqlite::Result<UsageTotals> {
    Ok(UsageTotals {
        input: r.get(0)?,
        output: r.get(1)?,
        cache_read: r.get(2)?,
        cache_write_5m: r.get(3)?,
        cache_write_1h: r.get(4)?,
        cost_usd: r.get(5)?,
        messages: r.get(6)?,
        unpriced_messages: r.get(7)?,
    })
}

impl UsageRepo for SqliteUsageRepo {
    fn record(&self, usages: &[AgentUsage]) -> CoreResult<Vec<AgentUsage>> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let mut inserted = Vec::new();
        for u in usages {
            let n = tx
                .execute(
                    "INSERT OR IGNORE INTO agent_usage (message_id, session_id, model, input, output, \
                     cache_read, cache_write_5m, cache_write_1h, sidechain, cost_usd, priced, ts) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        u.message_id,
                        u.session_id.to_string(),
                        u.model,
                        u.input,
                        u.output,
                        u.cache_read,
                        u.cache_write_5m,
                        u.cache_write_1h,
                        u.sidechain,
                        u.cost_usd,
                        u.priced,
                        to_ms(u.ts)
                    ],
                )
                .map_err(storage)?;
            if n == 1 {
                inserted.push(u.clone());
            }
        }
        tx.commit().map_err(storage)?;
        Ok(inserted)
    }

    fn session_totals(&self, session_id: &SessionId) -> CoreResult<UsageTotals> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {SUMS} FROM agent_usage u WHERE u.session_id = ?1"),
                [session_id.to_string()],
                row_to_totals,
            )
            .map_err(storage)
    }

    fn project_totals(
        &self,
        project_id: &ProjectId,
        since: DateTime<Utc>,
    ) -> CoreResult<UsageTotals> {
        self.db
            .conn()
            .query_row(
                &format!(
                    "SELECT {SUMS} FROM agent_usage u JOIN sessions s ON s.id = u.session_id \
                     WHERE s.project_id = ?1 AND s.started_at >= ?2"
                ),
                params![project_id.to_string(), to_ms(since)],
                row_to_totals,
            )
            .map_err(storage)
    }
}
