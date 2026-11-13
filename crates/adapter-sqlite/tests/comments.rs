use chrono::{SubsecRound, Utc};
use orchestator_core::domain::{Author, NewProject, NewTask, Project, Session, Task, TaskComment};
use orchestator_core::ports::{CommentRepo, ProjectRepo, SessionRepo, TaskRepo};
use orchestator_sqlite::{
    Db, SqliteCommentRepo, SqliteProjectRepo, SqliteSessionRepo, SqliteTaskRepo,
};

#[test]
fn comments_roundtrip_order_count_and_cascade() {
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
    let tasks = SqliteTaskRepo::new(db.clone());
    let new = |title: &str, position| {
        Task::create(
            NewTask {
                project_id: p.id,
                milestone_id: None,
                title: title.into(),
                body: String::new(),
                repo_id: None,
            },
            position,
            now,
        )
        .unwrap()
    };
    let (a, b) = (new("a", 0), new("b", 1));
    tasks.insert(&a).unwrap();
    tasks.insert(&b).unwrap();
    let comments = SqliteCommentRepo::new(db);
    let c1 = TaskComment::create(a.id, Author::Human, None, "uno", now).unwrap();
    let c2 = TaskComment::create(a.id, Author::Agent, Some(session.id), "dos", now).unwrap();
    let c3 = TaskComment::create(b.id, Author::Human, None, "tres", now).unwrap();
    for c in [&c1, &c2, &c3] {
        comments.add(c).unwrap();
    }
    assert_eq!(comments.list_for_task(&a.id).unwrap(), vec![c1, c2]);
    let counts = comments.counts_for_project(&p.id).unwrap();
    assert_eq!((counts[&a.id], counts[&b.id]), (2, 1));
    tasks.delete(&a.id).unwrap();
    assert!(comments.list_for_task(&a.id).unwrap().is_empty());
    assert_eq!(comments.counts_for_project(&p.id).unwrap().len(), 1);
}
