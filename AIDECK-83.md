---
id: AIDECK-83
title: 'Right-knob page switcher (page mode, banner, auto-leave)'
status: Done
priority: None
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-82
history:
  - type: activity
    user: Agent
    date: '2026-12-02T03:06:47.817Z'
    comment: Created ticket.
    id: a-2026-12-02t03-06-47-817z
  - type: activity
    user: Agent
    date: '2026-12-02T03:06:47.817Z'
    comment: Created as subtask of AIDECK-82.
    id: a-2026-12-02t03-06-47-817z
  - type: activity
    user: Agent
    date: '2026-12-02T03:30:57.929Z'
    comment: Updated implementation link.
    id: a-2026-12-02t03-30-57-929z
  - type: comment
    user: Agent
    comment: >-
      Merged in PR #64 (claude 0.20.0) via ship.ps1. Right knob press = page
      mode, turn = AI Dock → PC stats → Media → Windows (wraps), ~1 s banner,
      press again or 5 s idle = leave. Left knob press = AI Dock. Prompts still
      take over. Speaker mute moved to holding the Media page's output key.
    date: '2026-12-02T03:30:59.347Z'
    completionComment: true
    id: c-2026-12-02t03-30-59-347z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-12-02T03:30:59.347Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/64'
needsAction: null
---
> **TL;DR:** Press right knob = page mode; turn = AI Dock → PC stats → Media → Windows (wraps) with a 1 s name banner on the top row; press again or 5 s idle = leave. Left knob press = back to AI Dock. Prompts/questions still take over.
