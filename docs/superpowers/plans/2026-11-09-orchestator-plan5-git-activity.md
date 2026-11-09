# Orchestator — Plan 5: Actividad de git — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Mostrar commits, archivos y líneas +/- (por autor) en cada sesión, en el panel del proyecto y en el dashboard. Por sesión también se muestran las líneas que cambiaron sin commit.

**Architecture:** Un puerto `VcsProvider` en `core` y un crate nuevo `adapter-git` que ejecuta la CLI de `git`. Los commits se leen bajo demanda con `git log`; solo se guarda en SQLite el delta sin commit de cada sesión (foto al inicio y al cierre, tomada por `GitService` en un hilo propio).

**Tech Stack:** Rust 2024 (workspace), rusqlite, chrono, Tauri 2, React + TS + TanStack Query, vitest.

**Spec:** `docs/superpowers/specs/2026-11-09-orchestator-plan5-git-activity-design.md`

## Global Constraints

- `core` no depende de ningún adaptador; `adapter-git` depende solo de `orchestator-core` (y de `chrono`).
- No se añaden dependencias externas nuevas (`std::process::Command`; nada de `git2` ni `gix`).
- Se usa siempre la **fecha de autor** (`%aI`); `--since` solo como prefiltro amplio y sin `--until`.
- Rangos válidos: `DASHBOARD_RANGES = [7, 30, 90]`; si no, `CoreError::Validation`.
- Mensaje exacto cuando falta git: `CoreError::Vcs("git no disponible")` (se muestra como `git: git no disponible`).
- Tiempo límite por llamada a git: 10 s. Sin ventana de consola en Windows (`creation_flags(0x0800_0000)`).
- Variables de entorno en cada llamada: `LC_ALL=C` y `GIT_OPTIONAL_LOCKS=0` (no tomar el lock del índice mientras el agente trabaja).
- Los suscriptores del `EventBus` no bloquean: solo encolan.
- Textos de UI en español, como el resto de la app.
- Verificación al final de cada task: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`; en tasks de frontend también `pnpm -C app test` y `pnpm -C app build`.
- Commits con la línea `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` al final del mensaje.

## Mapa de archivos

| Archivo | Responsabilidad |
|---|---|
| `crates/core/src/domain/git.rs` (nuevo) | Tipos y funciones puras: `Commit`, `PendingSnapshot`, `pending_delta`, `totals`, `aggregate_commits`, `commits_in`, DTOs. |
| `crates/core/src/ports/vcs.rs` (nuevo) | `VcsProvider`, `SessionPendingRepo`. |
| `crates/core/src/error.rs` | Variante `Vcs`. |
| `crates/core/src/events.rs` | `DomainEvent::GitRecorded`. |
| `crates/core/src/testing.rs` | `FakeVcs`, `InMemorySessionPendingRepo`, `commit(...)`. |
| `crates/core/src/services/git_service.rs` (nuevo) | Cola de trabajos, fotos, `session_git`, `git_stats`. |
| `crates/adapter-git/` (nuevo crate) | `parse.rs` (parseo puro) y `cli.rs` (`GitCli`). |
| `crates/adapter-sqlite/migrations/006_session_pending.sql`, `src/pending.rs` (nuevos) | Tabla y repo del delta. |
| `app/src-tauri/src/{state,lib,commands,usage_events}.rs` | Composición, hilo `git-worker`, comandos, reenvío del evento. |
| `app/src/git.ts`, `git.test.ts`, `prefs.ts` (nuevos) | Formato y suma; preferencias en `localStorage`. |
| `app/src/components/{GitAuthorTable,GitPanel}.tsx`, `dashboard/GitSection.tsx` (nuevos) | UI. |
| `app/src/components/MetricsPanel.tsx`, `dashboard/Dashboard.tsx`, `App.tsx`, `api.ts`, `types.ts`, `styles.css` | Integración. |

---

### Task 1: Dominio de git (funciones puras)

**Files:**
- Create: `crates/core/src/domain/git.rs`
- Modify: `crates/core/src/domain/mod.rs`

**Interfaces:**
- Produces:
  - `FileChange { path: String, added: u64, removed: u64 }`
  - `Commit { hash, author_name, author_email: String, ts: DateTime<Utc>, files: Vec<FileChange> }`
  - `type PendingSnapshot = HashMap<String, (u64, u64)>`
  - `LineDelta { files, added, removed: u64 }` (serde camelCase)
  - `GitTotals { commits, files, added, removed: u64 }` (serde camelCase)
  - `GitStats { author_name, author_email: String, #[serde(flatten)] totals: GitTotals }`
  - `SessionGit { session_id: SessionId, has_repo: bool, commits: Vec<GitStats>, pending: Option<LineDelta> }`
  - `ProjectGit { project_id: ProjectId, name: String, #[serde(flatten)] totals: GitTotals }`
  - `ProjectGitError { project_id: ProjectId, name: String, message: String }`
  - `GitReport { by_project: Vec<ProjectGit>, by_author: Vec<GitStats>, without_repo: u32, errors: Vec<ProjectGitError> }`
  - `fn pending_delta(start: &PendingSnapshot, end: &PendingSnapshot) -> LineDelta`
  - `fn totals<'a>(commits: impl IntoIterator<Item = &'a Commit>) -> GitTotals`
  - `fn aggregate_commits<'a>(commits: impl IntoIterator<Item = &'a Commit>) -> Vec<GitStats>`
  - `fn commits_in(commits: &[Commit], from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<&Commit>`

- [ ] **Step 1: Escribir los tests que fallan**

Crea `crates/core/src/domain/git.rs` solo con el módulo de tests (el resto se añade en el Step 3):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};

    fn t(secs: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 9, 12, 0, 0).unwrap() + Duration::seconds(secs)
    }

    fn snap(entries: &[(&str, u64, u64)]) -> PendingSnapshot {
        entries.iter().map(|(p, a, r)| (p.to_string(), (*a, *r))).collect()
    }

    fn c(hash: &str, email: &str, name: &str, secs: i64, files: &[(&str, u64, u64)]) -> Commit {
        Commit {
            hash: hash.into(),
            author_name: name.into(),
            author_email: email.into(),
            ts: t(secs),
            files: files
                .iter()
                .map(|(p, a, r)| FileChange { path: p.to_string(), added: *a, removed: *r })
                .collect(),
        }
    }

    #[test]
    fn pending_delta_counts_only_growth_per_file() {
        let start = snap(&[("viejo.rs", 500, 10), ("encoge.rs", 30, 30), ("igual.rs", 5, 1)]);
        let end = snap(&[("viejo.rs", 520, 10), ("encoge.rs", 10, 40), ("igual.rs", 5, 1), ("nuevo.rs", 7, 0)]);
        assert_eq!(
            pending_delta(&start, &end),
            LineDelta { files: 3, added: 27, removed: 10 }
        );
    }

    #[test]
    fn pending_delta_ignores_files_committed_during_the_session() {
        let start = snap(&[("a.rs", 100, 0)]);
        assert_eq!(pending_delta(&start, &snap(&[])), LineDelta::default());
    }

    #[test]
    fn totals_count_distinct_files() {
        let list = [
            c("1", "a@x", "A", 0, &[("a.rs", 3, 1), ("b.rs", 1, 0)]),
            c("2", "a@x", "A", 10, &[("a.rs", 2, 2)]),
        ];
        assert_eq!(
            totals(&list),
            GitTotals { commits: 2, files: 2, added: 6, removed: 3 }
        );
    }

    #[test]
    fn aggregate_groups_by_email_ignoring_case_with_latest_name_and_sorts() {
        let list = [
            c("1", "Ana@X.com", "ana vieja", 0, &[("a.rs", 1, 0)]),
            c("2", "ana@x.com", "Ana", 20, &[("b.rs", 1, 0)]),
            c("3", "bo@x.com", "Bo", 10, &[("c.rs", 50, 0)]),
            c("4", "cy@x.com", "Cy", 5, &[("d.rs", 1, 1)]),
        ];
        let stats = aggregate_commits(&list);
        let names: Vec<&str> = stats.iter().map(|s| s.author_name.as_str()).collect();
        // Ana: 2 commits; Bo y Cy: 1, desempata por líneas (Bo 50 > Cy 2).
        assert_eq!(names, vec!["Ana", "Bo", "Cy"]);
        assert_eq!(stats[0].author_email, "ana@x.com");
        assert_eq!(stats[0].totals, GitTotals { commits: 2, files: 2, added: 2, removed: 0 });
    }

    #[test]
    fn commits_in_uses_half_open_range() {
        let list = [c("1", "a", "A", 0, &[]), c("2", "a", "A", 60, &[]), c("3", "a", "A", 120, &[])];
        let hashes: Vec<&str> = commits_in(&list, t(0), t(120)).iter().map(|c| c.hash.as_str()).collect();
        assert_eq!(hashes, vec!["1", "2"]);
    }

    #[test]
    fn dtos_serialize_flat_and_camel_case() {
        let s = GitStats {
            author_name: "Ana".into(),
            author_email: "a@x".into(),
            totals: GitTotals { commits: 1, files: 2, added: 3, removed: 4 },
        };
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::json!({"authorName":"Ana","authorEmail":"a@x","commits":1,"files":2,"added":3,"removed":4})
        );
    }
}
```

Añade en `crates/core/src/domain/mod.rs` `mod git;` y `pub use git::*;` (en orden alfabético con los demás).

- [ ] **Step 2: Ejecutar y ver que falla**

Run: `cargo test -p orchestator-core domain::git`
Expected: FAIL de compilación (`cannot find type PendingSnapshot`, `pending_delta`…).

- [ ] **Step 3: Implementación mínima**

Al principio de `crates/core/src/domain/git.rs` (encima de los tests):

```rust
//! Actividad de git: commits, cambios sin commit y agregados por autor.
use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{ProjectId, SessionId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    pub added: u64,
    pub removed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub author_name: String,
    pub author_email: String,
    /// Fecha de autor.
    pub ts: DateTime<Utc>,
    pub files: Vec<FileChange>,
}

