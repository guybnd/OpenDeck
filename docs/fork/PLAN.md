# Fork plan: AI control deck

Living doc. Update it when decisions change.

## Decisions so far (2026-11-30)

- Base: **OpenDeck fork** (wanted the visual editor + existing features). Considered and rejected: standalone Rust app (no editor), Bitfocus Companion (browser UI, broadcast-oriented, no Stream Deck SDK plugins), Macro Deck (phone-first), StreamController (Linux-first), GSDH/JIB (SimHub plugins).
- Public fork is fine. Personal config (session names, paths, layouts) stays in local config, never in the repo.
- Windows first.
- Guy runs Claude Code in the **Claude desktop app**, not a terminal. "Jump to session" targets that app.
- N3 knob layout in the editor is correct.
- Work is tracked on the Event Horizon board (project AIDECK); this doc holds the plan, the board holds the tickets.
- Push-to-talk = local Whisper, shipped as a separate optional plugin (AIDECK-13, last).

- Push-to-talk uses **local Whisper**, shipped as an optional plugin for the app (not bundled by default). (AIDECK-13)

## Open questions for Guy

1. Confirm v1 scope below.

## Roadmap

### Phase 0: build & baseline
- Get a Windows build of this fork building in GitHub Actions (start from `.github/workflows/publish.yml`), artifacts only, no auto-release to the public.
- Confirm it runs on Guy's PC and sees the N3 with the akp03 plugin installed manually.

### Phase 1: bundle + lock down (done, see "Lockdown" below)
- Vendor `opendeck-akp03` (pinned tag v0.11.0) as a bundled device module, installed on first run. Check licence first.
- Default `updatecheck` off; hide or gate the remote plugin catalogue and plugin-update checks in `PluginManager.svelte` behind an explicit setting.
- Pin deps; commit lockfiles; CI builds from source.

### Phase 2: Claude integration (v1)
- Bundled plugin (working name: "AI Deck"), Rust or TS, OpenAction / Stream Deck SDK compatible.
- **Session keys:** Claude Code hooks (`SessionStart`, `Notification`, `Stop`, `UserPromptSubmit`, …) post to a local endpoint; each live session gets a key: blue = working, amber = waiting for you, green = done. Press = bring the Claude desktop app forward and open that session (via a deep link if the app has one for Code sessions, else just focus the app).
- **Push-to-talk:** hold a round button to dictate into the focused window, via local Whisper in an optional plugin (model downloads only when enabled).
- **Knobs:** big knob scrolls sessions; small knobs default to volume and mic.
- Hook installer: adds/removes hooks in `%USERPROFILE%\.claude\settings.json` safely (backup first).

