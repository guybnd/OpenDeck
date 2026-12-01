# Local dev loop (Windows)

**Rule until the first proper versioned release:** build and test locally on every change; no CI or cloud gates. Keep the local checks fast and robust, and add tests with new fork code (Rust `#[test]`s run under `cargo test`).

```powershell
git clone https://github.com/guybnd/OpenDeck.git E:\Git\aideck
cd E:\Git\aideck
powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Check   # prints install commands for anything missing
powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1          # closes installed OpenDeck, runs `deno task tauri dev`
powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Test    # fmt, clippy, cargo test, deno lint/check, svelte-check (-Whisper: also push-to-talk's own checks)
powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Restart # stop any dev OpenDeck, relaunch this checkout hidden, output in %LOCALAPPDATA%\opendeck\logs\dev-<port>.log
```

### Releases (`release.ps1`)

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fork\release.ps1   # full -Test, then build; add -SkipTest to build only
```

- Output in `src-tauri\target\aidock-release\<version>\`: `AI-Dock_<version>_x64-setup.exe` (NSIS, per-user install, bundles the N3/akp03, Claude and starter pack plugins), `AI-Dock-Push-to-Talk_<ver>.streamDeckPlugin` (optional, install via Plugins > Install from file) and `SHA256SUMS.txt`.
- Push-to-talk stays out of the installer (`AIDECK_SKIP_WHISPER=1` for its build.ts): the CUDA build is ~800 MB, and PLAN says it's optional. Built for this PC's GPU (`CUDAARCHS=native`); `OPENDECK_WHISPER_CPU=1` gives a CPU build.
- `scripts\fork\tauri.release.json` overrides the bundle: product name "AI Dock" (installs to `%LOCALAPPDATA%\AI Dock`, separate from an upstream OpenDeck install), NSIS only. Same identifier, so it shares `%APPDATA%\opendeck` with dev and upstream.
- Version = `src-tauri\Cargo.toml`, as `<upstream version>-aidock.<n>` (also bump the `opendeck` entry in `Cargo.lock`). Keep upstream's major.minor: the app refuses to start on a config written by a newer major.minor.
- Publish: tag `v<version>` on `main`, `gh release create v<version> -R guybnd/OpenDeck --prerelease <files>`. Never on upstream.
- Doesn't touch the running dev app. Only one OpenDeck runs at a time: quit the dev app before starting the installed one.

### Worktrees (one per task)

Parallel tasks each get their own worktree **inside** the checkout, so sessions started in `E:\Git\aideck` keep its permission allow rules (`.claude\settings.local.json`, not committed) while they work there:

```powershell
cd E:\Git\aideck
git fetch origin main
git worktree add .worktrees\<task> -b <branch> origin/main
cd .worktrees\<task>
powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Test
# when merged:
cd E:\Git\aideck
powershell -ExecutionPolicy Bypass -File scripts\fork\cleanup.ps1
```

### Cleanup (`cleanup.ps1`)

The one cleanup step for every thread and session. Never delete worktree folders or branches by hand (`Remove-Item`, `rmdir`, `git branch -D`): those need Guy's OK every time, the script is pre-approved.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fork\cleanup.ps1          # remove what's merged, print what it removed and kept
powershell -ExecutionPolicy Bypass -File scripts\fork\cleanup.ps1 -DryRun  # print only
```

