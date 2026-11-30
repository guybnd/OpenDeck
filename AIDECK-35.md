---
id: AIDECK-35
title: Project ping key via Windows notifications
status: Backlog
priority: Low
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
    date: '2026-11-30T09:46:10.601Z'
    comment: Created ticket.
    id: a-2026-11-30t09-46-10-601z
  - type: activity
    user: Agent
    date: '2026-11-30T09:46:10.601Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t09-46-10-601z
  - type: comment
    user: Agent
    comment: >-
      Guy confirmed this one. The target stays the Claude desktop app (its
      Windows notifications), not a separate client.
    date: '2026-11-30T10:00:46.156Z'
    selfAttested: true
    id: c-2026-11-30t10-00-46-156z
---
> **TL;DR:** A key that lights up when the Claude app shows a Windows notification (e.g. a project ping); pressing it opens claude.ai/code/projects/browse.

- Listen for the Claude desktop app's Windows notifications.
- Light the key when one arrives; clear it on press.
- Press opens https://claude.ai/code/projects/browse.
- See the project memory note "claude-projects-access".