/// Cambios sin commit frente a HEAD: ruta → (añadidas, quitadas).
pub type PendingSnapshot = HashMap<String, (u64, u64)>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineDelta {
    pub files: u64,
    pub added: u64,
    pub removed: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitTotals {
    pub commits: u64,
    /// Archivos distintos.
    pub files: u64,
    pub added: u64,
    pub removed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStats {
    pub author_name: String,
    pub author_email: String,
    #[serde(flatten)]
    pub totals: GitTotals,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionGit {
    pub session_id: SessionId,
    pub has_repo: bool,
    /// Por autor.
    pub commits: Vec<GitStats>,
    /// `None` = desconocido (sin foto inicial o sin repo).
    pub pending: Option<LineDelta>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGit {
    pub project_id: ProjectId,
    pub name: String,
    #[serde(flatten)]
    pub totals: GitTotals,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGitError {
    pub project_id: ProjectId,
    pub name: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitReport {
    pub by_project: Vec<ProjectGit>,
    pub by_author: Vec<GitStats>,
    pub without_repo: u32,
    pub errors: Vec<ProjectGitError>,
}

/// Lo que creció sin commit durante la sesión, archivo por archivo.
/// Un archivo que estaba pendiente y ya no está (se commiteó) aporta 0.
pub fn pending_delta(start: &PendingSnapshot, end: &PendingSnapshot) -> LineDelta {
    let mut delta = LineDelta::default();
    for (path, &(added, removed)) in end {
        let (a0, r0) = start.get(path).copied().unwrap_or((0, 0));
        let (da, dr) = (added.saturating_sub(a0), removed.saturating_sub(r0));
        if da > 0 || dr > 0 {
            delta.files += 1;
            delta.added += da;
            delta.removed += dr;
        }
    }
    delta
}

pub fn totals<'a>(commits: impl IntoIterator<Item = &'a Commit>) -> GitTotals {
    let mut t = GitTotals::default();
    let mut files = HashSet::new();
    for c in commits {
        t.commits += 1;
        for f in &c.files {
            files.insert(f.path.as_str());
            t.added += f.added;
            t.removed += f.removed;
        }
    }
    t.files = files.len() as u64;
    t
}

/// Por email (sin distinguir mayúsculas), con el nombre del commit más reciente.
/// Orden: commits y luego líneas tocadas, de mayor a menor; después, por nombre.
pub fn aggregate_commits<'a>(commits: impl IntoIterator<Item = &'a Commit>) -> Vec<GitStats> {
    let mut groups: HashMap<String, Vec<&Commit>> = HashMap::new();
    for c in commits {
        groups.entry(c.author_email.to_lowercase()).or_default().push(c);
    }
    let mut out: Vec<GitStats> = groups
        .into_iter()
        .map(|(email, list)| {
            let latest = list.iter().max_by_key(|c| c.ts).expect("grupo no vacío");
            GitStats {
                author_name: latest.author_name.clone(),
                author_email: email,
                totals: totals(list.iter().copied()),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.totals
            .commits
            .cmp(&a.totals.commits)
            .then((b.totals.added + b.totals.removed).cmp(&(a.totals.added + a.totals.removed)))
            .then(a.author_name.cmp(&b.author_name))
    });
    out
}

/// Commits con `from <= ts < to`.
pub fn commits_in(commits: &[Commit], from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<&Commit> {
    commits.iter().filter(|c| c.ts >= from && c.ts < to).collect()
}
```

Nota: `totals(&list)` en los tests funciona porque `&[Commit; N]` implementa `IntoIterator<Item = &Commit>`.

- [ ] **Step 4: Ejecutar y ver que pasa**

Run: `cargo test -p orchestator-core domain::git`
Expected: PASS (6 tests).

- [ ] **Step 5: Verificación y commit**

Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`

```bash
git add crates/core/src/domain/git.rs crates/core/src/domain/mod.rs
git commit -m "feat(core): dominio de actividad de git"
```

---

### Task 2: Puertos, error, evento y fakes

**Files:**
- Create: `crates/core/src/ports/vcs.rs`
- Modify: `crates/core/src/ports/mod.rs`, `crates/core/src/error.rs`, `crates/core/src/events.rs`, `crates/core/src/testing.rs`

**Interfaces:**
- Consumes: tipos de Task 1.
- Produces:
  - `pub const GIT_UNAVAILABLE: &str = "git no disponible";` (en `ports::vcs`)
  - `trait VcsProvider: Send + Sync { fn is_repo(&self, path: &Path) -> CoreResult<bool>; fn commits(&self, path: &Path, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<Commit>>; fn pending(&self, path: &Path) -> CoreResult<PendingSnapshot>; }`
  - `trait SessionPendingRepo: Send + Sync { fn save(&self, session_id: &SessionId, delta: &LineDelta) -> CoreResult<()>; fn get_many(&self, ids: &[SessionId]) -> CoreResult<HashMap<SessionId, LineDelta>>; }`
  - `CoreError::Vcs(String)` con `#[error("git: {0}")]`
  - `DomainEvent::GitRecorded { session_id: SessionId, project_id: ProjectId }`
  - En `testing`: `FakeVcs`, `InMemorySessionPendingRepo`, `fn commit(hash, email, ts, files: &[(&str, u64, u64)]) -> Commit`

- [ ] **Step 1: Test que falla del fake (asegura su semántica de rango)**

Al final de `crates/core/src/testing.rs`, añade el bloque de fakes **y** su test. Primero solo el test, para verlo fallar:

```rust
#[cfg(test)]
mod git_fake_tests {
    use super::*;
    use crate::ports::VcsProvider;
    use chrono::TimeZone;

    #[test]
    fn fake_vcs_filters_commits_by_half_open_range_and_pops_snapshots() {
        let vcs = FakeVcs::default();
        let dir = std::env::temp_dir();
        vcs.add_repo(&dir);
        let t0 = Utc.with_ymd_and_hms(2026, 11, 9, 12, 0, 0).unwrap();
        vcs.push_commit(commit("1", "a@x", t0, &[("a.rs", 1, 0)]));
        vcs.push_commit(commit("2", "a@x", t0 + Duration::seconds(60), &[]));
        assert!(vcs.is_repo(&dir).unwrap());
        let got = vcs.commits(&dir, t0, t0 + Duration::seconds(60)).unwrap();
        assert_eq!(got.len(), 1);
        vcs.push_pending([("a.rs".to_string(), (1, 0))].into());
        assert_eq!(vcs.pending(&dir).unwrap().len(), 1);
        assert!(vcs.pending(&dir).unwrap().is_empty());
        vcs.set_unavailable();
        assert_eq!(vcs.is_repo(&dir), Err(CoreError::Vcs(GIT_UNAVAILABLE.into())));
    }
}
```

- [ ] **Step 2: Ejecutar y ver que falla**

Run: `cargo test -p orchestator-core git_fake_tests`
Expected: FAIL de compilación (`FakeVcs` no existe).

- [ ] **Step 3: Implementación**

`crates/core/src/error.rs`, nueva variante al final del enum:

```rust
    #[error("git: {0}")]
    Vcs(String),
```

`crates/core/src/ports/vcs.rs`:

```rust
use std::collections::HashMap;
use std::path::Path;

use chrono::{DateTime, Utc};

use crate::CoreResult;
use crate::domain::{Commit, LineDelta, PendingSnapshot, SessionId};

/// Mensaje de `CoreError::Vcs` cuando no se encuentra el ejecutable de git.
pub const GIT_UNAVAILABLE: &str = "git no disponible";

/// Punto de extensión para el control de versiones (git hoy; otros VCS o GitHub después).
pub trait VcsProvider: Send + Sync {
    /// `Ok(false)` si la ruta no está dentro de un repo (o no existe).
    /// `Err(Vcs(GIT_UNAVAILABLE))` si no hay git.
    fn is_repo(&self, path: &Path) -> CoreResult<bool>;
    /// Commits de las ramas locales, sin merges, con fecha de autor en `[from, to)`,
    /// limitados a la carpeta `path`.
    fn commits(&self, path: &Path, from: DateTime<Utc>, to: DateTime<Utc>)
    -> CoreResult<Vec<Commit>>;
    /// Cambios sin commit (staged y no staged) frente a HEAD, limitados a `path`.
    fn pending(&self, path: &Path) -> CoreResult<PendingSnapshot>;
}

/// Delta sin commit guardado al cerrar cada sesión.
pub trait SessionPendingRepo: Send + Sync {
    /// Reemplaza la fila si ya existe.
    fn save(&self, session_id: &SessionId, delta: &LineDelta) -> CoreResult<()>;
    /// Solo devuelve las sesiones que tienen fila.
    fn get_many(&self, ids: &[SessionId]) -> CoreResult<HashMap<SessionId, LineDelta>>;
}
```

`crates/core/src/ports/mod.rs`: añade `mod vcs;` y `pub use vcs::*;`.

`crates/core/src/events.rs`, nueva variante al final de `DomainEvent`:

```rust
    /// Se guardó el delta sin commit de una sesión cerrada.
    GitRecorded {
        session_id: SessionId,
        project_id: ProjectId,
    },
```

Al final de `crates/core/src/testing.rs` (encima del módulo de test del Step 1):

```rust
use std::path::{Path, PathBuf};

use crate::domain::{Commit, FileChange, LineDelta, PendingSnapshot};
use crate::ports::{GIT_UNAVAILABLE, SessionPendingRepo, VcsProvider};

pub fn commit(hash: &str, email: &str, ts: DateTime<Utc>, files: &[(&str, u64, u64)]) -> Commit {
    Commit {
        hash: hash.into(),
        author_name: email.split('@').next().unwrap_or(email).into(),
        author_email: email.into(),
        ts,
        files: files
            .iter()
            .map(|(p, a, r)| FileChange { path: p.to_string(), added: *a, removed: *r })
            .collect(),
    }
}

/// VCS controlado por el test. `pending` devuelve las fotos encoladas en orden
/// (vacía si no quedan). Cuenta las llamadas a `pending`.
#[derive(Default)]
pub struct FakeVcs {
    repos: Mutex<HashSet<PathBuf>>,
    commits: Mutex<Vec<Commit>>,
    snapshots: Mutex<VecDeque<PendingSnapshot>>,
    pending_calls: AtomicUsize,
    unavailable: AtomicBool,
    fail_commits: AtomicBool,
    fail_pending: AtomicBool,
}

impl FakeVcs {
    pub fn add_repo(&self, path: &Path) {
        self.repos.lock().unwrap().insert(path.to_path_buf());
    }
    pub fn push_commit(&self, c: Commit) {
        self.commits.lock().unwrap().push(c);
    }
    pub fn push_pending(&self, s: PendingSnapshot) {
        self.snapshots.lock().unwrap().push_back(s);
    }
    pub fn set_unavailable(&self) {
        self.unavailable.store(true, Ordering::SeqCst);
    }
    pub fn fail_commits(&self) {
        self.fail_commits.store(true, Ordering::SeqCst);
    }
    pub fn fail_pending(&self) {
        self.fail_pending.store(true, Ordering::SeqCst);
    }
    pub fn pending_calls(&self) -> usize {
        self.pending_calls.load(Ordering::SeqCst)
    }
}

impl VcsProvider for FakeVcs {
    fn is_repo(&self, path: &Path) -> CoreResult<bool> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(CoreError::Vcs(GIT_UNAVAILABLE.into()));
        }
        Ok(self.repos.lock().unwrap().contains(path))
    }
    fn commits(&self, _path: &Path, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<Commit>> {
        if self.fail_commits.load(Ordering::SeqCst) {
            return Err(CoreError::Vcs("log roto".into()));
        }
        Ok(self
            .commits
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.ts >= from && c.ts < to)
            .cloned()
            .collect())
    }
    fn pending(&self, _path: &Path) -> CoreResult<PendingSnapshot> {
        self.pending_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_pending.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Vcs("diff roto".into()));
        }
        Ok(self.snapshots.lock().unwrap().pop_front().unwrap_or_default())
    }
}

#[derive(Default)]
pub struct InMemorySessionPendingRepo {
    rows: Mutex<HashMap<SessionId, LineDelta>>,
}

impl InMemorySessionPendingRepo {
    pub fn get(&self, id: &SessionId) -> Option<LineDelta> {
        self.rows.lock().unwrap().get(id).copied()
    }
}

impl SessionPendingRepo for InMemorySessionPendingRepo {
    fn save(&self, id: &SessionId, delta: &LineDelta) -> CoreResult<()> {
        self.rows.lock().unwrap().insert(*id, *delta);
        Ok(())
    }
    fn get_many(&self, ids: &[SessionId]) -> CoreResult<HashMap<SessionId, LineDelta>> {
        let rows = self.rows.lock().unwrap();
        Ok(ids.iter().filter_map(|id| rows.get(id).map(|d| (*id, *d))).collect())
    }
}
```

(`VecDeque`, `AtomicUsize`, `AtomicBool`, `Ordering`, `HashSet`, `HashMap`, `Mutex` y `Duration` ya están importados más arriba en `testing.rs`; si el compilador avisa de un `use` duplicado, quita el nuevo.)

- [ ] **Step 4: Ejecutar y ver que pasa**

Run: `cargo test --workspace`
Expected: PASS. Si algún `match` exhaustivo sobre `DomainEvent` o `CoreError` deja de compilar, añade el brazo que falte (hoy todos usan `_ =>`).

- [ ] **Step 5: Verificación y commit**

Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`

```bash
git add crates/core
git commit -m "feat(core): puertos VcsProvider y SessionPendingRepo, evento GitRecorded y fakes"
```

---

### Task 3: Crate `adapter-git`

**Files:**
- Create: `crates/adapter-git/Cargo.toml`, `crates/adapter-git/src/lib.rs`, `crates/adapter-git/src/parse.rs`, `crates/adapter-git/src/cli.rs`, `crates/adapter-git/tests/cli.rs`
- Modify: `Cargo.toml` (workspace)

**Interfaces:**
- Consumes: `VcsProvider`, `GIT_UNAVAILABLE`, `Commit`, `FileChange`, `PendingSnapshot`, `CoreError::Vcs`.
- Produces: `orchestator_git::GitCli` con `GitCli::new() -> Self` (programa `git`, 10 s) y `GitCli::with_program(program: impl Into<OsString>, timeout: Duration) -> Self`; `impl VcsProvider for GitCli`.

- [ ] **Step 1: Crear el crate y los tests de parseo que fallan**

`Cargo.toml` del workspace, en `[workspace.dependencies]`:

```toml
orchestator-git = { path = "crates/adapter-git" }
```

`crates/adapter-git/Cargo.toml`:

```toml
[package]
name = "orchestator-git"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
orchestator-core.workspace = true
chrono.workspace = true

[dev-dependencies]
tempfile.workspace = true
```

`crates/adapter-git/src/lib.rs`:

```rust
//! Adaptador de git: implementa `VcsProvider` ejecutando la CLI de `git`.
mod cli;
mod parse;

pub use cli::GitCli;
```

`crates/adapter-git/src/parse.rs`, solo los tests por ahora:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    #[test]
    fn numstat_handles_plain_binary_rename_and_odd_paths() {
        // Literal de texto (no `b"..."`): los byte strings no admiten "ñ".
        let raw = "3\t1\tsrc/a.rs\0-\t-\tlogo.png\0\
1\t0\t\0viejo.txt\0nuevo.txt\0\
2\t2\tcarpeta con espacios/ñandú.md\0";
        let files = parse_numstat(raw.as_bytes());
        let got: Vec<(&str, u64, u64)> =
            files.iter().map(|f| (f.path.as_str(), f.added, f.removed)).collect();
        assert_eq!(
            got,
            vec![
                ("src/a.rs", 3, 1),
                ("logo.png", 0, 0),
                ("nuevo.txt", 1, 0),
                ("carpeta con espacios/ñandú.md", 2, 2),
            ]
        );
    }

    #[test]
    fn log_parses_headers_files_and_commits_without_files() {
        // Formato real de `git log -z --numstat --format=%x1e%H%x1f%an%x1f%ae%x1f%aI`
        // (comprobado con git 2.47): cabecera, `\0\n`, numstat con `-z`.
        let raw = "\x1eaaa\x1fAna\x1fana@x\x1f2026-11-09T18:23:09-04:00\0\n1\t0\t\0a.txt\0b.txt\0\
\x1ebbb\x1fBo\x1fbo@x\x1f2026-01-01T10:00:00Z\0\n4\t0\ta.txt\0\
\x1eccc\x1fCy\x1fcy@x\x1f2026-01-02T10:00:00Z\0";
        let commits = parse_log(raw.as_bytes()).unwrap();
        assert_eq!(commits.len(), 3);
        assert_eq!(commits[0].hash, "aaa");
        assert_eq!(commits[0].author_name, "Ana");
        assert_eq!(commits[0].author_email, "ana@x");
        assert_eq!(commits[0].ts, Utc.with_ymd_and_hms(2026, 11, 9, 22, 23, 9).unwrap());
        assert_eq!(commits[0].files[0].path, "b.txt");
        assert_eq!(commits[1].files[0].added, 4);
        assert!(commits[2].files.is_empty());
    }

    #[test]
    fn log_rejects_a_bad_date() {
        let raw = "\x1eaaa\x1fAna\x1fana@x\x1fayer\0";
        assert!(parse_log(raw.as_bytes()).is_err());
    }

    #[test]
    fn pending_snapshot_keys_by_path() {
        let snap = pending_snapshot(b"5\t0\tb.txt\0-\t-\timg.png\0");
        assert_eq!(snap.get("b.txt"), Some(&(5, 0)));
        assert_eq!(snap.get("img.png"), Some(&(0, 0)));
    }
}
```

`crates/adapter-git/src/cli.rs`, vacío salvo `use` (se completa en el Step 6):

```rust
pub struct GitCli;
```

- [ ] **Step 2: Ejecutar y ver que falla**

Run: `cargo test -p orchestator-git`
Expected: FAIL de compilación (`parse_numstat`, `parse_log`, `pending_snapshot` no existen).

- [ ] **Step 3: Implementar el parseo**

Encima de los tests en `parse.rs`:

```rust
//! Parseo puro de la salida de git (`-z`), sin ejecutar procesos.
use chrono::{DateTime, Utc};
use orchestator_core::domain::{Commit, FileChange, PendingSnapshot};
use orchestator_core::{CoreError, CoreResult};

const RECORD: char = '\x1e';
const FIELD: char = '\x1f';

/// `añadidas\tquitadas\truta\0`, o en un renombre `añadidas\tquitadas\t\0vieja\0nueva\0`
/// (se queda con la nueva). Binarios (`-`) cuentan 0 líneas.
pub(crate) fn parse_numstat(raw: &[u8]) -> Vec<FileChange> {
    let text = String::from_utf8_lossy(raw);
    let mut tokens = text.split('\0');
    let mut out = Vec::new();
    while let Some(token) = tokens.next() {
        let token = token.trim_start_matches('\n');
        if token.is_empty() {
            continue;
        }
        let mut parts = token.splitn(3, '\t');
        let (Some(a), Some(r), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let path = if path.is_empty() {
            let _old = tokens.next();
            match tokens.next() {
                Some(new) => new.to_string(),
                None => continue,
            }
        } else {
            path.to_string()
        };
        out.push(FileChange {
            path,
            added: a.parse().unwrap_or(0),
            removed: r.parse().unwrap_or(0),
        });
    }
    out
}

pub(crate) fn pending_snapshot(raw: &[u8]) -> PendingSnapshot {
    parse_numstat(raw)
        .into_iter()
        .map(|f| (f.path, (f.added, f.removed)))
        .collect()
}

/// Salida de `git log -z --numstat --format=%x1e%H%x1f%an%x1f%ae%x1f%aI`.
pub(crate) fn parse_log(raw: &[u8]) -> CoreResult<Vec<Commit>> {
    let text = String::from_utf8_lossy(raw);
    let mut out = Vec::new();
    for record in text.split(RECORD).filter(|r| !r.trim().is_empty()) {
        let (header, files) = record.split_once('\0').unwrap_or((record, ""));
        let fields: Vec<&str> = header.split(FIELD).collect();
        let [hash, name, email, date] = fields.as_slice() else {
            return Err(CoreError::Vcs(format!("cabecera de commit inesperada: {header:?}")));
        };
        let ts = DateTime::parse_from_rfc3339(date.trim())
            .map_err(|e| CoreError::Vcs(format!("fecha inválida '{date}': {e}")))?
            .with_timezone(&Utc);
        out.push(Commit {
            hash: hash.trim().to_string(),
            author_name: name.to_string(),
            author_email: email.to_string(),
            ts,
            files: parse_numstat(files.as_bytes()),
        });
    }
    Ok(out)
}
```

- [ ] **Step 4: Ejecutar y ver que pasa**

Run: `cargo test -p orchestator-git`
Expected: PASS (4 tests).

- [ ] **Step 5: Tests de integración con repos reales (fallan)**

`crates/adapter-git/tests/cli.rs`:

```rust
use std::path::Path;
use std::process::Command;

use chrono::{DateTime, TimeZone, Utc};
use orchestator_core::CoreError;
use orchestator_core::ports::{GIT_UNAVAILABLE, VcsProvider};
use orchestator_git::GitCli;

fn git(dir: &Path, args: &[&str], date: Option<&str>) {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(dir);
    if let Some(d) = date {
        cmd.env("GIT_AUTHOR_DATE", d).env("GIT_COMMITTER_DATE", d);
    }
    let out = cmd.output().expect("git en el PATH");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"], None);
    git(dir.path(), &["config", "core.autocrlf", "false"], None);
    git(dir.path(), &["config", "user.email", "ana@x"], None);
    git(dir.path(), &["config", "user.name", "Ana"], None);
    dir
}

fn write(dir: &Path, name: &str, lines: usize) {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, "x\n".repeat(lines)).unwrap();
}

fn commit_all(dir: &Path, msg: &str, date: &str) {
    git(dir, &["add", "-A"], None);
    git(dir, &["commit", "-q", "-m", msg], Some(date));
}

fn utc(d: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(d).unwrap().with_timezone(&Utc)
}

#[test]
fn not_a_repo_and_missing_path_are_false() {
    let dir = tempfile::tempdir().unwrap();
    let cli = GitCli::new();
    assert!(!cli.is_repo(dir.path()).unwrap());
    assert!(!cli.is_repo(&dir.path().join("no-existe")).unwrap());
}

#[test]
fn missing_git_binary_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let cli = GitCli::with_program("git-que-no-existe", std::time::Duration::from_secs(10));
    assert_eq!(cli.is_repo(dir.path()), Err(CoreError::Vcs(GIT_UNAVAILABLE.into())));
}

#[test]
fn repo_without_head_has_no_commits_and_pending_against_empty_tree() {
    let dir = repo();
    write(dir.path(), "a.txt", 3);
    git(dir.path(), &["add", "a.txt"], None);
    let cli = GitCli::new();
    assert!(cli.is_repo(dir.path()).unwrap());
    let from = Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap();
    assert!(cli.commits(dir.path(), from, Utc::now()).unwrap().is_empty());
    assert_eq!(cli.pending(dir.path()).unwrap().get("a.txt"), Some(&(3, 0)));
}

#[test]
fn commits_use_author_date_all_local_branches_and_skip_merges() {
    let dir = repo();
    let d = dir.path();
    write(d, "a.txt", 4);
    // Autor en enero, commit en marzo: cuenta en enero.
    git(d, &["add", "-A"], None);
    let mut cmd = Command::new("git");
    cmd.args(["commit", "-q", "-m", "c1"])
        .current_dir(d)
        .env("GIT_AUTHOR_DATE", "2026-01-10T10:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-03-01T10:00:00Z");
    assert!(cmd.output().unwrap().status.success());
    git(d, &["checkout", "-q", "-b", "feature"], None);
    write(d, "b.txt", 2);
    commit_all(d, "c2", "2026-01-11T10:00:00Z");
    git(d, &["checkout", "-q", "main"], None);
    write(d, "c.txt", 1);
    commit_all(d, "c3", "2026-01-12T10:00:00Z");
    git(d, &["merge", "-q", "--no-ff", "-m", "merge", "feature"], Some("2026-01-13T10:00:00Z"));

    let cli = GitCli::new();
    let jan = cli
        .commits(d, utc("2026-01-01T00:00:00Z"), utc("2026-02-01T00:00:00Z"))
        .unwrap();
    assert_eq!(jan.len(), 3, "c1, c2 (rama feature) y c3; el merge no cuenta");
    assert!(jan.iter().all(|c| c.files.len() == 1));
    assert!(jan.iter().all(|c| c.author_email == "ana@x"));
    let only_11 = cli
        .commits(d, utc("2026-01-11T00:00:00Z"), utc("2026-01-12T00:00:00Z"))
        .unwrap();
    assert_eq!(only_11.len(), 1);
    assert_eq!(only_11[0].files[0].path, "b.txt");
    assert_eq!(only_11[0].files[0].added, 2);
}

#[test]
fn subfolder_limits_commits_and_pending() {
    let dir = repo();
    let d = dir.path();
    write(d, "fuera.txt", 1);
    write(d, "sub/dentro.txt", 2);
    commit_all(d, "c1", "2026-01-10T10:00:00Z");
    let cli = GitCli::new();
    let sub = d.join("sub");
    let all = cli
        .commits(&sub, utc("2026-01-01T00:00:00Z"), utc("2026-02-01T00:00:00Z"))
        .unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].files.len(), 1, "solo el archivo de la subcarpeta");
    write(d, "fuera.txt", 5);
    write(d, "sub/dentro.txt", 4);
    let snap = cli.pending(&sub).unwrap();
    assert_eq!(snap.len(), 1);
}

#[test]
fn pending_includes_staged_and_unstaged_but_not_untracked() {
    let dir = repo();
    let d = dir.path();
    write(d, "a.txt", 2);
    write(d, "b.txt", 2);
    commit_all(d, "c1", "2026-01-10T10:00:00Z");
    write(d, "a.txt", 5); // no staged
    write(d, "b.txt", 3);
    git(d, &["add", "b.txt"], None); // staged
    write(d, "nuevo.txt", 9); // sin seguimiento
    let snap = GitCli::new().pending(d).unwrap();
    assert_eq!(snap.get("a.txt"), Some(&(3, 0)));
    assert_eq!(snap.get("b.txt"), Some(&(1, 0)));
    assert!(!snap.contains_key("nuevo.txt"));
}
```

Run: `cargo test -p orchestator-git --test cli`
Expected: FAIL de compilación (`GitCli::new` no existe).

- [ ] **Step 6: Implementar `GitCli`**

`crates/adapter-git/src/cli.rs` (reemplaza el contenido):

```rust
use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use orchestator_core::domain::{Commit, PendingSnapshot};
use orchestator_core::ports::{GIT_UNAVAILABLE, VcsProvider};
use orchestator_core::{CoreError, CoreResult};

use crate::parse::{parse_log, pending_snapshot};

/// Hash del árbol vacío de git: base del diff en un repo sin commits.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const LOG_FORMAT: &str = "--format=%x1e%H%x1f%an%x1f%ae%x1f%aI";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct GitCli {
    program: OsString,
    timeout: Duration,
}

struct Output {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: String,
}

impl Default for GitCli {
    fn default() -> Self {
        Self::new()
    }
}

impl GitCli {
    pub fn new() -> Self {
        Self::with_program("git", Duration::from_secs(10))
    }

    pub fn with_program(program: impl Into<OsString>, timeout: Duration) -> Self {
        Self {
            program: program.into(),
            timeout,
        }
    }

    fn run(&self, dir: &Path, args: &[&str]) -> CoreResult<Output> {
        let mut cmd = Command::new(&self.program);
        cmd.args(args)
            .current_dir(dir)
            .env("LC_ALL", "C")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                CoreError::Vcs(GIT_UNAVAILABLE.into())
            } else {
                CoreError::Vcs(e.to_string())
            }
        })?;
        // Leer en hilos para que un pipe lleno no bloquee al hijo.
        let mut out = child.stdout.take().expect("stdout con pipe");
        let mut err = child.stderr.take().expect("stderr con pipe");
        let out_t = thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.read_to_end(&mut buf);
            buf
        });
        let err_t = thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf);
            buf
        });
        let deadline = Instant::now() + self.timeout;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| CoreError::Vcs(e.to_string()))? {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CoreError::Vcs("tiempo agotado".into()));
            }
            thread::sleep(Duration::from_millis(10));
        };
        Ok(Output {
            status,
            stdout: out_t.join().unwrap_or_default(),
            stderr: String::from_utf8_lossy(&err_t.join().unwrap_or_default()).into_owned(),
        })
    }

    fn run_ok(&self, dir: &Path, args: &[&str]) -> CoreResult<Vec<u8>> {
        let out = self.run(dir, args)?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(CoreError::Vcs(format!("git {}: {}", args[0], out.stderr.trim())))
        }
    }

    fn has_head(&self, dir: &Path) -> CoreResult<bool> {
        Ok(self.run(dir, &["rev-parse", "--verify", "-q", "HEAD"])?.status.success())
    }
}

impl VcsProvider for GitCli {
    fn is_repo(&self, path: &Path) -> CoreResult<bool> {
        if !path.is_dir() {
            return Ok(false);
        }
        let out = self.run(path, &["rev-parse", "--is-inside-work-tree"])?;
        Ok(out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "true")
    }

    fn commits(&self, path: &Path, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<Commit>> {
        if !self.has_head(path)? {
            return Ok(vec![]);
        }
        // `--since` filtra por fecha de commit (>= fecha de autor tras un rebase):
        // prefiltro amplio; el rango exacto se aplica con la fecha de autor.
        let since = format!("--since={}", from.to_rfc3339());
        let raw = self.run_ok(
            path,
            &["log", "--branches", "--no-merges", "-z", "--numstat", LOG_FORMAT, &since, "--", "."],
        )?;
        Ok(parse_log(&raw)?
            .into_iter()
            .filter(|c| c.ts >= from && c.ts < to)
            .collect())
    }

    fn pending(&self, path: &Path) -> CoreResult<PendingSnapshot> {
        let base = if self.has_head(path)? { "HEAD" } else { EMPTY_TREE };
        let raw = self.run_ok(path, &["diff", base, "--numstat", "-z", "--", "."])?;
        Ok(pending_snapshot(&raw))
    }
}
```

- [ ] **Step 7: Ejecutar y ver que pasa**

Run: `cargo test -p orchestator-git`
Expected: PASS (4 de parseo + 6 de integración). Si `commits_use_author_date…` falla porque el merge no se crea, revisa que `merge` reciba fechas (`Some(...)`) y que la rama base se llame `main` (`init -b main`).

- [ ] **Step 8: Verificación y commit**

Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`

```bash
git add Cargo.toml Cargo.lock crates/adapter-git
git commit -m "feat(git): adaptador VcsProvider sobre la CLI de git"
```

---

### Task 4: Persistencia del delta sin commit (SQLite)

**Files:**
- Create: `crates/adapter-sqlite/migrations/006_session_pending.sql`, `crates/adapter-sqlite/src/pending.rs`, `crates/adapter-sqlite/tests/pending.rs`
- Modify: `crates/adapter-sqlite/src/db.rs`, `crates/adapter-sqlite/src/lib.rs`

**Interfaces:**
- Consumes: `SessionPendingRepo`, `LineDelta`.
- Produces: `orchestator_sqlite::SqliteSessionPendingRepo::new(db: Arc<Db>)`.

- [ ] **Step 1: Test que falla**

`crates/adapter-sqlite/tests/pending.rs`:

```rust
use std::sync::Arc;

use chrono::Utc;
use orchestator_core::domain::{LineDelta, NewProject, Project, Session, SessionId};
use orchestator_core::ports::{ProjectRepo, SessionPendingRepo, SessionRepo};
use orchestator_sqlite::{
    Db, SqliteProjectRepo, SqliteSessionPendingRepo, SqliteSessionRepo, latest_version,
};

fn setup() -> (SqliteSessionPendingRepo, Session) {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let projects = SqliteProjectRepo::new(db.clone());
    let p = Project::create(
        NewProject {
            name: "Demo".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        Utc::now(),
    )
    .unwrap();
    projects.insert(&p).unwrap();
    let s = Session::start(p.id, "shell".into(), Utc::now());
    SqliteSessionRepo::new(db.clone()).insert(&s).unwrap();
    (SqliteSessionPendingRepo::new(db), s)
}

#[test]
fn migration_006_is_the_latest() {
    assert_eq!(latest_version(), 6);
}

#[test]
fn save_replaces_and_get_many_skips_missing_ids() {
    let (repo, s) = setup();
    repo.save(&s.id, &LineDelta { files: 1, added: 2, removed: 3 }).unwrap();
    repo.save(&s.id, &LineDelta { files: 4, added: 5, removed: 6 }).unwrap();
    let got = repo.get_many(&[s.id, SessionId::new()]).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[&s.id], LineDelta { files: 4, added: 5, removed: 6 });
    assert!(repo.get_many(&[]).unwrap().is_empty());
}
```

- [ ] **Step 2: Ejecutar y ver que falla**

Run: `cargo test -p orchestator-sqlite --test pending`
Expected: FAIL de compilación (`SqliteSessionPendingRepo` no existe).

- [ ] **Step 3: Implementación**

`crates/adapter-sqlite/migrations/006_session_pending.sql`:

```sql
CREATE TABLE session_pending (
    session_id TEXT PRIMARY KEY REFERENCES sessions(id),
    files      INTEGER NOT NULL,
    added      INTEGER NOT NULL,
    removed    INTEGER NOT NULL
);
```

En `db.rs`, añade al final de `MIGRATIONS`:

```rust
    include_str!("../migrations/006_session_pending.sql"),
```

`crates/adapter-sqlite/src/pending.rs`:

```rust
use std::collections::HashMap;
use std::sync::Arc;

use orchestator_core::CoreResult;
use orchestator_core::domain::{LineDelta, SessionId};
use orchestator_core::ports::SessionPendingRepo;
use rusqlite::params;

use crate::db::{Db, conv_err, storage};

pub struct SqliteSessionPendingRepo {
    db: Arc<Db>,
}

impl SqliteSessionPendingRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

impl SessionPendingRepo for SqliteSessionPendingRepo {
    fn save(&self, session_id: &SessionId, d: &LineDelta) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "INSERT OR REPLACE INTO session_pending (session_id, files, added, removed) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![session_id.to_string(), d.files as i64, d.added as i64, d.removed as i64],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn get_many(&self, ids: &[SessionId]) -> CoreResult<HashMap<SessionId, LineDelta>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let marks = vec!["?"; ids.len()].join(", ");
        let sql = format!(
            "SELECT session_id, files, added, removed FROM session_pending WHERE session_id IN ({marks})"
        );
        let conn = self.db.conn();
        let mut stmt = conn.prepare(&sql).map_err(storage)?;
        let keys: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        let rows = stmt
            .query_map(rusqlite::params_from_iter(keys.iter()), |r| {
                let id: String = r.get(0)?;
                let id: SessionId = id.parse().map_err(|e| conv_err(0, e))?;
                let (f, a, rm): (i64, i64, i64) = (r.get(1)?, r.get(2)?, r.get(3)?);
                Ok((id, LineDelta { files: f as u64, added: a as u64, removed: rm as u64 }))
            })
            .map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }
}
```

`lib.rs`: `mod pending;` y `pub use pending::SqliteSessionPendingRepo;`. (Los tests de versión existentes comparan con `latest_version()`, así que no hay que tocarlos.)

- [ ] **Step 4: Ejecutar y ver que pasa**

Run: `cargo test -p orchestator-sqlite`
Expected: PASS.

- [ ] **Step 5: Verificación y commit**

Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`

```bash
git add crates/adapter-sqlite
git commit -m "feat(sqlite): migración 006 y repo del delta sin commit por sesión"
```

---

### Task 5: `GitService`

**Files:**
- Create: `crates/core/src/services/git_service.rs`
- Modify: `crates/core/src/services/mod.rs`

**Interfaces:**
- Consumes: Tasks 1–2, `ProjectRepo`, `SessionRepo`, `Clock`, `EventBus`, `DASHBOARD_RANGES`, `day_range`.
- Produces:
  - `pub struct GitDeps { vcs: Arc<dyn VcsProvider>, projects: Arc<dyn ProjectRepo>, sessions: Arc<dyn SessionRepo>, pending: Arc<dyn SessionPendingRepo>, clock: Arc<dyn Clock>, events: Arc<EventBus> }` (campos `pub`)
  - `GitService::new(deps: GitDeps) -> Arc<Self>`
  - `fn subscribe(self: &Arc<Self>, bus: &EventBus)`
  - `fn run_next(&self, wait: std::time::Duration) -> bool` (procesa un trabajo; `false` si no había)
  - `fn drain(&self)`
  - `fn session_git(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<SessionGit>>`
  - `fn git_stats<Tz: TimeZone>(&self, now: &DateTime<Tz>, days: u32, project_id: Option<&ProjectId>) -> CoreResult<GitReport>`

- [ ] **Step 1: Tests que fallan**

Crea `crates/core/src/services/git_service.rs` con solo los tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{GitTotals, LineDelta, NewProject, Project, Session};
    use crate::testing::*;
    use chrono::{FixedOffset, TimeZone, Utc};
    use std::path::PathBuf;

    struct Fx {
        svc: Arc<GitService>,
        vcs: Arc<FakeVcs>,
        sessions: Arc<InMemorySessionRepo>,
        pending: Arc<InMemorySessionPendingRepo>,
        projects: Arc<InMemoryProjectRepo>,
        bus: Arc<EventBus>,
        log: EventLog,
        project: Project,
    }

    fn t(secs: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 9, 12, 0, 0).unwrap() + Duration::seconds(secs)
    }

    fn project(name: &str, path: PathBuf) -> Project {
        Project::create(
            NewProject { name: name.into(), path, default_agent: "shell".into(), tags: vec![] },
            t(0),
        )
        .unwrap()
    }

    fn fx() -> Fx {
        let vcs = Arc::new(FakeVcs::default());
        let projects = Arc::new(InMemoryProjectRepo::default());
        let p = project("Demo", std::env::temp_dir().join("repo-demo"));
        projects.insert(&p).unwrap();
        vcs.add_repo(&p.path);
        let sessions = Arc::new(InMemorySessionRepo::default());
        let pending = Arc::new(InMemorySessionPendingRepo::default());
        let clock: Arc<dyn Clock> = Arc::new(FakeClock::new(t(10_000)));
        let bus = Arc::new(EventBus::new());
        let log = EventLog::default();
        log.attach(&bus);
        let svc = GitService::new(GitDeps {
            vcs: vcs.clone(),
            projects: projects.clone(),
            sessions: sessions.clone(),
            pending: pending.clone(),
            clock,
            events: bus.clone(),
        });
        svc.subscribe(&bus);
        Fx { svc, vcs, sessions, pending, projects, bus, log, project: p }
    }

    fn session(f: &Fx, start: i64, end: Option<i64>) -> Session {
        let mut s = Session::start(f.project.id, "shell".into(), t(start));
        s.ended_at = end.map(t);
        s.total_secs = end.map_or(0, |e| e - start);
        f.sessions.insert(&s).unwrap();
        s
    }

    fn snap(entries: &[(&str, u64, u64)]) -> PendingSnapshot {
        entries.iter().map(|(p, a, r)| (p.to_string(), (*a, *r))).collect()
    }

    fn git_events(f: &Fx) -> Vec<DomainEvent> {
        f.log
            .events()
            .into_iter()
            .filter(|e| matches!(e, DomainEvent::GitRecorded { .. }))
            .collect()
    }

    #[test]
    fn start_and_end_snapshots_store_delta_and_publish() {
        let f = fx();
        let mut s = session(&f, 0, None);
        f.vcs.push_pending(snap(&[("viejo.rs", 500, 0)]));
        f.vcs.push_pending(snap(&[("viejo.rs", 520, 0), ("nuevo.rs", 7, 2)]));
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        assert!(f.svc.run_next(std::time::Duration::ZERO));
        s.ended_at = Some(t(60));
        f.sessions.update(&s).unwrap();
        f.bus.publish(&DomainEvent::SessionEnded(s.clone()));
        f.svc.drain();
        assert_eq!(f.pending.get(&s.id), Some(LineDelta { files: 2, added: 27, removed: 2 }));
        assert_eq!(
            git_events(&f),
            vec![DomainEvent::GitRecorded { session_id: s.id, project_id: f.project.id }]
        );
        assert!(!f.svc.run_next(std::time::Duration::ZERO), "cola vacía");
    }

    #[test]
    fn end_without_start_snapshot_saves_nothing() {
        let f = fx();
        let s = session(&f, 0, Some(60));
        f.bus.publish(&DomainEvent::SessionEnded(s.clone()));
        f.svc.drain();
        assert_eq!(f.pending.get(&s.id), None);
        assert_eq!(f.vcs.pending_calls(), 0);
        assert!(git_events(&f).is_empty());
    }

    #[test]
    fn start_of_an_already_closed_session_takes_no_snapshot() {
        let f = fx();
        let s = session(&f, 0, Some(1));
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        f.svc.drain();
        assert_eq!(f.vcs.pending_calls(), 0);
    }

    #[test]
    fn project_without_repo_is_skipped_and_git_errors_leave_delta_unknown() {
        let f = fx();
        let other = project("Sin git", std::env::temp_dir().join("sin-git"));
        f.projects.insert(&other).unwrap();
        let s = Session::start(other.id, "shell".into(), t(0));
        f.sessions.insert(&s).unwrap();
        f.bus.publish(&DomainEvent::SessionStarted(s.clone()));
        f.svc.drain();
        assert_eq!(f.vcs.pending_calls(), 0, "sin repo no se ejecuta git");

        let mut s2 = session(&f, 0, None);
        f.bus.publish(&DomainEvent::SessionStarted(s2.clone()));
        f.svc.drain();
        f.vcs.fail_pending();
        s2.ended_at = Some(t(60));
        f.sessions.update(&s2).unwrap();
        f.bus.publish(&DomainEvent::SessionEnded(s2.clone()));
        f.svc.drain();
        assert_eq!(f.pending.get(&s2.id), None, "error de git: delta desconocido");
        assert!(git_events(&f).is_empty());
    }

    #[test]
    fn session_git_assigns_commits_to_overlapping_and_live_sessions() {
        let f = fx();
        let a = session(&f, 0, Some(100));
        let b = session(&f, 50, Some(200));
        let live = session(&f, 300, None);
        f.pending.save(&a.id, &LineDelta { files: 1, added: 4, removed: 0 }).unwrap();
        f.vcs.push_commit(commit("c1", "ana@x", t(60), &[("a.rs", 3, 1)]));
        f.vcs.push_commit(commit("c2", "bo@x", t(150), &[("b.rs", 1, 0)]));
        f.vcs.push_commit(commit("c3", "ana@x", t(400), &[("c.rs", 2, 0)]));
        f.vcs.push_commit(commit("fuera", "ana@x", t(250), &[]));
        let rows = f.svc.session_git(&f.project.id, 20).unwrap();
        let by_id: HashMap<SessionId, &SessionGit> = rows.iter().map(|r| (r.session_id, r)).collect();
        let count = |id: &SessionId| by_id[id].commits.iter().map(|g| g.totals.commits).sum::<u64>();
        assert_eq!(count(&a.id), 1, "c1");
        assert_eq!(count(&b.id), 2, "c1 (solapada) y c2");
        assert_eq!(count(&live.id), 1, "c3, hasta ahora");
        assert_eq!(by_id[&a.id].pending, Some(LineDelta { files: 1, added: 4, removed: 0 }));
        assert_eq!(by_id[&b.id].pending, None);
        assert!(rows.iter().all(|r| r.has_repo));
    }

    #[test]
    fn session_git_without_repo_marks_rows_and_runs_no_log() {
        let f = fx();
        let other = project("Sin git", std::env::temp_dir().join("sin-git"));
        f.projects.insert(&other).unwrap();
        let s = Session::start(other.id, "shell".into(), t(0));
        f.sessions.insert(&s).unwrap();
        f.vcs.fail_commits();
        let rows = f.svc.session_git(&other.id, 20).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].has_repo);
        assert_eq!(rows[0].pending, None);
    }

    #[test]
    fn git_stats_validates_range_aggregates_and_reports_problems() {
        let f = fx();
        let now = FixedOffset::west_opt(5 * 3600).unwrap().from_utc_datetime(&t(0).naive_utc());
        assert!(matches!(f.svc.git_stats(&now, 5, None), Err(CoreError::Validation(_))));
        let sin = project("Sin git", std::env::temp_dir().join("sin-git"));
        f.projects.insert(&sin).unwrap();
        f.vcs.push_commit(commit("c1", "ana@x", t(-3600), &[("a.rs", 3, 1)]));
        f.vcs.push_commit(commit("c2", "bo@x", t(-60), &[("a.rs", 1, 0)]));
        f.vcs.push_commit(commit("viejo", "bo@x", t(-30 * 86_400), &[]));
        let r = f.svc.git_stats(&now, 7, None).unwrap();
        assert_eq!(r.without_repo, 1);
        assert_eq!(r.by_project.len(), 1);
        assert_eq!(r.by_project[0].totals, GitTotals { commits: 2, files: 1, added: 4, removed: 1 });
        assert_eq!(r.by_author.len(), 2);
        assert!(r.errors.is_empty());

        f.vcs.fail_commits();
        let r = f.svc.git_stats(&now, 7, Some(&f.project.id)).unwrap();
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].name, "Demo");

        f.vcs.set_unavailable();
        assert!(matches!(f.svc.git_stats(&now, 7, None), Err(CoreError::Vcs(_))));
    }
}
```

En `services/mod.rs`: `mod git_service;` y `pub use git_service::*;`.

- [ ] **Step 2: Ejecutar y ver que falla**

Run: `cargo test -p orchestator-core git_service`
Expected: FAIL de compilación (`GitService` no existe).

- [ ] **Step 3: Implementación**

Encima de los tests en `git_service.rs`:

```rust
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

