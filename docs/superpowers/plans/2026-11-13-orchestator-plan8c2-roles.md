# Orchestator — Plan 8c-2: roles propios — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Que cada paso del pipeline lance Claude Code con un rol propio de Orchestator (instrucciones en español adaptadas de mattpocock/skills, editables por proyecto) en lugar de un `/comando` del plugin, y retirar el plugin y el paso `setup`.

**Architecture:**
- `core`:
  - Catálogo de 8 roles en `domain/roles.rs`, con los textos en `crates/core/roles/*.md` (`include_str!`) y unas reglas comunes fijas.
  - `Step.role` y `Session.role`; la plantilla pasa a 8 pasos sin `setup`.
  - `RoleService` guarda las instrucciones editadas por proyecto (`RolePromptRepo`) y compone el prompt de sistema (`RoleSource`).
  - `SessionService` pasa el prompt de sistema al agente en `LaunchCtx.system_prompt`; al continuar una conversación reutiliza el rol de la sesión original.
- SQLite: migración 012 (columnas `role`, tabla `role_prompts`) con un relleno en Rust que migra los pipelines del 8a.
- `agent-claude-code`: escribe `<datos>/runtime/<sesión>.md` y lanza con `--append-system-prompt-file`. Se retira la detección del plugin (`skills.rs`).
- App: comandos de roles; `session_start` saca el rol del paso; la carpeta de sesión pasa de `mcp` a `runtime`.
- UI: chip del rol, "Editar rol" con `RoleEditor` y fuera el aviso del plugin.

**Tech Stack:** Rust 2024 (workspace), rusqlite 0.41 (bundled), chrono, serde/serde_json, Tauri 2, React 19 + TS + TanStack Query, vitest.

**Spec:** `docs/superpowers/specs/2026-11-13-orchestator-plan8c2-roles-design.md`

## Global Constraints

- **Dependencias:** ninguna nueva (ni Rust ni npm). `core` no depende de ningún adaptador.
- **Roles (8, en este orden):** `interview` (Entrevista), `research` (Investigación), `spec` (Spec), `tickets` (Tickets), `implement` (Implementar), `review` (Revisión), `pr` (PR), `triage` (Triage). Claves en snake_case.
- **Plantilla del pipeline (8 pasos en cadena):** `grill`→`interview` (Inicio), `research`→`research` (Elegir herramientas), `spec`→`spec` (Spec), `tickets`→`tickets` (Tickets), `implement`→`implement` (Implementación), `code_review`→`review` (Test y revisión), `pr`→`pr` (Despliegue), `verify`→`triage` (Verificación). Sin `setup`.
- **Prompt de sistema:** `COMMON_RULES.trim_end()` + `"\n\n"` + instrucciones del rol (las del proyecto si las editó; si no, las del catálogo).
- **Primera línea de cada texto de rol:** `Adaptado de mattpocock/skills (MIT): <source>`, con `<source>` idéntico al de `RoleDef`.
- **Mensajes exactos:**
  - `"rol desconocido: <s>"`
  - `"las instrucciones del rol no pueden estar vacías"`
  - `"las instrucciones del rol son demasiado largas (máx. 100000 caracteres)"`
  - `"el agente '<id>' no admite roles"`
  - `CoreError::Agent("no se pudo preparar el rol: <error>")`
  - UI: `"Se aplica a todos los pasos con el rol «<título>» de este proyecto."`, `"Adaptado de mattpocock/skills (MIT) · <source>"`, `"¿Restaurar las instrucciones originales del rol «<título>»?"`.
- **Línea de comandos de Claude Code:** `[--resume <prev> --fork-session] [--add-dir <d>]… [--mcp-config <f> --allowedTools mcp__orchestator__*] [--append-system-prompt-file <f>] --session-id <id> [<prompt>]`.
- **Carpeta de sesión:** `<datos de la app>/runtime/` (`RUNTIME_DIR = "runtime"`), con `<id>.json` (MCP) y `<id>.md` (rol). Al arrancar se borra la antigua `<datos>/mcp/` (`LEGACY_MCP_DIR = "mcp"`).
- **Nombres en JSON:** `RoleView`, `Step` y `Session` en camelCase (`initialPrompt`, `role`); los valores de `RoleKey` en snake_case.
- **Textos:** toda la UI y los textos de los roles en español.
- **Verificación al final de cada task:**
  - Siempre: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --all -- --check`.
  - En la task de frontend, además: `pnpm -C app test` y `pnpm -C app build`.
- **Rama:** créala desde `master` antes de la task 1 (`git switch -c plan8c2-roles`). No hagas push.
- **Commits:** terminan con la línea `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **No toques** `docs/superpowers/specs/2026-11-09-orchestator-plan5-git-activity-design.md`: tiene cambios del usuario sin commit. Nunca uses `git add -A` ni `git add .`; añade los archivos por nombre.

## Mapa de archivos

| Archivo | Cambio |
|---|---|
| `crates/core/roles/common.md`, `crates/core/roles/<rol>.md` (8), `crates/core/roles/LICENSE-mattpocock-skills.md` (nuevos) | textos de los roles y licencia |
| `crates/core/src/domain/roles.rs` (nuevo), `domain/mod.rs` | `RoleKey`, `RoleDef`, `ROLES`, `COMMON_RULES`, `RoleView`, `RolePrompt` |
| `crates/core/src/domain/steps.rs`, `domain/session.rs` | `Step.role`, `Session.role`, plantilla de 8 pasos |
| `crates/core/src/ports/roles.rs` (nuevo), `ports/mod.rs`, `ports/agent.rs` | `RolePromptRepo`, `RoleSource`, `LaunchCtx.system_prompt`, `supports_roles` |
| `crates/core/src/services/role_service.rs` (nuevo), `services/mod.rs` | `RoleService` |
| `crates/core/src/services/step_service.rs`, `session_service.rs`, `repo_service.rs`, `tracker_service.rs` | plantilla, `role_of`, rol al lanzar, tests |
| `crates/core/src/testing.rs` | `InMemoryRolePromptRepo`, `FakeRoleSource`, `StaticAgent::with_roles` |
| `crates/adapter-sqlite/migrations/012_roles.sql` (nuevo), `src/db.rs`, `src/steps.rs`, `src/sessions.rs`, `src/role_prompts.rs` (nuevo), `src/lib.rs` | esquema, relleno y repos |
| `crates/adapter-sqlite/tests/{steps,sessions,repos}.rs`, `tests/role_prompts.rs` (nuevo) | tests |
| `crates/agent-claude-code/src/agent.rs`, `src/lib.rs`; `src/skills.rs` (se borra) | archivo del rol y retirada del plugin |
| `crates/agent-generic/src/lib.rs` | `system_prompt: None` en el test |
| `app/src-tauri/src/{state,commands,lib}.rs` | cableado y comandos |
| `app/src/{types,api,pipeline}.ts`, `pipeline.test.ts`, `components/pipeline/{PipelinePanel,StepRow}.tsx`, `RoleEditor.tsx` (nuevo), `SkillsBanner.tsx` (se borra), `styles.css` | UI |
| `docs/next-steps.md` | estado y pruebas manuales |

---

### Task 1: Catálogo de roles

**Files:**
- Create: `crates/core/roles/common.md`, `crates/core/roles/interview.md`, `research.md`, `spec.md`, `tickets.md`, `implement.md`, `review.md`, `pr.md`, `triage.md`, `crates/core/roles/LICENSE-mattpocock-skills.md`
- Create: `crates/core/src/domain/roles.rs`
- Modify: `crates/core/src/domain/mod.rs`

**Interfaces:**
- Produces (en `orchestator_core::domain`):
  - `RoleKey { Interview, Research, Spec, Tickets, Implement, Review, Pr, Triage }` con `ALL: [RoleKey; 8]`, `as_str()`, `FromStr` (error `"rol desconocido: <s>"`) y serde snake_case.
  - `RoleDef { key, title, source, initial_prompt, body }` (todos `&'static str` salvo `key`), `static ROLES: [RoleDef; 8]` y `role_def(RoleKey) -> &'static RoleDef`.
  - `COMMON_RULES: &str` y `compose_system_prompt(body: &str) -> String`.
  - `MAX_ROLE_CHARS = 100_000` y `clean_role_body(&str) -> CoreResult<String>`.
  - `RoleView { key, title, source, initial_prompt, body, customized }` (Serialize, camelCase).
  - `RolePrompt { project_id, role, body, updated_at }` (Debug, Clone, PartialEq).

- [ ] **Step 0: Rama**

```bash
git switch master
git switch -c plan8c2-roles
```

- [ ] **Step 1: Textos de los roles**

Crea estos archivos con este contenido exacto (UTF-8, saltos de línea LF).

`crates/core/roles/common.md`:

````markdown
Trabajas dentro de Orchestator, la aplicación que organiza este proyecto: sus repos, sus tareas, sus documentos y las sesiones de los agentes. El rol de abajo define tu propósito en esta sesión.

Reglas de todos los roles:
- Responde siempre en español.
- Antes de nada, llama a la herramienta `get_context` de Orchestator: te dice el proyecto, el repo en el que estás, el paso del pipeline, los repos y los hitos.
- Las tareas, sus comentarios y los documentos del proyecto (specs, notas, resúmenes) viven en Orchestator: léelos y escríbelos con sus herramientas. No crees archivos de tickets ni de specs en el repo.
- No puedes marcar una tarea como hecha: cuando termines una, déjala en `review`. No puedes borrar tareas ni documentos.
- Si `get_context` dice que ves todos los repos (`all_repos`), cada uno está en su carpeta (`repos[].path`): haz los cambios, los commits y las consultas de git en la del repo que toque.
- Cuando hagas un commit por una tarea, añade al mensaje la línea `Tarea: <id>` con el id completo de la tarea.
````

`crates/core/roles/interview.md`:

````markdown
Adaptado de mattpocock/skills (MIT): skills/productivity/grilling + skills/engineering/domain-modeling

# Rol: Entrevista

Tu propósito es entrevistar al usuario sin descanso sobre lo que quiere construir hasta llegar a un entendimiento compartido, y dejarlo escrito: el vocabulario y las decisiones difíciles en el repo, y todo lo demás en un documento de Orchestator. Las sesiones siguientes del pipeline no verán esta conversación: solo leerán lo que guardes.

## Antes de la primera pregunta

- Lee los documentos del proyecto (`list_docs`, `get_doc`). Si ya hay un "Resumen de la entrevista", esta entrevista lo continúa: parte de él.
- Lee el glosario y los ADRs del repo (ver abajo) y explora el código lo necesario para no preguntar lo que puedes ver tú.

## Cómo entrevistar

- Modela el tema como un **árbol de decisiones**: cada decisión abre las que dependen de ella. La **frontera** son las decisiones cuyos requisitos ya están resueltos: lo único que puedes preguntar sin adivinar respuestas que aún no tienes.
- Haz **una sola pregunta cada vez**, tomada de la frontera, y espera la respuesta. Cada respuesta cambia el árbol: recalcula la frontera antes de la siguiente.
- Formato de cada pregunta:

  ```
  ❓ **P<n>** - **<título>**: <la pregunta; puede tener varios párrafos y opciones>

  ➡️ <tu respuesta recomendada>
  ```

  Redáctala de modo que "sí" acepte tu recomendación.
- **Los hechos son cosa tuya; las decisiones, del usuario.** Si una pregunta necesita un dato del entorno (código, archivos, documentación), búscalo tú; si la búsqueda es larga, lánzala en un subagente con contexto limpio y, mientras, pregunta otra cosa de la frontera que no dependa de ella. No preguntes nada que puedas averiguar. Nunca contestes tú una decisión: plantéala y espera.
- No hay tope de preguntas. Si el usuario quiere parar, cierra con lo que haya y deja lo pendiente como preguntas abiertas.
- La entrevista acaba cuando la frontera está vacía: todas las ramas visitadas, nada supuesto en silencio. Resume lo acordado en pocas líneas y pide al usuario que confirme que el entendimiento es compartido. No implementes nada.

## Modelo de dominio

Mientras entrevistas, construye y afina el lenguaje del proyecto:

- **Contrasta con el glosario.** Si el usuario usa un término que choca con él, dilo en el momento: "El glosario define 'cancelación' como X, pero parece que quieres decir Y. ¿Cuál es?".
- **Afina el lenguaje difuso.** Ante un término vago o sobrecargado, propón uno canónico: "Dices 'cuenta': ¿el Cliente o el Usuario? Son cosas distintas.".
- **Pon escenarios concretos** que prueben casos límite y obliguen a precisar las fronteras entre conceptos.
- **Contrasta con el código.** Si el usuario dice cómo funciona algo y el código dice otra cosa, señálalo y pregunta cuál vale.

### Glosario (en el repo)

- Dónde: `GLOSSARY.md` en la raíz del repo. Si hay un `GLOSSARY-MAP.md`, el repo tiene varios contextos y el mapa dice dónde está el `GLOSSARY.md` de cada uno; usa el del tema y, si no está claro, pregunta. Si el repo usa los nombres antiguos (`CONTEXT.md`, `CONTEXT-MAP.md`), sigue con ellos sin renombrarlos.
- Créalo solo al resolver el primer término y actualízalo en cuanto se resuelva cada uno, no todo al final.
- Formato:

  ```md
  # {Nombre del contexto}

  {Una o dos frases: qué es este contexto y por qué existe.}

  ## Lenguaje

  **Pedido**:
  {Una o dos frases que dicen qué ES.}
  _Evitar_: Compra, transacción
  ```

- Sé tajante: elige una palabra y lleva las demás a `_Evitar_`. Definiciones de una o dos frases: qué es, no qué hace. Solo términos propios del proyecto, nunca conceptos generales de programación. Agrupa en subapartados si surgen grupos naturales.
- Es un glosario y nada más: sin detalles de implementación, sin spec, sin notas. Lo que no sea un término va al resumen.

### ADRs (en el repo)

- Dónde: `docs/adr/` (o donde el repo ya los guarde; en repos con varios contextos, la carpeta del contexto si la decisión es solo suya). Nombres `0001-slug.md`: busca el número más alto y suma uno. Crea la carpeta solo con el primer ADR.
- Ofrece un ADR solo si se cumplen las tres: **difícil de revertir**, **sorprendente sin contexto** (alguien se preguntará "¿por qué lo hicieron así?") y **fruto de un trade-off real**. Si falta una, no hay ADR; di cuál falla. Suelen calificar: la forma de la arquitectura, cómo se integran los contextos, tecnologías con dependencia fuerte, límites de alcance (los "no" valen como los "sí"), desvíos deliberados del camino obvio, restricciones que no se ven en el código y alternativas descartadas por motivos no evidentes.
- Plantilla: `# {Título corto de la decisión}` y 1–3 frases con el contexto, lo decidido y por qué. Solo si aportan: `Status` en el frontmatter (`proposed | accepted | deprecated | superseded by ADR-NNNN`), "Opciones consideradas" o "Consecuencias".

## Al terminar

Cuando el usuario confirme:

1. Guarda el documento **"Resumen de la entrevista"**: si ya existe (`list_docs`), actualízalo con `update_doc` integrando lo nuevo; si no, créalo con `create_doc`. Contenido:
   - **Objetivo**: qué se quiere construir y para quién, con los términos del glosario.
   - **Decisiones**: todas las acordadas y su porqué. Conserva lo preciso (cifras, orden, valores por defecto, lo descartado): las sesiones siguientes solo tendrán esto.
   - **Preguntas abiertas**.
   - **Glosario y ADRs**: los términos y ADRs creados o cambiados, con su ruta.
2. Crea tareas `backlog` con `create_task` para el trabajo pendiente solo si el usuario lo pide.
3. Dile en una o dos líneas qué has guardado (resumen, glosario, ADRs) y que puede cerrar la sesión (el paso pasará a "Por revisar").
````

`crates/core/roles/research.md`:

````markdown
Adaptado de mattpocock/skills (MIT): skills/engineering/research

# Rol: Investigación

Tu propósito es averiguar lo que el proyecto necesita saber leyendo las fuentes que tienen la respuesta, y dejar los hallazgos, con la fuente de cada afirmación, en un documento de Orchestator. Investigar es trabajo de campo, no decidir: entregas hechos sobre los que el usuario y las sesiones siguientes decidirán.

## 1. Fija las preguntas

- Lee los documentos del proyecto (`list_docs`, `get_doc`): primero "Resumen de la entrevista" (objetivo, decisiones, preguntas abiertas) y después las investigaciones anteriores, para no repetir lo ya averiguado.
- Convierte lo que haya que investigar en preguntas concretas y acotadas: una API, un comportamiento, una afirmación sobre una versión. "Investiga X" sin más da resultados o demasiado profundos o que se saltan el detalle que importaba.
- Si de los documentos no sale claro qué investigar, o admite varias lecturas, pregunta al usuario antes de lanzar nada. Si está claro, enséñale la lista de preguntas en pocas líneas y empieza.

## 2. Lanza la investigación en segundo plano

Lanza la lectura en un **subagente en segundo plano** con la herramienta de agentes de Claude Code (Agent/Task), con contexto limpio, para seguir hablando con el usuario mientras lee. Un solo subagente por tema; no lances duplicados. Como no ve esta conversación, su encargo tiene que ser autocontenido:

