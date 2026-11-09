# Orchestator — Plan 2: Telemetría de agentes, bus de eventos y robustez

Spec base: `docs/superpowers/specs/2026-11-08-orchestator-mvp-design.md` (fase 5 de ese spec + pendientes de robustez del plan 1).

## Contexto
El plan 1 dejó la app funcionando: proyectos, terminales en pestañas y tiempo total/activo por sesión. El plan 2 añade **tokens y costo de Claude Code por sesión y proyecto**, en vivo. También añade el **bus de eventos** que el spec base define como punto de extensión, y cierra cuatro pendientes de robustez que afectan a las sesiones que vamos a medir.

### Decisiones del usuario
- **Alcance:** telemetría + eventos + robustez (árbol de procesos, una instancia, versión de BD, rutas). Los totales por día partidos y la CSP se dejan para el plan del dashboard.
- **Costo:** es el equivalente estimado a precio de API, desde un `pricing.toml` editable. El dato principal son los tokens.
- **Origen:** solo cuentan las sesiones lanzadas desde Orchestator.
- **Reabrir:** se ofrecen "Nueva conversación" y "Continuar conversación".
- **Enfoque:** A. Cada sesión trae su propia fuente de telemetría, aportada por el adaptador del agente.

### Hechos verificados en la máquina del usuario (Claude Code 2.1.319)
- **Rutas:** el transcript está en `~/.claude/projects/<ruta codificada>/<sessionId>.jsonl`. La ruta se codifica cambiando **todo carácter no alfanumérico ASCII** por `-` (`E:\Orchestator` → `E--Orchestator`; `C:\Users\gabi_\Temp\tmp.x` → `C--Users-gabi--Temp-tmp-x`). Verificado con una prueba el 2026-11-08.
- **Subagentes:** sus transcripts están en `<sessionId>/subagents/agent-*.jsonl` y pueden usar otros modelos.
- **Líneas de uso:** las relevantes son `type: "assistant"` con `message.id`, `message.model` y `message.usage`. `usage` trae:
  - `input_tokens` y `output_tokens`;
  - `cache_read_input_tokens` y `cache_creation_input_tokens`;
  - `cache_creation.{ephemeral_1h_input_tokens, ephemeral_5m_input_tokens}`.
  Cada línea lleva un solo bloque de `content`, y las líneas de un mismo mensaje aparecen intercaladas con líneas `user` (resultados de herramientas); su `usage` es idéntico en todas. Por eso los tokens se toman de la primera línea de cada mensaje, y el conteo de `tool_use` queda fuera de este plan (necesita su propia tabla por `tool_use` id).
- **Duplicados:** un mismo `message.id` aparece en varias líneas (hasta 7 observadas), así que la deduplicación por `message.id` es obligatoria.
- **Flags del CLI:**
  - `--session-id <uuid>`: id de sesión explícito.
  - `--resume <id>`: reanuda una sesión.
  - `--fork-session`: con `--resume`, crea un id nuevo en lugar de reutilizar el original.
- **Verificado (prueba 2026-11-08):** `claude --resume <A> --fork-session --session-id <B>` crea `<B>.jsonl` con el historial de A **copiado** (mismos `message.id`) más las respuestas nuevas. La deduplicación debe ser global en la BD, y lo publicado debe contar solo lo insertado de verdad.

## Arquitectura

### Núcleo (`orchestator-core`)
**Dominio**
- `AgentUsage { session_id, message_id: String, model: String, input: i64, output: i64, cache_read: i64, cache_write_5m: i64, cache_write_1h: i64, sidechain: bool, cost_usd: f64, priced: bool, ts: DateTime<Utc> }`.
- `UsageTotals { input, output, cache_read, cache_write_5m, cache_write_1h, cost_usd: f64, unpriced_messages: i64, messages: i64 }`.
- `Session` gana `resumed_from: Option<SessionId>`.

