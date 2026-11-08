//! Núcleo de Orchestator: dominio, puertos (traits) y casos de uso. Sin IO.
pub mod domain;
pub mod error;

pub use error::{CoreError, CoreResult};
