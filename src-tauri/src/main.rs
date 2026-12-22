// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod ascii_image;
mod browser;
mod crash;
mod fetch;
mod files;
mod offline_pack;
mod pty;
mod render_profile;
mod system;

use ai::OllamaClient;
use pty::{PtyManager, SessionId};
use std::collections::HashSet;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use system::SystemMonitor;
use tauri::{Manager, State, Window};

pub struct AppState {
    pty_manager: Arc<Mutex<PtyManager>>,
    system_monitor: Arc<Mutex<SystemMonitor>>,
    ollama_client: Arc<OllamaClient>,
    ai_cancelled: Arc<Mutex<HashSet<String>>>,
}

fn is_ai_request_cancelled(cancelled: &Arc<Mutex<HashSet<String>>>, request_id: &str) -> bool {
    cancelled
        .lock()
        .map(|requests| requests.contains(request_id))
        .unwrap_or(true)
}

fn remove_ai_request(cancelled: &Arc<Mutex<HashSet<String>>>, request_id: &str) {
    if let Ok(mut requests) = cancelled.lock() {
        requests.remove(request_id);
    }
}

async fn wait_for_ai_cancel(cancelled: Arc<Mutex<HashSet<String>>>, request_id: String) {
    loop {
        if is_ai_request_cancelled(&cancelled, &request_id) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
}

#[tauri::command]
async fn create_terminal_session(
    state: State<'_, AppState>,
    window: Window,
) -> Result<String, String> {
    let mut pty = state.pty_manager.lock().map_err(|e| e.to_string())?;
    let session_id = pty.create_session(window).map_err(|e| e.to_string())?;
    Ok(session_id.to_string())
}

#[tauri::command]
async fn write_to_terminal(
    state: State<'_, AppState>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    let sid = SessionId::from(session_id);
    // Get the per-session writer without holding the global lock during write
    let writer = {
        let pty = state.pty_manager.lock().map_err(|e| e.to_string())?;
        pty.get_writer(&sid)
            .ok_or_else(|| "Session not found".to_string())?
    };
    let mut w = writer.lock().map_err(|e| e.to_string())?;
    w.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn resize_terminal(
    state: State<'_, AppState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let mut pty = state.pty_manager.lock().map_err(|e| e.to_string())?;
    let sid = SessionId::from(session_id);
    pty.resize(sid, cols, rows).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn close_terminal_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    let mut pty = state.pty_manager.lock().map_err(|e| e.to_string())?;
    let sid = SessionId::from(session_id);
    pty.close_session(sid).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn get_system_stats(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let monitor = state.system_monitor.lock().map_err(|e| e.to_string())?;
    let stats = monitor.get_stats();
    serde_json::to_value(stats).map_err(|e| e.to_string())
}

#[tauri::command]
async fn ai_suggest_command(
    state: State<'_, AppState>,
    context: String,
    error: Option<String>,
) -> Result<String, String> {
    let response = state
        .ollama_client
        .suggest_command(&context, error.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    Ok(response)
}

#[tauri::command]
async fn ai_chat(
    state: State<'_, AppState>,
    message: String,
    request_id: Option<String>,
) -> Result<String, String> {
    let offline_context = ai::build_offline_wiki_context(&message, 5);

    if let Some(request_id) = request_id.filter(|id| !id.trim().is_empty()) {
        let cancelled = state.ai_cancelled.clone();
        remove_ai_request(&cancelled, &request_id);

        let response = state
            .ollama_client
            .chat_with_cancel(
                &message,
                offline_context.as_deref(),
                wait_for_ai_cancel(cancelled.clone(), request_id.clone()),
            )
            .await;

        remove_ai_request(&cancelled, &request_id);
        return response.map_err(|e| e.to_string());
    }

    state
        .ollama_client
        .chat(&message, offline_context.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_ai_request(state: State<'_, AppState>, request_id: String) -> Result<(), String> {
    let request_id = request_id.trim();
    if request_id.is_empty() {
        return Err("AI request id is required".to_string());
    }

    state
        .ai_cancelled
        .lock()
        .map_err(|_| "AI cancellation registry is unavailable".to_string())?
        .insert(request_id.to_string());

    Ok(())
}

#[tauri::command]
async fn search_offline_wiki(query: String) -> Result<Vec<ai::OfflineWikiHit>, String> {
    Ok(ai::search_offline_wiki(&query, 8))
}

#[tauri::command]
async fn get_ai_status(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let online = state.ollama_client.is_available().await;
    Ok(serde_json::json!({
        "model": state.ollama_client.model_name(),
        "baseUrl": state.ollama_client.base_url(),
        "online": online,
        "offlineArchive": ai::build_offline_wiki_context("survival power radio water", 1).is_some()
    }))
}

#[tauri::command]
async fn get_hardware_info() -> Result<serde_json::Value, String> {
    let read_dmi = |field: &str| -> String {
        std::fs::read_to_string(format!("/sys/devices/virtual/dmi/id/{}", field))
            .unwrap_or_default()
            .trim()
            .to_string()
    };

    let manufacturer = read_dmi("sys_vendor");
    let model = read_dmi("product_name");
    let chassis = read_dmi("chassis_type");

    let chassis_name = match chassis.as_str() {
        "1" => "Other",
        "2" => "Unknown",
        "3" => "Desktop",
        "4" => "Low Profile Desktop",
        "5" => "Pizza Box",
        "6" => "Mini Tower",
        "7" => "Tower",
        "8" => "Portable",
        "9" => "Laptop",
        "10" => "Notebook",
        "11" => "Hand Held",
        "12" => "Docking Station",
        "13" => "All in One",
        "14" => "Sub Notebook",
        "15" => "Space-saving",
        "16" => "Lunch Box",
        "17" => "Main Server Chassis",
        "24" => "Sealed-case PC",
        "30" => "Tablet",
        "31" => "Convertible",
        "32" => "Detachable",
        _ => &chassis,
    };

    Ok(serde_json::json!({
        "manufacturer": if manufacturer.is_empty() { "Unknown".to_string() } else { manufacturer },
        "model": if model.is_empty() { "Unknown".to_string() } else { model },
        "chassis": chassis_name,
    }))
}

#[tauri::command]
async fn get_network_connections() -> Result<Vec<serde_json::Value>, String> {
    let output = std::process::Command::new("ss")
        .args(["-tun", "--no-header"])
        .output()
        .map_err(|e| e.to_string())?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut connections = Vec::new();

    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 5 && parts[0] == "ESTAB" {
            let peer = parts[4];
            if let Some(ip) = peer.rsplit(':').nth(1) {
                let ip_clean = ip.trim_start_matches('[').trim_end_matches(']');
                if !ip_clean.starts_with("127.")
                    && !ip_clean.starts_with("::1")
                    && !ip_clean.starts_with("0.0.0.0")
                    && !ip_clean.is_empty()
                {
                    connections.push(serde_json::json!({
                        "ip": ip_clean,
                        "port": peer.rsplit(':').next().unwrap_or("0"),
                        "state": "ESTABLISHED"
                    }));
                }
            }
        }
    }

    connections.truncate(50);
    Ok(connections)
}

fn main() {
    // Initialize crash handler
    crash::init_crash_handler();
    render_profile::apply_startup_render_profile();

    tauri::Builder::default()
        .setup(|app| {
            let pty_manager = Arc::new(Mutex::new(PtyManager::new()));
            let system_monitor = Arc::new(Mutex::new(SystemMonitor::new()));
            let ollama_client = Arc::new(OllamaClient::new("http://localhost:11434"));
            let ai_cancelled = Arc::new(Mutex::new(HashSet::new()));

            app.manage(AppState {
                pty_manager,
                system_monitor,
                ollama_client,
                ai_cancelled,
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            create_terminal_session,
            render_profile::get_render_profile,
            write_to_terminal,
            resize_terminal,
            close_terminal_session,
            get_system_stats,
            offline_pack::get_offline_pack_status,
            files::list_directory,
            ai_suggest_command,
            ai_chat,
            cancel_ai_request,
            search_offline_wiki,
            get_ai_status,
            files::get_current_dir,
            fetch::fetch_json,
            fetch::fetch_url,
            fetch::fetch_url_structured,
            fetch::render_image_ascii,
            fetch::render_image_color_ascii,
            files::detect_editor,
            files::open_file_external,
            get_hardware_info,
            get_network_connections,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
