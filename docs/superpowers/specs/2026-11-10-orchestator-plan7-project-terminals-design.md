# Orchestator — Plan 7: Terminales agrupadas por proyecto

Fecha: 2026-11-10

## Contexto

Hoy las pestañas de terminal forman una sola fila global (`tabs`/`activeKey` en `app/src/App.tsx`).
Al estar en el proyecto A se ven también las terminales del proyecto B, y no hay forma de saber
desde el sidebar qué proyectos tienen sesiones en marcha. Cada `TerminalTab` ya lleva su
`projectId`, y cada `TerminalPane` mantiene su sesión PTY mientras está montado: desmontarlo llama
a `closeSession`.

### Decisiones del usuario
- En la vista de un proyecto solo se ven las terminales de ese proyecto.
- En el Dashboard no se ve ninguna terminal: el Dashboard ocupa toda la altura. Las sesiones de
  los proyectos siguen vivas en segundo plano.
- El sidebar muestra un contador de terminales vivas por proyecto ("● N"). Las pestañas
  terminadas no cuentan y el chip no aparece con N = 0.
- Al volver a un proyecto queda activa la última pestaña que se usó en él (en memoria, mientras
  la app esté abierta).
- Archivar un proyecto con terminales vivas avisa ("Se cerrarán N terminales") y, si el
  archivado tiene éxito, las cierra.
- Enfoque: un único estado global de pestañas en `App.tsx`, filtrado al pintar (no un
  `TerminalTabs` por proyecto ni un store aparte).

## Alcance

Solo frontend. No cambian el backend, la base de datos ni los comandos de Tauri.

Fuera de alcance: vista "Todas", persistir pestañas entre reinicios de la app, arrastrar pestañas
entre proyectos, cerrar terminales cuando un proyecto se archiva desde otro lugar que no sea
`ProjectView` (hoy no existe ningún otro).

## Lógica pura (`app/src/terminals.ts`, nuevo)

Funciones sin efectos sobre `TerminalTab[]` (tipo de `components/TerminalPane.tsx`):

- `visibleTabs(tabs, projectId: string | null): TerminalTab[]` — las pestañas de ese proyecto, en
  orden de apertura. Con `null` devuelve `[]`.
- `liveCounts(tabs): Record<string, number>` — por `projectId`, cuántas pestañas tienen
  `exited === false`. Los proyectos sin vivas no aparecen.
- `activeFor(tabs, activeByProject: Record<string, string>, projectId: string | null): string | null`
  — la key recordada si sigue existiendo y pertenece a ese proyecto; si no, la key de la última
  pestaña del proyecto; si no tiene pestañas o `projectId` es `null`, `null`. Esto cubre también
  "al cerrar la pestaña activa pasa a ser activa la última que queda" sin lógica aparte.
- `withoutProject(tabs, projectId): TerminalTab[]` — quita las pestañas de ese proyecto.

## Componentes

### `App.tsx`
- `activeKey: string | null` se sustituye por `activeByProject: Record<string, string>`.
  - Abrir un agente: añade la pestaña y fija `activeByProject[project.id] = key`.
  - Elegir una pestaña: `activeByProject[tab.projectId] = key`.
  - Reabrir (nueva key): `activeByProject[tab.projectId] = fresh`.
  - Cerrar: solo quita la pestaña; `activeFor` resuelve la siguiente activa.
- Valor derivado: `activeKey = activeFor(tabs, activeByProject, selected?.id ?? null)`.
- En el Dashboard (`selected === null`) no se pintan el `Splitter` ni la altura fija de
  `main-top`, que ocupa toda la altura. `TerminalTabs` sigue montado pero oculto, para no
  desmontar ningún `TerminalPane`.
- `onArchived(projectId)`: `setTabs(withoutProject(tabs, projectId))`, vuelve al Dashboard y
  refresca las métricas. Al desmontarse, cada pane cierra su sesión.
