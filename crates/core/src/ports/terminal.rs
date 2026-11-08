use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::CoreResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
}

pub trait PtyHandle: Send + Sync {
    fn write(&self, data: &[u8]) -> CoreResult<()>;
    fn resize(&self, size: PtySize) -> CoreResult<()>;
    fn kill(&self) -> CoreResult<()>;
}

/// Receptor de la salida de un proceso.
/// Contrato: las implementaciones de `PtySpawner` NO deben invocar estos
/// métodos de forma síncrona dentro de `spawn()`; solo desde otro hilo.
pub trait OutputSink: Send + Sync {
    fn on_output(&self, data: &[u8]);
    fn on_exit(&self, code: Option<i32>);
}

pub trait PtySpawner: Send + Sync {
    fn spawn(
        &self,
        spec: &CommandSpec,
        size: PtySize,
        sink: Arc<dyn OutputSink>,
    ) -> CoreResult<Box<dyn PtyHandle>>;
}