**Puertos**
- `LaunchCtx { session_id: SessionId, resume_from: Option<SessionId> }`.
- `AgentAdapter::command(&self, project: &Project, ctx: &LaunchCtx) -> CoreResult<CommandSpec>`. Es un cambio de firma que se actualiza en los adaptadores del repositorio.
- `AgentAdapter::supports_resume(&self) -> bool`, con `false` por defecto.
- `AgentAdapter::telemetry(&self, ctx: &TelemetryCtx) -> Option<Box<dyn TelemetrySource>>`, con `None` por defecto.
  - `TelemetryCtx { session_id, project_path: PathBuf, started_at }`.
- `TelemetrySource: Send { fn poll(&mut self) -> CoreResult<Vec<AgentUsage>>; }`.
  - Devuelve solo lo nuevo desde la llamada anterior, sin precio (`cost_usd = 0`, `priced = false`). No crea hilos.
- `PricingTable: Send + Sync { fn price(&self, u: &AgentUsage) -> Option<f64>; }`. Devuelve `None` si el modelo no tiene precio.
- `UsageRepo: Send + Sync`:
  - `record(&[AgentUsage]) -> CoreResult<Vec<AgentUsage>>`: inserta e ignora los `message_id` existentes. Devuelve los que insertó de verdad.
  - `session_totals(&SessionId) -> CoreResult<UsageTotals>`.
  - `project_totals(&ProjectId, since) -> CoreResult<UsageTotals>`.
- `AgentInfo` gana `supports_resume: bool`.

**Eventos**
- `enum DomainEvent { SessionStarted(Session), SessionEnded(Session), UsageRecorded { session_id, project_id, added: UsageTotals } }`.
- `EventBus`: `subscribe(Box<dyn Fn(&DomainEvent) + Send + Sync>)` y `publish(&DomainEvent)`.
  - Es síncrono y en el mismo proceso. Los suscriptores no deben bloquear.
  - `publish` nunca se llama teniendo un bloqueo de `SessionService`.

**Servicios**
- **`TelemetryService`**
  - Tiene un mapa `SessionId → (ProjectId, Box<dyn TelemetrySource>)` protegido por su propio mutex.
  - `register(session, source)`, `finish(session_id)` (una última lectura y después la quita) y `poll_all()`.
  - Cada lectura pasa por el mismo camino: `poll()` → precio con `PricingTable` → `UsageRepo::record` → `publish(UsageRecorded)` si hubo inserciones.
  - El hilo de sondeo vive en la app (cada 3 s) y llama a `poll_all()`.
  - Nunca se toma este mutex teniendo `live`, `persist` o `tracker` de `SessionService`.
  - Los errores de lectura o de guardado se registran y no detienen el resto.
- **`SessionService`**
  - `start(..., resume_from: Option<SessionId>)` construye un `LaunchCtx` con el id de la sesión nueva.
  - Tras un arranque correcto, ya sin bloqueos, registra la telemetría del adaptador si la hay y publica `SessionStarted`.
  - Al terminar (`finish`, `close`, `close_all`), después de `finalize` y fuera de los bloqueos, llama a `TelemetryService::finish` y publica `SessionEnded`.
  - Para eso `SessionDeps` gana `telemetry: Arc<TelemetryService>` y `events: Arc<EventBus>`.
  - Orden de bloqueos existente: `persist` → `live` → `tracker`. Telemetría y eventos quedan fuera de ese orden.

### Adaptador `orchestator-agent-claude-code` (crate nuevo)
**`ClaudeCodeAgent`** (id `claude-code`, nombre "Claude Code", `supports_resume = true`)
- Comando nuevo: `claude --session-id <ctx.session_id>`.
- Comando para continuar: `claude --resume <resume_from> --fork-session --session-id <ctx.session_id>`.
  - Verificado: funciona y escribe en `<ctx.session_id>.jsonl`.
