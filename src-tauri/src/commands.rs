//! What the interface can ask for. Each command hands over to `muthur_core`;
//! anything that is more than that belongs there, where the terminal program
//! can use it too.

use crate::render_profile::{self, RenderProfile};
use muthur_core::ai::{self, Assistant};
use muthur_core::browser::BrowserDocument;
use muthur_core::files::{self, FileEntry, SessionInfo};
use muthur_core::pty::{self, PtyEvent, PtyManager, SessionId};
use muthur_core::system::{self, SystemMonitor};
use muthur_core::{fetch, offline_pack, power};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, State, Window};

pub struct AppState {
    pub pty_manager: Arc<Mutex<PtyManager>>,
    pub system_monitor: SystemMonitor,
    pub assistant: Assistant,
}

/// Starts a shell. Its output is held until `attach_terminal_session`.
#[tauri::command]
pub async fn create_terminal_session(
    state: State<'_, AppState>,
    window: Window,
    cwd: Option<String>,
) -> Result<String, String> {
    let manager = state.pty_manager.clone();
    let mut pty = state.pty_manager.lock().map_err(|e| e.to_string())?;
    let session_id = pty
        .create_session(cwd.map(PathBuf::from), move |id, event| {
            let _ = match event {
                PtyEvent::Output(text) => window.emit(&format!("terminal-output-{id}"), text),
                PtyEvent::Cwd(path) => window.emit(&format!("terminal-cwd-{id}"), path),
                PtyEvent::Closed(code) => {
                    if let Ok(mut pty) = manager.lock() {
                        pty.forget_session(id);
                    }
                    window.emit(&format!("terminal-closed-{id}"), code)
                }
            };
        })
        .map_err(|e| e.to_string())?;
    Ok(session_id.to_string())
}

#[tauri::command]
pub async fn attach_terminal_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    let mut pty = state.pty_manager.lock().map_err(|e| e.to_string())?;
    pty.attach(&SessionId::from(session_id))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn write_to_terminal(
    state: State<'_, AppState>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    pty::write(&state.pty_manager, &SessionId::from(session_id), &data)
}

/// Moves the shell to `path`. Returns false, and types nothing, while a
/// program is running in that terminal.
#[tauri::command]
pub async fn change_terminal_directory(
    state: State<'_, AppState>,
    session_id: String,
    path: String,
) -> Result<bool, String> {
    pty::change_directory(&state.pty_manager, &SessionId::from(session_id), &path)
}

#[tauri::command]
pub async fn resize_terminal(
    state: State<'_, AppState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let mut pty = state.pty_manager.lock().map_err(|e| e.to_string())?;
    pty.resize(&SessionId::from(session_id), cols, rows)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn close_terminal_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    let mut pty = state.pty_manager.lock().map_err(|e| e.to_string())?;
    pty.close_session(&SessionId::from(session_id))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_system_stats(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    serde_json::to_value(state.system_monitor.get_stats()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_hardware_info() -> Result<serde_json::Value, String> {
    Ok(system::hardware_info())
}

#[tauri::command]
pub fn get_render_profile() -> RenderProfile {
    render_profile::render_profile()
}

#[tauri::command]
pub async fn ai_suggest_command(
    state: State<'_, AppState>,
    context: String,
    error: Option<String>,
) -> Result<String, String> {
    state
        .assistant
        .suggest_command(&context, error.as_deref())
        .await
}

#[tauri::command]
pub async fn ai_chat(
    state: State<'_, AppState>,
    message: String,
    request_id: Option<String>,
) -> Result<String, String> {
    state.assistant.chat(&message, request_id.as_deref()).await
}

#[tauri::command]
pub fn cancel_ai_request(state: State<'_, AppState>, request_id: String) -> Result<(), String> {
    state.assistant.cancel(&request_id)
}

#[tauri::command]
pub async fn get_ai_status(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    Ok(state.assistant.status().await)
}

#[tauri::command]
pub async fn search_offline_wiki(query: String) -> Result<Vec<ai::OfflineWikiHit>, String> {
    Ok(ai::search_offline_wiki(&query, 8))
}

#[tauri::command]
pub async fn get_offline_pack_status(summary: Option<bool>) -> Result<serde_json::Value, String> {
    offline_pack::get_offline_pack_status(summary).await
}

/// One image tile of an installed map as raw bytes; empty when the map has no
/// tile there.
#[tauri::command]
pub async fn read_map_tile(
    path: String,
    zoom: u32,
    x: u32,
    y: u32,
) -> Result<tauri::ipc::Response, String> {
    offline_pack::read_map_tile(path, zoom, x, y)
        .await
        .map(tauri::ipc::Response::new)
}

#[tauri::command]
pub async fn list_directory(
    path: String,
    show_hidden: Option<bool>,
) -> Result<Vec<FileEntry>, String> {
    files::list_directory(path, show_hidden).await
}

#[tauri::command]
pub fn get_session_info() -> SessionInfo {
    files::get_session_info()
}

#[tauri::command]
pub async fn detect_editor() -> String {
    files::detect_editor().await
}

#[tauri::command]
pub async fn fetch_json(url: String) -> Result<String, String> {
    fetch::fetch_json(url).await
}

#[tauri::command]
pub async fn fetch_url(url: String) -> Result<String, String> {
    fetch::fetch_url(url).await
}

#[tauri::command]
pub async fn fetch_url_structured(url: String) -> Result<BrowserDocument, String> {
    fetch::fetch_url_structured(url).await
}

#[tauri::command]
pub async fn render_image_ascii(url: String) -> Result<String, String> {
    fetch::render_image_ascii(url).await
}

#[tauri::command]
pub async fn render_image_color_ascii(url: String) -> Result<serde_json::Value, String> {
    fetch::render_image_color_ascii(url).await
}

#[tauri::command]
pub async fn power_action(app: tauri::AppHandle, action: String) -> Result<(), String> {
    if action == "exit" {
        app.exit(0);
        return Ok(());
    }
    power::power_action(&action)
}
