//! Agente genérico: lanza cualquier ejecutable del PATH en la carpeta del proyecto.
use orchestator_core::domain::Project;
use orchestator_core::ports::{AgentAdapter, CommandSpec, LaunchCtx};
use orchestator_core::{CoreError, CoreResult};

pub struct CommandAgent {
    id: String,
    name: String,
    program: String,
    args: Vec<String>,
}

impl CommandAgent {
    pub fn new(id: &str, name: &str, program: &str, args: Vec<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            program: program.into(),
            args,
        }
    }

    /// PowerShell en Windows; `$SHELL` (o /bin/bash) en el resto.
    pub fn default_shell() -> Self {
        if cfg!(windows) {
            Self::new("shell", "Shell", "powershell.exe", vec!["-NoLogo".into()])
        } else {
            let sh = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
            Self::new("shell", "Shell", &sh, vec![])
        }
    }
}

impl AgentAdapter for CommandAgent {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn command(&self, _project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
        if !ctx.cwd.is_dir() {
            return Err(CoreError::Validation(format!(
                "la carpeta del proyecto no existe: {}",
                ctx.cwd.display()
            )));
        }
        let program = which::which(&self.program).map_err(|_| {
            CoreError::Agent(format!("no se encontró '{}' en el PATH", self.program))
        })?;
        Ok(CommandSpec {
            program: program.to_string_lossy().into_owned(),
            args: self.args.clone(),
            cwd: ctx.cwd.clone(),
            env: vec![],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use orchestator_core::domain::{NewProject, SessionId};
    use std::path::{Path, PathBuf};

    fn ctx(cwd: &Path) -> LaunchCtx {
        LaunchCtx {
            session_id: SessionId::new(),
            resume_from: None,
            initial_prompt: None,
            cwd: cwd.to_path_buf(),
            extra_dirs: vec![],
            tools: None,
            system_prompt: None,
        }
    }

    fn project_at(path: PathBuf) -> Project {
        Project::create(
            NewProject {
                name: "p".into(),
                path,
                default_agent: "shell".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn resolves_program_and_uses_project_dir() {
        let dir = tempfile::tempdir().unwrap();
        let agent = CommandAgent::new("cargo", "Cargo", "cargo", vec!["--version".into()]);
        let spec = agent
            .command(&project_at(dir.path().to_path_buf()), &ctx(dir.path()))
            .unwrap();
        assert!(Path::new(&spec.program).is_absolute());
        assert_eq!(spec.args, vec!["--version"]);
        assert_eq!(spec.cwd, dir.path());
    }

    #[test]
    fn missing_program_is_agent_error() {
        let dir = tempfile::tempdir().unwrap();
        let agent = CommandAgent::new("x", "X", "definitely-not-a-real-binary-orch", vec![]);
        assert!(matches!(
            agent.command(&project_at(dir.path().to_path_buf()), &ctx(dir.path())),
            Err(CoreError::Agent(_))
        ));
    }

    #[test]
    fn missing_project_dir_is_validation_error() {
        let agent = CommandAgent::new("cargo", "Cargo", "cargo", vec![]);
        let missing = std::env::temp_dir().join("orchestator-missing-dir-7f3a");
        assert!(matches!(
            agent.command(&project_at(missing.clone()), &ctx(&missing)),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn default_shell_is_registered_as_shell() {
        let shell = CommandAgent::default_shell();
        assert_eq!(shell.id(), "shell");
        assert_eq!(shell.name(), "Shell");
    }
}