use chrono::{DateTime, Duration, TimeZone, Utc};

use crate::domain::periods::day_range;
use crate::domain::{
    Commit, GitReport, PendingSnapshot, Project, ProjectGit, ProjectGitError, ProjectId,
    Session, SessionGit, SessionId, aggregate_commits, commits_in, pending_delta, totals,
};
use crate::events::{DomainEvent, EventBus};
use crate::ports::{Clock, ProjectRepo, SessionPendingRepo, SessionRepo, VcsProvider};
use crate::services::DASHBOARD_RANGES;
use crate::{CoreError, CoreResult};

pub struct GitDeps {
    pub vcs: Arc<dyn VcsProvider>,
    pub projects: Arc<dyn ProjectRepo>,
    pub sessions: Arc<dyn SessionRepo>,
    pub pending: Arc<dyn SessionPendingRepo>,
    pub clock: Arc<dyn Clock>,
    pub events: Arc<EventBus>,
}

enum Job {
    Start(Session),
    End(Session),
}

/// Actividad de git: fotos de cambios sin commit al inicio y al cierre de cada
/// sesión (en un hilo propio, vía `run_next`) y consultas de commits bajo demanda.
/// Locks: cola y `starts` nunca se tienen tomados mientras corre git ni al publicar.
pub struct GitService {
    deps: GitDeps,
    starts: Mutex<HashMap<SessionId, PendingSnapshot>>,
    queue: Mutex<VecDeque<Job>>,
    ready: Condvar,
}

