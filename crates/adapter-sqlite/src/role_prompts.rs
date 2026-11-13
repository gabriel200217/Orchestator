use std::sync::Arc;

use orchestator_core::CoreResult;
use orchestator_core::domain::{ProjectId, RoleKey, RolePrompt};
use orchestator_core::ports::RolePromptRepo;
use rusqlite::{OptionalExtension, params};

use crate::db::{Db, storage};
use crate::time::{from_ms, to_ms};

pub struct SqliteRolePromptRepo {
    db: Arc<Db>,
}

impl SqliteRolePromptRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

impl RolePromptRepo for SqliteRolePromptRepo {
    fn get(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<Option<RolePrompt>> {
        self.db
            .conn()
            .query_row(
                "SELECT body, updated_at FROM role_prompts WHERE project_id = ?1 AND role = ?2",
                params![project_id.to_string(), role.as_str()],
                |r| {
                    Ok(RolePrompt {
                        project_id: *project_id,
                        role,
                        body: r.get(0)?,
                        updated_at: from_ms(r.get(1)?),
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn set(&self, prompt: &RolePrompt) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "INSERT INTO role_prompts (project_id, role, body, updated_at) \
                 VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (project_id, role) DO UPDATE SET \
                 body = excluded.body, updated_at = excluded.updated_at",
                params![
                    prompt.project_id.to_string(),
                    prompt.role.as_str(),
                    prompt.body,
                    to_ms(prompt.updated_at)
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn delete(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "DELETE FROM role_prompts WHERE project_id = ?1 AND role = ?2",
                params![project_id.to_string(), role.as_str()],
            )
            .map_err(storage)?;
        Ok(())
    }
}
