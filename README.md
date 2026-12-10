# Saptac

Tiny macOS Tauri app for creating short Serbian Latin `.srt` subtitles from video/audio files.

## What it does

- Uses `whisper-rs` directly from the Rust/Tauri backend.
- Downloads GGML Whisper models into the app support directory.
- Prepares local media with macOS `afconvert`, then transcribes it locally.
- Keeps a video’s initial audio delay in the generated subtitle timestamps.
- Defaults to Serbian (`sr`) and Latin output.
- Converts Serbian Cyrillic text to Latin during SRT post-processing.
- Splits captions into short word chunks for TikTok-style subtitles.
- Stores previous jobs in SQLite.

## Local development

This project needs Node, Rust/Cargo, and CMake.
The desktop interface lives in `src-tauri/src/native_window.m`. It uses AppKit;
the desktop build does not load a webview.

```bash
npm install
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

On macOS 27, use Rust 1.98 or newer for release builds. With Rust 1.97, run
the build with `CARGO_PROFILE_RELEASE_STRIP=none` and
`CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_STRIP=none` to avoid the Mach-O
alignment issue in stripped build-time libraries.

The built app will be here:

```text
src-tauri/target/release/bundle/macos/Saptac.app
```

## Make a release zip

The simplest release asset is a zipped `.app` bundle:

```bash
codesign --verify --deep --strict src-tauri/target/release/bundle/macos/Saptac.app
ditto -c -k --keepParent \
  src-tauri/target/release/bundle/macos/Saptac.app \
  Saptac-v0.2.1-aarch64.zip
```

This creates a file you can upload to GitHub Releases and download on another Apple Silicon Mac.

## Publish a GitHub release

Push the commit used to build the zip, then create a draft targeting that commit:

```bash
gh release create v0.2.1 \
  Saptac-v0.2.1-aarch64.zip \
  --draft --target "$(git rev-parse HEAD)" \
  --title "Saptac v0.2.1" \
  --notes "Apple Silicon macOS build."
```

If you need to update the release later, build a new zip and upload it:

```bash
gh release upload v0.2.1 Saptac-v0.2.1-aarch64.zip --clobber
```

## Install on another Mac

1. Sign in to GitHub with an account that has access to the private repo.
2. Open the repo's Releases page.
3. Download `Saptac-v0.2.1-aarch64.zip`.
4. Unzip it.
5. Move `Saptac.app` to `/Applications`.
6. Open `Saptac.app`. If macOS blocks the first launch, go to **System Settings → Privacy & Security → Open Anyway**.

Notes:

- This build is for Apple Silicon (`aarch64`) and requires macOS 26 or later.
- The desktop UI is built entirely in AppKit, using Apple's system controls and appearance.
- The app is ad-hoc signed and is not notarized, so macOS may warn before first launch.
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
To switch models, open **Subtitle Options** and select a different **Speech model**.

Default selection:

```text
Whisper: large-v3-turbo-q8_0
```

Three optional Serbian models from Sagicc are available in the same menu:

| Model | First-use download |
| --- | --- |
| [Serbian Large v3 (Sagicc)](https://huggingface.co/Sagicc/Whisper.cpp) | 3.1 GB, ready to use |
| [Serbian Large v3 (CMB)](https://huggingface.co/Sagicc/whisper-large-v3-sr-cmb) | 6.2 GB, prepared locally; allow about 8 GB of free space |
| [Serbian Medium (FLEURS)](https://huggingface.co/Sagicc/whisper-medium-sr-fleurs) | 3.1 GB, prepared locally; allow about 5 GB of free space |

Choose one and start a job to download it. Saptac keeps the resulting model for later jobs.

## Transcription flow

For CapCut, drop the video into Saptac and choose **Create subtitles**. If the
CapCut timeline has cuts, speed changes, or an intro, export that edit first
and use the exported video. Drag the resulting SRT from Saptac, or use
**Show in Finder** and import it via **Captions → Add Captions** in CapCut.
Align the imported captions to the start of the exported timeline.

```text
input media
  -> afconvert (mono 16 kHz WAV)
  -> whisper-rs
  -> plain transcription and SRT preview after completion
  -> best-effort token timings
  -> Serbian Cyrillic-to-Latin normalization
  -> saves a separate *_split-<job-id>.srt for each job
```

No Python, uv, Homebrew, or terminal setup is required for the packaged app runtime. Homebrew/CMake is only needed to build the app from source.
