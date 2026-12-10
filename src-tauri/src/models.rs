use crate::db;
use crate::jobs::JobControl;
use crate::paths::AppPaths;
use crate::progress;
use crate::safetensors;
use chrono::Utc;
use reqwest::blocking::Client;
use rusqlite::params;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::AppHandle;

const DEFAULT_WHISPER_MODEL: &str = "large-v3-turbo-q8_0";

#[derive(Clone, Copy)]
pub struct ModelSpec {
    pub kind: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    source: ModelSource,
}

#[derive(Clone, Copy)]
enum ModelSource {
    Ggml {
        url: &'static str,
        sha256: Option<&'static str>,
    },
    Safetensors {
        header: &'static [u8],
        parts: &'static [ModelPart],
        tensor_count: usize,
    },
}

struct ModelPart {
    url: &'static str,
    sha256: &'static str,
    size: u64,
}

const fn ggml(url: &'static str) -> ModelSource {
    ModelSource::Ggml { url, sha256: None }
}

const WHISPER_MODELS: &[ModelSpec] = &[
    ModelSpec {
        kind: "whisper",
        name: "large-v3-turbo-q8_0",
        filename: "ggml-large-v3-turbo-q8_0.bin",
        source: ggml(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q8_0.bin",
        ),
    },
    ModelSpec {
        kind: "whisper",
        name: "large-v3-turbo",
        filename: "ggml-large-v3-turbo.bin",
        source: ggml("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin"),
    },
    ModelSpec {
        kind: "whisper",
        name: "large-v3",
        filename: "ggml-large-v3.bin",
        source: ggml("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin"),
    },
    ModelSpec {
        kind: "whisper",
        name: "large-v3-sr-sagicc",
        filename: "ggml-large-v3-sr.bin",
        source: ModelSource::Ggml {
            url: "https://huggingface.co/Sagicc/Whisper.cpp/resolve/658f5f6/ggml-large-v3-sr.bin",
            sha256: Some("a9c3e597f4126e5c0c1dbacdd0545bfaa1b590ebb81a70a2fb516ec062cfbaa8"),
        },
    },
    ModelSpec {
        kind: "whisper",
        name: "large-v3-sr-cmb",
        filename: "ggml-large-v3-sr-cmb.bin",
        source: ModelSource::Safetensors {
            header: include_bytes!("../model-headers/large-v3-sr-cmb.ggml-header"),
            parts: &[
                ModelPart {
                    url: "https://huggingface.co/Sagicc/whisper-large-v3-sr-cmb/resolve/ee8c1d7/model-00001-of-00002.safetensors",
                    sha256: "434e50a2bcf5c3b9e2b9ddaf341c9226bb02045b86410ed973b9cf935ceba8b3",
                    size: 4_993_448_880,
                },
                ModelPart {
                    url: "https://huggingface.co/Sagicc/whisper-large-v3-sr-cmb/resolve/ee8c1d7/model-00002-of-00002.safetensors",
                    sha256: "fb743346410972c0d9c91e62a8ed9d8032f87c6ae7d19acd8dc7b2857c23d01a",
                    size: 1_180_663_192,
                },
            ],
            tensor_count: 1_259,
        },
    },
    ModelSpec {
        kind: "whisper",
        name: "medium-sr-fleurs",
        filename: "ggml-medium-sr-fleurs.bin",
        source: ModelSource::Safetensors {
            header: include_bytes!("../model-headers/medium-sr-fleurs.ggml-header"),
            parts: &[ModelPart {
                url: "https://huggingface.co/Sagicc/whisper-medium-sr-fleurs/resolve/eb8d505/model.safetensors",
                sha256: "779a9070179e1ebaff280bc0d0c1df930079ed0b4c8cffff20d456ae9099e4e7",
                size: 3_055_544_360,
            }],
            tensor_count: 947,
        },
    },
    ModelSpec {
        kind: "whisper",
        name: "medium",
        filename: "ggml-medium.bin",
        source: ggml("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.bin"),
    },
    ModelSpec {
        kind: "whisper",
        name: "small",
        filename: "ggml-small.bin",
        source: ggml("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin"),
    },
];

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
    let downloaded_models = downloaded_whisper_models(&paths);
    let ready = !downloaded_models.is_empty();
    let first_model_path = downloaded_models
        .first()
        .and_then(|name| model_path(&paths, name).ok())
        .filter(|path| path.exists());
    let state = EngineState {
        install_status: if ready { "ready" } else { "not_installed" }.to_string(),
        whisper_path: first_model_path.map(|path| path.display().to_string()),
        vad_path: None,
        downloaded_models,
        installed_version: ready.then(|| "whisper-rs".to_string()),
        error_message: if ready {
            None
        } else {
            Some("Download a speech model before creating subtitles.".to_string())
        },
        last_checked_at: Utc::now().to_rfc3339(),
    };
    save_state(app, &state)?;
    Ok(state)
}

pub fn install_engine(
    app: &AppHandle,
    model_name: Option<String>,
    control: &JobControl,
) -> Result<EngineState, String> {
    control.check()?;
    save_install_status(app, "installing", None)?;
    progress::emit(app, "download", "Getting the download ready...", Some(0.0));
    let paths = AppPaths::new(app)?;
    let client = Client::builder()
        .user_agent("saptac-model-downloader")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|err| format!("Could not create download client: {err}"))?;

    let selected_model = model_name.unwrap_or_else(|| DEFAULT_WHISPER_MODEL.to_string());

    for spec in [lookup_model(&selected_model)?] {
        let destination = paths.models_dir.join(spec.filename);
        if !destination.exists() {
            if let Err(err) = download_to_path(app, &client, spec, &destination, control) {
                if control.is_cancelled() {
                    let _ = check_engine(app);
                } else {
                    let _ = save_install_status(app, "failed", Some(&err));
                }
                return Err(err);
            }
        } else {
            progress::emit(
                app,
                "download",
                format!("{} is already on this Mac.", spec.filename),
                Some(100.0),
            );
        }
        save_model_state(app, spec, &destination, "ready", None)?;
    }

    progress::emit(app, "download", "Your model is ready to use.", Some(100.0));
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
            "{} is not downloaded yet. Download it first, then try again.",
            model_name
        ))
    }
}

