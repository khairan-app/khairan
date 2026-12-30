# One console, one PowerShell: what a program is really given as its input, and what the published script says of the
# published signature. -Fixed plays the proposed correction instead of the script's own function.
param([string]$Folder, [switch]$Fixed)
$ErrorActionPreference = 'Stop'
. (Join-Path $Folder 'install.ps1')
if ($Fixed) {
    function Invoke-WithInput([string]$Exe, [string]$Arguments, [byte[]]$InputBytes) {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $Exe
        $psi.Arguments = $Arguments
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardInput = $true
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $marked = $null
        try {
            if ([Console]::InputEncoding.GetPreamble().Length -gt 0) {
                $marked = [Console]::InputEncoding
                [Console]::InputEncoding = New-Object System.Text.UTF8Encoding $false
            }
            $p = [System.Diagnostics.Process]::Start($psi)
        } finally {
            if ($marked) { [Console]::InputEncoding = $marked }
        }
        $out = $p.StandardOutput.ReadToEndAsync()
        $err = $p.StandardError.ReadToEndAsync()
        try {
            $p.StandardInput.BaseStream.Write($InputBytes, 0, $InputBytes.Length)
            $p.StandardInput.Close()
        } catch { }
        $p.WaitForExit()
        return @{ Code = $p.ExitCode; Output = ($out.Result + $err.Result) }
    }
}
$in = [Console]::InputEncoding
$mark = ($in.GetPreamble() | ForEach-Object { $_.ToString('x2') }) -join ' '
$od = Join-Path $env:ProgramFiles 'Git\usr\bin\od.exe'
$got = '?'
if (Test-Path $od) { $got = ((Invoke-WithInput $od '-A n -t x1' ([byte[]](0x61, 0x62, 0x63))).Output).Trim() }
$data = [System.IO.File]::ReadAllBytes((Join-Path $Folder 'SHA256SUMS'))
$work = Join-Path $env:TEMP ('one-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $work | Out-Null
$said = @()
foreach ($exe in @(Get-SshKeygenCandidates)) {
    try { $null = Assert-ReleaseSignature @($exe) $ReleaseSigners (Join-Path $Folder 'SHA256SUMS.sig') $data $work; $said += "accepted by $exe" }
    catch { $said += "REFUSED by $exe ($(([string]$_).Split('.')[0]))" }
}
Remove-Item -Recurse -Force $work
"PowerShell $($PSVersionTable.PSVersion) $(if ($Fixed) { 'corrected' } else { 'published' }): input $($in.CodePage), mark [$mark], 'abc' arrives as [$got], console after: $([Console]::InputEncoding.CodePage)"
$said | ForEach-Object { "    $_" }
