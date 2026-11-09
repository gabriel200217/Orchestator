# Orchestator — Próximos pasos

Estado al 2026-11-09:
- Plan 1 (proyectos, terminales y tiempo) y plan 2 (telemetría de Claude Code, bus de eventos
  y robustez): en `master` y `origin/master`.
- Plan 3 (dashboard global): en `master` y `origin/master` (`7d4d827`). Dashboard como pantalla
  de inicio, totales partidos en la medianoche local, arranques fallidos fuera del conteo, CSP,
  sidebar accesible y divisor arrastrable de terminales. Verificado en desarrollo y en release.
- Plan 4 (llamadas a herramientas): mergeado en `master` el 2026-11-09. Por sesión de Claude Code
  se guardan las herramientas usadas (nunca su `input`), con tabla ▸ en el historial y sección
  "Herramientas" en el dashboard. Spec y plan en `docs/superpowers/specs|plans/2026-11-09-orchestator-plan4-tool-calls*`.
  En `origin/master` (`3cd9816`).
- Plan 5 (actividad de git): mergeado en `master` el 2026-11-09, sin push. Crate `adapter-git`
  (CLI de git), `GitService` con fotos de cambios sin commit al inicio y al cierre de cada sesión
  (tabla `session_pending`, migración 006), columna Git en el historial, bloque Git del proyecto
  y sección Git del dashboard, con desglose por autor. Spec y plan en
  `docs/superpowers/specs|plans/2026-11-09-orchestator-plan5-git-activity*`. Verificado a mano.

## 0. Retomar aquí

1. Hacer push de `master` cuando el usuario lo pida.
2. Empezar el plan 6: tareas e hitos (sección 2).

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

Anota lo que falle (qué hiciste, qué esperabas y qué viste) para arreglarlo primero.

## 2. Siguiente plan (recomendado): tareas e hitos

- CRUD de tareas e hitos por proyecto y porcentaje de avance (spec original, flujo 5).

## 3. Planes posteriores

- **Más agentes con telemetría:** Codex, Gemini… cada uno es un crate que implementa `AgentAdapter::telemetry()`.
- **Software factory:** plugins (WASM) suscritos al `EventBus` y orquestación de varios agentes.

## 4. Mejoras menores anotadas en las revisiones

- `user_version` negativo o más nuevo: ya protegido; falta `busy_timeout` si algún día hay dos conexiones.
- Si un cierre coincide con un guardado, el tiempo activo puede contar unos ms de más (sin impacto práctico).
- El bundle del frontend pesa unos 610 kB por xterm; se podría dividir en trozos (code-splitting).
- Una sesión abierta y cerrada en menos de 1 s sin código de salida cuenta como arranque fallido y no aparece en el historial.
- Un `tool_result` cuyo `tool_use` está en otro transcript (sesión continuada) se ignora.
- Git: un mismo autor con dos emails aparece dos veces (no se aplica `.mailmap`).
- Git: los archivos sin seguimiento no cuentan en "sin commit" hasta que se commitean.
- Git: si la app se cae a mitad de sesión, esa sesión queda con "sin commit ?".
- En release no hay DevTools: si algún día se necesita depurar la CSP allí, activar la feature `devtools` de Tauri en un build de prueba.

## 5. Cómo retomar con Claude

Abre Claude Code en `E:\Orchestator` y pide, por ejemplo:
"Lee docs/next-steps.md y continúa por la sección 0".
Los specs y planes anteriores están en `docs/superpowers/specs/` y `docs/superpowers/plans/`.
