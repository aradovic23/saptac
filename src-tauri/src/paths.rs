use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub models_dir: PathBuf,
    pub logs_dir: PathBuf,
}

impl AppPaths {
    pub fn new(app: &AppHandle) -> Result<Self, String> {
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(|err| format!("Could not resolve app data directory: {err}"))?;

        let paths = Self {
            db_path: data_dir.join("db.sqlite"),
            models_dir: data_dir.join("models"),
            logs_dir: data_dir.join("logs"),
            data_dir,
        };

        for dir in [&paths.data_dir, &paths.models_dir, &paths.logs_dir] {
            fs::create_dir_all(dir)
                .map_err(|err| format!("Could not create {}: {err}", dir.display()))?;
        }

        Ok(paths)
    }
}
