<#
.SYNOPSIS
  The tray panel check (UI batch 1, D-087): at each display scaling asked
  for (100, 125 and 150 % by default), the tray panel opens on a left
  click, sits above the clock, closes on a second click, on a click
  elsewhere and on Esc; the right-click menu has the owner's items; and
  once, "Open Arborclone" opens the panel and "Quit Arborclone..." asks
  first (Cancel keeps it running).

.DESCRIPTION
  Runs on tester's desktop in the test machine (vm-run.ps1
  -TrayPanelCheck), with Arborclone installed and running. It changes the
  screen (the largest resolution, the scaling, Arborclone's icon kept in
  view) and puts the scaling back at the end; the snapshot restored next
  undoes the rest. It changes no file and no drive: nothing syncs, pauses
  or quits (Quit is answered with Cancel).

  Writes report.txt (PASS / FAIL lines) and, per scaling, a picture of the
  open panel above the taskbar, in <OutRoot>\arborclone-tray-panel-check-<time>.
#>
param(
    [string]$OutRoot,
    [int[]]$Scales = @(100, 125, 150),
    # Also pictures of the panel in its dark theme (Windows' app mode set
    # to dark), one drive open, over the desktop's wallpaper and over a
    # plain white desktop, at the first scaling: pictures, not checks.
    [switch]$DarkPictures
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
Assert-TestMachine
. (Join-Path $PSScriptRoot 'display-scale.ps1')
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing

if (-not ('ArborclonePanel.Input' -as [type])) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
namespace ArborclonePanel {
public static class Input {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint f, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    // The visible frame, without the invisible resize border and shadow
    // that GetWindowRect counts (DWMWA_EXTENDED_FRAME_BOUNDS).
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    // The shown pop-up menu: Windows keeps hidden menu windows of the
    // same class (#32768) too.
    public static IntPtr VisibleMenu() {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, "#32768", null)) != IntPtr.Zero) if (IsWindowVisible(h)) return h;
        return IntPtr.Zero;
    }
    // The items of a shown pop-up menu, read from the menu itself (its
    // window exposes no items to UI Automation): "name" per item, "-" for
    // a separator, "(disabled)" after a greyed item.
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuString(IntPtr m, uint item, System.Text.StringBuilder s, int max, uint flags);
    [DllImport("user32.dll")] static extern uint GetMenuState(IntPtr m, uint item, uint flags);
    public static string[] MenuItems(IntPtr win) {
        IntPtr m = SendMessage(win, 0x01E1, IntPtr.Zero, IntPtr.Zero);
        if (m == IntPtr.Zero) return new string[0];
        int n = GetMenuItemCount(m);
        var r = new string[Math.Max(0, n)];
        for (int i = 0; i < n; i++) {
            uint st = GetMenuState(m, (uint)i, 0x400);
            if ((st & 0x800) != 0) { r[i] = "-"; continue; }
            var sb = new System.Text.StringBuilder(256);
            GetMenuString(m, (uint)i, sb, 256, 0x400);
            r[i] = sb.ToString() + (((st & 0x3) != 0) ? " (disabled)" : "");
        }
        return r;
    }
    public static string Menus() {
        var sb = new System.Text.StringBuilder(); IntPtr h = IntPtr.Zero; int n = 0;
        while ((h = FindWindowEx(IntPtr.Zero, h, "#32768", null)) != IntPtr.Zero) { n++; RECT r; GetWindowRect(h, out r); sb.AppendFormat("{0:X}{1} {2},{3}-{4},{5}; ", h.ToInt64(), IsWindowVisible(h) ? " shown" : "", r.Left, r.Top, r.Right, r.Bottom); }
        return n + " menu windows: " + sb.ToString();
    }
    public static RECT Frame(IntPtr h) {
        RECT r;
        if (DwmGetWindowAttribute(h, 9, out r, Marshal.SizeOf(typeof(RECT))) != 0) GetWindowRect(h, out r);
        return r;
    }
    public static void Click(int x, int y, bool right) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(80);
        mouse_event(right ? 0x0008u : 0x0002u, 0, 0, 0, UIntPtr.Zero);
        mouse_event(right ? 0x0010u : 0x0004u, 0, 0, 0, UIntPtr.Zero);
    }
    public static void Key(byte vk) { keybd_event(vk, 0, 0, UIntPtr.Zero); keybd_event(vk, 0, 2, UIntPtr.Zero); }
    public static Bitmap Capture(int x, int y, int w, int h) {
        var b = new Bitmap(w, h, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(b)) { g.CopyFromScreen(x, y, 0, 0, new Size(w, h), CopyPixelOperation.SourceCopy); }
        return b;
    }
}
}
'@
}
# Physical pixels everywhere (per-monitor aware), as the app uses.
[void][ArborclonePanel.Input]::SetThreadDpiAwarenessContext([IntPtr](-4))

