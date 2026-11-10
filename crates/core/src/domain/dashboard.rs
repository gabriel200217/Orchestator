use chrono::{DateTime, Days, NaiveDate, TimeZone, Utc};
use serde::Serialize;

use crate::domain::periods::local_midnight;
use crate::domain::{Progress, ProjectId};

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
    /// Avance de tareas (estado actual, no depende del rango). `counted = 0`: sin tareas.
    pub progress: Progress,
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
        let mut a = PeriodTotals {
            active_secs: 1,
            total_secs: 2,
            cost_usd: 0.5,
            sessions: 1,
        };
        a.add(&PeriodTotals {
            active_secs: 10,
            total_secs: 20,
            cost_usd: 1.0,
            sessions: 2,
        });
        assert_eq!(
            a,
            PeriodTotals {
                active_secs: 11,
                total_secs: 22,
                cost_usd: 1.5,
                sessions: 3
            }
        );
    }
}
