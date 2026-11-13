use std::collections::HashMap;
use std::sync::Arc;

use orchestator_core::CoreResult;
use orchestator_core::domain::{ProjectId, TaskComment, TaskId};
use orchestator_core::ports::CommentRepo;
use rusqlite::{Row, params};

use crate::db::{Db, storage};
use crate::tasks::parse;
use crate::time::{from_ms, to_ms};

const COLS: &str = "id, task_id, author, session_id, body, created_at";

pub struct SqliteCommentRepo {
    db: Arc<Db>,
}

impl SqliteCommentRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_comment(r: &Row<'_>) -> rusqlite::Result<TaskComment> {
    let session: Option<String> = r.get(3)?;
    Ok(TaskComment {
        id: parse(0, r.get(0)?)?,
        task_id: parse(1, r.get(1)?)?,
        author: parse(2, r.get(2)?)?,
        session_id: session.map(|s| parse(3, s)).transpose()?,
        body: r.get(4)?,
        created_at: from_ms(r.get(5)?),
    })
}

impl CommentRepo for SqliteCommentRepo {
    fn add(&self, c: &TaskComment) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!("INSERT INTO task_comments ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"),
                params![
                    c.id.to_string(),
                    c.task_id.to_string(),
                    c.author.as_str(),
                    c.session_id.map(|s| s.to_string()),
                    c.body,
                    to_ms(c.created_at)
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn list_for_task(&self, task_id: &TaskId) -> CoreResult<Vec<TaskComment>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM task_comments WHERE task_id = ?1 ORDER BY created_at, rowid"
            ))
            .map_err(storage)?;
        let rows = stmt
            .query_map([task_id.to_string()], row_to_comment)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }

    fn counts_for_project(&self, project_id: &ProjectId) -> CoreResult<HashMap<TaskId, usize>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT c.task_id, COUNT(*) FROM task_comments c \
                 JOIN tasks t ON t.id = c.task_id WHERE t.project_id = ?1 GROUP BY c.task_id",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map([project_id.to_string()], |r| {
                let n: i64 = r.get(1)?;
                Ok((parse::<TaskId>(0, r.get(0)?)?, n as usize))
            })
            .map_err(storage)?
            .collect::<Result<HashMap<_, _>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }
}
