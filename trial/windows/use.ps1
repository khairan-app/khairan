# Installs the package as it is given to people and uses it (drive.mjs), with a sound card, a stand-in call and a
# stand-in Claude Code. Nothing in the app is changed for the trial.
param([string]$Programs, [string]$Out, [string]$Steps = '')

$ErrorActionPreference = 'Stop'
# PowerShell drops an empty argument.
if ($Steps -eq 'all') { $Steps = '' }
. (Join-Path $PSScriptRoot 'windows.ps1')
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
function Step([string]$Name) { Write-Host "`n=== $Name" }

Step 'Machine'
$os = Get-CimInstance Win32_OperatingSystem
Write-Host "$($os.Caption) $($os.Version), $env:PROCESSOR_ARCHITECTURE"
$mic = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone'
New-Item -Force $mic, "$mic\NonPackaged" | Out-Null
Set-ItemProperty $mic Value Allow; Set-ItemProperty "$mic\NonPackaged" Value Allow
# The runner's own windows go away, as on a desktop.
powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'clear.ps1') -Out $Out

Step 'Stand-ins'
$csc = @("$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe", "$env:SystemRoot\Microsoft.NET\FrameworkArm64\v4.0.30319\csc.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$fake = Join-Path $env:USERPROFILE '.local\bin'
$voices = Join-Path $env:TEMP 'voices'
New-Item -ItemType Directory -Force $fake, $voices | Out-Null
$source = Join-Path $env:TEMP 'claude.cs'
(Get-Content (Join-Path $PSScriptRoot 'claude.cs') -Raw).Replace('$script', (Join-Path $repo 'fixtures\fake-bin\claude')).Replace('$python', (Get-Command python).Source) | Set-Content -Encoding UTF8 $source
& $csc /nologo /target:exe "/out:$fake\claude.exe" $source
& "$fake\claude.exe" --version
& $csc /nologo /target:winexe /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$voices\ms-teams.exe" (Join-Path $PSScriptRoot 'teams.cs')
Add-Type -AssemblyName System.Speech
$v = New-Object System.Speech.Synthesis.SpeechSynthesizer
$installed = $v.GetInstalledVoices() | ForEach-Object { $_.VoiceInfo.Name }
Write-Host "voices: $($installed -join ', ')"
$v.SelectVoice(($installed | Where-Object { $_ -match 'Zira' } | Select-Object -First 1))
$v.SetOutputToWaveFile("$voices\them.wav")
$v.Speak('Good morning everyone, let us start the weekly review. The booking screen is ready, and the tests pass on every machine. We still have to choose the date of the release. I suggest Thursday, because the documentation will be finished on Wednesday evening. Does that work for you?')
$v.SetOutputToNull()
if ($Steps -match 'more:') {
    $david = $installed | Where-Object { $_ -match 'David' } | Select-Object -First 1
    $zira = $installed | Where-Object { $_ -match 'Zira' } | Select-Object -First 1
    $v.SelectVoice($david)
    $v.SetOutputToWaveFile("$voices\me.wav")
    $v.Speak('Remember that the printer will deliver the posters on Tuesday morning.')
    $v.SetOutputToNull()
    $v.SetOutputToWaveFile("$voices\two.wav")
    foreach ($line in @(@($zira, 'Good morning. The booking screen is ready, and we can show it to the team this afternoon.'), @($david, 'Thank you. I still have to check the invoices, it will take me until the end of the week.'),
            @($zira, 'Fine. Then we choose the date of the release together on Friday, once your invoices are checked.'), @($david, 'Friday suits me well. I will also bring the list of the rooms and the price of each of them.'))) {
        $v.SelectVoice($line[0]); $v.Speak($line[1])
    }
    $v.SetOutputToNull()
    [Desk]::Picture("$voices\plan.png")
    # ffmpeg only makes the files here: Khairan does not find it.
    $zip = Join-Path $env:TEMP 'ffmpeg.zip'; $made = Join-Path $env:TEMP 'maker'
    $build = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'winarm64' } else { 'win64' }
    & curl.exe -fsSL --retry 3 -o $zip "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-$build-gpl.zip"
    New-Item -ItemType Directory -Force $made | Out-Null
    & tar.exe -xf $zip -C $made
    $ffmpeg = (Get-ChildItem $made -Recurse -Filter ffmpeg.exe | Select-Object -First 1).FullName
    Write-Host "ffmpeg: $ffmpeg; one that Khairan could find: $((Get-Command ffmpeg -ErrorAction SilentlyContinue).Source)"
    $ErrorActionPreference = 'Continue'
    $kinds = [ordered]@{ m4a = '-c:a aac -b:a 64k'; mp3 = '-c:a libmp3lame -b:a 64k'; flac = '-c:a flac'; ogg = '-ar 44100 -ac 2 -c:a libvorbis'; aiff = '-c:a pcm_s16be'; opus = '-c:a libopus'; webm = '-c:a libopus' }
    foreach ($k in $kinds.Keys) { cmd /c "`"$ffmpeg`" -nostdin -loglevel error -y -i `"$voices\them.wav`" $($kinds[$k]) `"$voices\them.$k`" 2>&1" | Write-Host }
    foreach ($k in 'mp4', 'mov') { cmd /c "`"$ffmpeg`" -nostdin -loglevel error -y -f lavfi -i color=c=blue:s=320x180:r=10 -i `"$voices\them.wav`" -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest `"$voices\them.$k`" 2>&1" | Write-Host }
    $ErrorActionPreference = 'Stop'
    Write-Host "made: $((Get-ChildItem $voices | ForEach-Object { "$($_.Name) $($_.Length)" }) -join ', ')"
}
$v.Dispose()

