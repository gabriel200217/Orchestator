use std::path::PathBuf;

use orchestator_core::domain::{Project, SessionId};
use orchestator_core::ports::{
    AgentAdapter, CommandSpec, LaunchCtx, TelemetryCtx, TelemetrySource,
};
use orchestator_core::{CoreError, CoreResult};

use crate::ClaudeTranscriptSource;

/// Claude Code: cada sesión de Orchestator fija el id de sesión de `claude`, así su
/// transcript queda en `<root>/<carpeta codificada>/<id>.jsonl`.
pub struct ClaudeCodeAgent {
    program: String,
    projects_root: PathBuf,
}

impl ClaudeCodeAgent {
    pub fn new(projects_root: PathBuf) -> Self {
        Self {
            program: "claude".into(),
            projects_root,
        }
    }

    /// Ejecutable alternativo (tests).
    pub fn with_program(mut self, program: &str) -> Self {
        self.program = program.into();
        self
    }

    /// `~/.claude/projects`, donde Claude Code guarda los transcripts.
    pub fn default_root() -> Option<PathBuf> {
        dirs::home_dir().map(|home| home.join(".claude").join("projects"))
    }
}

impl AgentAdapter for ClaudeCodeAgent {
    fn id(&self) -> &str {
        "claude-code"
    }

    fn name(&self) -> &str {
        "Claude Code"
    }

    fn command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
        if !project.path.is_dir() {
            return Err(CoreError::Validation(format!(
                "la carpeta del proyecto no existe: {}",
                project.path.display()
            )));
        }
        let program = which::which(&self.program).map_err(|_| {
            CoreError::Agent(format!("no se encontró '{}' en el PATH", self.program))
        })?;
        let mut args = Vec::new();
        if let Some(prev) = ctx.resume_from {
            args.extend([
                "--resume".to_string(),
                prev.to_string(),
                "--fork-session".into(),
            ]);
        }
        args.extend(["--session-id".to_string(), ctx.session_id.to_string()]);
        if let Some(prompt) = &ctx.initial_prompt {
            args.push(prompt.clone());
        }
        Ok(CommandSpec {
            program: program.to_string_lossy().into_owned(),
            args,
            cwd: project.path.clone(),
            env: vec![],
        })
    }

    fn supports_resume(&self) -> bool {
        true
    }

    /// Claude Code crea el transcript con el primer mensaje: sin él no hay nada
    /// que `--resume` pueda encontrar ("not found").
    fn has_conversation(&self, project: &Project, session_id: SessionId) -> bool {
        self.projects_root
            .join(crate::encode_project_dir(&project.path))
            .join(format!("{session_id}.jsonl"))
            .is_file()
    }

    fn has_telemetry(&self) -> bool {
        true
    }

    fn telemetry(&self, ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
        Some(Box::new(ClaudeTranscriptSource::new(
            &self.projects_root,
            &ctx.project_path,
            ctx.session_id,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use orchestator_core::domain::NewProject;
    use std::path::Path;

    fn project_at(path: PathBuf) -> Project {
        Project::create(
            NewProject {
                name: "p".into(),
                path,
                default_agent: "claude-code".into(),
                tags: vec![],
            },
            Utc::now(),
        )
        .unwrap()
    }

    fn agent(root: &Path) -> ClaudeCodeAgent {
        // `cargo` existe seguro en el PATH de quien compila; así no se depende de `claude`.
        ClaudeCodeAgent::new(root.to_path_buf()).with_program("cargo")
    }

    #[test]
    fn identity_and_resume_support() {
        let a = ClaudeCodeAgent::new(PathBuf::from("x"));
        assert_eq!(
            (a.id(), a.name(), a.supports_resume()),
            ("claude-code", "Claude Code", true)
        );
        assert!(a.has_telemetry());
    }

    #[test]
    fn new_conversation_pins_the_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = LaunchCtx {
            session_id: SessionId::new(),
            resume_from: None,
            initial_prompt: None,
        };
        let spec = agent(dir.path())
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        assert!(Path::new(&spec.program).is_absolute());
        assert_eq!(
            spec.args,
            vec!["--session-id".to_string(), ctx.session_id.to_string()]
        );
        assert_eq!(spec.cwd, dir.path());
    }

    #[test]
    fn the_initial_prompt_goes_last() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = LaunchCtx {
            session_id: SessionId::new(),
            resume_from: None,
            initial_prompt: Some("/to-tickets".into()),
        };
        let spec = agent(dir.path())
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        assert_eq!(
            spec.args,
            vec![
                "--session-id".to_string(),
                ctx.session_id.to_string(),
                "/to-tickets".into()
            ]
        );
    }

    #[test]
    fn continuing_forks_the_previous_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let prev = SessionId::new();
        let ctx = LaunchCtx {
            session_id: SessionId::new(),
            resume_from: Some(prev),
            initial_prompt: None,
        };
        let spec = agent(dir.path())
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        assert_eq!(
            spec.args,
            vec![
                "--resume".to_string(),
                prev.to_string(),
                "--fork-session".into(),
                "--session-id".into(),
                ctx.session_id.to_string()
            ]
        );
    }

    #[test]
    fn missing_program_or_dir_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = LaunchCtx {
            session_id: SessionId::new(),
            resume_from: None,
            initial_prompt: None,
        };
        let no_bin = ClaudeCodeAgent::new(dir.path().to_path_buf())
            .with_program("definitely-not-claude-orch");
        assert!(matches!(
            no_bin.command(&project_at(dir.path().to_path_buf()), &ctx),
            Err(CoreError::Agent(_))
        ));
        let missing = std::env::temp_dir().join("orchestator-missing-dir-c1a0");
        assert!(matches!(
            agent(dir.path()).command(&project_at(missing), &ctx),
            Err(CoreError::Validation(_))
        ));
    }

    #[test]
    fn a_conversation_exists_only_once_its_transcript_does() {
        let root = tempfile::tempdir().unwrap();
        let project = project_at(PathBuf::from(r"E:\Orchestator"));
        let id = SessionId::new();
        let a = ClaudeCodeAgent::new(root.path().to_path_buf());
        assert!(!a.has_conversation(&project, id));
        let file = root
            .path()
            .join(crate::encode_project_dir(&project.path))
            .join(format!("{id}.jsonl"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "").unwrap();
        assert!(a.has_conversation(&project, id));
        assert!(!a.has_conversation(&project, SessionId::new()));
    }

    #[test]
    fn telemetry_reads_the_session_transcript_under_the_root() {
        let root = tempfile::tempdir().unwrap();
        let project = PathBuf::from(r"E:\Orchestator");
        let id = SessionId::new();
        let file = root
            .path()
            .join(crate::encode_project_dir(&project))
            .join(format!("{id}.jsonl"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"model\":\"claude-opus-5-5\",\"usage\":{\"input_tokens\":1,\"output_tokens\":2}}}\n",
        )
        .unwrap();
        let mut source = ClaudeCodeAgent::new(root.path().to_path_buf())
            .telemetry(&TelemetryCtx {
                session_id: id,
                project_path: project,
            })
            .expect("claude-code ofrece telemetría");
        assert_eq!(source.poll().unwrap().usage.len(), 1);
    }
}
