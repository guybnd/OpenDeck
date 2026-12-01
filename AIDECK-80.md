---
id: AIDECK-80
title: >-
  Deck project view: left knob projects, sessions row, Chat / contextual /
  Resolve, prompt focus
status: Ready
priority: High
effort: L
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-01T16:29:35.575Z'
    comment: Created ticket.
    id: a-2026-12-01t16-29-35-575z
  - type: activity
    user: Agent
    date: '2026-12-01T16:49:48.803Z'
    comment: >-
      Merged in PR #59 (cb90334). It includes the addendum: a latest-ping key in
      the bottom-left slot and per-project icons. Follow-up PR #61 bumps the mod
      to 0.2.0, because Claude Code runs the mod from its version-keyed plugin
      cache, so the resolve action needs `claude plugin update` before it
      reaches the running copy. Prompt focus checked live: UI Automation check
      plus F6 fallback.
    id: a-2026-12-01t16-49-48-803z
  - type: comment
    user: Agent
    comment: >-
      Merged: PR #59 (cb90334) and PR #61 (529a911, mod 0.2.0, claude 0.19.1).
      The idle restart will put it on the deck.

      - Left knob: turning picks a project (1.5 s peek of the projects row);
      pressing goes back.

      - Project view: top row is the project's sessions (needs action first,
      then most recent), moved with the big knob. Bottom row is Chat/Folder (or
      the latest ping from another project), then Allow/Answer/Stop/Open, then
      Resolve.

      - Pressing a session key opens it in the app with the cursor in the prompt
      box. Verified live.

      - Project icons are added.

      - Thread Resolve goes through mod 0.2.0, but the live check is still
      pending (AIDECK-81).
    date: '2026-12-01T17:05:51.566Z'
    completionComment: true
    id: c-2026-12-01t17-05-51-566z
  - type: status_change
    from: In Progress
    to: Ready
    user: Agent
    date: '2026-12-01T17:05:51.567Z'
needsAction: null
---
> **TL;DR:** Turning the left small knob picks a project and fills the deck with it: top row = its sessions/threads (needs action first, then newest; big knob moves the frame), bottom row = Chat, a contextual key (Allow / Answer / Stop / Open) and Resolve. Pressing a session opens it in the Claude app with the cursor in the prompt box. Left knob press goes back.

Guy's words: "when i pick a project with the small left wheel it opens up 6 icons where the top row is scrolling through the sessions, it sorts by most recent that needs action and offers the bottom right icon a resolve button, and the other two maybe as contextual options. when i go into a session, it should default select into the type box so i can already chat or voice to text straight into it". Earlier: the first key in a project opens the project's main coordinator chat.

Branch: claude/project-view (worktree .worktrees/project-view). Builds on PR #49 (drill-down) and #46 (tile visuals).

- Left knob turn: next/prev project; projects row shows framed ~1.5 s, then the project view. Press: session -> project view -> overview.
- Bottom left: Chat (claude://code/project/&lt;chan&gt;) for cloud projects, Open folder for local repos.
- Bottom middle: Allow (permission pending; Always/Deny via the session key's takeover), Answer, Stop (working), Open.
- Bottom right: Resolve. Local: hidden until prompted again (persisted). Threads: projects mod action kind "resolve".
- Tests in nav.rs (ordering, scrolling, back, contextual key).
