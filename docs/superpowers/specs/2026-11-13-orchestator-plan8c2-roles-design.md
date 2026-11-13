# Orchestator — Plan 8c-2: roles propios

Fecha: 2026-11-13

## Contexto

El plan 8c se partió en dos (2026-11-12). El 8c-1 dejó a Orchestator como tracker MCP de los
agentes: cada sesión de Claude Code recibe un servidor MCP local con 13 herramientas sobre tareas,
dependencias, comentarios y documentos. Este plan, el 8c-2, da a cada paso del pipeline un **rol**
propio y retira la dependencia del plugin `mattpocock-skills`.

Hoy cada paso del pipeline (8a) lanza Claude Code con un `/comando` del plugin
(`/grill-with-docs`, `/to-spec`…). Eso obliga a instalar el plugin y a pasar por
`/setup-matt-pocock-skills`, que deja `docs/agents/issue-tracker.md` en el repo. Las skills
suponen además un issue tracker (GitHub, GitLab o archivos) y se llaman entre sí con la
herramienta Skill: `grill-with-docs` solo dice "llama a `grilling` y `domain-modeling`" e
`implement` llama a `tdd` y `code-review`.

Ahora el tracker es Orchestator. Cada rol es un texto propio, en español, adaptado de
[mattpocock/skills](https://github.com/mattpocock/skills) (MIT, adaptado desde el commit
`5863806dd4e15c63174bee4e7515a4256792ecfa`), que usa las herramientas del 8c-1 en lugar de
archivos o del tracker del repo.

Piezas existentes que se reutilizan:
- `DEFAULT_PIPELINE` e `instantiate_pipeline` (`crates/core/src/domain/steps.rs`).
- `StepService::prepare_launch` (`step_service.rs`), que devuelve el `LaunchPlan` que la UI pasa a `session_start`.
- `SessionService::start_with` (`session_service.rs`): resuelve repo, continúa conversaciones (`saved_conversation`) y pide el token del MCP.
- `ClaudeCodeAgent` (`crates/agent-claude-code/src/agent.rs`): `runtime_dir`, `cleanup` y `sweep_runtime_dir` del 8c-1.
- `Migration::Rust` (`crates/adapter-sqlite/src/db.rs`), como en la migración 009.

## Decisiones

1. **Alcance: los 8 roles que usa el pipeline.** Entrevista, Investigación, Spec, Tickets,
   Implementar, Revisión, PR y Triage. Retro y Reunión → issues se añadirán cuando algo los lance
   (Reunión, en el plan 10).
2. **Solo se lanzan desde el pipeline.** "Nueva terminal" sigue abriendo Claude Code sin rol, con
   el MCP del 8c-1. El plan 9 añadirá lanzar roles desde las tarjetas del kanban.
3. **Las instrucciones del rol se editan por proyecto**, con "Restaurar original", y valen para
   cualquier lanzamiento del rol en ese proyecto. El prompt inicial sigue siendo editable por paso.
4. **Textos en español.** El agente responde en español.
5. **Todas las herramientas MCP para todos los roles.** Las instrucciones dicen qué usar; las
   reglas del 8c-1 (solo su proyecto, nunca `done`, nunca borrar) siguen valiendo.
6. **Implementar y Revisión trabajan una tarea por sesión**, con el contexto limpio en cada una
   (como `implementer-fresh-per-ticket` de mattpocock/skills). Para la siguiente, "Relanzar".
7. **Glosario y ADRs se quedan en el repo** (versionados, los leen los agentes de código). Las
   notas de investigación, el resumen de la entrevista y la spec van a Documentos de Orchestator.
8. **Inyección: prompt de sistema por archivo.** `ClaudeCodeAgent` escribe el texto en
   `<datos>/runtime/<sesión>.md` y lanza con `--append-system-prompt-file`. Se descartaron:
   - Un plugin propio cargado con `--plugin-dir`: solo vale para Claude Code, la edición por
     proyecto obligaría a generar un plugin por proyecto y las descripciones de todas las skills
     ocuparían contexto en cada sesión.
   - Agentes propios con `--agents` + `--agent`: en modo interactivo `--agents` solo acepta JSON
     en la línea de comandos, con el mismo problema de comillas en Windows que llevó al 8c-1 a
     usar un archivo para el MCP.
