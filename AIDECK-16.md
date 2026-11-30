---
id: AIDECK-16
title: 'F9: Usage key (Claude usage / limit headroom)'
status: Done
priority: Low
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-11-30T06:08:07.563Z'
    comment: Created ticket.
    id: a-2026-11-30t06-08-07-563z
  - type: activity
    user: Agent
    date: '2026-11-30T07:23:41.414Z'
    comment: Updated title. Updated description. Linked under AIDECK-7.
    id: a-2026-11-30t07-23-41-414z
  - type: comment
    user: Agent
    comment: >-
      Researching the desktop app's plan-usage-history.json on Guy's PC as the
      data source for the usage key (read-only).
    date: '2026-11-30T07:49:14.917Z'
    id: c-2026-11-30t07-49-14-917z
  - type: status_change
    from: Backlog
    to: In Progress
    user: Agent
    date: '2026-11-30T07:49:14.917Z'
  - type: comment
    user: Agent
    comment: >-
      Merged in https://github.com/guybnd/OpenDeck/pull/16 (cfc1ff6). Plugin
      0.8.0 tested on Guy's PC (42 plugin tests); read from his real usage file
      it would show week 32%, 5h missing, 8d old (greyed as stale).
    date: '2026-11-30T08:01:16.086Z'
    completionComment: true
    id: c-2026-11-30t08-01-16-086z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-11-30T08:01:16.086Z'
parentId: AIDECK-7
needsAction: null
---
> **TL;DR:** Show current usage and limit headroom on a key. Phase 3. Prior art: alejandrosnz/claude-deck.

Surface map: https://claude.ai/artifact/9x3CNSWnQkZ5eqYrcVWseZ
