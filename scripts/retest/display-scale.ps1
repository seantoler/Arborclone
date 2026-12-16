<#
.SYNOPSIS
  Reads and sets Windows' display scaling of the main screen, without
  signing out (the same call Settings > Display > Scale makes). For the
  tray icon check (tray-icon-check.ps1, D-083). Runs on tester's desktop.

.DESCRIPTION
  Dot-source it, then:
    Get-DisplayScale            -> @{ Percent; Allowed = @(100, 125, ...) ; Width; Height }
    Set-DisplayScale 150        -> sets 150 %, throws if the screen does not allow it
    Get-TrayIconSize            -> the tray's icon size in pixels now (SM_CXSMICON at the
                                   main screen's scaling)

  Windows keeps the scale as a step relative to the screen's recommended
  one; which steps a screen allows depends on its resolution.
#>
if (-not ('ArborcloneDisplay.Scale' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace ArborcloneDisplay {
public static class Scale {
    [StructLayout(LayoutKind.Sequential)] public struct LUID { public uint Low; public int High; }
    [StructLayout(LayoutKind.Sequential)] public struct HDR { public int Type; public int Size; public LUID Adapter; public uint Id; }
    [StructLayout(LayoutKind.Sequential)] public struct GET { public HDR H; public int MinRel; public int CurRel; public int MaxRel; }
    [StructLayout(LayoutKind.Sequential)] public struct SET { public HDR H; public int ScaleRel; }
    [StructLayout(LayoutKind.Sequential)] public struct PATH {
        public LUID SrcAdapter; public uint SrcId; public uint SrcModeIdx; public uint SrcFlags;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 52)] public byte[] Rest;
    }
    [StructLayout(LayoutKind.Sequential, Size = 64)] public struct MODE { public int InfoType; }
    [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint flags, out uint np, out uint nm);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint flags, ref uint np, [Out] PATH[] paths, ref uint nm, [Out] MODE[] modes, IntPtr topo);
    [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(ref GET p);
    [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(ref SET p);
    [DllImport("user32.dll")] public static extern int GetSystemMetricsForDpi(int index, uint dpi);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
    [DllImport("user32.dll")] public static extern IntPtr MonitorFromPoint(long pt, uint flags);
    [DllImport("shcore.dll")] public static extern int GetDpiForMonitor(IntPtr mon, int type, out uint x, out uint y);
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct DEVMODE {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
        public short SpecVersion; public short DriverVersion; public short Size; public short DriverExtra; public int Fields;
        public int PositionX; public int PositionY; public int DisplayOrientation; public int DisplayFixedOutput;
        public short Color; public short Duplex; public short YResolution; public short TTOption; public short Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string FormName;
        public short LogPixels; public int BitsPerPel; public int PelsWidth; public int PelsHeight;
        public int DisplayFlags; public int DisplayFrequency; public int ICMMethod; public int ICMIntent; public int MediaType;
        public int DitherType; public int Reserved1; public int Reserved2; public int PanningWidth; public int PanningHeight;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string dev, int mode, ref DEVMODE dm);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettings(ref DEVMODE dm, int flags);
    static DEVMODE Mode(int n) { var dm = new DEVMODE(); dm.Size = (short)Marshal.SizeOf(typeof(DEVMODE)); return EnumDisplaySettings(null, n, ref dm) ? dm : new DEVMODE(); }
    // The screen's resolution in pixels, and the largest one it offers.
    public static int[] Resolution() {
        var cur = Mode(-1);
        int bw = 0, bh = 0;
        for (int i = 0; ; i++) {
            var dm = new DEVMODE(); dm.Size = (short)Marshal.SizeOf(typeof(DEVMODE));
            if (!EnumDisplaySettings(null, i, ref dm)) break;
            if ((long)dm.PelsWidth * dm.PelsHeight > (long)bw * bh) { bw = dm.PelsWidth; bh = dm.PelsHeight; }
        }
        return new int[] { cur.PelsWidth, cur.PelsHeight, bw, bh };
    }
    // For this session only (not stored): undone when the machine is restored.
    public static void SetResolution(int w, int h) {
        var dm = Mode(-1);
        dm.PelsWidth = w; dm.PelsHeight = h; dm.Fields = 0x80000 | 0x100000;
        int e = ChangeDisplaySettings(ref dm, 0);
        if (e != 0) throw new Exception("ChangeDisplaySettings " + e);
    }
    // The steps Windows offers, from 100 %.
    public static readonly int[] Steps = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };

    static PATH MainPath() {
        uint np, nm;
        int e = GetDisplayConfigBufferSizes(2, out np, out nm);
        if (e != 0) throw new Exception("GetDisplayConfigBufferSizes " + e);
        var paths = new PATH[np]; var modes = new MODE[nm];
        e = QueryDisplayConfig(2, ref np, paths, ref nm, modes, IntPtr.Zero);
        if (e != 0) throw new Exception("QueryDisplayConfig " + e);
        if (np < 1) throw new Exception("no screen");
        return paths[0];
    }
    // min, current, max as indexes into Steps.
    public static int[] Read() {
        var p = MainPath();
        var g = new GET();
        g.H.Type = -3; g.H.Size = Marshal.SizeOf(typeof(GET)); g.H.Adapter = p.SrcAdapter; g.H.Id = p.SrcId;
        int e = DisplayConfigGetDeviceInfo(ref g);
        if (e != 0) throw new Exception("DisplayConfigGetDeviceInfo " + e);
        int rec = -g.MinRel;
        return new int[] { 0, rec + g.CurRel, rec + g.MaxRel };
    }
    public static void Write(int index) {
        var p = MainPath();
        var g = new GET();
        g.H.Type = -3; g.H.Size = Marshal.SizeOf(typeof(GET)); g.H.Adapter = p.SrcAdapter; g.H.Id = p.SrcId;
        int e = DisplayConfigGetDeviceInfo(ref g);
        if (e != 0) throw new Exception("DisplayConfigGetDeviceInfo " + e);
        var s = new SET();
        s.H.Type = -4; s.H.Size = Marshal.SizeOf(typeof(SET)); s.H.Adapter = p.SrcAdapter; s.H.Id = p.SrcId;
        s.ScaleRel = index + g.MinRel;
        e = DisplayConfigSetDeviceInfo(ref s);
        if (e != 0) throw new Exception("DisplayConfigSetDeviceInfo " + e);
    }
    // The main screen's DPI as a per-monitor-aware program sees it.
    public static uint MainDpi() {
        IntPtr old = SetThreadDpiAwarenessContext(new IntPtr(-4));
        try {
            IntPtr mon = MonitorFromPoint(0, 1);
            uint x, y;
            int e = GetDpiForMonitor(mon, 0, out x, out y);
            if (e != 0) throw new Exception("GetDpiForMonitor " + e);
            return x;
        } finally { SetThreadDpiAwarenessContext(old); }
    }
}
}
'@
}

