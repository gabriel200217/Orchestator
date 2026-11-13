//! Adaptador de persistencia SQLite para los repositorios del núcleo.
mod activity;
mod comments;
mod db;
mod docs;
mod pending;
mod projects;
mod repos;
mod role_prompts;
mod sessions;
mod steps;
mod tasks;
mod time;
mod tools;
mod usage;

pub use activity::SqliteActivityRepo;
pub use comments::SqliteCommentRepo;
pub use db::{Db, latest_version, migrate_to};
pub use docs::SqliteDocRepo;
pub use pending::SqliteSessionPendingRepo;
pub use projects::SqliteProjectRepo;
pub use repos::SqliteRepoRepo;
pub use role_prompts::SqliteRolePromptRepo;
pub use sessions::SqliteSessionRepo;
pub use steps::SqliteStepRepo;
pub use tasks::{SqliteMilestoneRepo, SqliteTaskRepo};
pub use tools::SqliteToolCallRepo;
pub use usage::SqliteUsageRepo;
