---
id: AIDECK-10
title: Session status on keys (working / waiting / done)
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
    date: '2026-11-30T06:07:54.508Z'
    comment: Created ticket.
    id: a-2026-11-30t06-07-54-508z
  - type: activity
    user: Agent
    date: '2026-11-30T06:07:54.508Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t06-07-54-508z
  - type: comment
    user: Agent
    comment: >-
      Landed in https://github.com/guybnd/OpenDeck/pull/9 (3fc1081).
      /claude/status shows real sessions with state; smoke session appeared as
      working and was removed on SessionEnd.
    date: '2026-11-30T06:54:44.983Z'
    completionComment: true
    id: c-2026-11-30t06-54-44-983z
  - type: status_change
    from: Backlog
    to: Done
    user: Agent
    date: '2026-11-30T06:54:44.983Z'
needsAction: null
---
> **TL;DR:** Each live Claude Code session gets an LCD key: blue = working, amber = waiting for you, green = done. Driven by the hook receiver.

- Session name/short title on the key image.
- More sessions than keys: page or scroll (see knob actions).
