---
id: AIDECK-76
title: Fix black deck keys after page switch
status: Done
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
    comment: Created ticket.
    id: a-2026-12-01t13-58-20-753z
  - type: activity
    user: Agent
    date: '2026-12-01T13:58:20.753Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-12-01t13-58-20-753z
  - type: activity
    user: Agent
    date: '2026-12-01T13:59:32.159Z'
    comment: Updated implementation link.
    id: a-2026-12-01t13-59-32-159z
  - type: comment
    user: Agent
    comment: >-
      Fixed in PR #53 (merged, 8aa62f0): HardwareLayout now passes profile.id in
      the template so key contexts follow page switches.
    date: '2026-12-01T13:59:33.113Z'
    completionComment: true
    id: c-2026-12-01t13-59-33-113z
  - type: status_change
    from: Todo
    to: Done
    user: Agent
    date: '2026-12-01T13:59:33.114Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/53'
needsAction: null
---
> **TL;DR:** Deck keys stayed black on every page except AI Dock: HardwareLayout built key contexts with a non-reactive helper, so keys kept the first page's id and the backend dropped their images. Fixed by passing profile.id in the template (PR #53, merged).

Implementation: https://github.com/guybnd/OpenDeck/pull/53
