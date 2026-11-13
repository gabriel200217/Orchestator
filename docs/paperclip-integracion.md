# Orchestator y Paperclip: análisis e integración

Fecha: 2026-11-13. Fuentes: el clon `E:\paperclip` (fork `jesusventura2005/paperclip`, rama
`master`, último commit `123ee3155` = PR #20804 de upstream, versión 0.3.1) y el estado de
Orchestator en `docs/next-steps.md` (planes 1–8c-2 hechos). Las rutas de Paperclip que se citan
son relativas a `E:\paperclip`.

## 1. Resumen

- **Paperclip** es un *plano de control* para "empresas" de agentes. Es un servidor Node + Postgres
  con UI web en React. Los agentes trabajan **sin terminal (headless)**, por turnos (*heartbeats*),
  y Paperclip les asigna tareas, controla presupuestos, aprobaciones y rutinas, y guarda todo el
  historial. Es muy maduro (7.484 commits desde febrero de 2026; 2.325 en los últimos 30 días).
- **Orchestator** es una app de escritorio (Tauri + Rust) para que **una persona trabaje con
  agentes interactivos** en terminales reales (PTY), con telemetría local de cada sesión.
- **Casi todo lo que le falta a la hoja de ruta de Orchestator ya existe en Paperclip, y más
  completo:** el kanban del plan 9, los "más agentes", el software factory, presupuestos, rutinas
  y aprobaciones.
- **Lo que Orchestator tiene y Paperclip no:**
  - terminales interactivas (Paperclip no usa `node-pty`, y todas sus ejecuciones son headless);
  - tiempo activo e inactivo por sesión;
  - commits y líneas cambiadas por sesión;
  - una app de escritorio (en su hoja de ruta figura como "planificada", sin diseño ni código);
  - la grabación de reuniones del plan 10 (Paperclip no graba ni transcribe audio).
- **Recomendación:**
  - no seguir construyendo en Orchestator lo que Paperclip ya resuelve;
  - convertir Orchestator en **el cliente de escritorio interactivo de Paperclip** (opción A), y
    después en **un adaptador suyo** (opción B);
  - llevar a Paperclip lo que le falta **como plugins y adaptador externo, sin tocar su núcleo**,
    para poder seguir actualizando el fork.

## 2. Qué tiene Paperclip

**Stack y API**

- Servidor:
  - Node ≥ 24.11, Express 5, `ws`, Drizzle ORM y Better Auth.
  - Base de datos solo Postgres, por defecto embebido con `embedded-postgres` (datos en
    `~/.paperclip/instances/default/db`), o uno externo con `DATABASE_URL`.
- UI: React 19, Vite y TanStack Query, como Orchestator. El tiempo real va por un WebSocket por
  compañía (`/api/companies/:companyId/events/ws`).
- API REST:
  - documentada en `docs/api/*.md`;
  - especificación OpenAPI completa en `GET /api/openapi.json`;
  - no hay SDK cliente, aunque la CLI `paperclipai` y `packages/mcp-server/src/client.ts` llaman
    a la misma API.
- Autenticación:
  - En modo `local_trusted` (solo loopback) **no hay autenticación**: cualquier petición local
    actúa como administrador.
  - En modo autenticado: sesiones de Better Auth para personas, claves de API de board (humanas)
    y de agente, y un JWT por ejecución (`PAPERCLIP_API_KEY`).
  - No hay CORS: una app de escritorio debe llamar desde el lado nativo (Rust), no desde el webview.

**Modelo de ejecución**

- Los agentes se ejecutan en *heartbeats*: ejecuciones discretas que disparan una asignación, un
  comentario, un temporizador o una rutina.
- Cada tarea tiene un solo responsable, con *checkout* atómico: `POST /api/issues/{id}/checkout`
  devuelve 409 si otro la tiene.
- Adaptadores incluidos: Claude Code, Codex, Cursor, Gemini, OpenCode, Pi, Hermes, Grok, Kimi y
  OpenClaw, más `process` (un comando) y `http` (un webhook).
- El adaptador de Claude Code (`packages/adapters/claude-local`):
  - lanza `claude --print --output-format stream-json --verbose`, o lo hace vía ACP (por defecto);
  - inyecta las instrucciones con `--append-system-prompt-file`, como el 8c-2 de Orchestator;
  - inyecta el MCP con `--mcp-config … --strict-mcp-config`;
  - continúa sesiones con `--resume`;
  - por defecto salta los permisos (`dangerouslySkipPermissions`).
- Tokens y coste:
  - salen del evento `result` del stream de Claude y se guardan en `cost_events`;
  - también se pueden registrar desde fuera con `POST /api/companies/{id}/cost-events`, que pide
    un `agentId`.

**Trabajo y tareas**

- Estados: `backlog, todo, in_progress, in_review, done, blocked, cancelled` (más `monitoring`,
  que solo se muestra). Prioridades.
- Relaciones: subtareas, proyecto y objetivo (con objetivos anidados), y bloqueos (`blocks`).
  Las tareas dependientes se despiertan solas cuando se desbloquean.
- Contenido: comentarios, documentos por tarea con revisiones, comentarios sobre pasajes,
  etiquetas, adjuntos y *work products* (commit, rama, PR).
- **Kanban con arrastrar y soltar** en `ui/src/components/KanbanBoard.tsx`, con `@dnd-kit`.
- Organización del trabajo:
  - etapas de revisión y aprobación (`executionPolicy`);
  - *pipelines* y *cases* con *handoffs* entre agentes;
  - *workflows*: un nombre y un prompt en Markdown;
  - rutinas por cron, webhook o API, que crean una tarea en cada ejecución.
- **Proyectos con varios repos**: un `project_workspaces` por repo, uno de ellos principal. Cada
  tarea tiene su propio workspace de ejecución, que puede ser un *git worktree* aislado.

**Otras capacidades**

- Presupuestos por compañía, agente y proyecto, con avisos y parada automática.
- Organigrama: agentes con jefe, cargo y permisos.
- Varias personas en la misma instancia y PWA para el móvil.
- Skills con Skill Studio (versiones, entradas de prueba guardadas y evals) y catálogo de equipos.
- Gateway MCP gobernado y "Apps & Connections": GitHub, Notion, MCP propios y Fireflies.
- **Plugins** (`doc/plugins/PLUGIN_SPEC.md`, `packages/plugins/sdk`):
  - Se ejecutan en un *worker* Node/TS por plugin, con JSON-RPC por stdio.
  - Pueden suscribirse a eventos (`issue.*`, `agent.run.*`, `cost_event.created`…), tener tareas
    programadas y webhooks, registrar herramientas para los agentes y rutas API propias, y guardar
    estado.
  - En la UI se cuelgan de muchos "slots": página, pestaña de detalle, widget del dashboard,
    barra lateral, barra de herramientas…
  - Se instalan como paquete npm (`paperclipai plugin install <pkg>`).
- **Adaptadores externos** (`docs/adapters/creating-an-adapter.md`, `docs/adapters/external-adapters.md`):
  - un paquete que implementa `ServerAdapterModule` (`execute(ctx)`, `testEnvironment(ctx)`…);
  - `execute` devuelve `usage`, `costUsd` y `sessionParams`;
  - se instalan con `POST /api/adapters/install`.
- MCP para agentes:
  - `@paperclipai/mcp-server`: stdio sobre la API REST, con unas 40 herramientas
    (`paperclipCreateIssue`, `paperclipCheckoutIssue`, `paperclipAddComment`,
    `paperclipUpsertIssueDocument`…) y una vía de escape, `paperclipApiRequest`;
  - un MCP HTTP experimental con OAuth en `/mcp/paperclip`.
- Voz:
  - llamadas de voz en vivo ligadas a **una tarea** (Speko AI, `server/src/services/voice/*`);
  - de las reuniones, solo lee transcripciones que ya existen en **Fireflies.ai**: un agente las
    lee por MCP y una rutina crea la tarea. **No graba, no captura el audio del sistema y no
    transcribe.**
- Licencia MIT, sin CLA. Upstream pide coordinar las funciones grandes y prefiere plugins antes
  que cambios en el núcleo (`CONTRIBUTING.md`).

## 3. Comparación función por función

| Función | Orchestator (hoy) | Paperclip | Comentario |
|---|---|---|---|
| Proyectos con varios repos | ✅ plan 8b (rutas locales) | ✅ workspaces por repo y worktree por tarea | Paperclip va más lejos: aísla cada tarea en su worktree |
| Lanzar Claude Code | ✅ interactivo, en PTY | ✅ headless (`--print` / ACP) | Son modelos distintos: persona al mando frente a agente autónomo |
| Terminales interactivas | ✅ xterm + PTY por proyecto | ❌ (solo un terminal SSH para construir imágenes) | **Lo que diferencia a Orchestator** |
| Otros agentes | ⚪ previsto | ✅ 10 adaptadores más process y http | Mejor reutilizarlos que escribirlos |
| Tokens y coste | ✅ leídos de los transcripts | ✅ del stream y `cost_events` | Las cifras de Orchestator pueden enviarse a Paperclip |
| Tiempo activo/inactivo por sesión | ✅ | ❌ (solo hora de inicio y fin y vitalidad) | Aporte de Orchestator |
| Git por sesión (commits, +/−, sin commit) | ✅ plan 5 | ❌ (solo un diff en vivo del workspace con un plugin) | Aporte de Orchestator |
| Tareas, hitos y estados | ✅ plan 6 | ✅ más completo (objetivos, subtareas, prioridades, etiquetas) | Paperclip como fuente de verdad |
| Dependencias y bloqueo | ✅ | ✅ con despertar automático | Equivalentes |
| Kanban | ⚪ plan 9 | ✅ `KanbanBoard.tsx` | **No hace falta construirlo** |
| Comentarios y documentos | ✅ plan 8c-1 | ✅ con revisiones y anotaciones | Equivalentes; Paperclip va más lejos |
| Tracker MCP para agentes | ✅ plan 8c-1 (13 herramientas) | ✅ `@paperclipai/mcp-server` (unas 40) | Se solapan |
| Roles e instrucciones | ✅ plan 8c-2 (8 roles en español) | ✅ instrucciones por agente, skills y Skill Studio | Los roles pueden pasar a ser skills de Paperclip |
| Pipeline de pasos | ✅ plan 8a | ✅ *pipelines*, *cases*, *workflows* y rutinas | Paperclip lo resuelve con agentes que se pasan el trabajo |
| Presupuestos y parada | ❌ | ✅ | Paperclip |
| Rutinas programadas | ❌ | ✅ cron, webhook y API | Paperclip |
| Revisión y aprobación | 🟡 "Por revisar" y "Hecha" la marca una persona | ✅ etapas, aprobaciones y *watchdogs* | Paperclip |
| Reuniones: grabar, transcribir y crear tareas | ⚪ plan 10 | ❌ (solo Fireflies y llamadas de voz) | **Hueco real**: aporte de Orchestator |
| Varias personas y móvil | ❌ | ✅ | Paperclip |
| App de escritorio | ✅ Tauri | ⚪ "planificada", sin código | **Aporte de Orchestator** |
| Extensión | ⚪ plugins WASM previstos | ✅ plugins y adaptadores externos | Usar los de Paperclip |

## 4. Los pasos que le faltan a Orchestator, frente a Paperclip

| Paso pendiente (`next-steps.md`) | ¿Ya lo tiene Paperclip? | Qué hacer |
|---|---|---|
| Verificar a mano 8b, 8c-1 y 8c-2 | — | Hacerlo igualmente: dejan Orchestator estable para la integración |
| Plan 9: kanban interno | **Sí** (kanban con estados, bloqueos y despertar) | **No construirlo.** Usar el de Paperclip y lanzar desde Orchestator la sesión interactiva de una tarea (opción A) |
| Plan 10: reuniones (Granola) | **No** (solo Fireflies y voz en vivo) | **Mantenerlo en Orchestator**: la captura de micrófono y loopback WASAPI exige la parte nativa. Las tareas que salgan se crean en Paperclip |
| Más agentes (Codex, Gemini…) | **Sí**, headless | No reescribir adaptadores. Si se quieren en terminal interactiva, Orchestator solo necesita su comando (`AgentAdapter`) y la telemetría de cada CLI |
| Software factory (orquestación automática) | **Sí**: es su función principal | **No construirlo.** Paperclip pone la autonomía y Orchestator la sesión supervisada |
| Mejoras de la sección 5 | Parcialmente | Seguir con las que afecten al uso diario de Orchestator |

Lo que ya está hecho en Orchestator y se solapa con Paperclip (tracker MCP del 8c-1, tareas del
plan 6 y pipeline y roles del 8a y 8c-2) sigue siendo útil **mientras Orchestator funcione solo**.
Con la integración, Paperclip pasaría a ser la fuente de verdad (ver la pregunta 2 de la
sección 8).

## 5. Qué puede aportar Orchestator a Paperclip

1. **Sesiones interactivas supervisadas.**
   - Es el hueco más claro: el README de Paperclip promete resolver "tienes 20 terminales de
     Claude Code abiertas", pero solo con agentes headless.
   - Orchestator da la terminal en la que una persona dirige al agente, con permisos normales
     (sin `dangerouslySkipPermissions`).
2. **App de escritorio.** Está en la hoja de ruta de Paperclip como ⚪, sin diseño. Orchestator ya
   existe y funciona en Windows.
3. **Métricas por sesión** que Paperclip no tiene: tiempo activo e inactivo, commits y líneas por
   sesión, y "sin commit" al cerrar.
4. **Reuniones** (plan 10): grabar micrófono y audio del sistema, transcribir y crear tareas en
   `backlog` con la cita del fragmento. Paperclip solo lee transcripciones de Fireflies.
5. **Roles en español** del 8c-2, adaptados de mattpocock/skills (MIT). Se pueden empaquetar como
   skills de Paperclip, que ya trae `skills/paperclip-converting-plans-to-tasks/SKILL.md`.

## 6. Opciones de integración

### A. Orchestator como cliente de escritorio de Paperclip (recomendada para empezar)

Orchestator se conecta a un Paperclip local y lo usa como fuente de proyectos y tareas. Su
función propia es abrir la sesión interactiva de una tarea.

- **Conexión:**
  - REST desde Rust (crate nuevo, p. ej. `adapter-paperclip`, que implemente puertos de `core`);
  - contra `http://127.0.0.1:3100/api`, en modo `local_trusted` o con una *board API key*;
  - el tiempo real llega por el WebSocket de eventos de la compañía.
- **Proyectos:**
  - cada proyecto de Orchestator se enlaza con uno de Paperclip;
  - los repos de Orchestator corresponden a los `project_workspaces`.
- **Tareas:**
  - Orchestator muestra las de Paperclip (o enlaza a su kanban);
  - "Trabajar en esta tarea":
    1. hace el checkout de la tarea con la persona como responsable (`assigneeUserId`);
    2. abre la PTY con Claude Code, que recibe `@paperclipai/mcp-server` en lugar del MCP del 8c-1;
    3. al cerrar, hace el release y deja un comentario con el resumen y las métricas, más un
       *work product* `commit` con los commits de la sesión.
- **Costes:**
  - con `POST /api/companies/{id}/cost-events`;
  - como exige un `agentId`, Orchestator se da de alta en Paperclip como un agente (p. ej.
    "Orchestator · interactivo") al que se imputan las sesiones.
- **Pros:**
  - sin fork del núcleo;
  - se aprovecha el kanban, las rutinas y los presupuestos de Paperclip;
  - Orchestator se queda con lo que hace mejor.
- **Contras:**
  - depende de un servidor de Paperclip en marcha (Node 24 y Postgres embebido);
  - la API cambia rápido: hay que fijar la versión de Paperclip y validar contra `/api/openapi.json`;
  - hay que decidir qué pasa con las tareas y documentos que ya están en SQLite.

### B. Orchestator como adaptador de Paperclip

Paperclip asigna tareas a un "agente" cuyo adaptador es Orchestator. La ejecución dura lo que
dure la sesión interactiva.

- **Forma simple:**
  - un adaptador `process` con un comando que avisa a Orchestator (HTTP o WS local) y bloquea
    mientras dura la sesión, volcando la salida a stdout;
  - con `timeoutSec: 0`, que significa sin límite de tiempo.
- **Forma limpia:**
  - un paquete npm de adaptador externo (`ServerAdapterModule`) que mantiene `execute()` abierto
    mientras habla con Orchestator;
  - al terminar, devuelve `usage`, `costUsd` y `sessionParams` leídos de los transcripts.
- **Evitar el adaptador `http`:** es de tipo *fire-and-forget*, no envía el JWT y bloquea
  `localhost` salvo que esté en una lista blanca.
- **Pros:** las reglas de Paperclip (checkout, presupuestos, etapas de revisión, recuperación) se
  aplican también a las sesiones interactivas, y el coste entra en sus `cost_events` de forma
  nativa.
- **Contras:**
  - el modelo de *heartbeat* (ejecuciones cortas) choca con sesiones largas y con ratos sin
    actividad: los *watchdogs* (`lastOutputAt`) podrían marcar como atascada una sesión en la que
    la persona está pensando;
  - Orchestator necesita un pequeño servidor local para recibir encargos.

### C. Plugins de Paperclip con lo que sabe hacer Orchestator

- **Panel de sesiones:** un widget en el dashboard o una pestaña en la tarea que muestre las
  métricas de Orchestator (tiempo activo, git por sesión). El plugin lee una API local de
  Orchestator o recibe los datos por su propia ruta (`/api/plugins/:id/api/*`).
- **Reuniones:** la captura de audio del sistema necesita la parte nativa (WASAPI), así que se
  queda en Orchestator. Un plugin opcional mostraría las reuniones y sus tareas dentro de
  Paperclip, y las tareas se crean por la API o por el webhook de rutina
  (`/api/routine-triggers/public/:publicId/fire`).
- **Roles en español:** los 8 textos del 8c-2 se publican como skills.
- **Pros:** es la vía de extensión que upstream recomienda y no toca el núcleo.
- **Contras:** otro paquete Node/TS que mantener (worker más bundle de UI).

### D. Meter Orchestator dentro del fork de Paperclip (no recomendada)

Consiste en reescribir en TypeScript dentro del fork las terminales (`node-pty` + xterm), la
telemetría y el git, y empaquetar Paperclip como escritorio.

- **Contras:**
  - va contra la guía de upstream, que pide no meter funciones grandes en el núcleo;
  - mantener el fork al día sería muy caro (unos 77 commits al día);
  - obliga a reescribir en TS lo que ya funciona en Rust;
  - supone perder la arquitectura hexagonal de Orchestator.

## 7. Recomendación: pasos concretos

**Fase 0: conocer Paperclip en local (½ día, sin código)**
- Levantarlo desde el fork con `pnpm install && pnpm dev`, o probarlo aislado con
  `npx paperclipai test-drive`. Desactivar la telemetría con `PAPERCLIP_TELEMETRY_DISABLED=1`.
- Crear un proyecto con dos repos, tareas con bloqueos y un agente `claude_local` headless, y
  revisar el kanban, los costes y las rutinas.
- Con eso, contestar las preguntas de la sección 8.

**Fase 1: puente de lectura (plan nuevo en Orchestator)**
- Un crate `adapter-paperclip` (REST desde Rust) con su configuración: URL y clave o modo
  `local_trusted`.
- Enlazar un proyecto de Orchestator con uno de Paperclip y ver sus tareas (lista o enlace al
  kanban) en la vista de proyecto.

**Fase 2: trabajar una tarea de Paperclip en una terminal interactiva**
- "Trabajar en esta tarea": checkout como persona, PTY con `@paperclipai/mcp-server`, y al
  cerrar, release, comentario y *work product*.
- Enviar el coste con `cost-events` al agente "Orchestator · interactivo".
- Dejar de usar en ese proyecto las tareas propias, el MCP del 8c-1 y el pipeline, y migrar lo
  que haga falta.

**Fase 3: Orchestator como adaptador (opción B)**
- Empezar por el `process` con `timeoutSec: 0` y pasar al paquete `ServerAdapterModule` cuando se
  estabilice.
- Comprobar cómo se comportan los *watchdogs* con sesiones largas.

**Fase 4: reuniones (plan 10) en Orchestator, con las tareas en Paperclip**
- Grabación con micrófono y loopback WASAPI, transcripción por API y creación de las tareas en
  `backlog` en Paperclip (por la API o el webhook de rutina), con la cita del fragmento.

**Fase 5: plugin de Paperclip con las métricas de Orchestator (opcional)**

**Lo que se deja de hacer en Orchestator:**
- el plan 9 (kanban);
- el software factory;
- adaptadores headless de otros agentes;
- presupuestos y rutinas propios.

## 8. Preguntas que decidir antes del primer plan

1. **¿Orchestator debe seguir funcionando sin Paperclip?**
   - Si la respuesta es sí, conviene un modo "solo" (lo de hoy) y otro "con Paperclip".
   - Si es no, se puede simplificar: retirar las tareas, el MCP propio y el pipeline.
2. **¿Cuál es la fuente de verdad de las tareas?** La recomendación es Paperclip. Una
   sincronización en los dos sentidos entre SQLite y Postgres es costosa y propensa a conflictos.
3. **¿Fork con cambios en el núcleo, o solo plugins y adaptador externo?** La recomendación es lo
   segundo, para poder traer los cambios de upstream sin conflictos.
4. **¿Las sesiones interactivas son "trabajo de una persona" (opción A) o "trabajo de un agente"
   (opción B)?** Decide si aplican las etapas de revisión y los presupuestos de agente.
5. **¿Modo `local_trusted` (sin autenticación, solo loopback) o autenticado?** El autenticado hace
   falta si otras personas o el móvil van a usar la misma instancia.

## 9. Riesgos y avisos

- **Ritmo de upstream:** unos 77 commits al día. Hay que fijar la versión de Paperclip que se usa
  y probar la integración contra `/api/openapi.json` en cada actualización.
- **Requisitos de ejecución:** Node ≥ 24.11 y Postgres embebido, que se arranca con binarios
  reales. Hace falta que esté en marcha para la integración.
- **`local_trusted` no tiene autenticación:** solo es seguro en loopback.
- **Permisos de los agentes headless:** los de Paperclip saltan los permisos por defecto
  (`dangerouslySkipPermissions`). Las sesiones interactivas de Orchestator no deberían copiar ese
  valor.
- **Documentos de Paperclip que describen funciones aún no implementadas:** `doc/TASKS.md` y
  `doc/TASKS-mcp.md` describen un modelo objetivo (equipos, hitos, iniciativas). Lo implementado
  está en `packages/db/src/schema/*.ts` y `docs/api/*.md`.
- **Licencias:** las dos son MIT. Al reutilizar código de Paperclip hay que conservar su aviso
  ("Copyright (c) 2025 Paperclip AI").

## 10. Dónde mirar en Paperclip

| Tema | Rutas |
|---|---|
| API REST | `docs/api/*.md`, `server/src/routes/openapi.ts`, `GET /api/openapi.json` |
| Autenticación y modos | `doc/DEPLOYMENT-MODES.md`, `server/src/middleware/auth.ts`, `doc/CLI.md` |
| Tareas | `packages/db/src/schema/issues.ts`, `issue_relations.ts`, `docs/api/issues.md` |
| Kanban | `ui/src/components/KanbanBoard.tsx`, `ui/src/components/IssuesList.tsx` |
| Proyectos y repos | `doc/project-repositories.md`, `packages/db/src/schema/project_workspaces.ts`, `execution_workspaces.ts` |
| Adaptador de Claude Code | `packages/adapters/claude-local/src/server/execute.ts`, `acp.ts`, `parse.ts`, `docs/adapters/claude-local.md` |
| Adaptadores externos | `packages/adapter-utils/src/types.ts` (`ServerAdapterModule`), `docs/adapters/creating-an-adapter.md`, `docs/adapters/external-adapters.md`, `server/src/adapters/process/execute.ts` |
| Plugins | `doc/plugins/PLUGIN_SPEC.md`, `doc/plugins/PLUGIN_AUTHORING_GUIDE.md`, `packages/plugins/sdk`, `packages/plugins/create-paperclip-plugin` |
| MCP | `packages/mcp-server/src/tools.ts`, `doc/public-mcp.md` |
| Costes y presupuestos | `docs/api/costs.md`, `packages/db/src/schema/cost_events.ts`, `server/src/services/costs.ts` |
| Reuniones (Fireflies) y voz | `doc/connections/FIREFLIES.md`, `server/src/services/fireflies-webhook.ts`, `server/src/services/voice/*` |
| Licencia y contribuciones | `LICENSE`, `CONTRIBUTING.md` |
