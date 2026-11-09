use std::collections::HashMap;
use std::sync::Arc;

use orchestator_core::CoreResult;
use orchestator_core::domain::{LineDelta, SessionId};
use orchestator_core::ports::SessionPendingRepo;
use rusqlite::params;

use crate::db::{Db, conv_err, storage};

pub struct SqliteSessionPendingRepo {
    db: Arc<Db>,
}

impl SqliteSessionPendingRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

impl SessionPendingRepo for SqliteSessionPendingRepo {
    fn save(&self, session_id: &SessionId, d: &LineDelta) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "INSERT OR REPLACE INTO session_pending (session_id, files, added, removed) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    session_id.to_string(),
                    d.files as i64,
                    d.added as i64,
                    d.removed as i64
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn get_many(&self, ids: &[SessionId]) -> CoreResult<HashMap<SessionId, LineDelta>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let marks = vec!["?"; ids.len()].join(", ");
        let sql = format!(
            "SELECT session_id, files, added, removed FROM session_pending WHERE session_id IN ({marks})"
        );
        let conn = self.db.conn();
        let mut stmt = conn.prepare(&sql).map_err(storage)?;
        let keys: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        let rows = stmt
            .query_map(rusqlite::params_from_iter(keys.iter()), |r| {
                let id: String = r.get(0)?;
                let id: SessionId = id.parse().map_err(|e| conv_err(0, e))?;
                let (f, a, rm): (i64, i64, i64) = (r.get(1)?, r.get(2)?, r.get(3)?);
                Ok((
                    id,
                    LineDelta {
                        files: f as u64,
                        added: a as u64,
                        removed: rm as u64,
                    },
                ))
            })
            .map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }
}
