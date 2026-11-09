//! Adaptador de Claude Code: lanzamiento con `--session-id`, lectura de sus
//! transcripts JSONL y tabla de precios editable.
mod pricing;
mod transcript;

pub use pricing::{DEFAULT_PRICING_TOML, ModelPrice, TomlPricing};
pub use transcript::{ClaudeTranscriptSource, encode_project_dir};