9. **Las sub-skills se integran en cada rol.** Sin la herramienta Skill de por medio, cada texto
   es autocontenido (p. ej., Entrevista integra `grilling` y `domain-modeling`).
10. **Cada paso es una sesión nueva, sin la conversación anterior.** Por eso la Entrevista
    termina guardando un "Resumen de la entrevista" como documento, que es lo que leen Spec y
    Tickets; y por eso Implementar pone el id de la tarea en el mensaje de commit, que es como
    Revisión encuentra sus cambios.

## Catálogo de roles

### `crates/core/src/domain/roles.rs` (nuevo)

```rust
#[serde(rename_all = "snake_case")]
pub enum RoleKey { Interview, Research, Spec, Tickets, Implement, Review, Pr, Triage }
// as_str() y FromStr como TaskStatus; error: "rol desconocido: <s>"

pub struct RoleDef {
    pub key: RoleKey,
    pub title: &'static str,           // "Entrevista"
    pub source: &'static str,          // "skills/productivity/grilling + skills/engineering/domain-modeling"
    pub initial_prompt: &'static str,  // primer mensaje por defecto del paso
    pub body: &'static str,            // include_str!("../../roles/interview.md")
}

pub static ROLES: [RoleDef; 8];
pub const COMMON_RULES: &str = include_str!("../../roles/common.md");
pub fn role_def(key: RoleKey) -> &'static RoleDef;
```

### Textos (`crates/core/roles/`)

- `common.md`: reglas de todos los roles, fijas (no se editan por proyecto):
  - Trabajas dentro de Orchestator; responde en español.
  - Llama primero a `get_context`.
  - Las tareas, comentarios y documentos del proyecto se leen y escriben con las herramientas de
    Orchestator, no con archivos de tickets o specs en el repo.
  - Si la sesión ve todos los repos (`all_repos`), los cambios, los commits y las consultas de
    git van en la carpeta del repo que toque (`repos[].path` de `get_context`).
  - Cuando hagas un commit por una tarea, añade al mensaje la línea `Tarea: <id>`.
- `<key>.md` (8 archivos): las instrucciones de cada rol. Cada uno empieza con la línea
  `Adaptado de mattpocock/skills (MIT): <rutas de origen>`.
- `LICENSE-mattpocock-skills.md`: el aviso MIT original ("Copyright (c) 2026 Matt Pocock" y la
  licencia completa), que la licencia exige conservar.

El prompt de sistema de una sesión es `COMMON_RULES` + una línea en blanco + las instrucciones del
rol (las del proyecto si las editó; si no, las del catálogo).

