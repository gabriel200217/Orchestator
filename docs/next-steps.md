# Orchestator — Próximos pasos

Estado al 2026-11-10:
- Plan 1 (proyectos, terminales y tiempo) y plan 2 (telemetría de Claude Code, bus de eventos
  y robustez): en `master` y `origin/master`.
- Plan 3 (dashboard global): en `master` y `origin/master` (`7d4d827`). Dashboard como pantalla
  de inicio, totales partidos en la medianoche local, arranques fallidos fuera del conteo, CSP,
  sidebar accesible y divisor arrastrable de terminales. Verificado en desarrollo y en release.
- Plan 4 (llamadas a herramientas): mergeado en `master` el 2026-11-09. Por sesión de Claude Code
  se guardan las herramientas usadas (nunca su `input`), con tabla ▸ en el historial y sección
  "Herramientas" en el dashboard. Spec y plan en `docs/superpowers/specs|plans/2026-11-09-orchestator-plan4-tool-calls*`.
  En `origin/master` (`3cd9816`).
- Plan 5 (actividad de git): mergeado en `master` el 2026-11-09; en `origin/master` desde el 2026-11-10. Crate `adapter-git`
  (CLI de git), `GitService` con fotos de cambios sin commit al inicio y al cierre de cada sesión
  (tabla `session_pending`, migración 006), columna Git en el historial, bloque Git del proyecto
  y sección Git del dashboard, con desglose por autor. Spec y plan en
  `docs/superpowers/specs|plans/2026-11-09-orchestator-plan5-git-activity*`. Verificado a mano.
- Plan 6 (tareas e hitos): mergeado en `master` y `origin/master` el 2026-11-10 (`57f12a1`).
  Hitos con fecha límite y "vencido", tareas con estados tipo `triage`, asignado (agente/humano),
  dependencias sin ciclos (`task_deps`), regla de bloqueo, orden ↑/↓, avance
  `done / (total − wontfix)` por hito y proyecto (migración 007), pestaña Tareas en la vista de
  proyecto y columna Avance en el dashboard. Spec y plan en
  `docs/superpowers/specs|plans/2026-11-10-orchestator-plan6-tasks*`. Verificado a mano.
- Plan 7 (terminales agrupadas por proyecto): mergeado en `master` y `origin/master` el
  2026-11-10. Cada proyecto muestra solo sus terminales y recuerda su
  última pestaña; el Dashboard ocupa toda la altura sin terminales (las sesiones siguen vivas);
  el sidebar muestra "● N" terminales vivas; archivar pide confirmación y cierra las terminales
  del proyecto. Solo frontend (`app/src/terminals.ts`). Spec y plan en
  `docs/superpowers/specs|plans/2026-11-10-orchestator-plan7-project-terminals*`. Verificado a mano.
- Plan 8a (pipeline de pasos con mattpocock/skills): en la rama `plan8a-steps` el 2026-11-10,
  sin mergear. Plantilla de 9 pasos por proyecto en cadena (setup → grill → research → spec →
  tickets → implement → code_review → pr → verify), estados `pending`/`in_progress`/`review`/
  `done`/`skipped`, bloqueo por dependencias (`step_deps`, migración 008, `sessions.step_id`),
  lanzamiento de Claude Code con prompt inicial (`LaunchCtx.initial_prompt`), el paso pasa a
  "Por revisar" al cerrar la sesión y el usuario lo marca Hecho. Detecta el plugin
  `mattpocock-skills` y el setup del repo (`docs/agents/issue-tracker.md`) y ofrece instalarlo
  en una Shell. Subpestaña Pipeline en la vista de proyecto. Spec y plan en
  `docs/superpowers/specs|plans/2026-11-10-orchestator-plan8a-pipeline-steps*`. Verificado a mano.

## 0. Retomar aquí

1. Planes 1–7 en `origin/master`; plan 8a en la rama `plan8a-steps` (spec y plan del 8a en
   `master`, sin push). Merge y push solo cuando el usuario lo pida.
2. Siguiente: plan 8b, importar los tickets de `to-tickets` como tareas (sección 3), con
   `superpowers:brainstorming` → spec → plan.
