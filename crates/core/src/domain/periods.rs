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

/// `[medianoche de hace days-1 días, medianoche de mañana)` en hora local, en UTC.
pub fn day_range<Tz: TimeZone>(now: &DateTime<Tz>, days: u32) -> (DateTime<Utc>, DateTime<Utc>) {
    let tz = now.timezone();
    let today = now.date_naive();
    let first = today - Days::new(u64::from(days.saturating_sub(1)));
    (
        local_midnight(&tz, first),
        local_midnight(&tz, today + Days::new(1)),
    )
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

    #[test]
    fn day_range_covers_whole_local_days() {
        let (from, to) = day_range(&bogota(2026, 11, 9, 15, 30), 7);
        assert_eq!((from, to), (utc(2026, 11, 3, 5), utc(2026, 11, 10, 5)));
    }
}
