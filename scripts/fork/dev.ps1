# fork: fast local dev loop on Windows. Run from the repo root:
#   pwsh -File scripts/fork/dev.ps1          # hot-reload dev build
#   pwsh -File scripts/fork/dev.ps1 -Check   # prerequisites only
param([switch]$Check)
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
if ($Check) { exit 0 }

# Installed OpenDeck holds the deck and shares %APPDATA%\opendeck, so close it first.
Get-Process | Where-Object Name -match '^opendeck' | Stop-Process -Force -ErrorAction SilentlyContinue

deno install --frozen
deno task tauri dev
