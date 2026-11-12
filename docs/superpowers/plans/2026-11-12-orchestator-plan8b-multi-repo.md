# Orchestator — Plan 8b: Varios repositorios por proyecto — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Que un proyecto tenga varios repos (nombre + ruta absoluta cada uno). Cada sesión se abre en un repo; el trabajo de todo el proyecto se abre en el primero con `--add-dir` de los demás; git suma los repos y permite filtrar por uno; tareas y pasos pueden apuntar a un repo.

**Architecture:**
- `core`: entidad `Repo` (`domain/repo.rs`), puerto `RepoRepo`, `RepoService` (alta, renombrar, ordenar, archivar, recuperar) y helpers `session_repo`/`visible_repos`. `Project` pierde `path` y gana `agents_see_all_repos`. `Session` gana `repo_id` y `all_repos`; `Task` y `Step`, `repo_id`.
- Agentes: `LaunchCtx` lleva `cwd` y `extra_dirs`; `TelemetryCtx`, `cwd`; `has_conversation` recibe un `cwd`. Ningún agente lee rutas de `Project`.
- `SessionService` resuelve el repo de cada lanzamiento; `GitService` y `ToolService` resuelven rutas por sesión.
- SQLite: migración `009` (tabla `repos`, columnas nuevas y relleno en Rust) y `010` (borra `projects.path`). El migrador acepta pasos en Rust.
- App: comandos de repos, `ProjectDto.repos`, bloque Repos en la vista de proyecto y selectores de repo en terminal, tareas, pasos y git.

**Tech Stack:** Rust 2024 (workspace), rusqlite 0.41 (bundled), chrono, serde/serde_json, uuid, Tauri 2, React 19 + TS + TanStack Query, vitest.

**Spec:** `docs/superpowers/specs/2026-11-12-orchestator-plan8b-multi-repo-design.md`

## Global Constraints

- **Dependencias:** `core` no depende de ningún adaptador. No se añaden dependencias externas nuevas (ni Rust ni npm).
- **Reglas de repos:**
  - Nombre recortado y no vacío; por defecto, el último componente de la ruta.
  - Nombre único (sin mayúsculas) entre los repos activos del proyecto.
  - Ruta absoluta.
  - Ninguna ruta igual ni anidada (una dentro de otra) respecto a los repos activos de proyectos no archivados. Dos carpetas hermanas sí.
- **Mensajes de validación exactos** (`CoreError::Validation`):
  - `"el nombre del repo no puede estar vacío"`
  - `"la ruta del repo debe ser absoluta: <ruta>"`
  - `"ya hay un repo llamado '<nombre>' en el proyecto"`
  - `"la ruta <ruta> ya está en el repo '<repo>' del proyecto '<proyecto>'"`
  - `"la ruta <ruta> se solapa con el repo '<repo>' del proyecto '<proyecto>'"`
  - `"no se puede quitar el último repo del proyecto"`
  - `"el repo '<nombre>' tiene <n> terminal(es) abierta(s): ciérralas antes"`
  - `"el repo '<nombre>' está archivado"`
  - `"el repo es de otro proyecto"`
  - `"el proyecto '<nombre>' no tiene repos"`
  - `"la carpeta del repo '<nombre>' no existe: <ruta>"`
  - `"el filtro por repo necesita un proyecto"`
  - `NotFound`: `"repo <id>"`.
- **Resolución del repo al lanzar** (en este orden):
  1. Con `resume_from`: el repo de la sesión original, heredando `all_repos`.
  2. Con `repo_id`: ese repo.
  3. Sin ninguno de los dos: el primer repo activo.
