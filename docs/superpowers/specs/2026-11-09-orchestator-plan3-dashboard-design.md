# Orchestator — Plan 3: Dashboard global

Spec base: `docs/superpowers/specs/2026-11-08-orchestator-mvp-design.md`. Siguiente paso recomendado en `docs/next-steps.md` (sección 2).

## Contexto
Los planes 1 y 2 dejaron proyectos, terminales, tiempo total/activo por sesión y tokens/costo de Claude Code en vivo. Hoy solo se ven cifras por proyecto (badge hoy/semana y panel de métricas). El plan 3 añade una **vista global**: horas y costo de todos los proyectos por periodo y un gráfico por día, con totales **partidos en la medianoche local**. También cierra dos pendientes: no contar arranques fallidos como sesión y activar una CSP real.

### Decisiones del usuario
- **Ubicación:** pantalla de inicio (cuando no hay proyecto seleccionado) + entrada fija "Dashboard" arriba en el sidebar.
- **Gráfico:** barras apiladas por proyecto, con selector **horas activas / costo $** y selector de rango **7 / 30 / 90 días**; tooltip con el desglose del día.
- **Tabla:** Proyecto | Hoy | Semana | Mes | Sesiones (mes). Cada celda "h activas · $". Semana = lunes→hoy, Mes = mes calendario. Fila de totales; clic en fila abre el proyecto; archivados aparecen si tuvieron actividad.
- **Enfoque:** A. Agregación en Rust (`DashboardService` en `core`) con un solo comando `dashboard(days)`.
- Las pruebas manuales de los planes 1–2 se harán después; no bloquean este plan.

## Alcance
1. Totales por día local a partir de `activity_segments`, `sessions` y `agent_usage`, partiendo intervalos en cada medianoche.
2. Comando `dashboard(days)` y vista `Dashboard` (tabla + gráfico SVG propio, sin dependencias nuevas).
3. El badge del proyecto y el panel de métricas usan el mismo cálculo partido, para que las cifras coincidan.
4. Arranques fallidos fuera del conteo de sesiones y del historial.
5. CSP en `app/src-tauri/tauri.conf.json`, verificada en la ventana.
6. Entradas del sidebar accesibles con teclado.

**Fuera de alcance:** exportar CSV, filtros por agente, comparación con el periodo anterior, code-splitting del bundle, tabla materializada de totales diarios.

## Backend

### Dominio (`crates/core`)
- `app/src-tauri/src/periods.rs` se mueve a `crates/core/src/domain/periods.rs` (con sus tests) y gana `start_of_month`. Todas las funciones son genéricas sobre `Tz: TimeZone`; la app pasa `chrono::Local`, los tests `FixedOffset`.
- `domain/dashboard.rs`:
  ```rust
  pub struct DayBucket { pub date: NaiveDate, pub project_id: ProjectId,
                         pub active_secs: i64, pub total_secs: i64, pub cost_usd: f64 }
  pub struct PeriodTotals { pub active_secs: i64, pub total_secs: i64,
                            pub cost_usd: f64, pub sessions: i64 }
  pub struct ProjectSummary { pub project_id: ProjectId, pub name: String, pub archived: bool,
                              pub today: PeriodTotals, pub week: PeriodTotals, pub month: PeriodTotals }
  pub struct Dashboard { pub from: NaiveDate, pub to: NaiveDate,   // inclusivos, eje del gráfico
                         pub days: Vec<DayBucket>,
                         pub projects: Vec<ProjectSummary>,
                         pub today: PeriodTotals, pub week: PeriodTotals, pub month: PeriodTotals }
  ```
  Todos se serializan en camelCase. `days` solo contiene buckets con actividad; el eje continuo lo dan `from`/`to` (el frontend rellena los huecos al dibujar).
- Función pura `split_by_day<Tz>(start, end, tz) -> Vec<(NaiveDate, i64)>`: segundos de `[start, end)` por día local. Intervalos vacíos o invertidos → vacío.

### Puerto (`ports/repos.rs`)
```rust
pub struct ActiveSpan { pub project_id: ProjectId, pub start: DateTime<Utc>, pub end: DateTime<Utc> }
pub struct SessionSpan { pub project_id: ProjectId, pub started_at: DateTime<Utc>,
                         pub ended_at: Option<DateTime<Utc>>, pub total_secs: i64 }
pub struct UsagePoint { pub project_id: ProjectId, pub ts: DateTime<Utc>, pub cost_usd: f64 }

pub trait ActivityRepo: Send + Sync {
    /// Segmentos activos que se solapan con [from, to).
    fn active_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<ActiveSpan>>;
    /// Sesiones contables que se solapan con [from, to). Excluye arranques fallidos.
    fn session_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<SessionSpan>>;
    /// Mensajes con uso cuyo ts está en [from, to).
    fn usage_points(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<UsagePoint>>;
}
```
- **Arranque fallido:** sesión cerrada (`ended_at IS NOT NULL`) con `total_secs = 0` y `exit_code IS NULL`. Se excluye en `session_spans`, en el historial (`list_by_project`) y en `time_totals`. No se borra nada.
- **Sesión en curso** (`ended_at IS NULL`): el servicio usa `now` como fin del tiempo total; el tiempo activo es el de los segmentos ya guardados.

### Adaptador (`crates/adapter-sqlite`)
- `SqliteActivityRepo` implementa `ActivityRepo` haciendo JOIN con `sessions` para obtener `project_id`.
- Solape de segmentos: `end_ms > from AND start_ms < to`.
- Migración `004_dashboard_indexes.sql`: `CREATE INDEX idx_usage_ts ON agent_usage(ts);` y `CREATE INDEX idx_segments_end ON activity_segments(end_ms);`. Solo índices, sin cambios de datos.