| Rol (`key`) | Paso | Origen | Qué hace | Prompt inicial |
|---|---|---|---|---|
| Entrevista (`interview`) | Inicio | `productivity/grilling` + `engineering/domain-modeling` (con `GLOSSARY-FORMAT.md` y `ADR-FORMAT.md`) | Pregunta de una en una, cada pregunta con su respuesta recomendada, hasta entender el objetivo. Actualiza el glosario (`GLOSSARY.md`, el nombre actual en mattpocock/skills; si el repo ya usa `CONTEXT.md`, sigue con él) y los ADRs en el repo. Al terminar guarda "Resumen de la entrevista" con `create_doc` (objetivo, decisiones, preguntas abiertas) | "Entrevístame sobre lo que quiero construir en este proyecto." |
| Investigación (`research`) | Elegir herramientas | `engineering/research` | Investiga contra fuentes primarias en un agente en segundo plano y guarda las notas, con la fuente de cada afirmación, con `create_doc` | "Investiga lo que haga falta para elegir las herramientas del proyecto. Si no está claro qué investigar, pregúntamelo." |
| Spec (`spec`) | Spec | `engineering/to-spec` | No entrevista: sintetiza los documentos del proyecto (resumen de la entrevista, notas), el glosario, los ADRs y el repo. Propone los seams de test y los confirma con el usuario. Escribe la spec con la plantilla del original y la guarda con `create_doc` | "Escribe la spec del proyecto a partir de sus documentos y guárdala como documento." |
| Tickets (`tickets`) | Tickets | `engineering/to-tickets` | Lee la spec, la parte en tareas verticales y las crea con `create_task` (`ready` + `agent`, con `depends_on`), sin duplicar las que ya existen | "Divide la spec del proyecto en tareas." |
| Implementar (`implement`) | Implementación | `engineering/implement` + `engineering/tdd` (con `tests.md` y `mocking.md`) | Una tarea por sesión: toma la primera de la frontera (`ready` + `agent`, sin bloqueos) en el orden que devuelve `list_tasks`, dice cuál es, la pasa a `in_progress`, trabaja con TDD, pasa typecheck y tests, hace commit con el id de la tarea, comenta un resumen y la deja en `review`. Si no hay frontera, lo dice y termina | "Implementa la siguiente tarea lista." |
| Revisión (`review`) | Test y revisión | `engineering/code-review` | Una tarea por sesión: la primera en `review` que aún no tenga un comentario "Revisión OK", en el orden que devuelve `list_tasks`. Busca sus commits por el id, revisa el diff contra la tarea y comenta los hallazgos. Si hay que cambiar algo, la devuelve a `ready`; si está bien, comenta "Revisión OK" y la deja en `review` para que una persona la marque Hecha. Si no hay ninguna, lo dice y termina | "Revisa la siguiente tarea pendiente de revisión." |
| PR (`pr`) | Despliegue | `engineering/pr` | Abre el PR de la rama actual con `gh`, con el resumen de las tareas que incluye, y avisa de los pasos que tenga que hacer una persona | "Abre el PR con el trabajo hecho." |
| Triage (`triage`) | Verificación | `engineering/triage` (con `AGENT-BRIEF.md` y `OUT-OF-SCOPE.md`) | Repasa todas las tareas en `backlog` y mueve cada una a `needs_info` (comentando las preguntas), `ready` (con un brief en el cuerpo y asignada) o `wontfix` (comentando por qué) | "Haz el triage de las tareas en backlog." |

Implementar y Revisión solo toman tareas de un repo al que llegan: si la sesión ve todos los
repos, cualquiera; si no, las del repo de la sesión o sin repo. El commit (Implementar) y el
`git log --grep "Tarea: <id>"` (Revisión) se hacen en la carpeta del repo de la tarea.

## Datos (`crates/adapter-sqlite/migrations/012_roles.sql` + relleno en Rust)

```sql
ALTER TABLE steps    ADD COLUMN role TEXT;   -- NULL = paso sin rol (se lanza como hoy)
ALTER TABLE sessions ADD COLUMN role TEXT;   -- rol con el que se lanzó la sesión
CREATE TABLE role_prompts (                   -- instrucciones editadas por proyecto
    project_id TEXT NOT NULL REFERENCES projects(id),
    role       TEXT NOT NULL,
    body       TEXT NOT NULL,
    updated_at INTEGER NOT NULL,               -- epoch ms
    PRIMARY KEY (project_id, role)
);
```

Sin fila en `role_prompts`, el rol usa el texto del catálogo; "Restaurar original" borra la fila.

El relleno (`Migration::Rust`, en la misma transacción) migra los pipelines del 8a:

1. Rol según la `key` del paso: `grill`→`interview`, `research`→`research`, `spec`→`spec`,
   `tickets`→`tickets`, `implement`→`implement`, `code_review`→`review`, `pr`→`pr`,
   `verify`→`triage`. Otra `key` → `NULL`.
2. Prompt inicial: si el paso conserva el `/comando` del 8a (`/grill-with-docs`, `/research`,
   `/to-spec`, `/to-tickets`, `/implement`, `/code-review`, `/pr`, `/triage`), pasa al
   `initial_prompt` del rol. Si se editó, se conserva el texto.
3. Paso `setup` de cada proyecto:
   - `UPDATE sessions SET step_id = NULL` en las sesiones que lo apuntan (siguen en el historial).
   - Se borra el paso; sus filas de `step_deps` se van en cascada, así que `grill` queda sin bloqueo.
   - Los pasos del proyecto con posición mayor bajan una.
