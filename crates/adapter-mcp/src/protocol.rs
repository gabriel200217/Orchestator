//! JSON-RPC de MCP (solo herramientas), como función pura: petición → respuesta.
use std::panic::{AssertUnwindSafe, catch_unwind};

use orchestator_core::domain::TrackerContext;
use orchestator_core::ports::AgentCaller;
use orchestator_core::services::TrackerService;
use serde_json::{Value, json};

use crate::tools::{self, CallError};

/// Versiones del protocolo que se aceptan; si el cliente pide otra, se responde la última.
pub const KNOWN_VERSIONS: [&str; 3] = ["2025-03-26", "2025-06-18", "2025-11-25"];

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// Respuesta JSON-RPC (HTTP 200).
    Json(Value),
    /// Notificación o respuesta del cliente (HTTP 202, sin cuerpo).
    Accepted,
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

pub fn handle(body: &[u8], caller: &AgentCaller, tracker: &TrackerService) -> Reply {
    let msg: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return Reply::Json(error(Value::Null, -32700, &format!("JSON inválido: {e}"))),
    };
    let Some(obj) = msg.as_object() else {
        return Reply::Json(error(
            Value::Null,
            -32600,
            "se esperaba un objeto JSON-RPC (sin lotes)",
        ));
    };
    let id = obj.get("id").cloned();
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Reply::Json(error(
            id.unwrap_or(Value::Null),
            -32600,
            "falta \"jsonrpc\": \"2.0\"",
        ));
    }
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        // Respuesta del cliente a una petición nuestra (nunca hacemos ninguna).
        return if obj.contains_key("result") || obj.contains_key("error") {
            Reply::Accepted
        } else {
            Reply::Json(error(id.unwrap_or(Value::Null), -32600, "falta \"method\""))
        };
    };
    let Some(id) = id else {
        return Reply::Accepted;
    };
    let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => Ok(initialize(&params, caller, tracker)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::catalog() })),
        "tools/call" => call_tool(&params, caller, tracker),
        other => Err((-32601, format!("método desconocido: {other}"))),
    };
    Reply::Json(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => error(id, code, &message),
    })
}

fn initialize(params: &Value, caller: &AgentCaller, tracker: &TrackerService) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|v| KNOWN_VERSIONS.contains(v))
        .unwrap_or(KNOWN_VERSIONS[KNOWN_VERSIONS.len() - 1]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "orchestator", "version": env!("CARGO_PKG_VERSION") },
        "instructions": instructions(tracker.context(caller).ok().as_ref()),
    })
}

fn call_tool(
    params: &Value,
    caller: &AgentCaller,
    tracker: &TrackerService,
) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "falta \"name\"".to_string()))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    guarded(|| tools::call(tracker, caller, name, args))
}

/// Un pánico dentro de una herramienta no tumba el servidor: es un error interno.
pub(crate) fn guarded(
    f: impl FnOnce() -> Result<Value, CallError>,
) -> Result<Value, (i64, String)> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(CallError::UnknownTool(n))) => {
            Err((-32602, format!("herramienta desconocida: {n}")))
        }
        Ok(Err(CallError::InvalidArgs(m))) => Err((-32602, format!("argumentos inválidos: {m}"))),
        Err(_) => Err((-32603, "error interno de Orchestator".to_string())),
    }
}

