# The desktop as the user sees it: its visible windows, and a picture of the screen.
Add-Type -ReferencedAssemblies System.Drawing, System.Windows.Forms -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public static class Desk {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int size);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    public class Win { public long Handle; public string Class; public string Title; public uint Pid; public bool Front; public string Rect; }

    // Real pixels everywhere, whatever the scale of the screen.
    static Desk() { SetProcessDPIAware(); Aware(); }
    public static void Aware() { SetThreadDpiAwarenessContext(new IntPtr(-4)); }

    public static List<Win> Visible() {
        var found = new List<Win>();
        IntPtr front = GetForegroundWindow();
        EnumWindows((h, l) => {
            if (!IsWindowVisible(h)) return true;
            RECT r; GetWindowRect(h, out r);
            if (r.R - r.L <= 1 || r.B - r.T <= 1) return true;
            int cloaked = 0; DwmGetWindowAttribute(h, 14, out cloaked, 4);
            if (cloaked != 0) return true;
            var c = new StringBuilder(256); GetClassName(h, c, 256);
            var t = new StringBuilder(512); GetWindowText(h, t, 512);
            uint pid; GetWindowThreadProcessId(h, out pid);
            found.Add(new Win { Handle = h.ToInt64(), Class = c.ToString(), Title = t.ToString(), Pid = pid, Front = h == front,
                Rect = (r.R - r.L) + "x" + (r.B - r.T) + " at " + r.L + "," + r.T });
            return true;
        }, IntPtr.Zero);
        return found;
    }

    // What a rectangle of the screen shows: its most frequent colour, the lightest and the darkest.
    public static string Colours(int x, int y, int w, int h) {
        var count = new Dictionary<int, int>();
        using (var bmp = new Bitmap(w, h)) {
            using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(x, y, 0, 0, bmp.Size);
            for (int i = 0; i < w; i++) for (int j = 0; j < h; j++) { int c = bmp.GetPixel(i, j).ToArgb() & 0xffffff; int n; count.TryGetValue(c, out n); count[c] = n + 1; }
        }
        int most = 0, times = 0, light = 0, dark = 0xffffff;
        foreach (var k in count) {
            if (k.Value > times) { times = k.Value; most = k.Key; }
            if (Sum(k.Key) > Sum(light)) light = k.Key;
            if (Sum(k.Key) < Sum(dark)) dark = k.Key;
        }
        return string.Format("#{0:x6} #{1:x6} #{2:x6}", most, light, dark);
    }
    static int Sum(int c) { return (c >> 16) + ((c >> 8) & 255) + (c & 255); }

    // The first moments of a window: pictures of a rectangle, taken first and written once they are all there.
    public static string Burst(string path, int x, int y, int w, int h, int n) {
        var all = new List<Bitmap>(); var at = new List<long>(); var clock = System.Diagnostics.Stopwatch.StartNew();
        for (int i = 0; i < n; i++) {
            var bmp = new Bitmap(w, h); using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(x, y, 0, 0, bmp.Size);
            all.Add(bmp); at.Add(clock.ElapsedMilliseconds); System.Threading.Thread.Sleep(30);
        }
        for (int i = 0; i < n; i++) { all[i].Save(path + "-" + i.ToString("00") + ".png", ImageFormat.Png); all[i].Dispose(); }
        return string.Join(" ", at);
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint flags, uint ms, out IntPtr r);
    // What Windows tells every window when a setting changes, the policies of a company included.
    public static void SettingChanged(string what) { IntPtr r; SendMessageTimeout(new IntPtr(0xffff), 0x1A, IntPtr.Zero, what, 2, 3000, out r); }

    public static void Picture(string path) {
        var b = System.Windows.Forms.SystemInformation.VirtualScreen;
        using (var bmp = new Bitmap(b.Width, b.Height)) {
            using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(b.Left, b.Top, 0, 0, b.Size);
            bmp.Save(path, ImageFormat.Png);
        }
    }
}
'@
[Desk]::Aware()
