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
- **Worktrees live inside the checkout:** `E:\Git\aideck\.worktrees\<task>` (gitignored), never as siblings like `E:\Git\aideck-<task>`. The allow rules are committed in `.claude/settings.json`, so every checkout and worktree has them (Guy approved, 2026-12-01); a new rule is a normal PR. See `docs/fork/DEV.md`.
- **No CI until the first versioned release.** Build and test locally on every change; no CI or cloud gates. Fork code ships with tests. While iterating use `dev.ps1 -Quick` (only changed areas); the full `dev.ps1 -Test` runs inside `ship.ps1`. Dev loop: `docs/fork/DEV.md`. To (re)start the dev app, always use `scripts\fork\dev.ps1 -Restart` from the checkout you want running; never Stop-Process OpenDeck by hand.
- **Always clean up after yourself:** `ship.ps1` runs `scripts\fork\cleanup.ps1` after the merge. It removes merged worktrees and merged branches (local + remote `claude/*`); never delete folders or branches by hand (that needs Guy's OK every time). Stop stray dev processes you started via `dev.ps1`, not `Stop-Process`.
- **Land every PR with `ship.ps1`, never `gh pr merge` or the merge API:** from the task worktree, `powershell -ExecutionPolicy Bypass -File scripts\fork\ship.ps1`. It merges one PR at a time, tests the branch with the latest main merged in, merges only if main hasn't moved, cleans up, and queues an idle restart. Merging straight after testing an older main is what broke main twice. Claude ships its own PRs without waiting for Guy.
- **Restarts are automatic:** `ship.ps1` queues `dev.ps1 -Restart -Pull -WhenIdle 2`. The main checkout fast-forwards, builds while the app keeps running, and swaps once Guy has been idle for 2 minutes (Guy approved, 2026-12-01). Don't ask Guy for restarts, and don't coordinate combined restarts between threads. Use `-NoRestart` for changes that don't touch the app.
- **Do the whole task in one session on Guy's PC.** A cloud thread starts one Remote Control session on GUY-PC (folder `E:\Git\aideck`, not `E:\Git`: project settings, including the committed allow rules, only load from the folder a session starts in, so a session in `E:\Git` gets cleanup and the other allowed scripts blocked) with the complete brief: create the worktree, implement, `-Quick` while iterating, open the PR, `ship.ps1`, then the board tickets (the event-horizon MCP works there). The cloud thread does design, pick pages and replies to Guy. Don't write code in the cloud and then relay test steps round by round: that ping-pong cost 6 rounds for one script. Cloud-only edits are fine for docs and other changes that need no build.
- **Ask Guy for his own words only when it's truly his call.** A PC session's safety check ignores relayed approvals, so every "type exactly X" costs Guy a hop. Prefer pre-approved scripts and committed allow rules, and batch anything that's left into one ask.
- **Event Horizon board is the source of truth for work** (project AIDECK). Agents with the `event-horizon` MCP tools (local sessions on Guy's PC; the server is localhost-only) pick up and update tickets per `.claude/rules/event-horizon.md`. Agents without them (cloud threads) never touch `.flux/` or the `flux-data` branch: they work from chat, raise decisions there with pick pages / a TL;DR, and end their final report with a **Board follow-ups** list (tickets to create/move, with PR links) and have their own PC session (see above) apply them before the thread ends.
- Guy runs Claude Code in the **Claude desktop app**, not a terminal.

## Talking to Guy

- Upstream AGENTS.md's "caveman" style applies to code comments and commit messages if you like, **not** to replies to Guy. Replies: short, plain, no padding.
- End every message that needs his input with a clear **TL;DR / decisions** list at the bottom.
- When offering options or mockups, prefer a small page with a pick button per option and a comment box, so he doesn't retype choices.
- Notify him when blocked waiting on his input, if possible.
