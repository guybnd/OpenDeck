---
id: AIDECK-91
title: 'Push-to-talk: never type Whisper filler ("Thank you") for noise-only presses'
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
    date: '2026-12-03T09:57:07.338Z'
    comment: Created ticket.
---
> **TL;DR:** Presses that catch only quiet/background noise still type "Thank you". Add a speech gate before Whisper, drop no-speech segments, and a filler blocklist for short/quiet audio; alert instead of typing.

Follow-up to AIDECK-90 (PR #68, which only caught pure digital silence).

## Plan
- Energy speech gate on 20 ms frames (absolute + relative to noise floor); skip Whisper with no speech.
- Drop segments with high no_speech_prob; temperature fallback off.
- Filler list ("thank you", "thanks for watching", "you", "bye", …) dropped unless the audio has clear, sustained speech.
- Nothing typed → key alert. Tests for gate and filter.
