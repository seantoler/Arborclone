<#
.SYNOPSIS
  The app icon check (D-085): where Windows shows Arborclone's app icon,
  the picture on the screen must be one of the owner's drawings
  (arborclone-app-<px>.png), pixel for pixel, never a scaled copy.

.DESCRIPTION
  Runs on tester's desktop in the test machine (vm-run.ps1 -AppIconCheck),
  with the build under test installed and running. It changes the
  machine's screen for the check (the largest resolution, the scaling,
  transparency effects off so what is behind an icon is one colour); the
  snapshot restored next undoes that. It writes no file anywhere but its
  own report folder, and changes nothing in any cloud.

  Through the shell, at every drawn size (what Explorer, the Start menu and
  the Apps list ask Windows for): the icon of the installed Arborclone.exe,
  of its Start menu shortcut, of the Apps list entry (DisplayIcon), of the
  uninstaller, and of the setup file.

  On the screen, at each scaling asked for: the Settings window's title bar
  and its taskbar button; the Arborclone folder in Explorer's navigation
  pane; Arborclone in the Start menu's search; the installer's window and
  the uninstaller's window (title bar and taskbar button; each is started,
  looked at and stopped on its first page, so nothing is installed or
  removed). A place passes when one of the drawn sizes is found there
  exactly: pixels the picture covers fully exactly its colour, clear ones
  the background's, a half-covered pixel within 2 of the blend. Where the
  taskbar places a picture between two pixels, the same picture is
  accepted placed that fraction (in 64ths) to the right, a blended pixel
  within 4 (as tray-icon-check.ps1, D-083). Otherwise the report names the
  nearest drawn size and how many pixels differ, and the pictures show
  what was there.

  Writes report.txt (PASS / FAIL lines) and the pictures in
  <OutRoot>\arborclone-app-icon-check-<time>.
#>
param(
    [string]$OutRoot,
    [int[]]$Scales = @(100, 125, 150, 175),
    [string]$Setup,
    [string]$Png
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'display-scale.ps1')
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms

if (-not ('ArborcloneAppIcon.Pixels' -as [type])) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
namespace ArborcloneAppIcon {
public static class Pixels {
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);

    public static Bitmap Capture(int x, int y, int w, int h) {
        var b = new Bitmap(w, h, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(b)) { g.CopyFromScreen(x, y, 0, 0, new Size(w, h), CopyPixelOperation.SourceCopy); }
        return b;
    }

