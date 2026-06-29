mod db;
mod jobs;
mod models;
mod paths;
mod progress;
mod srt;
mod transcriber;

use jobs::{Job, JobOptions};
use models::EngineState;
use tauri::AppHandle;

#[tauri::command]
async fn check_engine(app: AppHandle) -> Result<EngineState, String> {
    tauri::async_runtime::spawn_blocking(move || models::check_engine(&app))
        .await
        .map_err(|err| format!("Engine check task failed: {err}"))?
}

#[tauri::command]
async fn install_engine(app: AppHandle, model_name: Option<String>) -> Result<EngineState, String> {
    tauri::async_runtime::spawn_blocking(move || models::install_engine(&app, model_name))
        .await
        .map_err(|err| format!("Engine install task failed: {err}"))?
}

#[tauri::command]
async fn start_transcode(app: AppHandle, options: JobOptions) -> Result<Job, String> {
    tauri::async_runtime::spawn_blocking(move || jobs::start_transcode(&app, options))
        .await
        .map_err(|err| format!("Transcode task failed: {err}"))?
}

#[tauri::command]
async fn list_jobs(app: AppHandle) -> Result<Vec<Job>, String> {
    tauri::async_runtime::spawn_blocking(move || jobs::list_jobs(&app))
        .await
        .map_err(|err| format!("List jobs task failed: {err}"))?
}

#[tauri::command]
async fn open_path(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || jobs::open_path(path))
        .await
        .map_err(|err| format!("Open path task failed: {err}"))?
}

#[tauri::command]
async fn reveal_path(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || jobs::reveal_path(path))
        .await
        .map_err(|err| format!("Reveal path task failed: {err}"))?
}

#[tauri::command]
async fn read_subtitle_file(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || jobs::read_subtitle_file(path))
        .await
        .map_err(|err| format!("Read subtitle task failed: {err}"))?
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            db::connect(app.handle()).map_err(std::io::Error::other)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            check_engine,
            install_engine,
            start_transcode,
            list_jobs,
            open_path,
            reveal_path,
            read_subtitle_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
