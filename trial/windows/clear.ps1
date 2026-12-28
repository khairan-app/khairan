# Clears the desktop of what a new machine shows on its own: Windows 11 asks its privacy questions over everything.
param([string]$Out)
$ErrorActionPreference = 'Continue'
. (Join-Path $PSScriptRoot 'windows.ps1')
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
function Seen([string]$When) {
    Write-Host "--- $When"
    foreach ($w in [Desk]::Visible()) { Write-Host "  $((Get-Process -Id $w.Pid -ErrorAction SilentlyContinue).ProcessName) [$($w.Class)] '$($w.Title)' $($w.Rect)$(if ($w.Front) { ' FRONT' })" }
}
Seen 'before'
[Desk]::Picture("$Out\00-desktop-before.png")
if ([Desk]::Visible() | Where-Object { $_.Class -eq 'Shell_OOBEProxy' }) {
    reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\OOBE /v DisablePrivacyExperience /t REG_DWORD /d 1 /f | Out-Null
    reg add HKCU\SOFTWARE\Policies\Microsoft\Windows\OOBE /v DisablePrivacyExperience /t REG_DWORD /d 1 /f | Out-Null
    reg add HKCU\Software\Microsoft\Windows\CurrentVersion\Privacy /v PrivacyConsentStatus /t REG_DWORD /d 1 /f | Out-Null
    reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v PrivacyConsentStatus /t REG_DWORD /d 1 /f | Out-Null
    reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v SkipMachineOOBE /t REG_DWORD /d 1 /f | Out-Null
    reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\OOBE /v SkipUserOOBE /t REG_DWORD /d 1 /f | Out-Null
    Get-Process | Where-Object { $_.ProcessName -match 'OOBE|WWAHost|CloudExperienceHost|WebExperienceHost|msoobe|FirstLogonAnim' } | ForEach-Object { Write-Host "  ends $($_.ProcessName)"; $_ | Stop-Process -Force -ErrorAction SilentlyContinue }
    Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep 6
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 6 }
}
# Microsoft Edge asks its first questions over everything, and takes the keyboard.
reg add HKLM\SOFTWARE\Policies\Microsoft\Edge /v HideFirstRunExperience /t REG_DWORD /d 1 /f | Out-Null
reg add HKLM\SOFTWARE\Policies\Microsoft\Edge /v StartupBoostEnabled /t REG_DWORD /d 0 /f | Out-Null
reg add HKLM\SOFTWARE\Policies\Microsoft\Edge /v BackgroundModeEnabled /t REG_DWORD /d 0 /f | Out-Null
# OneDrive asks to sign in, over everything too.
reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\OneDrive /v DisableFileSyncNGSC /t REG_DWORD /d 1 /f | Out-Null
reg delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v OneDrive /f 2>$null | Out-Null
reg delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v OneDriveSetup /f 2>$null | Out-Null
Get-Process OneDrive* -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "  ends $($_.ProcessName) ($($_.Id))"; $_ | Stop-Process -Force -ErrorAction SilentlyContinue }
Get-Process msedge -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "  ends msedge ($($_.Id))"; $_ | Stop-Process -Force -ErrorAction SilentlyContinue }
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Sleep 2
Seen 'after'
[Desk]::Picture("$Out\00-desktop.png")
exit 0
