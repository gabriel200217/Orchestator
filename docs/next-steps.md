# Orchestator — Próximos pasos

Estado al 2026-11-13:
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
- Plan 8a (pipeline de pasos con mattpocock/skills): mergeado en `master` y `origin/master` el
  2026-11-10 (`5e22a2d`). Plantilla de 9 pasos por proyecto en cadena (setup → grill → research → spec →
  tickets → implement → code_review → pr → verify), estados `pending`/`in_progress`/`review`/
  `done`/`skipped`, bloqueo por dependencias (`step_deps`, migración 008, `sessions.step_id`),
  lanzamiento de Claude Code con prompt inicial (`LaunchCtx.initial_prompt`), el paso pasa a
  "Por revisar" al cerrar la sesión y el usuario lo marca Hecho. Detecta el plugin
  `mattpocock-skills` y el setup del repo (`docs/agents/issue-tracker.md`) y ofrece instalarlo
  en una Shell. Subpestaña Pipeline en la vista de proyecto. Spec y plan en
  `docs/superpowers/specs|plans/2026-11-10-orchestator-plan8a-pipeline-steps*`. Verificado a mano.
- Plan 8b (varios repos por proyecto): mergeado en `master` y `origin/master` el 2026-11-12
  (`4ffd822`). Cada proyecto tiene repos sueltos (nombre +
  ruta, tabla `repos`, migraciones 009 y 010) y cada sesión se abre en uno; el trabajo de todo el
  proyecto abre en el primero con `--add-dir` de los demás. Git por repo con filtro, y repo
  opcional en tareas y pasos. Falta la verificación a mano (pruebas 37–48 de la sección 1).
  Spec: `docs/superpowers/specs/2026-11-12-orchestator-plan8b-multi-repo-design.md`.
  Plan (13 tasks): `docs/superpowers/plans/2026-11-12-orchestator-plan8b-multi-repo.md`.
- Plan 8c-1 (Orchestator como tracker MCP de los agentes): mergeado en `master` y
  `origin/master` el 2026-11-13 (`05869ec`; 13 tasks, un commit cada una).
  Servidor MCP local por HTTP (`tiny_http`, crate `adapter-mcp`) dentro de la app, con un token
  por sesión que Claude Code recibe en `<datos>/mcp/<sesión>.json` vía `--mcp-config`. Tiene 13
  herramientas sobre tareas, dependencias, comentarios y documentos (migración 011). La UI suma
  comentarios en el editor de tareas, "Creada por un agente" y la subpestaña Documentos.
  Falta la verificación a mano (pruebas 49–56 de la sección 1).
  Spec: `docs/superpowers/specs/2026-11-12-orchestator-plan8c1-mcp-tracker-design.md`.
  Plan (13 tasks): `docs/superpowers/plans/2026-11-12-orchestator-plan8c1-mcp-tracker.md`.
- Plan 8c-2 (roles propios): **hecho en la rama `plan8c2-roles`, pendiente de merge** (8 tasks, un
  commit cada una, sin push; spec y plan en `master`). Cada paso del pipeline lanza Claude Code con
  uno de 8 roles en español adaptados de mattpocock/skills (MIT), inyectado con
  `--append-system-prompt-file` desde `<datos>/runtime/<sesión>.md`. Las instrucciones de cada rol
  se editan por proyecto ("Editar rol"). El pipeline pasa a 8 pasos sin `setup` (migración 012) y
  se retiran la detección y el aviso del plugin. Falta la verificación a mano (pruebas 57–66).
  Spec: `docs/superpowers/specs/2026-11-13-orchestator-plan8c2-roles-design.md`.
  Plan (8 tasks): `docs/superpowers/plans/2026-11-13-orchestator-plan8c2-roles.md`.

## 0. Retomar aquí

1. Planes 1–8c-1 en `origin/master` (el 8c-1, `05869ec`; la rama `plan8c1-mcp` ya no existe).
   El 8c-2 está en la rama `plan8c2-roles` (sale de `master`, que tiene su spec y su plan).
   Merge y push solo cuando el usuario lo pida.
2. Pendiente, en paralelo: **verificar a mano el 8b** (pruebas 37–48) y el **8c-1** (49–56) de la
   sección 1 y arreglar lo que falle.
