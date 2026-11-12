# Orchestator — Plan 8b: Varios repositorios por proyecto

Fecha: 2026-11-12

## Contexto

Un proyecto con back y front, o con varios microservicios, necesita una instancia (terminales,
agentes, git) por repositorio. Hoy el proyecto tiene una sola ruta (`Project.path`,
`crates/core/src/domain/project.rs`), y la usan:
- `AgentAdapter::command` como `cwd` (`agent-claude-code`, `agent-generic`).
- `AgentAdapter::has_conversation` y `TelemetryCtx.project_path`, porque Claude Code guarda
  los transcripts en `~/.claude/projects/<cwd codificado>/<session>.jsonl`.
- `SessionService::start_with`, `saved_conversation` (E1) y `ToolService::backfill`.
- `GitService` (`is_repo`, `pending`, `commits`).
- `ProjectService`, que impide dos proyectos con la misma ruta (`same_path`).
- Tauri (`path_exists`, `skills_status`) y la UI (`ProjectForm`, `ProjectView`).

El plan 8b va antes de los roles (8c) para que tareas, pasos, MCP y kanban nazcan sabiendo a
qué repo pertenecen.

## Decisiones

1. **Repo como entidad propia.** `Project` pierde `path`. Cada proyecto tiene una lista ordenada
   de repos sueltos (nombre + ruta absoluta, en cualquier carpeta). Se descartó embeber los repos
   en `Project` y mantener `path` como "repo principal" porque duplica datos.
2. **Trabajo de todo el proyecto.** Un paso o una tarea sin repo abre la sesión en el **primer
   repo activo** (por `position`) y pasa los demás repos a Claude Code con `--add-dir`.
3. **Una sesión en un repo concreto** ve solo ese repo, salvo que el proyecto active la casilla
   `agents_see_all_repos` (desactivada por defecto). Con la casilla activa también se pasan los
   demás repos con `--add-dir`.
4. **Quitar un repo es archivarlo.** Se conserva el historial. Las tareas y pasos no terminados
   que apuntaban a él pasan a "sin repo". No se puede archivar el último repo activo ni un repo
   con terminales vivas. Un repo archivado se puede recuperar.
5. **Continuar una conversación** se hace siempre en el repo de la sesión original, porque
   Claude Code busca el transcript por `cwd`.
6. Una ruta no puede estar en dos repos activos de proyectos no archivados, y dos repos activos no
   pueden anidarse (uno dentro de otro), porque git contaría los commits dos veces. Dos
   subcarpetas hermanas de un mismo repo git (monorepo) sí se permiten.

## Dominio (`crates/core`)

### `domain/repo.rs` (nuevo)

```rust
pub struct Repo {
    pub id: RepoId,            // en ids.rs, como los demás
    pub project_id: ProjectId,
    pub name: String,
    pub path: PathBuf,
    pub position: i64,
    pub archived: bool,
}

pub struct NewRepo { pub project_id: ProjectId, pub name: String, pub path: PathBuf }
```

Validación de `Repo`: `name` recortado y no vacío, y `path` absoluta. Las reglas que miran otros
repos (nombre único sin distinguir mayúsculas entre los activos del proyecto, ruta no repetida,
sin anidar) van en `RepoService`. La comprobación de anidado compara rutas normalizadas con
`same_path` y `starts_with` por componentes.

Nombre por defecto de un repo: el último componente de la ruta (`E:\BE Backend` → `BE Backend`),
o la ruta entera si no hay componente.

### Cambios en entidades existentes

- `Project`: sin `path`; gana `agents_see_all_repos: bool`. `NewProject` conserva `path`, que se
  usa para crear el primer repo.
- `Session`: gana `repo_id: Option<RepoId>` (el repo usado como `cwd`; `None` solo en sesiones
  antiguas sin dato) y `all_repos: bool` (`true` si se lanzó con `--add-dir` de los demás repos).
- `Task` (`NewTask`, `TaskPatch`) y `Step`: ganan `repo_id: Option<RepoId>`. `None` = todo el
  proyecto.

### Puerto `RepoRepo` (`ports/repos.rs`)

```rust
pub trait RepoRepo: Send + Sync {
    fn insert(&self, repo: &Repo) -> CoreResult<()>;
    fn update(&self, repo: &Repo) -> CoreResult<()>;          // NotFound si no existe
    fn get(&self, id: &RepoId) -> CoreResult<Option<Repo>>;
    fn list(&self, project_id: &ProjectId, include_archived: bool) -> CoreResult<Vec<Repo>>; // por position
    fn list_all_active(&self) -> CoreResult<Vec<Repo>>;       // para ruta repetida y anidado
    /// Intercambia las posiciones de dos repos en una transacción.
    fn swap_positions(&self, a: &RepoId, b: &RepoId) -> CoreResult<()>;
}
```

`ProjectRepo` no cambia de firma: `ProjectService::create` guarda primero el proyecto y luego su
primer repo (dos escrituras). Archivar lo orquesta `RepoService`: primero pasa a sin repo las
tareas y pasos abiertos (con `TaskRepo::update`/`StepRepo::update`) y al final marca el repo
como archivado; si falla a medias, el repo sigue activo y solo se perdió la asignación.

