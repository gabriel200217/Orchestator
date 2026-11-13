use std::sync::Arc;

use orchestator_core::domain::{Doc, DocId, DocSummary, ProjectId};
use orchestator_core::ports::DocRepo;
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Db, storage};
use crate::tasks::parse;
use crate::time::{from_ms, to_ms};

const COLS: &str = "id, project_id, repo_id, title, body, session_id, created_at, updated_at";

pub struct SqliteDocRepo {
    db: Arc<Db>,
}

impl SqliteDocRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_doc(r: &Row<'_>) -> rusqlite::Result<Doc> {
    let repo: Option<String> = r.get(2)?;
    let session: Option<String> = r.get(5)?;
    Ok(Doc {
        id: parse(0, r.get(0)?)?,
        project_id: parse(1, r.get(1)?)?,
        repo_id: repo.map(|s| parse(2, s)).transpose()?,
        title: r.get(3)?,
        body: r.get(4)?,
        session_id: session.map(|s| parse(5, s)).transpose()?,
        created_at: from_ms(r.get(6)?),
        updated_at: from_ms(r.get(7)?),
    })
}

impl DocRepo for SqliteDocRepo {
    fn insert(&self, d: &Doc) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!("INSERT INTO docs ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
                params![
                    d.id.to_string(),
                    d.project_id.to_string(),
                    d.repo_id.map(|r| r.to_string()),
                    d.title,
                    d.body,
                    d.session_id.map(|s| s.to_string()),
                    to_ms(d.created_at),
                    to_ms(d.updated_at)
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, d: &Doc) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute(
                "UPDATE docs SET repo_id = ?2, title = ?3, body = ?4, updated_at = ?5 WHERE id = ?1",
                params![
                    d.id.to_string(),
                    d.repo_id.map(|r| r.to_string()),
                    d.title,
                    d.body,
                    to_ms(d.updated_at)
                ],
            )
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("documento {}", d.id)));
        }
        Ok(())
    }

    fn get(&self, id: &DocId) -> CoreResult<Option<Doc>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {COLS} FROM docs WHERE id = ?1"),
                [id.to_string()],
                row_to_doc,
            )
            .optional()
            .map_err(storage)
    }

    fn list_for_project(&self, project_id: &ProjectId) -> CoreResult<Vec<DocSummary>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, repo_id, title, session_id, updated_at FROM docs \
                 WHERE project_id = ?1 ORDER BY updated_at DESC, rowid DESC",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map([project_id.to_string()], |r| {
                let repo: Option<String> = r.get(1)?;
                let session: Option<String> = r.get(3)?;
                Ok(DocSummary {
                    id: parse(0, r.get(0)?)?,
                    repo_id: repo.map(|s| parse(1, s)).transpose()?,
                    title: r.get(2)?,
                    session_id: session.map(|s| parse(3, s)).transpose()?,
                    updated_at: from_ms(r.get(4)?),
                })
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }

    fn delete(&self, id: &DocId) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute("DELETE FROM docs WHERE id = ?1", [id.to_string()])
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("documento {id}")));
        }
        Ok(())
    }
}
