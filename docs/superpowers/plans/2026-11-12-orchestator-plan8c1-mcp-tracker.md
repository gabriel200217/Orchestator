# Orchestator — Plan 8c-1: Orchestator como tracker MCP de los agentes — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Que cada sesión de Claude Code lanzada desde Orchestator reciba un servidor MCP local con el que lee y escribe las tareas, comentarios y documentos de su proyecto, y que la UI vea esos cambios al momento.

**Architecture:**
- `core`:
  - Entidades nuevas: `TaskComment` (`domain/comments.rs`), `Doc` (`domain/docs.rs`) y `TaskOrigin` en `Task`.
  - Puertos nuevos: `CommentRepo`, `DocRepo` y `ToolServer`.
  - Servicios: `DocService` (nuevo) y `TrackerService` (nuevo), la fachada para agentes con las reglas de ámbito y de `done` vetado.
  - `SessionService` pide un token al lanzar y lo revoca al cerrar.
- `adapter-mcp` (crate nuevo): `protocol.rs` (JSON-RPC puro), `tools.rs` (catálogo y despacho) y `server.rs` (`tiny_http` en `127.0.0.1:0`, token → `AgentCaller`).
- `agent-claude-code`: escribe `<datos>/mcp/<sesión>.json` y añade `--mcp-config` y `--allowedTools` antes de `--session-id`.
- App: cableado, comandos de comentarios y documentos, evento `docs://changed`, comentarios en el editor de tareas y subpestaña Documentos.

**Tech Stack:** Rust 2024 (workspace), rusqlite 0.41 (bundled), chrono, serde/serde_json, uuid, **tiny_http 0.12** (nueva), Tauri 2, React 19 + TS + TanStack Query, vitest.

**Spec:** `docs/superpowers/specs/2026-11-12-orchestator-plan8c1-mcp-tracker-design.md`

## Global Constraints

- **Dependencias:** `core` no depende de ningún adaptador. La única dependencia externa nueva es `tiny_http = "0.12"` (en `[workspace.dependencies]`), y solo la usa `crates/adapter-mcp`. Ninguna dependencia npm nueva.
- **Servidor:** escucha solo en `127.0.0.1`, puerto `0` (libre). Ruta `/mcp`, solo `POST`. Cuerpo máximo `1024 * 1024` bytes. Nombre del servidor: `orchestator`.
- **Versiones de protocolo conocidas:** `["2025-03-26", "2025-06-18", "2025-11-25"]`. Si el cliente pide otra, se responde la última.
- **Herramientas (13, exactas):** `get_context`, `list_tasks`, `get_task`, `create_task`, `update_task`, `set_task_status`, `add_dependency`, `remove_dependency`, `comment_task`, `list_docs`, `get_doc`, `create_doc`, `update_doc`.
- **Mensajes exactos:**
  - `"el comentario no puede estar vacío"`
  - `"el comentario es demasiado largo (máx. 20000 caracteres)"`
  - `"el título del documento no puede estar vacío"`
  - `"el título del documento es demasiado largo (máx. 200 caracteres)"`
  - `"el documento es demasiado largo (máx. 200000 caracteres)"`
  - `"Solo una persona puede marcar una tarea como hecha: déjala en review."`
  - `"estado inicial inválido: <estado> (usa backlog, needs_info o ready)"`
  - `NotFound`: `"tarea <id>"`, `"hito <id>"`, `"documento <id>"`, `"repo <texto>"`, `"proyecto <id>"`.
  - `CoreError::Agent("no se pudo preparar el MCP: <error>")`.
  - HTTP: 404 `"no encontrado"`, 405 `"método no permitido"`, 403 `"origen no permitido"`, 401 `"token inválido"`, 413 `"cuerpo demasiado grande"`, siempre como `{"error": "<texto>"}`.
- **Línea de comandos de Claude Code:** `[--resume <prev> --fork-session] [--add-dir <d>]… [--mcp-config <archivo> --allowedTools mcp__orchestator__*] --session-id <id> [<prompt>]`.
- **Archivo de configuración:** `<datos de la app>/mcp/<session_id>.json` (constante `MCP_DIR = "mcp"` en `state.rs`).
- **Fechas:** epoch ms en SQLite (`time::to_ms` / `from_ms`). En las salidas del MCP, RFC 3339 (lo que serializa `chrono` con serde).
- **Nombres en JSON:**
  - Las entidades del dominio (`Task`, `TaskComment`, `Doc`, `DocSummary`) usan camelCase, que es lo que ve la UI.
  - Las entradas y salidas del MCP (`domain/tracker.rs`) usan snake_case.
- **Textos:** toda la UI en español.
- **Verificación al final de cada task:**
  - Siempre: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --all -- --check`.
  - En las tasks de frontend, además: `pnpm -C app test` y `pnpm -C app build`.
- **Rama:** créala desde `master` antes de la task 1 (`git switch -c plan8c1-mcp`). No hagas push.
- **Commits:** terminan con la línea `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **No toques** `docs/superpowers/specs/2026-11-09-orchestator-plan5-git-activity-design.md`: tiene cambios del usuario sin commit. Nunca uses `git add -A` ni `git add .`; añade los archivos por nombre.

## Mapa de archivos

| Archivo | Cambio |
|---|---|
| `crates/core/src/domain/ids.rs` | `CommentId`, `DocId` |
| `crates/core/src/domain/tasks.rs` | `TaskOrigin`, `Task.origin`, `Task.created_by_session`, `TaskView.comment_count` |
| `crates/core/src/domain/comments.rs` (nuevo) | `Author`, `TaskComment` |
| `crates/core/src/domain/docs.rs` (nuevo) | `Doc`, `DocSummary`, `NewDoc`, validación |
| `crates/core/src/domain/tracker.rs` (nuevo) | entradas y salidas del MCP |
| `crates/core/src/ports/{comments,docs,tool_server}.rs` (nuevos) | `CommentRepo`, `DocRepo`, `ToolServer`, `AgentCaller`, `ToolGrant` |
| `crates/core/src/ports/agent.rs` | `LaunchCtx.tools`, `supports_tools`, `cleanup` |
| `crates/core/src/events.rs` | `DocsChanged` |
| `crates/core/src/services/task_service.rs` | comentarios, `create_task_from`, `get_task`, `comment_count` |
| `crates/core/src/services/doc_service.rs` (nuevo) | `DocService` |
| `crates/core/src/services/tracker_service.rs` (nuevo) | `TrackerService` |
| `crates/core/src/services/session_service.rs` | grant / revoke / cleanup |
| `crates/core/src/testing.rs` | comentarios en `InMemoryTaskStore`, `InMemoryDocRepo`, `FakeToolServer`, `StaticAgent::with_tools`, `tracker_fx` |
| `crates/adapter-sqlite/migrations/011_tracker.sql` (nuevo) | esquema |
| `crates/adapter-sqlite/src/{db,tasks,lib}.rs`, `comments.rs` y `docs.rs` (nuevos) | persistencia |
| `crates/adapter-mcp/` (nuevo) | `protocol.rs`, `tools.rs`, `server.rs` |
| `crates/agent-claude-code/src/agent.rs` | archivo de configuración y argumentos |
| `crates/agent-generic/src/lib.rs` | `tools: None` en el test |
| `app/src-tauri/src/{state,commands,lib,usage_events}.rs`, `app/src-tauri/Cargo.toml` | cableado |
| `app/src/{types,api,docs}.ts`, `docs.test.ts` (nuevo), `App.tsx`, `tasks.test.ts` | tipos, llamadas y lógica pura |
| `app/src/components/tasks/{TaskRow,TaskEditor}.tsx`, `TaskComments.tsx` (nuevo) | comentarios y origen |
| `app/src/components/docs/DocsPanel.tsx` (nuevo), `ProjectView.tsx`, `styles.css` | subpestaña Documentos |
| `docs/next-steps.md` | estado y pruebas manuales |

---

### Task 1: Origen de las tareas y migración 011

**Files:**
- Modify: `crates/core/src/domain/tasks.rs`
- Create: `crates/adapter-sqlite/migrations/011_tracker.sql`
- Modify: `crates/adapter-sqlite/src/db.rs`, `crates/adapter-sqlite/src/tasks.rs`
- Modify: `crates/adapter-sqlite/tests/repos.rs`, `crates/adapter-sqlite/tests/tasks.rs`

**Interfaces:**
- Produces:
  - `TaskOrigin { Manual (default), Agent }` con `as_str()` y `FromStr`.
  - `Task.origin: TaskOrigin` y `Task.created_by_session: Option<SessionId>`.
  - `pub(crate) fn parse` en `adapter-sqlite/src/tasks.rs` (la reutilizan las tasks 2 y 3).
  - Las tablas `task_comments` y `docs` (las usan las tasks 2 y 3).

- [ ] **Step 0: Rama**

```bash
git switch master
git switch -c plan8c1-mcp
```

- [ ] **Step 1: Test de dominio que falla**

En `crates/core/src/domain/tasks.rs`, dentro de `mod tests`, añade:

```rust
    #[test]
    fn origin_strings_roundtrip_and_default_is_manual() {
        for o in [TaskOrigin::Manual, TaskOrigin::Agent] {
            assert_eq!(o.as_str().parse::<TaskOrigin>().unwrap(), o);
            assert_eq!(
                serde_json::to_value(o).unwrap(),
                serde_json::Value::String(o.as_str().into())
            );
        }
        assert!("meeting".parse::<TaskOrigin>().is_err());
        let t = task(TaskStatus::Backlog);
        assert_eq!((t.origin, t.created_by_session), (TaskOrigin::Manual, None));
        // Un JSON de antes del 8c-1 (sin los campos nuevos) se sigue leyendo.
        let mut json = serde_json::to_value(&t).unwrap();
        let obj = json.as_object_mut().unwrap();
        obj.remove("origin");
        obj.remove("createdBySession");
        let back: Task = serde_json::from_value(json).unwrap();
        assert_eq!(back.origin, TaskOrigin::Manual);
    }
```

Run: `cargo test -p orchestator-core origin_strings`
Expected: FAIL (no existe `TaskOrigin`).

- [ ] **Step 2: `TaskOrigin` y campos nuevos**

En `crates/core/src/domain/tasks.rs`:
- Cambia el import a `use crate::domain::{MilestoneId, ProjectId, RepoId, SessionId, TaskId};`.
- Tras `impl FromStr for Assignee`, añade:

```rust
/// De dónde salió una tarea. El plan 10 añadirá `Meeting`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskOrigin {
    #[default]
    Manual,
    Agent,
}

impl TaskOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskOrigin::Manual => "manual",
            TaskOrigin::Agent => "agent",
        }
    }
}

impl FromStr for TaskOrigin {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "manual" => Ok(TaskOrigin::Manual),
            "agent" => Ok(TaskOrigin::Agent),
            _ => Err(CoreError::Validation(format!("origen de tarea inválido: {s}"))),
        }
    }
}
```

- Al final de `pub struct Task`, tras `repo_id`:

```rust
    /// `Agent` si la creó un agente por MCP.
    #[serde(default)]
    pub origin: TaskOrigin,
    /// Sesión del agente que la creó.
    #[serde(default)]
    pub created_by_session: Option<SessionId>,
```

- En `Task::create`, tras `repo_id: input.repo_id,`:

```rust
            origin: TaskOrigin::Manual,
            created_by_session: None,
```

Run: `cargo test -p orchestator-core origin_strings`
Expected: PASS. El workspace todavía no compila (`row_to_task` en SQLite); lo arregla el step 4.

- [ ] **Step 3: Migración 011**

Crea `crates/adapter-sqlite/migrations/011_tracker.sql`:

```sql
ALTER TABLE tasks ADD COLUMN origin TEXT NOT NULL DEFAULT 'manual';
ALTER TABLE tasks ADD COLUMN created_by_session TEXT REFERENCES sessions(id);

CREATE TABLE task_comments (
    id          TEXT PRIMARY KEY,
    task_id     TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    author      TEXT NOT NULL,
    session_id  TEXT REFERENCES sessions(id),
    body        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX idx_task_comments_task ON task_comments(task_id, created_at);

CREATE TABLE docs (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id),
    repo_id     TEXT REFERENCES repos(id),
    title       TEXT NOT NULL,
    body        TEXT NOT NULL,
    session_id  TEXT REFERENCES sessions(id),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX idx_docs_project ON docs(project_id, updated_at);
```

En `crates/adapter-sqlite/src/db.rs`, añade al final de `MIGRATIONS`:

```rust
    Migration::Sql(include_str!("../migrations/011_tracker.sql")),
```

- [ ] **Step 4: Columnas en `SqliteTaskRepo`**

En `crates/adapter-sqlite/src/tasks.rs`:
- `fn parse` pasa a `pub(crate) fn parse`.
- `T_COLS` pasa a:

```rust
const T_COLS: &str = "id, project_id, milestone_id, title, body, status, assignee, position, created_at, done_at, repo_id, origin, created_by_session";
```

- En `row_to_task`, tras `let repo: Option<String> = r.get(10)?;` añade `let session: Option<String> = r.get(12)?;`, y tras `repo_id: …` añade:

```rust
        origin: parse(11, r.get(11)?)?,
        created_by_session: session.map(|s| parse(12, s)).transpose()?,
```

- En `insert`, el `VALUES` pasa a `(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)` y, tras `t.repo_id.map(|id| id.to_string())`, se añaden los parámetros:

```rust
                    t.origin.as_str(),
                    t.created_by_session.map(|s| s.to_string())
```

- En `update`, el SQL pasa a:

```rust
                "UPDATE tasks SET milestone_id = ?2, title = ?3, body = ?4, status = ?5, \
                 assignee = ?6, position = ?7, done_at = ?8, repo_id = ?9, origin = ?10, \
                 created_by_session = ?11 WHERE id = ?1",
```

  y tras `t.repo_id.map(|id| id.to_string())` se añaden los mismos dos parámetros.

- [ ] **Step 5: Tests de SQLite que fallan y luego pasan**

En `crates/adapter-sqlite/tests/repos.rs`, renombra el test de versión:

```rust
#[test]
fn migration_011_is_the_latest() {
    assert_eq!(latest_version(), 11);
}
```

En `crates/adapter-sqlite/tests/tasks.rs`:
- Amplía los imports con `Session` y `TaskOrigin` (de `domain`), `SessionRepo` (de `ports`) y `SqliteSessionRepo` y `migrate_to` (de `orchestator_sqlite`).
- Añade:

```rust
#[test]
fn origin_and_creating_session_roundtrip() {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let p = Project::create(
        NewProject {
            name: "P".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        Utc::now(),
    )
    .unwrap();
    SqliteProjectRepo::new(db.clone()).insert(&p).unwrap();
    let session = Session::start(p.id, "claude-code".into(), now());
    SqliteSessionRepo::new(db.clone()).insert(&session).unwrap();
    let tasks = SqliteTaskRepo::new(db);
    let new = |title: &str, position| {
        Task::create(
            NewTask {
                project_id: p.id,
                milestone_id: None,
                title: title.into(),
                body: String::new(),
                repo_id: None,
            },
            position,
            now(),
        )
        .unwrap()
    };
    let mut by_agent = new("de agente", 0);
    by_agent.origin = TaskOrigin::Agent;
    by_agent.created_by_session = Some(session.id);
    tasks.insert(&by_agent).unwrap();
    let manual = new("manual", 1);
    tasks.insert(&manual).unwrap();
    assert_eq!(tasks.get(&by_agent.id).unwrap().unwrap(), by_agent);
    assert_eq!(tasks.get(&manual.id).unwrap().unwrap().origin, TaskOrigin::Manual);
    by_agent.title = "editada".into();
    tasks.update(&by_agent).unwrap();
    assert_eq!(tasks.get(&by_agent.id).unwrap().unwrap(), by_agent);
}

#[test]
fn migration_011_keeps_old_tasks_as_manual_and_adds_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        migrate_to(&mut conn, 10).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, default_agent, tags, created_at, archived) \
             VALUES ('11111111-1111-4111-8111-111111111111', 'BE', 'shell', '[]', 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tasks (id, project_id, title, position, created_at) \
             VALUES ('33333333-3333-4333-8333-333333333333', '11111111-1111-4111-8111-111111111111', 'vieja', 0, 0)",
            [],
        )
        .unwrap();
    }
    let db = Db::open(&path).unwrap();
    let t = SqliteTaskRepo::new(db)
        .get(&"33333333-3333-4333-8333-333333333333".parse().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!((t.origin, t.created_by_session), (TaskOrigin::Manual, None));
    let conn = rusqlite::Connection::open(&path).unwrap();
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('task_comments', 'docs')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 2);
}
```

Run: `cargo test -p orchestator-sqlite`
Expected: PASS.

- [ ] **Step 6: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/domain/tasks.rs crates/adapter-sqlite/migrations/011_tracker.sql crates/adapter-sqlite/src/db.rs crates/adapter-sqlite/src/tasks.rs crates/adapter-sqlite/tests/repos.rs crates/adapter-sqlite/tests/tasks.rs
git commit -m "feat: origen de las tareas y migración 011 (comentarios y documentos)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Comentarios de tareas

**Files:**
- Modify: `crates/core/src/domain/ids.rs`, `crates/core/src/domain/mod.rs`, `crates/core/src/domain/tasks.rs`
- Create: `crates/core/src/domain/comments.rs`, `crates/core/src/ports/comments.rs`
- Modify: `crates/core/src/ports/mod.rs`, `crates/core/src/services/task_service.rs`, `crates/core/src/testing.rs`
- Create: `crates/adapter-sqlite/src/comments.rs`, `crates/adapter-sqlite/tests/comments.rs`
- Modify: `crates/adapter-sqlite/src/lib.rs`, `app/src-tauri/src/state.rs`

**Interfaces:**
- Consumes: la tabla `task_comments` (task 1) y `pub(crate) fn parse` (task 1).
- Produces:
  - `CommentId`.
  - `Author { Human, Agent }` con `as_str()`, `FromStr` y serde snake_case.
  - `TaskComment { id, task_id, author, session_id: Option<SessionId>, body, created_at }` (camelCase) y `TaskComment::create(task_id, author, session_id, body: &str, now) -> CoreResult<TaskComment>`.
  - `trait CommentRepo { add, list_for_task, counts_for_project }`.
  - `TaskView.comment_count: usize`.
  - En `TaskService`:
    - `create_task_from(input: NewTask, origin: TaskOrigin, session: Option<SessionId>) -> CoreResult<Task>`.
    - `get_task(&TaskId) -> CoreResult<Task>`.
    - `add_comment(&TaskId, Author, Option<SessionId>, &str) -> CoreResult<TaskComment>`.
    - `comments(&TaskId) -> CoreResult<Vec<TaskComment>>`.
  - `TaskDeps.comments: Arc<dyn CommentRepo>`.
  - `SqliteCommentRepo::new(Arc<Db>)`.

- [ ] **Step 1: Tests del dominio que fallan**

Crea `crates/core/src/domain/comments.rs` solo con el módulo de tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    #[test]
    fn body_is_trimmed_required_and_bounded() {
        let t = TaskId::new();
        let c = TaskComment::create(t, Author::Human, None, "  hola  ", now()).unwrap();
        assert_eq!((c.task_id, c.body.as_str(), c.created_at), (t, "hola", now()));
        assert_eq!(
            TaskComment::create(t, Author::Human, None, " \n ", now()),
            Err(CoreError::Validation("el comentario no puede estar vacío".into()))
        );
        let max = "a".repeat(MAX_COMMENT_CHARS);
        assert!(TaskComment::create(t, Author::Agent, None, &max, now()).is_ok());
        assert_eq!(
            TaskComment::create(t, Author::Agent, None, &format!("{max}a"), now()),
            Err(CoreError::Validation(
                "el comentario es demasiado largo (máx. 20000 caracteres)".into()
            ))
        );
    }

    #[test]
    fn author_strings_roundtrip() {
        for a in [Author::Human, Author::Agent] {
            assert_eq!(a.as_str().parse::<Author>().unwrap(), a);
            assert_eq!(
                serde_json::to_value(a).unwrap(),
                serde_json::Value::String(a.as_str().into())
            );
        }
        assert!("bot".parse::<Author>().is_err());
    }
}
```

En `crates/core/src/domain/mod.rs` añade `mod comments;` y `pub use comments::*;`.

Run: `cargo test -p orchestator-core comments`
Expected: FAIL (no existen `TaskComment` ni `Author`).

- [ ] **Step 2: Implementación del dominio**

En `crates/core/src/domain/ids.rs`, añade `id_type!(CommentId);`.

Encima del módulo de tests de `comments.rs`:

```rust
//! Comentarios de tareas: un historial que escriben personas y agentes.
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{CommentId, SessionId, TaskId};
use crate::{CoreError, CoreResult};

/// Máximo de caracteres de un comentario.
pub const MAX_COMMENT_CHARS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    Human,
    Agent,
}

impl Author {
    pub fn as_str(self) -> &'static str {
        match self {
            Author::Human => "human",
            Author::Agent => "agent",
        }
    }
}

