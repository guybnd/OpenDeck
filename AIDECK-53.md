---
id: AIDECK-53
title: Layout export/import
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
    date: '2026-11-30T14:53:56.966Z'
    comment: Created ticket.
    id: a-2026-11-30t14-53-56-966z
  - type: activity
    user: Agent
    date: '2026-11-30T14:53:56.966Z'
    comment: Created as subtask of AIDECK-48.
    id: a-2026-11-30t14-53-56-966z
  - type: activity
    user: Agent
    date: '2026-12-01T00:15:20.898Z'
    comment: >-
      Built on branch claude/project-thread-9sc7og (PR
      https://github.com/guybnd/OpenDeck/pull/30, commit 2d51a3e). Ran dev.ps1
      -Test on GUY-PC in .worktrees\layout-share: **all local checks passed**.
      cargo fmt, clippy and test PASS (21 tests, including all 7
      fork::layout_share tests). Claude plugin, whisper plugin and plugin sync
      PASS. deno lint, deno test (fork: 20 passed, 4 of them layoutShare) and
      svelte-check (0 errors, 0 warnings) PASS. deno check fails as a known
      upstream issue (import.meta.glob in i18n.ts). No fixes needed and no
      commits pushed.
    id: a-2026-12-01t00-15-20-898z
  - type: status_change
    from: Grooming
    to: In Progress
    user: Agent
    date: '2026-12-01T00:15:21.399Z'
  - type: activity
    user: Agent
    date: '2026-12-01T00:16:07.228Z'
    comment: Updated implementation link.
    id: a-2026-12-01t00-16-07-228z
  - type: comment
    user: Agent
    comment: >-
      Merged in 34f1387: Export/Import buttons in Edit profiles; .aidock file
      with preview, replace/keep both, missing-plugin and deck-shape warnings
    date: '2026-12-01T00:16:08.131Z'
    completionComment: true
    id: c-2026-12-01t00-16-08-131z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-12-01T00:16:08.131Z'
needsAction: null
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/30'
---
> **TL;DR:** Export a deck layout (profiles, key settings) to a file and import it again.