function Get-DisplayScale {
    $r = [ArborcloneDisplay.Scale]::Read()
    $steps = [ArborcloneDisplay.Scale]::Steps
    $res = [ArborcloneDisplay.Scale]::Resolution()
    [pscustomobject]@{
        Percent = $steps[$r[1]]
        Allowed = @($steps[0..([Math]::Min($r[2], $steps.Count - 1))])
        Dpi     = [ArborcloneDisplay.Scale]::MainDpi()
        Width   = $res[0]; Height = $res[1]
        MaxWidth = $res[2]; MaxHeight = $res[3]
    }
}

# The largest resolution the screen offers (more scaling steps need more
# pixels). Not kept: the snapshot restored next undoes it.
function Set-LargestResolution {
    $res = [ArborcloneDisplay.Scale]::Resolution()
    if ($res[0] -ne $res[2] -or $res[1] -ne $res[3]) { [ArborcloneDisplay.Scale]::SetResolution($res[2], $res[3]); Start-Sleep -Seconds 3 }
}

function Set-DisplayScale([int]$Percent) {
    $steps = [ArborcloneDisplay.Scale]::Steps
    $i = [Array]::IndexOf($steps, $Percent)
    if ($i -lt 0) { throw "$Percent % is not a step Windows offers" }
    $r = [ArborcloneDisplay.Scale]::Read()
    if ($i -gt $r[2]) { throw "this screen allows at most $($steps[$r[2]]) %" }
    [ArborcloneDisplay.Scale]::Write($i)
    # Windows takes a moment to apply it everywhere.
    $until = (Get-Date).AddSeconds(20)
    while ([ArborcloneDisplay.Scale]::MainDpi() -ne [uint32](96 * $Percent / 100)) {
        if ((Get-Date) -gt $until) { throw "the scaling did not become $Percent % (DPI $([ArborcloneDisplay.Scale]::MainDpi()))" }
        Start-Sleep -Milliseconds 500
    }
}

function Get-TrayIconSize {
    # SM_CXSMICON: the size of the icons in the notification area.
    [ArborcloneDisplay.Scale]::GetSystemMetricsForDpi(49, [ArborcloneDisplay.Scale]::MainDpi())
}