#### Claude plugin v1 as built (`plugins/com.guybnd.aideck.claude.sdPlugin`, Rust, builtin)
- Plugin listens on `127.0.0.1:47392`. Claude Code `http` hooks (UserPromptSubmit, Pre/PostToolUse, PermissionRequest, Notification, Stop, SessionEnd) POST to `/claude/hook`; `GET /claude/status` dumps sessions for debugging. SessionStart is skipped (command hooks only); a session appears on its first prompt.
- Hook installer: Install/Remove buttons on the Session key's settings. Only touches entries whose URL starts with `http://127.0.0.1:47392/claude/`, keeps key order, backs up to `settings.json.aideck-<unix>.bak`, atomic replace, refuses invalid JSON.
- Actions: **Claude Session** (key; fills in reading order, oldest session first; press = acknowledge "done" + focus app), **Scroll Sessions** (knob), **Open Claude**, **Speaker Volume**, **Microphone** (knob turn = level, press = mute; on a key press = mute toggle with state image).
- Session key press opens that exact session: hook `session_id` (CLI uuid) is matched to the desktop app's `local_<id>` via `cliSessionId` in `%LOCALAPPDATA%\Claude-Data\<pkg>\claude-code-sessions\**\local_*.json`, then `claude://code/continue?session=local_<id>` (undocumented route in the app's router). Fallback: focus the biggest visible `claude.exe` window (Win32).
- Plugin version bumps are required for changes to reach installs (builtins only upgrade when newer). Older hook installs missing new events are upgraded on plugin start.
- Sessions with no hook event for 12 h are dropped.
- **F1 Allow / Deny / Always Allow keys (0.3):** the PermissionRequest hook (timeout 40 s) is held up to 30 s while one of these keys is on the deck; keys show the oldest waiting prompt (session + command). No keys on the deck = reply `{}` at once, Claude asks as usual. A held prompt is released if the session moves on (PostToolUse, Stop, UserPromptSubmit…). Always = allow + Claude's `permission_suggestions` as `updatedPermissions`. Hooks also cover StopFailure, SubagentStart/Stop; old installs are upgraded on start (incl. timeouts). SessionStart is still skipped (command hooks only).
- **F3 Who Needs Me** key: count of waiting (amber) / done (green) sessions; press walks through them (waiting first) and opens each exact session. **F8 control keys:** Stop (Esc), New Session (Ctrl+N), Permission Mode (Ctrl+Shift+M), Model (Ctrl+Shift+I), Effort (Ctrl+Shift+E): focus the app, then SendInput.
- **F4 session browser (0.5):** big knob (Browse Sessions) moves a selection through sessions (white frame on its key; session keys scroll to keep it visible); press opens it. **Title Line** keys placed in a row show the selected session's title + state as one line (Guy's idea). Session keys use the desktop app's session title when found.
- **F6 send text (0.6):** **Send Text** key (or knob press) with a saved message: opens the picked session, waits 400 ms for the composer, types it (new lines = Shift+Enter) and presses Enter unless turned off. No HTTP endpoint for typing on purpose: any local web page could POST to it.
- **F5 launch keys (0.7):** **Launch Session** key opens `claude://code/new?folder=&q=` (documented route) with a saved folder and prompt. Optional "send right away" presses Enter after 1.5 s (harmless if the route already sent it).
- **F9 usage key (0.8):** **Usage** key shows 5-hour and weekly % from the desktop app's local `plan-usage-history.json` (newest sample; `t` epoch ms, `fh`/`sd` whole %), with its age ("8d ago"), greyed when older than 6 h. The app only writes it now and then (e.g. when its usage panel opens), and has no reset times locally. Live data (network) stays opt-in for later.
- **Live usage (0.14):** the **Usage** key now reads Claude Code's own session logs (`~/.claude/projects/**/*.jsonl`, `$CLAUDE_CONFIG_DIR` honoured), incrementally every 20 s, de-duped on message id + request id. Views (press to cycle): current 5-hour block (starts on the hour of the first message after 5 h quiet, resets 5 h later; shows API-list-price cost, tokens, time to reset), today (local midnight), last 7 days. The app's plan % (above) is shown and colours the key only while fresh (< 6 h). Same data as JSON at `GET http://127.0.0.1:47392/claude/usage` for Mission Control (`block{startMs,endMs,lastMs,tokens,totalTokens,costUsd,requests,burnUsdPerHour,models}`, `today`, `week`, `plan{fiveHourPct,weekPct,atMs,stale}`, `sources`); like every route there it refuses requests with an `Origin` header, so the app's webview must fetch it from Rust. Prices: table in `logusage.rs` (update when models change).
- **F10 deck MCP server (0.9):** the plugin answers MCP (Streamable HTTP, JSON replies only) at `http://127.0.0.1:47392/mcp`. Tools: `deck_notify(message)` shows a message on the Title Line keys until pressed or 10 min; `deck_ask(question, options[1..3])` shows the question on the Title Line and the options on **Answer 1/2/3** keys, waits up to 5 min, and returns the pick (refuses when no Answer keys are on the deck). Installed from the Session key settings (or `aideck-claude install-mcp`) as `mcpServers.aideck` in `~/.claude.json`, with a backup. The server refuses any request with an `Origin` header, so browser pages cannot drive it.
- **Needs-you menu page (0.10):** pressing **Who Needs Me** switches the deck to an **AI Dock Menu** profile: one session per LCD key (needs-you first, then working, idle; page "x/y" in the first key's corner), bottom row Back / Previous / Next (the N3's round buttons), knobs page (press = Back). Picking a session opens it and switches back. OpenDeck builds that profile on first use (`src-tauri/src/fork/deck_menu.rs`, only when it is empty, so edits stick); the plugin is allowed `switchProfile` (`// fork:` in inbound/mod.rs).
- **Always bump the plugin Version on any change**, even a manifest-only one: OpenDeck only replaces an installed builtin when the bundled version is higher.
- Format with the same rustfmt as Guy's PC (`cargo +1.100.1 fmt`): older rustfmt formats differently and fails `-Test`.

