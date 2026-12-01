---
id: AIDECK-79
title: Idle restart dies with the session that ran ship.ps1
status: Done
priority: High
effort: S
assignee: unassigned
tags:
  - dev-loop
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-01T16:17:49.230Z'
    comment: Created ticket.
    id: a-2026-12-01t16-17-49-230z
  - type: activity
    user: Agent
    date: '2026-12-01T17:24:23.145Z'
    comment: Updated implementation link.
    id: a-2026-12-01t17-24-23-145z
  - type: comment
    user: Agent
    comment: >-
      Shipped and verified: the 04:23 idle restart built in 7 s and swapped. Dev
      app PID 73036 started 04:24:12 on main f277790. Four stacked causes, five
      PRs (all merged via ship.ps1):

      - #57: waiter and dev app launched via Win32_Process.Create (outside the
      session's job); RC sessions start in E:\Git\aideck.

      - #58: ship.ps1 loaded detached.ps1 after cleanup had deleted the
      worktree.

      - #60: the real silent killer. cargo stderr under EAP Stop + *> redirect
      threw a terminating error that never reached the log. Build via cmd /c
      2>&1; fatal errors are logged as FAILED.

      - #62: the waiter ran the dev.ps1 it loaded before pulling; it now hands
      off to the pulled copy.

      - #63: LNK1104. Cargo hard-links the exe from build\opendeck\<hash>\out,
      so the running image stayed locked; locked copies are now renamed aside.
    date: '2026-12-01T17:24:26.097Z'
    completionComment: true
    id: c-2026-12-01t17-24-26-097z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-12-01T17:24:26.097Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/63'
needsAction: null
---
> **TL;DR:** The auto-restart after a merge was killed when the agent session that shipped ended, so the app stayed on the old build. Now launched outside the session's job (Win32_Process.Create). Also: RC sessions must start in E:\Git\aideck.

## Cause
- 2026-12-02 02:12: restart-when-idle.log stops at "Building before the swap", 3 s in; old exe already renamed to opendeck-old.exe; no error; no waiter left.
- Claude Code sessions run their shell in a Windows job object (IsProcessInJob = true); Start-Process children are in it and die when the session ends.

## Fix (PR #57)
- scripts/fork/detached.ps1 `Start-Detached` (Win32_Process.Create, Start-Process fallback), used by ship.ps1 (waiter) and dev.ps1 -Restart (dev app).
- scripts/fork/tests/detached_test.ps1 in -Test.
- CLAUDE.md / DEV.md: RC sessions start in E:\Git\aideck so the committed allow rules load.
