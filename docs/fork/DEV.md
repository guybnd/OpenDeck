# Local dev loop (Windows)

**Rule until the first proper versioned release:** no CI and no slow checks on small iterations. Build and run locally; agents should not add workflows or run full builds/test suites per change.

```powershell
git clone https://github.com/guybnd/OpenDeck.git E:\Git\aideck
cd E:\Git\aideck
pwsh -File scripts/fork/dev.ps1 -Check   # prints install commands for anything missing
pwsh -File scripts/fork/dev.ps1          # closes installed OpenDeck, runs `deno task tauri dev`
```

- First run compiles all Rust deps (several minutes). After that, frontend edits hot-reload instantly and Rust edits rebuild in seconds to a minute.
- Dev build uses the same identifier as the installed app, so it shares **`%APPDATA%\opendeck`** (profiles, settings, plugins). The akp03 plugin you already installed there loads in dev too. To add it fresh, unzip the release into `%APPDATA%\opendeck\plugins`.
- Logs: `%LOCALAPPDATA%\opendeck\logs` (Tauri's app log dir), plus the dev terminal.
- Back up the config before risky experiments: `Copy-Item $env:APPDATA\opendeck "$env:APPDATA\opendeck.bak" -Recurse`.
- Only one OpenDeck can own the deck: close the installed one (the script does this).