- Removes worktrees (any registered one, normally `.worktrees\<task>`) whose branch is merged, empty leftover folders in `.worktrees`, merged local branches and merged remote `claude/*` branches. Run it from `E:\Git\aideck` (it finds the main checkout from a worktree too, but a shell sitting inside a worktree can't delete that folder).
- "Merged" = a merged PR (asked via `gh api`) whose head is the branch tip, so squash merges count; or the tip is already in `origin/main` and the branch hasn't been touched for 12h (`-MinAgeHours`), so a branch a thread just cut from main survives. A branch with an open PR never counts.
- Keeps, and says why: the main checkout, `main`/`flux-data`, worktrees with uncommitted or untracked changes (ignored build output like `target\` doesn't count), locked worktrees, worktrees a running process uses (e.g. the dev app), branches with commits after their merged PR, and folders in `.worktrees` that aren't worktrees.
- Exits 1 only when a removal failed (usually a file in use). Tested by `scripts\fork\tests\cleanup_test.ps1` (part of `-Test`).

- `.worktrees/` is gitignored. Deno and the main checkout's Vite watcher skip it, so the main checkout's lint, tests and dev server don't pick up worktree files.
- `-Test` in a worktree builds into one shared cargo target dir, `%LOCALAPPDATA%\aideck\t\app` (passed as `--target-dir`), so deps compile once for all worktrees, not once each. Cargo locks it, so two worktrees' `-Test` runs take turns. `tauri dev` / `-Restart` still use the worktree's own `src-tauri\target`, so the first `-Restart` from a worktree is still a cold app build.
- Push-to-talk (whisper.cpp, CUDA) builds in one shared folder, `%LOCALAPPDATA%\aideck\t\w`, for every checkout (its build.ts; it also deletes the old per-checkout `aideck\t\<hash>` folders). `-Test` runs the plugin's own fmt/clippy/test only when `plugins/com.guybnd.aideck.whisper.sdPlugin` differs from `origin/main` (committed, uncommitted or untracked); `-Test -Whisper` forces them. The app build (build.rs) still bundles it, but from the warm shared folder.
- Old sibling worktrees (`E:\Git\aideck-*`) still work, but new ones go in `.worktrees`.

### Restarting the dev app (`-Restart`)

The one way agents (and Guy) restart the dev app. Run it from the checkout/worktree you want to show.

- Stops every **dev** OpenDeck (an `opendeck.exe` under a cargo `target\debug|release` dir, from any checkout or worktree) and a stale deno/node dev server on the port. Only one OpenDeck can run at a time (single-instance), so a second dev app would just hand off and quit.
- Leaves the **installed** app alone and refuses to start while it runs; add `-IncludeInstalled` to stop it too.
- Never touches port 5173 (woke). `-Port 5200` runs on another port (temp config in `%TEMP%`).
- Plugins build into `src-tauri/target/plugins-build` and only changed files are synced into `target/plugins` (`src-tauri/build/plugin_sync.rs`). Rewriting that folder every build made cargo recompile the app each time (tauri bundles it as a resource).
- Builds first (`cargo build --no-default-features` in src-tauri, matching `tauri dev`, below normal priority) while the current app keeps running, and only stops it once the build succeeds; a failed build leaves the running app alone. A running exe from the same checkout is renamed to `opendeck-old.exe` so the new one can be linked.
- Launches `deno task tauri dev` in a hidden PowerShell, with output in `%LOCALAPPDATA%\opendeck\logs\dev-<port>.log`, so it keeps running after the caller returns and leaves no window behind. It also closes launcher windows left by older `-Restart` runs.
- Closing the OpenDeck window hides it to the tray; it's still running. Quit from the tray icon, or just run `-Restart`.

Run `-Test` before every PR. Upstream has no Rust/TS unit tests yet, so today `cargo test` mainly proves everything compiles; fork features should ship with their own tests.

- `-Test` runs `cargo fmt` with `newline_style=Auto`, because Git for Windows checks files out as CRLF (`core.autocrlf=true`) and the repo's Unix setting would flag every file.
- `-Test` runs every step and sums up. `deno check` fails on upstream `main` too (Deno doesn't know Vite's `import.meta.glob` in `src/lib/i18n.ts`), so it's reported as a known upstream failure and doesn't fail the run.
- First run compiles all Rust deps (several minutes). After that, frontend edits hot-reload instantly and Rust edits rebuild in seconds to a minute.
- Dev build uses the same identifier as the installed app, so it shares **`%APPDATA%\opendeck`** (profiles, settings, plugins). The akp03 plugin you already installed there loads in dev too. To add it fresh, unzip the release into `%APPDATA%\opendeck\plugins`.
- Logs: `%LOCALAPPDATA%\opendeck\logs` (Tauri's app log dir), plus the dev terminal.
- Back up the config before risky experiments: `Copy-Item $env:APPDATA\opendeck "$env:APPDATA\opendeck.bak" -Recurse`.
- Only one OpenDeck can own the deck: close the installed one (the script does this).
