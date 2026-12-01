# fork: scenario test for scripts\fork\cleanup.ps1 in a throwaway repo (bare origin + clone + worktrees).
# No GitHub calls: merged/open PRs come from a JSON file. Run by dev.ps1 -Test. Windows PowerShell 5.1.
$ErrorActionPreference = 'Continue'
$script = Join-Path $PSScriptRoot '..\cleanup.ps1'
$tmp = Join-Path $env:TEMP ("aidock-cleanup-test-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory $tmp | Out-Null
$fail = 0
function Git { & git.exe @args 2>&1 | Out-Null; if ($LASTEXITCODE -ne 0) { throw "git $args failed" } }
function Sha([string]$dir, [string]$rev) { (& git.exe -C $dir rev-parse $rev).Trim() }
function Check([bool]$ok, [string]$what) {
	if ($ok) { Write-Host "  ok   $what" -ForegroundColor Green } else { Write-Host "  FAIL $what" -ForegroundColor Red; $script:fail++ }
}
function HasBranch([string]$name) { & git.exe -C $repo show-ref --verify -q "refs/heads/$name"; $LASTEXITCODE -eq 0 }
function HasRemote([string]$name) { & git.exe -C $origin show-ref --verify -q "refs/heads/$name"; $LASTEXITCODE -eq 0 }

try {
	$origin = Join-Path $tmp 'origin.git'; $repo = Join-Path $tmp 'aideck'; $wts = Join-Path $repo '.worktrees'
	Git init -q --bare -b main $origin
	Git clone -q $origin $repo
	Git -C $repo config user.email t@t; Git -C $repo config user.name t
	Set-Content (Join-Path $repo '.gitignore') "/.worktrees`n/target"
	Git -C $repo add -A; Git -C $repo commit -q -m init; Git -C $repo push -q origin HEAD:main
	Git -C $repo fetch -q origin

	function NewWt([string]$name, [int]$commits) {
		$p = Join-Path $wts $name
		Git -C $repo worktree add -q $p -b "claude/$name" origin/main
		Git -C $p config user.email t@t; Git -C $p config user.name t
		for ($i = 0; $i -lt $commits; $i++) { Set-Content (Join-Path $p "$name$i.txt") $i; Git -C $p add -A; Git -C $p commit -q -m "$name $i" }
		if ($commits) { Git -C $p push -q origin "claude/$name" }
		$p
	}
	$merged = NewWt 'merged' 1                    # squash-merged PR, tip == PR head -> remove all
	New-Item -ItemType Directory (Join-Path $merged 'target') | Out-Null
	Set-Content (Join-Path $merged 'target\build.bin') x  # ignored build output doesn't block removal
	$dirty = NewWt 'dirty' 1                      # merged PR but an untracked file -> keep
	Set-Content (Join-Path $dirty 'notes.txt') 'unsaved'
	$fresh = NewWt 'fresh' 0                      # just cut from main, no commits -> keep (too new)
	$wip = NewWt 'wip' 1                          # no PR, unmerged -> keep
	$after = NewWt 'after' 2                      # PR merged at commit 1, commit 2 came later -> keep
	$open = NewWt 'open' 1                        # merged once, then reopened PR on same branch -> keep
	Git -C $repo branch claude/gone-local origin/main  # plain branch, PR merged at its tip -> delete
	$renamed = Join-Path $wts 'renamed'                # other local name, same tip as a merged PR -> remove
	Git -C $repo worktree add -q $renamed -b verify-copy claude/merged
	New-Item -ItemType Directory (Join-Path $wts 'cudaenv') | Out-Null; Set-Content (Join-Path $wts 'cudaenv\x.txt') 1  # not a worktree; '1' is a blob in git but never at x.txt -> keep
	New-Item -ItemType Directory (Join-Path $wts 'empty\sub') -Force | Out-Null  # empty leftover -> remove
	New-Item -ItemType Directory (Join-Path $wts 'leftover\src-tauri\target\debug') -Force | Out-Null  # half-deleted worktree -> remove
	Set-Content (Join-Path $wts 'leftover\src-tauri\target\debug\x.exe') x
	New-Item -ItemType Directory (Join-Path $wts 'leftover\node_modules\a') -Force | Out-Null; Set-Content (Join-Path $wts 'leftover\node_modules\a\i.js') x
	New-Item -ItemType Directory (Join-Path $wts 'leftover\src') -Force | Out-Null
	Copy-Item (Join-Path $repo '.gitignore') (Join-Path $wts 'leftover\.gitignore')  # same path + content as a commit -> still removable
	New-Item -ItemType Directory (Join-Path $wts 'leftover\src-tauri\gen\schemas') -Force | Out-Null; Set-Content (Join-Path $wts 'leftover\src-tauri\gen\schemas\a.json') '{}'  # tauri output
	cmd /c mklink /J (Join-Path $wts 'leftover\node_modules\link') (Join-Path $wts 'cudaenv') | Out-Null  # deno-style link in build output
	New-Item -ItemType Directory (Join-Path $wts 'keepme\src') -Force | Out-Null; Set-Content (Join-Path $wts 'keepme\src\a.rs') 'new work'  # unsaved file -> keep
	# Squash-merged with no PR data: main gets the same change as one new commit.
	$squashed = NewWt 'squashed' 1
	Copy-Item (Join-Path $squashed 'squashed0.txt') (Join-Path $repo 'squashed0.txt')
	Git -C $repo add -A; Git -C $repo commit -q -m 'squash of claude/squashed'; Git -C $repo push -q origin HEAD:main; Git -C $repo fetch -q origin

	$prs = @(
		@{ ref = 'claude/merged'; sha = (Sha $merged HEAD); state = 'merged' },
		@{ ref = 'claude/dirty'; sha = (Sha $dirty HEAD); state = 'merged' },
		@{ ref = 'claude/after'; sha = (Sha $after HEAD~1); state = 'merged' },
		@{ ref = 'claude/open'; sha = (Sha $open HEAD); state = 'merged' },
		@{ ref = 'claude/open'; sha = (Sha $open HEAD); state = 'open' },
		@{ ref = 'claude/gone-local'; sha = (Sha $repo claude/gone-local); state = 'merged' }
	)
	$json = Join-Path $tmp 'prs.json'
	ConvertTo-Json $prs | Set-Content $json

	Write-Host '== dry run changes nothing'
	& powershell -NoProfile -ExecutionPolicy Bypass -File $script -Root $repo -PrJson $json -DryRun | Out-Host
	Check ($LASTEXITCODE -eq 0) 'dry run exits 0'
	Check ((Test-Path $merged) -and (HasBranch 'claude/merged') -and (HasRemote 'claude/merged')) 'dry run kept everything'

	Write-Host '== real run'
	& powershell -NoProfile -ExecutionPolicy Bypass -File $script -Root $repo -PrJson $json | Out-Host
	Check ($LASTEXITCODE -eq 0) 'run exits 0'
	Check (-not (Test-Path $merged)) 'merged worktree removed (with ignored build output)'
	Check (-not (HasBranch 'claude/merged')) 'merged local branch deleted'
	Check (-not (HasRemote 'claude/merged')) 'merged remote branch deleted'
	Check (-not (HasBranch 'claude/gone-local')) 'merged branch without worktree deleted'
	Check (-not (Test-Path $renamed) -and -not (HasBranch 'verify-copy')) 'other-named branch at a merged PR tip removed'
	Check (-not (Test-Path (Join-Path $wts 'leftover'))) 'leftover of a half-deleted worktree (build output only) removed'
	Check (Test-Path (Join-Path $wts 'keepme\src\a.rs')) 'leftover with real files kept'
	Check ((Test-Path (Join-Path $dirty 'notes.txt')) -and (HasBranch 'claude/dirty')) 'dirty worktree + its local branch kept'
	Check (-not (HasRemote 'claude/dirty')) 'its merged remote branch still deleted'
	Check ((Test-Path $fresh) -and (HasBranch 'claude/fresh')) 'fresh branch from main kept'
	Check ((Test-Path $wip) -and (HasRemote 'claude/wip')) 'unmerged work kept'
	Check ((Test-Path $squashed) -and (HasBranch 'claude/squashed')) 'fresh squash-merged branch kept until old enough'
	Check ((Test-Path $after) -and (HasRemote 'claude/after')) 'commits after merged PR kept'
	Check ((Test-Path $open) -and (HasRemote 'claude/open')) 'branch with open PR kept'
	Check (Test-Path (Join-Path $wts 'cudaenv\x.txt')) 'non-worktree folder kept'
	Check (-not (Test-Path (Join-Path $wts 'empty'))) 'empty leftover folder removed'
	Check ((Test-Path $repo) -and (HasBranch 'main')) 'main checkout and main kept'

	Write-Host '== age threshold 0: fresh branch already in main now counts as merged'
	& powershell -NoProfile -ExecutionPolicy Bypass -File $script -Root $repo -PrJson $json -MinAgeHours 0 | Out-Host
	Check (-not (Test-Path $fresh) -and -not (HasBranch 'claude/fresh')) 'old branch already in main removed'
	Check (-not (Test-Path $squashed) -and -not (HasBranch 'claude/squashed') -and -not (HasRemote 'claude/squashed')) 'squash-merged branch without PR data removed'
	Check (Test-Path (Join-Path $wts 'cudaenv\x.txt')) 'link target outside the leftover untouched'
	Check ((Test-Path $dirty) -and (Test-Path $wip)) 'others still kept'

	Write-Host '== runs from inside a worktree'
	& powershell -NoProfile -ExecutionPolicy Bypass -File $script -Root $wip -PrJson $json -DryRun | Out-Host
	Check ($LASTEXITCODE -eq 0) 'finds the main checkout from a worktree'
} catch {
	Write-Host "ERROR: $_" -ForegroundColor Red; $fail++
} finally {
	Set-Location $env:TEMP
	cmd /c rd /s /q "$tmp" 2>&1 | Out-Null
}
if ($fail) { Write-Host "$fail cleanup check(s) failed" -ForegroundColor Red; exit 1 }
Write-Host 'cleanup.ps1: all checks passed' -ForegroundColor Green
exit 0
