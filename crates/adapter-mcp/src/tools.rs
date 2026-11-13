//! Catálogo de herramientas MCP y su despacho a `TrackerService`.
use orchestator_core::CoreResult;
use orchestator_core::domain::{DocId, TaskId, TaskStatus};
use orchestator_core::ports::AgentCaller;
use orchestator_core::services::TrackerService;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    UnknownTool(String),
    InvalidArgs(String),
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
    })
}

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn nullable(description: &str) -> Value {
    json!({ "type": ["string", "null"], "description": description })
}

fn statuses(include_done: bool) -> Vec<&'static str> {
    TaskStatus::ALL
        .iter()
        .filter(|s| include_done || **s != TaskStatus::Done)
        .map(|s| s.as_str())
        .collect()
}

pub fn catalog() -> Vec<Value> {
    let repo = "id o nombre de un repo activo del proyecto";
    vec![
        tool(
            "get_context",
            "Proyecto, repo y paso de esta sesión, repos del proyecto e hitos. Llámala primero.",
            json!({}),
            &[],
        ),
        tool(
            "list_tasks",
            "Lista las tareas del proyecto (sin el cuerpo), con filtros opcionales.",
            json!({
                "status": { "type": "array", "items": { "type": "string", "enum": statuses(true) } },
                "repo": string("id o nombre del repo; \"none\" = tareas sin repo"),
                "milestone_id": string("id del hito; \"none\" = tareas sin hito"),
            }),
            &[],
        ),
        tool(
            "get_task",
            "Tarea completa: cuerpo, dependencias y comentarios.",
            json!({ "id": string("id de la tarea") }),
            &["id"],
        ),
        tool(
            "create_task",
            "Crea una tarea. Estado inicial: backlog (por defecto), needs_info o ready. \
             Todo se valida antes de crear: si algo falla, no se crea nada.",
            json!({
                "title": string("título"),
                "body": string("descripción y criterios de aceptación (Markdown)"),
                "milestone_id": string("id del hito"),
                "repo": string(repo),
                "status": { "type": "string", "enum": ["backlog", "needs_info", "ready"] },
                "assignee": { "type": "string", "enum": ["agent", "human"] },
                "depends_on": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "ids de las tareas que deben terminarse antes",
                },
            }),
            &["title"],
        ),
        tool(
            "update_task",
            "Cambia título, cuerpo, hito, repo o asignado. Un campo ausente no cambia; null lo quita.",
            json!({
                "id": string("id de la tarea"),
                "title": string("título nuevo"),
                "body": string("cuerpo nuevo"),
                "milestone_id": nullable("id del hito o null para dejarla sin hito"),
                "repo": nullable("id o nombre del repo, o null para todo el proyecto"),
                "assignee": { "type": ["string", "null"], "enum": ["agent", "human", null] },
            }),
            &["id"],
        ),
        tool(
            "set_task_status",
            "Cambia el estado. No puede ser done: una persona marca las tareas como hechas; \
             cuando termines, déjala en review.",
            json!({
                "id": string("id de la tarea"),
                "status": { "type": "string", "enum": statuses(false) },
            }),
            &["id", "status"],
        ),
        tool(
            "add_dependency",
            "task_id queda bloqueada hasta que blocked_by termine.",
            json!({ "task_id": string("tarea que queda bloqueada"), "blocked_by": string("tarea que tiene que terminarse antes") }),
            &["task_id", "blocked_by"],
        ),
        tool(
            "remove_dependency",
            "Quita la dependencia de task_id respecto a blocked_by.",
            json!({ "task_id": string("tarea bloqueada"), "blocked_by": string("tarea de la que dependía") }),
            &["task_id", "blocked_by"],
        ),
        tool(
            "comment_task",
            "Añade un comentario a la tarea (queda en su historial).",
            json!({ "task_id": string("id de la tarea"), "body": string("texto del comentario") }),
            &["task_id", "body"],
        ),
        tool(
            "list_docs",
            "Lista los documentos del proyecto, el más reciente primero.",
            json!({}),
            &[],
        ),
        tool(
            "get_doc",
            "Documento completo (Markdown).",
            json!({ "id": string("id del documento") }),
            &["id"],
        ),
        tool(
            "create_doc",
            "Crea un documento del proyecto en Markdown, p. ej. una spec.",
            json!({ "title": string("título"), "body": string("texto en Markdown"), "repo": string(repo) }),
            &["title", "body"],
        ),
        tool(
            "update_doc",
            "Cambia el título o el texto de un documento; lo que no se pasa no cambia.",
            json!({ "id": string("id del documento"), "title": string("título nuevo"), "body": string("texto nuevo") }),
            &["id"],
        ),
    ]
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct IdArg<T> {
    id: T,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusArg {
    id: TaskId,
    status: TaskStatus,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DepArg {
    task_id: TaskId,
    blocked_by: TaskId,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CommentArg {
    task_id: TaskId,
    body: String,
}

fn parse<T: DeserializeOwned>(args: Value) -> Result<T, CallError> {
    serde_json::from_value(args).map_err(|e| CallError::InvalidArgs(e.to_string()))
}

fn out<T: Serialize>(r: CoreResult<T>) -> CoreResult<Value> {
    r.map(|v| serde_json::to_value(v).expect("las salidas del tracker se serializan"))
}

/// Ejecuta una herramienta. Un error de dominio es un resultado con `isError: true`;
/// una herramienta desconocida o unos argumentos inválidos son `CallError`.
pub fn call(
    tracker: &TrackerService,
    caller: &AgentCaller,
    name: &str,
    args: Value,
) -> Result<Value, CallError> {
    let result: CoreResult<Value> = match name {
        "get_context" => {
            parse::<NoArgs>(args)?;
            out(tracker.context(caller))
        }
        "list_tasks" => out(tracker.list_tasks(caller, parse(args)?)),
        "get_task" => {
            let a: IdArg<TaskId> = parse(args)?;
            out(tracker.get_task(caller, &a.id))
        }
        "create_task" => out(tracker.create_task(caller, parse(args)?)),
        "update_task" => out(tracker.update_task(caller, parse(args)?)),
        "set_task_status" => {
            let a: StatusArg = parse(args)?;
            out(tracker.set_task_status(caller, &a.id, a.status))
        }
        "add_dependency" => {
            let a: DepArg = parse(args)?;
            out(tracker.add_dependency(caller, &a.task_id, &a.blocked_by))
        }
        "remove_dependency" => {
            let a: DepArg = parse(args)?;
            out(tracker.remove_dependency(caller, &a.task_id, &a.blocked_by))
        }
        "comment_task" => {
            let a: CommentArg = parse(args)?;
            out(tracker.comment_task(caller, &a.task_id, &a.body))
        }
        "list_docs" => {
            parse::<NoArgs>(args)?;
            out(tracker.list_docs(caller))
        }
        "get_doc" => {
            let a: IdArg<DocId> = parse(args)?;
            out(tracker.get_doc(caller, &a.id))
        }
        "create_doc" => out(tracker.create_doc(caller, parse(args)?)),
        "update_doc" => out(tracker.update_doc(caller, parse(args)?)),
        other => return Err(CallError::UnknownTool(other.to_string())),
    };
    Ok(match result {
        Ok(v) => json!({ "content": [{ "type": "text", "text": v.to_string() }] }),
        Err(e) => {
            json!({ "content": [{ "type": "text", "text": e.to_string() }], "isError": true })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchestator_core::testing::tracker_fx;
    use std::collections::HashSet;

    fn text(result: &Value) -> &str {
        result["content"][0]["text"].as_str().unwrap()
    }

    #[test]
    fn the_catalog_has_the_13_tools_with_closed_schemas() {
        let tools = catalog();
        let names: HashSet<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        let want: HashSet<&str> = [
            "get_context",
            "list_tasks",
            "get_task",
            "create_task",
            "update_task",
            "set_task_status",
            "add_dependency",
            "remove_dependency",
            "comment_task",
            "list_docs",
            "get_doc",
            "create_doc",
            "update_doc",
        ]
        .into_iter()
        .collect();
        assert_eq!(names, want);
        for t in &tools {
            let schema = &t["inputSchema"];
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
            assert!(!t["description"].as_str().unwrap().is_empty());
            for r in schema["required"].as_array().unwrap() {
                assert!(
                    schema["properties"].get(r.as_str().unwrap()).is_some(),
                    "{r}"
                );
            }
        }
    }

    #[test]
    fn calls_return_json_text_or_domain_errors() {
        let f = tracker_fx();
        let ctx = call(&f.tracker, &f.caller, "get_context", json!({})).unwrap();
        let v: Value = serde_json::from_str(text(&ctx)).unwrap();
        assert_eq!(v["project"]["name"], "Demo");
        assert!(ctx.get("isError").is_none());

        let created = call(
            &f.tracker,
            &f.caller,
            "create_task",
            json!({ "title": "T", "repo": "front" }),
        )
        .unwrap();
        let t: Value = serde_json::from_str(text(&created)).unwrap();
        assert_eq!(
            (t["origin"].as_str(), t["repo"]["name"].as_str()),
            (Some("agent"), Some("front"))
        );

        let done = call(
            &f.tracker,
            &f.caller,
            "set_task_status",
            json!({ "id": t["id"], "status": "done" }),
        )
        .unwrap();
        assert_eq!(done["isError"], true);
        assert!(text(&done).contains("Solo una persona"));
    }

    #[test]
    fn bad_arguments_and_unknown_tools_are_call_errors() {
        let f = tracker_fx();
        assert!(matches!(
            call(
                &f.tracker,
                &f.caller,
                "create_task",
                json!({ "title": "x", "prio": 1 })
            ),
            Err(CallError::InvalidArgs(_))
        ));
        assert!(matches!(
            call(&f.tracker, &f.caller, "get_context", json!({ "x": 1 })),
            Err(CallError::InvalidArgs(_))
        ));
        assert_eq!(
            call(&f.tracker, &f.caller, "delete_task", json!({})),
            Err(CallError::UnknownTool("delete_task".into()))
        );
    }
}
