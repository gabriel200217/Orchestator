//! Adaptador de Claude Code: lanzamiento con `--session-id`, lectura de sus
//! transcripts JSONL, tabla de precios editable y detección de mattpocock/skills.
mod agent;
mod pricing;
mod skills;
mod transcript;

pub use agent::ClaudeCodeAgent;
pub use pricing::{DEFAULT_PRICING_TOML, ModelPrice, TomlPricing};
pub use skills::{SkillsStatus, default_claude_home, skills_status};
pub use transcript::{ClaudeTranscriptSource, encode_project_dir};