- Comprobaciones antes de lanzar, igual que el agente genérico: la carpeta del proyecto debe existir y el ejecutable `claude` debe resolverse en el PATH.

**`ClaudeTranscriptSource`**
- `encode_project_dir(path)` cambia todo carácter que no sea `[A-Za-z0-9]` por `-`.
- La raíz es `~/.claude/projects`, configurable por constructor para los tests.
- Lee `<root>/<enc>/<id>.jsonl` más `<root>/<enc>/<id>/subagents/*.jsonl`. Los subagentes se marcan `sidechain = true`.
- Guarda un desplazamiento por archivo y solo procesa líneas completas, es decir, terminadas en `\n`.
- Mantiene en memoria un conjunto de `message_id` ya vistos y emite cada uno una sola vez.
- Si el archivo no existe, devuelve un vector vacío sin error. Las líneas inválidas se registran como aviso y se omiten.
- Campos: `message.usage.input_tokens` → `input`, etc. `cache_write_1h` y `cache_write_5m` salen de `usage.cache_creation`. Si ese desglose no viene, todo `cache_creation_input_tokens` cuenta como 5 min.
- `ts` sale del `timestamp` de la línea.

**`TomlPricing`**
- Lee `pricing.toml` de la carpeta de datos de la app y lo crea con los valores por defecto si no existe.
- Formato: `[models."<id o prefijo*>"] input, output, cache_write_5m, cache_write_1h, cache_read`, en USD por MTok.
- Primero busca el id exacto y después el prefijo más largo que termine en `*`.
- Valores por defecto, de la caché de precios del 2026-10-06:

| modelo | input | output | cache_write_5m | cache_write_1h | cache_read |
|---|---|---|---|---|---|
| `claude-fable-5-1` | 10 | 50 | 12.5 | 20 | 0.25 |
| `claude-opus-5-5` | 4 | 20 | 5 | 8 | 0.20 |
| `claude-opus-*` | 5 | 25 | 6.25 | 10 | 0.50 |
| `claude-sonnet-5-5` | 2 | 10 | 2.5 | 4 | 0.20 |
| `claude-sonnet-*` | 3 | 15 | 3.75 | 6 | 0.30 |
| `claude-haiku-5-5` | 0.10 | 0.50 | 0.125 | 0.20 | 0.01 |
| `claude-haiku-*` | 1 | 5 | 1.25 | 2 | 0.10 |

### Persistencia (`orchestator-sqlite`)
**Migración `003_usage.sql`**
- Añade `ALTER TABLE sessions ADD COLUMN resumed_from TEXT`.
- Crea `agent_usage(message_id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id), model, input, output, cache_read, cache_write_5m, cache_write_1h, sidechain, cost_usd REAL, priced INTEGER, ts INTEGER)`.
- Crea el índice `(session_id)`.

**`SqliteUsageRepo`**
- `record` usa `INSERT OR IGNORE` en una transacción.
- Los totales de proyecto hacen JOIN con `sessions` y filtran por `started_at >= since`, con el mismo criterio que `time_totals`.

**Protección de versión:** `migrate()` devuelve `CoreError::Storage("la base de datos fue creada por una versión más nueva de Orchestator (vN > vM)")` si `user_version > MIGRATIONS.len()`. Un valor negativo también es error.

### App (`orchestator-app`)
**`state.rs`**
- Registra `ClaudeCodeAgent` en lugar del `CommandAgent` de `claude`.
- Crea `EventBus`, `TomlPricing` (en `app_data_dir/pricing.toml`), `SqliteUsageRepo` y `TelemetryService`, y los pasa en `SessionDeps`.

**`lib.rs`**
- Arranca el hilo `telemetry-poll` (cada 3 s → `poll_all()`).
- Suscribe un reenviador que emite `usage://recorded` con `{ sessionId, projectId }` mediante `AppHandle::emit`.
- Registra `tauri-plugin-single-instance`: al relanzar la app, enfoca y restaura la ventana `main`.

