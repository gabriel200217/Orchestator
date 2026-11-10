# Orchestator — Plan 6: Tareas e hitos con estados y dependencias

Spec base: `docs/superpowers/specs/2026-11-08-orchestator-mvp-design.md` (flujo 5, `TaskRepo`, `ProgressService`, evento `TaskCompleted`). Hoja de ruta en `docs/next-steps.md` (secciones 2–3): este plan es la base del kanban (plan 9) y de los pasos con mattpocock/skills (plan 8).

## Contexto
Orchestator mide tiempo, tokens, costo, herramientas y git, pero no el avance planificado. El plan 6 añade **hitos y tareas por proyecto** con el **% de avance**. Las tareas tienen estados y dependencias desde el principio, para que el kanban y la importación de tickets no obliguen a migrar después.

### Decisiones del usuario
- **Estados:** siguen el `triage` de mattpocock/skills. Son `backlog` (needs-triage), `needs_info`, `ready`, `in_progress`, `review`, `done` y `wontfix`.
- **Transiciones:** se puede pasar de cualquier estado a cualquier otro, con una sola regla. Una tarea con dependencias abiertas no puede pasar a `in_progress`, `review` ni `done`.
- **Dependencias:** "bloqueada por", como el "Blocked by" de `to-tickets`. Se editan en la interfaz y no pueden formar ciclos.
- **Alcance extra:** fecha límite de los hitos con aviso de vencido, cuerpo de la tarea (`body`), edición de dependencias en la interfaz y progreso en el dashboard.
- **Interfaz:** la vista de proyecto tiene dos pestañas, **Tareas | Métricas**.
- **Borrar un hito:** sus tareas quedan "Sin hito".
- **Enfoque:** la lógica vive en el núcleo. Un `TaskService` hace cumplir las reglas y devuelve al frontend un DTO con los cálculos ya hechos. Así un agente (plan 8) tendrá que respetar las mismas reglas que la interfaz.

## Alcance
1. Dominio: `Milestone`, `Task`, `TaskStatus`, `Assignee`, y las funciones puras `blockers`, `would_cycle` y `progress`.
2. Migración `007_tasks.sql` y los repos `MilestoneRepo` y `TaskRepo`.
3. `TaskService` con los eventos `TaskCompleted` y `TasksChanged`.
4. Comandos de Tauri y el evento `tasks://changed` hacia la interfaz.
5. Pestaña Tareas en la vista de proyecto y columna Avance en el dashboard.

**Fuera de alcance:**
- Tablero kanban y arrastrar y soltar (plan 9).
- Enlazar sesiones con tareas (plan 9).
- Importar tickets de `to-tickets` (plan 8).
- Historial de cambios de estado.
- Renderizar Markdown en `body`.
- Etiquetas o prioridad.

## Backend

### Dominio (`crates/core/src/domain/tasks.rs`)
- `MilestoneId` y `TaskId` se crean con `id_type!` en `domain/ids.rs`.
- `Milestone { id, project_id, title, due: Option<NaiveDate>, created_at }`
  - El título se recorta y no puede quedar vacío (`Validation`).
  - `overdue(today, tasks)` es verdadero cuando `due < today` y el hito aún tiene tareas sin `done` ni `wontfix`.
- `TaskStatus`: `Backlog | NeedsInfo | Ready | InProgress | Review | Done | WontFix`.
  - Se serializa en `snake_case` y se guarda como texto.
  - `requires_unblocked()` es verdadero para `InProgress`, `Review` y `Done`.
- `Assignee`: `Agent | Human`. Se guarda como texto y es opcional.
- `Task { id, project_id, milestone_id: Option<MilestoneId>, title, body, status, assignee: Option<Assignee>, position: i64, created_at, done_at: Option<DateTime<Utc>> }`
  - El título se recorta y no puede quedar vacío.
  - `done_at` se fija al entrar en `Done` y se borra al salir de ese estado.