- **`all_repos`** = (`repo_id` vacío **y** `step_id` presente) **o** `project.agents_see_all_repos`. Con `all_repos`, `extra_dirs` = las rutas de los demás repos activos.
- **`--add-dir`:** `ClaudeCodeAgent` emite un `--add-dir <ruta>` por directorio extra que exista. Van **antes** de `--session-id`, porque `--add-dir` es variádico en Claude Code y se tragaría el prompt posicional del final.
- **Fechas:** epoch ms en SQLite (`time::to_ms` / `from_ms`).
- **Textos:** toda la UI en español.
- **Verificación al final de cada task:** siempre `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --all -- --check`; en las tasks de frontend, además `pnpm -C app test` y `pnpm -C app build`.
- **Commits:** terminan con la línea `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Se trabaja en la rama `plan8b-repos` (créala desde `master` antes de la task 1). No hagas push.
- **No toques** `docs/superpowers/specs/2026-11-09-orchestator-plan5-git-activity-design.md`, que tiene cambios sin commit del usuario. Nunca uses `git add -A` ni `git add .`; añade los archivos por nombre.

## Mapa de archivos

| Archivo | Cambio |
|---|---|
| `crates/core/src/domain/ids.rs` | `RepoId` |
| `crates/core/src/domain/repo.rs` (nuevo) | `Repo`, `NewRepo`, `ArchiveImpact`, `default_repo_name`, `same_path`, `paths_overlap` |
| `crates/core/src/domain/{project,session,tasks,steps}.rs` | campos nuevos; `Project` sin `path` (task 9) |
| `crates/core/src/ports/repos.rs` | trait `RepoRepo` |
| `crates/core/src/ports/agent.rs` | `LaunchCtx.cwd/extra_dirs`, `TelemetryCtx.cwd`, `has_conversation(cwd)` |
| `crates/core/src/services/repo_service.rs` (nuevo) | `RepoService`, `LiveSessionCounter`, `check_repo_free`, `session_repo`, `visible_repos` |
| `crates/core/src/services/{session,tool,git,task,step,project}_service.rs` | uso de repos |
| `crates/core/src/testing.rs` | `InMemoryRepoRepo`, `seed_repo`, `FakeVcs` por ruta, `StaticAgent` con `cwd` |
| `crates/adapter-sqlite/src/db.rs` | `enum Migration`, `migrate_to` |
| `crates/adapter-sqlite/src/repos.rs` (nuevo) | `SqliteRepoRepo`, relleno de la 009 |
| `crates/adapter-sqlite/migrations/009_repos.sql`, `010_drop_project_path.sql` (nuevos) | esquema |
| `crates/adapter-sqlite/src/{projects,sessions,tasks,steps}.rs` | columnas nuevas |
| `crates/agent-claude-code/src/agent.rs`, `crates/agent-generic/src/lib.rs` | `ctx.cwd`, `--add-dir` |
| `app/src-tauri/src/{state,commands,lib}.rs` | cableado y comandos de repos |
| `app/src/{types,api}.ts` | tipos y llamadas |
| `app/src/repos.ts` + `repos.test.ts` (nuevos) | lógica pura de repos en la UI |
| `app/src/components/ReposPanel.tsx` (nuevo) | editor de repos |
| `app/src/components/{ProjectView,ProjectForm,MetricsPanel,GitPanel,TerminalPane}.tsx`, `app/src/App.tsx`, `app/src/terminals.ts`, `components/tasks/*`, `components/pipeline/*` | selectores y columnas |
| `docs/next-steps.md` | estado y pruebas manuales |

---

### Task 1: Entidad `Repo` y helpers de rutas

**Files:**
- Modify: `crates/core/src/domain/ids.rs` (añadir `id_type!(RepoId);`)
- Create: `crates/core/src/domain/repo.rs`
- Modify: `crates/core/src/domain/mod.rs`
- Modify: `crates/core/src/services/project_service.rs` (mover `same_path`/`normalize` al dominio)

**Interfaces:**
- Produces:
  - `RepoId` (como `ProjectId`).
  - `Repo { id, project_id, name, path, position, archived }`.
  - `NewRepo { project_id, name, path }`.
  - `Repo::create(input: NewRepo, position: i64) -> CoreResult<Repo>`.
  - `Repo::validate(&self) -> CoreResult<()>`.
  - `ArchiveImpact { open_tasks: usize, open_steps: usize, live_sessions: usize }`.
  - `pub fn default_repo_name(path: &Path) -> String`.
  - `pub fn clean_repo_name(name: &str, path: &Path) -> CoreResult<String>`.
  - `pub fn same_path(a: &Path, b: &Path) -> bool`.
  - `pub fn paths_overlap(a: &Path, b: &Path) -> bool`.
  - Todos se exportan desde `crate::domain`.

- [ ] **Step 1: Crear la rama**

```bash
git switch -c plan8b-repos
```

- [ ] **Step 2: Escribir `domain/repo.rs` con sus tests (fallan al compilar hasta el paso 3)**

```rust
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::{ProjectId, RepoId};
use crate::{CoreError, CoreResult};

/// Repositorio de un proyecto: una carpeta con nombre propio (`back`, `front`…).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub id: RepoId,
    pub project_id: ProjectId,
    pub name: String,
    pub path: PathBuf,
    pub position: i64,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRepo {
    pub project_id: ProjectId,
    /// Vacío = el nombre de la carpeta.
    #[serde(default)]
    pub name: String,
    pub path: PathBuf,
}

/// Lo que se ve afectado al archivar un repo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveImpact {
    pub open_tasks: usize,
    pub open_steps: usize,
    pub live_sessions: usize,
}

impl Repo {
    pub fn create(input: NewRepo, position: i64) -> CoreResult<Self> {
        let repo = Self {
            id: RepoId::new(),
            project_id: input.project_id,
            name: clean_repo_name(&input.name, &input.path)?,
            path: input.path,
            position,
            archived: false,
        };
        repo.validate()?;
        Ok(repo)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation(
                "el nombre del repo no puede estar vacío".into(),
            ));
        }
        if !self.path.is_absolute() {
            return Err(CoreError::Validation(format!(
                "la ruta del repo debe ser absoluta: {}",
                self.path.display()
            )));
        }
        Ok(())
    }
}

/// Nombre recortado; si queda vacío, el de la carpeta.
pub fn clean_repo_name(name: &str, path: &Path) -> CoreResult<String> {
    let name = name.trim();
    let name = if name.is_empty() {
        default_repo_name(path)
    } else {
        name.to_string()
    };
    if name.trim().is_empty() {
        return Err(CoreError::Validation(
            "el nombre del repo no puede estar vacío".into(),
        ));
    }
    Ok(name)
}

/// Último componente de la ruta (`E:\BE Backend` → `BE Backend`), o la ruta entera.
pub fn default_repo_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Igualdad de rutas: sin separadores finales y, en Windows,
/// sin distinguir mayúsculas y tratando `/` como `\`.
pub fn same_path(a: &Path, b: &Path) -> bool {
    normalize(a) == normalize(b)
}

/// Iguales, o una dentro de la otra (por componentes, no por prefijo de texto).
pub fn paths_overlap(a: &Path, b: &Path) -> bool {
    let (a, b) = (normalize(a), normalize(b));
    let sep = if cfg!(windows) { '\\' } else { '/' };
    a == b || a.starts_with(&format!("{b}{sep}")) || b.starts_with(&format!("{a}{sep}"))
}

fn normalize(path: &Path) -> String {
    let text = path.to_string_lossy();
    let trimmed = text.trim_end_matches(['\\', '/']);
    if cfg!(windows) {
        trimmed.replace('/', "\\").to_lowercase()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, path: PathBuf) -> NewRepo {
        NewRepo {
            project_id: ProjectId::new(),
            name: name.into(),
            path,
        }
    }

    #[test]
    fn empty_name_defaults_to_folder() {
        let r = Repo::create(input("  ", std::env::temp_dir().join("back")), 0).unwrap();
        assert_eq!(r.name, "back");
        assert!(!r.archived);
        assert_eq!(r.position, 0);
    }

    #[test]
    fn name_is_trimmed() {
        let r = Repo::create(input(" front ", std::env::temp_dir().join("x")), 3).unwrap();
        assert_eq!(r.name, "front");
        assert_eq!(r.position, 3);
    }

    #[test]
    fn relative_path_rejected() {
        let err = Repo::create(input("x", PathBuf::from("rel/dir")), 0).unwrap_err();
        assert!(matches!(err, CoreError::Validation(m) if m.starts_with("la ruta del repo debe ser absoluta")));
    }

    #[test]
    fn overlap_detects_equal_and_nested_but_not_siblings() {
        let base = std::env::temp_dir().join("mono");
        assert!(paths_overlap(&base, &base));
        assert!(paths_overlap(&base, &base.join("back")));
        assert!(paths_overlap(&base.join("back"), &base));
        assert!(!paths_overlap(&base.join("back"), &base.join("front")));
        // Prefijo de texto que no es carpeta padre.
        assert!(!paths_overlap(&base.join("back"), &base.join("backend")));
    }

    #[cfg(windows)]
    #[test]
    fn overlap_is_case_insensitive_on_windows() {
        assert!(paths_overlap(Path::new(r"E:\Mono"), Path::new(r"e:/mono/back")));
        assert!(same_path(Path::new(r"E:\a\b"), Path::new("e:/a/b/")));
    }

    #[test]
    fn serializes_camel_case() {
        let r = Repo::create(input("b", std::env::temp_dir().join("b")), 0).unwrap();
        let v = serde_json::to_value(&r).unwrap();
        assert!(v.get("projectId").is_some());
    }
}
```

- [ ] **Step 3: Registrar el módulo y el id, y mover `same_path`**
  - En `ids.rs`, añade `id_type!(RepoId);` tras `id_type!(StepId);`.
  - En `domain/mod.rs`, añade `mod repo;` y `pub use repo::*;`.
  - En `services/project_service.rs`, borra `same_path` y `normalize` e importa `crate::domain::same_path`. Mueve sus tests de `same_path` (`same_path_ignores_trailing_separators` y `same_path_is_case_insensitive_on_windows`) al módulo de tests de `repo.rs`.
  - Comprueba que nadie importa `services::same_path`. `agent-claude-code/src/skills.rs` tiene su propio `same_path` privado; déjalo.

```bash
rg -n "services::same_path|services::\{[^}]*same_path" crates app/src-tauri
```

- [ ] **Step 4: Ejecutar los tests**

Run: `cargo test -p orchestator-core repo::`
Expected: PASS (6 tests, 5 fuera de Windows).

- [ ] **Step 5: Verificación global y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/domain/ids.rs crates/core/src/domain/repo.rs crates/core/src/domain/mod.rs crates/core/src/services/project_service.rs
git commit -m "feat(core): entidad Repo y helpers de rutas

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Puerto `RepoRepo`, migrador con pasos en Rust, migración 009 y `SqliteRepoRepo`

**Files:**
- Modify: `crates/core/src/ports/repos.rs`
- Modify: `crates/core/src/testing.rs` (`InMemoryRepoRepo`, `seed_repo`)
- Modify: `crates/adapter-sqlite/src/db.rs`
- Create: `crates/adapter-sqlite/migrations/009_repos.sql`
- Create: `crates/adapter-sqlite/src/repos.rs`
- Modify: `crates/adapter-sqlite/src/lib.rs`
- Create: `crates/adapter-sqlite/tests/repos.rs`

**Interfaces:**
- Consumes: `Repo`, `RepoId`, `default_repo_name` (task 1).
- Produces:
  ```rust
  pub trait RepoRepo: Send + Sync {
      fn insert(&self, repo: &Repo) -> CoreResult<()>;
      /// Todo menos `id` y `project_id`. NotFound si no existe.
      fn update(&self, repo: &Repo) -> CoreResult<()>;
      fn get(&self, id: &RepoId) -> CoreResult<Option<Repo>>;
      /// Por `position`.
      fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>>;
      /// Repos no archivados de todos los proyectos (archivados o no).
      fn list_all_active(&self) -> CoreResult<Vec<Repo>>;
      /// Intercambia `position` en una transacción.
      fn swap_positions(&self, a: &RepoId, b: &RepoId) -> CoreResult<()>;
  }
  ```
  - `testing::InMemoryRepoRepo` (Default).
  - `testing::seed_repo(repos: &dyn RepoRepo, project_id: ProjectId, name: &str, path: PathBuf) -> Repo`, que crea el repo al final y lo inserta.
  - `orchestator_sqlite::SqliteRepoRepo::new(db: Arc<Db>)`.
  - `#[doc(hidden)] pub fn orchestator_sqlite::migrate_to(conn: &mut rusqlite::Connection, version: i64) -> CoreResult<()>`.
  - Esquema 009 (ver abajo).

- [ ] **Step 1: Añadir el trait a `ports/repos.rs`**

Añade `Repo, RepoId` al `use crate::domain::{…}` y, tras `ProjectRepo`, el trait `RepoRepo` exactamente como en *Produces*.

- [ ] **Step 2: Escribir `InMemoryRepoRepo` y `seed_repo` en `testing.rs`, con un test**

```rust
use crate::domain::{NewRepo, Repo, RepoId};
use crate::ports::RepoRepo;

#[derive(Default)]
pub struct InMemoryRepoRepo {
    items: Mutex<Vec<Repo>>,
}

impl RepoRepo for InMemoryRepoRepo {
    fn insert(&self, repo: &Repo) -> CoreResult<()> {
        self.items.lock().unwrap().push(repo.clone());
        Ok(())
    }
    fn update(&self, repo: &Repo) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let slot = items
            .iter_mut()
            .find(|r| r.id == repo.id)
            .ok_or_else(|| CoreError::NotFound(format!("repo {}", repo.id)))?;
        *slot = repo.clone();
        Ok(())
    }
    fn get(&self, id: &RepoId) -> CoreResult<Option<Repo>> {
        Ok(self.items.lock().unwrap().iter().find(|r| r.id == *id).cloned())
    }
    fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>> {
        let mut out: Vec<Repo> = self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.project_id == *project_id && (include_archived || !r.archived))
            .cloned()
            .collect();
        out.sort_by_key(|r| r.position);
        Ok(out)
    }
    fn list_all_active(&self) -> CoreResult<Vec<Repo>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|r| !r.archived)
            .cloned()
            .collect())
    }
    fn swap_positions(&self, a: &RepoId, b: &RepoId) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        let pa = items.iter().position(|r| r.id == *a).ok_or_else(|| CoreError::NotFound(format!("repo {a}")))?;
        let pb = items.iter().position(|r| r.id == *b).ok_or_else(|| CoreError::NotFound(format!("repo {b}")))?;
        let tmp = items[pa].position;
        items[pa].position = items[pb].position;
        items[pb].position = tmp;
        Ok(())
    }
}

/// Crea y guarda un repo al final del proyecto. Para tests.
pub fn seed_repo(repos: &dyn RepoRepo, project_id: ProjectId, name: &str, path: PathBuf) -> Repo {
    let position = repos
        .list(&project_id, true)
        .unwrap()
        .last()
        .map_or(0, |r| r.position + 1);
    let repo = Repo::create(
        NewRepo {
            project_id,
            name: name.into(),
            path,
        },
        position,
    )
    .unwrap();
    repos.insert(&repo).unwrap();
    repo
}

#[cfg(test)]
mod repo_fake_tests {
    use super::*;

    #[test]
    fn list_orders_by_position_and_filters_archived() {
        let repos = InMemoryRepoRepo::default();
        let pid = ProjectId::new();
        let a = seed_repo(&repos, pid, "a", std::env::temp_dir().join("a"));
        let mut b = seed_repo(&repos, pid, "b", std::env::temp_dir().join("b"));
        repos.swap_positions(&a.id, &b.id).unwrap();
        let names: Vec<String> = repos.list(&pid, false).unwrap().into_iter().map(|r| r.name).collect();
        assert_eq!(names, vec!["b", "a"]);
        b.archived = true;
        b.position = 0;
        repos.update(&b).unwrap();
        assert_eq!(repos.list(&pid, false).unwrap().len(), 1);
        assert_eq!(repos.list(&pid, true).unwrap().len(), 2);
        assert_eq!(repos.list_all_active().unwrap().len(), 1);
    }
}
```

`testing.rs` ya importa `PathBuf` (lo usa `FakeVcs`). Si no estuviera en el ámbito del bloque, añade `use std::path::PathBuf;`.

Run: `cargo test -p orchestator-core --features testing repo_fake_tests`
Expected: PASS.

- [ ] **Step 3: Escribir `009_repos.sql`**

```sql
CREATE TABLE repos (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id),
    name       TEXT NOT NULL,
    path       TEXT NOT NULL,
    position   INTEGER NOT NULL,
    archived   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_repos_project ON repos(project_id, position);

ALTER TABLE projects ADD COLUMN agents_see_all_repos INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN repo_id TEXT REFERENCES repos(id);
ALTER TABLE sessions ADD COLUMN all_repos INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tasks ADD COLUMN repo_id TEXT REFERENCES repos(id);
ALTER TABLE steps ADD COLUMN repo_id TEXT REFERENCES repos(id);
```

- [ ] **Step 4: Migrador con pasos en Rust (`db.rs`)**

Sustituye `MIGRATIONS` y `migrate`:

```rust
/// Una migración: SQL, o SQL seguido de un relleno en Rust (en la misma transacción).
enum Migration {
    Sql(&'static str),
    Rust(&'static str, fn(&rusqlite::Transaction<'_>) -> rusqlite::Result<()>),
}

/// Migraciones en orden. El índice + 1 es el `user_version` resultante.
const MIGRATIONS: &[Migration] = &[
    Migration::Sql(include_str!("../migrations/001_projects.sql")),
    Migration::Sql(include_str!("../migrations/002_sessions.sql")),
    Migration::Sql(include_str!("../migrations/003_usage.sql")),
    Migration::Sql(include_str!("../migrations/004_dashboard_indexes.sql")),
    Migration::Sql(include_str!("../migrations/005_tool_calls.sql")),
    Migration::Sql(include_str!("../migrations/006_session_pending.sql")),
    Migration::Sql(include_str!("../migrations/007_tasks.sql")),
    Migration::Sql(include_str!("../migrations/008_steps.sql")),
    Migration::Rust(include_str!("../migrations/009_repos.sql"), crate::repos::backfill_009),
];
```

```rust
fn migrate(conn: &mut Connection) -> CoreResult<()> {
    migrate_to(conn, MIGRATIONS.len() as i64)
}

/// Aplica las migraciones hasta `version` (inclusive). Solo para tests de migración.
#[doc(hidden)]
pub fn migrate_to(conn: &mut Connection, version: i64) -> CoreResult<()> {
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
    let target = version.min(latest) as usize;
    for (idx, m) in MIGRATIONS.iter().enumerate().take(target).skip(current as usize) {
        let tx = conn.transaction().map_err(storage)?;
        match m {
            Migration::Sql(sql) => tx.execute_batch(sql).map_err(storage)?,
            Migration::Rust(sql, fill) => {
                tx.execute_batch(sql).map_err(storage)?;
                fill(&tx).map_err(storage)?;
            }
        }
        tx.pragma_update(None, "user_version", (idx + 1) as i64)
            .map_err(storage)?;
        tx.commit().map_err(storage)?;
    }
    Ok(())
}
```

En `lib.rs`, añade `mod repos;`, `pub use repos::SqliteRepoRepo;` y amplía `pub use db::{Db, latest_version, migrate_to};`.

- [ ] **Step 5: Escribir `adapter-sqlite/src/repos.rs` (adaptador + relleno)**

```rust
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
        stmt.query_map(params![project_id.to_string(), include_archived], row_to_repo)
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
            tx.query_row("SELECT position FROM repos WHERE id = ?1", [id.to_string()], |r| r.get(0))
                .optional()
                .map_err(storage)?
                .ok_or_else(|| CoreError::NotFound(format!("repo {id}")))
        };
        let (pa, pb) = (pos(a)?, pos(b)?);
        tx.execute("UPDATE repos SET position = ?2 WHERE id = ?1", params![a.to_string(), pb])
            .map_err(storage)?;
        tx.execute("UPDATE repos SET position = ?2 WHERE id = ?1", params![b.to_string(), pa])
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
```

- [ ] **Step 6: Tests de integración `tests/repos.rs`**

`Project` todavía tiene `path` en esta task, así que el helper `project()` es igual que el de `tests/projects.rs`.

```rust
use chrono::{TimeZone, Utc};
use orchestator_core::domain::{NewProject, Project};
use orchestator_core::ports::{ProjectRepo, RepoRepo};
use orchestator_core::testing::seed_repo;
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteRepoRepo, migrate_to};

fn project(name: &str) -> Project {
    Project::create(
        NewProject {
            name: name.into(),
            path: std::env::temp_dir().join(name),
            default_agent: "shell".into(),
            tags: vec![],
        },
        Utc.with_ymd_and_hms(2026, 11, 12, 10, 0, 0).unwrap(),
    )
    .unwrap()
}

#[test]
fn crud_and_order() {
    let db = Db::open_in_memory().unwrap();
    let projects = SqliteProjectRepo::new(db.clone());
    let repos = SqliteRepoRepo::new(db);
    let p = project("P");
    projects.insert(&p).unwrap();
    let a = seed_repo(&repos, p.id, "back", std::env::temp_dir().join("back"));
    let mut b = seed_repo(&repos, p.id, "front", std::env::temp_dir().join("front"));
    assert_eq!(repos.get(&a.id).unwrap(), Some(a.clone()));
    repos.swap_positions(&a.id, &b.id).unwrap();
    let names: Vec<String> = repos.list(&p.id, false).unwrap().into_iter().map(|r| r.name).collect();
    assert_eq!(names, vec!["front", "back"]);
    b.archived = true;
    b.name = "web".into();
    repos.update(&b).unwrap();
    assert_eq!(repos.list(&p.id, false).unwrap().len(), 1);
    assert_eq!(repos.list(&p.id, true).unwrap().len(), 2);
    assert_eq!(repos.list_all_active().unwrap().len(), 1);
    assert_eq!(repos.get(&b.id).unwrap().unwrap().name, "web");
}

#[test]
fn migration_009_creates_one_repo_per_project_and_links_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        migrate_to(&mut conn, 8).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, path, default_agent, tags, created_at, archived) \
             VALUES ('11111111-1111-4111-8111-111111111111', 'BE', 'E:\\BE Backend', 'shell', '[]', 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, project_id, agent_id, started_at, total_secs, active_secs) \
             VALUES ('22222222-2222-4222-8222-222222222222', '11111111-1111-4111-8111-111111111111', 'shell', 0, 0, 0)",
            [],
        )
        .unwrap();
    }
    let db = Db::open(&path).unwrap();
    let repos = SqliteRepoRepo::new(db.clone());
    let pid = "11111111-1111-4111-8111-111111111111".parse().unwrap();
    let list = repos.list(&pid, false).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].position, 0);
    assert_eq!(list[0].path, std::path::PathBuf::from("E:\\BE Backend"));
    // El nombre sale de la carpeta (en Linux, `\` no separa: la ruta entera).
    assert_eq!(list[0].name, orchestator_core::domain::default_repo_name(&list[0].path));
    drop(repos);
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let linked: String = conn
        .query_row("SELECT repo_id FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(linked, list[0].id.to_string());
}
```

Si la tabla `sessions` de la 002 tiene más columnas `NOT NULL` sin valor por defecto, añádelas al `INSERT` del test (mira `002_sessions.sql`). En `tests/projects.rs`, el test `migrations_set_schema_version` sigue valiendo porque usa `latest_version()`. Los tests de `adapter-sqlite` aún no usan `orchestator_core::testing`: añade en `crates/adapter-sqlite/Cargo.toml`, `[dev-dependencies]`, `orchestator-core = { workspace = true, features = ["testing"] }` (Cargo une las features con la dependencia normal).

Run: `cargo test -p orchestator-sqlite --test repos`
Expected: PASS (2 tests).

- [ ] **Step 7: Verificación global y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/ports/repos.rs crates/core/src/testing.rs crates/adapter-sqlite/src/db.rs crates/adapter-sqlite/src/repos.rs crates/adapter-sqlite/src/lib.rs crates/adapter-sqlite/migrations/009_repos.sql crates/adapter-sqlite/tests/repos.rs crates/adapter-sqlite/Cargo.toml
git commit -m "feat(sqlite): tabla repos, migración 009 con relleno y puerto RepoRepo

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 3: Campos nuevos en `Project`, `Session`, `Task` y `Step`, y su persistencia

**Files:**
- Modify: `crates/core/src/domain/project.rs`, `session.rs`, `tasks.rs`, `steps.rs`
- Modify: `crates/adapter-sqlite/src/projects.rs`, `sessions.rs`, `tasks.rs`, `steps.rs`
- Test: `crates/adapter-sqlite/tests/{projects,sessions,tasks,steps}.rs`

**Interfaces:**
- Produces:
  - `Project.agents_see_all_repos: bool` (`#[serde(default)]`; `Project::create` lo deja en `false`).
  - `Session.repo_id: Option<RepoId>` y `Session.all_repos: bool` (ambos `#[serde(default)]`; `Session::start` los deja en `None`/`false`).
  - `Task.repo_id: Option<RepoId>`; `NewTask.repo_id: Option<RepoId>` y `TaskPatch.repo_id: Option<RepoId>` (ambos `#[serde(default)]`). `Task::create` copia `input.repo_id`.
  - `Step.repo_id: Option<RepoId>` (`#[serde(default)]`); `instantiate_pipeline` lo deja en `None`.

- [ ] **Step 1: Tests de ida y vuelta que fallan**

En `tests/sessions.rs`, añade un test que inserte una sesión con `repo_id = Some(RepoId::new())` y `all_repos = true` y compruebe que `find` la devuelve igual. Como `repos(id)` es FK con `foreign_keys = ON`, inserta antes el repo con `SqliteRepoRepo` + `seed_repo` para el proyecto del test. Haz lo mismo para:
- `tests/tasks.rs`: `Task.repo_id`, después de `insert` y después de `update`.
- `tests/steps.rs`: `Step.repo_id`, después de `update`.
- `tests/projects.rs`: `agents_see_all_repos = true` tras `update`.

Patrón, para sesiones:

```rust
#[test]
fn repo_fields_roundtrip() {
    let db = Db::open_in_memory().unwrap();
    let projects = SqliteProjectRepo::new(db.clone());
    let repos = SqliteRepoRepo::new(db.clone());
    let sessions = SqliteSessionRepo::new(db);
    let p = project("P");                       // helper existente del archivo
    projects.insert(&p).unwrap();
    let r = seed_repo(&repos, p.id, "back", std::env::temp_dir().join("back"));
    let mut s = Session::start(p.id, "shell".into(), Utc::now());
    s.repo_id = Some(r.id);
    s.all_repos = true;
    sessions.insert(&s).unwrap();
    let got = sessions.find(&s.id).unwrap().unwrap();
    assert_eq!(got.repo_id, Some(r.id));
    assert!(got.all_repos);
}
```

Run: `cargo test -p orchestator-sqlite`
Expected: FAIL (los campos no existen).

- [ ] **Step 2: Añadir los campos al dominio**

Añade cada campo con `#[serde(default)]` y documentación de una línea:
- `Session`: `/// Repo usado como cwd.` `pub repo_id: Option<RepoId>,` y `/// Se lanzó viendo todos los repos del proyecto (--add-dir).` `pub all_repos: bool,`.
- `Project`: `/// Las sesiones en un repo concreto también ven los demás.` `pub agents_see_all_repos: bool,`.
- `Task`/`NewTask`/`TaskPatch`: `/// None = todo el proyecto.` `pub repo_id: Option<RepoId>,`.
- `Step`: igual.

Corrige los literales de struct que señale el compilador (`cargo build --workspace --all-targets`). En `TaskService::update_task` **no** uses aún `patch.repo_id` (llega en la task 8).

- [ ] **Step 3: Persistencia**
  - `projects.rs`: `COLS` añade `agents_see_all_repos` al final (índice 7). En `insert`, `?8`. En `update`, `agents_see_all_repos = ?7` con `p.agents_see_all_repos`. `row_to_project` lee `r.get(7)?`.
  - `sessions.rs`: `COLS` añade `, repo_id, all_repos` (índices 10 y 11). En `insert`, `?11, ?12` con `s.repo_id.map(|id| id.to_string()), s.all_repos`. `row_to_session` los lee igual que `step_id`. `update` no cambia: el repo se fija al insertar. Revisa los otros módulos que importan `sessions::COLS` (`activity.rs`, `tools.rs`): si usan `row_to_session` con `SELECT {COLS}`, ya funcionan; si escriben columnas a mano, añádelas.
  - `tasks.rs`: `T_COLS` añade `, repo_id` (índice 10). En `insert`, `?11`. En `update`, `repo_id = ?9`. `row_to_task` lo lee.
  - `steps.rs`: `COLS` añade `, repo_id` (índice 10). En `insert_pipeline`, `?11`. En `update`, `repo_id = ?9`. `row_to_step` lo lee.

- [ ] **Step 4: Ejecutar los tests**

Run: `cargo test -p orchestator-sqlite && cargo test -p orchestator-core --features testing`
Expected: PASS.

- [ ] **Step 5: TS: tipos (sin UI todavía)**

En `app/src/types.ts`:
- `Project` gana `agentsSeeAllRepos: boolean`.
- `Session` gana `repoId: string | null; allRepos: boolean`.
- `Task`, `NewTask`, `TaskPatch` y `Step` ganan `repoId: string | null`.

Corrige los sitios que construyen `NewTask`/`TaskPatch` pasando `repoId: null` en la creación. En `TaskEditor`, de momento pasa `repoId: task.repoId`, para no perder el valor.

Run: `pnpm -C app test && pnpm -C app build`
Expected: PASS.

- [ ] **Step 6: Verificación global y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/domain crates/core/src/services crates/core/src/testing.rs crates/adapter-sqlite/src crates/adapter-sqlite/tests app/src
git commit -m "feat: repo_id en sesiones, tareas y pasos; agents_see_all_repos en proyectos

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 4: Los agentes reciben `cwd` y `extra_dirs` en el contexto

**Files:**
- Modify: `crates/core/src/ports/agent.rs`
- Modify: `crates/core/src/testing.rs` (`StaticAgent`)
- Modify: `crates/core/src/services/session_service.rs`, `tool_service.rs`
- Modify: `crates/agent-claude-code/src/agent.rs`
- Modify: `crates/agent-generic/src/lib.rs`

**Interfaces:**
- Produces:
  ```rust
  pub struct LaunchCtx {
      pub session_id: SessionId,
      pub resume_from: Option<SessionId>,
      pub initial_prompt: Option<String>,
      /// Carpeta donde arranca el agente (la del repo).
      pub cwd: PathBuf,
      /// Otras carpetas que el agente puede ver (`--add-dir`).
      pub extra_dirs: Vec<PathBuf>,
  }
  pub struct TelemetryCtx { pub session_id: SessionId, pub cwd: PathBuf }
  // AgentAdapter:
  fn has_conversation(&self, _cwd: &Path, _session_id: SessionId) -> bool { true }
  ```
  - `StaticAgent::command` usa `cwd: ctx.cwd.clone()` y añade `--add-dir <d>` por cada `extra_dir` antes de `--session`.
  - En esta task, `SessionService` y `ToolService` siguen pasando `project.path` como `cwd` y `extra_dirs: vec![]` (la task 6 lo cambia).

- [ ] **Step 1: Tests que fallan en `agent-claude-code/src/agent.rs`**

Añade, junto a los tests de `command`:

```rust
#[test]
fn command_uses_ctx_cwd_and_add_dir_before_session_id() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-existe");
    let mut ctx = ctx_for(dir.path());              // ver nota
    ctx.extra_dirs = vec![other.path().to_path_buf(), missing];
    ctx.initial_prompt = Some("/to-spec".into());
    let spec = agent(dir.path()).command(&project_at(dir.path().to_path_buf()), &ctx).unwrap();
    assert_eq!(spec.cwd, dir.path());
    let add = spec.args.iter().position(|a| a == "--add-dir").unwrap();
    assert_eq!(spec.args[add + 1], other.path().to_string_lossy());
    assert_eq!(spec.args.iter().filter(|a| *a == "--add-dir").count(), 1, "omite el que no existe");
    let sid = spec.args.iter().position(|a| a == "--session-id").unwrap();
    assert!(add < sid);
    assert_eq!(spec.args.last().unwrap(), "/to-spec");
}

#[test]
fn command_fails_when_cwd_missing() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ctx_for(&dir.path().join("nada"));
    let err = agent(dir.path()).command(&project_at(dir.path().to_path_buf()), &ctx).unwrap_err();
    assert!(matches!(err, CoreError::Validation(_)));
}
```

Nota: si los tests actuales construyen `LaunchCtx` en línea, crea un helper `fn ctx_for(cwd: &Path) -> LaunchCtx` en su módulo de tests, con `session_id: SessionId::new()`, `resume_from: None`, `initial_prompt: None`, `cwd: cwd.to_path_buf()` y `extra_dirs: vec![]`, y úsalo en los tests existentes. Cambia también los tests de `has_conversation` y `telemetry` para que pasen la ruta (`&project.path` → la ruta temporal del test) y `TelemetryCtx { session_id, cwd }`.

Run: `cargo test -p orchestator-agent-claude-code`
Expected: FAIL (compilación).

- [ ] **Step 2: Cambiar el puerto y los adaptadores**
  - `ports/agent.rs`: los structs y la firma de *Produces* (importa `std::path::Path`).
  - `ClaudeCodeAgent::command`:

```rust
fn command(&self, _project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
    if !ctx.cwd.is_dir() {
        return Err(CoreError::Validation(format!(
            "la carpeta no existe: {}",
            ctx.cwd.display()
        )));
    }
    let program = which::which(&self.program).map_err(|_| {
        CoreError::Agent(format!("no se encontró '{}' en el PATH", self.program))
    })?;
    let mut args = Vec::new();
    if let Some(prev) = ctx.resume_from {
        args.extend(["--resume".to_string(), prev.to_string(), "--fork-session".into()]);
    }
    // `--add-dir` es variádico: va antes de otra opción para no tragarse el prompt.
    for dir in ctx.extra_dirs.iter().filter(|d| d.is_dir()) {
        args.extend(["--add-dir".to_string(), dir.to_string_lossy().into_owned()]);
    }
    args.extend(["--session-id".to_string(), ctx.session_id.to_string()]);
    if let Some(prompt) = &ctx.initial_prompt {
        args.push(prompt.clone());
    }
    Ok(CommandSpec {
        program: program.to_string_lossy().into_owned(),
        args,
        cwd: ctx.cwd.clone(),
        env: vec![],
    })
}

fn has_conversation(&self, cwd: &Path, session_id: SessionId) -> bool {
    self.projects_root
        .join(crate::encode_project_dir(cwd))
        .join(format!("{session_id}.jsonl"))
        .is_file()
}

fn telemetry(&self, ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
    Some(Box::new(ClaudeTranscriptSource::new(&self.projects_root, &ctx.cwd, ctx.session_id)))
}
```

  - `agent-generic/src/lib.rs`: la comprobación pasa a ser `if !ctx.cwd.is_dir()`, con el mismo mensaje que tenía y `ctx.cwd.display()`, y `cwd: ctx.cwd.clone()`. Ignora `extra_dirs`. Actualiza sus tests para que construyan el `LaunchCtx` con `cwd`.
  - `testing.rs` (`StaticAgent`):

```rust
fn command(&self, _project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
    let mut args = Vec::new();
    for d in &ctx.extra_dirs {
        args.extend(["--add-dir".to_string(), d.to_string_lossy().into_owned()]);
    }
    args.extend(["--session".to_string(), ctx.session_id.to_string()]);
    if let Some(prev) = ctx.resume_from {
        args.extend(["--resume".to_string(), prev.to_string()]);
    }
    if let Some(prompt) = &ctx.initial_prompt {
        args.extend(["--prompt".to_string(), prompt.clone()]);
    }
    Ok(CommandSpec { program: self.program.clone(), args, cwd: ctx.cwd.clone(), env: vec![] })
}
fn has_conversation(&self, _cwd: &Path, session_id: SessionId) -> bool {
    !self.empty.lock().unwrap().contains(&session_id)
}
```

  Corrige los tests de `session_service.rs` que miran posiciones fijas de `args` si los hubiera (`args[0] == "--session"` sigue valiendo cuando no hay `extra_dirs`).

  - `session_service.rs`, provisional:
    - En `start_with`, el `LaunchCtx` lleva `cwd: project.path.clone()` y `extra_dirs: vec![]`, y `TelemetryCtx` lleva `cwd: project.path.clone()`.
    - `saved_conversation` llama `agent.has_conversation(&project.path, id)`.
  - `tool_service.rs`: `TelemetryCtx { session_id: session.id, cwd: project.path.clone() }`.

- [ ] **Step 3: Ejecutar los tests**

Run: `cargo test --workspace`
Expected: PASS.

- [ ] **Step 4: Verificación global y commit**

```bash
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/ports/agent.rs crates/core/src/testing.rs crates/core/src/services/session_service.rs crates/core/src/services/tool_service.rs crates/agent-claude-code/src/agent.rs crates/agent-generic/src/lib.rs
git commit -m "feat(agents): cwd y --add-dir desde LaunchCtx

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 5: `RepoService` (alta, renombrar, ordenar, archivar, recuperar)

**Files:**
- Create: `crates/core/src/services/repo_service.rs`
- Modify: `crates/core/src/services/mod.rs`
- Modify: `crates/core/src/services/session_service.rs` (`live_in_repo` + `impl LiveSessionCounter`)

**Interfaces:**
- Consumes: `RepoRepo`, `ProjectRepo`, `TaskRepo`, `StepRepo`, `Direction` (de `task_service.rs`), `paths_overlap`, `same_path`, `Repo::create`, `clean_repo_name`.
- Produces:
  ```rust
  pub trait LiveSessionCounter: Send + Sync {
      fn live_in_repo(&self, repo_id: &RepoId) -> usize;
  }
  pub struct RepoDeps {
      pub projects: Arc<dyn ProjectRepo>,
      pub repos: Arc<dyn RepoRepo>,
      pub tasks: Arc<dyn TaskRepo>,
      pub steps: Arc<dyn StepRepo>,
      pub live: Arc<dyn LiveSessionCounter>,
      pub events: Arc<EventBus>,
  }
  impl RepoService {
      pub fn new(deps: RepoDeps) -> Self;
      pub fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>>;
      pub fn add(&self, input: NewRepo) -> CoreResult<Repo>;
      pub fn rename(&self, id: &RepoId, name: &str) -> CoreResult<Repo>;
      pub fn move_repo(&self, id: &RepoId, dir: Direction) -> CoreResult<()>;
      pub fn archive_impact(&self, id: &RepoId) -> CoreResult<ArchiveImpact>;
      pub fn archive(&self, id: &RepoId) -> CoreResult<()>;
      pub fn restore(&self, id: &RepoId) -> CoreResult<Repo>;
  }
  /// Valida nombre y ruta frente a los repos activos. `except` = el repo que se edita.
  pub fn check_repo_free(
      projects: &dyn ProjectRepo, repos: &dyn RepoRepo,
      project_id: &ProjectId, name: &str, path: &Path, except: Option<&RepoId>,
  ) -> CoreResult<()>;
  /// Repo usado como cwd por la sesión (el primero activo si no lo guardó).
  pub fn session_repo(repos: &dyn RepoRepo, s: &Session) -> CoreResult<Option<Repo>>;
  /// Repos que ve la sesión: el suyo, o todos los activos si `all_repos`.
  pub fn visible_repos(repos: &dyn RepoRepo, s: &Session) -> CoreResult<Vec<Repo>>;
  ```
  - `SessionService::live_in_repo(&self, repo_id: &RepoId) -> usize` y `impl LiveSessionCounter for SessionService`.
  - `testing::FixedLive(pub usize)`, que implementa `LiveSessionCounter` devolviendo siempre `.0`.

- [ ] **Step 1: Tests que fallan (en `repo_service.rs`)**

Escribe el fixture y los tests primero:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, NewTask, Project, Step, Task, TaskStatus, instantiate_pipeline};
    use crate::testing::*;
    use chrono::Utc;
    use std::path::PathBuf;

    struct Fx {
        svc: RepoService,
        projects: Arc<InMemoryProjectRepo>,
        repos: Arc<InMemoryRepoRepo>,
        tasks: Arc<InMemoryTaskStore>,
        steps: Arc<InMemoryStepRepo>,
        project: Project,
        first: Repo,
    }

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join("orch-8b").join(name)
    }

    fn fx_with_live(live: usize) -> Fx {
        let projects = Arc::new(InMemoryProjectRepo::default());
        let repos = Arc::new(InMemoryRepoRepo::default());
        let tasks = Arc::new(InMemoryTaskStore::default());
        let steps = Arc::new(InMemoryStepRepo::default());
        let project = Project::create(
            NewProject { name: "P".into(), path: tmp("back"), default_agent: "shell".into(), tags: vec![] },
            Utc::now(),
        )
        .unwrap();
        projects.insert(&project).unwrap();
        let first = seed_repo(repos.as_ref(), project.id, "back", tmp("back"));
        let svc = RepoService::new(RepoDeps {
            projects: projects.clone(),
            repos: repos.clone(),
            tasks: tasks.clone(),
            steps: steps.clone(),
            live: Arc::new(FixedLive(live)),
            events: Arc::new(EventBus::new()),
        });
        Fx { svc, projects, repos, tasks, steps, project, first }
    }

    fn fx() -> Fx {
        fx_with_live(0)
    }

    fn add(f: &Fx, name: &str, path: PathBuf) -> CoreResult<Repo> {
        f.svc.add(NewRepo { project_id: f.project.id, name: name.into(), path })
    }

    fn msg(r: CoreResult<impl std::fmt::Debug>) -> String {
        match r {
            Err(CoreError::Validation(m)) => m,
            other => panic!("se esperaba Validation, llegó {other:?}"),
        }
    }

    #[test]
    fn add_goes_last_with_default_name() {
        let f = fx();
        let r = add(&f, "", tmp("front")).unwrap();
        assert_eq!(r.name, "front");
        assert_eq!(r.position, f.first.position + 1);
    }

    #[test]
    fn duplicate_name_is_case_insensitive() {
        let f = fx();
        assert_eq!(msg(add(&f, "BACK", tmp("otro"))), "ya hay un repo llamado 'BACK' en el proyecto");
    }

    #[test]
    fn same_or_nested_path_rejected_even_in_other_project() {
        let f = fx();
        let other = Project::create(
            NewProject { name: "Q".into(), path: tmp("q"), default_agent: "shell".into(), tags: vec![] },
            Utc::now(),
        )
        .unwrap();
        f.projects.insert(&other).unwrap();
        let same = f.svc.add(NewRepo { project_id: other.id, name: "x".into(), path: tmp("back") });
        assert!(msg(same).contains("ya está en el repo 'back' del proyecto 'P'"));
        let nested = add(&f, "sub", tmp("back").join("sub"));
        assert!(msg(nested).contains("se solapa con el repo 'back' del proyecto 'P'"));
    }

    #[test]
    fn siblings_allowed_and_archived_project_ignored() {
        let f = fx();
        assert!(add(&f, "front", tmp("front")).is_ok());
        let mut archived = Project::create(
            NewProject { name: "Viejo".into(), path: tmp("viejo"), default_agent: "shell".into(), tags: vec![] },
            Utc::now(),
        )
        .unwrap();
        archived.archived = true;
        f.projects.insert(&archived).unwrap();
        seed_repo(f.repos.as_ref(), archived.id, "v", tmp("viejo"));
        assert!(add(&f, "viejo", tmp("viejo")).is_ok());
    }

    #[test]
    fn rename_checks_name_but_not_itself() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        assert_eq!(f.svc.rename(&f.first.id, " Back ").unwrap().name, "Back");
        assert_eq!(msg(f.svc.rename(&front.id, "back")), "ya hay un repo llamado 'back' en el proyecto");
        assert_eq!(msg(f.svc.rename(&front.id, "  ")), "el nombre del repo no puede estar vacío");
    }

    #[test]
    fn move_swaps_with_neighbour_and_is_noop_at_edges() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        f.svc.move_repo(&f.first.id, Direction::Up).unwrap();
        f.svc.move_repo(&front.id, Direction::Up).unwrap();
        let names: Vec<String> = f.svc.list(&f.project.id, false).unwrap().into_iter().map(|r| r.name).collect();
        assert_eq!(names, vec!["front", "back"]);
    }

    #[test]
    fn cannot_archive_last_repo() {
        let f = fx();
        assert_eq!(msg(f.svc.archive(&f.first.id)), "no se puede quitar el último repo del proyecto");
    }

    #[test]
    fn cannot_archive_with_live_terminals() {
        let f = fx_with_live(2);
        add(&f, "front", tmp("front")).unwrap();
        assert_eq!(
            msg(f.svc.archive(&f.first.id)),
            "el repo 'back' tiene 2 terminal(es) abierta(s): ciérralas antes"
        );
    }

    #[test]
    fn archive_moves_open_tasks_and_steps_to_no_repo() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        let now = Utc::now();
        let new = |title: &str| NewTask {
            project_id: f.project.id,
            milestone_id: None,
            title: title.into(),
            body: String::new(),
            repo_id: Some(front.id),
        };
        let open = Task::create(new("abierta"), 0, now).unwrap();
        let mut done = Task::create(new("hecha"), 1, now).unwrap();
        done.status = TaskStatus::Done;
        TaskRepo::insert(f.tasks.as_ref(), &open).unwrap();
        TaskRepo::insert(f.tasks.as_ref(), &done).unwrap();
        let (mut steps, deps): (Vec<Step>, _) = instantiate_pipeline(f.project.id, false, now);
        steps[0].repo_id = Some(front.id);
        f.steps.insert_pipeline(&steps, &deps).unwrap();

        let impact = f.svc.archive_impact(&front.id).unwrap();
        assert_eq!(impact, ArchiveImpact { open_tasks: 1, open_steps: 1, live_sessions: 0 });

        f.svc.archive(&front.id).unwrap();
        assert!(f.repos.get(&front.id).unwrap().unwrap().archived);
        assert_eq!(TaskRepo::get(f.tasks.as_ref(), &open.id).unwrap().unwrap().repo_id, None);
        assert_eq!(TaskRepo::get(f.tasks.as_ref(), &done.id).unwrap().unwrap().repo_id, Some(front.id));
        assert_eq!(f.steps.get(&steps[0].id).unwrap().unwrap().repo_id, None);
    }

    #[test]
    fn restore_rechecks_and_goes_last() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        f.svc.archive(&front.id).unwrap();
        add(&f, "front", tmp("front2")).unwrap();
        assert_eq!(msg(f.svc.restore(&front.id)), "ya hay un repo llamado 'front' en el proyecto");
        f.svc.rename(&front.id, "front-viejo").unwrap();
        let r = f.svc.restore(&front.id).unwrap();
        assert!(!r.archived);
        // back 0, front 1 (archivado), front2 2 → vuelve al final.
        assert_eq!(r.position, 3);
    }

    #[test]
    fn visible_repos_follow_all_repos_flag() {
        let f = fx();
        let front = add(&f, "front", tmp("front")).unwrap();
        let mut s = Session::start(f.project.id, "shell".into(), Utc::now());
        assert_eq!(session_repo(f.repos.as_ref(), &s).unwrap().unwrap().id, f.first.id);
        s.repo_id = Some(front.id);
        assert_eq!(visible_repos(f.repos.as_ref(), &s).unwrap().len(), 1);
        s.all_repos = true;
        assert_eq!(visible_repos(f.repos.as_ref(), &s).unwrap().len(), 2);
    }
}
```

`instantiate_pipeline(project_id, setup_done, now)` devuelve `(Vec<Step>, Vec<StepDep>)`; el primer paso queda `pending`, que cuenta como abierto. `rename` de un repo archivado se permite y no cuenta contra los activos.

- [ ] **Step 2: Implementar**

```rust
use std::path::Path;
use std::sync::Arc;

use crate::domain::{
    ArchiveImpact, NewRepo, ProjectId, Repo, RepoId, Session, clean_repo_name, paths_overlap,
    same_path,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{ProjectRepo, RepoRepo, StepRepo, TaskRepo};
use crate::services::Direction;
use crate::{CoreError, CoreResult};

pub trait LiveSessionCounter: Send + Sync {
    fn live_in_repo(&self, repo_id: &RepoId) -> usize;
}

pub struct RepoDeps { /* como en Interfaces */ }

