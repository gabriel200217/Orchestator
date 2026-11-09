use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    #[error("no encontrado: {0}")]
    NotFound(String),
    #[error("validación: {0}")]
    Validation(String),
    #[error("almacenamiento: {0}")]
    Storage(String),
    #[error("terminal: {0}")]
    Terminal(String),
    #[error("agente: {0}")]
    Agent(String),
    #[error("git: {0}")]
    Vcs(String),
}

pub type CoreResult<T> = Result<T, CoreError>;
