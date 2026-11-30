---
id: AIDECK-31
title: >-
  Push-to-talk accuracy: low-pass, cleanup, beam search, coding prompt, turbo
  model
status: Done
priority: Medium
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
parentId: AIDECK-7
history:
  - type: activity
    user: Agent
    date: '2026-11-30T09:18:32.336Z'
    comment: Created ticket.
    id: a-2026-11-30t09-18-32-336z
  - type: activity
    user: Agent
    date: '2026-11-30T09:18:32.336Z'
    comment: Created as subtask of AIDECK-7.
    id: a-2026-11-30t09-18-32-336z
  - type: comment
    user: Agent
    comment: >-
      small.en is now the push-to-talk default (whisper 0.2.2,
      https://github.com/guybnd/OpenDeck/pull/21). Keys whose model wasn't
      picked by hand follow the default; Guy's existing key (empty settings)
      already reads as small.en.
    date: '2026-11-30T09:33:54.975Z'
    selfAttested: true
    id: c-2026-11-30t09-33-54-975z
  - type: comment
    user: Agent
    comment: >-
      PR #23 (whisper 0.3.0, https://github.com/guybnd/OpenDeck/pull/23) follows
      up on Guy's real recordings, which showed 3-9 s of latency, a quiet mic
      (about -41 dBFS RMS) and possibly clipped endings. It defaults to greedy
      decoding (--beam stays available in the CLI), adds a 300 ms tail after
      release, a 20x gain cap, a Mic picker, and device/level logging. Testing
      on Guy's PC now.
    date: '2026-11-30T10:03:39.868Z'
    selfAttested: true
    id: c-2026-11-30t10-03-39-868z
  - type: comment
    user: Agent
    comment: >-
      Merged: https://github.com/guybnd/OpenDeck/pull/23 (whisper 0.3, 8ea93f0):
      greedy by default, 300 ms tail, 20x gain cap, Mic picker, device/level
      logging, short Windows build dir (fixes MAX_PATH under .worktrees\).
      https://github.com/guybnd/OpenDeck/pull/24 (whisper 0.5, 386ca5e): CUDA
      build of whisper-rs when CUDA_PATH is set, CUDA runtime DLLs bundled;
      small.en stays the default. On Guy's 3 clips: about 1.6-2.0 s per clip on
      the RTX 3090 (each a fresh process) vs about 9 s on CPU. PC setup: CUDA
      toolkit 12.9.1 installed via winget (machine CUDA_PATH = C:\Program
      Files\NVIDIA GPU Computing Toolkit\CUDA\v12.9, display driver 617.42
      unchanged), plus CUDA's MSBuild integration copied into VS 2022 Build
      Tools BuildCustomizations (Guy ran it as admin).
    date: '2026-11-30T11:24:55.236Z'
    selfAttested: true
    id: c-2026-11-30t11-24-55-236z
  - type: comment
    user: Agent
    comment: 'Shipped in whisper 0.2-0.6 (PRs #23, #27); see AIDECK-60.'
    date: '2026-11-30T14:54:31.296Z'
    completionComment: true
    id: c-2026-11-30t14-54-31-296z
  - type: status_change
    from: Backlog
    to: Done
    user: Agent
    date: '2026-11-30T14:54:31.296Z'
needsAction: null
---
> **TL;DR:** Whisper 0.2 makes push-to-talk hear coding words better. Merged in https://github.com/guybnd/OpenDeck/pull/20 (e331a96); small.en becomes the default in whisper 0.2.1.

## What changed
- Anti-alias low-pass before 48→16 kHz, audio cleanup (DC offset, silence trim, capped gain).
- Beam search 5, an initial prompt with coding words, plus a per-key "Words" list.
- New model large-v3-turbo-q5_0. The last 5 recordings are kept as last.wav … last-4.wav.
- CLI `transcribe-wav <file> [model] [--legacy] [--words]` for A/B tests.

## Test on Guy's PC (i9-12900F, 8 threads, CPU only)
3 SAPI coding sentences, 48 kHz stereo with noise, 32 words in all. Word errors, new vs legacy:
- base.en: 3 vs 5, about 1 s per 5 s clip.
- small.en: 2 vs 6, about 3.3 s.
- turbo-q5_0: 2 vs 4, about 12.5 s, too slow for push-to-talk on this CPU.

Still open: run the same matrix on Guy's real recordings (last*.wav) once he has used Push to Talk.
