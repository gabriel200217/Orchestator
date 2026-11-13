mod commands;
mod state;
mod term_sink;
mod usage_events;
mod utf8_stream;

use std::time::Duration;

use tauri::Manager;

use crate::state::AppState;

const FLUSH_EVERY: Duration = Duration::from_secs(30);
const TELEMETRY_EVERY: Duration = Duration::from_secs(3);

pub fn run() {
    tauri::Builder::default()
        // Una sola instancia: relanzar la app enfoca la ventana existente.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let state = AppState::init(&dir)?;
            let sessions = state.sessions.clone();
            app.manage(state);
            usage_events::forward(&app.state::<AppState>().events, app.handle().clone());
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
            // Relleno único del histórico de herramientas, sin bloquear el arranque.
            let tools = app.state::<AppState>().tools.clone();
            std::thread::Builder::new()
                .name("tool-backfill".into())
                .spawn(move || match tools.backfill() {
                    Ok(0) => {}
                    Ok(n) => eprintln!("herramientas: rellenadas {n} sesiones del histórico"),
                    Err(e) => eprintln!("relleno de herramientas falló: {e}"),
                })?;
            // Fotos de cambios sin commit al empezar y al cerrar cada sesión.
            let git = app.state::<AppState>().git.clone();
            std::thread::Builder::new()
                .name("git-worker".into())
                .spawn(move || {
                    loop {
                        git.run_next(Duration::from_secs(60));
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
            commands::project_set_see_all_repos,
            commands::repo_add,
            commands::repo_rename,
            commands::repo_move,
            commands::repo_archive_impact,
            commands::repo_archive,
            commands::repo_restore,
            commands::agent_list,
            commands::session_start,
            commands::session_write,
            commands::session_resize,
            commands::session_close,
            commands::project_time,
            commands::project_sessions,
            commands::session_usage,
            commands::project_usage,
            commands::dashboard,
            commands::session_tools,
            commands::tool_stats,
            commands::session_git,
            commands::git_stats,
            commands::project_tasks,
            commands::milestone_create,
            commands::milestone_update,
            commands::milestone_delete,
            commands::task_create,
            commands::task_update,
            commands::task_move,
            commands::task_set_status,
            commands::task_delete,
            commands::task_dep_add,
            commands::task_dep_remove,
            commands::task_comments,
            commands::task_comment_add,
            commands::project_docs,
            commands::doc_get,
            commands::doc_delete,
            commands::project_roles,
            commands::role_set,
            commands::role_reset,
            commands::steps_pipeline,
            commands::steps_create_default,
            commands::step_prepare_launch,
            commands::step_set_prompt,
            commands::step_set_repo,
            commands::step_mark_done,
            commands::step_skip,
            commands::step_unskip,
        ])
        .build(tauri::generate_context!())
        .expect("error al construir Orchestator")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event
                && let Some(state) = app.try_state::<AppState>()
            {
                state.sessions.close_all();
                // Procesa en el acto los cierres que acaban de encolarse.
                state.git.drain();
            }
        });
}