- `TaskDep { task_id, blocked_by }`.
- Funciones puras:
  - `blockers(task_id, deps, tasks) -> Vec<TaskId>`: dependencias cuyo estado no es `Done` ni `WontFix`. Una dependencia descartada no bloquea.
  - `would_cycle(deps, task_id, blocked_by) -> bool`: con un DFS desde `blocked_by` siguiendo sus dependencias, comprueba si se llega a `task_id`. También es verdadero cuando `task_id == blocked_by`.
  - `progress(tasks) -> Progress { done, counted }`, donde `counted = total − wontfix`. `Progress::percent()` devuelve `None` si `counted == 0`.

### Esquema (`crates/adapter-sqlite/migrations/007_tasks.sql`)
```sql
CREATE TABLE milestones (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id),
  title TEXT NOT NULL,
  due TEXT,                 -- YYYY-MM-DD
  created_at INTEGER NOT NULL -- epoch ms, como el resto de tablas
);
CREATE INDEX idx_milestones_project ON milestones(project_id);

CREATE TABLE tasks (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id),
  milestone_id TEXT REFERENCES milestones(id) ON DELETE SET NULL,
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'backlog',
  assignee TEXT,
  position INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  done_at INTEGER
);
CREATE INDEX idx_tasks_project ON tasks(project_id);

CREATE TABLE task_deps (
  task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
  blocked_by TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
  PRIMARY KEY (task_id, blocked_by)
);
```
- `foreign_keys = ON` ya se activa en `Db::init`.
- La migración se añade a `MIGRATIONS` en `db.rs`.

### Puertos (`crates/core/src/ports/repos.rs`)
- `MilestoneRepo`:
  - `insert`, `update` (NotFound si no existe) y `delete` (NotFound si no existe).
  - `get`.
  - `list_by_project`: ordena por `due` (los nulos al final) y después por `created_at`.
- `TaskRepo`:
  - `insert`, `update` (todos los campos), `delete` y `get`.
  - `list_by_project`: ordena por `position` y después por `created_at`.
  - `max_position(project_id, milestone_id) -> Option<i64>`.
  - `swap_positions(a, b)`: intercambia las posiciones de dos tareas en una sola transacción.
  - `deps_by_project -> Vec<TaskDep>`, `add_dep` (idempotente) y `remove_dep`.
  - `progress_by_project -> Vec<(ProjectId, Progress)>`: solo incluye los proyectos con tareas, en una única consulta agregada.
- Los repos de prueba en memoria se añaden a `crates/core/src/testing.rs`, como los demás.

### Servicio (`crates/core/src/services/task_service.rs`)
`TaskService::new(milestones, tasks, clock, bus)`. Cada operación que modifica datos publica `TasksChanged { project_id }` después de guardar, sin tener ningún lock tomado.

- **Hitos:**
  - `create_milestone(NewMilestone { project_id, title, due })`
  - `update_milestone(MilestonePatch { id, title, due })`
  - `delete_milestone(id)`: sus tareas quedan sin hito por la FK.
- **Tareas:**
  - `create_task(NewTask { project_id, milestone_id?, title, body })`: el estado empieza en `Backlog` y `position = max_position + 1` (0 si no hay ninguna).
    - Si el hito es de otro proyecto, devuelve `Validation`.
  - `update_task(TaskPatch { id, title, body, milestone_id, assignee })`: no cambia el estado.
    - Si cambia de hito, la tarea va al final del hito nuevo.
  - `move_task(id, Direction::Up|Down)`: intercambia `position` con la tarea vecina del mismo hito. En el extremo no hace nada.
  - `set_status(id, status)`:
    - Si `status.requires_unblocked()` y `blockers` no está vacío, devuelve `Validation("bloqueada por: <títulos separados por coma>")`.
    - Gestiona `done_at`.
    - Al entrar en `Done` (y solo si antes no estaba en `Done`) publica `TaskCompleted { task_id, project_id }`.
    - Si el estado es el mismo, no hace nada y no publica nada.
  - `delete_task(id)`: sus dependencias se borran en cascada.
