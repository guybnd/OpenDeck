---
id: AIDECK-65
title: 'Deck: real per-thread states from the deck relay (claude 0.16.0)'
status: Done
priority: None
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
    date: '2026-12-01T06:08:54.108Z'
    comment: Created ticket.
    id: a-2026-12-01t06-08-54-108z
  - type: activity
    user: Agent
    date: '2026-12-01T06:08:54.108Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-12-01t06-08-54-108z
  - type: activity
    user: Agent
    date: '2026-12-01T06:08:57.687Z'
    comment: Updated implementation link.
    id: a-2026-12-01t06-08-57-687z
  - type: activity
    user: Agent
    date: '2026-12-01T06:08:58.884Z'
    comment: >-
      Recorded after merge: PR #44 is merged into main. Cleanup is still
      pending: the worktree .worktrees\deck-relay and the local and remote
      branches claude/project-thread-b8kgyr were not removed (the permission
      mode blocked it).
    id: a-2026-12-01t06-08-58-884z
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/44'
---
> **TL;DR:** A cloud "Run the deck relay" thread copies the project's thread states to `E:\Git\.aidock\threads.json`. The deck shows one key per thread with its real state, opens the exact thread, and marks a key stale after 45 min.

Shipped in claude plugin 0.16.0, PR #44 (branch `claude/project-thread-b8kgyr`, merged 2026-12-01).

- The relay path is personal config, not in the repo: `%LOCALAPPDATA%\aideck\relay.txt` holds one line, `E:\Git\.aidock\threads.json`.
- Verified on GUY-PC before merge: `dev.ps1 -Test` passed (apart from the known upstream `deno check` failure), and `aideck-claude.exe threads` read the relay with 22 threads and correct states (NeedsYou / Update / Done / working).
- The running app has not been restarted onto this build yet.
