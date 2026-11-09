# Orchestator — Plan 4: Llamadas a herramientas

Spec base: `docs/superpowers/specs/2026-11-08-orchestator-mvp-design.md`. Siguiente paso recomendado en `docs/next-steps.md` (sección 2). Se apoya en la telemetría del plan 2 y en el dashboard del plan 3.

## Contexto
El plan 2 lee los transcripts de Claude Code para sacar tokens y costo. Esos mismos transcripts contienen cada llamada a herramienta (`tool_use`) y su resultado (`tool_result`). El plan 4 los registra para ver **qué herramientas usa cada agente, cuántas veces, cuánto tardan y cuántas fallan**, por sesión y en el dashboard.

### Decisiones del usuario
- **Dónde:** por sesión (fila desplegable en el historial del proyecto) y en el dashboard (sección "Herramientas" con el top del rango 7/30/90 días y filtro por proyecto).
- **Qué se guarda:** nombre de la herramienta y un detalle corto solo donde cambia el significado: el skill en `Skill`, el tipo de subagente en `Agent`/`Task`, y servidor y herramienta separados en `mcp__servidor__herramienta`. **Nunca** se guarda el `input` ni el resultado (ni comandos ni rutas).
- **Histórico:** se rellena una vez para las sesiones de Claude Code ya cerradas cuyo transcript siga en disco.
- **Enfoque:** A. Una sola lectura del transcript devuelve uso y herramientas (`TelemetryBatch`).

### Hechos verificados en un transcript real (Claude Code, 2026-11-09)
- Los `tool_use` van en `message.content[]` de líneas `type: "assistant"`, con claves `id`, `name`, `input`, `type`, `caller`. **El mismo bloque se repite en varias líneas del mismo mensaje** (117 apariciones de `Bash` para 78 `id` distintos): hay que deduplicar por `id`.
- Los `tool_result` van en `message.content[]` de líneas `type: "user"`, con `tool_use_id`, `content` y, a veces, `is_error: true`. La línea trae `timestamp`.
- En esa sesión 77 de 78 llamadas tenían resultado y 3 eran error. Las herramientas MCP llegan como `mcp__<servidor>__<herramienta>`.

## Alcance
1. Extraer llamadas y resultados del transcript (principal y subagentes) en el adaptador de Claude Code.
2. Tabla `tool_calls`, repo y agregados (`ToolStats`).
3. Guardado en vivo desde `TelemetryService` y evento `ToolsRecorded`.
4. Relleno único del histórico (`ToolBackfillService`).
5. Comandos `session_tools` y `tool_stats`; UI por sesión y en el dashboard.

**Fuera de alcance:** línea de tiempo por llamada, guardar `input` o resultados, telemetría de herramientas de otros agentes (la interfaz queda lista para ellos).

## Backend

### Esquema (`crates/adapter-sqlite/migrations/005_tool_calls.sql`)
```sql
CREATE TABLE tool_calls (
    tool_use_id TEXT PRIMARY KEY,
    session_id  TEXT NOT NULL REFERENCES sessions(id),
    name        TEXT NOT NULL,
    server      TEXT,
    detail      TEXT,
    sidechain   INTEGER NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    is_error    INTEGER
);
CREATE INDEX idx_tool_calls_session ON tool_calls(session_id);
CREATE INDEX idx_tool_calls_started ON tool_calls(started_at);
ALTER TABLE sessions ADD COLUMN tools_scanned INTEGER NOT NULL DEFAULT 0;
```
`ended_at IS NULL` = sin resultado (interrumpida o en curso). `is_error` es `NULL` hasta tener resultado.