impl FromStr for Author {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "human" => Ok(Author::Human),
            "agent" => Ok(Author::Agent),
            _ => Err(CoreError::Validation(format!("autor inválido: {s}"))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskComment {
    pub id: CommentId,
    pub task_id: TaskId,
    pub author: Author,
    /// Sesión del agente que lo escribió.
    pub session_id: Option<SessionId>,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

impl TaskComment {
    pub fn create(
        task_id: TaskId,
        author: Author,
        session_id: Option<SessionId>,
        body: &str,
        now: DateTime<Utc>,
    ) -> CoreResult<Self> {
        let body = body.trim();
        if body.is_empty() {
            return Err(CoreError::Validation(
                "el comentario no puede estar vacío".into(),
            ));
        }
        if body.chars().count() > MAX_COMMENT_CHARS {
            return Err(CoreError::Validation(format!(
                "el comentario es demasiado largo (máx. {MAX_COMMENT_CHARS} caracteres)"
            )));
        }
        Ok(Self {
            id: CommentId::new(),
            task_id,
            author,
            session_id,
            body: body.to_string(),
            created_at: now,
        })
    }
}
```

Run: `cargo test -p orchestator-core comments`
Expected: PASS.

- [ ] **Step 3: Puerto y contador en `TaskView`**

Crea `crates/core/src/ports/comments.rs`:

```rust
use std::collections::HashMap;

use crate::CoreResult;
use crate::domain::{ProjectId, TaskComment, TaskId};

pub trait CommentRepo: Send + Sync {
    fn add(&self, c: &TaskComment) -> CoreResult<()>;
    /// Por `created_at` y, a igualdad, por orden de alta.
    fn list_for_task(&self, task_id: &TaskId) -> CoreResult<Vec<TaskComment>>;
    /// Comentarios por tarea; solo aparecen las que tienen alguno.
    fn counts_for_project(&self, project_id: &ProjectId) -> CoreResult<HashMap<TaskId, usize>>;
}
```

En `crates/core/src/ports/mod.rs` añade `mod comments;` y `pub use comments::*;`.

En `crates/core/src/domain/tasks.rs`, al final de `pub struct TaskView`:

```rust
    /// Cuántos comentarios tiene.
    pub comment_count: usize,
```

- [ ] **Step 4: Comentarios en el almacén en memoria**

En `crates/core/src/testing.rs`, en la sección de tareas:
- Amplía el import de dominio con `TaskComment` y el de puertos con `CommentRepo`.
- Añade `comments: Mutex<Vec<TaskComment>>,` a `InMemoryTaskStore`.
- En `TaskRepo::delete`, tras borrar las dependencias, imita la cascada:

```rust
        self.comments.lock().unwrap().retain(|c| c.task_id != *id);
```

- Tras `impl TaskRepo for InMemoryTaskStore`:

```rust
impl CommentRepo for InMemoryTaskStore {
    fn add(&self, c: &TaskComment) -> CoreResult<()> {
        self.comments.lock().unwrap().push(c.clone());
        Ok(())
    }
    fn list_for_task(&self, task_id: &TaskId) -> CoreResult<Vec<TaskComment>> {
        let mut out: Vec<TaskComment> = self
            .comments
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.task_id == *task_id)
            .cloned()
            .collect();
        out.sort_by_key(|c| c.created_at);
        Ok(out)
    }
    fn counts_for_project(&self, project_id: &ProjectId) -> CoreResult<HashMap<TaskId, usize>> {
        let ids: HashSet<TaskId> = self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.project_id == *project_id)
            .map(|t| t.id)
            .collect();
        let mut out = HashMap::new();
        for c in self.comments.lock().unwrap().iter() {
            if ids.contains(&c.task_id) {
                *out.entry(c.task_id).or_insert(0) += 1;
            }
        }
        Ok(out)
    }
}
```

- [ ] **Step 5: Tests del servicio que fallan**

En `crates/core/src/services/task_service.rs`, en el `fx()` de los tests, `TaskDeps` pasa a:

```rust
            svc: TaskService::new(TaskDeps {
                projects,
                milestones: store.clone(),
                comments: store.clone(),
                tasks: store,
                repos: repos.clone(),
                clock: Arc::new(FakeClock::new(now)),
                events,
            }),
```

Y añade estos tests:

```rust
    #[test]
    fn comments_are_validated_ordered_counted_and_publish_tasks_changed() {
        let f = fx();
        let a = f.task("a", None);
        let before = f.changed();
        f.svc
            .add_comment(&a.id, Author::Human, None, "  primero  ")
            .unwrap();
        let sid = SessionId::new();
        f.svc
            .add_comment(&a.id, Author::Agent, Some(sid), "segundo")
            .unwrap();
        assert_eq!(f.changed(), before + 2);
        let list = f.svc.comments(&a.id).unwrap();
        let bodies: Vec<&str> = list.iter().map(|c| c.body.as_str()).collect();
        assert_eq!(bodies, vec!["primero", "segundo"]);
        assert_eq!((list[1].author, list[1].session_id), (Author::Agent, Some(sid)));
        assert_eq!(
            f.svc.add_comment(&a.id, Author::Human, None, "  "),
            Err(CoreError::Validation("el comentario no puede estar vacío".into()))
        );
        assert!(matches!(
            f.svc.add_comment(&TaskId::new(), Author::Human, None, "x"),
            Err(CoreError::NotFound(_))
        ));
        assert!(matches!(
            f.svc.comments(&TaskId::new()),
            Err(CoreError::NotFound(_))
        ));
        let board = f.svc.project_tasks(&f.pid, Fx::today()).unwrap();
        assert_eq!(board.tasks[0].comment_count, 2);
    }

    #[test]
    fn create_task_from_records_origin_and_session() {
        let f = fx();
        let sid = SessionId::new();
        let t = f
            .svc
            .create_task_from(
                NewTask {
                    project_id: f.pid,
                    milestone_id: None,
                    title: "de agente".into(),
                    body: String::new(),
                    repo_id: None,
                },
                TaskOrigin::Agent,
                Some(sid),
            )
            .unwrap();
        let stored = f.svc.get_task(&t.id).unwrap();
        assert_eq!(
            (stored.origin, stored.created_by_session),
            (TaskOrigin::Agent, Some(sid))
        );
        assert_eq!(f.task("manual", None).origin, TaskOrigin::Manual);
        assert!(matches!(
            f.svc.get_task(&TaskId::new()),
            Err(CoreError::NotFound(_))
        ));
    }
```

Run: `cargo test -p orchestator-core task_service`
Expected: FAIL (faltan `comments` en `TaskDeps` y los métodos nuevos).

- [ ] **Step 6: Implementación en `TaskService`**

En `crates/core/src/services/task_service.rs`:
- Imports de dominio: añade `Author`, `SessionId`, `TaskComment` y `TaskOrigin`. Imports de puertos: añade `CommentRepo`.
- En `TaskDeps`, tras `tasks`: `pub comments: Arc<dyn CommentRepo>,`.
- Sustituye `create_task` por:

```rust
    pub fn create_task(&self, input: NewTask) -> CoreResult<Task> {
        self.create_task_from(input, TaskOrigin::Manual, None)
    }

    /// Como `create_task`, pero apunta de dónde sale (lo usa el tracker de agentes).
    pub fn create_task_from(
        &self,
        input: NewTask,
        origin: TaskOrigin,
        session: Option<SessionId>,
    ) -> CoreResult<Task> {
        self.ensure_project(&input.project_id)?;
        self.check_milestone(&input.project_id, input.milestone_id)?;
        check_assignable_repo(self.deps.repos.as_ref(), &input.project_id, input.repo_id)?;
        let pos = self.next_position(&input.project_id, input.milestone_id)?;
        let mut t = Task::create(input, pos, self.deps.clock.now())?;
        t.origin = origin;
        t.created_by_session = session;
        self.deps.tasks.insert(&t)?;
        self.changed(t.project_id);
        Ok(t)
    }

    pub fn get_task(&self, id: &TaskId) -> CoreResult<Task> {
        self.task(id)
    }

    pub fn add_comment(
        &self,
        task_id: &TaskId,
        author: Author,
        session_id: Option<SessionId>,
        body: &str,
    ) -> CoreResult<TaskComment> {
        let t = self.task(task_id)?;
        let c = TaskComment::create(t.id, author, session_id, body, self.deps.clock.now())?;
        self.deps.comments.add(&c)?;
        self.changed(t.project_id);
        Ok(c)
    }

