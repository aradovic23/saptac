use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Clone, Serialize)]
pub struct ProgressEvent {
    pub phase: String,
    pub message: String,
    pub percent: Option<f32>,
}

pub fn emit(app: &AppHandle, phase: &str, message: impl Into<String>, percent: Option<f32>) {
    let _ = app.emit(
        "saptac://progress",
        ProgressEvent {
            phase: phase.to_string(),
            message: message.into(),
            percent,
        },
    );
}
