# Orchestator — Plan 5: Actividad de git por proyecto

Spec base: `docs/superpowers/specs/2026-11-08-orchestator-mvp-design.md` (puerto `VcsProvider`, crate `adapter-git`). Siguiente paso recomendado en `docs/next-steps.md` (sección 2). Se apoya en las sesiones del plan 1, el bus de eventos del plan 2 y el dashboard del plan 3.

## Contexto
Orchestator mide tiempo, tokens, costo y herramientas, pero no el resultado en el código. El plan 5 añade **commits, archivos y líneas +/-** por sesión, por proyecto y en el dashboard, con el desglose **por autor**.

### Decisiones del usuario
- **Qué se mide por sesión:** los commits hechos durante la sesión **y** las líneas que cambiaron sin commit entre el inicio y el cierre de la sesión.
- **Dónde:** columna en el historial de sesiones, bloque "Git" en el panel del proyecto y sección "Git" en el dashboard.
- **Totales del proyecto y del dashboard:** **todos los commits del repo** en el rango, se hicieran o no desde Orchestator.
- **Autores:** se cuentan todos, divididos por autor.
- **Enfoque:** A. Se usa el `git` instalado (`std::process::Command`). Los commits se leen bajo demanda de `git log`; solo se guarda lo que no se puede reconstruir (el delta sin commit de cada sesión).

