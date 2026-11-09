use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use orchestator_core::domain::{NewProject, Project, Session, SessionId, ToolEvent};
use orchestator_core::ports::{ProjectRepo, SessionRepo, ToolCallRepo};
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteSessionRepo, SqliteToolCallRepo};

fn t(secs: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 9, 9, 0, 0).unwrap() + Duration::seconds(secs)
}

struct Fx {
    tools: SqliteToolCallRepo,
    sessions: SqliteSessionRepo,
    projects: SqliteProjectRepo,
    project: Project,
}

fn project(name: &str) -> Project {
    Project::create(
        NewProject {
            name: name.into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        t(0),
    )
    .unwrap()
}

fn fx() -> Fx {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let projects = SqliteProjectRepo::new(db.clone());
    let p = project("Demo");
    projects.insert(&p).unwrap();
    Fx {
        tools: SqliteToolCallRepo::new(db.clone()),
        sessions: SqliteSessionRepo::new(db),
        projects,
        project: p,
    }
}

fn session(f: &Fx, p: &Project, start: i64, ended: bool) -> Session {
    let mut s = Session::start(p.id, "claude-code".into(), t(start));
    f.sessions.insert(&s).unwrap();
    if ended {
        s.ended_at = Some(t(start + 60));
        s.total_secs = 60;
        s.exit_code = Some(0);
        f.sessions.update(&s).unwrap();
    }
    s
}

fn started(id: &str, s: SessionId, name: &str, at: i64) -> ToolEvent {
    ToolEvent::Started {
        tool_use_id: id.into(),
        session_id: s,
        name: name.into(),
        server: None,
        detail: None,
        sidechain: false,
        ts: t(at),
    }
}

fn finished(id: &str, at: i64, is_error: bool) -> ToolEvent {
    ToolEvent::Finished {
        tool_use_id: id.into(),
        ts: t(at),
        is_error,
    }
}

#[test]
fn record_is_idempotent_and_ignores_orphans() {
    let f = fx();
    let s = session(&f, &f.project, 0, false);
    let first = f
        .tools
        .record(&[
            started("a", s.id, "Bash", 1),
            started("a", s.id, "Bash", 1),
            finished("a", 3, true),
        ])
        .unwrap();
    assert_eq!(first, 2); // un inicio + un final
    // Final repetido y final huérfano: no cambian nada.
    assert_eq!(
        f.tools
            .record(&[finished("a", 9, false), finished("zz", 9, false)])
            .unwrap(),
        0
    );
    let calls = f.tools.session_calls(&s.id).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].started_at, calls[0].ended_at, calls[0].is_error),
        (t(1), Some(t(3)), Some(true))
    );
    assert_eq!(calls[0].name, "Bash");
}

#[test]
fn keeps_server_detail_and_sidechain() {
    let f = fx();
    let s = session(&f, &f.project, 0, false);
    f.tools
        .record(&[ToolEvent::Started {
            tool_use_id: "m".into(),
            session_id: s.id,
            name: "authenticate".into(),
            server: Some("canva".into()),
            detail: Some("d".into()),
            sidechain: true,
            ts: t(1),
        }])
        .unwrap();
    let c = &f.tools.session_calls(&s.id).unwrap()[0];
    assert_eq!(
        (c.server.as_deref(), c.detail.as_deref(), c.sidechain),
        (Some("canva"), Some("d"), true)
    );
    assert_eq!((c.ended_at, c.is_error), (None, None));
}

#[test]
fn range_calls_filter_by_time_and_project() {
    let f = fx();
    let other = project("Otro");
    f.projects.insert(&other).unwrap();
    let s1 = session(&f, &f.project, 0, false);
    let s2 = session(&f, &other, 0, false);
    f.tools
        .record(&[
            started("a", s1.id, "Bash", 10),
            started("b", s1.id, "Read", 500),
            started("c", s2.id, "Bash", 20),
        ])
        .unwrap();
    let ids = |v: Vec<orchestator_core::domain::ToolCall>| -> Vec<String> {
        v.into_iter().map(|c| c.tool_use_id).collect()
    };
    assert_eq!(
        ids(f.tools.range_calls(t(0), t(100), None).unwrap()),
        vec!["a", "c"]
    );
    assert_eq!(
        ids(f
            .tools
            .range_calls(t(0), t(1000), Some(&f.project.id))
            .unwrap()),
        vec!["a", "b"]
    );
    assert!(
        f.tools
            .range_calls(t(600), t(700), None)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn unscanned_sessions_and_mark_scanned() {
    let f = fx();
    let open = session(&f, &f.project, 0, false);
    let a = session(&f, &f.project, 10, true);
    let b = session(&f, &f.project, 20, true);
    let ids: Vec<SessionId> = f
        .tools
        .unscanned_sessions()
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(ids, vec![a.id, b.id]);
    assert!(!ids.contains(&open.id));
    f.tools.mark_scanned(&a.id).unwrap();
    let ids: Vec<SessionId> = f
        .tools
        .unscanned_sessions()
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(ids, vec![b.id]);
}
