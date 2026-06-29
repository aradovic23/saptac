use crate::db;
use crate::paths::AppPaths;
use crate::progress;
use chrono::Utc;
use reqwest::blocking::Client;
use rusqlite::params;
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const DEFAULT_WHISPER_MODEL: &str = "large-v3-turbo-q8_0";
const DEFAULT_VAD_MODEL: &str = "silero-v6.2.0";

#[derive(Clone, Copy)]
pub struct ModelSpec {
    pub kind: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub url: &'static str,
}

const WHISPER_MODELS: &[ModelSpec] = &[
    ModelSpec {
        kind: "whisper",
        name: "large-v3-turbo-q8_0",
        filename: "ggml-large-v3-turbo-q8_0.bin",
        url:
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q8_0.bin",
    },
    ModelSpec {
        kind: "whisper",
        name: "large-v3-turbo",
        filename: "ggml-large-v3-turbo.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin",
    },
    ModelSpec {
        kind: "whisper",
        name: "large-v3",
        filename: "ggml-large-v3.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin",
    },
    ModelSpec {
        kind: "whisper",
        name: "medium",
        filename: "ggml-medium.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.bin",
    },
    ModelSpec {
        kind: "whisper",
        name: "small",
        filename: "ggml-small.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
    },
];

const VAD_MODELS: &[ModelSpec] = &[ModelSpec {
    kind: "vad",
    name: DEFAULT_VAD_MODEL,
    filename: "ggml-silero-v6.2.0.bin",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v6.2.0.bin",
}];

#[derive(Debug, Serialize)]
pub struct EngineState {
    pub install_status: String,
    pub whisper_path: Option<String>,
    pub vad_path: Option<String>,
    pub downloaded_models: Vec<String>,
    pub installed_version: Option<String>,
    pub error_message: Option<String>,
    pub last_checked_at: String,
}

pub fn check_engine(app: &AppHandle) -> Result<EngineState, String> {
    let paths = AppPaths::new(app)?;
    let vad = model_path(&paths, DEFAULT_VAD_MODEL)?;
    let downloaded_models = downloaded_whisper_models(&paths);
    let ready = !downloaded_models.is_empty() && vad.exists();
    let first_model_path = downloaded_models
        .first()
        .and_then(|name| model_path(&paths, name).ok())
        .filter(|path| path.exists());
    let state = EngineState {
        install_status: if ready { "ready" } else { "not_installed" }.to_string(),
        whisper_path: first_model_path.map(|path| path.display().to_string()),
        vad_path: vad.exists().then(|| vad.display().to_string()),
        downloaded_models,
        installed_version: ready.then(|| "scribble".to_string()),
        error_message: if ready {
            None
        } else {
            Some("Download a transcription model before creating subtitles.".to_string())
        },
        last_checked_at: Utc::now().to_rfc3339(),
    };
    save_state(app, &state)?;
    Ok(state)
}

pub fn install_engine(app: &AppHandle, model_name: Option<String>) -> Result<EngineState, String> {
    save_install_status(app, "installing", None)?;
    progress::emit(app, "setup", "Preparing model download...", Some(0.0));
    let paths = AppPaths::new(app)?;
    let client = Client::builder()
        .user_agent("saptac-model-downloader")
        .build()
        .map_err(|err| format!("Could not create download client: {err}"))?;

    let selected_model = model_name.unwrap_or_else(|| DEFAULT_WHISPER_MODEL.to_string());

    for spec in [
        lookup_model(&selected_model)?,
        lookup_model(DEFAULT_VAD_MODEL)?,
    ] {
        let destination = paths.models_dir.join(spec.filename);
        if !destination.exists() {
            if let Err(err) = download_to_path(app, &client, spec, &destination) {
                let _ = save_install_status(app, "failed", Some(&err));
                return Err(err);
            }
        } else {
            progress::emit(
                app,
                "download",
                format!("{} already downloaded", spec.filename),
                Some(100.0),
            );
        }
        save_model_state(app, spec, &destination, "ready", None)?;
    }

    progress::emit(app, "setup", "Models are ready.", Some(100.0));
    check_engine(app)
}

fn downloaded_whisper_models(paths: &AppPaths) -> Vec<String> {
    WHISPER_MODELS
        .iter()
        .filter(|model| paths.models_dir.join(model.filename).exists())
        .map(|model| model.name.to_string())
        .collect()
}

pub fn whisper_model_path(app: &AppHandle, model_name: &str) -> Result<PathBuf, String> {
    let paths = AppPaths::new(app)?;
    let path = model_path(&paths, model_name)?;
    if path.exists() {
        Ok(path)
    } else {
        Err(format!(
            "Model '{model_name}' is missing. Download models from the setup card first."
        ))
    }
}

pub fn vad_model_path(app: &AppHandle) -> Result<PathBuf, String> {
    let paths = AppPaths::new(app)?;
    let path = model_path(&paths, DEFAULT_VAD_MODEL)?;
    if path.exists() {
        Ok(path)
    } else {
        Err("VAD model is missing. Download models from the setup card first.".to_string())
    }
}

