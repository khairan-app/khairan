# The package installed, updated in every way and removed, as an ordinary user, while the app and an agent's command line
# run. $Work holds new-setup.exe (the package to try) and old-setup.exe (the one that this person already has).
param([string]$Work)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$env:TEMP = "$Work\tmp"; $env:TMP = "$Work\tmp"
. (Join-Path $PSScriptRoot 'windows.ps1')
$out = "$Work\out"
$new = "$Work\new-setup.exe"; $old = "$Work\old-setup.exe"
$local = [Environment]::GetFolderPath('LocalApplicationData')
$dir = "$local\Programs\Khairan"; $data = "$local\Khairan"
$exes = 'khairan-app.exe', 'khairan.exe', 'khairan-audio.exe', 'khairan-llm.exe'
$id = [Security.Principal.WindowsIdentity]::GetCurrent()
Write-Host "code page $([Text.Encoding]::Default.WindowsCodePage)"
Write-Host "as $($id.Name.Split('\')[-1]), administrator: $((New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)); programs in $dir"

Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public class Dialog { public IntPtr Handle; public string Title; public string Texts; }
public static class Dialogs {
    delegate bool Each(IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, Each e, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr w, int id);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint rights, bool inherit, uint pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    /// The installer opens the app through the desktop's explorer: is it this account's?
    public static bool DesktopIsMine() {
        uint pid; if (GetWindowThreadProcessId(GetShellWindow(), out pid) == 0) return false;
        IntPtr h = OpenProcess(0x80, false, pid); if (h == IntPtr.Zero) return false;
        CloseHandle(h); return true;
    }
    static string Text(IntPtr w) { var s = new StringBuilder(800); GetWindowText(w, s, 800); return s.ToString(); }
    public static List<Dialog> All() {
        var found = new List<Dialog>();
        EnumWindows((w, l) => {
            var c = new StringBuilder(64); GetClassName(w, c, 64);
            if (!IsWindowVisible(w) || c.ToString() != "#32770") return true;
            var all = new StringBuilder();
            EnumChildWindows(w, (k, x) => { string t = Text(k).Trim(); if (IsWindowVisible(k) && t != "") all.Append(t).Append(" | "); return true; }, IntPtr.Zero);
            found.Add(new Dialog { Handle = w, Title = Text(w), Texts = all.ToString().Replace("\r", "").Replace("\n", " ") });
            return true;
        }, IntPtr.Zero);
        return found;
    }
    /// What the button says, when it can be pressed.
    public static string Button(IntPtr w, int id) { IntPtr b = GetDlgItem(w, id); return b != IntPtr.Zero && IsWindowVisible(b) && IsWindowEnabled(b) && IsWindowEnabled(w) ? Text(b).Replace("&", "") : ""; }
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out RECT r);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    /// The button clicked with the mouse, or by its command when something covers it.
    public static string Press(IntPtr w, int id) {
        IntPtr b = GetDlgItem(w, id); if (b == IntPtr.Zero) return "no button";
        SetForegroundWindow(w); System.Threading.Thread.Sleep(120);
        RECT r; GetWindowRect(b, out r);
        POINT p; p.X = (r.L + r.R) / 2; p.Y = (r.T + r.B) / 2;
        if (WindowFromPoint(p) != b) { PostMessage(w, 0x0111, new IntPtr(id), b); return "covered"; }
        SetCursorPos(p.X, p.Y); System.Threading.Thread.Sleep(80);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
        return "clicked";
    }
}
'@

