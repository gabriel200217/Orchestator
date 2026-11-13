use std::sync::Arc;

use chrono::{DateTime, Duration, TimeZone, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{ActivitySegment, NewProject, Project, ProjectId, RoleKey, Session};
use orchestator_core::ports::{ProjectRepo, SessionRepo};
use orchestator_core::testing::seed_repo;
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteRepoRepo, SqliteSessionRepo};

fn t(secs: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 8, 9, 0, 0).unwrap() + Duration::seconds(secs)
}

fn setup() -> (SqliteSessionRepo, Project) {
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
    (SqliteSessionRepo::new(db), project)
}

fn session(p: &Project, start: i64, total: i64, active: i64) -> Session {
    let mut s = Session::start(p.id, "shell".into(), t(start));
    s.total_secs = total;
    s.active_secs = active;
    s
}

#[test]
fn insert_update_and_list_newest_first() {
    let (repo, p) = setup();
    let a = session(&p, 0, 0, 0);
    let mut b = session(&p, 100, 0, 0);
    repo.insert(&a).unwrap();
    repo.insert(&b).unwrap();
    b.ended_at = Some(t(160));
    b.total_secs = 60;
    b.active_secs = 20;
    b.exit_code = Some(0);
    repo.update(&b).unwrap();

    let list = repo.list_by_project(&p.id, 10).unwrap();
    assert_eq!(list, vec![b.clone(), a]);
    assert_eq!(repo.list_by_project(&p.id, 1).unwrap(), vec![b]);
}

#[test]
fn update_unknown_is_not_found() {
    let (repo, p) = setup();
    assert!(matches!(
        repo.update(&session(&p, 0, 0, 0)),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn unknown_project_violates_foreign_key() {
    let (repo, _) = setup();
    let orphan = Session::start(ProjectId::new(), "shell".into(), t(0));
    assert!(matches!(repo.insert(&orphan), Err(CoreError::Storage(_))));
}

#[test]
fn replace_segments_overwrites() {
    let (repo, p) = setup();
    let s = session(&p, 0, 0, 0);
    repo.insert(&s).unwrap();
    repo.replace_segments(
        &s.id,
        &[ActivitySegment {
            start: t(0),
            end: t(10),
        }],
    )
    .unwrap();
    let new = [
        ActivitySegment {
            start: t(0),
            end: t(20),
        },
        ActivitySegment {
            start: t(400),
            end: t(430),
        },
    ];
    repo.replace_segments(&s.id, &new).unwrap();
    assert_eq!(repo.segments(&s.id).unwrap(), new.to_vec());
}

#[test]
fn close_dangling_uses_total_secs() {
    let (repo, p) = setup();
    let s = session(&p, 0, 90, 30);
    repo.insert(&s).unwrap();
    assert_eq!(repo.close_dangling().unwrap(), 1);
    assert_eq!(
        repo.list_by_project(&p.id, 1).unwrap()[0].ended_at,
        Some(t(90))
    );
    assert_eq!(repo.close_dangling().unwrap(), 0);
}

#[test]
fn resumed_from_roundtrips() {
    let (repo, p) = setup();
    let first = session(&p, 0, 0, 0);
    repo.insert(&first).unwrap();
    let mut second = session(&p, 10, 0, 0);
    second.resumed_from = Some(first.id);
    repo.insert(&second).unwrap();
    let list = repo.list_by_project(&p.id, 10).unwrap();
    assert_eq!(list[0].resumed_from, Some(first.id));
    assert_eq!(list[1].resumed_from, None);
}

#[test]
fn find_returns_the_session_or_none() {
    let (repo, p) = setup();
    let mut s = session(&p, 0, 0, 0);
    s.resumed_from = Some(orchestator_core::domain::SessionId::new());
    repo.insert(&s).unwrap();
    assert_eq!(repo.find(&s.id).unwrap(), Some(s));
    assert_eq!(
        repo.find(&orchestator_core::domain::SessionId::new())
            .unwrap(),
        None
    );
}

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

#[test]
fn repo_fields_roundtrip() {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let projects = SqliteProjectRepo::new(db.clone());
    let repos = SqliteRepoRepo::new(db.clone());
    let sessions = SqliteSessionRepo::new(db);
    let p = Project::create(
        NewProject {
            name: "P".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        t(0),
    )
    .unwrap();
    projects.insert(&p).unwrap();
    let r = seed_repo(&repos, p.id, "back", std::env::temp_dir().join("back"));
    let mut s = Session::start(p.id, "shell".into(), t(0));
    s.repo_id = Some(r.id);
    s.all_repos = true;
    sessions.insert(&s).unwrap();
    let got = sessions.find(&s.id).unwrap().unwrap();
    assert_eq!(got.repo_id, Some(r.id));
    assert!(got.all_repos);
    assert_eq!(got, s);
}

#[test]
fn role_roundtrips() {
    let (repo, p) = setup();
    let mut s = session(&p, 0, 0, 0);
    s.role = Some(RoleKey::Review);
    repo.insert(&s).unwrap();
    assert_eq!(
        repo.find(&s.id).unwrap().unwrap().role,
        Some(RoleKey::Review)
    );
    let plain = session(&p, 5, 0, 0);
    repo.insert(&plain).unwrap();
    assert_eq!(repo.find(&plain.id).unwrap().unwrap().role, None);
}
