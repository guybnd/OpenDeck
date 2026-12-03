---
id: AIDECK-92
title: >-
  Push-to-talk dead: NVIDIA Broadcast lost its mic source and relays zeros —
  fall back to a live mic
status: In Progress
priority: High
effort: S
assignee: unassigned
tags:
  - bug
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-03T11:53:39.731Z'
    comment: Created ticket.
---
> **TL;DR:** NVIDIA Broadcast switched its source from the Maono Fairy to a silent USB device at 15:05 and never switched back, so every press recorded digital zeros. The plugin now switches to a live mic after an all-zero press. Guy should also set Broadcast's mic back to the Maono.

## Evidence
- whisper log 11:21Z and 11:45Z: `peak -inf dBFS`, and still zeros right after the mic was reopened.
- Broadcast err log at 15:05: `Could not find device with specified name : Microphone (Maono Fairy)`. The info log at 22:46 shows the selected endpoint is "Microphone (USB Audio Device)".
- ffmpeg 3 s captures: Broadcast -91 dB and USB Audio Device -91 dB (both zeros); Maono Fairy room noise with peaks at -39 dB.

## Fix (whisper 0.6.11)
- After an all-zero press, try the other inputs (real mics first, 400 ms each) and use the first one with sound until the mic setting changes.
- Log the speech check on every press; create the recordings folder.