# The account's own folders, as when someone signs in: this script was started with the runner's.
$env:USERPROFILE = [Environment]::GetFolderPath('UserProfile'); $env:USERNAME = $id.Name.Split('\')[-1]
$env:HOMEPATH = $env:USERPROFILE.Substring(2); $env:LOCALAPPDATA = $local; $env:APPDATA = [Environment]::GetFolderPath('ApplicationData')
$env:TEMP = "$local\Temp"; $env:TMP = $env:TEMP
New-Item -ItemType Directory -Force $env:TEMP | Out-Null
Remove-Item Env:KHAIRAN_* -ErrorAction SilentlyContinue

$script:wrong = 0
function Step([string]$Name) { Write-Host "`n=== $Name" }
function Must([bool]$Ok, [string]$What) { if ($Ok) { Write-Host "PASS  $What" } else { $script:wrong++; Write-Host "FAIL  $What" } }
function Picture([string]$Name) { try { [Desk]::Picture("$out\$Name.png") } catch { Write-Host "no picture: $_" } }
function Running { (Get-Process khairan* -ErrorAction SilentlyContinue | ForEach-Object { "$($_.ProcessName) ($($_.Id))" }) -join ', ' }
function Prints { ($exes | ForEach-Object { if (Test-Path "$dir\$_") { (Get-FileHash "$dir\$_").Hash.Substring(0, 12) } else { 'missing' } }) -join ' ' }
function InFolder { (Get-ChildItem $dir -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', ' }
function Shown { @([Desk]::Visible() | Where-Object { $_.Class -eq 'Tauri Window' }) }
function End-All { Get-Process khairan* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 2 }
# `-Wait` would wait for the app that the installer opens too.
function Run-It([string]$Path, [string[]]$Arguments) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process $Path -ArgumentList $Arguments -PassThru
    [void]$p.Handle
    $script:code = if ($p.WaitForExit(180000)) { $p.ExitCode } else { $p.Kill(); -1 }
    Write-Host "$(Split-Path $Path -Leaf) $($Arguments -join ' '): exit code $($script:code) after $([Math]::Round($t.Elapsed.TotalSeconds, 1)) s"
}
# A program of the package asked something from a terminal: what it answers.
function Ask([string]$Name, [string]$Arguments, [int]$Seconds = 120, [string]$Given = '') {
    $info = New-Object System.Diagnostics.ProcessStartInfo "$dir\$Name", $Arguments
    $info.UseShellExecute = $false; $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true; $info.RedirectStandardOutput = $true; $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = [Text.Encoding]::UTF8; $info.StandardErrorEncoding = [Text.Encoding]::UTF8
    $t = [Diagnostics.Stopwatch]::StartNew()
    $p = [System.Diagnostics.Process]::Start($info)
    $said = $p.StandardOutput.ReadToEndAsync(); $errors = $p.StandardError.ReadToEndAsync()
    if ($Given) { $bytes = [Text.Encoding]::UTF8.GetBytes($Given); $p.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length) }
    $p.StandardInput.Close()
    $script:code = if ($p.WaitForExit($Seconds * 1000)) { $p.ExitCode } else { & taskkill.exe /F /T /PID $p.Id | Out-Null; -1 }
    Write-Host "$Name ${Arguments}: exit code $($script:code) after $([Math]::Round($t.Elapsed.TotalSeconds, 1)) s"
    $errors.Result -split "`r?`n" | Where-Object { $_ } | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
    return $said.Result
}
# The app, then the command line that an agent keeps open as an MCP server.
function Open-Both {
    $script:app = Start-Process "$dir\khairan-app.exe" -PassThru
    for ($i = 0; $i -lt 60 -and -not (Shown); $i++) { Start-Sleep -Milliseconds 500 }
    Start-Sleep 3
    $info = New-Object System.Diagnostics.ProcessStartInfo "$dir\khairan.exe", 'mcp'
    $info.UseShellExecute = $false; $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true; $info.RedirectStandardOutput = $true; $info.RedirectStandardError = $true
    $script:mcp = [System.Diagnostics.Process]::Start($info)
    Start-Sleep 2
    $w = Shown
    Write-Host "running: $(Running); on the screen: $(($w | ForEach-Object { "$($_.Title) $($_.Rect)" }) -join ', ')"
    Must ($w.Count -gt 0 -and -not $script:app.HasExited -and -not $script:mcp.HasExited) 'the app and the command line run'
}
# Goes through the pages of a window as someone who always presses the button on the right, and answers OK when asked.
function Walk([string]$Title, [string]$Name) {
    $script:asked = @(); $pages = @(); $last = ''; $shown = $false; $gone = 0
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.Elapsed.TotalSeconds -lt 150) {
        Start-Sleep -Milliseconds 400
        $all = @([Dialogs]::All() | Where-Object { $_.Title -match $Title })
        if (-not $all) { if ($shown -and ++$gone -gt 8) { break }; continue }
        $shown = $true; $gone = 0
        $box = $all | Where-Object { $_.Texts -match 'is running' } | Select-Object -First 1
        if ($box) { Picture "$Name-asked"; $script:asked += "$($box.Texts) ($([Dialogs]::Press($box.Handle, 1)))"; Start-Sleep 1; continue }
        $button = [Dialogs]::Button($all[0].Handle, 1)
        if (-not $button) { continue }
        $new_page = $all[0].Texts -ne $last
        if ($new_page) { $last = $all[0].Texts; Picture "$Name-$($pages.Count + 1)" }
        $how = [Dialogs]::Press($all[0].Handle, 1)
        if ($new_page) { $pages += "« $button » ($how): $last" }
    }
    # Stopped halfway: what it says, then out of the way of the next case.
    [Dialogs]::All() | Where-Object { $_.Title -match $Title } | ForEach-Object { Write-Host "  still there: $($_.Texts)"; Picture "$Name-stuck" }
    Get-Process new-setup, uninstall, Un_* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    $pages | ForEach-Object { Write-Host "  page $_" }
    Write-Host "  asked: $(if ($script:asked) { $script:asked -join ' // ' } else { 'nothing' }); $([Math]::Round($t.Elapsed.TotalSeconds, 1)) s"
    Must ($shown -and $gone -gt 0) "${Name}: the window went to its end"
}

