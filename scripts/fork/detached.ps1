# fork: dot-source me. Start-Detached launches a hidden powershell that outlives whoever started it.
# Why: a Claude Code session runs its shell (and every Start-Process child) inside a Windows job object, and
# tearing the session down can take the job with it, so a queued restart or a relaunched dev app must not live
# there. (The 2026-12-02 restart failures turned out to be cargo stderr under 'Stop'; see dev.ps1 -Restart.)
# Win32_Process.Create starts the process from the WMI
# service, so it is outside the caller's job (and gets a fresh user environment). Start-Process is the fallback.
function Start-Detached([string]$Command, [string]$WorkingDirectory = (Get-Location).Path) {
	$line = "powershell.exe -NoProfile -ExecutionPolicy Bypass -Command `"$($Command -replace '"', '\"')`""
	try {
		$startup = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{ ShowWindow = [uint16]0 }
		$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -ErrorAction Stop -Arguments @{
			CommandLine = $line; CurrentDirectory = $WorkingDirectory; ProcessStartupInformation = $startup
		}
		if ($r.ReturnValue -eq 0) { return [int]$r.ProcessId }
		Write-Host "Win32_Process.Create returned $($r.ReturnValue); falling back to Start-Process (dies with this session)." -ForegroundColor Yellow
	} catch {
		Write-Host "Win32_Process.Create failed ($($_.Exception.Message)); falling back to Start-Process (dies with this session)." -ForegroundColor Yellow
	}
	$p = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', $Command -WorkingDirectory $WorkingDirectory -WindowStyle Hidden -PassThru
	return $p.Id
}
