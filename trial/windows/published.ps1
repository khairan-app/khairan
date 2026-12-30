# What was published, taken as people take it. Run once the release is out.
#   -Mode script: a computer without Khairan, the command of the site or of the release notes.
#   -Mode update: the package that says 2.0.0 (-Old), which finds the release, installs it and comes back.
#   -Mode file:   the installer and what is signed about it, downloaded by hand and checked as SECURITY.md says.
param([string]$Mode, [string]$Version, [string]$Url, [string]$Old, [string]$Out, [string]$Page)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows.ps1')
New-Item -ItemType Directory -Force "$Out\pictures" | Out-Null
$Out = (Resolve-Path $Out).Path
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Khairan'
$exes = 'khairan-app.exe', 'khairan-audio.exe', 'khairan-llm.exe', 'khairan.exe'
$script:wrong = 0
function Step([string]$Name) { Write-Host "`n=== $Name" }
function Must([bool]$Ok, [string]$What) { if ($Ok) { Write-Host "PASS  $What" } else { $script:wrong++; Write-Host "FAIL  $What" } }
function Versions { ($exes | ForEach-Object { $f = Join-Path $dir $_; if (Test-Path $f) { "$_ $((Get-Item $f).VersionInfo.ProductVersion) $((Get-Item $f).Length)" } else { "$_ missing" } }) -join ', ' }
# '' while it is missing, or while the installer writes it.
function AppVersion { try { if (Test-Path "$dir\khairan-app.exe") { return [string](& "$dir\khairan-app.exe" --version | Out-String).Trim() } } catch { } return '' }
function Main { [Desk]::Visible() | Where-Object { $_.Class -eq 'Tauri Window' -and $_.Title -eq 'Khairan' } | Select-Object -First 1 }
$os = Get-CimInstance Win32_OperatingSystem
Write-Host "$($os.Caption) $($os.Version), $env:PROCESSOR_ARCHITECTURE"
powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'clear.ps1') -Out $Out

if ($Mode -eq 'script') {
    Step "The command: $Url"
    $folder = Join-Path $env:TEMP 'someone'
    New-Item -ItemType Directory -Force $folder | Out-Null
    Push-Location $folder
    # GitHub puts its consoles in UTF-8 (65001); a computer in French has 850, one in English 437.
    if ($Page -match '^[0-9]+$') { cmd /c "chcp $Page" | Write-Host } else { cmd /c chcp | Write-Host }
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    # As it is written there, in Windows PowerShell.
    # What the programs write to the error output is only a line here, as on somebody's screen.
    $ErrorActionPreference = 'Continue'
    powershell -NoProfile -Command "irm $Url -OutFile install.ps1; powershell -ExecutionPolicy Bypass -File install.ps1; exit `$LASTEXITCODE" 2>&1 | ForEach-Object { "  $_" } | Write-Host
    $ErrorActionPreference = 'Stop'
    Write-Host "exit code $LASTEXITCODE after $([int]$clock.Elapsed.TotalSeconds) s"
    Must ($LASTEXITCODE -eq 0) 'the script went to its end'
    Pop-Location
    Write-Host (Versions)
    Must ((AppVersion) -match [regex]::Escape($Version)) "the app is $Version ($(AppVersion))"
    if (-not (Main)) { Start-Process "$dir\khairan-app.exe" }
    for ($i = 0; $i -lt 60 -and -not (Main); $i++) { Start-Sleep 1 }
    Start-Sleep 3
    Must ([bool](Main)) 'its window opens'
    [Desk]::Picture("$Out\pictures\1-installed-by-the-script.png")
}

if ($Mode -eq 'update') {
    Step 'The package that this person has'
    $package = (Get-ChildItem $Old -Filter '*-setup.exe').FullName
    Start-Process $package -ArgumentList '/S' -Wait
    Write-Host "$(Split-Path $package -Leaf): $(Versions)"
    $before = AppVersion
    Must ($before -and $before -notmatch [regex]::Escape($Version)) "it is an older one ($before)"
    $key = 'HKLM:\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
    New-Item -Force $key | Out-Null
    Set-ItemProperty $key 'khairan-app.exe' '--remote-debugging-port=9222 --remote-allow-origins=*'
    $drive = Join-Path $env:TEMP 'drive'
    New-Item -ItemType Directory -Force $drive | Out-Null
    Copy-Item (Join-Path $PSScriptRoot 'published.mjs') $drive
    cmd /c "npm install --silent --no-audit --no-fund --prefix `"$drive`" playwright-core@1.66.1 2>&1"
    Start-Process "$dir\khairan-app.exe"
    Step 'Found, installed, started again'
    node (Join-Path $drive 'published.mjs') $Version "$Out\pictures"
    Must ($LASTEXITCODE -eq 0) 'the app found the release, checked it and asked to start again'
    for ($i = 0; $i -lt 90 -and (AppVersion) -notmatch [regex]::Escape($Version); $i++) { Start-Sleep 2 }
    for ($i = 0; $i -lt 60 -and -not (Main); $i++) { Start-Sleep 1 }
    Write-Host (Versions)
    Must ((AppVersion) -match [regex]::Escape($Version)) "the app is $Version ($(AppVersion))"
    Start-Sleep 5
    Must ([bool](Main)) 'it came back by itself'
    [Desk]::Picture("$Out\pictures\9-back.png")
    Get-Content (Join-Path $env:LOCALAPPDATA 'Khairan\logs\khairan.log') -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Last 60 | Write-Host
}

if ($Mode -eq 'file') {
    Step 'Downloaded by hand'
    $folder = Join-Path $env:TEMP 'downloads'
    New-Item -ItemType Directory -Force $folder | Out-Null
    Push-Location $folder
    $file = "Khairan-$Version-windows-x64-setup.exe"
    foreach ($f in $file, 'SHA256SUMS', 'SHA256SUMS.sig') { & curl.exe -fsSLO "https://github.com/khairan-app/khairan/releases/latest/download/$f"; if ($LASTEXITCODE) { throw "$f`: curl $LASTEXITCODE" } }
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLower()
    $line = Get-Content SHA256SUMS | Where-Object { $_ -match "  $([regex]::Escape($file))$" }
    Write-Host "$hash`n$line"
    Must (@($line).Count -eq 1 -and $line.StartsWith($hash)) 'its SHA-256 is the one in the list'
    Copy-Item (Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path 'crates\khairan-core\release-signers') signers
    $who = ((Get-Content signers | Where-Object { $_ -and $_ -notmatch '^#' } | Select-Object -First 1) -split ' ')[0]
    cmd /c "ssh-keygen -Y verify -f signers -I $who -n steno-release -s SHA256SUMS.sig < SHA256SUMS 2>&1" | Write-Host
    Must ($LASTEXITCODE -eq 0) 'the list is signed by the release key'
    Write-Host "Authenticode: $((Get-AuthenticodeSignature $file).Status)"
    Pop-Location
}
Write-Host "`n$script:wrong check(s) failed"
exit $script:wrong
