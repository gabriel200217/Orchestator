use std::sync::Arc;

use chrono::Local;
use orchestator_agent_claude_code::{
    SkillsStatus, default_claude_home, skills_status as detect_skills,
};
use orchestator_core::CoreError;
use orchestator_core::domain::{
    ArchiveImpact, Author, Dashboard, Doc, DocId, DocSummary, GitReport, LaunchPlan, Milestone,
    MilestoneId, MilestonePatch, NewMilestone, NewProject, NewRepo, NewTask, Project, ProjectId,
    ProjectPipeline, ProjectTasks, Repo, RepoId, Session, SessionGit, SessionId, Step, StepId,
    Task, TaskComment, TaskId, TaskPatch, TaskStatus, TimeTotals, ToolStats, UsageTotals,
};
use orchestator_core::ports::{AgentInfo, PtySize};
use orchestator_core::services::{Direction, LaunchOptions};
use serde::Serialize;
use tauri::State;
use tauri::ipc::Channel;

use crate::state::AppState;
use crate::term_sink::{ChannelSink, TermEvent};
use orchestator_core::domain::periods::{start_of_day, start_of_week};

/// Sesiones que muestra el historial de un proyecto (y su columna Git).
const HISTORY_LIMIT: usize = 20;

pub fn err(e: CoreError) -> String {
    e.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoDto {
    #[serde(flatten)]
    pub repo: Repo,
    /// La carpeta existe en disco.
    pub exists: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    #[serde(flatten)]
    pub project: Project,
    /// Todos los repos (archivados incluidos), por `position`.
    pub repos: Vec<RepoDto>,
}

#[tauri::command]
pub fn ping() -> &'static str {
    "pong"
}

#[tauri::command]
pub fn project_list(
    state: State<'_, AppState>,
    include_archived: bool,
) -> Result<Vec<ProjectDto>, String> {
    let projects = state.projects.list(include_archived).map_err(err)?;
    projects
        .into_iter()
        .map(|project| {
            let repos = state
                .repos
                .list(&project.id, true)
                .map_err(err)?
                .into_iter()
                .map(|repo| RepoDto {
                    exists: repo.path.is_dir(),
                    repo,
                })
                .collect();
            Ok(ProjectDto { project, repos })
        })
        .collect()
}

#[tauri::command]
pub fn project_create(state: State<'_, AppState>, input: NewProject) -> Result<Project, String> {
    state.projects.create(input).map_err(err)
}

#[tauri::command]
pub fn project_update(state: State<'_, AppState>, project: Project) -> Result<Project, String> {
    state.projects.update(project).map_err(err)
}

#[tauri::command]
pub fn project_archive(state: State<'_, AppState>, id: ProjectId) -> Result<(), String> {
    state.projects.archive(&id).map_err(err)
}

#[tauri::command]
pub fn project_set_see_all_repos(
    state: State<'_, AppState>,
    id: ProjectId,
    value: bool,
) -> Result<Project, String> {
    state.projects.set_see_all_repos(&id, value).map_err(err)
}

#[tauri::command]
pub fn repo_add(state: State<'_, AppState>, input: NewRepo) -> Result<Repo, String> {
    state.repos.add(input).map_err(err)
}

#[tauri::command]
pub fn repo_rename(state: State<'_, AppState>, id: RepoId, name: String) -> Result<Repo, String> {
    state.repos.rename(&id, &name).map_err(err)
}

#[tauri::command]
pub fn repo_move(
    state: State<'_, AppState>,
    id: RepoId,
    direction: Direction,
) -> Result<(), String> {
    state.repos.move_repo(&id, direction).map_err(err)
}

#[tauri::command]
pub fn repo_archive_impact(
    state: State<'_, AppState>,
    id: RepoId,
) -> Result<ArchiveImpact, String> {
    state.repos.archive_impact(&id).map_err(err)
}

#[tauri::command]
pub fn repo_archive(state: State<'_, AppState>, id: RepoId) -> Result<(), String> {
    state.repos.archive(&id).map_err(err)
}

#[tauri::command]
pub fn repo_restore(state: State<'_, AppState>, id: RepoId) -> Result<Repo, String> {
    state.repos.restore(&id).map_err(err)
}

#[tauri::command]
pub fn agent_list(state: State<'_, AppState>) -> Vec<AgentInfo> {
    state.agents.list()
}

// Async: Tauri los ejecuta fuera del hilo principal (spawn/cierre del PTY puede bloquear en Windows).
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn session_start(
    state: State<'_, AppState>,
    project_id: ProjectId,
    agent_id: Option<String>,
    resume_from: Option<SessionId>,
    prompt: Option<String>,
    step_id: Option<StepId>,
    repo_id: Option<RepoId>,
    cols: u16,
    rows: u16,
    on_event: Channel<TermEvent>,
) -> Result<Session, String> {
    let sink = Arc::new(ChannelSink::new(on_event));
    state
        .sessions
        .start_with(
            &project_id,
            agent_id.as_deref(),
            LaunchOptions {
                resume_from,
                prompt,
                step_id,
                repo_id,
            },
            PtySize { cols, rows },
            sink,
        )
        .map_err(err)
}

