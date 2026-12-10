use crate::db;
use crate::models;
use crate::progress;
use crate::srt;
use crate::transcriber;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tauri::AppHandle;

const RUNNING: u8 = 0;
const CANCELLED: u8 = 1;
const SAVING: u8 = 2;
const CANCEL_MESSAGE: &str = "Subtitle creation cancelled.";

#[derive(Default)]
pub struct JobControl(AtomicU8);

impl JobControl {
    pub fn cancel(&self) -> bool {
        self.transition(CANCELLED)
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed) == CANCELLED
    }

    pub fn check(&self) -> Result<(), String> {
        if self.is_cancelled() {
            return Err(CANCEL_MESSAGE.into());
        }
        Ok(())
    }

    fn transition(&self, next: u8) -> bool {
        self.0
            .compare_exchange(RUNNING, next, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    }
}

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
    pub segment_count: Option<i64>,
    pub max_words_per_caption: i64,
    pub status: String,
    pub error_message: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub output_replaced: bool,
}

#[derive(Serialize)]
pub struct JobPreview {
    filename: String,
    transcript: Option<String>,
    srt: Option<String>,
    output_replaced: bool,
}

pub fn preview_job(app: &AppHandle, id: i64) -> Result<JobPreview, String> {
    let job = get_job(app, id)?;
    let output_path = job.output_path.ok_or("This job has no saved subtitles.")?;
    let conn = db::connect(app)?;
    let saved_transcript: Option<String> = conn
        .query_row(
            "SELECT transcript FROM job_transcripts WHERE job_id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("Could not read the transcription: {err}"))?;
    let srt = if job.output_replaced {
        None
    } else {
        fs::read_to_string(&output_path).ok()
    };
    if srt.is_none() && saved_transcript.is_none() {
        if job.output_replaced {
            return Err(
                "A later job replaced this subtitle file. The original is unavailable.".into(),
            );
        }
        return Err(
            "The subtitle file could not be read. It may have been moved or deleted.".into(),
        );
    }
    let srt = srt.map(|text| text.trim_start_matches('\u{feff}').to_owned());
    let transcript = saved_transcript.or_else(|| srt.as_deref().map(srt::transcript_from_srt));
    let filename = Path::new(&output_path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    Ok(JobPreview {
        filename,
        transcript,
        srt,
        output_replaced: job.output_replaced,
    })
}

const JOB_SELECT: &str = "
    SELECT id, input_path, output_path, intermediate_srt_path, model,
      language_code, language_label, script, segment_count, max_words_per_caption,
      status, error_message, started_at, finished_at, created_at, updated_at,
      EXISTS (
        SELECT 1 FROM jobs AS newer
        WHERE newer.output_path = job.output_path
          AND (COALESCE(newer.finished_at, newer.updated_at), newer.id)
            > (COALESCE(job.finished_at, job.updated_at), job.id)
      )
    FROM jobs AS job
";

pub fn list_jobs(app: &AppHandle) -> Result<Vec<Job>, String> {
    let conn = db::connect(app)?;
    let mut stmt = conn
        .prepare(&format!("{JOB_SELECT} ORDER BY created_at DESC LIMIT 50"))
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

pub fn start_transcode(
    app: &AppHandle,
    options: JobOptions,
    control: &JobControl,
) -> Result<Job, String> {
    control.check()?;
    validate_options(&options)?;
    let job = create_job(app, &options)?;

    match run_job(app, job.id, &options, control) {
        Ok(()) => get_job(app, job.id),
        Err(_) if control.is_cancelled() => {
            let _ = update_job_status(
                app,
                job.id,
                "cancelled",
                None,
                Some(Utc::now().to_rfc3339()),
            );
            Err(CANCEL_MESSAGE.into())
        }
        Err(err) => {
            let _ = update_job_failed(app, job.id, &err);
            Err(err)
        }
    }
}

pub fn get_job(app: &AppHandle, id: i64) -> Result<Job, String> {
    let conn = db::connect(app)?;
    conn.query_row(
        &format!("{JOB_SELECT} WHERE id = ?1"),
        params![id],
        row_to_job,
    )
    .map_err(|err| format!("Could not load job {id}: {err}"))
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

fn run_job(
    app: &AppHandle,
    job_id: i64,
    options: &JobOptions,
    control: &JobControl,
) -> Result<(), String> {
    control.check()?;
    progress::emit(app, "preparing", "Checking what is ready...", Some(0.0));
    let engine_state = models::check_engine(app)?;
    if engine_state.install_status != "ready" {
        return Err("Download a speech model before creating subtitles.".to_string());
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

    progress::emit(app, "preparing", "Loading the speech model...", Some(5.0));
    let whisper_model_path = models::whisper_model_path(app, &options.model)?;
    let whisper_model_path = whisper_model_path.display().to_string();
    progress::emit(app, "prepare", "Preparing the audio...", None);
    let transcription_input = prepare_audio_input(app, job_id, &input_path, control)?;
    let audio_start_seconds = video_audio_start(&input_path);
    progress::emit(
        app,
        "transcribe",
        "Listening and turning speech into text...",
        None,
    );
    let transcribe_result = transcriber::transcribe_wav(
        app,
        &transcription_input,
        &PathBuf::from(&whisper_model_path),
        &options.language_code,
        audio_start_seconds,
        control,
    );
    cleanup_temp_audio(&transcription_input, &input_path);
    let segments = transcribe_result?;
    control.check()?;

    progress::emit(app, "split", "Building the subtitle file...", Some(90.0));
    update_job_status(app, job_id, "splitting", None, None)?;
    let srt_text = srt::split_srt_from_segments(
        &segments,
        options.max_words_per_caption as usize,
        &options.script,
    )?;
    let transcript = srt::plain_transcript(&segments, &options.script);
    if !control.transition(SAVING) {
        return Err(CANCEL_MESSAGE.into());
    }
    progress::emit(app, "saving", "Saving subtitles…", None);
    let final_path = save_unique_srt(&input_path, &output_dir, job_id, &srt_text)?;
    if let Err(error) =
        update_job_completed(app, job_id, &final_path, segments.len() as i64, &transcript)
    {
        let _ = fs::remove_file(&final_path);
        return Err(error);
    }
    progress::emit(
        app,
        "done",
        format!("Subtitles are ready: {}", final_path.display()),
        Some(100.0),
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn video_audio_start(path: &Path) -> f32 {
    use std::ffi::{c_char, CString};
    use std::os::unix::ffi::OsStrExt;

    extern "C" {
        fn saptac_video_audio_start(path: *const c_char) -> f64;
    }

    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return 0.0;
    };
    // The NUL-terminated path remains valid throughout the synchronous call.
    let start = unsafe { saptac_video_audio_start(path.as_ptr()) } as f32;
    if start.is_finite() {
        start.max(0.0)
    } else {
        0.0
    }
}

#[cfg(not(target_os = "macos"))]
fn video_audio_start(_path: &Path) -> f32 {
    0.0
}

fn prepare_audio_input(
    app: &AppHandle,
    job_id: i64,
    input_path: &Path,
    control: &JobControl,
) -> Result<PathBuf, String> {
    control.check()?;
    let output_path =
        std::env::temp_dir().join(format!("saptac-{}-{job_id}.wav", std::process::id()));
    let _ = fs::remove_file(&output_path);
    let mut child = Command::new("/usr/bin/afconvert")
        .arg("-f")
        .arg("WAVE")
        .arg("-d")
        .arg("LEI16@16000")
        .arg("-c")
        .arg("1")
        .arg(input_path)
        .arg(&output_path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("We couldn't prepare the audio from this file: {err}"))?;

    let mut stderr = child.stderr.take().expect("afconvert stderr is piped");
    let mut details = Vec::new();
    let status = std::thread::scope(|scope| {
        scope.spawn(|| {
            let _ = stderr.read_to_end(&mut details);
        });
        let result = loop {
            if control.is_cancelled() {
                break Err(CANCEL_MESSAGE.into());
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(err) => break Err(format!("We couldn't prepare the audio: {err}")),
            }
        };
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    });
    if status.as_ref().is_ok_and(|status| status.success()) && output_path.exists() {
        progress::emit(app, "prepare", "Audio is ready.", Some(12.0));
        Ok(output_path)
    } else {
        let _ = fs::remove_file(&output_path);
        status?;
        let details = String::from_utf8_lossy(&details);
        let details = details.trim();
        Err(if details.is_empty() {
            "We couldn't read the audio from this file.".to_string()
        } else {
            format!("We couldn't read the audio from this file: {details}")
        })
    }
}

fn cleanup_temp_audio(transcription_input: &Path, original_input: &Path) {
    if transcription_input != original_input {
        let _ = fs::remove_file(transcription_input);
    }
}

fn save_unique_srt(
    input_path: &Path,
    output_dir: &Path,
    job_id: i64,
    contents: &str,
) -> Result<PathBuf, String> {
    let stem = input_path
        .file_stem()
        .and_then(|value| value.to_str())
        .ok_or_else(|| format!("Invalid input filename: {}", input_path.display()))?;
    let mut end = stem.len().min(190);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let stem = &stem[..end];
    let mut copy = 1_u64;
    loop {
        let suffix = if copy == 1 {
            String::new()
        } else {
            format!("-{copy}")
        };
        let filename = format!("{stem}_split-{job_id}{suffix}.srt");
        let path = output_dir.join(filename);
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                copy += 1;
                continue;
            }
            Err(error) => return Err(format!("Could not create {}: {error}", path.display())),
        };
        if let Err(error) = file.write_all(contents.as_bytes()) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(format!("Could not write {}: {error}", path.display()));
        }
        return Ok(path);
    }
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
    final_path: &Path,
    segment_count: i64,
    transcript: &str,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let mut conn = db::connect(app)?;
    let transaction = conn
        .transaction()
        .map_err(|err| format!("Could not complete job: {err}"))?;
    transaction
        .execute(
            "
            UPDATE jobs
            SET status = 'completed', output_path = ?1,
              segment_count = ?2, finished_at = ?3, updated_at = ?3
            WHERE id = ?4
            ",
            params![final_path.display().to_string(), segment_count, now, id],
        )
        .map_err(|err| format!("Could not complete job: {err}"))?;
    transaction
        .execute(
            "INSERT INTO job_transcripts (job_id, transcript) VALUES (?1, ?2)",
            params![id, transcript],
        )
        .map_err(|err| format!("Could not save the transcription: {err}"))?;
    transaction
        .commit()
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
        segment_count: row.get(8)?,
        max_words_per_caption: row.get(9)?,
        status: row.get(10)?,
        error_message: row.get(11)?,
        started_at: row.get(12)?,
        finished_at: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
        output_replaced: row.get(16)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_exports_keep_each_files_contents() -> Result<(), Box<dyn std::error::Error>> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
        let directory = std::env::temp_dir().join(format!(
            "saptac-export-test-{}-{}",
            std::process::id(),
            stamp.as_nanos()
        ));
        fs::create_dir(&directory)?;
        let input = Path::new("Intervju.mov");
        let result = (|| -> Result<_, Box<dyn std::error::Error>> {
            let first = save_unique_srt(input, &directory, 10, "Original")?;
            let second = save_unique_srt(input, &directory, 11, "New job")?;
            let retry = save_unique_srt(input, &directory, 10, "Existing filename")?;
            Ok((
                fs::read_to_string(first)?,
                fs::read_to_string(second)?,
                fs::read_to_string(retry)?,
            ))
        })();
        fs::remove_dir_all(directory)?;
        let (first, second, retry) = result?;
        assert_eq!(first, "Original");
        assert_eq!(second, "New job");
        assert_eq!(retry, "Existing filename");
        Ok(())
    }

    #[test]
    fn cancellation_and_saving_are_mutually_exclusive() {
        let stopped = JobControl::default();
        assert!(stopped.cancel());
        assert!(stopped.check().is_err());
        assert!(!stopped.transition(SAVING));

        let finishing = JobControl::default();
        assert!(finishing.transition(SAVING));
        assert!(!finishing.cancel());
        assert!(finishing.check().is_ok());
    }
}
