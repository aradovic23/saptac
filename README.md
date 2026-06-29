# Saptac

Tiny macOS Tauri app for creating short Serbian Latin `.srt` subtitles from video/audio files.

## What it does

- Uses `whisper-rs` directly from the Rust/Tauri backend.
- Downloads GGML Whisper models into the app support directory.
- Prepares local media with macOS `afconvert`, then transcribes it locally.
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

To run the desktop app in development:

```bash
npm install
npm run tauri dev
```

## Build the app bundle

Build a local macOS `.app` bundle:

```bash
npm run tauri build -- --bundles app
```

The built app will be here:

```text
src-tauri/target/release/bundle/macos/Saptac.app
```

## Make a release zip

The simplest release asset is a zipped `.app` bundle:

```bash
ditto -c -k --keepParent \
  src-tauri/target/release/bundle/macos/Saptac.app \
  Saptac-v0.1.1-aarch64.zip
```

This creates a file you can upload to GitHub Releases and download on another Apple Silicon Mac.

## Publish a GitHub release

Create a tag and upload the zip as a private GitHub release asset:

```bash
gh release create v0.1.1 \
  Saptac-v0.1.1-aarch64.zip \
  --title "Saptac v0.1.1" \
  --notes "Apple Silicon macOS build."
```

If you need to update the release later, build a new zip and upload it:

```bash
gh release upload v0.1.1 Saptac-v0.1.1-aarch64.zip --clobber
```

## Install on another Mac

1. Sign in to GitHub with an account that has access to the private repo.
2. Open the repo's Releases page.
3. Download `Saptac-v0.1.1-aarch64.zip`.
4. Unzip it.
5. Move `Saptac.app` to `/Applications`.
6. Right-click `Saptac.app` and choose `Open` the first time.

Notes:

- This build is for Apple Silicon (`aarch64`).
- The app is not code-signed or notarized yet, so macOS will warn before first launch.
- The other Mac will need internet access the first time a model is downloaded inside the app.

## App-managed data

On macOS, app data lives under:

```text
~/Library/Application Support/dev.aradovic.saptac/
  db.sqlite
  models/
    ggml-large-v3-turbo-q8_0.bin
  logs/
```

## Default model setup

The app downloads the selected Whisper model the first time you need it.

Default selection:

```text
Whisper: large-v3-turbo-q8_0
```

## Transcription flow

```text
input media
  -> afconvert (mono 16 kHz WAV)
  -> whisper-rs
  -> live transcript preview
  -> best-effort token timings
  -> Serbian Cyrillic-to-Latin normalization
  -> direct *_split.srt writer
```

No Python, uv, Homebrew, or terminal setup is required for the packaged app runtime. Homebrew/CMake is only needed to build the app from source.