    static int[] Argb(Bitmap b) {
        var r = new Rectangle(0, 0, b.Width, b.Height);
        var d = b.LockBits(r, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        var a = new int[b.Width * b.Height];
        try { for (int y = 0; y < b.Height; y++) Marshal.Copy(d.Scan0 + y * d.Stride, a, y * b.Width, b.Width); }
        finally { b.UnlockBits(d); }
        return a;
    }

    // As in tray-icon-check.ps1: the best place of `icon` (straight alpha)
    // inside `shot`, laid over the background colour found around it.
    // Returns x, y, wrong pixels, the largest difference, the background.
    public static int[] Find(Bitmap shot, Bitmap icon, bool[] blended, int blendTol) {
        int sw = shot.Width, sh = shot.Height, iw = icon.Width, ih = icon.Height;
        var s = Argb(shot); var p = Argb(icon);
        int[] best = null;
        for (int oy = 0; oy + ih <= sh; oy++) for (int ox = 0; ox + iw <= sw; ox++) {
            var counts = new System.Collections.Generic.Dictionary<int, int>();
            for (int y = 0; y < ih; y++) for (int x = 0; x < iw; x++) {
                if (((p[y * iw + x] >> 24) & 255) != 0) continue;
                int c = s[(oy + y) * sw + ox + x] & 0xFFFFFF;
                int n; counts.TryGetValue(c, out n); counts[c] = n + 1;
            }
            int bg = 0, most = -1;
            foreach (var kv in counts) if (kv.Value > most) { most = kv.Value; bg = kv.Key; }
            int wrong = 0, worst = 0;
            for (int y = 0; y < ih; y++) for (int x = 0; x < iw; x++) {
                int q = p[y * iw + x]; int a = (q >> 24) & 255;
                int got = s[(oy + y) * sw + ox + x];
                int tol = (a == 0 || a == 255) ? 0 : 2;
                if (blended != null && blended[y * iw + x]) tol = Math.Max(tol, blendTol);
                for (int sh2 = 0; sh2 <= 16; sh2 += 8) {
                    int src = (q >> sh2) & 255, back = (bg >> sh2) & 255, g = (got >> sh2) & 255;
                    int want = (src * a + back * (255 - a) + 127) / 255;
                    int diff = Math.Abs(want - g);
                    if (diff > worst) worst = diff;
                    if (diff > tol) { wrong++; break; }
                }
                // Hopeless already: no need to count on.
                if (best != null && wrong > best[2]) break;
            }
            if (best == null || wrong < best[2] || (wrong == best[2] && worst < best[3])) best = new int[] { ox, oy, wrong, worst, bg };
        }
        return best;
    }

    public static bool[] Blended(Bitmap src, double f) {
        int w = src.Width, h = src.Height;
        var p = Argb(src);
        var r = new bool[(w + 1) * h];
        for (int y = 0; y < h; y++) for (int x = 0; x <= w; x++) {
            int left = x - 1 >= 0 ? p[y * w + x - 1] : 0, right = x < w ? p[y * w + x] : 0;
            r[y * (w + 1) + x] = left != right;
        }
        return r;
    }

    public static Bitmap Shifted(Bitmap src, double f) {
        int w = src.Width, h = src.Height;
        var p = Argb(src);
        var b = new Bitmap(w + 1, h, PixelFormat.Format32bppArgb);
        for (int y = 0; y < h; y++) for (int x = 0; x <= w; x++) {
            double pa = 0, pr = 0, pg = 0, pb = 0;
            for (int k = 0; k < 2; k++) {
                int sx = k == 0 ? x : x - 1; double wt = k == 0 ? 1 - f : f;
                if (sx < 0 || sx >= w || wt == 0) continue;
                int q = p[y * w + sx]; double a = ((q >> 24) & 255) / 255.0;
                pa += wt * a; pr += wt * a * ((q >> 16) & 255); pg += wt * a * ((q >> 8) & 255); pb += wt * a * (q & 255);
            }
            int A = (int)Math.Round(pa * 255);
            if (A == 0) { b.SetPixel(x, y, Color.FromArgb(0, 0, 0, 0)); continue; }
            b.SetPixel(x, y, Color.FromArgb(A, (int)Math.Round(pr / pa), (int)Math.Round(pg / pa), (int)Math.Round(pb / pa)));
        }
        return b;
    }

    public static Bitmap Scaled(Bitmap src, int px) {
        var b = new Bitmap(px, px, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(b)) {
            g.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = System.Drawing.Drawing2D.PixelOffsetMode.HighQuality;
            g.DrawImage(src, new Rectangle(0, 0, px, px));
        }
        return b;
    }

    // ---- the shell's own picture of a file, at one size ----
    [StructLayout(LayoutKind.Sequential)] public struct SIZE { public int cx, cy; }
    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItemImageFactory { [PreserveSig] int GetImage(SIZE size, int flags, out IntPtr phbm); }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHCreateItemFromParsingName(string path, IntPtr pbc, [MarshalAs(UnmanagedType.LPStruct)] Guid riid, [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory item);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr h);
    [DllImport("gdi32.dll")] static extern int GetObject(IntPtr h, int size, ref BITMAP bm);
    [StructLayout(LayoutKind.Sequential)] struct BITMAP { public int bmType, bmWidth, bmHeight, bmWidthBytes; public ushort bmPlanes, bmBitsPixel; public IntPtr bmBits; }

    // The shell's icon of `path` at px by px, as straight-alpha ARGB,
    // reading its bits as premultiplied or not (a dark icon cannot tell:
    // every colour is at or below its alpha either way; the check takes
    // whichever reading matches). Null when the shell gave another size.
    public static Bitmap ShellIcon(string path, int px, bool pre) {
        IShellItemImageFactory f;
        SHCreateItemFromParsingName(path, IntPtr.Zero, new Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), out f);
        IntPtr hbm;
        // SIIGBF_ICONONLY (4): the icon, never a thumbnail.
        int hr = f.GetImage(new SIZE { cx = px, cy = px }, 4, out hbm);
        Marshal.ReleaseComObject(f);
        if (hr != 0) throw new Exception("GetImage: 0x" + hr.ToString("X8"));
        try {
            var bm = new BITMAP();
            GetObject(hbm, Marshal.SizeOf(typeof(BITMAP)), ref bm);
            if (bm.bmWidth != px || Math.Abs(bm.bmHeight) != px || bm.bmBitsPixel != 32 || bm.bmBits == IntPtr.Zero) return null;
            int w = bm.bmWidth, h = Math.Abs(bm.bmHeight);
            var raw = new int[w * h];
            for (int y = 0; y < h; y++) Marshal.Copy(bm.bmBits + y * bm.bmWidthBytes, raw, y * w, w);
            // A DIB section is bottom-up unless its height is negative.
            bool bottomUp = bm.bmHeight > 0;

            var b = new Bitmap(w, h, PixelFormat.Format32bppArgb);
            for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) {
                int q = raw[(bottomUp ? h - 1 - y : y) * w + x]; int a = (q >> 24) & 255;
                int r = (q >> 16) & 255, g = (q >> 8) & 255, bl = q & 255;
                if (pre && a > 0 && a < 255) { r = Math.Min(255, (r * 255 + a / 2) / a); g = Math.Min(255, (g * 255 + a / 2) / a); bl = Math.Min(255, (bl * 255 + a / 2) / a); }
                if (a == 0) { r = g = bl = 0; }
                b.SetPixel(x, y, Color.FromArgb(a, r, g, bl));
            }
            return b;
        } finally { DeleteObject(hbm); }
    }

    // Two straight-alpha pictures: how many pixels differ (alpha exactly;
    // colour exactly where opaque, within 2 where half covered, after
    // the premultiplied round trip).
    public static int Differ(Bitmap a, Bitmap b) {
        if (a.Width != b.Width || a.Height != b.Height) return -1;
        var p = Argb(a); var q = Argb(b); int n = 0;
        for (int i = 0; i < p.Length; i++) {
            int aa = (p[i] >> 24) & 255, ab = (q[i] >> 24) & 255;
            if (aa != ab) { n++; continue; }
            if (aa == 0) continue;
            int tol = aa == 255 ? 0 : 2;
            for (int s = 0; s <= 16; s += 8) if (Math.Abs(((p[i] >> s) & 255) - ((q[i] >> s) & 255)) > tol) { n++; break; }
        }
        return n;
    }
    // The tiles on the screen: groups of touching pixels within `tol` of
    // the tile's colour, as x, y, width, height (at least 8 px across).
    // How large Windows drew the icon where no drawing matches exactly.
    public static System.Collections.Generic.List<int[]> Tiles(Bitmap shot, int rx, int ry, int rw, int rh, int colour, int tol) {
        int sw = shot.Width; var s = Argb(shot);
        int x0 = Math.Max(0, rx), y0 = Math.Max(0, ry), x1 = Math.Min(sw, rx + rw), y1 = Math.Min(shot.Height, ry + rh);
        Func<int, bool> like = i => {
            int c = s[i];
            for (int sh = 0; sh <= 16; sh += 8) if (Math.Abs(((c >> sh) & 255) - ((colour >> sh) & 255)) > tol) return false;
            return true;
        };
        var seen = new bool[s.Length];
        var boxes = new System.Collections.Generic.List<int[]>();
        var stack = new System.Collections.Generic.Stack<int>();
        for (int y = y0; y < y1; y++) for (int x = x0; x < x1; x++) {
            int i = y * sw + x;
            if (seen[i] || !like(i)) continue;
            int bx0 = x, by0 = y, bx1 = x, by1 = y;
            seen[i] = true; stack.Push(i);
            while (stack.Count > 0) {
                int j = stack.Pop(); int jx = j % sw, jy = j / sw;
                if (jx < bx0) bx0 = jx; if (jx > bx1) bx1 = jx; if (jy < by0) by0 = jy; if (jy > by1) by1 = jy;
                foreach (var n in new[] { j - 1, j + 1, j - sw, j + sw }) {
                    int nx = n % sw, ny = n / sw;
                    if (n < 0 || n >= s.Length || nx < x0 || nx >= x1 || ny < y0 || ny >= y1 || Math.Abs(nx - jx) > 1 || seen[n] || !like(n)) continue;
                    seen[n] = true; stack.Push(n);
                }
            }
            int w = bx1 - bx0 + 1, h = by1 - by0 + 1;
            if (w >= 8 && h >= 8) boxes.Add(new int[] { bx0, by0, w, h });
        }
        return boxes;
    }

    // How far a picture on the screen is from `icon` laid at x, y over the
    // background `bg`: the mean difference per channel (0 = the same), with
    // `skip` pixels left out. Used to tell which drawing Windows scaled.
    public static double MeanDiff(Bitmap shot, int x0, int y0, Bitmap icon, int bg, bool[] skip) {
        int sw = shot.Width, iw = icon.Width, ih = icon.Height;
        if (x0 < 0 || y0 < 0 || x0 + iw > sw || y0 + ih > shot.Height) return 999;
        var s = Argb(shot); var p = Argb(icon); double sum = 0; int n = 0;
        for (int y = 0; y < ih; y++) for (int x = 0; x < iw; x++) {
            if (skip != null && skip[y * iw + x]) continue;
            int q = p[y * iw + x]; int a = (q >> 24) & 255; int got = s[(y0 + y) * sw + x0 + x];
            for (int sh = 0; sh <= 16; sh += 8) {
                int want = (((q >> sh) & 255) * a + ((bg >> sh) & 255) * (255 - a) + 127) / 255;
                sum += Math.Abs(want - ((got >> sh) & 255)); n++;
            }
        }
        return n == 0 ? 999 : sum / n;
    }

    // `src` scaled to px by px with one of GDI+'s filters.
    public static Bitmap ScaledWith(Bitmap src, int px, int mode) {
        var b = new Bitmap(px, px, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(b)) {
            g.InterpolationMode = (System.Drawing.Drawing2D.InterpolationMode)mode;
            g.PixelOffsetMode = System.Drawing.Drawing2D.PixelOffsetMode.HighQuality;
            g.DrawImage(src, new Rectangle(0, 0, px, px));
        }
        return b;
    }
    // ---- windows, by handle ----
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);

    // The window's frame as drawn, in real pixels at any scaling and for a
    // program that is not DPI aware (DWMWA_EXTENDED_FRAME_BOUNDS).
    public static int[] WindowRect(IntPtr h) {
        RECT r;
        if (DwmGetWindowAttribute(h, 9, out r, 16) != 0) GetWindowRect(h, out r);
        return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
    }

    // Visible top-level windows: handle, process id, class, title.
    public static System.Collections.Generic.List<object[]> Windows() {
        var list = new System.Collections.Generic.List<object[]>();
        EnumWindows((h, l) => {
            if (!IsWindowVisible(h)) return true;
            uint pid; GetWindowThreadProcessId(h, out pid);
            var t = new System.Text.StringBuilder(512); GetWindowText(h, t, 512);
            var c = new System.Text.StringBuilder(256); GetClassName(h, c, 256);
            list.Add(new object[] { h, (int)pid, c.ToString(), t.ToString() });
            return true;
        }, IntPtr.Zero);
        return list;
    }

    // Every place in the region of `shot` where `icon` is exactly: each
    // pixel as tray-icon-check.ps1 asks (opaque exact, clear exactly the
    // background, half covered within 2, a blended one within blendTol),
    // the background read where the icon's first clear pixel falls. Stops
    // at the first wrong pixel, so a whole screen is quick. Returns x, y,
    // largest difference, background; at most 20.
    public static System.Collections.Generic.List<int[]> FindExact(Bitmap shot, int rx, int ry, int rw, int rh, Bitmap icon, bool[] blended, int blendTol) {
        return FindExact(shot, rx, ry, rw, rh, icon, blended, blendTol, null);
    }

    // `skip`: pixels of the icon not compared (a shortcut's arrow).
    public static System.Collections.Generic.List<int[]> FindExact(Bitmap shot, int rx, int ry, int rw, int rh, Bitmap icon, bool[] blended, int blendTol, bool[] skip) {
        int sw = shot.Width, iw = icon.Width, ih = icon.Height;
        var s = Argb(shot); var p = Argb(icon);
        int clear = -1;
        for (int i = 0; i < p.Length; i++) if (((p[i] >> 24) & 255) == 0) { clear = i; break; }
        var found = new System.Collections.Generic.List<int[]>();
        int x1 = Math.Min(rx + rw, shot.Width) - iw, y1 = Math.Min(ry + rh, shot.Height) - ih;
        for (int oy = Math.Max(0, ry); oy <= y1; oy++) for (int ox = Math.Max(0, rx); ox <= x1; ox++) {
            int bg = clear < 0 ? 0 : s[(oy + clear / iw) * sw + ox + clear % iw] & 0xFFFFFF;
            int worst = 0; bool ok = true;
            for (int y = 0; y < ih && ok; y++) for (int x = 0; x < iw; x++) {
                if (skip != null && skip[y * iw + x]) continue;
                int q = p[y * iw + x]; int a = (q >> 24) & 255;
                int got = s[(oy + y) * sw + ox + x];
                int tol = (a == 0 || a == 255) ? 0 : 2;
                if (blended != null && blended[y * iw + x]) tol = Math.Max(tol, blendTol);
                for (int sh2 = 0; sh2 <= 16; sh2 += 8) {
                    int src = (q >> sh2) & 255, back = (bg >> sh2) & 255, g = (got >> sh2) & 255;
                    int d = Math.Abs((src * a + back * (255 - a) + 127) / 255 - g);
                    if (d > worst) worst = d;
                    if (d > tol) { ok = false; break; }
                }
                if (!ok) break;
            }
            if (ok) { found.Add(new int[] { ox, oy, worst, bg }); if (found.Count >= 20) return found; }
        }
        return found;
    }
}
}
'@
}
# This thread sees the screen's real pixels and positions at any scaling.
[void][ArborcloneAppIcon.Pixels]::SetThreadDpiAwarenessContext([IntPtr](-4))

