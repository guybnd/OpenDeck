---
id: AIDECK-76
title: Fix black deck keys after page switch
status: Todo
priority: None
effort: None
assignee: unassigned
tags: []
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-7
history:
  - type: activity
    user: Agent
    date: '2026-12-01T13:58:20.753Z'
    comment: Created as subtask of AIDECK-7.
---
> **TL;DR:** Deck keys stayed black on every page except AI Dock: HardwareLayout built key contexts with a non-reactive helper, so keys kept the first page's id and the backend dropped their images. Fixed by passing profile.id in the template (PR #53, merged).

Implementation: https://github.com/guybnd/OpenDeck/pull/53
