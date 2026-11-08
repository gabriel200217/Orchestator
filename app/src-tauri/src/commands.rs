use orchestator_core::CoreError;
use orchestator_core::domain::{NewProject, Project, ProjectId};
use orchestator_core::ports::AgentInfo;
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

pub fn err(e: CoreError) -> String {
    e.to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    #[serde(flatten)]
    pub project: Project,
    pub path_exists: bool,
}

#[tauri::command]
pub fn ping() -> &'static str {
    "pong"
}

#[tauri::command]
pub fn project_list(state: State<'_, AppState>, include_archived: bool) -> Result<Vec<ProjectDto>, String> {
    let projects = state.projects.list(include_archived).map_err(err)?;
    Ok(projects
        .into_iter()
        .map(|project| ProjectDto { path_exists: project.path.is_dir(), project })
        .collect())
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
pub fn agent_list(state: State<'_, AppState>) -> Vec<AgentInfo> {
    state.agents.list()
}
