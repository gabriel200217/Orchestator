use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::domain::{ProjectId, Step, StepDep, StepId};
use orchestator_core::ports::StepRepo;
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

const COLS: &str = "id, project_id, key, title, prompt, agent_id, status, position, last_session_id, updated_at, repo_id";

pub struct SqliteStepRepo {
    db: Arc<Db>,
}

impl SqliteStepRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

fn parse<T: std::str::FromStr>(idx: usize, s: String) -> rusqlite::Result<T>
where
    T::Err: std::error::Error + Send + Sync + 'static,
{
    s.parse().map_err(|e| conv_err(idx, e))
}

fn row_to_step(r: &Row<'_>) -> rusqlite::Result<Step> {
    let last: Option<String> = r.get(8)?;
    let repo: Option<String> = r.get(10)?;
    Ok(Step {
        id: parse(0, r.get(0)?)?,
        project_id: parse(1, r.get(1)?)?,
        key: r.get(2)?,
        title: r.get(3)?,
        prompt: r.get(4)?,
        agent_id: r.get(5)?,
        status: parse(6, r.get(6)?)?,
        position: r.get(7)?,
        last_session_id: last.map(|s| parse(8, s)).transpose()?,
        updated_at: from_ms(r.get(9)?),
        repo_id: repo.map(|s| parse(10, s)).transpose()?,
    })
}

impl StepRepo for SqliteStepRepo {
    fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<Step>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLS} FROM steps WHERE project_id = ?1 ORDER BY position"
            ))
            .map_err(storage)?;
        stmt.query_map([project_id.to_string()], row_to_step)
            .map_err(storage)?
            .collect::<Result<_, _>>()
            .map_err(storage)
    }

    fn deps(&self, project_id: &ProjectId) -> CoreResult<Vec<StepDep>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT d.step_id, d.depends_on FROM step_deps d \
                 JOIN steps s ON s.id = d.step_id WHERE s.project_id = ?1",
            )
            .map_err(storage)?;
        stmt.query_map([project_id.to_string()], |r| {
            Ok(StepDep {
                step_id: parse(0, r.get(0)?)?,
                depends_on: parse(1, r.get(1)?)?,
            })
        })
        .map_err(storage)?
        .collect::<Result<_, _>>()
        .map_err(storage)
    }

    fn get(&self, id: &StepId) -> CoreResult<Option<Step>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {COLS} FROM steps WHERE id = ?1"),
                [id.to_string()],
                row_to_step,
            )
            .optional()
            .map_err(storage)
    }

    fn insert_pipeline(&self, steps: &[Step], deps: &[StepDep]) -> CoreResult<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        for s in steps {
            tx.execute(
                &format!(
                    "INSERT INTO steps ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
                ),
                params![
                    s.id.to_string(),
                    s.project_id.to_string(),
                    s.key,
                    s.title,
                    s.prompt,
                    s.agent_id,
                    s.status.as_str(),
                    s.position,
                    s.last_session_id.map(|id| id.to_string()),
                    to_ms(s.updated_at),
                    s.repo_id.map(|id| id.to_string())
                ],
            )
            .map_err(storage)?;
        }
        for d in deps {
            tx.execute(
                "INSERT INTO step_deps (step_id, depends_on) VALUES (?1, ?2)",
                params![d.step_id.to_string(), d.depends_on.to_string()],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)
    }

    fn update(&self, s: &Step) -> CoreResult<()> {
        let changed = self
            .db
            .conn()
            .execute(
                "UPDATE steps SET title = ?2, prompt = ?3, agent_id = ?4, status = ?5, \
                 position = ?6, last_session_id = ?7, updated_at = ?8, repo_id = ?9 WHERE id = ?1",
                params![
                    s.id.to_string(),
                    s.title,
                    s.prompt,
                    s.agent_id,
                    s.status.as_str(),
                    s.position,
                    s.last_session_id.map(|id| id.to_string()),
                    to_ms(s.updated_at),
                    s.repo_id.map(|id| id.to_string())
                ],
            )
            .map_err(storage)?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("paso {}", s.id)));
        }
        Ok(())
    }

    fn reset_in_progress(&self, now: DateTime<Utc>) -> CoreResult<Vec<ProjectId>> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let projects: Vec<ProjectId> = {
            let mut stmt = tx
                .prepare("SELECT DISTINCT project_id FROM steps WHERE status = 'in_progress'")
                .map_err(storage)?;
            stmt.query_map([], |r| parse(0, r.get(0)?))
                .map_err(storage)?
                .collect::<Result<_, _>>()
                .map_err(storage)?
        };
        tx.execute(
            "UPDATE steps SET status = 'review', updated_at = ?1 WHERE status = 'in_progress'",
            [to_ms(now)],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(projects)
    }
}