4. Las sesiones existentes quedan con `role = NULL`.

La migración no tiene vuelta atrás (como la 011). El test `migration_012_is_the_latest`
sustituye a `migration_011_is_the_latest` en `tests/repos.rs`.

## Dominio y servicios (`crates/core`)

### Pasos y sesiones

- `Step.role: Option<RoleKey>` y `Session.role: Option<RoleKey>`, los dos con `#[serde(default)]`.
- `StepTemplate` gana `role: RoleKey`; su `prompt` es el `initial_prompt` del rol.
- `DEFAULT_PIPELINE` pasa a 8 pasos, sin `setup`: `grill` (Inicio) → `research` (Elegir
  herramientas) → `spec` → `tickets` → `implement` (Implementación) → `code_review` (Test y
  revisión) → `pr` (Despliegue) → `verify` (Verificación), en cadena y con los títulos de hoy.
- `instantiate_pipeline(project_id, now)` y `StepService::create_default(project_id)` pierden `setup_done`.
- `StepService::role_of(step_id) -> CoreResult<Option<RoleKey>>`. El rol no viaja por la UI: el
  comando `session_start` lo saca del paso, así una "Nueva conversación" desde la pestaña de un
  paso conserva su rol sin que `TerminalTab` lo guarde.
- `domain/roles.rs` también define `RolePrompt { project_id, role, body, updated_at }` y `RoleView`.

### Puertos

- `ports/roles.rs`:
  - `trait RolePromptRepo { get(project_id, role) -> Option<RolePrompt>, set(&RolePrompt), delete(project_id, role) }`; `delete` no falla si no existe.
  - `trait RoleSource: Send + Sync { fn system_prompt(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<String>; }`.
- `ports/agent.rs`:
  - `LaunchCtx` gana `system_prompt: Option<String>`.
  - `AgentAdapter` gana `fn supports_roles(&self) -> bool { false }`.

### `RoleService` (nuevo, `services/role_service.rs`)

- `RoleDeps { projects, prompts: Arc<dyn RolePromptRepo>, clock }`.
- `list(project_id) -> Vec<RoleView>`, en el orden de `ROLES`, con
  `RoleView { key, title, source, initial_prompt, body, customized }` (camelCase).
- `get(project_id, role) -> RoleView`.
- `set_body(project_id, role, body) -> RoleView`: texto recortado, no vacío y de 100 000
  caracteres como mucho. Mensajes: `"las instrucciones del rol no pueden estar vacías"`,
  `"las instrucciones del rol son demasiado largas (máx. 100000 caracteres)"`.
- `reset(project_id, role) -> RoleView`.
- Proyecto inexistente → `NotFound("proyecto <id>")`.
- Implementa `RoleSource`: `COMMON_RULES` + `"\n\n"` + `body` del proyecto o del catálogo.
- No publica eventos: solo lo edita la UI, que invalida su consulta.

### `SessionService`

- `SessionDeps` gana `roles: Arc<dyn RoleSource>`.
- `LaunchOptions` gana `role: Option<RoleKey>`.
- En `start_with`, tras resolver agente y repo:
  1. Rol: si se continúa una conversación, el `role` de la sesión de `resume_from` (se ignora
     `opts.role`); si no, `opts.role`.
  2. Si hay rol y `!agent.supports_roles()`: `Validation("el agente '<id>' no admite roles")`.
  3. `session.role = role` y `LaunchCtx.system_prompt = roles.system_prompt(project, role)`.
     También al continuar, porque Claude Code vuelve a generar el prompt de sistema cuando la
     conversación se compacta; con la snapshot activa (por defecto) el texto repetido no cambia nada.
  4. Si `command` falla (p. ej., no puede escribir el archivo del rol), el token del MCP se
     revoca y se limpia como en el 8c-1.

## Claude Code (`crates/agent-claude-code`)

- `supports_roles()` es `true` solo con `runtime_dir` (como `supports_tools()`).
- `command` con `ctx.system_prompt`: escribe `<dir>/<session_id>.md` (UTF-8) y añade
  `--append-system-prompt-file <archivo>`. Si no puede escribirlo:
  `CoreError::Agent("no se pudo preparar el rol: <error>")`.
