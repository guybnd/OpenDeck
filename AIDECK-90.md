---
id: AIDECK-90
title: >-
  Push-to-talk records silence after audio devices change (kept-open mic goes
  stale)
status: In Progress
priority: High
effort: S
assignee: unassigned
tags:
  - bug
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-03T05:35:45.142Z'
    comment: Created ticket.
    id: a-2026-12-03t05-35-45-142z
  - type: activity
    user: Agent
    date: '2026-12-03T05:38:24.410Z'
    comment: >-
      PR https://github.com/guybnd/OpenDeck/pull/68 opened (whisper 0.6.9);
      -Quick green incl. new tests. Shipping with ship.ps1 -NoRestart (installed
      release is running; plugin update reaches it via next release/PTT plugin
      install).
    id: a-2026-12-03t05-38-24-410z
---
> **TL;DR:** PTT stopped working because the always-open mic stream went silent after Windows rebuilt the USB audio devices; the plugin kept transcribing pure silence and typed Whisper's "Thank you." hallucination. Fix: detect a silent recording, reopen the mic, and alert instead of typing.

## Diagnosis (2026-12-03)
- Running: installed AI Dock release (`%LOCALAPPDATA%\AI Dock\opendeck.exe`) + `aideck-whisper.exe` from `%APPDATA%\opendeck\plugins`. Plugin loads, CUDA model loads, transcription runs. Not a bundling/release issue (release.ps1 builds PTT as a separate .streamDeckPlugin and throws if skipped).
- Whisper log: mic opened once at 13:21Z Dec 2 on "Microphone (NVIDIA Broadcast)" and kept open (keep_mic). Recordings fine until 03:46Z. At 04:05Z Windows deleted/recreated the "USB Audio Device" mic+speaker endpoints (Kernel-PnP). From then recordings are `peak -inf dBFS` (exact zeros); Whisper returns 10 chars ("Thank you.") which got typed.
- Plugin never notices: the stream error callback only logs, and silent audio goes straight to Whisper.

## Fix
- Silent recording (peak below -80 dBFS) → don't transcribe; alert on the key; close and reopen the mic stream so the next press gets a fresh one.
- Stream error (device invalidated) → mark stream dead; next press reopens.
- Tests for the silence check.
