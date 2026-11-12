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
        assert!(
            matches!(err, CoreError::Validation(m) if m.starts_with("la ruta del repo debe ser absoluta"))
        );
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
        assert!(paths_overlap(
            Path::new(r"E:\Mono"),
            Path::new(r"e:/mono/back")
        ));
        assert!(same_path(Path::new(r"E:\a\b"), Path::new("e:/a/b/")));
    }

    #[test]
    fn serializes_camel_case() {
        let r = Repo::create(input("b", std::env::temp_dir().join("b")), 0).unwrap();
        let v = serde_json::to_value(&r).unwrap();
        assert!(v.get("projectId").is_some());
    }

    #[test]
    fn same_path_ignores_trailing_separators() {
        let base = std::env::temp_dir().join("demo");
        let with_slash = PathBuf::from(format!("{}{}", base.display(), std::path::MAIN_SEPARATOR));
        assert!(same_path(&base, &with_slash));
        assert!(!same_path(&base, &std::env::temp_dir().join("other")));
    }

    #[cfg(windows)]
    #[test]
    fn same_path_is_case_insensitive_on_windows() {
        assert!(same_path(
            Path::new(r"E:\Orchestator"),
            Path::new(r"e:\orchestator\")
        ));
        assert!(same_path(Path::new(r"E:\a\b"), Path::new("E:/a/b")));
    }
}