    pub fn comments(&self, task_id: &TaskId) -> CoreResult<Vec<TaskComment>> {
        self.task(task_id)?;
        self.deps.comments.list_for_task(task_id)
    }
```

- En `project_tasks`, tras `let deps = …;` añade `let counts = self.deps.comments.counts_for_project(project_id)?;`, y en el `TaskView { … }`:

```rust
                comment_count: counts.get(&t.id).copied().unwrap_or(0),
```

Run: `cargo test -p orchestator-core`
Expected: PASS.

- [ ] **Step 7: `SqliteCommentRepo` con su test**

Crea `crates/adapter-sqlite/tests/comments.rs`:

```rust
use chrono::{SubsecRound, Utc};
use orchestator_core::domain::{
    Author, NewProject, NewTask, Project, Session, Task, TaskComment,
};
use orchestator_core::ports::{CommentRepo, ProjectRepo, SessionRepo, TaskRepo};
use orchestator_sqlite::{
    Db, SqliteCommentRepo, SqliteProjectRepo, SqliteSessionRepo, SqliteTaskRepo,
};

#[test]
fn comments_roundtrip_order_count_and_cascade() {
    let db = Db::open_in_memory().unwrap();
    let now = Utc::now().trunc_subsecs(3);
    let p = Project::create(
        NewProject {
            name: "P".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        now,
    )
    .unwrap();
    SqliteProjectRepo::new(db.clone()).insert(&p).unwrap();
    let session = Session::start(p.id, "claude-code".into(), now);
    SqliteSessionRepo::new(db.clone()).insert(&session).unwrap();
    let tasks = SqliteTaskRepo::new(db.clone());
    let new = |title: &str, position| {
        Task::create(
            NewTask {
                project_id: p.id,
                milestone_id: None,
                title: title.into(),
                body: String::new(),
                repo_id: None,
            },
            position,
            now,
        )
        .unwrap()
    };
    let (a, b) = (new("a", 0), new("b", 1));
    tasks.insert(&a).unwrap();
    tasks.insert(&b).unwrap();
    let comments = SqliteCommentRepo::new(db);
    let c1 = TaskComment::create(a.id, Author::Human, None, "uno", now).unwrap();
    let c2 = TaskComment::create(a.id, Author::Agent, Some(session.id), "dos", now).unwrap();
    let c3 = TaskComment::create(b.id, Author::Human, None, "tres", now).unwrap();
    for c in [&c1, &c2, &c3] {
        comments.add(c).unwrap();
    }
    assert_eq!(comments.list_for_task(&a.id).unwrap(), vec![c1, c2]);
    let counts = comments.counts_for_project(&p.id).unwrap();
    assert_eq!((counts[&a.id], counts[&b.id]), (2, 1));
    tasks.delete(&a.id).unwrap();
    assert!(comments.list_for_task(&a.id).unwrap().is_empty());
    assert_eq!(comments.counts_for_project(&p.id).unwrap().len(), 1);
}
```

Run: `cargo test -p orchestator-sqlite --test comments`
Expected: FAIL (no existe `SqliteCommentRepo`).

Crea `crates/adapter-sqlite/src/comments.rs`:

```rust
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
```

En `crates/adapter-sqlite/src/lib.rs` añade `mod comments;` y `pub use comments::SqliteCommentRepo;`.

- [ ] **Step 8: La app sigue compilando**

En `app/src-tauri/src/state.rs`:
- Importa `SqliteCommentRepo`.
- Antes de `let session_repo = Arc::new(SqliteSessionRepo::new(db));` añade `let comment_repo = Arc::new(SqliteCommentRepo::new(db.clone()));`.
- En `TaskDeps { … }` añade `comments: comment_repo,`.

- [ ] **Step 9: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/domain/ids.rs crates/core/src/domain/mod.rs crates/core/src/domain/tasks.rs crates/core/src/domain/comments.rs crates/core/src/ports/comments.rs crates/core/src/ports/mod.rs crates/core/src/services/task_service.rs crates/core/src/testing.rs crates/adapter-sqlite/src/comments.rs crates/adapter-sqlite/src/lib.rs crates/adapter-sqlite/tests/comments.rs app/src-tauri/src/state.rs
git commit -m "feat: comentarios de tareas (dominio, servicio y SQLite)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 3: Documentos del proyecto

**Files:**
- Modify: `crates/core/src/domain/ids.rs`, `crates/core/src/domain/mod.rs`, `crates/core/src/ports/mod.rs`, `crates/core/src/services/mod.rs`, `crates/core/src/events.rs`, `crates/core/src/testing.rs`
- Create: `crates/core/src/domain/docs.rs`, `crates/core/src/ports/docs.rs`, `crates/core/src/services/doc_service.rs`
- Create: `crates/adapter-sqlite/src/docs.rs`, `crates/adapter-sqlite/tests/docs.rs`
- Modify: `crates/adapter-sqlite/src/lib.rs`

**Interfaces:**
- Consumes: la tabla `docs` (task 1), `check_assignable_repo` (`repo_service.rs`) y `parse` (task 1).
- Produces:
  - `DocId`.
  - `Doc { id, project_id, repo_id, title, body, session_id, created_at, updated_at }` (camelCase), con `Doc::create(NewDoc, now)` y `Doc::summary()`.
  - `DocSummary { id, repo_id, title, session_id, updated_at }` (camelCase).
  - `NewDoc { project_id, repo_id, title, body, session_id }`.
  - `clean_doc_title(&str)` y `check_doc_body(&str)`.
  - `trait DocRepo { insert, update, get, list_for_project, delete }`.
  - `DomainEvent::DocsChanged { project_id }`.
  - `DocDeps { projects, docs, repos, clock, events }` y `DocService` con:
    - `create(NewDoc) -> CoreResult<Doc>`.
    - `update(&DocId, Option<String>, Option<String>) -> CoreResult<Doc>`.
    - `get(&DocId) -> CoreResult<Doc>`.
    - `list(&ProjectId) -> CoreResult<Vec<DocSummary>>`.
    - `delete(&DocId) -> CoreResult<()>`.
  - `InMemoryDocRepo` en `testing.rs` y `SqliteDocRepo::new(Arc<Db>)`.

- [ ] **Step 1: Dominio con sus tests**

En `crates/core/src/domain/ids.rs` añade `id_type!(DocId);`. En `domain/mod.rs` añade `mod docs;` y `pub use docs::*;`.

Crea `crates/core/src/domain/docs.rs`:

```rust
//! Documentos del proyecto (specs, notas…), en Markdown, escritos sobre todo por agentes.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{DocId, ProjectId, RepoId, SessionId};
use crate::{CoreError, CoreResult};

pub const MAX_DOC_TITLE_CHARS: usize = 200;
pub const MAX_DOC_BODY_CHARS: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Doc {
    pub id: DocId,
    pub project_id: ProjectId,
    /// None = todo el proyecto.
    pub repo_id: Option<RepoId>,
    pub title: String,
    pub body: String,
    /// Sesión que lo creó; None = una persona.
    pub session_id: Option<SessionId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Lo que muestra la lista de documentos (sin el texto).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocSummary {
    pub id: DocId,
    pub repo_id: Option<RepoId>,
    pub title: String,
    pub session_id: Option<SessionId>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewDoc {
    pub project_id: ProjectId,
    pub repo_id: Option<RepoId>,
    pub title: String,
    pub body: String,
    pub session_id: Option<SessionId>,
}

/// Recorta el título; vacío o de más de 200 caracteres es un error.
pub fn clean_doc_title(raw: &str) -> CoreResult<String> {
    let title = raw.trim();
    if title.is_empty() {
        return Err(CoreError::Validation(
            "el título del documento no puede estar vacío".into(),
        ));
    }
    if title.chars().count() > MAX_DOC_TITLE_CHARS {
        return Err(CoreError::Validation(format!(
            "el título del documento es demasiado largo (máx. {MAX_DOC_TITLE_CHARS} caracteres)"
        )));
    }
    Ok(title.to_string())
}

/// El texto no se recorta (es Markdown); solo se limita su tamaño.
pub fn check_doc_body(body: &str) -> CoreResult<()> {
    if body.chars().count() > MAX_DOC_BODY_CHARS {
        return Err(CoreError::Validation(format!(
            "el documento es demasiado largo (máx. {MAX_DOC_BODY_CHARS} caracteres)"
        )));
    }
    Ok(())
}

impl Doc {
    pub fn create(input: NewDoc, now: DateTime<Utc>) -> CoreResult<Self> {
        let title = clean_doc_title(&input.title)?;
        check_doc_body(&input.body)?;
        Ok(Self {
            id: DocId::new(),
            project_id: input.project_id,
            repo_id: input.repo_id,
            title,
            body: input.body,
            session_id: input.session_id,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn summary(&self) -> DocSummary {
        DocSummary {
            id: self.id,
            repo_id: self.repo_id,
            title: self.title.clone(),
            session_id: self.session_id,
            updated_at: self.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_body_rules() {
        assert_eq!(clean_doc_title("  Spec  ").unwrap(), "Spec");
        assert_eq!(
            clean_doc_title(" "),
            Err(CoreError::Validation(
                "el título del documento no puede estar vacío".into()
            ))
        );
        assert!(clean_doc_title(&"t".repeat(200)).is_ok());
        assert_eq!(
            clean_doc_title(&"t".repeat(201)),
            Err(CoreError::Validation(
                "el título del documento es demasiado largo (máx. 200 caracteres)".into()
            ))
        );
        assert!(check_doc_body(&"b".repeat(200_000)).is_ok());
        assert_eq!(
            check_doc_body(&"b".repeat(200_001)),
            Err(CoreError::Validation(
                "el documento es demasiado largo (máx. 200000 caracteres)".into()
            ))
        );
    }

    #[test]
    fn create_keeps_the_body_as_is_and_summary_drops_it() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let d = Doc::create(
            NewDoc {
                project_id: ProjectId::new(),
                repo_id: None,
                title: " Spec ".into(),
                body: "# Spec\n\n".into(),
                session_id: None,
            },
            now,
        )
        .unwrap();
        assert_eq!((d.title.as_str(), d.body.as_str()), ("Spec", "# Spec\n\n"));
        assert_eq!((d.created_at, d.updated_at), (now, now));
        let s = d.summary();
        assert_eq!((s.id, s.title.as_str()), (d.id, "Spec"));
    }
}
```

Run: `cargo test -p orchestator-core domain::docs`
Expected: PASS.

- [ ] **Step 2: Puerto, evento y almacén en memoria**

Crea `crates/core/src/ports/docs.rs`:

```rust
use crate::CoreResult;
use crate::domain::{Doc, DocId, DocSummary, ProjectId};

pub trait DocRepo: Send + Sync {
    fn insert(&self, d: &Doc) -> CoreResult<()>;
    /// Cambia `repo_id`, `title`, `body` y `updated_at`. NotFound si no existe.
    fn update(&self, d: &Doc) -> CoreResult<()>;
    fn get(&self, id: &DocId) -> CoreResult<Option<Doc>>;
    /// El más reciente primero (por `updated_at`; a igualdad, el último dado de alta).
    fn list_for_project(&self, project_id: &ProjectId) -> CoreResult<Vec<DocSummary>>;
    /// NotFound si no existe.
    fn delete(&self, id: &DocId) -> CoreResult<()>;
}
```

En `ports/mod.rs` añade `mod docs;` y `pub use docs::*;`.

En `crates/core/src/events.rs`, añade a `DomainEvent`, tras `StepsChanged`:

```rust
    /// Se creó, cambió o borró un documento del proyecto.
    DocsChanged {
        project_id: ProjectId,
    },
```

Al final de `crates/core/src/testing.rs`:

```rust
// ---------------------------------------------------------------- Documentos

use crate::domain::{Doc, DocId, DocSummary};
use crate::ports::DocRepo;

#[derive(Default)]
pub struct InMemoryDocRepo {
    items: Mutex<Vec<Doc>>,
}

impl DocRepo for InMemoryDocRepo {
    fn insert(&self, d: &Doc) -> CoreResult<()> {
        self.items.lock().unwrap().push(d.clone());
        Ok(())
    }
    fn update(&self, d: &Doc) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|x| x.id == d.id)
            .ok_or_else(|| CoreError::NotFound(format!("documento {}", d.id)))?;
        *slot = d.clone();
        Ok(())
    }
    fn get(&self, id: &DocId) -> CoreResult<Option<Doc>> {
        Ok(self.items.lock().unwrap().iter().find(|d| d.id == *id).cloned())
    }
    fn list_for_project(&self, project_id: &ProjectId) -> CoreResult<Vec<DocSummary>> {
        let mut out: Vec<DocSummary> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|d| d.project_id == *project_id)
            .map(Doc::summary)
            .collect();
        // Como `ORDER BY updated_at DESC, rowid DESC`.
        out.reverse();
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }
    fn delete(&self, id: &DocId) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let before = items.len();
        items.retain(|d| d.id != *id);
        if items.len() == before {
            return Err(CoreError::NotFound(format!("documento {id}")));
        }
        Ok(())
    }
}
```

- [ ] **Step 3: Tests de `DocService` que fallan**

Crea `crates/core/src/services/doc_service.rs` solo con los tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project};
    use crate::events::DomainEvent;
    use crate::testing::{
        EventLog, FakeClock, InMemoryDocRepo, InMemoryProjectRepo, InMemoryRepoRepo, seed_repo,
    };
    use chrono::{DateTime, Utc};

    struct Fx {
        svc: DocService,
        clock: Arc<FakeClock>,
        log: EventLog,
        project: Project,
        repos: Arc<InMemoryRepoRepo>,
    }

    fn fx() -> Fx {
        let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock = Arc::new(FakeClock::new(now));
        let projects = Arc::new(InMemoryProjectRepo::default());
        let project = Project::create(
            NewProject {
                name: "Demo".into(),
                path: std::env::temp_dir(),
                default_agent: "shell".into(),
                tags: vec![],
            },
            now,
        )
        .unwrap();
        projects.insert(&project).unwrap();
        let events = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&events);
        let repos = Arc::new(InMemoryRepoRepo::default());
        Fx {
            svc: DocService::new(DocDeps {
                projects,
                docs: Arc::new(InMemoryDocRepo::default()),
                repos: repos.clone(),
                clock: clock.clone(),
                events,
            }),
            clock,
            log,
            project,
            repos,
        }
    }

    fn new_doc(f: &Fx, title: &str) -> NewDoc {
        NewDoc {
            project_id: f.project.id,
            repo_id: None,
            title: title.into(),
            body: "texto".into(),
            session_id: None,
        }
    }

    fn changed(f: &Fx) -> usize {
        f.log
            .events()
            .iter()
            .filter(|e| matches!(e, DomainEvent::DocsChanged { .. }))
            .count()
    }

    #[test]
    fn create_validates_and_publishes() {
        let f = fx();
        let d = f.svc.create(new_doc(&f, " Spec ")).unwrap();
        assert_eq!(d.title, "Spec");
        assert_eq!(f.svc.get(&d.id).unwrap(), d);
        assert_eq!(changed(&f), 1);
        assert_eq!(
            f.svc.create(new_doc(&f, " ")),
            Err(CoreError::Validation(
                "el título del documento no puede estar vacío".into()
            ))
        );
        let ghost = NewDoc {
            project_id: ProjectId::new(),
            ..new_doc(&f, "x")
        };
        assert!(matches!(f.svc.create(ghost), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn archived_or_foreign_repos_are_rejected() {
        let f = fx();
        let mut r = seed_repo(f.repos.as_ref(), f.project.id, "front", std::env::temp_dir());
        let ok = NewDoc {
            repo_id: Some(r.id),
            ..new_doc(&f, "a")
        };
        assert!(f.svc.create(ok.clone()).is_ok());
        r.archived = true;
        f.repos.update(&r).unwrap();
        assert!(matches!(f.svc.create(ok), Err(CoreError::Validation(_))));
    }

    #[test]
    fn update_changes_only_what_is_given_and_moves_to_the_top() {
        let f = fx();
        let a = f.svc.create(new_doc(&f, "A")).unwrap();
        f.clock.advance(5);
        let b = f.svc.create(new_doc(&f, "B")).unwrap();
        let titles = || -> Vec<String> {
            f.svc
                .list(&f.project.id)
                .unwrap()
                .into_iter()
                .map(|d| d.title)
                .collect()
        };
        assert_eq!(titles(), vec!["B", "A"]);
        f.clock.advance(5);
        let a2 = f.svc.update(&a.id, None, Some("v2".into())).unwrap();
        assert_eq!((a2.title.as_str(), a2.body.as_str()), ("A", "v2"));
        assert!(a2.updated_at > a.updated_at && a2.created_at == a.created_at);
        assert_eq!(titles(), vec!["A", "B"]);
        let b2 = f.svc.update(&b.id, Some(" B2 ".into()), None).unwrap();
        assert_eq!((b2.title.as_str(), b2.body.as_str()), ("B2", "texto"));
        assert!(matches!(
            f.svc.update(&b.id, Some("".into()), None),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn delete_and_missing_docs() {
        let f = fx();
        let d = f.svc.create(new_doc(&f, "A")).unwrap();
        f.svc.delete(&d.id).unwrap();
        assert_eq!(changed(&f), 2);
        assert_eq!(
            f.svc.get(&d.id),
            Err(CoreError::NotFound(format!("documento {}", d.id)))
        );
        assert!(matches!(f.svc.delete(&d.id), Err(CoreError::NotFound(_))));
    }
}
```

En `services/mod.rs` añade `mod doc_service;` y `pub use doc_service::*;`.

Run: `cargo test -p orchestator-core doc_service`
Expected: FAIL (no existen `DocService` ni `DocDeps`).

- [ ] **Step 4: `DocService`**

Encima de los tests de `doc_service.rs`:

```rust
//! Casos de uso de los documentos del proyecto.
use std::sync::Arc;

use crate::domain::{Doc, DocId, DocSummary, NewDoc, ProjectId, check_doc_body, clean_doc_title};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, DocRepo, ProjectRepo, RepoRepo};
use crate::services::check_assignable_repo;
use crate::{CoreError, CoreResult};

pub struct DocDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub docs: Arc<dyn DocRepo>,
    pub repos: Arc<dyn RepoRepo>,
    pub clock: Arc<dyn Clock>,
    pub events: Arc<EventBus>,
}

pub struct DocService {
    deps: DocDeps,
}

impl DocService {
    pub fn new(deps: DocDeps) -> Self {
        Self { deps }
    }

    fn changed(&self, project_id: ProjectId) {
        self.deps
            .events
            .publish(&DomainEvent::DocsChanged { project_id });
    }

    pub fn create(&self, input: NewDoc) -> CoreResult<Doc> {
        self.deps
            .projects
            .get(&input.project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", input.project_id)))?;
        check_assignable_repo(self.deps.repos.as_ref(), &input.project_id, input.repo_id)?;
        let d = Doc::create(input, self.deps.clock.now())?;
        self.deps.docs.insert(&d)?;
        self.changed(d.project_id);
        Ok(d)
    }

    /// Solo cambia lo que se pasa; siempre mueve `updated_at`.
    pub fn update(&self, id: &DocId, title: Option<String>, body: Option<String>) -> CoreResult<Doc> {
        let mut d = self.get(id)?;
        if let Some(t) = title {
            d.title = clean_doc_title(&t)?;
        }
        if let Some(b) = body {
            check_doc_body(&b)?;
            d.body = b;
        }
        d.updated_at = self.deps.clock.now();
        self.deps.docs.update(&d)?;
        self.changed(d.project_id);
        Ok(d)
    }

    pub fn get(&self, id: &DocId) -> CoreResult<Doc> {
        self.deps
            .docs
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("documento {id}")))
    }

    pub fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<DocSummary>> {
        self.deps.docs.list_for_project(project_id)
    }

    pub fn delete(&self, id: &DocId) -> CoreResult<()> {
        let d = self.get(id)?;
        self.deps.docs.delete(id)?;
        self.changed(d.project_id);
        Ok(())
    }
}
```

Run: `cargo test -p orchestator-core doc_service`
Expected: PASS (los tests usan `ProjectRepo::insert` y `RepoRepo::update`, que entran con `use super::*`).

- [ ] **Step 5: `SqliteDocRepo` con su test**

Crea `crates/adapter-sqlite/tests/docs.rs`:

```rust
use chrono::{Duration, SubsecRound, Utc};
use orchestator_core::domain::{Doc, NewDoc, NewProject, Project, Session};
use orchestator_core::ports::{DocRepo, ProjectRepo, SessionRepo};
use orchestator_sqlite::{Db, SqliteDocRepo, SqliteProjectRepo, SqliteSessionRepo};

#[test]
fn docs_crud_and_order() {
    let db = Db::open_in_memory().unwrap();
    let now = Utc::now().trunc_subsecs(3);
    let p = Project::create(
        NewProject {
            name: "P".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        now,
    )
    .unwrap();
    SqliteProjectRepo::new(db.clone()).insert(&p).unwrap();
    let session = Session::start(p.id, "claude-code".into(), now);
    SqliteSessionRepo::new(db.clone()).insert(&session).unwrap();
    let docs = SqliteDocRepo::new(db);
    let new = |title: &str| {
        Doc::create(
            NewDoc {
                project_id: p.id,
                repo_id: None,
                title: title.into(),
                body: "# texto\n".into(),
                session_id: Some(session.id),
            },
            now,
        )
        .unwrap()
    };
    let mut a = new("A");
    let b = new("B");
    docs.insert(&a).unwrap();
    docs.insert(&b).unwrap();
    assert_eq!(docs.get(&a.id).unwrap().unwrap(), a);
    let titles = |docs: &SqliteDocRepo| -> Vec<String> {
        docs.list_for_project(&p.id)
            .unwrap()
            .into_iter()
            .map(|d| d.title)
            .collect()
    };
    // Mismo `updated_at`: primero el último dado de alta.
    assert_eq!(titles(&docs), vec!["B", "A"]);
    a.body = "v2".into();
    a.updated_at = now + Duration::seconds(5);
    docs.update(&a).unwrap();
    assert_eq!(docs.get(&a.id).unwrap().unwrap(), a);
    assert_eq!(titles(&docs), vec!["A", "B"]);
    docs.delete(&a.id).unwrap();
    assert!(docs.get(&a.id).unwrap().is_none());
    assert!(docs.delete(&a.id).is_err());
    assert!(docs.update(&a).is_err());
}
```

Run: `cargo test -p orchestator-sqlite --test docs`
Expected: FAIL (no existe `SqliteDocRepo`).

Crea `crates/adapter-sqlite/src/docs.rs`:

```rust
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
```

En `crates/adapter-sqlite/src/lib.rs` añade `mod docs;` y `pub use docs::SqliteDocRepo;`.

- [ ] **Step 6: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/domain/ids.rs crates/core/src/domain/mod.rs crates/core/src/domain/docs.rs crates/core/src/ports/docs.rs crates/core/src/ports/mod.rs crates/core/src/services/doc_service.rs crates/core/src/services/mod.rs crates/core/src/events.rs crates/core/src/testing.rs crates/adapter-sqlite/src/docs.rs crates/adapter-sqlite/src/lib.rs crates/adapter-sqlite/tests/docs.rs
git commit -m "feat: documentos del proyecto (dominio, DocService y SQLite)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 4: Puerto `ToolServer` y sesiones con herramientas

**Files:**
- Create: `crates/core/src/ports/tool_server.rs`
- Modify: `crates/core/src/ports/mod.rs`, `crates/core/src/ports/agent.rs`
- Modify: `crates/core/src/services/session_service.rs`, `crates/core/src/testing.rs`
- Modify: `crates/agent-generic/src/lib.rs`, `crates/agent-claude-code/src/agent.rs` (solo el `LaunchCtx` de sus tests)
- Modify: `app/src-tauri/src/state.rs`

**Interfaces:**
- Produces:
  - `AgentCaller { session_id, project_id, repo_id: Option<RepoId>, all_repos, step_id: Option<StepId> }` (Debug, Clone, PartialEq, Eq).
  - `ToolGrant { name, url, token }` (Debug, Clone, PartialEq, Eq).
  - `trait ToolServer { grant(&self, AgentCaller) -> CoreResult<ToolGrant>; revoke(&self, &SessionId) }`.
  - `LaunchCtx.tools: Option<ToolGrant>`.
  - En `AgentAdapter`: `supports_tools() -> bool` (false por defecto) y `cleanup(SessionId)` (no hace nada por defecto).
  - `SessionDeps.tool_server: Option<Arc<dyn ToolServer>>`.
  - En `testing.rs`:
    - `FakeToolServer` con `grants()`, `revoked()` y `fail_next()`. Su token es `"tok-<session_id>"`.
    - `StaticAgent::with_tools(Arc<Mutex<Vec<SessionId>>>)`, que añade `--mcp <token>` a los argumentos.

- [ ] **Step 1: Puerto y cambios en `LaunchCtx` y `AgentAdapter`**

Crea `crates/core/src/ports/tool_server.rs`:

```rust
//! Servidor de herramientas (MCP) de Orchestator que reciben los agentes al lanzarse.
use crate::CoreResult;
use crate::domain::{ProjectId, RepoId, SessionId, StepId};

/// Quién llama a las herramientas: la sesión dueña del token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCaller {
    pub session_id: SessionId,
    pub project_id: ProjectId,
    /// Repo donde arrancó la sesión.
    pub repo_id: Option<RepoId>,
    /// La sesión ve todos los repos del proyecto (`--add-dir`).
    pub all_repos: bool,
    pub step_id: Option<StepId>,
}

/// Lo que el agente necesita para conectarse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolGrant {
    /// Nombre del servidor en la configuración del agente (`orchestator`).
    pub name: String,
    pub url: String,
    pub token: String,
}

pub trait ToolServer: Send + Sync {
    /// Da un token nuevo a la sesión de `caller`.
    fn grant(&self, caller: AgentCaller) -> CoreResult<ToolGrant>;
    /// Quita los tokens de la sesión. Idempotente.
    fn revoke(&self, session_id: &SessionId);
}
```

En `ports/mod.rs` añade `mod tool_server;` y `pub use tool_server::*;`.

En `crates/core/src/ports/agent.rs`:
- Cambia `use crate::ports::CommandSpec;` por `use crate::ports::{CommandSpec, ToolGrant};`.
- Añade al final de `LaunchCtx`:

```rust
    /// Servidor de herramientas de Orchestator (solo si el agente lo admite).
    pub tools: Option<ToolGrant>,
```

- Añade en `trait AgentAdapter`, tras `has_telemetry`:

```rust
    /// Si sabe conectarse al servidor de herramientas de Orchestator (`ctx.tools`).
    fn supports_tools(&self) -> bool {
        false
    }
    /// Limpieza al cerrar la sesión (p. ej., borrar su configuración del MCP).
    fn cleanup(&self, _session_id: SessionId) {}
```

- En los tests de `crates/agent-generic/src/lib.rs` (`fn ctx`) y de `crates/agent-claude-code/src/agent.rs` (`fn ctx_for`), añade `tools: None,` al `LaunchCtx`.

- [ ] **Step 2: Fakes de prueba**

En `crates/core/src/testing.rs`:
- `StaticAgent` gana `tools: bool` y `cleanups: Arc<Mutex<Vec<SessionId>>>`. En `new`: `tools: false, cleanups: Arc::default(),`.
- Su comentario de cabecera pasa a: `` `[--add-dir <d>]… [--mcp <token>] --session <id> [--resume <prev>] [--prompt <p>]` ``.
- Añade el método:

```rust
    /// Acepta el servidor de herramientas; anota en `cleanups` cada limpieza.
    pub fn with_tools(mut self, cleanups: Arc<Mutex<Vec<SessionId>>>) -> Self {
        self.tools = true;
        self.cleanups = cleanups;
        self
    }
```

- En `command`, tras el bucle de `extra_dirs`:

```rust
        if let Some(t) = &ctx.tools {
            args.extend(["--mcp".to_string(), t.token.clone()]);
        }
```

- En el `impl AgentAdapter for StaticAgent`:

```rust
    fn supports_tools(&self) -> bool {
        self.tools
    }
    fn cleanup(&self, session_id: SessionId) {
        self.cleanups.lock().unwrap().push(session_id);
    }
```

- Al final del archivo:

```rust
// ---------------------------------------------------------------- Servidor de herramientas

use crate::ports::{AgentCaller, ToolGrant, ToolServer};

/// Anota los permisos que da y los que revoca. Token: `tok-<session_id>`.
#[derive(Default)]
pub struct FakeToolServer {
    grants: Mutex<Vec<AgentCaller>>,
    revoked: Mutex<Vec<SessionId>>,
    fail_next: AtomicBool,
}

impl FakeToolServer {
    pub fn grants(&self) -> Vec<AgentCaller> {
        self.grants.lock().unwrap().clone()
    }
    pub fn revoked(&self) -> Vec<SessionId> {
        self.revoked.lock().unwrap().clone()
    }
    pub fn fail_next(&self) {
        self.fail_next.store(true, Ordering::SeqCst);
    }
}

impl ToolServer for FakeToolServer {
    fn grant(&self, caller: AgentCaller) -> CoreResult<ToolGrant> {
        if self.fail_next.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Agent("grant falló (fake)".into()));
        }
        let token = format!("tok-{}", caller.session_id);
        self.grants.lock().unwrap().push(caller);
        Ok(ToolGrant {
            name: "orchestator".into(),
            url: "http://fake/mcp".into(),
            token,
        })
    }
    fn revoke(&self, session_id: &SessionId) {
        self.revoked.lock().unwrap().push(*session_id);
    }
}
```

- [ ] **Step 3: Tests de `SessionService` que fallan**

En `crates/core/src/services/session_service.rs`, en `mod tests`:
- `struct Fx` gana `tools: Arc<FakeToolServer>,` y `cleanups: Arc<Mutex<Vec<SessionId>>>,`.
- En `fx()`, antes de `let pty = …`:

```rust
        let cleanups: Arc<Mutex<Vec<SessionId>>> = Arc::default();
        agents
            .register(Arc::new(
                StaticAgent::new("mcp", "mcp-agent").with_tools(cleanups.clone()),
            ))
            .unwrap();
        let tools = Arc::new(FakeToolServer::default());
```

- En su `SessionDeps { … }` añade `tool_server: Some(tools.clone()),`, y en el `Fx { … }` devuelto, `tools,` y `cleanups,`.
- En el `SessionDeps` de `flush_does_not_resurrect_a_finished_session` añade `tool_server: None,`.

Añade los tests:

```rust
    fn start_mcp(f: &Fx, opts: LaunchOptions) -> CoreResult<Session> {
        f.svc
            .start_with(&f.project.id, Some("mcp"), opts, SIZE, f.sink.clone())
    }

    #[test]
    fn agents_with_tools_get_a_grant_that_is_released_on_close() {
        let f = fx();
        let s = start_mcp(&f, LaunchOptions::default()).unwrap();
        assert_eq!(
            f.tools.grants(),
            vec![AgentCaller {
                session_id: s.id,
                project_id: f.project.id,
                repo_id: Some(f.back.id),
                all_repos: false,
                step_id: None,
            }]
        );
        let args = f.pty.last().spec.args;
        let at = args.iter().position(|a| a == "--mcp").unwrap();
        assert_eq!(args[at + 1], format!("tok-{}", s.id));
        assert!(f.tools.revoked().is_empty());
        f.svc.close(&s.id).unwrap();
        assert_eq!(f.tools.revoked(), vec![s.id]);
        assert_eq!(*f.cleanups.lock().unwrap(), vec![s.id]);
    }

    #[test]
    fn agents_without_tools_get_nothing() {
        let f = fx();
        let s = start(&f);
        assert!(f.tools.grants().is_empty());
        assert!(!f.pty.last().spec.args.contains(&"--mcp".to_string()));
        f.svc.close(&s.id).unwrap();
        assert!(f.tools.revoked().is_empty());
    }

    #[test]
    fn a_failed_spawn_or_an_exit_releases_the_grant() {
        let f = fx();
        f.pty.fail_next();
        assert!(start_mcp(&f, LaunchOptions::default()).is_err());
        let failed = f.tools.grants()[0].session_id;
        assert_eq!(f.tools.revoked(), vec![failed]);
        let s = start_mcp(&f, LaunchOptions::default()).unwrap();
        f.pty.last().exit(Some(0));
        assert_eq!(f.tools.revoked(), vec![failed, s.id]);
        assert_eq!(f.cleanups.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_failed_grant_launches_without_tools() {
        let f = fx();
        f.tools.fail_next();
        start_mcp(&f, LaunchOptions::default()).unwrap();
        assert!(!f.pty.last().spec.args.contains(&"--mcp".to_string()));
    }

    #[test]
    fn close_all_releases_every_grant() {
        let f = fx();
        let a = start_mcp(&f, LaunchOptions::default()).unwrap();
        let b = start_mcp(&f, LaunchOptions::default()).unwrap();
        f.svc.close_all();
        let mut revoked: Vec<String> = f.tools.revoked().iter().map(|id| id.to_string()).collect();
        let mut want = vec![a.id.to_string(), b.id.to_string()];
        revoked.sort();
        want.sort();
        assert_eq!(revoked, want);
    }

    #[test]
    fn a_step_without_repo_is_granted_with_all_repos() {
        let f = fx();
        let step = StepId::new();
        let s = start_mcp(
            &f,
            LaunchOptions {
                step_id: Some(step),
                ..Default::default()
            },
        )
        .unwrap();
        let g = &f.tools.grants()[0];
        assert_eq!((g.session_id, g.step_id, g.all_repos), (s.id, Some(step), true));
    }
```

Run: `cargo test -p orchestator-core session_service`
Expected: FAIL (no existe `SessionDeps.tool_server`).

- [ ] **Step 4: Implementación en `SessionService`**

En `crates/core/src/services/session_service.rs`:
- El import de puertos gana `AgentAdapter`, `AgentCaller`, `ToolGrant` y `ToolServer`.
- En `SessionDeps`, tras `events`:

```rust
    /// Servidor de herramientas de Orchestator; None = sesiones sin herramientas.
    pub tool_server: Option<Arc<dyn ToolServer>>,
```

- Añade estos métodos privados a `impl SessionService`:

```rust
    /// Pide un token si el agente lo admite. Un fallo no impide lanzar: se sigue sin herramientas.
    fn grant_tools(&self, agent: &dyn AgentAdapter, caller: AgentCaller) -> Option<ToolGrant> {
        if !agent.supports_tools() {
            return None;
        }
        let server = self.deps.tool_server.as_ref()?;
        match server.grant(caller) {
            Ok(grant) => Some(grant),
            Err(e) => {
                eprintln!("herramientas de Orchestator no disponibles: {e}");
                None
            }
        }
    }

    /// Revoca el token de la sesión y deja que el agente limpie lo suyo.
    fn release_tools(&self, agent: &dyn AgentAdapter, id: &SessionId) {
        if !agent.supports_tools() {
            return;
        }
        if let Some(server) = &self.deps.tool_server {
            server.revoke(id);
        }
        agent.cleanup(*id);
    }
```

- En `start_with`, tras `session.all_repos = all_repos;`, sustituye `let spec = agent.command(…)?;` por:

```rust
        let tools = self.grant_tools(
            agent.as_ref(),
            AgentCaller {
                session_id: session.id,
                project_id: project.id,
                repo_id: Some(repo.id),
                all_repos,
                step_id: opts.step_id,
            },
        );
        let spec = match agent.command(
            &project,
            &LaunchCtx {
                session_id: session.id,
                resume_from,
                initial_prompt: if resume_from.is_some() {
                    None
                } else {
                    opts.prompt.filter(|p| !p.trim().is_empty())
                },
                cwd: repo.path.clone(),
                extra_dirs,
                tools,
            },
        ) {
            Ok(spec) => spec,
            Err(e) => {
                self.release_tools(agent.as_ref(), &session.id);
                return Err(e);
            }
        };
```

- Sustituye `self.deps.sessions.insert(&session)?;` por:

```rust
        if let Err(e) = self.deps.sessions.insert(&session) {
            self.release_tools(agent.as_ref(), &session.id);
            return Err(e);
        }
```

- En la rama `Err(err)` del `spawn`, tras `drop(live);`, añade `self.release_tools(agent.as_ref(), &session.id);`. Va antes de `let mut failed = session;`.
- Al principio de `fn end`, tras `let id = entry.session.id;`:

```rust
        // Primero se corta el acceso del agente a las herramientas.
        if let Some(agent) = self.deps.agents.get(&entry.session.agent_id) {
            self.release_tools(agent.as_ref(), &id);
        }
```

En `app/src-tauri/src/state.rs`, añade `tool_server: None,` al `SessionDeps` (la task 10 lo cablea).

Run: `cargo test -p orchestator-core`
Expected: PASS.

- [ ] **Step 5: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/ports/tool_server.rs crates/core/src/ports/mod.rs crates/core/src/ports/agent.rs crates/core/src/services/session_service.rs crates/core/src/testing.rs crates/agent-generic/src/lib.rs crates/agent-claude-code/src/agent.rs app/src-tauri/src/state.rs
git commit -m "feat(core): las sesiones piden y sueltan un token del servidor de herramientas

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 5: `TrackerService`: tipos, contexto y lectura

**Files:**
- Create: `crates/core/src/domain/tracker.rs`, `crates/core/src/services/tracker_service.rs`
- Modify: `crates/core/src/domain/mod.rs`, `crates/core/src/services/mod.rs`, `crates/core/src/testing.rs`

**Interfaces:**
- Consumes: `TaskService` (task 2), `DocService` (task 3), `AgentCaller` (task 4) y `StepRepo::get`.
- Produces (`domain/tracker.rs`, todo en snake_case):
  - Entradas:
    - `TaskFilter { status: Option<Vec<TaskStatus>>, repo: Option<String>, milestone_id: Option<String> }`.
    - `AgentNewTask { title, body, milestone_id, repo, status, assignee, depends_on }`.
    - `AgentTaskPatch { id, title, body, milestone_id: Option<Option<_>>, repo: Option<Option<String>>, assignee: Option<Option<_>> }`.
    - `AgentNewDoc { title, body, repo }` y `AgentDocPatch { id, title, body }`.
  - Salidas:
    - `ProjectRef`, `RepoRef { id, name }`, `RepoInfo { id, name, path, current }`, `StepRef`, `MilestoneRef` y `TrackerContext`.
    - `TaskSummary`, `TaskDetail`, `CommentOut`, `DocListItem` y `DocOut`.
- Produces (`TrackerService`):
  - `TrackerDeps { tasks, docs, projects, repos, steps, clock }` y `TrackerService::new`.
  - `context(&AgentCaller) -> CoreResult<TrackerContext>`.
  - `list_tasks(&AgentCaller, TaskFilter) -> CoreResult<Vec<TaskSummary>>`.
  - `get_task(&AgentCaller, &TaskId) -> CoreResult<TaskDetail>`.
  - `list_docs(&AgentCaller) -> CoreResult<Vec<DocListItem>>`.
  - `get_doc(&AgentCaller, &DocId) -> CoreResult<DocOut>`.
- Produces (`testing.rs`): `TrackerFx { tracker, tasks, docs, projects, repos, steps, log, project, back, front, caller }` y `tracker_fx()`.

- [ ] **Step 1: Tipos del tracker con sus tests**

Crea `crates/core/src/domain/tracker.rs`:

```rust
//! Entradas y salidas del tracker para agentes (las herramientas MCP), en snake_case.
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use crate::domain::{
    Assignee, Author, Doc, DocId, DocSummary, MilestoneId, ProjectId, Repo, RepoId, SessionId,
    StepId, TaskComment, TaskId, TaskOrigin, TaskStatus, TaskView,
};

/// Campo ausente → None; `null` → Some(None); valor → Some(Some(v)).
fn some<'de, T, D>(d: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    T::deserialize(d).map(Some)
}

// ------------------------------------------------------------------ Entradas

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskFilter {
    #[serde(default)]
    pub status: Option<Vec<TaskStatus>>,
    /// Id o nombre del repo; `"none"` = sin repo.
    #[serde(default)]
    pub repo: Option<String>,
    /// Id del hito; `"none"` = sin hito.
    #[serde(default)]
    pub milestone_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentNewTask {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub milestone_id: Option<MilestoneId>,
    /// Id o nombre de un repo activo.
    #[serde(default)]
    pub repo: Option<String>,
    /// `backlog` (por defecto), `needs_info` o `ready`.
    #[serde(default)]
    pub status: Option<TaskStatus>,
    #[serde(default)]
    pub assignee: Option<Assignee>,
    #[serde(default)]
    pub depends_on: Vec<TaskId>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentTaskPatch {
    pub id: TaskId,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default, deserialize_with = "some")]
    pub milestone_id: Option<Option<MilestoneId>>,
    #[serde(default, deserialize_with = "some")]
    pub repo: Option<Option<String>>,
    #[serde(default, deserialize_with = "some")]
    pub assignee: Option<Option<Assignee>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentNewDoc {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentDocPatch {
    pub id: DocId,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
}

// ------------------------------------------------------------------ Salidas

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectRef {
    pub id: ProjectId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepoRef {
    pub id: RepoId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepoInfo {
    pub id: RepoId,
    pub name: String,
    pub path: String,
    /// La sesión arrancó en este repo.
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepRef {
    pub id: StepId,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MilestoneRef {
    pub id: MilestoneId,
    pub title: String,
    pub due: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrackerContext {
    pub project: ProjectRef,
    pub session_repo: Option<RepoRef>,
    pub all_repos: bool,
    pub step: Option<StepRef>,
    /// Repos activos, por posición.
    pub repos: Vec<RepoInfo>,
    pub milestones: Vec<MilestoneRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskSummary {
    pub id: TaskId,
    pub title: String,
    pub status: TaskStatus,
    pub assignee: Option<Assignee>,
    pub repo: Option<RepoRef>,
    pub milestone_id: Option<MilestoneId>,
    pub blocked_by: Vec<TaskId>,
    pub origin: TaskOrigin,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommentOut {
    pub author: Author,
    pub session_id: Option<SessionId>,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskDetail {
    pub id: TaskId,
    pub title: String,
    pub body: String,
    pub status: TaskStatus,
    pub assignee: Option<Assignee>,
    pub repo: Option<RepoRef>,
    pub milestone_id: Option<MilestoneId>,
    pub origin: TaskOrigin,
    pub created_by_session: Option<SessionId>,
    pub created_at: DateTime<Utc>,
    pub done_at: Option<DateTime<Utc>>,
    pub depends_on: Vec<TaskId>,
    pub blocked_by: Vec<TaskId>,
    pub comments: Vec<CommentOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocListItem {
    pub id: DocId,
    pub title: String,
    pub repo: Option<RepoRef>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocOut {
    pub id: DocId,
    pub title: String,
    pub body: String,
    pub repo: Option<RepoRef>,
    pub created_by_session: Option<SessionId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// El repo con su nombre (también si está archivado); "—" si ya no existe.
pub fn repo_ref(repos: &[Repo], id: Option<RepoId>) -> Option<RepoRef> {
    id.map(|id| RepoRef {
        id,
        name: repos
            .iter()
            .find(|r| r.id == id)
            .map_or_else(|| "—".to_string(), |r| r.name.clone()),
    })
}

impl TaskSummary {
    pub fn from_view(v: &TaskView, repos: &[Repo]) -> Self {
        Self {
            id: v.task.id,
            title: v.task.title.clone(),
            status: v.task.status,
            assignee: v.task.assignee,
            repo: repo_ref(repos, v.task.repo_id),
            milestone_id: v.task.milestone_id,
            blocked_by: v.blocked_by.clone(),
            origin: v.task.origin,
        }
    }
}

impl From<TaskComment> for CommentOut {
    fn from(c: TaskComment) -> Self {
        Self {
            author: c.author,
            session_id: c.session_id,
            body: c.body,
            created_at: c.created_at,
        }
    }
}

impl TaskDetail {
    pub fn build(v: TaskView, repos: &[Repo], comments: Vec<TaskComment>) -> Self {
        let t = v.task;
        Self {
            id: t.id,
            title: t.title,
            body: t.body,
            status: t.status,
            assignee: t.assignee,
            repo: repo_ref(repos, t.repo_id),
            milestone_id: t.milestone_id,
            origin: t.origin,
            created_by_session: t.created_by_session,
            created_at: t.created_at,
            done_at: t.done_at,
            depends_on: v.depends_on,
            blocked_by: v.blocked_by,
            comments: comments.into_iter().map(CommentOut::from).collect(),
        }
    }
}

impl DocListItem {
    pub fn build(d: DocSummary, repos: &[Repo]) -> Self {
        Self {
            repo: repo_ref(repos, d.repo_id),
            id: d.id,
            title: d.title,
            updated_at: d.updated_at,
        }
    }
}

impl DocOut {
    pub fn build(d: Doc, repos: &[Repo]) -> Self {
        Self {
            repo: repo_ref(repos, d.repo_id),
            id: d.id,
            title: d.title,
            body: d.body,
            created_by_session: d.session_id,
            created_at: d.created_at,
            updated_at: d.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn patch_tells_absent_from_null() {
        let id = TaskId::new();
        let p: AgentTaskPatch = serde_json::from_value(json!({ "id": id })).unwrap();
        assert_eq!((p.repo, p.milestone_id, p.assignee), (None, None, None));
        let p: AgentTaskPatch =
            serde_json::from_value(json!({ "id": id, "repo": null, "assignee": "agent" }))
                .unwrap();
        assert_eq!(p.repo, Some(None));
        assert_eq!(p.assignee, Some(Some(Assignee::Agent)));
        let p: AgentTaskPatch =
            serde_json::from_value(json!({ "id": id, "repo": "front" })).unwrap();
        assert_eq!(p.repo, Some(Some("front".to_string())));
    }

    #[test]
    fn unknown_fields_and_bad_values_are_rejected() {
        assert!(serde_json::from_value::<AgentNewTask>(json!({ "title": "x", "prio": 1 })).is_err());
        assert!(serde_json::from_value::<AgentNewTask>(json!({ "title": "x", "status": "zzz" })).is_err());
        assert!(serde_json::from_value::<TaskFilter>(json!({ "estado": [] })).is_err());
        let t: AgentNewTask = serde_json::from_value(json!({ "title": "x" })).unwrap();
        assert_eq!((t.body.as_str(), t.depends_on.len(), t.status), ("", 0, None));
        assert_eq!(
            serde_json::from_value::<TaskFilter>(json!({})).unwrap(),
            TaskFilter::default()
        );
    }

    #[test]
    fn outputs_are_snake_case() {
        let r = RepoInfo {
            id: RepoId::new(),
            name: "front".into(),
            path: "E:/front".into(),
            current: true,
        };
        let v = serde_json::to_value(&r).unwrap();
        assert!(v.get("current").is_some());
        let d = DocListItem {
            id: DocId::new(),
            title: "t".into(),
            repo: None,
            updated_at: DateTime::from_timestamp(0, 0).unwrap(),
        };
        assert!(serde_json::to_value(&d).unwrap().get("updated_at").is_some());
    }
}
```

En `domain/mod.rs` añade `mod tracker;` y `pub use tracker::*;`.

Run: `cargo test -p orchestator-core domain::tracker`
Expected: PASS.

- [ ] **Step 2: Fixture `tracker_fx` y tests de lectura que fallan**

Al final de `crates/core/src/testing.rs`:

```rust
// ---------------------------------------------------------------- Tracker

use crate::services::{DocDeps, DocService, TaskDeps, TaskService, TrackerDeps, TrackerService};

/// Proyecto "Demo" con repos `back` y `front`, servicios en memoria y una sesión en `back`.
pub struct TrackerFx {
    pub tracker: Arc<TrackerService>,
    pub tasks: Arc<TaskService>,
    pub docs: Arc<DocService>,
    pub projects: Arc<InMemoryProjectRepo>,
    pub repos: Arc<InMemoryRepoRepo>,
    pub steps: Arc<InMemoryStepRepo>,
    pub log: EventLog,
    pub project: Project,
    pub back: Repo,
    pub front: Repo,
    pub caller: AgentCaller,
}

pub fn tracker_fx() -> TrackerFx {
    let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
    let clock: Arc<dyn Clock> = Arc::new(FakeClock::new(now));
    let projects = Arc::new(InMemoryProjectRepo::default());
    let project = Project::create(
        crate::domain::NewProject {
            name: "Demo".into(),
            path: std::env::temp_dir().join("tracker-back"),
            default_agent: "shell".into(),
            tags: vec![],
        },
        now,
    )
    .unwrap();
    projects.insert(&project).unwrap();
    let repos = Arc::new(InMemoryRepoRepo::default());
    let back = seed_repo(
        repos.as_ref(),
        project.id,
        "back",
        std::env::temp_dir().join("tracker-back"),
    );
    let front = seed_repo(
        repos.as_ref(),
        project.id,
        "front",
        std::env::temp_dir().join("tracker-front"),
    );
    let events = Arc::new(EventBus::new());
    let log = EventLog::default();
    log.attach(&events);
    let store = Arc::new(InMemoryTaskStore::default());
    let tasks = Arc::new(TaskService::new(TaskDeps {
        projects: projects.clone(),
        milestones: store.clone(),
        tasks: store.clone(),
        comments: store,
        repos: repos.clone(),
        clock: clock.clone(),
        events: events.clone(),
    }));
    let docs = Arc::new(DocService::new(DocDeps {
        projects: projects.clone(),
        docs: Arc::new(InMemoryDocRepo::default()),
        repos: repos.clone(),
        clock: clock.clone(),
        events,
    }));
    let steps = Arc::new(InMemoryStepRepo::default());
    let tracker = Arc::new(TrackerService::new(TrackerDeps {
        tasks: tasks.clone(),
        docs: docs.clone(),
        projects: projects.clone(),
        repos: repos.clone(),
        steps: steps.clone(),
        clock,
    }));
    let caller = AgentCaller {
        session_id: SessionId::new(),
        project_id: project.id,
        repo_id: Some(back.id),
        all_repos: false,
        step_id: None,
    };
    TrackerFx {
        tracker,
        tasks,
        docs,
        projects,
        repos,
        steps,
        log,
        project,
        back,
        front,
        caller,
    }
}
```

Si `EventBus` aún no está importado en `testing.rs`, añade `use crate::events::EventBus;`.

Crea `crates/core/src/services/tracker_service.rs` solo con los tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        Author, NewDoc, NewMilestone, NewProject, NewTask, Project, Task, TaskPatch, TaskStatus,
        instantiate_pipeline,
    };
    use crate::testing::{TrackerFx, tracker_fx};
    use chrono::Utc;

    fn task(f: &TrackerFx, title: &str, repo: Option<RepoId>) -> Task {
        f.tasks
            .create_task(NewTask {
                project_id: f.project.id,
                milestone_id: None,
                title: title.into(),
                body: "cuerpo".into(),
                repo_id: repo,
            })
            .unwrap()
    }

    fn other_project(f: &TrackerFx) -> Project {
        let p = Project::create(
            NewProject {
                name: "Otro".into(),
                path: std::env::temp_dir().join("otro"),
                default_agent: "shell".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap();
        f.projects.insert(&p).unwrap();
        p
    }

    #[test]
    fn context_describes_the_session() {
        let f = tracker_fx();
        let m = f
            .tasks
            .create_milestone(NewMilestone {
                project_id: f.project.id,
                title: "M1".into(),
                due: None,
            })
            .unwrap();
        let ctx = f.tracker.context(&f.caller).unwrap();
        assert_eq!(ctx.project.name, "Demo");
        assert_eq!(
            ctx.session_repo.as_ref().map(|r| r.name.as_str()),
            Some("back")
        );
        assert!(!ctx.all_repos && ctx.step.is_none());
        let repos: Vec<(&str, bool)> = ctx
            .repos
            .iter()
            .map(|r| (r.name.as_str(), r.current))
            .collect();
        assert_eq!(repos, vec![("back", true), ("front", false)]);
        let ms: Vec<MilestoneId> = ctx.milestones.iter().map(|x| x.id).collect();
        assert_eq!(ms, vec![m.id]);
    }

    #[test]
    fn context_names_the_step() {
        let f = tracker_fx();
        let (steps, deps) = instantiate_pipeline(f.project.id, false, Utc::now());
        f.steps.insert_pipeline(&steps, &deps).unwrap();
        let caller = AgentCaller {
            step_id: Some(steps[3].id),
            repo_id: None,
            all_repos: true,
            ..f.caller.clone()
        };
        let ctx = f.tracker.context(&caller).unwrap();
        assert_eq!(ctx.step.map(|s| s.title), Some("Spec".to_string()));
        assert!(ctx.all_repos && ctx.session_repo.is_none());
    }

    #[test]
    fn list_tasks_filters_by_status_repo_and_milestone() {
        let f = tracker_fx();
        let m = f
            .tasks
            .create_milestone(NewMilestone {
                project_id: f.project.id,
                title: "M".into(),
                due: None,
            })
            .unwrap();
        let a = task(&f, "a", Some(f.front.id));
        let b = task(&f, "b", None);
        f.tasks
            .update_task(TaskPatch {
                id: b.id,
                title: "b".into(),
                body: String::new(),
                milestone_id: Some(m.id),
                assignee: None,
                repo_id: None,
            })
            .unwrap();
        f.tasks.set_status(&a.id, TaskStatus::Ready).unwrap();
        let titles = |filter: TaskFilter| -> Vec<String> {
            f.tracker
                .list_tasks(&f.caller, filter)
                .unwrap()
                .into_iter()
                .map(|t| t.title)
                .collect()
        };
        assert_eq!(titles(TaskFilter::default()), vec!["a", "b"]);
        let by = |status: Option<Vec<TaskStatus>>, repo: Option<&str>, milestone: Option<String>| {
            titles(TaskFilter {
                status,
                repo: repo.map(String::from),
                milestone_id: milestone,
            })
        };
        assert_eq!(by(Some(vec![TaskStatus::Ready]), None, None), vec!["a"]);
        assert_eq!(by(None, Some("FRONT"), None), vec!["a"]);
        assert_eq!(by(None, Some("none"), None), vec!["b"]);
        assert_eq!(by(None, None, Some(m.id.to_string())), vec!["b"]);
        assert_eq!(by(None, None, Some("none".into())), vec!["a"]);
        let first = &f.tracker.list_tasks(&f.caller, TaskFilter::default()).unwrap()[0];
        assert_eq!(first.repo.as_ref().map(|r| r.name.as_str()), Some("front"));
        assert_eq!(
            f.tracker.list_tasks(
                &f.caller,
                TaskFilter {
                    repo: Some("nada".into()),
                    ..Default::default()
                }
            ),
            Err(CoreError::NotFound("repo nada".into()))
        );
    }

    #[test]
    fn get_task_has_deps_and_comments_and_hides_other_projects() {
        let f = tracker_fx();
        let a = task(&f, "a", None);
        let b = task(&f, "b", None);
        f.tasks.add_dep(&b.id, &a.id).unwrap();
        f.tasks.add_comment(&b.id, Author::Human, None, "ojo").unwrap();
        let d = f.tracker.get_task(&f.caller, &b.id).unwrap();
        assert_eq!((d.depends_on.clone(), d.blocked_by.clone()), (vec![a.id], vec![a.id]));
        let bodies: Vec<&str> = d.comments.iter().map(|c| c.body.as_str()).collect();
        assert_eq!((bodies, d.body.as_str()), (vec!["ojo"], "cuerpo"));
        let other = other_project(&f);
        let x = f
            .tasks
            .create_task(NewTask {
                project_id: other.id,
                milestone_id: None,
                title: "ajena".into(),
                body: String::new(),
                repo_id: None,
            })
            .unwrap();
        assert_eq!(
            f.tracker.get_task(&f.caller, &x.id),
            Err(CoreError::NotFound(format!("tarea {}", x.id)))
        );
    }

    #[test]
    fn docs_are_read_only_within_the_project() {
        let f = tracker_fx();
        let d = f
            .docs
            .create(NewDoc {
                project_id: f.project.id,
                repo_id: Some(f.front.id),
                title: "Spec".into(),
                body: "# Spec".into(),
                session_id: None,
            })
            .unwrap();
        let list = f.tracker.list_docs(&f.caller).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].repo.as_ref().map(|r| r.name.as_str()), Some("front"));
        assert_eq!(f.tracker.get_doc(&f.caller, &d.id).unwrap().body, "# Spec");
        let other = other_project(&f);
        let x = f
            .docs
            .create(NewDoc {
                project_id: other.id,
                repo_id: None,
                title: "Ajeno".into(),
                body: String::new(),
                session_id: None,
            })
            .unwrap();
        assert_eq!(
            f.tracker.get_doc(&f.caller, &x.id),
            Err(CoreError::NotFound(format!("documento {}", x.id)))
        );
    }
}
```

En `services/mod.rs` añade `mod tracker_service;` y `pub use tracker_service::*;`.

Run: `cargo test -p orchestator-core tracker_service`
Expected: FAIL (no existen `TrackerService` ni `TrackerDeps`).

- [ ] **Step 3: `TrackerService` (lectura)**

Encima de los tests de `tracker_service.rs`:

```rust
//! Fachada del tracker para agentes: lo que una sesión puede leer y escribir por MCP.
//! Reglas: solo el proyecto de la sesión, nunca `done` y nunca borrar.
use std::sync::Arc;

use crate::domain::{
    Doc, DocId, DocListItem, DocOut, MilestoneId, MilestoneRef, ProjectRef, ProjectTasks, Repo,
    RepoId, RepoInfo, RepoRef, StepRef, TaskDetail, TaskFilter, TaskId, TaskSummary,
    TrackerContext,
};
use crate::ports::{AgentCaller, Clock, ProjectRepo, RepoRepo, StepRepo};
use crate::services::{DocService, TaskService};
use crate::{CoreError, CoreResult};

pub struct TrackerDeps {
    pub tasks: Arc<TaskService>,
    pub docs: Arc<DocService>,
    pub projects: Arc<dyn ProjectRepo>,
    pub repos: Arc<dyn RepoRepo>,
    pub steps: Arc<dyn StepRepo>,
    pub clock: Arc<dyn Clock>,
}

pub struct TrackerService {
    deps: TrackerDeps,
}

impl TrackerService {
    pub fn new(deps: TrackerDeps) -> Self {
        Self { deps }
    }

    fn board(&self, c: &AgentCaller) -> CoreResult<ProjectTasks> {
        self.deps
            .tasks
            .project_tasks(&c.project_id, self.deps.clock.now().date_naive())
    }

    /// Todos los repos del proyecto, archivados incluidos (para dar nombre a los ids).
    fn all_repos(&self, c: &AgentCaller) -> CoreResult<Vec<Repo>> {
        self.deps.repos.list(&c.project_id, true)
    }

    /// Repo por id o por nombre (sin distinguir mayúsculas). Por defecto, solo activos.
    fn resolve_repo(&self, c: &AgentCaller, text: &str, include_archived: bool) -> CoreResult<RepoId> {
        let wanted = text.trim();
        let repos = self.deps.repos.list(&c.project_id, include_archived)?;
        repos
            .iter()
            .find(|r| r.id.to_string() == wanted)
            .or_else(|| {
                repos
                    .iter()
                    .find(|r| r.name.to_lowercase() == wanted.to_lowercase())
            })
            .map(|r| r.id)
            .ok_or_else(|| CoreError::NotFound(format!("repo {wanted}")))
    }

    /// El documento, si es del proyecto de la sesión. Uno ajeno se trata como inexistente.
    fn own_doc(&self, c: &AgentCaller, id: &DocId) -> CoreResult<Doc> {
        match self.deps.docs.get(id) {
            Ok(d) if d.project_id == c.project_id => Ok(d),
            Ok(_) | Err(CoreError::NotFound(_)) => {
                Err(CoreError::NotFound(format!("documento {id}")))
            }
            Err(e) => Err(e),
        }
    }

    pub fn context(&self, c: &AgentCaller) -> CoreResult<TrackerContext> {
        let project = self
            .deps
            .projects
            .get(&c.project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", c.project_id)))?;
        let session_repo = match c.repo_id {
            Some(id) => self.deps.repos.get(&id)?.map(|r| RepoRef { id: r.id, name: r.name }),
            None => None,
        };
        let step = match c.step_id {
            Some(id) => self.deps.steps.get(&id)?.map(|s| StepRef { id: s.id, title: s.title }),
            None => None,
        };
        let repos = self
            .deps
            .repos
            .list(&c.project_id, false)?
            .into_iter()
            .map(|r| RepoInfo {
                current: Some(r.id) == c.repo_id,
                id: r.id,
                name: r.name,
                path: r.path.to_string_lossy().into_owned(),
            })
            .collect();
        let milestones = self
            .board(c)?
            .milestones
            .into_iter()
            .map(|m| MilestoneRef {
                id: m.milestone.id,
                title: m.milestone.title,
                due: m.milestone.due,
            })
            .collect();
        Ok(TrackerContext {
            project: ProjectRef {
                id: project.id,
                name: project.name,
            },
            session_repo,
            all_repos: c.all_repos,
            step,
            repos,
            milestones,
        })
    }

    pub fn list_tasks(&self, c: &AgentCaller, filter: TaskFilter) -> CoreResult<Vec<TaskSummary>> {
        let repo: Option<Option<RepoId>> = match filter.repo.as_deref() {
            None => None,
            Some("none") => Some(None),
            Some(text) => Some(Some(self.resolve_repo(c, text, true)?)),
        };
        let milestone: Option<Option<MilestoneId>> = match filter.milestone_id.as_deref() {
            None => None,
            Some("none") => Some(None),
            Some(text) => Some(Some(text.parse()?)),
        };
        let repos = self.all_repos(c)?;
        Ok(self
            .board(c)?
            .tasks
            .iter()
            .filter(|v| filter.status.as_ref().is_none_or(|s| s.contains(&v.task.status)))
            .filter(|v| repo.is_none_or(|r| v.task.repo_id == r))
            .filter(|v| milestone.is_none_or(|m| v.task.milestone_id == m))
            .map(|v| TaskSummary::from_view(v, &repos))
            .collect())
    }

    pub fn get_task(&self, c: &AgentCaller, id: &TaskId) -> CoreResult<TaskDetail> {
        let view = self
            .board(c)?
            .tasks
            .into_iter()
            .find(|v| v.task.id == *id)
            .ok_or_else(|| CoreError::NotFound(format!("tarea {id}")))?;
        let comments = self.deps.tasks.comments(id)?;
        Ok(TaskDetail::build(view, &self.all_repos(c)?, comments))
    }

    pub fn list_docs(&self, c: &AgentCaller) -> CoreResult<Vec<DocListItem>> {
        let repos = self.all_repos(c)?;
        Ok(self
            .deps
            .docs
            .list(&c.project_id)?
            .into_iter()
            .map(|d| DocListItem::build(d, &repos))
            .collect())
    }

    pub fn get_doc(&self, c: &AgentCaller, id: &DocId) -> CoreResult<DocOut> {
        let d = self.own_doc(c, id)?;
        Ok(DocOut::build(d, &self.all_repos(c)?))
    }
}
```

Los imports de escritura (`AgentNewTask`, `Author`, `TaskOrigin`, …) y el helper `own_task` llegan en la task 6. Así no queda nada sin usar que haga fallar `clippy -D warnings`.

Run: `cargo test -p orchestator-core tracker_service`
Expected: PASS.

- [ ] **Step 4: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/domain/tracker.rs crates/core/src/domain/mod.rs crates/core/src/services/tracker_service.rs crates/core/src/services/mod.rs crates/core/src/testing.rs
git commit -m "feat(core): TrackerService con contexto y lectura para agentes

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 6: `TrackerService`: escritura

**Files:**
- Modify: `crates/core/src/services/tracker_service.rs`

**Interfaces:**
- Consumes: la task 5 y, de `TaskService`, `create_task_from`, `update_task`, `set_status`, `add_dep`, `remove_dep` y `add_comment`. De `DocService`, `create` y `update`.
- Produces:
  - `create_task(&AgentCaller, AgentNewTask) -> CoreResult<TaskDetail>`.
  - `update_task(&AgentCaller, AgentTaskPatch) -> CoreResult<TaskDetail>`.
  - `set_task_status(&AgentCaller, &TaskId, TaskStatus) -> CoreResult<TaskDetail>`.
  - `add_dependency(&AgentCaller, &TaskId, &TaskId) -> CoreResult<TaskDetail>` y `remove_dependency(…)`, con el mismo tipo de retorno.
  - `comment_task(&AgentCaller, &TaskId, &str) -> CoreResult<CommentOut>`.
  - `create_doc(&AgentCaller, AgentNewDoc) -> CoreResult<DocOut>` y `update_doc(&AgentCaller, AgentDocPatch) -> CoreResult<DocOut>`.
  - La constante pública `DONE_BY_HUMAN`.

- [ ] **Step 1: Tests de escritura que fallan**

Añade a `mod tests` de `tracker_service.rs`. Sus imports ganan `Assignee` (en el `use crate::domain::{…}`), `NaiveDate` (`use chrono::{NaiveDate, Utc};`) y `use crate::events::DomainEvent;`. `MilestoneId`, `RepoRepo` y los tipos `Agent*` llegan por `use super::*`.

```rust
    fn base_task() -> AgentNewTask {
        AgentNewTask {
            title: "x".into(),
            body: String::new(),
            milestone_id: None,
            repo: None,
            status: None,
            assignee: None,
            depends_on: vec![],
        }
    }

    fn count(f: &TrackerFx) -> usize {
        f.tasks
            .project_tasks(&f.project.id, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
            .unwrap()
            .tasks
            .len()
    }

    #[test]
    fn create_task_is_atomic_and_marks_the_agent() {
        let f = tracker_fx();
        let a = task(&f, "a", None);
        let m = f
            .tasks
            .create_milestone(NewMilestone {
                project_id: f.project.id,
                title: "M".into(),
                due: None,
            })
            .unwrap();
        let d = f
            .tracker
            .create_task(
                &f.caller,
                AgentNewTask {
                    title: "nueva".into(),
                    body: "b".into(),
                    milestone_id: Some(m.id),
                    repo: Some("front".into()),
                    status: Some(TaskStatus::Ready),
                    assignee: Some(Assignee::Agent),
                    depends_on: vec![a.id, a.id],
                },
            )
            .unwrap();
        assert_eq!(
            (d.status, d.assignee, d.origin, d.created_by_session),
            (
                TaskStatus::Ready,
                Some(Assignee::Agent),
                TaskOrigin::Agent,
                Some(f.caller.session_id)
            )
        );
        assert_eq!(d.repo.clone().map(|r| r.name), Some("front".to_string()));
        assert_eq!((d.milestone_id, d.depends_on.clone()), (Some(m.id), vec![a.id]));
        assert_eq!(count(&f), 2);

        let ghost = TaskId::new();
        assert_eq!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    depends_on: vec![ghost],
                    ..base_task()
                }
            ),
            Err(CoreError::NotFound(format!("tarea {ghost}")))
        );
        let gm = MilestoneId::new();
        assert_eq!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    milestone_id: Some(gm),
                    ..base_task()
                }
            ),
            Err(CoreError::NotFound(format!("hito {gm}")))
        );
        assert_eq!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    status: Some(TaskStatus::InProgress),
                    ..base_task()
                }
            ),
            Err(CoreError::Validation(
                "estado inicial inválido: in_progress (usa backlog, needs_info o ready)".into()
            ))
        );
        assert_eq!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    repo: Some("nada".into()),
                    ..base_task()
                }
            ),
            Err(CoreError::NotFound("repo nada".into()))
        );
        assert!(matches!(
            f.tracker.create_task(
                &f.caller,
                AgentNewTask {
                    title: "  ".into(),
                    ..base_task()
                }
            ),
            Err(CoreError::Validation(_))
        ));
        assert_eq!(count(&f), 2, "ningún intento fallido crea nada");

        let plain = f.tracker.create_task(&f.caller, base_task()).unwrap();
        assert_eq!((plain.status, plain.repo), (TaskStatus::Backlog, None));
    }

    #[test]
    fn archived_repos_cannot_be_assigned() {
        let f = tracker_fx();
        let mut front = f.front.clone();
        front.archived = true;
        f.repos.update(&front).unwrap();
        for text in ["front".to_string(), front.id.to_string()] {
            assert_eq!(
                f.tracker.create_task(
                    &f.caller,
                    AgentNewTask {
                        repo: Some(text.clone()),
                        ..base_task()
                    }
                ),
                Err(CoreError::NotFound(format!("repo {text}")))
            );
        }
    }

    #[test]
    fn update_task_keeps_absent_fields_and_clears_nulls() {
        let f = tracker_fx();
        let t = f
            .tracker
            .create_task(
                &f.caller,
                AgentNewTask {
                    title: "t".into(),
                    body: "cuerpo".into(),
                    repo: Some("front".into()),
                    assignee: Some(Assignee::Human),
                    ..base_task()
                },
            )
            .unwrap();
        let patch: AgentTaskPatch =
            serde_json::from_value(serde_json::json!({ "id": t.id, "title": "nuevo", "repo": null }))
                .unwrap();
        let d = f.tracker.update_task(&f.caller, patch).unwrap();
        assert_eq!(
            (d.title.as_str(), d.body.as_str(), d.repo.clone(), d.assignee),
            ("nuevo", "cuerpo", None, Some(Assignee::Human))
        );
        let patch: AgentTaskPatch =
            serde_json::from_value(serde_json::json!({ "id": t.id, "repo": "back", "assignee": null }))
                .unwrap();
        let d = f.tracker.update_task(&f.caller, patch).unwrap();
        assert_eq!(
            (d.repo.map(|r| r.name), d.assignee),
            (Some("back".to_string()), None)
        );
    }

    #[test]
    fn agents_cannot_mark_done_but_can_review_or_discard() {
        let f = tracker_fx();
        let t = task(&f, "t", None);
        assert_eq!(
            f.tracker.set_task_status(&f.caller, &t.id, TaskStatus::Done),
            Err(CoreError::Validation(DONE_BY_HUMAN.into()))
        );
        assert_eq!(
            DONE_BY_HUMAN,
            "Solo una persona puede marcar una tarea como hecha: déjala en review."
        );
        let review = f.tracker.set_task_status(&f.caller, &t.id, TaskStatus::Review);
        assert_eq!(review.unwrap().status, TaskStatus::Review);
        let discarded = f.tracker.set_task_status(&f.caller, &t.id, TaskStatus::WontFix);
        assert_eq!(discarded.unwrap().status, TaskStatus::WontFix);
    }

    #[test]
    fn dependencies_keep_the_blocking_and_cycle_rules() {
        let f = tracker_fx();
        let a = task(&f, "a", None);
        let b = task(&f, "b", None);
        let d = f.tracker.add_dependency(&f.caller, &b.id, &a.id).unwrap();
        assert_eq!(d.blocked_by, vec![a.id]);
        assert_eq!(
            f.tracker.set_task_status(&f.caller, &b.id, TaskStatus::InProgress),
            Err(CoreError::Validation("bloqueada por: a".into()))
        );
        assert_eq!(
            f.tracker.add_dependency(&f.caller, &a.id, &b.id),
            Err(CoreError::Validation("esa dependencia formaría un ciclo".into()))
        );
        let d = f.tracker.remove_dependency(&f.caller, &b.id, &a.id).unwrap();
        assert!(d.depends_on.is_empty());
    }

    #[test]
    fn writes_never_reach_other_projects() {
        let f = tracker_fx();
        let mine = task(&f, "mía", None);
        let other = other_project(&f);
        let x = f
            .tasks
            .create_task(NewTask {
                project_id: other.id,
                milestone_id: None,
                title: "ajena".into(),
                body: String::new(),
                repo_id: None,
            })
            .unwrap();
        let nf = || Err::<TaskDetail, _>(CoreError::NotFound(format!("tarea {}", x.id)));
        assert_eq!(f.tracker.set_task_status(&f.caller, &x.id, TaskStatus::Review), nf());
        assert_eq!(f.tracker.add_dependency(&f.caller, &mine.id, &x.id), nf());
        assert_eq!(f.tracker.remove_dependency(&f.caller, &x.id, &mine.id), nf());
        let patch: AgentTaskPatch =
            serde_json::from_value(serde_json::json!({ "id": x.id, "title": "mía" })).unwrap();
        assert_eq!(f.tracker.update_task(&f.caller, patch), nf());
        assert!(matches!(
            f.tracker.comment_task(&f.caller, &x.id, "hola"),
            Err(CoreError::NotFound(_))
        ));
        assert_eq!(f.tasks.get_task(&x.id).unwrap().status, TaskStatus::Backlog);
    }

    #[test]
    fn comments_and_docs_carry_the_session() {
        let f = tracker_fx();
        let t = task(&f, "t", None);
        let c = f.tracker.comment_task(&f.caller, &t.id, "análisis hecho").unwrap();
        assert_eq!((c.author, c.session_id), (Author::Agent, Some(f.caller.session_id)));
        let d = f
            .tracker
            .create_doc(
                &f.caller,
                AgentNewDoc {
                    title: "Spec".into(),
                    body: "v1".into(),
                    repo: Some("front".into()),
                },
            )
            .unwrap();
        assert_eq!(
            (d.created_by_session, d.repo.clone().map(|r| r.name)),
            (Some(f.caller.session_id), Some("front".to_string()))
        );
        let d2 = f
            .tracker
            .update_doc(
                &f.caller,
                AgentDocPatch {
                    id: d.id,
                    title: None,
                    body: Some("v2".into()),
                },
            )
            .unwrap();
        assert_eq!((d2.title.as_str(), d2.body.as_str()), ("Spec", "v2"));
        assert!(
            f.log
                .events()
                .iter()
                .any(|e| matches!(e, DomainEvent::DocsChanged { .. }))
        );
        let other = other_project(&f);
        let x = f
            .docs
            .create(NewDoc {
                project_id: other.id,
                repo_id: None,
                title: "Ajeno".into(),
                body: String::new(),
                session_id: None,
            })
            .unwrap();
        assert_eq!(
            f.tracker.update_doc(
                &f.caller,
                AgentDocPatch {
                    id: x.id,
                    title: Some("mío".into()),
                    body: None
                }
            ),
            Err(CoreError::NotFound(format!("documento {}", x.id)))
        );
    }