$script:Stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
if (-not $OutRoot) { $OutRoot = $env:PUBLIC }
$script:OutDir = Join-Path $OutRoot "arborclone-app-icon-check-$($script:Stamp)"
[void](New-Item -ItemType Directory -Force $script:OutDir)
$script:Report = Join-Path $script:OutDir 'report.txt'
$script:Bad = 0
if (-not $Png) { $Png = Join-Path $PSScriptRoot 'app-icons' }
$script:Drawn = @(16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 128, 256)
$script:Pics = @{}
foreach ($p in $script:Drawn) {
    $f = Join-Path $Png "drawn-$p.png"
    if (-not (Test-Path -LiteralPath $f)) { throw "no picture $f" }
    $script:Pics[$p] = [System.Drawing.Bitmap]::FromFile($f)
}
# The tile's colour: the commonest opaque colour of the largest drawing,
# to measure the tile Windows draws where no drawing matches.
$script:TileColour = & {
    $b = $script:Pics[256]; $n = @{}
    for ($y = 0; $y -lt 256; $y += 2) { for ($x = 0; $x -lt 256; $x += 2) { $c = $b.GetPixel($x, $y); if ($c.A -eq 255) { $k = $c.ToArgb() -band 0xFFFFFF; $n[$k] = 1 + [int]$n[$k] } } }
    ($n.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1).Key
}
# The app's tiles in a region as x, y, width, height, largest first.
function Get-TileList($Shot, $Region) {
    @([ArborcloneAppIcon.Pixels]::Tiles($Shot, $Region.X, $Region.Y, $Region.W, $Region.H, $script:TileColour, 6) | Where-Object { $_[2] -ge 10 -and [Math]::Abs($_[2] - $_[3]) -le 2 } | Sort-Object { $_[2] * $_[3] } -Descending | ForEach-Object { , $_ })
}
# The app's tiles Windows drew in a region, each with the drawing whose
# tile has that size, or "no drawing" (Windows scaled one to a size that
# was not drawn).
function Get-Tiles($Shot, $Region) {
    $l = @([ArborcloneAppIcon.Pixels]::Tiles($Shot, $Region.X, $Region.Y, $Region.W, $Region.H, $script:TileColour, 6) | Where-Object { $_[2] -ge 10 -and [Math]::Abs($_[2] - $_[3]) -le 2 } | ForEach-Object {
        # A tile's edge blends with what is behind it, so it measures up to
        # 3 px less than the icon (each drawing's tile fills its picture).
        $w = [Math]::Max($_[2], $_[3])
        $near = @($script:Drawn | Where-Object { $_ -ge $w -and $_ - $w -le 3 } | Select-Object -First 1)
        "$($_[2]) x $($_[3]) at $($_[0]),$($_[1]) ($(if ($near.Count) { "an icon of about $($near[0]) px, a drawn size" } else { "an icon of about $w-$($w + 3) px: no drawing has that size" }))"
    })
    if ($l.Count) { $l -join '; ' } else { 'none found' }
}
# The Settings window's title: "Settings <em dash> Arborclone" (gui.rs).
$script:SettingsTitle = "Settings $([char]0x2014) Arborclone"
# The sizes the shell keeps of every file's icon at the scaling tester
# signed in with (100 %: small 16, large 32, extra large 48, jumbo 256):
# these must be the drawings. At other sizes IShellItemImageFactory makes
# its own picture from one of these; the report says so, not a failure.
$script:ShellOwn = @(16, 32, 48, 256)
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\Arborclone'
$exe = Join-Path $installDir 'Arborclone.exe'

