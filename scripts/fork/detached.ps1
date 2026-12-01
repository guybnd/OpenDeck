# fork: dot-source me. Start-Detached launches a hidden powershell that outlives whoever started it.
# Why: a Claude Code session runs its shell (and every Start-Process child) inside a Windows job object, and
# ending the session kills that job. The idle restart ship.ps1 queued at 02:12 on 2026-12-02 died 3 s into its
# cargo build that way, leaving the app on the old build. Win32_Process.Create starts the process from the WMI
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
