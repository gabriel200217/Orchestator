use std::sync::Arc;

use chrono::Utc;
use orchestator_core::domain::{LineDelta, NewProject, Project, Session, SessionId};
use orchestator_core::ports::{ProjectRepo, SessionPendingRepo, SessionRepo};
use orchestator_sqlite::{
    Db, SqliteProjectRepo, SqliteSessionPendingRepo, SqliteSessionRepo, latest_version,
};

fn setup() -> (SqliteSessionPendingRepo, Session) {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let projects = SqliteProjectRepo::new(db.clone());
    let p = Project::create(
        NewProject {
            name: "Demo".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        Utc::now(),
    )
    .unwrap();
    projects.insert(&p).unwrap();
    let s = Session::start(p.id, "shell".into(), Utc::now());
    SqliteSessionRepo::new(db.clone()).insert(&s).unwrap();
    (SqliteSessionPendingRepo::new(db), s)
}

#[test]
fn migration_007_is_the_latest() {
    assert_eq!(latest_version(), 7);
}

#[test]
fn save_replaces_and_get_many_skips_missing_ids() {
    let (repo, s) = setup();
    repo.save(
        &s.id,
        &LineDelta {
            files: 1,
            added: 2,
            removed: 3,
        },
    )
    .unwrap();
    repo.save(
        &s.id,
        &LineDelta {
            files: 4,
            added: 5,
            removed: 6,
        },
    )
    .unwrap();
    let got = repo.get_many(&[s.id, SessionId::new()]).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[&s.id],
        LineDelta {
            files: 4,
            added: 5,
            removed: 6
        }
    );
    assert!(repo.get_many(&[]).unwrap().is_empty());
}