Step 'Install'
$stop = Join-Path $env:TEMP 'watch.stop'
Remove-Item $stop -ErrorAction SilentlyContinue
$log = Join-Path $Out 'windows.log'
$watch = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'watch.ps1'), '-Log', $log, '-Stop', $stop)
$package = (Get-ChildItem $Programs -Filter '*-setup.exe').FullName
Write-Host "$(Split-Path $package -Leaf), $((Get-Item $package).Length) bytes, SHA-256 $((Get-FileHash $package -Algorithm SHA256).Hash.ToLower())"
$setup = Start-Process $package -ArgumentList '/S' -PassThru -Wait
Write-Host "installer: exit code $($setup.ExitCode)"
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Khairan'
# The pages answer Playwright: what the machine's registry adds to the arguments that the app gives to WebView2.
$key = 'HKLM:\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
New-Item -Force $key | Out-Null
Set-ItemProperty $key 'khairan-app.exe' '--remote-debugging-port=9222 --remote-allow-origins=*'

# (Not `$programs`: PowerShell takes it for the parameter of that name, which holds one string.)
$exes = 'khairan-app.exe', 'khairan-audio.exe', 'khairan-llm.exe', 'khairan.exe'
function Sizes { ($exes | ForEach-Object { "$_ $((Get-Item (Join-Path $dir $_) -ErrorAction SilentlyContinue).Length)" }) -join ', ' }
function Running { (Get-Process khairan* -ErrorAction SilentlyContinue | ForEach-Object { "$($_.ProcessName) ($($_.Id))" }) -join ', ' }
$whole = Sizes
$mcp = $null
$script:wrong = 0
function Must([bool]$Ok, [string]$What) { if ($Ok) { Write-Host "PASS  $What" } else { $script:wrong++; Write-Host "FAIL  $What" } }

function Mark([string]$Path) {
    for ($i = 0; ; $i++) {
        try { $f = [IO.File]::Open($Path, 'Append'); $f.WriteByte(0); $f.Close(); return } catch { if ($i -ge 60) { throw }; Start-Sleep -Milliseconds 500 }
    }
}
# `-Wait` would wait for the app that the installer opens too.
function Run-It([string]$Path, [string[]]$Arguments) {
    $p = Start-Process $Path -ArgumentList $Arguments -PassThru
    [void]$p.Handle
    if (-not $p.WaitForExit(180000)) { $p.Kill(); return -1 }
    return $p.ExitCode
}