$script:Stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
if (-not $OutRoot) { $OutRoot = $env:PUBLIC }
$script:OutDir = Join-Path $OutRoot "arborclone-tray-panel-check-$($script:Stamp)"
[void](New-Item -ItemType Directory -Force $script:OutDir)
$script:Report = Join-Path $script:OutDir 'report.txt'
$script:Bad = 0
$A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]; $C = [System.Windows.Automation.ControlType]

function Say([string]$t) { Write-Host "$((Get-Date).ToString('HH:mm:ss'))  $t" }
function Add-Line([string]$t) { [IO.File]::AppendAllText($script:Report, "$t`r`n", (New-Object Text.UTF8Encoding $false)); Say $t }
function Pass([string]$title, [string]$how) { Add-Line "PASS $title`r`n    $how" }
function Fail([string]$title, [string]$why) { Add-Line "FAIL $title`r`n    WHY: $why"; $script:Bad++ }

function Ask([string]$method, $params = @{}) {
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')", [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(5000)
        $bytes = [Text.Encoding]::UTF8.GetBytes((@{ jsonrpc = '2.0'; id = 1; method = $method; params = $params } | ConvertTo-Json -Compress -Depth 8) + "`n")
        $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, (New-Object Text.UTF8Encoding $false))
        while ($true) {
            $msg = $reader.ReadLine() | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally { $pipe.Dispose() }
}

function Get-AppPids { @(Get-Process -Name Arborclone -ErrorAction SilentlyContinue | ForEach-Object Id) }

function Set-IconInView {
    foreach ($k in Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue) {
        $p = Get-ItemProperty $k.PSPath
        if ("$($p.ExecutablePath)" -like '*\Arborclone.exe') { Set-ItemProperty -Path $k.PSPath -Name IsPromoted -Value 1 -Type DWord }
    }
}

function Find-TrayButton {
    $bar = $A::RootElement.FindFirst($T::Children, (New-Object System.Windows.Automation.PropertyCondition($A::ClassNameProperty, 'Shell_TrayWnd')))
    if (-not $bar) { return $null }
    foreach ($e in $bar.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) {
        if ("$($e.Current.Name)" -like 'Arborclone*' -and -not $e.Current.IsOffscreen) {
            $r = $e.Current.BoundingRectangle
            if ($r.Width -gt 0) { return [pscustomobject]@{ X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height; CX = [int]($r.X + $r.Width / 2); CY = [int]($r.Y + $r.Height / 2) } }
        }
    }
    return $null
}

# The panel: Arborclone's top-level window named "Arborclone".
function Find-Panel {
    $pids = Get-AppPids
    foreach ($w in $A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition)) {
        try {
            if ($pids -contains $w.Current.ProcessId -and "$($w.Current.Name)" -eq 'Arborclone') { return [IntPtr]$w.Current.NativeWindowHandle }
        } catch { }
    }
    # Hidden windows are not in the UI Automation tree: hidden.
    return $null
}

function Test-PanelShown { $h = Find-Panel; return ($h -and [ArborclonePanel.Input]::IsWindowVisible($h)) }

function Wait-Panel([bool]$Shown, [int]$Seconds = 6) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
        if ((Test-PanelShown) -eq $Shown) { return $true }
        Start-Sleep -Milliseconds 200
    }
    return $false
}

