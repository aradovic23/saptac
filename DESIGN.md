---
name: Saptac
description: A native macOS utility for making Serbian subtitles.
typography:
  title:
    fontFamily: "macOS system font"
    fontSize: "22px"
    fontWeight: 600
  body:
    fontFamily: "macOS system font"
    fontSize: "13px"
  status:
    fontFamily: "macOS system font"
    fontSize: "12px"
spacing:
  controls: "8px"
  rows: "12px"
  group: "20px"
  window: "28px"
---

# Design System: Saptac

## Overview

**Creative North Star: "One file on the desk"**

A compact, single-window Mac utility. Follow [Apple’s Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines) and use AppKit directly. The window steps from intake to transcription to the SRT handoff. Secondary jobs belong in an options sheet or recent-jobs menu.

## Colors

Use the system window background, `labelColor`, and `secondaryLabelColor`. Tint the file panel system blue for intake and system green when the SRT is ready. Strengthen the blue tint during a drop and use `systemRedColor` for failed transcription. AppKit resolves these colors to the user's appearance.

## Typography

Use the system font for the window, controls, and status. Only the SRT preview uses the system monospaced font, so caption indexes and timestamps line up.

## Layout

The window uses 28-point side insets, 12 points between rows, and 8 points between adjacent controls. Keep Options and Recent Jobs in the header and the primary action at bottom right. Truncate long filenames in the middle.

## Elevation & Depth

AppKit owns window and sheet depth. A lightly tinted file panel identifies the drop target and the completed export.

## Components

- `NSButton` for actions, including the Return-key default action when opening a file or starting a job.
- `NSProgressIndicator` alongside a stable phase label and a Cancel action while working.
- `NSOpenPanel`, `NSPopUpButton`, and a sheet for file selection and settings.
- The full result panel can be dragged out or clicked to preview. The primary Preview button opens the same sheet; Show in Finder is a separate secondary action.
- A scrollable native preview sheet switches between plain transcription and raw SRT; it also opens from Recent Jobs.

## Do's and Don'ts

- Do show only the actions that make sense for the current file.
- Do use macOS semantic colors, controls, and SF Symbols.
- Don't put web UI or custom chrome back into the desktop window.
