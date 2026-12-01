# fork: fast local dev loop on Windows (Windows PowerShell 5.1 compatible). Run from the repo root:
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1          # hot-reload dev build
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Check   # prerequisites only
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Test    # local build + lint + tests, run before every PR
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Test -Whisper # also the push-to-talk plugin's own checks (auto when its code changed)
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Quick   # -Test, but only the areas changed vs origin/main (while iterating; ship.ps1 runs the full -Test)
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Restart # stop dev OpenDeck builds (any checkout), relaunch this one hidden (output in %LOCALAPPDATA%\opendeck\logs\dev-<port>.log)
#   ... -Restart -Pull -WhenIdle 2 # (ship.ps1 queues this) wait until Guy is idle 2 min, fast-forward to origin/main, build, swap
param([switch]$Check, [switch]$Test, [switch]$Quick, [switch]$Whisper, [switch]$Restart, [switch]$Pull, [switch]$Pulled, [int]$WhenIdle = 0, [switch]$IncludeInstalled, [int]$Port = 5199)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
if ($Quick) { $Test = $true }

# fork: keep the PC awake while this runs (builds, tests, a queued restart): it used to sleep mid-build overnight,
# which also killed the agent sessions waiting on it. Applies only while this process lives (Guy approved, 2026-12-01).
try {
	Add-Type -ErrorAction Stop @'
using System; using System.Runtime.InteropServices;
public static class AideckWin {
	[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);
	[StructLayout(LayoutKind.Sequential)] struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
	[DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LASTINPUTINFO info);
	public static double IdleSeconds() {
		var i = new LASTINPUTINFO(); i.cbSize = (uint)Marshal.SizeOf(i);
		if (!GetLastInputInfo(ref i)) return 0;
		return unchecked((uint)Environment.TickCount - i.dwTime) / 1000.0;
	}
}
'@
	if ($Test -or $Restart) { [void][AideckWin]::SetThreadExecutionState(0x80000001) } # ES_CONTINUOUS | ES_SYSTEM_REQUIRED
} catch { }

$missing = @()
foreach ($tool in 'cargo', 'deno') {
	if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { $missing += $tool }
}
if (-not (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue)) {
	Write-Warning 'WebView2 runtime not detected (normally preinstalled on Windows 11).'
}
if ($missing) {
	Write-Host "Missing: $($missing -join ', '). Install with:" -ForegroundColor Red
	if ($missing -contains 'cargo') { Write-Host '  winget install --id Rustlang.Rustup -e; winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"' }
	if ($missing -contains 'deno') { Write-Host '  winget install --id DenoLand.Deno -e' }
	Write-Host 'Then open a new PowerShell window and re-run.'
	exit 1
}
Write-Host "cargo $((cargo --version) -replace '^cargo ','') / $((deno --version)[0])" -ForegroundColor Green

# Locked deps (tauri 2.x) declare rust-version 1.90; bump this if Cargo.lock raises it.
$minRust = [version]'1.90.0'
$rust = [version](((rustc --version) -split ' ')[1] -replace '-.*$', '')
if ($rust -lt $minRust) {
	Write-Host "Rust $rust is too old (need $minRust+). Run: rustup update stable" -ForegroundColor Red
	exit 1
}
if ($Check) { exit 0 }

