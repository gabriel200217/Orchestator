use chrono::{DateTime, Datelike, Days, NaiveDate, TimeZone, Utc};

pub fn start_of_day<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    local_midnight(now, now.date_naive())
}

/// Lunes 00:00 local de la semana de `now`.
pub fn start_of_week<Tz: TimeZone>(now: &DateTime<Tz>) -> DateTime<Utc> {
    let back = u64::from(now.weekday().num_days_from_monday());
    local_midnight(now, now.date_naive() - Days::new(back))
}

fn local_midnight<Tz: TimeZone>(now: &DateTime<Tz>, date: NaiveDate) -> DateTime<Utc> {
    let midnight = date.and_hms_opt(0, 0, 0).expect("medianoche válida");
    now.timezone()
        .from_local_datetime(&midnight)
        .earliest()
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|| now.with_timezone(&Utc))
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
}
