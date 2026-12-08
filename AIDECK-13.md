---
id: AIDECK-13
title: Push-to-talk on a round button
status: Done
priority: Medium
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-7
history:
  - type: activity
    user: Agent
    date: '2026-11-30T06:07:59.411Z'
    comment: Created ticket.
    id: a-2026-11-30t06-07-59-411z
  - type: activity
    user: Agent
    date: '2026-11-30T06:07:59.411Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t06-07-59-411z
  - type: comment
    user: Agent
    comment: >-
      Which push-to-talk engine? (A) Windows dictation (Win+H): simple, nothing
      bundled, audio goes to Microsoft's cloud. (B) Local Whisper:
      private/offline, needs a few-hundred-MB model download and more code.
    date: '2026-11-30T06:08:02.921Z'
    id: c-2026-11-30t06-08-02-921z
  - type: swimlane_change
    swimlane: require-input
    action: set
    user: Agent
    date: '2026-11-30T06:08:02.921Z'
    comment: >-
      Which push-to-talk engine? (A) Windows dictation (Win+H): simple, nothing
      bundled, audio goes to Microsoft's cloud. (B) Local Whisper:
      private/offline, needs a few-hundred-MB model download and more code.
  - type: comment
    user: Agent
    comment: >-
      Guy decided: local Whisper, shipped as an optional plugin for the app (not
      bundled by default).
    date: '2026-11-30T06:13:24.330Z'
    id: c-2026-11-30t06-13-24-330z
  - type: swimlane_change
    swimlane: require-input
    action: cleared
    user: Agent
    date: '2026-11-30T06:13:24.330Z'
    comment: >-
      Guy decided: local Whisper, shipped as an optional plugin for the app (not
      bundled by default).
  - type: activity
    user: Agent
    date: '2026-11-30T06:13:38.555Z'
    comment: Updated description.
    id: a-2026-11-30t06-13-38-555z
  - type: status_change
    from: Grooming
    to: Backlog
    user: Agent
    date: '2026-11-30T06:13:41.989Z'
  - type: comment
    user: Agent
    comment: >-
      This thread is on it now: branch claude/project-thread-uagqxr (bed5249)
      adds the push-to-talk plugin (local Whisper). Testing it on Guy's PC
      before merging.
    date: '2026-11-30T06:54:55.367Z'
    id: c-2026-11-30t06-54-55-367z
  - type: status_change
    from: Backlog
    to: In Progress
    user: Agent
    date: '2026-11-30T06:54:55.367Z'
  - type: comment
    user: Agent
    comment: >-
      Code merged in https://github.com/guybnd/OpenDeck/pull/10 (9b6e1b8).
      Windows build pending LLVM (libclang): without it the whisper plugin is
      skipped and not bundled. Next: install LLVM, run the whisper tests and
      transcription self-test.
    date: '2026-11-30T07:10:58.326Z'
    selfAttested: true
    id: c-2026-11-30t07-10-58-326z
  - type: comment
    user: Agent
    comment: >-
      Push-to-talk works on Guy's PC, but main needs two small code fixes before
      it builds cleanly.


      Works:

      - LLVM 23.1.6 is installed.

      - base.en downloaded, SHA-1 verified.

      - transcribe-wav gave exact text in about 1 s for 4-6 s clips.

      - Whisper plugin tests pass (11).

      - Plugin 0.1.0 is bundled and installed with the "Push to Talk" action;
      its process runs and the log is clean.


      Fails on main (a1931d5):

      1. Clang can't find system headers. bindgen fails with 'stdbool.h' not
      found, then 'stdio.h' not found, and falls back to the Linux bindings,
      which don't compile on Windows. A plain dev.ps1 -Test, or -Restart, now
      FAILS on main because build.rs builds the whisper plugin. Fix: build.ts
      and dev.ps1 should set BINDGEN_EXTRA_CLANG_ARGS to -I for LLVM's
      lib\clang\<ver>\include plus the MSVC and Windows SDK INCLUDE dirs (from
      vcvars64). I did this by hand to build and launch the app.

      2. Clippy (rustc 1.100): src\audio.rs:192 `.chunks_exact(2)` trips
      clippy::chunks_exact_to_as_chunks under -D warnings. Clippy suggests
      `as_chunks::<2>().0.iter()`.


      No code changed. Is a fix PR OK?
    date: '2026-11-30T08:37:17.721Z'
    id: c-2026-11-30t08-37-17-721z
  - type: swimlane_change
    swimlane: require-input
    action: set
    user: Agent
    date: '2026-11-30T08:37:17.721Z'
    comment: >-
      Push-to-talk works on Guy's PC, but main needs two small code fixes before
      it builds cleanly.


      Works:

      - LLVM 23.1.6 is installed.

      - base.en downloaded, SHA-1 verified.

      - transcribe-wav gave exact text in about 1 s for 4-6 s clips.

      - Whisper plugin tests pass (11).

      - Plugin 0.1.0 is bundled and installed with the "Push to Talk" action;
      its process runs and the log is clean.


      Fails on main (a1931d5):

      1. Clang can't find system headers. bindgen fails with 'stdbool.h' not
      found, then 'stdio.h' not found, and falls back to the Linux bindings,
      which don't compile on Windows. A plain dev.ps1 -Test, or -Restart, now
      FAILS on main because build.rs builds the whisper plugin. Fix: build.ts
      and dev.ps1 should set BINDGEN_EXTRA_CLANG_ARGS to -I for LLVM's
      lib\clang\<ver>\include plus the MSVC and Windows SDK INCLUDE dirs (from
      vcvars64). I did this by hand to build and launch the app.

      2. Clippy (rustc 1.100): src\audio.rs:192 `.chunks_exact(2)` trips
      clippy::chunks_exact_to_as_chunks under -D warnings. Clippy suggests
      `as_chunks::<2>().0.iter()`.


      No code changed. Is a fix PR OK?
  - type: comment
    user: Agent
    comment: >-
      Merged in https://github.com/guybnd/OpenDeck/pull/18 (97c29d7). With LLVM
      installed, a clean-environment dev.ps1 -Test passes with whisper steps
      running (11 tests). Whisper 0.1.1 is bundled with Push to Talk. base.en
      transcribed SAPI test clips exactly in ~1 s.
    date: '2026-11-30T08:59:53.863Z'
    completionComment: true
    id: c-2026-11-30t08-59-53-863z
  - type: swimlane_change
    swimlane: require-input
    action: cleared
    user: Agent
    date: '2026-11-30T08:59:53.863Z'
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-11-30T08:59:53.863Z'
swimlane: null
needsAction: null
subtasks:
  - AIDECK-93
---
> **TL;DR:** Hold a round button to dictate into the focused window (the Claude desktop app prompt) using **local Whisper**, shipped as an **optional plugin** for the app (not bundled by default).

- Decision (Guy, 2026-11-30): local Whisper, private and offline. The model (a few hundred MB) downloads only when the plugin is installed/enabled.
- Optional plugin keeps the default install small and network-free.
- Windows dictation (Win+H) rejected: audio goes to Microsoft's cloud.