3. Orden decidido el 2026-11-10: plan 6 (hecho) → 7 (hecho) → 8a (hecho) → 8b (importar
   tickets) → 9 (kanban) → más agentes → Software factory (secciones 2–4).

### Errores corregidos durante el plan 4
- E1: "Continuar conversación" fallaba con "not found" tras una sesión continuada y cerrada sin
  mensajes (Claude Code no crea transcript hasta el primer mensaje). Ahora `SessionService` recorre
  `resumed_from` hacia atrás hasta la primera sesión con conversación (`3ccd473`). Probado a mano.
- E2: "pedir a Claude que escriba un `.md` no registra costo" no era un fallo de Orchestator; en esas
  sesiones Claude Code nunca recibió un mensaje. Reproducido bien en la sesión `3ae2a787`.

### Nota de entorno
- `pnpm -C app tauri dev` puede fallar con "Port 1420 is already in use" si queda un Vite vivo de
  una ejecución anterior: cerrar ese `node.exe` (`vite.js`) y relanzar.

## 1. Pruebas manuales pendientes de los planes 1–2

1. Abre Claude Code en un proyecto y envía un mensaje: en ~3 s aparece la línea
   "Entrada · Salida · Caché · $" sobre la terminal.
2. Compara el total de tokens de esa sesión con la tabla del panel de métricas.
3. Sal con `/exit` y pulsa **Continuar conversación**: `claude` recuerda la conversación,
   los tokens no se duplican y la sesión aparece con ↻ en la tabla.
4. Cierra una pestaña con ✕: en el Administrador de tareas no queda `node.exe`/`claude.exe` de esa sesión.
5. Con la app abierta, ábrela otra vez: se enfoca la ventana existente.
6. Deja una Shell sin tocar más de 5 min: el tiempo activo queda por debajo del total.
7. Mata la app desde el Administrador de tareas con una sesión abierta y reábrela:
   la sesión aparece "cerrada", no "en curso".
8. Escribe `echo ñandú 🦀` en una Shell: se ve bien.
9. Deja una sesión abierta cruzando la medianoche: al día siguiente el dashboard reparte
   su tiempo entre los dos días.
Verificado el 2026-11-09 (plan 4): sección "Herramientas" del dashboard con histórico, llamadas
nuevas en vivo, filtros por proyecto y 7/30/90 días, orden por Errores y Tiempo total, "Ver todas",
`Skill · nombre`, fila ▸ por sesión en el historial y consola sin errores ni violaciones de CSP.

Pruebas del plan 5 (verificadas el 2026-11-09 en `BE Backend`):
10. Shell → cambiar un archivo y hacer commit → cambiar otro sin commit → cerrar con ✕: la fila
    muestra `1 commit · +N −M · sin commit +X −Y` y el `title`, el autor.
11. El bloque "Git" del proyecto muestra tarjetas y tabla por autor; 7/30/90 días cambian los datos.
12. La sección "Git" del dashboard lista los proyectos con repo, la tabla por autor y
    "N proyecto(s) sin git"; el filtro por proyecto y el clic en el nombre funcionan.
13. En un proyecto sin git no aparece la columna Git y el bloque lo dice.

Pruebas del plan 6 (verificadas el 2026-11-10). Las tareas se crean dentro de un hito con el
cuadro "Nueva tarea" de su recuadro, o se mueven después desde el editor de la tarea:
14. Hito con fecha de ayer, tareas A y B, B depende de A: pasar B a "En curso" muestra
    "validación: bloqueada por: A", el selector vuelve a su valor y B muestra 🔒.
15. Pasar A a "Hecha": B pierde el 🔒 y el hito muestra "vencido".
16. Pasar B a "Descartada": el avance es "1/1 · 100 %" y "vencido" desaparece.
17. En el editor de A, B aparece como "(ciclo)", deshabilitada.
18. Borrar el hito avisa "Sus 2 tareas pasarán a Sin hito" y las tareas pasan a "Sin hito".
19. ↑/↓ reordenan. El botón "Ocultar terminadas" oculta A y B, y se recuerda al cambiar de proyecto.
20. El dashboard muestra la columna Avance ("—" sin tareas) y la consola, sin errores ni violaciones de CSP.

