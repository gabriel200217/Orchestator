# Orchestator — Próximos pasos

Estado al 2026-11-09:
- Plan 1 (proyectos, terminales y tiempo) y plan 2 (telemetría de Claude Code, bus de eventos
  y robustez): en `master` y `origin/master` (`991f89a`).
- Plan 3 (dashboard global): terminado en la rama `plan3-dashboard`. Incluye el dashboard
  como pantalla de inicio (tabla hoy/semana/mes y gráfico diario apilado de 7/30/90 días),
  totales partidos en la medianoche local, arranques fallidos fuera del conteo, CSP activa,
  sidebar accesible con teclado y divisor arrastrable para redimensionar las terminales.
  Verificado a mano en desarrollo y en el build de release.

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

## 2. Siguiente plan (recomendado): llamadas a herramientas

- Tabla propia por `tool_use` id, porque las líneas de un mensaje llegan intercaladas con
  las de resultados de herramientas.
- Permitiría ver qué herramientas usa cada agente, cuántas veces y con qué resultado,
  por sesión y en el dashboard.

## 3. Planes posteriores

- **Actividad de git por proyecto:** commits y líneas +/- durante cada sesión (`VcsProvider` del spec original).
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
"Lee docs/next-steps.md y empieza el plan de llamadas a herramientas".
Los specs y planes anteriores están en `docs/superpowers/specs/` y `docs/superpowers/plans/`.
