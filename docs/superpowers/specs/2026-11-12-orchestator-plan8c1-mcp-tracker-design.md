# Orchestator — Plan 8c-1: Orchestator como tracker de los agentes (servidor MCP)

Fecha: 2026-11-12

## Contexto

El plan 8c original juntaba dos subsistemas: el tracker MCP y los roles propios. Se partió en dos
(decidido el 2026-11-12):

- **8c-1 (este):** Orchestator sirve un MCP local con el que Claude Code lee y escribe tareas,
  comentarios y documentos del proyecto. Se puede probar solo ("crea una tarea").
- **8c-2:** roles propios (prompts adaptados de mattpocock/skills e inyectados con
  `--append-system-prompt`). Reemplazan el plugin `mattpocock-skills`, el paso `setup` y la detección del plugin.
  Sus prompts se escriben sobre las herramientas que deja este plan.

Hoy los agentes no tienen forma de escribir en Orchestator: los pasos del 8a lanzan
`/to-tickets` o `/to-spec`, que escriben archivos en el repo. Se descartó importar esos archivos
(`.scratch/…`) el 2026-11-10: los agentes escribirán directamente en Orchestator.

Piezas existentes que se reutilizan:
- `TaskService` (`crates/core/src/services/task_service.rs`): CRUD de tareas, dependencias sin
  ciclos, regla de bloqueo y evento `TasksChanged`.
- `RepoService` y `check_assignable_repo` (`repo_service.rs`): repos activos y archivados.
- `SessionService::start_with` (`session_service.rs`): resuelve proyecto, agente y repo
  (`launch_repo` / `resumed_repo`) y construye `LaunchCtx`.
- `ClaudeCodeAgent::command` (`crates/agent-claude-code/src/agent.rs`): monta la línea de
  comandos; ya pone las opciones variádicas (`--add-dir`) antes de `--session-id`.
- `usage_events::forward` (`app/src-tauri/src/usage_events.rs`): reenvía eventos del `EventBus` a
  la UI (`tasks://changed`, `steps://changed`).

## Decisiones

1. **Transporte HTTP local, dentro del proceso de la app.** El servidor escucha en
   `127.0.0.1:<puerto libre>` con el transporte *Streamable HTTP* de MCP (solo respuestas JSON,
   sin SSE). Usa los mismos servicios y el mismo `EventBus`, así que la UI ve los cambios sin
   recargar. Se descartó stdio (`orchestator.exe mcp`): serían dos procesos sobre la misma
   SQLite (hoy sin `busy_timeout`), sus eventos no llegarían a la app y habría que sortear el
   plugin single-instance de Tauri.
2. **Un token por sesión.** UUID v4 aleatorio, solo en memoria, que identifica la sesión
   (proyecto, repo, paso). Se revoca al cerrar la sesión. Nunca se guarda en SQLite.
3. **Implementación: `tiny_http` + JSON-RPC propio** en un crate nuevo `adapter-mcp`. Se
   descartó el SDK `rmcp` (tokio + axum + schemars y código async en un núcleo síncrono) y el
   HTTP escrito a mano sobre `TcpListener` (riesgo de errores de parseo).
4. **Herramientas: tareas, dependencias, repos, comentarios y documentos.** Los comentarios y
   documentos son entidades nuevas; los necesitan los roles Spec, Triage y Revisión del 8c-2.
5. **Límites del agente.** Un agente solo ve el proyecto de su sesión. Puede crear y editar
   tareas, poner cualquier estado **salvo `done`** (sí `wontfix`), gestionar dependencias,
   comentar y crear o actualizar documentos. **No puede borrar** nada. Marcar Hecha queda para
   la persona, igual que en los pasos del 8a.
6. **Herramientas preaprobadas.** Claude Code se lanza con `--allowedTools mcp__orchestator__*`.
   El resto de herramientas (editar archivos, bash) sigue pidiendo permiso como siempre, y los
   `deny` del usuario siguen mandando.
7. **El token va en un archivo de configuración por sesión**, no en la línea de comandos: la
   expansión `${VAR}` no está documentada para `--mcp-config` y pasar JSON con comillas por la
   línea de comandos de Windows (y por el shim `claude.cmd`) es frágil.
