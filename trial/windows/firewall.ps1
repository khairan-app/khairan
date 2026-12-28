# The firewall of Windows: what it says, as it is on someone's own computer, its rules for Khairan, and a call from
# another machine (a Windows container, whose calls come through the network of the computer).
param([string]$Mode, [string]$Address = '')
$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$app = Join-Path $env:LOCALAPPDATA 'Programs\Khairan\khairan-app.exe'
function Rules { Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue | Where-Object { $_.Program -match 'khairan' } | Get-NetFirewallRule }
function Told {
    foreach ($p in Get-NetFirewallProfile) { "$($p.Name): on $($p.Enabled), asks $($p.NotifyOnListen), inbound $($p.DefaultInboundAction)" }
    foreach ($c in Get-NetConnectionProfile) { "network '$($c.Name)' on $($c.InterfaceAlias): $($c.NetworkCategory)" }
    $rules = @(Rules)
    if (-not $rules) { 'no rule for Khairan' }
    foreach ($r in $rules) { "rule '$($r.DisplayName)': $($r.Direction) $($r.Action), profiles $($r.Profile), enabled $($r.Enabled)" }
}
switch ($Mode) {
    'told' { Told }
    'home' { Set-NetFirewallProfile -All -Enabled True -NotifyOnListen True; Told }
    'forget' { Rules | Remove-NetFirewallRule; Told }
    'outside' {
        if (-not (Get-Command docker -ErrorAction SilentlyContinue)) { 'no other machine here'; exit 0 }
        if ((Get-Service docker -ErrorAction SilentlyContinue).Status -ne 'Running') { Start-Service docker }
        $image = 'mcr.microsoft.com/windows/nanoserver:ltsc2025'
        if (-not (docker images -q $image 2>$null)) { docker pull -q $image 2>&1 | Out-Null }
        # 28: nobody answers, which is what the firewall does. Any other code: the app was reached (it does not speak HTTP).
        $said = docker run --rm $image curl.exe -k -m 8 -sS "https://$Address/" 2>&1
        "curl: exit code $LASTEXITCODE; $said"
    }
}
