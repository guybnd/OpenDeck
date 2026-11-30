# fork: builds a versioned Windows release of AI Dock (Windows PowerShell 5.1 compatible). Run from any checkout:
#   powershell -ExecutionPolicy Bypass -File scripts\fork\release.ps1            # full -Test, then build
#   powershell -ExecutionPolicy Bypass -File scripts\fork\release.ps1 -SkipTest  # build only
# Output in src-tauri\target\aidock-release\<version>\:
#   AI-Dock_<version>_x64-setup.exe          NSIS installer; bundles the N3 (akp03), Claude and starter pack plugins
#   AI-Dock-Push-to-Talk_<pluginver>.streamDeckPlugin   optional push-to-talk plugin (Plugins > Install from file)
#   SHA256SUMS.txt
# Never touches the running dev app. Version = src-tauri\Cargo.toml (keep upstream major.minor, see DEV.md).
param([switch]$SkipTest)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
$root = Get-Location
# Below normal priority (inherited by child processes), so the running dev app stays smooth.
try { (Get-Process -Id $PID).PriorityClass = 'BelowNormal' } catch { }

if (-not $SkipTest) {
	powershell -ExecutionPolicy Bypass -File scripts\fork\dev.ps1 -Test
	if ($LASTEXITCODE -ne 0) { Write-Host 'Tests failed, no release built.' -ForegroundColor Red; exit 1 }
}

$version = ((Get-Content src-tauri\Cargo.toml | Select-String -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value)
$out = Join-Path $root "src-tauri\target\aidock-release\$version"
New-Item -ItemType Directory -Force $out | Out-Null
# Empty it rather than delete it: a shell sitting in the folder would block the delete.
Get-ChildItem $out | Remove-Item -Recurse -Force
Write-Host "Building AI Dock $version" -ForegroundColor Cyan

# 1. Installer, without push-to-talk (whisper build.ts honours AIDECK_SKIP_WHISPER).
$bundleDir = 'src-tauri\target\release\bundle\nsis'
if (Test-Path $bundleDir) { Remove-Item $bundleDir -Recurse -Force }
$env:AIDECK_SKIP_WHISPER = '1'
try {
	deno task tauri build --bundles nsis --config scripts/fork/tauri.release.json -- --locked
	if ($LASTEXITCODE -ne 0) { throw "tauri build failed ($LASTEXITCODE)" }
} finally { Remove-Item Env:AIDECK_SKIP_WHISPER }
$setup = Get-ChildItem $bundleDir -Filter '*-setup.exe' | Select-Object -First 1
if (-not $setup) { throw "no installer in $bundleDir" }
$plugins = Get-ChildItem 'src-tauri\target\plugins' -Directory | Select-Object -ExpandProperty Name
if ($plugins -contains 'com.guybnd.aideck.whisper.sdPlugin') { throw 'push-to-talk ended up in the installer' }
foreach ($p in 'st.lynx.plugins.opendeck-akp03.sdPlugin', 'com.guybnd.aideck.claude.sdPlugin') {
	if (-not (Get-ChildItem "src-tauri\target\plugins\$p" -Recurse -Filter *.exe -ErrorAction SilentlyContinue)) { throw "$p was not built" }
}
Copy-Item $setup.FullName (Join-Path $out "AI-Dock_${version}_x64-setup.exe")

# 2. Optional push-to-talk plugin as its own file (GPU build when the CUDA toolkit is installed).
$pttDir = 'plugins\com.guybnd.aideck.whisper.sdPlugin'
$pttVersion = (Get-Content "$pttDir\assets\manifest.json" -Raw | ConvertFrom-Json).Version
$stage = Join-Path $out 'stage'
Push-Location $pttDir
try {
	deno run --lock="$stage\deno.lock" --allow-all build.ts "$stage\com.guybnd.aideck.whisper.sdPlugin" x86_64-pc-windows-msvc
	if ($LASTEXITCODE -ne 0) { throw "push-to-talk build failed ($LASTEXITCODE)" }
} finally { Pop-Location }
if (-not (Test-Path "$stage\com.guybnd.aideck.whisper.sdPlugin\x86_64-pc-windows-msvc\bin\aideck-whisper.exe")) { throw 'push-to-talk plugin was skipped (CMake or LLVM missing?)' }
$ptt = Join-Path $out "AI-Dock-Push-to-Talk_${pttVersion}.streamDeckPlugin"
# A zip whose top folder is the plugin id, as OpenDeck's "Install from file" expects.
# Windows' bsdtar by full path: a Git Bash PATH puts GNU tar first, which can't write zips.
& "$env:SystemRoot\System32\tar.exe" --format zip -c -f $ptt -C $stage com.guybnd.aideck.whisper.sdPlugin
if ($LASTEXITCODE -ne 0) { throw 'zipping push-to-talk failed' }
Remove-Item $stage -Recurse -Force

# 3. Checksums.
Get-ChildItem $out -File | Where-Object Name -ne 'SHA256SUMS.txt' | ForEach-Object {
	"$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)"
} | Set-Content (Join-Path $out 'SHA256SUMS.txt') -Encoding ascii
Get-ChildItem $out | Format-Table Name, @{ N = 'MB'; E = { [math]::Round($_.Length / 1MB, 1) } } -AutoSize
Write-Host "Release files in $out" -ForegroundColor Green
