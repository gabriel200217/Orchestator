//! Adaptador de git: implementa `VcsProvider` ejecutando la CLI de `git`.
mod cli;
mod parse;

pub use cli::GitCli;
