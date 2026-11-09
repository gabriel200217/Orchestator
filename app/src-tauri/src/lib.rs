mod commands;
mod periods;
mod state;
mod term_sink;
mod utf8_stream;

use std::time::Duration;

use tauri::Manager;

use crate::state::AppState;

const FLUSH_EVERY: Duration = Duration::from_secs(30);
const TELEMETRY_EVERY: Duration = Duration::from_secs(3);

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let state = AppState::init(&dir)?;
            let sessions = state.sessions.clone();
            app.manage(state);
            // Persistencia periódica: un crash pierde como mucho 30 s de datos.
            std::thread::Builder::new()
                .name("session-flush".into())
                .spawn(move || {
                    loop {
                        std::thread::sleep(FLUSH_EVERY);
                        if let Err(e) = sessions.flush() {
                            eprintln!("flush de sesiones falló: {e}");
                        }
                    }
                })?;
            // Telemetría en vivo: lee transcripts nuevos y publica `UsageRecorded`.
            let telemetry = app.state::<AppState>().telemetry.clone();
            std::thread::Builder::new()
                .name("telemetry-poll".into())
                .spawn(move || {
                    loop {
                        std::thread::sleep(TELEMETRY_EVERY);
                        if let Err(e) = telemetry.poll_all() {
                            eprintln!("sondeo de telemetría falló: {e}");
                        }
                    }
                })?;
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
            commands::project_time,
            commands::project_sessions,
        ])
        .build(tauri::generate_context!())
        .expect("error al construir Orchestator")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event
                && let Some(state) = app.try_state::<AppState>()
            {
                state.sessions.close_all();
            }
        });
}
