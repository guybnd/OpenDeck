# fork: test for scripts\fork\detached.ps1. Starts a real detached shell that reports whether it is in a job
# object, its working directory and a quoted argument. Run by dev.ps1 -Test. Windows PowerShell 5.1.
$ErrorActionPreference = 'Continue'
. (Join-Path $PSScriptRoot '..\detached.ps1')
$fail = 0
function Check([bool]$ok, [string]$what) {
	if ($ok) { Write-Host "  ok   $what" -ForegroundColor Green } else { Write-Host "  FAIL $what" -ForegroundColor Red; $script:fail++ }
}
$tmp = Join-Path $env:TEMP ("aidock-detached-test-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory $tmp | Out-Null
$out = Join-Path $tmp 'out.txt'
try {
	# Double quotes inside the command must survive the CommandLine quoting; single quotes are the usual case.
	$cmd = "Add-Type -TypeDefinition 'using System;using System.Runtime.InteropServices;public static class J{[DllImport(`"kernel32.dll`")]public static extern bool IsProcessInJob(IntPtr p,IntPtr j,out bool r);}'; " +
		"`$r = `$false; [void][J]::IsProcessInJob([Diagnostics.Process]::GetCurrentProcess().Handle, [IntPtr]::Zero, [ref]`$r); " +
		"@(`"inJob=`$r`", `"cwd=`$((Get-Location).Path)`", 'quote=it''s') | Set-Content '$out'"
	$id = Start-Detached $cmd $tmp
	Check ($id -gt 0) "returns a PID ($id)"
	$deadline = (Get-Date).AddSeconds(30)
	while (-not (Test-Path $out) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200 }
	$lines = @(Get-Content $out -ErrorAction SilentlyContinue)
	Check ($lines -contains 'inJob=False') "child is outside any job object ($($lines -join '; '))"
	# Leaf only: %TEMP% may be an 8.3 short path (GUY-DE~1) while the child reports the long one.
	Check (@($lines | Where-Object { $_ -like "cwd=*\$(Split-Path $tmp -Leaf)" }).Count -eq 1) 'child starts in the working directory'
	Check ($lines -contains "quote=it's") 'quotes survive'
} finally {
	Start-Sleep -Milliseconds 300
	Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
if ($fail) { Write-Host "$fail check(s) failed" -ForegroundColor Red; exit 1 }
exit 0