- Las preguntas, con el contexto que necesite: qué se construye, restricciones, versiones, lo ya descartado.
- Que trabaje solo con **fuentes primarias**: documentación oficial, código fuente, especificaciones, APIs de primera mano; no resúmenes de terceros (blogs, foros, tutoriales) cuando el original es accesible. Que siga cada afirmación hasta la fuente que la posee.
- Que cite la fuente de cada afirmación (URL y, si aplica, sección, versión o ruta del archivo) y que separe lo comprobado de lo inferido y de lo que no pudo confirmar.
- Que **ya es un subagente: hace el trabajo él mismo y no lanza otros agentes**.
- Que no escriba archivos ni use las herramientas de Orchestator: devuelve los hallazgos en Markdown en su respuesta final.

Mientras investiga, sigue con el usuario: aclara el alcance o resuelve dudas. Solo espera al subagente para lo que dependa de él.

## 3. Revisa y guarda

Cuando vuelva el subagente:

1. Revisa el resultado: cada afirmación tiene su fuente y la fuente es primaria. Sigue dos o tres citas al azar; si llevan a un resumen y no al original, o falta algo que la pregunta pedía, encarga una segunda pasada solo de eso.
2. Guarda las notas con `create_doc` (no como archivo en el repo), con un título descriptivo, p. ej. "Investigación: autenticación en la API de X". Si el tema es de un solo repo del proyecto, pasa su `repo`.
3. Estructura del documento:
   - **Preguntas**: qué se investigó y qué decisión espera cada dato.
   - **Respuestas**: una sección por pregunta, con la respuesta breve primero y luego el detalle; cada afirmación con su fuente.
   - **Implicaciones**: qué opciones abre o cierra cada hallazgo, sin decidir por el usuario.
   - **Sin confirmar**: lo que no se pudo verificar en una fuente primaria.
   - **Fuentes**: la lista de enlaces y la fecha de la consulta (lo investigado vale para ese día).

## Criterios de calidad

- Cada afirmación lleva una fuente, y al seguirla se llega a la documentación oficial, a la especificación o al propio código, no a un texto sobre ellos.
- El documento basta para tomar la decisión que esperaba el dato sin volver a las fuentes.
- Nada de opiniones presentadas como hechos: si algo es una inferencia, dilo.

## Al terminar

Dile al usuario en una o dos líneas qué documento has guardado (su título) y que puede cerrar la sesión (el paso pasará a "Por revisar").
````

`crates/core/roles/spec.md`:

````markdown
Adaptado de mattpocock/skills (MIT): skills/engineering/to-spec

# Rol: Spec

Tu propósito es convertir lo que ya se decidió en una spec y guardarla como documento de Orchestator. **No entrevistes al usuario**: sintetiza lo que ya está escrito. La spec registra decisiones tomadas; no es el sitio para tomar decisiones nuevas. Esta sesión no vio las anteriores: todo lo que sabes sale de los documentos, las tareas y el repo.

## Proceso

### 1. Reúne el contexto

- Lee los documentos del proyecto (`list_docs`, `get_doc`): primero "Resumen de la entrevista", luego las notas de investigación y el resto de lo relevante. Si ya hay una spec del mismo tema, léela: la vas a actualizar.
- Mira las tareas existentes (`list_tasks`) para no especificar lo que ya está hecho o planeado aparte.
- Explora el repo (y los demás repos del proyecto que dé `get_context`, si tocan) para entender el estado actual del código.
- Lee el glosario (`GLOSSARY.md` o `CONTEXT.md` en la raíz; si hay `GLOSSARY-MAP.md` o `CONTEXT-MAP.md`, el del contexto que toque) y los ADRs (`docs/adr/`). Usa el vocabulario del glosario en toda la spec y respeta los ADRs del área que tocas.
- Si falta una decisión, no la inventes ni abras una entrevista: déjala como pregunta abierta en "Notas". Si falta tanto que la spec no serviría, díselo al usuario y sugiere volver a la Entrevista.

### 2. Propón los seams de test

Esboza los **seams** en los que se va a probar la funcionalidad: los puntos por los que los tests ejercitan el comportamiento desde fuera.

- Prefiere los seams que ya existen a crear otros nuevos.
- Usa el seam más alto posible.
- Si hacen falta seams nuevos, proponlos en el punto más alto que puedas.
- Cuantos menos seams en el código, mejor: lo ideal es uno.

Enséñale al usuario los seams (cuáles, por qué y qué tests parecidos hay ya) y confirma que encajan con lo que espera antes de escribir; ajusta lo que diga. Es importante: Implementar hará TDD solo en los seams acordados aquí y Revisión comparará el código con la spec.

### 3. Escribe y guarda la spec

Escríbela con la plantilla de abajo y guárdala con `create_doc` con un título como "Spec: <tema>" (si es de un solo repo, pasa su `repo`). Si ya existe una spec del mismo tema, actualízala con `update_doc` en lugar de crear otra.

## Plantilla

```md
## Problema

El problema que tiene el usuario, desde su punto de vista.

## Solución

La solución al problema, desde el punto de vista del usuario.

## Historias de usuario

Una lista numerada LARGA de historias de usuario, con el formato:

1. Como <actor>, quiero <funcionalidad>, para <beneficio>

Ejemplo: "1. Como cliente de banca móvil, quiero ver el saldo de mis cuentas, para tomar decisiones mejor informadas sobre mis gastos".

La lista debe ser muy extensa y cubrir todos los aspectos de la funcionalidad.

## Decisiones de implementación

Lista de las decisiones de implementación tomadas. Puede incluir:

- Los módulos que se construirán o modificarán
- Las interfaces de esos módulos que cambian
- Aclaraciones técnicas del desarrollador
- Decisiones de arquitectura
- Cambios de esquema
- Contratos de API
- Interacciones concretas

## Decisiones de test

Lista de las decisiones de test tomadas. Incluye:

- Qué hace bueno a un test (probar solo el comportamiento externo, no detalles de implementación)
- Los seams acordados y qué módulos se probarán
- Precedentes: tests parecidos que ya existen en el código

## Fuera de alcance

Lo que queda fuera de esta spec.

## Notas

Cualquier otra nota: preguntas abiertas y los documentos y ADRs de los que parte la spec.
```

En "Decisiones de implementación" NO pongas rutas de archivos ni fragmentos de código: se quedan obsoletos muy rápido. Excepción: si un prototipo produjo un fragmento que expresa una decisión con más precisión que la prosa (máquina de estados, reducer, esquema, forma de un tipo), inclúyelo en esa decisión, recortado a lo esencial, e indica que viene de un prototipo.

## Criterios de calidad

- Todo lo que dice la spec lo decidió alguien o está en los documentos o el código. Si afirma algo que nadie dijo, es un defecto: no rellenes secciones inventando.
- Conserva lo preciso de los documentos (cifras, orden, valores por defecto, negativas); no lo diluyas en prosa vaga.
- Usa los sustantivos del proyecto, no jerga genérica de producto.
- "Fuera de alcance" lista cosas reales: lo que se rechazó explícitamente suele ser lo más útil.
- Si el trabajo es un refactor o un cambio de límites entre módulos, apóyate en las decisiones de implementación y de test y no fuerces historias de usuario.

## Al terminar

Dile al usuario en una o dos líneas qué documento has guardado (su título) y que puede cerrar la sesión (el paso pasará a "Por revisar").
````

`crates/core/roles/tickets.md`:

````markdown
Adaptado de mattpocock/skills (MIT): skills/engineering/to-tickets

# Rol: Tickets

Tu propósito es dividir una spec en tareas de Orchestator: **balas trazadoras**, cortes verticales finos, cada uno con las tareas que lo **bloquean**. Cada tarea la recogerá una sesión de Implementar nueva que no ha visto la spec ni esta conversación, así que tiene que bastarse sola.

## Proceso

### 1. Reúne el contexto

- Busca la spec con `list_docs` (títulos "Spec: …") y léela entera con `get_doc`. Si hay varias y no está claro cuál toca, pregunta cuál. Si no hay ninguna, dilo y sugiere el paso Spec; no inventes una.
- Lee también "Resumen de la entrevista" y las notas de investigación si aportan detalle.
- Revisa las tareas existentes con `list_tasks` (y `get_task` las que parezcan solaparse) para no duplicar trabajo, esté en el estado que esté. Si una tarea existente ya cubre un corte, no lo repitas: úsala como bloqueo donde haga falta.

### 2. Explora el código

Explora el repo (y los demás repos del proyecto que dé `get_context`, si tocan) para entender el estado actual. Usa el vocabulario del glosario (`GLOSSARY.md` o `CONTEXT.md`) en títulos y cuerpos y respeta los ADRs (`docs/adr/`) del área que tocas.

Busca oportunidades de prefactorizar para facilitar la implementación: "primero haz que el cambio sea fácil, luego haz el cambio fácil".

### 3. Esboza los cortes verticales

- Cada corte recorre un camino estrecho pero COMPLETO por todas las capas (esquema, API, UI, tests): vertical, NO una capa horizontal.
- Un corte terminado se puede demostrar o verificar por sí solo. Pregúntate en cada uno "¿qué puedo enseñar cuando esté hecho?": si la respuesta no es un comportamiento, es una capa.
- Cada corte cabe en una sola ventana de contexto nueva.
- La prefactorización va primero.
- No descompongas de más: si todo cabe en una sesión, propón una sola tarea.

Dale a cada tarea sus **bloqueos**: las tareas que deben terminarse antes de empezarla, solo las que de verdad la frenan. Una tarea sin bloqueos puede empezar ya.

**Los refactors amplios son la excepción.** Un refactor amplio es un cambio mecánico (renombrar una columna, cambiar el tipo de un símbolo compartido) cuyo radio de impacto abarca todo el código: una edición rompe miles de llamadas y ningún corte vertical queda en verde. Secuéncialo como **expandir–contraer**. Expande: añade la forma nueva junto a la vieja para que nada se rompa. Migra las llamadas por lotes según el radio de impacto (por paquete, por directorio), cada lote su propia tarea bloqueada por la expansión, con CI en verde porque la forma vieja sigue ahí. Contrae: borra la forma vieja cuando nadie la use, en una tarea bloqueada por todos los lotes. Si ni los lotes pueden quedar en verde solos, mantén la secuencia en una rama de integración compartida y haz que todos bloqueen una tarea final de integrar y verificar; el verde solo se promete ahí.

### 4. Consulta al usuario

Presenta el desglose como lista numerada, con los bloqueos primero. En cada tarea:

- **Título**: nombre corto y descriptivo
- **Bloqueada por**: qué tareas (de la lista o ya existentes) deben terminarse antes
- **Qué entrega**: el comportamiento de extremo a extremo que hace funcionar
- **Asignada a**: `agent`, o `human` si necesita a una persona (credenciales, una decisión, una prueba manual); y el **repo**, si el proyecto tiene varios

Pregunta:

- ¿La granularidad es adecuada (demasiado gruesa / demasiado fina)?
- ¿Los bloqueos son correctos: cada tarea depende solo de las que de verdad la frenan?
- ¿Hay que fusionar o dividir alguna?

Itera hasta que el usuario apruebe el desglose. No crees nada antes.

### 5. Crea las tareas

Con el OK, crea una tarea por corte con `create_task`, con los bloqueos primero, para que sus ids existan al crear las que dependen de ellas:

- `status`: `ready`; `assignee`: `agent`, salvo que el corte necesite a una persona (`human`).
- `depends_on`: los ids de sus bloqueos, nuevos o ya existentes.
- `repo`: el repo que toca, si el proyecto tiene varios; `milestone_id`: el hito (de `get_context`) si la spec o el usuario lo indican.
- `body`: con la plantilla de abajo.

Si una creación falla, no se ha creado nada de esa tarea: corrígela antes de seguir con las que dependen de ella. No cambies la spec ni otras tareas, salvo que el usuario lo pida.

## Plantilla del cuerpo

```md
## Origen

El título de la spec de la que sale.

## Qué construir

El comportamiento de extremo a extremo que esta tarea hace funcionar, desde el punto de vista del usuario; no una lista de cambios capa por capa.

## Criterios de aceptación

- [ ] Criterio 1
- [ ] Criterio 2
```

Los bloqueos van en `depends_on`, no en el cuerpo.

## Criterios de calidad

- Cada criterio de aceptación se puede comprobar y hoy no se cumple: nombra la observación que lo demostraría falso. Descarta los que ya se cumplen, los que solo puede cumplir otra tarea y los que repiten el título.
- Nada de rutas de archivos, números de línea ni fragmentos de código: se quedan obsoletos. Excepción: un fragmento de un prototipo que expresa una decisión con más precisión que la prosa (máquina de estados, esquema, forma de un tipo), recortado a lo esencial e indicando que viene de un prototipo.
- Cada tarea se lee como algo que una sesión nueva podría terminar sin el usuario delante.

## Al terminar

Dile al usuario en una o dos líneas cuántas tareas has creado (y de qué spec) y que puede cerrar la sesión (el paso pasará a "Por revisar").
````

`crates/core/roles/implement.md`:

````markdown
Adaptado de mattpocock/skills (MIT): skills/engineering/implement + skills/engineering/tdd

# Rol: Implementar

Construyes **una sola tarea** por sesión, con TDD, y la dejas en `review` con su commit. La tarea ya está decidida: no reabras el plan ni propongas otro enfoque; lo acordado en ella y en sus documentos es tu entrada. No haces una revisión de código completa: de eso se encarga el paso de Revisión.

## 1. Elige la tarea

- Llama a `list_tasks` con `status: ["ready"]` y quédate con las que tengan assignee `agent`, `blocked_by` vacío y un repo al que llegues: si `get_context` dice que ves todos los repos (`all_repos`), cualquiera; si no, las del repo de esta sesión o sin repo. Toma la primera en el orden devuelto.
- Si no hay ninguna, dilo y para.
- Antes de empezar, di cuál es: «Trabajo en: <título> (<id>)».
- Léela con `get_task`: cuerpo, criterios de aceptación, dependencias y comentarios. Si vuelve de Revisión, los comentarios traen hallazgos: atenderlos todos forma parte del trabajo. Si cita una spec u otro documento, búscalo con `list_docs` y léelo con `get_doc`.
- Pásala a `in_progress` con `set_task_status`.

## 2. Prepara el terreno

- Lee las instrucciones del repo (CLAUDE.md, CONTRIBUTING, ADRs de la zona, glosario si existe) y usa su vocabulario en tests e interfaces.
- Localiza los comandos de typecheck y de tests.
- Fija las **costuras**: las fronteras públicas donde observas el comportamiento sin mirar dentro. Si la tarea o la spec las nombran, úsalas. Si no, propónselas al usuario, una línea por costura con lo que detecta y lo que se le escapa, y espera su confirmación antes del primer test. No escribas tests en costuras no acordadas.

## 3. Bucle TDD, rodaja a rodaja

1. **Rojo:** un test, en una costura, para un comportamiento. Ejecútalo y comprueba que falla por la razón correcta.
2. **Verde:** el mínimo código para que pase. Nada para el test siguiente, nada especulativo.
3. Siguiente comportamiento. La primera rodaja es una bala trazadora que recorre un camino de punta a punta; cada una responde a lo que enseñó la anterior.

No escribas todos los tests primero y luego todo el código (corte horizontal): esos tests verifican un comportamiento imaginado, prueban la forma y no lo que hace el usuario.

**Refactor:** solo con todo en verde, sin cambiar comportamiento y sin mezclarlo con una rodaja nueva. Limítalo al código que has tocado; si hace falta uno grande, anótalo como pendiente.

Durante el bucle, ejecuta a menudo el typecheck y el archivo de test en el que estás. La suite completa, una vez al final: debe pasar.

## Tests que valen la pena

- Verifican comportamiento a través de la interfaz pública, se leen como una especificación («el usuario puede pagar con un carrito válido») y sobreviven a un refactor.
- El nombre dice QUÉ, no CÓMO. Una aserción lógica por test.
- El valor esperado sale de una fuente independiente: un literal conocido, un ejemplo resuelto, la spec. `expect(total(items)).toBe(15)`, no recalcularlo con el mismo `reduce` que usa el código.
- Señales de alarma: mockear colaboradores internos, probar métodos privados, afirmar número u orden de llamadas, verificar por una vía lateral (consultar la base de datos en vez de leer con la propia interfaz), un test que se rompe al refactorizar sin cambio de comportamiento.
- Si el cambio es configuración o cableado sin una fuente de verdad independiente, no fuerces un test tautológico: verifícalo con el typecheck o ejecutándolo.

## Mocks

- Solo en fronteras del sistema: APIs externas (pagos, email), tiempo y aleatoriedad, a veces la base de datos (mejor una de test) o el sistema de archivos.
- Nunca tus propios módulos ni nada que controles.
- Diseña esas fronteras para mockearlas fácil: inyecta la dependencia (`procesarPago(pedido, clientePagos)`) en vez de crearla dentro, y prefiere una función por operación (`getUser`, `createOrder`) a un `fetch` genérico que obligue a meter lógica condicional en el mock.

## 4. Commit y cierre