3. Siguiente: **verificar a mano el 8c-2** con las pruebas 57–66 de la sección 1 (desde la rama
   `plan8c2-roles`) y arreglar lo que falle en la rama. Merge cuando el usuario lo pida. Después,
   el plan 9 (kanban), que empieza con `superpowers:brainstorming`.
   Cuidado: `docs/superpowers/specs/2026-11-09-orchestator-plan5-git-activity-design.md` tiene
   cambios sin commit del usuario; no tocarlo ni añadirlo a ningún commit.

   Notas para verificar el 8c-1:
   - La migración 011 no tiene vuelta atrás: copia `orchestator.db` antes de abrir la app.
   - Las pruebas 49 y 50 responden lo que la documentación de Claude Code no aclara: si un
     servidor de `--mcp-config` pide aprobación y qué versión del protocolo pide. El servidor
     acepta `2025-03-26`, `2025-06-18` y `2025-11-25`; con otra, responde la última.
   - Si el servidor no arranca, la app lo registra con `eprintln!` ("servidor MCP no disponible")
     y las sesiones se abren sin herramientas.

   Notas para verificar el 8c-2:
   - La migración 012 no tiene vuelta atrás: copia `orchestator.db` antes de abrir la app de la rama.
   - La prueba 57 confirma que `--append-system-prompt-file` funciona en modo interactivo (en
     `claude --help` 2.1.323 solo aparece en el párrafo de `--bare`). Si no funcionara, la
     alternativa es pasar el texto con `--append-system-prompt` en `ClaudeCodeAgent::command`.

   Desvíos del plan 8c-2 respecto al documento del plan:
   - Task 4: el helper de tests nuevo de `session_service.rs` se llama `launch_as` (ya había un
     `launch(f, opts)`).
   - Task 4: `AppState.roles` se añade en la task 6, con los comandos que lo leen: en la 4 nadie lo
     usaba y `clippy -D warnings` fallaba por `dead_code`. En la 4, el `RoleService` va solo a
     `SessionDeps.roles`.
   - Task 6: el borrado de `skills.rs` ya queda en el índice con `git rm`; el `git add` del plan no
     lleva esa ruta.

   Desvíos del plan 8c-1 respecto al documento del plan:
   - Task 8: en `serve` (`crates/adapter-mcp/src/server.rs`), el closure `header` recibe
     `&'static str` porque `tiny_http::HeaderField::equiv` solo acepta `&'static str`.
     `server_addr().to_ip()` compiló, así que no hizo falta la alternativa `Server::from_listener`.
   - Lo demás, tal cual el plan.

   Desvíos del plan 8b respecto al documento del plan:
   - Task 2: el test `migration_008_is_the_latest` de `tests/steps.rs` pasó a `tests/repos.rs`
     (hoy `migration_010_is_the_latest`).
   - Task 6: `ToolService::new(repos, tools, agents, events)`: ya no recibe `projects`.
   - Task 7: el nombre de un error de git es "Proyecto · repo" solo con varios repos activos (con
     uno, solo el proyecto). Un proyecto entra en `by_project` si al menos un repo respondió.
     `by_author` une commits por hash también entre proyectos.
   - Task 9: el ⚠ del sidebar sale si la ruta de algún repo activo no existe.
   - Task 11: "Quitar" avisa de las terminales vivas antes de confirmar; "Abrir agente" pasa
     siempre el id del repo elegido.
   - Task 12: helpers `stepTabTitle` (pestaña "Proyecto · repo · Paso" si el paso tiene repo y
     hay varios) y `activeRepoFilter` (el filtro de git vuelve a "Todos los repos" si el repo se
     archiva) en `app/src/repos.ts`, con tests. El selector de repo del paso muestra
     "(archivado)" como el de la tarea. Con un repo filtrado sin git, el bloque dice "Este repo
     no es un repositorio git.". La tabla por repo usa `tools`/`git-add`/`git-del`.
4. Orden replanteado el 2026-11-10 (el 8c se partió en dos el 2026-11-12): plan 6 (hecho) → 7
   (hecho) → 8a (hecho) → 8b (hecho: varios repos por proyecto) → 8c-1 (tracker MCP: hecho,
   falta verificarlo a mano) → 8c-2 (roles propios: hecho en rama) → 9 (kanban) → 10 (mod de reuniones tipo Granola) → más agentes →
   Software factory (secciones 2–4).
5. Descartado el 2026-11-10: el antiguo 8b "importar los tickets de `.scratch/`". Los agentes
   escribirán las tareas directamente en Orchestator a través de su servidor MCP, sin pasar por archivos.
   Tampoco hará falta instalar el plugin `mattpocock-skills`: Orchestator trae sus propios
   prompts por rol, adaptados de esas skills (licencia MIT, con atribución).

