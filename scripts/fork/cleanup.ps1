# fork: the one cleanup command for agents and Guy (pre-approved in .claude\settings.local.json, so no prompts).
#   powershell -ExecutionPolicy Bypass -File scripts\fork\cleanup.ps1          # remove merged worktrees + branches
#   powershell -ExecutionPolicy Bypass -File scripts\fork\cleanup.ps1 -DryRun  # only print what it would remove
# Removes: task worktrees whose branch is merged, empty leftover folders in .worktrees, merged local branches,
# merged remote claude/* branches. Prints every removal and every skip with its reason.
# "Merged" = a merged PR whose head is the branch tip (or contains it), which catches squash merges; or the tip
# is already in origin/main AND the branch was last touched over -MinAgeHours ago (so a branch a thread just
# cut from main isn't taken). A branch with an open PR is never merged.
# Never touches: the main checkout, main/master/flux-data, worktrees with uncommitted or untracked changes,
# locked worktrees, worktrees a running process uses, folders in .worktrees that aren't worktrees.
# Windows PowerShell 5.1 compatible.
param(
	[switch]$DryRun,
	[switch]$NoRemote,         # leave remote branches alone
	[double]$MinAgeHours = 12,
	[string]$Root = '',        # any path inside the repo; default this script's checkout
	[string]$Repo = '',        # GitHub owner/name; default parsed from origin
	[string]$PrJson = '',      # tests: JSON file [{ref, sha, state: merged|open|closed}] instead of asking GitHub
	[switch]$NoFetch           # tests
)
$ErrorActionPreference = 'Continue'