function Say([string]$t) { Write-Host "$((Get-Date).ToString('HH:mm:ss'))  $t" }
function Add-Line([string]$t) { [IO.File]::AppendAllText($script:Report, "$t`r`n", (New-Object Text.UTF8Encoding $false)); Say $t }
function Pass([string]$title, [string]$how) { Add-Line "PASS $title`r`n    $how" }
function Fail([string]$title, [string]$why) { Add-Line "FAIL $title`r`n    WHY: $why"; $script:Bad++ }
function Save($bmp, [string]$name) { try { $bmp.Save((Join-Path $script:OutDir $name), [System.Drawing.Imaging.ImageFormat]::Png) } catch { } }

# --- what the shell gives Explorer, Start and the Apps list ---------------

function Test-ShellIcon([string]$What, [string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { Fail "shell icon: $What" "there is no $Path"; return }
    $bad = @(); $ok = @(); $info = @()
    foreach ($p in $script:Drawn) {
        try {
            $n = $null
            foreach ($pre in $false, $true) {
                $b = [ArborcloneAppIcon.Pixels]::ShellIcon($Path, $p, $pre)
                if (-not $b) { break }
                $d = [ArborcloneAppIcon.Pixels]::Differ($b, $script:Pics[$p])
                if ($null -eq $n -or $d -lt $n) { $n = $d; if ($d) { Save $b "shell-$($What -replace '[^A-Za-z0-9]+', '-')-$p.png" } }
                $b.Dispose()
                if ($d -eq 0) { break }
            }
            $msg = if ($null -eq $n) { "$p px: the shell gave a picture of another size" } elseif ($n) { "$p px: $n of $($p * $p) pixels differ" } else { $null }
            if (-not $msg) { $ok += $p }
            elseif ($script:ShellOwn -contains $p) { $bad += $msg }
            else { $info += $msg }
        } catch { $bad += "${p} px: $($_.Exception.Message)" }
    }
    $also = if ($info.Count) { "; the shell made its own picture (from another size) at $($info -join '; ')" } else { '' }
    if ($bad.Count) { Fail "shell icon: $What" "$($bad -join '; ')$also ($Path)" }
    else { Pass "shell icon: $What" "at $($ok -join ', ') px the shell's picture is arborclone-app-<px>.png$also ($Path)" }
}

# --- the screen ------------------------------------------------------------

function Set-Plain {
    $k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
    Set-ItemProperty -Path $k -Name EnableTransparency -Value 0 -Type DWord
    if (-not ('ArborcloneAppIcon.Broadcast' -as [type])) {
        Add-Type -Namespace ArborcloneAppIcon -Name Broadcast -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);'
    }
    $r = [IntPtr]::Zero
    [void][ArborcloneAppIcon.Broadcast]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 5000, [ref]$r)
}

# Visible top-level windows that pass `$Where` (gets Handle, Pid, Class,
# Title), waited for up to `$Seconds`.
function Get-Windows([scriptblock]$Where, [int]$Seconds = 0) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $w = @([ArborcloneAppIcon.Pixels]::Windows() | ForEach-Object { [pscustomobject]@{ Handle = $_[0]; Pid = $_[1]; Class = $_[2]; Title = $_[3] } } | Where-Object $Where)
        if ($w.Count) { return $w }
        if ($Seconds) { Start-Sleep -Milliseconds 500 }
    } while ($clock.Elapsed.TotalSeconds -lt $Seconds)
    return @()
}
function Get-Rect($Handle) { $r = [ArborcloneAppIcon.Pixels]::WindowRect([IntPtr]$Handle); [pscustomobject]@{ X = $r[0]; Y = $r[1]; W = $r[2]; H = $r[3] } }
function Show-Front($Handle) { [void][ArborcloneAppIcon.Pixels]::ShowWindow([IntPtr]$Handle, 9); [void][ArborcloneAppIcon.Pixels]::SetForegroundWindow([IntPtr]$Handle); Start-Sleep -Seconds 2 }
function Get-Screen { [void][ArborcloneAppIcon.Pixels]::SetCursorPos(1, 1); Start-Sleep -Milliseconds 800; $s = Get-DisplayScale; [ArborcloneAppIcon.Pixels]::Capture(0, 0, $s.Width, $s.Height) }
function Get-Small { [ArborcloneDisplay.Scale]::GetSystemMetricsForDpi(49, [ArborcloneDisplay.Scale]::MainDpi()) }

# Where in `$Region` of the screen picture a drawing is, exactly. With
# -Placed, also each drawing placed K/64 of a pixel to the right (the
# taskbar does that, D-083). Returns what was found, as text.
function Find-Drawings($Shot, $Region, [int[]]$Sizes = $script:Drawn, [switch]$Placed, [switch]$Arrow) {
    $hits = @()
    foreach ($p in $Sizes) {
        if ($p -gt $Region.W -or $p -gt $Region.H) { continue }
        $skip = if ($Arrow) { Get-ArrowMask $script:Pics[$p] } else { $null }
        foreach ($h in [ArborcloneAppIcon.Pixels]::FindExact($Shot, $Region.X, $Region.Y, $Region.W, $Region.H, $script:Pics[$p], $null, 0, $skip)) { $hits += [pscustomobject]@{ Px = $p; X = $h[0]; Y = $h[1]; K = 0 } }
        if ($Placed -and -not @($hits | Where-Object Px -eq $p).Count) {
            foreach ($k in 1..63) {
                $sh = [ArborcloneAppIcon.Pixels]::Shifted($script:Pics[$p], $k / 64.0)
                $found = [ArborcloneAppIcon.Pixels]::FindExact($Shot, $Region.X, $Region.Y, $Region.W, $Region.H, $sh, [ArborcloneAppIcon.Pixels]::Blended($script:Pics[$p], $k / 64.0), 4)
                $sh.Dispose()
                if ($found.Count) { foreach ($h in $found) { $hits += [pscustomobject]@{ Px = $p; X = $h[0]; Y = $h[1]; K = $k } }; break }
            }
        }
    }
    return $hits
}
# The desktop: the shortcut arrow Windows lays over the icon, bottom left,
# and every pixel the drawing does not fully cover (the wallpaper is a
# photo, so what shows through them is no one colour) are left out of the
# comparison; every other pixel must still be exact.
function Get-ArrowMask($Pic) {
    $Px = $Pic.Width
    $m = New-Object bool[] ($Px * $Px); $a = [int][Math]::Ceiling($Px * 0.45)
    for ($y = 0; $y -lt $Px; $y++) { for ($x = 0; $x -lt $Px; $x++) {
        $m[$y * $Px + $x] = ($y -ge $Px - $a -and $x -lt $a) -or $Pic.GetPixel($x, $y).A -lt 255
    } }
    return , $m
}

