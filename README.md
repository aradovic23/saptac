# Saptac

Tiny macOS Tauri app for creating short Serbian Latin `.srt` subtitles from video/audio files.

## What it does

- Uses the Rust Scribble transcription library instead of Python or `whisper-ctranslate2`.
- Downloads GGML Whisper/VAD models into the app support directory.
- Transcribes video/audio files directly from the Tauri backend.
- Defaults to Serbian (`sr`) and Latin output.
- Converts Serbian Cyrillic text to Latin during SRT post-processing.
- Splits captions into short word chunks for TikTok-style subtitles.
- Stores previous jobs in SQLite.

## Local development

This project needs Node, Rust/Cargo, and CMake.

```bash
npm install
npm run build
npm run tauri dev
```

CMake is required by `whisper-rs`/Scribble while building the native Whisper backend:

```bash
brew install cmake
```

## App-managed data

On macOS, app data lives under:

```text
~/Library/Application Support/dev.aradovic.saptac/
  db.sqlite
  models/
    ggml-large-v3-turbo-q8_0.bin
    ggml-silero-v6.2.0.bin
  logs/
```

## Default model setup

The setup card downloads:

```text
Whisper: large-v3-turbo-q8_0
VAD:     silero-v6.2.0
```

The VAD model is downloaded because Scribble expects a VAD model path during initialization. VAD is currently disabled during transcription in Saptac's first Scribble-backed version.

## Transcription flow

```text
input media
  -> Scribble / whisper-rs
  -> JSON segments and token timings
  -> Serbian Cyrillic-to-Latin normalization
  -> direct *_split.srt writer
```

No Python, uv, Homebrew, or terminal setup is required for the packaged app runtime. Homebrew/CMake is only needed to build the app from source.
