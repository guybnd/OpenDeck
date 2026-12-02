---
id: AIDECK-84
title: 'Deck page: PC stats (GPU temp/load/VRAM/power, CPU, RAM)'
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
    date: '2026-12-02T03:06:49.595Z'
    comment: Created ticket.
    id: a-2026-12-02t03-06-49-595z
  - type: activity
    user: Agent
    date: '2026-12-02T03:06:49.595Z'
    comment: Created as subtask of AIDECK-82.
    id: a-2026-12-02t03-06-49-595z
  - type: activity
    user: Agent
    date: '2026-12-02T03:31:02.449Z'
    comment: Updated implementation link.
    id: a-2026-12-02t03-31-02-449z
  - type: comment
    user: Agent
    comment: >-
      Merged in PR #64: GPU temp ring (75/83 °C, red outline when hot), GPU load
      + sparkline, VRAM + bar, CPU + sparkline, RAM + bar, GPU power + bar vs
      limit. nvidia-smi -lms 1000 only while shown; press = Task Manager; big
      knob = 1m/10m/1h. Checked live on the 3090.
    date: '2026-12-02T03:31:04.021Z'
    completionComment: true
    id: c-2026-12-02t03-31-04-021z
  - type: status_change
    from: In Progress
    to: Done
    user: Agent
    date: '2026-12-02T03:31:04.021Z'
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/64'
needsAction: null
---
> **TL;DR:** Six keys: GPU temp ring, GPU load + sparkline, VRAM bar, CPU + sparkline, RAM bar, GPU power. nvidia-smi loop + Win32 CPU/RAM, only while shown. Press = Task Manager; big knob = sparkline window 1 min / 10 min / 1 h.
