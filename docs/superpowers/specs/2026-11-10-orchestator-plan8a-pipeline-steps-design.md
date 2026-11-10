# Orchestator — Plan 8a: Pipeline de pasos con mattpocock/skills

Fecha: 2026-11-10

## Contexto

El roadmap (`docs/next-steps.md`, sección 3) pide un concepto nuevo, **Paso**: un agente que
arranca con una skill de [mattpocock/skills](https://github.com/mattpocock/skills) o un prompt
inicial, y que depende de otros pasos. Es la primera versión del pipeline sobre el que se montarán
el kanban (plan 9) y el software factory.

Lo que hay hoy:
- `LaunchCtx` (`crates/core/src/ports/agent.rs`) solo lleva `session_id` y `resume_from`.
- `ClaudeCodeAgent` arranca `claude [--resume X --fork-session] --session-id Y`.
- El `EventBus` publica `SessionStarted(Session)` y `SessionEnded(Session)`.
- Al abrir la base, las sesiones sin `ended_at` se cierran (sin evento).

Lo que se sabe de mattpocock/skills:
- En Claude Code se instala como plugin de usuario: `claude plugin install mattpocock-skills@claude-plugins-official`.
- Claude Code registra los plugins en `~/.claude/plugins/installed_plugins.json` (`version: 2`), con
  entradas `"<plugin>@<marketplace>": [{ "scope": "user" | "local" | "project", "projectPath"?: … }]`.
- `/setup-matt-pocock-skills` se ejecuta una vez por repo y siempre escribe
  `docs/agents/issue-tracker.md`.

### Decisiones del usuario
- El plan 8 se parte en **8a** (este: lanzar con prompt, detectar/instalar, pasos y pipeline) y
  **8b** (importar los tickets de `to-tickets` como tareas y `task_deps`).
- Un paso **lo marca como hecho el usuario**: al cerrarse su sesión pasa a "Por revisar" y el
  usuario pulsa "Hecho" o lo relanza.
- Cada proyecto recibe una **copia del pipeline por defecto**; se puede editar el prompt de cada
  paso y saltar pasos, pero no añadir pasos ni cambiar dependencias.
- Si falta el plugin, Orchestator ofrece instalarlo en una **pestaña Shell visible** que escribe el
  comando de instalación; el alcance es el de usuario (el del comando por defecto).
- Enfoque: los pasos son un dominio propio en `core` con persistencia SQLite, y cada sesión guarda
  el `step_id` del paso que la lanzó.

## Alcance

Dentro: dominio y persistencia de pasos, `StepService`, prompt inicial en `LaunchCtx`, enlace
sesión → paso, detección del plugin y del setup del repo, pestaña Pipeline, instalación por Shell.

Fuera: importar tickets (8b), editor completo del pipeline (añadir/quitar pasos, dependencias,
agente por paso), lanzar pasos automáticamente, pasos en paralelo, otras skills de mattpocock
fuera de la plantilla (se piden dentro de la sesión).

## Plantilla por defecto

Cadena lineal: cada paso depende del anterior. Agente `claude-code` en todos.

| # | key | Título | Prompt inicial |
|---|---|---|---|
| 1 | `setup` | Configurar repo | `/setup-matt-pocock-skills` |
| 2 | `grill` | Inicio | `/grill-with-docs` |
| 3 | `research` | Elegir herramientas | `/research` |
| 4 | `spec` | Spec | `/to-spec` |
| 5 | `tickets` | Tickets | `/to-tickets` |
| 6 | `implement` | Implementación | `/implement` |
| 7 | `code_review` | Test y revisión | `/code-review` |
| 8 | `pr` | Despliegue | `/pr` |
| 9 | `verify` | Verificación | `/triage` |

`implement` ya usa `tdd` y cierra con `code-review`; `prototype`, `wizard` y `retro` se piden
dentro de la sesión cuando hagan falta.

## Backend

### Dominio (`crates/core/src/domain/steps.rs`)

- `StepId` (en `ids.rs`, como `TaskId`).
- `StepStatus`: `pending` · `in_progress` · `review` · `done` · `skipped` (serde `snake_case`).
  Etiquetas de UI: Pendiente · En curso · Por revisar · Hecho · Saltado.
- `Step { id, project_id, key: String, title, prompt, agent_id, status, position: i64,
  last_session_id: Option<SessionId>, updated_at: DateTime<Utc> }`.
- `StepTemplate { key, title, prompt, depends_on: &[&str] }` y `DEFAULT_PIPELINE: [StepTemplate; 9]`.
- `instantiate_pipeline(project_id, setup_done, now) -> (Vec<Step>, Vec<(StepId, StepId)>)`:
  crea los pasos con `position` 0..8 y las dependencias resueltas por `key`. Con
  `setup_done = true` el paso `setup` nace `done`.
- `blocked_by(step_id, steps, deps) -> Vec<StepId>`: las dependencias que no están `done` ni
  `skipped`.
- Transiciones (`Step::…`, todas validan y devuelven `CoreError::Validation`):
  - lanzar: permitido desde `pending` o `review` y sin bloqueo. Mensajes:
    `"el paso ya está en curso"`, `"el paso ya está hecho"`, `"el paso está saltado"`,
    `"bloqueado por: <títulos separados por \", \">"`.
  - `mark_done`: solo desde `review` (`"solo se puede marcar como hecho un paso por revisar"`).
  - `skip`: solo desde `pending` (`"solo se puede saltar un paso pendiente"`).
  - `unskip`: solo desde `skipped`, vuelve a `pending`.
  - `set_prompt`: cualquier estado salvo `in_progress` (`"el paso está en curso"`); el prompt
    se recorta y no puede quedar vacío (`"el prompt no puede estar vacío"`).
  - `started(session_id)`: pasa a `in_progress` y guarda `last_session_id`.
  - `ended()`: de `in_progress` a `review`; en otro estado no cambia nada.

### Esquema (`crates/adapter-sqlite/migrations/008_steps.sql`)

```sql
CREATE TABLE steps (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id),
  key TEXT NOT NULL,
  title TEXT NOT NULL,
  prompt TEXT NOT NULL,
  agent_id TEXT NOT NULL,
  status TEXT NOT NULL,
  position INTEGER NOT NULL,
  last_session_id TEXT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE (project_id, key)
);
CREATE INDEX steps_project ON steps(project_id, position);
CREATE TABLE step_deps (
  step_id TEXT NOT NULL REFERENCES steps(id) ON DELETE CASCADE,
  depends_on TEXT NOT NULL REFERENCES steps(id) ON DELETE CASCADE,
  PRIMARY KEY (step_id, depends_on)
);
ALTER TABLE sessions ADD COLUMN step_id TEXT NULL REFERENCES steps(id);
```

Fechas en epoch ms, como el resto de tablas.

### Puertos (`crates/core/src/ports/steps.rs`)

```rust
pub trait StepRepo: Send + Sync {
    fn list(&self, project: &ProjectId) -> CoreResult<Vec<Step>>;   // por position
    fn deps(&self, project: &ProjectId) -> CoreResult<Vec<(StepId, StepId)>>;
    fn get(&self, id: &StepId) -> CoreResult<Option<Step>>;
    fn insert_pipeline(&self, steps: &[Step], deps: &[(StepId, StepId)]) -> CoreResult<()>; // una transacción
    fn update(&self, step: &Step) -> CoreResult<()>;
    /// Pasa a `review` los pasos `in_progress`; devuelve los proyectos afectados.
    fn reset_in_progress(&self, now: DateTime<Utc>) -> CoreResult<Vec<ProjectId>>;
}
```

Implementación en `adapter-sqlite/src/steps.rs` y fake en memoria en `core/src/testing.rs`.
`SessionRepo` guarda y lee la columna `step_id`.

### Sesiones y agentes

- `Session` gana `step_id: Option<StepId>` (`#[serde(default)]`).
- `LaunchCtx` gana `initial_prompt: Option<String>` y deja de ser `Copy` (se pasa por referencia,
  como ya hace `command`).
- `SessionService::start(project_id, agent_id, resume_from, prompt: Option<String>,
  step_id: Option<StepId>, size, sink)`:
  - guarda `step_id` en la sesión;
  - pasa `prompt` en `LaunchCtx.initial_prompt` solo si no hay `resume_from` (continuar una
    conversación no repite el prompt).
- `ClaudeCodeAgent::command`: si hay `initial_prompt`, lo añade como **último argumento
  posicional** (`claude --session-id Y "/to-spec"`). `CommandAgent` lo ignora.

### `StepService` (`crates/core/src/services/step_service.rs`)

- `pipeline(project) -> ProjectPipeline { steps: Vec<StepView> }`; `StepView` = `Step` +
  `blocked_by: Vec<StepId>`. Sin pipeline, `steps` vacío.
- `create_default(project, setup_done)`: falla con `"el proyecto ya tiene pipeline"` si ya tiene
  pasos y con `NotFound`/`Validation` si el proyecto no existe o está archivado.
- `prepare_launch(step_id) -> LaunchPlan { project_id, agent_id, prompt, step_id }`: valida que se
  pueda lanzar; no cambia el estado (eso lo hace el evento `SessionStarted`).
- `set_prompt`, `mark_done`, `skip`, `unskip`.
- `subscribe(&EventBus)`:
  - `SessionStarted(s)` con `s.step_id` → `started(s.id)`;
  - `SessionEnded(s)` con `s.step_id` → `ended()`.
  - Si el paso ya no existe o la transición no aplica, se ignora (sin pánico ni error al bus).
- `recover()`: se llama al componer la app; llama a `reset_in_progress` y publica
  `StepsChanged` por cada proyecto afectado.
- Cada cambio publica `DomainEvent::StepsChanged { project_id }` después de guardar.

### Detección (`crates/agent-claude-code/src/skills.rs`)

- `SkillsStatus { plugin: bool, setup: bool }` (serde `camelCase`).
- `skills_status(claude_home: &Path, project_path: &Path) -> SkillsStatus`:
  - `plugin`: en `claude_home/plugins/installed_plugins.json`, alguna clave que empiece por
    `mattpocock-skills@` con una entrada `scope == "user"`, o `scope` `"local"`/`"project"` y
    `projectPath` igual a `project_path` (comparación sin mayúsculas en Windows y sin barra final).
    Archivo ausente o JSON inválido → `false`.
  - `setup`: existe `project_path/docs/agents/issue-tracker.md`.
- `claude_home` es `dirs::home_dir()/.claude`, igual que `agent.rs` localiza `~/.claude/projects`.
  `serde_json` y `dirs` ya son dependencias del crate.

### App (`app/src-tauri`)

- `session_start` gana `prompt: Option<String>` y `step_id: Option<StepId>`.
- Comandos nuevos: `steps_pipeline(project_id)`, `steps_create_default(project_id)` (calcula
  `setup_done` con `skills_status`), `step_prepare_launch(id)`, `step_set_prompt(id, prompt)`,
  `step_mark_done(id)`, `step_skip(id)`, `step_unskip(id)`, `skills_status(project_id)`.
- `StepsChanged` se reenvía como `steps://changed` con `{ projectId }`, igual que `tasks://changed`.
- `state.rs` compone `StepService`, llama a `subscribe` y a `recover()`.

## Frontend (`app/src`)

- Tipos y API de pasos en `types.ts` / `api.ts`; `onStepsChanged` en `api.ts`.
- `TerminalTab` gana `prompt: string | null`, `stepId: string | null` e
  `initialInput: string | null`.
  - `TerminalPane` pasa `prompt` y `stepId` a `startSession`.
  - `initialInput` se escribe en el PTY en cuanto la sesión existe (se añade al búfer `pending`
    que ya hay en `TerminalPane`).
  - Reabrir con "Nueva conversación" conserva `prompt` y `stepId` (relanza el paso); "Continuar
    conversación" también conserva `stepId` pero el backend no reenvía el prompt.
- `ProjectView`: nueva subpestaña **Pipeline** (junto a Tareas y Métricas; se recuerda con
  `project.tab`).
- `components/pipeline/`:
  - `PipelinePanel`: sin pasos, botón **"Crear pipeline por defecto"**; con pasos, la lista.
  - `SkillsBanner`: si `plugin` es `false`, "mattpocock/skills no está instalado" + botón
    **"Instalar"**, que abre una pestaña Shell con
    `initialInput = "claude plugin install mattpocock-skills@claude-plugins-official\r"`. Al salir
    esa pestaña se invalida `["skills", projectId]`.
  - `StepRow`: número, título, estado, 🔒 con `title` "Bloqueado por: …" si `blockedBy` no está
    vacío, y botones según el estado:
    - Pendiente: Lanzar (deshabilitado si está bloqueado) · Saltar · Editar prompt;
    - En curso: ninguno (el prompt se ve en solo lectura);
    - Por revisar: Hecho · Relanzar · Editar prompt;
    - Hecho: Editar prompt;
    - Saltado: Recuperar (`unskip`).
- "Lanzar"/"Relanzar": `step_prepare_launch` → `openAgent(project, plan.agentId, { prompt,
  stepId })`, que abre la pestaña en el proyecto (plan 7).
- `App.tsx` escucha `steps://changed` e invalida `["steps", projectId]`.
- Lógica pura en `pipeline.ts` (etiquetas de estado y qué acciones muestra cada estado) con tests.

## Errores y casos raros

- Lanzar un paso bloqueado, en curso o hecho: el backend responde con el mensaje de validación y la
  fila lo muestra en línea (mismo patrón `useRun` que tareas).
- Dos clics rápidos en "Lanzar": el segundo `prepare_launch` todavía ve `pending` y abre otra
  pestaña; la segunda sesión también marca `in_progress`. Se acepta: cerrar cualquiera de las dos
  lleva el paso a `review`.
- La app se cae con un paso en curso: al arrancar, `recover()` lo pasa a `review`.
- Una pestaña de paso que no llega a arrancar (`startSession` falla): no hay `SessionStarted`, el
  paso sigue como estaba.
- Proyecto archivado: sus pasos quedan como estén; `create_default` falla.
- `installed_plugins.json` cambia de formato: se trata como "no instalado" y el banner ofrece
  instalar (el comando de instalación es idempotente).

## Pruebas

- `domain::steps`: plantilla (9 pasos, cadena lineal, `setup_done`), `blocked_by` (`done` y
  `skipped` desbloquean), cada transición válida e inválida con su mensaje.
- `StepService` con fakes: `create_default` dos veces falla; `prepare_launch` bloqueado;
  `SessionStarted`/`SessionEnded` con y sin `step_id`; `recover`; cada cambio publica
  `StepsChanged`.
- `SessionService`: guarda `step_id`; con `resume_from` no pasa el prompt.
- `ClaudeCodeAgent`: el prompt va como último argumento; sin prompt, los argumentos de siempre.
- `skills.rs` con directorios temporales: scope user, local con ruta igual/distinta, archivo
  ausente, JSON inválido, `setup`.
- SQLite (`tests/steps.rs`): `insert_pipeline` y `list`/`deps`, `update`, `reset_in_progress`,
  `step_id` en `sessions`, `migration_008_is_the_latest`.
- Frontend (`pipeline.test.ts`): etiquetas y acciones por estado.
- Manuales:
  1. En un proyecto sin el plugin, el banner ofrece instalar; "Instalar" abre una Shell que
     ejecuta el comando; al cerrarla el banner desaparece.
  2. "Crear pipeline por defecto" muestra los 9 pasos; en un repo con `docs/agents/issue-tracker.md`
     el paso 1 aparece Hecho.
  3. El paso 3 aparece con 🔒 y "Lanzar" deshabilitado mientras el 2 no esté Hecho/Saltado.
  4. Lanzar el paso 2 abre Claude Code con `/grill-with-docs` ya enviado y el paso pasa a En curso.
  5. Salir con `/exit`: el paso pasa a Por revisar; "Hecho" desbloquea el 3.
  6. Saltar el 3 desbloquea el 4; "Recuperar" lo devuelve a Pendiente.
  7. Editar el prompt del 4 y lanzarlo: Claude Code arranca con el prompt editado.
  8. Cerrar la app con un paso En curso y reabrirla: el paso aparece Por revisar.
  9. La consola no muestra errores ni violaciones de CSP.