# This account's desktop, as when someone signs in (ordinary.ps1 ended the runner's).
Start-Process explorer.exe
for ($i = 0; $i -lt 40 -and -not [Dialogs]::DesktopIsMine(); $i++) { Start-Sleep -Milliseconds 500 }
$mine = [Dialogs]::DesktopIsMine()
Write-Host "the desktop is this account's: $mine"
function Comes-Back([string]$What) {
    $n = (Shown).Count
    if ($mine) { Must ($n -gt 0) $What } else { Write-Host "not judged, the desktop is another account's: $What ($n window(s))" }
}

Step 'A first install, then the same again right after the first start'
Run-It $new @('/S')
Must ($script:code -eq 0) 'installed'
$whole = Prints
Write-Host "programs: $whole; in the folder: $(InFolder)"
Open-Both
Picture '1-first-start'
Run-It $new @('/S')
Write-Host "programs: $(Prints); running: $(Running); in the folder: $(InFolder)"
Must ($script:code -eq 0) 'installed over the open app'
Must ((Prints) -eq $whole) 'every program is whole'
Must ($script:app.HasExited) 'the old app is closed'
Must (-not $script:mcp.HasExited) "the agent keeps its command line"

Step 'A recording transcribed, and the local AI, from a folder with this name'
End-All
$documents = [Environment]::GetFolderPath('MyDocuments')
New-Item -ItemType Directory -Force $documents | Out-Null
$wav = "$documents\Réunion d'équipe.wav"
Add-Type -AssemblyName System.Speech
$v = New-Object System.Speech.Synthesis.SpeechSynthesizer
$v.SelectVoice(($v.GetInstalledVoices() | ForEach-Object { $_.VoiceInfo.Name } | Where-Object { $_ -match 'Zira' } | Select-Object -First 1))
$v.SetOutputToWaveFile($wav)
$v.Speak('Good morning everyone, let us start the weekly review. The booking screen is ready, and the tests pass on every machine. We still have to choose the date of the release. I suggest Thursday, because the documentation will be finished on Wednesday evening. Does that work for you?')
$v.SetOutputToNull(); $v.Dispose()
Write-Host "$wav, $((Get-Item -LiteralPath $wav).Length) bytes"
Ask 'khairan-audio.exe' '--prefetch-models' 600 | Write-Host
Must ($script:code -eq 0) 'the speech models are there'
$said = Ask 'khairan.exe' "import `"$wav`" --confidential" 600
Write-Host $said
Must ($script:code -eq 0) 'the recording becomes a meeting'
$meeting = $said.Trim() -split '\s+' | Select-Object -Last 1
$text = Ask 'khairan.exe' "export $meeting --format txt"
Write-Host $text
Must ($text -match 'Good morning,? everyone' -and $text -match 'Thursday' -and $text -match 'Wednesday evening') 'what was said is written, from the first word to the last'
# A small model, downloaded as Khairan does it (local_model.rs), then opened by the helper.
$models = "$data\models\llm"; New-Item -ItemType Directory -Force $models | Out-Null
$model = ''
foreach ($u in 'bartowski/SmolLM2-135M-Instruct-GGUF/resolve/main/SmolLM2-135M-Instruct-Q4_K_M.gguf', 'ggml-org/models/resolve/main/tinyllamas/stories260K.gguf') {
    $file = "$models\$(Split-Path $u -Leaf)"
    & "$env:SystemRoot\System32\curl.exe" -q -fsSL --proto '=https' --proto-redir '=https' --globoff --retry 3 --max-filesize 500000000 -C - -o $file "https://huggingface.co/$u"
    Write-Host "curl: exit code $LASTEXITCODE, $((Get-Item -LiteralPath $file -ErrorAction SilentlyContinue).Length) bytes in $file"
    if ($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath $file)) { $model = $file; break }
}
& "$env:SystemRoot\System32\curl.exe" --version | Write-Host
Must ([bool]$model) 'curl writes a model in this folder'
if ($model) {
    $answer = Ask 'khairan-llm.exe' "generate --model `"$model`" --job -" 300 '{"system":"Answer in one short sentence.","user":"What is a meeting?","mode":"text","n_ctx":2048,"max_tokens":40}'
    Write-Host "the local AI: $answer"
    Must ($script:code -eq 0 -or $script:code -in 3, 4) 'the local AI opens its model and answers'
}
Ask 'khairan.exe' 'mcp call list_meetings' | Write-Host
Must ($script:code -eq 0) 'an agent reads the meetings'
Ask 'khairan.exe' 'doctor' | Write-Host

