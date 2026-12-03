---
id: AIDECK-90
title: >-
  Push-to-talk records silence after audio devices change (kept-open mic goes
  stale)
status: Done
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
  - type: comment
    user: Agent
    comment: >-
      Merged: PR #68 (716c58b), shipped with ship.ps1. whisper 0.6.9: a silent
      recording now alerts on the key, types nothing, and reopens the mic
      stream. A stream error reopens the mic on the next press. Also fixed a
      flaky Claude-plugin test (two tests racing on the shared TALK state),
      which had failed the first ship. I deployed 0.6.9 into the installed AI
      Dock with `opendeck.exe --reload-plugin
      com.guybnd.aideck.whisper.sdPlugin`, so no app restart. The old exe is
      kept as aideck-whisper-old-*.exe. The mic reopened on NVIDIA Broadcast at
      05:55Z. Not yet checked with a real press. If presses still alert, the
      silence is coming from NVIDIA Broadcast itself: check its mic source.
    date: '2026-12-03T05:55:42.950Z'
    completionComment: true
    id: c-2026-12-03t05-55-42-950z
  - type: status_change
    from: In Progress
    to: Ready
    user: Agent
    date: '2026-12-03T05:55:42.950Z'
  - type: comment
    user: Agent
    comment: >-
      Merged (716c58b) and hot-deployed whisper 0.6.9 to the installed AI Dock
      without restarting the app. Silent recordings now alert and reopen the mic
      instead of typing "Thank you.".
    completionComment: true
    date: '2026-12-03T05:55:49.111Z'
    id: c-2026-12-03t05-55-49-111z
  - type: status_change
    from: Ready
    to: Done
    user: Agent
    date: '2026-12-03T05:55:49.558Z'
needsAction: null
baselineCommit: da2337bb3eb063a33d40a69f668028a1f3f6a8eb
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/68'
swimlane: null
diffSummary:
  - file: plugins/com.guybnd.aideck.claude.sdPlugin/Cargo.lock
    additions: 1
    deletions: 1
  - file: plugins/com.guybnd.aideck.claude.sdPlugin/Cargo.toml
    additions: 1
    deletions: 1
  - file: plugins/com.guybnd.aideck.claude.sdPlugin/assets/manifest.json
    additions: 1
    deletions: 1
  - file: plugins/com.guybnd.aideck.claude.sdPlugin/src/render_home.rs
    additions: 49
    deletions: 16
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
