---
id: AIDECK-93
title: 'Whisper: free GPU after idle (PTT)'
status: Done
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
    comment: Created ticket.
    id: a-2026-12-08t06-56-16-847z
  - type: activity
    user: Agent
    date: '2026-12-08T06:56:16.847Z'
    comment: Created as subtask of AIDECK-13.
    id: a-2026-12-08t06-56-16-847z
  - type: comment
    user: Agent
    comment: >-
      Merged PR #71 (e327404) via ship.ps1, whisper 0.7.0. Full -Test passed.
      Model is freed after the per-key "Free GPU" idle timeout (default 10 min),
      never mid-recording, load or transcription. Measured load: large-v3-turbo
      on GPU in 3.6 s (one log sample).
    date: '2026-12-08T07:10:55.274Z'
    completionComment: true
    id: c-2026-12-08t07-10-55-274z
  - type: status_change
    from: In Progress
    to: Ready
    user: Agent
    date: '2026-12-08T07:10:55.274Z'
  - type: comment
    user: Agent
    comment: >-
      whisper 0.7.0 merged (PR #71, e327404): the Whisper model's GPU memory is
      freed after idle (default 10 min, per-key setting). Idle restart queued.
    completionComment: true
    date: '2026-12-08T07:10:58.696Z'
    id: c-2026-12-08t07-10-58-696z
  - type: status_change
    from: Ready
    to: Done
    user: Agent
    date: '2026-12-08T07:10:59.389Z'
needsAction: null
baselineCommit: 66fa804dd15984ad52f3a45370ea8f989aad45ed
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/71'
swimlane: null
diffSummary:
  - file: docs/fork/PLAN.md
    additions: 1
    deletions: 0
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/Cargo.lock
    additions: 1
    deletions: 1
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/Cargo.toml
    additions: 1
    deletions: 1
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/assets/manifest.json
    additions: 1
    deletions: 1
  - file: >-
      plugins/com.guybnd.aideck.whisper.sdPlugin/assets/propertyInspector/ptt.html
    additions: 15
    deletions: 1
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/src/main.rs
    additions: 37
    deletions: 0
  - file: plugins/com.guybnd.aideck.whisper.sdPlugin/src/transcribe.rs
    additions: 88
    deletions: 1
  - file: scripts/fork/tests/nativePanels_test.ts
    additions: 3
    deletions: 0
  - file: src/components/fork/NativeInspector.svelte
    additions: 9
    deletions: 1
  - file: src/lib/fork/nativePanels.ts
    additions: 6
    deletions: 0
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