- **Dependencias:**
  - `add_dep(task_id, blocked_by)` devuelve `Validation` en estos casos:
    - la tarea depende de sí misma;
    - las tareas son de proyectos distintos;
    - la nueva dependencia formaría un ciclo (`would_cycle`).
  - Se permite añadir una dependencia abierta a una tarea que ya está en curso o hecha. La tarea muestra 🔒, pero su estado no cambia. Así la importación de tickets (plan 8) no tiene que seguir un orden.
  - `remove_dep(task_id, blocked_by)`.
- **Lectura:** `project_tasks(project_id) -> ProjectTasks`
  - `milestones: Vec<MilestoneView { milestone, progress, overdue }>`, con `today` según la fecha local del `Clock`.
  - `tasks: Vec<TaskView { task, depends_on: Vec<TaskId>, blocked_by: Vec<TaskId> }>`
  - `progress: Progress`
- El servicio se construye en `app/src-tauri/src/state.rs`, junto a los demás.

### Eventos (`crates/core/src/events.rs`)
- `TaskCompleted { task_id, project_id }`: lo pide el spec original y lo usará la software factory.
- `TasksChanged { project_id }`.

### Dashboard
- `DashboardService` recibe `Arc<dyn TaskRepo>` y añade `progress: Progress` a cada `ProjectSummary` (`counted = 0` si el proyecto no tiene tareas).
- No depende del rango de 7/30/90 días, porque es el estado actual.

### App (`app/src-tauri`)
- Comandos síncronos en `commands.rs`, registrados en `lib.rs`:
  - `project_tasks`
  - `milestone_create`, `milestone_update`, `milestone_delete`
  - `task_create`, `task_update`, `task_move`, `task_set_status`, `task_delete`
  - `task_dep_add`, `task_dep_remove`
- `usage_events.rs` reenvía `TasksChanged` como `tasks://changed { projectId }`. Es un evento aparte de `usage://recorded` porque ese exige `session_id`.

## Frontend (`app/src`)
- **`types.ts` y `api.ts`:** los DTOs (`ProjectTasks`, `TaskView`, `MilestoneView`, `Progress`, `TaskStatus`) y un wrapper por comando. `onTasksChanged(cb)` va junto a `onUsage`.
- **`tasks.ts` + `tasks.test.ts`:** lógica pura, sin React.
  - `STATUS_LABEL`: Backlog, Falta info, Lista, En curso, En revisión, Hecha, Descartada.
  - `formatProgress` devuelve "12/20 · 60 %" o "—".
  - `wouldCycle(tasks, taskId, candidate)` usa `depends_on`.
  - `groupByMilestone` agrupa las tareas por hito y añade al final el grupo "Sin hito".
- **`ProjectView.tsx`:** dos pestañas, **Tareas | Métricas**, debajo del encabezado. La pestaña elegida se recuerda en `prefs.ts`. Métricas es el `MetricsPanel` actual.
- **`components/tasks/TasksPanel.tsx`:**
  - Consulta `["tasks", projectId]`.
  - La cabecera tiene la barra de avance del proyecto, **+ Hito** y la casilla "Ocultar terminadas". Esa casilla oculta las tareas `done` y `wontfix` y se recuerda en `prefs.ts`.
- **`MilestoneGroup.tsx`:**
  - La cabecera muestra el título, la fecha límite, la etiqueta "vencido" en rojo cuando corresponde y la barra de avance del hito.
  - Al final de cada grupo (también en "Sin hito") hay un campo "Nueva tarea…": con Enter se crea la tarea en ese grupo.
  - Las acciones son Editar (formulario en línea con título y `<input type="date">` que se puede dejar vacío) y Borrar.
  - Al borrar, la confirmación dice "Sus N tareas pasarán a Sin hito".
- **`TaskRow.tsx`:**
  - Muestra el título, un `<select>` de estado, el chip 🤖/👤 si tiene asignado y 🔒 si está bloqueada (`title="Bloqueada por: A, B"`), además de las flechas ↑/↓.
  - Si el backend rechaza el cambio de estado, el `select` vuelve a su valor y el error se muestra en línea.
  - Las tareas `done` y `wontfix` se ven atenuadas.
