use std::sync::Arc;

use chrono::NaiveDate;
use orchestator_core::domain::{
    Milestone, MilestoneId, Progress, ProjectId, Task, TaskDep, TaskId,
};
use orchestator_core::ports::{MilestoneRepo, TaskRepo};
use orchestator_core::{CoreError, CoreResult};
use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

const M_COLS: &str = "id, project_id, title, due, created_at";
const T_COLS: &str = "id, project_id, milestone_id, title, body, status, assignee, position, created_at, done_at, repo_id, origin, created_by_session";

pub struct SqliteMilestoneRepo {
    db: Arc<Db>,
}

impl SqliteMilestoneRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

pub struct SqliteTaskRepo {
    db: Arc<Db>,
}

impl SqliteTaskRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

pub(crate) fn parse<T: std::str::FromStr>(idx: usize, s: String) -> rusqlite::Result<T>
where
    T::Err: std::error::Error + Send + Sync + 'static,
{
    s.parse().map_err(|e| conv_err(idx, e))
}

fn row_to_milestone(r: &Row<'_>) -> rusqlite::Result<Milestone> {
    let due: Option<String> = r.get(3)?;
    Ok(Milestone {
        id: parse(0, r.get(0)?)?,
        project_id: parse(1, r.get(1)?)?,
        title: r.get(2)?,
        due: due
            .map(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").map_err(|e| conv_err(3, e)))
            .transpose()?,
        created_at: from_ms(r.get(4)?),
    })
}

fn row_to_task(r: &Row<'_>) -> rusqlite::Result<Task> {
    let milestone: Option<String> = r.get(2)?;
    let assignee: Option<String> = r.get(6)?;
    let done_at: Option<i64> = r.get(9)?;
    let repo: Option<String> = r.get(10)?;
    let session: Option<String> = r.get(12)?;
    Ok(Task {
        id: parse(0, r.get(0)?)?,
        project_id: parse(1, r.get(1)?)?,
        milestone_id: milestone.map(|m| parse(2, m)).transpose()?,
        title: r.get(3)?,
        body: r.get(4)?,
        status: parse(5, r.get(5)?)?,
        assignee: assignee.map(|a| parse(6, a)).transpose()?,
        position: r.get(7)?,
        created_at: from_ms(r.get(8)?),
        done_at: done_at.map(from_ms),
        repo_id: repo.map(|s| parse(10, s)).transpose()?,
        origin: parse(11, r.get(11)?)?,
        created_by_session: session.map(|s| parse(12, s)).transpose()?,
    })
}

fn due_str(d: Option<NaiveDate>) -> Option<String> {
    d.map(|d| d.format("%Y-%m-%d").to_string())
}

impl MilestoneRepo for SqliteMilestoneRepo {
    fn insert(&self, m: &Milestone) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!("INSERT INTO milestones ({M_COLS}) VALUES (?1, ?2, ?3, ?4, ?5)"),
                params![
                    m.id.to_string(),
                    m.project_id.to_string(),
                    m.title,
                    due_str(m.due),
                    to_ms(m.created_at)
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, m: &Milestone) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute(
                "UPDATE milestones SET title = ?2, due = ?3 WHERE id = ?1",
                params![m.id.to_string(), m.title, due_str(m.due)],
            )
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("hito {}", m.id)));
        }
        Ok(())
    }

    fn delete(&self, id: &MilestoneId) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute("DELETE FROM milestones WHERE id = ?1", [id.to_string()])
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("hito {id}")));
        }
        Ok(())
    }

    fn get(&self, id: &MilestoneId) -> CoreResult<Option<Milestone>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {M_COLS} FROM milestones WHERE id = ?1"),
                [id.to_string()],
                row_to_milestone,
            )
            .optional()
            .map_err(storage)
    }

    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Milestone>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {M_COLS} FROM milestones WHERE project_id = ?1 \
                 ORDER BY due IS NULL, due, created_at"
            ))
            .map_err(storage)?;
        let rows = stmt
            .query_map([project_id.to_string()], row_to_milestone)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }
}