# Which drawing Windows scaled for a tile it drew at no drawn size: each
# drawing scaled to the size the tile suggests (its edge blends, so the
# icon is up to 3 px larger than the tile measures) with four of GDI+'s
# filters, laid where the tile is, and the mean difference per channel
# (0 = the same). Windows' own scaler is none of these, so this says which
# drawing it is most like, not which it is.
function Get-SourceGuess($Shot, $Tile, [switch]$Arrow) {
    $pad = 6
    $cx = [Math]::Max(0, $Tile[0] - $pad); $cy = [Math]::Max(0, $Tile[1] - $pad)
    $cw = [Math]::Min($Shot.Width - $cx, $Tile[2] + 2 * $pad); $ch = [Math]::Min($Shot.Height - $cy, $Tile[3] + 2 * $pad)
    $crop = $Shot.Clone((New-Object System.Drawing.Rectangle($cx, $cy, $cw, $ch)), $Shot.PixelFormat)
    # The background: just left of the tile, half way down.
    $bg = $crop.GetPixel([Math]::Max(0, $Tile[0] - $cx - 3), [Math]::Min($ch - 1, $Tile[1] - $cy + [int]($Tile[3] / 2))).ToArgb() -band 0xFFFFFF
    $best = @{}
    $w = [Math]::Max($Tile[2], $Tile[3])
    foreach ($s in $w..($w + 3)) {
        foreach ($d in $script:Drawn) {
            foreach ($mode in 3, 4, 6, 7) {
                $sc = if ($d -eq $s) { $script:Pics[$d] } else { [ArborcloneAppIcon.Pixels]::ScaledWith($script:Pics[$d], $s, $mode) }
                $skip = if ($Arrow) { Get-ArrowMask $sc } else { $null }
                foreach ($o in 0..($s - $w)) {
                    $v = [ArborcloneAppIcon.Pixels]::MeanDiff($crop, $Tile[0] - $cx - $o, $Tile[1] - $cy - $o, $sc, $bg, $skip)
                    $k = "$d"
                    if (-not $best.ContainsKey($k) -or $v -lt $best[$k].V) { $best[$k] = [pscustomobject]@{ D = $d; S = $s; V = $v } }
                }
                if ($d -ne $s) { $sc.Dispose() }
                if ($d -eq $s) { break }
            }
        }
    }
    $crop.Dispose()
    $r = @($best.Values | Sort-Object V | Select-Object -First 3)
    $size = $r[0].S
    $from = ($r | ForEach-Object { "$($_.D) px$(if ($_.D -eq $_.S) { ' (as drawn)' }) $([Math]::Round($_.V, 1))" }) -join ', '
    "drawn at about $size px$(if ($script:Drawn -contains $size) { ' (a drawn size, but not that drawing)' } else { ' (no drawing of that size)' }); most like, as mean difference per channel: $from"
}
function Format-Hits($Hits) { ($Hits | ForEach-Object { "arborclone-app-$($_.Px).png at $($_.X),$($_.Y)$(if ($_.K) { " placed $($_.K)/64 of a pixel to the right" })" }) -join '; ' }

# One place: PASS when a drawing is there exactly. When none is, the nearest
# at `$Px` (the size Windows uses there) and how far off it is.
function Test-Region([string]$Title, $Shot, $Region, [int]$Px, [string]$Tag, [switch]$Placed, [switch]$Arrow) {
    if (-not $Region -or $Region.W -le 0 -or $Region.H -le 0) { Fail $Title 'the place was not found on the screen'; return }
    try { $c = $Shot.Clone((New-Object System.Drawing.Rectangle([Math]::Max(0, $Region.X), [Math]::Max(0, $Region.Y), [Math]::Min($Region.W, $Shot.Width - [Math]::Max(0, $Region.X)), [Math]::Min($Region.H, $Shot.Height - [Math]::Max(0, $Region.Y)))), $Shot.PixelFormat); Save $c "$Tag.png" } catch { $c = $null }
    $hits = @(Find-Drawings $Shot $Region -Placed:$Placed -Arrow:$Arrow)
    if ($hits.Count) {
        $note = if (@($hits | Where-Object Px -eq $Px).Count) { '' } else { " (Windows' size for this place is $Px px)" }
        # The other icons there, which no drawing matched: what Windows drew.
        $others = @(Get-TileList $Shot $Region | Where-Object { $tl = $_; -not @($hits | Where-Object { $tl[0] -lt $_.X + $_.Px -and $_.X -lt $tl[0] + $tl[2] -and $tl[1] -lt $_.Y + $_.Px -and $_.Y -lt $tl[1] + $tl[3] }).Count } | Select-Object -First 3 | ForEach-Object { "tile at $($_[0]),$($_[1]): $(Get-SourceGuess $Shot $_ -Arrow:$Arrow)" })
        Pass $Title "$(Format-Hits $hits)$note; looked in $($Region.W) x $($Region.H) at $($Region.X),$($Region.Y); app tiles drawn there: $(Get-Tiles $Shot $Region)$(if ($others.Count) { '; not a drawing: ' + ($others -join '; ') })"
        $h = $hits[0]
        try { $i = $Shot.Clone((New-Object System.Drawing.Rectangle($h.X, $h.Y, ($h.Px + [int]($h.K -ne 0)), $h.Px)), $Shot.PixelFormat); Save $i "$Tag-icon.png"; $i.Dispose() } catch { }
    } else {
        $near = ''
        if (-not $script:Pics.ContainsKey($Px)) { $near = "; Windows' size for this place is $Px px, and there is no $Px px drawing" }
        elseif ($c -and $Px -le $c.Width -and $Px -le $c.Height -and $c.Width * $c.Height -le 200000) {
            $r = [ArborcloneAppIcon.Pixels]::Find($c, $script:Pics[$Px], $null, 0)
            if ($r) { $near = "; nearest: arborclone-app-$Px.png with $($r[2]) of $($Px * $Px) pixels wrong at $($r[0]),$($r[1]) (Windows shows another picture there, such as one it scaled)" }
        }
        # What Windows drew instead: per tile, the size and the drawing it
        # is most like (at most three tiles, the largest first).
        $guess = @(Get-TileList $Shot $Region | Select-Object -First 3 | ForEach-Object { "tile at $($_[0]),$($_[1]): $(Get-SourceGuess $Shot $_ -Arrow:$Arrow)" })
        Fail $Title "no drawn size is there exactly (looked in $($Region.W) x $($Region.H) at $($Region.X),$($Region.Y))$near; app tiles drawn there: $(Get-Tiles $Shot $Region)$(if ($guess.Count) { '; ' + ($guess -join '; ') })"
    }
    if ($c) { $c.Dispose() }
}

function Get-TitleBar($Rect) { $s = Get-Small; [pscustomobject]@{ X = $Rect.X; Y = $Rect.Y; W = [Math]::Min($Rect.W, 6 * $s); H = [Math]::Min($Rect.H, 4 * $s) } }
function Get-Taskbar { $w = @(Get-Windows { $_.Class -eq 'Shell_TrayWnd' }); if ($w.Count) { Get-Rect $w[0].Handle } else { $null } }
function Get-TaskbarPx { [int][Math]::Round(24 * [ArborcloneDisplay.Scale]::MainDpi() / 96) }

