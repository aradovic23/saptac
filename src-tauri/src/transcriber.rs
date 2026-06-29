use crate::progress;
use crate::srt;
use serde::Serialize;
use std::path::Path;
use tauri::{AppHandle, Emitter};
use whisper_rs::{
    FullParams, SamplingStrategy, SegmentCallbackData, WhisperContext, WhisperContextParameters,
};

#[derive(Clone, Serialize)]
struct TranscriptEvent {
    start_seconds: f32,
    end_seconds: f32,
    text: String,
}

pub fn transcribe_wav(
    app: &AppHandle,
    wav_path: &Path,
    model_path: &Path,
    language_code: &str,
) -> Result<Vec<srt::Segment>, String> {
    let samples = read_wav_samples(wav_path)?;
    if samples.is_empty() {
        return Err("The prepared audio file was empty.".to_string());
    }

    let model_path = model_path
        .to_str()
        .ok_or_else(|| format!("This model path could not be read: {}", model_path.display()))?;
    let ctx = WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
        .map_err(|err| format!("We couldn't load the speech model: {err}"))?;
    let mut state = ctx
        .create_state()
        .map_err(|err| format!("We couldn't start transcription: {err}"))?;
    let params = build_params(app, language_code);

    state
        .full(params, &samples)
        .map_err(|err| format!("We couldn't finish transcription: {err}"))?;

    let mut segments = Vec::new();
    for segment in state.as_iter() {
        let text = segment
            .to_str_lossy()
            .map_err(|err| format!("We couldn't read part of the transcript: {err}"))?
            .trim()
            .to_string();
        if text.is_empty() {
            continue;
        }

        let start_seconds = centiseconds_to_seconds(segment.start_timestamp());
        let end_seconds = centiseconds_to_seconds(segment.end_timestamp());
        segments.push(srt::Segment {
            start_seconds,
            end_seconds,
            text,
            tokens: best_effort_tokens(&segment),
        });
    }

    if segments.is_empty() {
        Err("No speech was turned into subtitles.".to_string())
    } else {
        Ok(segments)
    }
}

fn build_params<'a>(app: &AppHandle, language_code: &'a str) -> FullParams<'a, 'static> {
    let mut params = FullParams::new(SamplingStrategy::BeamSearch {
        beam_size: 5,
        patience: 1.0,
    });
    params.set_n_threads(
        std::thread::available_parallelism()
            .map(|value| value.get().min(8) as i32)
            .unwrap_or(4),
    );
    params.set_translate(false);
    params.set_no_context(true);
    params.set_single_segment(false);
    params.set_print_progress(false);
    params.set_print_special(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_token_timestamps(true);
    params.set_language((language_code != "auto").then_some(language_code));

    let progress_app = app.clone();
    params.set_progress_callback_safe(move |percent: i32| {
        progress::emit(
            &progress_app,
            "transcribe",
            format!("Turning speech into text ({percent}%)"),
            Some(percent as f32),
        );
    });

    let transcript_app = app.clone();
    params.set_segment_callback_safe_lossy(move |segment: SegmentCallbackData| {
        let start_seconds = centiseconds_to_seconds(segment.start_timestamp);
        let end_seconds = centiseconds_to_seconds(segment.end_timestamp);
        let text = segment.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let _ = transcript_app.emit(
            "saptac://transcript",
            TranscriptEvent {
                start_seconds,
                end_seconds,
                text,
            },
        );
    });

    params
}

fn best_effort_tokens(segment: &whisper_rs::WhisperSegment<'_>) -> Vec<srt::Token> {
    let token_count = usize::try_from(segment.n_tokens()).unwrap_or(0);
    let mut tokens = Vec::with_capacity(token_count);

    for index in 0..token_count {
        let Some(token) = segment.get_token(index as i32) else {
            continue;
        };
        let Ok(text) = token.to_str_lossy() else {
            continue;
        };
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        let data = token.token_data();
        tokens.push(srt::Token {
            start_seconds: centiseconds_to_seconds(data.t0),
            end_seconds: centiseconds_to_seconds(data.t1),
            text,
        });
    }

    tokens
}

fn read_wav_samples(path: &Path) -> Result<Vec<f32>, String> {
    let mut reader = hound::WavReader::open(path)
        .map_err(|err| format!("We couldn't open the prepared audio file {}: {err}", path.display()))?;
    let spec = reader.spec();

    if spec.channels != 1 || spec.sample_rate != 16_000 {
        return Err(format!(
            "The prepared audio has the wrong format: {} channels at {} Hz",
            spec.channels, spec.sample_rate
        ));
    }

    match spec.sample_format {
        hound::SampleFormat::Int => match spec.bits_per_sample {
            16 => reader
                .samples::<i16>()
                .map(|sample| {
                    sample
                        .map(|value| value as f32 / i16::MAX as f32)
                        .map_err(|err| format!("We couldn't read the prepared audio: {err}"))
                })
                .collect(),
            24 | 32 => reader
                .samples::<i32>()
                .map(|sample| {
                    sample
                        .map(|value| value as f32 / i32::MAX as f32)
                        .map_err(|err| format!("We couldn't read the prepared audio: {err}"))
                })
                .collect(),
            bits => Err(format!("This audio bit depth is not supported: {bits}")),
        },
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .map(|sample| sample.map_err(|err| format!("We couldn't read the prepared audio: {err}")))
            .collect(),
    }
}

fn centiseconds_to_seconds(value: i64) -> f32 {
    if value < 0 {
        0.0
    } else {
        value as f32 / 100.0
    }
}
