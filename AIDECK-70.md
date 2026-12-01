---
id: AIDECK-70
title: Speed up local test builds
status: Done
priority: Medium
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-01T11:03:43.351Z'
    comment: Created ticket.
    id: a-2026-12-01t11-03-43-351z
  - type: activity
    user: Agent
    date: '2026-12-01T11:03:55.585Z'
    comment: Updated implementation link.
    id: a-2026-12-01t11-03-55-585z
  - type: comment
    user: Agent
    comment: >-
      Merged PR #50; tested on GUY-PC: cold 27:07, warm 2:24, -Whisper 1:42, all
      checks pass.
    date: '2026-12-01T11:03:58.831Z'
    completionComment: true
    id: c-2026-12-01t11-03-58-831z
  - type: status_change
    from: Grooming
    to: Done
    user: Agent
    date: '2026-12-01T11:03:58.832Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/50'
needsAction: null
---
> **TL;DR:** dev.ps1 -Test in a worktree went from 30+ min to ~2.5 min warm: shared cargo target dirs under %LOCALAPPDATA%\aideck\t (app, w), whisper checks only when its plugin changed (-Whisper forces), old per-worktree whisper folders pruned (~22 GB freed).

## What changed (PR #50)
- `scripts/fork/dev.ps1 -Test`: in a worktree, cargo uses the shared target dir `%LOCALAPPDATA%\aideck\t\app` (cargo locks it, so parallel runs take turns instead of cold-building at once).
- Push-to-talk (whisper) plugin fmt/clippy/test run only when `plugins/com.guybnd.aideck.whisper.sdPlugin` differs from origin/main; `-Whisper` forces them. They use the shared `%LOCALAPPDATA%\aideck\t\w`.
- whisper `build.ts` adopts the newest old per-checkout `t\<hash>` folder as the shared one and prunes the rest.

## Test on GUY-PC (2026-12-01, commit 14eda95)
| Run | Wall time |
|---|---|
| `-Test` cold (other threads building) | 27:07 |
| `-Test` warm | 2:24 |
| `-Test -Whisper` | 1:42 |

All runs: "All local checks passed" (deno check = known upstream failure). `%LOCALAPPDATA%\aideck\t`: 26 hash folders (~22 GB) → `app` 5.7 GB + `w` 1.8 GB.

Follow-up: opendeck crate still recompiles on every warm run (separate ticket).