- **`TaskEditor.tsx`:** se despliega en línea al hacer clic en el título. Contiene:
  - título, `body` (`<textarea>` de texto plano), hito y asignado (ninguno, agente o humano);
  - **Dependencias**: una lista con ✕ y un `<select>` "Añadir dependencia". Las opciones que formarían un ciclo aparecen deshabilitadas;
  - los botones Guardar, Cancelar y Borrar tarea (con confirmación).
- **Dashboard:** `SummaryTable` gana una columna **Avance** con una mini barra y `done/counted`. Muestra "—" si el proyecto no tiene tareas.
- **`App.tsx`:** con `tasks://changed` se invalidan `["tasks", projectId]` y `["dashboard"]`.

## Errores y casos raros
- **Pasar a `in_progress`, `review` o `done` una tarea bloqueada:** se rechaza con la lista de las tareas que la bloquean. La interfaz recupera el estado anterior.
- **Dependencia descartada (`wontfix`):** no bloquea.
- **Tarea en curso o hecha a la que se le añade una dependencia abierta:** se permite, se muestra 🔒 y su estado no cambia.
- **Una tarea vuelve de `done` a otro estado:** se borra `done_at`. Las tareas que dependían de ella vuelven a estar bloqueadas, pero sus estados no cambian.
- **Borrar una tarea:** se borran sus dependencias en los dos sentidos. Las tareas que dependían de ella pueden quedar desbloqueadas.
- **Hito sin tareas:** el avance es "—" y nunca está vencido.
- **Proyecto archivado:** sus tareas se conservan. El dashboard solo lista proyectos activos, como ahora.
- **Varias operaciones a la vez desde la interfaz:** la conexión es única (`Mutex`), así que se ejecutan en serie. `move_task` hace la lectura y el intercambio dentro de una sola transacción del repo (`swap_positions`).

## Pruebas
- **core (TDD):**
  - `blockers` cubre una dependencia `done`, una `wontfix` y una abierta.
  - `would_cycle` cubre una dependencia de la tarea consigo misma, un ciclo directo, un ciclo transitivo y un grafo en diamante, que no es un ciclo.
  - `progress` cubre el caso vacío, un proyecto solo con tareas `wontfix` y un caso mixto.
  - `Milestone::overdue` cubre un hito sin fecha, uno con fecha futura, uno vencido con tareas abiertas y uno vencido con todas sus tareas hechas.
  - `TaskService` con los repos de prueba:
    - la tarea creada queda al final de su hito;
    - un hito de otro proyecto da error;
    - `set_status` bloqueado da error, `done_at` se fija y se borra, se publica `TaskCompleted` una sola vez y un estado repetido no publica nada;
    - `add_dep` comprueba el ciclo, las tareas de proyectos distintos y la idempotencia;
    - `move_task` funciona en los extremos;
    - `project_tasks` devuelve `blocked_by` y `depends_on` correctos;
    - se publica `TasksChanged` en cada operación que modifica datos.
- **adapter-sqlite:**
  - CRUD de hitos y tareas.
  - `ON DELETE SET NULL` al borrar un hito y `CASCADE` en `task_deps` al borrar una tarea.
  - `progress_by_project`.
  - `swap_positions`.
  - La migración 007 sobre una base con datos del plan 5.
- **vitest:** `formatProgress`, `wouldCycle` y `groupByMilestone` (orden y grupo "Sin hito").
- **Manual (última task):**
  1. Crear un hito con fecha de ayer y dos tareas, A y B, con B dependiente de A. Pasar B a "En curso" da error y B muestra 🔒.
  2. Pasar A a "Hecha": B se desbloquea y el hito aparece como vencido mientras B siga abierta.
  3. Al descartar B, el avance pasa a 1/1 · 100 % y el hito deja de estar vencido.
  4. Borrar el hito: las tareas pasan a "Sin hito".
  5. Intentar crear un ciclo: la opción aparece deshabilitada.
  6. El dashboard muestra la columna Avance.
  7. La consola no muestra errores.