#### Deck UX v2: home page, layout "Context" (claude 0.12, whisper 0.4)
Design + Guy's picks: https://claude.ai/artifact/3eUrj1N4sWX8WLdCi3zxhW (layout C, sound = needs-you only).
- **"AI Dock" profile**, built by OpenDeck (`src-tauri/src/fork/deck_home.rs`) and selected **once** the first time a deck connects (marker `fork-home-applied.json` in the config dir; after that your profile choice sticks). N3: top row = **Home: Session** tiles (3 most urgent sessions: needs you, done, working, idle; selected one framed), middle row = **Home: Action 1-3** (what to do next for the selected session: waiting = Open / Go ahead / Stop, working = Stop / Open / New, done = Review / Seen / Next, idle = Open / New / Next), round buttons = **Talk here** (push-to-talk, Send to: focused window) / **Talk to session** (push-to-talk into the selected session) / **Send / Redo** (whisper: tap = Enter for what Talk here typed, or send the deck's waiting text to the session now; hold = erase the last text and record again with the same settings). Pages still on an earlier default bottom row (Home / Talk / Next, or Talk / Talk / Stop) get this row when the deck connects (`deck_home::upgrade`). Stop stays on the action row and the Steer press; the Stop Selected Session action remains for custom layouts, knobs = **Projects / Back** (left) / Browse Sessions (big) / Speaker Volume (right). The tile/action rows above now follow the drill-down (see the Projects / Back knob below).
- Selection follows the most urgent session unless you picked one in the last 60 s (knob, Next, tile press).
- **Takeovers** (top row becomes one wide strip, action row holds the answers): a held permission prompt (risk colour: read / edit / shell / destructive / tool; Allow / Always / Deny), a `deck_ask` question (options), a `deck_notify` message (Dismiss), and Talk. Home action keys count as Allow/Answer keys, so prompts and questions are held for the deck while the page shows.
- **Projects / Back** knob (left, was Steer; uuid unchanged): the home page is a folder drill-down (`nav.rs`, claude 0.17). Projects level: top row = projects (repo folder from the session cwd, worktrees count as their repo; Claude project threads from the relay grouped by project) with an amber count of what needs you; bottom row = the picked project's sessions/threads (big knob scrolls; press a session to drill in, a thread opens it). Session level: top row = that project's sessions (picked one framed; big knob moves), bottom row = its actions. Back = press the left knob or tap the framed key; left knob turn = next project. A permission prompt or question shows only inside its session, or by itself (jumping there) once the deck has been untouched for 30 s (`nav::JUMP_IDLE`). Guy's design + picks 2026-12-01 (back = both, needs-you = jump when idle).
- **Launchpad** ("New" action): "AI Dock Launchpad" profile, recent project folders from the desktop app's session files (`cwd`, newest first) plus live sessions; press = `claude://code/new?folder=`.
- **Visuals**: black keys, colour only in a bottom bar + path-drawn glyph (`render_home.rs`); only "needs you" breathes (1.2 s phase). **Chime** (two notes, WAV generated in `sound.rs`, `PlaySoundW`) when a session newly needs you, at most every 3 s.
- **Talk to the selected session**: push-to-talk posts listening / transcribing / text to `POST /claude/talk` with a token from `%LOCALAPPDATA%\aideck\talk-token` (written by the Claude plugin at start; browser requests refused). On the home page the strip shows the transcript and it is sent to the selected session after 2 s; Cancel key or any knob turn stops it, Edit types without Enter. Elsewhere (or PTT setting "Send to: Focused window") it types into the focused window as before.
- **Knob clarity**: the editor's hardware view writes under each knob/round button what it does (per-slot ↺/●/↻ names, or a hint for whole-knob actions like Browse / Steer / Volume; `describeControl` in `src/lib/fork/knob.ts`). On the deck, turning or pressing Browse / Steer / Volume / Mic shows 1.5 s of feedback across the home page's action row ("SESSION 3/5" + name, "VOLUME" 42% with a bar, "Stop sent"…); a press on the action row while it shows just clears it. Not shown over a permission prompt or question.
- **Lag** (claude 0.12.1): background redraws coalesced to one per 150 ms, key handlers act before redrawing, local session ids cached, dev builds optimise dependencies (`[profile.dev.package."*"] opt-level = 2`): every `set_image` takes OpenDeck's profile lock, so redraw bursts queued ahead of key presses.

- **Deck drop fix** (akp03 0.11.3): HID reads are overlapped I/O, which Windows cancels when the starting thread exits; mirajazz's `block_in_place` image conversion retired tokio workers that later exited, so reads died ("I/O operation has been aborted because of either a thread exit") and the deck dropped. Reads now run on their own long-lived thread, and a deck dropped by an error (still plugged in) is reconnected after 3 s.
- **"!" keys after a restart**: see the fix commit for OpenDeck's saved SVG images.

#### Deck pages: PC stats, Media, Windows (claude 0.20, AIDECK-82)
- Guy's design 2026-12-02. Pages draw on the AI Dock profile's six keys (`src/pages/`, wired in main.rs), so switching is instant (no profile reload). Each page's data is its own module and is polled only while that page shows (1 s tick). No network.
- **Switcher**: press the **right knob** (Speaker Volume on the AI Dock profile) = page mode; turn it = AI Dock → PC stats → Media → Windows (wraps), the page's glyph / name / "2 of 4" on the top row for ~1 s. Press again or 5 s without right-knob input = leave; the knob is volume again (its volume HUD shows on pages too). Left knob press = back to AI Dock. Approvals, questions and talk still take over any page. Pages can be switched off with the plugin global setting `pagesOff: ["stats","media","windows"]`.
- **Speaker mute moved**: the right knob press used to mute speakers; now it's **hold the Media page's output key** (≥0.55 s). The right knob still mutes on profiles without the home keys.
- **PC stats**: GPU temp ring (green < 75, amber < 83, red + red outline above), GPU load + sparkline, VRAM "18.4 of 24 GB" + bar, CPU + sparkline, RAM "41 of 64 GB" + bar, GPU power "312 W" + bar against the power limit. `nvidia-smi --query-gpu=… -lms 1000` runs as one child while the page shows (killed when it goes); CPU from GetSystemTimes, RAM from GlobalMemoryStatusEx. Any key / big knob press = Task Manager (ShellExecute, it self-elevates); big knob turn = sparkline window 1 min / 10 min / 1 h (gaps where the page wasn't showing).
- **Media**: cover (media session thumbnail; music-note fallback), title (2 lines) + artist, play/pause with progress ring + elapsed (extrapolated from the session's last position), Next, output (Headset / Speakers from the endpoint description; press = next active output as default for console + multimedia through the undocumented IPolicyConfig, like the Sound panel; hold = mute speakers), mic (green "Mic on" / red outlined "Muted"; press toggles). Big knob turn = volume of the playing app's audio sessions (process matched from the session's AppUserModelId, else the loudest active session; % ring on the play key for 1.5 s), press = play/pause.
- **Windows**: the 6 front-most top-level app windows (EnumWindows Z order; skips tool, cloaked, owned, tiny and hidden-to-tray windows), PrintWindow thumbnails (PW_RENDERFULLCONTENT, 96×68 BMP, ~1 fps, ~90 ms for six; hung windows skipped; minimised = app icon), app name strip. Press = bring to front; big knob = white selection frame (pages past 6), press = switch.
- Check on a PC without the deck: `aideck-claude.exe pages [dir]` polls every page once, prints what it found and writes the live keys as SVGs to `dir`. `cargo test -- --ignored write_page_keys` with `AIDECK_KEYS_OUT` writes sample keys of every state.

#### Project threads on the deck (claude 0.13.5, read-only)
- Claude Projects have no API, so the plugin reads the Claude app's own Windows toasts from `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db` (SQLite opened `mode=ro`, polled every 3 s; handler `Claude_<pkg>!Claude`). Each project reply toast has Tag `channel-thread-<chan_id>-cm~<hash>` (the hash is unique per message, so threads can't be told apart), Group `group-chan_<id>`, header title = project name, text `Claude: <first ~130 chars>`. No thread id and no "needs you" flag.
- Windows drops the payload of older toasts (~20 kept with text, ~100 rows per app), so every reply is captured as it lands and kept in `%LOCALAPPDATA%\aideck\threads.json` (last 24 h, 40 threads).
- "Needs you" is guessed from the reply text (`?`, TL;DR, decision, blocked, approve…); "done" from merged / PR is open / finished…; anything else = new reply. On first run, existing toasts count as read.
- Replies are grouped **per project** (latest reply + unread count; an unread needs-you reply keeps the project amber). **Claude Project** keys (uuid `...claude.thread`): one project each in reading order (unread needs-you, unread, read; newest first); amber / green / blue / grey with project, reply start, "3 new" and age. Press = mark read + `claude://code/project/<chan_id>` (opens the project; the toast has no thread id). **Project Replies** key (`...claude.threads`): unread counts; press opens the most urgent.
- A new reply that needs you goes on the deck's message strip (Title Line / home takeover, same as `deck_notify`) with the chime. Pressing its thread clears it.
- Check from a shell without the app: `aideck-claude.exe threads` prints what the keys would show.

#### Push-to-talk (`plugins/com.guybnd.aideck.whisper.sdPlugin`, AIDECK-13)
- **Push to Talk** action (key or knob press): hold = record default mic (cpal), release = local whisper.cpp (`whisper-rs`) transcribes, text is typed into the focused window (SendInput unicode). Optional "press Enter after".
- Models: small.en (default since 0.2.1; keys whose model wasn't picked by hand follow the default once it's downloaded: best accuracy for the wait on Guy's i9-12900F, ~3 s per 5 s clip), base.en (~1 s, more errors), large-v3-turbo-q5_0 (~12 s on CPU), base (multilingual). Downloaded only on an explicit Download press, from huggingface.co/ggerganov/whisper.cpp, checked against SHA-1s pinned from whisper.cpp's models/README.md, stored in `%LOCALAPPDATA%\aideck\whisper`. No network otherwise.
- Accuracy (whisper 0.2): mic audio gets an anti-alias low-pass before downsampling to 16 kHz (plain linear resampling folded >8 kHz noise into speech), DC removal, silence trim and capped gain (audio::prepare); beam search 5; an initial prompt of coding/Claude words plus the key's own "Words" list. Added Large v3 Turbo q5_0 (547 MB). The last 5 recordings are kept as last.wav, last-1.wav… (local only) so `aideck-whisper transcribe-wav last.wav <model> [--legacy]` can compare setups on real speech.
- Real-voice tuning (whisper 0.3): on Guy's recordings the words were fine but small.en took ~9 s after release, the mic peaked at only -26 dBFS, and the last word sometimes ended right at key-up. So: greedy decoding by default (beam 5 doubled the time for the same text; `--beam` in the CLI to compare), 300 ms record tail after release, gain cap raised 10x to 20x, a Mic picker in the key settings (empty = Windows default), and each recording logs its device, rate and peak/RMS level. On Windows the nested whisper build uses a short target dir (`%LOCALAPPDATA%\aideck\t\<hash of the plugin dir>`): under `.worktrees\<task>` whisper.cpp's CMake try-compile paths passed MAX_PATH, which MSBuild's FileTracker doesn't lift.
- GPU (whisper 0.5): when the CUDA toolkit is installed (CUDA_PATH), build.ts builds whisper with the `cuda` feature for this PC's GPU only (CUDAARCHS=native) and bundles cudart/cublas DLLs next to the exe; OPENDECK_WHISPER_CPU=1 forces CPU. Flash attention on GPU. Measured on Guy's RTX 3090: ~1.7-2 s per CLI call including model load (vs ~9 s for small.en on his busy CPU). small.en stays the default: Turbo q5_0 invented a phrase on a quiet clip.
- Whisper 0.6: no default prompt (the coding-words prompt made Whisper invent "OpenDeck" on unclear audio; only the key's own Words are used, like Field notes); full-precision Large v3 Turbo offered. Mic stays open between presses by default ("Mic ready" setting) with a 0.5-1 s pre-roll: opening NVIDIA Broadcast on each press took ~2 s and mangled the first word. The key shows Recording before the mic opens.
- Whisper 0.6.5: Model and Mic are one shared setting for every push-to-talk key (stored in shared.json next to the models); changing it on any key changes all of them. Words, Enter and target stay per key.
- Whisper 0.7: idle unload. The loaded model (~2 GB VRAM for large-v3-turbo) is freed after a per-key "Free GPU" timeout (Never / 2 / 5 / 10 / 30 / 60 min, default 10; the key last pressed or edited sets it). Never during a recording, load or transcription; the next press reloads it while you talk (~1 s on the 3090), so it's hidden behind speech. Log: "push-to-talk: unloaded <model> after N min idle". Decision logic: `transcribe::should_unload` (unit-tested).
- Build needs CMake (VS Build Tools' copy is found automatically); without it the plugin is skipped, not the app build. `WHISPER_DONT_GENERATE_BINDINGS=1` = no libclang.
- Self-test CLI: `aideck-whisper.exe download [model]`, `aideck-whisper.exe transcribe-wav <file.wav> [model]`.

#### Layout export / import (`src-tauri/src/fork/layout_share.rs`, `src/components/fork/LayoutShare.svelte`)
- Profiles popup (profile dropdown > Edit profiles) has Export and Import buttons next to Application profiles.
- Export = every profile of the selected deck (keys, knobs incl. 3-slot knobs, round buttons, settings, custom images) into one `.aidock` file (zip: `layout.json` manifest with format version, source deck shape and plugins used; `profiles/<id>.json` as stored on disk; `images/<id>/<Controller.pos.index>/`). Pending edits are flushed first. Application-profile mappings and app settings are not included.
- Import shows a preview first: profiles in the file, which already exist on this deck, plugins that aren't installed (with the action names), and a warning when the file came from a deck with different controls. Clashing names: "Replace" or "Keep both" (`<name> imported`, `<name> imported 2`…). After import the deck shows the layout's selected profile.
- Missing plugins: OpenDeck drops actions of uninstalled plugins when it loads a profile, so those keys come in empty; install the plugin and import the same file again.
- Safety: only `layout.json`, `profiles/` and `images/` entries are read; profile ids must match the editor's name rule and image paths are rebuilt from checked segments (no zip-slip); 256 MB unpacked cap; newer format versions are refused.
- Personal layouts stay out of the repo: the file goes where the user saves it.

### Phase 3: later
- Approve/deny permission prompts from the deck.
- Pinned claude.ai chat shortcuts, usage/limit display.
- Other AI apps (Codex, etc.), Linux/CachyOS support, other deck models.

## Prior art to borrow from (don't copy blindly; check licences)

- `alejandrosnz/claude-deck`: OpenDeck/Stream Deck plugin, Claude Code usage stats; runs on OpenDeck.
- `JulienCr/streamdeck-claude`: live Claude Code session state on keys, Windows-native supported (Elgato app).
- `paultyng/agentsd`: Claude Code HTTP hooks → local server :9200 → session manager → keys; approve/deny. macOS only.
- `whyjp/claude-dj`: hooks → bridge server → physical/browser deck; blocking permission flow.
- VibeDeck (commercial): amber = waiting, green = done, tap to jump to terminal.
- Hardware: `4ndv/mirajazz` (Rust lib), `4ndv/opendeck-akp03` (OpenDeck device plugin), Bitfocus Companion's Mirabox surface (N3 mapping reference).

## Lockdown (phase 1, 2026-11-30)

- `opendeck-akp03` v0.11.0 vendored in `plugins/st.lynx.plugins.opendeck-akp03.sdPlugin/` (GPL-3.0; `mirajazz` MPL-2.0). Built by `src-tauri/build.rs` like the starter pack and shipped as a builtin. See its `VENDORED.md` for updating.
- Network off by default (`src-tauri/src/fork/lockdown.rs`): update check, statistics, and the remote plugin catalogue (new `remotecatalogue` setting gates catalogue, plugin update checks, Elgato archive and Tacto). Existing configs get this once (`fork_lockdown` version); opt-ins after that stick.
- Update check (if turned on) asks `guybnd/OpenDeck` releases, not upstream.
- Deps: `package.json` pinned to exact versions, `deno.lock` / `Cargo.lock`s committed, `--locked` / `--frozen` everywhere locally. `Cargo.toml` keeps upstream ranges to keep merges clean; the lockfile is the pin.

## Releases

- First pre-release **v2.14.3-aidock.1** (2026-12-01), built locally with `scripts\fork\release.ps1` (see DEV.md): NSIS installer "AI Dock" with the N3, Claude and starter pack plugins; push-to-talk as a separate optional `.streamDeckPlugin`. Published as a GitHub pre-release on guybnd/OpenDeck only.
- CI for releases (start from `.github/workflows/publish.yml`) is the next step now that a versioned release exists; not set up yet.
