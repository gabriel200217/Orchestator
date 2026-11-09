use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::domain::SessionId;

/// Longitud máxima del detalle guardado (en caracteres).
pub const DETAIL_MAX: usize = 80;

/// Evento de herramienta extraído de un transcript. Nunca lleva el `input`.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolEvent {
    Started {
        tool_use_id: String,
        session_id: SessionId,
        name: String,
        server: Option<String>,
        detail: Option<String>,
        sidechain: bool,
        ts: DateTime<Utc>,
    },
    Finished {
        tool_use_id: String,
        ts: DateTime<Utc>,
        is_error: bool,
    },
}

/// Llamada guardada. `ended_at = None` = sin resultado.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub tool_use_id: String,
    pub session_id: SessionId,
    pub name: String,
    pub server: Option<String>,
    pub detail: Option<String>,
    pub sidechain: bool,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub is_error: Option<bool>,
}

/// Agregado por (servidor, nombre, detalle). Duraciones solo de llamadas con resultado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStats {
    pub name: String,
    pub server: Option<String>,
    pub detail: Option<String>,
    pub calls: i64,
    pub errors: i64,
    pub unfinished: i64,
    pub total_ms: i64,
    pub avg_ms: i64,
}

/// `(name, server, detail)` a partir del nombre crudo y el `input` del `tool_use`.
pub fn classify_tool(raw_name: &str, input: &Value) -> (String, Option<String>, Option<String>) {
    if let Some(rest) = raw_name.strip_prefix("mcp__")
        && let Some((server, tool)) = rest.split_once("__")
        && !server.is_empty()
        && !tool.is_empty()
    {
        return (tool.to_owned(), Some(server.to_owned()), None);
    }
    let key = match raw_name {
        "Skill" => Some("skill"),
        "Agent" | "Task" => Some("subagent_type"),
        _ => None,
    };
    let detail = key
        .and_then(|k| input.get(k))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(DETAIL_MAX).collect());
    (raw_name.to_owned(), None, detail)
}

