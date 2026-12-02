---
id: AIDECK-73
title: 'Projects mod: page idle sections (next_cursor)'
status: Grooming
priority: Low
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
    date: '2026-12-01T13:24:10.768Z'
    comment: Created ticket.
  - type: activity
    user: Agent
    date: '2026-12-01T13:24:10.768Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-12-01t13-24-10-768z
---
> **TL;DR:** The aideck-projects mod only gets the first page of each thread section, so idle threads are cut at about 5 per project. Follow each section's `next_cursor` so the deck sees them all.

## Context
- `GET /v1/code/channels/{chan}/threads?section_limit=25` returns `sections[]`; idle came back with `count: 10`, 5 rows and a `next_cursor`. `section_limit` above 25 returns 400.
- needs_input / failed / working came back complete in testing.

## Open questions
- Query param for paging one section (likely `?section=<status>&cursor=<next_cursor>` or similar): find it in the client bundle (`getChannelThreadList`, ion-dist.asar) and confirm with a read-only GET.
- Poll cost: page idle less often than the 10 s per-project cycle (e.g. every 60 s).

Code: `mods/aideck-projects/hooks/register.ts` (`pollProject`), `logic.ts` (`toThreads`). From AIDECK-72 / PR #51.
