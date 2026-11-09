# Orchestator Plan 3 — Dashboard global: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pantalla de inicio con horas activas y costo por proyecto (hoy/semana/mes) y un gráfico diario apilado (7/30/90 días), con totales partidos en la medianoche local; además, arranques fallidos fuera del conteo y CSP real.

**Architecture:** Un puerto nuevo `ActivityRepo` entrega filas crudas por rango (segmentos activos, sesiones, puntos de uso); `DashboardService` en `core` las reparte por día local con `split_by_day` y arma el `Dashboard`. Un comando Tauri `dashboard(days)` lo expone; el frontend lo dibuja con una tabla y un SVG propio. El badge del proyecto usa el mismo cálculo.

**Tech Stack:** Rust 2024 (chrono, rusqlite, serde), Tauri 2, React 19 + TanStack Query 5, Vitest. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-11-09-orchestator-plan3-dashboard-design.md`

## Global Constraints

- Sin dependencias nuevas (ni crates ni paquetes npm).
- Textos de UI y mensajes de error en español.
- Al final de cada task con Rust: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --all --check` limpios.
- Al final de cada task con frontend: `pnpm -C app test` y `pnpm -C app build` limpios.
- Rangos válidos del dashboard: exactamente `7`, `30`, `90`; por defecto `30`.
- Semana = lunes 00:00 local → hoy. Mes = día 1 00:00 local → hoy.
- Arranque fallido = `ended_at IS NOT NULL AND total_secs = 0 AND exit_code IS NULL`. No se borra nada.
- Serialización al frontend en camelCase.
- Commits con la línea final `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

### Desviación menor respecto al spec
`SessionSpan` no lleva `total_secs` (el tiempo total se calcula del intervalo `started_at..ended_at`, que es lo que permite partirlo por día). La exclusión de arranques fallidos es responsabilidad del repo SQLite y se prueba allí, no en el servicio.

---

## Mapa de archivos

| Archivo | Responsabilidad |
|---|---|
| `crates/core/src/domain/periods.rs` (nuevo, movido desde `app/src-tauri/src/periods.rs`) | Medianoche local, inicio de día/semana/mes |
| `crates/core/src/domain/dashboard.rs` (nuevo) | Tipos del dashboard + `split_by_day` |
| `crates/core/src/ports/repos.rs` | `ActiveSpan`, `SessionSpan`, `UsagePoint`, trait `ActivityRepo`; quitar `SessionRepo::time_totals` |
| `crates/core/src/services/dashboard_service.rs` (nuevo) | `DashboardService::build` y `project_time` |
| `crates/core/src/testing.rs` | `FakeActivityRepo`; historial sin arranques fallidos; quitar `time_totals` |
| `crates/adapter-sqlite/migrations/004_dashboard_indexes.sql` (nuevo) | Índices `agent_usage(ts)`, `activity_segments(end_ms)` |
| `crates/adapter-sqlite/src/activity.rs` (nuevo) | `SqliteActivityRepo` |
| `crates/adapter-sqlite/src/sessions.rs`, `usage.rs` | Historial sin arranques fallidos; `project_totals` por `u.ts` |
| `app/src-tauri/src/state.rs`, `commands.rs`, `lib.rs` | Cableado del servicio y comando `dashboard` |
| `app/src/types.ts`, `api.ts` | Tipos y llamada `dashboard` |
| `app/src/dashboardMath.ts` (+ `.test.ts`) | Lógica pura del gráfico |
| `app/src/components/dashboard/{Dashboard,SummaryTable,DailyChart}.tsx` | Vista |
| `app/src/components/ProjectSidebar.tsx`, `App.tsx`, `styles.css` | Navegación, refresco, estilos |
| `app/src-tauri/tauri.conf.json` | CSP |

---

### Task 1: Mover `periods` a `core` y añadir inicio de mes

**Files:**
- Create: `crates/core/src/domain/periods.rs`
- Modify: `crates/core/src/domain/mod.rs`
- Delete: `app/src-tauri/src/periods.rs`
- Modify: `app/src-tauri/src/lib.rs` (quitar `mod periods;`), `app/src-tauri/src/commands.rs:13` (import)

**Interfaces:**
- Produces (en `orchestator_core::domain::periods`):
  - `pub fn local_midnight<Tz: TimeZone>(tz: &Tz, date: NaiveDate) -> DateTime<Utc>`
  - `pub fn week_start_date(today: NaiveDate) -> NaiveDate`
  - `pub fn month_start_date(today: NaiveDate) -> NaiveDate`
  - `pub fn start_of_day<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc>`
  - `pub fn start_of_week<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc>`
  - `pub fn start_of_month<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc>`

- [ ] **Step 1: Crear `crates/core/src/domain/periods.rs` con los tests (los dos existentes + nuevos)**

```rust
use chrono::{DateTime, Datelike, Days, Duration, NaiveDate, TimeZone, Utc};

/// 00:00 local de `date` en `tz`, expresado en UTC. Si esa medianoche no existe
/// (salto de horario de verano), usa la 01:00 local.
pub fn local_midnight<Tz: TimeZone>(tz: &Tz, date: NaiveDate) -> DateTime<Utc> {
    let midnight = date.and_hms_opt(0, 0, 0).expect("medianoche válida");
    tz.from_local_datetime(&midnight)
        .earliest()
        .or_else(|| {
            tz.from_local_datetime(&(midnight + Duration::hours(1)))
                .earliest()
        })
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&midnight))
}

/// Lunes de la semana de `today`.
pub fn week_start_date(today: NaiveDate) -> NaiveDate {
    today - Days::new(u64::from(today.weekday().num_days_from_monday()))
}

/// Día 1 del mes de `today`.
pub fn month_start_date(today: NaiveDate) -> NaiveDate {
    today.with_day(1).expect("el día 1 siempre existe")
}

pub fn start_of_day<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    local_midnight(&now.timezone(), now.date_naive())
}

/// Lunes 00:00 local de la semana de `now`.
pub fn start_of_week<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    local_midnight(&now.timezone(), week_start_date(now.date_naive()))
}

