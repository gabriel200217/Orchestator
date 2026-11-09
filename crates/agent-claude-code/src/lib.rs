//! Adaptador de Claude Code: lanzamiento con `--session-id`, lectura de sus
//! transcripts JSONL y tabla de precios editable.
mod agent;
mod pricing;
mod transcript;

pub use agent::ClaudeCodeAgent;
pub use pricing::{DEFAULT_PRICING_TOML, ModelPrice, TomlPricing};
pub use transcript::{ClaudeTranscriptSource, encode_project_dir};
