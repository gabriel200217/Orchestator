use std::path::{Path, PathBuf};

use orchestator_core::domain::{Project, SessionId};
use orchestator_core::ports::{
    AgentAdapter, CommandSpec, LaunchCtx, TelemetryCtx, TelemetrySource, ToolGrant,
};
use orchestator_core::{CoreError, CoreResult};

use crate::ClaudeTranscriptSource;

/// Claude Code: cada sesión de Orchestator fija el id de sesión de `claude`, así su
/// transcript queda en `<root>/<carpeta codificada>/<id>.jsonl`.
pub struct ClaudeCodeAgent {
    program: String,
    projects_root: PathBuf,
    /// Carpeta de los archivos de cada sesión (MCP y rol). Sin ella, no hay herramientas ni roles.
    runtime_dir: Option<PathBuf>,
}

impl ClaudeCodeAgent {
    pub fn new(projects_root: PathBuf) -> Self {
        Self {
            program: "claude".into(),
            projects_root,
            runtime_dir: None,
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

    /// Carpeta donde escribir `<sesión>.json` (MCP) y `<sesión>.md` (rol).
    pub fn with_runtime_dir(mut self, dir: PathBuf) -> Self {
        self.runtime_dir = Some(dir);
        self
    }

    fn config_path(&self, session_id: SessionId) -> Option<PathBuf> {
        self.runtime_dir
            .as_ref()
            .map(|d| d.join(format!("{session_id}.json")))
    }

    fn role_path(&self, session_id: SessionId) -> Option<PathBuf> {
        self.runtime_dir
            .as_ref()
            .map(|d| d.join(format!("{session_id}.md")))
    }

    /// Borra las configuraciones de una ejecución anterior (las sesiones no
    /// sobreviven a la app). Devuelve cuántas borró.
    pub fn sweep_runtime_dir(&self) -> usize {
        let Some(dir) = &self.runtime_dir else {
            return 0;
        };
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json" || x == "md"))
            .filter(|p| std::fs::remove_file(p).is_ok())
            .count()
    }

    /// Escribe la configuración del MCP de la sesión; None sin `runtime_dir`.
    fn write_mcp_config(
        &self,
        session_id: SessionId,
        grant: &ToolGrant,
    ) -> CoreResult<Option<PathBuf>> {
        let Some(path) = self.config_path(session_id) else {
            return Ok(None);
        };
        let mut servers = serde_json::Map::new();
        servers.insert(
            grant.name.clone(),
            serde_json::json!({
                "type": "http",
                "url": grant.url,
                "headers": { "Authorization": format!("Bearer {}", grant.token) },
            }),
        );
        let config = serde_json::json!({ "mcpServers": servers });
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, serde_json::to_vec_pretty(&config)?)
        };
        write().map_err(|e| CoreError::Agent(format!("no se pudo preparar el MCP: {e}")))?;
        Ok(Some(path))
    }

    /// Escribe las instrucciones del rol de la sesión; None sin `runtime_dir`.
    fn write_role(&self, session_id: SessionId, text: &str) -> CoreResult<Option<PathBuf>> {
        let Some(path) = self.role_path(session_id) else {
            return Ok(None);
        };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, text)
        };
        write().map_err(|e| CoreError::Agent(format!("no se pudo preparar el rol: {e}")))?;
        Ok(Some(path))
    }
}

impl AgentAdapter for ClaudeCodeAgent {
    fn id(&self) -> &str {
        "claude-code"
    }

    fn name(&self) -> &str {
        "Claude Code"
    }