impl GitService {
    pub fn new(deps: GitDeps) -> Arc<Self> {
        Arc::new(Self {
            deps,
            starts: Mutex::new(HashMap::new()),
            queue: Mutex::new(VecDeque::new()),
            ready: Condvar::new(),
        })
    }

    /// Solo encola: el bus no permite bloquear. `Weak` evita un ciclo bus ↔ servicio.
    pub fn subscribe(self: &Arc<Self>, bus: &EventBus) {
        let me = Arc::downgrade(self);
        bus.subscribe(move |event| {
            let job = match event {
                DomainEvent::SessionStarted(s) => Job::Start(s.clone()),
                DomainEvent::SessionEnded(s) => Job::End(s.clone()),
                _ => return,
            };
            if let Some(me) = me.upgrade() {
                me.queue.lock().unwrap().push_back(job);
                me.ready.notify_one();
            }
        });
    }

    /// Procesa un trabajo, esperando hasta `wait` si la cola está vacía.
    pub fn run_next(&self, wait: std::time::Duration) -> bool {
        let job = {
            let mut queue = self.queue.lock().unwrap();
            if queue.is_empty() && !wait.is_zero() {
                queue = self.ready.wait_timeout(queue, wait).unwrap().0;
            }
            queue.pop_front()
        };
        match job {
            Some(job) => {
                self.process(job);
                true
            }
            None => false,
        }
    }

