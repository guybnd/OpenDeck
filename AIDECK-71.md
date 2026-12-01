---
id: AIDECK-71
title: Main app crate recompiles on every warm -Test run (~1 min)
status: Grooming
priority: Low
effort: None
assignee: unassigned
tags:
  - bug
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-01T11:03:47.866Z'
    comment: Created ticket.
    id: a-2026-12-01t11-03-47-866z
---
> **TL;DR:** In worktree -Test runs (shared --target-dir %LOCALAPPDATA%\aideck\t\app), the opendeck crate rebuilds in both clippy (~40 s) and test (~40-80 s) even with nothing changed. Likely build.rs rerunning (it has no rerun-if-changed in debug, and src-tauri\target is no longer the cargo target dir so its writes may count as package changes). Check with cargo clippy -v twice; fix by emitting precise rerun-if-changed lines.

## Evidence (GUY-PC, 2026-12-01, speed-up test of PR #50)
Back-to-back warm runs, no other builds running, same worktree, no code changes:
- Run 2 `-Test`: `Compiling opendeck v2.14.3-aidock.1` in clippy (40.33 s) and test (1m 22s). Total 2:24.
- Run 3 `-Test -Whisper`: same crate rebuilt in clippy (45.18 s) and test (42.17 s). Total 1:42.
- Plugin crates (claude, whisper) were fresh in both: under 1 s each.

## Open
- Cause not confirmed. Run `cargo clippy -v` twice in a row with the shared target dir and read the "dirty"/fingerprint reason.
- Fix candidate: precise `cargo:rerun-if-changed` lines in `src-tauri/build.rs`.
