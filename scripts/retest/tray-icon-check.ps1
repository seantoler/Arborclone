<#
.SYNOPSIS
  The tray icon check (D-083): for each state the tray shows (up to date,
  paused, syncing, attention, not set up) and each display scaling asked
  for, the picture Windows really shows in the notification area must be
  Arborclone's drawn PNG of that size, pixel for pixel.

.DESCRIPTION
  Runs on tester's desktop in the test machine (vm-run.ps1 -TrayIconCheck),
  with Arborclone installed, running and its test drives connected. It
  changes the machine's screen for the check (the largest resolution, the
  scaling, Windows' transparency effects off so the taskbar behind the
  icon is one colour, Arborclone's icon kept in view); the snapshot
  restored next undoes all of that. It changes nothing on this side of a
  real account: files only in its own run folder (_retest-<time>), which
  the kit's own cleanup (retest.ps1 -CleanUpEarlierRuns) removes before
  the last state.

  The states, in this order:
    uptodate   as Arborclone is
    paused     "Pause all syncing", then "Resume all syncing"
    syncing    one drive paused with a new file in its run folder (work
               waiting, and not every drive paused), then resumed
    attention  a conflict in another drive's run folder: a file edited here
               while the drive is paused and changed in the cloud, then
               the drive resumed (as the kit's check 4)
    notsetup   every drive removed from Arborclone (nothing is deleted in
               a cloud; the sign-ins are kept). Last: nothing is set up
               again afterwards; the snapshot restored next has the drives.

  How the picture is found: the tray icon is the taskbar button whose name
  (its tooltip) starts with "Arborclone"; its screen pixels are compared
  with the PNG laid over the taskbar's colour at every position inside the
  button. A pixel the PNG covers fully must be exactly that colour, one it
  leaves clear exactly the taskbar's, and a half-covered edge pixel within
  2 of the blend (rounding). Where the taskbar's layout puts the icon
  between two pixels (125 % always, 150 % for some states: 21 x 20 or
  25 x 24 on screen), Windows draws the same picture unscaled that
  fraction of a pixel to the right, each column a blend of two of the
  PNG's. The check then fits the fraction (in 64ths) and compares that
  placement: pixels that are not a blend as strictly as above, a blended
  one within 4 (Windows rounds the blend its own way); the report names
  the fraction. As counter-checks, the same comparison (placed the same
  way) with the other sizes scaled to this size, and with the other
  states at this size, must NOT match: so a picture scaled from another
  size would fail.

  Writes report.txt (PASS / FAIL lines) and, per state and scaling, a
  picture of the notification area and of the icon, in
  <OutRoot>\arborclone-tray-icon-check-<time>.
#>
param(
    [string]$OutRoot,
    [int[]]$Scales = @(100, 125, 150, 200),
    [string[]]$States = @('uptodate', 'paused', 'syncing', 'attention', 'notsetup'),
    [string]$TestAccounts,
    [string]$Snapshot,
    [string]$Png
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
Assert-TestMachine
. (Join-Path $PSScriptRoot 'display-scale.ps1')
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing

if (-not ('ArborcloneTray.Pixels' -as [type])) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
namespace ArborcloneTray {
public static class Pixels {
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);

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

    // The best place of `icon` (straight alpha) inside `shot`, laid over the
    // background colour found around it. Returns: x, y, wrong pixels, the
    // largest difference on any channel, the background (RGB).
    public static int[] Find(Bitmap shot, Bitmap icon) { return Find(shot, icon, null, 0); }

    // `blended`: pixels that are a blend Windows computed (a placement
    // between pixels); there Windows' rounding may differ from ours by up
    // to `blendTol`.
    public static int[] Find(Bitmap shot, Bitmap icon, bool[] blended, int blendTol) {
        int sw = shot.Width, sh = shot.Height, iw = icon.Width, ih = icon.Height;
        var s = Argb(shot); var p = Argb(icon);
        int[] best = null;
        for (int oy = 0; oy + ih <= sh; oy++) for (int ox = 0; ox + iw <= sw; ox++) {
            // The background: the commonest colour where the icon is clear.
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
            }
            if (best == null || wrong < best[2] || (wrong == best[2] && worst < best[3])) best = new int[] { ox, oy, wrong, worst, bg };
        }
        return best;
    }

    // Which pixels of Shifted(src, f) blend two different colours.
    public static bool[] Blended(Bitmap src, double f) {
        int w = src.Width, h = src.Height;
        var p = Argb(src);
        var r = new bool[(w + 1) * h];
        if (f == 0) return r;
        for (int y = 0; y < h; y++) for (int x = 0; x <= w; x++) {
            int left = x - 1 >= 0 ? p[y * w + x - 1] : 0, right = x < w ? p[y * w + x] : 0;
            r[y * (w + 1) + x] = left != right;
        }
        return r;
    }

    // `src` unscaled but placed `f` of a pixel to the right, as the taskbar
    // places it where its layout falls between two pixels (125 %): each
    // column is the blend of two neighbouring columns of `src`, one pixel
    // wider. Blended premultiplied, returned with straight alpha.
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

    // `src` drawn at `px` by px, smoothly, as Windows would shrink or
    // enlarge a picture of another size.
    public static Bitmap Scaled(Bitmap src, int px) {
        var b = new Bitmap(px, px, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(b)) {
            g.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = System.Drawing.Drawing2D.PixelOffsetMode.HighQuality;
            g.DrawImage(src, new Rectangle(0, 0, px, px));
        }
        return b;
    }
}
}
'@
}
# This thread sees the screen's real pixels and positions at any scaling.
[void][ArborcloneTray.Pixels]::SetThreadDpiAwarenessContext([IntPtr](-4))

