//! EV Edit's window. Everything it does goes through one command, `request`, which answers the
//! same JSON requests as `evedit json` ([`evedit_core::session`]), so the window, the command line
//! and (later) the MCP server can each do what the others do.
//!
//!   ev-edit [file]     opens the window, and the file in it if one is given
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use evedit_core::Session;
use serde_json::Value;
use std::sync::Mutex;
use tauri::Manager;

struct Open(Mutex<Session>);

/// Files named on the command line, opened when the window is ready.
struct Initial(Vec<String>);

/// Answers on a worker thread, so reading a game's data or making a TC doesn't stop the window.
#[tauri::command]
async fn request(app: tauri::AppHandle, req: Value) -> Value {
    tauri::async_runtime::spawn_blocking(move || app.state::<Open>().0.lock().unwrap().handle(&req))
        .await
        .unwrap_or_else(|e| serde_json::json!({ "ok": false, "error": e.to_string() }))
}

#[tauri::command]
fn initial_files(initial: tauri::State<Initial>) -> Vec<String> {
    initial.0.clone()
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Open(Mutex::new(Session::new())))
        .manage(Initial(files))
        .invoke_handler(tauri::generate_handler![request, initial_files])
        .run(tauri::generate_context!())
        .expect("EV Edit's window");
}