Pruebas del plan 7 (verificadas el 2026-11-10):
21. Dos terminales en A y una en B: cada proyecto muestra solo las suyas y el sidebar, "● 2" y "● 1".
22. Activar la primera pestaña de A, ir a B y volver: sigue activa la primera.
23. En el Dashboard no hay terminales ni divisor; al volver a A, lo escrito sigue en pantalla y hay foco.
24. `exit` en una terminal: el chip baja en uno y la pestaña conserva los botones de reabrir.
25. Cerrar la pestaña activa con ✕: pasa a activa la última que queda en el proyecto.
26. Archivar B con una terminal viva avisa "Se cerrará 1 terminal."; cancelar no cambia nada y
    aceptar no deja `node.exe`/`claude.exe` de esa sesión.
27. La consola no muestra errores.

Pruebas del plan 8a (verificadas el 2026-11-10, subpestaña Pipeline, sin el plugin instalado):
28. Sin el plugin sale el aviso; "Instalar" abre una Shell que ejecuta
    `claude plugin install mattpocock-skills@claude-plugins-official`.
29. "Crear pipeline" crea 9 pasos; solo el primero se puede lanzar y los demás muestran 🔒 con
    el paso que los bloquea en el `title`.
30. "Lanzar" abre la pestaña "Proyecto · Paso" con Claude Code y el prompt enviado; el paso pasa
    a "En curso".
31. Cerrar esa terminal deja el paso "Por revisar", con Hecho y Relanzar.
32. "Hecho" termina el paso y desbloquea el siguiente.
33. "Relanzar" abre otra sesión y el paso vuelve a "En curso".
34. "Saltar" un paso pendiente lo salta y desbloquea el siguiente; "Recuperar" lo devuelve a pendiente.
35. "Editar prompt" guarda el texto y es el que se envía al siguiente lanzamiento.
36. Reiniciar la app con un paso "En curso": al volver, aparece "Por revisar".

Anota lo que falle (qué hiciste, qué esperabas y qué viste) para arreglarlo primero.

## 2. Plan 6 (hecho): tareas e hitos con estados y dependencias

Amplía el flujo 5 del spec original para que sirva de base al kanban (plan 9) sin migrar después.
Los estados siguen el `triage` de mattpocock/skills y las dependencias, el "Blocked by" de `to-tickets`.

- CRUD de hitos y tareas por proyecto.
- Estado de la tarea (`status`): `backlog` (needs-triage) · `needs_info` · `ready` (con
  `assignee_kind`: agente o humano) · `in_progress` · `review` · `done` · `wontfix`.
- Dependencias: `task_deps(task_id, blocked_by)`. Una tarea está bloqueada mientras alguna de
  sus dependencias no esté `done`.
- Avance: `done / (total − wontfix)`. El % de un hito se calcula con sus tareas.
- Evento nuevo `TaskCompleted` en el `EventBus` (`crates/core/src/events.rs`).
- Migración `007_tasks_milestones.sql`:
  - `milestones(id, project_id, title, due)`
  - `tasks(id, project_id, milestone_id?, title, body, status, assignee_kind, created_at, done_at)`
  - `task_deps(task_id, blocked_by)`
- Interfaz: lista agrupada por hito en la vista de proyecto, con selector de estado y % de avance.
  El tablero llega en el plan 9.

## 3. Hitos previos al Software factory (en este orden)

### Plan 7 (hecho): terminales agrupadas por proyecto
- La vista de proyecto muestra solo sus pestañas y el sidebar indica cuántas terminales vivas
  tiene cada proyecto. Se descartó la vista "Todas": el Dashboard no muestra terminales.
- Cambiar de proyecto no cierra sesiones: los `TerminalPane` siguen montados aunque estén ocultos.