fn model_path(paths: &AppPaths, name: &str) -> Result<PathBuf, String> {
    Ok(paths.models_dir.join(lookup_model(name)?.filename))
}

fn lookup_model(name: &str) -> Result<&'static ModelSpec, String> {
    WHISPER_MODELS
        .iter()
        .find(|model| model.name == name)
        .ok_or_else(|| format!("Unknown model '{name}'"))
}

fn download_to_path(
    app: &AppHandle,
    client: &Client,
    spec: &ModelSpec,
    destination: &Path,
    control: &JobControl,
) -> Result<(), String> {
    let tmp_path = destination.with_extension(format!("bin.{}.part", std::process::id()));
    let source_path = tmp_path.with_extension("safetensors.part");
    let progress = |percent| progress::emit(app, "download", "Downloading speech model…", percent);
    let result = (|| -> Result<(), String> {
        match spec.source {
            ModelSource::Ggml { url, sha256 } => {
                let mut output = fs::File::create(&tmp_path)
                    .map_err(|err| format!("Could not create the speech model file: {err}"))?;
                download(client, url, sha256, &mut output, control, progress)?;
                output
                    .sync_all()
                    .map_err(|err| format!("Could not save the speech model: {err}"))?;
            }
            ModelSource::Safetensors {
                header,
                parts,
                tensor_count,
            } => {
                let mut output = BufWriter::new(
                    fs::File::create(&tmp_path)
                        .map_err(|err| format!("Could not create the speech model file: {err}"))?,
                );
                output
                    .write_all(header)
                    .map_err(|err| format!("Could not prepare the speech model: {err}"))?;
                let total: u64 = parts.iter().map(|part| part.size).sum();
                let mut downloaded = 0_u64;
                let mut written_tensors = 0;
                for part in parts {
                    let mut source = fs::File::create(&source_path)
                        .map_err(|err| format!("Could not create the temporary download: {err}"))?;
                    download(
                        client,
                        part.url,
                        Some(part.sha256),
                        &mut source,
                        control,
                        |percent| {
                            let done = downloaded as f64
                                + part.size as f64 * f64::from(percent.unwrap_or_default()) / 100.0;
                            progress(Some((100.0 * done / total as f64) as f32));
                        },
                    )?;
                    drop(source);
                    downloaded += part.size;
                    progress::emit(
                        app,
                        "model-prepare",
                        "Preparing the speech model for this Mac…",
                        None,
                    );
                    written_tensors += safetensors::append_shard(&source_path, &mut output, || {
                        control
                            .check()
                            .map_err(|error| io::Error::new(io::ErrorKind::Interrupted, error))
                    })
                    .map_err(|err| format!("Could not prepare the speech model: {err}"))?;
                    fs::remove_file(&source_path).map_err(|err| {
                        format!("Could not clear the temporary model download: {err}")
                    })?;
                }
                if written_tensors != tensor_count {
                    return Err("The speech model download is incomplete.".into());
                }
                output
                    .flush()
                    .and_then(|()| output.get_ref().sync_all())
                    .map_err(|err| format!("Could not save the speech model: {err}"))?;
            }
        }
        control.check()?;
        fs::rename(&tmp_path, destination)
            .map_err(|err| format!("Could not save model {}: {err}", destination.display()))?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
        let _ = fs::remove_file(&source_path);
    }
    result
}

fn download(
    client: &Client,
    url: &str,
    sha256: Option<&str>,
    file: &mut fs::File,
    control: &JobControl,
    report: impl Fn(Option<f32>),
) -> Result<(), String> {
    control.check()?;
    let mut response = client
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|err| format!("We couldn't download the speech model: {err}"))?;
    let total = response.content_length().filter(|&size| size > 0);
    let mut hasher = sha256.map(|_| Sha256::new());
    let mut buffer = [0_u8; 64 * 1024];
    let mut downloaded = 0_u64;
    let mut last_percent = 0.0;
    report(total.map(|_| 0.0));
    loop {
        control.check()?;
        let count = response
            .read(&mut buffer)
            .map_err(|err| format!("Could not read model download: {err}"))?;
        if count == 0 {
            break;
        }
        let bytes = &buffer[..count];
        file.write_all(bytes)
            .map_err(|err| format!("Could not write model file: {err}"))?;
        if let Some(hasher) = &mut hasher {
            hasher.update(bytes);
        }
        downloaded += count as u64;
        if let Some(total) = total {
            let percent = (100.0 * downloaded as f64 / total as f64).min(100.0) as f32;
            if percent - last_percent >= 1.0 {
                report(Some(percent));
                last_percent = percent;
            }
        }
    }
    control.check()?;
    if total.is_some_and(|total| total != downloaded)
        || hasher
            .zip(sha256)
            .is_some_and(|(hasher, expected)| format!("{:x}", hasher.finalize()) != expected)
    {
        return Err("The speech model download did not pass verification. Try again.".into());
    }
    Ok(())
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
