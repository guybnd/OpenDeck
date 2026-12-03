---
id: AIDECK-91
title: 'Push-to-talk: never type Whisper filler ("Thank you") for noise-only presses'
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
    date: '2026-12-03T09:57:07.338Z'
    comment: Created ticket.
    id: a-2026-12-03t09-57-07-338z
  - type: comment
    user: Agent
    comment: >-
      Merged: PR #69 (a7934c1), whisper 0.6.10, hot-swapped into the installed
      AI Dock with --reload-plugin at 10:06Z. No app restart.


      Thresholds: a speech frame (20 ms) is RMS above -35 dBFS, or above -50
      dBFS and 10 dB over the floor (the 20th-percentile frame). A press needs
      at least 200 ms of speech frames to reach Whisper. A filler transcript is
      typed only with at least 300 ms of speech and a frame above -35 dBFS.
      Checked on Guy's saved recordings: speech presses gave 3.4–6.7 s of speech
      frames with the loudest at -25 to -28 dBFS; the silent presses gave 0;
      NVIDIA Broadcast's floor is -65 to -109 dBFS.


      Also: segments with no_speech_prob > 0.7 are dropped, and temperature
      fallback is off.
    date: '2026-12-03T10:06:57.112Z'
    completionComment: true
    id: c-2026-12-03t10-06-57-112z
  - type: status_change
    from: In Progress
    to: Ready
    user: Agent
    date: '2026-12-03T10:06:57.112Z'
  - type: comment
    user: Agent
    comment: >-
      whisper 0.6.10 merged and live. Noise-only presses no longer reach
      Whisper, and Whisper's filler isn't typed unless speech was clearly heard.
      The key shows an alert instead.
    completionComment: true
    date: '2026-12-03T10:06:59.582Z'
    id: c-2026-12-03t10-06-59-582z
  - type: status_change
    from: Ready
    to: Done
    user: Agent
    date: '2026-12-03T10:06:59.953Z'
needsAction: null
baselineCommit: da2337bb3eb063a33d40a69f668028a1f3f6a8eb
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/69'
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
> **TL;DR:** Presses that catch only quiet/background noise still type "Thank you". Add a speech gate before Whisper, drop no-speech segments, and a filler blocklist for short/quiet audio; alert instead of typing.

Follow-up to AIDECK-90 (PR #68, which only caught pure digital silence).

## Plan
- Energy speech gate on 20 ms frames (absolute + relative to noise floor); skip Whisper with no speech.
- Drop segments with high no_speech_prob; temperature fallback off.
- Filler list ("thank you", "thanks for watching", "you", "bye", …) dropped unless the audio has clear, sustained speech.
- Nothing typed → key alert. Tests for gate and filter.