$script:Stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
if (-not $OutRoot) { $OutRoot = $env:PUBLIC }
$script:OutDir = Join-Path $OutRoot "arborclone-tray-icon-check-$($script:Stamp)"
[void](New-Item -ItemType Directory -Force $script:OutDir)
$script:Report = Join-Path $script:OutDir 'report.txt'
$script:Bad = 0
if (-not $Png) { $Png = Join-Path $PSScriptRoot 'tray-icons' }
$runName = "_retest-$($script:Stamp)"

function Say([string]$t) { Write-Host "$((Get-Date).ToString('HH:mm:ss'))  $t" }
function Add-Line([string]$t) { [IO.File]::AppendAllText($script:Report, "$t`r`n", (New-Object Text.UTF8Encoding $false)); Say $t }

function Ask([string]$method, $params = @{}, [int]$timeoutSec = 120) {
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')", [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(5000)
        $bytes = [Text.Encoding]::UTF8.GetBytes((@{ jsonrpc = '2.0'; id = 1; method = $method; params = $params } | ConvertTo-Json -Compress -Depth 8) + "`n")
        $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, (New-Object Text.UTF8Encoding $false))
        while ($true) {
            $task = $reader.ReadLineAsync()
            if (-not $task.Wait($timeoutSec * 1000)) { throw "no answer to $method in $timeoutSec s" }
            $msg = $task.Result | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally { $pipe.Dispose() }
}

function Wait-State([string]$Want, [int]$Seconds = 300) {
    $clock = [Diagnostics.Stopwatch]::StartNew(); $s = $null
    while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
        try { $s = Ask 'status'; if ("$($s.state)" -like $Want) { return $true } } catch { }
        Start-Sleep -Seconds 2
    }
    Say "   the state stayed '$($s.state)' (wanted '$Want')"
    return $false
}

$rclone = Join-Path $env:LOCALAPPDATA 'Programs\Arborclone\rclone.exe'
# Arborclone keeps its sign-ins in its own rclone file (D-090): this
# script's rclone uses a throwaway copy of it, deleted when the script
# ends, so that it never writes Arborclone's file nor the tester's own.
# Before D-090 there is none, and rclone's own file is used as before.
function Get-KitConfigArgs {
    if ($null -eq $script:KitConfig) {
        $script:KitConfig = ''
        $ours = Join-Path $env:LOCALAPPDATA 'Arborclone\rclone.conf'
        if (Test-Path -LiteralPath $ours) {
            $script:KitConfig = Join-Path ([IO.Path]::GetTempPath()) "arborclone-kit-$PID.conf"
            Copy-Item -LiteralPath $ours -Destination $script:KitConfig -Force
        }
    }
    if ($script:KitConfig) { return @('--config', $script:KitConfig) }
    return @()
}
function Remove-KitConfig { if ($script:KitConfig) { Remove-Item -LiteralPath $script:KitConfig -Force -ErrorAction SilentlyContinue; $script:KitConfig = $null } }

