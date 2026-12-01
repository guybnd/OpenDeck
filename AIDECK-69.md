---
id: AIDECK-69
title: >-
  Session keys open the project thread for Remote Control sessions; readable
  thread keys (claude 0.16.3)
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
    date: '2026-12-01T09:00:51.261Z'
    comment: Created ticket.
    id: a-2026-12-01t09-00-51-261z
  - type: activity
    user: Agent
    date: '2026-12-01T09:00:51.261Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-12-01t09-00-51-261z
  - type: activity
    user: Agent
    date: '2026-12-01T09:00:58.601Z'
    comment: Updated implementation link.
    id: a-2026-12-01t09-00-58-601z
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/48'
---
> **TL;DR:** Deck session keys for project threads running on this PC used to open the raw relay session. They now open the project thread (the thread id is read from the session's transcript), and the relay thread keys use big readable words.

Shipped in claude plugin 0.16.3, PR #48.

- A session file with `remoteControlSpawn.projectThreadChild = true` resolves its thread from the first 4 MB of the transcript. It prefers the `?thread=cmsg_…` link in the opening instructions (about 300 KB in) and falls back to `thread_id="cmsg_…"`. It only accepts a real id (24-character project part plus a message part). The `chan_` id is the first 24 characters of the `cmsg_` id.
- Verified on GUY-PC: the "Bring back mod ranges" session resolves to its Poetools thread (cmsg_01TFAVQEVFL8KKQ8fhVfpfJo…), and a project-spawned AI Dock session resolves to its thread. The first version, which looked only for `thread_id=` in the first 512 KB, missed both.
- Checks on the plugin: cargo fmt --check, clippy -D warnings and cargo test (133) passed.
