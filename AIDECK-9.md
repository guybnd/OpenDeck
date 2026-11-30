---
id: AIDECK-9
title: Claude Code hook receiver + safe hook installer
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
    date: '2026-11-30T06:07:51.026Z'
    comment: Created ticket.
    id: a-2026-11-30t06-07-51-026z
  - type: activity
    user: Agent
    date: '2026-11-30T06:07:51.026Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t06-07-51-026z
  - type: comment
    user: Agent
    comment: >-
      Landed in https://github.com/guybnd/OpenDeck/pull/9 (3fc1081). Hook
      receiver on 127.0.0.1:47392; install-hooks tested on Guy's settings.json:
      only the AI Dock http hook entries were added, with a backup. Real session
      events arrive.
    date: '2026-11-30T06:54:43.561Z'
    completionComment: true
    id: c-2026-11-30t06-54-43-561z
  - type: status_change
    from: Backlog
    to: Done
    user: Agent
    date: '2026-11-30T06:54:43.561Z'
needsAction: null
---
> **TL;DR:** Local endpoint (localhost only) that receives Claude Code hook events (`SessionStart`, `UserPromptSubmit`, `Notification`, `Stop`, …) and tracks live sessions; plus an installer that adds/removes our hooks in `%USERPROFILE%\.claude\settings.json` safely (backup first, idempotent, leaves other hooks alone).

- Must work for sessions run by the Claude desktop app (check it honours the same user settings.json hooks).
- Session id + cwd/title from the hook payload become the key identity.
