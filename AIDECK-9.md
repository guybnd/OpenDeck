---
id: AIDECK-9
title: Claude Code hook receiver + safe hook installer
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
    date: '2026-11-30T06:07:51.026Z'
    comment: Created as subtask of AIDECK-7.
---
> **TL;DR:** Local endpoint (localhost only) that receives Claude Code hook events (`SessionStart`, `UserPromptSubmit`, `Notification`, `Stop`, …) and tracks live sessions; plus an installer that adds/removes our hooks in `%USERPROFILE%\.claude\settings.json` safely (backup first, idempotent, leaves other hooks alone).

- Must work for sessions run by the Claude desktop app (check it honours the same user settings.json hooks).
- Session id + cwd/title from the hook payload become the key identity.