### Plan 8: pasos especializados con mattpocock/skills
**8a hecho** (pipeline, detección e instalación de skills, prompt inicial). Queda el **8b**:
importar los tickets (último punto de esta lista). Idea acordada: el ticket se convierte en
tarea, su línea `**Blocked by:**` en filas de `task_deps` y `**Status:** ready-for-agent` en
`ready` con `assignee_kind = agent`.
- Concepto nuevo, **Paso** (rol): agente + skill o prompt inicial + pasos de los que depende.
  Un paso solo se lanza cuando terminan sus dependencias.
- Las skills de [mattpocock/skills](https://github.com/mattpocock/skills) se usan tal cual.
  Orchestator detecta si están instaladas en el proyecto y, si no, ofrece instalarlas.
- Pipeline por defecto:

  | Paso | Skills |
  |---|---|
  | Inicio | `setup-matt-pocock-skills` + `grill-with-docs` |
  | Elegir herramientas | `research` / `prototype` (ADRs) |
  | Creación de issues/tareas | `to-spec` → `to-tickets` |
  | Implementación (paso implícito entre tareas y test) | `implement` / `implement-spec` + `tdd` |
  | Test | `tdd` + `code-review` |
  | Despliegue | `pr` (+ `wizard` para lo que solo puede hacer un humano) |
  | Verificación de estado | `triage` + `retro` |

- `LaunchCtx` (`crates/core/src/ports/agent.rs`) gana un prompt inicial para que `ClaudeCodeAgent`
  arranque con, por ejemplo, `claude "/to-tickets ..."`.
- Importar los tickets que deja `to-tickets` en `.scratch/<feature>/issues/*.md`: cada ticket se
  convierte en una tarea y su línea "Blocked by" en filas de `task_deps`.

### Plan 9: kanban interno
- Tablero por proyecto con una columna por estado del plan 6 y arrastrar y soltar. Marca las
  tareas bloqueadas y la "frontera" (listas y sin bloqueos).
- Desde una tarjeta se lanza el paso o agente que le corresponde. La sesión queda enlazada con la
  tarea (`sessions.task_id`): la tarea pasa a `in_progress` al abrir la sesión y a `review` al cerrarla.
- Resumen del kanban en el dashboard.

## 4. Planes posteriores

- **Más agentes con telemetría:** Codex, Gemini… cada uno es un crate que implementa `AgentAdapter::telemetry()`.
- **Software factory:** plugins (WASM) suscritos al `EventBus` y orquestación multi-agente
  automática sobre el pipeline del plan 8 y el kanban del plan 9 (p. ej. trabajar la frontera de
  tareas en paralelo, como `implement-spec`).

## 5. Mejoras menores anotadas en las revisiones

- `user_version` negativo o más nuevo: ya protegido; falta `busy_timeout` si algún día hay dos conexiones.
- Si un cierre coincide con un guardado, el tiempo activo puede contar unos ms de más (sin impacto práctico).
- El bundle del frontend pesa unos 610 kB por xterm; se podría dividir en trozos (code-splitting).
- Una sesión abierta y cerrada en menos de 1 s sin código de salida cuenta como arranque fallido y no aparece en el historial.
- Un `tool_result` cuyo `tool_use` está en otro transcript (sesión continuada) se ignora.
- Git: un mismo autor con dos emails aparece dos veces (no se aplica `.mailmap`).
- Git: los archivos sin seguimiento no cuentan en "sin commit" hasta que se commitean.
- Git: si la app se cae a mitad de sesión, esa sesión queda con "sin commit ?".
- Tareas: con "Ocultar terminadas", ↑/↓ pueden intercambiar con una tarea oculta.
- Pipeline: dos clics rápidos en Lanzar abren dos sesiones del mismo paso (cualquiera de las dos lo deja Por revisar).
- En release no hay DevTools: si algún día se necesita depurar la CSP allí, activar la feature `devtools` de Tauri en un build de prueba.

## 6. Cómo retomar con Claude

Abre Claude Code en `E:\Orchestator` y pide, por ejemplo:
"Lee docs/next-steps.md y continúa por la sección 0".
Los specs y planes anteriores están en `docs/superpowers/specs/` y `docs/superpowers/plans/`.
