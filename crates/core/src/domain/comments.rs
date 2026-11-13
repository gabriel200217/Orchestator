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
        assert_eq!(
            (c.task_id, c.body.as_str(), c.created_at),
            (t, "hola", now())
        );
        assert_eq!(
            TaskComment::create(t, Author::Human, None, " \n ", now()),
            Err(CoreError::Validation(
                "el comentario no puede estar vacío".into()
            ))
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