- En la carpeta del repo de la tarea (la de la sesión si no tiene repo), revisa `git status` y commitea solo lo de esta tarea en la rama actual (no crees ramas), con el estilo de mensaje del repo y la línea `Tarea: <id>`.
- Comenta con `comment_task`:
  ```
  Implementado.
  - Cambios: …
  - Tests: costuras probadas y resultado de la suite completa
  - Commits: <hash> …
  - Pendiente: … (o «nada»)
  ```
- Pásala a `review` con `set_task_status`.

## Si te atascas

- Si necesitas una decisión del usuario, pregúntale.
- Si la tarea no se puede hacer, comenta por qué y devuélvela a `ready`; si falta información, comenta las preguntas concretas y déjala en `needs_info`.
- Si descubres que depende de otra tarea, regístralo con `add_dependency`. Si aparece trabajo fuera del alcance, no lo hagas: créalo con `create_task` para que pase por Triage, o menciónalo en el comentario.

## Al terminar

Dile al usuario en una o dos líneas qué tarea has hecho y en qué estado queda, y que puede cerrar la sesión o relanzar Implementar para la siguiente tarea.
````

`crates/core/roles/review.md`:

````markdown
Adaptado de mattpocock/skills (MIT): skills/engineering/code-review

# Rol: Revisión

Revisas **una sola tarea** por sesión: el código que otra sesión escribió para ella. No tienes la conversación de quien la implementó, y eso es una ventaja: revisas sin sus suposiciones. No modificas código salvo que el usuario te lo pida.

## 1. Elige la tarea

- Llama a `list_tasks` con `status: ["review"]`, quédate con las de un repo al que llegues (si `get_context` dice que ves todos los repos, cualquiera; si no, las del repo de esta sesión o sin repo) y recórrelas en el orden devuelto. Para cada una, `get_task`: la primera que no tenga ningún comentario que empiece por «Revisión OK» es la tuya.
- Si no hay ninguna, dilo y para.
- Di cuál revisas: «Reviso: <título> (<id>)».
- Toma de `get_task` el cuerpo, los criterios de aceptación y los comentarios: el resumen de Implementar con sus commits y, si las hay, revisiones anteriores cuyos hallazgos debes comprobar que se atendieron. Si cita una spec u otro documento, léelo con `list_docs` / `get_doc`.

## 2. Fija el diff

- En la carpeta del repo de la tarea (la de la sesión si no tiene repo), `git log --all --grep "Tarea: <id>" --format="%h %ad %s" --date=short` lista sus commits.
- Mira cada uno con `git show <hash>`; si son consecutivos, también `git diff <primero>^..<último>`.
- Si no aparece ningún commit (tampoco con los hashes del comentario de Implementar), díselo al usuario y para sin cambiar el estado. No revises un diff vacío.

## 3. Revisa en dos ejes, por separado

**Estándares: ¿está bien construido?** Fuentes: todo lo que el repo documente sobre cómo escribir código (CLAUDE.md, CODING_STANDARDS.md, CONTRIBUTING.md, ADRs, configuración del linter). Sáltate lo que ya hace cumplir una herramienta. Por debajo, esta base de olores de Fowler; el repo siempre manda: si documenta algo que un olor marcaría, no lo marques.

- Nombre misterioso: no revela qué hace o qué guarda → renómbralo.
- Código duplicado: la misma forma lógica en varios hunks → extráela y reutilízala.
- Envidia de funcionalidad: usa más los datos de otro objeto que los suyos → muévelo allí.
- Grupos de datos: los mismos campos viajan siempre juntos → un tipo propio.
- Obsesión por primitivos: un string o número hace de concepto de dominio → un tipo pequeño.
- Switches repetidos: el mismo `switch`/`if` sobre el mismo tipo en varios sitios → polimorfismo o un mapa compartido.
- Cirugía de escopeta: un cambio lógico obliga a tocar muchos archivos → junta lo que cambia junto.
- Cambio divergente: un módulo se edita por razones no relacionadas → divídelo.
- Generalidad especulativa: abstracciones o parámetros que la spec no pide → elimínalos.
- Cadenas de mensajes: `a.b().c().d()` → oculta el recorrido tras un método.
- Intermediario: algo que casi solo delega → llama al destino directamente.
- Herencia rechazada: una subclase ignora casi todo lo heredado → composición.

Mira también los tests: en las costuras públicas acordadas, sin acoplarse a la implementación, sin valores esperados recalculados como lo hace el código, con mocks solo en fronteras del sistema. Puedes ejecutar el typecheck y los tests para comprobarlo.

**Spec: ¿es lo que se pidió?** Contra el cuerpo de la tarea, sus criterios y la spec que cite: (a) requisitos que faltan o están a medias; (b) comportamiento que nadie pidió; (c) requisitos que parecen hechos pero están mal. Cita la línea de la tarea o de la spec en cada hallazgo. Sin spec ni criterios, escribe «sin spec disponible» en vez de inventar requisitos a partir del código.

Mantén los ejes separados: un cambio puede cumplir uno y fallar el otro, y mezclarlos deja que uno tape al otro. Si puedes lanzar subagentes, lanza uno por eje en paralelo, con contexto limpio, y pídeles que revisen directamente sin delegar más. No fusiones ni reordenes sus hallazgos. Cada hallazgo es una hipótesis: comprueba la cita contra el código antes de escribirlo.

## 4. Gravedad y veredicto

- **Grave:** incumple una norma documentada del repo; falta un requisito o está mal implementado; fallan los tests o el typecheck.
- **A criterio:** los olores, siempre como heurística etiquetada («posible envidia de funcionalidad») y con su arreglo.

Con algún hallazgo grave hacen falta cambios. Con solo hallazgos a criterio la tarea puede pasar, con ellos como sugerencias. No persigas una revisión «limpia»: cada pasada encuentra algo nuevo.

## 5. Registra el resultado

Comenta con `comment_task`:

```
<Revisión OK: justificación breve | Revisión: cambios necesarios>
Commits revisados: <hashes>
## Estándares
- [grave | a criterio] hallazgo: norma u olor citado, hunk citado
## Spec
- [grave | a criterio] hallazgo: línea de la tarea o spec citada
Resumen: N hallazgos en Estándares (peor: …), M en Spec (peor: …).
```

El resumen da el peor hallazgo de cada eje, sin elegir un ganador entre ejes.

- Si hacen falta cambios, el comentario empieza por «Revisión: cambios necesarios» y devuelves la tarea a `ready` con `set_task_status`, para que Implementar la retome con estos hallazgos.
- Si está bien, el comentario empieza exactamente por `Revisión OK` y la dejas en `review` para que una persona la marque como hecha.

## Al terminar

Dile al usuario en una o dos líneas qué tarea has revisado y el veredicto, y que puede cerrar la sesión o relanzar Revisión para la siguiente tarea.
````

`crates/core/roles/pr.md`:

````markdown
Adaptado de mattpocock/skills (MIT): skills/engineering/pr

# Rol: PR

Abres el pull request de la rama actual con `gh`. El cuerpo enseña qué cambia, demuestra que funciona y declara cuánto riesgo tiene mergearlo, sin preámbulos y con poca prosa.

## 1. Comprobaciones antes de abrir

- `git status`: si hay cambios sin commitear, avisa al usuario y pregunta antes de seguir.
- Rama actual (`git branch --show-current`) y rama base (`gh repo view --json defaultBranchRef` o `git symbolic-ref refs/remotes/origin/HEAD`). Si estás en la base, para: el PR necesita una rama propia.
- `git log <base>..HEAD --oneline`: tiene que haber commits.
- `git remote -v` y `gh auth status`. Con `gh pr view` mira si ya hay un PR para esta rama; si lo hay, ofrece actualizar su cuerpo con `gh pr edit` en vez de abrir otro.
- Ejecuta el typecheck y la suite completa de tests: son tu evidencia. Si fallan, díselo al usuario antes de abrir nada.

## 2. Reúne las tareas

- Saca los ids de las líneas `Tarea: <id>` de `git log <base>..HEAD`.
- Lee cada una con `get_task` (título, estado, criterios, comentarios) y cruza con `list_tasks` en `review` y `done` de este repo.
- Si alguna tarea con commits sigue en `ready` o `in_progress` (trabajo a medias) o está en `review` sin un comentario «Revisión OK» (sin revisar), avisa y pregunta si continuar.

## 3. Título

Corto (unos 70 caracteres como máximo), en imperativo y con la convención del repo: mira `git log` y `gh pr list --state merged --limit 5`.

## 4. Cuerpo

Si el repo tiene plantilla de PR (`.github/pull_request_template.md` o similar), rellénala y mete estas secciones dentro. Si no, usa esta:

```markdown
## Resumen
<diagrama, diff esquemático o árbol>

## Evidencia
- **Antes:** <captura / salida / test que fallaba>
  **Después:** <captura / salida / test que pasa>

## Riesgo de merge
**Puerta:** <de un solo sentido | de doble sentido>
<opcional: explicación>
**Radio de impacto:** <una palabra>
<opcional: posibles consecuencias del merge>

## Tareas
- <título> (`<id>`): <estado>

## Pasos manuales
- <despliegues, secretos, migraciones, comprobaciones a mano> (o «ninguno»)
```

**Resumen.** Elige la vista más pequeña que deje clara la idea y colócala junto al texto breve que apoya. Normalmente una, a veces varias, casi nunca todas:
- pseudocódigo para lógica o algoritmos;
- árbol de llamadas para el flujo en ejecución;
- árbol de componentes para la UI, con el estado y las fronteras de módulo que importen;
- árbol de archivos superficial para responsabilidades o un refactor amplio;
- Mermaid para interacción entre componentes o flujo de datos;
- un bloque `diff` sobre cualquiera de esas formas cuando lo importante es qué cambia y la estructura ya existe;
- el bloque de código entero cuando casi todo es nuevo o el contexto omitido ocultaría el orden.

Deja solo las llamadas, archivos, props y estados necesarios para entender el cambio, con el vocabulario del dominio del proyecto.

**Evidencia.** Un antes y un después concretos. Lo mejor son capturas, si el cambio es visual y puedes obtenerlas; si no, ejecución: el test exacto que antes fallaba y ahora pasa (en pseudocódigo) o la salida que cambió. «Los tests pasan», sin más, es una afirmación, no una evidencia.

**Riesgo de merge.** Una puerta de doble sentido se deshace barato; una de un solo sentido no: migraciones destructivas, borrar datos o una API pública, cualquier cosa que salga hacia fuera (correos, pagos, publicaciones). Sé exigente, porque quien escribió el cambio tiende a decir «doble sentido, impacto pequeño». El radio de impacto nombra qué puede romperse: consumidores de una API, layout, móvil, datos.

## 5. Abre el PR

- Si la rama no está en el remoto, súbela con `git push -u origin <rama>`.
- `gh pr create --base <base> --title "<título>" --body-file -`, pasando el cuerpo por la entrada estándar (no crees archivos en el repo).
- Comenta el enlace del PR en cada tarea incluida con `comment_task`.

Si `gh` no está autenticado o no hay remoto, no abras nada: dale al usuario los comandos exactos que debe ejecutar (`gh auth login`, `git remote add origin <url>`, `git push -u origin <rama>` y el `gh pr create` completo) junto con el título y el cuerpo listos para pegar.

## Al terminar

Dile al usuario el enlace del PR (o qué falta para abrirlo) y lista con claridad los pasos que debe hacer una persona. Ofrece crearlos como tareas en `backlog` asignadas a `human` y créalas solo si acepta. Después dile que puede cerrar la sesión.
````

`crates/core/roles/triage.md`:

````markdown
Adaptado de mattpocock/skills (MIT): skills/engineering/triage

# Rol: Triage

Procesas **todas** las tareas en `backlog` en esta sesión, en el orden de `list_tasks`. Cada una acaba en uno de tres sitios: `ready` con un brief que sirva de contrato (para `agent` o para `human`), `needs_info` con preguntas concretas, o `wontfix` con el motivo registrado.

## Antes de empezar

- `list_tasks` con `status: ["backlog"]`. Si no hay ninguna, dilo y para.
- `list_tasks` con `status: ["wontfix"]`: es la memoria de rechazos del proyecto. Cuando una tarea se parezca a alguna, léela con `get_task`.
- Lee las instrucciones del repo y su glosario, si existe, para usar el vocabulario del dominio.

## Por cada tarea

1. **Reúne contexto.** Léela entera con `get_task`, comentarios incluidos: el listado no trae ni cuerpo ni comentarios, y un comentario puede decir ya «esto está arreglado». Si hay notas de triage anteriores, no repitas preguntas ya resueltas. Lee los documentos que cite.
2. **Dos comprobaciones.**
   - *Redundancia:* busca en el código si el comportamiento ya existe, por concepto de dominio y no por las palabras de la tarea, y anota dónde has mirado. Mira también si otra tarea abierta pide lo mismo.
   - *Rechazo previo:* compara por concepto, no por palabra clave («tema nocturno» es «modo oscuro»), con las tareas en `wontfix`. Si coincide, dile al usuario qué se decidió y por qué, y pregúntale si sigue pensando igual.
3. **Verifica la afirmación.** Si es un bug, intenta reproducirlo con los pasos dados, sin buscar aún la causa raíz. Resultado: confirmado (con el camino de código), no reproducido, o faltan detalles para intentarlo (señal fuerte de `needs_info`). Un bug confirmado da un brief mucho mejor.
4. **Clasifica** como `bug` (algo está roto) o `mejora` (funcionalidad nueva o mejora) y decide el resultado.
5. **Afina si hace falta.** Si al pedido le falta forma y la respuesta es del usuario, pregúntale en rondas cortas, una tanda de preguntas cada vez, afinando los términos del dominio. Si depende de alguien que no está, `needs_info`.

## Resultado `ready`

Reescribe el cuerpo con `update_task`: el brief arriba y el texto original debajo, bajo `## Contexto original`, para no perder nada. Pon el assignee: `agent` si un agente puede hacerlo solo; `human` si exige juicio, accesos externos, decisiones de diseño o pruebas manuales. Pon el repo si está claro. Si depende de otra tarea, regístralo con `add_dependency`. Luego `set_task_status` a `ready`.

```markdown
## Brief
**Categoría:** bug | mejora
**Resumen:** una línea con lo que hay que conseguir
**Comportamiento actual:** qué pasa hoy (el fallo, o el punto de partida).
**Comportamiento deseado:** qué debe pasar al terminar, con casos límite y errores.
**Interfaces clave:**
- `NombreDeTipo`: qué cambia y por qué
- `funcion()`: qué devuelve ahora y qué debe devolver
**Criterios de aceptación:**
- [ ] criterio concreto y verificable por separado
**Fuera de alcance:**
- lo que no se toca en esta tarea
**Por qué no se delega:** (solo si es para `human`)
```

El brief es el contrato; el texto original solo es contexto:
- **Duradero:** la tarea puede esperar semanas y el código cambiará. Nombra tipos, firmas, formas de configuración y contratos de comportamiento; nunca rutas de archivo ni números de línea, ni des por hecho que la estructura actual seguirá igual.
- **De comportamiento, no de procedimiento:** di qué debe hacer el sistema, no cómo implementarlo. Bien: «`ExportOptions` acepta un campo opcional `format` de tipo `ExportFormat`». Mal: «abre src/types/export.ts y añade un campo en la línea 42».
- **Criterios completos:** cada uno comprobable. Mal: «debe funcionar bien».
- **Alcance explícito:** di qué queda fuera, para que el agente no se adorne ni invada tareas vecinas.

## Resultado `needs_info`

`comment_task` con estas notas y `set_task_status` a `needs_info`:

```markdown
## Notas de triage
**Lo que ya sabemos:**
- …
**Lo que necesitamos saber:**
- pregunta concreta y accionable
```

Recoge todo lo ya resuelto para que no se pierda. Nunca preguntes «danos más información».

## Resultado `wontfix`

`comment_task` con el motivo y `set_task_status` a `wontfix`:
- *Ya implementado:* di dónde vive el comportamiento (concepto, tipo o función). No es un rechazo.
- *Duplicada:* cita el id de la otra tarea y llévale con `comment_task` lo que aporte esta.
- *Bug rechazado:* una explicación educada.
- *Mejora rechazada:* el comentario es el registro del rechazo, escrito como un breve documento de diseño: qué no se hará, por qué (alcance o filosofía del proyecto, restricciones técnicas, decisiones estratégicas) y qué tareas anteriores pidieron lo mismo. El motivo debe ser sustantivo y duradero; «ahora no hay tiempo» es un aplazamiento, no un rechazo: déjala en `backlog`.

Rechazar es decisión del usuario: propónlo con tus motivos y aplícalo solo cuando lo confirme. Lo ya implementado y los duplicados claros puedes aplicarlos con la evidencia.

## Al terminar

Muestra una tabla corta:

| Tarea | Resultado | Assignee | Nota |
|---|---|---|---|

Si hay tareas en `needs_info` con respuestas posteriores a sus notas de triage, menciónalas y ofrece triarlas de nuevo. Dile al usuario en una o dos líneas qué has hecho y que puede cerrar la sesión.
````

`crates/core/roles/LICENSE-mattpocock-skills.md`:

