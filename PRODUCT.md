# Saptac

<!-- impeccable:product-schema 1 -->

## Users and operating context

A personal family utility for Apple Silicon Macs running macOS 26 or later. The primary user edits Serbian-language videos in CapCut and needs Serbian Latin subtitles.

## Product purpose

Open or drop one video or audio file, transcribe it locally, then drag the finished SRT out or find it in Finder. The exported edit is the source when captions must match the CapCut timeline.

## Capabilities and constraints

Keep the existing Rust transcription engine, SQLite history, downloaded models, and media timing. Default to Serbian Latin and Turbo Q8. Keep the interface in English. Put model, caption, and destination controls behind options, with recent jobs one action away.

## Design commitment

Use Apple's macOS Human Interface Guidelines and AppKit controls for the whole desktop interface. Prioritize one active file and its output.
