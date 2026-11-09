# Orchestator — Próximos pasos

Estado al 2026-11-09:
- Plan 1 (proyectos, terminales y tiempo) y plan 2 (telemetría de Claude Code, bus de eventos
  y robustez): en `master` y `origin/master`.
- Plan 3 (dashboard global): en `master` y `origin/master` (`7d4d827`). Dashboard como pantalla
  de inicio, totales partidos en la medianoche local, arranques fallidos fuera del conteo, CSP,
  sidebar accesible y divisor arrastrable de terminales. Verificado en desarrollo y en release.
- **Plan 4 (llamadas a herramientas): implementado en la rama `plan4-tool-calls`, SIN mergear.**
  Spec: `docs/superpowers/specs/2026-11-09-orchestator-plan4-tool-calls-design.md`.
  Plan: `docs/superpowers/plans/2026-11-09-orchestator-plan4-tool-calls.md`.
  El spec y el plan están commiteados en `master` local, sin push.

## 0. Retomar aquí: plan 4 en curso

### Hecho (tasks 1–8 del plan, todas con tests en verde: 154 Rust, 50 vitest)
1. Dominio: `ToolEvent`, `ToolCall`, `ToolStats`, `classify_tool`, `aggregate_tools`, `day_range`.
2. `TelemetrySource::poll` devuelve `TelemetryBatch { usage, tools }`; `ToolCallRepo`;
   evento `ToolsRecorded`; `AgentInfo.hasTelemetry`.
3. SQLite: migración 005 (`tool_calls`, `sessions.tools_scanned`) y `SqliteToolCallRepo`.
4. `TelemetryService` guarda herramientas, publica `ToolsRecorded` y marca la sesión al finalizar.
5. El adaptador de Claude Code extrae `tool_use`/`tool_result` (sin guardar nunca el `input`).
6. `ToolService`: relleno del histórico en un hilo al arrancar; comandos `session_tools` y `tool_stats`.
7–8. UI: tabla `ToolTable`, fila ▸ por sesión en el historial y sección "Herramientas" en el dashboard.

### Comprobado a mano
- Una sesión nueva de Claude Code que lee un `.md` registra uso, costo y 2 herramientas (Glob, Read).
- El relleno del histórico corre al arrancar. Las 9 sesiones antiguas de Claude Code no tenían
  transcript con su id (son del plan 1, antes de `--session-id`), así que se marcaron sin datos: es correcto.

### Pendiente del plan 4
- Task 9: terminar la verificación manual (filtros, orden, "Ver todas", `Skill · nombre`,
  consola sin errores), actualizar este archivo y mergear `plan4-tool-calls` a `master`.

### Errores encontrados al probar (sin arreglar)

**E1 — "Continuar conversación" falla con "not found" tras una sesión vacía (causa confirmada).**
- Pasos: continuar una conversación y cerrar enseguida (Ctrl+C o `/exit`) sin mandar ningún
  mensaje; luego pulsar otra vez "Continuar conversación".
- Qué pasa: `claude` sale con código 1 ("not found") en ~1 s, y cada nuevo intento también falla.
- Causa: Orchestator lanza `claude --resume <anterior> --fork-session --session-id <nueva>`.
  Claude Code solo crea el transcript de la sesión nueva cuando se manda el primer mensaje.
  La sesión vacía queda sin transcript y el siguiente "Continuar" apunta a ella.
- Evidencia (BD de desarrollo, `E:\AndroidVisual`): `1a9e22c1` (169 s, con transcript) →
  `1e55ad3d` (14 s, sin transcript) → `8c8e9228` (1 s, código 1) → `229b3926` (1 s, código 1).
  Lo mismo con `bbc4628f` (8 s, sin transcript) → `f604f42f` (código 1).
- Arreglo propuesto (pendiente de aprobar): `AgentAdapter` sabe si una sesión tiene conversación
  guardada (Claude Code: existe su transcript). Al continuar, se recorre `resumed_from` hacia atrás
  hasta la primera sesión con conversación; si ninguna la tiene, error claro
  ("No hay conversación guardada que continuar") en vez de lanzar `claude`. Con test de núcleo
  que reproduzca la cadena rota.

**E2 — Pedir a Claude que escriba un `.md` no registra costo (causa sin confirmar).**
- Lo visto: las sesiones `cd0aaf3f` (180 s, cerrada con ✕) y `bbc4628f` (8 s) arrancaron `claude`
  (existe su carpeta en `~/.claude/session-env/`) pero no tienen transcript en ningún proyecto, y
  `~/.claude/history.jsonl` no registra ningún prompt en ellas. Es decir, Claude Code no recibió
  ningún mensaje en esas sesiones.
- Falta saber del usuario: en qué pestaña se pidió (nueva o continuada), si Claude respondió o
  pidió permiso para escribir, y si se vio su respuesta antes de cerrar. Con eso se sabrá si la
  entrada no llega a `claude` desde Orchestator o si el mensaje no se llegó a enviar.
- Para reproducir: sesión nueva de Claude Code → pedir "crea un archivo NOTAS.md con un resumen
  del proyecto" → esperar la respuesta → revisar si aparece
  `~/.claude/projects/<carpeta>/<id de sesión>.jsonl` y si la línea de uso muestra costo.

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

Anota lo que falle (qué hiciste, qué esperabas y qué viste) para arreglarlo primero.

## 2. Siguiente plan (recomendado, tras cerrar el plan 4): actividad de git por proyecto

- Commits y líneas +/- durante cada sesión (`VcsProvider` del spec original).

## 3. Planes posteriores

- **Tareas e hitos:** CRUD por proyecto y porcentaje de avance.
- **Más agentes con telemetría:** Codex, Gemini… cada uno es un crate que implementa `AgentAdapter::telemetry()`.
- **Software factory:** plugins (WASM) suscritos al `EventBus` y orquestación de varios agentes.

## 4. Mejoras menores anotadas en las revisiones

- `user_version` negativo o más nuevo: ya protegido; falta `busy_timeout` si algún día hay dos conexiones.
- Si un cierre coincide con un guardado, el tiempo activo puede contar unos ms de más (sin impacto práctico).
- El bundle del frontend pesa unos 610 kB por xterm; se podría dividir en trozos (code-splitting).
- Una sesión abierta y cerrada en menos de 1 s sin código de salida cuenta como arranque fallido y no aparece en el historial.
- En release no hay DevTools: si algún día se necesita depurar la CSP allí, activar la feature `devtools` de Tauri en un build de prueba.

## 5. Cómo retomar con Claude

Abre Claude Code en `E:\Orchestator` y pide, por ejemplo:
"Lee docs/next-steps.md y continúa con el plan 4: arregla E1 y E2 y termina la Task 9".
Los specs y planes anteriores están en `docs/superpowers/specs/` y `docs/superpowers/plans/`.
