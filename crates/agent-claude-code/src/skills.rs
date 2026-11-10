//! Detección de mattpocock/skills: el plugin de Claude Code y el setup del repo.
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

/// Prefijo de las claves del plugin en `installed_plugins.json` (`<plugin>@<marketplace>`).
const PLUGIN_PREFIX: &str = "mattpocock-skills@";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsStatus {
    /// El plugin está instalado para el usuario o para este proyecto.
    pub plugin: bool,
    /// El repo ya pasó por `/setup-matt-pocock-skills`.
    pub setup: bool,
}

/// `~/.claude`.
pub fn default_claude_home() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".claude"))
}

pub fn skills_status(claude_home: Option<&Path>, project_path: &Path) -> SkillsStatus {
    SkillsStatus {
        plugin: claude_home.is_some_and(|home| plugin_installed(home, project_path)),
        setup: project_path
            .join("docs")
            .join("agents")
            .join("issue-tracker.md")
            .is_file(),
    }
}

/// Lee `plugins/installed_plugins.json`. Si falta o cambió de formato: no instalado.
fn plugin_installed(home: &Path, project: &Path) -> bool {
    let path = home.join("plugins").join("installed_plugins.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(json) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let Some(plugins) = json.get("plugins").and_then(Value::as_object) else {
        return false;
    };
    plugins
        .iter()
        .filter(|(key, _)| key.starts_with(PLUGIN_PREFIX))
        .filter_map(|(_, installs)| installs.as_array())
        .flatten()
        .any(
            |install| match install.get("scope").and_then(Value::as_str) {
                Some("user") => true,
                Some("local") | Some("project") => install
                    .get("projectPath")
                    .and_then(Value::as_str)
                    .is_some_and(|p| same_path(Path::new(p), project)),
                _ => false,
            },
        )
}

/// Misma ruta sin importar separadores ni barra final (y sin mayúsculas en Windows).
fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/');
        if cfg!(windows) {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    };
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home_with(json: &str) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("plugins")).unwrap();
        std::fs::write(
            home.path().join("plugins").join("installed_plugins.json"),
            json,
        )
        .unwrap();
        home
    }

    fn installed(scope: &str, project_path: Option<&str>) -> String {
        let path = project_path
            .map(|p| format!(r#", "projectPath": {}"#, serde_json::to_string(p).unwrap()))
            .unwrap_or_default();
        format!(
            r#"{{"version": 2, "plugins": {{
                "superpowers@superpowers-marketplace": [{{"scope": "user"}}],
                "mattpocock-skills@claude-plugins-official": [{{"scope": "{scope}"{path}}}]
            }}}}"#
        )
    }

    #[test]
    fn user_scope_counts_for_every_project() {
        let home = home_with(&installed("user", None));
        let project = tempfile::tempdir().unwrap();
        assert!(skills_status(Some(home.path()), project.path()).plugin);
    }

    #[test]
    fn local_scope_counts_only_for_its_project() {
        let project = tempfile::tempdir().unwrap();
        let mine = format!("{}/", project.path().display());
        let home = home_with(&installed("local", Some(&mine)));
        assert!(skills_status(Some(home.path()), project.path()).plugin);
        let other = tempfile::tempdir().unwrap();
        assert!(!skills_status(Some(home.path()), other.path()).plugin);
    }

    #[test]
    fn other_plugins_missing_file_or_bad_json_mean_not_installed() {
        let project = tempfile::tempdir().unwrap();
        let only_other =
            home_with(r#"{"version": 2, "plugins": {"superpowers@x": [{"scope": "user"}]}}"#);
        assert!(!skills_status(Some(only_other.path()), project.path()).plugin);
        let broken = home_with("{ esto no es json");
        assert!(!skills_status(Some(broken.path()), project.path()).plugin);
        let empty = tempfile::tempdir().unwrap();
        assert!(!skills_status(Some(empty.path()), project.path()).plugin);
        assert!(!skills_status(None, project.path()).plugin);
    }

    #[test]
    fn setup_is_the_issue_tracker_doc() {
        let project = tempfile::tempdir().unwrap();
        assert!(!skills_status(None, project.path()).setup);
        let agents = project.path().join("docs").join("agents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(agents.join("issue-tracker.md"), "# Issue tracker\n").unwrap();
        assert!(skills_status(None, project.path()).setup);
    }

    #[test]
    fn status_serializes_in_camel_case() {
        let json = serde_json::to_value(SkillsStatus {
            plugin: true,
            setup: false,
        })
        .unwrap();
        assert_eq!(json, serde_json::json!({ "plugin": true, "setup": false }));
    }
}