```

Run: `cargo test -p orchestator-core tracker_service`
Expected: FAIL (faltan los métodos de escritura y `DONE_BY_HUMAN`).

- [ ] **Step 2: Implementación**

En `tracker_service.rs`, antes de `pub struct TrackerDeps`:

```rust
pub const DONE_BY_HUMAN: &str =
    "Solo una persona puede marcar una tarea como hecha: déjala en review.";
```

Y en `impl TrackerService`, junto a `own_doc`:

```rust
    /// La tarea, si es del proyecto de la sesión. Una ajena se trata como inexistente.
    fn own_task(&self, c: &AgentCaller, id: &TaskId) -> CoreResult<Task> {
        match self.deps.tasks.get_task(id) {
            Ok(t) if t.project_id == c.project_id => Ok(t),
            Ok(_) | Err(CoreError::NotFound(_)) => Err(CoreError::NotFound(format!("tarea {id}"))),
            Err(e) => Err(e),
        }
    }
```

y, tras `get_doc`:

```rust
    pub fn create_task(&self, c: &AgentCaller, input: AgentNewTask) -> CoreResult<TaskDetail> {
        // Todo se valida antes de crear: si algo falla, no queda nada a medias.
        let board = self.board(c)?;
        if let Some(m) = input.milestone_id
            && !board.milestones.iter().any(|x| x.milestone.id == m)
        {
            return Err(CoreError::NotFound(format!("hito {m}")));
        }
        let repo_id = input
            .repo
            .as_deref()
            .map(|text| self.resolve_repo(c, text, false))
            .transpose()?;
        let status = input.status.unwrap_or(TaskStatus::Backlog);
        if !matches!(
            status,
            TaskStatus::Backlog | TaskStatus::NeedsInfo | TaskStatus::Ready
        ) {
            return Err(CoreError::Validation(format!(
                "estado inicial inválido: {} (usa backlog, needs_info o ready)",
                status.as_str()
            )));
        }
        let mut deps: Vec<TaskId> = Vec::new();
        for d in input.depends_on {
            if !board.tasks.iter().any(|v| v.task.id == d) {
                return Err(CoreError::NotFound(format!("tarea {d}")));
            }
            if !deps.contains(&d) {
                deps.push(d);
            }
        }
        let t = self.deps.tasks.create_task_from(
            NewTask {
                project_id: c.project_id,
                milestone_id: input.milestone_id,
                title: input.title,
                body: input.body,
                repo_id,
            },
            TaskOrigin::Agent,
            Some(c.session_id),
        )?;
        // Una tarea recién creada no bloquea a nadie: estas dependencias no forman ciclos.
        for d in &deps {
            self.deps.tasks.add_dep(&t.id, d)?;
        }
        if input.assignee.is_some() {
            self.deps.tasks.update_task(TaskPatch {
                id: t.id,
                title: t.title.clone(),
                body: t.body.clone(),
                milestone_id: t.milestone_id,
                assignee: input.assignee,
                repo_id: t.repo_id,
            })?;
        }
        if status != TaskStatus::Backlog {
            self.deps.tasks.set_status(&t.id, status)?;
        }
        self.get_task(c, &t.id)
    }

    pub fn update_task(&self, c: &AgentCaller, patch: AgentTaskPatch) -> CoreResult<TaskDetail> {
        let t = self.own_task(c, &patch.id)?;
        let milestone_id = match patch.milestone_id {
            None => t.milestone_id,
            Some(None) => None,
            Some(Some(m)) => {
                if !self.board(c)?.milestones.iter().any(|x| x.milestone.id == m) {
                    return Err(CoreError::NotFound(format!("hito {m}")));
                }
                Some(m)
            }
        };
        let repo_id = match patch.repo {
            None => t.repo_id,
            Some(None) => None,
            Some(Some(text)) => Some(self.resolve_repo(c, &text, false)?),
        };
        let assignee = patch.assignee.unwrap_or(t.assignee);
        self.deps.tasks.update_task(TaskPatch {
            id: t.id,
            title: patch.title.unwrap_or(t.title),
            body: patch.body.unwrap_or(t.body),
            milestone_id,
            assignee,
            repo_id,
        })?;
        self.get_task(c, &t.id)
    }

    pub fn set_task_status(
        &self,
        c: &AgentCaller,
        id: &TaskId,
        status: TaskStatus,
    ) -> CoreResult<TaskDetail> {
        if status == TaskStatus::Done {
            return Err(CoreError::Validation(DONE_BY_HUMAN.into()));
        }
        self.own_task(c, id)?;
        self.deps.tasks.set_status(id, status)?;
        self.get_task(c, id)
    }

    /// `task_id` queda bloqueada hasta que `blocked_by` termine.
    pub fn add_dependency(
        &self,
        c: &AgentCaller,
        task_id: &TaskId,
        blocked_by: &TaskId,
    ) -> CoreResult<TaskDetail> {
        self.own_task(c, task_id)?;
        self.own_task(c, blocked_by)?;
        self.deps.tasks.add_dep(task_id, blocked_by)?;
        self.get_task(c, task_id)
    }

    pub fn remove_dependency(
        &self,
        c: &AgentCaller,
        task_id: &TaskId,
        blocked_by: &TaskId,
    ) -> CoreResult<TaskDetail> {
        self.own_task(c, task_id)?;
        self.deps.tasks.remove_dep(task_id, blocked_by)?;
        self.get_task(c, task_id)
    }

    pub fn comment_task(&self, c: &AgentCaller, task_id: &TaskId, body: &str) -> CoreResult<CommentOut> {
        self.own_task(c, task_id)?;
        let comment = self
            .deps
            .tasks
            .add_comment(task_id, Author::Agent, Some(c.session_id), body)?;
        Ok(CommentOut::from(comment))
    }

    pub fn create_doc(&self, c: &AgentCaller, input: AgentNewDoc) -> CoreResult<DocOut> {
        let repo_id = input
            .repo
            .as_deref()
            .map(|text| self.resolve_repo(c, text, false))
            .transpose()?;
        let d = self.deps.docs.create(NewDoc {
            project_id: c.project_id,
            repo_id,
            title: input.title,
            body: input.body,
            session_id: Some(c.session_id),
        })?;
        Ok(DocOut::build(d, &self.all_repos(c)?))
    }

    pub fn update_doc(&self, c: &AgentCaller, patch: AgentDocPatch) -> CoreResult<DocOut> {
        self.own_doc(c, &patch.id)?;
        let d = self.deps.docs.update(&patch.id, patch.title, patch.body)?;
        Ok(DocOut::build(d, &self.all_repos(c)?))
    }