### Dominio (`crates/core/src/domain/tools.rs`)
```rust
pub enum ToolEvent {
    Started { tool_use_id: String, session_id: SessionId, name: String,
              server: Option<String>, detail: Option<String>, sidechain: bool, ts: DateTime<Utc> },
    Finished { tool_use_id: String, ts: DateTime<Utc>, is_error: bool },
}

#[serde(rename_all = "camelCase")]
pub struct ToolStats { pub name: String, pub server: Option<String>, pub detail: Option<String>,
                       pub calls: i64, pub errors: i64, pub unfinished: i64,
                       pub total_ms: i64, pub avg_ms: i64 }

/// (name, server, detail) a partir del nombre crudo y el input del tool_use.
pub fn classify_tool(raw_name: &str, input: &serde_json::Value) -> (String, Option<String>, Option<String>);
```
- `mcp__srv__tool` → `("tool", Some("srv"), None)`. Se parte en el primer `__` tras el prefijo; si no hay segundo `__`, el nombre queda entero y sin servidor.
- `Skill` → detalle = `input.skill` (string). `Agent` y `Task` → detalle = `input.subagent_type`.
- Cualquier otro → sin detalle. Input ausente o no objeto → sin detalle.
- El detalle se recorta a 80 caracteres (por `char`, no por byte).
- `core` necesita `serde_json` como dependencia normal (hoy solo es de desarrollo) para `classify_tool`.
- `ToolStats` agrupa por `(server, name, detail)`. `total_ms` y `avg_ms` cuentan solo llamadas con resultado; `avg_ms = total_ms / (calls - unfinished)` o 0.

### Puertos
- `TelemetrySource::poll(&mut self) -> CoreResult<TelemetryBatch>`, con `pub struct TelemetryBatch { pub usage: Vec<AgentUsage>, pub tools: Vec<ToolEvent> }` (`Default`).
- Nuevo `ToolCallRepo: Send + Sync`:
  - `record(&self, events: &[ToolEvent]) -> CoreResult<usize>`: `Started` → `INSERT OR IGNORE`; `Finished` → `UPDATE … SET ended_at, is_error WHERE tool_use_id = ? AND ended_at IS NULL`. Devuelve cuántas filas cambiaron.
  - `session_stats(&self, session_id: &SessionId) -> CoreResult<Vec<ToolStats>>`.
  - `stats(&self, from: DateTime<Utc>, to: DateTime<Utc>, project_id: Option<ProjectId>) -> CoreResult<Vec<ToolStats>>` — llamadas con `started_at` en `[from, to)`.
  - `unscanned_sessions(&self) -> CoreResult<Vec<Session>>` — sesiones cerradas con `tools_scanned = 0`.
  - `mark_scanned(&self, session_id: &SessionId) -> CoreResult<()>`.
- Orden de los agregados: por `calls` descendente, luego por nombre.

### Adaptador de Claude Code (`crates/agent-claude-code/src/transcript.rs`)
- `parse_line` pasa a devolver `ParsedLine { usage: Option<AgentUsage>, tools: Vec<ToolEvent> }`.
  - Línea `assistant`: por cada bloque `tool_use` de `message.content`, un `Started` con `classify_tool(name, input)`, `sidechain` como hoy y `ts` de la línea.
  - Línea `user`: por cada bloque `tool_result`, un `Finished` con `is_error` = `is_error == true`.
- `ClaudeTranscriptSource` deduplica los `Started` por `tool_use_id` (igual que el uso por `message_id`) y emite los `Finished` tal cual (el repo es idempotente).
- El `input` no sale del adaptador.

### Servicios
- `TelemetryService` recibe `tools: Arc<dyn ToolCallRepo>`. `ingest` guarda `batch.usage` como hoy y `batch.tools` con `record`; si `record` devuelve > 0, publica `DomainEvent::ToolsRecorded { session_id, project_id }`. `finish` (última lectura de una sesión viva) llama además a `mark_scanned`.
- `ToolBackfillService::new(projects, tools: Arc<dyn ToolCallRepo>, agents: Arc<AgentRegistry>, events)` con `run(&self) -> CoreResult<usize>` (sesiones rellenadas):
  - Para cada sesión de `unscanned_sessions()`: si su agente no existe o no da telemetría, o su proyecto no existe → `mark_scanned`. Si da fuente: un `poll()`, `record(batch.tools)` (el uso se descarta) y `mark_scanned`. Un error en una sesión se escribe con `eprintln!`, no se marca (se reintenta en el próximo arranque) y se sigue con la siguiente.
  - Al terminar, si alguna sesión añadió llamadas, publica un único `ToolsRecorded` de la última.
- `DomainEvent::ToolsRecorded { session_id: SessionId, project_id: ProjectId }`.

### Información de agentes
- `AgentAdapter` gana `fn has_telemetry(&self) -> bool { false }`; `ClaudeCodeAgent` devuelve `true` y `StaticAgent` (tests) lo deriva de si tiene `FakeTelemetry`.
- `AgentInfo` gana `has_telemetry: bool` (camelCase `hasTelemetry`), rellenado por `AgentRegistry::list`.

