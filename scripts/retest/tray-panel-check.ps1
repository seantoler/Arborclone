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
    [int[]]$Scales = @(100, 125, 150)
)
$ErrorActionPreference = 'Stop'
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

function Get-Rect([IntPtr]$h) {
    $r = New-Object ArborclonePanel.Input+RECT
    [void][ArborclonePanel.Input]::GetWindowRect($h, [ref]$r)
    return $r
}

function Find-MenuItems {
    $items = @()
    foreach ($m in $A::RootElement.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::MenuItem)))) {
        try { if ($m.Current.ProcessId -in (Get-AppPids)) { $items += $m } } catch { }
    }
    return $items
}

function Open-TrayMenu($btn) {
    [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $true)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 6) {
        $items = @(Find-MenuItems)
        if ($items.Count) { return $items }
        Start-Sleep -Milliseconds 250
    }
    return @()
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
        ([Math]::Abs($w - $wantW) -le 2) -and ($btn.CX -ge $p.Left) -and ($btn.CX -le $p.Right)
    if ($ok) { Pass "the panel sits above the clock at $Percent %" "$how; $gapBelow px above the taskbar, $gapRight px from the screen's right edge" }
    else { Fail "the panel sits above the clock at $Percent %" "$how; $gapBelow px above the taskbar (want 0 to $([Math]::Ceiling(24 * $s))), width want $wantW" }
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

    # 4. A click elsewhere (focus loss) closes it.
    [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $false)
    if (Wait-Panel $true) {
        Start-Sleep -Milliseconds 600
        [ArborclonePanel.Input]::Click([int]($d.Width / 3), [int]($d.Height / 3), $false)
        if (Wait-Panel $false 4) { Pass "a click elsewhere closes the panel at $Percent %" 'hidden when the focus left it' }
        else { Fail "a click elsewhere closes the panel at $Percent %" 'still shown after a click on the desktop'; Close-Panel }
    } else { Fail "a click elsewhere closes the panel at $Percent %" 'the panel did not open again' }

    # 5. Esc closes it.
    [ArborclonePanel.Input]::Click($btn.CX, $btn.CY, $false)
    if (Wait-Panel $true) {
        Start-Sleep -Milliseconds 600
        [ArborclonePanel.Input]::Key(0x1B)
        if (Wait-Panel $false 4) { Pass "Esc closes the panel at $Percent %" 'hidden on Esc' }
        else { Fail "Esc closes the panel at $Percent %" 'still shown after Esc'; Close-Panel }
    } else { Fail "Esc closes the panel at $Percent %" 'the panel did not open again' }

    # 6. The right-click menu.
    $items = @(Open-TrayMenu $btn)
    $names = @($items | ForEach-Object { "$($_.Current.Name)" -replace '&', '' })
    $have = ($names -join ' | ')
    $all = @($wantMenu | Where-Object { $names -notcontains $_ -and -not ($_ -eq 'Pause all' -and $names -contains 'Resume all') })
    if (-not $all.Count -and $names.Count -eq 5) { Pass "right-click menu at $Percent %" $have }
    else { Fail "right-click menu at $Percent %" "items: '$have'; missing: $($all -join ', ')" }
    try {
        $m = $items | Select-Object -First 1
        if ($m) {
            $r = $m.Current.BoundingRectangle
            $pic = [ArborclonePanel.Input]::Capture([int]$r.X - 8, [int]$r.Y - 8, 360 * $s, [int](($r.Height) * 6 + 40 * $s))
            $pic.Save((Join-Path $script:OutDir "menu-$Percent.png"), [System.Drawing.Imaging.ImageFormat]::Png); $pic.Dispose()
        }
    } catch { }
    [ArborclonePanel.Input]::Key(0x1B)
    Start-Sleep -Milliseconds 500
}

function Invoke-MenuItem([string]$Name) {
    $btn = Find-TrayButton
    $items = @(Open-TrayMenu $btn)
    $it = $items | Where-Object { ("$($_.Current.Name)" -replace '&', '') -eq $Name } | Select-Object -First 1
    if (-not $it) { [ArborclonePanel.Input]::Key(0x1B); return $false }
    $it.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    return $true
}

function Test-Once {
    # "Open Arborclone" opens the panel.
    Close-Panel
    if ((Invoke-MenuItem 'Open Arborclone') -and (Wait-Panel $true)) { Pass 'Open Arborclone (right-click menu) opens the panel' 'the panel is shown' }
    else { Fail 'Open Arborclone (right-click menu) opens the panel' 'no panel' }
    Close-Panel

    # "Quit Arborclone..." asks first; Cancel keeps it running.
    $before = @(Get-AppPids)
    if (-not (Invoke-MenuItem "Quit Arborclone$([char]0x2026)")) { Fail 'Quit asks first' 'no Quit item in the menu'; return }
    $win = $null; $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not $win -and $clock.Elapsed.TotalSeconds -lt 15) {
        $win = @($A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { "$($_.Current.Name)" -like 'Quit*Arborclone*' }) | Select-Object -First 1
        if (-not $win) { Start-Sleep -Milliseconds 300 }
    }
    Start-Sleep -Seconds 2
    $still = @(Get-AppPids)
    if (-not $win) { Fail 'Quit asks first' "no Quit window within 15 s; Arborclone running: $([bool]$still.Count)"; return }
    try {
        $pic = [ArborclonePanel.Input]::Capture([int]$win.Current.BoundingRectangle.X, [int]$win.Current.BoundingRectangle.Y, [int]$win.Current.BoundingRectangle.Width, [int]$win.Current.BoundingRectangle.Height)
        $pic.Save((Join-Path $script:OutDir 'quit-asks.png'), [System.Drawing.Imaging.ImageFormat]::Png); $pic.Dispose()
    } catch { }
    $cancel = $win.FindFirst($T::Descendants, (New-Object System.Windows.Automation.AndCondition(
                (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Button)),
                (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, 'Cancel')))))
    if (-not $still.Count) { Fail 'Quit asks first' 'Arborclone stopped before the question was answered'; return }
    if (-not $cancel) { Fail 'Quit asks first' "the window '$($win.Current.Name)' has no Cancel button"; return }
    $cancel.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Seconds 3
    $after = @(Get-AppPids)
    if ($after.Count -and (@($after | Where-Object { $before -contains $_ }).Count)) { Pass 'Quit asks first' "the window '$($win.Current.Name)' asked; Cancel kept Arborclone running" }
    else { Fail 'Quit asks first' 'Arborclone is not running after Cancel' }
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
        if ($first) { Test-Once; $first = $false }
    }
} catch {
    Fail 'tray panel check' $_.Exception.Message
} finally {
    Close-Panel
    if ($start) { try { Set-DisplayScale $start } catch { } }
    Say "Report: $script:Report"
}
exit $(if ($script:Bad) { 1 } else { 0 })
