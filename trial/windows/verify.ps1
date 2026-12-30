# Why the published script refuses the published signature here: the same check in consoles of several code pages.
param([string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$os = Get-CimInstance Win32_OperatingSystem
Write-Host "$($os.Caption) $($os.Version), $env:PROCESSOR_ARCHITECTURE"
$pages = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Nls\CodePage'
Write-Host "Windows itself: OEM $($pages.OEMCP), ANSI $($pages.ACP)"
Write-Host "this console, untouched: $(cmd /c chcp)"
$folder = Join-Path $env:TEMP 'verify'
New-Item -ItemType Directory -Force $folder | Out-Null
foreach ($f in 'install.ps1', 'SHA256SUMS', 'SHA256SUMS.sig') { & curl.exe -fsSL -o (Join-Path $folder $f) "https://github.com/khairan-app/khairan/releases/latest/download/$f"; if ($LASTEXITCODE) { throw "$f`: curl $LASTEXITCODE" } }
$one = Join-Path $PSScriptRoot 'verify-one.ps1'
foreach ($page in 850, 437, 1252, 65001) {
    foreach ($shell in 'powershell', 'pwsh') {
        foreach ($extra in '', '-Fixed') {
            Write-Host "--- chcp $page, $shell $extra"
            cmd /c "chcp $page >nul & $shell -NoProfile -ExecutionPolicy Bypass -File `"$one`" -Folder `"$folder`" $extra 2>&1" | ForEach-Object { "  $_" } | Write-Host
        }
    }
}