function Invoke-Cloud([string[]]$A) {
    $o = & $rclone @(Get-KitConfigArgs) @A 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw "rclone $($A[0]): $($o.Trim())" }
}

# --- the screen ------------------------------------------------------

function Set-TaskbarPlain {
    # One colour behind the icon: transparency effects off (as Settings >
    # Personalization > Colors does), told to Explorer at once.
    $k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
    Set-ItemProperty -Path $k -Name EnableTransparency -Value 0 -Type DWord
    if (-not ('ArborcloneTray.Broadcast' -as [type])) {
        Add-Type -Namespace ArborcloneTray -Name Broadcast -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);'
    }
    $r = [IntPtr]::Zero
    [void][ArborcloneTray.Broadcast]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 5000, [ref]$r)
}

function Set-IconInView {
    # Windows 11 puts a new program's icon behind the "^" button; Settings >
    # Personalization > Taskbar > Other system tray icons keeps it in view
    # with this value.
    $n = 0
    foreach ($k in Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue) {
        $p = Get-ItemProperty $k.PSPath
        if ("$($p.ExecutablePath)" -like '*\Arborclone.exe') { Set-ItemProperty -Path $k.PSPath -Name IsPromoted -Value 1 -Type DWord; $n++ }
    }
    return $n
}

function Find-TrayButton {
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $bar = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, 'Shell_TrayWnd')))
    if (-not $bar) { return $null }
    $all = $bar.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($e in $all) {
        $n = "$($e.Current.Name)"
        if ($n -like 'Arborclone*' -and -not $e.Current.IsOffscreen) {
            $r = $e.Current.BoundingRectangle
            if ($r.Width -gt 0 -and $r.Height -gt 0) { return [pscustomobject]@{ Name = $n; X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height } }
        }
    }
    return $null
}

# The tooltip now shown. Windows 11 can name the button with an earlier
# tooltip in front ("Arborclone - Up to date Arborclone - Paused"): the
# current one is the last part that starts with the app's name.
function Get-Tip([string]$Name) {
    $i = $Name.LastIndexOf('Arborclone')
    if ($i -lt 0) { return $Name }
    return $Name.Substring($i)
}

# `$Pic` found in `$Shot`: as it is (K = 0), or placed K/64 of a pixel to
# the right, each column a blend of two of the picture's; a blended pixel
# within 4 of the prediction (Windows' own rounding of the blend: up to 4
# seen at 39/64, 1 at 32/64), every other pixel as strict as ever.
$script:BlendTol = 4
function Find-Placed($Shot, $Pic, [int]$K) {
    if ($K -eq 0) { return [ArborcloneTray.Pixels]::Find($Shot, $Pic) }
    $f = $K / 64.0
    $t = [ArborcloneTray.Pixels]::Shifted($Pic, $f)
    try { return [ArborcloneTray.Pixels]::Find($Shot, $t, [ArborcloneTray.Pixels]::Blended($Pic, $f), $script:BlendTol) } finally { $t.Dispose() }
}

function Get-Picture([string]$State, [int]$Px) {
    $f = Join-Path $Png "arborclone-tray-$State-$Px.png"
    if (-not (Test-Path -LiteralPath $f)) { throw "no picture $f" }
    return [System.Drawing.Bitmap]::FromFile($f)
}

$script:Drawn = @(16, 20, 24, 28, 32, 40, 48, 64)
function Get-DrawnSize([int]$TrayPx) { foreach ($p in $script:Drawn) { if ($p -ge $TrayPx) { return $p } }; return 64 }