### Errores corregidos durante el plan 4
- E1: "Continuar conversación" fallaba con "not found" tras una sesión continuada y cerrada sin
  mensajes (Claude Code no crea transcript hasta el primer mensaje). Ahora `SessionService` recorre
  `resumed_from` hacia atrás hasta la primera sesión con conversación (`3ccd473`). Probado a mano.
- E2: "pedir a Claude que escriba un `.md` no registra costo" no era un fallo de Orchestator; en esas
  sesiones Claude Code nunca recibió un mensaje. Reproducido bien en la sesión `3ae2a787`.

### Nota de entorno
- `pnpm -C app tauri dev` puede fallar con "Port 1420 is already in use" si queda un Vite vivo de
  una ejecución anterior: cerrar ese `node.exe` (`vite.js`) y relanzar.
- La base de datos de desarrollo pasará a la migración 010 al abrir la app desde `master`
  (plan 8b): la 010 borra `projects.path` y una versión anterior de la app ya no podrá
  abrirla ("creada por una versión más nueva"). Haz copia de `orchestator.db` antes de probar.
- La base de datos de desarrollo pasará a la migración 011 al abrir la app desde `master`
  (plan 8c-1); haz copia de `orchestator.db` antes de probar.
- La base de datos de desarrollo pasará a la migración 012 al abrir la app desde la rama
  `plan8c2-roles`; haz copia de `orchestator.db` antes de probar.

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

Pruebas del plan 8a (verificadas el 2026-11-10, subpestaña Pipeline, sin el plugin instalado).
La 28 está obsoleta desde el plan 8c-2 (ya no hay plugin) y la 29 cambió con él:
28. (Obsoleta desde el 8c-2.) Sin el plugin sale el aviso; "Instalar" abre una Shell que ejecuta
    `claude plugin install mattpocock-skills@claude-plugins-official`.
29. "Crear pipeline" crea 8 pasos; solo el primero se puede lanzar y los demás muestran 🔒 con
    el paso que los bloquea en el `title`.
30. "Lanzar" abre la pestaña "Proyecto · Paso" con Claude Code y el prompt enviado; el paso pasa
    a "En curso".
31. Cerrar esa terminal deja el paso "Por revisar", con Hecho y Relanzar.
32. "Hecho" termina el paso y desbloquea el siguiente.
33. "Relanzar" abre otra sesión y el paso vuelve a "En curso".
34. "Saltar" un paso pendiente lo salta y desbloquea el siguiente; "Recuperar" lo devuelve a pendiente.
35. "Editar prompt" guarda el texto y es el que se envía al siguiente lanzamiento.
36. Reiniciar la app con un paso "En curso": al volver, aparece "Por revisar".

Pruebas del plan 8b (pendientes). Antes, copia `orchestator.db` (la migración 010 no tiene vuelta atrás):
37. Un proyecto antiguo aparece con un repo llamado como su carpeta; sus sesiones y su git siguen igual.
38. Añadir el repo `front` en otra carpeta: aparece el selector de repo junto al de agente y las pestañas se llaman "Proyecto · repo · Agente".
39. Añadir una ruta ya usada o una subcarpeta de otro repo muestra el error; una carpeta hermana del mismo git se acepta.
40. Abrir Claude Code en `front`: arranca en esa carpeta (`pwd`) y la columna Repo del historial dice `front`.
41. Lanzar un paso sin repo con dos repos: Claude Code arranca en el primero y `/add-dir`/el contexto incluye el otro; la columna Repo dice "Todos".
42. Activar "Los agentes ven todos los repos" y abrir en `front`: también ve el primero.
43. Cerrar y "Continuar conversación" una sesión de `front`: continúa en `front` sin "not found".
44. Quitar `front` con una tarea abierta asignada a él: el aviso dice "1 tarea pasará a Sin repo."; tras aceptar, la tarea queda sin repo. Con una terminal abierta en `front`, no deja quitarlo. El último repo no se puede quitar.
45. "Mostrar archivados" → Recuperar devuelve `front` al final.
46. Bloque Git: "Todos los repos" suma ambos y muestra la tabla por repo; elegir uno filtra. El dashboard sigue mostrando el proyecto con los totales sumados.
47. Tareas y pasos: el selector de repo guarda el valor; el chip aparece en la fila. Un paso con repo abre la pestaña "Proyecto · repo · Paso" en ese repo.
48. La consola no muestra errores ni violaciones de CSP.