function Get-Rect([IntPtr]$h) { return [ArborclonePanel.Input]::Frame($h) }

# The right-click menu: Windows' menu window (class #32768). Its window
# shows UI Automation no items (an empty pane), so the items are read
# from the menu itself and chosen with the keyboard.
function Open-TrayMenu($btn) {
    [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $true)
    $mh = [IntPtr]::Zero; $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($mh -eq [IntPtr]::Zero -and $clock.Elapsed.TotalSeconds -lt 6) { Start-Sleep -Milliseconds 250; $mh = [ArborclonePanel.Input]::VisibleMenu() }
    Start-Sleep -Milliseconds 500
    return $mh
}

function Close-Panel {
    if (Test-PanelShown) { [ArborclonePanel.Input]::Key(0x1B); [void](Wait-Panel $false 3) }
}

$wantMenu = @('Open Arborclone', 'Open Arborclone folder', 'Pause all', 'Settings', "Quit Arborclone$([char]0x2026)")

function Test-Scale([int]$Percent) {
    $s = $Percent / 100.0
    $btn = Find-TrayButton
    if (-not $btn) { Fail "tray panel at $Percent %" "Arborclone's icon was not found in view on the taskbar"; return }
    Close-Panel

    # 1. A left click opens it.
    [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $false)
    if (-not (Wait-Panel $true)) { Fail "left click opens the panel at $Percent %" 'no panel within 6 s'; return }
    Start-Sleep -Milliseconds 800
    Pass "left click opens the panel at $Percent %" "the panel is shown"

    # 2. Above the clock.
    $p = Get-Rect (Find-Panel)
    $bar = Get-Rect ([ArborclonePanel.Input]::FindWindow('Shell_TrayWnd', $null))
    $d = Get-DisplayScale
    $w = $p.Right - $p.Left; $gapBelow = $bar.Top - $p.Bottom; $gapRight = $d.Width - $p.Right
    $wantW = [Math]::Round(400 * $s)
    $how = "panel $($p.Left),$($p.Top) to $($p.Right),$($p.Bottom) ($w px wide); taskbar top $($bar.Top); screen $($d.Width) x $($d.Height); icon centre $($btn.CX),$($btn.CY)"
    # Just above the taskbar, inside the screen, 400 px (scaled) wide, and
    # over its icon (centred on it, or kept inside the screen by the clock).
    $ok = ($gapBelow -ge 0) -and ($gapBelow -le [Math]::Ceiling(24 * $s)) -and ($gapRight -ge 0) -and
        ([Math]::Abs($w - $wantW) -le [Math]::Ceiling(3 * $s)) -and ($btn.CX -ge $p.Left) -and ($btn.CX -le $p.Right)
    if ($ok) { Pass "the panel sits above the clock at $Percent %" "$how; $gapBelow px above the taskbar, $gapRight px from the screen's right edge" }
    else { Fail "the panel sits above the clock at $Percent %" "$how; $gapBelow px above the taskbar (want 0 to $([Math]::Ceiling(24 * $s))), width want $wantW (within $([Math]::Ceiling(3 * $s)))" }
    try {
        $left = [Math]::Max(0, $p.Left - [int](40 * $s)); $top = [Math]::Max(0, $p.Top - [int](40 * $s))
        $pic = [ArborclonePanel.Input]::Capture($left, $top, $d.Width - $left, $d.Height - $top)
        $pic.Save((Join-Path $script:OutDir "panel-$Percent.png"), [System.Drawing.Imaging.ImageFormat]::Png); $pic.Dispose()
    } catch { Say "   (picture: $($_.Exception.Message))" }

    # 3. A second click on the icon closes it (and does not open it again).
    [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $false)
    if ((Wait-Panel $false 4)) { Start-Sleep -Milliseconds 800 }
    if (-not (Test-PanelShown)) { Pass "a second click closes the panel at $Percent %" 'hidden, and stays hidden' }
    else { Fail "a second click closes the panel at $Percent %" 'still shown after the second click'; Close-Panel }

    # 4. A click elsewhere (focus loss) closes it. Each new open waits a
    # second: the app ignores an icon click within 300 ms of the panel
    # closing (it takes it for the click that closed it).
    Start-Sleep -Seconds 1
    [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $false)
    if (Wait-Panel $true) {
        Start-Sleep -Milliseconds 600
        [ArborclonePanel.Input]::Click([int]($d.Width / 3), [int]($d.Height / 3), $false)
        if (Wait-Panel $false 4) { Pass "a click elsewhere closes the panel at $Percent %" 'hidden when the focus left it' }
        else { Fail "a click elsewhere closes the panel at $Percent %" 'still shown after a click on the desktop'; Close-Panel }
    } else { Fail "a click elsewhere closes the panel at $Percent %" 'the panel did not open again' }

    # 5. Esc closes it.
    Start-Sleep -Seconds 1
    [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $false)
    if (Wait-Panel $true) {
        Start-Sleep -Milliseconds 600
        [ArborclonePanel.Input]::Key(0x1B)
        if (Wait-Panel $false 4) { Pass "Esc closes the panel at $Percent %" 'hidden on Esc' }
        else { Fail "Esc closes the panel at $Percent %" 'still shown after Esc'; Close-Panel }
    } else { Fail "Esc closes the panel at $Percent %" 'the panel did not open again' }

    # 6. The right-click menu, read from the menu itself.
    Start-Sleep -Seconds 1
    $mh = Open-TrayMenu $btn
    # A picture of the corner of the screen, whatever was found.
    try {
        $picW = [int](420 * $s); $picH = [int](360 * $s)
        $pic = [ArborclonePanel.Input]::Capture([Math]::Max(0, $btn.CX - $picW), [Math]::Max(0, $d.Height - $picH), [Math]::Min($picW + [int](200 * $s), $d.Width - [Math]::Max(0, $btn.CX - $picW)), $picH)
        $pic.Save((Join-Path $script:OutDir "menu-$Percent.png"), [System.Drawing.Imaging.ImageFormat]::Png); $pic.Dispose()
    } catch { Say "   (menu picture: $($_.Exception.Message))" }
    $all = @(); if ($mh -ne [IntPtr]::Zero) { $all = @([ArborclonePanel.Input]::MenuItems($mh)) }
    $names = @($all | Where-Object { $_ -ne '-' } | ForEach-Object { $_ -replace '&', '' })
    $have = ($all -join ' | ')
    $missing = @($wantMenu | Where-Object { $names -notcontains $_ -and -not ($_ -eq 'Pause all' -and $names -contains 'Resume all') })
    if ($mh -eq [IntPtr]::Zero) { Fail "right-click menu at $Percent %" "no menu was shown within 6 s; $([ArborclonePanel.Input]::Menus()) (picture menu-$Percent.png)" }
    elseif (-not $missing.Count -and $names.Count -eq 5) { Pass "right-click menu at $Percent %" "$have (picture menu-$Percent.png)" }
    else { Fail "right-click menu at $Percent %" "items: '$have'; missing: $($missing -join ', ') (picture menu-$Percent.png)" }
    [ArborclonePanel.Input]::Key(0x1B)
    Start-Sleep -Milliseconds 500
}

