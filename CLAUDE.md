@AGENTS.md

# Fork context: Guy's AI control deck

This repo is **guybnd/OpenDeck**, a public fork of `nekename/OpenDeck`. AGENTS.md above is upstream's dev guide; this file adds the fork's purpose and rules. Where they conflict, this file wins.

Full plan, roadmap and research notes: `docs/fork/PLAN.md`. Read it at the start of any non-trivial task.

## Goal

An OpenDeck fork focused on **controlling AI tools (Claude Code first) from a hardware deck**. Useful for Guy first. Other users and devices are a "maybe later", so keep things modular but don't build for an audience yet. No marketing, no fancy README.

Three pillars:
1. **Zero setup.** One installer. Device support and AI integrations come bundled; no plugin hunting.
2. **Locked down.** No auto-update, no remote plugin catalogue by default, pinned deps, built from this repo by our own CI.
3. **AI integrations.** Claude Code session status on keys, jump to session, push-to-talk, knob actions. More AI apps later.

## Hardware (Guy's device)

- FHOOU-branded deck = **Mirabox N3EN**, USB **VID 6603 / PID 1003**.
- 6 LCD keys (3×2), 3 non-LCD round buttons, 3 knobs (1 large, 2 small; rotate + press).
- Works today with upstream OpenDeck + the `opendeck-akp03` device plugin (github.com/4ndv/opendeck-akp03, v0.11.0, built on the `mirajazz` crate). In OpenDeck it appears as a 3×3 keypad (row 3 = the round buttons) + 3 encoders.
- Known quirk: the deck sometimes fails to enumerate on Windows. v0.11.0 added a keep-alive for newer firmware. The vendor app (HotSpot "Stream Dock") has been uninstalled.
- The other VID 3710 devices on Guy's PC are his keyboard, not the deck.

## Platform

- **Windows first** (Guy's desktop also dual-boots CachyOS; Linux later).
- Give Guy Windows commands in **PowerShell** syntax, never cmd.

## Fork rules

- **Keep upstream mergeable.** Put fork code in new files/dirs where possible (e.g. `plugins/<our-plugin>`, `src-tauri/src/fork/`), and keep edits to upstream files small and commented `// fork:`. Sync upstream deliberately, never blindly.
- **Device support = modules.** The N3 is one bundled device plugin; adding another deck means adding another module, not touching core.
- **Supply chain:** pin exact versions, commit lockfiles, vendor third-party plugin source we bundle, and check licences before vendoring (OpenDeck is GPL; confirm `opendeck-akp03` and `mirajazz` licences).
- **No network calls by default** except what a feature needs. Upstream fetches remote catalogues in `src/components/PluginManager.svelte` and has an update check (`updatecheck` in `src-tauri/src/store/mod.rs`, env `OPENDECK_DISABLE_UPDATE_CHECK`). Default these off.
- Branch per task; PRs into `main` of this fork. Don't push to `nekename/OpenDeck`.
- **Worktrees live inside the checkout:** `E:\Git\aideck\.worktrees\<task>` (gitignored), never as siblings like `E:\Git\aideck-<task>`. Start sessions in `E:\Git\aideck` so they pick up the allow rules in `.claude\settings.local.json`. See `docs/fork/DEV.md`.
- **No CI until the first versioned release.** Build and test locally on every change (`powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Test`); no CI or cloud gates. Fork code ships with tests. Dev loop: `docs/fork/DEV.md`. To (re)start the dev app, always use `scripts\fork\dev.ps1 -Restart` from the checkout you want running; never Stop-Process OpenDeck by hand.
- **Always clean up after yourself:** after your PR merges, run `powershell -ExecutionPolicy Bypass -File scripts\fork\cleanup.ps1` from `E:\Git\aideck`. It removes merged worktrees and merged branches (local + remote `claude/*`) and is pre-approved; never delete folders or branches by hand (that needs Guy's OK every time). Stop stray dev processes you started via `dev.ps1`, not `Stop-Process`.
- **Claude merges its own PRs** once local checks pass; don't wait for Guy. Run things on his PC via Remote Control rather than handing him commands.
- **Event Horizon board is the source of truth for work** (project AIDECK). Agents with the `event-horizon` MCP tools (local sessions on Guy's PC; the server is localhost-only) pick up and update tickets per `.claude/rules/event-horizon.md`. Agents without them (cloud threads) never touch `.flux/` or the `flux-data` branch: they work from chat, raise decisions there with pick pages / a TL;DR, and end their final report with a **Board follow-ups** list (tickets to create/move, with PR links) so a PC session with board access applies them.
- Guy runs Claude Code in the **Claude desktop app**, not a terminal.

## Talking to Guy

- Upstream AGENTS.md's "caveman" style applies to code comments and commit messages if you like, **not** to replies to Guy. Replies: short, plain, no padding.
- End every message that needs his input with a clear **TL;DR / decisions** list at the bottom.
- When offering options or mockups, prefer a small page with a pick button per option and a comment box, so he doesn't retype choices.
- Notify him when blocked waiting on his input, if possible.