```

Completa el `use crate::domain::{…}` de la cabecera con `AgentDocPatch`, `AgentNewDoc`, `AgentNewTask`, `AgentTaskPatch`, `Author`, `CommentOut`, `NewDoc`, `NewTask`, `Task`, `TaskOrigin`, `TaskPatch` y `TaskStatus`.

Run: `cargo test -p orchestator-core`
Expected: PASS.

- [ ] **Step 3: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/services/tracker_service.rs
git commit -m "feat(core): escritura del tracker para agentes (sin done ni borrar)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 7: `adapter-mcp`: protocolo y catálogo de herramientas

**Files:**
- Modify: `Cargo.toml` (workspace)
- Create: `crates/adapter-mcp/Cargo.toml`, `crates/adapter-mcp/src/lib.rs`, `crates/adapter-mcp/src/tools.rs`, `crates/adapter-mcp/src/protocol.rs`

**Interfaces:**
- Consumes: `TrackerService` (tasks 5–6), `AgentCaller` y `tracker_fx` (feature `testing`).
- Produces:
  - `tools::catalog() -> Vec<Value>`.
  - `tools::call(&TrackerService, &AgentCaller, &str, Value) -> Result<Value, CallError>`.
  - `CallError { UnknownTool(String), InvalidArgs(String) }`.
  - `protocol::handle(&[u8], &AgentCaller, &TrackerService) -> Reply`.
  - `Reply { Json(Value), Accepted }`.
  - `KNOWN_VERSIONS: [&str; 3]`.
  - `instructions(Option<&TrackerContext>) -> String`.

- [ ] **Step 1: Crate nuevo**

En el `Cargo.toml` del workspace, dentro de `[workspace.dependencies]`, añade:

```toml
orchestator-mcp = { path = "crates/adapter-mcp" }
```

`members = ["crates/*", …]` ya incluye la carpeta nueva.

Crea `crates/adapter-mcp/Cargo.toml`:

```toml
[package]
name = "orchestator-mcp"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
orchestator-core.workspace = true
serde.workspace = true
serde_json.workspace = true