    pub fn drain(&self) {
        while self.run_next(std::time::Duration::ZERO) {}
    }

    fn repo_project(&self, project_id: &ProjectId) -> CoreResult<Option<Project>> {
        let Some(project) = self.deps.projects.get(project_id)? else {
            return Ok(None);
        };
        Ok(self.deps.vcs.is_repo(&project.path)?.then_some(project))
    }

    fn process(&self, job: Job) {
        let result = match job {
            Job::Start(s) => self.on_start(&s),
            Job::End(s) => self.on_end(&s),
        };
        if let Err(e) = result {
            eprintln!("git: {e}");
        }
    }

    fn on_start(&self, s: &Session) -> CoreResult<()> {
        // Si ya terminó (proceso instantáneo), su cierre ya pasó: no dejar la foto huérfana.
        if self.deps.sessions.find(&s.id)?.is_some_and(|x| x.ended_at.is_some()) {
            return Ok(());
        }
        let Some(project) = self.repo_project(&s.project_id)? else {
            return Ok(());
        };
        let snapshot = self.deps.vcs.pending(&project.path)?;
        self.starts.lock().unwrap().insert(s.id, snapshot);
        Ok(())
    }

    fn on_end(&self, s: &Session) -> CoreResult<()> {
        let Some(start) = self.starts.lock().unwrap().remove(&s.id) else {
            return Ok(());
        };
        let Some(project) = self.repo_project(&s.project_id)? else {
            return Ok(());
        };
        let end = self.deps.vcs.pending(&project.path)?;
        self.deps.pending.save(&s.id, &pending_delta(&start, &end))?;
        self.deps.events.publish(&DomainEvent::GitRecorded {
            session_id: s.id,
            project_id: s.project_id,
        });
        Ok(())
    }

