use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use orchestator_core::CoreResult;
use orchestator_core::domain::{AgentUsage, SessionId};
use orchestator_core::ports::{TelemetryBatch, TelemetrySource};
use serde_json::Value;

/// Carpeta de proyecto tal como la nombra Claude Code bajo `~/.claude/projects`:
/// cada carácter que no sea `[A-Za-z0-9]` se sustituye por `-`.
pub fn encode_project_dir(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Lee de forma incremental el transcript de una sesión y los de sus subagentes.
pub struct ClaudeTranscriptSource {
    session_id: SessionId,
    dir: PathBuf,
    offsets: HashMap<PathBuf, u64>,
    emitted: HashSet<String>,
}

impl ClaudeTranscriptSource {
    pub fn new(projects_root: &Path, project_path: &Path, session_id: SessionId) -> Self {
        Self {
            session_id,
            dir: projects_root.join(encode_project_dir(project_path)),
            offsets: HashMap::new(),
            emitted: HashSet::new(),
        }
    }

    fn files(&self) -> Vec<(PathBuf, bool)> {
        let id = self.session_id.to_string();
        let mut files = vec![(self.dir.join(format!("{id}.jsonl")), false)];
        if let Ok(entries) = std::fs::read_dir(self.dir.join(&id).join("subagents")) {
            let mut subs: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
                .collect();
            subs.sort();
            files.extend(subs.into_iter().map(|p| (p, true)));
        }
        files
    }

    /// Líneas completas nuevas desde el último desplazamiento guardado.
    fn read_new_lines(&mut self, path: &Path) -> io::Result<Vec<String>> {
        let mut file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut offset = self.offsets.get(path).copied().unwrap_or(0);
        if file.metadata()?.len() < offset {
            offset = 0; // el archivo se reescribió: releer (los ya emitidos se descartan)
        }
        file.seek(SeekFrom::Start(offset))?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;
        let complete = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        self.offsets
            .insert(path.to_path_buf(), offset + complete as u64);
        Ok(String::from_utf8_lossy(&buf[..complete])
            .lines()
            .map(str::to_owned)
            .collect())
    }
}

impl TelemetrySource for ClaudeTranscriptSource {
    fn poll(&mut self) -> CoreResult<TelemetryBatch> {
        let mut out = Vec::new();
        for (path, sidechain) in self.files() {
            let lines = match self.read_new_lines(&path) {
                Ok(lines) => lines,
                Err(e) => {
                    eprintln!("telemetría: no se pudo leer {}: {e}", path.display());
                    continue;
                }
            };
            for line in lines.iter().filter(|l| !l.trim().is_empty()) {
                match parse_line(line, self.session_id, sidechain) {
                    Ok(Some(usage)) => {
                        if self.emitted.insert(usage.message_id.clone()) {
                            out.push(usage);
                        }
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("telemetría: línea inválida en {}: {e}", path.display()),
                }
            }
        }
        Ok(TelemetryBatch {
            usage: out,
            tools: vec![],
        })
    }
}

/// Convierte una línea del transcript en uso, si es un mensaje del asistente con `usage`.
pub(crate) fn parse_line(
    line: &str,
    session_id: SessionId,
    sidechain: bool,
) -> Result<Option<AgentUsage>, serde_json::Error> {
    let v: Value = serde_json::from_str(line)?;
    if v.get("type").and_then(Value::as_str) != Some("assistant") {
        return Ok(None);
    }
    let message = &v["message"];
    let (Some(id), Some(usage)) = (
        message.get("id").and_then(Value::as_str),
        message.get("usage"),
    ) else {
        return Ok(None);
    };
    let n = |value: &Value, key: &str| value.get(key).and_then(Value::as_i64).unwrap_or(0);
    let (cache_write_5m, cache_write_1h) = match usage.get("cache_creation") {
        Some(c) if c.is_object() => (
            n(c, "ephemeral_5m_input_tokens"),
            n(c, "ephemeral_1h_input_tokens"),
        ),
        _ => (n(usage, "cache_creation_input_tokens"), 0),
    };
    let ts = v
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);
    Ok(Some(AgentUsage {
        session_id,
        message_id: id.to_owned(),
        model: message
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned(),
        input: n(usage, "input_tokens"),
        output: n(usage, "output_tokens"),
        cache_read: n(usage, "cache_read_input_tokens"),
        cache_write_5m,
        cache_write_1h,
        sidechain: sidechain
            || v.get("isSidechain")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        cost_usd: 0.0,
        priced: false,
        ts,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    #[allow(clippy::too_many_arguments)]
    fn assistant(
        id: &str,
        model: &str,
        input: i64,
        output: i64,
        read: i64,
        w5m: i64,
        w1h: i64,
        block: &str,
    ) -> String {
        json!({
            "type": "assistant",
            "timestamp": "2026-11-08T16:12:47.254Z",
            "message": {
                "id": id,
                "model": model,
                "content": [{ "type": block }],
                "usage": {
                    "input_tokens": input,
                    "output_tokens": output,
                    "cache_read_input_tokens": read,
                    "cache_creation_input_tokens": w5m + w1h,
                    "cache_creation": {
                        "ephemeral_5m_input_tokens": w5m,
                        "ephemeral_1h_input_tokens": w1h
                    }
                }
            }
        })
        .to_string()
    }

    fn user_line() -> String {
        json!({ "type": "user", "message": { "role": "user", "content": "x" } }).to_string()
    }

    struct Fx {
        _root: tempfile::TempDir,
        dir: PathBuf,
        id: SessionId,
        source: ClaudeTranscriptSource,
    }

    fn fx() -> Fx {
        let root = tempfile::tempdir().unwrap();
        let project = PathBuf::from(r"E:\Orchestator");
        let id = SessionId::new();
        let dir = root.path().join(encode_project_dir(&project));
        std::fs::create_dir_all(&dir).unwrap();
        let source = ClaudeTranscriptSource::new(root.path(), &project, id);
        Fx {
            _root: root,
            dir,
            id,
            source,
        }
    }

    fn append(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    fn main_file(f: &Fx) -> PathBuf {
        f.dir.join(format!("{}.jsonl", f.id))
    }

    #[test]
    fn encodes_every_non_alphanumeric_char() {
        assert_eq!(
            encode_project_dir(Path::new(r"E:\Orchestator")),
            "E--Orchestator"
        );
        assert_eq!(
            encode_project_dir(Path::new(r"C:\Users\gabi_\Temp\tmp.x")),
            "C--Users-gabi--Temp-tmp-x"
        );
        assert_eq!(encode_project_dir(Path::new("/home/a.b/c")), "-home-a-b-c");
    }

    #[test]
    fn missing_transcript_yields_nothing() {
        let mut f = fx();
        assert!(f.source.poll().unwrap().usage.is_empty());
    }

    #[test]
    fn counts_each_message_once_and_maps_fields() {
        let mut f = fx();
        let text = [
            assistant("m1", "claude-opus-5-5", 2, 180, 32848, 0, 15719, "thinking"),
            user_line(),
            assistant("m1", "claude-opus-5-5", 2, 180, 32848, 0, 15719, "tool_use"),
            assistant("m2", "claude-opus-5-5", 3, 50, 100, 7, 0, "text"),
        ]
        .join("\n")
            + "\n";
        append(&main_file(&f), &text);
        let got = f.source.poll().unwrap().usage;
        assert_eq!(got.len(), 2);
        let m1 = &got[0];
        assert_eq!(
            (
                m1.message_id.as_str(),
                m1.input,
                m1.output,
                m1.cache_read,
                m1.cache_write_5m,
                m1.cache_write_1h
            ),
            ("m1", 2, 180, 32848, 0, 15719)
        );
        assert_eq!(m1.session_id, f.id);
        assert!(!m1.sidechain && !m1.priced);
        assert_eq!(m1.ts.to_rfc3339(), "2026-11-08T16:12:47.254+00:00");
        assert_eq!(got[1].cache_write_5m, 7);
        assert!(f.source.poll().unwrap().usage.is_empty());
    }

    #[test]
    fn partial_lines_wait_for_their_newline() {
        let mut f = fx();
        let line = assistant("m1", "claude-opus-5-5", 1, 1, 0, 0, 0, "text");
        let (head, tail) = line.split_at(20);
        append(&main_file(&f), head);
        assert!(f.source.poll().unwrap().usage.is_empty());
        append(&main_file(&f), &format!("{tail}\n"));
        assert_eq!(f.source.poll().unwrap().usage.len(), 1);
    }

    #[test]
    fn reads_subagent_transcripts_as_sidechain() {
        let mut f = fx();
        let sub = f
            .dir
            .join(f.id.to_string())
            .join("subagents")
            .join("agent-a1.jsonl");
        append(
            &sub,
            &format!(
                "{}\n",
                assistant("s1", "claude-haiku-5-5", 4, 4, 0, 0, 0, "text")
            ),
        );
        let got = f.source.poll().unwrap().usage;
        assert_eq!(got.len(), 1);
        assert!(got[0].sidechain);
        assert_eq!(got[0].model, "claude-haiku-5-5");
    }

    #[test]
    fn invalid_lines_are_skipped() {
        let mut f = fx();
        let text = format!(
            "esto no es json\n{}\n",
            assistant("m1", "claude-opus-5-5", 1, 1, 0, 0, 0, "text")
        );
        append(&main_file(&f), &text);
        assert_eq!(f.source.poll().unwrap().usage.len(), 1);
    }

    #[test]
    fn missing_cache_breakdown_counts_as_5m() {
        let line = json!({
            "type": "assistant",
            "timestamp": "2026-11-08T16:12:47Z",
            "message": { "id": "m1", "model": "x", "usage": {
                "input_tokens": 1, "output_tokens": 1,
                "cache_read_input_tokens": 0, "cache_creation_input_tokens": 9
            } }
        })
        .to_string();
        let u = parse_line(&line, SessionId::new(), false).unwrap().unwrap();
        assert_eq!((u.cache_write_5m, u.cache_write_1h), (9, 0));
    }
}
