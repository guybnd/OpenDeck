---
id: AIDECK-32
title: Needs-you menu page (Who Needs Me opens an AI Dock Menu profile)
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
    date: '2026-11-30T09:33:53.854Z'
    comment: Created ticket.
    id: a-2026-11-30t09-33-53-854z
  - type: activity
    user: Agent
    date: '2026-11-30T09:33:53.854Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t09-33-53-854z
  - type: comment
    user: Agent
    comment: >-
      Merged in https://github.com/guybnd/OpenDeck/pull/21 (ea66b37). Tested on
      Guy's PC: -Test green (core 11 incl. deck_menu, claude plugin 51), plugin
      0.10.0 with 26 actions installed. The menu profile gets built on Guy's
      first Who Needs Me press (not simulated).
    date: '2026-11-30T09:34:09.791Z'
    completionComment: true
    id: c-2026-11-30t09-34-09-791z
  - type: status_change
    from: Backlog
    to: Done
    user: Agent
    date: '2026-11-30T09:34:09.791Z'
needsAction: null
---
> **TL;DR:** Who Needs Me switches the deck to an "AI Dock Menu" profile listing the sessions that need Guy, with Back / Previous Page / Next Page keys and a page knob. Claude plugin 0.10. Merged in https://github.com/guybnd/OpenDeck/pull/21 (ea66b37).

- Core: `src-tauri/src/fork/deck_menu.rs` builds the menu profile on the first switch; a small `// fork:` edit lets the Claude plugin call switchProfile.
- New actions: Menu: Session, Menu: Back, Menu: Previous Page, Menu: Next Page, Menu: Page Knob (26 actions in all).