    pub fn session_git(&self, project_id: &ProjectId, limit: usize) -> CoreResult<Vec<SessionGit>> {
        let sessions = self.deps.sessions.list_by_project(project_id, limit)?;
        let project = self
            .deps
            .projects
            .get(project_id)?
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {project_id}")))?;
        if sessions.is_empty() || !self.deps.vcs.is_repo(&project.path)? {
            return Ok(sessions
                .iter()
                .map(|s| SessionGit { session_id: s.id, has_repo: false, commits: vec![], pending: None })
                .collect());
        }
        let now = self.deps.clock.now();
        let end_of = |s: &Session| s.ended_at.unwrap_or(now);
        let from = sessions.iter().map(|s| s.started_at).min().expect("no vacío");
        let to = sessions.iter().map(end_of).max().expect("no vacío");
        // `+1 ms` para no perder un commit justo en el fin de la última sesión
        // por redondeo; cada sesión aplica su propio `[inicio, fin)` después.
        let commits: Vec<Commit> =
            self.deps.vcs.commits(&project.path, from, to + Duration::milliseconds(1))?;
        let ids: Vec<SessionId> = sessions.iter().map(|s| s.id).collect();
        let pending = self.deps.pending.get_many(&ids)?;
        Ok(sessions
            .iter()
            .map(|s| SessionGit {
                session_id: s.id,
                has_repo: true,
                commits: aggregate_commits(commits_in(&commits, s.started_at, end_of(s))),
                pending: pending.get(&s.id).copied(),
            })
            .collect())
    }

    pub fn git_stats<Tz: TimeZone>(
        &self,
        now: &DateTime<Tz>,
        days: u32,
        project_id: Option<&ProjectId>,
    ) -> CoreResult<GitReport> {
        if !DASHBOARD_RANGES.contains(&days) {
            return Err(CoreError::Validation(format!(
                "rango de días no válido: {days} (usa 7, 30 o 90)"
            )));
        }
        let (from, to) = day_range(now, days);
        let projects = match project_id {
            Some(id) => vec![
                self.deps
                    .projects
                    .get(id)?
                    .ok_or_else(|| CoreError::NotFound(format!("proyecto {id}")))?,
            ],
            None => self.deps.projects.list(false)?,
        };
        let mut report = GitReport::default();
        let mut all: Vec<Commit> = Vec::new();
        for p in projects {
            // Un fallo aquí es "git no disponible": falla toda la consulta.
            if !self.deps.vcs.is_repo(&p.path)? {
                report.without_repo += 1;
                continue;
            }
            match self.deps.vcs.commits(&p.path, from, to) {
                Ok(commits) => {
                    report.by_project.push(ProjectGit {
                        project_id: p.id,
                        name: p.name.clone(),
                        totals: totals(&commits),
                    });
                    // Rutas prefijadas por proyecto para no mezclar archivos de repos distintos.
                    all.extend(commits.into_iter().map(|mut c| {
                        for f in &mut c.files {
                            f.path = format!("{}:{}", p.id, f.path);
                        }
                        c
                    }));
                }
                Err(e) => report.errors.push(ProjectGitError {
                    project_id: p.id,
                    name: p.name.clone(),
                    message: e.to_string(),
                }),
            }
        }
        report
            .by_project
            .sort_by(|a, b| b.totals.commits.cmp(&a.totals.commits).then(a.name.cmp(&b.name)));
        report.by_author = aggregate_commits(&all);
        Ok(report)
    }
}
```

Nota del test `git_stats…`: `t(0)` es 2026-11-09 12:00 UTC = 07:00 en UTC-5, y `day_range(now, 7)` cubre del 3 al 9 de noviembre locales, así que entran `c1` (−1 h) y `c2` (−1 min), y queda fuera `viejo` (−30 días).

- [ ] **Step 4: Ejecutar y ver que pasa**

Run: `cargo test -p orchestator-core git_service`
Expected: PASS (7 tests).

- [ ] **Step 5: Verificación y commit**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`

```bash
git add crates/core
git commit -m "feat(core): GitService con fotos por sesión y consultas de commits"
```

---

### Task 6: Integración en la app (Tauri)

**Files:**
- Modify: `app/src-tauri/Cargo.toml`, `app/src-tauri/src/state.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/commands.rs`, `app/src-tauri/src/usage_events.rs`

**Interfaces:**
- Consumes: `GitService`, `GitDeps`, `GitCli`, `SqliteSessionPendingRepo`, `DomainEvent::GitRecorded`.
- Produces: comandos Tauri `session_git(project_id) -> Vec<SessionGit>` y `git_stats(days, project_id?) -> GitReport`; `AppState.git: Arc<GitService>`; `GitRecorded` reenviado como `usage://recorded`.

- [ ] **Step 1: Tests que fallan**

En `usage_events.rs`, dentro de `mod tests`, añade:

```rust
    #[test]
    fn git_recorded_is_forwarded() {
        let (sid, pid) = (SessionId::new(), ProjectId::new());
        let got = usage_event(&DomainEvent::GitRecorded { session_id: sid, project_id: pid }).unwrap();
        assert_eq!((got.session_id, got.project_id), (sid, pid));
    }
```

En `state.rs`, al final del test `init_creates_db_pricing_and_registers_agents`, añade:

