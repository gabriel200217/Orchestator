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