impl TaskRepo for SqliteTaskRepo {
    fn insert(&self, t: &Task) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                &format!(
                    "INSERT INTO tasks ({T_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"
                ),
                params![
                    t.id.to_string(),
                    t.project_id.to_string(),
                    t.milestone_id.map(|m| m.to_string()),
                    t.title,
                    t.body,
                    t.status.as_str(),
                    t.assignee.map(|a| a.as_str()),
                    t.position,
                    to_ms(t.created_at),
                    t.done_at.map(to_ms),
                    t.repo_id.map(|id| id.to_string()),
                    t.origin.as_str(),
                    t.created_by_session.map(|s| s.to_string())
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn update(&self, t: &Task) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute(
                "UPDATE tasks SET milestone_id = ?2, title = ?3, body = ?4, status = ?5, \
                 assignee = ?6, position = ?7, done_at = ?8, repo_id = ?9, origin = ?10,                  created_by_session = ?11 WHERE id = ?1",
                params![
                    t.id.to_string(),
                    t.milestone_id.map(|m| m.to_string()),
                    t.title,
                    t.body,
                    t.status.as_str(),
                    t.assignee.map(|a| a.as_str()),
                    t.position,
                    t.done_at.map(to_ms),
                    t.repo_id.map(|id| id.to_string()),
                    t.origin.as_str(),
                    t.created_by_session.map(|s| s.to_string())
                ],
            )
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("tarea {}", t.id)));
        }
        Ok(())
    }

    fn delete(&self, id: &TaskId) -> CoreResult<()> {
        let n = self
            .db
            .conn()
            .execute("DELETE FROM tasks WHERE id = ?1", [id.to_string()])
            .map_err(storage)?;
        if n == 0 {
            return Err(CoreError::NotFound(format!("tarea {id}")));
        }
        Ok(())
    }

    fn get(&self, id: &TaskId) -> CoreResult<Option<Task>> {
        self.db
            .conn()
            .query_row(
                &format!("SELECT {T_COLS} FROM tasks WHERE id = ?1"),
                [id.to_string()],
                row_to_task,
            )
            .optional()
            .map_err(storage)
    }

    fn list_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<Task>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {T_COLS} FROM tasks WHERE project_id = ?1 ORDER BY position, created_at"
            ))
            .map_err(storage)?;
        let rows = stmt
            .query_map([project_id.to_string()], row_to_task)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }

    fn max_position(
        &self,
        project_id: &ProjectId,
        milestone_id: Option<&MilestoneId>,
    ) -> CoreResult<Option<i64>> {
        self.db
            .conn()
            .query_row(
                "SELECT MAX(position) FROM tasks WHERE project_id = ?1 AND milestone_id IS ?2",
                params![project_id.to_string(), milestone_id.map(|m| m.to_string())],
                |r| r.get(0),
            )
            .map_err(storage)
    }

    fn swap_positions(&self, a: &TaskId, b: &TaskId) -> CoreResult<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction().map_err(storage)?;
        let pos = |id: &TaskId| -> CoreResult<i64> {
            tx.query_row(
                "SELECT position FROM tasks WHERE id = ?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?
            .ok_or_else(|| CoreError::NotFound(format!("tarea {id}")))
        };
        let (pa, pb) = (pos(a)?, pos(b)?);
        tx.execute(
            "UPDATE tasks SET position = ?2 WHERE id = ?1",
            params![a.to_string(), pb],
        )
        .map_err(storage)?;
        tx.execute(
            "UPDATE tasks SET position = ?2 WHERE id = ?1",
            params![b.to_string(), pa],
        )
        .map_err(storage)?;
        tx.commit().map_err(storage)
    }

    fn deps_by_project(&self, project_id: &ProjectId) -> CoreResult<Vec<TaskDep>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT d.task_id, d.blocked_by FROM task_deps d \
                 JOIN tasks t ON t.id = d.task_id WHERE t.project_id = ?1",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map([project_id.to_string()], |r| {
                Ok(TaskDep {
                    task_id: parse(0, r.get(0)?)?,
                    blocked_by: parse(1, r.get(1)?)?,
                })
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }

    fn add_dep(&self, dep: &TaskDep) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "INSERT OR IGNORE INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
                params![dep.task_id.to_string(), dep.blocked_by.to_string()],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn remove_dep(&self, dep: &TaskDep) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "DELETE FROM task_deps WHERE task_id = ?1 AND blocked_by = ?2",
                params![dep.task_id.to_string(), dep.blocked_by.to_string()],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn progress_by_project(&self) -> CoreResult<Vec<(ProjectId, Progress)>> {
        let conn = self.db.conn();
        let mut stmt = conn
            .prepare(
                "SELECT project_id, SUM(status = 'done'), SUM(status != 'wontfix') \
                 FROM tasks GROUP BY project_id",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map([], |r| {
                let (done, counted): (i64, i64) = (r.get(1)?, r.get(2)?);
                Ok((
                    parse(0, r.get(0)?)?,
                    Progress {
                        done: done as u32,
                        counted: counted as u32,
                    },
                ))
            })
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }
}