8. **Contexto sin roles.** La respuesta a `initialize` lleva `instructions` (Claude Code las añade
   al prompt de sistema). Dicen al agente en qué proyecto y repo está y cuáles son sus límites.

## Datos (`crates/adapter-sqlite/migrations/011_tracker.sql`)

```sql
ALTER TABLE tasks ADD COLUMN origin TEXT NOT NULL DEFAULT 'manual';     -- 'manual' | 'agent'
ALTER TABLE tasks ADD COLUMN created_by_session TEXT REFERENCES sessions(id);

CREATE TABLE task_comments (
    id          TEXT PRIMARY KEY,
    task_id     TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    author      TEXT NOT NULL,                -- 'human' | 'agent'
    session_id  TEXT REFERENCES sessions(id),
    body        TEXT NOT NULL,
    created_at  INTEGER NOT NULL              -- epoch ms
);
CREATE INDEX task_comments_task ON task_comments(task_id, created_at);

CREATE TABLE docs (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES projects(id),
    repo_id     TEXT REFERENCES repos(id),    -- NULL = todo el proyecto
    title       TEXT NOT NULL,
    body        TEXT NOT NULL,                -- Markdown
    session_id  TEXT REFERENCES sessions(id), -- sesión que lo creó; NULL = persona
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
CREATE INDEX docs_project ON docs(project_id, updated_at);
```

- Las tareas existentes quedan con `origin = 'manual'`. El plan 10 añadirá `'meeting'`.
- Los comentarios no se editan ni se borran (son historial). Al borrar una tarea desde la UI se
  borran con ella (`ON DELETE CASCADE`, como `task_deps`).
- Archivar un repo no toca los documentos que apuntan a él: un documento no está "abierto" como
  una tarea o un paso, así que conserva su repo y la UI lo muestra como "(archivado)".
- Test `migration_011_is_the_latest` (sustituye a `migration_010_is_the_latest` en `tests/repos.rs`).

## Dominio (`crates/core`)

### `domain/tasks.rs`

```rust
pub enum TaskOrigin { Manual, Agent }          // serde snake_case, FromStr y as_str como TaskStatus
pub struct Task {
    // … campos actuales …
    #[serde(default)] pub origin: TaskOrigin,               // Default = Manual
    #[serde(default)] pub created_by_session: Option<SessionId>,
}
pub struct TaskView {
    // … campos actuales …
    pub comment_count: usize,
}
```

`NewTask` no cambia: la UI siempre crea `manual`. `TrackerService` fija `origin` y
`created_by_session` antes de insertar (vía `TaskService::create_task_from`, ver más abajo).

### `domain/comments.rs` (nuevo)

```rust
pub enum Author { Human, Agent }                // serde snake_case
pub struct TaskComment {
    pub id: CommentId,                          // en ids.rs
    pub task_id: TaskId,
    pub author: Author,
    pub session_id: Option<SessionId>,
    pub body: String,
    pub created_at: DateTime<Utc>,
}
```

Validación: `body` recortado, no vacío y como mucho 20 000 caracteres.
Mensajes: `"el comentario no puede estar vacío"`, `"el comentario es demasiado largo (máx. 20000 caracteres)"`.

### `domain/docs.rs` (nuevo)

```rust
pub struct Doc {
    pub id: DocId,                              // en ids.rs
    pub project_id: ProjectId,
    pub repo_id: Option<RepoId>,
    pub title: String,
    pub body: String,
    pub session_id: Option<SessionId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
pub struct DocSummary { pub id: DocId, pub repo_id: Option<RepoId>, pub title: String,
                        pub session_id: Option<SessionId>, pub updated_at: DateTime<Utc> }
```

Validación: `title` recortado, no vacío, como mucho 200 caracteres; `body` como mucho 200 000.
Mensajes: `"el título del documento no puede estar vacío"`,
`"el título del documento es demasiado largo (máx. 200 caracteres)"`,
`"el documento es demasiado largo (máx. 200000 caracteres)"`.

### Puertos

- `ports/comments.rs`: `trait CommentRepo { add, list_for_task(task_id), counts_for_project(project_id) -> HashMap<TaskId, usize> }`.
- `ports/docs.rs`: `trait DocRepo { insert, update, get, list_for_project (más reciente primero, sin body), delete }`.
- `TaskRepo` lee y escribe `origin` y `created_by_session`.
- `ports/tool_server.rs`:

