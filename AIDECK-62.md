---
id: AIDECK-62
title: 'Deck notification settings (sound, volume, events, flash/strip/badge)'
status: Done
priority: None
effort: L
assignee: unassigned
tags:
  - feature
createdBy: Agent
updatedBy: Agent
history:
  - type: activity
    user: Agent
    date: '2026-12-01T04:44:13.857Z'
    comment: Created ticket.
    id: a-2026-12-01t04-44-13-857z
  - type: activity
    user: Agent
    date: '2026-12-01T04:44:32.244Z'
    comment: Updated implementation link.
    id: a-2026-12-01t04-44-32-244z
implementationLink: 'https://github.com/guybnd/OpenDeck/pull/38'
---
> **TL;DR:** Deck notifications are now settings, not all-or-nothing. Open them from the **Notifications** button in Mission Control, or use the new deck **Notifications** key (tap mutes/unmutes, hold cycles On / Needs you / Muted). Defaults: only what needs you notifies, the key flashes for 30 s, soft tick at 40%. Ships in claude plugin 0.15.3. Merged in PR #38 (squash 4fd743c).

## What shipped
- **Claude plugin 0.15.3** (`notify.rs`, `notify_key.rs`): settings in `%LOCALAPPDATA%\aideck\notify.json`.
  - Sound: tick, chime, low bell, Windows notify, your own .wav, or off. Plus volume.
  - Per-event show/sound: session needs you, session finished, project needs you, project done, project other, and Claude's deck messages.
  - Per-project mutes.
  - Style: flash key, strip or badge.
  - Duration: from 10 s up to "until you look".
  - Quiet while the Claude app is in front.
  - Mode: on, needs you, or muted.
- Flash and badge are drawn over existing key images. They clear when the session moves on or the reply is read.
- `deck_notify` follows the settings. New endpoints: `GET /claude/notify`, plus `notify_set`, `notify_test` and `notify_mode` actions.
- **App:** `NotifySettings.svelte` + `$lib/fork/notifySettings.ts`, proxied via `fork_notify` / `fork_feed_act`.

## Checks
`dev.ps1 -Test` passed on GUY-PC after main was merged in (cca953f). The only failure is `deno check`, which fails on main too.