if ($Test) {
	# Builds and tests run below normal priority (child processes inherit it), so the running dev
	# app, push-to-talk audio and games stay smooth while they compile.
	try { (Get-Process -Id $PID).PriorityClass = 'BelowNormal' } catch { }
	# fork: speed. A fresh worktree used to rebuild everything, CUDA whisper.cpp included (30+ min).
	# - Worktrees share one cargo target dir (%LOCALAPPDATA%\aideck\t\app) for the app and Claude
	#   plugin checks, so deps compile once. Passed as --target-dir, not CARGO_TARGET_DIR, so nested
	#   plugin builds (build.rs -> build.ts) keep their own dirs. The main checkout keeps
	#   src-tauri\target, which the dev app runs from. Outside the repo so cleanup.ps1, deno and Vite
	#   never walk it. Cargo locks it: parallel -Test runs take turns instead of cold-building at once.
	# - The push-to-talk plugin's own fmt/clippy/test run only when its folder differs from
	#   origin/main (or with -Whisper), in the shared folder its build.ts uses (%LOCALAPPDATA%\aideck\t\w).
	# Continue: PowerShell 5.1 turns a redirected native stderr line into a terminating error under Stop.
	$ErrorActionPreference = 'Continue'
	$gitDir = git rev-parse --path-format=absolute --git-dir 2>$null
	$commonDir = git rev-parse --path-format=absolute --git-common-dir 2>$null
	$td = @()
	if ($env:LOCALAPPDATA -and $gitDir -and $commonDir -and ($gitDir -ne $commonDir)) {
		$sharedTarget = Join-Path $env:LOCALAPPDATA 'aideck\t\app'
		$td = @('--target-dir', $sharedTarget)
		Write-Host "Worktree: sharing cargo target dir $sharedTarget" -ForegroundColor DarkGray
		# fork (AIDECK-71): cargo hashes a workspace member's units relative to its workspace root, so every worktree
		# lands on the same opendeck / aideck-claude unit dirs in the shared target dir. Each -Test then sees another
		# worktree's sources (other mtimes, other target\plugins) and rebuilds the crate and reruns its build script
		# (which rebuilds every bundled plugin). A per-worktree codegen-units value on just these crates gives each
		# worktree its own units; deps keep one shared hash. 256 is the dev default, so 256..511 only adds CGUs.
		$sha = [Security.Cryptography.SHA1]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($gitDir.ToLowerInvariant()))
		$cgu = 256 + $sha[0]
		$appTd = $td + @('--config', "profile.dev.package.opendeck.codegen-units=$cgu")
		$claudeTd = $td + @('--config', "profile.dev.package.aideck-claude.codegen-units=$cgu")
	} else { $appTd = @(); $claudeTd = @() }
	$whisperDir = 'plugins/com.guybnd.aideck.whisper.sdPlugin'
	$whisperTarget = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'aideck\t\w' } else { 'target' }
	$runWhisper = [bool]$Whisper
	if (-not $runWhisper) {
		# Committed (vs merge base), staged/unstaged and untracked changes. Can't tell -> run them.
		$base = git merge-base HEAD origin/main 2>$null
		if (-not $base) { $runWhisper = $true; Write-Host 'No origin/main merge base: running push-to-talk checks.' }
		else {
			$changed = @(git diff --name-only $base -- $whisperDir plugins-shared) + @(git ls-files --others --exclude-standard -- $whisperDir plugins-shared)
			$runWhisper = [bool]($changed | Where-Object { $_ })
		}
	}
	# -Quick: only the areas this branch touched (committed vs merge base, uncommitted, untracked).
	$quickOn = $false; $changedFiles = @()
	if ($Quick) {
		$qBase = git merge-base HEAD origin/main 2>$null
		if ($qBase) { $quickOn = $true; $changedFiles = @(@(git diff --name-only $qBase) + @(git ls-files --others --exclude-standard) | Where-Object { $_ }) }
		else { Write-Host 'No origin/main merge base: -Quick runs everything.' }
	}
	$ErrorActionPreference = 'Stop'
	if (-not $runWhisper) { Write-Host 'Push-to-talk plugin unchanged vs origin/main: skipping its checks (-Whisper forces them).' -ForegroundColor DarkGray }

	$frontend = @('src/', 'static/', 'deno.json', 'deno.lock', 'package.json', 'svelte.config', 'vite.config', 'tsconfig')
	# Same bar as upstream's contribution checklist, plus cargo test. Runs every step and sums up.
	# KnownUpstream: fails on upstream main too, reported but not blocking.
	$steps = @(
		@{ Name = 'deno install'; Dir = '.'; Cmd = { deno install --frozen } },
		# newline_style=Auto: Git for Windows defaults to core.autocrlf=true, so checkouts are CRLF;
		# rustfmt.toml's Unix setting would flag every file. CI (Linux) still enforces LF.
		@{ Name = 'cargo fmt'; Dir = 'src-tauri'; Cmd = { cargo fmt --check -- --config newline_style=Auto } },
		# fork: --locked fails if Cargo.lock is stale instead of silently re-resolving deps.
		@{ Name = 'cargo clippy'; Dir = 'src-tauri'; Area = @('src-tauri/'); Cmd = { cargo clippy --locked @appTd --all-targets -- -D warnings } },
		@{ Name = 'cargo test'; Dir = 'src-tauri'; Area = @('src-tauri/'); Cmd = { cargo test --locked @appTd } },
		# fork: our own plugins carry their own tests.
		@{ Name = 'claude plugin fmt'; Dir = 'plugins\com.guybnd.aideck.claude.sdPlugin'; Cmd = { cargo fmt --check -- --config newline_style=Auto } },
		@{ Name = 'claude plugin clippy'; Dir = 'plugins\com.guybnd.aideck.claude.sdPlugin'; Area = @('plugins/com.guybnd.aideck.claude.sdPlugin/'); Cmd = { cargo clippy --locked @claudeTd --all-targets -- -D warnings } },
		@{ Name = 'claude plugin test'; Dir = 'plugins\com.guybnd.aideck.claude.sdPlugin'; Area = @('plugins/com.guybnd.aideck.claude.sdPlugin/'); Cmd = { cargo test --locked @claudeTd } },
		@{ Name = 'plugin sync test'; Dir = '.'; Area = @('src-tauri/build'); Cmd = { rustc --edition 2024 --test src-tauri\build\plugin_sync.rs -o "$env:TEMP\plugin_sync_test.exe"; if ($LASTEXITCODE -eq 0) { & "$env:TEMP\plugin_sync_test.exe" } } },
		@{ Name = 'whisper plugin fmt'; Dir = 'plugins\com.guybnd.aideck.whisper.sdPlugin'; Cmd = { cargo fmt --check -- --config newline_style=Auto } },
		@{ Name = 'whisper plugin clippy'; Dir = 'plugins\com.guybnd.aideck.whisper.sdPlugin'; Cmd = { cargo clippy --locked --target-dir $whisperTarget --all-targets -- -D warnings } },
		@{ Name = 'whisper plugin test'; Dir = 'plugins\com.guybnd.aideck.whisper.sdPlugin'; Cmd = { cargo test --locked --target-dir $whisperTarget } },
		@{ Name = 'deno lint'; Dir = '.'; Cmd = { deno lint } },
		@{ Name = 'deno test (fork)'; Dir = '.'; Cmd = { deno test --no-check --allow-read=scripts/fork scripts/fork/tests } },
		# ~3 min (hundreds of git spawns), so only when cleanup.ps1 or its test changed since main.
		@{ Name = 'cleanup script test'; Dir = '.'; Cmd = {
				git diff --quiet origin/main -- scripts/fork/cleanup.ps1 scripts/fork/tests/cleanup_test.ps1
				if ($LASTEXITCODE -eq 0) { Write-Host 'unchanged since origin/main, skipped'; $global:LASTEXITCODE = 0 }
				else { powershell -NoProfile -ExecutionPolicy Bypass -File scripts\fork\tests\cleanup_test.ps1 }
			} },
		@{ Name = 'detached launch test'; Dir = '.'; Cmd = { powershell -NoProfile -ExecutionPolicy Bypass -File scripts\fork\tests\detached_test.ps1 } },
		# Deno doesn't know Vite's import.meta.glob (src/lib/i18n.ts).
		@{ Name = 'deno check'; Dir = '.'; Area = $frontend; Cmd = { deno check src }; KnownUpstream = $true },
		@{ Name = 'svelte-check'; Dir = '.'; Area = $frontend; Cmd = { deno task check } }
	)
	# fork: whisper.cpp (push-to-talk plugin) needs CMake, and libclang to generate Windows bindings.
	# Without them build.ts skips the plugin, so its test steps are skipped too.
	$skipWhisper = -not $runWhisper
	if (-not $skipWhisper) {
		if (-not $env:LIBCLANG_PATH -and (Test-Path "$env:ProgramFiles\LLVM\bin\libclang.dll")) { $env:LIBCLANG_PATH = "$env:ProgramFiles\LLVM\bin" }
		if (-not $env:LIBCLANG_PATH) { $skipWhisper = $true; Write-Warning 'libclang (LLVM) not found: skipping push-to-talk plugin steps (install: winget install LLVM.LLVM).' }
		if (-not (Get-Command cmake -ErrorAction SilentlyContinue)) {
			$vsCmake = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft Visual Studio\*\*\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe", "$env:ProgramFiles\Microsoft Visual Studio\*\*\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
			if ($vsCmake) { $env:PATH = "$($vsCmake.DirectoryName);$env:PATH" }
			else { $skipWhisper = $true; Write-Warning 'CMake not found: skipping push-to-talk plugin steps (install: winget install Kitware.CMake).' }
		}
	}
	if ($skipWhisper) { $steps = @($steps | Where-Object { $_.Name -notlike 'whisper plugin*' }) }
	# fork: clang needs the MSVC / Windows SDK headers to generate whisper.cpp bindings (build.ts finds them).
	elseif (-not $env:BINDGEN_EXTRA_CLANG_ARGS) {
		$clangArgs = deno run --allow-read --allow-env plugins\com.guybnd.aideck.whisper.sdPlugin\build.ts --clang-args
		if ($clangArgs) { $env:BINDGEN_EXTRA_CLANG_ARGS = "$clangArgs".Trim() }
	}
	if ($quickOn) {
		$skipped = @(); $keep = @()
		foreach ($s in $steps) {
			$hit = -not $s.Area
			foreach ($a in @($s.Area)) { if ($a -and ($changedFiles | Where-Object { $_ -like "$a*" })) { $hit = $true } }
			if ($hit) { $keep += $s } else { $skipped += $s.Name }
		}
		$steps = $keep
		if ($skipped) { Write-Host "-Quick: untouched, skipped: $($skipped -join ', ') (ship.ps1 runs everything)" -ForegroundColor DarkGray }
	}
	$root = Get-Location
	$failed = @(); $known = @()
	foreach ($s in $steps) {
		Write-Host "== $($s.Name)" -ForegroundColor Cyan
		Push-Location (Join-Path $root $s.Dir)
		& $s.Cmd
		$code = $LASTEXITCODE
		Pop-Location
		if ($code -ne 0) {
			if ($s.KnownUpstream) { $known += $s.Name; Write-Host "KNOWN UPSTREAM FAILURE: $($s.Name)" -ForegroundColor Yellow }
			else { $failed += $s.Name; Write-Host "FAILED: $($s.Name)" -ForegroundColor Red }
		}
	}
	if ($known) { Write-Host "Known upstream failures (not blocking): $($known -join ', ')" -ForegroundColor Yellow }
	if ($failed) { Write-Host "FAILED: $($failed -join ', ')" -ForegroundColor Red; exit 1 }
	Write-Host 'All local checks passed.' -ForegroundColor Green
	exit 0
}