/// Agrupa por (servidor, nombre, detalle); orden: más llamadas primero, luego nombre.
pub fn aggregate_tools(calls: &[ToolCall]) -> Vec<ToolStats> {
    type Key = (Option<String>, String, Option<String>);
    let mut groups: HashMap<Key, ToolStats> = HashMap::new();
    for c in calls {
        let key = (c.server.clone(), c.name.clone(), c.detail.clone());
        let s = groups.entry(key).or_insert_with(|| ToolStats {
            name: c.name.clone(),
            server: c.server.clone(),
            detail: c.detail.clone(),
            calls: 0,
            errors: 0,
            unfinished: 0,
            total_ms: 0,
            avg_ms: 0,
        });
        s.calls += 1;
        match c.ended_at {
            None => s.unfinished += 1,
            Some(end) => {
                s.total_ms += (end - c.started_at).num_milliseconds().max(0);
                if c.is_error == Some(true) {
                    s.errors += 1;
                }
            }
        }
    }
    let mut out: Vec<ToolStats> = groups
        .into_values()
        .map(|mut s| {
            let finished = s.calls - s.unfinished;
            s.avg_ms = if finished > 0 {
                s.total_ms / finished
            } else {
                0
            };
            s
        })
        .collect();
    out.sort_by(|a, b| {
        b.calls
            .cmp(&a.calls)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.server.cmp(&b.server))
            .then_with(|| a.detail.cmp(&b.detail))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};
    use serde_json::json;

    #[test]
    fn plain_tools_have_no_detail() {
        assert_eq!(
            classify_tool("Bash", &json!({ "command": "rm -rf secreto" })),
            ("Bash".into(), None, None)
        );
    }

    #[test]
    fn skill_and_subagents_keep_a_short_detail() {
        assert_eq!(
            classify_tool("Skill", &json!({ "skill": "superpowers:brainstorming" })),
            (
                "Skill".into(),
                None,
                Some("superpowers:brainstorming".into())
            )
        );
        assert_eq!(
            classify_tool(
                "Agent",
                &json!({ "subagent_type": "Explore", "prompt": "x" })
            )
            .2,
            Some("Explore".into())
        );
        assert_eq!(
            classify_tool("Task", &json!({ "subagent_type": "Plan" })).2,
            Some("Plan".into())
        );
    }

    #[test]
    fn mcp_tools_split_server_and_tool() {
        assert_eq!(
            classify_tool("mcp__claude_ai_Canva__authenticate", &json!({})),
            ("authenticate".into(), Some("claude_ai_Canva".into()), None)
        );
        // Sin segundo `__` no es un nombre MCP válido: se deja entero.
        assert_eq!(
            classify_tool("mcp__raro", &json!({})),
            ("mcp__raro".into(), None, None)
        );
    }

    #[test]
    fn odd_inputs_give_no_detail() {
        assert_eq!(classify_tool("Skill", &json!("texto")).2, None);
        assert_eq!(classify_tool("Skill", &Value::Null).2, None);
        assert_eq!(classify_tool("Skill", &json!({ "skill": 3 })).2, None);
        assert_eq!(classify_tool("Skill", &json!({ "skill": "  " })).2, None);
    }

    #[test]
    fn detail_is_cut_by_characters() {
        let long = "ñ".repeat(100);
        let detail = classify_tool("Skill", &json!({ "skill": long })).2.unwrap();
        assert_eq!(detail.chars().count(), DETAIL_MAX);
    }

    fn call(id: &str, name: &str, start: i64, end: Option<i64>, error: Option<bool>) -> ToolCall {
        let t0 = Utc.with_ymd_and_hms(2026, 11, 9, 10, 0, 0).unwrap();
        ToolCall {
            tool_use_id: id.into(),
            session_id: SessionId::new(),
            name: name.into(),
            server: None,
            detail: None,
            sidechain: false,
            started_at: t0 + Duration::milliseconds(start),
            ended_at: end.map(|e| t0 + Duration::milliseconds(e)),
            is_error: error,
        }
    }

    #[test]
    fn aggregates_counts_errors_and_durations() {
        let stats = aggregate_tools(&[
            call("a", "Bash", 0, Some(100), Some(false)),
            call("b", "Bash", 0, Some(300), Some(true)),
            call("c", "Bash", 0, None, None),
            call("d", "Read", 0, Some(50), Some(false)),
        ]);
        assert_eq!(
            stats,
            vec![
                ToolStats {
                    name: "Bash".into(),
                    server: None,
                    detail: None,
                    calls: 3,
                    errors: 1,
                    unfinished: 1,
                    total_ms: 400,
                    avg_ms: 200
                },
                ToolStats {
                    name: "Read".into(),
                    server: None,
                    detail: None,
                    calls: 1,
                    errors: 0,
                    unfinished: 0,
                    total_ms: 50,
                    avg_ms: 50
                },
            ]
        );
    }

    #[test]
    fn groups_by_detail_and_handles_all_unfinished() {
        let mut a = call("a", "Skill", 0, None, None);
        a.detail = Some("x".into());
        let mut b = call("b", "Skill", 0, None, None);
        b.detail = Some("y".into());
        let stats = aggregate_tools(&[a, b]);
        assert_eq!(stats.len(), 2);
        assert!(stats.iter().all(|s| s.avg_ms == 0 && s.unfinished == 1));
        assert_eq!(stats[0].detail.as_deref(), Some("x"));
    }

    #[test]
    fn serializes_camel_case() {
        let s = &aggregate_tools(&[call("a", "Bash", 0, Some(1), Some(false))])[0];
        let v = serde_json::to_value(s).unwrap();
        assert!(v.get("totalMs").is_some() && v.get("avgMs").is_some());
    }
}
