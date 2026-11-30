---
id: AIDECK-11
title: Press a session key to jump to that session in the Claude desktop app
status: Done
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
    comment: Created ticket.
    id: a-2026-11-30t06-07-55-545z
  - type: activity
    user: Agent
    date: '2026-11-30T06:07:55.545Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t06-07-55-545z
  - type: comment
    user: Agent
    comment: >-
      Landed in https://github.com/guybnd/OpenDeck/pull/9 (3fc1081). v1 only
      brings the Claude desktop app window forward. Opening the exact session
      (claude://code/continue?session=local_<id>) landed in the follow-up PR on
      branch claude/project-thread-uagqxr (b8166bb).
    date: '2026-11-30T06:54:46.632Z'
    completionComment: true
    id: c-2026-11-30t06-54-46-632z
  - type: status_change
    from: Backlog
    to: Done
    user: Agent
    date: '2026-11-30T06:54:46.632Z'
  - type: comment
    user: Agent
    comment: >-
      Opening the exact session (claude://code/continue?session=local_<id>)
      merged in https://github.com/guybnd/OpenDeck/pull/10 (9b6e1b8). Checked on
      Guy's PC: all 4 live hook session ids matched a local_*.json via
      cliSessionId.
    date: '2026-11-30T07:10:56.980Z'
    selfAttested: true
    id: c-2026-11-30t07-10-56-980z
needsAction: null
---
> **TL;DR:** Pressing a session key brings the **Claude desktop app** to the front and opens that Claude Code session. Guy does not use a terminal, so no terminal focusing.

- Bring the Claude window forward (Win32 `SetForegroundWindow` with the usual foreground-lock workaround).
- Select the session: look for a deep link / URL scheme the app supports for a Code session id; fall back to just focusing the app if none exists.
- Research step first: what the desktop app exposes; record the finding in PLAN.md.