# 5173 belongs to other Vite apps on Guy's PC (woke); never take it.
if ($Port -eq 5173) { Write-Host 'Port 5173 is reserved for other apps; pick another -Port.' -ForegroundColor Red; exit 1 }

# Own port + strictPort: upstream's default 5173 clashes with other Vite apps, and
# without strictPort the window would silently load whatever app holds 5173.
$devConfig = Join-Path $PSScriptRoot 'tauri.dev.json'
if ($Port -ne 5199) {
	$devConfig = Join-Path $env:TEMP "opendeck-dev-$Port.json"
	@{ build = @{ beforeDevCommand = "deno task dev --port $Port --strictPort"; devUrl = "http://localhost:$Port" } } | ConvertTo-Json -Depth 3 | Set-Content -Encoding ASCII $devConfig
}

if ($Restart -and $WhenIdle -gt 0) {
	# fork: queued by ship.ps1 after a merge (Guy approved idle restarts, 2026-12-01). One waiter at a time: a second
	# one exits, since this one pulls the latest main when it fires. Windows idle = no keyboard/mouse input; deck
	# presses don't count, so a swap can land while only the deck is in use (it's ~10 s once built).
	$restartLock = $null
	if (-not $Pulled) {
		New-Item -ItemType Directory -Force (Join-Path $env:LOCALAPPDATA 'aideck') | Out-Null
		try { $restartLock = [IO.File]::Open((Join-Path $env:LOCALAPPDATA 'aideck\restart.lock'), 'OpenOrCreate', 'ReadWrite', 'None') }
		catch { Write-Host 'An idle restart is already queued; it will pick up this change.'; exit 0 }
	}
	$waitUntilIdle = {
		$since = Get-Date
		while ([AideckWin]::IdleSeconds() -lt ($WhenIdle * 60)) {
			if (((Get-Date) - $since).TotalHours -gt 12) { Write-Host 'Not idle for 12 h; giving up.'; exit 1 }
			Start-Sleep -Seconds 15
		}
	}
	if (-not $Pulled) {
		Write-Host "$(Get-Date -Format s) waiting until idle $WhenIdle min"
		& $waitUntilIdle
		Write-Host "$(Get-Date -Format s) idle; restarting"
	}
}