```rust
        // La carpeta temporal no es un repo: todo "sin git", sin errores.
        let report = state.git.git_stats(&chrono::Local::now(), 7, None).unwrap();
        assert!(report.by_project.is_empty() && report.errors.is_empty());
        assert_eq!(report.without_repo, 1);
        state.git.drain();
```

(Este test necesita git en el PATH, igual que los de `adapter-git`. Sin git, `git_stats` devuelve `Err(Vcs("git no disponible"))` y el `unwrap` lo dice claramente.)

- [ ] **Step 2: Ejecutar y ver que falla**

Run: `cargo test -p orchestator-app`
Expected: FAIL de compilación (`state.git` no existe). El test de `usage_events` compila pero falla: `usage_event` aún devuelve `None` para `GitRecorded`.

- [ ] **Step 3: Implementación**

`app/src-tauri/Cargo.toml`, en `[dependencies]`: `orchestator-git.workspace = true`.

`state.rs`:
- Imports: añade `GitDeps, GitService` a `orchestator_core::services::{...}`, `SqliteSessionPendingRepo` a `orchestator_sqlite::{...}` y `use orchestator_git::GitCli;`.
- Campo nuevo en `AppState`: `pub git: Arc<GitService>,`.
- En `init`, después de crear `session_repo` y **antes** de `SessionService::new` (que toma `session_repo` por valor), clona: `let session_repo_for_git = session_repo.clone();` — y crea el repo: `let pending_repo = Arc::new(SqliteSessionPendingRepo::new(db.clone()));` (antes de la línea que mueve `db` a `SqliteSessionRepo::new(db)`; cambia esa línea a `SqliteSessionRepo::new(db.clone())` si hace falta).
- Después de crear `events`:

```rust
        let git = GitService::new(GitDeps {
            vcs: Arc::new(GitCli::new()),
            projects: project_repo.clone(),
            sessions: session_repo_for_git,
            pending: pending_repo,
            clock: clock.clone(),
            events: events.clone(),
        });
        git.subscribe(&events);
```

- En el `Ok(Self { ... })`, añade `git,`.

`lib.rs`, dentro de `setup`, después del hilo `tool-backfill`:

```rust
            // Fotos de cambios sin commit al empezar y al cerrar cada sesión.
            let git = app.state::<AppState>().git.clone();
            std::thread::Builder::new()
                .name("git-worker".into())
                .spawn(move || {
                    loop {
                        git.run_next(Duration::from_secs(60));
                    }
                })?;
```

y en `run(|app, event| ...)`, después de `state.sessions.close_all();`:

```rust
                // Procesa en el acto los cierres que acaban de encolarse.
                state.git.drain();
```

Añade `commands::session_git, commands::git_stats,` a `generate_handler!`.

`commands.rs`: añade `GitReport, SessionGit` al `use orchestator_core::domain::{...}` y al final:

```rust
/// Las mismas sesiones que `project_sessions`. Ejecuta git: fuera del hilo principal.
#[tauri::command(async)]
pub fn session_git(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<Vec<SessionGit>, String> {
    state.git.session_git(&project_id, 20).map_err(err)
}

#[tauri::command(async)]
pub fn git_stats(
    state: State<'_, AppState>,
    days: u32,
    project_id: Option<ProjectId>,
) -> Result<GitReport, String> {
    state
        .git
        .git_stats(&Local::now(), days, project_id.as_ref())
        .map_err(err)
}
```

Cambia el `20` de `project_sessions` y de `session_git` por una constante compartida en `commands.rs`: `const HISTORY_LIMIT: usize = 20;`.

`usage_events.rs`, en `usage_event`, añade el brazo:

```rust
        DomainEvent::GitRecorded {
            session_id,
            project_id,
        } => Some(UsageEvent {
            session_id: *session_id,
            project_id: *project_id,
        }),
```

y actualiza el comentario de `forward`: `/// Reenvía UsageRecorded, ToolsRecorded y GitRecorded como usage://recorded a la UI.`

- [ ] **Step 4: Ejecutar y ver que pasa**

Run: `cargo test --workspace`
Expected: PASS.

- [ ] **Step 5: Verificación y commit**

Run: `cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check`

```bash
git add app/src-tauri Cargo.lock
git commit -m "feat(app): GitService, hilo git-worker y comandos session_git y git_stats"
```

---

### Task 7: UI — tipos, formato y columna/panel Git del proyecto

**Files:**
- Create: `app/src/git.ts`, `app/src/git.test.ts`, `app/src/prefs.ts`, `app/src/components/GitAuthorTable.tsx`, `app/src/components/GitPanel.tsx`
- Modify: `app/src/types.ts`, `app/src/api.ts`, `app/src/App.tsx`, `app/src/components/MetricsPanel.tsx`, `app/src/components/dashboard/Dashboard.tsx`, `app/src/styles.css`

**Interfaces:**
- Consumes: comandos `session_git`, `git_stats` (JSON camelCase de Task 1).
- Produces:
  - Tipos TS `LineDelta`, `GitTotals`, `GitStats`, `SessionGit`, `ProjectGit`, `ProjectGitError`, `GitReport`.
  - `api.sessionGit(projectId)`, `api.gitStats(days, projectId)`.
  - `git.ts`: `sumStats(list: GitStats[]): GitTotals`, `formatLines(added, removed): string`, `formatGitCell(g: SessionGit | undefined): { text: string; title: string }`, `isGitUnavailable(error: unknown): boolean`.
  - `prefs.ts`: `loadPref<T extends string | number>(key, allowed, fallback): T`, `savePref(key, value)`.
  - Componentes `GitAuthorTable({ stats })`, `GitPanel({ projectId })`.

- [ ] **Step 1: Tests que fallan**

`app/src/git.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import { formatGitCell, formatLines, isGitUnavailable, sumStats } from "./git";
import type { GitStats, SessionGit } from "./types";

function a(p: Partial<GitStats>): GitStats {
  return { authorName: "Ana", authorEmail: "ana@x", commits: 1, files: 1, added: 0, removed: 0, ...p };
}

function g(p: Partial<SessionGit>): SessionGit {
  return { sessionId: "s", hasRepo: true, commits: [], pending: { files: 0, added: 0, removed: 0 }, ...p };
}

describe("sumStats", () => {
  it("suma por autor", () => {
    expect(sumStats([a({ commits: 2, added: 3 }), a({ commits: 1, removed: 4, files: 2 })])).toEqual({
      commits: 3,
      files: 3,
      added: 3,
      removed: 4,
    });
  });
});

describe("formatLines", () => {
  it("usa signo menos tipográfico", () => expect(formatLines(120, 30)).toBe("+120 −30"));
});

describe("formatGitCell", () => {
  it("sin repo o sin datos: guion", () => {
    expect(formatGitCell(undefined).text).toBe("—");
    expect(formatGitCell(g({ hasRepo: false, pending: null })).text).toBe("—");
    expect(formatGitCell(g({})).text).toBe("—");
  });
  it("commits y pendiente", () => {
    const cell = formatGitCell(
      g({ commits: [a({ commits: 2, added: 120, removed: 30 })], pending: { files: 1, added: 40, removed: 5 } }),
    );
    expect(cell.text).toBe("2 commits · +120 −30 · sin commit +40 −5");
    expect(cell.title).toBe("Ana: 2 commits, +120 −30");
  });
  it("singular y pendiente desconocido", () => {
    expect(formatGitCell(g({ commits: [a({ added: 1 })], pending: null })).text).toBe("1 commit · +1 −0 · sin commit ?");
  });
  it("solo pendiente", () => {
    expect(formatGitCell(g({ pending: { files: 1, added: 3, removed: 0 } })).text).toBe("sin commit +3 −0");
  });
});

describe("isGitUnavailable", () => {
  it("reconoce el mensaje del backend", () => {
    expect(isGitUnavailable("git: git no disponible")).toBe(true);
    expect(isGitUnavailable("git: tiempo agotado")).toBe(false);
  });
});
```

- [ ] **Step 2: Ejecutar y ver que falla**

Run: `pnpm -C app test`
Expected: FAIL (`./git` no existe).

- [ ] **Step 3: Tipos, API y funciones**

Al final de `app/src/types.ts`:

```ts
export interface LineDelta {
  files: number;
  added: number;
  removed: number;
}
export interface GitTotals {
  commits: number;
  files: number;
  added: number;
  removed: number;
}
export interface GitStats extends GitTotals {
  authorName: string;
  authorEmail: string;
}
export interface SessionGit {
  sessionId: string;
  hasRepo: boolean;
  commits: GitStats[];
  pending: LineDelta | null;
}
export interface ProjectGit extends GitTotals {
  projectId: string;
  name: string;
}
export interface ProjectGitError {
  projectId: string;
  name: string;
  message: string;
}
export interface GitReport {
  byProject: ProjectGit[];
  byAuthor: GitStats[];
  withoutRepo: number;
  errors: ProjectGitError[];
}
```

En `app/src/api.ts`: añade `GitReport, SessionGit` al `import type` y dentro de `api`:

```ts
  sessionGit: (projectId: string) => invoke<SessionGit[]>("session_git", { projectId }),
  gitStats: (days: number, projectId: string | null) => invoke<GitReport>("git_stats", { days, projectId }),
```

`app/src/git.ts`:

```ts
import type { GitStats, GitTotals, SessionGit } from "./types";

export function sumStats(list: GitStats[]): GitTotals {
  return list.reduce(
    (t, s) => ({ commits: t.commits + s.commits, files: t.files + s.files, added: t.added + s.added, removed: t.removed + s.removed }),
    { commits: 0, files: 0, added: 0, removed: 0 },
  );
}

export function formatLines(added: number, removed: number): string {
  return `+${added} −${removed}`;
}

function commitsLabel(n: number): string {
  return `${n} commit${n === 1 ? "" : "s"}`;
}

/** Texto compacto de la celda Git del historial y su desglose por autor. */
export function formatGitCell(g: SessionGit | undefined): { text: string; title: string } {
  if (!g || !g.hasRepo) return { text: "—", title: "" };
  const t = sumStats(g.commits);
  const parts: string[] = [];
  if (t.commits > 0) parts.push(`${commitsLabel(t.commits)} · ${formatLines(t.added, t.removed)}`);
  if (g.pending == null) {
    if (parts.length > 0) parts.push("sin commit ?");
  } else if (g.pending.added + g.pending.removed > 0) {
    parts.push(`sin commit ${formatLines(g.pending.added, g.pending.removed)}`);
  }
  return {
    text: parts.length > 0 ? parts.join(" · ") : "—",
    title: g.commits.map((a) => `${a.authorName}: ${commitsLabel(a.commits)}, ${formatLines(a.added, a.removed)}`).join("\n"),
  };
}

export function isGitUnavailable(error: unknown): boolean {
  return String(error).includes("git no disponible");
}
```

- [ ] **Step 4: Ejecutar y ver que pasa**

Run: `pnpm -C app test`
Expected: PASS (todos, incluidos los 50 anteriores).

- [ ] **Step 5: Preferencias compartidas**

`app/src/prefs.ts` (sale de `Dashboard.tsx`, que ya tenía estas funciones privadas):

