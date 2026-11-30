---
id: AIDECK-20
title: 'CI for releases: Windows build in GitHub Actions'
status: Backlog
priority: Low
effort: None
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-11-30T06:08:13.261Z'
    comment: Created ticket.
    id: a-2026-11-30t06-08-13-261z
  - type: activity
    user: Agent
    date: '2026-11-30T14:54:23.303Z'
    comment: Updated title.
    id: a-2026-11-30t14-54-23-303z
  - type: comment
    user: Agent
    comment: >-
      The first versioned release (v2.14.3-aidock.1, AIDECK-61) was built
      locally with scripts/fork/release.ps1. This ticket now covers moving that
      build to CI. Note: push-to-talk's CUDA build needs the CUDA toolkit on the
      runner, or use a CPU build (OPENDECK_WHISPER_CPU=1).
    date: '2026-11-30T14:54:24.291Z'
    selfAttested: true
    id: c-2026-11-30t14-54-24-291z
---
> **TL;DR:** For the first versioned release, build the Windows installer in GitHub Actions from this repo (start from `.github/workflows/publish.yml`), artifacts only, no auto-release. Until then: local builds only (no CI).