Step 'Removed, silent, everything open'
End-All
Open-Both
$un = Start-Process "$dir\uninstall.exe" -ArgumentList '/S' -PassThru -Wait
for ($i = 0; $i -lt 30 -and (Test-Path $dir); $i++) { Start-Sleep 1 }
Write-Host "exit code $($un.ExitCode); running: $(Running); left: $(InFolder)"
Must (-not (Test-Path $dir)) 'nothing is left of the programs'
Must (-not (Running)) 'nothing runs any more'
Must (Test-Path "$data\khairan.db") 'the notes are kept'

Step 'The package that this person has, open, then the new one with its window'
Run-It $old @('/S')
$had = Prints
Write-Host "programs: $had"
Must ($script:code -eq 0 -and $had -ne $whole) 'the package before is installed'
Open-Both
Picture '2-before'
Start-Process $new
Walk '^Khairan Setup' '3-window'
Write-Host "programs: $(Prints); in the folder: $(InFolder)"
Must ($script:asked.Count -eq 1) 'asked once, for the open app'
Must ((Prints) -eq $whole) 'every program is the new one'
Must ($script:app.HasExited) 'the old app is closed'
Must (-not $script:mcp.HasExited) "the agent keeps its command line"
Start-Sleep 8
Write-Host "running: $(Running)"
Comes-Back 'the app opens at the end'
Picture '4-after-the-window'

Step 'Updated from the app, which comes back'
End-All
Open-Both
Run-It $new @('/S', '/R')
Start-Sleep 10
Write-Host "programs: $(Prints); running: $(Running); in the folder: $(InFolder)"
Must ($script:code -eq 0 -and (Prints) -eq $whole -and $script:app.HasExited) 'updated'
Comes-Back 'the app comes back by itself'
Picture '5-back'

Step 'Removed with its window, the app open'
End-All
Open-Both
Start-Process "$dir\uninstall.exe"
Walk '^Khairan Uninstall' '6-removed'
for ($i = 0; $i -lt 20 -and (Test-Path $dir); $i++) { Start-Sleep 1 }
Write-Host "running: $(Running); left: $(InFolder)"
Must ($script:asked.Count -eq 1) 'asked once, for the open app'
Must (-not (Test-Path $dir)) 'nothing is left of the programs'
Must (-not (Running)) 'nothing runs any more'
Must (Test-Path "$data\khairan.db") 'the notes are kept'
Write-Host "start menu: $((Get-ChildItem ([Environment]::GetFolderPath('Programs')) -Recurse -Filter 'Khairan*' -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', '); at login: $((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).PSObject.Properties | Where-Object { $_.Name -match 'khairan' } | ForEach-Object { $_.Name })"

Write-Host "`n$($script:wrong) check(s) failed"
exit $script:wrong