# The package installed over the app and the command line that run, as an update does. One byte more on each program
# first: what the installer puts back shows.
function Install-Over([string[]]$Arguments, [string]$Name, [int]$After) {
    Get-Process khairan* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep 2
    foreach ($p in $exes) { Mark (Join-Path $dir $p) }
    Start-Process (Join-Path $dir 'khairan-app.exe')
    Start-Sleep 5
    # The user's agents keep the command line open, as an MCP server.
    $info = New-Object System.Diagnostics.ProcessStartInfo (Join-Path $dir 'khairan.exe'), 'mcp'
    $info.UseShellExecute = $false; $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true; $info.RedirectStandardOutput = $true; $info.RedirectStandardError = $true
    $script:mcp = [System.Diagnostics.Process]::Start($info)
    Start-Sleep $After
    $app = @(Get-Process khairan-app -ErrorAction SilentlyContinue | ForEach-Object Id)
    Write-Host "running: $(Running)"
    Write-Host "before: $(Sizes)"
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $code = Run-It $package $Arguments
    Write-Host "installer $($Arguments -join ' '): exit code $code after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s; still running: $(Running)"
    Write-Host "after:  $(Sizes)"
    Write-Host "in the folder: $((Get-ChildItem $dir | ForEach-Object Name) -join ', ')"
    [Desk]::Picture("$Out\pictures\$Name.png")
    Must ($code -eq 0) "${Name}: the installer says that all went well"
    Must ($app.Count -gt 0) "${Name}: the app was open"
    Must ((Sizes) -eq $whole) "${Name}: every program is the package's"
    Must (-not $script:mcp.HasExited) "${Name}: the command line that an agent holds goes on"
    Must (-not (Get-Process khairan-app -ErrorAction SilentlyContinue | Where-Object { $app -contains $_.Id })) "${Name}: the old app is closed"
}
New-Item -ItemType Directory -Force "$Out\pictures" | Out-Null

Step 'Installed again, right after its first start'
Install-Over @('/S') '80-updated-after-the-first-start' 8
Get-Process khairan* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep 2
# As on a computer where nothing was opened yet.
Remove-Item (Join-Path $env:LOCALAPPDATA 'Khairan') -Recurse -Force -ErrorAction SilentlyContinue

Step 'Sound'
& "$dir\khairan-audio.exe" --list-devices
$models = Start-Process "$dir\khairan-audio.exe" -ArgumentList '--prefetch-models' -PassThru -WindowStyle Hidden -RedirectStandardError "$Out\models.txt" -RedirectStandardOutput "$Out\models-out.txt"

