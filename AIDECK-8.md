---
id: AIDECK-8
title: 'AI Deck plugin scaffold, bundling and tests'
status: Backlog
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
    comment: Created as subtask of AIDECK-7.
---
> **TL;DR:** Create the bundled "AI Deck" plugin (OpenAction / Stream Deck SDK compatible) under `plugins/`, built and shipped as a builtin like the N3 plugin, with a test harness run by `dev.ps1 -Test`.

- Pick Rust or TS (match the akp03 build path if Rust).
- Builtin install on first run, no network.
- Tests for every module that follows.