- Calcula `liveCounts(tabs)` una vez por render y se la pasa al sidebar; a `ProjectView` le pasa
  el número de su proyecto.

### `components/TerminalTabs.tsx`
- Props nuevas: recibe todas las pestañas y `projectId: string | null`.
- La barra de pestañas, la `UsageLine` y los botones "Nueva conversación"/"Continuar
  conversación" usan solo `visibleTabs(tabs, projectId)` y la pestaña activa.
- Renderiza un `TerminalPane` por **cada** pestaña (de todos los proyectos), con
  `active={t.key === activeKey}`. Los ocultos siguen con `display: none`.
- Con `projectId === null` la raíz `.terminals` lleva `hidden`.
- El mensaje "Sin terminales abiertas. Usa “Abrir agente”." se muestra cuando el proyecto no
  tiene pestañas, sin dejar de montar los panes de los demás proyectos.
- Al volver a un proyecto, su pestaña pasa de `active=false` a `true` (en el Dashboard
  `activeKey` es `null`), así que el efecto existente de `TerminalPane` recalcula el tamaño y
  enfoca la terminal.

### `components/ProjectSidebar.tsx`
- Prop nueva `liveCounts: Record<string, number>`.
- Junto al nombre, si N > 0: `<span className="chip live" title={…}>● N</span>`, con `title`
  "1 terminal en marcha" o "N terminales en marcha".

### `components/ProjectView.tsx`
- Prop nueva `liveTerminals: number`; `onArchived` pasa a ser `(projectId: string) => void`.
- "Archivar" pide confirmación: `¿Archivar «Nombre»?`, y si `liveTerminals > 0` añade
  ` Se cerrará 1 terminal.` o ` Se cerrarán N terminales.` (singular/plural). Si se cancela, no
  pasa nada.
- Las terminales se cierran solo si `archiveProject` tiene éxito; si falla, se muestra el error
  como hoy y las sesiones siguen vivas.

### Estilos (`styles.css`)
- `.chip.live` con el color de acento.

## Errores y casos raros

- La pestaña recordada de un proyecto ya no existe (cerrada o reabierta con otra key):
  `activeFor` toma la última del proyecto.
- Una pestaña terminada (`exited`) sigue visible en su proyecto, con sus botones de reabrir, pero
  no cuenta en el chip del sidebar.
- Cambiar al Dashboard y volver no reinicia ninguna sesión: los panes no se desmontan.
- Un pane oculto mide 0: el ajuste de tamaño ya se hace solo cuando la pestaña es visible.

## Pruebas

Unitarias (`app/src/terminals.test.ts`, vitest):
- `visibleTabs` filtra por proyecto, mantiene el orden y devuelve `[]` con `null`.
- `liveCounts` ignora las terminadas y omite los proyectos sin vivas.
- `activeFor`: key recordada válida; key recordada de otro proyecto o inexistente → última del
  proyecto; proyecto sin pestañas o `null` → `null`.
- `withoutProject` quita solo las del proyecto indicado.

Manuales:
1. Abrir dos terminales en el proyecto A y una en B: en A se ven solo las dos de A y en B, solo
   la de B. El sidebar muestra "● 2" en A y "● 1" en B.
2. En A, activar la primera pestaña, ir a B y volver a A: sigue activa la primera.
3. Ir al Dashboard: no hay terminales ni divisor; al volver a A las sesiones siguen vivas (lo
   escrito antes sigue en pantalla) y la terminal recibe el foco.
4. Salir de una terminal con `exit`: el chip baja en uno y la pestaña sigue con sus botones de
   reabrir.
5. Cerrar la pestaña activa con ✕: pasa a activa la última que queda en el proyecto.
6. Archivar B con una terminal viva: la confirmación dice "Se cerrará 1 terminal"; al aceptar
   no queda `node.exe`/`claude.exe` de esa sesión en el Administrador de tareas. Al cancelar no
   cambia nada.
7. La consola no muestra errores.
