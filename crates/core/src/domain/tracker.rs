//! Entradas y salidas del tracker para agentes (las herramientas MCP), en snake_case.
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use crate::domain::{
    Assignee, Author, Doc, DocId, DocSummary, MilestoneId, ProjectId, Repo, RepoId, SessionId,
    StepId, TaskComment, TaskId, TaskOrigin, TaskStatus, TaskView,
};

/// Campo ausente → None; `null` → Some(None); valor → Some(Some(v)).
fn some<'de, T, D>(d: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    T::deserialize(d).map(Some)
}

// ------------------------------------------------------------------ Entradas

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskFilter {
    #[serde(default)]
    pub status: Option<Vec<TaskStatus>>,
    /// Id o nombre del repo; `"none"` = sin repo.
    #[serde(default)]
    pub repo: Option<String>,
    /// Id del hito; `"none"` = sin hito.
    #[serde(default)]
    pub milestone_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentNewTask {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub milestone_id: Option<MilestoneId>,
    /// Id o nombre de un repo activo.
    #[serde(default)]
    pub repo: Option<String>,
    /// `backlog` (por defecto), `needs_info` o `ready`.
    #[serde(default)]
    pub status: Option<TaskStatus>,
    #[serde(default)]
    pub assignee: Option<Assignee>,
    #[serde(default)]
    pub depends_on: Vec<TaskId>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentTaskPatch {
    pub id: TaskId,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default, deserialize_with = "some")]
    pub milestone_id: Option<Option<MilestoneId>>,
    #[serde(default, deserialize_with = "some")]
    pub repo: Option<Option<String>>,
    #[serde(default, deserialize_with = "some")]
    pub assignee: Option<Option<Assignee>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentNewDoc {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentDocPatch {
    pub id: DocId,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
}

// ------------------------------------------------------------------ Salidas

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectRef {
    pub id: ProjectId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepoRef {
    pub id: RepoId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RepoInfo {
    pub id: RepoId,
    pub name: String,
    pub path: String,
    /// La sesión arrancó en este repo.
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepRef {
    pub id: StepId,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MilestoneRef {
    pub id: MilestoneId,
    pub title: String,
    pub due: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrackerContext {
    pub project: ProjectRef,
    pub session_repo: Option<RepoRef>,
    pub all_repos: bool,
    pub step: Option<StepRef>,
    /// Repos activos, por posición.
    pub repos: Vec<RepoInfo>,
    pub milestones: Vec<MilestoneRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskSummary {
    pub id: TaskId,
    pub title: String,
    pub status: TaskStatus,
    pub assignee: Option<Assignee>,
    pub repo: Option<RepoRef>,
    pub milestone_id: Option<MilestoneId>,
    pub blocked_by: Vec<TaskId>,
    pub origin: TaskOrigin,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommentOut {
    pub author: Author,
    pub session_id: Option<SessionId>,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskDetail {
    pub id: TaskId,
    pub title: String,
    pub body: String,
    pub status: TaskStatus,
    pub assignee: Option<Assignee>,
    pub repo: Option<RepoRef>,
    pub milestone_id: Option<MilestoneId>,
    pub origin: TaskOrigin,
    pub created_by_session: Option<SessionId>,
    pub created_at: DateTime<Utc>,
    pub done_at: Option<DateTime<Utc>>,
    pub depends_on: Vec<TaskId>,
    pub blocked_by: Vec<TaskId>,
    pub comments: Vec<CommentOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocListItem {
    pub id: DocId,
    pub title: String,
    pub repo: Option<RepoRef>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocOut {
    pub id: DocId,
    pub title: String,
    pub body: String,
    pub repo: Option<RepoRef>,
    pub created_by_session: Option<SessionId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// El repo con su nombre (también si está archivado); "—" si ya no existe.
pub fn repo_ref(repos: &[Repo], id: Option<RepoId>) -> Option<RepoRef> {
    id.map(|id| RepoRef {
        id,
        name: repos
            .iter()
            .find(|r| r.id == id)
            .map_or_else(|| "—".to_string(), |r| r.name.clone()),
    })
}

impl TaskSummary {
    pub fn from_view(v: &TaskView, repos: &[Repo]) -> Self {
        Self {
            id: v.task.id,
            title: v.task.title.clone(),
            status: v.task.status,
            assignee: v.task.assignee,
            repo: repo_ref(repos, v.task.repo_id),
            milestone_id: v.task.milestone_id,
            blocked_by: v.blocked_by.clone(),
            origin: v.task.origin,
        }
    }
}

impl From<TaskComment> for CommentOut {
    fn from(c: TaskComment) -> Self {
        Self {
            author: c.author,
            session_id: c.session_id,
            body: c.body,
            created_at: c.created_at,
        }
    }
}

impl TaskDetail {
    pub fn build(v: TaskView, repos: &[Repo], comments: Vec<TaskComment>) -> Self {
        let t = v.task;
        Self {
            id: t.id,
            title: t.title,
            body: t.body,
            status: t.status,
            assignee: t.assignee,
            repo: repo_ref(repos, t.repo_id),
            milestone_id: t.milestone_id,
            origin: t.origin,
            created_by_session: t.created_by_session,
            created_at: t.created_at,
            done_at: t.done_at,
            depends_on: v.depends_on,
            blocked_by: v.blocked_by,
            comments: comments.into_iter().map(CommentOut::from).collect(),
        }
    }
}

impl DocListItem {
    pub fn build(d: DocSummary, repos: &[Repo]) -> Self {
        Self {
            repo: repo_ref(repos, d.repo_id),
            id: d.id,
            title: d.title,
            updated_at: d.updated_at,
        }
    }
}

impl DocOut {
    pub fn build(d: Doc, repos: &[Repo]) -> Self {
        Self {
            repo: repo_ref(repos, d.repo_id),
            id: d.id,
            title: d.title,
            body: d.body,
            created_by_session: d.session_id,
            created_at: d.created_at,
            updated_at: d.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn patch_tells_absent_from_null() {
        let id = TaskId::new();
        let p: AgentTaskPatch = serde_json::from_value(json!({ "id": id })).unwrap();
        assert_eq!((p.repo, p.milestone_id, p.assignee), (None, None, None));
        let p: AgentTaskPatch =
            serde_json::from_value(json!({ "id": id, "repo": null, "assignee": "agent" })).unwrap();
        assert_eq!(p.repo, Some(None));
        assert_eq!(p.assignee, Some(Some(Assignee::Agent)));
        let p: AgentTaskPatch =
            serde_json::from_value(json!({ "id": id, "repo": "front" })).unwrap();
        assert_eq!(p.repo, Some(Some("front".to_string())));
    }

    #[test]
    fn unknown_fields_and_bad_values_are_rejected() {
        assert!(
            serde_json::from_value::<AgentNewTask>(json!({ "title": "x", "prio": 1 })).is_err()
        );
        assert!(
            serde_json::from_value::<AgentNewTask>(json!({ "title": "x", "status": "zzz" }))
                .is_err()
        );
        assert!(serde_json::from_value::<TaskFilter>(json!({ "estado": [] })).is_err());
        let t: AgentNewTask = serde_json::from_value(json!({ "title": "x" })).unwrap();
        assert_eq!(
            (t.body.as_str(), t.depends_on.len(), t.status),
            ("", 0, None)
        );
        assert_eq!(
            serde_json::from_value::<TaskFilter>(json!({})).unwrap(),
            TaskFilter::default()
        );
    }

    #[test]
    fn outputs_are_snake_case() {
        let r = RepoInfo {
            id: RepoId::new(),
            name: "front".into(),
            path: "E:/front".into(),
            current: true,
        };
        let v = serde_json::to_value(&r).unwrap();
        assert!(v.get("current").is_some());
        let d = DocListItem {
            id: DocId::new(),
            title: "t".into(),
            repo: None,
            updated_at: DateTime::from_timestamp(0, 0).unwrap(),
        };
        assert!(
            serde_json::to_value(&d)
                .unwrap()
                .get("updated_at")
                .is_some()
        );
    }
}