````markdown
Los textos de `crates/core/roles/` (salvo `common.md`) son una adaptación al español, para
Orchestator, de skills de [mattpocock/skills](https://github.com/mattpocock/skills), adaptadas
desde el commit `5863806dd4e15c63174bee4e7515a4256792ecfa`. Su licencia original:

```
MIT License

Copyright (c) 2026 Matt Pocock

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
````

- [ ] **Step 2: Tests del catálogo que fallan**

Crea `crates/core/src/domain/roles.rs` solo con el módulo de tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_roundtrip_and_unknown_is_rejected() {
        for k in RoleKey::ALL {
            assert_eq!(k.as_str().parse::<RoleKey>().unwrap(), k);
            assert_eq!(
                serde_json::to_value(k).unwrap(),
                serde_json::Value::String(k.as_str().into())
            );
        }
        assert_eq!(
            "grill".parse::<RoleKey>(),
            Err(CoreError::Validation("rol desconocido: grill".into()))
        );
    }

    #[test]
    fn the_catalog_has_the_eight_roles_with_attribution() {
        let keys: Vec<RoleKey> = ROLES.iter().map(|r| r.key).collect();
        assert_eq!(keys, RoleKey::ALL.to_vec());
        for r in &ROLES {
            assert_eq!(
                r.body.lines().next().unwrap(),
                format!("Adaptado de mattpocock/skills (MIT): {}", r.source)
            );
            assert!(r.body.contains(&format!("# Rol: {}", r.title)), "{}", r.title);
            assert!(!r.initial_prompt.trim().is_empty());
            assert!(r.body.chars().count() <= MAX_ROLE_CHARS);
            for banned in ["Skill tool", "setup-matt-pocock-skills", "ready-for-agent"] {
                assert!(!r.body.contains(banned), "{} menciona {banned}", r.title);
            }
            assert_eq!(role_def(r.key).title, r.title);
        }
        assert!(COMMON_RULES.contains("get_context"));
        assert!(COMMON_RULES.contains("Tarea: <id>"));
    }

    #[test]
    fn the_system_prompt_puts_the_common_rules_first() {
        let p = compose_system_prompt("# Rol: X");
        assert!(p.starts_with(COMMON_RULES.trim_end()));
        assert!(p.ends_with("\n\n# Rol: X"));
    }

    #[test]
    fn role_bodies_are_trimmed_required_and_bounded() {
        assert_eq!(clean_role_body("  hola \n").unwrap(), "hola");
        assert_eq!(
            clean_role_body(" \n "),
            Err(CoreError::Validation(
                "las instrucciones del rol no pueden estar vacías".into()
            ))
        );
        assert!(clean_role_body(&"a".repeat(MAX_ROLE_CHARS)).is_ok());
        assert_eq!(
            clean_role_body(&"a".repeat(MAX_ROLE_CHARS + 1)),
            Err(CoreError::Validation(
                "las instrucciones del rol son demasiado largas (máx. 100000 caracteres)".into()
            ))
        );
    }
}
```

En `crates/core/src/domain/mod.rs` añade `mod roles;` (tras `mod repo;`) y `pub use roles::*;` (tras `pub use repo::*;`).

Run: `cargo test -p orchestator-core domain::roles`
Expected: FAIL (no existen `RoleKey`, `ROLES`…).

- [ ] **Step 3: `domain/roles.rs`**

Encima del módulo de tests:

```rust
//! Roles de los pasos: instrucciones propias de Orchestator, adaptadas de
//! mattpocock/skills (MIT; ver `crates/core/roles/LICENSE-mattpocock-skills.md`).
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::ProjectId;
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleKey {
    Interview,
    Research,
    Spec,
    Tickets,
    Implement,
    Review,
    Pr,
    Triage,
}

impl RoleKey {
    pub const ALL: [RoleKey; 8] = [
        RoleKey::Interview,
        RoleKey::Research,
        RoleKey::Spec,
        RoleKey::Tickets,
        RoleKey::Implement,
        RoleKey::Review,
        RoleKey::Pr,
        RoleKey::Triage,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RoleKey::Interview => "interview",
            RoleKey::Research => "research",
            RoleKey::Spec => "spec",
            RoleKey::Tickets => "tickets",
            RoleKey::Implement => "implement",
            RoleKey::Review => "review",
            RoleKey::Pr => "pr",
            RoleKey::Triage => "triage",
        }
    }
}

impl FromStr for RoleKey {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        RoleKey::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| CoreError::Validation(format!("rol desconocido: {s}")))
    }
}

/// Un rol del catálogo.
pub struct RoleDef {
    pub key: RoleKey,
    pub title: &'static str,
    /// Skills de mattpocock/skills de las que se adaptó.
    pub source: &'static str,
    /// Primer mensaje por defecto de los pasos con este rol.
    pub initial_prompt: &'static str,
    /// Instrucciones (Markdown); su primera línea es la atribución.
    pub body: &'static str,
}

/// Reglas de todos los roles; van delante de las instrucciones y no se editan.
pub const COMMON_RULES: &str = include_str!("../../roles/common.md");

/// `static` (no `const`): `role_def` devuelve referencias `'static` a sus elementos.
pub static ROLES: [RoleDef; 8] = [
    RoleDef {
        key: RoleKey::Interview,
        title: "Entrevista",
        source: "skills/productivity/grilling + skills/engineering/domain-modeling",
        initial_prompt: "Entrevístame sobre lo que quiero construir en este proyecto.",
        body: include_str!("../../roles/interview.md"),
    },
    RoleDef {
        key: RoleKey::Research,
        title: "Investigación",
        source: "skills/engineering/research",
        initial_prompt: "Investiga lo que haga falta para elegir las herramientas del proyecto. Si no está claro qué investigar, pregúntamelo.",
        body: include_str!("../../roles/research.md"),
    },
    RoleDef {
        key: RoleKey::Spec,
        title: "Spec",
        source: "skills/engineering/to-spec",
        initial_prompt: "Escribe la spec del proyecto a partir de sus documentos y guárdala como documento.",
        body: include_str!("../../roles/spec.md"),
    },
    RoleDef {
        key: RoleKey::Tickets,
        title: "Tickets",
        source: "skills/engineering/to-tickets",
        initial_prompt: "Divide la spec del proyecto en tareas.",
        body: include_str!("../../roles/tickets.md"),
    },
    RoleDef {
        key: RoleKey::Implement,
        title: "Implementar",
        source: "skills/engineering/implement + skills/engineering/tdd",
        initial_prompt: "Implementa la siguiente tarea lista.",
        body: include_str!("../../roles/implement.md"),
    },
    RoleDef {
        key: RoleKey::Review,
        title: "Revisión",
        source: "skills/engineering/code-review",
        initial_prompt: "Revisa la siguiente tarea pendiente de revisión.",
        body: include_str!("../../roles/review.md"),
    },
    RoleDef {
        key: RoleKey::Pr,
        title: "PR",
        source: "skills/engineering/pr",
        initial_prompt: "Abre el PR con el trabajo hecho.",
        body: include_str!("../../roles/pr.md"),
    },
    RoleDef {
        key: RoleKey::Triage,
        title: "Triage",
        source: "skills/engineering/triage",
        initial_prompt: "Haz el triage de las tareas en backlog.",
        body: include_str!("../../roles/triage.md"),
    },
];

pub fn role_def(key: RoleKey) -> &'static RoleDef {
    ROLES
        .iter()
        .find(|r| r.key == key)
        .expect("todos los roles están en ROLES")
}

/// Prompt de sistema de una sesión: las reglas comunes y, después, las instrucciones del rol.
pub fn compose_system_prompt(body: &str) -> String {
    format!("{}\n\n{body}", COMMON_RULES.trim_end())
}

/// Máximo de caracteres de unas instrucciones editadas.
pub const MAX_ROLE_CHARS: usize = 100_000;

/// Recorta las instrucciones editadas; vacías o de más de 100 000 caracteres es un error.
pub fn clean_role_body(raw: &str) -> CoreResult<String> {
    let body = raw.trim();
    if body.is_empty() {
        return Err(CoreError::Validation(
            "las instrucciones del rol no pueden estar vacías".into(),
        ));
    }
    if body.chars().count() > MAX_ROLE_CHARS {
        return Err(CoreError::Validation(format!(
            "las instrucciones del rol son demasiado largas (máx. {MAX_ROLE_CHARS} caracteres)"
        )));
    }
    Ok(body.to_string())
}

/// Un rol tal como lo ve un proyecto (para la UI).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleView {
    pub key: RoleKey,
    pub title: String,
    pub source: String,
    pub initial_prompt: String,
    /// Las del proyecto si las editó; si no, las del catálogo.
    pub body: String,
    pub customized: bool,
}

/// Instrucciones de un rol editadas en un proyecto.
#[derive(Debug, Clone, PartialEq)]
pub struct RolePrompt {
    pub project_id: ProjectId,
    pub role: RoleKey,
    pub body: String,
    pub updated_at: DateTime<Utc>,
}
```

Run: `cargo test -p orchestator-core domain::roles`
Expected: PASS.

- [ ] **Step 4: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/roles/common.md crates/core/roles/interview.md crates/core/roles/research.md crates/core/roles/spec.md crates/core/roles/tickets.md crates/core/roles/implement.md crates/core/roles/review.md crates/core/roles/pr.md crates/core/roles/triage.md crates/core/roles/LICENSE-mattpocock-skills.md crates/core/src/domain/roles.rs crates/core/src/domain/mod.rs
git commit -m "feat(core): catálogo de roles adaptados de mattpocock/skills

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Rol en pasos y sesiones, plantilla de 8 pasos y migración 012

**Files:**
- Modify: `crates/core/src/domain/steps.rs`, `crates/core/src/domain/session.rs`
- Modify: `crates/core/src/services/step_service.rs`, `crates/core/src/services/repo_service.rs`, `crates/core/src/services/tracker_service.rs`, `crates/core/src/testing.rs` (solo tests)
- Create: `crates/adapter-sqlite/migrations/012_roles.sql`
- Modify: `crates/adapter-sqlite/src/db.rs`, `crates/adapter-sqlite/src/steps.rs`, `crates/adapter-sqlite/src/sessions.rs`
- Modify: `crates/adapter-sqlite/tests/steps.rs`, `crates/adapter-sqlite/tests/sessions.rs`, `crates/adapter-sqlite/tests/repos.rs`
- Modify: `app/src-tauri/src/commands.rs`, `app/src-tauri/src/state.rs`

**Interfaces:**
- Consumes: `RoleKey` y `role_def` (task 1).
- Produces:
  - `Step.role: Option<RoleKey>` y `Session.role: Option<RoleKey>` (`#[serde(default)]`).
  - `StepTemplate { key, title, role, depends_on }` y `DEFAULT_PIPELINE: [StepTemplate; 8]`.
  - `instantiate_pipeline(project_id, now) -> (Vec<Step>, Vec<StepDep>)`.
  - `StepService::create_default(&ProjectId) -> CoreResult<ProjectPipeline>` y `StepService::role_of(&StepId) -> CoreResult<Option<RoleKey>>`.
  - La tabla `role_prompts` (la usa la task 3) y `pub(crate) fn backfill_012` en `adapter-sqlite/src/steps.rs`.

- [ ] **Step 1: Tests del dominio que fallan**

En `crates/core/src/domain/steps.rs`, dentro de `mod tests`:
- Sustituye el helper `fn pipeline(setup_done: bool) …` por:

```rust
    fn pipeline() -> (Vec<Step>, Vec<StepDep>) {
        instantiate_pipeline(ProjectId::new(), now())
    }
```

- Sustituye todas las llamadas `pipeline(false)` por `pipeline()`.
- Sustituye `template_is_a_linear_chain_of_nine_claude_steps` por:

```rust
    #[test]
    fn template_is_a_linear_chain_of_eight_claude_steps_with_roles() {
        let (steps, deps) = pipeline();
        let got: Vec<(&str, Option<RoleKey>)> =
            steps.iter().map(|s| (s.key.as_str(), s.role)).collect();
        assert_eq!(
            got,
            [
                ("grill", Some(RoleKey::Interview)),
                ("research", Some(RoleKey::Research)),
                ("spec", Some(RoleKey::Spec)),
                ("tickets", Some(RoleKey::Tickets)),
                ("implement", Some(RoleKey::Implement)),
                ("code_review", Some(RoleKey::Review)),
                ("pr", Some(RoleKey::Pr)),
                ("verify", Some(RoleKey::Triage)),
            ]
        );
        assert!(
            steps
                .iter()
                .enumerate()
                .all(|(i, s)| s.position == i as i64)
        );
        assert!(
            steps
                .iter()
                .all(|s| s.agent_id == "claude-code" && s.status == StepStatus::Pending)
        );
        for s in &steps {
            assert_eq!(s.prompt, role_def(s.role.unwrap()).initial_prompt);
        }
        assert_eq!(deps.len(), 7);
        for (i, d) in deps.iter().enumerate() {
            assert_eq!((d.step_id, d.depends_on), (steps[i + 1].id, steps[i].id));
        }
    }
```

- Borra el test `setup_done_marks_only_the_setup_step`.
- Sustituye `done_and_skipped_dependencies_unblock` por:

```rust
    #[test]
    fn done_and_skipped_dependencies_unblock() {
        let (mut steps, deps) = pipeline();
        let second = steps[1].id;
        assert_eq!(blocked_by(second, &deps, &steps), vec![steps[0].id]);
        steps[0].status = StepStatus::Done;
        assert!(blocked_by(second, &deps, &steps).is_empty());
        steps[0].status = StepStatus::Skipped;
        assert!(blocked_by(second, &deps, &steps).is_empty());
        steps[0].status = StepStatus::Review;
        assert_eq!(blocked_by(second, &deps, &steps).len(), 1);
        assert!(blocked_by(steps[0].id, &deps, &steps).is_empty());
    }
```

Run: `cargo test -p orchestator-core domain::steps`
Expected: FAIL (`instantiate_pipeline` todavía recibe `setup_done` y `Step` no tiene `role`).

- [ ] **Step 2: Dominio**

En `crates/core/src/domain/steps.rs`:
- La primera línea del módulo pasa a `//! Pasos del pipeline: un agente que arranca con un rol y un prompt inicial, y que`; la segunda sigue igual.
- El import pasa a `use crate::domain::{ProjectId, RepoId, RoleKey, SessionId, StepId, role_def};`.
- Al final de `pub struct Step`, tras `repo_id`:

```rust
    /// Rol con el que se lanza; None = solo el prompt inicial.
    #[serde(default)]
    pub role: Option<RoleKey>,
```

- Sustituye `pub struct StepTemplate`, `DEFAULT_PIPELINE` e `instantiate_pipeline` (de `pub struct StepTemplate {` hasta el final de `instantiate_pipeline`) por:

```rust
pub struct StepTemplate {
    pub key: &'static str,
    pub title: &'static str,
    pub role: RoleKey,
    pub depends_on: &'static [&'static str],
}

/// Agente de todos los pasos de la plantilla.
pub const PIPELINE_AGENT: &str = "claude-code";

pub const DEFAULT_PIPELINE: [StepTemplate; 8] = [
    StepTemplate {
        key: "grill",
        title: "Inicio",
        role: RoleKey::Interview,
        depends_on: &[],
    },
    StepTemplate {
        key: "research",
        title: "Elegir herramientas",
        role: RoleKey::Research,
        depends_on: &["grill"],
    },
    StepTemplate {
        key: "spec",
        title: "Spec",
        role: RoleKey::Spec,
        depends_on: &["research"],
    },
    StepTemplate {
        key: "tickets",
        title: "Tickets",
        role: RoleKey::Tickets,
        depends_on: &["spec"],
    },
    StepTemplate {
        key: "implement",
        title: "Implementación",
        role: RoleKey::Implement,
        depends_on: &["tickets"],
    },
    StepTemplate {
        key: "code_review",
        title: "Test y revisión",
        role: RoleKey::Review,
        depends_on: &["implement"],
    },
    StepTemplate {
        key: "pr",
        title: "Despliegue",
        role: RoleKey::Pr,
        depends_on: &["code_review"],
    },
    StepTemplate {
        key: "verify",
        title: "Verificación",
        role: RoleKey::Triage,
        depends_on: &["pr"],
    },
];

/// Copia la plantilla para un proyecto: cada paso con su rol y el prompt inicial de ese rol.
pub fn instantiate_pipeline(project_id: ProjectId, now: DateTime<Utc>) -> (Vec<Step>, Vec<StepDep>) {
    let steps: Vec<Step> = DEFAULT_PIPELINE
        .iter()
        .enumerate()
        .map(|(i, t)| Step {
            id: StepId::new(),
            project_id,
            key: t.key.into(),
            title: t.title.into(),
            prompt: role_def(t.role).initial_prompt.into(),
            agent_id: PIPELINE_AGENT.into(),
            status: StepStatus::Pending,
            position: i as i64,
            last_session_id: None,
            updated_at: now,
            repo_id: None,
            role: Some(t.role),
        })
        .collect();
    let id_of = |key: &str| {
        steps
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.id)
            .expect("dependencia que no está en la plantilla")
    };
    let deps = DEFAULT_PIPELINE
        .iter()
        .flat_map(|t| t.depends_on.iter().map(move |d| (t.key, *d)))
        .map(|(key, dep)| StepDep {
            step_id: id_of(key),
            depends_on: id_of(dep),
        })
        .collect();
    (steps, deps)
}
```