- Orden de argumentos:

```
claude [--resume <prev> --fork-session]
       [--add-dir <d>]…
       [--mcp-config <archivo> --allowedTools mcp__orchestator__*]
       [--append-system-prompt-file <archivo>]
       --session-id <id>
       [<prompt inicial>]
```

- `cleanup(session_id)` borra `<id>.json` y `<id>.md`; `sweep_runtime_dir()` borra los `*.json` y
  `*.md` de la carpeta.
- Se retira `skills.rs` (detección del plugin y de `docs/agents/issue-tracker.md`) y su export
  (`SkillsStatus`, `skills_status`, `default_claude_home`).
- `CommandAgent` (Shell): sin cambios (`supports_roles() == false`).

`--append-system-prompt-file` solo aparece en `claude --help` (2.1.323) dentro del párrafo de
`--bare` ("Explicitly provide context via: --system-prompt[-file], --append-system-prompt[-file]…").
La prueba manual 57 confirma que funciona en modo interactivo. Si no funcionara, la alternativa es
`--append-system-prompt "<texto>"`, que pasa bien con el ejecutable nativo de `claude`.

## App (`app/src-tauri`)

- `state.rs`:
  - `MCP_DIR = "mcp"` pasa a `RUNTIME_DIR = "runtime"`. Al arrancar, borra la carpeta antigua
    `<datos>/mcp/` si existe.
  - Crea `RoleService` (`SqliteRolePromptRepo`) y lo pasa a `SessionDeps.roles`.
  - `AppState` gana `roles: Arc<RoleService>`.
- Comandos nuevos: `project_roles(project_id) -> Vec<RoleView>`,
  `role_set(project_id, role, body) -> RoleView` y `role_reset(project_id, role) -> RoleView`.
- `session_start` (sin argumentos nuevos) lanza con `role = StepService::role_of(step_id)` cuando
  no continúa una conversación; al continuar, `SessionService` usa el rol de la sesión original.
- `steps_create_default` ya no mira el setup. Se retiran `skills_status` y `project_skills`.

## UI (`app/src`)

- `types.ts`: `RoleKey`, `RoleView`, `Step.role`, `Session.role` y `LaunchPlan.role`; se retira
  `SkillsStatus`. `api.ts`: `projectRoles`, `setRole` y `resetRole`; se retira `skillsStatus`.
  `startSession`, `OpenExtra` y `TerminalTab` no cambian.
- Se retiran `SkillsBanner.tsx` e `INSTALL_COMMAND`.
- `StepRow`:
  - El `<code>` con el `/comando` pasa a un chip con el título del rol ("· editado" si el proyecto
    cambió sus instrucciones) y, al lado, el prompt inicial en gris, recortado.
  - "Editar prompt" sigue editando el prompt inicial del paso.
  - "Editar rol" (nuevo) despliega `RoleEditor` bajo la fila: `textarea` grande y monoespaciada
    con las instrucciones; el aviso "Se aplica a todos los pasos con el rol «<título>» de este
    proyecto."; la línea "Adaptado de mattpocock/skills (MIT) · <source>"; y los botones
    **Guardar**, **Restaurar original** (solo si está editado, con la confirmación
    "¿Restaurar las instrucciones originales del rol «<título>»?") y **Cancelar**.
  - Consulta `["roles", projectId]`, invalidada al guardar o restaurar.
  - Un paso con `role = null` se ve y se lanza como hoy, sin chip ni "Editar rol".
- Lógica pura con tests (vitest) en `pipeline.ts`: `roleChip(step, roles) -> { title, customized } | null`.

## Errores

