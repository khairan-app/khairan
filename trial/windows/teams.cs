// A stand-in Teams: a meeting window, the microphone open as in a call, and the voice of the others played through
// WASAPI in the category given: 0 (other) as most apps do, 3 (communications) as Teams does.
// teams.exe <voice.wav> <category> <seconds before the voice> <log> [chime=<seconds>] [move=<seconds>]
// `chime`: a sound of that length just before the voice, in the category « other ». `move`: after that many seconds of
// voice, the rest is played on another output, as when a headset is plugged in.
using System; using System.Drawing; using System.IO; using System.Runtime.InteropServices; using System.Text; using System.Threading; using System.Windows.Forms;

[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class DeviceEnumerator { }
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
    void EnumAudioEndpoints(int flow, int mask, out IMMDeviceCollection devices);
    void GetDefaultAudioEndpoint(int flow, int role, out IMMDevice device);
}
[ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceCollection { void GetCount(out uint count); void Item(uint n, out IMMDevice device); }
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
    void Activate(ref Guid iid, int context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object o);
    void OpenPropertyStore(int access, out IntPtr store);
    void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
}
[StructLayout(LayoutKind.Sequential)] struct AudioClientProperties { public uint size; public int offload; public int category; public int options; }
[ComImport, Guid("726778CD-F60A-4EDA-82DE-E47610CD78AA"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioClient2 {
    void Initialize(int share, uint flags, long duration, long period, IntPtr format, IntPtr session);
    void GetBufferSize(out uint frames);
    void GetStreamLatency(out long latency);
    void GetCurrentPadding(out uint frames);
    void IsFormatSupported(int share, IntPtr format, out IntPtr closest);
    void GetMixFormat(out IntPtr format);
    void GetDevicePeriod(out long usual, out long least);
    void Start();
    void Stop();
    void Reset();
    void SetEventHandle(IntPtr handle);
    void GetService(ref Guid iid, [MarshalAs(UnmanagedType.IUnknown)] out object o);
    void IsOffloadCapable(int category, out int capable);
    void SetClientProperties(ref AudioClientProperties p);
}
[ComImport, Guid("F294ACFC-3146-4483-A7BF-ADDCA7C260E2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioRenderClient { void GetBuffer(uint frames, out IntPtr data); void ReleaseBuffer(uint frames, uint flags); }

static class Teams {
    [StructLayout(LayoutKind.Sequential, Pack = 1)] struct WAVEFORMATEX { public ushort tag, channels; public uint rate, bytes; public ushort align, bits, extra; }
    [StructLayout(LayoutKind.Sequential)] struct WAVEHDR { public IntPtr data; public uint length, recorded; public IntPtr user; public uint flags, loops; public IntPtr next, reserved; }
    [DllImport("winmm.dll")] static extern int waveInOpen(out IntPtr h, int device, ref WAVEFORMATEX f, IntPtr callback, IntPtr instance, uint flags);
    [DllImport("winmm.dll")] static extern int waveInPrepareHeader(IntPtr h, IntPtr header, int size);
    [DllImport("winmm.dll")] static extern int waveInAddBuffer(IntPtr h, IntPtr header, int size);
    [DllImport("winmm.dll")] static extern int waveInStart(IntPtr h);

    static string log;
    static void Say(string text) { File.AppendAllText(log, (long)(DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalMilliseconds + " " + text + "\n"); }

    static IAudioClient2 client; static IAudioRenderClient render; static uint buffer; static string playing;

    // The default output, or the first one that is not `other`.
    static void Open(byte[] format, int category, string other) {
        var all = (IMMDeviceEnumerator)new DeviceEnumerator();
        IMMDevice device = null;
        if (other == null) all.GetDefaultAudioEndpoint(0, category == 3 ? 2 : 0, out device);
        else {
            IMMDeviceCollection list; all.EnumAudioEndpoints(0, 1, out list);
            uint count; list.GetCount(out count);
            for (uint n = 0; n < count && device == null; n++) { IMMDevice d; string id; list.Item(n, out d); d.GetId(out id); if (id != other) device = d; }
            if (device == null) throw new Exception("no other output");
        }
        device.GetId(out playing);
        object o; Guid iid = typeof(IAudioClient2).GUID; device.Activate(ref iid, 23, IntPtr.Zero, out o);
        client = (IAudioClient2)o;
        var p = new AudioClientProperties { size = 16, category = category };
        client.SetClientProperties(ref p);
        IntPtr f = Marshal.AllocHGlobal(format.Length); Marshal.Copy(format, 0, f, format.Length);
        // The engine converts the file's rate.
        client.Initialize(0, 0x80000000 | 0x08000000, 2000000, 0, f, IntPtr.Zero);
        client.GetBufferSize(out buffer);
        iid = typeof(IAudioRenderClient).GUID; client.GetService(ref iid, out o);
        render = (IAudioRenderClient)o;
        client.Start();
    }

    static void Write(byte[] sound, int from, int to, int frame) {
        while (from < to) {
            uint padding; client.GetCurrentPadding(out padding);
            uint room = Math.Min(buffer - padding, (uint)((to - from) / frame));
            if (room == 0) { Thread.Sleep(10); continue; }
            IntPtr at; render.GetBuffer(room, out at);
            Marshal.Copy(sound, from, at, (int)room * frame);
            render.ReleaseBuffer(room, 0);
            from += (int)room * frame;
        }
        Thread.Sleep(250);
        client.Stop();
        Marshal.ReleaseComObject(render); Marshal.ReleaseComObject(client);
    }

    static void Play(string file, int category, int chime, int move) {
        byte[] wav = File.ReadAllBytes(file);
        byte[] format = null; int at = 12, data = 0, length = 0;
        while (at + 8 <= wav.Length) {
            string id = Encoding.ASCII.GetString(wav, at, 4); int size = BitConverter.ToInt32(wav, at + 4);
            if (id == "fmt ") { format = new byte[Math.Max(18, size)]; Array.Copy(wav, at + 8, format, 0, size); }
            if (id == "data") { data = at + 8; length = Math.Min(size, wav.Length - data); break; }
            at += 8 + size + (size & 1);
        }
        int frame = BitConverter.ToUInt16(format, 12), rate = BitConverter.ToInt32(format, 4);
        length -= length % frame;
        if (chime > 0) {
            var sound = new byte[chime * rate * frame];
            for (int i = 0; i < chime * rate; i++) {
                short s = (short)(4000 * Math.Sin(2 * Math.PI * 880 * i / rate));
                for (int c = 0; c + 2 <= frame; c += 2) { sound[i * frame + c] = (byte)s; sound[i * frame + c + 1] = (byte)(s >> 8); }
            }
            Open(format, 0, null);
            Say("chime starts");
            Write(sound, 0, sound.Length, frame);
            Say("chime ends");
        }
        Open(format, category, null);
        Say("voice starts, category " + category);
        int moved = move > 0 ? Math.Min(length, move * rate * frame) : length;
        Write(wav, data, data + moved, frame);
        if (moved < length) {
            Open(format, category, playing);
            Say("voice goes on on another output");
            Write(wav, data + moved, data + length, frame);
        }
        Say("voice ends");
    }

    [STAThread] static void Main(string[] args) {
        log = args[3];
        var f = new WAVEFORMATEX { tag = 1, channels = 1, rate = 16000, bytes = 32000, align = 2, bits = 16 };
        IntPtr mic; int opened = waveInOpen(out mic, -1, ref f, IntPtr.Zero, IntPtr.Zero, 0);
        if (opened == 0) {
            int size = Marshal.SizeOf(typeof(WAVEHDR));
            for (int i = 0; i < 6; i++) {
                IntPtr header = Marshal.AllocHGlobal(size);
                Marshal.StructureToPtr(new WAVEHDR { data = Marshal.AllocHGlobal(32000 * 60), length = 32000 * 60 }, header, false);
                waveInPrepareHeader(mic, header, size); waveInAddBuffer(mic, header, size);
            }
            waveInStart(mic);
        }
        Say("microphone: " + opened);
        var window = new Form { Text = "Weekly review | Microsoft Teams", Size = new Size(420, 200), StartPosition = FormStartPosition.Manual, Location = new Point(560, 40) };
        var thread = new Thread(() => {
            Thread.Sleep(int.Parse(args[2]) * 1000);
            Func<string, int> option = name => { foreach (var a in args) if (a.StartsWith(name + "=")) return int.Parse(a.Substring(name.Length + 1)); return 0; };
            try { Play(args[0], int.Parse(args[1]), option("chime"), option("move")); } catch (Exception e) { Say("FAILED " + e); }
        });
        thread.IsBackground = true; thread.SetApartmentState(ApartmentState.MTA); thread.Start();
        Application.Run(window);
    }
}
