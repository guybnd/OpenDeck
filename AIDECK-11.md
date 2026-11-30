---
id: AIDECK-11
title: Press a session key to jump to that session in the Claude desktop app
status: Backlog
priority: High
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
    date: '2026-11-30T06:07:55.545Z'
    comment: Created as subtask of AIDECK-7.
---
> **TL;DR:** Pressing a session key brings the **Claude desktop app** to the front and opens that Claude Code session. Guy does not use a terminal, so no terminal focusing.

- Bring the Claude window forward (Win32 `SetForegroundWindow` with the usual foreground-lock workaround).
- Select the session: look for a deep link / URL scheme the app supports for a Code session id; fall back to just focusing the app if none exists.
- Research step first: what the desktop app exposes; record the finding in PLAN.md.