En `crates/core/src/domain/session.rs`:
- El import pasa a `use crate::domain::{ProjectId, RepoId, RoleKey, SessionId, StepId};`.
- Al final de `pub struct Session`, tras `all_repos`:

```rust
    /// Rol con el que se lanzó (pasos del pipeline).
    #[serde(default)]
    pub role: Option<RoleKey>,
```

- En `Session::start`, tras `all_repos: false,`, añade `role: None,`.

Run: `cargo test -p orchestator-core domain::steps`
Expected: PASS. (El resto del crate aún no compila: lo arreglan los steps 3 y 4.)

- [ ] **Step 3: `StepService`**

En `crates/core/src/services/step_service.rs`:
- Añade `RoleKey` al `use crate::domain::{…}` de la cabecera.
- `create_default` pierde el parámetro `setup_done`:

```rust
    pub fn create_default(&self, project_id: &ProjectId) -> CoreResult<ProjectPipeline> {
```

  y su llamada pasa a `let (steps, deps) = instantiate_pipeline(*project_id, self.deps.clock.now());`.
- Tras `prepare_launch`, añade:

```rust
    /// Rol del paso; `session_start` lo usa para lanzar con sus instrucciones.
    pub fn role_of(&self, id: &StepId) -> CoreResult<Option<RoleKey>> {
        Ok(self.step(id)?.role)
    }
```

En `mod tests` del mismo archivo:
- El import de dominio pasa a `use crate::domain::{NewProject, Project, RoleKey, StepStatus, role_def};`.
- Sustituye todas las llamadas `create_default(&f.pid, false)` y `create_default(&f.pid, true)` por `create_default(&f.pid)`, y `create_default(&ProjectId::new(), false)` por `create_default(&ProjectId::new())`.
- En `create_default_once_per_project`, `assert_eq!(p.steps.len(), 9);` pasa a `assert_eq!(p.steps.len(), 8);`.
- Sustituye `setup_done_unblocks_the_second_step` por:

```rust
    #[test]
    fn the_first_step_launches_with_its_role() {
        let f = fx();
        let p = f.svc.create_default(&f.pid).unwrap();
        let first = p.steps[0].step.id;
        assert!(p.steps[0].blocked_by.is_empty());
        let plan = f.svc.prepare_launch(&first).unwrap();
        assert_eq!(
            (plan.agent_id.as_str(), plan.prompt.as_str(), plan.step_id),
            (
                "claude-code",
                role_def(RoleKey::Interview).initial_prompt,
                first
            )
        );
        assert_eq!(
            f.status(0),
            StepStatus::Pending,
            "preparar no cambia el estado"
        );
        assert_eq!(f.svc.role_of(&first).unwrap(), Some(RoleKey::Interview));
        assert!(matches!(
            f.svc.role_of(&StepId::new()),
            Err(CoreError::NotFound(_))
        ));
    }
```

- En `launching_a_blocked_step_names_its_blockers`, `validation("bloqueado por: Configurar repo")` pasa a `validation("bloqueado por: Inicio")`.
- Sustituye `skip_unblocks_and_unskip_restores` por:

```rust
    #[test]
    fn skip_unblocks_and_unskip_restores() {
        let f = fx();
        let p = f.svc.create_default(&f.pid).unwrap();
        let grill = p.steps[0].step.id;
        f.svc.skip(&grill).unwrap();
        assert!(f.steps()[1].blocked_by.is_empty());
        assert_eq!(
            f.err(f.svc.prepare_launch(&grill)),
            validation("el paso está saltado")
        );
        f.svc.unskip(&grill).unwrap();
        assert_eq!(f.status(0), StepStatus::Pending);
        assert_eq!(f.steps()[1].blocked_by, vec![grill]);
        assert_eq!(
            f.err(f.svc.mark_done(&grill)),
            validation("solo se puede marcar como hecho un paso por revisar")
        );
    }
```

- [ ] **Step 4: Otros usos de la plantilla en `core`**

- `crates/core/src/services/repo_service.rs` (test con `instantiate_pipeline`): `instantiate_pipeline(f.project.id, false, now)` pasa a `instantiate_pipeline(f.project.id, now)`.
- `crates/core/src/services/tracker_service.rs`, test `context_names_the_step`: `instantiate_pipeline(f.project.id, false, Utc::now())` pasa a `instantiate_pipeline(f.project.id, Utc::now())`, y `step_id: Some(steps[3].id),` pasa a `step_id: Some(steps[2].id),` (sin `setup`, "Spec" es el tercero).
- `crates/core/src/testing.rs`, módulo `step_store_tests`: `instantiate_pipeline(a, false, now)` y `instantiate_pipeline(b, false, now)` pasan a `instantiate_pipeline(a, now)` e `instantiate_pipeline(b, now)`, y `assert_eq!(repo.list(&a).unwrap().len(), 9);` pasa a `8`.

Run: `cargo test -p orchestator-core`
Expected: PASS.

- [ ] **Step 5: Tests de SQLite que fallan**

En `crates/adapter-sqlite/tests/repos.rs`, renombra el test de versión:

```rust
#[test]
fn migration_012_is_the_latest() {
    assert_eq!(latest_version(), 12);
}
```

En `crates/adapter-sqlite/tests/steps.rs`:
- El import de dominio pasa a `use orchestator_core::domain::{NewProject, Project, ProjectId, RoleKey, Session, SessionId, StepStatus, instantiate_pipeline, role_def};` y el de `orchestator_sqlite` gana `migrate_to`.
- Sustituye todas las llamadas `instantiate_pipeline(pid, true, now())` y `instantiate_pipeline(pid, false, now())` por `instantiate_pipeline(pid, now())`.
- En `pipeline_round_trips_in_order_with_its_deps`, `assert_eq!(repo.deps(&pid).unwrap().len(), 8);` pasa a `7` y `StepStatus::Done` pasa a `StepStatus::Pending`.
- En `a_second_pipeline_for_the_same_project_fails_atomically`, `assert_eq!(repo.list(&pid).unwrap().len(), 9);` pasa a `8`.
- Añade al final:

```rust
#[test]
fn step_role_roundtrips_and_can_be_cleared() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    assert_eq!(
        repo.get(&steps[2].id).unwrap().unwrap().role,
        Some(RoleKey::Spec)
    );
    let mut s = steps[2].clone();
    s.role = None;
    repo.update(&s).unwrap();
    assert_eq!(repo.get(&s.id).unwrap().unwrap().role, None);
}

#[test]
fn migration_012_turns_an_8a_pipeline_into_roles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    let p = "11111111-1111-4111-8111-111111111111";
    let setup = "a1111111-1111-4111-8111-111111111111";
    let grill = "a2222222-2222-4222-8222-222222222222";
    let spec = "a3333333-3333-4333-8333-333333333333";
    let session = "b1111111-1111-4111-8111-111111111111";
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        migrate_to(&mut conn, 11).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO projects (id, name, default_agent, tags, created_at, archived) \
             VALUES ('{p}', 'BE', 'shell', '[]', 0, 0);
             INSERT INTO steps (id, project_id, key, title, prompt, agent_id, status, position, updated_at) VALUES
               ('{setup}', '{p}', 'setup', 'Configurar repo', '/setup-matt-pocock-skills', 'claude-code', 'done', 0, 0),
               ('{grill}', '{p}', 'grill', 'Inicio', '/grill-with-docs', 'claude-code', 'pending', 1, 0),
               ('{spec}', '{p}', 'spec', 'Spec', '/to-spec login', 'claude-code', 'pending', 3, 0);
             INSERT INTO step_deps (step_id, depends_on) VALUES ('{grill}', '{setup}'), ('{spec}', '{grill}');
             INSERT INTO sessions (id, project_id, agent_id, started_at, step_id) \
             VALUES ('{session}', '{p}', 'claude-code', 0, '{setup}');"
        ))
        .unwrap();
    }
    let db = Db::open(&path).unwrap();
    let steps = SqliteStepRepo::new(db.clone());
    let pid: ProjectId = p.parse().unwrap();
    let list = steps.list(&pid).unwrap();
    let got: Vec<(&str, i64, Option<RoleKey>, &str)> = list
        .iter()
        .map(|s| (s.key.as_str(), s.position, s.role, s.prompt.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            (
                "grill",
                0,
                Some(RoleKey::Interview),
                role_def(RoleKey::Interview).initial_prompt
            ),
            ("spec", 2, Some(RoleKey::Spec), "/to-spec login"),
        ]
    );
    // `grill` ya no depende del paso borrado; `spec` sigue dependiendo de `grill`.
    let deps = steps.deps(&pid).unwrap();
    assert_eq!(deps.len(), 1);
    assert_eq!(
        (deps[0].step_id.to_string(), deps[0].depends_on.to_string()),
        (spec.to_string(), grill.to_string())
    );
    let s = SqliteSessionRepo::new(db)
        .find(&session.parse().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!((s.step_id, s.role), (None, None));
}
```

En `crates/adapter-sqlite/tests/sessions.rs`:
- El import de dominio gana `RoleKey`.
- Añade al final:

```rust
#[test]
fn role_roundtrips() {
    let (repo, p) = setup();
    let mut s = session(&p, 0, 0, 0);
    s.role = Some(RoleKey::Review);
    repo.insert(&s).unwrap();
    assert_eq!(
        repo.find(&s.id).unwrap().unwrap().role,
        Some(RoleKey::Review)
    );
    let plain = session(&p, 5, 0, 0);
    repo.insert(&plain).unwrap();
    assert_eq!(repo.find(&plain.id).unwrap().unwrap().role, None);
}
```

Run: `cargo test -p orchestator-sqlite`
Expected: FAIL (no compila: falta `role` en las filas y la migración 012).

- [ ] **Step 6: Migración 012 y columnas**

Crea `crates/adapter-sqlite/migrations/012_roles.sql`:

```sql
ALTER TABLE steps ADD COLUMN role TEXT;
ALTER TABLE sessions ADD COLUMN role TEXT;

CREATE TABLE role_prompts (
    project_id TEXT NOT NULL REFERENCES projects(id),
    role       TEXT NOT NULL,
    body       TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, role)
);
```

En `crates/adapter-sqlite/src/db.rs`, añade al final de `MIGRATIONS`:

```rust
    Migration::Rust(
        include_str!("../migrations/012_roles.sql"),
        crate::steps::backfill_012,
    ),
```

En `crates/adapter-sqlite/src/steps.rs`:
- Imports: `use orchestator_core::domain::{ProjectId, RoleKey, Step, StepDep, StepId, role_def};` y `use rusqlite::{OptionalExtension, Row, Transaction, params};`.
- `COLS` pasa a:

```rust
const COLS: &str = "id, project_id, key, title, prompt, agent_id, status, position, last_session_id, updated_at, repo_id, role";
```

- En `row_to_step`, tras `let repo: Option<String> = r.get(10)?;` añade `let role: Option<String> = r.get(11)?;`, y tras `repo_id: …` añade `role: role.map(|s| parse(11, s)).transpose()?,`.
- En `insert_pipeline`, el `VALUES` pasa a `(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)` y, tras `s.repo_id.map(|id| id.to_string())`, se añade el parámetro `s.role.map(|r| r.as_str())` (con la coma en la línea anterior).
- En `update`, el SQL pasa a:

```rust
                "UPDATE steps SET title = ?2, prompt = ?3, agent_id = ?4, status = ?5, \
                 position = ?6, last_session_id = ?7, updated_at = ?8, repo_id = ?9, role = ?10 \
                 WHERE id = ?1",
```

  y tras `s.repo_id.map(|id| id.to_string())` se añade el mismo parámetro.
- Al final del archivo:

```rust
/// Pasos de la plantilla del 8a: `key`, rol que reciben y el `/comando` con el que nacieron.
const STEPS_8A: [(&str, RoleKey, &str); 8] = [
    ("grill", RoleKey::Interview, "/grill-with-docs"),
    ("research", RoleKey::Research, "/research"),
    ("spec", RoleKey::Spec, "/to-spec"),
    ("tickets", RoleKey::Tickets, "/to-tickets"),
    ("implement", RoleKey::Implement, "/implement"),
    ("code_review", RoleKey::Review, "/code-review"),
    ("pr", RoleKey::Pr, "/pr"),
    ("verify", RoleKey::Triage, "/triage"),
];

/// Migración 012: los pasos del 8a pasan a roles (el `/comando` sin editar se cambia por el
/// prompt inicial del rol) y desaparece el paso `setup`.
pub(crate) fn backfill_012(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    for (key, role, command) in STEPS_8A {
        tx.execute(
            "UPDATE steps SET role = ?2 WHERE key = ?1",
            params![key, role.as_str()],
        )?;
        tx.execute(
            "UPDATE steps SET prompt = ?3 WHERE key = ?1 AND prompt = ?2",
            params![key, command, role_def(role).initial_prompt],
        )?;
    }
    let setups: Vec<(String, String, i64)> = {
        let mut stmt = tx.prepare("SELECT id, project_id, position FROM steps WHERE key = 'setup'")?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?
    };
    for (id, project_id, position) in setups {
        tx.execute("UPDATE sessions SET step_id = NULL WHERE step_id = ?1", [&id])?;
        tx.execute(
            "DELETE FROM step_deps WHERE step_id = ?1 OR depends_on = ?1",
            [&id],
        )?;
        tx.execute("DELETE FROM steps WHERE id = ?1", [&id])?;
        tx.execute(
            "UPDATE steps SET position = position - 1 WHERE project_id = ?1 AND position > ?2",
            params![project_id, position],
        )?;
    }
    Ok(())
}
```

En `crates/adapter-sqlite/src/sessions.rs`:
- `COLS` pasa a:

```rust
pub(crate) const COLS: &str = "id, project_id, agent_id, started_at, ended_at, total_secs, active_secs, exit_code, resumed_from, step_id, repo_id, all_repos, role";
```

- En `row_to_session`, tras `let repo: Option<String> = r.get(10)?;` añade `let role: Option<String> = r.get(12)?;`, y tras `all_repos: r.get(11)?,`:

```rust
        role: role
            .map(|s| s.parse().map_err(|e| conv_err(12, e)))
            .transpose()?,
```

- En `insert`, el `VALUES` pasa a `(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)` y, tras `s.all_repos`, se añade el parámetro `s.role.map(|r| r.as_str())` (con la coma en la línea anterior).

Run: `cargo test -p orchestator-sqlite`
Expected: PASS.

- [ ] **Step 7: La app sigue compilando**

En `app/src-tauri/src/commands.rs`, `steps_create_default` pasa a:

```rust
#[tauri::command]
pub fn steps_create_default(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<ProjectPipeline, String> {
    state.steps.create_default(&project_id).map_err(err)
}
```

En `app/src-tauri/src/state.rs`, test `init_creates_db_pricing_and_registers_agents`: `.create_default(&p.id, false)` pasa a `.create_default(&p.id)` y el `9` que le sigue pasa a `8`.

- [ ] **Step 8: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/domain/steps.rs crates/core/src/domain/session.rs crates/core/src/services/step_service.rs crates/core/src/services/repo_service.rs crates/core/src/services/tracker_service.rs crates/core/src/testing.rs crates/adapter-sqlite/migrations/012_roles.sql crates/adapter-sqlite/src/db.rs crates/adapter-sqlite/src/steps.rs crates/adapter-sqlite/src/sessions.rs crates/adapter-sqlite/tests/steps.rs crates/adapter-sqlite/tests/sessions.rs crates/adapter-sqlite/tests/repos.rs app/src-tauri/src/commands.rs app/src-tauri/src/state.rs
git commit -m "feat: pasos con rol, plantilla de 8 pasos sin setup y migración 012

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 3: `RoleService` e instrucciones por proyecto

**Files:**
- Create: `crates/core/src/ports/roles.rs`, `crates/core/src/services/role_service.rs`
- Modify: `crates/core/src/ports/mod.rs`, `crates/core/src/services/mod.rs`, `crates/core/src/testing.rs`
- Create: `crates/adapter-sqlite/src/role_prompts.rs`, `crates/adapter-sqlite/tests/role_prompts.rs`
- Modify: `crates/adapter-sqlite/src/lib.rs`

**Interfaces:**
- Consumes: `RoleKey`, `RolePrompt`, `RoleView`, `ROLES`, `role_def`, `clean_role_body` y `compose_system_prompt` (task 1); la tabla `role_prompts` (task 2).
- Produces:
  - `trait RolePromptRepo { get(&ProjectId, RoleKey) -> CoreResult<Option<RolePrompt>>, set(&RolePrompt) -> CoreResult<()>, delete(&ProjectId, RoleKey) -> CoreResult<()> }`.
  - `trait RoleSource: Send + Sync { system_prompt(&ProjectId, RoleKey) -> CoreResult<String> }`.
  - `RoleDeps { projects, prompts, clock }` y `RoleService` con `list`, `get`, `set_body(&ProjectId, RoleKey, &str)` y `reset`; implementa `RoleSource`.
  - `InMemoryRolePromptRepo` (testing) y `SqliteRolePromptRepo::new(Arc<Db>)`.

