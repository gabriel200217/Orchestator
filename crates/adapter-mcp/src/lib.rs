//! Servidor MCP local de Orchestator: los agentes leen y escriben el tracker del proyecto.
pub mod protocol;
pub mod tools;

pub use protocol::{KNOWN_VERSIONS, Reply, handle, instructions};