# One state at one scaling: the shown picture against the drawn one.
function Test-Shown([string]$State, [int]$Percent, [string]$Words) {
    $trayPx = Get-TrayIconSize
    $px = Get-DrawnSize $trayPx
    $want = Get-Picture $State $px
    $clock = [Diagnostics.Stopwatch]::StartNew(); $last = $null; $btn = $null; $shot = $null; $k = 0
    # The app looks every 3 s; Windows redraws after that.
    while ($clock.Elapsed.TotalSeconds -lt 30) {
        [void][ArborcloneTray.Pixels]::SetCursorPos(10, 10)
        $btn = Find-TrayButton
        if ($btn) {
            if ($shot) { $shot.Dispose() }
            $shot = [ArborcloneTray.Pixels]::Capture($btn.X, $btn.Y, $btn.W, $btn.H)
            $last = Find-Placed $shot $want 0; $k = 0
            if ($last -and $last[2] -ne 0) {
                # Where the taskbar lays the icon out between two pixels, it
                # draws the same picture that fraction to the right.
                foreach ($kk in 1..63) {
                    $h2 = Find-Placed $shot $want $kk
                    if ($h2 -and ($h2[2] -lt $last[2] -or ($h2[2] -eq $last[2] -and $h2[3] -lt $last[3]))) { $last = $h2; $k = $kk }
                }
            }
            if ($last -and $last[2] -eq 0 -and (Get-Tip $btn.Name) -like "*$Words*") { break }
        }
        Start-Sleep -Milliseconds 1500
    }
    $shown = if ($k) { $px + 1 } else { $px }
    $tag = "$State-$Percent"
    $title = "tray $State at $Percent %"
    if (-not $btn) { Add-Line "FAIL $title`r`n    WHY: Arborclone's icon was not found in view on the taskbar"; $script:Bad++; return }
    # Pictures: the notification area, and the icon as found.
    try {
        $s = Get-DisplayScale
        $left = [Math]::Max(0, $btn.X - 8 * $px); $w = [Math]::Min($s.Width - $left, 22 * $px)
        $area = [ArborcloneTray.Pixels]::Capture($left, $btn.Y, $w, $btn.H)
        $area.Save((Join-Path $script:OutDir "tray-$tag.png"), [System.Drawing.Imaging.ImageFormat]::Png); $area.Dispose()
        $icon = [ArborcloneTray.Pixels]::Capture($btn.X + $last[0], $btn.Y + $last[1], $shown, $px)
        $icon.Save((Join-Path $script:OutDir "icon-$tag.png"), [System.Drawing.Imaging.ImageFormat]::Png); $icon.Dispose()
    } catch { Say "   (pictures: $($_.Exception.Message))" }
    # Counter-checks: the other sizes scaled to this one, the other states,
    # placed as the match was (the same fraction of a pixel, or none).
    $others = New-Object System.Collections.ArrayList
    foreach ($o in $script:Drawn | Where-Object { $_ -ne $px }) {
        $src = Get-Picture $State $o; $sc = [ArborcloneTray.Pixels]::Scaled($src, $px)
        $r = Find-Placed $shot $sc $k; $src.Dispose(); $sc.Dispose()
        [void]$others.Add(@{ What = "$o px scaled"; Wrong = $r[2] })
    }
    foreach ($o in @('uptodate', 'syncing', 'paused', 'attention', 'notsetup') | Where-Object { $_ -ne $State }) {
        $src = Get-Picture $o $px; $r = Find-Placed $shot $src $k; $src.Dispose()
        [void]$others.Add(@{ What = $o; Wrong = $r[2] })
    }
    $alsoMatched = @($others | Where-Object { $_.Wrong -eq 0 })
    $counter = ($others | ForEach-Object { "$($_.What) $($_.Wrong)" }) -join ', '
    $bg = '#{0:X6}' -f $last[4]
    $tip = Get-Tip $btn.Name
    $ok = ($last[2] -eq 0) -and ($tip -like "*$Words*") -and (-not $alsoMatched.Count)
    $how = if ($k) { "drawn unscaled, placed by the taskbar $k/64 of a pixel to the right (each column a blend of two of the PNG's, within $($script:BlendTol) on a blended pixel; $shown x $px on screen)" } else { 'pixel for pixel' }
    if ($ok) {
        Add-Line "PASS $title`r`n    the tray icon is arborclone-tray-$State-$px.png $how (tray icon size $trayPx px; at $($last[0]),$($last[1]) in the button; largest difference $($last[3]) on a half-covered pixel; taskbar $bg); tooltip '$tip' (Windows names the button '$($btn.Name)'); wrong pixels against the counter-checks: $counter"
    } else {
        $why = @()
        if ($last[2] -ne 0) { $why += "$($last[2]) of $($shown * $px) pixels differ from arborclone-tray-$State-$px.png (largest difference $($last[3]); taskbar $bg; best fit $how)" }
        if ($tip -notlike "*$Words*") { $why += "the tooltip is '$tip' (button name '$($btn.Name)'), not '$Words'" }
        if ($alsoMatched.Count) { $why += "it also matches $(($alsoMatched | ForEach-Object { $_.What }) -join ', ')" }
        Add-Line "FAIL $title`r`n    WHY: $($why -join '; ') (tray icon size $trayPx px; counter-checks: $counter)"
        $script:Bad++
    }
    $want.Dispose(); if ($shot) { $shot.Dispose() }
}

