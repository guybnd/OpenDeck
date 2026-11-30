---
id: AIDECK-8
title: 'AI Deck plugin scaffold, bundling and tests'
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
    date: '2026-11-30T06:07:48.240Z'
    comment: Created ticket.
    id: a-2026-11-30t06-07-48-240z
  - type: activity
    user: Agent
    date: '2026-11-30T06:07:48.240Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t06-07-48-240z
  - type: comment
    user: Agent
    comment: >-
      Landed in https://github.com/guybnd/OpenDeck/pull/9 (3fc1081). Plugin
      builds as a builtin, ships with tests (22), dev.ps1 -Test runs its
      fmt/clippy/test.
    date: '2026-11-30T06:54:33.494Z'
    completionComment: true
    id: c-2026-11-30t06-54-33-494z
  - type: status_change
    from: Backlog
    to: Done
    user: Agent
    date: '2026-11-30T06:54:33.494Z'
needsAction: null
---
> **TL;DR:** Create the bundled "AI Deck" plugin (OpenAction / Stream Deck SDK compatible) under `plugins/`, built and shipped as a builtin like the N3 plugin, with a test harness run by `dev.ps1 -Test`.

- Pick Rust or TS (match the akp03 build path if Rust).
- Builtin install on first run, no network.
- Tests for every module that follows.
