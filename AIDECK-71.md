---
id: AIDECK-71
title: Main app crate recompiles on every warm -Test run (~1 min)
status: Done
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
  - type: activity
    user: Agent
    date: '2026-12-01T15:12:18.073Z'
    comment: Updated implementation link.
    id: a-2026-12-01t15-12-18-073z
  - type: comment
    user: Agent
    comment: >-
      Fixed in #54 and #56. The cause was not build.rs: four things kept
      changing `target\plugins` or sharing units.

      1. Every worktree landed on the same opendeck and aideck-claude unit dirs
      in the shared target dir (cargo hashes workspace members relative to the
      workspace root). Fix: per-worktree codegen-units override (#54).

      2. The starter pack built with `cargo install` into a temp dir, so every
      run relinked a new exe into target\plugins. Clippy and test (separate
      build-script units) then reran each other's build script. Fix: warm build
      in its own target dir (#54).

      3. Push-to-talk relinked over other checkouts in the shared
      %LOCALAPPDATA%\aideck\t\w. Fix: per-checkout override (#54).

      4. Push-to-talk's nested cargo inherited the outer build-script env (ring
      reads CARGO_MANIFEST_DIR). Fix: build.ts strips it (#56).

      Measured in a fresh worktree off main: warm cargo clippy and cargo test
      take 2 s each (Fresh opendeck). Before, each took 35 to 90 s with "Dirty
      opendeck: target\plugins has changed".
    date: '2026-12-01T15:12:21.929Z'
    selfAttested: true
    id: c-2026-12-01t15-12-21-929z
  - type: comment
    user: Agent
    comment: 'Fixed in #54 and #56. Warm clippy and test now take 2 s each.'
    date: '2026-12-01T15:12:22.668Z'
    completionComment: true
    id: c-2026-12-01t15-12-22-668z
  - type: status_change
    from: Grooming
    to: Done
    user: Agent
    date: '2026-12-01T15:12:22.668Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/54'
needsAction: null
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