# Opens the menu, checks the item at that place has that name, and
# chooses it with the keyboard (Down picks the first item, Up the last).
function Invoke-MenuItem([string]$Name, [ValidateSet('First', 'Last')][string]$Place) {
    Start-Sleep -Seconds 1
    $mh = Open-TrayMenu (Find-TrayButton)
    if ($mh -eq [IntPtr]::Zero) { return "no menu was shown" }
    $items = @([ArborclonePanel.Input]::MenuItems($mh) | Where-Object { $_ -ne '-' })
    $at = if ($Place -eq 'First') { $items[0] } else { $items[-1] }
    if (($at -replace '&', '') -ne $Name) { [ArborclonePanel.Input]::Key(0x1B); return "the $($Place.ToLower()) item is '$at'" }
    [ArborclonePanel.Input]::Key($(if ($Place -eq 'First') { 0x28 } else { 0x26 }))
    Start-Sleep -Milliseconds 300
    [ArborclonePanel.Input]::Key(0x0D)
    return $null
}

function Test-Once {
    # "Open Arborclone" opens the panel.
    Close-Panel
    $why = Invoke-MenuItem 'Open Arborclone' First
    if ($why) { Fail 'Open Arborclone (right-click menu) opens the panel' $why }
    elseif (Wait-Panel $true) { Pass 'Open Arborclone (right-click menu) opens the panel' 'chosen (the first item), the panel is shown' }
    else { Fail 'Open Arborclone (right-click menu) opens the panel' 'chosen (the first item), but no panel within 6 s' }
    Close-Panel

    # "Quit Arborclone..." asks first; Cancel keeps it running.
    $before = @(Get-AppPids)
    $why = Invoke-MenuItem "Quit Arborclone$([char]0x2026)" Last
    if ($why) { Fail 'Quit asks first' $why; return }
    # Since UI batch 2 the question is asked in the panel itself: the
    # panel opens with a "Quit Arborclone" button and Cancel.
    $win = $null; $clock = [Diagnostics.Stopwatch]::StartNew()
    $named = { param($in, $name) $in.FindFirst($T::Descendants, (New-Object System.Windows.Automation.AndCondition(
                (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Button)),
                (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, $name))))) }
    while (-not $win -and $clock.Elapsed.TotalSeconds -lt 15) {
        try {
            $h = Find-Panel
            if ($h -and [ArborclonePanel.Input]::IsWindowVisible($h)) {
                $p = $A::FromHandle($h)
                if ((& $named $p 'Quit Arborclone') -and (& $named $p 'Cancel')) { $win = $p }
            }
        } catch { }
        if (-not $win) { Start-Sleep -Milliseconds 300 }
    }
    Start-Sleep -Seconds 2
    $still = @(Get-AppPids)
    if (-not $win) { Fail 'Quit asks first' "the panel did not ask (no Quit Arborclone and Cancel buttons in it) within 15 s; Arborclone running: $([bool]$still.Count)"; Close-Panel; return }
    try {
        $pic = [ArborclonePanel.Input]::Capture([int]$win.Current.BoundingRectangle.X, [int]$win.Current.BoundingRectangle.Y, [int]$win.Current.BoundingRectangle.Width, [int]$win.Current.BoundingRectangle.Height)
        $pic.Save((Join-Path $script:OutDir 'quit-asks.png'), [System.Drawing.Imaging.ImageFormat]::Png); $pic.Dispose()
    } catch { }
    $winName = "the panel ($($win.Current.Name))"
    $cancel = $win.FindFirst($T::Descendants, (New-Object System.Windows.Automation.AndCondition(
                (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Button)),
                (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, 'Cancel')))))
    if (-not $still.Count) { Fail 'Quit asks first' 'Arborclone stopped before the question was answered'; return }
    if ($cancel) { $cancel.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
    else {
        # Esc is the same answer as Cancel.
        Say '   (no Cancel button found through UI Automation: Esc instead)'
        [ArborclonePanel.Input]::Key(0x1B)
    }
    Start-Sleep -Seconds 3
    $after = @(Get-AppPids)
    if ($after.Count -and (@($after | Where-Object { $before -contains $_ }).Count)) { Pass 'Quit asks first' "the window '$winName' asked; Cancel kept Arborclone running (picture quit-asks.png)" }
    else { Fail 'Quit asks first' 'Arborclone is not running after Cancel' }
}

