---
id: AIDECK-33
title: Three-slot knobs (turn left / press / turn right)
status: Done
priority: Medium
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
    date: '2026-11-30T09:40:44.504Z'
    comment: Created ticket.
    id: a-2026-11-30t09-40-44-504z
  - type: activity
    user: Agent
    date: '2026-11-30T09:40:44.504Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t09-40-44-504z
  - type: activity
    user: Agent
    date: '2026-11-30T09:40:51.018Z'
    comment: Updated implementation link.
    id: a-2026-11-30t09-40-51-018z
  - type: comment
    user: Agent
    comment: >-
      Merged in https://github.com/guybnd/OpenDeck/pull/19. Built into the dev
      app now running from main on Guy's PC (core tests pass).
    date: '2026-11-30T09:40:52.710Z'
    completionComment: true
    id: c-2026-11-30t09-40-52-710z
  - type: status_change
    from: Backlog
    to: Done
    user: Agent
    date: '2026-11-30T09:40:52.710Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/19'
needsAction: null
---
> **TL;DR:** Each knob gets three action slots in the editor: turn left, press, turn right. Merged in https://github.com/guybnd/OpenDeck/pull/19 (5378b6b).

- Core: `src-tauri/src/fork/knob.rs`, editor UI `src/components/fork/KnobSlots.svelte`, small `// fork:` edits in encoder events.
- Editor UI, not plugin actions: set it up on a knob slot in the editor.
