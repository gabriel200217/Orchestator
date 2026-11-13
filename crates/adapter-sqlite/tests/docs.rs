use chrono::{Duration, SubsecRound, Utc};
use orchestator_core::domain::{Doc, NewDoc, NewProject, Project, Session};
use orchestator_core::ports::{DocRepo, ProjectRepo, SessionRepo};
use orchestator_sqlite::{Db, SqliteDocRepo, SqliteProjectRepo, SqliteSessionRepo};

#[test]
fn docs_crud_and_order() {
    let db = Db::open_in_memory().unwrap();
    let now = Utc::now().trunc_subsecs(3);
    let p = Project::create(
        NewProject {
            name: "P".into(),
            path: std::env::temp_dir(),
            default_agent: "shell".into(),
            tags: vec![],
        },
        now,
    )
    .unwrap();
    SqliteProjectRepo::new(db.clone()).insert(&p).unwrap();
    let session = Session::start(p.id, "claude-code".into(), now);
    SqliteSessionRepo::new(db.clone()).insert(&session).unwrap();
    let docs = SqliteDocRepo::new(db);
    let new = |title: &str| {
        Doc::create(
            NewDoc {
                project_id: p.id,
                repo_id: None,
                title: title.into(),
                body: "# texto\n".into(),
                session_id: Some(session.id),
            },
            now,
        )
        .unwrap()
    };
    let mut a = new("A");
    let b = new("B");
    docs.insert(&a).unwrap();
    docs.insert(&b).unwrap();
    assert_eq!(docs.get(&a.id).unwrap().unwrap(), a);
    let titles = |docs: &SqliteDocRepo| -> Vec<String> {
        docs.list_for_project(&p.id)
            .unwrap()
            .into_iter()
            .map(|d| d.title)
            .collect()
    };
    // Mismo `updated_at`: primero el último dado de alta.
    assert_eq!(titles(&docs), vec!["B", "A"]);
    a.body = "v2".into();
    a.updated_at = now + Duration::seconds(5);
    docs.update(&a).unwrap();
    assert_eq!(docs.get(&a.id).unwrap().unwrap(), a);
    assert_eq!(titles(&docs), vec!["A", "B"]);
    docs.delete(&a.id).unwrap();
    assert!(docs.get(&a.id).unwrap().is_none());
    assert!(docs.delete(&a.id).is_err());
    assert!(docs.update(&a).is_err());
}
