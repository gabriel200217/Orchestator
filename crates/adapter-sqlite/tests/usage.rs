use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{AgentUsage, NewProject, Project, Session, SessionId, UsageTotals};
use orchestator_core::ports::{ProjectRepo, SessionRepo, UsageRepo};
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo, SqliteUsageRepo};

fn t(secs: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap() + Duration::seconds(secs)
}

struct Fx {
    usage: SqliteUsageRepo,
    sessions: SqliteSessionRepo,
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
        usage: SqliteUsageRepo::new(db.clone()),
        sessions: SqliteSessionRepo::new(db),
        project,
    }
}

fn session(f: &Fx, start: i64) -> Session {
    let s = Session::start(f.project.id, "claude-code".into(), t(start));
    f.sessions.insert(&s).unwrap();
    s
}

fn u(session_id: SessionId, id: &str, input: i64, cost: f64, priced: bool) -> AgentUsage {
    AgentUsage {
        session_id,
        message_id: id.into(),
        model: "claude-opus-5-5".into(),
        input,
        output: 10,
        cache_read: 100,
        cache_write_5m: 1,
        cache_write_1h: 2,
        sidechain: false,
        cost_usd: cost,
        priced,
        ts: t(1),
    }
}

#[test]
fn record_ignores_existing_message_ids_and_returns_inserted() {
    let f = fx();
    let s = session(&f, 0);
    let first = f
        .usage
        .record(&[u(s.id, "m1", 5, 1.0, true), u(s.id, "m2", 5, 1.0, true)])
        .unwrap();
    assert_eq!(first.len(), 2);
    let again = f
        .usage
        .record(&[u(s.id, "m2", 5, 1.0, true), u(s.id, "m3", 7, 0.5, true)])
        .unwrap();
    assert_eq!(
        again
            .iter()
            .map(|x| x.message_id.as_str())
            .collect::<Vec<_>>(),
        vec!["m3"]
    );
}

#[test]
fn session_totals_sum_and_count_unpriced() {
    let f = fx();
    let s = session(&f, 0);
    f.usage
        .record(&[u(s.id, "m1", 5, 1.25, true), u(s.id, "m2", 3, 0.0, false)])
        .unwrap();
    assert_eq!(
        f.usage.session_totals(&s.id).unwrap(),
        UsageTotals {
            input: 8,
            output: 20,
            cache_read: 200,
            cache_write_5m: 2,
            cache_write_1h: 4,
            cost_usd: 1.25,
            messages: 2,
            unpriced_messages: 1,
        }
    );
    assert_eq!(
        f.usage.session_totals(&SessionId::new()).unwrap(),
        UsageTotals::default()
    );
}

#[test]
fn project_totals_filter_by_message_ts() {
    let f = fx();
    let s = session(&f, 0);
    let mut old = u(s.id, "a", 1, 1.0, true);
    old.ts = t(0);
    let mut new = u(s.id, "b", 2, 2.0, true);
    new.ts = t(1000);
    f.usage.record(&[old, new]).unwrap();
    assert_eq!(
        f.usage
            .project_totals(&f.project.id, t(0))
            .unwrap()
            .messages,
        2
    );
    let recent = f.usage.project_totals(&f.project.id, t(500)).unwrap();
    assert_eq!(
        (recent.messages, recent.input, recent.cost_usd),
        (1, 2, 2.0)
    );
}

#[test]
fn unknown_session_violates_foreign_key() {
    let f = fx();
    assert!(matches!(
        f.usage.record(&[u(SessionId::new(), "x", 1, 0.0, false)]),
        Err(CoreError::Storage(_))
    ));
}

#[test]
fn migrates_a_version_2_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v2.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../migrations/001_projects.sql"))
            .unwrap();
        conn.execute_batch(include_str!("../migrations/002_sessions.sql"))
            .unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
    }
    let db = Db::open(&path).unwrap();
    assert_eq!(
        db.schema_version().unwrap(),
        orchestator_sqlite::latest_version()
    );
}
