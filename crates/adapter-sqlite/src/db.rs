use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use orchestator_core::{CoreError, CoreResult};
use rusqlite::Connection;

/// Migraciones en orden. El índice + 1 es el `user_version` resultante.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_projects.sql"),
    include_str!("../migrations/002_sessions.sql"),
    include_str!("../migrations/003_usage.sql"),
    include_str!("../migrations/004_dashboard_indexes.sql"),
    include_str!("../migrations/005_tool_calls.sql"),
    include_str!("../migrations/006_session_pending.sql"),
    include_str!("../migrations/007_tasks.sql"),
    include_str!("../migrations/008_steps.sql"),
];

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &Path) -> CoreResult<Arc<Self>> {
        let conn = Connection::open(path).map_err(storage)?;
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))
            .map_err(storage)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> CoreResult<Arc<Self>> {
        Self::init(Connection::open_in_memory().map_err(storage)?)
    }

    fn init(mut conn: Connection) -> CoreResult<Arc<Self>> {
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(storage)?;
        migrate(&mut conn)?;
        Ok(Arc::new(Self {
            conn: Mutex::new(conn),
        }))
    }

    pub fn schema_version(&self) -> CoreResult<i64> {
        self.conn()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(storage)
    }

    pub(crate) fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().expect("sqlite mutex poisoned")
    }
}

pub fn latest_version() -> i64 {
    MIGRATIONS.len() as i64
}

fn migrate(conn: &mut Connection) -> CoreResult<()> {
    let current: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(storage)?;
    let latest = MIGRATIONS.len() as i64;
    if current < 0 {
        return Err(CoreError::Storage(format!(
            "versión de esquema inválida (v{current})"
        )));
    }
    if current > latest {
        return Err(CoreError::Storage(format!(
            "la base de datos fue creada por una versión más nueva de Orchestator (v{current} > v{latest})"
        )));
    }
    for (idx, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction().map_err(storage)?;
        tx.execute_batch(sql).map_err(storage)?;
        tx.pragma_update(None, "user_version", (idx + 1) as i64)
            .map_err(storage)?;
        tx.commit().map_err(storage)?;
    }
    Ok(())
}

pub(crate) fn storage(e: impl std::fmt::Display) -> CoreError {
    CoreError::Storage(e.to_string())
}

pub(crate) fn conv_err<E>(idx: usize, e: E) -> rusqlite::Error
where
    E: std::error::Error + Send + Sync + 'static,
{
    rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e))
}