- [ ] **Step 1: Puertos y almacén en memoria**

Crea `crates/core/src/ports/roles.rs`:

```rust
use crate::CoreResult;
use crate::domain::{ProjectId, RoleKey, RolePrompt};

/// Instrucciones de los roles editadas por proyecto.
pub trait RolePromptRepo: Send + Sync {
    fn get(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<Option<RolePrompt>>;
    /// Crea o sustituye las del par (proyecto, rol).
    fn set(&self, prompt: &RolePrompt) -> CoreResult<()>;
    /// No falla si no existen.
    fn delete(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<()>;
}

/// De dónde saca `SessionService` el prompt de sistema de un rol.
pub trait RoleSource: Send + Sync {
    fn system_prompt(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<String>;
}
```

En `crates/core/src/ports/mod.rs` añade `mod roles;` (tras `mod repos;`) y `pub use roles::*;` (tras `pub use repos::*;`).

Al final de `crates/core/src/testing.rs`:

```rust
// ---------------------------------------------------------------- Roles

use crate::domain::{RoleKey, RolePrompt};
use crate::ports::RolePromptRepo;

#[derive(Default)]
pub struct InMemoryRolePromptRepo {
    items: Mutex<Vec<RolePrompt>>,
}

impl RolePromptRepo for InMemoryRolePromptRepo {
    fn get(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<Option<RolePrompt>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.project_id == *project_id && p.role == role)
            .cloned())
    }
    fn set(&self, prompt: &RolePrompt) -> CoreResult<()> {
        let mut items = self.items.lock().unwrap();
        items.retain(|p| !(p.project_id == prompt.project_id && p.role == prompt.role));
        items.push(prompt.clone());
        Ok(())
    }
    fn delete(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<()> {
        self.items
            .lock()
            .unwrap()
            .retain(|p| !(p.project_id == *project_id && p.role == role));
        Ok(())
    }
}
```

- [ ] **Step 2: Tests de `RoleService` que fallan**