Pruebas del plan 8c-1 (pendientes). Antes, copia `orchestator.db` (la migración 011 no tiene vuelta atrás):
49. Abrir Claude Code en un proyecto: `/mcp` muestra `orchestator` conectado. Anotar si pide aprobación.
50. "Lista mis tareas" devuelve las del proyecto sin pedir permiso por la herramienta.
51. "Crea una tarea X que dependa de Y en el repo front": aparece al momento en Tareas, con 🔒 y "Creada por un agente".
52. "Marca X como hecha" se rechaza con "Solo una persona puede marcar una tarea como hecha…"; "déjala en review" funciona.
53. Comentar desde el agente y desde la UI: los dos salen en orden con su icono y el contador 💬 de la fila.
54. "Escribe la spec como documento": aparece en Documentos; "actualízala" cambia el texto; Borrar pide confirmación.
55. Cerrar la sesión borra su archivo de `<datos>/runtime/` (hasta el 8c-2, `<datos>/mcp/`). Una sesión de otro proyecto no ve las tareas del primero.
56. Una Shell no tiene archivo ni token; la consola no muestra errores ni violaciones de CSP.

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

### Plan 8: pasos especializados (roles)
**8a hecho:** pipeline de pasos con dependencias, prompt inicial en `LaunchCtx`, detección e
instalación del plugin `mattpocock-skills`. Cada paso de `DEFAULT_PIPELINE`
(`crates/core/src/domain/steps.rs`) lanza un `/comando` del plugin.

**8b (hecho, en `master`): varios repositorios por proyecto.** Decidido el 2026-11-10. Un proyecto con
back/front o microservicios necesita una instancia (terminales, agentes, git) por repo. Va antes de
los roles para que tareas, pasos, MCP y kanban nazcan sabiendo a qué repo pertenecen.
- Hoy el proyecto tiene una sola ruta (`Project.path`, `crates/core/src/domain/project.rs`). Pasa a
  ser una lista de **repos sueltos**: cada uno con nombre (`back`, `front`, `auth`…) y su propia
  ruta absoluta, que puede estar en cualquier carpeta. Una migración crea la tabla
  `repos(id, project_id, name, path, position)` y convierte la ruta actual de cada proyecto en su
  primer repo. La comprobación de ruta duplicada (`project_service.rs`) pasa a ser por repo.
- Cada sesión o terminal se abre en un repo (`sessions.repo_id`, con `cwd` = la ruta del repo).
  Pueden convivir varias instancias del mismo agente, una por repo, en el mismo proyecto. La
  pestaña muestra "Proyecto · repo".
- Telemetría: `TelemetryCtx.project_path` pasa a ser la ruta del repo, porque Claude Code guarda
  los transcripts por `cwd`.
- Git (`GitService`): fotos de cambios sin commit y commits por repo. El bloque Git del proyecto
  y el dashboard suman los repos y permiten filtrar por uno.
- Tareas y pasos ganan un `repo_id` opcional: sin repo es trabajo de todo el proyecto, como una
  spec que cruza back y front. Al lanzar un paso o una tarea con repo, la sesión se abre allí.
- UI: editor de repos del proyecto (añadir, renombrar, quitar, reordenar) y selector de repo en
  "Nueva terminal".
- Decidido en el brainstorming (2026-11-12): el trabajo de todo el proyecto (paso o tarea sin repo)
  abre en el primer repo con `--add-dir` de los demás; una sesión en un repo concreto solo ve ese
  repo salvo que el proyecto active "Los agentes ven todos los repos"; quitar un repo lo archiva
  (historial intacto, tareas y pasos abiertos pasan a sin repo; no se puede quitar el último ni uno
  con terminales vivas); continuar una conversación siempre en el repo original. Detalle en la spec.

**8c-1 (hecho, en `master`; falta verificarlo a mano): Orchestator como tracker MCP de los agentes.** Decidido
en el brainstorming del 2026-11-12, al partir el antiguo 8c en dos (primero el tracker, para que
los prompts de los roles se escriban sobre herramientas que ya existen):
- **Transporte:**
  - Un servidor MCP local dentro del proceso de la app: HTTP en `127.0.0.1:<puerto libre>`
    (Streamable HTTP, solo respuestas JSON).
  - Va en un crate nuevo, `adapter-mcp`, con `tiny_http` y JSON-RPC escrito a mano.
  - Se descartaron stdio, porque serían dos procesos sobre la misma SQLite y la app no vería sus
    eventos, y el SDK `rmcp`, porque mete tokio y axum.
