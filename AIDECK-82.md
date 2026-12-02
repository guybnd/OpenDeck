---
id: AIDECK-82
title: 'Deck pages: PC stats, Media, Windows + right-knob switcher'
status: In Progress
priority: Medium
effort: L
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-02T03:06:44.379Z'
    comment: Created ticket.
    id: a-2026-12-02t03-06-44-379z
subtasks:
  - AIDECK-83
  - AIDECK-84
  - AIDECK-85
  - AIDECK-86
  - AIDECK-87
---
> **TL;DR:** Three new non-Claude pages on the N3 (PC stats, Media, Windows) drawn on the AI Dock keys, and a right-knob page switcher (press = page mode, turn = swap page, auto-leave after 5 s).

Brief from the project thread (2026-12-02). Pages live in the Claude plugin's home rendering (`src/pages/`), so switching is instant (no profile reload). Each page's data provider is its own module and only polls while its page shows. No network calls.

Subtasks: one per page + the switcher.
