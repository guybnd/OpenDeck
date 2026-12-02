---
id: AIDECK-85
title: 'Deck page: Media (cover, track, play/pause, next, output, mic)'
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
    date: '2026-12-02T03:06:51.298Z'
    comment: Created ticket.
    id: a-2026-12-02t03-06-51-298z
  - type: activity
    user: Agent
    date: '2026-12-02T03:06:51.298Z'
    comment: Created as subtask of AIDECK-82.
    id: a-2026-12-02t03-06-51-298z
  - type: activity
    user: Agent
    date: '2026-12-02T03:31:04.679Z'
    comment: Updated implementation link.
    id: a-2026-12-02t03-31-04-679z
  - type: comment
    user: Agent
    comment: >-
      Merged in PR #64: cover, title/artist, play/pause ring + elapsed, Next,
      output (press = next default output via IPolicyConfig, hold = mute
      speakers), mic mute. Big knob = playing app's volume with % ring; press =
      play/pause. Reading checked live; output flip and app-volume change not
      exercised (would change Guy's audio).
    date: '2026-12-02T03:31:06.196Z'
    completionComment: true
    id: c-2026-12-02t03-31-06-196z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-12-02T03:31:06.196Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/64'
needsAction: null
---
> **TL;DR:** Album cover, track + artist, play/pause with progress ring, Next, output device (press flips default output), mic mute. Big knob = playing app's volume, press = play/pause. Windows media session + Core Audio.
