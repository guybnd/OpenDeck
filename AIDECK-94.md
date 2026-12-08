---
id: AIDECK-94
title: Field Notes hub (bundle server as AI Dock plugin)
status: Grooming
priority: None
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-08T07:15:17.645Z'
    comment: Created ticket.
    id: a-2026-12-08t07-15-17-645z
subtasks:
  - AIDECK-95
  - AIDECK-96
---
> **TL;DR:** Bundle the Field Notes Node server as an AI Dock plugin, so notes from the phone (text, pictures, video) arrive on the PC and AI Dock sends each one to the right Claude project thread or Code session.

## Decided (Guy, 2026-12-08)
- The Field Notes Node server ships as an AI Dock plugin (no separate install).
- AI Dock routes each phone note into the right Claude thread or session.

## Open
- Delivery paths: see the spike subtask.
- Routing rules (which thread or session gets a note), the UI for choosing it, and auth for the phone link.