    fn command(&self, _project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec> {
        if !ctx.cwd.is_dir() {
            return Err(CoreError::Validation(format!(
                "la carpeta no existe: {}",
                ctx.cwd.display()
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
        // `--add-dir` es variádico: va antes de otra opción para no tragarse el prompt.
        for dir in ctx.extra_dirs.iter().filter(|d| d.is_dir()) {
            args.extend(["--add-dir".to_string(), dir.to_string_lossy().into_owned()]);
        }
        // `--mcp-config` y `--allowedTools` también son variádicos: antes de `--session-id`.
        if let Some(grant) = &ctx.tools
            && let Some(path) = self.write_mcp_config(ctx.session_id, grant)?
        {
            args.extend([
                "--mcp-config".to_string(),
                path.to_string_lossy().into_owned(),
                "--allowedTools".into(),
                format!("mcp__{}__*", grant.name),
            ]);
        }
        if let Some(text) = &ctx.system_prompt
            && let Some(path) = self.write_role(ctx.session_id, text)?
        {
            args.extend([
                "--append-system-prompt-file".to_string(),
                path.to_string_lossy().into_owned(),
            ]);
        }
        args.extend(["--session-id".to_string(), ctx.session_id.to_string()]);
        if let Some(prompt) = &ctx.initial_prompt {
            args.push(prompt.clone());
        }
        Ok(CommandSpec {
            program: program.to_string_lossy().into_owned(),
            args,
            cwd: ctx.cwd.clone(),
            env: vec![],
        })
    }

    fn supports_resume(&self) -> bool {
        true
    }

    /// Claude Code crea el transcript con el primer mensaje: sin él no hay nada
    /// que `--resume` pueda encontrar ("not found").
    fn has_conversation(&self, cwd: &Path, session_id: SessionId) -> bool {
        self.projects_root
            .join(crate::encode_project_dir(cwd))
            .join(format!("{session_id}.jsonl"))
            .is_file()
    }

    fn has_telemetry(&self) -> bool {
        true
    }

    fn supports_tools(&self) -> bool {
        self.runtime_dir.is_some()
    }

    fn supports_roles(&self) -> bool {
        self.runtime_dir.is_some()
    }

    fn cleanup(&self, session_id: SessionId) {
        for path in [self.config_path(session_id), self.role_path(session_id)]
            .into_iter()
            .flatten()
        {
            let _ = std::fs::remove_file(path);
        }
    }

    fn telemetry(&self, ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>> {
        Some(Box::new(ClaudeTranscriptSource::new(
            &self.projects_root,
            &ctx.cwd,
            ctx.session_id,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use orchestator_core::domain::NewProject;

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

    fn ctx_for(cwd: &Path) -> LaunchCtx {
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
        assert!(!a.supports_tools());
        assert!(!a.supports_roles());
    }

    fn grant() -> ToolGrant {
        ToolGrant {
            name: "orchestator".into(),
            url: "http://127.0.0.1:4567/mcp".into(),
            token: "tok".into(),
        }
    }

    #[test]
    fn tools_write_the_config_and_go_before_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("mcp");
        let a = agent(dir.path()).with_runtime_dir(runtime.clone());
        assert!(a.supports_tools());
        let mut ctx = ctx_for(dir.path());
        ctx.tools = Some(grant());
        ctx.initial_prompt = Some("/to-spec".into());
        let spec = a
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        let file = runtime.join(format!("{}.json", ctx.session_id));
        let at = spec.args.iter().position(|x| x == "--mcp-config").unwrap();
        assert_eq!(spec.args[at + 1], file.to_string_lossy());
        assert_eq!(spec.args[at + 2], "--allowedTools");
        assert_eq!(spec.args[at + 3], "mcp__orchestator__*");
        let sid = spec.args.iter().position(|x| x == "--session-id").unwrap();
        assert!(at < sid);
        assert_eq!(spec.args.last().unwrap(), "/to-spec");
        let config: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let server = &config["mcpServers"]["orchestator"];
        assert_eq!(server["type"], "http");
        assert_eq!(server["url"], "http://127.0.0.1:4567/mcp");
        assert_eq!(server["headers"]["Authorization"], "Bearer tok");
        a.cleanup(ctx.session_id);
        assert!(!file.exists());
        a.cleanup(ctx.session_id); // sin error si ya no está
    }

    #[test]
    fn without_runtime_dir_there_are_no_tools() {
        let dir = tempfile::tempdir().unwrap();
        let a = agent(dir.path());
        assert!(!a.supports_tools());
        assert!(!a.supports_roles());
        let mut ctx = ctx_for(dir.path());
        ctx.tools = Some(grant());
        ctx.system_prompt = Some("rol".into());
        let spec = a
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        assert!(!spec.args.contains(&"--mcp-config".to_string()));
        assert!(
            !spec
                .args
                .contains(&"--append-system-prompt-file".to_string())
        );
    }

    #[test]
    fn an_unwritable_runtime_dir_is_an_agent_error() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("es-un-archivo");
        std::fs::write(&blocker, "").unwrap();
        let a = agent(dir.path()).with_runtime_dir(blocker.join("mcp"));
        let mut ctx = ctx_for(dir.path());
        ctx.tools = Some(grant());
        match a.command(&project_at(dir.path().to_path_buf()), &ctx) {
            Err(CoreError::Agent(m)) => assert!(m.starts_with("no se pudo preparar el MCP"), "{m}"),
            other => panic!("se esperaba un error de agente: {other:?}"),
        }
    }

    #[test]
    fn sweep_removes_only_session_files() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("runtime");
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(runtime.join("a.json"), "{}").unwrap();
        std::fs::write(runtime.join("a.md"), "rol").unwrap();
        std::fs::write(runtime.join("b.json"), "{}").unwrap();
        std::fs::write(runtime.join("nota.txt"), "x").unwrap();
        let a = agent(dir.path()).with_runtime_dir(runtime.clone());
        assert_eq!(a.sweep_runtime_dir(), 3);
        assert!(runtime.join("nota.txt").exists());
        assert_eq!(agent(dir.path()).sweep_runtime_dir(), 0);
    }

    #[test]
    fn a_role_is_written_to_a_file_that_goes_before_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("runtime");
        let a = agent(dir.path()).with_runtime_dir(runtime.clone());
        assert!(a.supports_roles());
        let mut ctx = ctx_for(dir.path());
        ctx.system_prompt = Some("Reglas\n\n# Rol: Spec".into());
        ctx.initial_prompt = Some("Escribe la spec.".into());
        let spec = a
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        let file = runtime.join(format!("{}.md", ctx.session_id));
        let at = spec
            .args
            .iter()
            .position(|x| x == "--append-system-prompt-file")
            .unwrap();
        assert_eq!(spec.args[at + 1], file.to_string_lossy());
        let sid = spec.args.iter().position(|x| x == "--session-id").unwrap();
        assert!(at < sid);
        assert_eq!(spec.args.last().unwrap(), "Escribe la spec.");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "Reglas\n\n# Rol: Spec"
        );
        a.cleanup(ctx.session_id);
        assert!(!file.exists());
    }

    #[test]
    fn role_and_tools_keep_their_order_and_are_both_cleaned_up() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("runtime");
        let a = agent(dir.path()).with_runtime_dir(runtime.clone());
        let mut ctx = ctx_for(dir.path());
        ctx.tools = Some(grant());
        ctx.system_prompt = Some("rol".into());
        let spec = a
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        let pos = |flag: &str| spec.args.iter().position(|x| x == flag).unwrap();
        assert!(pos("--mcp-config") < pos("--append-system-prompt-file"));
        assert!(pos("--append-system-prompt-file") < pos("--session-id"));
        a.cleanup(ctx.session_id);
        assert!(!runtime.join(format!("{}.json", ctx.session_id)).exists());
        assert!(!runtime.join(format!("{}.md", ctx.session_id)).exists());
    }

    #[test]
    fn an_unwritable_runtime_dir_fails_the_role() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("es-un-archivo");
        std::fs::write(&blocker, "").unwrap();
        let a = agent(dir.path()).with_runtime_dir(blocker.join("runtime"));
        let mut ctx = ctx_for(dir.path());
        ctx.system_prompt = Some("rol".into());
        match a.command(&project_at(dir.path().to_path_buf()), &ctx) {
            Err(CoreError::Agent(m)) => {
                assert!(m.starts_with("no se pudo preparar el rol"), "{m}")
            }
            other => panic!("se esperaba un error de agente: {other:?}"),
        }
    }

    #[test]
    fn new_conversation_pins_the_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_for(dir.path());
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
        let mut ctx = ctx_for(dir.path());
        ctx.initial_prompt = Some("/to-tickets".into());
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
        let mut ctx = ctx_for(dir.path());
        ctx.resume_from = Some(prev);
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
    fn command_uses_ctx_cwd_and_add_dir_before_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let missing = dir.path().join("no-existe");
        let mut ctx = ctx_for(dir.path());
        ctx.extra_dirs = vec![other.path().to_path_buf(), missing];
        ctx.initial_prompt = Some("/to-spec".into());
        let spec = agent(dir.path())
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap();
        assert_eq!(spec.cwd, dir.path());
        let add = spec.args.iter().position(|a| a == "--add-dir").unwrap();
        assert_eq!(spec.args[add + 1], other.path().to_string_lossy());
        assert_eq!(
            spec.args.iter().filter(|a| *a == "--add-dir").count(),
            1,
            "omite el que no existe"
        );
        let sid = spec.args.iter().position(|a| a == "--session-id").unwrap();
        assert!(add < sid);
        assert_eq!(spec.args.last().unwrap(), "/to-spec");
    }

    #[test]
    fn command_fails_when_cwd_missing() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_for(&dir.path().join("nada"));
        let err = agent(dir.path())
            .command(&project_at(dir.path().to_path_buf()), &ctx)
            .unwrap_err();
        assert!(matches!(err, CoreError::Validation(_)));
    }

    #[test]
    fn missing_program_is_an_agent_error() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_for(dir.path());
        let no_bin = ClaudeCodeAgent::new(dir.path().to_path_buf())
            .with_program("definitely-not-claude-orch");
        assert!(matches!(
            no_bin.command(&project_at(dir.path().to_path_buf()), &ctx),
            Err(CoreError::Agent(_))
        ));
    }

    #[test]
    fn a_conversation_exists_only_once_its_transcript_does() {
        let root = tempfile::tempdir().unwrap();
        let cwd = PathBuf::from(r"E:\Orchestator");
        let id = SessionId::new();
        let a = ClaudeCodeAgent::new(root.path().to_path_buf());
        assert!(!a.has_conversation(&cwd, id));
        let file = root
            .path()
            .join(crate::encode_project_dir(&cwd))
            .join(format!("{id}.jsonl"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "").unwrap();
        assert!(a.has_conversation(&cwd, id));
        assert!(!a.has_conversation(&cwd, SessionId::new()));
    }

    #[test]
    fn telemetry_reads_the_session_transcript_under_the_root() {
        let root = tempfile::tempdir().unwrap();
        let cwd = PathBuf::from(r"E:\Orchestator");
        let id = SessionId::new();
        let file = root
            .path()
            .join(crate::encode_project_dir(&cwd))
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
                cwd,
            })
            .expect("claude-code ofrece telemetría");
        assert_eq!(source.poll().unwrap().usage.len(), 1);
    }
}
