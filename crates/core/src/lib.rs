//! Núcleo de Orchestator: dominio, puertos (traits) y casos de uso. Sin IO.
pub mod domain;
pub mod error;
pub mod events;
pub mod ports;
pub mod registry;
pub mod services;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::{CoreError, CoreResult};
