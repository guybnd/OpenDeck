---
id: AIDECK-14
title: 'F1: Allow / Deny / Always Allow keys for Claude Code permission prompts'
status: Done
priority: Low
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-11-30T06:08:04.849Z'
    comment: Created ticket.
    id: a-2026-11-30t06-08-04-849z
  - type: activity
    user: Agent
    date: '2026-11-30T07:23:37.286Z'
    comment: >-
      Updated title. Updated description. Updated implementation link. Linked
      under AIDECK-7.
    id: a-2026-11-30t07-23-37-286z
  - type: comment
    user: Agent
    comment: >-
      Merged in https://github.com/guybnd/OpenDeck/pull/11 (50dc72d). Tested on
      Guy's PC: plugin 0.3.0 loads, settings.json upgraded (PermissionRequest
      timeout 40, StopFailure/SubagentStart/SubagentStop added, backup written);
      a simulated PermissionRequest with no Allow/Deny keys returned {} in 36
      ms.
    date: '2026-11-30T07:23:45.741Z'
    completionComment: true
    id: c-2026-11-30t07-23-45-741z
  - type: status_change
    from: Backlog
    to: Done
    user: Agent
    date: '2026-11-30T07:23:45.741Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/11'
parentId: AIDECK-7
needsAction: null
---
> **TL;DR:** When a session waits on a permission prompt, Allow / Deny / Always Allow keys answer it from the deck (blocking PermissionRequest http hook, 40 s timeout). With no such keys on the deck the hook returns {} immediately.

Shipped in claude plugin 0.3, PR https://github.com/guybnd/OpenDeck/pull/11 (50dc72d).
Surface map: https://claude.ai/artifact/9x3CNSWnQkZ5eqYrcVWseZ