```rust
/// Quién llama a las herramientas: la sesión dueña del token.
pub struct AgentCaller {
    pub session_id: SessionId,
    pub project_id: ProjectId,
    pub repo_id: Option<RepoId>,   // repo donde arrancó la sesión
    pub all_repos: bool,
    pub step_id: Option<StepId>,
}
/// Lo que el agente necesita para conectarse.
pub struct ToolGrant { pub name: String, pub url: String, pub token: String }

pub trait ToolServer: Send + Sync {
    fn grant(&self, caller: AgentCaller) -> CoreResult<ToolGrant>;
    fn revoke(&self, session_id: &SessionId);
}
```

- `ports/agent.rs`:
  - `LaunchCtx` gana `tools: Option<ToolGrant>`.
  - `AgentAdapter` gana `fn supports_tools(&self) -> bool { false }` y
    `fn cleanup(&self, _session_id: SessionId) {}`.

### Eventos

`DomainEvent::DocsChanged { project_id }` (nuevo). Los comentarios publican `TasksChanged`.

### Servicios

- **`TaskService`** gana:
  - `add_comment(task_id, author, session_id, body) -> TaskComment` (publica `TasksChanged`).
  - `comments(task_id) -> Vec<TaskComment>`.
  - `create_task_from(input: NewTask, origin, session) -> Task`: la variante que usa el tracker. `create_task` la llama con `Manual, None`.
  - `project_tasks` rellena `comment_count` con `counts_for_project`.
- **`DocService`** (nuevo): `create(project_id, repo_id, title, body, session_id)`,
  `update(id, title?, body?)`, `get`, `list(project_id)`, `delete(id)`. Comprueba el repo con
  `check_assignable_repo` (solo si cambia, como `update_task`) y publica `DocsChanged`.
- **`TrackerService`** (nuevo, `services/tracker_service.rs`): la fachada para agentes. Recibe
  `&AgentCaller` en cada método y depende de `TaskService`, `DocService`, `ProjectRepo` y
  `RepoRepo` (ninguno de MCP ni de HTTP). Reglas:
  - **Ámbito:** toda tarea, hito, documento o repo debe ser del proyecto del caller; si no,
    `NotFound` con el mismo texto que un id inexistente (`"tarea <id>"`, `"documento <id>"`…).
  - **`done` vetado:** `"Solo una persona puede marcar una tarea como hecha: déjala en review."`.
  - **Sin borrar:** no existe ningún método de borrado.
  - **Repo por id o nombre:** `resolve_repo(caller, "front" | "<uuid>")` busca primero por id y
    después por nombre entre los repos **activos** del proyecto sin distinguir mayúsculas;
    si no lo encuentra: `NotFound("repo <texto>")`.
  - **`create_task` atómico:** valida hito, repo, estado inicial (`backlog`, `needs_info` o
    `ready`; otro → `"estado inicial inválido: <s> (usa backlog, needs_info o ready)"`) y que todas
    las `depends_on` existan en el proyecto **antes** de crear. Después: crear (`origin = Agent`,
    `created_by_session`), añadir dependencias, poner asignado y estado.
  - **Parche parcial:** `update_task` y `update_doc` distinguen campo ausente (se conserva) de
    `null` (se quita), con `Option<Option<T>>`.
  - `context(caller) -> TrackerContext { project, session_repo, all_repos, step, repos[current], milestones }`.

### `SessionService`

`SessionDeps` gana `tool_server: Option<Arc<dyn ToolServer>>`. En `start_with`, tras resolver el
repo:

1. Si `agent.supports_tools()` y hay `tool_server`: `grant(AgentCaller { … })`. Si falla, se
   registra con `eprintln!` y se sigue sin herramientas (`tools: None`).
2. `agent.command(&project, &LaunchCtx { …, tools })`.
3. Si `command` o `spawn` fallan: `revoke(session_id)` + `agent.cleanup(session_id)` y se devuelve
   el error.
4. En `finalize` y en `close_all`: `revoke` + `cleanup` antes de publicar `SessionEnded`.

## Servidor MCP (`crates/adapter-mcp`, nuevo)

Dependencias: `orchestator-core`, `serde`, `serde_json`, `uuid` y **`tiny_http`** (nueva, en
`[workspace.dependencies]`).

