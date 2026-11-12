use std::sync::Arc;

use chrono::{DateTime, SubsecRound, Utc};
use orchestator_core::CoreError;
use orchestator_core::domain::{
    NewProject, Project, ProjectId, Session, SessionId, StepStatus, instantiate_pipeline,
};
use orchestator_core::ports::{ProjectRepo, SessionRepo, StepRepo};
use orchestator_core::testing::seed_repo;
use orchestator_sqlite::{
    Db, SqliteProjectRepo, SqliteRepoRepo, SqliteSessionRepo, SqliteStepRepo,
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
    let (steps, deps) = instantiate_pipeline(pid, true, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    assert_eq!(repo.list(&pid).unwrap(), steps);
    assert_eq!(repo.deps(&pid).unwrap().len(), 8);
    for d in &deps {
        assert!(repo.deps(&pid).unwrap().contains(d));
    }
    assert_eq!(
        repo.get(&steps[0].id).unwrap().unwrap().status,
        StepStatus::Done
    );
    assert!(repo.list(&ProjectId::new()).unwrap().is_empty());
}

#[test]
fn a_second_pipeline_for_the_same_project_fails_atomically() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, false, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let (again, again_deps) = instantiate_pipeline(pid, false, now());
    assert!(matches!(
        repo.insert_pipeline(&again, &again_deps),
        Err(CoreError::Storage(_))
    ));
    assert_eq!(repo.list(&pid).unwrap().len(), 9);
}

#[test]
fn update_persists_changes_and_unknown_is_not_found() {
    let (_db, repo, pid) = setup();
    let (steps, deps) = instantiate_pipeline(pid, false, now());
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
        let (steps, deps) = instantiate_pipeline(pid, false, now());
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
    let (steps, deps) = instantiate_pipeline(pid, false, now());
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
    let (steps, deps) = instantiate_pipeline(pid, true, now());
    repo.insert_pipeline(&steps, &deps).unwrap();
    let mut s = repo.get(&steps[2].id).unwrap().unwrap();
    assert_eq!(s.repo_id, None);
    s.repo_id = Some(front.id);
    repo.update(&s).unwrap();
    assert_eq!(repo.get(&s.id).unwrap().unwrap().repo_id, Some(front.id));
}