# A window: its title bar, and the taskbar (where its button is).
function Test-Window([string]$What, $Win, [int]$Percent, [string]$Tag) {
    Show-Front $Win.Handle
    $shot = Get-Screen
    Save $shot "$Tag-screen.png"
    $r = Get-Rect $Win.Handle
    Test-Region "$What at $Percent %: title bar" $shot (Get-TitleBar $r) (Get-Small) "$Tag-titlebar"
    Test-Region "$What at $Percent %: taskbar button" $shot (Get-Taskbar) (Get-TaskbarPx) "$Tag-taskbar" -Placed
    $shot.Dispose()
}

function Close-Window($Handle) { [void][ArborcloneAppIcon.Broadcast]::SendMessageTimeout([IntPtr]$Handle, 0x10, [IntPtr]::Zero, $null, 2, 3000, [ref][IntPtr]::Zero) }

function Test-Settings([int]$Percent) {
    foreach ($w in Get-Windows { $_.Title -eq $script:SettingsTitle }) { Close-Window $w.Handle }
    Start-Sleep -Seconds 2
    Start-Process -FilePath $exe -ArgumentList '--open=settings'
    $w = @(Get-Windows { $_.Title -eq $script:SettingsTitle } 30)
    if (-not $w.Count) { Fail "Settings window at $Percent %" 'it did not open'; return }
    Test-Window 'Settings window' $w[0] $Percent "settings-$Percent"
    Close-Window $w[0].Handle
}

function Test-NavigationPane([int]$Percent) {
    $title = "Explorer's navigation pane at $Percent %: the Arborclone folder"
    $before = @(Get-Windows { $_.Class -eq 'CabinetWClass' } | ForEach-Object Handle)
    Start-Process explorer.exe -ArgumentList 'shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}'
    $w = @(Get-Windows { $_.Class -eq 'CabinetWClass' -and $before -notcontains $_.Handle } 30)
    if (-not $w.Count) { Fail $title 'no Explorer window opened'; return }
    Start-Sleep -Seconds 3
    Show-Front $w[0].Handle
    $shot = Get-Screen
    $r = Get-Rect $w[0].Handle
    try { $c = $shot.Clone((New-Object System.Drawing.Rectangle($r.X, $r.Y, [Math]::Min($r.W, $shot.Width - $r.X), [Math]::Min($r.H, $shot.Height - $r.Y))), $shot.PixelFormat); Save $c "explorer-$Percent.png"; $c.Dispose() } catch { }
    # The navigation pane: the window's left part, below its toolbars.
    $pane = [pscustomobject]@{ X = $r.X; Y = $r.Y + [int]($r.H * 0.15); W = [int][Math]::Min($r.W * 0.4, 360 * [ArborcloneDisplay.Scale]::MainDpi() / 96); H = [int]($r.H * 0.85) }
    Test-Region $title $shot $pane (Get-Small) "explorer-$Percent-pane"
    $shot.Dispose()
    Close-Window $w[0].Handle
}

function Test-StartSearch([int]$Percent) {
    $title = "Start menu search at $Percent %"
    [ArborcloneAppIcon.Pixels]::keybd_event(0x5B, 0, 0, [UIntPtr]::Zero); [ArborcloneAppIcon.Pixels]::keybd_event(0x5B, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Seconds 2
    [System.Windows.Forms.SendKeys]::SendWait('Arborclone')
    Start-Sleep -Seconds 5
    $shot = Get-Screen
    Save $shot "start-$Percent.png"
    $w = Get-StartWindows
    Test-Region $title $shot (Get-StartRegion $w) ([int][Math]::Round(32 * [ArborcloneDisplay.Scale]::MainDpi() / 96)) "start-$Percent-window"
    $shot.Dispose()
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep -Seconds 1
}

# Start's window, or else the middle of the screen above the taskbar
# (where Start opens; the desktop's icons and the taskbar left out).
function Get-StartRegion($Found) {
    # (A function that found nothing hands over $null, and @($null) has one item.)
    $f = @($Found | Where-Object { $_ })
    if ($f.Count) { return $f[0].R }
    $s = Get-DisplayScale; $tb = Get-Taskbar; $bottom = if ($tb) { $tb.Y } else { $s.Height }
    [pscustomobject]@{ X = [int]($s.Width * 0.2); Y = 0; W = [int]($s.Width * 0.6); H = $bottom }
}
function Get-StartWindows {
    $hosts = @(Get-Process SearchHost, StartMenuExperienceHost -ErrorAction SilentlyContinue | ForEach-Object Id)
    @(Get-Windows { $hosts -contains $_.Pid } | ForEach-Object { $_ | Add-Member -NotePropertyName R -NotePropertyValue (Get-Rect $_.Handle) -PassThru } | Where-Object { $_.R.W -gt 200 -and $_.R.H -gt 200 } | Sort-Object { $_.R.W * $_.R.H } -Descending)
}
function Send-WinKey { [ArborcloneAppIcon.Pixels]::keybd_event(0x5B, 0, 0, [UIntPtr]::Zero); [ArborcloneAppIcon.Pixels]::keybd_event(0x5B, 0, 2, [UIntPtr]::Zero) }

# Start's items named Arborclone, each with its place on the screen and
# the names of the groups it is in (such as "Pinned", "Recent", "All").
function Get-StartItems {
    $A = [System.Windows.Automation.AutomationElement]
    $out = @()
    foreach ($w in Get-StartWindows) {
        $root = $A::FromHandle([IntPtr]$w.Handle)
        foreach ($e in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) {
            $n = "$($e.Current.Name)"
            if ($n -notlike 'Arborclone*' -or $e.Current.IsOffscreen) { continue }
            $r = $e.Current.BoundingRectangle
            if ($r.Width -lt 8 -or $r.Height -lt 8) { continue }
            $groups = @(); $tw = [System.Windows.Automation.TreeWalker]::ControlViewWalker; $p = $tw.GetParent($e)
            while ($p -and $groups.Count -lt 6) { if ("$($p.Current.Name)") { $groups += "$($p.Current.Name)" }; $p = $tw.GetParent($p) }
            $out += [pscustomobject]@{ E = $e; Name = $n; Type = $e.Current.ControlType.ProgrammaticName -replace '^ControlType\.', ''; In = ($groups -join ' < '); R = [pscustomobject]@{ X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height } }
        }
    }
    # The outermost item for each place (an item and its own text share it).
    @($out | Sort-Object { $_.R.W * $_.R.H } -Descending | Where-Object { $o = $_; -not @($out | Where-Object { $_ -ne $o -and $_.R.W * $_.R.H -gt $o.R.W * $o.R.H -and $_.R.X -le $o.R.X -and $_.R.Y -le $o.R.Y -and $_.R.X + $_.R.W -ge $o.R.X + $o.R.W -and $_.R.Y + $_.R.H -ge $o.R.Y + $o.R.H }).Count } | Sort-Object { $_.R.Y })
}
function Find-Uia([string[]]$Names, $Type) {
    $A = [System.Windows.Automation.AutomationElement]
    foreach ($w in Get-StartWindows) {
        foreach ($e in $A::FromHandle([IntPtr]$w.Handle).FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $Type)))) {
            foreach ($n in $Names) { if ("$($e.Current.Name)".Trim() -like $n) { return $e } }
        }
    }
    foreach ($e in $A::RootElement.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $Type)))) {
        foreach ($n in $Names) { if ("$($e.Current.Name)".Trim() -like $n) { return $e } }
    }
    $null
}
function Invoke-Uia($E) {
    foreach ($pat in [System.Windows.Automation.InvokePattern]::Pattern, [System.Windows.Automation.ExpandCollapsePattern]::Pattern, [System.Windows.Automation.SelectionItemPattern]::Pattern) {
        $o = $null
        if ($E.TryGetCurrentPattern($pat, [ref]$o)) {
            if ($o -is [System.Windows.Automation.InvokePattern]) { $o.Invoke() } elseif ($o -is [System.Windows.Automation.ExpandCollapsePattern]) { $o.Expand() } else { $o.Select() }
            return $true
        }
    }
    $false
}
# Each Start item named Arborclone, looked at where it is.
function Test-StartItems([string]$What, [int]$Percent, [int]$Px, [string]$Tag) {
    $items = @(Get-StartItems)
    $shot = Get-Screen; Save $shot "$Tag.png"
    if (-not $items.Count) { Fail "$What at $Percent %" "Start shows no item named Arborclone (picture $Tag.png)" }
    $k = 0
    foreach ($it in $items) {
        $k++
        $reg = [pscustomobject]@{ X = $it.R.X - 4; Y = $it.R.Y - 4; W = $it.R.W + 8; H = $it.R.H + 8 }
        Test-Region "$What at $Percent %: '$($it.Name)' ($($it.Type) in $($it.In))" $shot $reg $Px "$Tag-$k"
    }
    $shot.Dispose()
}

