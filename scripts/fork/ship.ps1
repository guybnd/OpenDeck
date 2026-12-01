# fork: the one command that lands a PR (Windows PowerShell 5.1). Run it from the task worktree, on the PR's branch:
#   powershell -ExecutionPolicy Bypass -File scripts\fork\ship.ps1             # test on latest main, merge, clean up, queue a restart
#   powershell -ExecutionPolicy Bypass -File scripts\fork\ship.ps1 -Pr 52      # PR number (default: the open PR for this branch)
#   ... -NoRestart  # merged work that needs no app restart (docs, scripts)   ... -NoCleanup
# Why: threads used to merge after testing an older main, so main broke and every other thread failed and re-ran.
# Here merges go one at a time (a lock), each branch is tested with the latest main merged in, and the PR is merged
# only if main hasn't moved since that test (otherwise it re-merges and re-tests, warm, up to -MaxRounds).
# Then it runs cleanup.ps1 and queues one idle restart of the dev app (dev.ps1 -Restart -Pull -WhenIdle).
param([int]$Pr = 0, [switch]$NoCleanup, [switch]$NoRestart, [int]$IdleMinutes = 2, [int]$MaxRounds = 3, [int]$LockWaitMinutes = 90)
$ErrorActionPreference = 'Continue' # PS 5.1 turns native stderr into errors under Stop
Set-Location (Join-Path $PSScriptRoot '..\..')
$root = (Get-Location).Path
$repo = 'guybnd/OpenDeck'
# Loaded now: cleanup below may delete this worktree (and this script's folder) before the restart is queued.
. (Join-Path $PSScriptRoot 'detached.ps1')

function Fail([string]$msg, [int]$code = 1) { Write-Host "SHIP FAILED: $msg" -ForegroundColor Red; exit $code }
function Git1 { $o = & git @args 2>$null; if ($LASTEXITCODE -ne 0) { return $null }; "$(@($o)[0])".Trim() }

$branch = Git1 rev-parse --abbrev-ref HEAD
if (-not $branch -or $branch -in @('HEAD', 'main', 'master', 'flux-data')) { Fail "run it on the PR's branch, not '$branch'." }
if (git status --porcelain) { Fail 'uncommitted or untracked changes: commit them first (ship tests and merges what is committed).' }

if (-not $Pr) {
	$Pr = [int](gh api "repos/$repo/pulls?state=open&head=guybnd:$branch" --jq '.[0].number // 0')
	if (-not $Pr) { Fail "no open PR for $branch. Push and open one first." }
}
$prBase = gh api "repos/$repo/pulls/$Pr" --jq '.base.ref'
$prState = gh api "repos/$repo/pulls/$Pr" --jq '.state'
if ($prBase -ne 'main' -or $prState -ne 'open') { Fail "PR #$Pr is $prState into '$prBase'; expected an open PR into main." }
Write-Host "Shipping PR #$Pr ($branch)" -ForegroundColor Cyan