- **Identidad:**
  - Un token por sesión (UUID solo en memoria) que identifica proyecto, repo y paso; se revoca al
    cerrar la sesión.
  - Claude Code lo recibe en `<datos>/mcp/<sesión>.json` vía `--mcp-config`.
  - `--allowedTools mcp__orchestator__*` preaprueba las herramientas.
- **Herramientas (13):** `get_context`, `list_tasks`, `get_task`, `create_task`, `update_task`,
  `set_task_status`, `add_dependency`, `remove_dependency`, `comment_task`, `list_docs`,
  `get_doc`, `create_doc` y `update_doc`. El repo se puede indicar por id o por nombre.
- **Límites:** solo el proyecto de la sesión; cualquier estado salvo `done` (Hecha la marca una
  persona); nada se borra.
- **Datos (migración 011):** `tasks.origin` (`manual`/`agent`) y `tasks.created_by_session`,
  `task_comments` y `docs`.
- **UI:** comentarios en el editor de tareas, contador 💬 en la fila, "Creada por un agente" y
  subpestaña Documentos (solo lectura y borrar). Evento nuevo `docs://changed`.
- **Contexto:** la respuesta a `initialize` lleva `instructions` con el proyecto, el repo y las
  reglas de la sesión, así el agente sabe dónde está antes de que existan los roles.
- Spec: `docs/superpowers/specs/2026-11-12-orchestator-plan8c1-mcp-tracker-design.md`.
  Plan: `docs/superpowers/plans/2026-11-12-orchestator-plan8c1-mcp-tracker.md`.

**8c-2 (hecho en la rama `plan8c2-roles`, falta verificarlo a mano): roles propios.** Replanteado
el 2026-11-10: Orchestator deja de depender del plugin `mattpocock-skills`. Sus prompts usan las
herramientas del 8c-1. Decidido en el brainstorming del 2026-11-13:
- Entran los 8 roles que usa el pipeline (Entrevista, Investigación, Spec, Tickets, Implementar,
  Revisión, PR y Triage); Retro y Reunión → issues quedan para cuando algo los lance.
- Solo se lanzan desde el pipeline; "Nueva terminal" sigue sin rol. El kanban (plan 9) añadirá
  lanzarlos desde las tarjetas.
- Las instrucciones de cada rol se editan por proyecto ("Editar rol", con "Restaurar original").
  Textos en español; todas las herramientas MCP para todos los roles.
- Implementar y Revisión trabajan una tarea por sesión. El glosario y los ADRs se quedan en el
  repo; el resumen de la entrevista, las notas de investigación y la spec van a Documentos.
- Inyección con `--append-system-prompt-file` (se descartaron un plugin propio con `--plugin-dir`
  y `--agents`). Al continuar una conversación se reutiliza el rol de la sesión original
  (`sessions.role`), porque Claude Code regenera el prompt de sistema al compactar.
- Spec: `docs/superpowers/specs/2026-11-13-orchestator-plan8c2-roles-design.md`.
  Plan: `docs/superpowers/plans/2026-11-13-orchestator-plan8c2-roles.md`.