# Start opened: Arborclone pinned through Start's own menu ("Pin to
# Start" on its Recent item; Windows has no supported way to pin from a
# script, and the "Configure Start pins" policy did not show in Start
# without a new sign-in), its pinned and recent icons; then "All" in List
# view, scrolled to Arborclone.
function Test-StartMenu([int]$Percent) {
    $dpi = [ArborcloneDisplay.Scale]::MainDpi()
    Send-WinKey; Start-Sleep -Seconds 3
    if (-not $script:StartPinned) {
        $script:StartPinned = $true
        $it = @(Get-StartItems | Where-Object { $_.In -notlike '*Pinned*' }) | Select-Object -First 1
        if ($it) {
            try { $it.E.SetFocus() } catch { }
            Start-Sleep -Milliseconds 500
            [System.Windows.Forms.SendKeys]::SendWait('+{F10}'); Start-Sleep -Seconds 2
            $pin = Find-Uia @('Pin to Start') ([System.Windows.Automation.ControlType]::MenuItem)
            if ($pin -and (Invoke-Uia $pin)) { Say 'Arborclone pinned to Start through its menu' } else { Say 'Could not pin Arborclone to Start: no "Pin to Start" in its menu'; [System.Windows.Forms.SendKeys]::SendWait('{ESC}') }
            Start-Sleep -Seconds 2
            [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Seconds 1
            Send-WinKey; Start-Sleep -Seconds 3
        } else { Say 'Could not pin Arborclone to Start: Start shows no Arborclone item' }
    }
    Test-StartItems "Start's pinned and recent icons" $Percent ([int][Math]::Round(32 * $dpi / 96)) "startmenu-$Percent"
    # All: List view (once), then Arborclone scrolled into view.
    if (-not $script:StartListView) {
        $script:StartListView = $true
        $v = Find-Uia @('View*', '*Category*', '*Grid*') ([System.Windows.Automation.ControlType]::Button)
        if (-not $v) { $v = Find-Uia @('View*', '*Category*') ([System.Windows.Automation.ControlType]::MenuItem) }
        if ($v -and (Invoke-Uia $v)) {
            Start-Sleep -Seconds 1
            $l = Find-Uia @('List') ([System.Windows.Automation.ControlType]::MenuItem)
            if (-not $l) { $l = Find-Uia @('List') ([System.Windows.Automation.ControlType]::RadioButton) }
            if ($l -and (Invoke-Uia $l)) { Say "Start's All set to List view" } else { Say "Start's All: no List view to choose"; [System.Windows.Forms.SendKeys]::SendWait('{ESC}') }
            Start-Sleep -Seconds 2
        } else { Say "Start's All: its view button was not found" }
    }
    # The list's Arborclone item: not the pinned or recent one.
    $before = @(Get-StartItems | ForEach-Object { "$($_.R.X),$($_.R.Y)" })
    $A = [System.Windows.Automation.AutomationElement]
    foreach ($w in Get-StartWindows) {
        foreach ($e in $A::FromHandle([IntPtr]$w.Handle).FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, 'Arborclone')))) {
            $o = $null
            if ($e.TryGetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern, [ref]$o)) { try { $o.ScrollIntoView() } catch { } }
        }
    }
    Start-Sleep -Seconds 2
    $items = @(Get-StartItems | Where-Object { $before -notcontains "$($_.R.X),$($_.R.Y)" -or $_.In -like '*All*' })
    $shot = Get-Screen; Save $shot "startlist-$Percent.png"
    if (-not $items.Count) { Fail "Start's list of all apps at $Percent %" "Arborclone was not found in it (picture startlist-$Percent.png)" }
    $k = 0
    foreach ($it in $items) {
        $k++
        $reg = [pscustomobject]@{ X = $it.R.X - 4; Y = $it.R.Y - 4; W = $it.R.W + 8; H = $it.R.H + 8 }
        Test-Region "Start's list of all apps at $Percent %: '$($it.Name)' ($($it.Type) in $($it.In))" $shot $reg ([int][Math]::Round(24 * $dpi / 96)) "startlist-$Percent-$k"
    }
    $shot.Dispose()
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Milliseconds 500; [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep -Seconds 1
}
# The desktop: every window minimized, the shortcut's icon found without
# the arrow Windows lays over it, then the windows back.
function Test-Desktop([int]$Percent) {
    # Start or search left open by a place before would cover the desktop.
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Milliseconds 500; [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Seconds 1
    $shell = New-Object -ComObject Shell.Application
    $shell.MinimizeAll(); Start-Sleep -Seconds 3
    $shot = Get-Screen; Save $shot "desktop-$Percent.png"
    $s = Get-DisplayScale; $tb = Get-Taskbar; $bottom = if ($tb) { $tb.Y } else { $s.Height }
    Test-Region "desktop shortcut at $Percent %" $shot ([pscustomobject]@{ X = 0; Y = 0; W = $s.Width; H = $bottom }) ([int][Math]::Round(48 * [ArborcloneDisplay.Scale]::MainDpi() / 96)) "desktop-$Percent-icons" -Arrow
    $shot.Dispose()
    $shell.UndoMinimizeALL(); Start-Sleep -Seconds 2
}

# Explorer's medium icons: the install folder (Arborclone.exe and the
# uninstaller show the app icon) in Medium icons view (Ctrl+Shift+3).
function Test-ExplorerMedium([int]$Percent) {
    $title = "Explorer's medium icons at $Percent %"
    $before = @(Get-Windows { $_.Class -eq 'CabinetWClass' } | ForEach-Object Handle)
    Start-Process explorer.exe -ArgumentList "`"$installDir`""
    $w = @(Get-Windows { $_.Class -eq 'CabinetWClass' -and $before -notcontains $_.Handle } 30)
    if (-not $w.Count) { Fail $title 'no Explorer window opened'; return }
    Start-Sleep -Seconds 3
    Show-Front $w[0].Handle
    [System.Windows.Forms.SendKeys]::SendWait('^+3'); Start-Sleep -Seconds 3
    [void][ArborcloneAppIcon.Pixels]::SetCursorPos(1, 1); Start-Sleep -Milliseconds 800
    $shot = Get-Screen
    $r = Get-Rect $w[0].Handle
    try { $c = $shot.Clone((New-Object System.Drawing.Rectangle($r.X, $r.Y, [Math]::Min($r.W, $shot.Width - $r.X), [Math]::Min($r.H, $shot.Height - $r.Y))), $shot.PixelFormat); Save $c "explorer-medium-$Percent.png"; $c.Dispose() } catch { }
    # The files: right of the navigation pane, below the toolbars.
    $files = [pscustomobject]@{ X = $r.X + [int]($r.W * 0.25); Y = $r.Y + [int]($r.H * 0.15); W = [int]($r.W * 0.75); H = [int]($r.H * 0.85) }
    Test-Region $title $shot $files ([int][Math]::Round(48 * [ArborcloneDisplay.Scale]::MainDpi() / 96)) "explorer-medium-$Percent-files"
    $shot.Dispose()
    Close-Window $w[0].Handle
}

# The installer or uninstaller on its first page: looked at, then stopped.
function Test-Setup([string]$What, [string]$File, [int]$Percent) {
    if (-not $File -or -not (Test-Path -LiteralPath $File)) { Fail "$What at $Percent %" "no file to start ($File)"; return }
    $before = @(Get-Process | ForEach-Object Id)
    $p = Start-Process -FilePath $File -PassThru
    # Its window, from it or the copy of itself an uninstaller starts.
    $w = @(Get-Windows { $before -notcontains $_.Pid -and $_.Title -like '*Arborclone*' } 30)
    if (-not $w.Count) {
        $shot = Get-Screen; Save $shot "$What-$Percent-screen.png"; $shot.Dispose()
        Fail "$What at $Percent %" "no window of it appeared in 30 s (picture $What-$Percent-screen.png)"
    } else {
        Start-Sleep -Seconds 2
        Test-Window "$What ('$($w[0].Title)')" $w[0] $Percent "$What-$Percent"
    }
    Start-Sleep -Seconds 1
    # Stopped: what it started as and what it started (both started here).
    $mine = @(Get-Process | Where-Object { $before -notcontains $_.Id -and ($_.Id -eq $p.Id -or @($w | ForEach-Object Pid) -contains $_.Id) })
    foreach ($x in $mine) { try { Stop-Process -Id $x.Id -Force } catch { } }
    Start-Sleep -Seconds 2
}
# --- the round ---------------------------------------------------------------

$start = $null
try {
    Say "App icon check $($script:Stamp): scalings $($Scales -join ', ') %"
    $v = (Get-Item -LiteralPath $exe).VersionInfo
    Say "Installed: $exe, version $($v.ProductVersion)"
    Set-LargestResolution
    $d0 = Get-DisplayScale
    Say "Screen $($d0.Width) x $($d0.Height); it allows $($d0.Allowed -join ', ') %; Windows' system DPI (fixed at sign-in) $([ArborcloneAppIcon.Pixels]::GetDpiForSystem())"
    $missing = @($Scales | Where-Object { $d0.Allowed -notcontains $_ })
    if ($missing.Count) { Say "This screen does not allow $($missing -join ', ') %: not checked" }
    $Scales = @($Scales | Where-Object { $d0.Allowed -contains $_ })
    $start = $d0.Percent
    Set-Plain

    # The shell's pictures do not depend on the scaling.
    Test-ShellIcon 'Arborclone.exe' $exe
    $lnk = @(Get-ChildItem -Path (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'), (Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs') -Recurse -Filter 'Arborclone.lnk' -ErrorAction SilentlyContinue | Select-Object -First 1)
    if ($lnk.Count) { Test-ShellIcon 'Start menu shortcut' $lnk[0].FullName } else { Fail 'shell icon: Start menu shortcut' 'no Arborclone.lnk in either Start menu folder' }
    $un = Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall' -ErrorAction SilentlyContinue | ForEach-Object { Get-ItemProperty $_.PSPath } | Where-Object { "$($_.DisplayName)" -eq 'Arborclone' } | Select-Object -First 1
    $uninstaller = $null
    if ($un) {
        $icon = ("$($un.DisplayIcon)" -replace '"', '') -replace ',\d+$', ''
        Test-ShellIcon 'Apps list (DisplayIcon)' $icon
        $uninstaller = ("$($un.UninstallString)" -replace '^"([^"]+)".*$', '$1')
        Test-ShellIcon 'uninstaller file' $uninstaller
    } else { Fail 'shell icon: Apps list (DisplayIcon)' 'Arborclone is not in the Apps list' }
    if ($Setup) { Test-ShellIcon 'setup file' $Setup }

    foreach ($pc in $Scales) {
        try { Set-DisplayScale $pc } catch { Fail "scaling $pc %" "could not be set: $($_.Exception.Message)"; continue }
        Start-Sleep -Seconds 3
        Say "-- $pc %"
        # Each place on its own: a check that stops is reported with its
        # line, and the others still run.
        $places = @(
            @{ N = 'Settings window'; S = { Test-Settings $pc } },
            @{ N = "Explorer's navigation pane"; S = { Test-NavigationPane $pc } },
            @{ N = 'Start menu search'; S = { Test-StartSearch $pc } },
            @{ N = 'Start menu'; S = { Test-StartMenu $pc } },
            @{ N = 'desktop shortcut'; S = { Test-Desktop $pc } },
            @{ N = "Explorer's medium icons"; S = { Test-ExplorerMedium $pc } }
        )
        if ($Setup) { $places += @{ N = 'installer'; S = { Test-Setup 'installer' $Setup $pc } } }
        if ($uninstaller) { $places += @{ N = 'uninstaller'; S = { Test-Setup 'uninstaller' $uninstaller $pc } } }
        foreach ($pl in $places) {
            try { & $pl.S } catch { Fail "$($pl.N) at $pc %" "the check stopped: $($_.Exception.Message) (app-icon-check.ps1 line $($_.InvocationInfo.ScriptLineNumber))" }
        }
    }
} catch {
    Fail 'app icon check' "stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
} finally {
    if ($start) { try { Set-DisplayScale $start } catch { } }
}
Say "Done: $(if ($script:Bad) { "$($script:Bad) FAILED" } else { 'all passed' }). Report and pictures: $($script:OutDir)"
exit [int]($script:Bad -gt 0)