### Hechos del entorno (2026-11-09)
- git 2.47.1 instalado y en el PATH.
- De 3 proyectos, solo `BE Backend` (`E:\CORE\rcore-be`) es un repo; `test` (`E:\`) y `Quanto S` no lo son. Los proyectos sin repo son el caso normal, no un error.

## Alcance
1. Dominio (`Commit`, `PendingSnapshot`, `pending_delta`, `GitStats`, `aggregate_commits`, asignación de commits a sesiones) y puerto `VcsProvider`.
2. Crate `adapter-git` que implementa `VcsProvider` con la CLI de git.
3. Tabla `session_pending` y su repo.
4. `GitService`: fotos al inicio y al cierre de cada sesión, evento `GitRecorded` y consultas.
5. Comandos `session_git` y `git_stats`; UI en historial, panel del proyecto y dashboard.

**Fuera de alcance:** gráfico diario de commits, archivos sin seguimiento (untracked), GitHub/PRs, ramas remotas, otros VCS (el puerto queda listo para ellos).

## Backend

### Dominio (`crates/core/src/domain/git.rs`)
```rust
pub struct FileChange { pub path: String, pub added: u64, pub removed: u64 }
pub struct Commit {
    pub hash: String,
    pub author_name: String,
    pub author_email: String,
    pub ts: DateTime<Utc>,          // fecha de autor
    pub files: Vec<FileChange>,
}
/// Cambios sin commit frente a HEAD: ruta → (añadidas, quitadas).
pub type PendingSnapshot = HashMap<String, (u64, u64)>;

#[serde(rename_all = "camelCase")]
pub struct LineDelta { pub files: u64, pub added: u64, pub removed: u64 }

#[serde(rename_all = "camelCase")]
pub struct GitStats {
    pub author_name: String,
    pub author_email: String,
    pub commits: u64,
    pub files: u64,     // archivos distintos
    pub added: u64,
    pub removed: u64,
}
```
- `pending_delta(start, end) -> LineDelta`: por cada ruta de `end`, `added = max(0, end.a − start.a)` y `removed = max(0, end.r − start.r)` (si falta en `start`, cuenta 0). `files` cuenta las rutas con algún contador > 0. Una ruta que estaba en `start` y ya no está en `end` (se commiteó o se revirtió) aporta 0.
- `aggregate_commits(&[Commit]) -> Vec<GitStats>`: agrupa por `author_email` sin distinguir mayúsculas, con el `author_name` del commit más reciente. `files` cuenta rutas distintas dentro del grupo. Ordena por commits y, si empatan, por `added + removed`, ambos de mayor a menor.
- `commits_in(commits, from, to) -> Vec<&Commit>`: commits con `from <= ts < to`. Para una sesión, `to = ended_at`, o el momento actual si sigue abierta.

### Puerto (`crates/core/src/ports/vcs.rs`)
```rust
pub trait VcsProvider: Send + Sync {
    /// Ok(false) si la ruta no está dentro de un repo. Err(Vcs) si git no está disponible.
    fn is_repo(&self, path: &Path) -> CoreResult<bool>;
    /// Commits de las ramas locales, sin merges, con fecha de autor en [from, to),
    /// limitados a la carpeta `path` (si el proyecto es una subcarpeta del repo).
    fn commits(&self, path: &Path, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<Commit>>;
    /// Cambios sin commit (staged y no staged) frente a HEAD, limitados a `path`.
    fn pending(&self, path: &Path) -> CoreResult<PendingSnapshot>;
}
```
`CoreError` gana la variante `Vcs(String)` (mensaje "git: …").

### Adaptador (`crates/adapter-git`)
- `GitCli` implementa `VcsProvider` ejecutando `git` con `current_dir = path`, sin ventana en Windows (`CREATE_NO_WINDOW`), con `LC_ALL=C` y con un tiempo límite de 10 s (si se supera, se mata el proceso y se devuelve `Vcs("tiempo agotado")`). Si no encuentra el ejecutable, devuelve `Vcs("git no disponible")`.
- `is_repo`: `git rev-parse --is-inside-work-tree`. Una salida distinta de `true` o un código ≠ 0 dan `Ok(false)`.
- `commits`: `git log --branches --no-merges -z --numstat --format=%x1e%H%x1f%an%x1f%ae%x1f%aI --since=<from> -- .`
  - `--since` filtra por fecha de commit, que en commits rebasados es igual o posterior a la de autor; por eso se usa como prefiltro amplio, sin `--until`, y el rango exacto `[from, to)` se aplica después con la fecha de autor.
  - Cada commit empieza con `\x1e` y sus campos van separados por `\x1f`. La cabecera termina en `\0\n` y le siguen sus archivos. `%aI` trae la zona horaria del autor (`-04:00` o `Z`) y se convierte a UTC.
  - Formato `-z` de `--numstat`: `añadidas\tquitadas\truta\0`; en un renombre, `añadidas\tquitadas\t\0vieja\0nueva\0` (se guarda la ruta nueva). Los binarios vienen como `-\t-` y cuentan como archivo con 0 líneas. Ambos formatos se comprobaron con git 2.47 el 2026-11-09, igual que el hecho de que `--since` filtra por fecha de commit.
  - Si el repo no tiene HEAD (recién creado), devuelve una lista vacía.
- `pending`: `git diff <base> --numstat -z -- .`, donde `<base>` es `HEAD` o, si no hay HEAD, el árbol vacío `4b825dc642cb6eb9a060e54bf8d69288fbee4904`. No incluye archivos sin seguimiento.
- El parseo vive en funciones puras (`parse_log`, `parse_numstat`) probadas sin git.

### Esquema (`crates/adapter-sqlite/migrations/006_session_pending.sql`)
```sql
CREATE TABLE session_pending (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id),
    files      INTEGER NOT NULL,
    added      INTEGER NOT NULL,
    removed    INTEGER NOT NULL
);
```
Puerto `SessionPendingRepo { save(session_id, &LineDelta), get_many(&[SessionId]) -> HashMap<SessionId, LineDelta> }`. `save` reemplaza la fila si ya existe. Una sesión sin fila tiene el delta desconocido (la app se cayó, o no había repo).

### Servicio (`crates/core/src/services/git_service.rs`)
`GitService { vcs, projects, sessions, pending_repo, events, starts: Mutex<HashMap<SessionId, PendingSnapshot>>, queue }`.
- **Suscripción al bus:** con `SessionStarted` y `SessionEnded` solo encola un trabajo (el bus prohíbe bloquear). Un hilo `git-worker` lanzado en `lib.rs` llama a `GitService::run_next()` en bucle (cola con `Mutex<VecDeque>` + `Condvar`).
- **Inicio:** si el proyecto es un repo, guarda `pending()` en `starts`.
- **Cierre:** si hay foto inicial, toma `pending()`, calcula `pending_delta`, la guarda, quita la foto de `starts` y publica `DomainEvent::GitRecorded { session_id, project_id }`. Sin foto inicial (repo inexistente, o la app se reinició durante la sesión) no guarda nada. Un error de git se registra como warning y la sesión queda con el delta desconocido.
- Los trabajos se procesan en orden, porque la cola es FIFO. Si `SessionEnded` se publica antes que `SessionStarted` (un proceso que termina al instante), el inicio ve que la sesión ya está cerrada en el repo y no toma la foto, para no dejarla huérfana en memoria.
- Al salir de la app (`RunEvent::Exit`), después de `close_all`, se llama a `GitService::drain()` para procesar en el acto los cierres pendientes.
- **`session_git(project_id, limit) -> Vec<SessionGit>`** (las sesiones de `list_by_project(project_id, limit)`):
  - Si el proyecto no es un repo, devuelve `has_repo = false` para todas.
  - Si lo es, hace un solo `commits(path, min(started_at), max(ended_at o ahora))`, asigna cada commit a cada sesión que lo contiene (con `commits_in`), agrega con `aggregate_commits` y añade el `pending` guardado.
- **`git_stats(project_id: Option<ProjectId>, days) -> GitReport`:**
  - Rango `day_range(now, days)` (`days ∈ {7, 30, 90}`, si no, `Validation`).
  - Para cada proyecto no archivado (o solo el pedido) que sea repo, lee `commits` y agrega.
  - Devuelve `GitReport { by_project: Vec<ProjectGit>, by_author: Vec<GitStats>, without_repo: u32, errors: Vec<ProjectGitError> }`, con `ProjectGit { project_id, name, commits, files, added, removed }` (ordenado por commits) y `ProjectGitError { project_id, name, message }`.
  - El error de un proyecto se anota en `errors` y no impide los demás. Si git no está disponible, la consulta entera falla con `Vcs`.

```rust
#[serde(rename_all = "camelCase")]
pub struct SessionGit {
    pub session_id: SessionId,
    pub has_repo: bool,
    pub commits: Vec<GitStats>,      // por autor
    pub pending: Option<LineDelta>,  // None = desconocido
}
```

### App (`app/src-tauri`)
- `state.rs` crea `GitCli`, `SqliteSessionPendingRepo` y `GitService`, y suscribe el servicio al bus.
- `lib.rs` lanza el hilo `git-worker`.
- Comandos `session_git(project_id)` (las mismas 20 sesiones que `project_sessions`) y `git_stats(days, project_id?)`. Se declaran con `#[tauri::command(async)]`, como `session_start`, para que git no corra en el hilo principal.
- `usage_events.rs` reenvía `GitRecorded` por el mismo evento `usage://recorded`; la UI invalida también las consultas `["git"]`.

## Frontend (`app/src`)
- `types.ts` / `api.ts`: `SessionGit`, `GitStats`, `LineDelta`, `GitReport`; `api.sessionGit`, `api.gitStats`.
- `git.ts` (funciones puras con vitest): `formatGitCell(SessionGit) -> { text, title }` y `sumStats(GitStats[])`.
  - Ejemplo de `text`: `2 commits · +120 −30 · sin commit +40 −5`. Muestra `—` si no hay nada, y `sin commit ?` si el delta es desconocido y hubo commits.
  - `title` lleva una línea por autor.
- **Historial (`MetricsPanel`):** columna **Git** después de Costo, en todas las sesiones (no depende del agente). Una consulta `["git", "sessions", projectId]` para todas las filas, con refresco cada 30 s e invalidada por `GitRecorded`. Si `hasRepo` es falso en todas, la columna no aparece. El `colSpan` de la fila de herramientas pasa a 9.
- **Panel del proyecto, bloque "Git"** (componente `GitPanel`):
  - Selector 7/30/90 días (7 por defecto, recordado en `localStorage` con try/catch).
  - Tarjetas `Stat` con Commits, Archivos, +líneas y −líneas.
  - Tabla por autor (componente `GitAuthorTable`): Autor, Commits, Archivos, +, −.
  - Mensajes "Este proyecto no es un repositorio git", "git no disponible" o "Sin commits en este rango".
- **Dashboard, sección "Git"** (`GitSection`, debajo de Herramientas):
  - Usa el rango del dashboard y el mismo selector de proyecto que `ToolsSection`.
  - Tabla por proyecto (Proyecto, Commits, Archivos, +, −; al hacer clic en el nombre se abre el proyecto) y debajo `GitAuthorTable`.
  - Nota "N proyecto(s) sin git" si `withoutRepo > 0`, y la lista de errores por proyecto si los hay.

## Errores y casos raros
- **git fuera del PATH:** el panel y el dashboard muestran "git no disponible". La columna del historial no aparece. Las fotos de sesión no se toman (warning una vez por sesión).
- **Ruta del proyecto inexistente o que no es un repo:** "sin git"; no se ejecuta `git log`.
- **Repo sin HEAD:** sin commits; lo pendiente se calcula frente al árbol vacío.
- **Repo muy grande o git colgado:** el tiempo límite de 10 s corta la llamada. El proyecto aparece en `errors` y la sesión, con el delta desconocido.
- **Sesiones solapadas en el mismo proyecto:** un commit cuenta en cada sesión que lo contiene. Los totales del proyecto y del dashboard no se duplican, porque salen de un único `git log` del rango.
- **Commit hecho justo después de cerrar la sesión:** no cuenta para la sesión, pero sí para los totales.
- **Un mismo autor con dos emails:** aparece como dos autores. Unificarlos (con `.mailmap`, que `%an/%ae` no aplica) queda fuera de alcance.
- **La app se cae a mitad de sesión:** al reabrirla, la sesión muestra sus commits y "sin commit ?".

## Pruebas
- **core (TDD):**
  - `pending_delta`: archivo nuevo, archivo commiteado durante la sesión, archivo que encoge y archivo sin cambios.
  - `aggregate_commits`: emails con mayúsculas distintas, archivos únicos y orden.
  - `commits_in` con sesiones solapadas y en curso.
  - `GitService` con un `FakeVcs`: foto al iniciar y al cerrar, `GitRecorded` publicado, sesión sin foto inicial, proyecto sin repo y error de git. Más `session_git` y `git_stats` con su validación de rango, `without_repo` y `errors`.
- **adapter-git:**
  - Pruebas puras de `parse_log` y `parse_numstat`: binarios, renombres y rutas con espacios y acentos.
  - Integración con repos reales en `tempdir` (`git init` con `core.autocrlf=false` para que los conteos no dependan de la configuración de la máquina, `GIT_AUTHOR_DATE`/`GIT_COMMITTER_DATE` fijados, dos autores): rango por fecha de autor, merges excluidos, ramas locales incluidas, subcarpeta, repo sin HEAD, ruta que no es repo y cambios staged y no staged en `pending`.
- **adapter-sqlite:** `session_pending` (guardar, reemplazar y `get_many` con ids ausentes) y la migración 006 sobre una base con datos del plan 4.
- **vitest:** `formatGitCell` (vacío, solo commits, solo pendiente, desconocido) y `sumStats`.
- **Manual (última task):** en `rcore-be`:
  1. Abrir una sesión, hacer un cambio y un commit, y cerrar: la columna Git muestra el commit y lo que quedó sin commit.
  2. El bloque Git del proyecto muestra autores en 7/30/90 días.
  3. El dashboard lista `BE Backend` y avisa "2 proyecto(s) sin git".
  4. La consola no muestra errores.
