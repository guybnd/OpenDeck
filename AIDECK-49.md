---
id: AIDECK-49
title: Session feed + Mission Control window
status: Done
priority: High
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
    date: '2026-11-30T14:53:50.602Z'
    comment: Created ticket.
    id: a-2026-11-30t14-53-50-602z
  - type: activity
    user: Agent
    date: '2026-11-30T14:53:50.602Z'
    comment: Created as subtask of AIDECK-48.
    id: a-2026-11-30t14-53-50-602z
  - type: status_change
    from: Grooming
    to: In Progress
    user: Agent
    date: '2026-11-30T14:54:06.961Z'
  - type: comment
    user: Agent
    comment: >-
      Usage data is ready for Mission Control (AIDECK-52, PR
      https://github.com/guybnd/OpenDeck/pull/32, merged as 3ef70a9): GET
      127.0.0.1:47392/claude/usage returns block/today/week/plan JSON;
      `aideck-claude usage` prints the same. Fetch it from Rust, not the
      webview: the server 403s any request with an Origin header.
    date: '2026-12-01T00:31:29.350Z'
    selfAttested: true
    id: c-2026-12-01t00-31-29-350z
  - type: activity
    user: Agent
    date: '2026-12-01T05:31:39.299Z'
    comment: Updated implementation link.
    id: a-2026-12-01t05-31-39-299z
  - type: comment
    user: Agent
    comment: >-
      A (Mission Control) shipped in PR #31; merge fix PR #35
      (https://github.com/guybnd/OpenDeck/pull/35).
    date: '2026-12-01T05:31:46.251Z'
    completionComment: true
    id: c-2026-12-01t05-31-46-251z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-12-01T05:31:46.251Z'
needsAction: null
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/31'
---
> **TL;DR:** A session feed and a Mission Control main window showing every Claude session. In progress in the project thread "Build Mission Control main window".