if ($Restart -and $Pull -and -not $Pulled) {
	# Fast-forward this checkout to origin/main, only if it's on main and clean (never clobbers local work).
	$ErrorActionPreference = 'Continue'
	$onMain = (git symbolic-ref --short -q HEAD) -eq 'main'
	$before = git rev-parse HEAD
	if ($onMain -and -not (git status --porcelain --untracked-files=no)) {
		git fetch --quiet origin main
		git merge --ff-only --quiet origin/main
		if ($LASTEXITCODE -ne 0) { Write-Host 'Could not fast-forward to origin/main; restarting what is checked out.' -ForegroundColor Yellow }
	} else { Write-Host 'Checkout is not a clean main; restarting what is checked out.' -ForegroundColor Yellow }
	$ErrorActionPreference = 'Stop'
	# The pull may have changed this script, but PowerShell runs the copy it loaded hours ago (that's how the
	# 2026-12-02 restart still ran the bare `cargo build` #60 had just fixed). Hand off to the pulled one; it skips
	# the lock (still held here), the first idle wait and the pull.
	if ((git rev-parse HEAD) -ne $before) {
		Write-Host "Pulled $((git rev-parse --short HEAD)); continuing with the updated dev.ps1."
		$next = @{ Restart = $true; Pulled = $true; WhenIdle = $WhenIdle; Port = $Port; IncludeInstalled = $IncludeInstalled }
		& $PSCommandPath @next
		exit $LASTEXITCODE
	}
}