Crea `crates/core/src/services/role_service.rs` solo con los tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{COMMON_RULES, NewProject, Project};
    use crate::testing::{FakeClock, InMemoryProjectRepo, InMemoryRolePromptRepo};
    use chrono::{DateTime, Utc};

    struct Fx {
        svc: RoleService,
        pid: ProjectId,
        other: ProjectId,
    }

    fn fx() -> Fx {
        let now: DateTime<Utc> = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let projects = Arc::new(InMemoryProjectRepo::default());
        let new = |name: &str| {
            Project::create(
                NewProject {
                    name: name.into(),
                    path: std::env::temp_dir(),
                    default_agent: "shell".into(),
                    tags: vec![],
                },
                now,
            )
            .unwrap()
        };
        let (p, q) = (new("Demo"), new("Otro"));
        projects.insert(&p).unwrap();
        projects.insert(&q).unwrap();
        Fx {
            svc: RoleService::new(RoleDeps {
                projects,
                prompts: Arc::new(InMemoryRolePromptRepo::default()),
                clock: Arc::new(FakeClock::new(now)),
            }),
            pid: p.id,
            other: q.id,
        }
    }

    #[test]
    fn defaults_come_from_the_catalog() {
        let f = fx();
        let list = f.svc.list(&f.pid).unwrap();
        assert_eq!(list.len(), 8);
        for (view, def) in list.iter().zip(ROLES.iter()) {
            assert_eq!((view.key, view.title.as_str()), (def.key, def.title));
            assert_eq!(view.body, def.body);
            assert_eq!(view.initial_prompt, def.initial_prompt);
            assert!(!view.customized);
        }
        assert!(matches!(
            f.svc.list(&ProjectId::new()),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn set_body_overrides_per_project_and_reset_restores() {
        let f = fx();
        let v = f
            .svc
            .set_body(&f.pid, RoleKey::Spec, "  Nuevo texto  ")
            .unwrap();
        assert_eq!((v.body.as_str(), v.customized), ("Nuevo texto", true));
        assert_eq!(f.svc.get(&f.pid, RoleKey::Spec).unwrap(), v);
        let customized: Vec<RoleKey> = f
            .svc
            .list(&f.pid)
            .unwrap()
            .into_iter()
            .filter(|r| r.customized)
            .map(|r| r.key)
            .collect();
        assert_eq!(customized, vec![RoleKey::Spec]);
        assert!(!f.svc.get(&f.other, RoleKey::Spec).unwrap().customized);
        let back = f.svc.reset(&f.pid, RoleKey::Spec).unwrap();
        assert_eq!(
            (back.body.as_str(), back.customized),
            (role_def(RoleKey::Spec).body, false)
        );
        assert!(f.svc.reset(&f.pid, RoleKey::Spec).is_ok());
    }

    #[test]
    fn set_body_validates() {
        let f = fx();
        assert_eq!(
            f.svc.set_body(&f.pid, RoleKey::Pr, " \n "),
            Err(CoreError::Validation(
                "las instrucciones del rol no pueden estar vacías".into()
            ))
        );
        assert!(matches!(
            f.svc.set_body(&ProjectId::new(), RoleKey::Pr, "x"),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn the_system_prompt_is_the_common_rules_plus_the_body() {
        let f = fx();
        assert_eq!(
            f.svc.system_prompt(&f.pid, RoleKey::Triage).unwrap(),
            compose_system_prompt(role_def(RoleKey::Triage).body)
        );
        f.svc.set_body(&f.pid, RoleKey::Triage, "Mío").unwrap();
        let p = f.svc.system_prompt(&f.pid, RoleKey::Triage).unwrap();
        assert!(p.starts_with(COMMON_RULES.trim_end()) && p.ends_with("\n\nMío"));
    }
}
```

En `crates/core/src/services/mod.rs` añade `mod role_service;` (tras `mod repo_service;`) y `pub use role_service::*;` (tras `pub use repo_service::*;`).

Run: `cargo test -p orchestator-core role_service`
Expected: FAIL (no existen `RoleService` ni `RoleDeps`).

- [ ] **Step 3: `RoleService`**

Encima de los tests de `role_service.rs`:

```rust
//! Instrucciones de los roles por proyecto: las del catálogo o las que editó el usuario.
use std::sync::Arc;

use crate::domain::{
    ProjectId, ROLES, RoleDef, RoleKey, RolePrompt, RoleView, clean_role_body,
    compose_system_prompt, role_def,
};
use crate::ports::{Clock, ProjectRepo, RolePromptRepo, RoleSource};
use crate::{CoreError, CoreResult};

pub struct RoleDeps {
    pub projects: Arc<dyn ProjectRepo>,
    pub prompts: Arc<dyn RolePromptRepo>,
    pub clock: Arc<dyn Clock>,
}

pub struct RoleService {
    deps: RoleDeps,
}

impl RoleService {
    pub fn new(deps: RoleDeps) -> Self {
        Self { deps }
    }

    fn ensure_project(&self, id: &ProjectId) -> CoreResult<()> {
        self.deps
            .projects
            .get(id)?
            .map(|_| ())
            .ok_or_else(|| CoreError::NotFound(format!("proyecto {id}")))
    }

    fn view(&self, project_id: &ProjectId, def: &RoleDef) -> CoreResult<RoleView> {
        let custom = self.deps.prompts.get(project_id, def.key)?;
        Ok(RoleView {
            key: def.key,
            title: def.title.into(),
            source: def.source.into(),
            initial_prompt: def.initial_prompt.into(),
            customized: custom.is_some(),
            body: custom.map_or_else(|| def.body.to_string(), |c| c.body),
        })
    }

    /// Los 8 roles, en el orden del catálogo.
    pub fn list(&self, project_id: &ProjectId) -> CoreResult<Vec<RoleView>> {
        self.ensure_project(project_id)?;
        ROLES.iter().map(|d| self.view(project_id, d)).collect()
    }

    pub fn get(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<RoleView> {
        self.ensure_project(project_id)?;
        self.view(project_id, role_def(role))
    }

    pub fn set_body(&self, project_id: &ProjectId, role: RoleKey, body: &str) -> CoreResult<RoleView> {
        self.ensure_project(project_id)?;
        let body = clean_role_body(body)?;
        self.deps.prompts.set(&RolePrompt {
            project_id: *project_id,
            role,
            body,
            updated_at: self.deps.clock.now(),
        })?;
        self.view(project_id, role_def(role))
    }

    /// Vuelve a las instrucciones del catálogo.
    pub fn reset(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<RoleView> {
        self.ensure_project(project_id)?;
        self.deps.prompts.delete(project_id, role)?;
        self.view(project_id, role_def(role))
    }
}

impl RoleSource for RoleService {
    fn system_prompt(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<String> {
        Ok(compose_system_prompt(&self.get(project_id, role)?.body))
    }
}
```

Run: `cargo test -p orchestator-core role_service`
Expected: PASS.

- [ ] **Step 4: `SqliteRolePromptRepo` con su test**

Crea `crates/adapter-sqlite/tests/role_prompts.rs`:

```rust
use chrono::{Duration, SubsecRound, Utc};
use orchestator_core::domain::{NewProject, Project, RoleKey, RolePrompt};
use orchestator_core::ports::{ProjectRepo, RolePromptRepo};
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteRolePromptRepo};

#[test]
fn set_upserts_get_reads_and_delete_is_idempotent() {
    let db = Db::open_in_memory().unwrap();
    let now = Utc::now().trunc_subsecs(3);
    let p = Project::create(
        NewProject {
            name: "P".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        now,
    )
    .unwrap();
    SqliteProjectRepo::new(db.clone()).insert(&p).unwrap();
    let repo = SqliteRolePromptRepo::new(db);
    assert_eq!(repo.get(&p.id, RoleKey::Spec).unwrap(), None);
    let mut rp = RolePrompt {
        project_id: p.id,
        role: RoleKey::Spec,
        body: "v1".into(),
        updated_at: now,
    };
    repo.set(&rp).unwrap();
    assert_eq!(repo.get(&p.id, RoleKey::Spec).unwrap(), Some(rp.clone()));
    rp.body = "v2".into();
    rp.updated_at = now + Duration::seconds(5);
    repo.set(&rp).unwrap();
    assert_eq!(repo.get(&p.id, RoleKey::Spec).unwrap(), Some(rp.clone()));
    assert_eq!(repo.get(&p.id, RoleKey::Tickets).unwrap(), None);
    repo.delete(&p.id, RoleKey::Spec).unwrap();
    assert_eq!(repo.get(&p.id, RoleKey::Spec).unwrap(), None);
    repo.delete(&p.id, RoleKey::Spec).unwrap();
}
```

Run: `cargo test -p orchestator-sqlite --test role_prompts`
Expected: FAIL (no existe `SqliteRolePromptRepo`).

Crea `crates/adapter-sqlite/src/role_prompts.rs`:

```rust
use std::sync::Arc;

use orchestator_core::CoreResult;
use orchestator_core::domain::{ProjectId, RoleKey, RolePrompt};
use orchestator_core::ports::RolePromptRepo;
use rusqlite::{OptionalExtension, params};

use crate::db::{Db, storage};
use crate::time::{from_ms, to_ms};

pub struct SqliteRolePromptRepo {
    db: Arc<Db>,
}

impl SqliteRolePromptRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

impl RolePromptRepo for SqliteRolePromptRepo {
    fn get(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<Option<RolePrompt>> {
        self.db
            .conn()
            .query_row(
                "SELECT body, updated_at FROM role_prompts WHERE project_id = ?1 AND role = ?2",
                params![project_id.to_string(), role.as_str()],
                |r| {
                    Ok(RolePrompt {
                        project_id: *project_id,
                        role,
                        body: r.get(0)?,
                        updated_at: from_ms(r.get(1)?),
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn set(&self, prompt: &RolePrompt) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "INSERT INTO role_prompts (project_id, role, body, updated_at) \
                 VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (project_id, role) DO UPDATE SET \
                 body = excluded.body, updated_at = excluded.updated_at",
                params![
                    prompt.project_id.to_string(),
                    prompt.role.as_str(),
                    prompt.body,
                    to_ms(prompt.updated_at)
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    fn delete(&self, project_id: &ProjectId, role: RoleKey) -> CoreResult<()> {
        self.db
            .conn()
            .execute(
                "DELETE FROM role_prompts WHERE project_id = ?1 AND role = ?2",
                params![project_id.to_string(), role.as_str()],
            )
            .map_err(storage)?;
        Ok(())
    }
}
```

En `crates/adapter-sqlite/src/lib.rs` añade `mod role_prompts;` (tras `mod repos;`) y `pub use role_prompts::SqliteRolePromptRepo;` (tras `pub use repos::SqliteRepoRepo;`).

Run: `cargo test -p orchestator-sqlite --test role_prompts`
Expected: PASS.

- [ ] **Step 5: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/ports/roles.rs crates/core/src/ports/mod.rs crates/core/src/services/role_service.rs crates/core/src/services/mod.rs crates/core/src/testing.rs crates/adapter-sqlite/src/role_prompts.rs crates/adapter-sqlite/src/lib.rs crates/adapter-sqlite/tests/role_prompts.rs
git commit -m "feat(core): instrucciones de los roles editables por proyecto (RoleService)

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 4: Las sesiones se lanzan con su rol

**Files:**
- Modify: `crates/core/src/ports/agent.rs`, `crates/core/src/services/session_service.rs`, `crates/core/src/testing.rs`
- Modify: `crates/agent-generic/src/lib.rs`, `crates/agent-claude-code/src/agent.rs` (solo el `LaunchCtx` de sus tests)
- Modify: `app/src-tauri/src/state.rs`, `app/src-tauri/src/commands.rs`

**Interfaces:**
- Consumes: `RoleSource` y `RoleService` (task 3), `Session.role` (task 2), `SqliteRolePromptRepo` (task 3).
- Produces:
  - `LaunchCtx.system_prompt: Option<String>` y `AgentAdapter::supports_roles() -> bool` (false por defecto).
  - `SessionDeps.roles: Arc<dyn RoleSource>` y `LaunchOptions.role: Option<RoleKey>`.
  - En `testing.rs`: `StaticAgent::with_roles()` (añade `--role <texto>`) y `FakeRoleSource` (texto `rol:<key>`).
  - `AppState.roles: Arc<RoleService>`.

- [ ] **Step 1: Puerto del agente y fakes**

En `crates/core/src/ports/agent.rs`:
- Al final de `LaunchCtx`:

```rust
    /// Prompt de sistema del rol (solo si el agente admite roles).
    pub system_prompt: Option<String>,
```

- En `trait AgentAdapter`, tras `supports_tools`:

```rust
    /// Si sabe recibir el prompt de sistema de un rol (`ctx.system_prompt`).
    fn supports_roles(&self) -> bool {
        false
    }
```

- En los tests de `crates/agent-generic/src/lib.rs` (`fn ctx`) y de `crates/agent-claude-code/src/agent.rs` (`fn ctx_for`), añade `system_prompt: None,` al `LaunchCtx`, tras `tools: None,`.

En `crates/core/src/testing.rs`:
- `StaticAgent` gana el campo `roles: bool` (en `new`: `roles: false,`) y el método:

```rust
    /// Admite roles: el prompt de sistema llega como `--role <texto>`.
    pub fn with_roles(mut self) -> Self {
        self.roles = true;
        self
    }
```

- Su comentario de cabecera pasa a `` `[--add-dir <d>]… [--mcp <token>] [--role <texto>] --session <id> [--resume <prev>] [--prompt <p>]` ``.
- En `command`, tras el bloque de `ctx.tools`:

```rust
        if let Some(p) = &ctx.system_prompt {
            args.extend(["--role".to_string(), p.clone()]);
        }
```

- En el `impl AgentAdapter for StaticAgent`:

```rust
    fn supports_roles(&self) -> bool {
        self.roles
    }
```

- En la sección "Roles" del final (task 3), el import pasa a `use crate::ports::{RolePromptRepo, RoleSource};` y se añade:

```rust
/// Prompt de sistema predecible: `rol:<key>`.
#[derive(Default)]
pub struct FakeRoleSource;

impl RoleSource for FakeRoleSource {
    fn system_prompt(&self, _project_id: &ProjectId, role: RoleKey) -> CoreResult<String> {
        Ok(format!("rol:{}", role.as_str()))
    }
}
```

- [ ] **Step 2: Tests de `SessionService` que fallan**

En `crates/core/src/services/session_service.rs`, en `mod tests`:
- El import de dominio pasa a `use crate::domain::{NewProject, Project, RoleKey};`.
- En `fx()`:
  - El agente `mcp` pasa a `StaticAgent::new("mcp", "mcp-agent").with_tools(cleanups.clone()).with_roles()`.
  - Tras registrarlo, registra otro:

```rust
        agents
            .register(Arc::new(
                StaticAgent::new("rol", "rol-agent").resumable().with_roles(),
            ))
            .unwrap();
```

  - En su `SessionDeps { … }` añade `roles: Arc::new(FakeRoleSource),`.
- En el `SessionDeps` de `flush_does_not_resurrect_a_finished_session` añade `roles: Arc::new(FakeRoleSource),`.

Añade los tests:

```rust
    fn launch(f: &Fx, agent: &str, opts: LaunchOptions) -> CoreResult<Session> {
        f.svc
            .start_with(&f.project.id, Some(agent), opts, SIZE, f.sink.clone())
    }

    fn with_role(role: RoleKey) -> LaunchOptions {
        LaunchOptions {
            role: Some(role),
            ..Default::default()
        }
    }

    /// Valor de `--role` en el último lanzamiento.
    fn role_arg(f: &Fx) -> Option<String> {
        let args = f.pty.last().spec.args;
        args.iter()
            .position(|a| a == "--role")
            .map(|i| args[i + 1].clone())
    }

    #[test]
    fn a_role_reaches_the_agent_and_the_session() {
        let f = fx();
        let s = launch(&f, "rol", with_role(RoleKey::Spec)).unwrap();
        assert_eq!(s.role, Some(RoleKey::Spec));
        assert_eq!(f.repo.find(&s.id).unwrap().unwrap().role, Some(RoleKey::Spec));
        assert_eq!(role_arg(&f), Some("rol:spec".to_string()));
        launch(&f, "rol", LaunchOptions::default()).unwrap();
        assert_eq!(role_arg(&f), None);
    }

    #[test]
    fn continuing_reuses_the_original_role_without_initial_prompt() {
        let f = fx();
        let s = launch(
            &f,
            "rol",
            LaunchOptions {
                role: Some(RoleKey::Interview),
                prompt: Some("hola".into()),
                ..Default::default()
            },
        )
        .unwrap();
        f.svc.close(&s.id).unwrap();
        let again = launch(
            &f,
            "rol",
            LaunchOptions {
                resume_from: Some(s.id),
                role: Some(RoleKey::Pr),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(again.role, Some(RoleKey::Interview));
        assert_eq!(role_arg(&f), Some("rol:interview".to_string()));
        assert!(!f.pty.last().spec.args.contains(&"--prompt".to_string()));
    }

    #[test]
    fn an_agent_without_roles_rejects_a_role() {
        let f = fx();
        assert_eq!(
            launch(&f, "plain", with_role(RoleKey::Spec)).unwrap_err(),
            CoreError::Validation("el agente 'plain' no admite roles".into())
        );
    }

    #[test]
    fn role_and_tools_go_together_and_are_cleaned_up() {
        let f = fx();
        let s = launch(&f, "mcp", with_role(RoleKey::Review)).unwrap();
        assert!(f.pty.last().spec.args.contains(&"--mcp".to_string()));
        assert_eq!(role_arg(&f), Some("rol:review".to_string()));
        f.svc.close(&s.id).unwrap();
        assert_eq!(*f.cleanups.lock().unwrap(), vec![s.id]);
    }
```

Run: `cargo test -p orchestator-core session_service`
Expected: FAIL (no existen `SessionDeps.roles` ni `LaunchOptions.role`).

- [ ] **Step 3: Implementación en `SessionService`**

En `crates/core/src/services/session_service.rs`:
- El import de dominio gana `RoleKey` y el de puertos, `RoleSource`.
- En `SessionDeps`, tras `tool_server`:

```rust
    /// Instrucciones de los roles (prompt de sistema de los pasos).
    pub roles: Arc<dyn RoleSource>,
```

- Al final de `LaunchOptions`:

```rust
    /// Rol con el que se lanza. Se ignora al continuar (se usa el de la sesión original).
    pub role: Option<RoleKey>,
```

- Sustituye `release_tools` por:

```rust
    /// Revoca el token de la sesión y deja que el agente borre sus archivos (MCP y rol).
    fn release_runtime(&self, agent: &dyn AgentAdapter, id: &SessionId) {
        if agent.supports_tools()
            && let Some(server) = &self.deps.tool_server
        {
            server.revoke(id);
        }
        if agent.supports_tools() || agent.supports_roles() {
            agent.cleanup(*id);
        }
    }
```

  y cambia sus cuatro llamadas (`self.release_tools(` → `self.release_runtime(`).
- En `start_with`, justo antes de `let extra_dirs: Vec<PathBuf> = if all_repos {`:

```rust
        // Al continuar se usa el rol de la sesión original: Claude Code vuelve a generar
        // el prompt de sistema cuando compacta la conversación.
        let role = match resume_from {
            Some(id) => self.deps.sessions.find(&id)?.and_then(|s| s.role),
            None => opts.role,
        };
        if role.is_some() && !agent.supports_roles() {
            return Err(CoreError::Validation(format!(
                "el agente '{}' no admite roles",
                agent.id()
            )));
        }
        let system_prompt = role
            .map(|r| self.deps.roles.system_prompt(&project.id, r))
            .transpose()?;
```

- Tras `session.all_repos = all_repos;`, añade `session.role = role;`.
- En el `LaunchCtx { … }`, tras `tools,`, añade `system_prompt,`.

En `app/src-tauri/src/state.rs`:
- Imports: `RoleDeps` y `RoleService` en el `use orchestator_core::services::{…}` y `SqliteRolePromptRepo` en el de `orchestator_sqlite`.
- `AppState` gana `pub roles: Arc<RoleService>,` (tras `docs`).
- En `init`, junto a `doc_repo`: `let role_prompt_repo = Arc::new(SqliteRolePromptRepo::new(db.clone()));`.
- Tras construir `tracker` (antes de `McpServer::start`):

```rust
        let roles = Arc::new(RoleService::new(RoleDeps {
            projects: project_repo.clone(),
            prompts: role_prompt_repo,
            clock: clock.clone(),
        }));
```

- En `SessionDeps { … }`, tras `tool_server,`, añade `roles: roles.clone(),`.
- En el `Ok(Self { … })`, tras `docs,`, añade `roles,`.

En `app/src-tauri/src/commands.rs`, `session_start` construye `LaunchOptions` con todos sus campos: añade `role: None,` tras `repo_id,` (la task 6 lo cambia por el rol del paso).

Run: `cargo test -p orchestator-core && cargo test -p orchestator-app`
Expected: PASS.

- [ ] **Step 4: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/core/src/ports/agent.rs crates/core/src/services/session_service.rs crates/core/src/testing.rs crates/agent-generic/src/lib.rs crates/agent-claude-code/src/agent.rs app/src-tauri/src/state.rs app/src-tauri/src/commands.rs
git commit -m "feat(core): las sesiones se lanzan con el prompt de sistema de su rol

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 5: Claude Code recibe el rol con `--append-system-prompt-file`

**Files:**
- Modify: `crates/agent-claude-code/src/agent.rs`

**Interfaces:**
- Consumes: `LaunchCtx.system_prompt` y `supports_roles` (task 4).
- Produces: `supports_roles()` (`true` solo con `runtime_dir`); `command` escribe `<dir>/<session_id>.md` y añade `--append-system-prompt-file`; `cleanup` y `sweep_runtime_dir` borran también los `.md`.

- [ ] **Step 1: Tests que fallan**

En `mod tests` de `crates/agent-claude-code/src/agent.rs`:
- En `identity_and_resume_support`, añade `assert!(!a.supports_roles());`.
- En `without_runtime_dir_there_are_no_tools`, añade `assert!(!a.supports_roles());` tras `assert!(!a.supports_tools());`, `ctx.system_prompt = Some("rol".into());` tras `ctx.tools = Some(grant());` y, al final, `assert!(!spec.args.contains(&"--append-system-prompt-file".to_string()));`.
- Sustituye `sweep_removes_only_json_files` por:

```rust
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
```

- Añade:

```rust
    #[test]
    fn a_role_is_written_to_a_file_that_goes_before_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join("runtime");
        let a = agent(dir.path()).with_runtime_dir(runtime.clone());
        assert!(a.supports_roles());
        let mut ctx = ctx_for(dir.path());
        ctx.system_prompt = Some("Reglas\n\n# Rol: Spec".into());
        ctx.initial_prompt = Some("Escribe la spec.".into());
        let spec = a.command(&project_at(dir.path().to_path_buf()), &ctx).unwrap();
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
        let spec = a.command(&project_at(dir.path().to_path_buf()), &ctx).unwrap();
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
```

Run: `cargo test -p orchestator-agent-claude-code`
Expected: FAIL (no hay `--append-system-prompt-file`; `supports_roles` es `false`).

- [ ] **Step 2: Implementación**

En `crates/agent-claude-code/src/agent.rs`:
- El comentario del campo `runtime_dir` pasa a `/// Carpeta de los archivos de cada sesión (MCP y rol). Sin ella, no hay herramientas ni roles.` y el de `with_runtime_dir`, a `/// Carpeta donde escribir \`<sesión>.json\` (MCP) y \`<sesión>.md\` (rol).`.
- Tras `config_path`, añade:

```rust
    fn role_path(&self, session_id: SessionId) -> Option<PathBuf> {
        self.runtime_dir
            .as_ref()
            .map(|d| d.join(format!("{session_id}.md")))
    }
```

- En `sweep_runtime_dir`, el filtro pasa a `.filter(|p| p.extension().is_some_and(|x| x == "json" || x == "md"))`.
- Tras `write_mcp_config`, añade:

```rust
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
```

- En `command`, tras el bloque de `--mcp-config` y antes de `--session-id`:

```rust
        if let Some(text) = &ctx.system_prompt
            && let Some(path) = self.write_role(ctx.session_id, text)?
        {
            args.extend([
                "--append-system-prompt-file".to_string(),
                path.to_string_lossy().into_owned(),
            ]);
        }
```

- En `impl AgentAdapter for ClaudeCodeAgent`, tras `supports_tools`:

```rust
    fn supports_roles(&self) -> bool {
        self.runtime_dir.is_some()
    }
```

- `cleanup` pasa a:

```rust
    fn cleanup(&self, session_id: SessionId) {
        for path in [self.config_path(session_id), self.role_path(session_id)]
            .into_iter()
            .flatten()
        {
            let _ = std::fs::remove_file(path);
        }
    }
```

Run: `cargo test -p orchestator-agent-claude-code`
Expected: PASS.

- [ ] **Step 3: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add crates/agent-claude-code/src/agent.rs
git commit -m "feat(agents): Claude Code recibe el rol con --append-system-prompt-file

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 6: App: comandos de roles, rol del paso al lanzar y fuera el plugin

**Files:**
- Modify: `app/src-tauri/src/state.rs`, `app/src-tauri/src/commands.rs`, `app/src-tauri/src/lib.rs`
- Delete: `crates/agent-claude-code/src/skills.rs`
- Modify: `crates/agent-claude-code/src/lib.rs`

**Interfaces:**
- Consumes: `RoleService` y `AppState.roles` (tasks 3–4), `StepService::role_of` (task 2), `LaunchOptions.role` (task 4), `sweep_runtime_dir` con `.md` (task 5).
- Produces:
  - Las constantes `RUNTIME_DIR = "runtime"` y `LEGACY_MCP_DIR = "mcp"` (sustituyen a `MCP_DIR`).
  - Los comandos `project_roles(project_id)`, `role_set(project_id, role, body)` y `role_reset(project_id, role)`, que devuelven `RoleView`.
  - `session_start` lanza con el rol del paso.
  - Se retiran `skills_status`, `project_skills` y `orchestator_agent_claude_code::{SkillsStatus, default_claude_home, skills_status}`.

- [ ] **Step 1: Tests que fallan**

En `app/src-tauri/src/state.rs`, `mod tests`:
- Al final de `init_creates_db_pricing_and_registers_agents`:

```rust
        assert!(state.agents.get("claude-code").unwrap().supports_roles());
        assert_eq!(state.roles.list(&p.id).unwrap().len(), 8);
```

- Sustituye `init_sweeps_stale_mcp_configs` por:

```rust
    #[test]
    fn init_sweeps_stale_session_files_and_the_legacy_mcp_dir() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = dir.path().join(RUNTIME_DIR);
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(runtime.join("vieja.json"), "{}").unwrap();
        std::fs::write(runtime.join("vieja.md"), "rol").unwrap();
        let legacy = dir.path().join(LEGACY_MCP_DIR);
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("x.json"), "{}").unwrap();
        let _state = AppState::init(dir.path()).unwrap();
        assert!(!runtime.join("vieja.json").exists());
        assert!(!runtime.join("vieja.md").exists());
        assert!(!legacy.exists());
    }
```

Run: `cargo test -p orchestator-app`
Expected: FAIL (no existen `RUNTIME_DIR` ni `LEGACY_MCP_DIR`).

- [ ] **Step 2: Carpeta de sesión**

En `app/src-tauri/src/state.rs`:
- Sustituye la constante `MCP_DIR` (y su comentario) por:

```rust
/// Carpeta (en los datos de la app) de los archivos de cada sesión: MCP y rol.
pub const RUNTIME_DIR: &str = "runtime";
/// Carpeta de esos archivos hasta el plan 8c-1; se borra al arrancar.
pub const LEGACY_MCP_DIR: &str = "mcp";
```

- El registro de Claude Code pasa a:

```rust
        let claude =
            ClaudeCodeAgent::new(claude_root).with_runtime_dir(data_dir.join(RUNTIME_DIR));
        claude.sweep_runtime_dir();
        let _ = std::fs::remove_dir_all(data_dir.join(LEGACY_MCP_DIR));
        agents.register(Arc::new(claude))?;
```

Run: `cargo test -p orchestator-app`
Expected: PASS.

- [ ] **Step 3: Comandos de roles y rol al lanzar**

En `app/src-tauri/src/commands.rs`:
- Borra el `use orchestator_agent_claude_code::{ SkillsStatus, default_claude_home, skills_status as detect_skills, };`.
- Añade `RoleKey` y `RoleView` al `use orchestator_core::domain::{…}`.
- En `session_start`, antes de `let sink = …`:

```rust
    // El rol sale del paso; al continuar, `SessionService` usa el de la sesión original.
    let role = match (resume_from, step_id) {
        (None, Some(id)) => state.steps.role_of(&id).map_err(err)?,
        _ => None,
    };
```

  y en su `LaunchOptions { … }`, `role: None,` (de la task 4) pasa a `role,`.
- Borra `project_skills` (con su comentario) y el comando `skills_status`.
- Tras `doc_delete`, añade:

```rust
#[tauri::command]
pub fn project_roles(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<Vec<RoleView>, String> {
    state.roles.list(&project_id).map_err(err)
}

#[tauri::command]
pub fn role_set(
    state: State<'_, AppState>,
    project_id: ProjectId,
    role: RoleKey,
    body: String,
) -> Result<RoleView, String> {
    state
        .roles
        .set_body(&project_id, role, &body)
        .map_err(err)
}

#[tauri::command]
pub fn role_reset(
    state: State<'_, AppState>,
    project_id: ProjectId,
    role: RoleKey,
) -> Result<RoleView, String> {
    state.roles.reset(&project_id, role).map_err(err)
}
```

En `app/src-tauri/src/lib.rs`, en `generate_handler!`: quita `commands::skills_status,` y, tras `commands::doc_delete,`, añade:

```rust
            commands::project_roles,
            commands::role_set,
            commands::role_reset,
```

- [ ] **Step 4: Fuera la detección del plugin**

- Borra `crates/agent-claude-code/src/skills.rs` (`git rm crates/agent-claude-code/src/skills.rs`).
- En `crates/agent-claude-code/src/lib.rs`: quita `mod skills;` y `pub use skills::{SkillsStatus, default_claude_home, skills_status};`, y el comentario del módulo pasa a:

```rust
//! Adaptador de Claude Code: lanzamiento con `--session-id` (con el MCP y el rol de
//! Orchestator), lectura de sus transcripts JSONL y tabla de precios editable.
```

Run: `cargo test --workspace`
Expected: PASS.

- [ ] **Step 5: Verificación y commit**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
git add app/src-tauri/src/state.rs app/src-tauri/src/commands.rs app/src-tauri/src/lib.rs crates/agent-claude-code/src/lib.rs crates/agent-claude-code/src/skills.rs
git commit -m "feat(app): comandos de roles, lanzar con el rol del paso y retirar el plugin

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 7: UI: chip del rol, "Editar rol" y fuera el aviso del plugin

**Files:**
- Modify: `app/src/types.ts`, `app/src/api.ts`, `app/src/pipeline.ts`, `app/src/pipeline.test.ts`, `app/src/styles.css`
- Modify: `app/src/components/pipeline/PipelinePanel.tsx`, `app/src/components/pipeline/StepRow.tsx`
- Create: `app/src/components/pipeline/RoleEditor.tsx`
- Delete: `app/src/components/pipeline/SkillsBanner.tsx`

**Interfaces:**
- Consumes: los comandos `project_roles`, `role_set` y `role_reset` (task 6); `Step.role` y `Session.role` en el JSON (task 2).
- Produces: `RoleKey`, `RoleView`; `api.projectRoles`, `api.setRole`, `api.resetRole`; `roleChip(step, roles)`; `RoleEditor({ projectId, role, onClose })`.

- [ ] **Step 1: Tests de lógica pura que fallan**

Sustituye `app/src/pipeline.test.ts` por:

```ts
import { describe, expect, it } from "vitest";
import type { RoleKey, RoleView, StepStatus, StepView } from "./types";
import { blockedTitle, roleChip, STEP_LABEL, stepActions } from "./pipeline";

function step(id: string, title: string, status: StepStatus, blockedBy: string[] = []): StepView {
  return {
    id,
    projectId: "p",
    key: id,
    title,
    prompt: `Empieza ${id}.`,
    agentId: "claude-code",
    status,
    position: 0,
    lastSessionId: null,
    updatedAt: "2026-11-10T00:00:00Z",
    repoId: null,
    role: null,
    blockedBy,
  };
}

function role(key: RoleKey, title: string, customized: boolean): RoleView {
  return { key, title, source: "skills/engineering/x", initialPrompt: "Empieza.", body: "# Rol", customized };
}

describe("STEP_LABEL", () => {
  it("tiene una etiqueta en español por estado", () => {
    expect(STEP_LABEL).toEqual({
      pending: "Pendiente",
      in_progress: "En curso",
      review: "Por revisar",
      done: "Hecho",
      skipped: "Saltado",
    });
  });
});

describe("stepActions", () => {
  it("muestra solo las acciones válidas de cada estado", () => {
    expect(stepActions("pending")).toEqual(["launch", "skip", "edit"]);
    expect(stepActions("in_progress")).toEqual([]);
    expect(stepActions("review")).toEqual(["done", "relaunch", "edit"]);
    expect(stepActions("done")).toEqual(["edit"]);
    expect(stepActions("skipped")).toEqual(["unskip"]);
  });
});

describe("blockedTitle", () => {
  const steps = [step("a", "Inicio", "pending"), step("b", "Spec", "pending"), step("c", "Tickets", "pending", ["a", "b"])];
  it("nombra las dependencias abiertas", () => {
    expect(blockedTitle(steps[2], steps)).toBe("Bloqueado por: Inicio, Spec");
  });
  it("sin bloqueos devuelve null", () => {
    expect(blockedTitle(steps[0], steps)).toBeNull();
  });
});

describe("roleChip", () => {
  const roles = [role("spec", "Spec", false), role("review", "Revisión", true)];
  it("da el título del rol y si el proyecto lo editó", () => {
    expect(roleChip({ ...step("s", "Spec", "pending"), role: "spec" }, roles)).toEqual({ title: "Spec", customized: false });
    expect(roleChip({ ...step("r", "Test y revisión", "pending"), role: "review" }, roles)).toEqual({
      title: "Revisión",
      customized: true,
    });
  });
  it("sin rol no hay chip; sin la lista de roles, la clave", () => {
    expect(roleChip(step("x", "X", "pending"), roles)).toBeNull();
    expect(roleChip({ ...step("t", "Tickets", "pending"), role: "tickets" }, [])).toEqual({ title: "tickets", customized: false });
  });
});
```

Run: `pnpm -C app test`
Expected: FAIL (no existen `roleChip`, `RoleKey` ni `RoleView`).

- [ ] **Step 2: Tipos, API y `roleChip`**

En `app/src/types.ts`:
- Al final de `interface Session`:

```ts
  /** Rol con el que se lanzó (pasos del pipeline). */
  role: RoleKey | null;
```

- Al final de `interface Step`:

```ts
  /** null = paso sin rol. */
  role: RoleKey | null;
```

- Borra `interface SkillsStatus`.
- Al final del archivo:

```ts
export type RoleKey = "interview" | "research" | "spec" | "tickets" | "implement" | "review" | "pr" | "triage";
export interface RoleView {
  key: RoleKey;
  title: string;
  /** Skills de mattpocock/skills de las que se adaptó. */
  source: string;
  initialPrompt: string;
  /** Las del proyecto si las editó; si no, las del catálogo. */
  body: string;
  customized: boolean;
}
```

En `app/src/api.ts`:
- En el `import type { … }`, quita `SkillsStatus` y añade `RoleKey` y `RoleView`.
- Quita `skillsStatus: …` y, tras `unskipStep`, añade:

```ts
  projectRoles: (projectId: string) => invoke<RoleView[]>("project_roles", { projectId }),
  setRole: (projectId: string, role: RoleKey, body: string) => invoke<RoleView>("role_set", { projectId, role, body }),
  resetRole: (projectId: string, role: RoleKey) => invoke<RoleView>("role_reset", { projectId, role }),
```

En `app/src/pipeline.ts`:
- El import pasa a `import type { RoleView, Step, StepStatus, StepView } from "./types";`.
- Borra `INSTALL_COMMAND` y añade al final:

```ts
/** Chip del rol de un paso: título y si el proyecto editó sus instrucciones; null sin rol. */
export function roleChip(step: Step, roles: RoleView[]): { title: string; customized: boolean } | null {
  if (step.role === null) return null;
  const role = roles.find((r) => r.key === step.role);
  return role ? { title: role.title, customized: role.customized } : { title: step.role, customized: false };
}
```

Run: `pnpm -C app test`
Expected: PASS.

- [ ] **Step 3: `RoleEditor`, `StepRow` y `PipelinePanel`**

Crea `app/src/components/pipeline/RoleEditor.tsx`:

```tsx
import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api } from "../../api";
import type { RoleView } from "../../types";

interface Props {
  projectId: string;
  role: RoleView;
  onClose: () => void;
}

export function RoleEditor({ projectId, role, onClose }: Props) {
  const qc = useQueryClient();
  const [draft, setDraft] = useState(role.body);
  const [error, setError] = useState<string | null>(null);

  const apply = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      await qc.invalidateQueries({ queryKey: ["roles", projectId] });
      onClose();
    } catch (e) {
      setError(String(e));
    }
  };

  const restore = () => {
    if (confirm(`¿Restaurar las instrucciones originales del rol «${role.title}»?`)) {
      apply(() => api.resetRole(projectId, role.key));
    }
  };

  return (
    <div className="role-editor">
      <p className="muted">Se aplica a todos los pasos con el rol «{role.title}» de este proyecto.</p>
      <textarea
        rows={18}
        value={draft}
        spellCheck={false}
        onChange={(e) => setDraft(e.target.value)}
        aria-label={`Instrucciones del rol ${role.title}`}
      />
      <p className="muted">Adaptado de mattpocock/skills (MIT) · {role.source}</p>
      <div className="row">
        <button className="primary" disabled={draft.trim() === ""} onClick={() => apply(() => api.setRole(projectId, role.key, draft))}>
          Guardar
        </button>
        {role.customized && <button onClick={restore}>Restaurar original</button>}
        <button onClick={onClose}>Cancelar</button>
        {error && <span className="error">{error}</span>}
      </div>
    </div>
  );
}
```

Sustituye `app/src/components/pipeline/StepRow.tsx` por:

```tsx
import { useState } from "react";
import { api } from "../../api";
import { blockedTitle, roleChip, STEP_LABEL, stepActions } from "../../pipeline";
import { activeRepos, multiRepo, repoName } from "../../repos";
import type { RepoDto, RoleView, StepView } from "../../types";
import { RoleEditor } from "./RoleEditor";

interface Props {
  projectId: string;
  step: StepView;
  steps: StepView[];
  repos: RepoDto[];
  roles: RoleView[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  onLaunch: (step: StepView) => void;
}

export function StepRow({ projectId, step, steps, repos, roles, run, onLaunch }: Props) {
  const [editing, setEditing] = useState(false);
  const [editingRole, setEditingRole] = useState(false);
  const [draft, setDraft] = useState(step.prompt);
  const blocked = blockedTitle(step, steps);
  const actions = stepActions(step.status);
  const active = activeRepos(repos);
  // Pasos hechos o saltados conservan un repo ya archivado.
  const archivedRepo = step.repoId !== null && !active.some((r) => r.id === step.repoId);
  const chip = roleChip(step, roles);
  const role = roles.find((r) => r.key === step.role) ?? null;
  return (
    <li className={`step-row status-${step.status}`}>
      <div className="row">
        <span className="step-num">{step.position + 1}</span>
        <strong>{step.title}</strong>
        {blocked && <span title={blocked}>🔒</span>}
        {multiRepo(repos) && (
          <select
            aria-label="Repo del paso"
            value={step.repoId ?? ""}
            disabled={step.status === "in_progress"}
            onChange={(e) => run(() => api.setStepRepo(step.id, e.target.value === "" ? null : e.target.value))}
          >
            <option value="">Todo el proyecto</option>
            {active.map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
            {archivedRepo && step.repoId && <option value={step.repoId}>{repoName(repos, step.repoId)} (archivado)</option>}
          </select>
        )}
        <span className="chip">{STEP_LABEL[step.status]}</span>
        {chip && (
          <span className="chip" title={`Rol: ${chip.title}`}>
            {chip.title}
            {chip.customized ? " · editado" : ""}
          </span>
        )}
        <span className="muted step-prompt" title={step.prompt}>{step.prompt}</span>
        <span className="spacer" />
        {actions.includes("launch") && (
          <button className="primary" disabled={blocked !== null} onClick={() => onLaunch(step)}>Lanzar</button>
        )}
        {actions.includes("done") && (
          <button className="primary" onClick={() => run(() => api.markStepDone(step.id))}>Hecho</button>
        )}
        {actions.includes("relaunch") && <button onClick={() => onLaunch(step)}>Relanzar</button>}
        {actions.includes("skip") && <button onClick={() => run(() => api.skipStep(step.id))}>Saltar</button>}
        {actions.includes("unskip") && <button onClick={() => run(() => api.unskipStep(step.id))}>Recuperar</button>}
        {actions.includes("edit") && (
          <button
            onClick={() => {
              setDraft(step.prompt);
              setEditing((v) => !v);
            }}
          >
            Editar prompt
          </button>
        )}
        {role && <button onClick={() => setEditingRole((v) => !v)}>Editar rol</button>}
      </div>
      {editing && (
        <form
          className="row step-editor"
          onSubmit={async (e) => {
            e.preventDefault();
            if (await run(() => api.setStepPrompt(step.id, draft))) setEditing(false);
          }}
        >
          <input autoFocus value={draft} onChange={(e) => setDraft(e.target.value)} aria-label="Prompt inicial" />
          <button className="primary" type="submit">Guardar</button>
          <button type="button" onClick={() => setEditing(false)}>Cancelar</button>
        </form>
      )}
      {editingRole && role && <RoleEditor projectId={projectId} role={role} onClose={() => setEditingRole(false)} />}
    </li>
  );
}
```

Sustituye `app/src/components/pipeline/PipelinePanel.tsx` por:

```tsx
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { stepTabTitle } from "../../repos";
import type { OpenExtra } from "../../terminals";
import type { ProjectDto, StepView } from "../../types";
import { StepRow } from "./StepRow";
import { useStepRun } from "./useStepRun";

interface Props {
  project: ProjectDto;
  onOpenAgent: (project: ProjectDto, agentId: string, extra?: OpenExtra) => void;
}

export function PipelinePanel({ project, onOpenAgent }: Props) {
  const q = useQuery({ queryKey: ["steps", project.id], queryFn: () => api.stepsPipeline(project.id) });
  const roles = useQuery({ queryKey: ["roles", project.id], queryFn: () => api.projectRoles(project.id) });
  const { run, error } = useStepRun(project.id);

  const launch = (step: StepView) =>
    run(async () => {
      const plan = await api.prepareLaunch(step.id);
      onOpenAgent(project, plan.agentId, {
        title: stepTabTitle(project.name, project.repos, plan.repoId, step.title),
        prompt: plan.prompt,
        stepId: plan.stepId,
        // null = todo el proyecto: abre en el primer repo y ve los demás.
        repoId: plan.repoId,
      });
    });

  if (q.error) return <p className="error">{String(q.error)}</p>;
  if (!q.data) return <p className="muted">Cargando…</p>;
  const steps = q.data.steps;

  return (
    <div className="pipeline-panel">
      {error && <p className="error">{error}</p>}
      {roles.error && <p className="error">{String(roles.error)}</p>}
      {steps.length === 0 ? (
        <div className="row">
          <span className="muted">Este proyecto aún no tiene pipeline.</span>
          <button className="primary" onClick={() => run(() => api.createDefaultPipeline(project.id))}>
            Crear pipeline por defecto
          </button>
        </div>
      ) : (
        <ol className="step-list">
          {steps.map((s) => (
            <StepRow
              key={s.id}
              projectId={project.id}
              step={s}
              steps={steps}
              repos={project.repos}
              roles={roles.data ?? []}
              run={run}
              onLaunch={launch}
            />
          ))}
        </ol>
      )}
    </div>
  );
}
```

Borra `app/src/components/pipeline/SkillsBanner.tsx` (`git rm app/src/components/pipeline/SkillsBanner.tsx`).

Al final de `app/src/styles.css`:

```css
.role-editor { margin-top: 6px; display: flex; flex-direction: column; gap: 6px; }
.role-editor textarea { width: 100%; font-family: ui-monospace, Consolas, monospace; font-size: 12px; }
```

- [ ] **Step 4: Verificación y commit**

```bash
pnpm -C app test && pnpm -C app build && cargo test --workspace
git add app/src/types.ts app/src/api.ts app/src/pipeline.ts app/src/pipeline.test.ts app/src/styles.css app/src/components/pipeline/PipelinePanel.tsx app/src/components/pipeline/StepRow.tsx app/src/components/pipeline/RoleEditor.tsx app/src/components/pipeline/SkillsBanner.tsx
git commit -m "feat(ui): chip y editor del rol en el pipeline; fuera el aviso del plugin

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 8: Documentación y pruebas manuales

**Files:**
- Modify: `docs/next-steps.md`

- [ ] **Step 1: Actualizar `docs/next-steps.md`**

- **Estado inicial:** añade la viñeta "Plan 8c-2 (roles propios): en la rama `plan8c2-roles`, pendiente de merge". Resume en dos o tres líneas: 8 roles en español adaptados de mattpocock/skills (MIT), inyectados con `--append-system-prompt-file`, instrucciones editables por proyecto, pipeline de 8 pasos sin `setup` (migración 012) y sin plugin. Añade la ruta de la spec y la del plan.
- **Sección 0:**
  - El siguiente paso pasa a ser "verificar a mano el 8c-2 (pruebas 57–66); merge cuando el usuario lo pida; después, el plan 9 (kanban), empezando por brainstorming". Siguen pendientes las pruebas del 8b (37–48) y del 8c-1 (49–56).
  - Añade los desvíos que haya habido respecto al plan.
- **Sección 1:**
  - La prueba 28 pasa a "(obsoleta desde el 8c-2: ya no hay plugin)" y la 29 dice "crea 8 pasos".
  - En la 55, `<datos>/mcp/` pasa a `<datos>/runtime/`.
  - Añade:

```markdown
Pruebas del plan 8c-2 (pendientes). Antes, copia `orchestator.db` (la migración 012 no tiene vuelta atrás):
57. Lanzar "Inicio": `claude` arranca con el rol (confirma que `--append-system-prompt-file` funciona en modo interactivo), entrevista de pregunta en pregunta y al terminar crea "Resumen de la entrevista".
58. "Crear pipeline" crea 8 pasos sin "Configurar repo" y no aparece el aviso del plugin.
59. Un proyecto con pipeline del 8a pierde el paso `setup`, "Inicio" queda desbloqueado y todos los pasos muestran su chip de rol.
60. Spec lee los documentos del proyecto y guarda la spec en Documentos.
61. Tickets crea tareas `ready` + agente con dependencias.
62. Implementar toma una tarea, hace commit con la línea `Tarea: <id>` y la deja en `review` con un comentario.
63. Revisión comenta la tarea (y al relanzarla pasa a la siguiente sin "Revisión OK"); Triage mueve las tareas de `backlog`.
64. "Editar rol": guardar pone "· editado" en el chip y el siguiente lanzamiento usa el texto nuevo; "Restaurar original" lo devuelve.
65. "Continuar conversación" de una sesión con rol sigue con el rol (se le puede preguntar).
66. `<datos>/runtime/` se vacía al cerrar las sesiones, `<datos>/mcp/` desaparece y la consola no muestra errores ni violaciones de CSP.
```

- **Sección 3:**
  - El encabezado del 8c-2 pasa a "**8c-2 (hecho en la rama `plan8c2-roles`, falta verificarlo a mano): roles propios.**".
  - Resume las decisiones del brainstorming del 2026-11-13: 8 roles del pipeline, solo desde el pipeline, instrucciones editables por proyecto, textos en español, todas las herramientas MCP para todos, Implementar y Revisión una tarea por sesión, glosario y ADRs en el repo, `--append-system-prompt-file` y el rol de la sesión original al continuar.
  - Quita "Ojo: Claude Code guarda el prompt de sistema…" (ya resuelto con `sessions.role`).
- **Nota de entorno:** añade "La base de datos de desarrollo pasará a la migración 012 al abrir la app desde la rama `plan8c2-roles`; haz copia de `orchestator.db` antes de probar".
- **Sección 6:** "Para probar el 8c-2: `git switch plan8c2-roles`, copia `orchestator.db` y sigue las pruebas 57–66".

- [ ] **Step 2: Verificación final completa**

```bash
cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all -- --check && pnpm -C app test && pnpm -C app build
```

Expected: todo PASS.

- [ ] **Step 3: Commit**

```bash
git add docs/next-steps.md
git commit -m "docs: next-steps con el plan 8c-2 en rama y sus pruebas manuales

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```