#[tauri::command]
pub fn session_write(
    state: State<'_, AppState>,
    id: SessionId,
    data: String,
) -> Result<(), String> {
    state.sessions.write(&id, data.as_bytes()).map_err(err)
}

#[tauri::command]
pub fn session_resize(
    state: State<'_, AppState>,
    id: SessionId,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    state
        .sessions
        .resize(&id, PtySize { cols, rows })
        .map_err(err)
}

#[tauri::command(async)]
pub fn session_close(state: State<'_, AppState>, id: SessionId) -> Result<Session, String> {
    state.sessions.close(&id).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeSummary {
    pub today: TimeTotals,
    pub week: TimeTotals,
}

#[tauri::command]
pub fn project_time(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<TimeSummary, String> {
    let (today, week) = state
        .dashboard
        .project_time(&project_id, &Local::now())
        .map_err(err)?;
    Ok(TimeSummary { today, week })
}

#[tauri::command]
pub fn dashboard(state: State<'_, AppState>, days: u32) -> Result<Dashboard, String> {
    state.dashboard.build(&Local::now(), days).map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSummary {
    pub today: UsageTotals,
    pub week: UsageTotals,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRow {
    #[serde(flatten)]
    pub session: Session,
    pub usage: UsageTotals,
}

#[tauri::command]
pub fn project_sessions(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<Vec<SessionRow>, String> {
    let sessions = state
        .sessions
        .history(&project_id, HISTORY_LIMIT)
        .map_err(err)?;
    sessions
        .into_iter()
        .map(|session| {
            Ok(SessionRow {
                usage: state.telemetry.session_totals(&session.id).map_err(err)?,
                session,
            })
        })
        .collect()
}

#[tauri::command]
pub fn session_usage(state: State<'_, AppState>, id: SessionId) -> Result<UsageTotals, String> {
    state.telemetry.session_totals(&id).map_err(err)
}

#[tauri::command]
pub fn project_usage(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<UsageSummary, String> {
    let now = Local::now();
    Ok(UsageSummary {
        today: state
            .telemetry
            .project_totals(&project_id, start_of_day(&now))
            .map_err(err)?,
        week: state
            .telemetry
            .project_totals(&project_id, start_of_week(&now))
            .map_err(err)?,
    })
}

#[tauri::command]
pub fn session_tools(state: State<'_, AppState>, id: SessionId) -> Result<Vec<ToolStats>, String> {
    state.tools.session_stats(&id).map_err(err)
}

#[tauri::command]
pub fn tool_stats(
    state: State<'_, AppState>,
    days: u32,
    project_id: Option<ProjectId>,
) -> Result<Vec<ToolStats>, String> {
    state
        .tools
        .stats(&Local::now(), days, project_id.as_ref())
        .map_err(err)
}

/// Las mismas sesiones que `project_sessions`. Ejecuta git: fuera del hilo principal.
#[tauri::command(async)]
pub fn session_git(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<Vec<SessionGit>, String> {
    state
        .git
        .session_git(&project_id, HISTORY_LIMIT)
        .map_err(err)
}

#[tauri::command(async)]
pub fn git_stats(
    state: State<'_, AppState>,
    days: u32,
    project_id: Option<ProjectId>,
    repo_id: Option<RepoId>,
) -> Result<GitReport, String> {
    state
        .git
        .git_stats(&Local::now(), days, project_id.as_ref(), repo_id.as_ref())
        .map_err(err)
}

#[tauri::command]
pub fn project_tasks(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<ProjectTasks, String> {
    state
        .tasks
        .project_tasks(&project_id, Local::now().date_naive())
        .map_err(err)
}

#[tauri::command]
pub fn milestone_create(
    state: State<'_, AppState>,
    input: NewMilestone,
) -> Result<Milestone, String> {
    state.tasks.create_milestone(input).map_err(err)
}

#[tauri::command]
pub fn milestone_update(
    state: State<'_, AppState>,
    patch: MilestonePatch,
) -> Result<Milestone, String> {
    state.tasks.update_milestone(patch).map_err(err)
}

#[tauri::command]
pub fn milestone_delete(state: State<'_, AppState>, id: MilestoneId) -> Result<(), String> {
    state.tasks.delete_milestone(&id).map_err(err)
}

#[tauri::command]
pub fn task_create(state: State<'_, AppState>, input: NewTask) -> Result<Task, String> {
    state.tasks.create_task(input).map_err(err)
}

#[tauri::command]
pub fn task_update(state: State<'_, AppState>, patch: TaskPatch) -> Result<Task, String> {
    state.tasks.update_task(patch).map_err(err)
}

#[tauri::command]
pub fn task_move(
    state: State<'_, AppState>,
    id: TaskId,
    direction: Direction,
) -> Result<(), String> {
    state.tasks.move_task(&id, direction).map_err(err)
}

#[tauri::command]
pub fn task_set_status(
    state: State<'_, AppState>,
    id: TaskId,
    status: TaskStatus,
) -> Result<Task, String> {
    state.tasks.set_status(&id, status).map_err(err)
}

#[tauri::command]
pub fn task_delete(state: State<'_, AppState>, id: TaskId) -> Result<(), String> {
    state.tasks.delete_task(&id).map_err(err)
}

#[tauri::command]
pub fn task_dep_add(
    state: State<'_, AppState>,
    task_id: TaskId,
    blocked_by: TaskId,
) -> Result<(), String> {
    state.tasks.add_dep(&task_id, &blocked_by).map_err(err)
}

#[tauri::command]
pub fn task_dep_remove(
    state: State<'_, AppState>,
    task_id: TaskId,
    blocked_by: TaskId,
) -> Result<(), String> {
    state.tasks.remove_dep(&task_id, &blocked_by).map_err(err)
}

#[tauri::command]
pub fn task_comments(
    state: State<'_, AppState>,
    task_id: TaskId,
) -> Result<Vec<TaskComment>, String> {
    state.tasks.comments(&task_id).map_err(err)
}

#[tauri::command]
pub fn task_comment_add(
    state: State<'_, AppState>,
    task_id: TaskId,
    body: String,
) -> Result<TaskComment, String> {
    state
        .tasks
        .add_comment(&task_id, Author::Human, None, &body)
        .map_err(err)
}

#[tauri::command]
pub fn project_docs(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<Vec<DocSummary>, String> {
    state.docs.list(&project_id).map_err(err)
}

#[tauri::command]
pub fn doc_get(state: State<'_, AppState>, id: DocId) -> Result<Doc, String> {
    state.docs.get(&id).map_err(err)
}

#[tauri::command]
pub fn doc_delete(state: State<'_, AppState>, id: DocId) -> Result<(), String> {
    state.docs.delete(&id).map_err(err)
}

/// Plugin y setup mirados en el primer repo activo (se retira en el plan 8c).
fn project_skills(state: &AppState, project_id: &ProjectId) -> Result<SkillsStatus, String> {
    state.projects.get(project_id).map_err(err)?;
    let Some(first) = state
        .repos
        .list(project_id, false)
        .map_err(err)?
        .into_iter()
        .next()
    else {
        return Ok(SkillsStatus {
            plugin: false,
            setup: false,
        });
    };
    Ok(detect_skills(default_claude_home().as_deref(), &first.path))
}

#[tauri::command]
pub fn skills_status(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<SkillsStatus, String> {
    project_skills(&state, &project_id)
}

#[tauri::command]
pub fn steps_pipeline(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<ProjectPipeline, String> {
    state.steps.pipeline(&project_id).map_err(err)
}

#[tauri::command]
pub fn steps_create_default(
    state: State<'_, AppState>,
    project_id: ProjectId,
) -> Result<ProjectPipeline, String> {
    let setup = project_skills(&state, &project_id)?.setup;
    state.steps.create_default(&project_id, setup).map_err(err)
}

#[tauri::command]
pub fn step_prepare_launch(state: State<'_, AppState>, id: StepId) -> Result<LaunchPlan, String> {
    state.steps.prepare_launch(&id).map_err(err)
}

#[tauri::command]
pub fn step_set_repo(
    state: State<'_, AppState>,
    id: StepId,
    repo_id: Option<RepoId>,
) -> Result<Step, String> {
    state.steps.set_repo(&id, repo_id).map_err(err)
}

#[tauri::command]
pub fn step_set_prompt(
    state: State<'_, AppState>,
    id: StepId,
    prompt: String,
) -> Result<Step, String> {
    state.steps.set_prompt(&id, &prompt).map_err(err)
}

#[tauri::command]
pub fn step_mark_done(state: State<'_, AppState>, id: StepId) -> Result<Step, String> {
    state.steps.mark_done(&id).map_err(err)
}

#[tauri::command]
pub fn step_skip(state: State<'_, AppState>, id: StepId) -> Result<Step, String> {
    state.steps.skip(&id).map_err(err)
}

#[tauri::command]
pub fn step_unskip(state: State<'_, AppState>, id: StepId) -> Result<Step, String> {
    state.steps.unskip(&id).map_err(err)
}