function Invoke-Git {
	$out = & git @args 2>&1 | ForEach-Object { "$_" }
	[pscustomobject]@{ Ok = ($LASTEXITCODE -eq 0); Out = @($out) }
}
function Norm([string]$p) { [IO.Path]::GetFullPath($p).TrimEnd('\', '/') }

$removed = New-Object System.Collections.Generic.List[string]
$kept = New-Object System.Collections.Generic.List[string]
$errors = New-Object System.Collections.Generic.List[string]
$verb = if ($DryRun) { 'would remove' } else { 'removed' }

# --- Find the main checkout (works when run from a worktree too) ---
if (-not $Root) { $Root = $PSScriptRoot }
$common = Invoke-Git -C $Root rev-parse --path-format=absolute --git-common-dir
if (-not $common.Ok) { Write-Host "Not a git repo: $Root" -ForegroundColor Red; exit 1 }
$main = Norm (Split-Path ($common.Out[0]) -Parent)
$wtRoot = Join-Path $main '.worktrees'
$mainHead = (Invoke-Git -C $main symbolic-ref --short -q HEAD).Out | Select-Object -First 1
$protected = @('main', 'master', 'flux-data', 'HEAD') + @($mainHead | Where-Object { $_ })
Write-Host "Cleaning $main$(if ($DryRun) { ' (dry run)' })" -ForegroundColor Cyan

if (-not $NoFetch) {
	$f = Invoke-Git -C $main fetch origin --prune --quiet
	if (-not $f.Ok) { Write-Warning "git fetch failed, leaving remote branches alone: $($f.Out -join ' ')"; $NoRemote = $true }
}
$base = 'origin/main'
if (-not (Invoke-Git -C $main rev-parse --verify -q "$base^{commit}").Ok) { Write-Host "No $base; nothing is safe to judge." -ForegroundColor Red; exit 1 }

# --- PR heads: squash merges leave no ancestry, so ask GitHub which branch tips were merged ---
$mergedHeads = @{}; $openRefs = @{}; $mergedShas = @{}
function Add-Pr([string]$ref, [string]$sha, [string]$state) {
	if ($state -eq 'open') { $openRefs[$ref] = $true }
	elseif ($state -eq 'merged') { if (-not $mergedHeads[$ref]) { $mergedHeads[$ref] = @() }; $mergedHeads[$ref] += $sha; $mergedShas[$sha] = $true }
}
if ($PrJson) {
	foreach ($p in (Get-Content $PrJson -Raw | ConvertFrom-Json)) { Add-Pr $p.ref $p.sha $p.state }
} else {
	if (-not $Repo) {
		$url = (Invoke-Git -C $main remote get-url origin).Out | Select-Object -First 1
		if ($url -match 'github\.com[:/]([^/]+/[^/]+?)(\.git)?$') { $Repo = $Matches[1] }
	}
	$prsOk = $false
	if ($Repo -and (Get-Command gh -ErrorAction SilentlyContinue)) {
		$prsOk = $true
		# No double quotes in the jq: Windows PowerShell 5.1 mangles them for native commands.
		$jq = '.[] | [.head.ref, .head.sha, .state, (.merged_at != null | tostring)] | @tsv'
		for ($page = 1; $page -le 5; $page++) {
			$lines = @(& gh api "repos/$Repo/pulls?state=all&per_page=100&page=$page" --jq $jq 2>&1 | ForEach-Object { "$_" })
			if ($LASTEXITCODE -ne 0) { $prsOk = $false; Write-Warning "gh api failed: $($lines -join ' ')"; break }
			foreach ($l in $lines) {
				$c = $l -split "`t"
				if ($c.Count -lt 4) { continue }
				$state = if ($c[3] -eq 'true') { 'merged' } else { $c[2] }
				Add-Pr $c[0] $c[1] $state
			}
			if ($lines.Count -lt 100) { break }
		}
	}
	if (-not $prsOk) { Write-Warning 'No PR data from GitHub: only branches already in origin/main count as merged; remote branches left alone.'; $NoRemote = $true }
}

function Get-AgeHours([string]$ref, [string]$dir) {
	# Last touch = newest reflog entry of the ref, or the worktree folder's creation, whichever is newer.
	$newest = [datetime]::MinValue
	$r = Invoke-Git -C $main reflog show --date=unix --format=%gd -n 1 $ref
	if ($r.Ok -and ($r.Out -join '') -match '@\{(\d+)\}') { $newest = [DateTimeOffset]::FromUnixTimeSeconds([int64]$Matches[1]).LocalDateTime }
	if ($dir -and (Test-Path $dir)) { $c = (Get-Item $dir).CreationTime; if ($c -gt $newest) { $newest = $c } }
	if ($newest -eq [datetime]::MinValue) {
		$t = (Invoke-Git -C $main log -1 --format=%ct $ref).Out | Select-Object -First 1
		if ($t -match '^\d+$') { $newest = [DateTimeOffset]::FromUnixTimeSeconds([int64]$t).LocalDateTime } else { return 0 }
	}
	((Get-Date) - $newest).TotalHours
}

# Returns $null when merged, else the reason it isn't.
function Test-Merged([string]$name, [string]$sha, [string]$ref, [string]$dir) {
	if ($openRefs[$name]) { return 'has an open PR' }
	# Same commit as a merged PR's head, whatever the local name (e.g. a verify copy of a PR branch).
	if ($mergedShas[$sha]) { return $null }
	foreach ($h in @($mergedHeads[$name])) {
		if (-not $h) { continue }
		if ($h -eq $sha) { return $null }
		if ((Invoke-Git -C $main cat-file -e "$h^{commit}").Ok -and (Invoke-Git -C $main merge-base --is-ancestor $sha $h).Ok) { return $null }
	}
	if ((Invoke-Git -C $main merge-base --is-ancestor $sha $base).Ok) {
		$age = Get-AgeHours $ref $dir
		if ($age -ge $MinAgeHours) { return $null }
		return ('already in main but touched {0:N1}h ago (fresh branch?)' -f $age)
	}
	if ($mergedHeads[$name]) { return 'has commits after its merged PR' }
	'not merged'
}

# --- Worktrees ---
function Get-Worktrees {
	$list = @(); $cur = $null
	foreach ($l in (Invoke-Git -C $main worktree list --porcelain).Out) {
		if ($l -like 'worktree *') { if ($cur) { $list += $cur }; $cur = @{ Path = (Norm $l.Substring(9)); Head = ''; Branch = ''; Locked = $false; Prunable = $false } }
		elseif ($l -like 'HEAD *') { $cur.Head = $l.Substring(5) }
		elseif ($l -like 'branch *') { $cur.Branch = $l.Substring(7) -replace '^refs/heads/', '' }
		elseif ($l -like 'locked*') { $cur.Locked = $true }
		elseif ($l -like 'prunable*') { $cur.Prunable = $true }
	}
	if ($cur) { $list += $cur }
	$list
}

if (-not $DryRun) { [void](Invoke-Git -C $main worktree prune) }
$procs = @()
try { $procs = @(Get-CimInstance Win32_Process -ErrorAction Stop | Where-Object { $_.ProcessId -ne $PID }) } catch { }

$gone = @()
foreach ($wt in (Get-Worktrees)) {
	if ($wt.Path -eq $main -or $wt.Prunable) { continue }
	$label = "worktree $($wt.Path)$(if ($wt.Branch) { " [$($wt.Branch)]" } else { ' [detached]' })"
	if ($wt.Locked) { $kept.Add("$label - locked"); continue }
	if ($wt.Branch -and ($protected -contains $wt.Branch)) { $kept.Add("$label - protected branch"); continue }
	$st = Invoke-Git -C $wt.Path status --porcelain
	if (-not $st.Ok) { $kept.Add("$label - git status failed"); continue }
	if (@($st.Out | Where-Object { $_ }).Count) { $kept.Add("$label - uncommitted changes"); continue }
	$ref = if ($wt.Branch) { "refs/heads/$($wt.Branch)" } else { $wt.Head }
	$why = Test-Merged $wt.Branch $wt.Head $ref $wt.Path
	if ($why) { $kept.Add("$label - $why"); continue }
	$user = $procs | Where-Object { ("$($_.ExecutablePath)" -like "$($wt.Path)\*") -or ("$($_.CommandLine)" -like "*$($wt.Path)*") } | Select-Object -First 1
	if ($user) { $kept.Add("$label - in use by $($user.Name) ($($user.ProcessId))"); continue }
	if (-not $DryRun) {
		$r = Invoke-Git -C $main worktree remove $wt.Path
		# Verified clean above; --force only gets past ignored build output git sometimes balks at.
		if (-not $r.Ok) { $r = Invoke-Git -C $main worktree remove --force $wt.Path }
		if (Test-Path $wt.Path) { cmd /c rd /s /q "\\?\$($wt.Path)" 2>&1 | Out-Null }
		[void](Invoke-Git -C $main worktree prune)
		if (Test-Path $wt.Path) { $errors.Add("$label - could not delete the folder (file in use?)"); continue }
	}
	$removed.Add("$verb $label")
	if ($wt.Branch) { $gone += $wt.Branch }
}

# Leftover folders in .worktrees that git no longer knows (a worktree removal that half-failed on a locked file):
# delete only when empty or holding nothing but build output. Anything else is kept.
$buildDirs = @('target', 'node_modules', '.svelte-kit', 'build', 'dist', '.deno', '.vite', 'plugins-build')
function Get-LeftoverReason([string]$p) {
	if ((Get-Item $p -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { return 'is a link' }
	if (Test-Path (Join-Path $p '.git')) { return "orphaned worktree (git lost track), can't check for unsaved work; delete by hand if done" }
	$errs = $null
	$items = @(Get-ChildItem $p -Recurse -Force -ErrorAction SilentlyContinue -ErrorVariable errs)
	if ($errs) { return "couldn't read all of it" }
	if ($items | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }) { return 'contains links' }
	foreach ($f in ($items | Where-Object { -not $_.PSIsContainer })) {
		$parts = $f.FullName.Substring($p.Length).Trim('\') -split '\\'
		if ($parts.Count -lt 2 -or -not ($parts[0..($parts.Count - 2)] | Where-Object { $buildDirs -contains $_ })) { return "not a worktree, has files like $($f.FullName.Substring($p.Length + 1))" }
	}
	$null
}
if (Test-Path $wtRoot) {
	$registered = @((Get-Worktrees) | ForEach-Object { $_.Path })
	foreach ($d in (Get-ChildItem $wtRoot -Directory -Force)) {
		$p = Norm $d.FullName
		if ($registered -contains $p -or $removed -match [regex]::Escape($p)) { continue }
		$why = Get-LeftoverReason $p
		if ($why) { $kept.Add("folder $p - $why"); continue }
		if (-not $DryRun) {
			cmd /c rd /s /q "\\?\$p" 2>&1 | Out-Null
			if (Test-Path $p) { $errors.Add("leftover folder $p - could not delete (file in use?)"); continue }
		}
		$removed.Add("$verb leftover folder $p (empty or build output only)")
	}
}

# --- Local branches ---
$checkedOut = @((Get-Worktrees) | ForEach-Object { $_.Branch } | Where-Object { $_ -and ($gone -notcontains $_) })
foreach ($l in (Invoke-Git -C $main for-each-ref refs/heads --format='%(refname:short) %(objectname)').Out) {
	$name, $sha = $l -split ' ', 2
	if (-not $name -or $protected -contains $name) { continue }
	if ($checkedOut -contains $name) { $kept.Add("branch $name - checked out in a kept worktree"); continue }
	$why = Test-Merged $name $sha "refs/heads/$name" ''
	if ($why) { $kept.Add("branch $name - $why"); continue }
	if (-not $DryRun) {
		$r = Invoke-Git -C $main branch -D $name
		if (-not $r.Ok) { $errors.Add("branch $name - $($r.Out -join ' ')"); continue }
	}
	$removed.Add("$verb branch $name")
}

# --- Remote claude/* branches ---
if (-not $NoRemote) {
	foreach ($l in (Invoke-Git -C $main for-each-ref refs/remotes/origin/claude --format='%(refname:short) %(objectname)').Out) {
		$full, $sha = $l -split ' ', 2
		if (-not $full) { continue }
		$name = $full -replace '^origin/', ''
		$why = Test-Merged $name $sha "refs/remotes/$full" ''
		if ($why) { $kept.Add("remote $name - $why"); continue }
		if (-not $DryRun) {
			$r = Invoke-Git -C $main push origin --delete $name
			if (-not $r.Ok) { $errors.Add("remote $name - $($r.Out -join ' ')"); continue }
		}
		$removed.Add("$verb remote branch $name")
	}
}

Write-Host ''
if ($removed.Count) { $removed | ForEach-Object { Write-Host "  $_" -ForegroundColor Green } } else { Write-Host '  Nothing to remove.' -ForegroundColor Green }
if ($kept.Count) { Write-Host 'Kept:' -ForegroundColor Yellow; $kept | ForEach-Object { Write-Host "  $_" -ForegroundColor DarkYellow } }
if ($errors.Count) { Write-Host 'Failed:' -ForegroundColor Red; $errors | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }; exit 1 }
exit 0
