use std::sync::Arc;

use chrono::{DateTime, SubsecRound, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{
    NewProject, Project, ProjectId, RoleKey, Session, SessionId, StepStatus, instantiate_pipeline,
    role_def,
};
use orchestator_core::ports::{ProjectRepo, SessionRepo, StepRepo};
use orchestator_core::testing::seed_repo;
use orchestator_sqlite::{
    Db, SqliteProjectRepo, SqliteRepoRepo, SqliteSessionRepo, SqliteStepRepo, migrate_to,
};

/// Como `SystemClock`: SQLite guarda epoch ms.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(3)
}

fn project(db: &Arc<Db>) -> ProjectId {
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
    SqliteProjectRepo::new(db.clone()).insert(&p).unwrap();
    p.id
}

fn setup() -> (Arc<Db>, SqliteStepRepo, ProjectId) {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
    let pid = project(&db);
    (db.clone(), SqliteStepRepo::new(db), pid)
}

#[test]
fn pipeline_round_trips_in_order_with_its_deps() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    assert_eq!(repo.list(&pid).unwrap(), steps);
    assert_eq!(repo.deps(&pid).unwrap().len(), 7);
    for d in &deps {
        assert!(repo.deps(&pid).unwrap().contains(d));
    }
    assert_eq!(
        repo.get(&steps[0].id).unwrap().unwrap().status,
        StepStatus::Pending
    );
    assert!(repo.list(&ProjectId::new()).unwrap().is_empty());
}

#[test]
fn a_second_pipeline_for_the_same_project_fails_atomically() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let (again, again_deps) = instantiate_pipeline(pid, now());
    assert!(matches!(
        repo.insert_pipeline(&again, &again_deps),
        Err(CoreError::Storage(_))
    ));
    assert_eq!(repo.list(&pid).unwrap().len(), 8);
}

#[test]
fn update_persists_changes_and_unknown_is_not_found() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let mut s = steps[3].clone();
    s.set_prompt("/to-spec login", now()).unwrap();
    s.started(SessionId::new(), now());
    repo.update(&s).unwrap();
    assert_eq!(repo.get(&s.id).unwrap().unwrap(), s);

    let mut ghost = s.clone();
    ghost.id = orchestator_core::domain::StepId::new();
    assert!(matches!(repo.update(&ghost), Err(CoreError::NotFound(_))));
}

#[test]
fn reset_in_progress_moves_running_steps_to_review() {
    let (db, repo, a) = setup();
    let b = project(&db);
    for pid in [a, b] {
        let (steps, deps) = instantiate_pipeline(pid, now());
        repo.insert_pipeline(&steps, &deps).unwrap();
    }
    let mut s = repo.list(&a).unwrap()[1].clone();
    s.started(SessionId::new(), now());
    repo.update(&s).unwrap();

    assert_eq!(repo.reset_in_progress(now()).unwrap(), vec![a]);
    assert_eq!(repo.get(&s.id).unwrap().unwrap().status, StepStatus::Review);
    assert!(repo.reset_in_progress(now()).unwrap().is_empty());
}

#[test]
fn sessions_keep_the_step_that_launched_them() {
    let (db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let sessions = SqliteSessionRepo::new(db);
    let mut s = Session::start(pid, "claude-code".into(), now());
    s.step_id = Some(steps[2].id);
    sessions.insert(&s).unwrap();
    let plain = Session::start(pid, "shell".into(), now());
    sessions.insert(&plain).unwrap();
    assert_eq!(
        sessions.find(&s.id).unwrap().unwrap().step_id,
        Some(steps[2].id)
    );
    assert_eq!(sessions.find(&plain.id).unwrap().unwrap().step_id, None);
}

#[test]
fn step_repo_id_roundtrips_on_update() {
    let (db, repo, pid) = setup();
    let repos = SqliteRepoRepo::new(db);
    let front = seed_repo(&repos, pid, "front", std::env::temp_dir().join("front"));
    let (steps, deps) = instantiate_pipeline(pid, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let mut s = repo.get(&steps[2].id).unwrap().unwrap();
    assert_eq!(s.repo_id, None);
    s.repo_id = Some(front.id);
    repo.update(&s).unwrap();
    assert_eq!(repo.get(&s.id).unwrap().unwrap().repo_id, Some(front.id));
}

#[test]
fn step_role_roundtrips_and_can_be_cleared() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    assert_eq!(
        repo.get(&steps[2].id).unwrap().unwrap().role,
        Some(RoleKey::Spec)
    );
    let mut s = steps[2].clone();
    s.role = None;
    repo.update(&s).unwrap();
    assert_eq!(repo.get(&s.id).unwrap().unwrap().role, None);
}

#[test]
fn migration_012_turns_an_8a_pipeline_into_roles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("o.db");
    let p = "11111111-1111-4111-8111-111111111111";
    let setup = "a1111111-1111-4111-8111-111111111111";
    let grill = "a2222222-2222-4222-8222-222222222222";
    let spec = "a3333333-3333-4333-8333-333333333333";
    let session = "b1111111-1111-4111-8111-111111111111";
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        migrate_to(&mut conn, 11).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO projects (id, name, default_agent, tags, created_at, archived) \
             VALUES ('{p}', 'BE', 'shell', '[]', 0, 0);
             INSERT INTO steps (id, project_id, key, title, prompt, agent_id, status, position, updated_at) VALUES
               ('{setup}', '{p}', 'setup', 'Configurar repo', '/setup-matt-pocock-skills', 'claude-code', 'done', 0, 0),
               ('{grill}', '{p}', 'grill', 'Inicio', '/grill-with-docs', 'claude-code', 'pending', 1, 0),
               ('{spec}', '{p}', 'spec', 'Spec', '/to-spec login', 'claude-code', 'pending', 3, 0);
             INSERT INTO step_deps (step_id, depends_on) VALUES ('{grill}', '{setup}'), ('{spec}', '{grill}');
             INSERT INTO sessions (id, project_id, agent_id, started_at, step_id) \
             VALUES ('{session}', '{p}', 'claude-code', 0, '{setup}');"
        ))
        .unwrap();
    }
    let db = Db::open(&path).unwrap();
    let steps = SqliteStepRepo::new(db.clone());
    let pid: ProjectId = p.parse().unwrap();
    let list = steps.list(&pid).unwrap();
    let got: Vec<(&str, i64, Option<RoleKey>, &str)> = list
        .iter()
        .map(|s| (s.key.as_str(), s.position, s.role, s.prompt.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            (
                "grill",
                0,
                Some(RoleKey::Interview),
                role_def(RoleKey::Interview).initial_prompt
            ),
            ("spec", 2, Some(RoleKey::Spec), "/to-spec login"),
        ]
    );
    // `grill` ya no depende del paso borrado; `spec` sigue dependiendo de `grill`.
    let deps = steps.deps(&pid).unwrap();
    assert_eq!(deps.len(), 1);
    assert_eq!(
        (deps[0].step_id.to_string(), deps[0].depends_on.to_string()),
        (spec.to_string(), grill.to_string())
    );
    let s = SqliteSessionRepo::new(db)
        .find(&session.parse().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!((s.step_id, s.role), (None, None));
}
