//! Actividad de git: commits, cambios sin commit y agregados por autor.
use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::{ProjectId, RepoId, SessionId};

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
    /// Suma de sus repos (un commit compartido por dos carpetas cuenta una vez).
    #[serde(flatten)]
    pub totals: GitTotals,
    /// Repos con commits en el rango, en el orden del proyecto.
    pub repos: Vec<RepoGit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoGit {
    pub repo_id: RepoId,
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
        groups
            .entry(c.author_email.to_lowercase())
            .or_default()
            .push(c);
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

/// Une los commits con el mismo hash (un commit de monorepo visto desde dos carpetas),
/// concatenando sus archivos. Conserva el orden de la primera aparición.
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

/// Commits con `from <= ts < to`.
pub fn commits_in(commits: &[Commit], from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<&Commit> {
    commits
        .iter()
        .filter(|c| c.ts >= from && c.ts < to)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};

    fn t(secs: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 9, 12, 0, 0).unwrap() + Duration::seconds(secs)
    }

    fn snap(entries: &[(&str, u64, u64)]) -> PendingSnapshot {
        entries
            .iter()
            .map(|(p, a, r)| (p.to_string(), (*a, *r)))
            .collect()
    }

    fn c(hash: &str, email: &str, name: &str, secs: i64, files: &[(&str, u64, u64)]) -> Commit {
        Commit {
            hash: hash.into(),
            author_name: name.into(),
            author_email: email.into(),
            ts: t(secs),
            files: files
                .iter()
                .map(|(p, a, r)| FileChange {
                    path: p.to_string(),
                    added: *a,
                    removed: *r,
                })
                .collect(),
        }
    }

    #[test]
    fn pending_delta_counts_only_growth_per_file() {
        let start = snap(&[
            ("viejo.rs", 500, 10),
            ("encoge.rs", 30, 30),
            ("igual.rs", 5, 1),
        ]);
        let end = snap(&[
            ("viejo.rs", 520, 10),
            ("encoge.rs", 10, 40),
            ("igual.rs", 5, 1),
            ("nuevo.rs", 7, 0),
        ]);
        assert_eq!(
            pending_delta(&start, &end),
            LineDelta {
                files: 3,
                added: 27,
                removed: 10
            }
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
            GitTotals {
                commits: 2,
                files: 2,
                added: 6,
                removed: 3
            }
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
        assert_eq!(
            stats[0].totals,
            GitTotals {
                commits: 2,
                files: 2,
                added: 2,
                removed: 0
            }
        );
    }

    #[test]
    fn commits_in_uses_half_open_range() {
        let list = [
            c("1", "a", "A", 0, &[]),
            c("2", "a", "A", 60, &[]),
            c("3", "a", "A", 120, &[]),
        ];
        let hashes: Vec<&str> = commits_in(&list, t(0), t(120))
            .iter()
            .map(|c| c.hash.as_str())
            .collect();
        assert_eq!(hashes, vec!["1", "2"]);
    }

    #[test]
    fn merge_by_hash_joins_files_of_the_same_commit() {
        let merged = merge_by_hash(vec![
            c("h", "a@x", "Ana", 0, &[("back/a.rs", 1, 0)]),
            c("otro", "a@x", "Ana", 5, &[("x.rs", 1, 1)]),
            c("h", "a@x", "Ana", 0, &[("front/b.ts", 2, 0)]),
        ]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].hash, "h");
        assert_eq!(merged[0].files.len(), 2);
        assert_eq!(
            totals(&merged),
            GitTotals {
                commits: 2,
                files: 3,
                added: 4,
                removed: 1
            }
        );
    }

    #[test]
    fn dtos_serialize_flat_and_camel_case() {
        let s = GitStats {
            author_name: "Ana".into(),
            author_email: "a@x".into(),
            totals: GitTotals {
                commits: 1,
                files: 2,
                added: 3,
                removed: 4,
            },
        };
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::json!({"authorName":"Ana","authorEmail":"a@x","commits":1,"files":2,"added":3,"removed":4})
        );
    }
}