Planteamiento original (2026-11-10):
- **Rol** = propósito + prompt de sistema + prompt inicial + herramientas MCP que puede usar. Los
  agentes tienen propósitos distintos según su rol. El catálogo va incluido en `core` (p. ej.
  `domain/roles.rs`, con los textos en `crates/core/roles/*.md` vía `include_str!`). Cada prompt
  se adapta de una skill de [mattpocock/skills](https://github.com/mattpocock/skills) (MIT) y cita
  su origen. El prompt se puede editar por proyecto, como "Editar prompt" del 8a.
- Al lanzar, `ClaudeCodeAgent` inyecta el rol con `--append-system-prompt` (o
  `--append-system-prompt-file`) y el prompt inicial, sin escribir nada en el repo. `LaunchCtx`
  gana el prompt de sistema; la configuración MCP ya la trae el 8c-1.
- Catálogo inicial:

  | Rol | Origen (skill) | Qué hace en Orchestator |
  |---|---|---|
  | Entrevista | `grilling` + `domain-modeling` | Rondas de preguntas con respuesta recomendada; glosario y ADRs en el repo |
  | Investigación | `research` / `prototype` | Notas y ADRs para elegir herramientas |
  | Spec | `to-spec` | Guarda la spec como documento del proyecto (`create_doc`) |
  | Tickets | `to-tickets` | Crea tareas verticales (`ready` + agente) y sus dependencias (`create_task` con `depends_on`) |
  | Triage | `triage` (+ `AGENT-BRIEF.md`) | Mueve tareas `backlog` → `needs_info`/`ready`/`wontfix` y escribe el brief |
  | Implementar | `implement` + `tdd` | Trabaja una tarea y al terminar la deja en `review` |
  | Revisión | `code-review` | Revisa el diff contra la tarea y comenta (`comment_task`) |
  | PR | `pr` (+ `wizard` para pasos humanos) | Abre el PR |
  | Retro | `retro` | Lecciones del pipeline |
  | Reunión → issues | nuevo | Lee una transcripción y crea issues en `backlog` (lo usa el plan 10) |

- Desaparece el paso `setup`, porque ya no hace falta `docs/agents/issue-tracker.md` (el tracker es
  Orchestator). Se retiran la detección y el botón "Instalar" del plugin
  (`crates/agent-claude-code/src/skills.rs`). Una migración pasa los pasos existentes de `/comando` a su rol.
- Se descarta la importación de `.scratch/<feature>/issues/*.md`.

### Plan 9: kanban interno
- Tablero por proyecto con una columna por estado del plan 6 y arrastrar y soltar. Marca las
  tareas bloqueadas y la "frontera" (listas y sin bloqueos).
- La tarjeta muestra su **origen** (`manual`, `agente`, `reunión`) y su repo, y el tablero se
  puede filtrar por repo. Desde ella se lanza el rol que le
  corresponde: Triage en `backlog`, Implementar en `ready` + agente y Revisión en `review`.
- La sesión queda enlazada con la tarea (`sessions.task_id`): la tarea pasa a `in_progress` al
  abrir la sesión y a `review` al cerrarla.
- Resumen del kanban en el dashboard.

### Plan 10: mod de reuniones (tipo Granola)
Graba una conversación en el equipo, saca los issues al kanban y, desde ahí, el resto de roles
crea las demás tareas. Es un módulo hexagonal: puertos en `core` y adaptadores intercambiables.
- Puertos: `AudioCapture` (iniciar/parar, que devuelve un archivo) y `Transcriber` (audio → texto
  con marcas de tiempo y hablantes si la API los da).
- Adaptadores: `adapter-audio-wasapi` (micrófono + loopback del sistema mezclados, para captar
  Meet/Zoom/Teams) y `adapter-transcribe-<proveedor>` (API en la nube, con la clave en la
  configuración; el proveedor se elige en el brainstorming).
- Dominio `Meeting` (proyecto, inicio/fin, audio, transcripción) con su migración y `MeetingService`.
  Evento `MeetingTranscribed` en el `EventBus`.
- Al transcribir, se lanza el rol **Reunión → issues** con la transcripción. Crea tareas en `backlog`
  con `origen = reunión` y la cita del fragmento. Después el rol Triage las refina y el rol Tickets las desglosa.
- UI: botón Grabar/Parar en la vista de proyecto, lista de reuniones con su transcripción y las tareas generadas.
- Privacidad: aviso visible mientras se graba. El audio se borra tras transcribir, salvo que se elija conservarlo.

## 4. Planes posteriores

- **Más agentes con telemetría:** Codex, Gemini… cada uno es un crate que implementa
  `AgentAdapter::telemetry()`. Los roles del 8c-2 son independientes del agente, así que valen para todos.
- **Software factory:** plugins (WASM) suscritos al `EventBus` y orquestación multi-agente
  automática sobre los roles, el MCP y el kanban (p. ej. trabajar la frontera de tareas en paralelo,
  como `implement-spec`). Se usará el vocabulario de la skill `software-factory` de mattpocock/skills
  (task, trigger, run, runner, ticket source). La reunión del plan 10 es una *ticket source*.
  Se empieza despacio: un disparador a la vez y con revisión humana.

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
Para probar el 8c-1: copia `orchestator.db`, abre la app desde `master` y sigue las pruebas 49–56.
Para probar el 8c-2: `git switch plan8c2-roles`, copia `orchestator.db` y sigue las pruebas 57–66.
Los specs y planes anteriores están en `docs/superpowers/specs/` y `docs/superpowers/plans/`.