/// Texto que Claude Code añade a su prompt de sistema al conectarse.
pub fn instructions(ctx: Option<&TrackerContext>) -> String {
    let project = ctx.map_or("(desconocido)", |c| c.project.name.as_str());
    let mut place = match ctx.and_then(|c| c.session_repo.as_ref()) {
        Some(r) => format!("está en el repo «{}»", r.name),
        None => "trabaja en todo el proyecto".to_string(),
    };
    if ctx.is_some_and(|c| c.all_repos) {
        place.push_str(" y ve todos los repos del proyecto");
    }
    format!(
        "Orchestator es el tracker del proyecto «{project}». Esta sesión {place}. \
         Usa estas herramientas para leer y escribir las tareas, comentarios y documentos \
         del proyecto, en lugar de crear archivos con tickets o specs. No puedes marcar una \
         tarea como hecha: cuando termines, déjala en `review`. No puedes borrar tareas ni documentos."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::testing::{TrackerFx, tracker_fx};

    fn rpc(f: &TrackerFx, msg: Value) -> Reply {
        handle(msg.to_string().as_bytes(), &f.caller, &f.tracker)
    }

    fn body(r: Reply) -> Value {
        match r {
            Reply::Json(v) => v,
            Reply::Accepted => panic!("se esperaba JSON"),
        }
    }

    #[test]
    fn initialize_negotiates_the_version_and_explains_the_session() {
        let f = tracker_fx();
        let v = body(rpc(
            &f,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18" } }),
        ));
        assert_eq!(v["id"], 1);
        let r = &v["result"];
        assert_eq!(r["protocolVersion"], "2025-06-18");
        assert_eq!(r["serverInfo"]["name"], "orchestator");
        assert!(r["capabilities"]["tools"].is_object());
        let text = r["instructions"].as_str().unwrap();
        assert!(text.contains("«Demo»") && text.contains("«back»"), "{text}");
        assert!(text.contains("review"));
        let v = body(rpc(
            &f,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": { "protocolVersion": "2099-01-01" } }),
        ));
        assert_eq!(
            v["result"]["protocolVersion"],
            KNOWN_VERSIONS[KNOWN_VERSIONS.len() - 1]
        );
    }

    #[test]
    fn notifications_and_client_responses_are_accepted() {
        let f = tracker_fx();
        assert_eq!(
            rpc(
                &f,
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
            ),
            Reply::Accepted
        );
        assert_eq!(
            rpc(&f, json!({ "jsonrpc": "2.0", "id": 9, "result": {} })),
            Reply::Accepted
        );
    }

    #[test]
    fn ping_list_and_call() {
        let f = tracker_fx();
        assert_eq!(
            body(rpc(
                &f,
                json!({ "jsonrpc": "2.0", "id": "a", "method": "ping" })
            ))["result"],
            json!({})
        );
        let list = body(rpc(
            &f,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        ));
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 13);
        let ok = body(rpc(
            &f,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "list_tasks", "arguments": {} } }),
        ));
        assert_eq!(ok["result"]["content"][0]["text"], "[]");
        let bad = body(rpc(
            &f,
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "create_task", "arguments": { "nope": 1 } } }),
        ));
        assert_eq!(bad["error"]["code"], -32602);
        let unknown = body(rpc(
            &f,
            json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": { "name": "delete_task" } }),
        ));
        assert_eq!(unknown["error"]["code"], -32602);
    }

    #[test]
    fn protocol_errors() {
        let f = tracker_fx();
        let v = body(handle(b"{ no es json", &f.caller, &f.tracker));
        assert_eq!(
            (v["error"]["code"].as_i64(), v["id"].clone()),
            (Some(-32700), Value::Null)
        );
        let v = body(rpc(
            &f,
            json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }]),
        ));
        assert_eq!(v["error"]["code"], -32600);
        let v = body(rpc(&f, json!({ "id": 1, "method": "ping" })));
        assert_eq!(v["error"]["code"], -32600);
        let v = body(rpc(
            &f,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }),
        ));
        assert_eq!(v["error"]["code"], -32601);
    }

    #[test]
    fn a_panic_is_an_internal_error() {
        let r = guarded(|| panic!("boom"));
        assert_eq!(r.unwrap_err().0, -32603);
    }

    #[test]
    fn instructions_for_all_repos_and_unknown_context() {
        let f = tracker_fx();
        let mut ctx = f.tracker.context(&f.caller).unwrap();
        ctx.all_repos = true;
        let text = instructions(Some(&ctx));
        assert!(
            text.contains("«back»") && text.contains("ve todos los repos"),
            "{text}"
        );
        assert!(instructions(None).contains("Orchestator es el tracker"));
    }
}
