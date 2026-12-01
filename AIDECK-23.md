---
id: AIDECK-23
title: Only one session runs dev.ps1 -Restart at a time
status: Backlog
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
    date: '2026-11-30T06:54:55.283Z'
    comment: Created ticket.
    id: a-2026-11-30t06-54-55-283z
---
> **TL;DR:** two agent sessions ran `dev.ps1 -Restart` a minute apart and killed each other's dev app. Add a guard so only one restart runs at a time.

## What happened (2026-11-30)
- 06:31Z: one session ran `-Restart` from worktree aideck-wt-claude; the app came up, the plugin listened on 47392.
- 06:32:37Z: another session ran `-Restart` from E:\Git\aideck. It stopped the first app (exit 0xffffffff, from Stop-Process), then its own launch crashed because Vite's watcher choked on `.flux-store\PR-497.md.tmp` (fixed since in PR #9: Vite ignores .flux/ and .flux-store/).
- End result: no dev app running until the first session restarted again.
- Side effect: `-Restart` leaves each old `-NoExit` PowerShell window open, with its working directory in the old checkout. That blocked `git worktree remove` (Directory not empty) until the window was closed.

## Ideas
- A lock file (e.g. `%TEMP%\aideck-dev-restart.lock` with PID, checkout and time); refuse or wait if a restart under ~2 min old holds it, and print who holds it.
- Print which checkout is currently running before stopping it, and require `-Force` to take over from another checkout.
- Close the old dev window (by its tracked PID) when restarting, so the old checkout isn't held open.
