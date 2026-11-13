use chrono::{TimeZone, Utc};
use orchestator_core::domain::{NewProject, Project};
use orchestator_core::ports::{ProjectRepo, RepoRepo};
use orchestator_core::testing::seed_repo;
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteRepoRepo, latest_version, migrate_to};

fn project(name: &str) -> Project {
    Project::create(
        NewProject {
            name: name.into(),
            path: std::env::temp_dir().join(name),
            default_agent: "shell".into(),
            tags: vec![],
        },
        Utc.with_ymd_and_hms(2026, 11, 12, 10, 0, 0).unwrap(),
    )
    .unwrap()
}

#[test]
fn migration_012_is_the_latest() {
    assert_eq!(latest_version(), 12);
}

#[test]
fn crud_and_order() {
    let db = Db::open_in_memory().unwrap();
    let projects = SqliteProjectRepo::new(db.clone());
    let repos = SqliteRepoRepo::new(db);
    let p = project("P");
    projects.insert(&p).unwrap();
    let a = seed_repo(&repos, p.id, "back", std::env::temp_dir().join("back"));
    let mut b = seed_repo(&repos, p.id, "front", std::env::temp_dir().join("front"));
    assert_eq!(repos.get(&a.id).unwrap(), Some(a.clone()));
    repos.swap_positions(&a.id, &b.id).unwrap();
    let names: Vec<String> = repos
        .list(&p.id, false)
        .unwrap()
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, vec!["front", "back"]);
    b.archived = true;
    b.name = "web".into();
    repos.update(&b).unwrap();
    assert_eq!(repos.list(&p.id, false).unwrap().len(), 1);
    assert_eq!(repos.list(&p.id, true).unwrap().len(), 2);
    assert_eq!(repos.list_all_active().unwrap().len(), 1);
    assert_eq!(repos.get(&b.id).unwrap().unwrap().name, "web");
}

#[test]
fn migration_009_creates_one_repo_per_project_and_links_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        migrate_to(&mut conn, 8).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, path, default_agent, tags, created_at, archived) \
             VALUES ('11111111-1111-4111-8111-111111111111', 'BE', 'E:\\BE Backend', 'shell', '[]', 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, project_id, agent_id, started_at, total_secs, active_secs) \
             VALUES ('22222222-2222-4222-8222-222222222222', '11111111-1111-4111-8111-111111111111', 'shell', 0, 0, 0)",
            [],
        )
        .unwrap();
    }
    let db = Db::open(&path).unwrap();
    let repos = SqliteRepoRepo::new(db.clone());
    let pid = "11111111-1111-4111-8111-111111111111".parse().unwrap();
    let list = repos.list(&pid, false).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].position, 0);
    assert_eq!(list[0].path, std::path::PathBuf::from("E:\\BE Backend"));
    // El nombre sale de la carpeta (en Linux, `\` no separa: la ruta entera).
    assert_eq!(
        list[0].name,
        orchestator_core::domain::default_repo_name(&list[0].path)
    );
    drop(repos);
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let linked: String = conn
        .query_row("SELECT repo_id FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(linked, list[0].id.to_string());
    // La 010 borra la ruta del proyecto: ahora vive en su repo.
    let path_cols: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('projects') WHERE name = 'path'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(path_cols, 0);
}
