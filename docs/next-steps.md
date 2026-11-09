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
  `master` local va por delante de `origin/master`: falta hacer push.

## 0. Retomar aquí

1. Probar a mano el punto 10 de la sección 1 (fila ▸ por sesión), que no quedó claro al verificar.
2. Hacer push de `master` cuando el usuario lo pida.
3. Empezar el plan 5: actividad de git por proyecto (sección 2).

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
10. (Plan 4) Abre un proyecto y mira la tabla de historial de sesiones: cada sesión de Claude Code
    tiene un ▸ a la izquierda; al pulsarlo se despliega debajo la tabla de herramientas de esa
    sesión. Las sesiones de Shell no tienen ▸.

Verificado el 2026-11-09 (plan 4): sección "Herramientas" del dashboard con histórico, llamadas
nuevas en vivo, filtros por proyecto y 7/30/90 días, orden por Errores y Tiempo total, "Ver todas",
`Skill · nombre` y consola sin errores ni violaciones de CSP.

Anota lo que falle (qué hiciste, qué esperabas y qué viste) para arreglarlo primero.

## 2. Siguiente plan (recomendado): actividad de git por proyecto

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
- Un `tool_result` cuyo `tool_use` está en otro transcript (sesión continuada) se ignora.
- En release no hay DevTools: si algún día se necesita depurar la CSP allí, activar la feature `devtools` de Tauri en un build de prueba.

## 5. Cómo retomar con Claude

Abre Claude Code en `E:\Orchestator` y pide, por ejemplo:
"Lee docs/next-steps.md y continúa por la sección 0".
Los specs y planes anteriores están en `docs/superpowers/specs/` y `docs/superpowers/plans/`.
