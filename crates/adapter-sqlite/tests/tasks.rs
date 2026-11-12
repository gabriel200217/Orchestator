use std::sync::Arc;

use chrono::{DateTime, NaiveDate, SubsecRound, Utc};
use orchestator_core::domain::{
    Milestone, NewMilestone, NewProject, NewTask, Progress, Project, ProjectId, Task, TaskDep,
    TaskStatus,
};
use orchestator_core::ports::{MilestoneRepo, ProjectRepo, TaskRepo};
use orchestator_core::testing::seed_repo;
use orchestator_sqlite::{
    Db, SqliteMilestoneRepo, SqliteProjectRepo, SqliteRepoRepo, SqliteTaskRepo,
};

/// Como `SystemClock`: SQLite guarda epoch ms.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(3)
}

struct Fx {
    milestones: SqliteMilestoneRepo,
    tasks: SqliteTaskRepo,
    pid: ProjectId,
}

fn setup() -> Fx {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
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
    Fx {
        milestones: SqliteMilestoneRepo::new(db.clone()),
        tasks: SqliteTaskRepo::new(db),
        pid: p.id,
    }
}

impl Fx {
    fn milestone(&self, title: &str, due: Option<NaiveDate>) -> Milestone {
        let m = Milestone::create(
            NewMilestone {
                project_id: self.pid,
                title: title.into(),
                due,
            },
            now(),
        )
        .unwrap();
        self.milestones.insert(&m).unwrap();
        m
    }
    fn task(&self, title: &str, milestone: Option<&Milestone>, position: i64) -> Task {
        let t = Task::create(
            NewTask {
                project_id: self.pid,
                milestone_id: milestone.map(|m| m.id),
                title: title.into(),
                body: "cuerpo\nlínea 2".into(),
                repo_id: None,
            },
            position,
            now(),
        )
        .unwrap();
        self.tasks.insert(&t).unwrap();
        t
    }
}

#[test]
fn milestones_crud_and_order() {
    let f = setup();
    let d = |m, d| NaiveDate::from_ymd_opt(2026, m, d);
    let late = f.milestone("tarde", d(12, 1));
    let none = f.milestone("sin fecha", None);
    let early = f.milestone("pronto", d(11, 20));
    let ids: Vec<_> = f
        .milestones
        .list_by_project(&f.pid)
        .unwrap()
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, vec![early.id, late.id, none.id]);

    let mut edited = late.clone();
    edited.title = "renombrado".into();
    edited.due = None;
    f.milestones.update(&edited).unwrap();
    assert_eq!(f.milestones.get(&late.id).unwrap().unwrap(), edited);
    f.milestones.delete(&early.id).unwrap();
    assert!(f.milestones.get(&early.id).unwrap().is_none());
    assert!(f.milestones.delete(&early.id).is_err());
}

#[test]
fn tasks_roundtrip_update_and_order() {
    let f = setup();
    let m = f.milestone("M", None);
    let b = f.task("b", Some(&m), 1);
    let a = f.task("a", Some(&m), 0);
    let loose = f.task("suelta", None, 0);
    let got: Vec<_> = f
        .tasks
        .list_by_project(&f.pid)
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(got.len(), 3);
    assert_eq!(f.tasks.get(&a.id).unwrap().unwrap(), a);

    let mut done = b.clone();
    done.set_status(TaskStatus::Done, Utc::now());
    done.assignee = Some(orchestator_core::domain::Assignee::Agent);
    f.tasks.update(&done).unwrap();
    let back = f.tasks.get(&b.id).unwrap().unwrap();
    assert_eq!(back.status, TaskStatus::Done);
    assert_eq!(back.assignee, done.assignee);
    assert!(back.done_at.is_some());

    assert_eq!(f.tasks.max_position(&f.pid, Some(&m.id)).unwrap(), Some(1));
    assert_eq!(f.tasks.max_position(&f.pid, None).unwrap(), Some(0));
    f.tasks.swap_positions(&a.id, &b.id).unwrap();
    assert_eq!(f.tasks.get(&a.id).unwrap().unwrap().position, 1);
    assert_eq!(f.tasks.get(&b.id).unwrap().unwrap().position, 0);
    let _ = loose;
}

#[test]
fn foreign_keys_set_null_and_cascade() {
    let f = setup();
    let m = f.milestone("M", None);
    let a = f.task("a", Some(&m), 0);
    let b = f.task("b", Some(&m), 1);
    let dep = TaskDep {
        task_id: b.id,
        blocked_by: a.id,
    };
    f.tasks.add_dep(&dep).unwrap();
    f.tasks.add_dep(&dep).unwrap();
    assert_eq!(f.tasks.deps_by_project(&f.pid).unwrap(), vec![dep]);

    f.milestones.delete(&m.id).unwrap();
    assert!(f.tasks.get(&a.id).unwrap().unwrap().milestone_id.is_none());

    f.tasks.delete(&a.id).unwrap();
    assert!(f.tasks.deps_by_project(&f.pid).unwrap().is_empty());
    assert!(f.tasks.delete(&a.id).is_err());

    let c = f.task("c", None, 2);
    let dep2 = TaskDep {
        task_id: c.id,
        blocked_by: b.id,
    };
    f.tasks.add_dep(&dep2).unwrap();
    f.tasks.remove_dep(&dep2).unwrap();
    assert!(f.tasks.deps_by_project(&f.pid).unwrap().is_empty());
}

#[test]
fn progress_by_project_counts_done_and_excludes_wontfix() {
    let f = setup();
    for (i, st) in [TaskStatus::Done, TaskStatus::Ready, TaskStatus::WontFix]
        .into_iter()
        .enumerate()
    {
        let mut t = f.task(&format!("t{i}"), None, i as i64);
        t.set_status(st, Utc::now());
        f.tasks.update(&t).unwrap();
    }
    assert_eq!(
        f.tasks.progress_by_project().unwrap(),
        vec![(
            f.pid,
            Progress {
                done: 1,
                counted: 2
            }
        )]
    );
}

#[test]
fn task_repo_id_roundtrips_on_insert_and_update() {
    let db: Arc<Db> = Db::open_in_memory().unwrap();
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
    let repos = SqliteRepoRepo::new(db.clone());
    let back = seed_repo(&repos, p.id, "back", std::env::temp_dir().join("back"));
    let front = seed_repo(&repos, p.id, "front", std::env::temp_dir().join("front"));
    let tasks = SqliteTaskRepo::new(db);
    let mut t = Task::create(
        NewTask {
            project_id: p.id,
            milestone_id: None,
            title: "a".into(),
            body: String::new(),
            repo_id: Some(back.id),
        },
        0,
        now(),
    )
    .unwrap();
    tasks.insert(&t).unwrap();
    assert_eq!(tasks.get(&t.id).unwrap().unwrap().repo_id, Some(back.id));
    t.repo_id = Some(front.id);
    tasks.update(&t).unwrap();
    assert_eq!(tasks.get(&t.id).unwrap().unwrap().repo_id, Some(front.id));
    t.repo_id = None;
    tasks.update(&t).unwrap();
    assert_eq!(tasks.get(&t.id).unwrap().unwrap().repo_id, None);
}
