# The screen of a laptop: 1920x1080, everything drawn at this percentage.
param([int]$Percent = 150)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Panel {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct DEVMODE {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string device;
        public ushort specVersion, driverVersion, size, driverExtra;
        public uint fields;
        public int x, y; public uint orientation, fixedOutput;
        public short color, duplex, yResolution, ttOption, collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string form;
        public ushort logPixels; public uint bits, width, height, flags, frequency;
        public uint icmMethod, icmIntent, mediaType, ditherType, reserved1, reserved2, panningWidth, panningHeight;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string device, int mode, ref DEVMODE m);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref DEVMODE m, uint flags);
    [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint flags, out uint paths, out uint modes);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint flags, ref uint paths, byte[] path, ref uint modes, byte[] mode, IntPtr topology);
    [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(byte[] packet);
    [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(byte[] packet);

    public static string Resolution(uint width, uint height) {
        var m = new DEVMODE(); m.size = (ushort)Marshal.SizeOf(typeof(DEVMODE));
        EnumDisplaySettingsW(null, -1, ref m);
        string before = m.width + "x" + m.height;
        m.width = width; m.height = height; m.fields = 0x80000 | 0x100000;
        int r = ChangeDisplaySettingsW(ref m, 1);
        return before + " -> " + width + "x" + height + ": " + r;
    }
    static readonly int[] steps = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };
    // The packets that the Settings app sends (-3 reads the scale, -4 sets it, as steps from the advised one).
    static byte[] Packet(int type, int size, byte[] path) {
        var p = new byte[size];
        BitConverter.GetBytes(type).CopyTo(p, 0); BitConverter.GetBytes(size).CopyTo(p, 4);
        Array.Copy(path, 0, p, 8, 8);   // the adapter
        Array.Copy(path, 8, p, 16, 4);  // the source
        return p;
    }
    public static string Scale(int percent) {
        uint paths, modes;
        int r = GetDisplayConfigBufferSizes(2, out paths, out modes);
        if (r != 0 || paths == 0) return "no screen: " + r;
        var path = new byte[paths * 72]; var mode = new byte[modes * 64];
        r = QueryDisplayConfig(2, ref paths, path, ref modes, mode, IntPtr.Zero);
        if (r != 0) return "screens: " + r;
        var get = Packet(-3, 32, path);
        r = DisplayConfigGetDeviceInfo(get);
        if (r != 0) return "scale not read: " + r;
        int min = BitConverter.ToInt32(get, 20), cur = BitConverter.ToInt32(get, 24), max = BitConverter.ToInt32(get, 28);
        int advised = -min;
        string said = "advised " + steps[advised] + " %, now " + steps[advised + cur] + " %, at most " + steps[advised + max] + " %";
        var set = Packet(-4, 24, path);
        BitConverter.GetBytes(Array.IndexOf(steps, percent) - advised).CopyTo(set, 20);
        r = DisplayConfigSetDeviceInfo(set);
        return said + "; set to " + percent + " %: " + r;
    }
}
'@
Write-Host ([Panel]::Resolution(1920, 1080))
Start-Sleep 3
Write-Host ([Panel]::Scale($Percent))
Start-Sleep 3
Write-Host ([Panel]::Scale($Percent))
