# Plays installer.ps1 with an ordinary account: the runner's own is an administrator, for whom Windows closes and
# replaces what it refuses to most people.
param([string]$New, [string]$Old, [string]$Out)
$ErrorActionPreference = 'Stop'
$work = 'C:\trial'
New-Item -ItemType Directory -Force $Out, $work, "$work\tmp", "$work\out" | Out-Null
$Out = (Resolve-Path $Out).Path
& icacls.exe $work /grant '*S-1-1-0:(OI)(CI)F' /Q | Out-Null
Copy-Item (Get-ChildItem $New -Filter '*-setup.exe').FullName "$work\new-setup.exe"
Copy-Item (Get-ChildItem $Old -Filter '*-setup.exe').FullName "$work\old-setup.exe"
Copy-Item (Join-Path $PSScriptRoot 'installer.ps1'), (Join-Path $PSScriptRoot 'windows.ps1') $work
# A name with a space and an accent, as many people have; on Windows 11, one that this Windows has no code page for.
$name = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'Łukasz Zoé' } else { 'Zoé Martin' }
foreach ($f in 'new-setup.exe', 'old-setup.exe') { Write-Host "$f $((Get-Item "$work\$f").Length) bytes, SHA-256 $((Get-FileHash "$work\$f").Hash.ToLower())" }
$os = Get-CimInstance Win32_OperatingSystem
Write-Host "$($os.Caption) $($os.Version), $env:PROCESSOR_ARCHITECTURE"
powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'clear.ps1') -Out $Out

Get-Process SystemProperties* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
# The desktop of this session becomes the new account's (installer.ps1 opens it).
Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon' AutoRestartShell 0 -Type DWord
& taskkill.exe /F /IM explorer.exe | Out-Null

$password = ConvertTo-SecureString ('Tr1-' + [guid]::NewGuid().ToString('N').Substring(0, 8) + '!') -AsPlainText -Force
New-LocalUser -Name $name -Password $password | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $name
$account = New-Object System.Management.Automation.PSCredential("$env:COMPUTERNAME\$name", $password)
$p = Start-Process powershell.exe "-NoProfile -ExecutionPolicy Bypass -File $work\installer.ps1 -Work $work" -Credential $account -LoadUserProfile -WorkingDirectory $work `
    -RedirectStandardOutput "$work\user.txt" -RedirectStandardError "$work\user-errors.txt" -PassThru
[void]$p.Handle
if (-not $p.WaitForExit(2100000)) { & taskkill.exe /F /T /PID $p.Id | Out-Null; Write-Host 'NOT FINISHED in time' }
Get-Content "$work\user.txt" -Encoding UTF8 | Write-Host
Get-Content "$work\user-errors.txt" | Write-Host
Copy-Item "$work\out\*" $Out -Recurse -Force
exit $p.ExitCode