| Situación | Comportamiento |
|---|---|
| No se puede escribir `<sesión>.md` | La sesión no arranca: `"no se pudo preparar el rol: …"`; el token del MCP se revoca y se limpia |
| El paso tiene rol y el agente no admite roles | `Validation("el agente '<id>' no admite roles")` |
| `role_set` con texto vacío o de más de 100 000 caracteres | Los mensajes de `RoleService` |
| Clave de rol desconocida (UI o BD) | `"rol desconocido: <s>"` |
| Se continúa una sesión cuyo rol se editó o restauró después | Se usa el texto actual del proyecto |
| `claude` no acepta `--append-system-prompt-file` | `claude` sale con error en la terminal; lo detecta la prueba 57 y se cambia a `--append-system-prompt` |

## Pruebas

Automáticas:
- **`core`:**
  - Catálogo: 8 roles con claves únicas, en el orden del pipeline; cada `body` empieza con la
    atribución; `COMMON_RULES` menciona `get_context`; `RoleKey` ida y vuelta con serde y `FromStr`.
  - `DEFAULT_PIPELINE`: 8 pasos en cadena, sin `setup`, cada uno con su rol y el `initial_prompt` de ese rol.
  - `RoleService`: lista con los textos del catálogo, `set_body` (recorte, validaciones,
    `customized`), `reset` y `system_prompt` (común + texto del proyecto o del catálogo).
  - `StepService`: `role_of` devuelve el rol del paso; `create_default` crea 8 pasos.
  - `SessionService` (con `StaticAgent::with_roles`, que añade `--role <texto>`, y
    `FakeRoleSource`): el rol llega a `LaunchCtx` y a `session.role`; al continuar se usa el rol
    de la sesión original y no hay prompt inicial; un agente sin roles da el error; rol y
    herramientas a la vez, con limpieza al cerrar.
- **`adapter-sqlite`:** la migración 012 sobre una base con un pipeline del 8a (sin `setup`,
  sesión desenlazada, posiciones corridas, roles asignados, `/to-spec` sustituido y un prompt
  editado conservado), el repo de `role_prompts`, el rol en pasos y sesiones, y
  `migration_012_is_the_latest`.
- **`agent-claude-code`:** orden de los argumentos con rol, con rol y MCP, y sin nada (el prompt
  sigue al final); contenido del `.md`; `cleanup` y `sweep_runtime_dir` borran `.md` y `.json`;
  sin `runtime_dir` no admite roles.
- **App:** Claude Code admite roles; al arrancar se borra `<datos>/mcp/`.
- **Frontend (vitest):** `roleChip`.

Manuales (con Claude Code de verdad; antes, copia `orchestator.db`):
57. Lanzar "Inicio": `claude` arranca con el rol (confirma `--append-system-prompt-file` en
    modo interactivo), entrevista de pregunta en pregunta y al terminar crea "Resumen de la entrevista".
58. "Crear pipeline" crea 8 pasos sin "Configurar repo" y no aparece el aviso del plugin.
59. Un proyecto con pipeline del 8a pierde el paso `setup`, "Inicio" queda desbloqueado y todos
    los pasos muestran su chip de rol.
60. Spec lee los documentos del proyecto y guarda la spec en Documentos.
61. Tickets crea tareas `ready` + agente con dependencias.
62. Implementar toma una tarea, hace commit con su id y la deja en `review` con un comentario.
63. Revisión comenta la tarea (y al relanzarla pasa a la siguiente sin "Revisión OK"); Triage
    mueve las tareas de `backlog`.
64. "Editar rol": guardar pone "· editado" en el chip y el siguiente lanzamiento usa el texto
    nuevo; "Restaurar original" lo devuelve.
65. "Continuar conversación" de una sesión con rol sigue con el rol (se le puede preguntar).
66. `<datos>/runtime/` se vacía al cerrar las sesiones, `<datos>/mcp/` desaparece y la consola no
    muestra errores ni violaciones de CSP.

## Fuera de alcance

- Los roles Retro y Reunión → issues (este, en el plan 10).
- Lanzar roles desde "Nueva terminal" o desde el kanban (plan 9).
- Filtrar las herramientas MCP por rol.
- Mostrar el rol en el historial de sesiones (queda guardado en `sessions.role`).
- Variables o plantillas dentro de los textos de los roles.
- Seguir los cambios futuros de mattpocock/skills.
- Roles en otros agentes (Codex, Gemini): cada adaptador activará `supports_roles` a su manera.