if ($Restart) {
	# Only one OpenDeck can run (single-instance plugin) and own the deck. Stop dev builds only: an opendeck.exe
	# under a cargo target dir (any checkout or worktree). The installed app needs -IncludeInstalled.
	# Exact name: plugin processes (opendeck-akp03-win, opendeck-starterpack, aideck-claude, aideck-whisper) exit with their host.
	$all = @(Get-Process -Name 'opendeck' -ErrorAction SilentlyContinue)
	$dev = @($all | Where-Object { $_.Path -match '\\target\\(debug|release)\\(build\\opendeck\\[^\\]+\\out\\)?opendeck(-old[-\d]*)?\.exe$' })
	$installed = @($all | Where-Object { $dev -notcontains $_ })
	# Stale Vite dev server left on our port by an earlier run (deno/node only).
	$portProcs = @(Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue | Select-Object -ExpandProperty OwningProcess -Unique | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
	# Check before stopping anything, so a refusal never leaves the dev app dead without a relaunch.
	$blocker = $portProcs | Where-Object { $_.Name -notmatch '^(deno|node)$' } | Select-Object -First 1
	if ($blocker) { Write-Host "Port $Port is held by $($blocker.Name) ($($blocker.Id)), not a dev server. Pick another -Port." -ForegroundColor Red; exit 1 }
	if ($installed -and -not $IncludeInstalled) {
		Write-Host "Installed OpenDeck is running ($($installed.Path -join ', ')); the dev build would hand off to it and quit. Quit it or pass -IncludeInstalled." -ForegroundColor Red
		exit 1
	}
	# Build first while the current app keeps running, so Guy is never left without one for a long
	# (e.g. CUDA) build; tauri dev then finds everything built and just starts. A running exe from
	# this checkout can't be overwritten, but Windows lets it be renamed out of the way.
	# Cargo (1.100+) links into target\debug\build\opendeck\<hash>\out\opendeck.exe and hard-links that to
	# target\debug\opendeck.exe, so the running image is both files: rename every opendeck.exe under the target
	# that's locked (only a running image is), or the link step fails with LNK1104 (2026-12-02).
	$target = Join-Path (Get-Location).Path 'src-tauri\target\debug'
	Get-ChildItem $target -Recurse -Filter 'opendeck-old-*.exe' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
	$exes = @(Get-Item (Join-Path $target 'opendeck.exe') -ErrorAction SilentlyContinue) + @(Get-ChildItem (Join-Path $target 'build\opendeck') -Recurse -Filter 'opendeck.exe' -ErrorAction SilentlyContinue)
	foreach ($f in $exes) {
		try { ([IO.File]::Open($f.FullName, 'Open', 'ReadWrite', 'None')).Dispose(); continue } catch { }
		Rename-Item $f.FullName "opendeck-old-$([DateTime]::Now.Ticks).exe" -ErrorAction SilentlyContinue
		if (Test-Path $f.FullName) { Write-Host "Could not move the running $($f.FullName) aside; the build will fail to link." -ForegroundColor Yellow }
	}
	Write-Host 'Building before the swap (the running app stays up)...'
	$me = Get-Process -Id $PID
	$priority = $me.PriorityClass
	try { $me.PriorityClass = 'BelowNormal' } catch { }
	Push-Location src-tauri
	# Same features as `tauri dev`, so it reuses this build. Through cmd with 2>&1: under -WhenIdle the output is
	# redirected (*> log), and PS 5.1 with 'Stop' then turns cargo's first stderr line ("Compiling...") into a
	# terminating error that never reaches the log. That silently killed both idle restarts on 2026-12-02.
	cmd /c "cargo build --no-default-features 2>&1"
	$built = $LASTEXITCODE -eq 0
	Pop-Location
	try { $me.PriorityClass = $priority } catch { }
	if (-not $built) { Write-Host 'Build failed; the running app was left alone.' -ForegroundColor Red; exit 1 }
	# Guy may have come back during the build: wait for idle again before the swap.
	if ($WhenIdle -gt 0) { & $waitUntilIdle }

	foreach ($p in $dev) { Write-Host "Stopping dev OpenDeck $($p.Id) $($p.Path)"; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
	foreach ($p in $installed) { Write-Host "Stopping installed OpenDeck $($p.Id) $($p.Path)"; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
	foreach ($p in $portProcs) { Write-Host "Stopping dev server $($p.Name) $($p.Id) on port $Port"; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
	# Launcher shells from earlier -Restart runs (older ones stayed open with -NoExit).
	$launchers = @(Get-CimInstance Win32_Process -Filter "Name = 'powershell.exe'" -ErrorAction SilentlyContinue |
		Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine -match 'deno task tauri dev' })
	foreach ($p in $launchers) { Write-Host "Closing old dev launcher window $($p.ProcessId)"; Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
	Start-Sleep -Milliseconds 500

	# Launch detached in a hidden shell, outside the caller's job (an agent session's job is killed when the
	# session ends, which would take the dev app with it). Output goes to a log; the shell exits with the app.
	$root = (Get-Location).Path
	$logDir = Join-Path $env:LOCALAPPDATA 'opendeck\logs'
	New-Item -ItemType Directory -Force $logDir | Out-Null
	$log = Join-Path $logDir "dev-$Port.log"
	$cmd = "Set-Location '$root'; & { deno install --frozen; deno task tauri dev --config '$devConfig' } *> '$log'"
	. (Join-Path $PSScriptRoot 'detached.ps1')
	$procId = Start-Detached $cmd $root
	Write-Host "Dev app starting from $root on port $Port (hidden, PID $procId); output in $log. First Rust build can take minutes." -ForegroundColor Green
	exit 0
}

# Installed OpenDeck holds the deck and shares %APPDATA%\opendeck, so close it first.
Get-Process | Where-Object Name -match '^opendeck' | Stop-Process -Force -ErrorAction SilentlyContinue

deno install --frozen
deno task tauri dev --config $devConfig
