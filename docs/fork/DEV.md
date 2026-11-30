# Local dev loop (Windows)

**Rule until the first proper versioned release:** build and test locally on every change; no CI or cloud gates. Keep the local checks fast and robust, and add tests with new fork code (Rust `#[test]`s run under `cargo test`).

```powershell
git clone https://github.com/guybnd/OpenDeck.git E:\Git\aideck
cd E:\Git\aideck
powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Check   # prints install commands for anything missing
powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1          # closes installed OpenDeck, runs `deno task tauri dev`
powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Test    # fmt, clippy, cargo test, deno lint/check, svelte-check
```

Run `-Test` before every PR. Upstream has no Rust/TS unit tests yet, so today `cargo test` mainly proves everything compiles; fork features should ship with their own tests.

- First run compiles all Rust deps (several minutes). After that, frontend edits hot-reload instantly and Rust edits rebuild in seconds to a minute.
- Dev build uses the same identifier as the installed app, so it shares **`%APPDATA%\opendeck`** (profiles, settings, plugins). The akp03 plugin you already installed there loads in dev too. To add it fresh, unzip the release into `%APPDATA%\opendeck\plugins`.
- Logs: `%LOCALAPPDATA%\opendeck\logs` (Tauri's app log dir), plus the dev terminal.
- Back up the config before risky experiments: `Copy-Item $env:APPDATA\opendeck "$env:APPDATA\opendeck.bak" -Recurse`.
- Only one OpenDeck can own the deck: close the installed one (the script does this).