/// Día 1 00:00 local del mes de `now`.
pub fn start_of_month<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    local_midnight(&now.timezone(), month_start_date(now.date_naive()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn bogota(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<FixedOffset> {
        FixedOffset::west_opt(5 * 3600)
            .unwrap()
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .unwrap()
    }
    fn utc(y: i32, m: u32, d: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap()
    }
    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn start_of_day_is_local_midnight() {
        assert_eq!(
            start_of_day(&bogota(2026, 11, 8, 15, 30)),
            utc(2026, 11, 8, 5)
        );
    }

    #[test]
    fn week_starts_on_monday() {
        // 2026-11-08 es domingo → lunes 2026-11-02.
        assert_eq!(
            start_of_week(&bogota(2026, 11, 8, 15, 30)),
            utc(2026, 11, 2, 5)
        );
        // Un lunes es su propio inicio de semana.
        assert_eq!(
            start_of_week(&bogota(2026, 11, 9, 8, 0)),
            utc(2026, 11, 9, 5)
        );
    }

    #[test]
    fn month_starts_on_day_one() {
        assert_eq!(
            start_of_month(&bogota(2026, 11, 8, 15, 30)),
            utc(2026, 11, 1, 5)
        );
        assert_eq!(month_start_date(date(2026, 12, 1)), date(2026, 12, 1));
    }

    #[test]
    fn week_can_start_in_previous_month() {
        // 2026-12-01 es martes → lunes 2026-11-30.
        assert_eq!(week_start_date(date(2026, 12, 1)), date(2026, 11, 30));
    }

    #[test]
    fn local_midnight_positive_offset() {
        let tokyo = FixedOffset::east_opt(9 * 3600).unwrap();
        assert_eq!(
            local_midnight(&tokyo, date(2026, 11, 9)),
            utc(2026, 11, 8, 15)
        );
    }
}
```

- [ ] **Step 2: Registrar el módulo**

En `crates/core/src/domain/mod.rs`, añadir `pub mod periods;` (público como módulo, sin re-export con `*`):

```rust
mod ids;
pub mod periods;
mod project;
mod session;
mod usage;

pub use ids::*;
pub use project::*;
pub use session::*;
pub use usage::*;
```

- [ ] **Step 3: Quitar la copia de la app**

Borrar `app/src-tauri/src/periods.rs`. En `app/src-tauri/src/lib.rs` quitar la línea `mod periods;`. En `app/src-tauri/src/commands.rs` cambiar
`use crate::periods::{start_of_day, start_of_week};` por
`use orchestator_core::domain::periods::{start_of_day, start_of_week};`.

- [ ] **Step 4: Verificar**

Run: `cargo test -p orchestator-core periods` → 5 tests PASS. Luego `cargo test --workspace`, clippy y fmt limpios.

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/domain app/src-tauri/src
git commit -m "refactor(core): mover periods al núcleo y añadir inicio de mes"
```

---

### Task 2: Tipos del dashboard y `split_by_day`

**Files:**
- Create: `crates/core/src/domain/dashboard.rs`
- Modify: `crates/core/src/domain/mod.rs`

**Interfaces:**
- Consumes: `periods::local_midnight` (Task 1).
- Produces (en `orchestator_core::domain`): `DayBucket`, `PeriodTotals` (con `add(&mut self, &PeriodTotals)`), `ProjectSummary`, `Dashboard`, `split_by_day<Tz: TimeZone>(start: DateTime<Utc>, end: DateTime<Utc>, tz: &Tz) -> Vec<(NaiveDate, i64)>`.

- [ ] **Step 1: Crear `crates/core/src/domain/dashboard.rs` con tipos y tests**

```rust
use chrono::{DateTime, Days, NaiveDate, TimeZone, Utc};
use serde::Serialize;

use crate::domain::ProjectId;
use crate::domain::periods::local_midnight;

/// Actividad de un proyecto en un día local. Solo se emiten días con algo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayBucket {
    pub date: NaiveDate,
    pub project_id: ProjectId,
    pub active_secs: i64,
    pub total_secs: i64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodTotals {
    pub active_secs: i64,
    pub total_secs: i64,
    pub cost_usd: f64,
    pub sessions: i64,
}

impl PeriodTotals {
    pub fn add(&mut self, other: &PeriodTotals) {
        self.active_secs += other.active_secs;
        self.total_secs += other.total_secs;
        self.cost_usd += other.cost_usd;
        self.sessions += other.sessions;
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub project_id: ProjectId,
    pub name: String,
    pub archived: bool,
    pub today: PeriodTotals,
    pub week: PeriodTotals,
    pub month: PeriodTotals,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    /// Primer día del eje del gráfico (inclusivo).
    pub from: NaiveDate,
    /// Último día del eje (hoy, inclusivo).
    pub to: NaiveDate,
    pub days: Vec<DayBucket>,
    pub projects: Vec<ProjectSummary>,
    pub today: PeriodTotals,
    pub week: PeriodTotals,
    pub month: PeriodTotals,
}

/// Segundos de `[start, end)` repartidos por día local de `tz`.
/// Un intervalo vacío o invertido devuelve un vector vacío.
pub fn split_by_day<Tz: TimeZone>(
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    tz: &Tz,
) -> Vec<(NaiveDate, i64)> {
    let mut out = Vec::new();
    let mut cur = start;
    while cur < end {
        let date = cur.with_timezone(tz).date_naive();
        let next = local_midnight(tz, date + Days::new(1));
        // Defensa ante zonas raras: nunca retroceder (evita un bucle infinito).
        let piece_end = if next > cur { next.min(end) } else { end };
        out.push((date, (piece_end - cur).num_seconds()));
        cur = piece_end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn bogota() -> FixedOffset {
        FixedOffset::west_opt(5 * 3600).unwrap()
    }
    fn local(tz: &FixedOffset, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
        tz.with_ymd_and_hms(2026, m, d, h, min, 0)
            .unwrap()
            .with_timezone(&Utc)
    }
    fn date(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn same_day_is_one_piece() {
        let tz = bogota();
        assert_eq!(
            split_by_day(local(&tz, 11, 9, 8, 0), local(&tz, 11, 9, 9, 30), &tz),
            vec![(date(11, 9), 5400)]
        );
    }

    #[test]
    fn crossing_midnight_splits() {
        let tz = bogota();
        assert_eq!(
            split_by_day(local(&tz, 11, 8, 23, 30), local(&tz, 11, 9, 0, 45), &tz),
            vec![(date(11, 8), 1800), (date(11, 9), 2700)]
        );
    }

    #[test]
    fn several_days_and_month_change() {
        let tz = bogota();
        assert_eq!(
            split_by_day(local(&tz, 10, 31, 12, 0), local(&tz, 11, 2, 6, 0), &tz),
            vec![
                (date(10, 31), 12 * 3600),
                (date(11, 1), 24 * 3600),
                (date(11, 2), 6 * 3600)
            ]
        );
    }

    #[test]
    fn uses_the_given_zone() {
        let tokyo = FixedOffset::east_opt(9 * 3600).unwrap();
        let start = Utc.with_ymd_and_hms(2026, 11, 8, 14, 0, 0).unwrap();
        let end = Utc.with_ymd_and_hms(2026, 11, 8, 16, 0, 0).unwrap();
        // 14:00 UTC = 23:00 Tokio (día 8); 15:00 UTC = 00:00 (día 9).
        assert_eq!(
            split_by_day(start, end, &tokyo),
            vec![(date(11, 8), 3600), (date(11, 9), 3600)]
        );
    }

    #[test]
    fn empty_or_inverted_is_empty() {
        let tz = bogota();
        let t = local(&tz, 11, 9, 8, 0);
        assert!(split_by_day(t, t, &tz).is_empty());
        assert!(split_by_day(t, t - chrono::Duration::hours(1), &tz).is_empty());
    }

    #[test]
    fn serializes_camel_case_and_iso_dates() {
        let b = DayBucket {
            date: date(11, 9),
            project_id: ProjectId::new(),
            active_secs: 1,
            total_secs: 2,
            cost_usd: 0.5,
        };
        let v = serde_json::to_value(&b).unwrap();
        assert_eq!(v["date"], "2026-11-09");
        assert!(v.get("projectId").is_some());
        assert!(v.get("activeSecs").is_some());
        assert!(v.get("costUsd").is_some());
    }

    #[test]
    fn period_totals_add() {
        let mut a = PeriodTotals { active_secs: 1, total_secs: 2, cost_usd: 0.5, sessions: 1 };
        a.add(&PeriodTotals { active_secs: 10, total_secs: 20, cost_usd: 1.0, sessions: 2 });
        assert_eq!(a, PeriodTotals { active_secs: 11, total_secs: 22, cost_usd: 1.5, sessions: 3 });
    }
}
```

- [ ] **Step 2: Registrar en `domain/mod.rs`**

Añadir `mod dashboard;` y `pub use dashboard::*;` (orden alfabético junto a los demás).

- [ ] **Step 3: Verificar**

Run: `cargo test -p orchestator-core dashboard` → 7 PASS. Luego workspace, clippy y fmt.

- [ ] **Step 4: Commit**

```bash
git add crates/core/src/domain
git commit -m "feat(core): tipos del dashboard y reparto de intervalos por día local"
```

---

### Task 3: Puerto `ActivityRepo` y fake en memoria

**Files:**
- Modify: `crates/core/src/ports/repos.rs`
- Modify: `crates/core/src/testing.rs`

**Interfaces:**
- Produces (en `orchestator_core::ports`):

```rust
pub struct ActiveSpan { pub project_id: ProjectId, pub start: DateTime<Utc>, pub end: DateTime<Utc> }
pub struct SessionSpan { pub project_id: ProjectId, pub started_at: DateTime<Utc>, pub ended_at: Option<DateTime<Utc>> }
pub struct UsagePoint { pub project_id: ProjectId, pub ts: DateTime<Utc>, pub cost_usd: f64 }
pub trait ActivityRepo: Send + Sync {
    fn active_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<ActiveSpan>>;
    fn session_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<SessionSpan>>;
    fn usage_points(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<UsagePoint>>;
}
```
- Produces (en `orchestator_core::testing`): `FakeActivityRepo` con campos públicos `spans`, `sessions`, `usage: Mutex<Vec<_>>`.

- [ ] **Step 1: Añadir al final de `crates/core/src/ports/repos.rs`**

```rust
/// Segmento activo de una sesión, con el proyecto al que pertenece.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveSpan {
    pub project_id: ProjectId,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

/// Sesión contable (no incluye arranques fallidos). `ended_at = None` = en curso.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSpan {
    pub project_id: ProjectId,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

/// Costo de un mensaje en el instante en que ocurrió.
#[derive(Debug, Clone, PartialEq)]
pub struct UsagePoint {
    pub project_id: ProjectId,
    pub ts: DateTime<Utc>,
    pub cost_usd: f64,
}

/// Lecturas crudas por rango para agregaciones (dashboard).
pub trait ActivityRepo: Send + Sync {
    /// Segmentos activos que se solapan con `[from, to)`.
    fn active_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<ActiveSpan>>;
    /// Sesiones contables que se solapan con `[from, to)`. Excluye arranques
    /// fallidos (`ended_at` presente, `total_secs = 0` y sin código de salida).
    fn session_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>)
    -> CoreResult<Vec<SessionSpan>>;
    /// Mensajes con uso cuyo `ts` está en `[from, to)`.
    fn usage_points(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<UsagePoint>>;
}
```

(Deja que `cargo fmt` decida el formato final de las firmas.)

- [ ] **Step 2: Añadir `FakeActivityRepo` al final de `crates/core/src/testing.rs`**

```rust
use crate::ports::{ActiveSpan, ActivityRepo, SessionSpan, UsagePoint};

/// Repo de actividad en memoria. Aplica los mismos filtros de rango que el real;
/// la exclusión de arranques fallidos es cosa del repo real (aquí no hay sesiones).
#[derive(Default)]
pub struct FakeActivityRepo {
    pub spans: Mutex<Vec<ActiveSpan>>,
    pub sessions: Mutex<Vec<SessionSpan>>,
    pub usage: Mutex<Vec<UsagePoint>>,
}

impl ActivityRepo for FakeActivityRepo {
    fn active_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<ActiveSpan>> {
        Ok(self
            .spans
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.end > from && s.start < to)
            .cloned()
            .collect())
    }
    fn session_spans(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> CoreResult<Vec<SessionSpan>> {
        Ok(self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.started_at < to && s.ended_at.is_none_or(|e| e > from))
            .cloned()
            .collect())
    }
    fn usage_points(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<UsagePoint>> {
        Ok(self
            .usage
            .lock()
            .unwrap()
            .iter()
            .filter(|u| u.ts >= from && u.ts < to)
            .cloned()
            .collect())
    }
}
```

- [ ] **Step 3: Verificar que compila**

Run: `cargo test --workspace` (sin tests nuevos: los usa la Task 4), clippy y fmt limpios.

- [ ] **Step 4: Commit**

```bash
git add crates/core/src/ports/repos.rs crates/core/src/testing.rs
git commit -m "feat(core): puerto ActivityRepo para lecturas por rango"
```

---

### Task 4: `DashboardService`

**Files:**
- Create: `crates/core/src/services/dashboard_service.rs`
- Modify: `crates/core/src/services/mod.rs`

**Interfaces:**
- Consumes: `ActivityRepo`, `ProjectRepo`, `split_by_day`, `periods::{local_midnight, week_start_date, month_start_date}`, tipos de Task 2.
- Produces:
  - `pub const DASHBOARD_RANGES: [u32; 3] = [7, 30, 90];`
  - `DashboardService::new(projects: Arc<dyn ProjectRepo>, activity: Arc<dyn ActivityRepo>) -> Self`
  - `DashboardService::build<Tz: TimeZone>(&self, now: &DateTime<Tz>, days: u32) -> CoreResult<Dashboard>`
  - `DashboardService::project_time<Tz: TimeZone>(&self, project_id: &ProjectId, now: &DateTime<Tz>) -> CoreResult<(TimeTotals, TimeTotals)>` — `(hoy, semana)`.

- [ ] **Step 1: Escribir el servicio con sus tests**

`crates/core/src/services/dashboard_service.rs`:

```rust
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Days, NaiveDate, TimeZone, Utc};

use crate::domain::periods::{local_midnight, month_start_date, week_start_date};
use crate::domain::{
    Dashboard, DayBucket, PeriodTotals, ProjectId, ProjectSummary, TimeTotals, split_by_day,
};
use crate::ports::{ActivityRepo, ProjectRepo};
use crate::{CoreError, CoreResult};

pub const DASHBOARD_RANGES: [u32; 3] = [7, 30, 90];

type Cells = HashMap<(ProjectId, NaiveDate), PeriodTotals>;

/// Agrega actividad, tiempo y costo por proyecto y día local.
pub struct DashboardService {
    projects: Arc<dyn ProjectRepo>,
    activity: Arc<dyn ActivityRepo>,
}

impl DashboardService {
    pub fn new(projects: Arc<dyn ProjectRepo>, activity: Arc<dyn ActivityRepo>) -> Self {
        Self { projects, activity }
    }

    pub fn build<Tz: TimeZone>(&self, now: &DateTime<Tz>, days: u32) -> CoreResult<Dashboard> {
        if !DASHBOARD_RANGES.contains(&days) {
            return Err(CoreError::Validation(format!(
                "rango de días no válido: {days} (usa 7, 30 o 90)"
            )));
        }
        let today = now.date_naive();
        let from = today - Days::new(u64::from(days - 1));
        let week = week_start_date(today);
        let month = month_start_date(today);
        let cells = self.collect(now, from.min(week).min(month))?;

        let mut projects = Vec::new();
        let mut t_today = PeriodTotals::default();
        let mut t_week = PeriodTotals::default();
        let mut t_month = PeriodTotals::default();
        for p in self.projects.list(true)? {
            let has_activity = cells.keys().any(|(pid, _)| pid == &p.id);
            if p.archived && !has_activity {
                continue;
            }
            let summary = ProjectSummary {
                project_id: p.id,
                name: p.name.clone(),
                archived: p.archived,
                today: sum_since(&cells, &p.id, today),
                week: sum_since(&cells, &p.id, week),
                month: sum_since(&cells, &p.id, month),
            };
            t_today.add(&summary.today);
            t_week.add(&summary.week);
            t_month.add(&summary.month);
            projects.push(summary);
        }

        let known: HashSet<ProjectId> = projects.iter().map(|p| p.project_id).collect();
        let mut buckets: Vec<DayBucket> = cells
            .iter()
            .filter(|((pid, date), c)| {
                *date >= from
                    && known.contains(pid)
                    && (c.active_secs > 0 || c.total_secs > 0 || c.cost_usd > 0.0)
            })
            .map(|((pid, date), c)| DayBucket {
                date: *date,
                project_id: *pid,
                active_secs: c.active_secs,
                total_secs: c.total_secs,
                cost_usd: c.cost_usd,
            })
            .collect();
        buckets.sort_by(|a, b| {
            a.date
                .cmp(&b.date)
                .then_with(|| a.project_id.0.cmp(&b.project_id.0))
        });

        Ok(Dashboard {
            from,
            to: today,
            days: buckets,
            projects,
            today: t_today,
            week: t_week,
            month: t_month,
        })
    }

    /// Tiempo de un proyecto `(hoy, semana)`, con el mismo reparto por día que el dashboard.
    pub fn project_time<Tz: TimeZone>(
        &self,
        project_id: &ProjectId,
        now: &DateTime<Tz>,
    ) -> CoreResult<(TimeTotals, TimeTotals)> {
        let today = now.date_naive();
        let week = week_start_date(today);
        let cells = self.collect(now, week)?;
        let to_time = |p: PeriodTotals| TimeTotals {
            total_secs: p.total_secs,
            active_secs: p.active_secs,
            sessions: p.sessions,
        };
        Ok((
            to_time(sum_since(&cells, project_id, today)),
            to_time(sum_since(&cells, project_id, week)),
        ))
    }

    /// Celdas (proyecto, día) desde `first` 00:00 local hasta el final de hoy.
    fn collect<Tz: TimeZone>(&self, now: &DateTime<Tz>, first: NaiveDate) -> CoreResult<Cells> {
        let tz = now.timezone();
        let from = local_midnight(&tz, first);
        let to = local_midnight(&tz, now.date_naive() + Days::new(1));
        let now_utc = now.with_timezone(&Utc);
        let mut cells = Cells::new();

        for s in self.activity.active_spans(from, to)? {
            for (date, secs) in split_by_day(s.start.max(from), s.end.min(to), &tz) {
                cells.entry((s.project_id, date)).or_default().active_secs += secs;
            }
        }
        for s in self.activity.session_spans(from, to)? {
            let end = s.ended_at.unwrap_or(now_utc).min(to);
            for (date, secs) in split_by_day(s.started_at.max(from), end, &tz) {
                cells.entry((s.project_id, date)).or_default().total_secs += secs;
            }
            // Una sesión cuenta una vez, en su día de inicio, si empezó en el rango.
            if s.started_at >= from {
                let date = s.started_at.with_timezone(&tz).date_naive();
                cells.entry((s.project_id, date)).or_default().sessions += 1;
            }
        }
        for u in self.activity.usage_points(from, to)? {
            let date = u.ts.with_timezone(&tz).date_naive();
            cells.entry((u.project_id, date)).or_default().cost_usd += u.cost_usd;
        }
        Ok(cells)
    }
}

fn sum_since(cells: &Cells, project_id: &ProjectId, start: NaiveDate) -> PeriodTotals {
    let mut total = PeriodTotals::default();
    for ((pid, date), c) in cells {
        if pid == project_id && *date >= start {
            total.add(c);
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewProject, Project};
    use crate::ports::{ActiveSpan, SessionSpan, UsagePoint};
    use crate::testing::{FakeActivityRepo, InMemoryProjectRepo};
    use chrono::FixedOffset;

    fn tz() -> FixedOffset {
        FixedOffset::west_opt(5 * 3600).unwrap()
    }
    /// Hora local de Bogotá en 2026, expresada en UTC.
    fn local(m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
        tz().with_ymd_and_hms(2026, m, d, h, min, 0)
            .unwrap()
            .with_timezone(&Utc)
    }
    /// Ahora = lunes 2026-11-09 10:00 en Bogotá.
    fn now() -> DateTime<FixedOffset> {
        tz().with_ymd_and_hms(2026, 11, 9, 10, 0, 0).unwrap()
    }
    fn date(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    struct Fx {
        svc: DashboardService,
        projects: Arc<InMemoryProjectRepo>,
        activity: Arc<FakeActivityRepo>,
    }

    fn fx() -> Fx {
        let projects = Arc::new(InMemoryProjectRepo::default());
        let activity = Arc::new(FakeActivityRepo::default());
        Fx {
            svc: DashboardService::new(projects.clone(), activity.clone()),
            projects,
            activity,
        }
    }

    impl Fx {
        fn project(&self, name: &str, archived: bool) -> ProjectId {
            let mut p = Project::create(
                NewProject {
                    name: name.into(),
                    path: std::env::temp_dir(),
                    default_agent: "shell".into(),
                    tags: vec![],
                },
                Utc::now(),
            )
            .unwrap();
            p.archived = archived;
            self.projects.insert(&p).unwrap();
            p.id
        }
        fn span(&self, project_id: ProjectId, start: DateTime<Utc>, end: DateTime<Utc>) {
            self.activity.spans.lock().unwrap().push(ActiveSpan { project_id, start, end });
        }
        fn session(&self, project_id: ProjectId, started_at: DateTime<Utc>, ended_at: Option<DateTime<Utc>>) {
            self.activity.sessions.lock().unwrap().push(SessionSpan { project_id, started_at, ended_at });
        }
        fn cost(&self, project_id: ProjectId, ts: DateTime<Utc>, cost_usd: f64) {
            self.activity.usage.lock().unwrap().push(UsagePoint { project_id, ts, cost_usd });
        }
    }

    #[test]
    fn invalid_range_is_rejected() {
        let f = fx();
        assert!(matches!(f.svc.build(&now(), 14), Err(CoreError::Validation(_))));
    }

    #[test]
    fn chart_range_dates() {
        let f = fx();
        let d = f.svc.build(&now(), 30).unwrap();
        assert_eq!((d.from, d.to), (date(10, 11), date(11, 9)));
        let d = f.svc.build(&now(), 7).unwrap();
        assert_eq!((d.from, d.to), (date(11, 3), date(11, 9)));
    }

    #[test]
    fn splits_activity_at_local_midnight() {
        let f = fx();
        let p = f.project("Demo", false);
        f.span(p, local(11, 8, 23, 0), local(11, 9, 1, 0));
        let d = f.svc.build(&now(), 7).unwrap();
        let days: Vec<(NaiveDate, i64)> = d.days.iter().map(|b| (b.date, b.active_secs)).collect();
        assert_eq!(days, vec![(date(11, 8), 3600), (date(11, 9), 3600)]);
        let s = &d.projects[0];
        assert_eq!((s.today.active_secs, s.week.active_secs, s.month.active_secs), (3600, 3600, 7200));
        assert_eq!(d.today.active_secs, 3600);
        assert_eq!(d.month.active_secs, 7200);
    }

    #[test]
    fn open_session_counts_until_now() {
        let f = fx();
        let p = f.project("Demo", false);
        f.session(p, local(11, 9, 9, 0), None);
        let d = f.svc.build(&now(), 7).unwrap();
        assert_eq!((d.today.total_secs, d.today.sessions), (3600, 1));
    }

    #[test]
    fn cost_lands_on_message_day_and_month_reaches_before_chart() {
        let f = fx();
        let p = f.project("Demo", false);
        f.cost(p, local(11, 1, 12, 0), 2.5);
        f.cost(p, local(11, 9, 8, 0), 1.0);
        let d = f.svc.build(&now(), 7).unwrap();
        // El gráfico de 7 días empieza el 3: el costo del día 1 no sale en `days`…
        assert_eq!(d.days.len(), 1);
        assert_eq!((d.days[0].date, d.days[0].cost_usd), (date(11, 9), 1.0));
        // …pero sí en el mes.
        assert_eq!(d.month.cost_usd, 3.5);
        assert_eq!(d.today.cost_usd, 1.0);
    }

    #[test]
    fn clips_spans_to_query_range() {
        let f = fx();
        let p = f.project("Demo", false);
        // El rango de consulta empieza el 1 de noviembre (inicio de mes).
        f.span(p, local(10, 31, 23, 0), local(11, 1, 1, 0));
        f.session(p, local(10, 31, 23, 0), Some(local(11, 1, 1, 0)));
        let d = f.svc.build(&now(), 7).unwrap();
        assert_eq!(d.month.active_secs, 3600);
        assert_eq!(d.month.total_secs, 3600);
        // Empezó antes del rango: su tiempo cuenta, la sesión no.
        assert_eq!(d.month.sessions, 0);
    }

    #[test]
    fn archived_projects_only_with_activity() {
        let f = fx();
        f.project("Activo", false);
        let archived = f.project("Archivado", true);
        f.project("Viejo", true);
        f.span(archived, local(11, 9, 8, 0), local(11, 9, 9, 0));
        let d = f.svc.build(&now(), 30).unwrap();
        let names: Vec<&str> = d.projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Activo", "Archivado"]);
        assert!(d.projects[1].archived);
    }

    #[test]
    fn ignores_activity_of_unknown_projects() {
        let f = fx();
        f.span(ProjectId::new(), local(11, 9, 8, 0), local(11, 9, 9, 0));
        let d = f.svc.build(&now(), 7).unwrap();
        assert!(d.days.is_empty());
        assert_eq!(d.today, PeriodTotals::default());
    }

    #[test]
    fn project_time_returns_today_and_week() {
        let f = fx();
        let a = f.project("A", false);
        let b = f.project("B", false);
        // Ahora = miércoles 11; la semana empieza el lunes 9.
        let wed = tz().with_ymd_and_hms(2026, 11, 11, 10, 0, 0).unwrap();
        f.span(a, local(11, 11, 8, 0), local(11, 11, 9, 0));
        f.span(a, local(11, 9, 8, 0), local(11, 9, 9, 0));
        f.span(a, local(11, 8, 8, 0), local(11, 8, 9, 0)); // semana anterior
        f.span(b, local(11, 11, 8, 0), local(11, 11, 9, 0)); // otro proyecto
        f.session(a, local(11, 11, 8, 0), Some(local(11, 11, 9, 0)));
        let (today, week) = f.svc.project_time(&a, &wed).unwrap();
        assert_eq!(today, TimeTotals { total_secs: 3600, active_secs: 3600, sessions: 1 });
        assert_eq!(week, TimeTotals { total_secs: 3600, active_secs: 7200, sessions: 1 });
    }
}
```

- [ ] **Step 2: Registrar el módulo**

En `crates/core/src/services/mod.rs` añadir `mod dashboard_service;` y `pub use dashboard_service::*;`.

- [ ] **Step 3: Ejecutar los tests**

Run: `cargo test -p orchestator-core dashboard_service` → 9 PASS. Si alguno falla, corrige la implementación (no el valor esperado) salvo que el valor del test sea aritméticamente incorrecto. Luego workspace, clippy y fmt.

- [ ] **Step 4: Commit**

```bash
git add crates/core/src/services
git commit -m "feat(core): DashboardService con totales por día local"
```

---

### Task 5: Adaptador SQLite: `SqliteActivityRepo`, índices, historial y uso por `ts`

**Files:**
- Create: `crates/adapter-sqlite/migrations/004_dashboard_indexes.sql`
- Create: `crates/adapter-sqlite/src/activity.rs`
- Create: `crates/adapter-sqlite/tests/activity.rs`
- Modify: `crates/adapter-sqlite/src/db.rs` (lista `MIGRATIONS`), `src/lib.rs`, `src/sessions.rs` (`list_by_project`), `src/usage.rs` (`project_totals`)
- Modify: `crates/adapter-sqlite/tests/sessions.rs`, `tests/usage.rs`
- Modify: `crates/core/src/testing.rs` (comentario de `InMemoryUsageRepo`)

**Interfaces:**
- Consumes: `ActivityRepo` y structs de Task 3.
- Produces: `orchestator_sqlite::SqliteActivityRepo::new(db: Arc<Db>) -> Self`.

- [ ] **Step 1: Tests que fallan**

`crates/adapter-sqlite/tests/activity.rs`:

```rust
use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use orchestator_core::domain::{ActivitySegment, AgentUsage, NewProject, Project, Session};
use orchestator_core::ports::{ActivityRepo, ProjectRepo, SessionRepo, UsageRepo};
use orchestator_sqlite::{Db, SqliteActivityRepo, SqliteProjectRepo, SqliteSessionRepo, SqliteUsageRepo};

fn t(secs: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap() + Duration::seconds(secs)
}

struct Fx {
    activity: SqliteActivityRepo,
    sessions: SqliteSessionRepo,
    usage: SqliteUsageRepo,
    project: Project,
}

fn fx() -> Fx {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let project = Project::create(
        NewProject {
            name: "Demo".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        t(0),
    )
    .unwrap();
    SqliteProjectRepo::new(db.clone()).insert(&project).unwrap();
    Fx {
        activity: SqliteActivityRepo::new(db.clone()),
        sessions: SqliteSessionRepo::new(db.clone()),
        usage: SqliteUsageRepo::new(db),
        project,
    }
}

/// Inserta una sesión; si `ended` es `Some`, la cierra con esos datos.
fn session(f: &Fx, start: i64, ended: Option<i64>, total: i64, exit: Option<i32>) -> Session {
    let mut s = Session::start(f.project.id, "shell".into(), t(start));
    f.sessions.insert(&s).unwrap();
    if let Some(end) = ended {
        s.ended_at = Some(t(end));
        s.total_secs = total;
        s.exit_code = exit;
        f.sessions.update(&s).unwrap();
    }
    s
}

fn seg(a: i64, b: i64) -> ActivitySegment {
    ActivitySegment { start: t(a), end: t(b) }
}

#[test]
fn active_spans_overlap_the_range() {
    let f = fx();
    let s = session(&f, 0, Some(600), 600, Some(0));
    f.sessions
        .replace_segments(&s.id, &[seg(0, 100), seg(200, 300), seg(500, 600)])
        .unwrap();
    let spans = f.activity.active_spans(t(250), t(550)).unwrap();
    let got: Vec<(DateTime<Utc>, DateTime<Utc>)> = spans.iter().map(|s| (s.start, s.end)).collect();
    assert_eq!(got, vec![(t(200), t(300)), (t(500), t(600))]);
    assert!(spans.iter().all(|s| s.project_id == f.project.id));
}

#[test]
fn session_spans_exclude_failed_starts_and_non_overlapping() {
    let f = fx();
    session(&f, 0, Some(100), 100, Some(0)); // normal, se solapa
    session(&f, 10, Some(10), 0, None); // arranque fallido
    session(&f, 50, None, 0, None); // en curso
    session(&f, 0, Some(5), 5, Some(0)); // terminó antes del rango
    let mut spans = f.activity.session_spans(t(20), t(1000)).unwrap();
    spans.sort_by_key(|s| s.started_at);
    let got: Vec<(DateTime<Utc>, Option<DateTime<Utc>>)> =
        spans.iter().map(|s| (s.started_at, s.ended_at)).collect();
    assert_eq!(got, vec![(t(0), Some(t(100))), (t(50), None)]);
}

fn usage(s: &Session, id: &str, ts: i64, cost: f64) -> AgentUsage {
    AgentUsage {
        session_id: s.id,
        message_id: id.into(),
        model: "m".into(),
        input: 1,
        output: 1,
        cache_read: 0,
        cache_write_5m: 0,
        cache_write_1h: 0,
        sidechain: false,
        cost_usd: cost,
        priced: true,
        ts: t(ts),
    }
}

#[test]
fn usage_points_filter_by_ts() {
    let f = fx();
    let s = session(&f, 0, None, 0, None);
    f.usage
        .record(&[usage(&s, "a", 1, 1.0), usage(&s, "b", 1000, 2.0)])
        .unwrap();
    let points = f.activity.usage_points(t(500), t(2000)).unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!((points[0].ts, points[0].cost_usd, points[0].project_id), (t(1000), 2.0, f.project.id));
}
```

En `crates/adapter-sqlite/tests/sessions.rs` añadir:

```rust
#[test]
fn list_by_project_hides_failed_starts() {
    let (repo, p) = setup();
    let mut failed = session(&p, 0, 0, 0);
    repo.insert(&failed).unwrap();
    failed.ended_at = Some(t(0));
    repo.update(&failed).unwrap();
    let mut ok = session(&p, 10, 0, 0);
    repo.insert(&ok).unwrap();
    ok.ended_at = Some(t(20));
    ok.total_secs = 10;
    ok.exit_code = Some(1);
    repo.update(&ok).unwrap();
    let open = session(&p, 30, 0, 0);
    repo.insert(&open).unwrap();
    assert_eq!(repo.list_by_project(&p.id, 10).unwrap(), vec![open, ok]);
}
```

En `crates/adapter-sqlite/tests/usage.rs`, **reemplazar** `project_totals_filter_by_session_start` por:

```rust
#[test]
fn project_totals_filter_by_message_ts() {
    let f = fx();
    let s = session(&f, 0);
    let mut old = u(s.id, "a", 1, 1.0, true);
    old.ts = t(0);
    let mut new = u(s.id, "b", 2, 2.0, true);
    new.ts = t(1000);
    f.usage.record(&[old, new]).unwrap();
    assert_eq!(f.usage.project_totals(&f.project.id, t(0)).unwrap().messages, 2);
    let recent = f.usage.project_totals(&f.project.id, t(500)).unwrap();
    assert_eq!((recent.messages, recent.input, recent.cost_usd), (1, 2, 2.0));
}
```

- [ ] **Step 2: Ver que fallan**

Run: `cargo test -p orchestator-sqlite`
Expected: error de compilación (`SqliteActivityRepo` no existe). Comenta temporalmente `tests/activity.rs` si quieres ver fallar los otros dos: `list_by_project_hides_failed_starts` falla (devuelve 3) y `project_totals_filter_by_message_ts` falla (la sesión empezó en t(0), cuenta 2).

- [ ] **Step 3: Migración**

`crates/adapter-sqlite/migrations/004_dashboard_indexes.sql`:

```sql
CREATE INDEX idx_usage_ts ON agent_usage(ts);
CREATE INDEX idx_segments_end ON activity_segments(end_ms);
```

En `src/db.rs` añadir a `MIGRATIONS`: `include_str!("../migrations/004_dashboard_indexes.sql"),`.

- [ ] **Step 4: `src/activity.rs`**

```rust
use std::sync::Arc;

use chrono::{DateTime, Utc};
use orchestator_core::CoreResult;
use orchestator_core::domain::ProjectId;
use orchestator_core::ports::{ActiveSpan, ActivityRepo, SessionSpan, UsagePoint};
use rusqlite::{Row, params};

use crate::db::{Db, conv_err, storage};
use crate::time::{from_ms, to_ms};

/// Excluye arranques fallidos: cerrados, sin tiempo y sin código de salida.
pub(crate) const COUNTED: &str =
    "NOT (s.ended_at IS NOT NULL AND s.total_secs = 0 AND s.exit_code IS NULL)";

pub struct SqliteActivityRepo {
    db: Arc<Db>,
}

impl SqliteActivityRepo {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    fn query<T>(
        &self,
        sql: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> CoreResult<Vec<T>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare(sql).map_err(storage)?;
        let rows = stmt
            .query_map(params![to_ms(from), to_ms(to)], map)
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)?;
        Ok(rows)
    }
}

fn project_id(r: &Row<'_>) -> rusqlite::Result<ProjectId> {
    let raw: String = r.get(0)?;
    raw.parse().map_err(|e| conv_err(0, e))
}

impl ActivityRepo for SqliteActivityRepo {
    fn active_spans(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<ActiveSpan>> {
        self.query(
            "SELECT s.project_id, a.start_ms, a.end_ms FROM activity_segments a \
             JOIN sessions s ON s.id = a.session_id \
             WHERE a.end_ms > ?1 AND a.start_ms < ?2 ORDER BY a.start_ms",
            from,
            to,
            |r| {
                Ok(ActiveSpan {
                    project_id: project_id(r)?,
                    start: from_ms(r.get(1)?),
                    end: from_ms(r.get(2)?),
                })
            },
        )
    }

    fn session_spans(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> CoreResult<Vec<SessionSpan>> {
        self.query(
            &format!(
                "SELECT s.project_id, s.started_at, s.ended_at FROM sessions s \
                 WHERE s.started_at < ?2 AND (s.ended_at IS NULL OR s.ended_at > ?1) AND {COUNTED}"
            ),
            from,
            to,
            |r| {
                let ended: Option<i64> = r.get(2)?;
                Ok(SessionSpan {
                    project_id: project_id(r)?,
                    started_at: from_ms(r.get(1)?),
                    ended_at: ended.map(from_ms),
                })
            },
        )
    }

    fn usage_points(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> CoreResult<Vec<UsagePoint>> {
        self.query(
            "SELECT s.project_id, u.ts, u.cost_usd FROM agent_usage u \
             JOIN sessions s ON s.id = u.session_id \
             WHERE u.ts >= ?1 AND u.ts < ?2",
            from,
            to,
            |r| {
                Ok(UsagePoint {
                    project_id: project_id(r)?,
                    ts: from_ms(r.get(1)?),
                    cost_usd: r.get(2)?,
                })
            },
        )
    }
}
```

En `src/lib.rs`: `mod activity;` y `pub use activity::SqliteActivityRepo;`.

- [ ] **Step 5: Historial y uso por `ts`**

En `src/sessions.rs`, `list_by_project`: la consulta pasa a usar el alias `s` y el filtro `COUNTED`:

```rust
.prepare(&format!(
    "SELECT {COLS} FROM sessions s WHERE s.project_id = ?1 AND {COUNTED} \
     ORDER BY s.started_at DESC LIMIT ?2"
))
```

con `use crate::activity::COUNTED;` arriba. (`COLS` no lleva prefijo y funciona igual con alias porque no hay JOIN.)

En `src/usage.rs`, `project_totals`: cambiar `AND s.started_at >= ?2` por `AND u.ts >= ?2`. En `crates/core/src/ports/repos.rs` actualizar el comentario de `project_totals` a: `/// Suma del uso del proyecto en mensajes con `ts >= since`.` En `crates/core/src/testing.rs`, el comentario de `InMemoryUsageRepo` pasa a: `/// Repo de uso en memoria. `project_totals` filtra por `ts >= since`, como el real.`

- [ ] **Step 6: Verificar**

Run: `cargo test -p orchestator-sqlite` → todo PASS (incluye `migrations_set_schema_version`, que ahora espera v4 vía `latest_version()`). Luego workspace, clippy y fmt.

- [ ] **Step 7: Commit**

```bash
git add crates/adapter-sqlite crates/core/src/ports/repos.rs crates/core/src/testing.rs
git commit -m "feat(sqlite): repo de actividad por rango, índices y uso filtrado por hora del mensaje"
```

---

### Task 6: Cableado en Tauri: comando `dashboard` y badge con el nuevo cálculo

**Files:**
- Modify: `app/src-tauri/src/state.rs`
- Modify: `app/src-tauri/src/commands.rs`
- Modify: `app/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `DashboardService` (Task 4), `SqliteActivityRepo` (Task 5).
- Produces: comando Tauri `dashboard(days: u32) -> Dashboard`; `project_time` mantiene su forma `TimeSummary { today, week }`.

- [ ] **Step 1: Test de estado que falla**

En el test `init_creates_db_pricing_and_registers_agents` de `state.rs`, al final añadir:

```rust
        let dash = state.dashboard.build(&chrono::Local::now(), 30).unwrap();
        assert_eq!(dash.projects.len(), 1);
        assert_eq!(dash.projects[0].project_id, p.id);
        let (today, _week) = state
            .dashboard
            .project_time(&p.id, &chrono::Local::now())
            .unwrap();
        assert_eq!(today.sessions, 0);
```

Run: `cargo test -p orchestator-app` → falla (no existe `state.dashboard`).

- [ ] **Step 2: `AppState`**

En `state.rs`:
- imports: añadir `DashboardService` al `use orchestator_core::services::{...}` y `SqliteActivityRepo` al `use orchestator_sqlite::{...}`.
- campo nuevo: `pub dashboard: DashboardService,`.
- en `init`, antes de `let session_repo = ...` (que consume `db`):

```rust
        let activity_repo = Arc::new(SqliteActivityRepo::new(db.clone()));
```

- en el `Ok(Self { ... })`, antes de `projects:`:

```rust
            dashboard: DashboardService::new(project_repo.clone(), activity_repo),
```

(El `project_repo.clone()` va antes de que `ProjectService::new(project_repo, clock)` lo consuma; en un struct literal los campos se evalúan en orden de escritura, así que pon `dashboard` primero.)

- [ ] **Step 3: Comandos**

En `commands.rs`:
- imports: añadir `Dashboard` al `use orchestator_core::domain::{...}`; quitar `start_of_week`/`start_of_day` solo si dejan de usarse (siguen usándose en `project_usage`, así que se quedan).
- reemplazar el cuerpo de `project_time`:

```rust
#[tauri::command]
pub fn project_time(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<TimeSummary, String> {
    let (today, week) = state
        .dashboard
        .project_time(&project_id, &Local::now())
        .map_err(err)?;
    Ok(TimeSummary { today, week })
}
```

- añadir:

```rust
#[tauri::command]
pub fn dashboard(state: State<'_, AppState>, days: u32) -> Result<Dashboard, String> {
    state.dashboard.build(&Local::now(), days).map_err(err)
}
```

En `lib.rs`, añadir `commands::dashboard,` al `generate_handler!`.

- [ ] **Step 4: Verificar**

Run: `cargo test --workspace` → PASS. Clippy y fmt limpios.

- [ ] **Step 5: Commit**

```bash
git add app/src-tauri/src
git commit -m "feat(app): comando dashboard y tiempo del proyecto partido por día"
```

---

### Task 7: Quitar `time_totals` y ocultar arranques fallidos en el fake

**Files:**
- Modify: `crates/core/src/ports/repos.rs` (quitar `SessionRepo::time_totals`)
- Modify: `crates/core/src/testing.rs` (`InMemorySessionRepo`)
- Modify: `crates/core/src/services/session_service.rs` (método, `GatedRepo`, tests)
- Modify: `crates/adapter-sqlite/src/sessions.rs`, `tests/sessions.rs`

**Interfaces:**
- Produces: `SessionRepo` sin `time_totals`; `SessionService` sin `time_totals`; `history` excluye arranques fallidos también con el fake.

- [ ] **Step 1: Ajustar los tests primero**

En `session_service.rs`:
- el test del fallo de spawn (alrededor de la línea 561) pasa a esperar historial vacío:

```rust
        let history = f.svc.history(&f.project.id, 10).unwrap();
        // El arranque fallido queda guardado pero no cuenta como sesión.
        assert!(history.is_empty());
        assert_eq!(f.svc.live_count(), 0);
```

- renombrar `close_all_and_time_totals` a `close_all_finalizes_every_session` y sustituir la comprobación de `time_totals` por:

```rust
        let history = f.svc.history(&f.project.id, 10).unwrap();
        assert_eq!(history.len(), 2);
        assert!(history.iter().all(|s| s.ended_at.is_some() && s.total_secs == 120));
```

(quita la variable `since` y, si queda sin uso, `TimeTotals` del `use` de los tests).

Run: `cargo test -p orchestator-core session_service` → el test de spawn falla (el fake aún lista el fallido).

- [ ] **Step 2: Fake**

En `InMemorySessionRepo::list_by_project` (`testing.rs`), añadir al `filter`:

```rust
            .filter(|s| &s.project_id == pid)
            .filter(|s| !(s.ended_at.is_some() && s.total_secs == 0 && s.exit_code.is_none()))
```

- [ ] **Step 3: Quitar `time_totals`**

Eliminar:
- `fn time_totals` del trait `SessionRepo` (`ports/repos.rs`) y `TimeTotals` de su `use` si queda sin uso.
- su implementación en `InMemorySessionRepo` (`testing.rs`) y `TimeTotals` del `use` si queda sin uso.
- su delegación en `GatedRepo` (`session_service.rs`, ~línea 633).
- `SessionService::time_totals` (~línea 235) y `TimeTotals` del `use` si queda sin uso.
- su implementación en `SqliteSessionRepo` (`adapter-sqlite/src/sessions.rs`) y `TimeTotals`/`DateTime`/`Utc` del `use` si quedan sin uso.
- el test `time_totals_respects_since` de `adapter-sqlite/tests/sessions.rs` y `TimeTotals` de su `use`.

`TimeTotals` sigue existiendo en el dominio (lo usan `DashboardService::project_time` y `TimeSummary`).

- [ ] **Step 4: Verificar**

Run: `cargo test --workspace` → PASS. `cargo clippy --workspace --all-targets -- -D warnings` (te avisará de imports sin uso) y `cargo fmt --all --check` limpios. `grep -rn "time_totals" crates app/src-tauri` no devuelve nada.

Si algún otro test de `session_service` falla porque cierra una sesión a los 0 s sin código de salida (ahora se oculta como arranque fallido), avanza el reloj 1 s en ese test (`f.clock.advance(1)`) antes de cerrar; no cambies el criterio de arranque fallido.

- [ ] **Step 5: Commit**

```bash
git add crates
git commit -m "refactor(core): quitar time_totals y no listar arranques fallidos"
```

---

### Task 8: Frontend: tipos, API y lógica pura del gráfico

**Files:**
- Modify: `app/src/types.ts`, `app/src/api.ts`
- Create: `app/src/dashboardMath.ts`, `app/src/dashboardMath.test.ts`

**Interfaces:**
- Produces (TS):
  - tipos `PeriodTotals`, `DayBucket`, `ProjectSummary`, `Dashboard`
  - `api.dashboard(days: number): Promise<Dashboard>`
  - de `dashboardMath.ts`: `ChartMode`, `RANGES`, `Range`, `PALETTE`, `dateRange`, `bucketValue`, `StackSegment`, `StackedDay`, `stackDays`, `niceScale`, `labelEvery`, `showLabel`, `colorMap`, `formatAxis`, `formatDay`.

- [ ] **Step 1: Tipos y API**

Al final de `app/src/types.ts`:

```ts
export interface PeriodTotals {
  activeSecs: number;
  totalSecs: number;
  costUsd: number;
  sessions: number;
}
export interface DayBucket {
  date: string; // "YYYY-MM-DD", día local
  projectId: string;
  activeSecs: number;
  totalSecs: number;
  costUsd: number;
}
export interface ProjectSummary {
  projectId: string;
  name: string;
  archived: boolean;
  today: PeriodTotals;
  week: PeriodTotals;
  month: PeriodTotals;
}
export interface Dashboard {
  from: string;
  to: string;
  days: DayBucket[];
  projects: ProjectSummary[];
  today: PeriodTotals;
  week: PeriodTotals;
  month: PeriodTotals;
}
```

En `app/src/api.ts`: añadir `Dashboard` al `import type` y al objeto `api`:

```ts
  dashboard: (days: number) => invoke<Dashboard>("dashboard", { days }),
```

- [ ] **Step 2: Tests que fallan**

`app/src/dashboardMath.test.ts`:

```ts
import { describe, expect, it } from "vitest";
import { colorMap, dateRange, labelEvery, niceScale, PALETTE, showLabel, stackDays } from "./dashboardMath";
import type { Dashboard, PeriodTotals } from "./types";

const zero: PeriodTotals = { activeSecs: 0, totalSecs: 0, costUsd: 0, sessions: 0 };
function dash(partial: Partial<Dashboard>): Dashboard {
  return { from: "2026-11-07", to: "2026-11-09", days: [], projects: [], today: zero, week: zero, month: zero, ...partial };
}

describe("dateRange", () => {
  it("incluye ambos extremos y cruza meses", () => {
    expect(dateRange("2026-10-30", "2026-11-02")).toEqual(["2026-10-30", "2026-10-31", "2026-11-01", "2026-11-02"]);
  });
  it("un solo día", () => {
    expect(dateRange("2026-11-09", "2026-11-09")).toEqual(["2026-11-09"]);
  });
});

describe("stackDays", () => {
  const d = dash({
    days: [
      { date: "2026-11-07", projectId: "b", activeSecs: 1800, totalSecs: 3600, costUsd: 1 },
      { date: "2026-11-07", projectId: "a", activeSecs: 3600, totalSecs: 3600, costUsd: 2 },
      { date: "2026-11-09", projectId: "a", activeSecs: 0, totalSecs: 60, costUsd: 0.5 },
    ],
  });

  it("rellena días vacíos y apila en el orden dado (horas)", () => {
    const s = stackDays(d, "hours", ["a", "b"]);
    expect(s.map((x) => x.date)).toEqual(["2026-11-07", "2026-11-08", "2026-11-09"]);
    expect(s[0].segments).toEqual([
      { projectId: "a", value: 1, y0: 0, y1: 1 },
      { projectId: "b", value: 0.5, y0: 1, y1: 1.5 },
    ]);
    expect(s[0].total).toBe(1.5);
    expect(s[1]).toEqual({ date: "2026-11-08", total: 0, segments: [] });
    // Activo 0 → sin segmento en modo horas.
    expect(s[2].segments).toEqual([]);
  });

  it("modo costo", () => {
    const s = stackDays(d, "cost", ["a", "b"]);
    expect(s[0].total).toBe(3);
    expect(s[2].segments).toEqual([{ projectId: "a", value: 0.5, y0: 0, y1: 0.5 }]);
  });
});

describe("niceScale", () => {
  it.each([
    [7, 8, [0, 2, 4, 6, 8]],
    [10, 10, [0, 2.5, 5, 7.5, 10]],
    [0.3, 0.3, [0, 0.1, 0.2, 0.3]],
    [0, 1, [0, 1]],
  ])("max %s → %s", (max, top, ticks) => {
    expect(niceScale(max)).toEqual({ max: top, ticks });
  });
});

describe("etiquetas del eje X", () => {
  it("cada cuánto", () => {
    expect([labelEvery(7), labelEvery(30), labelEvery(90)]).toEqual([1, 5, 7]);
  });
  it("hoy siempre lleva etiqueta", () => {
    expect(showLabel(29, 30, 5)).toBe(true);
    expect(showLabel(24, 30, 5)).toBe(true);
    expect(showLabel(25, 30, 5)).toBe(false);
  });
});

describe("colorMap", () => {
  it("asigna la paleta en orden y la repite", () => {
    const ids = Array.from({ length: PALETTE.length + 1 }, (_, i) => `p${i}`);
    const m = colorMap(ids);
    expect(m.get("p0")).toBe(PALETTE[0]);
    expect(m.get(`p${PALETTE.length}`)).toBe(PALETTE[0]);
  });
});
```

Run: `pnpm -C app test` → FAIL (módulo no existe).

- [ ] **Step 3: `app/src/dashboardMath.ts`**

```ts
import { formatCost } from "./format";
import type { Dashboard, DayBucket } from "./types";

export type ChartMode = "hours" | "cost";
export const RANGES = [7, 30, 90] as const;
export type Range = (typeof RANGES)[number];

/** Paleta para tema oscuro; se asigna por orden de proyecto. */
export const PALETTE = ["#6ea8fe", "#f0b429", "#5fd3a5", "#ff8fa3", "#b39dfa", "#4fd1e8", "#ffa94d", "#a3d977"];

const DAY_MS = 86_400_000;

/** Fechas ISO de `from` a `to`, ambas incluidas. */
export function dateRange(from: string, to: string): string[] {
  const out: string[] = [];
  const end = Date.parse(`${to}T00:00:00Z`);
  for (let t = Date.parse(`${from}T00:00:00Z`); t <= end; t += DAY_MS) {
    out.push(new Date(t).toISOString().slice(0, 10));
  }
  return out;
}

export function bucketValue(b: DayBucket, mode: ChartMode): number {
  return mode === "hours" ? b.activeSecs / 3600 : b.costUsd;
}

export interface StackSegment {
  projectId: string;
  value: number;
  y0: number;
  y1: number;
}
export interface StackedDay {
  date: string;
  total: number;
  segments: StackSegment[];
}

/** Un elemento por día del eje, con segmentos apilados en el orden `order`. */
export function stackDays(d: Dashboard, mode: ChartMode, order: string[]): StackedDay[] {
  const byDate = new Map<string, DayBucket[]>();
  for (const b of d.days) {
    const list = byDate.get(b.date);
    if (list) list.push(b);
    else byDate.set(b.date, [b]);
  }
  return dateRange(d.from, d.to).map((date) => {
    const buckets = byDate.get(date) ?? [];
    const segments: StackSegment[] = [];
    let y = 0;
    for (const projectId of order) {
      const b = buckets.find((x) => x.projectId === projectId);
      if (!b) continue;
      const value = bucketValue(b, mode);
      if (value <= 0) continue;
      segments.push({ projectId, value, y0: y, y1: y + value });
      y += value;
    }
    return { date, total: y, segments };
  });
}

const round = (v: number) => Number(v.toFixed(10));

/** Escala con pasos 1/2/2.5/5 × 10^k y unas `target` divisiones. */
export function niceScale(max: number, target = 4): { max: number; ticks: number[] } {
  if (!(max > 0)) return { max: 1, ticks: [0, 1] };
  const raw = max / target;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? 10 * mag;
  const n = Math.ceil(round(max / step));
  return { max: round(n * step), ticks: Array.from({ length: n + 1 }, (_, i) => round(i * step)) };
}

export function labelEvery(days: number): number {
  if (days <= 7) return 1;
  if (days <= 30) return 5;
  return 7;
}

/** Cuenta desde el final para que el último día (hoy) siempre tenga etiqueta. */
export function showLabel(index: number, count: number, every: number): boolean {
  return (count - 1 - index) % every === 0;
}

export function colorMap(projectIds: string[]): Map<string, string> {
  return new Map(projectIds.map((id, i) => [id, PALETTE[i % PALETTE.length]]));
}

export function formatAxis(value: number, mode: ChartMode): string {
  if (mode === "cost") return formatCost(value);
  if (value > 0 && value < 1) return `${Math.round(value * 60)}m`;
  return `${value}h`;
}

/** "9 nov" (corto) o "lunes, 9 de noviembre" (largo), sin desplazar por zona horaria. */
export function formatDay(iso: string, long = false): string {
  const d = new Date(`${iso}T00:00:00Z`);
  const opts: Intl.DateTimeFormatOptions = long
    ? { weekday: "long", day: "numeric", month: "long", timeZone: "UTC" }
    : { day: "numeric", month: "short", timeZone: "UTC" };
  return d.toLocaleDateString("es", opts);
}
```

- [ ] **Step 4: Verificar**

Run: `pnpm -C app test` → PASS. `pnpm -C app build` → OK.

- [ ] **Step 5: Commit**

```bash
git add app/src/types.ts app/src/api.ts app/src/dashboardMath.ts app/src/dashboardMath.test.ts
git commit -m "feat(ui): tipos, API y lógica del gráfico del dashboard"
```

---

### Task 9: Componentes del dashboard

**Files:**
- Create: `app/src/components/dashboard/Dashboard.tsx`, `SummaryTable.tsx`, `DailyChart.tsx`
- Modify: `app/src/styles.css`

**Interfaces:**
- Consumes: Task 8.
- Produces: `export function Dashboard({ onSelect }: { onSelect: (projectId: string) => void })`.

- [ ] **Step 1: `SummaryTable.tsx`**

```tsx
import { formatCost, formatDuration } from "../../format";
import type { Dashboard, PeriodTotals } from "../../types";

function Cell({ t }: { t: PeriodTotals }) {
  return (
    <td title={`Total: ${formatDuration(t.totalSecs)}`}>
      {formatDuration(t.activeSecs)} · {formatCost(t.costUsd)}
    </td>
  );
}

interface Props {
  dashboard: Dashboard;
  colors: Map<string, string>;
  onSelect: (projectId: string) => void;
}

export function SummaryTable({ dashboard, colors, onSelect }: Props) {
  return (
    <table className="summary">
      <thead>
        <tr>
          <th>Proyecto</th>
          <th>Hoy</th>
          <th>Semana</th>
          <th>Mes</th>
          <th>Sesiones (mes)</th>
        </tr>
      </thead>
      <tbody>
        {dashboard.projects.map((p) => {
          // Los archivados no se pueden abrir desde la lista de proyectos activos.
          const open = p.archived ? undefined : () => onSelect(p.projectId);
          return (
            <tr
              key={p.projectId}
              className={p.archived ? "archived" : "clickable"}
              tabIndex={open ? 0 : undefined}
              onClick={open}
              onKeyDown={(e) => {
                if (open && (e.key === "Enter" || e.key === " ")) {
                  e.preventDefault();
                  open();
                }
              }}
            >
              <td>
                <span className="dot" style={{ background: colors.get(p.projectId) }} />
                {p.name}
                {p.archived && <span className="muted"> (archivado)</span>}
              </td>
              <Cell t={p.today} />
              <Cell t={p.week} />
              <Cell t={p.month} />
              <td>{p.month.sessions}</td>
            </tr>
          );
        })}
      </tbody>
      <tfoot>
        <tr>
          <th>Total</th>
          <Cell t={dashboard.today} />
          <Cell t={dashboard.week} />
          <Cell t={dashboard.month} />
          <td>{dashboard.month.sessions}</td>
        </tr>
      </tfoot>
    </table>
  );
}
```

- [ ] **Step 2: `DailyChart.tsx`**

```tsx
import { useState } from "react";
import { formatCost, formatDuration } from "../../format";
import { formatAxis, formatDay, labelEvery, niceScale, showLabel, stackDays, type ChartMode } from "../../dashboardMath";
import type { Dashboard } from "../../types";

const W = 760;
const H = 220;
const M = { top: 8, right: 8, bottom: 24, left: 48 };

interface Props {
  dashboard: Dashboard;
  mode: ChartMode;
  colors: Map<string, string>;
  names: Map<string, string>;
}

export function DailyChart({ dashboard, mode, colors, names }: Props) {
  const [hover, setHover] = useState<number | null>(null);
  const order = dashboard.projects.map((p) => p.projectId);
  const days = stackDays(dashboard, mode, order);
  const scale = niceScale(Math.max(0, ...days.map((d) => d.total)));
  const iw = W - M.left - M.right;
  const ih = H - M.top - M.bottom;
  const slot = iw / days.length;
  const bw = Math.max(1, slot * 0.7);
  const y = (v: number) => M.top + ih - (v / scale.max) * ih;
  const every = labelEvery(days.length);
  const fmt = (v: number) => (mode === "hours" ? formatDuration(v * 3600) : formatCost(v));
  const shown = hover == null ? null : days[hover];
  const used = order.filter((id) => days.some((d) => d.segments.some((s) => s.projectId === id)));

  return (
    <div className="chart">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={mode === "hours" ? "Horas activas por día" : "Costo por día"} onMouseLeave={() => setHover(null)}>
        {scale.ticks.map((t) => (
          <g key={t}>
            <line className="grid" x1={M.left} x2={W - M.right} y1={y(t)} y2={y(t)} />
            <text className="axis" x={M.left - 6} y={y(t)} textAnchor="end" dominantBaseline="middle">
              {formatAxis(t, mode)}
            </text>
          </g>
        ))}
        {days.map((day, i) => {
          const x0 = M.left + i * slot;
          return (
            <g
              key={day.date}
              tabIndex={0}
              aria-label={`${formatDay(day.date, true)}: ${fmt(day.total)}`}
              onMouseEnter={() => setHover(i)}
              onFocus={() => setHover(i)}
              onBlur={() => setHover(null)}
            >
              <rect className="hit" x={x0} y={M.top} width={slot} height={ih} />
              {day.segments.map((s) => (
                <rect key={s.projectId} x={x0 + (slot - bw) / 2} width={bw} y={y(s.y1)} height={Math.max(0, y(s.y0) - y(s.y1))} fill={colors.get(s.projectId)} />
              ))}
              {showLabel(i, days.length, every) && (
                <text className="axis" x={x0 + slot / 2} y={H - 6} textAnchor="middle">
                  {formatDay(day.date)}
                </text>
              )}
            </g>
          );
        })}
      </svg>
      {shown && hover != null && (
        <div className="chart-tip" style={{ left: `${((M.left + (hover + 0.5) * slot) / W) * 100}%` }}>
          <strong>{formatDay(shown.date, true)}</strong>
          {[...shown.segments].reverse().map((s) => (
            <div key={s.projectId}>
              <span className="dot" style={{ background: colors.get(s.projectId) }} />
              {names.get(s.projectId)}: {fmt(s.value)}
            </div>
          ))}
          <div className="muted">Total: {fmt(shown.total)}</div>
        </div>
      )}
      <div className="legend">
        {used.map((id) => (
          <span key={id}>
            <span className="dot" style={{ background: colors.get(id) }} />
            {names.get(id)}
          </span>
        ))}
      </div>
    </div>
  );
}
```

- [ ] **Step 3: `Dashboard.tsx`**

```tsx
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../api";
import { colorMap, RANGES, type ChartMode, type Range } from "../../dashboardMath";
import { DailyChart } from "./DailyChart";
import { SummaryTable } from "./SummaryTable";

const RANGE_KEY = "dashboard.range";
const MODE_KEY = "dashboard.mode";
const MODES: readonly ChartMode[] = ["hours", "cost"];

function load<T extends string | number>(key: string, allowed: readonly T[], fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return allowed.find((a) => String(a) === raw) ?? fallback;
  } catch {
    return fallback;
  }
}

function save(key: string, value: string | number) {
  try {
    localStorage.setItem(key, String(value));
  } catch {
    // Preferencia opcional: sin almacenamiento simplemente no se recuerda.
  }
}

export function Dashboard({ onSelect }: { onSelect: (projectId: string) => void }) {
  const [days, setDays] = useState<Range>(() => load(RANGE_KEY, RANGES, 30));
  const [mode, setMode] = useState<ChartMode>(() => load(MODE_KEY, MODES, "hours"));
  const q = useQuery({ queryKey: ["dashboard", days], queryFn: () => api.dashboard(days), refetchInterval: 60_000 });
  const d = q.data;
  const colors = colorMap((d?.projects ?? []).map((p) => p.projectId));
  const names = new Map((d?.projects ?? []).map((p) => [p.projectId, p.name]));

  return (
    <section className="dashboard">
      <header className="dashboard-header">
        <h2>Dashboard</h2>
        <div className="row">
          <div className="segmented" role="group" aria-label="Rango">
            {RANGES.map((r) => (
              <button key={r} className={r === days ? "active" : ""} aria-pressed={r === days} onClick={() => { setDays(r); save(RANGE_KEY, r); }}>
                {r} días
              </button>
            ))}
          </div>
          <div className="segmented" role="group" aria-label="Métrica del gráfico">
            {MODES.map((m) => (
              <button key={m} className={m === mode ? "active" : ""} aria-pressed={m === mode} onClick={() => { setMode(m); save(MODE_KEY, m); }}>
                {m === "hours" ? "Horas" : "Costo $"}
              </button>
            ))}
          </div>
        </div>
      </header>
      {q.isPending && <p className="muted">Cargando…</p>}
      {q.error && <p className="error">{String(q.error)}</p>}
      {d && (
        <>
          <SummaryTable dashboard={d} colors={colors} onSelect={onSelect} />
          {d.days.length === 0 ? (
            <p className="muted">Aún no hay actividad en este rango.</p>
          ) : (
            <DailyChart dashboard={d} mode={mode} colors={colors} names={names} />
          )}
        </>
      )}
    </section>
  );
}
```

- [ ] **Step 4: Estilos (añadir al final de `app/src/styles.css`)**

```css
.dashboard { padding: 12px 16px; border-bottom: 1px solid var(--border); overflow-y: auto; max-height: 60%; }
.dashboard-header { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; margin-bottom: 8px; }
.dashboard-header h2 { margin: 0; }
.segmented { display: inline-flex; }
.segmented button { border-radius: 0; margin-left: -1px; }
.segmented button:first-child { border-radius: 6px 0 0 6px; margin-left: 0; }
.segmented button:last-child { border-radius: 0 6px 6px 0; }
.segmented button.active { background: #22314d; border-color: var(--accent); }
table.summary { width: 100%; border-collapse: collapse; font-size: 13px; }
table.summary th, table.summary td { text-align: left; padding: 6px 8px; border-bottom: 1px solid var(--border); white-space: nowrap; }
table.summary tbody tr.clickable { cursor: pointer; }
table.summary tbody tr.clickable:hover, table.summary tbody tr.clickable:focus { background: #1d2330; outline: none; }
table.summary tr.archived { color: var(--muted); }
table.summary tfoot th, table.summary tfoot td { font-weight: 600; border-bottom: none; }
.dot { display: inline-block; width: 8px; height: 8px; border-radius: 50%; margin-right: 6px; vertical-align: middle; }
.chart { position: relative; margin-top: 16px; }
.chart svg { width: 100%; height: auto; display: block; }
.chart .grid { stroke: var(--border); stroke-width: 1; }
.chart .axis { fill: var(--muted); font-size: 11px; }
.chart .hit { fill: transparent; }
.chart g[tabindex]:focus { outline: none; }
.chart g[tabindex]:focus .hit, .chart g[tabindex]:hover .hit { fill: #ffffff0d; }
.chart-tip { position: absolute; top: 0; transform: translateX(-50%); background: var(--panel); border: 1px solid var(--border); border-radius: 6px; padding: 6px 8px; font-size: 12px; pointer-events: none; white-space: nowrap; z-index: 3; }
.legend { display: flex; flex-wrap: wrap; gap: 12px; margin-top: 6px; font-size: 12px; color: var(--muted); }
```

- [ ] **Step 5: Verificar**

Run: `pnpm -C app build` → OK (compila TS aunque `Dashboard` aún no se monte). `pnpm -C app test` → PASS.

- [ ] **Step 6: Commit**

```bash
git add app/src/components/dashboard app/src/styles.css
git commit -m "feat(ui): vista del dashboard con tabla y gráfico diario"
```

---

### Task 10: Navegación y refresco

**Files:**
- Modify: `app/src/components/ProjectSidebar.tsx`
- Modify: `app/src/App.tsx`
- Modify: `app/src/styles.css`

**Interfaces:**
- Consumes: `Dashboard` (Task 9).
- Produces: `ProjectSidebar` con `onSelect: (id: string | null) => void` (null = dashboard).

- [ ] **Step 1: Sidebar accesible**

En `ProjectSidebar.tsx`: cambiar el tipo de `onSelect` a `(id: string | null) => void` y reemplazar la lista por:

```tsx
      <button className={`nav-item${selectedId === null ? " selected" : ""}`} aria-current={selectedId === null ? "page" : undefined} onClick={() => onSelect(null)}>
        Dashboard
      </button>
      <ul className="project-list">
        {projects.map((p) => (
          <li key={p.id}>
            <button className={`project-item${p.id === selectedId ? " selected" : ""}`} aria-current={p.id === selectedId ? "page" : undefined} onClick={() => onSelect(p.id)}>
              <span className="name">{p.name}</span>
              {!p.pathExists && <span className="warn" title="La ruta no existe">⚠</span>}
              <ProjectTimeBadge projectId={p.id} />
            </button>
          </li>
        ))}
      </ul>
```

En `styles.css`, reemplazar las tres reglas `.project-list li`, `.project-list li:hover` y `.project-list li.selected` por:

```css
.nav-item, .project-item { display: flex; align-items: center; gap: 6px; width: 100%; padding: 8px; border: none; border-radius: 6px; background: transparent; text-align: left; }
.nav-item { margin-bottom: 8px; font-weight: 600; }
.nav-item:hover, .project-item:hover { background: #1d2330; }
.nav-item.selected, .project-item.selected { background: #22314d; }
.nav-item:focus-visible, .project-item:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
```

- [ ] **Step 2: `App.tsx`**

- `import { Dashboard } from "./components/dashboard/Dashboard";`
- en `refreshMetrics` añadir `qc.invalidateQueries({ queryKey: ["dashboard"] });`
- en el listener de `onUsage` añadir `qc.invalidateQueries({ queryKey: ["dashboard"] });`
- reemplazar `<p className="muted empty">Selecciona o crea un proyecto.</p>` por `<Dashboard onSelect={setSelectedId} />`.

(`setSelectedId` ya es `Dispatch<SetStateAction<string | null>>`, compatible con ambas props.)

- [ ] **Step 3: Verificar**

Run: `pnpm -C app test` y `pnpm -C app build` → OK. `grep -n "empty" app/src/styles.css`: si `.empty` ya no se usa en ningún `.tsx` (`grep -rn "\"muted empty\"\|className=\"empty\"" app/src`), borra la regla.

- [ ] **Step 4: Commit**

```bash
git add app/src
git commit -m "feat(ui): dashboard como pantalla de inicio y sidebar accesible con teclado"
```

---

### Task 11: CSP, verificación en la app y documentación

**Files:**
- Modify: `app/src-tauri/tauri.conf.json`
- Modify: `docs/next-steps.md` (está sin trackear en git: se añade en este commit)

- [ ] **Step 1: CSP**

En `tauri.conf.json`, reemplazar `"security": { "csp": null }` por:

```json
    "security": {
      "csp": "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src ipc: http://ipc.localhost",
      "devCsp": "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src ipc: http://ipc.localhost ws://localhost:1420 http://localhost:1420"
    }
```

(`devCsp` permite el script inline del refresco de React y el websocket de HMR de Vite, solo en desarrollo.)

- [ ] **Step 2: Comprobar compilación**

Run: `cargo test --workspace` y `pnpm -C app build` → OK (Tauri valida la configuración al compilar `orchestator-app`).

- [ ] **Step 3: Verificación en la ventana (con el usuario)**

Run en segundo plano: `pnpm -C app tauri dev`. Pide al usuario que, en la ventana:
1. Vea el dashboard al abrir (sin proyecto seleccionado); cambie 7/30/90 y Horas/Costo; pase el ratón y use Tab sobre las barras (tooltip).
2. Pulse una fila de la tabla → abre el proyecto; pulse "Dashboard" en el sidebar → vuelve. Navegue el sidebar con Tab/Enter.
3. Compare el badge del proyecto con la fila "Hoy" del dashboard: el tiempo activo coincide.
4. Abra una Shell, escriba algo y compruebe que la terminal funciona y que con Claude Code la línea de uso se actualiza.
5. Abra las DevTools (clic derecho → Inspeccionar, o Ctrl+Shift+I) y confirme que la consola **no** muestra violaciones de CSP.

Después, `pnpm -C app tauri build --no-bundle` y repetir los puntos 1, 4 y 5 con el ejecutable de `target/release`. Si aparece una violación de CSP, ajusta solo la directiva afectada y repite.

- [ ] **Step 4: Actualizar `docs/next-steps.md`**

- Cabecera: plan 3 (dashboard global) completado, con el hash del último commit.
- Sección 1 (pruebas manuales): añadir los 5 puntos del Step 3 de esta task.
- Sección 2: sustituir el dashboard por el siguiente plan recomendado: **Llamadas a herramientas** (mover desde la sección 3).
- Sección 4: quitar "La etiqueta `<li>` del sidebar no es accesible con el teclado".

- [ ] **Step 5: Commit**

```bash
git add app/src-tauri/tauri.conf.json docs/next-steps.md
git commit -m "feat(app): política de seguridad de contenido y next-steps del plan 3"
```