[dev-dependencies]
orchestator-core = { workspace = true, features = ["testing"] }
```

Crea `crates/adapter-mcp/src/lib.rs` (el step 4 añade `protocol`):

```rust
//! Servidor MCP local de Orchestator: los agentes leen y escriben el tracker del proyecto.
pub mod tools;
```

- [ ] **Step 2: Tests de `tools.rs` que fallan**

Crea `crates/adapter-mcp/src/tools.rs` solo con los tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::testing::tracker_fx;
    use std::collections::HashSet;

    fn text(result: &Value) -> &str {
        result["content"][0]["text"].as_str().unwrap()
    }

    #[test]
    fn the_catalog_has_the_13_tools_with_closed_schemas() {
        let tools = catalog();
        let names: HashSet<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        let want: HashSet<&str> = [
            "get_context", "list_tasks", "get_task", "create_task", "update_task",
            "set_task_status", "add_dependency", "remove_dependency", "comment_task",
            "list_docs", "get_doc", "create_doc", "update_doc",
        ]
        .into_iter()
        .collect();
        assert_eq!(names, want);
        for t in &tools {
            let schema = &t["inputSchema"];
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
            assert!(!t["description"].as_str().unwrap().is_empty());
            for r in schema["required"].as_array().unwrap() {
                assert!(schema["properties"].get(r.as_str().unwrap()).is_some(), "{r}");
            }
        }
    }

    #[test]
    fn calls_return_json_text_or_domain_errors() {
        let f = tracker_fx();
        let ctx = call(&f.tracker, &f.caller, "get_context", json!({})).unwrap();
        let v: Value = serde_json::from_str(text(&ctx)).unwrap();
        assert_eq!(v["project"]["name"], "Demo");
        assert!(ctx.get("isError").is_none());

        let created = call(&f.tracker, &f.caller, "create_task", json!({ "title": "T", "repo": "front" })).unwrap();
        let t: Value = serde_json::from_str(text(&created)).unwrap();
        assert_eq!((t["origin"].as_str(), t["repo"]["name"].as_str()), (Some("agent"), Some("front")));

        let done = call(&f.tracker, &f.caller, "set_task_status", json!({ "id": t["id"], "status": "done" })).unwrap();
        assert_eq!(done["isError"], true);
        assert!(text(&done).contains("Solo una persona"));
    }

    #[test]
    fn bad_arguments_and_unknown_tools_are_call_errors() {
        let f = tracker_fx();
        assert!(matches!(
            call(&f.tracker, &f.caller, "create_task", json!({ "title": "x", "prio": 1 })),
            Err(CallError::InvalidArgs(_))
        ));
        assert!(matches!(
            call(&f.tracker, &f.caller, "get_context", json!({ "x": 1 })),
            Err(CallError::InvalidArgs(_))
        ));
        assert_eq!(
            call(&f.tracker, &f.caller, "delete_task", json!({})),
            Err(CallError::UnknownTool("delete_task".into()))
        );
    }
}
```

Run: `cargo test -p orchestator-mcp tools`
Expected: FAIL (no existen `catalog` ni `call`).

- [ ] **Step 3: `tools.rs`**

Encima de los tests:

```rust
//! Catálogo de herramientas MCP y su despacho a `TrackerService`.
use orchestator_core::CoreResult;
use orchestator_core::domain::{DocId, TaskId, TaskStatus};
use orchestator_core::ports::AgentCaller;
use orchestator_core::services::TrackerService;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    UnknownTool(String),
    InvalidArgs(String),
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
    })
}

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn nullable(description: &str) -> Value {
    json!({ "type": ["string", "null"], "description": description })
}

fn statuses(include_done: bool) -> Vec<&'static str> {
    TaskStatus::ALL
        .iter()
        .filter(|s| include_done || **s != TaskStatus::Done)
        .map(|s| s.as_str())
        .collect()
}

pub fn catalog() -> Vec<Value> {
    let repo = "id o nombre de un repo activo del proyecto";
    vec![
        tool(
            "get_context",
            "Proyecto, repo y paso de esta sesión, repos del proyecto e hitos. Llámala primero.",
            json!({}),
            &[],
        ),
        tool(
            "list_tasks",
            "Lista las tareas del proyecto (sin el cuerpo), con filtros opcionales.",
            json!({
                "status": { "type": "array", "items": { "type": "string", "enum": statuses(true) } },
                "repo": string("id o nombre del repo; \"none\" = tareas sin repo"),
                "milestone_id": string("id del hito; \"none\" = tareas sin hito"),
            }),
            &[],
        ),
        tool(
            "get_task",
            "Tarea completa: cuerpo, dependencias y comentarios.",
            json!({ "id": string("id de la tarea") }),
            &["id"],
        ),
        tool(
            "create_task",
            "Crea una tarea. Estado inicial: backlog (por defecto), needs_info o ready. \
             Todo se valida antes de crear: si algo falla, no se crea nada.",
            json!({
                "title": string("título"),
                "body": string("descripción y criterios de aceptación (Markdown)"),
                "milestone_id": string("id del hito"),
                "repo": string(repo),
                "status": { "type": "string", "enum": ["backlog", "needs_info", "ready"] },
                "assignee": { "type": "string", "enum": ["agent", "human"] },
                "depends_on": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "ids de las tareas que deben terminarse antes",
                },
            }),
            &["title"],
        ),
        tool(
            "update_task",
            "Cambia título, cuerpo, hito, repo o asignado. Un campo ausente no cambia; null lo quita.",
            json!({
                "id": string("id de la tarea"),
                "title": string("título nuevo"),
                "body": string("cuerpo nuevo"),
                "milestone_id": nullable("id del hito o null para dejarla sin hito"),
                "repo": nullable("id o nombre del repo, o null para todo el proyecto"),
                "assignee": { "type": ["string", "null"], "enum": ["agent", "human", null] },
            }),
            &["id"],
        ),
        tool(
            "set_task_status",
            "Cambia el estado. No puede ser done: una persona marca las tareas como hechas; \
             cuando termines, déjala en review.",
            json!({
                "id": string("id de la tarea"),
                "status": { "type": "string", "enum": statuses(false) },
            }),
            &["id", "status"],
        ),
        tool(
            "add_dependency",
            "task_id queda bloqueada hasta que blocked_by termine.",
            json!({ "task_id": string("tarea que queda bloqueada"), "blocked_by": string("tarea que tiene que terminarse antes") }),
            &["task_id", "blocked_by"],
        ),
        tool(
            "remove_dependency",
            "Quita la dependencia de task_id respecto a blocked_by.",
            json!({ "task_id": string("tarea bloqueada"), "blocked_by": string("tarea de la que dependía") }),
            &["task_id", "blocked_by"],
        ),
        tool(
            "comment_task",
            "Añade un comentario a la tarea (queda en su historial).",
            json!({ "task_id": string("id de la tarea"), "body": string("texto del comentario") }),
            &["task_id", "body"],
        ),
        tool(
            "list_docs",
            "Lista los documentos del proyecto, el más reciente primero.",
            json!({}),
            &[],
        ),
        tool(
            "get_doc",
            "Documento completo (Markdown).",
            json!({ "id": string("id del documento") }),
            &["id"],
        ),
        tool(
            "create_doc",
            "Crea un documento del proyecto en Markdown, p. ej. una spec.",
            json!({ "title": string("título"), "body": string("texto en Markdown"), "repo": string(repo) }),
            &["title", "body"],
        ),
        tool(
            "update_doc",
            "Cambia el título o el texto de un documento; lo que no se pasa no cambia.",
            json!({ "id": string("id del documento"), "title": string("título nuevo"), "body": string("texto nuevo") }),
            &["id"],
        ),
    ]
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct IdArg<T> {
    id: T,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusArg {
    id: TaskId,
    status: TaskStatus,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DepArg {
    task_id: TaskId,
    blocked_by: TaskId,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CommentArg {
    task_id: TaskId,
    body: String,
}

fn parse<T: DeserializeOwned>(args: Value) -> Result<T, CallError> {
    serde_json::from_value(args).map_err(|e| CallError::InvalidArgs(e.to_string()))
}

fn out<T: Serialize>(r: CoreResult<T>) -> CoreResult<Value> {
    r.map(|v| serde_json::to_value(v).expect("las salidas del tracker se serializan"))
}

/// Ejecuta una herramienta. Un error de dominio es un resultado con `isError: true`;
/// una herramienta desconocida o unos argumentos inválidos son `CallError`.
pub fn call(
    tracker: &TrackerService,
    caller: &AgentCaller,
    name: &str,
    args: Value,
) -> Result<Value, CallError> {
    let result: CoreResult<Value> = match name {
        "get_context" => {
            parse::<NoArgs>(args)?;
            out(tracker.context(caller))
        }
        "list_tasks" => out(tracker.list_tasks(caller, parse(args)?)),
        "get_task" => {
            let a: IdArg<TaskId> = parse(args)?;
            out(tracker.get_task(caller, &a.id))
        }
        "create_task" => out(tracker.create_task(caller, parse(args)?)),
        "update_task" => out(tracker.update_task(caller, parse(args)?)),
        "set_task_status" => {
            let a: StatusArg = parse(args)?;
            out(tracker.set_task_status(caller, &a.id, a.status))
        }
        "add_dependency" => {
            let a: DepArg = parse(args)?;
            out(tracker.add_dependency(caller, &a.task_id, &a.blocked_by))
        }
        "remove_dependency" => {
            let a: DepArg = parse(args)?;
            out(tracker.remove_dependency(caller, &a.task_id, &a.blocked_by))
        }
        "comment_task" => {
            let a: CommentArg = parse(args)?;
            out(tracker.comment_task(caller, &a.task_id, &a.body))
        }
        "list_docs" => {
            parse::<NoArgs>(args)?;
            out(tracker.list_docs(caller))
        }
        "get_doc" => {
            let a: IdArg<DocId> = parse(args)?;
            out(tracker.get_doc(caller, &a.id))
        }
        "create_doc" => out(tracker.create_doc(caller, parse(args)?)),
        "update_doc" => out(tracker.update_doc(caller, parse(args)?)),
        other => return Err(CallError::UnknownTool(other.to_string())),
    };
    Ok(match result {
        Ok(v) => json!({ "content": [{ "type": "text", "text": v.to_string() }] }),
        Err(e) => json!({ "content": [{ "type": "text", "text": e.to_string() }], "isError": true }),
    })
}
```

Run: `cargo test -p orchestator-mcp tools`
Expected: PASS.

- [ ] **Step 4: Tests de `protocol.rs` que fallan**

En `lib.rs` añade:

```rust
pub mod protocol;
pub use protocol::{KNOWN_VERSIONS, Reply, handle, instructions};
```

Crea `crates/adapter-mcp/src/protocol.rs` solo con los tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::testing::{TrackerFx, tracker_fx};

    fn rpc(f: &TrackerFx, msg: Value) -> Reply {
        handle(msg.to_string().as_bytes(), &f.caller, &f.tracker)
    }

    fn body(r: Reply) -> Value {
        match r {
            Reply::Json(v) => v,
            Reply::Accepted => panic!("se esperaba JSON"),
        }
    }

    #[test]
    fn initialize_negotiates_the_version_and_explains_the_session() {
        let f = tracker_fx();
        let v = body(rpc(&f, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18" } })));
        assert_eq!(v["id"], 1);
        let r = &v["result"];
        assert_eq!(r["protocolVersion"], "2025-06-18");
        assert_eq!(r["serverInfo"]["name"], "orchestator");
        assert!(r["capabilities"]["tools"].is_object());
        let text = r["instructions"].as_str().unwrap();
        assert!(text.contains("«Demo»") && text.contains("«back»"), "{text}");
        assert!(text.contains("review"));
        let v = body(rpc(&f, json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": { "protocolVersion": "2099-01-01" } })));
        assert_eq!(v["result"]["protocolVersion"], KNOWN_VERSIONS[KNOWN_VERSIONS.len() - 1]);
    }

    #[test]
    fn notifications_and_client_responses_are_accepted() {
        let f = tracker_fx();
        assert_eq!(rpc(&f, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })), Reply::Accepted);
        assert_eq!(rpc(&f, json!({ "jsonrpc": "2.0", "id": 9, "result": {} })), Reply::Accepted);
    }

    #[test]
    fn ping_list_and_call() {
        let f = tracker_fx();
        assert_eq!(body(rpc(&f, json!({ "jsonrpc": "2.0", "id": "a", "method": "ping" })))["result"], json!({}));
        let list = body(rpc(&f, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })));
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 13);
        let ok = body(rpc(&f, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "list_tasks", "arguments": {} } })));
        assert_eq!(ok["result"]["content"][0]["text"], "[]");
        let bad = body(rpc(&f, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "create_task", "arguments": { "nope": 1 } } })));
        assert_eq!(bad["error"]["code"], -32602);
        let unknown = body(rpc(&f, json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": { "name": "delete_task" } })));
        assert_eq!(unknown["error"]["code"], -32602);
    }

    #[test]
    fn protocol_errors() {
        let f = tracker_fx();
        let v = body(handle(b"{ no es json", &f.caller, &f.tracker));
        assert_eq!((v["error"]["code"].as_i64(), v["id"].clone()), (Some(-32700), Value::Null));
        let v = body(rpc(&f, json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }])));
        assert_eq!(v["error"]["code"], -32600);
        let v = body(rpc(&f, json!({ "id": 1, "method": "ping" })));
        assert_eq!(v["error"]["code"], -32600);
        let v = body(rpc(&f, json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" })));
        assert_eq!(v["error"]["code"], -32601);
    }

    #[test]
    fn a_panic_is_an_internal_error() {
        let r = guarded(|| panic!("boom"));
        assert_eq!(r.unwrap_err().0, -32603);
    }

    #[test]
    fn instructions_for_all_repos_and_unknown_context() {
        let f = tracker_fx();
        let mut ctx = f.tracker.context(&f.caller).unwrap();
        ctx.all_repos = true;
        let text = instructions(Some(&ctx));
        assert!(text.contains("«back»") && text.contains("ve todos los repos"), "{text}");
        assert!(instructions(None).contains("Orchestator es el tracker"));
    }
}
```

Run: `cargo test -p orchestator-mcp protocol`
Expected: FAIL (no existen `handle`, `Reply`, …).

- [ ] **Step 5: `protocol.rs`**

Encima de los tests:

```rust
//! JSON-RPC de MCP (solo herramientas), como función pura: petición → respuesta.
use std::panic::{AssertUnwindSafe, catch_unwind};

use orchestator_core::domain::TrackerContext;
use orchestator_core::ports::AgentCaller;
use orchestator_core::services::TrackerService;
use serde_json::{Value, json};

use crate::tools::{self, CallError};

/// Versiones del protocolo que se aceptan; si el cliente pide otra, se responde la última.
pub const KNOWN_VERSIONS: [&str; 3] = ["2025-03-26", "2025-06-18", "2025-11-25"];

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// Respuesta JSON-RPC (HTTP 200).
    Json(Value),
    /// Notificación o respuesta del cliente (HTTP 202, sin cuerpo).
    Accepted,
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

pub fn handle(body: &[u8], caller: &AgentCaller, tracker: &TrackerService) -> Reply {
    let msg: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return Reply::Json(error(Value::Null, -32700, &format!("JSON inválido: {e}"))),
    };
    let Some(obj) = msg.as_object() else {
        return Reply::Json(error(Value::Null, -32600, "se esperaba un objeto JSON-RPC (sin lotes)"));
    };
    let id = obj.get("id").cloned();
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Reply::Json(error(id.unwrap_or(Value::Null), -32600, "falta \"jsonrpc\": \"2.0\""));
    }
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        // Respuesta del cliente a una petición nuestra (nunca hacemos ninguna).
        return if obj.contains_key("result") || obj.contains_key("error") {
            Reply::Accepted
        } else {
            Reply::Json(error(id.unwrap_or(Value::Null), -32600, "falta \"method\""))
        };
    };
    let Some(id) = id else {
        return Reply::Accepted;
    };
    let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => Ok(initialize(&params, caller, tracker)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::catalog() })),
        "tools/call" => call_tool(&params, caller, tracker),
        other => Err((-32601, format!("método desconocido: {other}"))),
    };
    Reply::Json(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => error(id, code, &message),
    })
}

fn initialize(params: &Value, caller: &AgentCaller, tracker: &TrackerService) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|v| KNOWN_VERSIONS.contains(v))
        .unwrap_or(KNOWN_VERSIONS[KNOWN_VERSIONS.len() - 1]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "orchestator", "version": env!("CARGO_PKG_VERSION") },
        "instructions": instructions(tracker.context(caller).ok().as_ref()),
    })
}

fn call_tool(params: &Value, caller: &AgentCaller, tracker: &TrackerService) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "falta \"name\"".to_string()))?;
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    guarded(|| tools::call(tracker, caller, name, args))
}

/// Un pánico dentro de una herramienta no tumba el servidor: es un error interno.
pub(crate) fn guarded(f: impl FnOnce() -> Result<Value, CallError>) -> Result<Value, (i64, String)> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(CallError::UnknownTool(n))) => Err((-32602, format!("herramienta desconocida: {n}"))),
        Ok(Err(CallError::InvalidArgs(m))) => Err((-32602, format!("argumentos inválidos: {m}"))),
        Err(_) => Err((-32603, "error interno de Orchestator".to_string())),
    }
}