# Merge queue: one ship at a time across all worktrees. The OS drops the lock if this process dies.
$lockPath = Join-Path $env:LOCALAPPDATA 'aideck\ship.lock'
New-Item -ItemType Directory -Force (Split-Path $lockPath) | Out-Null
$lock = $null; $deadline = (Get-Date).AddMinutes($LockWaitMinutes); $said = $false
while (-not $lock) {
	try { $lock = [IO.File]::Open($lockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
	catch {
		if ((Get-Date) -gt $deadline) { Fail "another ship held the merge lock for $LockWaitMinutes min." }
		if (-not $said) { Write-Host 'Another PR is shipping; waiting for it (merges go one at a time)...' -ForegroundColor Yellow; $said = $true }
		Start-Sleep -Seconds 10
	}
}

$merged = $false
for ($round = 1; $round -le $MaxRounds -and -not $merged; $round++) {
	git fetch --quiet origin main $branch
	if ($LASTEXITCODE -ne 0) { Fail 'git fetch failed.' }
	$remote = Git1 rev-parse "origin/$branch"
	if ($remote) {
		git merge-base --is-ancestor $remote HEAD
		if ($LASTEXITCODE -ne 0) { Fail "origin/$branch has commits this checkout lacks: pull them first." }
	}
	git merge --no-edit --quiet origin/main
	if ($LASTEXITCODE -ne 0) { git merge --abort 2>$null; Fail 'conflicts with main: merge origin/main, resolve, commit, run ship again.' 2 }
	$head = Git1 rev-parse HEAD
	if ($head -ne $remote) {
		git push --quiet origin "HEAD:$branch"
		if ($LASTEXITCODE -ne 0) { Fail 'git push failed.' }
	}
	$tested = Git1 rev-parse origin/main
	Write-Host "Round ${round}: full -Test of $($head.Substring(0, 9)) on main $($tested.Substring(0, 9))" -ForegroundColor Cyan
	& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'dev.ps1') -Test
	if ($LASTEXITCODE -ne 0) { Fail 'dev.ps1 -Test failed on this branch + latest main. Fix it and ship again.' }
	git fetch --quiet origin main
	if ((Git1 rev-parse origin/main) -ne $tested) { Write-Host 'main moved during the test (a merge that skipped ship?): re-testing on the new main.' -ForegroundColor Yellow; continue }
	# sha: GitHub refuses if the PR head isn't exactly what was tested.
	$out = gh api -X PUT "repos/$repo/pulls/$Pr/merge" -f merge_method=squash -f sha=$head 2>&1
	if ($LASTEXITCODE -ne 0) { Fail "GitHub refused the merge: $out" }
	$merged = $true
}
if (-not $merged) { Fail "main kept moving for $MaxRounds rounds; run ship again." }
Write-Host "Merged PR #$Pr." -ForegroundColor Green
$lock.Dispose()

$main = Split-Path (Git1 rev-parse --path-format=absolute --git-common-dir) -Parent
if (-not $NoCleanup) {
	# From the main checkout so worktree folders aren't held by this process. The caller's own shell may still sit
	# in this worktree; cleanup then keeps it ("in use") and the next ship's cleanup removes it.
	Push-Location $main
	[Environment]::CurrentDirectory = $main # the process cwd, which Push-Location doesn't move
	& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'cleanup.ps1')
	if ($LASTEXITCODE -ne 0) { Write-Host 'Cleanup left something behind (see above); the next ship retries it.' -ForegroundColor Yellow }
	Pop-Location
}

if (-not $NoRestart) {
	# Hidden and detached, so the agent isn't blocked: once Guy has been idle -IdleMinutes, it fast-forwards the main
	# checkout to origin/main, builds while the app keeps running, and swaps. One waiter at a time; a waiter that's
	# already queued picks up this merge too, because it pulls when it fires.
	$log = Join-Path $env:LOCALAPPDATA 'opendeck\logs\restart-when-idle.log'
	New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
	$dev = Join-Path $main 'scripts\fork\dev.ps1'
	# The main checkout's dev.ps1 predates -WhenIdle until it's pulled once after this script first landed.
	if (-not (Select-String -Quiet -Path $dev -Pattern 'WhenIdle')) {
		Write-Host "The main checkout's dev.ps1 is too old to queue an idle restart. Pull main there, then restart." -ForegroundColor Yellow
		exit 0
	}
	# try/catch inside the redirect: a terminating error in dev.ps1 otherwise goes to the hidden console, not the log.
	$cmd = "& { try { & '$dev' -Restart -Pull -WhenIdle $IdleMinutes } catch { 'FAILED: ' + (`$_ | Out-String) } } *> '$log'"
	# Detached from this session's job: the agent that ran ship usually ends right after, which killed the waiter.
	if (-not (Start-Detached $cmd $main)) { Write-Host 'Could not queue the idle restart; run dev.ps1 -Restart from the main checkout.' -ForegroundColor Red; exit 1 }
	Write-Host "Restart queued: the dev app updates to main once you've been idle $IdleMinutes min (log: $log)." -ForegroundColor Green
}
exit 0
