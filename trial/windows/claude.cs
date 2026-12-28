// A native claude.exe, as its installer gives: it takes the time of an answer, then runs the fake CLI of the tests.
using System; using System.Diagnostics; using System.Text; using System.Threading;
static class P {
    static string Quote(string a) {
        var s = new StringBuilder("\""); int slashes = 0;
        foreach (char c in a) {
            if (c == '\\') { slashes++; continue; }
            if (c == '"') { s.Append('\\', slashes * 2 + 1); } else { s.Append('\\', slashes); }
            slashes = 0; s.Append(c);
        }
        return s.Append('\\', slashes * 2).Append('"').ToString();
    }
    static int Main(string[] args) {
        if (Array.IndexOf(args, "--version") < 0) Thread.Sleep(2000);
        var line = new StringBuilder("-X utf8 " + Quote(@"$script"));
        foreach (var a in args) line.Append(' ').Append(Quote(a));
        var p = Process.Start(new ProcessStartInfo(@"$python", line.ToString()) { UseShellExecute = false });
        p.WaitForExit();
        return p.ExitCode;
    }
}