function Test-AllScales([string]$State, [string]$Words) {
    foreach ($p in $Scales) {
        try { Set-DisplayScale $p } catch { Add-Line "FAIL tray $State at $p %`r`n    WHY: the scaling could not be set: $($_.Exception.Message)"; $script:Bad++; continue }
        Start-Sleep -Seconds 2
        Test-Shown $State $p $Words
    }
}

# --- the round -------------------------------------------------------

$start = $null
try {
    Say "Tray icon check $($script:Stamp): states $($States -join ', '); scalings $($Scales -join ', ') %"
    $s = Ask 'status'
    Say "Arborclone $($s.version), commit $($s.commit); state '$($s.state)'"
    Set-LargestResolution
    $d0 = Get-DisplayScale
    Say "Screen $($d0.Width) x $($d0.Height); it allows $($d0.Allowed -join ', ') %"
    $missing = @($Scales | Where-Object { $d0.Allowed -notcontains $_ })
    if ($missing.Count) { Add-Line "FAIL tray scalings`r`n    WHY: this screen does not allow $($missing -join ', ') % (largest resolution $($d0.Width) x $($d0.Height)); the machine needs a larger screen (Hyper-V: Set-VMVideo while it is off)"; $script:Bad++ }
    $Scales = @($Scales | Where-Object { $d0.Allowed -contains $_ })
    $start = $d0.Percent
    Set-TaskbarPlain
    $n = Set-IconInView
    Start-Sleep -Seconds 3
    Say "Transparency effects off; Arborclone's icon kept in view ($n entries)"
    $drives = @(Ask 'drive.list')
    if (-not $drives.Count) { throw 'no drive is connected: the check needs the test drives' }

    if ($States -contains 'uptodate') {
        if (Wait-State 'Up to date' 600) { Test-AllScales 'uptodate' 'Up to date' }
        else { Add-Line "FAIL tray uptodate`r`n    WHY: Arborclone did not become up to date in 10 minutes"; $script:Bad++ }
    }
    if ($States -contains 'paused') {
        [void](Ask 'pause_all')
        if (Wait-State 'Paused' 60) { Test-AllScales 'paused' 'Paused' }
        else { Add-Line "FAIL tray paused`r`n    WHY: Pause all syncing did not make it 'Paused'"; $script:Bad++ }
        [void](Ask 'resume_all')
        [void](Wait-State 'Up to date' 300)
    }
    if ($States -contains 'syncing') {
        $d = $drives[0]
        [void](Ask 'drive.pause' @{ drive_id = [int64]$d.id })
        $local = Join-Path $d.folder $runName
        [void](New-Item -ItemType Directory -Force $local)
        [IO.File]::WriteAllText((Join-Path $local 'tray syncing.txt'), "Made by the tray icon check; removed by the kit's cleanup.`r`n")
        if (Wait-State 'Syncing*' 120) { Test-AllScales 'syncing' 'Syncing' }
        else { Add-Line "FAIL tray syncing`r`n    WHY: a new file on a paused drive did not make it 'Syncing'"; $script:Bad++ }
        [void](Ask 'drive.resume' @{ drive_id = [int64]$d.id })
        [void](Wait-State 'Up to date' 300)
    }
    if ($States -contains 'attention') {
        $d = @($drives | Where-Object { $_.type -eq 'drime' }) + @($drives | Where-Object { $_.type -eq 'drive' }) | Select-Object -First 1
        if (-not $d) { $d = $drives[0] }
        $cloud = (("$($d.cloud_folder)".Trim('/') + "/$runName").TrimStart('/'))
        # A conflict, as the kit's check 4 makes one: a file on both sides,
        # edited here while its drive is paused and changed in the cloud,
        # then the drive resumed. (A name Windows does not allow, tried
        # first, did not reliably show as not synced.)
        $local = Join-Path $d.folder $runName
        [void](New-Item -ItemType Directory -Force $local)
        $file = Join-Path $local 'tray conflict.txt'
        [IO.File]::WriteAllText($file, "The version both sides start from.`r`n")
        $up = $false; $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not $up -and $clock.Elapsed.TotalSeconds -lt 300) {
            # Until the first upload the folder is not there either: rclone
            # says so on its error output, which must not stop the check.
            $o = $null
            try { $o = & $rclone lsf "$($d.remote):$cloud" 2>&1 | Where-Object { $_ -is [string] } } catch { }
            if ($LASTEXITCODE -eq 0 -and @($o) -contains 'tray conflict.txt') { $up = $true } else { Start-Sleep -Seconds 3 }
        }
        if ($up) {
            [void](Ask 'drive.pause' @{ drive_id = [int64]$d.id })
            Start-Sleep -Seconds 2
            [IO.File]::WriteAllText($file, "Edited on this PC while the drive was paused, and longer than before.`r`n")
            $tmp = Join-Path $env:TEMP "tray-conflict-$($script:Stamp).txt"
            [IO.File]::WriteAllText($tmp, "Changed in the cloud.`r`n")
            try { Invoke-Cloud @('copyto', $tmp, "$($d.remote):$cloud/tray conflict.txt") } finally { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
            [void](Ask 'drive.resume' @{ drive_id = [int64]$d.id })
            try { [void](Ask 'sync' @{ drive_id = [int64]$d.id }) } catch { }
        }
        if (-not $up) { Add-Line "FAIL tray attention`r`n    WHY: the conflict's first version did not reach the cloud in 5 minutes"; $script:Bad++ }
        elseif (Wait-State 'Attention needed' 300) { Test-AllScales 'attention' 'Attention needed' }
        else { Add-Line "FAIL tray attention`r`n    WHY: a conflict (edited here while paused, changed in the cloud) did not make it 'Attention needed'"; $script:Bad++ }
    }
    # The run folders go now, through the kit's own cleanup and its guards.
    if ($States -contains 'syncing' -or $States -contains 'attention') {
        Say 'Removing the run folders (retest.ps1 -CleanUpEarlierRuns)'
        $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'retest.ps1'), '-CleanUpEarlierRuns')
        if ($TestAccounts) { $a += @('-TestAccounts', $TestAccounts) }
        if ($TestAccounts -and $Snapshot) { $a += @('-Snapshot', $Snapshot) }
        & powershell.exe @a 2>&1 | ForEach-Object { Say "   $_" }
        if ($LASTEXITCODE -ne 0) { Add-Line "FAIL tray check's run folders`r`n    WHY: the kit's cleanup ended with code $LASTEXITCODE (see above)"; $script:Bad++ }
        else { Add-Line "PASS tray check's run folders removed (retest.ps1 -CleanUpEarlierRuns)" }
    }
    if ($States -contains 'notsetup') {
        foreach ($d in @(Ask 'drive.list')) { [void](Ask 'drive.remove' @{ drive_id = [int64]$d.id; forget = $true } 300) }
        if (Wait-State 'Not set up yet' 120) { Test-AllScales 'notsetup' 'Not set up yet' }
        else { Add-Line "FAIL tray notsetup`r`n    WHY: with no drive the state did not become 'Not set up yet'"; $script:Bad++ }
    }
} catch {
    Add-Line "FAIL tray icon check`r`n    WHY: stopped: $($_.Exception.Message)"
    $script:Bad++
} finally {
    if ($start) { try { Set-DisplayScale $start } catch { } }
    Remove-KitConfig
}
Say "Done: $(if ($script:Bad) { "$($script:Bad) FAILED" } else { 'all passed' }). Report and pictures: $($script:OutDir)"
exit [int]($script:Bad -gt 0)