fn model_path(paths: &AppPaths, name: &str) -> Result<PathBuf, String> {
    Ok(paths.models_dir.join(lookup_model(name)?.filename))
}

fn lookup_model(name: &str) -> Result<&'static ModelSpec, String> {
    WHISPER_MODELS
        .iter()
        .chain(VAD_MODELS.iter())
        .find(|model| model.name == name)
        .ok_or_else(|| format!("Unknown model '{name}'"))
}

fn download_to_path(
    app: &AppHandle,
    client: &Client,
    spec: &ModelSpec,
    destination: &Path,
) -> Result<(), String> {
    let tmp_path = destination.with_extension("bin.part");
    let result = (|| -> Result<(), String> {
        let mut response = client
            .get(spec.url)
            .send()
            .map_err(|err| format!("Model download request failed: {err}"))?
            .error_for_status()
            .map_err(|err| format!("Model download failed: {err}"))?;
        let total = response.content_length();
        progress::emit(
            app,
            "download",
            format!("Downloading {}", spec.filename),
            Some(0.0),
        );
        let mut file = fs::File::create(&tmp_path)
            .map_err(|err| format!("Could not create {}: {err}", tmp_path.display()))?;
        let mut buffer = [0_u8; 64 * 1024];
        let mut downloaded = 0_u64;
        let mut last_emitted_percent = 0.0_f32;

        loop {
            let read = response
                .read(&mut buffer)
                .map_err(|err| format!("Could not read model download: {err}"))?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .map_err(|err| format!("Could not write model file: {err}"))?;
            downloaded += read as u64;
            if let Some(total) = total {
                let percent = ((downloaded as f32 / total as f32) * 100.0).clamp(0.0, 100.0);
                if percent - last_emitted_percent >= 1.0 || percent >= 100.0 {
                    progress::emit(
                        app,
                        "download",
                        format!("Downloading {} ({:.0}%)", spec.filename, percent.floor()),
                        Some(percent),
                    );
                    last_emitted_percent = percent;
                }
            } else if downloaded % (8 * 1024 * 1024) < read as u64 {
                progress::emit(
                    app,
                    "download",
                    format!(
                        "Downloading {} ({} MB)",
                        spec.filename,
                        downloaded / 1_048_576
                    ),
                    None,
                );
            }
        }
        file.sync_all()
            .map_err(|err| format!("Could not sync model file: {err}"))?;
        fs::rename(&tmp_path, destination)
            .map_err(|err| format!("Could not save model {}: {err}", destination.display()))?;
        progress::emit(
            app,
            "download",
            format!("Downloaded {}", spec.filename),
            Some(100.0),
        );
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

fn save_state(app: &AppHandle, state: &EngineState) -> Result<(), String> {
    let conn = db::connect(app)?;
    conn.execute(
        "
        INSERT INTO engine_state (
          id, uv_path, whisper_path, installed_version, install_status,
          last_checked_at, error_message, updated_at
        ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?5)
        ON CONFLICT(id) DO UPDATE SET
          uv_path = excluded.uv_path,
          whisper_path = excluded.whisper_path,
          installed_version = excluded.installed_version,
          install_status = excluded.install_status,
          last_checked_at = excluded.last_checked_at,
          error_message = excluded.error_message,
          updated_at = excluded.updated_at
        ",
        params![
            state.vad_path.as_deref(),
            state.whisper_path.as_deref(),
            state.installed_version.as_deref(),
            state.install_status,
            state.last_checked_at,
            state.error_message.as_deref(),
        ],
    )
    .map_err(|err| format!("Could not save model state: {err}"))?;
    Ok(())
}

fn save_install_status(app: &AppHandle, status: &str, error: Option<&str>) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let conn = db::connect(app)?;
    conn.execute(
        "
        INSERT INTO engine_state (id, install_status, error_message, updated_at)
        VALUES (1, ?1, ?2, ?3)
        ON CONFLICT(id) DO UPDATE SET
          install_status = excluded.install_status,
          error_message = excluded.error_message,
          updated_at = excluded.updated_at
        ",
        params![status, error, now],
    )
    .map_err(|err| format!("Could not save install status: {err}"))?;
    Ok(())
}

fn save_model_state(
    app: &AppHandle,
    spec: &ModelSpec,
    path: &Path,
    status: &str,
    error: Option<&str>,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let conn = db::connect(app)?;
    conn.execute(
        "
        INSERT INTO model_state (model_key, model_path, model_type, status, downloaded_at, error_message, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?5)
        ON CONFLICT(model_key) DO UPDATE SET
          model_path = excluded.model_path,
          model_type = excluded.model_type,
          status = excluded.status,
          downloaded_at = excluded.downloaded_at,
          error_message = excluded.error_message,
          updated_at = excluded.updated_at
        ",
        params![spec.name, path.display().to_string(), spec.kind, status, now, error],
    )
    .map_err(|err| format!("Could not save model row: {err}"))?;
    Ok(())
}
