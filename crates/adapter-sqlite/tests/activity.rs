use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use orchestator_core::domain::{ActivitySegment, AgentUsage, NewProject, Project, Session};
use orchestator_core::ports::{ActivityRepo, ProjectRepo, SessionRepo, UsageRepo};
use orchestator_sqlite::{
    Db, SqliteActivityRepo, SqliteProjectRepo, SqliteSessionRepo, SqliteUsageRepo,
};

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
    ActivitySegment {
        start: t(a),
        end: t(b),
    }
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
    assert_eq!(
        (points[0].ts, points[0].cost_usd, points[0].project_id),
        (t(1000), 2.0, f.project.id)
    );
}
