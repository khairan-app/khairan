# Writes every top-level window that shows itself: when, for how long, its class, its title, its program.
# Runs until the file $Stop exists.
param([string]$Log, [string]$Stop)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows.ps1')

$clock = [System.Diagnostics.Stopwatch]::StartNew()
$seen = @{}
$writer = New-Object System.IO.StreamWriter($Log, $false, (New-Object System.Text.UTF8Encoding $false))
$writer.AutoFlush = $true
# Who started a program: its parent, then the parent of that one.
function Parents([uint32]$Id) {
    $names = @()
    for ($i = 0; $i -lt 4 -and $Id; $i++) {
        $p = Get-CimInstance Win32_Process -Filter "ProcessId=$Id" -ErrorAction SilentlyContinue
        if (-not $p) { $names += "gone ($Id)"; break }
        if ($i) { $names += "$($p.Name) ($Id)" }
        $Id = $p.ParentProcessId
    }
    $names -join ' < '
}
function Say([string]$Text) { $writer.WriteLine(('{0,8:n2}  {1}' -f $clock.Elapsed.TotalSeconds, $Text)) }
Say 'watching'
try {
    while (-not (Test-Path -LiteralPath $Stop)) {
        $now = @{}
        foreach ($w in [Desk]::Visible()) {
            $now[$w.Handle] = $true
            if (-not $seen.ContainsKey($w.Handle)) {
                $program = try { (Get-Process -Id $w.Pid -ErrorAction Stop).ProcessName } catch { '?' }
                $seen[$w.Handle] = @{ At = $clock.Elapsed.TotalSeconds; Text = "$program ($($w.Pid)) [$($w.Class)] '$($w.Title)' $($w.Rect)"; Front = $false }
                Say "SHOWN   $($seen[$w.Handle].Text)"
                if ($program -notmatch '^(khairan-app|explorer|\?)$') {
                    $parents = Parents $w.Pid
                    Say "        started by $parents"
                    # The runner's agent asks for wsl every 90 seconds: its window would take the keys typed here.
                    if ($program -eq 'wsl' -and $parents -notmatch 'khairan') { Stop-Process -Id $w.Pid -Force -ErrorAction SilentlyContinue }
                }
            }
            if ($w.Front -and -not $seen[$w.Handle].Front) {
                $seen[$w.Handle].Front = $true
                Say "FRONT   $($seen[$w.Handle].Text)"
            }
        }
        foreach ($h in @($seen.Keys)) {
            if (-not $now.ContainsKey($h)) {
                Say ('GONE    after {0:n2} s: {1}' -f ($clock.Elapsed.TotalSeconds - $seen[$h].At), $seen[$h].Text)
                $seen.Remove($h)
            }
        }
        Start-Sleep -Milliseconds 30
    }
    Say 'stopped'
} catch {
    Say "FAILED  $_"
} finally {
    $writer.Close()
}
