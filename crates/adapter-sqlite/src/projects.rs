use std::path::PathBuf;
use std::sync::Arc;

use orchestator_core::domain::{Project, ProjectId};
use orchestator_core::ports::ProjectRepo;
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

const COLS: &str =
    "id, name, path, default_agent, tags, created_at, archived, agents_see_all_repos";

pub struct SqliteProjectRepo {
    db: Arc<Db>,
}

impl SqliteProjectRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn row_to_project(r: &Row<'_>) -> rusqlite::Result<Project> {
    let id: String = r.get(0)?;
    let path: String = r.get(2)?;
    let tags: String = r.get(4)?;
    Ok(Project {
        id: id.parse().map_err(|e| conv_err(0, e))?,
        name: r.get(1)?,
        path: PathBuf::from(path),
        default_agent: r.get(3)?,
        tags: serde_json::from_str(&tags).map_err(|e| conv_err(4, e))?,
        created_at: from_ms(r.get(5)?),
        archived: r.get(6)?,
        agents_see_all_repos: r.get(7)?,
    })
}

impl ProjectRepo for SqliteProjectRepo {
    fn insert(&self, p: &Project) -> CoreResult<()> {
        let tags = serde_json::to_string(&p.tags).map_err(storage)?;
        self.db
            .conn()
            .execute(
                &format!("INSERT INTO projects ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
                params![
                    p.id.to_string(),
                    p.name,
                    p.path.to_string_lossy().into_owned(),
                    p.default_agent,
                    tags,
                    to_ms(p.created_at),
                    p.archived,
                    p.agents_see_all_repos
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, p: &Project) -> CoreResult<()> {
        let tags = serde_json::to_string(&p.tags).map_err(storage)?;
        let changed = self
            .db
            .conn()
            .execute(
                "UPDATE projects SET name = ?2, path = ?3, default_agent = ?4, tags = ?5, archived = ?6, \
                 agents_see_all_repos = ?7 WHERE id = ?1",
                params![
                    p.id.to_string(),
                    p.name,
                    p.path.to_string_lossy().into_owned(),
                    p.default_agent,
                    tags,
                    p.archived,
                    p.agents_see_all_repos
                ],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("proyecto {}", p.id)));
        }
        Ok(())
    }

    fn get(&self, id: &ProjectId) -> CoreResult<Option<Project>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {COLS} FROM projects WHERE id = ?1"),
                [id.to_string()],
                row_to_project,
            )
            .optional()
            .map_err(storage)
    }

    fn list(&self, include_archived: bool) -> CoreResult<Vec<Project>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM projects WHERE (?1 OR archived = 0) ORDER BY name COLLATE NOCASE"
            ))
            .map_err(storage)?;
        let projects = stmt
            .query_map([include_archived], row_to_project)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(projects)
    }
}
