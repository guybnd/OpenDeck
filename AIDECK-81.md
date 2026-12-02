---
id: AIDECK-81
title: 'Verify thread Resolve live (mod 0.2.0 PATCH threads/{root})'
status: Grooming
priority: Medium
effort: XS
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-01T17:05:39.378Z'
    comment: Created ticket.
    id: a-2026-12-01t17-05-39-378z
---
> **TL;DR:** Press Resolve on a cloud thread in the deck's project view once a Claude session running mod 0.2.0 is the projects leader, and check that the thread shows as resolved in the Claude app.

- The deck drops a `{"kind":"resolve"}` action. The mod sends `PATCH /v1/code/channels/{chan}/threads/{root}` with `{"resolved":true}`, the app's own `updateChannelThread` call, plus the app's `anthropic-beta: ccr-byoc-2025-07-29` and `anthropic-client-feature: ccr` headers.
- Not checked live at merge time: the leader session was still on cached mod 0.1.0, and the plugin was updated to 0.2.0 only after the merge, so a session restart is needed.
- Check `%LOCALAPPDATA%\aideck\projects\results\<id>.json` (ok/status). If it gets a 4xx, compare the request with the app's call (the app may add `device_signature`, which it does for decision choices).
- From PR #59 / #61 (AIDECK-80).
