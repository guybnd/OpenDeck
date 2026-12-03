---
id: AIDECK-92
title: >-
  Push-to-talk dead: NVIDIA Broadcast lost its mic source and relays zeros —
  fall back to a live mic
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
    date: '2026-12-03T11:53:39.731Z'
    comment: Created ticket.
    id: a-2026-12-03t11-53-39-731z
  - type: comment
    user: Agent
    comment: >-
      Merged: PR #70 (66fa804), whisper 0.6.11. Hot-swapped into the installed
      AI Dock with --reload-plugin at 12:00Z, no app restart. Replayed two of
      Guy's saved speech recordings through the 0.6.11 build (transcribe-wav):
      both came back as the right text. This was a replay, not a live press. The
      plugin currently opens on NVIDIA Broadcast, so Guy's first press will
      still record zeros and alert; the plugin then switches to the Maono Fairy
      and the presses after that should work. The real fix on Guy's side: set
      NVIDIA Broadcast's microphone source back to the Maono Fairy.
    date: '2026-12-03T12:00:49.723Z'
    completionComment: true
    id: c-2026-12-03t12-00-49-723z
  - type: status_change
    from: In Progress
    to: Ready
    user: Agent
    date: '2026-12-03T12:00:49.723Z'
  - type: comment
    user: Agent
    comment: >-
      whisper 0.6.11 merged and live: after an all-zero press it switches to a
      live mic. Root cause was NVIDIA Broadcast's mic source, which Guy should
      set back to the Maono Fairy.
    completionComment: true
    date: '2026-12-03T12:00:52.266Z'
    id: c-2026-12-03t12-00-52-266z
  - type: status_change
    from: Ready
    to: Done
    user: Agent
    date: '2026-12-03T12:00:52.759Z'
needsAction: null
baselineCommit: da2337bb3eb063a33d40a69f668028a1f3f6a8eb
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/70'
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
> **TL;DR:** NVIDIA Broadcast switched its source from the Maono Fairy to a silent USB device at 15:05 and never switched back, so every press recorded digital zeros. The plugin now switches to a live mic after an all-zero press. Guy should also set Broadcast's mic back to the Maono.

## Evidence
- whisper log 11:21Z and 11:45Z: `peak -inf dBFS`, and still zeros right after the mic was reopened.
- Broadcast err log at 15:05: `Could not find device with specified name : Microphone (Maono Fairy)`. The info log at 22:46 shows the selected endpoint is "Microphone (USB Audio Device)".
- ffmpeg 3 s captures: Broadcast -91 dB and USB Audio Device -91 dB (both zeros); Maono Fairy room noise with peaks at -39 dB.

## Fix (whisper 0.6.11)
- After an all-zero press, try the other inputs (real mics first, 400 ms each) and use the first one with sound until the mic setting changes.
- Log the speech check on every press; create the recordings folder.