pub struct RepoService {
    deps: RepoDeps,
}

impl RepoService {
    pub fn new(deps: RepoDeps) -> Self {
        Self { deps }
    }

    fn repo(&self, id: &RepoId) -> CoreResult<Repo> {
        self.deps
            .repos
            .get(id)?
            .ok_or_else(|| CoreError::NotFound(format!("repo {id}")))
    }

    fn check(&self, project_id: &ProjectId, name: &str, path: &Path, except: Option<&RepoId>) -> CoreResult<()> {
        check_repo_free(self.deps.projects.as_ref(), self.deps.repos.as_ref(), project_id, name, path, except)
    }

    pub fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>> {
        self.deps.repos.list(project_id, include_archived)
    }

    pub fn add(&self, input: NewRepo) -> CoreResult<Repo> {
        self.deps
            .projects
            .get(&input.project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {}", input.project_id)))?;
        let position = self
            .deps
            .repos
            .list(&input.project_id, true)?
            .last()
            .map_or(0, |r| r.position + 1);
        let repo = Repo::create(input, position)?;
        self.check(&repo.project_id, &repo.name, &repo.path, None)?;
        self.deps.repos.insert(&repo)?;
        Ok(repo)
    }

    pub fn rename(&self, id: &RepoId, name: &str) -> CoreResult<Repo> {
        let mut repo = self.repo(id)?;
        if name.trim().is_empty() {
            return Err(CoreError::Validation("el nombre del repo no puede estar vacío".into()));
        }
        repo.name = clean_repo_name(name, &repo.path)?;
        if !repo.archived {
            self.check(&repo.project_id, &repo.name, &repo.path, Some(id))?;
        }
        self.deps.repos.update(&repo)?;
        Ok(repo)
    }

    pub fn move_repo(&self, id: &RepoId, dir: Direction) -> CoreResult<()> {
        let repo = self.repo(id)?;
        let active = self.deps.repos.list(&repo.project_id, false)?;
        let Some(idx) = active.iter().position(|r| r.id == *id) else {
            return Ok(());
        };
        let other = match dir {
            Direction::Up => idx.checked_sub(1),
            Direction::Down => (idx + 1 < active.len()).then_some(idx + 1),
        };
        if let Some(o) = other {
            self.deps.repos.swap_positions(id, &active[o].id)?;
        }
        Ok(())
    }

    pub fn archive_impact(&self, id: &RepoId) -> CoreResult<ArchiveImpact> {
        let repo = self.repo(id)?;
        let open_tasks = self
            .deps
            .tasks
            .list_by_project(&repo.project_id)?
            .iter()
            .filter(|t| t.repo_id == Some(*id) && !t.status.is_closed())
            .count();
        let open_steps = self
            .deps
            .steps
            .list(&repo.project_id)?
            .iter()
            .filter(|s| s.repo_id == Some(*id) && !s.status.unblocks())
            .count();
        Ok(ArchiveImpact {
            open_tasks,
            open_steps,
            live_sessions: self.deps.live.live_in_repo(id),
        })
    }

    pub fn archive(&self, id: &RepoId) -> CoreResult<()> {
        let mut repo = self.repo(id)?;
        if repo.archived {
            return Ok(());
        }
        if self.deps.repos.list(&repo.project_id, false)?.len() <= 1 {
            return Err(CoreError::Validation("no se puede quitar el último repo del proyecto".into()));
        }
        let live = self.deps.live.live_in_repo(id);
        if live > 0 {
            return Err(CoreError::Validation(format!(
                "el repo '{}' tiene {live} terminal(es) abierta(s): ciérralas antes",
                repo.name
            )));
        }
        let mut tasks_changed = false;
        for mut t in self.deps.tasks.list_by_project(&repo.project_id)? {
            if t.repo_id == Some(*id) && !t.status.is_closed() {
                t.repo_id = None;
                self.deps.tasks.update(&t)?;
                tasks_changed = true;
            }
        }
        let mut steps_changed = false;
        for mut s in self.deps.steps.list(&repo.project_id)? {
            if s.repo_id == Some(*id) && !s.status.unblocks() {
                s.repo_id = None;
                self.deps.steps.update(&s)?;
                steps_changed = true;
            }
        }
        repo.archived = true;
        self.deps.repos.update(&repo)?;
        let project_id = repo.project_id;
        if tasks_changed {
            self.deps.events.publish(&DomainEvent::TasksChanged { project_id });
        }
        if steps_changed {
            self.deps.events.publish(&DomainEvent::StepsChanged { project_id });
        }
        Ok(())
    }

    pub fn restore(&self, id: &RepoId) -> CoreResult<Repo> {
        let mut repo = self.repo(id)?;
        if !repo.archived {
            return Ok(repo);
        }
        self.check(&repo.project_id, &repo.name, &repo.path, Some(id))?;
        repo.position = self
            .deps
            .repos
            .list(&repo.project_id, true)?
            .iter()
            .map(|r| r.position)
            .max()
            .map_or(0, |p| p + 1);
        repo.archived = false;
        self.deps.repos.update(&repo)?;
        Ok(repo)
    }
}

pub fn check_repo_free(
    projects: &dyn ProjectRepo,
    repos: &dyn RepoRepo,
    project_id: &ProjectId,
    name: &str,
    path: &Path,
    except: Option<&RepoId>,
) -> CoreResult<()> {
    let active_projects = projects.list(false)?;
    let project_name = |pid: &ProjectId| {
        active_projects
            .iter()
            .find(|p| p.id == *pid)
            .map(|p| p.name.clone())
    };
    for other in repos.list_all_active()? {
        if Some(&other.id) == except {
            continue;
        }
        let Some(pname) = project_name(&other.project_id) else {
            continue; // proyecto archivado
        };
        if other.project_id == *project_id && other.name.to_lowercase() == name.to_lowercase() {
            return Err(CoreError::Validation(format!(
                "ya hay un repo llamado '{name}' en el proyecto"
            )));
        }
        if same_path(&other.path, path) {
            return Err(CoreError::Validation(format!(
                "la ruta {} ya está en el repo '{}' del proyecto '{pname}'",
                path.display(),
                other.name
            )));
        }
        if paths_overlap(&other.path, path) {
            return Err(CoreError::Validation(format!(
                "la ruta {} se solapa con el repo '{}' del proyecto '{pname}'",
                path.display(),
                other.name
            )));
        }
    }
    Ok(())
}

pub fn session_repo(repos: &dyn RepoRepo, s: &Session) -> CoreResult<Option<Repo>> {
    if let Some(id) = s.repo_id {
        return repos.get(&id);
    }
    Ok(repos.list(&s.project_id, false)?.into_iter().next())
}

pub fn visible_repos(repos: &dyn RepoRepo, s: &Session) -> CoreResult<Vec<Repo>> {
    let own = session_repo(repos, s)?;
    if !s.all_repos {
        return Ok(own.into_iter().collect());
    }
    let mut all = repos.list(&s.project_id, false)?;
    if let Some(own) = own
        && !all.iter().any(|r| r.id == own.id)
    {
        all.insert(0, own);
    }
    Ok(all)
}
```

En `services/mod.rs`, añade `mod repo_service;` y `pub use repo_service::*;`.

`SessionService`:

```rust
/// Terminales vivas que se abrieron en `repo_id`.
pub fn live_in_repo(&self, repo_id: &RepoId) -> usize {
    self.live
        .lock()
        .unwrap()
        .values()
        .filter(|e| e.session.repo_id == Some(*repo_id))
        .count()
}
```

```rust
impl crate::services::LiveSessionCounter for SessionService {
    fn live_in_repo(&self, repo_id: &RepoId) -> usize {
        SessionService::live_in_repo(self, repo_id)
    }
}
```

En `testing.rs`:

```rust
/// Contador de terminales vivas fijo.
pub struct FixedLive(pub usize);
impl crate::services::LiveSessionCounter for FixedLive {
    fn live_in_repo(&self, _repo_id: &RepoId) -> usize {
        self.0
    }
}
```

- [ ] **Step 3: Ejecutar los tests**

Run: `cargo test -p orchestator-core --features testing repo_service`
Expected: PASS (13 tests).

- [ ] **Step 4: Verificación global y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/services/repo_service.rs crates/core/src/services/mod.rs crates/core/src/services/session_service.rs crates/core/src/testing.rs
git commit -m "feat(core): RepoService con reglas de nombre, ruta y archivado

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 6: `SessionService` y `ToolService` resuelven el repo de cada sesión

**Files:**
- Modify: `crates/core/src/services/session_service.rs`
- Modify: `crates/core/src/services/tool_service.rs`
- Modify: `app/src-tauri/src/state.rs`, `app/src-tauri/src/commands.rs` (`session_start` gana `repo_id`)

**Interfaces:**
- Consumes: `RepoRepo`, `session_repo` (task 5), `LaunchCtx.cwd/extra_dirs` (task 4), `Session.repo_id/all_repos` (task 3).
- Produces:
  - `SessionDeps.repos: Arc<dyn RepoRepo>`.
  - `LaunchOptions.repo_id: Option<RepoId>`.
  - `ToolService::new(projects, repos: Arc<dyn RepoRepo>, tool_repo, agents, events)`, con `repos` como segundo parámetro.
  - Tauri `session_start(..., repo_id: Option<RepoId>, ...)`.
  - `api.startSession(projectId, agentId, resumeFrom, prompt, stepId, repoId, cols, rows, onEvent)` en `app/src/api.ts`. `TerminalPane` pasa `tab.repoId ?? null`; `TerminalTab.repoId: string | null` se añade aquí con `null` en `newTab`.

- [ ] **Step 1: Tests que fallan (`session_service.rs`)**

En el fixture `fx()`, añade `repos: Arc<InMemoryRepoRepo>` y `repo: Repo` al `Fx`. Tras insertar el proyecto, `let repo = seed_repo(repos.as_ref(), project.id, "back", std::env::temp_dir());` y `repos: repos.clone()` en `SessionDeps`. Tests nuevos:

```rust
fn second_repo(f: &Fx) -> Repo {
    let dir = std::env::temp_dir().join("orch-8b-front");
    std::fs::create_dir_all(&dir).unwrap();
    seed_repo(f.repos.as_ref(), f.project.id, "front", dir)
}

fn opts(repo_id: Option<RepoId>, step_id: Option<StepId>) -> LaunchOptions {
    LaunchOptions { repo_id, step_id, ..Default::default() }
}

#[test]
fn defaults_to_first_repo_without_extra_dirs() {
    let f = fx();
    second_repo(&f);
    let s = f.svc.start_with(&f.project.id, Some("fake"), opts(None, None), SIZE, f.sink.clone()).unwrap();
    assert_eq!(s.repo_id, Some(f.repo.id));
    assert!(!s.all_repos);
    let spec = f.pty.last().spec;
    assert_eq!(spec.cwd, f.repo.path);
    assert!(!spec.args.contains(&"--add-dir".to_string()));
}

#[test]
fn requested_repo_is_used() {
    let f = fx();
    let front = second_repo(&f);
    let s = f.svc.start_with(&f.project.id, Some("fake"), opts(Some(front.id), None), SIZE, f.sink.clone()).unwrap();
    assert_eq!(s.repo_id, Some(front.id));
    assert_eq!(f.pty.last().spec.cwd, front.path);
}

#[test]
fn step_without_repo_sees_all_repos() {
    let f = fx();
    let front = second_repo(&f);
    let s = f.svc.start_with(&f.project.id, Some("fake"), opts(None, Some(StepId::new())), SIZE, f.sink.clone()).unwrap();
    assert!(s.all_repos);
    let spec = f.pty.last().spec;
    assert_eq!(spec.cwd, f.repo.path);
    let i = spec.args.iter().position(|a| a == "--add-dir").unwrap();
    assert_eq!(spec.args[i + 1], front.path.to_string_lossy());
}

#[test]
fn project_flag_makes_repo_sessions_see_all() {
    let f = fx();
    let front = second_repo(&f);
    let mut p = f.project.clone();
    p.agents_see_all_repos = true;
    f.projects.update(&p).unwrap();
    let s = f.svc.start_with(&f.project.id, Some("fake"), opts(Some(front.id), None), SIZE, f.sink.clone()).unwrap();
    assert!(s.all_repos);
    assert!(f.pty.last().spec.args.contains(&f.repo.path.to_string_lossy().into_owned()));
}

#[test]
fn repo_of_other_project_or_archived_is_rejected() {
    let f = fx();
    let mut front = second_repo(&f);
    let foreign = seed_repo(f.repos.as_ref(), ProjectId::new(), "x", std::env::temp_dir().join("orch-8b-x"));
    let err = f.svc.start_with(&f.project.id, Some("fake"), opts(Some(foreign.id), None), SIZE, f.sink.clone()).unwrap_err();
    assert_eq!(err, CoreError::Validation("el repo es de otro proyecto".into()));
    front.archived = true;
    f.repos.update(&front).unwrap();
    let err = f.svc.start_with(&f.project.id, Some("fake"), opts(Some(front.id), None), SIZE, f.sink.clone()).unwrap_err();
    assert_eq!(err, CoreError::Validation("el repo 'front' está archivado".into()));
}

#[test]
fn missing_repo_folder_names_the_repo() {
    let f = fx();
    let gone = seed_repo(f.repos.as_ref(), f.project.id, "gone", std::env::temp_dir().join("orch-8b-no-existe"));
    let err = f.svc.start_with(&f.project.id, Some("fake"), opts(Some(gone.id), None), SIZE, f.sink.clone()).unwrap_err();
    assert!(matches!(err, CoreError::Validation(m) if m.starts_with("la carpeta del repo 'gone' no existe")));
}

#[test]
fn resume_uses_original_repo_and_all_repos() {
    let f = fx();
    let front = second_repo(&f);
    let first = f.svc.start_with(&f.project.id, Some("fake"), opts(Some(front.id), None), SIZE, f.sink.clone()).unwrap();
    f.pty.last().exit(Some(0));
    let resumed = f.svc.start_with(
        &f.project.id,
        Some("fake"),
        LaunchOptions { resume_from: Some(first.id), ..Default::default() },
        SIZE,
        f.sink.clone(),
    )
    .unwrap();
    assert_eq!(resumed.repo_id, Some(front.id));
    assert_eq!(f.pty.last().spec.cwd, front.path);
}
```

Ajusta los nombres a lo que haya en el fixture real (`f.pty.last()`, `f.sink`, `SIZE` ya existen). Comprueba en `ProjectRepo` del fake que `update` está disponible (lo está). `CoreError` implementa `PartialEq` (los tests de `testing.rs` ya lo comparan). Los tests de `tool_service.rs` que construyen `ToolService::new` necesitan el nuevo parámetro `repos` con un repo sembrado en la carpeta del proyecto.

Run: `cargo test -p orchestator-core --features testing session_service`
Expected: FAIL.

- [ ] **Step 2: Implementar la resolución en `start_with`**

Añade al `SessionService`:

```rust
/// Repo y `all_repos` de un lanzamiento nuevo (sin `resume_from`).
fn launch_repo(&self, project: &Project, opts: &LaunchOptions) -> CoreResult<(Repo, bool)> {
    let repo = match opts.repo_id {
        Some(id) => {
            let repo = self
                .deps
                .repos
                .get(&id)?
                .ok_or_else(|| CoreError::NotFound(format!("repo {id}")))?;
            if repo.project_id != project.id {
                return Err(CoreError::Validation("el repo es de otro proyecto".into()));
            }
            repo
        }
        None => self
            .deps
            .repos
            .list(&project.id, false)?
            .into_iter()
            .next()
            .ok_or_else(|| {
                CoreError::Validation(format!("el proyecto '{}' no tiene repos", project.name))
            })?,
    };
    let all = (opts.repo_id.is_none() && opts.step_id.is_some()) || project.agents_see_all_repos;
    Ok((repo, all))
}

/// Repo y `all_repos` de la sesión que se continúa.
fn resumed_repo(&self, from: &SessionId) -> CoreResult<(Repo, bool)> {
    let orig = self
        .deps
        .sessions
        .find(from)?
        .ok_or_else(|| CoreError::NotFound(format!("sesión {from}")))?;
    let repo = crate::services::session_repo(self.deps.repos.as_ref(), &orig)?.ok_or_else(|| {
        CoreError::Validation("No hay conversación guardada que continuar".into())
    })?;
    Ok((repo, orig.all_repos))
}
```

En `start_with`, tras resolver el agente y antes de `saved_conversation`:

```rust
let (repo, all_repos) = match resume_from {
    Some(id) => self.resumed_repo(&id)?,
    None => self.launch_repo(&project, &opts)?,
};
if repo.archived {
    return Err(CoreError::Validation(format!("el repo '{}' está archivado", repo.name)));
}
if !repo.path.is_dir() {
    return Err(CoreError::Validation(format!(
        "la carpeta del repo '{}' no existe: {}",
        repo.name,
        repo.path.display()
    )));
}
let extra_dirs: Vec<PathBuf> = if all_repos {
    self.deps
        .repos
        .list(&project.id, false)?
        .into_iter()
        .filter(|r| r.id != repo.id)
        .map(|r| r.path)
        .collect()
} else {
    vec![]
};
```

Después:
- `saved_conversation(agent, &repo.path, id)`: cambia su parámetro `project: &Project` por `cwd: &Path` y llama a `agent.has_conversation(cwd, id)`.
- Tras `Session::start`, `session.repo_id = Some(repo.id); session.all_repos = all_repos;`.
- `LaunchCtx { …, cwd: repo.path.clone(), extra_dirs }` y `TelemetryCtx { session_id: session.id, cwd: repo.path.clone() }`.

Como `opts` se usa por referencia en `launch_repo` y luego se mueven `opts.prompt`/`opts.step_id`, toma `let resume_from = opts.resume_from;` al principio (ya existe) y llama `launch_repo(&project, &opts)` antes de mover campos.

- [ ] **Step 3: `ToolService::backfill`**

Añade `repos: Arc<dyn RepoRepo>` al struct y a `new`, en segundo lugar. En `backfill`, sustituye la búsqueda del proyecto por la del repo:

```rust
let repo = match crate::services::session_repo(self.repos.as_ref(), &session) {
    Ok(r) => r,
    Err(e) => {
        eprintln!("relleno de herramientas: sesión {}: {e}", session.id);
        continue;
    }
};
let source = match (self.agents.get(&session.agent_id), repo) {
    (Some(agent), Some(repo)) => agent.telemetry(&TelemetryCtx { session_id: session.id, cwd: repo.path }),
    _ => None,
};
```

Si `projects` deja de usarse en `ToolService`, quítalo de sus campos y de `new` (y del cableado y los tests). Si se usa en otro método, déjalo.

- [ ] **Step 4: Cableado y comando**
  - `state.rs`:
    - `let repo_repo = Arc::new(SqliteRepoRepo::new(db.clone()));` antes de `session_repo` (que consume `db`).
    - `repos: repo_repo.clone()` en `SessionDeps`, y pasa `repo_repo.clone()` a `ToolService::new`.
    - Añade el import de `SqliteRepoRepo`.
  - El test de `state.rs` que crea un proyecto y abre una sesión, si existe: tras `projects.create`, el proyecto aún no tiene repo (se crea en la task 9). Inserta uno con `SqliteRepoRepo` y `seed_repo`, o márcalo `#[ignore]` con un comentario `// se reactiva en la task 9` y reactívalo allí. Prefiere sembrar el repo.
  - `commands.rs::session_start`: añade el parámetro `repo_id: Option<RepoId>` y pásalo en `LaunchOptions`.
  - `app/src/api.ts`: `startSession` gana `repoId: string | null` después de `stepId` y lo envía como `repoId`.
  - `app/src/components/TerminalPane.tsx`: `TerminalTab` gana `/** Repo donde se abre (null = el primero, o todo el proyecto en pasos). */ repoId: string | null;` y la llamada pasa `tab.repoId`.
  - `app/src/terminals.ts`: `OpenExtra` gana `repoId?: string | null` y `newTab` pone `repoId: extra.repoId ?? null`.
  - Ajusta `terminals.test.ts` si compara objetos completos.

- [ ] **Step 5: Ejecutar los tests**

Run: `cargo test --workspace && pnpm -C app test && pnpm -C app build`
Expected: PASS.

- [ ] **Step 6: Verificación global y commit**

```bash
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/services/session_service.rs crates/core/src/services/tool_service.rs app/src-tauri/src/state.rs app/src-tauri/src/commands.rs app/src/api.ts app/src/components/TerminalPane.tsx app/src/terminals.ts app/src/terminals.test.ts
git commit -m "feat(core): cada sesión se abre en un repo; --add-dir para todo el proyecto

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 7: `GitService` por repos

**Files:**
- Modify: `crates/core/src/services/git_service.rs`
- Modify: `crates/core/src/domain/git.rs` (`RepoGit`, `ProjectGit.repos`, `merge_by_hash`)
- Modify: `crates/core/src/testing.rs` (`FakeVcs` por ruta)
- Modify: `app/src-tauri/src/state.rs`, `commands.rs` (`git_stats` gana `repo_id`)

**Interfaces:**
- Consumes: `visible_repos` (task 5), `RepoRepo`.
- Produces:
  - `GitDeps.repos: Arc<dyn RepoRepo>`.
  - `pub struct RepoGit { pub repo_id: RepoId, pub name: String, #[serde(flatten)] pub totals: GitTotals }` (mismos derives que `ProjectGit`: `Debug, Clone, PartialEq, Eq, Serialize, Deserialize`) y `ProjectGit.repos: Vec<RepoGit>`.
  - `pub fn merge_by_hash(commits: Vec<Commit>) -> Vec<Commit>`, que une commits con el mismo `hash` concatenando sus `files`.
  - `GitService::git_stats(&self, now, days, project_id: Option<&ProjectId>, repo_id: Option<&RepoId>)`.
  - `FakeVcs::push_commit_at(&self, path: &Path, c: Commit)` y `FakeVcs::push_pending_at(&self, path: &Path, s: PendingSnapshot)`. Los commits y fotos sin ruta valen para cualquier ruta, como hasta ahora.
  - Tauri `git_stats(days, project_id, repo_id: Option<RepoId>)`. En `api.ts`, `gitStats(days, projectId, repoId: string | null = null)`.

- [ ] **Step 1: `FakeVcs` por ruta**

```rust
commits: Mutex<Vec<(Option<PathBuf>, Commit)>>,
snapshots: Mutex<VecDeque<PendingSnapshot>>,
snapshots_at: Mutex<HashMap<PathBuf, VecDeque<PendingSnapshot>>>,
```

- `push_commit(c)` guarda `(None, c)`; `push_commit_at(path, c)` guarda `(Some(path), c)`.
- `commits(path, …)` filtra por `p.as_deref().is_none_or(|p| p == path)` además del rango.
- `pending(path)` saca primero de `snapshots_at[path]` y, si está vacío, de la cola global.

El test `fake_vcs_filters_commits_by_half_open_range_and_pops_snapshots` debe seguir pasando.

- [ ] **Step 2: Tests que fallan (`git_service.rs`)**

En `fx()`, añade `repos: Arc<InMemoryRepoRepo>` y `repo: Repo` al `Fx`. Siembra el repo con la ruta del proyecto (`seed_repo(repos.as_ref(), p.id, "back", p.path.clone())`) y pásalo en `GitDeps`. Cambia las llamadas a `git_stats(..., None)` por `git_stats(..., None, None)`. Tests nuevos:

```rust
fn front(f: &Fx) -> Repo {
    let path = std::env::temp_dir().join("repo-front");
    f.vcs.add_repo(&path);
    seed_repo(f.repos.as_ref(), f.project.id, "front", path)
}

#[test]
fn pending_sums_all_visible_repos() {
    let f = fx();
    let fr = front(&f);
    let mut s = Session::start(f.project.id, "shell".into(), t(0));
    s.all_repos = true;
    s.repo_id = Some(f.repo.id);
    f.sessions.insert(&s).unwrap();
    f.vcs.push_pending_at(&f.repo.path, snap(&[]));
    f.vcs.push_pending_at(&fr.path, snap(&[]));
    f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
    f.svc.drain();
    f.vcs.push_pending_at(&f.repo.path, snap(&[("a.rs", 3, 0)]));
    f.vcs.push_pending_at(&fr.path, snap(&[("b.ts", 2, 1)]));
    let mut ended = s.clone();
    ended.ended_at = Some(t(100));
    f.bus.publish(&DomainEvent::SessionEnded(ended));
    f.svc.drain();
    assert_eq!(f.pending.get(&s.id), Some(LineDelta { files: 2, added: 5, removed: 1 }));
}

#[test]
fn session_git_uses_only_the_session_repo_unless_all_repos() {
    let f = fx();
    let fr = front(&f);
    f.vcs.push_commit_at(&f.repo.path, commit("1", "a@x", t(10), &[("a.rs", 1, 0)]));
    f.vcs.push_commit_at(&fr.path, commit("2", "a@x", t(20), &[("b.ts", 1, 0)]));
    let mut own = Session::start(f.project.id, "shell".into(), t(0));
    own.ended_at = Some(t(100));
    own.total_secs = 100;
    own.repo_id = Some(fr.id);
    f.sessions.insert(&own).unwrap();
    let mut all = own.clone();
    all.id = SessionId::new();
    all.all_repos = true;
    f.sessions.insert(&all).unwrap();
    let rows = f.svc.session_git(&f.project.id, 10).unwrap();
    let by = |id| rows.iter().find(|r| r.session_id == id).unwrap();
    assert_eq!(by(own.id).commits[0].totals.commits, 1);
    assert_eq!(by(all.id).commits[0].totals.commits, 2);
}

#[test]
fn stats_sum_repos_merge_shared_commits_and_filter_by_repo() {
    let f = fx();
    let fr = front(&f);
    let now = t(10_000);
    // Monorepo: el mismo commit aparece en las dos carpetas.
    f.vcs.push_commit_at(&f.repo.path, commit("h", "a@x", t(9_000), &[("a.rs", 1, 0)]));
    f.vcs.push_commit_at(&fr.path, commit("h", "a@x", t(9_000), &[("b.ts", 2, 0)]));
    let r = f.svc.git_stats(&now, 7, Some(&f.project.id), None).unwrap();
    let p = &r.by_project[0];
    assert_eq!(p.totals.commits, 1);
    assert_eq!(p.totals.files, 2);
    assert_eq!(p.totals.added, 3);
    assert_eq!(p.repos.len(), 2);
    let only = f.svc.git_stats(&now, 7, Some(&f.project.id), Some(&fr.id)).unwrap();
    assert_eq!(only.by_project[0].totals.added, 2);
    assert_eq!(only.by_project[0].repos.len(), 1);
}

#[test]
fn repo_filter_needs_project_and_must_belong() {
    let f = fx();
    let now = t(10_000);
    assert_eq!(
        f.svc.git_stats(&now, 7, None, Some(&f.repo.id)).unwrap_err(),
        CoreError::Validation("el filtro por repo necesita un proyecto".into())
    );
    let foreign = seed_repo(f.repos.as_ref(), ProjectId::new(), "x", std::env::temp_dir().join("x"));
    assert_eq!(
        f.svc.git_stats(&now, 7, Some(&f.project.id), Some(&foreign.id)).unwrap_err(),
        CoreError::Validation("el repo es de otro proyecto".into())
    );
}
```

Las sesiones con `repo_id`/`all_repos` se crean con `Session::start` + campos y `f.sessions.insert` (el helper `session()` no los fija). Si `t(9_000)` queda fuera del rango de 7 días de `now = t(10_000)`, ajusta: el rango se calcula por días locales y basta con que sea el mismo día.

Run: `cargo test -p orchestator-core --features testing git_service`
Expected: FAIL.

- [ ] **Step 3: Implementar**
  - `domain/git.rs`:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoGit {
    pub repo_id: RepoId,
    pub name: String,
    #[serde(flatten)]
    pub totals: GitTotals,
}

/// Une los commits con el mismo hash (un commit de monorepo visto desde dos carpetas).
pub fn merge_by_hash(commits: Vec<Commit>) -> Vec<Commit> {
    let mut out: Vec<Commit> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for c in commits {
        match index.get(&c.hash) {
            Some(&i) => out[i].files.extend(c.files),
            None => {
                index.insert(c.hash.clone(), out.len());
                out.push(c);
            }
        }
    }
    out
}
```

  Añade `pub repos: Vec<RepoGit>` a `ProjectGit` y un test de `merge_by_hash`.

  - `git_service.rs`:
    - `starts: Mutex<HashMap<SessionId, Vec<(RepoId, PendingSnapshot)>>>`.
    - Borra `repo_project`.
    - `on_start`:

```rust
let mut snaps = Vec::new();
for repo in visible_repos(self.deps.repos.as_ref(), s)? {
    if self.deps.vcs.is_repo(&repo.path)? {
        snaps.push((repo.id, self.deps.vcs.pending(&repo.path)?));
    }
}
if !snaps.is_empty() {
    self.starts.lock().unwrap().insert(s.id, snaps);
}
```

    - `on_end`:

```rust
let Some(starts) = self.starts.lock().unwrap().remove(&s.id) else { return Ok(()); };
let mut total = LineDelta::default();
for (repo_id, start) in starts {
    let Some(repo) = self.deps.repos.get(&repo_id)? else { continue };
    let d = pending_delta(&start, &self.deps.vcs.pending(&repo.path)?);
    total.files += d.files;
    total.added += d.added;
    total.removed += d.removed;
}
self.deps.pending.save(&s.id, &total)?;
// publicar GitRecorded como antes
```

    - `session_git`:

```rust
let sessions = self.deps.sessions.list_by_project(project_id, limit)?;
self.deps.projects.get(project_id)?
    .ok_or_else(|| CoreError::NotFound(format!("proyecto {project_id}")))?;
let mut visible: Vec<(Session, Vec<Repo>)> = Vec::new();
let mut git_repos: HashMap<RepoId, Repo> = HashMap::new();
for s in sessions {
    let mut mine = Vec::new();
    for r in visible_repos(self.deps.repos.as_ref(), &s)? {
        if git_repos.contains_key(&r.id) || self.deps.vcs.is_repo(&r.path)? {
            git_repos.entry(r.id).or_insert_with(|| r.clone());
            mine.push(r);
        }
    }
    visible.push((s, mine));
}
if git_repos.is_empty() {
    return Ok(visible.iter().map(|(s, _)| SessionGit { session_id: s.id, has_repo: false, commits: vec![], pending: None }).collect());
}
let now = self.deps.clock.now();
let end_of = |s: &Session| s.ended_at.unwrap_or(now);
let from = visible.iter().map(|(s, _)| s.started_at).min().expect("no vacío");
let to = visible.iter().map(|(s, _)| end_of(s)).max().expect("no vacío");
let mut by_repo: HashMap<RepoId, Vec<Commit>> = HashMap::new();
for (id, r) in &git_repos {
    by_repo.insert(*id, self.deps.vcs.commits(&r.path, from, to + Duration::milliseconds(1))?);
}
let ids: Vec<SessionId> = visible.iter().map(|(s, _)| s.id).collect();
let pending = self.deps.pending.get_many(&ids)?;
Ok(visible
    .iter()
    .map(|(s, repos)| {
        let all: Vec<Commit> = merge_by_hash(
            repos.iter().flat_map(|r| by_repo[&r.id].iter().cloned()).collect(),
        );
        SessionGit {
            session_id: s.id,
            has_repo: !repos.is_empty(),
            commits: aggregate_commits(commits_in(&all, s.started_at, end_of(s))),
            pending: pending.get(&s.id).copied(),
        }
    })
    .collect())
```

    - `git_stats(now, days, project_id, repo_id)`:
      - Valida el rango igual que ahora.
      - `if repo_id.is_some() && project_id.is_none()` → `Validation("el filtro por repo necesita un proyecto")`.
      - Por proyecto: `let mut repos = self.deps.repos.list(&p.id, false)?;`. Si hay `repo_id`, `get` del repo, comprueba `repo.project_id == p.id` (si no, `"el repo es de otro proyecto"`) y deja `repos = vec![repo]`.
      - Para cada repo con `is_repo`: `commits(&r.path, from, to)`; en `Err(e)` empuja `ProjectGitError { project_id: p.id, name: format!("{} · {}", p.name, r.name), message: e.to_string() }`.
      - Cada repo con commits da `RepoGit { repo_id: r.id, name: r.name.clone(), totals: totals(&commits) }`. Para el proyecto, prefija las rutas con `r.id` (`format!("{}:{}", r.id, f.path)`) y acumula en `project_commits`.
      - Al final del proyecto: si ningún repo era git, `report.without_repo += 1; continue;`. Si no, `let merged = merge_by_hash(project_commits);`, `ProjectGit { project_id, name, totals: totals(&merged), repos }` y `all.extend(merged)`.
      - `by_author` se calcula sobre `all` como hoy.
  - `state.rs`: `repos: repo_repo.clone()` en `GitDeps`. `commands.rs::git_stats` gana `repo_id: Option<RepoId>` y lo pasa. Corrige los demás llamadores de `git_stats` (dashboard: `None, None`).
  - `app/src/types.ts`: `export interface RepoGit extends GitTotals { repoId: string; name: string; }` y `ProjectGit` gana `repos: RepoGit[]`. `api.gitStats(days, projectId, repoId = null)` envía `repoId`.

- [ ] **Step 4: Ejecutar los tests**

Run: `cargo test --workspace && pnpm -C app test && pnpm -C app build`
Expected: PASS. Los tests antiguos de git (`session_git`, `git_stats`, `without_repo`) deben seguir pasando con un solo repo.

- [ ] **Step 5: Verificación global y commit**

```bash
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/services/git_service.rs crates/core/src/domain/git.rs crates/core/src/testing.rs app/src-tauri/src/state.rs app/src-tauri/src/commands.rs app/src/types.ts app/src/api.ts
git commit -m "feat(git): fotos y commits por repo, desglose y filtro por repo

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 8: Repo en tareas y pasos

**Files:**
- Modify: `crates/core/src/services/task_service.rs`
- Modify: `crates/core/src/services/step_service.rs`
- Modify: `crates/core/src/domain/steps.rs` (`LaunchPlan.repo_id`)
- Modify: `app/src-tauri/src/state.rs`, `commands.rs`, `lib.rs` (`step_set_repo`)

**Interfaces:**
- Consumes: `RepoRepo`, `NewTask.repo_id`, `TaskPatch.repo_id`, `Step.repo_id` (task 3).
- Produces:
  - `TaskDeps.repos: Arc<dyn RepoRepo>` y `StepDeps.repos: Arc<dyn RepoRepo>`.
  - `pub fn check_assignable_repo(repos: &dyn RepoRepo, project_id: &ProjectId, repo_id: Option<RepoId>) -> CoreResult<()>` en `repo_service.rs` (existe, es del proyecto y no está archivado).
  - `StepService::set_repo(&self, id: &StepId, repo_id: Option<RepoId>) -> CoreResult<Step>`.
  - `LaunchPlan.repo_id: Option<RepoId>`.
  - Tauri `step_set_repo(id, repo_id)`. En `api.ts`, `setStepRepo(id, repoId: string | null)`. `LaunchPlan` en TS gana `repoId: string | null`.

- [ ] **Step 1: Tests que fallan**

En `task_service.rs` (tests), añade `repos` al fixture, con un repo sembrado para el proyecto:

```rust
#[test]
fn task_repo_is_validated_on_create_and_update() {
    let f = fx();
    let r = seed_repo(f.repos.as_ref(), f.project.id, "back", std::env::temp_dir().join("t-back"));
    let t = f.svc.create_task(NewTask { project_id: f.project.id, milestone_id: None, title: "a".into(), body: String::new(), repo_id: Some(r.id) }).unwrap();
    assert_eq!(t.repo_id, Some(r.id));
    let foreign = seed_repo(f.repos.as_ref(), ProjectId::new(), "x", std::env::temp_dir().join("t-x"));
    let patch = |repo_id| TaskPatch { id: t.id, title: "a".into(), body: String::new(), milestone_id: None, assignee: None, repo_id };
    assert_eq!(f.svc.update_task(patch(Some(foreign.id))).unwrap_err(), CoreError::Validation("el repo es de otro proyecto".into()));
    assert_eq!(f.svc.update_task(patch(None)).unwrap().repo_id, None);
}
```

En `step_service.rs`:

```rust
#[test]
fn set_repo_and_launch_plan_carry_repo() {
    let f = fx();                                     // fixture existente + repos
    let r = seed_repo(f.repos.as_ref(), f.project.id, "front", std::env::temp_dir().join("s-front"));
    let p = f.svc.create_default(&f.project.id, true).unwrap();
    let first = p.steps.iter().find(|s| s.step.blocked_by.is_empty() && s.step.status == StepStatus::Pending).unwrap().step.id;
    f.svc.set_repo(&first, Some(r.id)).unwrap();
    assert_eq!(f.svc.prepare_launch(&first).unwrap().repo_id, Some(r.id));
    let mut archived = r.clone();
    archived.archived = true;
    f.repos.update(&archived).unwrap();
    assert_eq!(f.svc.set_repo(&first, Some(r.id)).unwrap_err(), CoreError::Validation("el repo 'front' está archivado".into()));
}
```

Adapta el acceso a `blocked_by`/`step` a la forma real de `StepView` (`StepView { step, blocked_by }`).

Run: `cargo test -p orchestator-core --features testing task_service step_service`
Expected: FAIL.

- [ ] **Step 2: Implementar**

En `repo_service.rs`:

```rust
pub fn check_assignable_repo(repos: &dyn RepoRepo, project_id: &ProjectId, repo_id: Option<RepoId>) -> CoreResult<()> {
    let Some(id) = repo_id else { return Ok(()) };
    let repo = repos.get(&id)?.ok_or_else(|| CoreError::NotFound(format!("repo {id}")))?;
    if repo.project_id != *project_id {
        return Err(CoreError::Validation("el repo es de otro proyecto".into()));
    }
    if repo.archived {
        return Err(CoreError::Validation(format!("el repo '{}' está archivado", repo.name)));
    }
    Ok(())
}
```

- `TaskService::create_task`: `check_assignable_repo(self.deps.repos.as_ref(), &input.project_id, input.repo_id)?;` tras `check_milestone`.
- `update_task`: si `patch.repo_id != t.repo_id`, valida y asigna `t.repo_id = patch.repo_id`. Así, una tarea hecha que apunta a un repo archivado se puede editar sin tocar su repo.
- `StepService::set_repo`:

```rust
pub fn set_repo(&self, id: &StepId, repo_id: Option<RepoId>) -> CoreResult<Step> {
    let step = self.step(id)?;
    check_assignable_repo(self.deps.repos.as_ref(), &step.project_id, repo_id)?;
    self.mutate(id, |s, now| {
        s.repo_id = repo_id;
        s.updated_at = now;
        Ok(())
    })
}
```

- `prepare_launch` rellena `repo_id: step.repo_id`. Añade el campo a `LaunchPlan` (`domain/steps.rs`).
- Cableado: `repos: repo_repo.clone()` en `TaskDeps` y `StepDeps` (`state.rs`). Comando nuevo en `commands.rs`, registrado en `lib.rs` junto a `step_set_prompt`:

```rust
#[tauri::command]
pub fn step_set_repo(state: State<'_, AppState>, id: StepId, repo_id: Option<RepoId>) -> Result<Step, String> {
    state.steps.set_repo(&id, repo_id).map_err(err)
}
```

- `api.ts`: `setStepRepo: (id: string, repoId: string | null) => invoke<Step>("step_set_repo", { id, repoId })`. `types.ts`: `LaunchPlan.repoId: string | null`.

- [ ] **Step 3: Ejecutar los tests**

Run: `cargo test --workspace && pnpm -C app build`
Expected: PASS.

- [ ] **Step 4: Verificación global y commit**

```bash
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/services crates/core/src/domain/steps.rs app/src-tauri/src app/src/api.ts app/src/types.ts
git commit -m "feat(core): tareas y pasos con repo opcional

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 9: `Project` pierde `path`; el primer repo nace con el proyecto

**Files:**
- Modify: `crates/core/src/domain/project.rs`
- Modify: `crates/core/src/services/project_service.rs`
- Create: `crates/adapter-sqlite/migrations/010_drop_project_path.sql`
- Modify: `crates/adapter-sqlite/src/db.rs`, `projects.rs`
- Modify: todos los tests y fixtures que usan `project.path` (el compilador los lista)
- Modify: `app/src-tauri/src/state.rs`, `commands.rs` (`ProjectDto`, `project_skills`)

**Interfaces:**
- Consumes: `check_repo_free`, `Repo::create`, `RepoRepo` (tasks 2 y 5).
- Produces:
  - `Project` sin `path`; `Project::validate` ya no mira rutas. `NewProject` conserva `path`.
  - `ProjectService::new(projects: Arc<dyn ProjectRepo>, repos: Arc<dyn RepoRepo>, clock: Arc<dyn Clock>)`.
  - `ProjectService::create(input) -> CoreResult<Project>` crea también el primer repo, con el nombre de la carpeta.
  - `ProjectService::set_see_all_repos(&self, id: &ProjectId, value: bool) -> CoreResult<Project>`.
  - `testing::seed_project(projects: &dyn ProjectRepo, repos: &dyn RepoRepo, name: &str, path: PathBuf) -> (Project, Repo)`.
  - Tauri: `ProjectDto { #[serde(flatten)] project, repos: Vec<RepoDto> }` y `RepoDto { #[serde(flatten)] repo: Repo, exists: bool }`, con todos los repos (archivados incluidos) por `position`. `path_exists` desaparece.

- [ ] **Step 1: Tests que fallan (`project_service.rs`)**

Sustituye los tests de ruta duplicada por estos:

```rust
fn service() -> (ProjectService, Arc<InMemoryRepoRepo>) {
    let repos = Arc::new(InMemoryRepoRepo::default());
    (
        ProjectService::new(Arc::new(InMemoryProjectRepo::default()), repos.clone(), Arc::new(FakeClock::new(Utc::now()))),
        repos,
    )
}

#[test]
fn create_makes_first_repo_named_after_folder() {
    let (svc, repos) = service();
    let p = svc.create(input("A", "carpeta-a")).unwrap();
    let list = repos.list(&p.id, false).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "carpeta-a");
    assert_eq!(list[0].position, 0);
}

#[test]
fn duplicate_path_with_trailing_separator_is_rejected() {
    let (svc, _) = service();
    svc.create(input("A", "same")).unwrap();
    let mut dup = input("B", "same");
    dup.path = PathBuf::from(format!("{}{}", dup.path.display(), std::path::MAIN_SEPARATOR));
    assert!(matches!(svc.create(dup), Err(CoreError::Validation(_))));
}

#[test]
fn relative_path_rejected_on_create() {
    let (svc, _) = service();
    let mut i = input("A", "x");
    i.path = PathBuf::from("rel");
    assert!(matches!(svc.create(i), Err(CoreError::Validation(m)) if m.starts_with("la ruta del repo debe ser absoluta")));
}

#[test]
fn set_see_all_repos_persists() {
    let (svc, _) = service();
    let p = svc.create(input("A", "x")).unwrap();
    assert!(svc.set_see_all_repos(&p.id, true).unwrap().agents_see_all_repos);
    assert!(svc.get(&p.id).unwrap().agents_see_all_repos);
}
```

En `domain/project.rs`, borra `relative_path_rejected` (pasa al servicio).

Run: `cargo test -p orchestator-core --features testing project_service`
Expected: FAIL.

- [ ] **Step 2: Implementar en `core`**
  - `Project`: borra `path`, y en `Project::create` deja de copiar `input.path`. `validate` pierde la comprobación de ruta.
  - `ProjectService`:

```rust
pub fn create(&self, input: NewProject) -> CoreResult<Project> {
    let path = input.path.clone();
    let project = Project::create(input, self.clock.now())?;
    let repo = Repo::create(NewRepo { project_id: project.id, name: String::new(), path }, 0)?;
    check_repo_free(self.repo.as_ref(), self.repos.as_ref(), &project.id, &repo.name, &repo.path, None)?;
    // Dos escrituras: el proyecto primero (FK de repos).
    self.repo.insert(&project)?;
    self.repos.insert(&repo)?;
    Ok(project)
}

pub fn update(&self, project: Project) -> CoreResult<Project> {
    let existing = self.get(&project.id)?;
    let project = Project {
        name: project.name.trim().to_string(),
        default_agent: project.default_agent.trim().to_string(),
        tags: normalize_tags(project.tags),
        created_at: existing.created_at,
        ..project
    };
    project.validate()?;
    self.repo.update(&project)?;
    Ok(project)
}

pub fn set_see_all_repos(&self, id: &ProjectId, value: bool) -> CoreResult<Project> {
    let mut project = self.get(id)?;
    project.agents_see_all_repos = value;
    self.repo.update(&project)?;
    Ok(project)
}
```

  Borra `ensure_path_free`.

  - `testing.rs`:

```rust
pub fn seed_project(projects: &dyn ProjectRepo, repos: &dyn RepoRepo, name: &str, path: PathBuf) -> (Project, Repo) {
    let project = Project::create(
        NewProject { name: name.into(), path: path.clone(), default_agent: "shell".into(), tags: vec![] },
        Utc::now(),
    )
    .unwrap();
    projects.insert(&project).unwrap();
    let repo = seed_repo(repos, project.id, "", path);
    (project, repo)
}
```

  - Arregla los fixtures que leían `project.path`: `session_service`, `git_service`, `tool_service`, `task_service`, `step_service`, `dashboard_service` y `repo_service`. Usa la ruta del `Repo` sembrado (`f.repo.path`). `vcs.add_repo(&p.path)` pasa a `vcs.add_repo(&repo.path)`.

- [ ] **Step 3: SQLite**
  - `010_drop_project_path.sql`: `ALTER TABLE projects DROP COLUMN path;`.
  - Añádela a `MIGRATIONS` como `Migration::Sql(include_str!("../migrations/010_drop_project_path.sql"))`.
  - `projects.rs`:
    - `COLS = "id, name, default_agent, tags, created_at, archived, agents_see_all_repos"`. Ajusta los índices de `row_to_project` (0..6) y los placeholders de `insert` (7) y `update`.
    - Quita el import de `PathBuf` si sobra.
  - Tests de `adapter-sqlite` (`tests/*.rs`): el helper `project()` de cada archivo sigue usando `NewProject { path, … }`, que se mantiene. Ya no se puede comparar `p.path`. Si algún test necesita un repo (FK de `sessions.repo_id`), siembra uno.
  - Amplía `migration_009_creates_one_repo_per_project_and_links_sessions`: tras `Db::open`, comprueba que `projects` ya no tiene la columna `path`, con `SELECT COUNT(*) FROM pragma_table_info('projects') WHERE name = 'path'` = 0.

- [ ] **Step 4: Tauri**
  - `state.rs`: `ProjectService::new(project_repo, repo_repo.clone(), clock)`. Añade `pub repos: RepoService` a `AppState`, construido con `RepoDeps { projects, repos, tasks: task_repo, steps: step_repo, live: sessions.clone(), events }`. `sessions` es `Arc<SessionService>`, que se convierte a `Arc<dyn LiveSessionCounter>`. `step_repo` y `task_repo` deben clonarse antes de moverlos a sus servicios.
  - El test de `state.rs` que crea un proyecto: ahora tiene su repo sin sembrarlo a mano. Quita la siembra provisional de la task 6.
  - `commands.rs`:

```rust
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoDto {
    #[serde(flatten)]
    pub repo: Repo,
    pub exists: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    #[serde(flatten)]
    pub project: Project,
    pub repos: Vec<RepoDto>,
}

#[tauri::command]
pub fn project_list(state: State<'_, AppState>, include_archived: bool) -> Result<Vec<ProjectDto>, String> {
    let projects = state.projects.list(include_archived).map_err(err)?;
    projects
        .into_iter()
        .map(|project| {
            let repos = state
                .repos
                .list(&project.id, true)
                .map_err(err)?
                .into_iter()
                .map(|repo| RepoDto { exists: repo.path.is_dir(), repo })
                .collect();
            Ok(ProjectDto { project, repos })
        })
        .collect()
}
```

  `project_skills` usa la ruta del primer repo activo y, si no hay ninguno, `SkillsStatus::default()`. Si `SkillsStatus` no implementa `Default`, usa `SkillsStatus { plugin: false, setup: false }`.

  - `app/src/types.ts`:
    - `Project` pierde `path`.
    - `export interface Repo { id: string; projectId: string; name: string; path: string; position: number; archived: boolean; }`.
    - `export interface RepoDto extends Repo { exists: boolean; }`.
    - `ProjectDto extends Project { repos: RepoDto[] }`, sin `pathExists`.
    - `NewProject` conserva `path`.
  - Arreglo mínimo del frontend para compilar; la UI completa llega en la task 11:
    - En `ProjectView`, muestra `project.repos.filter((r) => !r.archived)[0]?.path`.
    - Deshabilita "Abrir agente" con `!(project.repos.find((r) => !r.archived)?.exists ?? false)`.
    - En `ProjectForm`, al editar, no envíes `path`.

- [ ] **Step 5: Ejecutar los tests**

Run: `cargo test --workspace && pnpm -C app test && pnpm -C app build`
Expected: PASS.

- [ ] **Step 6: Comprobar que no queda `project.path`**

```bash
rg -n "project\.path|p\.path\b|\.path_exists|pathExists" crates app/src app/src-tauri/src
```
Expected: ninguna coincidencia que se refiera a `Project` (las de `Repo`, `repo.path`, son correctas).

- [ ] **Step 7: Verificación global y commit**

```bash
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates app/src-tauri/src app/src
git status --short   # confirmar que plan5-git-activity-design.md NO está staged
git commit -m "feat: el proyecto deja de tener ruta propia; sus repos nacen al crearlo

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

Si `git add crates app/src-tauri/src app/src` añadiera algo fuera de esta task, quítalo con `git restore --staged <ruta>`.

---

### Task 10: Comandos de repos y API del frontend

**Files:**
- Modify: `app/src-tauri/src/commands.rs`, `lib.rs`
- Modify: `app/src/api.ts`, `app/src/types.ts`

**Interfaces:**
- Consumes: `RepoService` en `AppState.repos` (task 9) y `ProjectService::set_see_all_repos`.
- Produces:
  - Comandos Tauri: `repo_add(input: NewRepo) -> Repo`, `repo_rename(id, name) -> Repo`, `repo_move(id, direction: Direction)`, `repo_archive_impact(id) -> ArchiveImpact`, `repo_archive(id)`, `repo_restore(id) -> Repo` y `project_set_see_all_repos(id, value) -> Project`.
  - `api.ts`:

```ts
addRepo: (input: NewRepo) => invoke<Repo>("repo_add", { input }),
renameRepo: (id: string, name: string) => invoke<Repo>("repo_rename", { id, name }),
moveRepo: (id: string, direction: "up" | "down") => invoke<void>("repo_move", { id, direction }),
repoArchiveImpact: (id: string) => invoke<ArchiveImpact>("repo_archive_impact", { id }),
archiveRepo: (id: string) => invoke<void>("repo_archive", { id }),
restoreRepo: (id: string) => invoke<Repo>("repo_restore", { id }),
setSeeAllRepos: (id: string, value: boolean) => invoke<Project>("project_set_see_all_repos", { id, value }),
```

  - `types.ts`: `NewRepo { projectId: string; name: string; path: string }` y `ArchiveImpact { openTasks: number; openSteps: number; liveSessions: number }`.

- [ ] **Step 1: Escribir los comandos**

```rust
#[tauri::command]
pub fn repo_add(state: State<'_, AppState>, input: NewRepo) -> Result<Repo, String> {
    state.repos.add(input).map_err(err)
}

#[tauri::command]
pub fn repo_rename(state: State<'_, AppState>, id: RepoId, name: String) -> Result<Repo, String> {
    state.repos.rename(&id, &name).map_err(err)
}

#[tauri::command]
pub fn repo_move(state: State<'_, AppState>, id: RepoId, direction: Direction) -> Result<(), String> {
    state.repos.move_repo(&id, direction).map_err(err)
}

#[tauri::command]
pub fn repo_archive_impact(state: State<'_, AppState>, id: RepoId) -> Result<ArchiveImpact, String> {
    state.repos.archive_impact(&id).map_err(err)
}

#[tauri::command]
pub fn repo_archive(state: State<'_, AppState>, id: RepoId) -> Result<(), String> {
    state.repos.archive(&id).map_err(err)
}

#[tauri::command]
pub fn repo_restore(state: State<'_, AppState>, id: RepoId) -> Result<Repo, String> {
    state.repos.restore(&id).map_err(err)
}

#[tauri::command]
pub fn project_set_see_all_repos(state: State<'_, AppState>, id: ProjectId, value: bool) -> Result<Project, String> {
    state.projects.set_see_all_repos(&id, value).map_err(err)
}
```

Regístralos en `lib.rs`, dentro de `tauri::generate_handler![…]`, junto a los de proyecto. `Direction` se deserializa con `snake_case` (`"up"`/`"down"`), como en `task_move`.

- [ ] **Step 2: Test de humo en `state.rs`**

```rust
#[test]
fn project_has_one_repo_and_can_add_another() {
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::init(dir.path()).unwrap();
    let p = state.projects.create(NewProject { name: "P".into(), path: dir.path().join("back"), default_agent: "shell".into(), tags: vec![] }).unwrap();
    assert_eq!(state.repos.list(&p.id, false).unwrap().len(), 1);
    state.repos.add(NewRepo { project_id: p.id, name: "front".into(), path: dir.path().join("front") }).unwrap();
    assert_eq!(state.repos.list(&p.id, false).unwrap().len(), 2);
}
```

Run: `cargo test -p orchestator-app`
Expected: PASS.

- [ ] **Step 3: API TS, verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check && pnpm -C app test && pnpm -C app build
git add app/src-tauri/src/commands.rs app/src-tauri/src/lib.rs app/src-tauri/src/state.rs app/src/api.ts app/src/types.ts
git commit -m "feat(app): comandos de repos

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 11: UI de repos: editor, nueva terminal, pestañas e historial

**Files:**
- Create: `app/src/repos.ts`, `app/src/repos.test.ts`
- Create: `app/src/components/ReposPanel.tsx`
- Modify: `app/src/components/ProjectView.tsx`, `ProjectForm.tsx`, `MetricsPanel.tsx`
- Modify: `app/src/App.tsx`, `app/src/terminals.ts`
- Modify: `app/src/styles.css` (solo si hace falta)

**Interfaces:**
- Consumes: `api.addRepo/renameRepo/moveRepo/repoArchiveImpact/archiveRepo/restoreRepo/setSeeAllRepos` (task 10) y `ProjectDto.repos`.
- Produces (`repos.ts`):

```ts
export function activeRepos(repos: RepoDto[]): RepoDto[];             // !archived, por position
export function defaultRepo(repos: RepoDto[]): RepoDto | undefined;   // el primero activo
export function multiRepo(repos: RepoDto[]): boolean;                 // > 1 activo
export function repoName(repos: RepoDto[], id: string | null): string; // null → "Todo el proyecto"; desconocido → "—"
export function tabTitle(projectName: string, repos: RepoDto[], repoId: string | null, agentName: string): string;
export function archiveImpactText(i: ArchiveImpact): string;
```

- [ ] **Step 1: Tests que fallan (`repos.test.ts`)**

```ts
import { describe, expect, it } from "vitest";
import { activeRepos, archiveImpactText, defaultRepo, multiRepo, repoName, tabTitle } from "./repos";
import type { RepoDto } from "./types";

const repo = (id: string, position: number, archived = false): RepoDto => ({
  id, projectId: "p", name: id, path: `E:\\${id}`, position, archived, exists: true,
});

describe("repos", () => {
  const list = [repo("front", 1), repo("old", 0, true), repo("back", 0)];

  it("activos por posición", () => {
    expect(activeRepos(list).map((r) => r.id)).toEqual(["back", "front"]);
    expect(defaultRepo(list)?.id).toBe("back");
    expect(multiRepo(list)).toBe(true);
    expect(multiRepo([repo("a", 0)])).toBe(false);
  });

  it("nombre del repo", () => {
    expect(repoName(list, null)).toBe("Todo el proyecto");
    expect(repoName(list, "old")).toBe("old");
    expect(repoName(list, "zzz")).toBe("—");
  });

  it("título de pestaña", () => {
    expect(tabTitle("BE", [repo("a", 0)], null, "Shell")).toBe("BE · Shell");
    expect(tabTitle("BE", list, "front", "Shell")).toBe("BE · front · Shell");
    expect(tabTitle("BE", list, null, "Shell")).toBe("BE · back · Shell");
  });

  it("aviso al archivar", () => {
    expect(archiveImpactText({ openTasks: 0, openSteps: 0, liveSessions: 0 })).toBe("");
    expect(archiveImpactText({ openTasks: 1, openSteps: 0, liveSessions: 0 })).toBe("1 tarea pasará a Sin repo.");
    expect(archiveImpactText({ openTasks: 3, openSteps: 1, liveSessions: 0 })).toBe("3 tareas y 1 paso pasarán a Sin repo.");
    expect(archiveImpactText({ openTasks: 0, openSteps: 2, liveSessions: 0 })).toBe("2 pasos pasarán a Sin repo.");
  });
});
```

Run: `pnpm -C app test`
Expected: FAIL.

- [ ] **Step 2: Implementar `repos.ts`**

```ts
import type { ArchiveImpact, RepoDto } from "./types";

export function activeRepos(repos: RepoDto[]): RepoDto[] {
  return repos.filter((r) => !r.archived).sort((a, b) => a.position - b.position);
}

export function defaultRepo(repos: RepoDto[]): RepoDto | undefined {
  return activeRepos(repos)[0];
}

export function multiRepo(repos: RepoDto[]): boolean {
  return activeRepos(repos).length > 1;
}

export function repoName(repos: RepoDto[], id: string | null): string {
  if (id === null) return "Todo el proyecto";
  return repos.find((r) => r.id === id)?.name ?? "—";
}

/** "Proyecto · repo · Agente" con varios repos; "Proyecto · Agente" con uno. */
export function tabTitle(projectName: string, repos: RepoDto[], repoId: string | null, agentName: string): string {
  if (!multiRepo(repos)) return `${projectName} · ${agentName}`;
  const repo = repoId === null ? defaultRepo(repos) : repos.find((r) => r.id === repoId);
  return `${projectName} · ${repo?.name ?? "—"} · ${agentName}`;
}

export function archiveImpactText(i: ArchiveImpact): string {
  const parts: string[] = [];
  if (i.openTasks > 0) parts.push(`${i.openTasks} tarea${i.openTasks === 1 ? "" : "s"}`);
  if (i.openSteps > 0) parts.push(`${i.openSteps} paso${i.openSteps === 1 ? "" : "s"}`);
  if (parts.length === 0) return "";
  const one = i.openTasks + i.openSteps === 1;
  return `${parts.join(" y ")} ${one ? "pasará" : "pasarán"} a Sin repo.`;
}
```

Run: `pnpm -C app test`
Expected: PASS.

- [ ] **Step 3: `ReposPanel.tsx`**

```tsx
import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../api";
import { activeRepos, archiveImpactText } from "../repos";
import type { ProjectDto, RepoDto } from "../types";

export function ReposPanel({ project }: { project: ProjectDto }) {
  const qc = useQueryClient();
  const [showArchived, setShowArchived] = useState(false);
  const [name, setName] = useState("");
  const [path, setPath] = useState("");
  const [error, setError] = useState<string | null>(null);
  const refresh = () => qc.invalidateQueries({ queryKey: ["projects"] });
  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      refresh();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    }
  };
  const seeAll = useMutation({
    mutationFn: (value: boolean) => api.setSeeAllRepos(project.id, value),
    onSuccess: refresh,
  });

  const active = activeRepos(project.repos);
  const archived = project.repos.filter((r) => r.archived);

  const archive = async (r: RepoDto) => {
    const impact = await api.repoArchiveImpact(r.id).catch((e) => { setError(String(e)); return null; });
    if (!impact) return;
    const extra = archiveImpactText(impact);
    if (confirm(`¿Quitar el repo «${r.name}»? Su historial se conserva.${extra ? ` ${extra}` : ""}`)) {
      await run(() => api.archiveRepo(r.id));
    }
  };

  const rename = (r: RepoDto) => {
    const next = prompt("Nombre del repo", r.name);
    if (next !== null && next.trim() !== r.name) run(() => api.renameRepo(r.id, next));
  };

  return (
    <section className="repos-panel">
      <h3>Repos</h3>
      {error && <p className="error">{error}</p>}
      <ul className="repo-list">
        {active.map((r, i) => (
          <li key={r.id} className="row">
            <strong>{r.name}</strong>
            <code>{r.path}</code>
            {!r.exists && <span className="error">la ruta no existe</span>}
            <span className="spacer" />
            <button aria-label="Renombrar" onClick={() => rename(r)}>✎</button>
            <button aria-label="Subir" disabled={i === 0} onClick={() => run(() => api.moveRepo(r.id, "up"))}>↑</button>
            <button aria-label="Bajar" disabled={i === active.length - 1} onClick={() => run(() => api.moveRepo(r.id, "down"))}>↓</button>
            <button disabled={active.length <= 1} title={active.length <= 1 ? "Es el único repo del proyecto" : undefined} onClick={() => archive(r)}>Quitar</button>
          </li>
        ))}
      </ul>
      <form
        className="row"
        onSubmit={async (e) => {
          e.preventDefault();
          if (await run(() => api.addRepo({ projectId: project.id, name, path }))) {
            setName("");
            setPath("");
          }
        }}
      >
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Nombre (opcional)" aria-label="Nombre del repo" />
        <input value={path} onChange={(e) => setPath(e.target.value)} placeholder="E:\mi-proyecto\front" aria-label="Ruta absoluta" required />
        <button className="primary" type="submit">Añadir repo</button>
      </form>
      <label className="row">
        <input type="checkbox" checked={project.agentsSeeAllRepos} onChange={(e) => seeAll.mutate(e.target.checked)} />
        Los agentes ven todos los repos
      </label>
      {archived.length > 0 && (
        <button onClick={() => setShowArchived((v) => !v)}>
          {showArchived ? "Ocultar archivados" : `Mostrar archivados (${archived.length})`}
        </button>
      )}
      {showArchived && (
        <ul className="repo-list muted">
          {archived.map((r) => (
            <li key={r.id} className="row">
              <span>{r.name}</span>
              <code>{r.path}</code>
              <span className="spacer" />
              <button onClick={() => run(() => api.restoreRepo(r.id))}>Recuperar</button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
```

- [ ] **Step 4: `ProjectView`, `ProjectForm`, `App` y `terminals.ts`**
  - `ProjectView`:
    - Quita `<code>{project.path}</code>` y el aviso de ruta.
    - Junto al selector de agente, añade un selector de repo cuando `multiRepo(project.repos)`. Usa el estado `repoId` (inicial `defaultRepo(project.repos)?.id ?? null`, reiniciado cuando cambian `project.id` o `defaultRepo`).
    - El botón "Abrir agente" se deshabilita si el repo elegido (o el primero) no existe, y llama a `onOpenAgent(project, agentId, { repoId })`.
    - Renderiza `<ReposPanel project={project} />` bajo el `header`, antes de las subpestañas.
  - `ProjectForm`: el campo "Ruta absoluta" solo se muestra al **crear** (`!initial`). Al editar, `api.updateProject({ ...initial, name, defaultAgent, tags })`. `initial` es `Project`, que ya no tiene `path`. El estado `path` empieza en `""`.
  - `terminals.ts`: `newTab` recibe el título ya calculado. Cambia su firma a `newTab(key, projectId, title, agent, agentId, extra)`, donde `title` sustituye a `projectName`, y usa `extra.title ?? title`. Actualiza `terminals.test.ts`.
  - `App.tsx` (`openAgent`):

```ts
const openAgent = (project: ProjectDto, agentId: string, extra: OpenExtra = {}) => {
  const agent = agentList.find((a) => a.id === agentId);
  const key = crypto.randomUUID();
  const title = tabTitle(project.name, project.repos, extra.repoId ?? null, agent?.name ?? agentId);
  setTabs((t) => [...t, newTab(key, project.id, title, agent, agentId, extra)]);
  remember(project.id, key);
};
```

  - `reopenedTab` ya conserva `repoId` con `...tab`. Al continuar, el backend usa el repo de la sesión original.

- [ ] **Step 5: Columna Repo en el historial (`MetricsPanel`)**

`MetricsPanel` recibe `repos: RepoDto[]` además de `projectId` (`ProjectView` pasa `project.repos`). Con `showRepo = multiRepo(repos)`:
- Añade `<th>Repo</th>` tras "Agente".
- En `SessionRows`, añade `<td>{s.allRepos ? "Todos" : repoName(repos, s.repoId)}</td>`.
- Suma 1 al `colSpan` de la fila expandida cuando `showRepo`.

`project_sessions` devuelve `SessionRow extends Session`, que ya trae `repoId` y `allRepos` desde la task 3.

- [ ] **Step 6: Verificación y commit**

```bash
pnpm -C app test && pnpm -C app build && cargo test --workspace
git add app/src/repos.ts app/src/repos.test.ts app/src/components/ReposPanel.tsx app/src/components/ProjectView.tsx app/src/components/ProjectForm.tsx app/src/components/MetricsPanel.tsx app/src/App.tsx app/src/terminals.ts app/src/terminals.test.ts app/src/styles.css
git commit -m "feat(ui): editor de repos, selector de repo al abrir y columna Repo

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 12: UI: repo en tareas, pasos y panel Git

**Files:**
- Modify: `app/src/components/tasks/TaskEditor.tsx`, `TaskRow.tsx`, `TasksPanel.tsx`
- Modify: `app/src/components/pipeline/PipelinePanel.tsx`, `StepRow.tsx`
- Modify: `app/src/components/GitPanel.tsx`, `MetricsPanel.tsx`
- Modify: `app/src/components/ProjectView.tsx` (pasar `project.repos`)

**Interfaces:**
- Consumes: `repos.ts` (task 11), `api.setStepRepo` (task 8), `api.gitStats(days, projectId, repoId)` (task 7), `LaunchPlan.repoId`.

- [ ] **Step 1: Tareas**
  - `TasksPanel` recibe `repos: RepoDto[]` (desde `ProjectView`) y lo pasa a `MilestoneGroup` → `TaskRow`/`TaskEditor`. Sigue la ruta de props existente.
  - `TaskEditor`: estado `const [repoId, setRepoId] = useState(task.repoId ?? "");` y un selector, solo si `multiRepo(repos)` o si `task.repoId !== null`:

```tsx
<label>
  Repo{" "}
  <select value={repoId} onChange={(e) => setRepoId(e.target.value)}>
    <option value="">Todo el proyecto</option>
    {activeRepos(repos).map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
    {task.repoId && !activeRepos(repos).some((r) => r.id === task.repoId) && (
      <option value={task.repoId}>{repoName(repos, task.repoId)} (archivado)</option>
    )}
  </select>
</label>
```

  `save` envía `repoId: repoId === "" ? null : repoId`.
  - `TaskRow`: si `task.repoId` y `multiRepo(repos)`, muestra `<span className="chip">{repoName(repos, task.repoId)}</span>` junto al título.

- [ ] **Step 2: Pasos**
  - `PipelinePanel` recibe el `project` (ya lo tiene). En `launch`, pasa `repoId: plan.repoId` en el `extra` de `onOpenAgent`. Con `repoId: null`, la sesión sale "de todo el proyecto" (paso sin repo).
  - `StepRow` recibe `repos: RepoDto[]`. Si `multiRepo(repos)`, muestra junto al título un selector deshabilitado mientras el paso está `in_progress`:

```tsx
<select
  aria-label="Repo del paso"
  value={step.repoId ?? ""}
  disabled={step.status === "in_progress"}
  onChange={(e) => run(() => api.setStepRepo(step.id, e.target.value === "" ? null : e.target.value))}
>
  <option value="">Todo el proyecto</option>
  {activeRepos(repos).map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
</select>
```

- [ ] **Step 3: Panel Git**

`GitPanel` recibe `repos: RepoDto[]` (vía `MetricsPanel`).
- Estado `repoId: string | null`, inicialmente `null`.
- Si `multiRepo(repos)`, muestra un selector "Todos los repos" + repos activos.
- La query pasa a ser `queryKey: ["git", "stats", days, projectId, repoId]` y `queryFn: () => api.gitStats(days, projectId, repoId)`.
- Bajo las tarjetas, si `totals.repos.length > 1`, una tabla:

```tsx
<table className="table">
  <thead><tr><th>Repo</th><th>Commits</th><th>Archivos</th><th>+líneas</th><th>−líneas</th></tr></thead>
  <tbody>
    {totals.repos.map((r) => (
      <tr key={r.repoId}><td>{r.name}</td><td>{r.commits}</td><td>{r.files}</td><td>{r.added}</td><td>{r.removed}</td></tr>
    ))}
  </tbody>
</table>
```

El mensaje "Este proyecto no es un repositorio git." pasa a ser "Ningún repo de este proyecto es un repositorio git." si `multiRepo(repos)`; con uno solo se deja el texto actual. En `r.errors.map`, usa `key={e.name}`, porque un proyecto puede tener varios errores.

- [ ] **Step 4: Verificación y commit**

```bash
pnpm -C app test && pnpm -C app build && cargo test --workspace
git add app/src/components
git commit -m "feat(ui): repo en tareas, pasos y panel Git

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 13: Documentación y pruebas manuales

**Files:**
- Modify: `docs/next-steps.md`

- [ ] **Step 1: Actualizar `docs/next-steps.md`**
  - En el estado inicial, añade una viñeta "Plan 8b (varios repos por proyecto): en la rama `plan8b-repos`, pendiente de merge" con un resumen en dos líneas y la ruta de la spec y del plan.
  - En la sección 0, el siguiente paso pasa a ser "verificar a mano el 8b y, cuando el usuario lo pida, merge; después, plan 8c".
  - En la sección 3, marca el 8b como "(hecho en rama)". Sustituye "Queda para el brainstorming…" por las decisiones tomadas (A/A/C).
  - En la sección 1, añade las pruebas manuales:

```markdown
Pruebas del plan 8b (pendientes):
37. Un proyecto antiguo aparece con un repo llamado como su carpeta; sus sesiones y su git siguen igual.
38. Añadir el repo `front` en otra carpeta: aparece el selector de repo junto al de agente y las pestañas se llaman "Proyecto · repo · Agente".
39. Añadir una ruta ya usada o una subcarpeta de otro repo muestra el error; una carpeta hermana del mismo git se acepta.
40. Abrir Claude Code en `front`: arranca en esa carpeta (`pwd`) y la columna Repo del historial dice `front`.
41. Lanzar un paso sin repo con dos repos: Claude Code arranca en el primero y `/add-dir`/el contexto incluye el otro; la columna Repo dice "Todos".
42. Activar "Los agentes ven todos los repos" y abrir en `front`: también ve el primero.
43. Cerrar y "Continuar conversación" una sesión de `front`: continúa en `front` sin "not found".
44. Quitar `front` con una tarea abierta asignada a él: el aviso dice "1 tarea pasará a Sin repo."; tras aceptar, la tarea queda sin repo. Con una terminal abierta en `front`, no deja quitarlo. El último repo no se puede quitar.
45. "Mostrar archivados" → Recuperar devuelve `front` al final.
46. Bloque Git: "Todos los repos" suma ambos y muestra la tabla por repo; elegir uno filtra. El dashboard sigue mostrando el proyecto con los totales sumados.
47. Tareas y pasos: el selector de repo guarda el valor; el chip aparece en la fila.
48. La consola no muestra errores ni violaciones de CSP.
```

- [ ] **Step 2: Verificación final completa**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check && pnpm -C app test && pnpm -C app build
```
Expected: todo PASS.

- [ ] **Step 3: Commit**

```bash
git add docs/next-steps.md
git commit -m "docs: next-steps con el plan 8b en rama y sus pruebas manuales

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```