### Servicio (`DashboardService`)
- `build<Tz>(&self, now: DateTime<Tz>, days: u32) -> CoreResult<Dashboard>`.
- `to` = fecha local de `now`; `from` = `to - (days - 1)`. El rango de consulta es `[min(medianoche(from), start_of_month(now)), now]`, así un solo pase alimenta gráfico y tabla.
- Activo y total se reparten con `split_by_day`, recortados al rango; el costo cae en el día local de su `ts`. Las sesiones cuentan una vez, en el día local en que empezaron (solo si ese día está en el rango).
- Hoy / semana / mes por proyecto = suma de los buckets con fecha ≥ inicio del periodo. Los totales globales suman todos los proyectos.
- `projects` incluye todos los proyectos no archivados más los archivados con actividad en el mes; orden por nombre (el de `ProjectRepo::list`). Un proyecto inexistente en `ProjectRepo` se ignora.
- `days` ∉ {7, 30, 90} → `CoreError::Validation`.

### Comandos Tauri (`app/src-tauri`)
- Nuevo `dashboard(days: u32) -> Dashboard`, con `Local::now()`.
- `project_time` pasa a calcularse con el mismo reparto por día (`DashboardService::project_time(project_id, now)`, que reutiliza los buckets filtrados a un proyecto), de modo que el badge coincide con la fila del dashboard. `SessionRepo::time_totals` queda sin uso y se elimina.
- `project_usage` conserva el desglose de tokens (`UsageTotals`), pero `UsageRepo::project_totals` filtra por `u.ts >= since` en lugar de `s.started_at >= since`, así el costo de hoy/semana coincide con el dashboard.
- `DashboardService` se registra en `AppState`.

## Frontend (`app/src`)

### Navegación
- `selectedId === null` muestra `<Dashboard onSelect={setSelectedId} />` en lugar de "Selecciona o crea un proyecto".
- `ProjectSidebar`: entrada fija "Dashboard" arriba, resaltada cuando no hay proyecto seleccionado. Las entradas (dashboard y proyectos) son `<button>` dentro de los `<li>`, operables con teclado.

### Componentes (`components/dashboard/`)
- `Dashboard.tsx`: estado `days` (7/30/90, por defecto 30) y `mode` (`"hours" | "cost"`), ambos recordados en `localStorage` con try/catch. Un `useQuery(["dashboard", days], { refetchInterval: 60_000 })`. Estados: cargando, error (texto del backend), vacío ("Aún no hay actividad en este rango").
- `SummaryTable.tsx`: columnas acordadas; celda = `formatDuration(active) · $cost`, tooltip con el tiempo total; fila de totales; archivados atenuados; punto de color del proyecto; clic/Enter abre el proyecto.
- `DailyChart.tsx`: SVG con `viewBox` y ancho fluido.
  - Barras apiladas por proyecto; eje Y con escala "bonita" (horas o $); eje X con etiquetas: todas (7 d), cada 5 (30 d), una por semana (90 d).
  - Tooltip al pasar el ratón o enfocar la barra: fecha, desglose por proyecto, total.
  - Leyenda bajo el gráfico. Días sin actividad = hueco.
  - Colores: paleta fija asignada por orden estable de proyecto (por nombre), compartida con la tabla; compatible con el tema actual.
- `dashboardMath.ts` (puro, con tests vitest): rellenar días `from..to`, pivotar buckets a series apiladas, escala "bonita" (`niceMax`, ticks), selección de etiquetas del eje X, asignación de colores.

### Refresco
`["dashboard"]` se invalida donde hoy se invalidan `["time"]`, `["usage"]` y `["sessions"]` (inicio/cierre de sesión y eventos de uso en vivo).

## CSP
`app/src-tauri/tauri.conf.json` → `app.security.csp`:
```
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
img-src 'self' data:; font-src 'self' data:; connect-src ipc: http://ipc.localhost
```
`'unsafe-inline'` en estilos es necesario por xterm (inyecta `<style>`) y por `style={}` de React. Verificación: en `tauri dev` y en un build, la consola no muestra violaciones de CSP, y funcionan terminal, IPC, eventos de uso y dashboard. Si `dev` necesita algo extra (websocket de Vite), se confirma que Tauri lo añade solo en desarrollo; si no, se usa `devCsp`.

## Errores
- `days` inválido → error con mensaje claro, mostrado en la vista.
- Errores de SQLite → texto al frontend, como en los demás comandos.
- Segmento o sesión que empieza antes del rango → se recorta; no se pierde la parte dentro del rango.

## Pruebas
- **core:** `split_by_day` (mismo día, cruza medianoche, cruza varios días, cambio de mes, offsets −5 h y +9 h, intervalo vacío/invertido); `start_of_month`; `DashboardService::build` con un `ActivityRepo` falso en `testing.rs`: recorte al rango, arranque fallido no cuenta, sesión en curso usa `now`, costo en el día de su `ts`, sesión contada en su día de inicio, totales hoy/semana/mes, archivados solo con actividad, `days` inválido.
- **adapter-sqlite:** las tres consultas (solape, exclusión de arranques fallidos, rango de `ts`), migración 004 y `latest_version`.
- **app (vitest):** `dashboardMath.ts`.
- **Manual:** abrir la app con datos reales; dashboard al inicio, cambio de rango y modo, tooltip, clic en fila; badge coincide con la fila "Hoy"; consola sin violaciones de CSP.
