use chrono::{DateTime, Duration, Utc};

use crate::domain::ActivitySegment;

/// Convierte una secuencia de heartbeats (input/output) en segmentos de
/// actividad. Huecos mayores que `idle` parten el segmento. Puro: no lee el reloj.
#[derive(Debug, Clone)]
pub struct ActivityTracker {
    idle: Duration,
    segments: Vec<ActivitySegment>,
}

impl ActivityTracker {
    pub fn new(idle: Duration) -> Self {
        Self {
            idle,
            segments: Vec::new(),
        }
    }

    pub fn record(&mut self, at: DateTime<Utc>) {
        if let Some(last) = self.segments.last_mut() {
            if at <= last.end {
                return;
            }
            if at - last.end <= self.idle {
                last.end = at;
                return;
            }
        }
        self.segments.push(ActivitySegment { start: at, end: at });
    }

    pub fn segments(&self) -> &[ActivitySegment] {
        &self.segments
    }

    pub fn active_secs(&self) -> i64 {
        self.segments.iter().map(ActivitySegment::secs).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone, Utc};

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap()
    }
    fn at(secs: i64) -> DateTime<Utc> {
        t0() + Duration::seconds(secs)
    }
    fn tracker() -> ActivityTracker {
        ActivityTracker::new(Duration::minutes(5))
    }

    #[test]
    fn empty_is_zero() {
        assert_eq!(tracker().active_secs(), 0);
        assert!(tracker().segments().is_empty());
    }

    #[test]
    fn close_events_merge_into_one_segment() {
        let mut t = tracker();
        for s in [0, 60, 120] {
            t.record(at(s));
        }
        assert_eq!(t.segments().len(), 1);
        assert_eq!(t.active_secs(), 120);
    }

    #[test]
    fn gap_over_idle_splits_segments() {
        let mut t = tracker();
        t.record(at(0));
        t.record(at(60));
        t.record(at(60 + 6 * 60));
        t.record(at(60 + 6 * 60 + 30));
        assert_eq!(t.segments().len(), 2);
        assert_eq!(t.active_secs(), 90);
    }

    #[test]
    fn gap_exactly_idle_still_merges() {
        let mut t = tracker();
        t.record(at(0));
        t.record(at(300));
        assert_eq!(t.segments().len(), 1);
        assert_eq!(t.active_secs(), 300);
    }

    #[test]
    fn out_of_order_events_are_ignored() {
        let mut t = tracker();
        t.record(at(100));
        t.record(at(50));
        t.record(at(100));
        assert_eq!(
            t.segments(),
            &[ActivitySegment {
                start: at(100),
                end: at(100)
            }]
        );
    }
}
