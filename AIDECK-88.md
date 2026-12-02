---
id: AIDECK-88
title: 'Deck usability pass: push-to-talk, deck pages, mic state'
status: In Progress
priority: High
effort: M
assignee: unassigned
tags: []
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-02T04:39:54.919Z'
    comment: Created ticket.
    id: a-2026-12-02t04-39-54-919z
  - type: activity
    user: claude-code@guy-pc
    date: '2026-12-02T04:39:56.318Z'
    comment: Claimed by claude-code@guy-pc
    id: a-2026-12-02t04-39-56-318z
  - type: status_change
    from: Todo
    to: In Progress
    user: claude-code@guy-pc
    date: '2026-12-02T04:39:56.318Z'
  - type: activity
    user: Agent
    date: '2026-12-02T04:51:05.173Z'
    comment: >-
      PR https://github.com/guybnd/OpenDeck/pull/65 shipping via ship.ps1. Pick
      page for 4 QoL choices (muted mic during talk, Media Previous, hold+turn
      page switching, update key):
      https://claude.ai/artifact/CYECT85conMnQtiNcVwKTX
    id: a-2026-12-02t04-51-05-173z
needsAction: null
claim:
  holder: claude-code@guy-pc
  claimedAt: '2026-12-02T04:39:56.318Z'
  expiresAt: '2026-12-02T05:09:56.318Z'
---
> **TL;DR:** Push-to-talk and the project drill-down broke because the dev app now starts outside the Claude app's MSIX sandbox, so it can't see files the sandbox wrote (whisper models, projects state). Fix that, log page key presses, add mic state to the talk live view, then a QoL pick page.

Found 2026-12-02:
- Since PR 57 (WMI launch), OpenDeck + plugins run outside the Claude MSIX package. Files written by packaged processes to %LOCALAPPDATA%\aideck land in %LOCALAPPDATA%\Packages\Claude_*\LocalCache\Local\aideck. Outside processes see only the real dir: no whisper models ("model large-v3-turbo not downloaded"), no projects/state.json from the aideck-projects mod.
- Page key presses don't log, so "does nothing" can't be diagnosed.
