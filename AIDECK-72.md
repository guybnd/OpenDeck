---
id: AIDECK-72
title: >-
  Live project threads + answer decision cards from the deck (aideck-projects
  mod, claude 0.17.0)
status: Done
priority: High
effort: M
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-7
history:
  - type: activity
    user: Agent
    date: '2026-12-01T13:23:51.522Z'
    comment: Created ticket.
    id: a-2026-12-01t13-23-51-522z
  - type: activity
    user: Agent
    date: '2026-12-01T13:23:51.522Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-12-01t13-23-51-522z
  - type: activity
    user: Agent
    date: '2026-12-01T13:24:05.742Z'
    comment: Updated implementation link.
    id: a-2026-12-01t13-24-05-742z
  - type: comment
    user: Agent
    comment: >-
      Merged in PR #51 (main b3e1494): aideck-projects mod + Claude plugin
      0.17.0. Main checkout fast-forwarded. Switching the mod on waits for Guy.
    date: '2026-12-01T13:24:11.470Z'
    completionComment: true
    id: c-2026-12-01t13-24-11-470z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-12-01T13:24:11.470Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/51'
needsAction: null
---
> **TL;DR:** A Claude Code mod (`mods/aideck-projects`) reads your Claude Code project threads with the session's own sign-in and writes them to `%LOCALAPPDATA%\aideck\projects\state.json`. The Claude plugin 0.17.0 shows them on the deck and can answer decision cards from it. Merged in PR #51. Not switched on yet.

## What shipped
- **Mod** `mods/aideck-projects`: one session polls (lock.json leader election); GETs `api.anthropic.com/v1/code/channels…` with `anthropic-version: 2023-06-01` + `x-organization-uuid`. Writes `state.json` v2 (projects, threads with title/status/working/unread/lastActivity/preview/decision). Answers `actions\*.json` (`kind: choose`) via `POST …/decisions/{card}/choose`, results in `results\<id>.json`. Validated, 7 plugin tests.
- **Claude plugin 0.17.0**: reads state.json when fresh (< 2 min) over the relay; "decide" on needs-you keys; decision options on the home row; failed results on the strip; `aideck-claude.exe threads` prints the feed line.

## Verified
- Read + answer probes 2026-12-01: a test decision card answered without a device signature (project not device-protected).
- Headless mod run: 11 projects, 40 threads; `threads` CLI shows "projects mod: … (live, used)".

## Limits
- Idle sections only return the first page (follow-up ticket).
- Device-protected projects may refuse unsigned answers.
- Enabling for desktop sessions: `claude plugin marketplace add E:\Git\aideck\mods` + `claude plugin install aideck-projects@aideck-mods` (waiting on Guy).