### App (`app/src-tauri`)
- `AppState` crea `SqliteToolCallRepo`, se lo pasa a `TelemetryService` y a `ToolBackfillService`; `lib.rs` lanza `backfill.run()` en un hilo `tool-backfill` tras el `setup`.
- `usage_events::forward` reenvía también `ToolsRecorded` por `usage://recorded`, con el mismo payload `{ sessionId, projectId }`.
- Comandos: `session_tools(id: SessionId) -> Vec<ToolStats>` y `tool_stats(days: u32, project_id: Option<ProjectId>) -> Vec<ToolStats>`. `tool_stats` valida `days ∈ {7, 30, 90}` y usa `from = local_midnight(hoy − (days − 1))`, `to = local_midnight(mañana)`.

## Frontend (`app/src`)
- `types.ts`: `ToolStats`. `api.ts`: `sessionTools(id)`, `toolStats(days, projectId | null)`.
- `tools.ts` (puro, con tests): `toolLabel` (`Bash`, `Skill · brainstorming`, `claude_ai_Canva › authenticate`), `errorRate`, `formatMs` (`120 ms`, `3.4 s`, `2m 05s`), `sortStats(list, key)` con `key ∈ calls | errors | totalMs`.
- `components/ToolTable.tsx`: columnas Herramienta | Llamadas | Errores (tooltip con %) | Sin resultado | Duración media | Tiempo total. Cabeceras ordenables (llamadas por defecto). Prop `limit` opcional con botón "Ver todas (N)". Errores > 0 en color de aviso.
- **Por sesión (`MetricsPanel`)**: las filas de sesiones cuyo agente da telemetría (`AgentInfo.hasTelemetry`) llevan un botón ▸ que despliega una fila con `<ToolTable>`; la consulta `["tools", "session", id]` solo se pide al desplegar. Vacío: "Sin llamadas a herramientas".
- **Dashboard**: sección "Herramientas" bajo el gráfico, con el mismo rango; `<select>` "Todos los proyectos" / proyecto; consulta `["tools", "stats", days, projectId]` con `refetchInterval: 60_000`; `<ToolTable limit={15}>`. Vacío: "Aún no hay llamadas a herramientas en este rango".
- Refresco: el listener de `usage://recorded` y `refreshMetrics` invalidan también `["tools"]`.

## Errores y casos raros
- `tool_result` sin `tool_use` registrado (p. ej. inicio en otro transcript): el `UPDATE` no toca filas; no es error.
- Bloques repetidos: una fila por la clave primaria.
- Llamada sin resultado al cerrar: queda "sin resultado" y no cuenta en duraciones.
- Relleno: no bloquea el arranque; fallos por sesión al log y reintento en el siguiente arranque; transcript ausente → lote vacío → se marca.
- Sesiones de Shell: sin telemetría → se marcan sin leer nada.
- Sesión continuada (`--resume`): su transcript es propio; sus llamadas son de esa sesión.

## Pruebas
- **agent-claude-code:** `tool_use` repetido en varias líneas → un `Started`; `tool_result` con y sin `is_error`; bloques en subagentes con `sidechain`; líneas parciales; el `input` no se expone; `poll` devuelve uso y herramientas juntos.
- **core:** `classify_tool` (Skill, Agent, Task, MCP, MCP sin segundo `__`, input no objeto, recorte a 80 caracteres con multibyte); `TelemetryService` guarda herramientas, publica `ToolsRecorded` solo si `record > 0` y marca al finalizar; `ToolBackfillService` rellena, descarta el uso, marca, reintenta fallos, marca agentes sin telemetría y proyectos inexistentes, y publica un solo evento.
- **adapter-sqlite:** `record` (inicio, final, duplicado, final huérfano, final repetido); `session_stats` y `stats` (agrupación, rango, filtro por proyecto, duraciones solo con resultado); `unscanned_sessions`/`mark_scanned`; migración 005.
- **app:** `tools.ts` en vitest. **Manual:** sesión de Claude Code que usa herramientas → tabla por sesión y top del dashboard se actualizan en vivo; tras reiniciar, sesiones antiguas aparecen rellenadas.
