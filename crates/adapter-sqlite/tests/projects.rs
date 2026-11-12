use chrono::{TimeZone, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{NewProject, Project};
use orchestator_core::ports::ProjectRepo;
use orchestator_sqlite::{Db, SqliteProjectRepo, latest_version};

fn project(name: &str, dir: &str) -> Project {
    let at = Utc.with_ymd_and_hms(2026, 11, 8, 10, 0, 0).unwrap();
    Project::create(
        NewProject {
            name: name.into(),
            path: std::env::temp_dir().join(dir),
            default_agent: "shell".into(),
            tags: vec!["rust".into(), "cli".into()],
        },
        at,
    )
    .unwrap()
}

#[test]
fn migrations_set_schema_version() {
    let db = Db::open_in_memory().unwrap();
    assert_eq!(db.schema_version().unwrap(), latest_version());
}

#[test]
fn insert_get_roundtrip() {
    let repo = SqliteProjectRepo::new(Db::open_in_memory().unwrap());
    let p = project("Demo", "demo");
    repo.insert(&p).unwrap();
    assert_eq!(repo.get(&p.id).unwrap(), Some(p));
}

#[test]
fn list_orders_by_name_and_filters_archived() {
    let repo = SqliteProjectRepo::new(Db::open_in_memory().unwrap());
    let mut b = project("beta", "b");
    repo.insert(&project("Alpha", "a")).unwrap();
    repo.insert(&b).unwrap();
    repo.insert(&project("Gamma", "g")).unwrap();
    b.archived = true;
    repo.update(&b).unwrap();

    let names = |v: Vec<Project>| v.into_iter().map(|p| p.name).collect::<Vec<_>>();
    assert_eq!(names(repo.list(false).unwrap()), vec!["Alpha", "Gamma"]);
    assert_eq!(
        names(repo.list(true).unwrap()),
        vec!["Alpha", "beta", "Gamma"]
    );
}

#[test]
fn update_unknown_is_not_found() {
    let repo = SqliteProjectRepo::new(Db::open_in_memory().unwrap());
    assert!(matches!(
        repo.update(&project("X", "x")),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn file_db_persists_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    let p = project("Demo", "demo");
    {
        let repo = SqliteProjectRepo::new(Db::open(&path).unwrap());
        repo.insert(&p).unwrap();
    }
    let db = Db::open(&path).unwrap();
    assert_eq!(db.schema_version().unwrap(), latest_version());
    assert_eq!(SqliteProjectRepo::new(db).get(&p.id).unwrap(), Some(p));
}

#[test]
fn newer_schema_version_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    drop(Db::open(&path).unwrap());
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    let err = Db::open(&path).err().expect("debía rechazar la BD");
    assert!(
        matches!(&err, orchestator_core::CoreError::Storage(m) if m.contains("más nueva")),
        "{err}"
    );
}

#[test]
fn agents_see_all_repos_roundtrips() {
    let db = Db::open_in_memory().unwrap();
    let repo = SqliteProjectRepo::new(db);
    let mut p = project("A", "a");
    repo.insert(&p).unwrap();
    assert!(!repo.get(&p.id).unwrap().unwrap().agents_see_all_repos);
    p.agents_see_all_repos = true;
    repo.update(&p).unwrap();
    assert!(repo.get(&p.id).unwrap().unwrap().agents_see_all_repos);
}