### `protocol.rs` (puro, sin red)

`handle(body: &[u8], caller: &AgentCaller, tracker: &TrackerService) -> Reply`, donde
`Reply = Json(Value) | Accepted` (202 sin cuerpo).

| Mensaje | Respuesta |
|---|---|
| `initialize` | `protocolVersion`: la del cliente si está en `KNOWN = ["2025-03-26", "2025-06-18", "2025-11-25"]`; si no, la última de `KNOWN`. `capabilities: { tools: {} }`, `serverInfo: { name: "orchestator", version: CARGO_PKG_VERSION }`, `instructions` |
| `notifications/*` (sin `id`) | 202 |
| `ping` | `{}` |
| `tools/list` | `{ tools: [...] }` (sin paginar) |
| `tools/call` | `{ content: [{ type: "text", text: <JSON compacto> }] }`; error de dominio → mismo formato con el mensaje y `isError: true` |
| JSON inválido | error `-32700` |
| array (lote) o sin `jsonrpc: "2.0"`/`method` | error `-32600` |
| método desconocido | error `-32601` |
| herramienta desconocida o argumentos que no encajan | error `-32602` con el detalle |
| pánico dentro de una herramienta | error `-32603` (`catch_unwind` por petición) |

`instructions` (por sesión):

> Orchestator es el tracker del proyecto «{proyecto}». Esta sesión está en el repo «{repo}»
> [o: "ve todos los repos del proyecto"]. Usa estas herramientas para leer y escribir las
> tareas, comentarios y documentos del proyecto, en lugar de crear archivos con tickets o
> specs. No puedes marcar una tarea como hecha: cuando termines, déjala en `review`. No puedes
> borrar tareas ni documentos.

### `tools.rs`: catálogo

Cada herramienta tiene `name`, `description` (en español) e `inputSchema` (JSON Schema con
`additionalProperties: false`). Las fechas salen en RFC 3339 (UTC).

| Herramienta | Entrada | Salida |
|---|---|---|
| `get_context` | — | `TrackerContext` |
| `list_tasks` | `status?: string[]`, `repo?: string \| "none"`, `milestone_id?: string \| "none"` | `[{ id, title, status, assignee, repo, milestone_id, blocked_by[], origin }]` (sin `body`) |
| `get_task` | `id` | tarea completa + `depends_on[]`, `blocked_by[]`, `comments[]` |
| `create_task` | `title`, `body?`, `milestone_id?`, `repo?`, `status?`, `assignee?: "agent" \| "human"`, `depends_on?: string[]` | como `get_task` |
| `update_task` | `id`, `title?`, `body?`, `milestone_id?: string \| null`, `repo?: string \| null`, `assignee?: … \| null` | como `get_task` |
| `set_task_status` | `id`, `status` | como `get_task` |
| `add_dependency` | `task_id`, `blocked_by` | como `get_task` (de `task_id`) |
| `remove_dependency` | `task_id`, `blocked_by` | como `get_task` (de `task_id`) |
| `comment_task` | `task_id`, `body` | el comentario |
| `list_docs` | — | `[DocSummary]` |
| `get_doc` | `id` | `Doc` |
| `create_doc` | `title`, `body`, `repo?` | `Doc` |
| `update_doc` | `id`, `title?`, `body?` | `Doc` |

`repo` se resuelve con `resolve_repo` y `"none"` significa "sin repo" en los filtros.
En `add_dependency`/`remove_dependency`, `task_id` es la tarea que queda bloqueada y `blocked_by`
la que tiene que terminarse antes (como `TaskService::add_dep`). Los textos de cuerpo grandes
caben en el límite de 1 MiB porque un documento tiene como mucho 200 000 caracteres.

### `server.rs`

`McpServer::start(tracker: Arc<TrackerService>) -> io::Result<Arc<McpServer>>` abre
`127.0.0.1:0` y lanza el hilo `mcp-server`. Implementa `ToolServer`:

- `grant` genera el token, guarda `token → AgentCaller` en un `Mutex<HashMap>` y devuelve
  `ToolGrant { name: "orchestator", url: "http://127.0.0.1:<port>/mcp", token }`.
- `revoke` quita los tokens de esa sesión.

Cada petición:

