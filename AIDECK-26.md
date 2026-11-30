---
id: AIDECK-26
title: 'F10: Deck MCP server (Claude can ping a question to the deck)'
status: Done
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
    date: '2026-11-30T07:23:52.902Z'
    comment: Created ticket.
    id: a-2026-11-30t07-23-52-902z
  - type: activity
    user: Agent
    date: '2026-11-30T07:23:52.902Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t07-23-52-902z
  - type: comment
    user: Agent
    comment: >-
      Plugin 0.9.0 (deck MCP server: deck_notify, deck_ask, Answer keys), head
      92dca74: testing on Guy's PC now.
    date: '2026-11-30T08:01:17.172Z'
    id: c-2026-11-30t08-01-17-172z
  - type: status_change
    from: Backlog
    to: In Progress
    user: Agent
    date: '2026-11-30T08:01:17.172Z'
  - type: comment
    user: Agent
    comment: >-
      Merged in https://github.com/guybnd/OpenDeck/pull/17 (a1931d5). Plugin
      0.9.0 tested on Guy's PC (47 plugin tests): /mcp initialize + tools/list
      (deck_notify, deck_ask) work, deck_notify shows on the deck, deck_ask
      errors fast with no Answer keys placed, Origin header gets 403, hooks
      still arrive. install-mcp not run (Guy presses Install).
    date: '2026-11-30T08:10:16.839Z'
    completionComment: true
    id: c-2026-11-30t08-10-16-839z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-11-30T08:10:16.839Z'
needsAction: null
---
> **TL;DR:** An MCP server in the plugin so Claude sessions can talk to the deck directly.

- Guy: Claude should be able to ping a question to the deck unprompted (not only in reply to a hook).
- Surface map: https://claude.ai/artifact/9x3CNSWnQkZ5eqYrcVWseZ
