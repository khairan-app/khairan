# The antivirus of an ordinary PC: GitHub's machines have it off, and leave both disks out of it.
#   -Mode on      turns it on, up to date, and proves that it watches (the harmless EICAR test file)
#   -Mode told    what it found since
param([string]$Mode = 'on', [string]$Programs = '')
$ErrorActionPreference = 'Continue'
$tool = Join-Path $env:ProgramFiles 'Windows Defender\MpCmdRun.exe'

function Status {
    $s = Get-MpComputerStatus
    Write-Host "engine $($s.AMEngineVersion), signatures $($s.AntivirusSignatureVersion) of $($s.AntivirusSignatureLastUpdated), mode $($s.AMRunningMode), real time $($s.RealTimeProtectionEnabled), behaviour $($s.BehaviorMonitorEnabled), downloads $($s.IoavProtectionEnabled), on access $($s.OnAccessProtectionEnabled)"
    $p = Get-MpPreference
    Write-Host "cloud $($p.MAPSReporting), samples $($p.SubmitSamplesConsent), unwanted apps $($p.PUAProtection), left out: $($p.ExclusionPath -join ' ') $($p.ExclusionProcess -join ' ')"
}
function Found {
    $names = @{}
    Get-MpThreat | ForEach-Object { $names["$($_.ThreatID)"] = $_.ThreatName }
    Get-MpThreatDetection | ForEach-Object { "$($_.InitialDetectionTime.ToString('HH:mm:ss')) $($names["$($_.ThreatID)"]) by $($_.ProcessName): $($_.Resources -join ' ; ')" }
}

if ($Mode -eq 'on') {
    Write-Host '--- before'; Status
    $left = (Get-MpPreference).ExclusionPath
    if ($left) { Remove-MpPreference -ExclusionPath $left }
    # As on a new PC, but for the samples: none is ever sent.
    Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -DisableScriptScanning $false -DisableArchiveScanning $false -DisableIntrusionPreventionSystem $false
    Set-MpPreference -MAPSReporting Advanced -SubmitSamplesConsent NeverSend -PUAProtection Enabled -CloudBlockLevel Default
    Start-Service WinDefend -ErrorAction SilentlyContinue
    & $tool -SignatureUpdate | Select-Object -Last 3 | Write-Host
    Start-Sleep 10
    Write-Host '--- after'; Status
    & $tool -ValidateMapsConnection | Select-Object -Last 2 | Write-Host
    # The test file of every antivirus, in two halves so that this script is not taken for it.
    $witness = Join-Path $env:TEMP 'witness.com'
    [IO.File]::WriteAllText($witness, 'X5O!P%@AP[4\PZX54(P^)7CC)7}$EICAR-STANDARD-' + 'ANTIVIRUS-TEST-FILE!$H+H*')
    Start-Sleep 8
    try { [void][IO.File]::ReadAllText($witness); $read = $true } catch { $read = $false }
    Start-Sleep 5
    $found = @(Found)
    $found | ForEach-Object { Write-Host "  $_" }
    Write-Host "$(if ($found -match 'EICAR') { 'PASS' } else { 'FAIL' })  the antivirus watches  (test file read: $read)"
    if ($Programs) {
        $package = Get-ChildItem $Programs -Filter '*-setup.exe' | Select-Object -First 1
        # As a browser marks what it downloads.
        Set-Content -LiteralPath $package.FullName -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
        & $tool -Scan -ScanType 3 -File $package.FullName -DisableRemediation | Write-Host
        Write-Host "$(if ($LASTEXITCODE -eq 0) { 'PASS' } else { 'FAIL' })  the installer is not suspicious  (code $LASTEXITCODE)"
        # Windows asks before it opens such a file, and nobody answers here.
        Unblock-File -LiteralPath $package.FullName
    }
    exit 0
}
Status
$found = @(Found | Where-Object { $_ -notmatch 'EICAR' })
$found | ForEach-Object { Write-Host "  $_" }
$ours = @($found | Where-Object { $_ -match 'khairan' })
Write-Host "$(if ($ours) { 'FAIL' } else { 'PASS' })  nothing of Khairan was taken for a threat  ($($found.Count) other detection(s))"
foreach ($folder in "$env:LOCALAPPDATA\Programs\Khairan", "$env:LOCALAPPDATA\Khairan") {
    if (Test-Path $folder) {
        & $tool -Scan -ScanType 3 -File $folder -DisableRemediation | Select-Object -Last 2 | Write-Host
        Write-Host "$(if ($LASTEXITCODE -eq 0) { 'PASS' } else { 'FAIL' })  nothing suspicious in $folder  (code $LASTEXITCODE)"
    }
}
exit 0