**Comandos**
- `session_start(project_id, agent_id, cols, rows, resume_from: Option<SessionId>, on_event)`.
- `session_usage(id) -> UsageTotals`.
- `project_usage(project_id) -> { today: UsageTotals, week: UsageTotals }`.

**UI**
- `types.ts` y `api.ts` incorporan `UsageTotals`, `supportsResume`, `resumeFrom` y los dos comandos nuevos.
- **`TerminalPane`:** en agentes con telemetría muestra una línea compacta con tokens de entrada, de salida y de caché, más el costo en $. Escucha `usage://recorded` filtrando por su sesión y recarga `session_usage`.
- **Sesión terminada:** "Nueva conversación" y, si `supportsResume`, "Continuar conversación". La segunda reabre con `resume_from` igual al id de la sesión terminada.
- **`MetricsPanel`:** tokens y costo de hoy y de la semana, con las columnas "Tokens" y "Costo" en la tabla de sesiones. "Precio desconocido" aparece cuando `unpriced_messages > 0`.

### Robustez
- **Job Object (Windows, `orchestator-pty`):**
  - Al lanzar, se crea un Job con `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` y se asigna el proceso hijo. El handle del Job vive en `PortablePtyHandle`.
  - `kill()` llama a `TerminateJobObject` y cerrar el handle mata todo el árbol.
  - Usa el crate `windows-sys`, solo en Windows.
- **Rutas:** `ProjectService::ensure_path_free` compara con `same_path(a, b)`, que en Windows ignora mayúsculas y la barra final. Es una función pura en el núcleo.

## Errores
- **Transcript ausente o tardío:** no es error, la fuente devuelve vacío.
- **Línea inválida o formato cambiado:** aviso y se omite.
- **Modelo sin precio:** `priced = false` y costo 0. La interfaz lo marca.
- **`pricing.toml` corrupto:** se registra el error y se usan los valores por defecto en memoria. El archivo no se sobrescribe.
- **`claude` no está en el PATH:** `CoreError::Agent` claro, igual que hoy.
- **BD más nueva que la app:** error al arrancar con un mensaje claro, sin tocar la base de datos.

## Pruebas
- **Núcleo:**
  - `TelemetryService` con una fuente falsa: precio aplicado, deduplicación, evento publicado y `finish` hace una última lectura.
  - `EventBus`: orden de publicación y varios suscriptores.
  - `SessionService`: registra la fuente y publica `SessionStarted`/`SessionEnded` sin bloqueos tomados.
  - `same_path`.
- **`agent-claude-code`:**
  - `encode_project_dir`.
  - Fixtures JSONL recortados de transcripts reales: duplicados, subagentes, línea a medias que se completa en la siguiente lectura, línea inválida y archivo inexistente.
  - Comandos nuevo y continuar.
  - `TomlPricing`: exacto, prefijo, desconocido y creación del archivo por defecto.
- **SQLite:**
  - `record` ignora duplicados.
  - Totales de sesión y de proyecto con `since`.
  - Migración 003 sobre una BD v2.
  - Protección de versión.
- **PTY (Windows):** Job Object. Se lanza `cmd /C start /B ping -n 30 127.0.0.1` (un nieto), se hace `kill` y se comprueba que no quedan procesos del Job.
- **Manual:**
  - Claude Code en `E:\Orchestator` con la línea de consumo en vivo.
  - Cerrar la pestaña sin que quede `node.exe`.
  - "Continuar conversación" sin duplicar tokens.
  - Relanzar la app enfoca la instancia existente.
  - Los totales coinciden con la suma de `usage` del JSONL.

## Fuera de este plan
Totales por día partiendo sesiones en medianoche, CSP, importar sesiones externas, otros agentes con telemetría (Codex/Gemini), dashboard global, git, tareas e hitos.