### `RepoService` (nuevo)

- `add(NewRepo) -> Repo`: valida y lo pone al final (`max(position) + 1`).
- `rename(id, name)`, `move_repo(id, Direction)` (↑/↓, igual que las tareas, solo entre activos).
- `archive_impact(id) -> ArchiveImpact { open_tasks, open_steps, live_sessions }`. Se considera
  abierta una tarea que no está en `done`/`wontfix` y un paso que no está en `done`/`skipped`.
- `archive(id)`: falla con `Validation` si es el último repo activo o si `live_sessions > 0`
  ("cierra antes sus N terminales"). Las sesiones vivas se consultan a `SessionService` con un
  método nuevo, `live_in_repo(repo_id) -> usize`.
- `restore(id)`: vuelve a comprobar nombre, ruta y anidado; queda al final.
- `list(project_id, include_archived)`.

`ProjectService::create` crea el proyecto y su primer repo, aplicando las reglas de `RepoService`
a la ruta. Desaparece la comprobación de ruta duplicada por proyecto, que pasa a ser por repo.
`ProjectService::update` ya no toca rutas; gana `set_see_all_repos(id, bool)`.

## Lanzamiento, agentes y telemetría

### `LaunchOptions` y `SessionService::start_with`

`LaunchOptions` gana `repo_id: Option<RepoId>`. Resolución del repo, en este orden:
1. Con `resume_from`: el repo de la sesión original (o el primer repo activo si es `None`).
   Si ese repo está archivado, `Validation` ("el repo 'front' está archivado").
2. Con `opts.repo_id`: debe ser del proyecto y no estar archivado.
3. Sin repo: el primer repo activo.

`all_repos` = no se pidió repo y la sesión viene de un paso o una tarea (`opts.step_id` presente,
o en el futuro `task_id`), **o** `project.agents_see_all_repos`. Al continuar se hereda
`all_repos` de la sesión original. `extra_dirs` = rutas de los demás repos activos si
`all_repos`; si no, vacío.

Una "Nueva terminal" sin repo elegido (proyecto con un solo repo) no es trabajo de todo el
proyecto: `all_repos` solo depende de la casilla.

`Session.repo_id` guarda el repo resuelto y `Session.all_repos`, el valor calculado.

### Puerto `AgentAdapter`

```rust
pub struct LaunchCtx {
    pub session_id: SessionId,
    pub resume_from: Option<SessionId>,
    pub initial_prompt: Option<String>,
    pub cwd: PathBuf,
    pub extra_dirs: Vec<PathBuf>,
}
pub struct TelemetryCtx { pub session_id: SessionId, pub cwd: PathBuf }

fn command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec>;
fn has_conversation(&self, cwd: &Path, session_id: SessionId) -> bool;
```