# Windows' app mode (light or dark) and the desktop, told to every window
# at once as Settings does.
if (-not ('ArborclonePanel.Desk' -as [type])) {
    Add-Type -Namespace ArborclonePanel -Name Desk -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(uint a, uint b, string c, uint f);
[DllImport("user32.dll")] public static extern bool SetSysColors(int n, int[] e, int[] v);
'@
}
function Set-AppMode([bool]$Dark) {
    Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name AppsUseLightTheme -Value $(if ($Dark) { 0 } else { 1 }) -Type DWord
    $r = [IntPtr]::Zero
    [void][ArborclonePanel.Desk]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 5000, [ref]$r)
}
function Set-PlainWhiteDesktop {
    # No picture, a white background (COLOR_DESKTOP).
    [void][ArborclonePanel.Desk]::SetSysColors(1, @(1), @(0xFFFFFF))
    [void][ArborclonePanel.Desk]::SystemParametersInfo(0x14, 0, '', 3)
}

# The panel in its dark theme with one drive open: the picture the owner
# asked for (the open drive's card against the panel's ground).
function Save-DarkPictures {
    $was = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -ErrorAction SilentlyContinue).AppsUseLightTheme
    try {
        Set-AppMode $true
        Start-Sleep -Seconds 3
        $drives = @(Ask 'drive.list')
        $btn = Find-TrayButton
        foreach ($where in @('wallpaper', 'white')) {
            if ($where -eq 'white') { Set-PlainWhiteDesktop; Start-Sleep -Seconds 3 }
            Close-Panel; Start-Sleep -Seconds 1
            [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $false)
            if (-not (Wait-Panel $true)) { Say '   (dark picture: the panel did not open)'; continue }
            Start-Sleep -Seconds 1
            if ($where -eq 'wallpaper' -and $drives.Count) {
                # Open the first drive: its row is a button named by the drive.
                $win = $A::FromHandle((Find-Panel))
                $name = "$($drives[0].name)"
                $head = @($win.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Button))) | Where-Object { "$($_.Current.Name)" -like "$name*" }) | Select-Object -First 1
                if ($head) {
                    try { $head.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
                    catch { $r = $head.Current.BoundingRectangle; [ArborclonePanel.Input]::Click([int]($r.X + 20), [int]($r.Y + $r.Height / 2), $false) }
                } else { Say "   (dark picture: no row named '$name' found)" }
                Start-Sleep -Seconds 2
            }
            $p = Get-Rect (Find-Panel)
            $pic = [ArborclonePanel.Input]::Capture($p.Left, $p.Top, $p.Right - $p.Left, $p.Bottom - $p.Top)
            $pic.Save((Join-Path $script:OutDir "dark-$where.png"), [System.Drawing.Imaging.ImageFormat]::Png); $pic.Dispose()
            Add-Line "PICTURE dark theme over the $(if ($where -eq 'white') { 'plain white desktop' } else { 'wallpaper' }): dark-$where.png ($($p.Right - $p.Left) x $($p.Bottom - $p.Top))"
        }
    } catch { Say "   (dark pictures: $($_.Exception.Message))" }
    finally {
        Close-Panel
        # Back as it was: dark only if it was dark (0), light otherwise.
        Set-AppMode ($was -eq 0)
    }
}

$start = $null
try {
    Say "Tray panel check $($script:Stamp): scalings $($Scales -join ', ') %"
    if (-not (Get-AppPids).Count) { throw 'Arborclone is not running' }
    Set-LargestResolution
    $d0 = Get-DisplayScale
    $start = $d0.Percent
    Say "Screen $($d0.Width) x $($d0.Height); it allows $($d0.Allowed -join ', ') %"
    Set-IconInView
    Start-Sleep -Seconds 3
    $first = $true
    foreach ($p in $Scales) {
        if ($d0.Allowed -notcontains $p) { Fail "tray panel at $p %" "this screen does not allow $p %"; continue }
        try { Set-DisplayScale $p } catch { Fail "tray panel at $p %" "the scaling could not be set: $($_.Exception.Message)"; continue }
        Start-Sleep -Seconds 4
        Test-Scale $p
        if ($first) {
            Test-Once
            if ($DarkPictures) { Save-DarkPictures }
            $first = $false
        }
    }
} catch {
    Fail 'tray panel check' $_.Exception.Message
} finally {
    Close-Panel
    if ($start) { try { Set-DisplayScale $start } catch { } }
    Say "Report: $script:Report"
}
exit $(if ($script:Bad) { 1 } else { 0 })