| Caso | Respuesta |
|---|---|
| ruta distinta de `/mcp` | 404 |
| `GET` / `DELETE` / otro método en `/mcp` | 405 |
| `Origin` presente y que no sea `http://127.0.0.1:<port>` ni `http://localhost:<port>` | 403 |
| sin `Authorization: Bearer <token>` válido | 401 `{"error":"token inválido"}` |
| cuerpo de más de 1 MiB | 413 |
| `POST /mcp` correcto | 200 `application/json` o 202 |

No se emite `Mcp-Session-Id`: el token ya identifica la sesión.

## Claude Code (`crates/agent-claude-code`)

- `ClaudeCodeAgent::with_runtime_dir(dir)`: carpeta para los archivos de configuración
  (`<datos de la app>/mcp`). Sin ella, `supports_tools()` devuelve `false`.
- `sweep_runtime_dir()`: borra los `*.json` de la carpeta; se llama al arrancar la app (las
  sesiones no sobreviven a la app, así que todos son huérfanos).
- `command` con `ctx.tools`: escribe `<dir>/<session_id>.json`:

```json
{ "mcpServers": { "orchestator": {
    "type": "http",
    "url": "http://127.0.0.1:<port>/mcp",
    "headers": { "Authorization": "Bearer <token>" } } } }
```

  Si no puede escribirlo: `CoreError::Agent("no se pudo preparar el MCP: <error>")`.
- Orden de argumentos:

```
claude [--resume <prev> --fork-session]
       [--add-dir <d>]…
       [--mcp-config <archivo> --allowedTools mcp__orchestator__*]
       --session-id <id>
       [<prompt inicial>]
```

  `--mcp-config` y `--allowedTools` son variádicos: van antes de `--session-id` para no tragarse
  el prompt. No se pasa `--strict-mcp-config`: los demás MCP del usuario se siguen cargando.
- `cleanup(session_id)` borra `<dir>/<session_id>.json` (sin error si no existe).
- `CommandAgent` (Shell): sin cambios (`supports_tools() == false`).

## App (`app/src-tauri`)

- `state.rs`:
  - Crea `DocService` y `TrackerService` (`TaskService` pasa a `Arc`).
  - Arranca `McpServer::start`. Si falla, `eprintln!` y `tool_server: None`.
  - Registra `ClaudeCodeAgent` con `with_runtime_dir(data_dir.join("mcp"))` y llama a
    `sweep_runtime_dir()`.
- `usage_events.rs`: reenvía `DocsChanged` como `docs://changed` con `{ projectId }`.
- Comandos nuevos: `task_comments(task_id)`, `task_comment_add(task_id, body)` (autor `human`),
  `project_docs(project_id)`, `doc_get(id)` y `doc_delete(id)`.

## UI (`app/src`)

- `types.ts`: `TaskOrigin`, `Task.origin`, `Task.createdBySession`, `TaskView.commentCount`,
  `TaskComment`, `Doc`, `DocSummary`. `api.ts`: las llamadas de los comandos nuevos.
- `App.tsx`: escucha `docs://changed` e invalida `["docs", projectId]` (y `["doc", id]`).
- **`TaskRow`**: `💬 N` junto al título si `commentCount > 0`.
- **`TaskEditor`**:
  - Si `origin === "agent"`, bajo el título: *"Creada por un agente · <fecha>"* (el `title` lleva el id de la sesión).
  - Sección **Comentarios** bajo "Depende de" (consulta `["comments", taskId]`): lista cronológica con 🤖/👤, fecha y texto en `pre-wrap`; "Sin comentarios." si no hay; `textarea` + **Comentar**.
- **Subpestaña Documentos** (`components/docs/DocsPanel.tsx`), entre Pipeline y Métricas, y en
  la preferencia `project.tab`:
  - Lista (más reciente primero): título, repo (solo con varios repos; "(archivado)" si toca), "actualizado hace…" y 🤖 si lo creó un agente.
  - Clic → despliega el texto en un bloque `pre-wrap`, sin renderizar Markdown (sin dependencias npm nuevas).
  - **Borrar**, con la confirmación *"¿Borrar el documento «<título>»?"*.
  - Sin documentos: *"Aún no hay documentos. Los agentes los crean con la herramienta `create_doc`."*