Step 'Playwright'
$drive = Join-Path $env:TEMP 'drive'
New-Item -ItemType Directory -Force $drive | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'drive.mjs') $drive
cmd /c "npm install --silent --no-audit --no-fund --prefix `"$drive`" playwright-core@1.66.1 2>&1"

Step 'Use'
$clock = [System.Diagnostics.Stopwatch]::StartNew()
$models | Wait-Process -Timeout 240 -ErrorAction SilentlyContinue
Write-Host "models: exited $($models.HasExited), code $($models.ExitCode), waited $([int]$clock.Elapsed.TotalSeconds) s"
Get-Content "$Out\models.txt" -Tail 6 -ErrorAction SilentlyContinue
# A meeting someone sent, opened with a double click.
$sent = Join-Path ([Environment]::GetFolderPath('Desktop')) "Réunion d'essai.steno"
Copy-Item (Join-Path $repo 'fixtures\data-folders\v1.2.0\daily.steno') $sent
$env:SENT = $sent
$env:STEPS = $Steps
$env:BUILD = [Environment]::OSVersion.Version.Build
Start-Process (Join-Path $dir 'khairan-app.exe')
$ErrorActionPreference = 'Continue'
node (Join-Path $drive 'drive.mjs') $PSScriptRoot $dir $Out $voices
Write-Host "driver: exit code $LASTEXITCODE"

if (-not $Steps -or $Steps -match 'update') {
    $env:SENT = $null
    Step 'Opened by Windows at login'
    Get-Process khairan* -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep 2
    $run = foreach ($hive in 'HKCU', 'HKLM') { (Get-ItemProperty "${hive}:\Software\Microsoft\Windows\CurrentVersion\Run" -ErrorAction SilentlyContinue).Khairan }
    $run = @($run | Where-Object { $_ })[0]
    Write-Host "at login: $run"
    Must ([bool]$run) 'the app opens at login, as the wizard proposes'
    if ($run) {
        # The command line as it is written, as Windows does it.
        [void](New-Object -ComObject WScript.Shell).Run($run, 1, $false)
        Start-Sleep 15
        $w = @([Desk]::Visible() | Where-Object { $_.Class -eq 'Tauri Window' })
        Write-Host "running: $(Running); windows: $(($w | ForEach-Object { "$($_.Title) $($_.Rect)" }) -join ', ')"
        [Desk]::Picture("$Out\pictures\85-at-login.png")
        Must ([bool](Get-Process khairan-app -ErrorAction SilentlyContinue)) 'opened at login, the app runs'
        Must (-not $w) 'opened at login, it shows no window'
        Start-Process (Join-Path $dir 'khairan-app.exe')
        Start-Sleep 8
        $w = @([Desk]::Visible() | Where-Object { $_.Class -eq 'Tauri Window' })
        Write-Host "opened from its icon: $(($w | ForEach-Object { "$($_.Title) $($_.Rect)" }) -join ', '); running: $(Running)"
        [Desk]::Picture("$Out\pictures\86-opened-after-login.png")
        Must ([bool]$w) 'then opened from its icon, it shows its window'
    }

    Step 'Installed again over the open app'
    Install-Over @('/S') '90-installed-again' 8
    Start-Process (Join-Path $dir 'khairan-app.exe')
    Start-Sleep 8
    $w = [Desk]::Visible() | Where-Object { $_.Class -eq 'Tauri Window' }
    Write-Host "opened again: $($w.Title) $($w.Rect)"
    Must ([bool]$w) 'the app opens after the install'
    [Desk]::Picture("$Out\pictures\91-opened-after-it.png")

    Step 'Updated from the app, which comes back'
    Install-Over @('/S', '/R') '92-updated-from-the-app' 8
    Start-Sleep 10
    $w = [Desk]::Visible() | Where-Object { $_.Class -eq 'Tauri Window' }
    Write-Host "back: $($w.Title) $($w.Rect); running: $(Running)"
    Must ([bool]$w) 'the app comes back by itself'
    [Desk]::Picture("$Out\pictures\93-back.png")

    Step 'Uninstalled, the app open'
    $data = Join-Path $env:LOCALAPPDATA 'Khairan'
    Write-Host "running: $(Running)"
    $un = Start-Process "$dir\uninstall.exe" -ArgumentList '/S' -PassThru -Wait
    for ($i = 0; $i -lt 30 -and (Test-Path $dir); $i++) { Start-Sleep 1 }
    Write-Host "uninstaller: exit code $($un.ExitCode), after $i s; left in ${dir}: $((Get-ChildItem $dir -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', '); running: $(Running)"
    Must (-not (Test-Path $dir)) 'the uninstall leaves nothing'
    Must (-not (Get-Process khairan* -ErrorAction SilentlyContinue)) 'nothing of Khairan runs any more'
    Must (Test-Path "$data\khairan.db") 'the notes are kept'
    Write-Host "notes: $((Get-ChildItem $data -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', ')"
    foreach ($hive in 'HKCU', 'HKLM') { Write-Host "at login, ${hive}: $((Get-ItemProperty "${hive}:\Software\Microsoft\Windows\CurrentVersion\Run" -ErrorAction SilentlyContinue).PSObject.Properties | Where-Object { $_.Name -match 'khairan' } | ForEach-Object { "$($_.Name) = $($_.Value)" })" }
}
Write-Host "`ninstaller: $script:wrong check(s) failed"

Step 'What showed itself'
New-Item $stop -ItemType File -Force | Out-Null
$watch | Wait-Process -Timeout 20 -ErrorAction SilentlyContinue
Get-Content $log -Encoding UTF8 | Write-Host
# The runner's agent has a console of its own, and starts wsl now and then.
$terminals = @(Get-Content $log -Encoding UTF8 | Where-Object { $_ -match 'SHOWN' -and $_ -match 'ConsoleWindowClass|CASCADIA_HOSTING_WINDOW_CLASS|PseudoConsoleWindow' -and $_ -notmatch 'hosted-compute-agent|system32\\wsl\.exe' })
$terminals | Write-Host
Write-Host "$($terminals.Count) terminal window(s) shown"

Step "Khairan's log"
Copy-Item (Join-Path $env:LOCALAPPDATA 'Khairan\logs') (Join-Path $Out 'logs') -Recurse -ErrorAction SilentlyContinue
Get-Content (Join-Path $Out 'logs\khairan.log') -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Last 150 | Write-Host
