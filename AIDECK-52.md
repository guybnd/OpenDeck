---
id: AIDECK-52
title: Live usage from local JSONL logs
status: Done
priority: Medium
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-48
history:
  - type: activity
    user: Agent
    date: '2026-11-30T14:53:55.507Z'
    comment: Created ticket.
    id: a-2026-11-30t14-53-55-507z
  - type: activity
    user: Agent
    date: '2026-11-30T14:53:55.507Z'
    comment: Created as subtask of AIDECK-48.
    id: a-2026-11-30t14-53-55-507z
  - type: comment
    user: Agent
    comment: >-
      Live usage from Claude Code's local logs (claude plugin 0.14), PR
      https://github.com/guybnd/OpenDeck/pull/32 merged as 3ef70a9. Usage key:
      press cycles 5h block (API-price cost, tokens, time to reset) / today / 7
      days; plan % shown while fresh. JSON at GET 127.0.0.1:47392/claude/usage
      and `aideck-claude usage` for Mission Control. First read of ~1.4 GB logs
      ~2.5 s, then incremental every 20 s.
    date: '2026-12-01T00:31:38.629Z'
    completionComment: true
    id: c-2026-12-01t00-31-38-629z
  - type: status_change
    from: Grooming
    to: Done
    user: Agent
    date: '2026-12-01T00:31:38.629Z'
needsAction: null
---
> **TL;DR:** Live usage on the Usage key, computed from Claude Code's local JSONL session logs instead of the stale plan-usage-history.json. No network.
