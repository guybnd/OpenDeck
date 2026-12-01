---
id: AIDECK-79
title: Idle restart dies with the session that ran ship.ps1
status: In Progress
priority: High
effort: S
assignee: unassigned
tags:
  - dev-loop
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-01T16:17:49.230Z'
    comment: Created ticket.
---
> **TL;DR:** The auto-restart after a merge was killed when the agent session that shipped ended, so the app stayed on the old build. Now launched outside the session's job (Win32_Process.Create). Also: RC sessions must start in E:\Git\aideck.

## Cause
- 2026-12-02 02:12: restart-when-idle.log stops at "Building before the swap", 3 s in; old exe already renamed to opendeck-old.exe; no error; no waiter left.
- Claude Code sessions run their shell in a Windows job object (IsProcessInJob = true); Start-Process children are in it and die when the session ends.

## Fix (PR #57)
- scripts/fork/detached.ps1 `Start-Detached` (Win32_Process.Create, Start-Process fallback), used by ship.ps1 (waiter) and dev.ps1 -Restart (dev app).
- scripts/fork/tests/detached_test.ps1 in -Test.
- CLAUDE.md / DEV.md: RC sessions start in E:\Git\aideck so the committed allow rules load.
