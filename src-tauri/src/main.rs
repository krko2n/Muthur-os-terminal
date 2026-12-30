// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod render_profile;

use commands::AppState;
use muthur_core::ai::Assistant;
use muthur_core::pty::PtyManager;
use muthur_core::system::SystemMonitor;
use std::sync::{Arc, Mutex};
use tauri::{Manager, WebviewWindowBuilder};

fn main() {
    // Initialize crash handler
    muthur_core::crash::init_crash_handler();
    let original_env = render_profile::apply_startup_render_profile();

    tauri::Builder::default()
        .setup(|app| {
            app.manage(AppState {
                pty_manager: Arc::new(Mutex::new(PtyManager::with_original_env(original_env))),
                system_monitor: SystemMonitor::new(),
                assistant: Assistant::new("http://localhost:11434"),
            });

            // Built here rather than from the config file because copy and
            // paste need clipboard access, which the config cannot turn on.
            for config in &app.config().app.windows {
                WebviewWindowBuilder::from_config(app, config)?
                    .enable_clipboard_access()
                    .build()?;
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::create_terminal_session,
            commands::attach_terminal_session,
            commands::change_terminal_directory,
            commands::get_render_profile,
            commands::write_to_terminal,
            commands::resize_terminal,
            commands::close_terminal_session,
            commands::get_system_stats,
            commands::get_offline_pack_status,
            commands::read_map_tile,
            commands::list_directory,
            commands::ai_suggest_command,
            commands::ai_chat,
            commands::cancel_ai_request,
            commands::search_offline_wiki,
            commands::get_ai_status,
            commands::get_session_info,
            commands::fetch_json,
            commands::fetch_url,
            commands::fetch_url_structured,
            commands::render_image_ascii,
            commands::render_image_color_ascii,
            commands::detect_editor,
            commands::get_hardware_info,
            commands::power_action,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
