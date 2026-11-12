use std::path::{Path, PathBuf};
use std::sync::Arc;

use orchestator_core::domain::{ProjectId, Repo, RepoId, default_repo_name};
use orchestator_core::ports::RepoRepo;
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{OptionalExtension, Row, Transaction, params};

use crate::db::{Db, conv_err, storage};

const COLS: &str = "id, project_id, name, path, position, archived";

pub struct SqliteRepoRepo {
    db: Arc<Db>,
}

impl SqliteRepoRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_repo(r: &Row<'_>) -> rusqlite::Result<Repo> {
    let id: String = r.get(0)?;
    let project: String = r.get(1)?;
    let path: String = r.get(3)?;
    Ok(Repo {
        id: id.parse().map_err(|e| conv_err(0, e))?,
        project_id: project.parse().map_err(|e| conv_err(1, e))?,
        name: r.get(2)?,
        path: PathBuf::from(path),
        position: r.get(4)?,
        archived: r.get(5)?,
    })
}

impl RepoRepo for SqliteRepoRepo {
    fn insert(&self, r: &Repo) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!("INSERT INTO repos ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"),
                params![
                    r.id.to_string(),
                    r.project_id.to_string(),
                    r.name,
                    r.path.to_string_lossy().into_owned(),
                    r.position,
                    r.archived
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, r: &Repo) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute(
                "UPDATE repos SET name = ?2, path = ?3, position = ?4, archived = ?5 WHERE id = ?1",
                params![
                    r.id.to_string(),
                    r.name,
                    r.path.to_string_lossy().into_owned(),
                    r.position,
                    r.archived
                ],
            )
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("repo {}", r.id)));
        }
        Ok(())
    }

    fn get(&self, id: &RepoId) -> CoreResult<Option<Repo>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {COLS} FROM repos WHERE id = ?1"),
                [id.to_string()],
                row_to_repo,
            )
            .optional()
            .map_err(storage)
    }

    fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM repos WHERE project_id = ?1 AND (?2 OR archived = 0) ORDER BY position"
            ))
            .map_err(storage)?;
        stmt.query_map(
            params![project_id.to_string(), include_archived],
            row_to_repo,
        )
        .map_err(storage)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage)
    }

    fn list_all_active(&self) -> CoreResult<Vec<Repo>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!("SELECT {COLS} FROM repos WHERE archived = 0"))
            .map_err(storage)?;
        stmt.query_map([], row_to_repo)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)
    }

    fn swap_positions(&self, a: &RepoId, b: &RepoId) -> CoreResult<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let pos = |id: &RepoId| -> CoreResult<i64> {
            tx.query_row(
                "SELECT position FROM repos WHERE id = ?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or_else(|| CoreError::NotFound(format!("repo {id}")))
        };
        let (pa, pb) = (pos(a)?, pos(b)?);
        tx.execute(
            "UPDATE repos SET position = ?2 WHERE id = ?1",
            params![a.to_string(), pb],
        )
        .map_err(storage)?;
        tx.execute(
            "UPDATE repos SET position = ?2 WHERE id = ?1",
            params![b.to_string(), pa],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)
    }
}

/// Relleno de la migración 009: cada proyecto recibe un repo con su ruta, y sus
/// sesiones apuntan a él.
pub(crate) fn backfill_009(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let projects: Vec<(String, String)> = {
        let mut stmt = tx.prepare("SELECT id, path FROM projects")?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?
    };
    for (project_id, path) in projects {
        let repo_id = RepoId::new().to_string();
        let name = default_repo_name(Path::new(&path));
        tx.execute(
            "INSERT INTO repos (id, project_id, name, path, position, archived) VALUES (?1, ?2, ?3, ?4, 0, 0)",
            params![repo_id, project_id, name, path],
        )?;
        tx.execute(
            "UPDATE sessions SET repo_id = ?1 WHERE project_id = ?2",
            params![repo_id, project_id],
        )?;
    }
    Ok(())
}
