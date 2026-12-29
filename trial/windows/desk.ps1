# The hands and eyes of the driver on the desktop: one command per line on stdin, answered by lines then "."
param([string]$Out)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows.ps1')
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class Hands {
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public UIntPtr extra; }
    [StructLayout(LayoutKind.Explicit, Size = 40)] struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }
    [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int size);
    public static void Keys(byte[] vks) {
        foreach (var k in vks) { keybd_event(k, 0, 0, UIntPtr.Zero); Thread.Sleep(20); }
        for (int i = vks.Length - 1; i >= 0; i--) { keybd_event(vks[i], 0, 2, UIntPtr.Zero); Thread.Sleep(20); }
    }
    public static void Down(byte[] vks) { foreach (var k in vks) { keybd_event(k, 0, 0, UIntPtr.Zero); Thread.Sleep(20); } }
    public static void Up(byte[] vks) { for (int i = vks.Length - 1; i >= 0; i--) { keybd_event(vks[i], 0, 2, UIntPtr.Zero); Thread.Sleep(20); } }
    [DllImport("user32.dll")] static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool again);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    public static void Place(long h, int x, int y, int w, int t) { MoveWindow(new IntPtr(h), x, y, w, t, true); SetForegroundWindow(new IntPtr(h)); }
    public static void Type(string s) {
        foreach (char c in s) {
            var i = new INPUT[2];
            i[0].type = 1; i[0].ki.scan = c; i[0].ki.flags = 4;
            i[1].type = 1; i[1].ki.scan = c; i[1].ki.flags = 6;
            SendInput(2, i, Marshal.SizeOf(typeof(INPUT))); Thread.Sleep(8);
        }
    }
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int vk);
    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint type);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr LoadKeyboardLayoutW(string id, uint flags);
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint what, uint p, ref IntPtr v, uint how);
    static void Key(ushort scan, uint flags) {
        var i = new INPUT[1];
        i[0].type = 1; i[0].ki.scan = scan; i[0].ki.flags = 8 | flags;
        SendInput(1, i, Marshal.SizeOf(typeof(INPUT))); Thread.Sleep(45);
    }
    // As a keyboard sends them: the key on the right of the space bar, then the letter, by their places.
    public static string AltGr(char letter) {
        ushort scan = (ushort)MapVirtualKeyW(letter, 0);
        Key(0x38, 1);
        string held = string.Format("ctrl {0}, left alt {1}, right alt {2}", GetAsyncKeyState(0xA2) < 0, GetAsyncKeyState(0xA4) < 0, GetAsyncKeyState(0xA5) < 0);
        Key(scan, 0); Key(scan, 2); Key(0x38, 3);
        return held;
    }
    // What starts from now on has this keyboard.
    public static string Keyboard(string id) {
        IntPtr k = LoadKeyboardLayoutW(id, 1);
        bool done = SystemParametersInfoW(0x5A, 0, ref k, 2);
        return string.Format("keyboard {0:X}, the default: {1}", k.ToInt64(), done);
    }
    public static void Move(int x, int y) { SetCursorPos(x - 3, y); mouse_event(1, 1, 0, 0, UIntPtr.Zero); Thread.Sleep(60); SetCursorPos(x, y); mouse_event(1, 1, 0, 0, UIntPtr.Zero); }
    public static void Click(int x, int y, bool right) {
        SetCursorPos(x, y); Thread.Sleep(80);
        mouse_event(right ? 8u : 2u, 0, 0, 0, UIntPtr.Zero); mouse_event(right ? 16u : 4u, 0, 0, 0, UIntPtr.Zero);
    }
    public static void Drag(int x1, int y1, int x2, int y2) {
        SetCursorPos(x1, y1); Thread.Sleep(150);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(150);
        for (int i = 1; i <= 25; i++) { SetCursorPos(x1 + (x2 - x1) * i / 25, y1 + (y2 - y1) * i / 25); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(20); }
        Thread.Sleep(400);
        mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    }
    public static void Close(long h) { PostMessage(new IntPtr(h), 0x10, IntPtr.Zero, IntPtr.Zero); }
}
'@
$names = @{ ctrl = 0x11; alt = 0x12; shift = 0x10; enter = 0x0D; esc = 0x1B; space = 0x20; up = 0x26; down = 0x28; tab = 0x09; win = 0x5B; f3 = 0x72; f5 = 0x74; f7 = 0x76; f12 = 0x7B; left = 0x25; plus = 0xBB; minus = 0xBD }
function Program($w) { try { (Get-Process -Id $w.Pid -ErrorAction Stop).ProcessName } catch { '?' } }
function Say([string]$t) { [Console]::Out.WriteLine($t); [Console]::Out.Flush() }
function Tray-Icon {
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $button = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
    foreach ($class in 'Shell_TrayWnd', 'TopLevelWindowForOverflowXamlIsland', 'NotifyIconOverflowWindow') {
        $bar = $root.FindFirst('Children', (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, $class)))
        if (-not $bar) { continue }
        foreach ($b in $bar.FindAll('Descendants', $button)) { if ($b.Current.Name -match '^Khairan\b' -and $b.Current.Name -notmatch 'running window' -and $b.Current.AutomationId -match 'NotifyItemIcon|^$|\d') { return $b } }
    }
}
[Console]::InputEncoding = [System.Text.Encoding]::UTF8
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
Say '.'
while ($null -ne ($line = [Console]::In.ReadLine())) {
    try {
        $verb, $rest = $line -split ' ', 2
        switch ($verb) {
            'picture' { [Desk]::Picture((Join-Path $Out "$rest.png")) }
            'windows' { foreach ($w in [Desk]::Visible()) { Say ("{0}|{1}|{2}|{3}|{4}" -f $(if ($w.Front) { 'front' } else { '' }), (Program $w), $w.Class, $w.Title, $w.Rect) } }
            'colours' { $p = [int[]]($rest -split '[ ,]+'); Say ([Desk]::Colours($p[0], $p[1], $p[2], $p[3])) }
            # `burst <name>|<x>,<y>,<width>,<height>,<how many>`
            'burst' { $name, $where = $rest -split '\|', 2; $p = [int[]]($where -split ','); Say ([Desk]::Burst((Join-Path $Out $name), $p[0], $p[1], $p[2], $p[3], $p[4])) }
            'setting-changed' { [Desk]::SettingChanged($rest) }
            'pointer' { $p = [int[]]($rest -split '[ ,]+'); [Hands]::Move($p[0], $p[1]) }
            'keys' { [Hands]::Keys([byte[]]@($rest -split '\+' | ForEach-Object { if ($names.ContainsKey($_)) { $names[$_] } else { [int][char]$_.ToUpper() } })) }
            'down' { [Hands]::Down([byte[]]@($rest -split '\+' | ForEach-Object { if ($names.ContainsKey($_)) { $names[$_] } else { [int][char]$_.ToUpper() } })) }
            'up' { [Hands]::Up([byte[]]@($rest -split '\+' | ForEach-Object { if ($names.ContainsKey($_)) { $names[$_] } else { [int][char]$_.ToUpper() } })) }
            # `place <class>|<x>,<y>,<width>,<height>`: the first window of that class, put there and in front.
            'place' {
                $class, $where = $rest -split '\|', 2
                $w = [Desk]::Visible() | Where-Object { $_.Class -eq $class } | Select-Object -First 1
                if (-not $w) { throw "no window $class" }
                $p = [int[]]($where -split ','); [Hands]::Place($w.Handle, $p[0], $p[1], $p[2], $p[3])
            }
            # `item <class>|<name>`: where something with that name is, in the first window of that class.
            'item' {
                $class, $name = $rest -split '\|', 2
                $root = [System.Windows.Automation.AutomationElement]::RootElement
                $w = $root.FindFirst('Children', (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, $class)))
                if (-not $w) { throw "no window $class" }
                $found = $w.FindFirst('Descendants', (New-Object System.Windows.Automation.AndCondition(
                    (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::ListItem)),
                    (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $name)))))
                if (-not $found) { throw "no item $name" }
                $r = $found.Current.BoundingRectangle
                Say "$([int]$r.X),$([int]$r.Y),$([int]$r.Width),$([int]$r.Height)"
            }
            # `press <words>`: a button with that name (a regular expression), in any window but ours and the task bar.
            'press' {
                $root = [System.Windows.Automation.AutomationElement]::RootElement
                $button = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
                $found = $null; $seen = @()
                foreach ($w in $root.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition)) {
                    if ($w.Current.ClassName -match '^(Tauri Window|Shell_TrayWnd|Progman|WorkerW)$') { continue }
                    foreach ($e in $w.FindAll('Descendants', $button)) {
                        $seen += "$($w.Current.ClassName) '$($w.Current.Name)': '$($e.Current.Name)'"
                        if (-not $found -and $e.Current.Name -match $rest) { $found = $e }
                    }
                }
                foreach ($l in $seen) { Say $l }
                if (-not $found) { throw "no button $rest" }
                $r = $found.Current.BoundingRectangle
                Say "pressed '$($found.Current.Name)' at $([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height)"
                [Hands]::Click($r.X + $r.Width / 2, $r.Y + $r.Height / 2, $false)
            }
            'altgr' { Say ([Hands]::AltGr([char]$rest.ToUpper())) }
            'keyboard' { Say ([Hands]::Keyboard($rest)) }
            'end' { foreach ($w in [Desk]::Visible()) { if ($w.Class -eq $rest) { [Hands]::Close($w.Handle) } } }
            'type' { [Hands]::Type($rest) }
            'click' { $p = [int[]]($rest -split '[ ,]+'); [Hands]::Click($p[0], $p[1], $false) }
            'menu' { $p = [int[]]($rest -split '[ ,]+'); [Hands]::Click($p[0], $p[1], $true) }
            'drag' { $p = [int[]]($rest -split '[ ,]+'); [Hands]::Drag($p[0], $p[1], $p[2], $p[3]) }
            'close' { foreach ($w in [Desk]::Visible()) { if ($w.Class -eq 'Tauri Window' -and $w.Title -eq $rest) { [Hands]::Close($w.Handle) } } }
            # The notifications of Khairan that Windows keeps in its list.
            'toasts' {
                [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
                foreach ($t in [Windows.UI.Notifications.ToastNotificationManager]::History.GetHistory('app.khairan.app')) { Say (($t.Content.GetXml() -replace '<[^>]+>', ' ') -replace '\s+', ' ') }
            }
            # The one on the screen.
            'toast' {
                $root = [System.Windows.Automation.AutomationElement]::RootElement
                $name = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, 'New notification')
                $w = $root.FindFirst('Children', $name)
                if (-not $w) { throw 'no notification on the screen' }
                $r = $w.Current.BoundingRectangle
                Say "notification at $([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height)"
                if ($rest -eq 'click') { [Hands]::Click($r.X + $r.Width / 3, $r.Y + $r.Height / 2, $false) }
            }
            # The same, clicked later in the notification centre.
            'toast-list' {
                [Hands]::Keys([byte[]]@(0x5B, 0x4E)); Start-Sleep -Milliseconds 1800
                $root = [System.Windows.Automation.AutomationElement]::RootElement
                $found = $null
                foreach ($w in $root.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition)) {
                    if ($w.Current.Name -notmatch 'Notification Cent|Action cent') { continue }
                    foreach ($e in $w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)) { if ($e.Current.Name -match $rest -and $e.Current.BoundingRectangle.Width -gt 100) { $found = $e; break } }
                }
                [Desk]::Picture((Join-Path $Out 'notification-centre.png'))
                if ($found) {
                    $r = $found.Current.BoundingRectangle
                    Say "in the centre: '$($found.Current.Name)' at $([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height)"
                    [Hands]::Click($r.X + $r.Width / 3, $r.Y + $r.Height / 2, $false)
                } else {
                    # Windows 11 does not name it to UI Automation: the first one is at the top right.
                    Say 'in the centre: the first one, by its place'
                    [Hands]::Click([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width - 180, 268, $false)
                }
            }
            'workarea' { $a = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea; Say "$($a.X),$($a.Y),$($a.Width),$($a.Height)" }
            # Every icon by the clock and behind the chevron, with its place.
            'icons' {
                $root = [System.Windows.Automation.AutomationElement]::RootElement
                $button = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
                foreach ($class in 'Shell_TrayWnd', 'TopLevelWindowForOverflowXamlIsland', 'NotifyIconOverflowWindow') {
                    $bar = $root.FindFirst('Children', (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, $class)))
                    if (-not $bar) { continue }
                    foreach ($b in $bar.FindAll('Descendants', $button)) { $r = $b.Current.BoundingRectangle; Say "$class '$($b.Current.Name)' id '$($b.Current.AutomationId)' at $([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height), hidden $($b.Current.IsOffscreen)" }
                }
                $p = [System.Windows.Forms.Cursor]::Position; Say "pointer at $($p.X),$($p.Y)"
            }
            'tray' {
                $icon = Tray-Icon
                if (-not $icon) {
                    $root = [System.Windows.Automation.AutomationElement]::RootElement
                    # Windows 11, then Windows 10.
                    foreach ($name in 'Show Hidden Icons', 'Notification Chevron') {
                        $chevron = $root.FindFirst('Descendants', (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $name)))
                        if ($chevron) { break }
                    }
                    if ($chevron) { $r = $chevron.Current.BoundingRectangle; [Hands]::Click($r.X + $r.Width / 2, $r.Y + $r.Height / 2, $false); Start-Sleep -Milliseconds 1200; $icon = Tray-Icon }
                }
                if (-not $icon) { throw 'no icon of Khairan in the notification area' }
                $r = $icon.Current.BoundingRectangle
                Say "icon: '$($icon.Current.Name)' at $([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height)"
                [Hands]::Click($r.X + $r.Width / 2, $r.Y + $r.Height / 2, ($rest -eq 'right'))
            }
            default { throw "unknown: $line" }
        }
    } catch { Say "ERROR $_" }
    Say '.'
}