```ts
/** Preferencias por equipo en localStorage; si no hay almacenamiento, se usa el valor por defecto. */
export function loadPref<T extends string | number>(key: string, allowed: readonly T[], fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return allowed.find((a) => String(a) === raw) ?? fallback;
  } catch {
    return fallback;
  }
}

export function savePref(key: string, value: string | number) {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // Preferencia opcional: sin almacenamiento simplemente no se recuerda.
  }
}
```

En `Dashboard.tsx`: borra las funciones `load` y `save`, importa `import { loadPref, savePref } from "../../prefs";` y reemplaza `load(` por `loadPref(` y `save(` por `savePref(`.

- [ ] **Step 6: Componentes**

`app/src/components/GitAuthorTable.tsx`:

```tsx
import type { GitStats } from "../types";

export function GitAuthorTable({ stats }: { stats: GitStats[] }) {
  return (
    <table className="tools">
      <thead>
        <tr>
          <th>Autor</th>
          <th>Commits</th>
          <th>Archivos</th>
          <th>+</th>
          <th>−</th>
        </tr>
      </thead>
      <tbody>
        {stats.map((s) => (
          <tr key={s.authorEmail}>
            <td title={s.authorEmail}>{s.authorName}</td>
            <td>{s.commits}</td>
            <td>{s.files}</td>
            <td className="git-add">+{s.added}</td>
            <td className="git-del">−{s.removed}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
```

`app/src/components/GitPanel.tsx`:

```tsx
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../api";
import { isGitUnavailable } from "../git";
import { loadPref, savePref } from "../prefs";
import { GitAuthorTable } from "./GitAuthorTable";

const RANGES = [7, 30, 90] as const;
type Range = (typeof RANGES)[number];
const KEY = "project.git.range";

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="stat">
      <div className="label">{label}</div>
      <div className="value">{value}</div>
    </div>
  );
}

export function GitPanel({ projectId }: { projectId: string }) {
  const [days, setDays] = useState<Range>(() => loadPref(KEY, RANGES, 7));
  const q = useQuery({
    queryKey: ["git", "stats", days, projectId],
    queryFn: () => api.gitStats(days, projectId),
    refetchInterval: 60_000,
  });
  const r = q.data;
  const totals = r?.byProject[0];

  return (
    <section className="git-panel">
      <header className="dashboard-header">
        <h3>Git</h3>
        <div className="segmented" role="group" aria-label="Rango de git">
          {RANGES.map((d) => (
            <button key={d} className={d === days ? "active" : ""} aria-pressed={d === days} onClick={() => { setDays(d); savePref(KEY, d); }}>
              {d} días
            </button>
          ))}
        </div>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className={isGitUnavailable(q.error) ? "muted" : "error"}>{isGitUnavailable(q.error) ? "git no disponible" : String(q.error)}</p>}
      {r && r.withoutRepo > 0 && <p className="muted">Este proyecto no es un repositorio git.</p>}
      {r?.errors.map((e) => <p key={e.projectId} className="error">{e.message}</p>)}
      {totals && (
        <>
          <div className="stats">
            <Stat label="Commits" value={String(totals.commits)} />
            <Stat label="Archivos" value={String(totals.files)} />
            <Stat label="+líneas" value={String(totals.added)} />
            <Stat label="−líneas" value={String(totals.removed)} />
          </div>
          {r.byAuthor.length === 0 ? <p className="muted">Sin commits en este rango.</p> : <GitAuthorTable stats={r.byAuthor} />}
        </>
      )}
    </section>
  );
}
```

- [ ] **Step 7: Columna Git en el historial y bloque en el panel**

En `MetricsPanel.tsx`:
- Imports: `import { formatGitCell } from "../git";`, `import type { Session, SessionGit, SessionRow } from "../types";` y `import { GitPanel } from "./GitPanel";`.
- Tras la consulta `sessions`:

```tsx
  const git = useQuery({ queryKey: ["git", "sessions", projectId], queryFn: () => api.sessionGit(projectId), refetchInterval: 30_000 });
  const gitById = new Map((git.data ?? []).map((g) => [g.sessionId, g]));
  const showGit = (git.data ?? []).some((g) => g.hasRepo);
```

- Después del `{error && ...}` y antes de `<table className="sessions">`: `<GitPanel projectId={projectId} />`.
- En el `<thead>`, después de `<th>Costo</th>`: `{showGit && <th>Git</th>}`.
- En el `map` de filas, pasa `git={gitById.get(s.id)} showGit={showGit}` a `SessionRows`.
- En `RowsProps` añade `git: SessionGit | undefined; showGit: boolean;`, desestructúralos en `SessionRows` y, después de la celda de costo:

```tsx
        {showGit && (() => {
          const cell = formatGitCell(git);
          return <td title={cell.title}>{cell.text}</td>;
        })()}
```

- Cambia `colSpan={8}` por `colSpan={showGit ? 9 : 8}`.

En `App.tsx`, en `refreshMetrics` y en el manejador de `onUsage`, añade `qc.invalidateQueries({ queryKey: ["git"] });`.

En `styles.css`, al final:

```css
.git-panel { margin-top: 12px; }
.git-panel h3, .git-section h3 { margin: 0; font-size: 14px; }
.git-section { margin-top: 16px; }
.git-add { color: #4caf7a; }
.git-del { color: #e06c6c; }
```

- [ ] **Step 8: Verificación y commit**

Run: `pnpm -C app test && pnpm -C app build`
Expected: PASS y build sin errores de tipos.

```bash
git add app/src
git commit -m "feat(ui): columna Git en el historial y bloque Git del proyecto"
```

---

### Task 8: UI — sección Git del dashboard

**Files:**
- Create: `app/src/components/dashboard/GitSection.tsx`
- Modify: `app/src/components/dashboard/Dashboard.tsx`

**Interfaces:**
- Consumes: `api.gitStats`, `GitAuthorTable`, `isGitUnavailable` (Task 7), `ProjectSummary` (de `types.ts`).
- Produces: `GitSection({ days, projects, onSelect })`.

- [ ] **Step 1: Componente**

`app/src/components/dashboard/GitSection.tsx`:

```tsx
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { isGitUnavailable } from "../../git";
import type { ProjectSummary } from "../../types";
import { GitAuthorTable } from "../GitAuthorTable";

interface Props {
  days: number;
  projects: ProjectSummary[];
  onSelect: (projectId: string) => void;
}

export function GitSection({ days, projects, onSelect }: Props) {
  const [projectId, setProjectId] = useState<string | null>(null);
  const q = useQuery({
    queryKey: ["git", "stats", days, projectId],
    queryFn: () => api.gitStats(days, projectId),
    refetchInterval: 60_000,
  });
  const r = q.data;

  return (
    <section className="git-section">
      <header className="dashboard-header">
        <h3>Git</h3>
        <select aria-label="Proyecto de git" value={projectId ?? ""} onChange={(e) => setProjectId(e.target.value || null)}>
          <option value="">Todos los proyectos</option>
          {projects.map((p) => (
            <option key={p.projectId} value={p.projectId}>
              {p.name}
            </option>
          ))}
        </select>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className={isGitUnavailable(q.error) ? "muted" : "error"}>{isGitUnavailable(q.error) ? "git no disponible" : String(q.error)}</p>}
      {r && (
        <>
          {r.byProject.length > 0 && (
            <table className="tools">
              <thead>
                <tr>
                  <th>Proyecto</th>
                  <th>Commits</th>
                  <th>Archivos</th>
                  <th>+</th>
                  <th>−</th>
                </tr>
              </thead>
              <tbody>
                {r.byProject.map((p) => (
                  <tr key={p.projectId}>
                    <td>
                      <button className="link" onClick={() => onSelect(p.projectId)}>{p.name}</button>
                    </td>
                    <td>{p.commits}</td>
                    <td>{p.files}</td>
                    <td className="git-add">+{p.added}</td>
                    <td className="git-del">−{p.removed}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {r.byAuthor.length > 0 ? <GitAuthorTable stats={r.byAuthor} /> : <p className="muted">Sin commits en este rango.</p>}
          {r.withoutRepo > 0 && <p className="muted">{r.withoutRepo} proyecto(s) sin git.</p>}
          {r.errors.map((e) => (
            <p key={e.projectId} className="error">
              {e.name}: {e.message}
            </p>
          ))}
        </>
      )}
    </section>
  );
}
```

Comprueba si existe la clase `.link` en `styles.css` (`grep -n "\.link" app/src/styles.css`). Si no existe, añade al final:

```css
button.link { border: none; background: transparent; padding: 0; color: var(--accent); cursor: pointer; }
```

- [ ] **Step 2: Integrar en el dashboard**

En `Dashboard.tsx`: `import { GitSection } from "./GitSection";` y después de `<ToolsSection days={days} projects={d.projects} />`:

```tsx
          <GitSection days={days} projects={d.projects} onSelect={onSelect} />
```

- [ ] **Step 3: Verificación y commit**

Run: `pnpm -C app test && pnpm -C app build`
Expected: PASS.

```bash
git add app/src
git commit -m "feat(ui): sección Git en el dashboard"
```

---

### Task 9: Verificación en la app y documentación

**Files:**
- Modify: `docs/next-steps.md`

- [ ] **Step 1: Suite completa**

Run: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `pnpm -C app test`, `pnpm -C app build` → todo limpio.

- [ ] **Step 2: Verificación manual (con el usuario)**

Run en segundo plano: `pnpm -C app tauri dev`. Pide al usuario, en `BE Backend` (`E:\CORE\rcore-be`):
1. Abrir una Shell, cambiar un archivo, hacer un commit, cambiar otro archivo sin commitear y cerrar la pestaña: la fila de esa sesión muestra `1 commit · +N −M · sin commit +X −Y` y el `title` muestra el autor.
2. El bloque "Git" del proyecto muestra tarjetas y tabla por autor; 7/30/90 días cambian los datos.
3. El dashboard muestra la sección "Git" con `BE Backend`, la tabla por autor y "2 proyecto(s) sin git"; el filtro por proyecto funciona; al hacer clic en el nombre se abre el proyecto.
4. En un proyecto sin git (`Quanto S`) no aparece la columna Git y el bloque dice "Este proyecto no es un repositorio git."
5. La consola de DevTools no tiene errores ni violaciones de CSP, y no se abre ninguna ventana de consola al ejecutar git.

- [ ] **Step 3: `docs/next-steps.md`**

- Estado: plan 5 (actividad de git) completado, con el hash final.
- Sección 0: siguiente paso.
- Sección 2: siguiente plan recomendado **Tareas e hitos** (mover desde la sección 3).
- Pruebas manuales: añadir los puntos 1–4 del Step 2.
- Mejoras menores: "Un mismo autor con dos emails aparece dos veces (no se aplica `.mailmap`)"; "Los archivos sin seguimiento no cuentan en 'sin commit'"; "Si la app se cae a mitad de sesión, esa sesión queda con 'sin commit ?'".

- [ ] **Step 4: Commit**

```bash
git add docs/next-steps.md
git commit -m "docs: next-steps tras el plan 5"
```