- Lógica pura nueva con tests (vitest) en `app/src/docs.ts`: `relativeTime(iso, now)` y
  `originText(task)`.
- Sin cambios: el banner del plugin y los pasos `/comando` (se retiran en el 8c-2).

## Errores

| Situación | Comportamiento |
|---|---|
| El servidor no puede escuchar al arrancar | log; `tool_server: None`; las sesiones se abren sin herramientas |
| `grant` falla al lanzar | log; la sesión se abre sin herramientas |
| No se puede escribir el archivo de configuración | la sesión no arranca: `CoreError::Agent("no se pudo preparar el MCP: …")` |
| Token ausente, desconocido o revocado | 401 (Claude Code marca el servidor como fallido; no intenta OAuth porque la cabecera `Authorization` es nuestra) |
| Error de dominio en una herramienta | resultado con `isError: true` y el mensaje |
| Proyecto archivado con sesiones vivas | archivar ya cierra sus terminales; al cerrarse, se revocan los tokens |

## Pruebas

Automáticas:
- **`core`:**
  - `TrackerService` (repos en memoria): ámbito (un id de otro proyecto → `NotFound`), `done` vetado, `origin` y `created_by_session`, `create_task` atómico (dependencia inexistente o hito ajeno → no se crea nada), estado inicial inválido, parche parcial (ausente frente a `null`), `repo` por id o nombre, repo archivado rechazado y `context`.
  - `TaskService`: comentarios (validación, orden, `TasksChanged`) y `comment_count`.
  - `DocService`: validaciones, `DocsChanged` y repo.
  - `SessionService` (con un `FakeToolServer` en `testing.rs`): `grant` antes de `command` con el caller correcto, `revoke` + `cleanup` al cerrar, si falla `spawn` y en `close_all`, y que un agente sin `supports_tools` no recibe token.
- **`adapter-sqlite`:** la migración 011 sobre una base con tareas (quedan `manual`), los repos de comentarios y documentos, la cascada al borrar una tarea y `migration_011_is_the_latest`.
- **`adapter-mcp`:**
  - `protocol.rs`: `initialize` con versión conocida y desconocida, `instructions` con un repo y con todos, notificación → 202, `ping`, `tools/list` (13 herramientas, esquemas con `additionalProperties: false`), `tools/call` correcto, con error de dominio y con argumentos inválidos, y los errores `-32600`, `-32601` y `-32700`.
  - `server.rs`, con un `TcpStream` real contra el puerto del servidor: 404, 405, 403, 401, 413, una llamada completa con token válido y la misma tras `revoke` → 401.
- **`agent-claude-code`:** orden de los argumentos con y sin herramientas (el prompt sigue al final), contenido del archivo, `cleanup`, `sweep_runtime_dir` y que sin `with_runtime_dir` no hay herramientas.
- **Frontend (vitest):** `relativeTime` y `originText`.

Manuales (con Claude Code de verdad):
1. Abrir Claude Code en un proyecto: `/mcp` muestra `orchestator` conectado. Anotar si pide aprobación.
2. "Lista mis tareas" devuelve las del proyecto sin pedir permiso por la herramienta.
3. "Crea una tarea X que dependa de Y en el repo front": aparece al momento en Tareas, con 🔒 y "Creada por un agente".
4. "Marca X como hecha" se rechaza con el mensaje; "déjala en review" funciona.
5. Comentar desde el agente y desde la UI: los dos salen en orden con su icono y el contador 💬.
6. "Escribe la spec como documento": aparece en Documentos; "actualízala" cambia el texto; Borrar pide confirmación.
7. Cerrar la sesión: su archivo de `<datos>/mcp/` desaparece. Una sesión de otro proyecto no ve las tareas del primero.
8. Una Shell no tiene archivo ni token; la consola no muestra errores ni violaciones de CSP.

## Fuera de alcance

- Roles, `--append-system-prompt`, retirar el plugin y el paso `setup` (8c-2).
- Enlazar sesión y tarea (`sessions.task_id`) y lanzar roles desde una tarea (plan 9).
- Editar documentos a mano en la UI, historial de versiones de documentos y renderizar Markdown.
- Borrar o editar comentarios.
- MCP para otros agentes (Codex, Gemini): cada adaptador activará `supports_tools` con su formato.
