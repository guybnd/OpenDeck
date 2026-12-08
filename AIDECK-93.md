---
id: AIDECK-93
title: 'Whisper: free GPU after idle (PTT)'
status: In Progress
priority: None
effort: S
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-13
history:
  - type: activity
    user: Agent
    date: '2026-12-08T06:56:16.847Z'
    comment: Created as subtask of AIDECK-13.
---
> **TL;DR:** Push-to-talk kept the Whisper model loaded forever (~2 GB VRAM). It's now freed after a per-key idle timeout (default 10 min), and the next press reloads it while you talk.

## What (whisper 0.7.0, PR #71)
- Per-key setting "Free GPU memory after idle": Never / 2 / 5 / 10 / 30 / 60 min, default 10 (serde default, existing keys get 10). In the HTML inspector and the native panel.
- Several keys with different values: the key last pressed or edited sets the timeout.
- Background check every 30 s drops the model (`*CONTEXT = None`) once idle past the timeout. Never during a recording, model load or transcription (those hold the model lock / RECORDING).
- "Use" = any press, load or transcription (`transcribe::touch()`, for future external transcribe requests too).
- Key-down preload unchanged, so the reload hides behind speech.
- Log: `push-to-talk: unloaded <model> after N min idle`.
- `transcribe::should_unload(last_use, now, timeout, busy)` is pure and unit-tested with a fake clock.
