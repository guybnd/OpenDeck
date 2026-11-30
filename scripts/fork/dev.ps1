# fork: fast local dev loop on Windows (Windows PowerShell 5.1 compatible). Run from the repo root:
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1          # hot-reload dev build
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Check   # prerequisites only
#   powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Test    # local build + lint + tests, run before every PR
param([switch]$Check, [switch]$Test)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')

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
	# Same bar as upstream's contribution checklist, plus cargo test. Stops at first failure.
	$steps = @(
		@{ Name = 'deno install'; Dir = '.'; Cmd = { deno install --frozen } },
		@{ Name = 'cargo fmt'; Dir = 'src-tauri'; Cmd = { cargo fmt --check } },
		@{ Name = 'cargo clippy'; Dir = 'src-tauri'; Cmd = { cargo clippy --all-targets -- -D warnings } },
		@{ Name = 'cargo test'; Dir = 'src-tauri'; Cmd = { cargo test } },
		@{ Name = 'deno lint'; Dir = '.'; Cmd = { deno lint } },
		@{ Name = 'deno check'; Dir = '.'; Cmd = { deno check src } },
		@{ Name = 'svelte-check'; Dir = '.'; Cmd = { deno task check } }
	)
	$root = Get-Location
	foreach ($s in $steps) {
		Write-Host "== $($s.Name)" -ForegroundColor Cyan
		Push-Location (Join-Path $root $s.Dir)
		& $s.Cmd
		$code = $LASTEXITCODE
		Pop-Location
		if ($code -ne 0) { Write-Host "FAILED: $($s.Name)" -ForegroundColor Red; exit $code }
	}
	Write-Host 'All local checks passed.' -ForegroundColor Green
	exit 0
}

# Installed OpenDeck holds the deck and shares %APPDATA%\opendeck, so close it first.
Get-Process | Where-Object Name -match '^opendeck' | Stop-Process -Force -ErrorAction SilentlyContinue

deno install --frozen
deno task tauri dev