/// Texto que Claude Code añade a su prompt de sistema al conectarse.
pub fn instructions(ctx: Option<&TrackerContext>) -> String {
    let project = ctx.map_or("(desconocido)", |c| c.project.name.as_str());
    let mut place = match ctx.and_then(|c| c.session_repo.as_ref()) {
        Some(r) => format!("está en el repo «{}»", r.name),
        None => "trabaja en todo el proyecto".to_string(),
    };
    if ctx.is_some_and(|c| c.all_repos) {
        place.push_str(" y ve todos los repos del proyecto");
    }
    format!(
        "Orchestator es el tracker del proyecto «{project}». Esta sesión {place}. \
         Usa estas herramientas para leer y escribir las tareas, comentarios y documentos \
         del proyecto, en lugar de crear archivos con tickets o specs. No puedes marcar una \
         tarea como hecha: cuando termines, déjala en `review`. No puedes borrar tareas ni documentos."
    )
}
```

Run: `cargo test -p orchestator-mcp`
Expected: PASS.

- [ ] **Step 6: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add Cargo.toml Cargo.lock crates/adapter-mcp/Cargo.toml crates/adapter-mcp/src/lib.rs crates/adapter-mcp/src/tools.rs crates/adapter-mcp/src/protocol.rs
git commit -m "feat(mcp): protocolo JSON-RPC y catálogo de herramientas del tracker

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 8: `adapter-mcp`: servidor HTTP local

**Files:**
- Modify: `Cargo.toml` (workspace), `crates/adapter-mcp/Cargo.toml`, `crates/adapter-mcp/src/lib.rs`
- Create: `crates/adapter-mcp/src/server.rs`

**Interfaces:**
- Consumes: `protocol::handle` (task 7) y `ToolServer`, `AgentCaller` y `ToolGrant` (task 4).
- Produces:
  - `McpServer::start(Arc<TrackerService>) -> std::io::Result<Arc<McpServer>>`.
  - `McpServer::port() -> u16`.
  - `impl ToolServer for McpServer`.
  - `SERVER_NAME = "orchestator"` y `MAX_BODY = 1024 * 1024`.

- [ ] **Step 1: Dependencias**

En `[workspace.dependencies]` del `Cargo.toml` raíz añade `tiny_http = "0.12"`. En `crates/adapter-mcp/Cargo.toml`, en `[dependencies]`, añade `tiny_http.workspace = true` y `uuid.workspace = true`. En `lib.rs`:

```rust
pub mod server;
pub use server::{MAX_BODY, McpServer, SERVER_NAME};
```

- [ ] **Step 2: Tests que fallan**

Crea `crates/adapter-mcp/src/server.rs` solo con los tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::testing::tracker_fx;
    use std::io::Write;
    use std::net::TcpStream;
    use std::time::Duration;

    const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;

    /// Petición HTTP/1.1 cruda; devuelve (estado, cuerpo).
    fn http(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let status = out.split_whitespace().nth(1).unwrap().parse().unwrap();
        let body = out.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
        (status, body)
    }

    #[test]
    fn a_granted_token_reaches_the_tracker_until_revoked() {
        let f = tracker_fx();
        let server = McpServer::start(f.tracker.clone()).unwrap();
        let grant = server.grant(f.caller.clone()).unwrap();
        assert_eq!(grant.name, "orchestator");
        assert_eq!(grant.url, format!("http://127.0.0.1:{}/mcp", server.port()));
        let auth = format!("Bearer {}", grant.token);
        let (status, body) = http(server.port(), "POST", "/mcp", &[("Authorization", &auth)], INIT);
        assert_eq!(status, 200);
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert_eq!(http(server.port(), "POST", "/mcp", &[("Authorization", &auth)], note).0, 202);
        server.revoke(&f.caller.session_id);
        let (status, body) = http(server.port(), "POST", "/mcp", &[("Authorization", &auth)], INIT);
        assert_eq!((status, body.as_str()), (401, r#"{"error":"token inválido"}"#));
    }

    #[test]
    fn rejects_wrong_path_method_origin_and_token() {
        let f = tracker_fx();
        let server = McpServer::start(f.tracker.clone()).unwrap();
        let grant = server.grant(f.caller.clone()).unwrap();
        let auth = format!("Bearer {}", grant.token);
        let port = server.port();
        assert_eq!(http(port, "POST", "/otra", &[("Authorization", &auth)], INIT).0, 404);
        assert_eq!(http(port, "GET", "/mcp", &[("Authorization", &auth)], "").0, 405);
        let evil = [("Authorization", auth.as_str()), ("Origin", "http://evil.example")];
        assert_eq!(http(port, "POST", "/mcp", &evil, INIT).0, 403);
        let local = format!("http://localhost:{port}");
        let ok = [("Authorization", auth.as_str()), ("Origin", local.as_str())];
        assert_eq!(http(port, "POST", "/mcp", &ok, INIT).0, 200);
        assert_eq!(http(port, "POST", "/mcp", &[], INIT).0, 401);
        assert_eq!(http(port, "POST", "/mcp", &[("Authorization", "Bearer otro")], INIT).0, 401);
    }

    #[test]
    fn the_gate_checks_size_and_ignores_the_query() {
        let f = tracker_fx();
        let tokens: Tokens = Mutex::default();
        tokens.lock().unwrap().insert("t".into(), f.caller.clone());
        assert_eq!(
            gate(&Method::Post, "/mcp", None, Some("Bearer t"), Some(MAX_BODY + 1), 1, &tokens),
            Gate::Reject(413, "cuerpo demasiado grande")
        );
        assert_eq!(
            gate(&Method::Post, "/mcp?x=1", None, Some("Bearer t"), Some(10), 1, &tokens),
            Gate::Pass(f.caller.clone())
        );
    }

    #[test]
    fn every_grant_gets_its_own_token() {
        let f = tracker_fx();
        let server = McpServer::start(f.tracker.clone()).unwrap();
        let a = server.grant(f.caller.clone()).unwrap();
        let b = server.grant(f.caller.clone()).unwrap();
        assert_ne!(a.token, b.token);
        server.revoke(&f.caller.session_id);
        assert!(server.tokens.lock().unwrap().is_empty());
    }
}
```

Run: `cargo test -p orchestator-mcp server`
Expected: FAIL (no existe `McpServer`).

- [ ] **Step 3: `server.rs`**

Encima de los tests:

```rust
//! Servidor HTTP local (solo 127.0.0.1) del MCP. Cada sesión entra con su token.
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};

use orchestator_core::CoreResult;
use orchestator_core::domain::SessionId;
use orchestator_core::ports::{AgentCaller, ToolGrant, ToolServer};
use orchestator_core::services::TrackerService;
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::protocol::{self, Reply};

pub const SERVER_NAME: &str = "orchestator";
pub const MAX_BODY: usize = 1024 * 1024;

type Tokens = Mutex<HashMap<String, AgentCaller>>;

pub struct McpServer {
    port: u16,
    tokens: Arc<Tokens>,
    http: Arc<Server>,
}

impl McpServer {
    /// Escucha en `127.0.0.1:<puerto libre>` desde el hilo `mcp-server`.
    pub fn start(tracker: Arc<TrackerService>) -> std::io::Result<Arc<Self>> {
        let http = Server::http("127.0.0.1:0").map_err(std::io::Error::other)?;
        let port = http
            .server_addr()
            .to_ip()
            .map(|a| a.port())
            .ok_or_else(|| std::io::Error::other("el servidor MCP no tiene puerto TCP"))?;
        let http = Arc::new(http);
        let tokens: Arc<Tokens> = Arc::default();
        {
            let http = http.clone();
            let tokens = tokens.clone();
            std::thread::Builder::new()
                .name("mcp-server".into())
                .spawn(move || {
                    for request in http.incoming_requests() {
                        serve(request, port, &tokens, &tracker);
                    }
                })?;
        }
        Ok(Arc::new(Self { port, tokens, http }))
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        // Termina el bucle de `incoming_requests` del hilo.
        self.http.unblock();
    }
}

impl ToolServer for McpServer {
    fn grant(&self, caller: AgentCaller) -> CoreResult<ToolGrant> {
        let token = uuid::Uuid::new_v4().simple().to_string();
        self.tokens.lock().unwrap().insert(token.clone(), caller);
        Ok(ToolGrant {
            name: SERVER_NAME.into(),
            url: format!("http://127.0.0.1:{}/mcp", self.port),
            token,
        })
    }

    fn revoke(&self, session_id: &SessionId) {
        self.tokens
            .lock()
            .unwrap()
            .retain(|_, c| c.session_id != *session_id);
    }
}

/// Resultado de mirar ruta, método, origen, token y tamaño, sin leer el cuerpo.
#[derive(Debug, PartialEq)]
enum Gate {
    Pass(AgentCaller),
    Reject(u16, &'static str),
}

fn gate(
    method: &Method,
    url: &str,
    origin: Option<&str>,
    auth: Option<&str>,
    body_len: Option<usize>,
    port: u16,
    tokens: &Tokens,
) -> Gate {
    let path = url.split('?').next().unwrap_or_default();
    if path != "/mcp" {
        return Gate::Reject(404, "no encontrado");
    }
    if *method != Method::Post {
        return Gate::Reject(405, "método no permitido");
    }
    if let Some(o) = origin
        && o != format!("http://127.0.0.1:{port}")
        && o != format!("http://localhost:{port}")
    {
        return Gate::Reject(403, "origen no permitido");
    }
    let token = auth.and_then(|a| a.strip_prefix("Bearer ")).map(str::trim);
    let Some(caller) = token.and_then(|t| tokens.lock().unwrap().get(t).cloned()) else {
        return Gate::Reject(401, "token inválido");
    };
    if body_len.is_some_and(|n| n > MAX_BODY) {
        return Gate::Reject(413, "cuerpo demasiado grande");
    }
    Gate::Pass(caller)
}

fn json_response(status: u16, body: &Value) -> Response<Cursor<Vec<u8>>> {
    Response::from_data(body.to_string().into_bytes())
        .with_status_code(status)
        .with_header(
            Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
                .expect("cabecera válida"),
        )
}

fn reject(status: u16, message: &str) -> Response<Cursor<Vec<u8>>> {
    json_response(status, &json!({ "error": message }))
}

fn serve(mut request: Request, port: u16, tokens: &Tokens, tracker: &TrackerService) {
    let header = |name: &str| {
        request
            .headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str().to_string())
    };
    let (origin, auth) = (header("Origin"), header("Authorization"));
    let checked = gate(
        request.method(),
        request.url(),
        origin.as_deref(),
        auth.as_deref(),
        request.body_length(),
        port,
        tokens,
    );
    let response = match checked {
        Gate::Reject(status, message) => reject(status, message),
        Gate::Pass(caller) => {
            let mut body = Vec::new();
            match request
                .as_reader()
                .take(MAX_BODY as u64 + 1)
                .read_to_end(&mut body)
            {
                Err(_) => reject(400, "no se pudo leer el cuerpo"),
                Ok(_) if body.len() > MAX_BODY => reject(413, "cuerpo demasiado grande"),
                Ok(_) => match protocol::handle(&body, &caller, tracker) {
                    Reply::Json(v) => json_response(200, &v),
                    Reply::Accepted => Response::from_data(Vec::new()).with_status_code(202),
                },
            }
        }
    };
    if let Err(e) = request.respond(response) {
        eprintln!("mcp: no se pudo responder: {e}");
    }
}
```

Si la API de `tiny_http` 0.12 no coincide (por ejemplo, `server_addr().to_ip()`), consulta `cargo doc -p tiny_http --open`. La alternativa es abrir antes un `std::net::TcpListener` en `127.0.0.1:0`, tomar el puerto de `local_addr()` y crear el servidor con `Server::from_listener(listener, None)`. No cambies nada más.

Run: `cargo test -p orchestator-mcp`
Expected: PASS.

- [ ] **Step 4: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add Cargo.toml Cargo.lock crates/adapter-mcp/Cargo.toml crates/adapter-mcp/src/lib.rs crates/adapter-mcp/src/server.rs
git commit -m "feat(mcp): servidor HTTP local con un token por sesión

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 9: Claude Code se conecta al MCP

**Files:**
- Modify: `crates/agent-claude-code/src/agent.rs`

**Interfaces:**
- Consumes: `LaunchCtx.tools` y `ToolGrant` (task 4).
- Produces:
  - `ClaudeCodeAgent::with_runtime_dir(PathBuf) -> Self`.
  - `ClaudeCodeAgent::sweep_runtime_dir(&self) -> usize`.
  - `supports_tools()`, que es `true` solo con `runtime_dir`.
  - `cleanup(session_id)`, que borra `<dir>/<session_id>.json`.

- [ ] **Step 1: Tests que fallan**

En `mod tests` de `crates/agent-claude-code/src/agent.rs` (`ToolGrant` llega por `use super::*` cuando el step 2 lo importe arriba):

```rust
    fn grant() -> ToolGrant {
        ToolGrant {
            name: "orchestator".into(),
            url: "http://127.0.0.1:4567/mcp".into(),
            token: "tok".into(),
        }
    }

    #[test]
    fn tools_write_the_config_and_go_before_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("mcp");
        let a = agent(dir.path()).with_runtime_dir(runtime.clone());
        assert!(a.supports_tools());
        let mut ctx = ctx_for(dir.path());
        ctx.tools = Some(grant());
        ctx.initial_prompt = Some("/to-spec".into());
        let spec = a.command(&project_at(dir.path().to_path_buf()), &ctx).unwrap();
        let file = runtime.join(format!("{}.json", ctx.session_id));
        let at = spec.args.iter().position(|x| x == "--mcp-config").unwrap();
        assert_eq!(spec.args[at + 1], file.to_string_lossy());
        assert_eq!(spec.args[at + 2], "--allowedTools");
        assert_eq!(spec.args[at + 3], "mcp__orchestator__*");
        let sid = spec.args.iter().position(|x| x == "--session-id").unwrap();
        assert!(at < sid);
        assert_eq!(spec.args.last().unwrap(), "/to-spec");
        let config: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let server = &config["mcpServers"]["orchestator"];
        assert_eq!(server["type"], "http");
        assert_eq!(server["url"], "http://127.0.0.1:4567/mcp");
        assert_eq!(server["headers"]["Authorization"], "Bearer tok");
        a.cleanup(ctx.session_id);
        assert!(!file.exists());
        a.cleanup(ctx.session_id); // sin error si ya no está
    }

    #[test]
    fn without_runtime_dir_there_are_no_tools() {
        let dir = tempfile::tempdir().unwrap();
        let a = agent(dir.path());
        assert!(!a.supports_tools());
        let mut ctx = ctx_for(dir.path());
        ctx.tools = Some(grant());
        let spec = a.command(&project_at(dir.path().to_path_buf()), &ctx).unwrap();
        assert!(!spec.args.contains(&"--mcp-config".to_string()));
    }

    #[test]
    fn an_unwritable_runtime_dir_is_an_agent_error() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("es-un-archivo");
        std::fs::write(&blocker, "").unwrap();
        let a = agent(dir.path()).with_runtime_dir(blocker.join("mcp"));
        let mut ctx = ctx_for(dir.path());
        ctx.tools = Some(grant());
        match a.command(&project_at(dir.path().to_path_buf()), &ctx) {
            Err(CoreError::Agent(m)) => assert!(m.starts_with("no se pudo preparar el MCP"), "{m}"),
            other => panic!("se esperaba un error de agente: {other:?}"),
        }
    }

    #[test]
    fn sweep_removes_only_json_files() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("mcp");
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(runtime.join("a.json"), "{}").unwrap();
        std::fs::write(runtime.join("b.json"), "{}").unwrap();
        std::fs::write(runtime.join("nota.txt"), "x").unwrap();
        let a = agent(dir.path()).with_runtime_dir(runtime.clone());
        assert_eq!(a.sweep_runtime_dir(), 2);
        assert!(runtime.join("nota.txt").exists());
        assert_eq!(agent(dir.path()).sweep_runtime_dir(), 0);
    }
```

En `identity_and_resume_support`, añade `assert!(!a.supports_tools());`.

Run: `cargo test -p orchestator-agent-claude-code`
Expected: FAIL (no existen `with_runtime_dir` ni `sweep_runtime_dir`).

- [ ] **Step 2: Implementación**

En `crates/agent-claude-code/src/agent.rs`:
- Imports: añade `ToolGrant` a los de `orchestator_core::ports`.
- `ClaudeCodeAgent` gana el campo:

```rust
    /// Carpeta de la configuración del MCP de cada sesión. Sin ella, no hay herramientas.
    runtime_dir: Option<PathBuf>,
```

  (`runtime_dir: None` en `new`).
- Métodos nuevos en `impl ClaudeCodeAgent`:

```rust
    /// Carpeta donde escribir `<sesión>.json` con el MCP de Orchestator.
    pub fn with_runtime_dir(mut self, dir: PathBuf) -> Self {
        self.runtime_dir = Some(dir);
        self
    }

    fn config_path(&self, session_id: SessionId) -> Option<PathBuf> {
        self.runtime_dir
            .as_ref()
            .map(|d| d.join(format!("{session_id}.json")))
    }

    /// Borra las configuraciones de una ejecución anterior (las sesiones no
    /// sobreviven a la app). Devuelve cuántas borró.
    pub fn sweep_runtime_dir(&self) -> usize {
        let Some(dir) = &self.runtime_dir else {
            return 0;
        };
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter(|p| std::fs::remove_file(p).is_ok())
            .count()
    }

    /// Escribe la configuración del MCP de la sesión; None sin `runtime_dir`.
    fn write_mcp_config(&self, session_id: SessionId, grant: &ToolGrant) -> CoreResult<Option<PathBuf>> {
        let Some(path) = self.config_path(session_id) else {
            return Ok(None);
        };
        let mut servers = serde_json::Map::new();
        servers.insert(
            grant.name.clone(),
            serde_json::json!({
                "type": "http",
                "url": grant.url,
                "headers": { "Authorization": format!("Bearer {}", grant.token) },
            }),
        );
        let config = serde_json::json!({ "mcpServers": servers });
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, serde_json::to_vec_pretty(&config)?)
        };
        write().map_err(|e| CoreError::Agent(format!("no se pudo preparar el MCP: {e}")))?;
        Ok(Some(path))
    }
```

- En `command`, tras el bucle de `--add-dir` y antes de `--session-id`:

```rust
        // `--mcp-config` y `--allowedTools` también son variádicos: antes de `--session-id`.
        if let Some(grant) = &ctx.tools
            && let Some(path) = self.write_mcp_config(ctx.session_id, grant)?
        {
            args.extend([
                "--mcp-config".to_string(),
                path.to_string_lossy().into_owned(),
                "--allowedTools".into(),
                format!("mcp__{}__*", grant.name),
            ]);
        }
```

- En `impl AgentAdapter for ClaudeCodeAgent`:

```rust
    fn supports_tools(&self) -> bool {
        self.runtime_dir.is_some()
    }

    fn cleanup(&self, session_id: SessionId) {
        if let Some(path) = self.config_path(session_id) {
            let _ = std::fs::remove_file(path);
        }
    }
```

`serde_json::to_vec_pretty` devuelve `serde_json::Error`, que se convierte en `std::io::Error` con `?` (`impl From<serde_json::Error> for io::Error`).

Run: `cargo test -p orchestator-agent-claude-code`
Expected: PASS.

- [ ] **Step 3: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/agent-claude-code/src/agent.rs
git commit -m "feat(agents): Claude Code recibe el MCP de Orchestator con --mcp-config

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 10: Cableado en la app

**Files:**
- Modify: `app/src-tauri/Cargo.toml`, `app/src-tauri/src/state.rs`, `app/src-tauri/src/commands.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/usage_events.rs`

**Interfaces:**
- Consumes: `McpServer::start` (task 8), `DocService` (task 3), `TrackerService` (tasks 5–6) y `ClaudeCodeAgent::with_runtime_dir`/`sweep_runtime_dir` (task 9).
- Produces:
  - `AppState.tasks: Arc<TaskService>` y `AppState.docs: Arc<DocService>`.
  - La constante `MCP_DIR = "mcp"`.
  - Los comandos `task_comments`, `task_comment_add`, `project_docs`, `doc_get` y `doc_delete`.
  - El evento de Tauri `docs://changed` con `{ projectId }`.

- [ ] **Step 1: Tests que fallan**

En `app/src-tauri/src/usage_events.rs`, `mod tests`:

```rust
    #[test]
    fn docs_changed_is_forwarded_on_its_own_channel() {
        let pid = ProjectId::new();
        let ev = DomainEvent::DocsChanged { project_id: pid };
        assert!(usage_event(&ev).is_none() && tasks_event(&ev).is_none() && steps_event(&ev).is_none());
        let payload = docs_event(&ev).unwrap();
        assert_eq!(payload.project_id, pid);
        assert!(serde_json::to_value(&payload).unwrap().get("projectId").is_some());
        assert!(docs_event(&DomainEvent::TasksChanged { project_id: pid }).is_none());
    }
```

En `app/src-tauri/src/state.rs`, `mod tests`, al final de `init_creates_db_pricing_and_registers_agents`:

```rust
        assert!(state.agents.get("claude-code").unwrap().supports_tools());
        assert!(state.docs.list(&p.id).unwrap().is_empty());
```

Y un test nuevo:

```rust
    #[test]
    fn init_sweeps_stale_mcp_configs() {
        let dir = tempfile::tempdir().unwrap();
        let mcp = dir.path().join(MCP_DIR);
        std::fs::create_dir_all(&mcp).unwrap();
        std::fs::write(mcp.join("vieja.json"), "{}").unwrap();
        let _state = AppState::init(dir.path()).unwrap();
        assert!(!mcp.join("vieja.json").exists());
    }
```

Run: `cargo test -p orchestator-app`
Expected: FAIL.

- [ ] **Step 2: Dependencia y estado**

En `app/src-tauri/Cargo.toml`, en `[dependencies]`, añade `orchestator-mcp.workspace = true`.

En `app/src-tauri/src/state.rs`:
- Imports:
  - `orchestator_mcp::McpServer`.
  - `orchestator_core::ports::ToolServer`.
  - Los servicios `DocDeps`, `DocService`, `TrackerDeps` y `TrackerService`.
  - `SqliteDocRepo`.
- Constante: `pub const MCP_DIR: &str = "mcp";`.
- `AppState` cambia `pub tasks: TaskService,` por `pub tasks: Arc<TaskService>,` y gana `pub docs: Arc<DocService>,`.
- En `init`:
  - Junto a `comment_repo`, añade `let doc_repo = Arc::new(SqliteDocRepo::new(db.clone()));`.
  - Tras crear `steps` (el `StepService`), construye tareas, documentos, tracker y servidor:

