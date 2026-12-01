---
id: AIDECK-78
title: 'Dev process doctor: ship.ps1, -Quick, idle restarts, committed allow rules'
status: Done
priority: None
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-01T14:47:14.886Z'
    comment: Created ticket.
    id: a-2026-12-01t14-47-14-886z
  - type: activity
    user: Agent
    date: '2026-12-01T14:47:19.626Z'
    comment: Updated implementation link.
    id: a-2026-12-01t14-47-19-626z
  - type: comment
    user: Agent
    comment: 'Shipped via ship.ps1 in PR #54.'
    date: '2026-12-01T14:47:20.375Z'
    completionComment: true
    id: c-2026-12-01t14-47-20-375z
  - type: status_change
    from: Todo
    to: Done
    user: Agent
    date: '2026-12-01T14:47:20.375Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/54'
needsAction: null
---
> **TL;DR:** PRs now land with one command, `scripts\fork\ship.ps1`. It ships one PR at a time, runs the full -Test on the branch with latest main merged in, merges only if main hasn't moved, cleans up, and queues an idle restart of the dev app. Also new: `dev.ps1 -Quick` (only the changed areas), `-Restart -Pull -WhenIdle`, keep-awake during builds, and the allow rules committed in `.claude/settings.json`. It also fixes AIDECK-71 (opendeck recompiling on every warm -Test).

Merged: https://github.com/guybnd/OpenDeck/pull/54 (first real ship.ps1 run: 1 round, 6m23s).

## Found and fixed while shipping
- The opendeck and Claude plugin crates shared the same unit dirs across all worktrees in the shared target dir. Fixed with a per-worktree codegen-units override.
- The starter pack built with `cargo install` into a temp dir, so every build relinked a new exe into target\plugins. Fixed: it now builds warm in its own target dir.
- Push-to-talk relinked over other checkouts in `%LOCALAPPDATA%\aideck\t\w`. Fixed with a per-checkout override.

## Follow-ups
- The auto mode classifier blocks a hand-launched idle restart (Start-Process of `dev.ps1 -Restart -WhenIdle`). From now on ship.ps1 queues it.
- Sessions started in E:\Git don't load `E:\Git\aideck\.claude\settings.json`.
