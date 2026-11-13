use chrono::{Duration, SubsecRound, Utc};
use orchestator_core::domain::{NewProject, Project, RoleKey, RolePrompt};
use orchestator_core::ports::{ProjectRepo, RolePromptRepo};
use orchestator_sqlite::{Db, SqliteProjectRepo, SqliteRolePromptRepo};

#[test]
fn set_upserts_get_reads_and_delete_is_idempotent() {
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
    let repo = SqliteRolePromptRepo::new(db);
    assert_eq!(repo.get(&p.id, RoleKey::Spec).unwrap(), None);
    let mut rp = RolePrompt {
        project_id: p.id,
        role: RoleKey::Spec,
        body: "v1".into(),
        updated_at: now,
    };
    repo.set(&rp).unwrap();
    assert_eq!(repo.get(&p.id, RoleKey::Spec).unwrap(), Some(rp.clone()));
    rp.body = "v2".into();
    rp.updated_at = now + Duration::seconds(5);
    repo.set(&rp).unwrap();
    assert_eq!(repo.get(&p.id, RoleKey::Spec).unwrap(), Some(rp.clone()));
    assert_eq!(repo.get(&p.id, RoleKey::Tickets).unwrap(), None);
    repo.delete(&p.id, RoleKey::Spec).unwrap();
    assert_eq!(repo.get(&p.id, RoleKey::Spec).unwrap(), None);
    repo.delete(&p.id, RoleKey::Spec).unwrap();
}
