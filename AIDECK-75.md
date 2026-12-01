---
id: AIDECK-75
title: 'Feed-only deck: drop relay fallback'
status: Done
priority: High
effort: S
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-7
history:
  - type: activity
    user: Agent
    date: '2026-12-01T13:55:11.766Z'
    comment: Created ticket.
    id: a-2026-12-01t13-55-11-766z
  - type: activity
    user: Agent
    date: '2026-12-01T13:55:11.766Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-12-01t13-55-11-766z
  - type: activity
    user: Agent
    date: '2026-12-01T13:55:15.615Z'
    comment: Updated implementation link.
    id: a-2026-12-01t13-55-15-615z
  - type: comment
    user: Agent
    comment: >-
      PR #52 squash-merged to main (3e32f6a) after dev.ps1 -Test passed. Deck
      restarted from main.
    date: '2026-12-01T13:55:16.496Z'
    completionComment: true
    id: c-2026-12-01t13-55-16-496z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-12-01T13:55:16.496Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/52'
needsAction: null
---
> **TL;DR:** The deck now reads project threads only from the aideck-projects mod feed (`%LOCALAPPDATA%\aideck\projects\state.json`). The cloud relay file and the Windows toast fallback are gone (Guy: "we need it to work without workarounds"). Claude plugin 0.18.1, PR #52.

- Removed the relay reader (`relay.txt` / `AIDECK_RELAY_FILE`) and the toast-notification fallback from the Claude plugin.
- On Guy's PC: `%LOCALAPPDATA%\aideck\relay.txt` and `E:\Git\.aidock\threads.json` deleted; the cloud relay thread stopped.
- Checks: `dev.ps1 -Test` passed (only the known upstream `deno check` failure).
