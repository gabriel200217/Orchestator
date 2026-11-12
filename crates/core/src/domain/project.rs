use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::ProjectId;
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub path: PathBuf,
    pub default_agent: String,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub archived: bool,
    /// Las sesiones en un repo concreto también ven los demás.
    #[serde(default)]
    pub agents_see_all_repos: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProject {
    pub name: String,
    pub path: PathBuf,
    pub default_agent: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Project {
    pub fn create(input: NewProject, now: DateTime<Utc>) -> CoreResult<Self> {
        let project = Self {
            id: ProjectId::new(),
            name: input.name.trim().to_string(),
            path: input.path,
            default_agent: input.default_agent.trim().to_string(),
            tags: normalize_tags(input.tags),
            created_at: now,
            archived: false,
            agents_see_all_repos: false,
        };
        project.validate()?;
        Ok(project)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation(
                "el nombre del proyecto no puede estar vacío".into(),
            ));
        }
        if !self.path.is_absolute() {
            return Err(CoreError::Validation(format!(
                "la ruta del proyecto debe ser absoluta: {}",
                self.path.display()
            )));
        }
        if self.default_agent.trim().is_empty() {
            return Err(CoreError::Validation(
                "el agente por defecto no puede estar vacío".into(),
            ));
        }
        Ok(())
    }
}

pub(crate) fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn input(name: &str) -> NewProject {
        NewProject {
            name: name.into(),
            path: std::env::temp_dir().join("demo"),
            default_agent: "shell".into(),
            tags: vec![" Rust ".into(), "rust".into(), "".into(), "CLI".into()],
        }
    }

    #[test]
    fn create_trims_and_normalizes() {
        let now = Utc::now();
        let p = Project::create(input("  Demo "), now).unwrap();
        assert_eq!(p.name, "Demo");
        assert_eq!(p.tags, vec!["cli", "rust"]);
        assert!(!p.archived);
        assert_eq!(p.created_at, now);
    }

    #[test]
    fn empty_name_rejected() {
        assert!(matches!(
            Project::create(input("   "), Utc::now()),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn relative_path_rejected() {
        let mut i = input("x");
        i.path = PathBuf::from("relative/dir");
        assert!(matches!(
            Project::create(i, Utc::now()),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn empty_agent_rejected() {
        let mut i = input("x");
        i.default_agent = "  ".into();
        assert!(matches!(
            Project::create(i, Utc::now()),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn ids_roundtrip_through_string() {
        let id = ProjectId::new();
        let parsed: ProjectId = id.to_string().parse().unwrap();
        assert_eq!(id, parsed);
        assert!("nope".parse::<ProjectId>().is_err());
    }

    #[test]
    fn serializes_camel_case() {
        let p = Project::create(input("Demo"), Utc::now()).unwrap();
        let v = serde_json::to_value(&p).unwrap();
        assert!(v.get("defaultAgent").is_some());
        assert!(v.get("createdAt").is_some());
        assert!(v.get("id").unwrap().is_string());
    }
}
