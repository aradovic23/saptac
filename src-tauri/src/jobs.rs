use crate::db;
use crate::models;
use crate::progress;
use crate::srt;
use chrono::Utc;
use rusqlite::params;
use scribble::{Opts, OutputType, Scribble};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::AppHandle;

#[derive(Debug, Deserialize)]
pub struct JobOptions {
    pub input_path: String,
    pub output_dir: String,
    pub model: String,
    pub language_code: String,
    pub language_label: String,
    pub script: String,
    pub max_words_per_caption: i64,
}

#[derive(Debug, Serialize)]
pub struct Job {
    pub id: i64,
    pub input_path: String,
    pub output_path: Option<String>,
    pub intermediate_srt_path: Option<String>,
    pub model: String,
    pub language_code: String,
    pub language_label: String,
    pub script: String,
    pub max_words_per_caption: i64,
    pub status: String,
    pub error_message: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

pub fn list_jobs(app: &AppHandle) -> Result<Vec<Job>, String> {
    let conn = db::connect(app)?;
    let mut stmt = conn
        .prepare(
            "
            SELECT id, input_path, output_path, intermediate_srt_path, model,
              language_code, language_label, script, max_words_per_caption,
              status, error_message, started_at, finished_at, created_at, updated_at
            FROM jobs
            ORDER BY created_at DESC
            LIMIT 50
            ",
        )
        .map_err(|err| format!("Could not prepare jobs query: {err}"))?;

    let rows = stmt
        .query_map([], row_to_job)
        .map_err(|err| format!("Could not query jobs: {err}"))?;

    let mut jobs = Vec::new();
    for row in rows {
        jobs.push(row.map_err(|err| format!("Could not read job row: {err}"))?);
    }
    Ok(jobs)
}

pub fn start_transcode(app: &AppHandle, options: JobOptions) -> Result<Job, String> {
    validate_options(&options)?;
    let job = create_job(app, &options)?;

    match run_job(app, job.id, &options) {
        Ok(()) => get_job(app, job.id),
        Err(err) => {
            let _ = update_job_failed(app, job.id, &err);
            Err(err)
        }
    }
}

pub fn get_job(app: &AppHandle, id: i64) -> Result<Job, String> {
    let conn = db::connect(app)?;
    conn.query_row(
        "
        SELECT id, input_path, output_path, intermediate_srt_path, model,
          language_code, language_label, script, max_words_per_caption,
          status, error_message, started_at, finished_at, created_at, updated_at
        FROM jobs
        WHERE id = ?1
        ",
        params![id],
        row_to_job,
    )
    .map_err(|err| format!("Could not load job {id}: {err}"))
}

pub fn open_path(path: String) -> Result<(), String> {
    Command::new("open")
        .arg(path)
        .status()
        .map_err(|err| format!("Could not open path: {err}"))?;
    Ok(())
}

pub fn reveal_path(path: String) -> Result<(), String> {
    Command::new("open")
        .arg("-R")
        .arg(path)
        .status()
        .map_err(|err| format!("Could not reveal path: {err}"))?;
    Ok(())
}

fn validate_options(options: &JobOptions) -> Result<(), String> {
    if options.input_path.trim().is_empty() {
        return Err("Choose an input file first".to_string());
    }
    if options.output_dir.trim().is_empty() {
        return Err("Choose an output folder first".to_string());
    }
    if options.max_words_per_caption < 1 {
        return Err("Max words must be at least 1".to_string());
    }
    Ok(())
}

fn create_job(app: &AppHandle, options: &JobOptions) -> Result<Job, String> {
    let now = Utc::now().to_rfc3339();
    let conn = db::connect(app)?;
    conn.execute(
        "
        INSERT INTO jobs (
          input_path, model, language_code, language_label, script,
          max_words_per_caption, status, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'queued', ?7, ?7)
        ",
        params![
            options.input_path,
            options.model,
            options.language_code,
            options.language_label,
            options.script,
            options.max_words_per_caption,
            now,
        ],
    )
    .map_err(|err| format!("Could not create job: {err}"))?;

    let id = conn.last_insert_rowid();
    get_job(app, id)
}

fn run_job(app: &AppHandle, job_id: i64, options: &JobOptions) -> Result<(), String> {
    progress::emit(app, "job", "Checking transcription models...", Some(0.0));
    let engine_state = models::check_engine(app)?;
    if engine_state.install_status != "ready" {
        return Err("Transcription models are not downloaded yet".to_string());
    }

    let input_path = PathBuf::from(&options.input_path);
    let output_dir = PathBuf::from(&options.output_dir);
    fs::create_dir_all(&output_dir).map_err(|err| {
        format!(
            "Could not create output folder {}: {err}",
            output_dir.display()
        )
    })?;

    update_job_running(app, job_id)?;

    progress::emit(app, "job", "Loading Whisper model...", Some(5.0));
    let whisper_model_path = models::whisper_model_path(app, &options.model)?;
    let vad_model_path = models::vad_model_path(app)?;
    let whisper_model_path = whisper_model_path.display().to_string();
    let vad_model_path = vad_model_path.display().to_string();
    let scribble = Scribble::new([whisper_model_path.as_str()], vad_model_path.as_str())
        .map_err(|err| format!("Could not initialize Scribble: {err}"))?;
    progress::emit(app, "prepare", "Preparing audio for transcription...", None);
    let transcription_input = prepare_audio_input(app, job_id, &input_path)?;
    progress::emit(
        app,
        "transcribe",
        "Transcribing audio. This can take a while...",
        None,
    );
    let input = fs::File::open(&transcription_input)
        .map_err(|err| format!("Could not open input file {}: {err}", input_path.display()))?;
    let mut transcription_json = Vec::new();
    let opts = Opts {
        model_key: None,
        enable_translate_to_english: false,
        enable_voice_activity_detection: false,
        language: (options.language_code != "auto").then(|| options.language_code.clone()),
        output_type: OutputType::Json,
        incremental_min_window_seconds: 1,
    };

    let transcribe_result = scribble
        .transcribe(input, &mut transcription_json, &opts)
        .map_err(|err| format!("Transcription failed: {err}"));
    cleanup_temp_audio(&transcription_input, &input_path);
    transcribe_result?;

    progress::emit(app, "split", "Creating short SRT captions...", Some(90.0));
    update_job_status(app, job_id, "splitting", None, None)?;
    let segments = serde_json::from_slice::<Vec<srt::Segment>>(&transcription_json)
        .map_err(|err| format!("Could not parse Scribble output: {err}"))?;
    let final_path = split_output_path(&input_path, &output_dir)?;
    srt::write_split_srt_from_segments(
        &segments,
        &final_path,
        options.max_words_per_caption as usize,
        &options.script,
    )?;
    update_job_completed(app, job_id, None, &final_path)?;
    progress::emit(
        app,
        "done",
        format!("Done: {}", final_path.display()),
        Some(100.0),
    );
    Ok(())
}

fn prepare_audio_input(app: &AppHandle, job_id: i64, input_path: &Path) -> Result<PathBuf, String> {
    let output_path = std::env::temp_dir().join(format!("saptac-job-{job_id}.wav"));
    let _ = fs::remove_file(&output_path);
    let output = Command::new("/usr/bin/afconvert")
        .arg("-f")
        .arg("WAVE")
        .arg("-d")
        .arg("LEI16@16000")
        .arg("-c")
        .arg("1")
        .arg(input_path)
        .arg(&output_path)
        .output()
        .map_err(|err| format!("Could not prepare audio with afconvert: {err}"))?;

    if output.status.success() && output_path.exists() {
        progress::emit(app, "prepare", "Audio prepared.", Some(12.0));
        Ok(output_path)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let details = if stderr.is_empty() { stdout } else { stderr };
        Err(if details.is_empty() {
            "Could not extract audio from this media file.".to_string()
        } else {
            format!("Could not extract audio from this media file: {details}")
        })
    }
}

fn cleanup_temp_audio(transcription_input: &Path, original_input: &Path) {
    if transcription_input != original_input {
        let _ = fs::remove_file(transcription_input);
    }
}

fn split_output_path(input_path: &Path, output_dir: &Path) -> Result<PathBuf, String> {
    let stem = input_path
        .file_stem()
        .and_then(|value| value.to_str())
        .ok_or_else(|| format!("Invalid input filename: {}", input_path.display()))?;
    Ok(output_dir.join(format!("{stem}_split.srt")))
}

fn update_job_running(app: &AppHandle, id: i64) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let conn = db::connect(app)?;
    conn.execute(
        "UPDATE jobs SET status = 'running', started_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|err| format!("Could not update job: {err}"))?;
    Ok(())
}

fn update_job_completed(
    app: &AppHandle,
    id: i64,
    intermediate: Option<&Path>,
    final_path: &Path,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let conn = db::connect(app)?;
    conn.execute(
        "
        UPDATE jobs
        SET status = 'completed', intermediate_srt_path = ?1, output_path = ?2,
          finished_at = ?3, updated_at = ?3
        WHERE id = ?4
        ",
        params![
            intermediate.map(|path| path.display().to_string()),
            final_path.display().to_string(),
            now,
            id,
        ],
    )
    .map_err(|err| format!("Could not complete job: {err}"))?;
    Ok(())
}

fn update_job_failed(app: &AppHandle, id: i64, message: &str) -> Result<(), String> {
    update_job_status(
        app,
        id,
        "failed",
        Some(message),
        Some(Utc::now().to_rfc3339()),
    )
}

fn update_job_status(
    app: &AppHandle,
    id: i64,
    status: &str,
    error: Option<&str>,
    finished_at: Option<String>,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let conn = db::connect(app)?;
    conn.execute(
        "
        UPDATE jobs
        SET status = ?1, error_message = ?2, finished_at = COALESCE(?3, finished_at), updated_at = ?4
        WHERE id = ?5
        ",
        params![status, error, finished_at, now, id],
    )
    .map_err(|err| format!("Could not update job status: {err}"))?;
    Ok(())
}

fn row_to_job(row: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: row.get(0)?,
        input_path: row.get(1)?,
        output_path: row.get(2)?,
        intermediate_srt_path: row.get(3)?,
        model: row.get(4)?,
        language_code: row.get(5)?,
        language_label: row.get(6)?,
        script: row.get(7)?,
        max_words_per_caption: row.get(8)?,
        status: row.get(9)?,
        error_message: row.get(10)?,
        started_at: row.get(11)?,
        finished_at: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
    })
}
