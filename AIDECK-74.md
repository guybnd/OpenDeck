---
id: AIDECK-74
title: One-command cleanup script (cleanup.ps1)
status: Done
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
    date: '2026-12-01T13:38:36.434Z'
    comment: Created ticket.
    id: a-2026-12-01t13-38-36-434z
  - type: activity
    user: Agent
    date: '2026-12-01T13:39:09.374Z'
    comment: Updated implementation link.
    id: a-2026-12-01t13-39-09-374z
  - type: comment
    user: Agent
    comment: >-
      Shipped in https://github.com/guybnd/OpenDeck/pull/47 (merged). First live
      run on 2026-12-01 was clean and had no permission prompt. Known gap: the
      remote claude/* pass doesn't skip branches still checked out in a fresh
      kept worktree.
    date: '2026-12-01T13:39:13.379Z'
    completionComment: true
    id: c-2026-12-01t13-39-13-379z
  - type: status_change
    from: Grooming
    to: Done
    user: Agent
    date: '2026-12-01T13:39:13.380Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/47'
needsAction: null
---
> **TL;DR:** After merging, threads run `scripts\fork\cleanup.ps1`. It removes merged worktrees, merged branches (local and remote `claude/*`) and leftover folders without a permission prompt. It keeps unsaved, unmerged and fresh work.

- `-DryRun` prints what would be removed.
- "Merged" means a merged PR head, or changes already in origin/main and the branch untouched for over 12 h. Branches with open PRs are never removed.
- Shipped in https://github.com/guybnd/OpenDeck/pull/47.
- Known gap (seen 2026-12-01): the remote `claude/*` pass deletes a remote branch whose local copy is still checked out in a fresh kept worktree (claude/project-thread-f3rxcy). Harmless there, but the remote pass could skip branches checked out in kept worktrees.
