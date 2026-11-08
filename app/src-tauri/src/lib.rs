mod commands;
mod state;
mod term_sink;
mod utf8_stream;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let state = state::AppState::init(&dir.join("orchestator.db"))?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::ping,
            commands::project_list,
            commands::project_create,
            commands::project_update,
            commands::project_archive,
            commands::agent_list,
            commands::session_start,
            commands::session_write,
            commands::session_resize,
            commands::session_close,
        ])
        .run(tauri::generate_context!())
        .expect("error al ejecutar Orchestator");
}