- `ClaudeCodeAgent::command`: `cwd` = `ctx.cwd`, que debe existir ("la carpeta del repo no
  existe: …"; el nombre del repo lo añade `SessionService` al mensaje). Añade
  `--add-dir <ruta>` por cada `extra_dir` que exista y omite los que no.
- `GenericAgent`: usa `ctx.cwd` e ignora `extra_dirs`.
- `has_conversation` y `ClaudeTranscriptSource::new` usan el `cwd` recibido.
- `saved_conversation` y `ToolService::backfill` calculan el `cwd` con el `repo_id` de cada
  sesión, incluido un repo archivado (su ruta sigue siendo válida para leer transcripts), o el
  primer repo si es `None`. `SessionDeps` y las deps de `ToolService` ganan `Arc<dyn RepoRepo>`.

## Git (`GitService`)

**Repos visibles de una sesión:** `[repo_id]`, o todos los repos activos del proyecto si
`all_repos`. `GitDeps` gana `Arc<dyn RepoRepo>`.

- `on_start`/`on_end`: foto `pending` de cada repo visible que sea git. `starts` pasa a
  `HashMap<SessionId, Vec<(RepoId, PendingSnapshot)>>`. Al cerrar se calcula el delta de cada
  repo con la foto del inicio y se suman en la fila única de `session_pending`. Un repo sin foto
  inicial (no era git al empezar) se ignora.
- `session_git`: se juntan los repos visibles de todas las sesiones del historial y se piden los
  commits una vez por repo en el rango global. Cada sesión suma los commits de sus repos dentro
  de su `[inicio, fin)`. `has_repo` = algún repo visible es git.
- `git_stats(now, days, project_id, repo_id)`: `repo_id` solo es válido con `project_id`, y si
  no pertenece a ese proyecto da `Validation`. Por proyecto se recorren sus repos activos (o
  solo `repo_id`). `ProjectGit.totals` suma los repos git y gana
  `repos: Vec<RepoGit { repo_id, name, totals }>`. `without_repo` cuenta los proyectos sin
  ningún repo git. Los errores llevan el nombre `"Proyecto · repo"`. Las rutas de archivo se
  prefijan con `repo_id` (antes `project_id`) para contar `files` sin mezclar repos.

## Persistencia (`adapter-sqlite`)

Migración 009, en dos partes dentro del mismo paso del migrador (SQL + relleno en Rust):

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

Después, en Rust y en la misma transacción: por cada proyecto se crea un repo con id
`RepoId::new()`, el nombre de la carpeta de `projects.path`, `position = 0`, y se ponen sus
sesiones a `repo_id` = ese repo. La columna `projects.path` se borra en una migración aparte,
`010_drop_project_path.sql` (`ALTER TABLE projects DROP COLUMN path`), cuando el código ya no la usa. Hoy el
migrador (`crates/adapter-sqlite/src/db.rs`) es una lista de `include_str!` en la que el
índice + 1 es el `user_version`. Pasa a ser una lista de
`enum Migration { Sql(&'static str), Rust(fn(&Transaction) -> rusqlite::Result<()>) }`: la 009
es `Rust`, ejecuta su `.sql` y luego el relleno, y las ocho anteriores quedan como `Sql`. El
id del repo es un UUID v4 (`RepoId::new()`, como en `ids.rs`) y el nombre se calcula con el
mismo helper de dominio que usa `RepoService`.

## Tauri (`app/src-tauri`)

- `project_list` devuelve cada proyecto con `repos: [{ id, name, path, position, archived,
  exists }]`, y `exists` sustituye a `path_exists`.
- Comandos nuevos: `repo_add`, `repo_rename`, `repo_move`, `repo_archive_impact`,
  `repo_archive`, `repo_restore`, `project_set_see_all_repos` y `step_set_repo`.
- `session_start` gana `repo_id`. `step_prepare_launch` devuelve el `repo_id` del paso en
  `LaunchPlan`. `task_create`/`task_update` aceptan `repo_id`.
- `git_stats` gana `repo_id`.
- `skills_status` usa la ruta del primer repo activo (se retira en el 8c).

## UI (`app/src`)

- `ProjectForm`: al crear pide una ruta (el primer repo). Al editar ya no muestra ruta.
- Vista de proyecto, bloque **Repos**: por repo, nombre, ruta, aviso "la ruta no existe",
  ✎ renombrar, ↑/↓ y Quitar. Quitar pide confirmación con el impacto ("3 tareas y 1 paso
  pasarán a Sin repo") o explica por qué no se puede. "Mostrar archivados" lista los
  archivados con Recuperar. Casilla "Los agentes ven todos los repos".
- "Nueva terminal": selector de repo junto al de agente, solo si hay más de un repo activo. El
  botón se deshabilita si la ruta del repo elegido no existe.
- Pestaña "Proyecto · repo" y columna Repo en el historial, solo con más de un repo activo.
- Tareas: selector de repo en el editor ("Todo el proyecto" por defecto) y etiqueta con el
  nombre del repo en la fila.
- Pipeline: selector de repo por paso, "Todo el proyecto" por defecto.
- Bloque Git del proyecto: selector "Todos los repos / <repo>…" y tabla por repo. La sección Git
  del dashboard no cambia.
- La lógica pura va en `repos.ts` (`tabLabel`, `showRepoColumn`, `defaultRepo`, `repoName`) con
  `repos.test.ts`, como `terminals.ts` y `tasks.ts`.

## Errores

- Repo de otro proyecto, archivado o inexistente al lanzar o al asignarlo a una tarea o paso →
  `Validation` / `NotFound`.
- Carpeta del repo inexistente al lanzar → `Validation` con el nombre del repo.
- Un `extra_dir` que no existe se omite sin error.
- Archivar el último repo activo o uno con terminales vivas → `Validation`.
- Nombre repetido, ruta repetida o anidada al añadir, renombrar o recuperar → `Validation`.

## Pruebas

- `core`:
  - Reglas de `Repo` y `RepoService`: nombre vacío o repetido, ruta relativa, repetida o
    anidada, monorepo con subcarpetas hermanas, último activo, terminales vivas, orden ↑/↓,
    recuperar.
  - Archivar pasa tareas y pasos abiertos a sin repo y deja los terminados.
  - Resolución del repo al lanzar: por defecto, pedido, de otro proyecto, archivado, continuar
    (hereda repo y `all_repos`), `extra_dirs` con paso sin repo, con la casilla y sin ella.
  - Git con varios repos usando `FakeVcs` (`testing.rs`): fotos sumadas, commits por sesión con
    `all_repos`, `git_stats` con y sin `repo_id`, `without_repo`.
- `adapter-sqlite`: la migración 009 sobre una base con datos del 008 (cada proyecto tiene su
  repo y sus sesiones apuntan a él, sin `projects.path`), y `swap_positions`.
- `agent-claude-code`: `cwd` de `ctx`, `--add-dir` por cada `extra_dir` existente,
  `has_conversation` con `cwd`.
- `agent-generic`: `cwd` de `ctx`.
- Frontend: `repos.test.ts`.
- Pruebas manuales en `docs/next-steps.md` (sección 1), como en los planes anteriores.

## Fuera de alcance

- Lanzar tareas desde la UI (plan 9). Aquí solo guardan su repo.
- Roles, MCP y retirar el plugin (plan 8c).
- Mover un repo de un proyecto a otro y borrar repos de verdad.