```rust
        let tasks = Arc::new(TaskService::new(TaskDeps {
            projects: project_repo.clone(),
            milestones: milestone_repo,
            tasks: task_repo.clone(),
            comments: comment_repo,
            repos: repo_repo.clone(),
            clock: clock.clone(),
            events: events.clone(),
        }));
        let docs = Arc::new(DocService::new(DocDeps {
            projects: project_repo.clone(),
            docs: doc_repo,
            repos: repo_repo.clone(),
            clock: clock.clone(),
            events: events.clone(),
        }));
        let tracker = Arc::new(TrackerService::new(TrackerDeps {
            tasks: tasks.clone(),
            docs: docs.clone(),
            projects: project_repo.clone(),
            repos: repo_repo.clone(),
            steps: step_repo.clone(),
            clock: clock.clone(),
        }));
        // Sin servidor, la app funciona igual: las sesiones se abren sin herramientas.
        let tool_server: Option<Arc<dyn ToolServer>> = match McpServer::start(tracker) {
            Ok(server) => Some(server),
            Err(e) => {
                eprintln!("servidor MCP no disponible: {e}");
                None
            }
        };
```

  - El registro de Claude Code pasa a:

```rust
        let claude = ClaudeCodeAgent::new(claude_root).with_runtime_dir(data_dir.join(MCP_DIR));
        claude.sweep_runtime_dir();
        agents.register(Arc::new(claude))?;
```

  - En `SessionDeps`: `tool_server,` (sustituye el `None` de la task 4).
  - `RepoDeps` no cambia: sigue moviendo `step_repo`, y el tracker ya tomó su clon antes.
  - En el `Ok(Self { … })`: quita la construcción en línea de `TaskService` y pon `tasks,` y `docs,`.

- [ ] **Step 3: Comandos y evento**

En `app/src-tauri/src/commands.rs`:
- Amplía los imports de dominio con `Author`, `Doc`, `DocId`, `DocSummary` y `TaskComment`.
- Añade:

```rust
#[tauri::command]
pub fn task_comments(
    state: State<'_, AppState>,
    task_id: TaskId,
) -> Result<Vec<TaskComment>, String> {
    state.tasks.comments(&task_id).map_err(err)
}

#[tauri::command]
pub fn task_comment_add(
    state: State<'_, AppState>,
    task_id: TaskId,
    body: String,
) -> Result<TaskComment, String> {
    state
        .tasks
        .add_comment(&task_id, Author::Human, None, &body)
        .map_err(err)
}

#[tauri::command]
pub fn project_docs(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<Vec<DocSummary>, String> {
    state.docs.list(&project_id).map_err(err)
}

#[tauri::command]
pub fn doc_get(state: State<'_, AppState>, id: DocId) -> Result<Doc, String> {
    state.docs.get(&id).map_err(err)
}

#[tauri::command]
pub fn doc_delete(state: State<'_, AppState>, id: DocId) -> Result<(), String> {
    state.docs.delete(&id).map_err(err)
}
```

En `app/src-tauri/src/lib.rs`, en `generate_handler!`, tras `commands::task_dep_remove,`:

```rust
            commands::task_comments,
            commands::task_comment_add,
            commands::project_docs,
            commands::doc_get,
            commands::doc_delete,
```

En `app/src-tauri/src/usage_events.rs`:

```rust
pub const DOCS_EVENT: &str = "docs://changed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocsEvent {
    pub project_id: ProjectId,
}

pub fn docs_event(event: &DomainEvent) -> Option<DocsEvent> {
    match event {
        DomainEvent::DocsChanged { project_id } => Some(DocsEvent {
            project_id: *project_id,
        }),
        _ => None,
    }
}
```

En `forward`, tras el bloque de `steps_event`:

```rust
        if let Some(payload) = docs_event(event)
            && let Err(e) = app.emit(DOCS_EVENT, payload)
        {
            eprintln!("no se pudo emitir {DOCS_EVENT}: {e}");
        }
```

Actualiza el comentario de `forward` para que mencione `DocsChanged` como `docs://changed`.

Run: `cargo test -p orchestator-app`
Expected: PASS.

- [ ] **Step 4: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add Cargo.lock app/src-tauri/Cargo.toml app/src-tauri/src/state.rs app/src-tauri/src/commands.rs app/src-tauri/src/lib.rs app/src-tauri/src/usage_events.rs
git commit -m "feat(app): servidor MCP al arrancar, comandos de comentarios y documentos

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 11: UI: comentarios y origen de las tareas

**Files:**
- Modify: `app/src/types.ts`, `app/src/api.ts`, `app/src/App.tsx`, `app/src/tasks.test.ts`, `app/src/styles.css`
- Create: `app/src/docs.ts`, `app/src/docs.test.ts`, `app/src/components/tasks/TaskComments.tsx`
- Modify: `app/src/components/tasks/TaskRow.tsx`, `app/src/components/tasks/TaskEditor.tsx`

**Interfaces:**
- Consumes: los comandos de la task 10.
- Produces:
  - Tipos: `TaskOrigin`, `Author`, `TaskComment`, `DocSummary`, `Doc` y `DocsEvent`.
  - `api`: `taskComments`, `addTaskComment`, `projectDocs`, `getDoc` y `deleteDoc`; además, `onDocsChanged` y `DOCS_EVENT`.
  - En `docs.ts`: `relativeTime(iso, now)` y `originText(origin, createdAt, fmt?)`.

- [ ] **Step 1: Tests de lógica pura que fallan**

Crea `app/src/docs.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import { originText, relativeTime } from "./docs";

describe("docs", () => {
  const now = new Date("2026-11-12T12:00:00Z");

  it("tiempo relativo", () => {
    expect(relativeTime("2026-11-12T11:59:30Z", now)).toBe("hace un momento");
    expect(relativeTime("2026-11-12T12:00:30Z", now)).toBe("hace un momento");
    expect(relativeTime("2026-11-12T11:55:00Z", now)).toBe("hace 5 min");
    expect(relativeTime("2026-11-12T09:00:00Z", now)).toBe("hace 3 h");
    expect(relativeTime("2026-11-10T12:00:00Z", now)).toBe("hace 2 d");
    expect(relativeTime("2026-09-01T08:00:00Z", now)).toBe("2026-09-01");
  });

  it("texto de origen", () => {
    const fmt = () => "12/11 18:30";
    expect(originText("agent", "2026-11-12T17:30:00Z", fmt)).toBe("Creada por un agente · 12/11 18:30");
    expect(originText("manual", "2026-11-12T17:30:00Z", fmt)).toBeNull();
  });
});
```

Run: `pnpm -C app test`
Expected: FAIL (no existe `./docs`).

- [ ] **Step 2: Tipos, `docs.ts` y API**

En `app/src/types.ts`:
- Tras `export type Assignee = …;`, añade `export type TaskOrigin = "manual" | "agent";`.
- Al final de `interface Task`:

```ts
  origin: TaskOrigin;
  /** Sesión del agente que la creó. */
  createdBySession: string | null;
```

- Al final de `interface TaskView`: `commentCount: number;`.
- Al final del archivo:

```ts
export type Author = "human" | "agent";
export interface TaskComment {
  id: string;
  taskId: string;
  author: Author;
  sessionId: string | null;
  body: string;
  createdAt: string;
}
export interface DocSummary {
  id: string;
  /** null = todo el proyecto. */
  repoId: string | null;
  title: string;
  /** Sesión que lo creó; null = una persona. */
  sessionId: string | null;
  updatedAt: string;
}
export interface Doc extends DocSummary {
  projectId: string;
  body: string;
  createdAt: string;
}
export interface DocsEvent {
  projectId: string;
}
```

En `app/src/tasks.test.ts`, la fábrica `task(…)` añade `origin: "manual", createdBySession: null, commentCount: 0,`.

Crea `app/src/docs.ts`:

```ts
import type { TaskOrigin } from "./types";

/** "hace un momento", "hace 5 min", "hace 3 h", "hace 2 d" o, desde 30 días, la fecha (AAAA-MM-DD). */
export function relativeTime(iso: string, now: Date): string {
  const secs = Math.floor((now.getTime() - new Date(iso).getTime()) / 1000);
  if (secs < 60) return "hace un momento";
  const mins = Math.floor(secs / 60);
  if (mins < 60) return `hace ${mins} min`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `hace ${hours} h`;
  const days = Math.floor(hours / 24);
  if (days < 30) return `hace ${days} d`;
  return iso.slice(0, 10);
}

/** Línea bajo el título de una tarea creada por un agente; null si la creó una persona. */
export function originText(
  origin: TaskOrigin,
  createdAt: string,
  fmt: (d: Date) => string = (d) => d.toLocaleString(),
): string | null {
  return origin === "agent" ? `Creada por un agente · ${fmt(new Date(createdAt))}` : null;
}
```

En `app/src/api.ts`:
- Importa `Doc`, `DocSummary`, `DocsEvent` y `TaskComment`.
- Tras `STEPS_EVENT`, añade `export const DOCS_EVENT = "docs://changed";`.
- En `api`, tras `removeDep`:

```ts
  taskComments: (taskId: string) => invoke<TaskComment[]>("task_comments", { taskId }),
  addTaskComment: (taskId: string, body: string) => invoke<TaskComment>("task_comment_add", { taskId, body }),
  projectDocs: (projectId: string) => invoke<DocSummary[]>("project_docs", { projectId }),
  getDoc: (id: string) => invoke<Doc>("doc_get", { id }),
  deleteDoc: (id: string) => invoke<void>("doc_delete", { id }),
```

- Al final:

```ts
export function onDocsChanged(handler: (e: DocsEvent) => void): Promise<UnlistenFn> {
  return listen<DocsEvent>(DOCS_EVENT, (event) => handler(event.payload));
}
```

En `app/src/App.tsx`:
- Importa `onDocsChanged`.
- En el efecto de `onTasksChanged`, añade `qc.invalidateQueries({ queryKey: ["comments"] });`. Su comentario pasa a "Cambios de tareas y comentarios (desde la UI o desde agentes)."
- Tras el efecto de `onStepsChanged`:

```tsx
  // Documentos creados o cambiados (normalmente por agentes, vía MCP).
  useEffect(() => {
    const unlisten = onDocsChanged((e) => {
      qc.invalidateQueries({ queryKey: ["docs", e.projectId] });
      qc.invalidateQueries({ queryKey: ["doc"] });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [qc]);
```

Run: `pnpm -C app test`
Expected: PASS.

- [ ] **Step 3: Componentes**

Crea `app/src/components/tasks/TaskComments.tsx`:

```tsx
import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../../api";

export function TaskComments({ taskId }: { taskId: string }) {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ["comments", taskId], queryFn: () => api.taskComments(taskId) });
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);

  const add = async () => {
    setError(null);
    try {
      await api.addTaskComment(taskId, draft);
      setDraft("");
    } catch (e) {
      setError(String(e));
    } finally {
      qc.invalidateQueries({ queryKey: ["comments", taskId] });
    }
  };

  return (
    <div className="comments">
      <strong>Comentarios</strong>
      {q.error && <p className="error">{String(q.error)}</p>}
      {q.data && q.data.length === 0 && <p className="muted">Sin comentarios.</p>}
      <ul>
        {(q.data ?? []).map((c) => (
          <li key={c.id} className="comment">
            <span title={c.author === "agent" ? `Agente · sesión ${c.sessionId ?? "?"}` : "Persona"}>
              {c.author === "agent" ? "🤖" : "👤"}
            </span>{" "}
            <span className="muted">{new Date(c.createdAt).toLocaleString()}</span>
            <div className="comment-body">{c.body}</div>
          </li>
        ))}
      </ul>
      <textarea
        rows={2}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        placeholder="Escribe un comentario…"
        aria-label="Nuevo comentario"
      />
      <div className="row">
        <button onClick={add} disabled={draft.trim() === ""}>Comentar</button>
        {error && <span className="error">{error}</span>}
      </div>
    </div>
  );
}
```

En `app/src/components/tasks/TaskEditor.tsx`:
- Importa `originText` de `../../docs` y `TaskComments` de `./TaskComments`.
- Tras `const archivedRepo = …;`, añade `const origin = originText(task.origin, task.createdAt);`.
- Justo después del `<input … aria-label="Título" />`:

```tsx
      {origin && <span className="muted origin" title={`Sesión ${task.createdBySession ?? "?"}`}>{origin}</span>}
```

- Tras el `</div>` que cierra `<div className="deps">`: `<TaskComments taskId={task.id} />`.

En `app/src/components/tasks/TaskRow.tsx`, tras el chip del repo:

```tsx
        {task.commentCount > 0 && (
          <span className="chip" title={`${task.commentCount} comentario(s)`}>💬 {task.commentCount}</span>
        )}
```

Al final de `app/src/styles.css`:

```css
.comments ul { list-style: none; margin: 4px 0; padding: 0; }
.comment { padding: 4px 0; border-bottom: 1px solid var(--border); }
.comment-body { white-space: pre-wrap; }
.origin { font-size: 12px; }
```

- [ ] **Step 4: Verificación y commit**

```bash
pnpm -C app test && pnpm -C app build && cargo test --workspace
git add app/src/types.ts app/src/api.ts app/src/App.tsx app/src/tasks.test.ts app/src/docs.ts app/src/docs.test.ts app/src/styles.css app/src/components/tasks/TaskComments.tsx app/src/components/tasks/TaskEditor.tsx app/src/components/tasks/TaskRow.tsx
git commit -m "feat(ui): comentarios en tareas y origen de las creadas por agentes

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 12: UI: subpestaña Documentos

**Files:**
- Create: `app/src/components/docs/DocsPanel.tsx`
- Modify: `app/src/docs.ts`, `app/src/docs.test.ts`, `app/src/components/ProjectView.tsx`, `app/src/styles.css`

**Interfaces:**
- Consumes: `api.projectDocs`, `api.getDoc` y `api.deleteDoc` (task 11) y `relativeTime` (task 11). De `repos.ts`: `activeRepos`, `multiRepo` y `repoName`.
- Produces: `docRepoLabel(repos, repoId) -> string | null` y `DocsPanel({ project })`.

- [ ] **Step 1: Test que falla**

En `app/src/docs.test.ts`, importa `docRepoLabel` y `RepoDto`, y añade:

```ts
  it("etiqueta del repo de un documento", () => {
    const repo = (id: string, position: number, archived = false): RepoDto => ({
      id, projectId: "p", name: id, path: `E:\\${id}`, position, archived, exists: true,
    });
    const two = [repo("back", 0), repo("front", 1), repo("old", 2, true)];
    expect(docRepoLabel(two, null)).toBeNull();
    expect(docRepoLabel(two, "front")).toBe("front");
    expect(docRepoLabel(two, "old")).toBe("old (archivado)");
    expect(docRepoLabel([repo("back", 0)], "back")).toBeNull();
  });
```

Run: `pnpm -C app test`
Expected: FAIL.

- [ ] **Step 2: `docRepoLabel`**

En `app/src/docs.ts`:

```ts
import { activeRepos, multiRepo, repoName } from "./repos";
import type { RepoDto, TaskOrigin } from "./types";

/** Repo de un documento para la lista: solo con varios repos; "(archivado)" si ya no está activo. */
export function docRepoLabel(repos: RepoDto[], repoId: string | null): string | null {
  if (repoId === null || !multiRepo(repos)) return null;
  const archived = !activeRepos(repos).some((r) => r.id === repoId);
  return `${repoName(repos, repoId)}${archived ? " (archivado)" : ""}`;
}
```

(El import de `TaskOrigin` sustituye al que ya tenía el archivo.)

Run: `pnpm -C app test`
Expected: PASS.

- [ ] **Step 3: `DocsPanel` y subpestaña**

Crea `app/src/components/docs/DocsPanel.tsx`:

```tsx
import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../../api";
import { docRepoLabel, relativeTime } from "../../docs";
import type { DocSummary, ProjectDto } from "../../types";

export function DocsPanel({ project }: { project: ProjectDto }) {
  const q = useQuery({ queryKey: ["docs", project.id], queryFn: () => api.projectDocs(project.id) });
  const [open, setOpen] = useState<string | null>(null);

  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  if (q.data.length === 0) {
    return (
      <p className="muted">
        Aún no hay documentos. Los agentes los crean con la herramienta <code>create_doc</code>.
      </p>
    );
  }
  const now = new Date();
  return (
    <ul className="docs-panel">
      {q.data.map((d) => (
        <DocRow
          key={d.id}
          doc={d}
          project={project}
          now={now}
          open={open === d.id}
          onToggle={() => setOpen(open === d.id ? null : d.id)}
        />
      ))}
    </ul>
  );
}

interface RowProps {
  doc: DocSummary;
  project: ProjectDto;
  now: Date;
  open: boolean;
  onToggle: () => void;
}

function DocRow({ doc, project, now, open, onToggle }: RowProps) {
  const qc = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const label = docRepoLabel(project.repos, doc.repoId);

  const remove = async () => {
    if (!confirm(`¿Borrar el documento «${doc.title}»?`)) return;
    setError(null);
    try {
      await api.deleteDoc(doc.id);
    } catch (e) {
      setError(String(e));
    } finally {
      qc.invalidateQueries({ queryKey: ["docs", project.id] });
    }
  };

  return (
    <li className="doc-row">
      <div className="row">
        <button className="link" aria-expanded={open} onClick={onToggle}>
          {open ? "▾" : "▸"} {doc.title}
        </button>
        {doc.sessionId && <span title={`Creado por un agente · sesión ${doc.sessionId}`}>🤖</span>}
        {label && <span className="chip">{label}</span>}
        <span className="muted">actualizado {relativeTime(doc.updatedAt, now)}</span>
        <span className="spacer" />
        <button onClick={remove}>Borrar</button>
      </div>
      {error && <p className="error">{error}</p>}
      {open && <DocBody id={doc.id} />}
    </li>
  );
}

function DocBody({ id }: { id: string }) {
  const q = useQuery({ queryKey: ["doc", id], queryFn: () => api.getDoc(id) });
  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  return <pre className="doc-body">{q.data.body}</pre>;
}
```

En `app/src/components/ProjectView.tsx`:
- Importa `DocsPanel` de `./docs/DocsPanel`.
- La preferencia pasa a `loadPref("project.tab", ["tasks", "pipeline", "docs", "metrics"] as const, "tasks")` y el tipo de `pick` a `"tasks" | "pipeline" | "docs" | "metrics"`.
- En `<nav className="subtabs">`, entre Pipeline y Métricas:

```tsx
        <button role="tab" aria-selected={tab === "docs"} className={tab === "docs" ? "active" : ""} onClick={() => pick("docs")}>Documentos</button>
```

- Tras `{tab === "pipeline" && …}`: `{tab === "docs" && <DocsPanel project={project} />}`.

Al final de `app/src/styles.css`:

```css
.docs-panel { list-style: none; margin: 0; padding: 0; }
.doc-row { padding: 4px 0; border-bottom: 1px solid var(--border); }
pre.doc-body { white-space: pre-wrap; background: var(--panel); border: 1px solid var(--border); border-radius: 6px; padding: 8px; max-height: 480px; overflow: auto; }
```

- [ ] **Step 4: Verificación y commit**

```bash
pnpm -C app test && pnpm -C app build && cargo test --workspace
git add app/src/docs.ts app/src/docs.test.ts app/src/components/docs/DocsPanel.tsx app/src/components/ProjectView.tsx app/src/styles.css
git commit -m "feat(ui): subpestaña Documentos del proyecto

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 13: Documentación y pruebas manuales

**Files:**
- Modify: `docs/next-steps.md`

- [ ] **Step 1: Actualizar `docs/next-steps.md`**

- **Estado inicial:** añade la viñeta "Plan 8c-1 (Orchestator como tracker MCP): en la rama `plan8c1-mcp`, pendiente de merge". Resume en dos o tres líneas: servidor MCP local por HTTP con un token por sesión, 13 herramientas, comentarios y documentos, y la subpestaña Documentos. Añade la ruta de la spec y la del plan.
- **Sección 0:** el siguiente paso pasa a ser "verificar a mano el 8c-1 (pruebas 49–56); merge cuando el usuario lo pida; después, el plan 8c-2 (roles propios), empezando por brainstorming". Añade los desvíos que haya habido respecto al plan.
- **Sección 3:**
  - Parte el antiguo "8c" en dos.
  - **8c-1 (hecho en rama):** con las decisiones del brainstorming: HTTP local con token, `tiny_http`, Hecha solo humano, herramientas preaprobadas, comentarios y documentos, e `instructions` en `initialize`.
  - **8c-2:** el catálogo de roles, `--append-system-prompt`, retirar el plugin y el paso `setup`, y la migración de los pasos.
  - Quita "Queda por decidir en el brainstorming: transporte stdio…", que ya está decidido.
- **Sección 1:** añade:

```markdown
Pruebas del plan 8c-1 (pendientes). Antes, copia `orchestator.db` (la migración 011 no tiene vuelta atrás):
49. Abrir Claude Code en un proyecto: `/mcp` muestra `orchestator` conectado. Anotar si pide aprobación.
50. "Lista mis tareas" devuelve las del proyecto sin pedir permiso por la herramienta.
51. "Crea una tarea X que dependa de Y en el repo front": aparece al momento en Tareas, con 🔒 y "Creada por un agente".
52. "Marca X como hecha" se rechaza con "Solo una persona puede marcar una tarea como hecha…"; "déjala en review" funciona.
53. Comentar desde el agente y desde la UI: los dos salen en orden con su icono y el contador 💬 de la fila.
54. "Escribe la spec como documento": aparece en Documentos; "actualízala" cambia el texto; Borrar pide confirmación.
55. Cerrar la sesión borra su archivo de `<datos>/mcp/`. Una sesión de otro proyecto no ve las tareas del primero.
56. Una Shell no tiene archivo ni token; la consola no muestra errores ni violaciones de CSP.
```

- **Nota de entorno:** "La base de datos de desarrollo pasará a la migración 011 al abrir la app desde la rama `plan8c1-mcp`; haz copia de `orchestator.db` antes de probar".

- [ ] **Step 2: Verificación final completa**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check && pnpm -C app test && pnpm -C app build
```

Expected: todo PASS.

- [ ] **Step 3: Commit**

```bash
git add docs/next-steps.md
git commit -m "docs: next-steps con el plan 8c-1 en rama y sus pruebas manuales

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```
