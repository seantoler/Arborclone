<#
.SYNOPSIS
  The steps of the manual page that a script can do after all, on the
  desktop of the test account: it works File Explorer's own menus and
  windows as a person would and looks at the result (DECISIONS.md D-054).

.DESCRIPTION
  Run it in the test account's own desktop session (not a background
  one), after retest.ps1, with nobody at the keyboard: it opens Explorer
  windows, presses keys and reads menus.

    powershell -ExecutionPolicy Bypass -File desktop-checks.ps1

  It makes the folder _retest-manual in each test drive (through
  retest.ps1 -PrepareManual, with that script's guards), and removes it at
  the end. Per drive:

    D1  Explorer's Home, opened three times (once with large icons),
        downloads nothing; once for all drives, each with a picture of
        its own there
    D2  Send to > Compressed (zipped) folder on a cloud-only file
    D3  the same on two files and a picture at once
    D4  Windows 11's own Compress to > ZIP file
    D5  the three status icons, and the arrows-then-check of a new file
    D6  Needs attention in the tray panel with two items: the page's
        Back button (the old window's Close) and the bell are in view, and
        both items are named (the window "What needs attention" was
        removed in UI batch 2)
    D10b, D10c Once, on the first drive (SERVICE-BATCH 3.3): the same
        notification clicked in the notification centre after it has
        gone from the screen, with Arborclone running (b) and after it
        was quit through the panel (c).
    D10 Once, on the first drive: a click on the "needs attention"
        notification opens the tray panel on its Needs attention page.
    D9  Drime only: an edit saved in the website's own editor (worked in
        Edge, in the session already signed in) arrives; and with an edit
        waiting on this PC it makes a conflict copy and the website keeps
        its own text

  and once:

    D7  Windows Security's protection history has nothing about Arborclone
    D8  the navigation pane has one Arborclone entry

  Each ends as PASS, FAIL, INCONCLUSIVE or SKIP, as in retest.ps1. A
  picture of the screen is kept for every step, beside report.txt.

.PARAMETER WholeCloud
  The test drives are whole clouds of accounts marked as made for testing
  (see retest.ps1).

.PARAMETER Only
  Run only these checks (D1 to D10).
#>
param(
    [string[]]$Drives,
    [switch]$WholeCloud,
    [string]$OutRoot,
    [string[]]$Only,
    [switch]$KeepFiles
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
. (Join-Path $PSScriptRoot 'kit-helpers.ps1')
Assert-TestMachine
# Time for deadlines and durations: a start time plus a stopwatch, which a
# change of the machine's clock cannot move (after a snapshot was restored
# the test machine's clock jumped between two times 21 hours apart, and a
# wait computed from Get-Date slept for the difference; round of 10 Dec,
# D-063). Times written for people stay on the clock.
if (-not (Get-Command Get-Now -ErrorAction SilentlyContinue)) {
    $script:NowBase = [DateTime]::Now
    $script:NowClock = [Diagnostics.Stopwatch]::StartNew()
    function Get-Now { return $script:NowBase + $script:NowClock.Elapsed }
}
# powershell -File hands "a,b" over as one word.
if ($Only) { $Only = @($Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ }) }
if ($Drives) { $Drives = @($Drives | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ }) }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing, System.IO.Compression.FileSystem
# Before anything else asks: without it no classic menu is seen (D2, D3).
[void](Enable-MenuReaders)
Add-Type -Namespace ArborcloneDesk -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
[DllImport("user32.dll")] public static extern short VkKeyScan(char c);
[DllImport("shell32.dll", CharSet = CharSet.Unicode)] public static extern void SHAddToRecentDocs(uint flags, string path);
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
'@

$script:Stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
if (-not $OutRoot) { $OutRoot = $env:PUBLIC }
$script:OutDir = Join-Path $OutRoot "arborclone-desktop-checks-$($script:Stamp)"
[void](New-Item -ItemType Directory -Path $script:OutDir -Force)
$script:Results = New-Object System.Collections.ArrayList
$script:Folder = '_retest-manual'
$script:Shots = 0
$script:StartedAt = Get-Now
$kit = $PSScriptRoot

function Say([string]$t) { Write-Host "$((Get-Date).ToString('HH:mm:ss'))  $t" }

function Ask([string]$method, $params, [int]$timeoutSec = 120) {
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')", [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(5000)
        if ($null -eq $params) { $params = @{} }
        $bytes = [Text.Encoding]::UTF8.GetBytes((@{ jsonrpc = '2.0'; id = 1; method = $method; params = $params } | ConvertTo-Json -Compress -Depth 8) + "`n")
        $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, [Text.Encoding]::UTF8)
        while ($true) {
            $task = $reader.ReadLineAsync()
            if (-not $task.Wait($timeoutSec * 1000)) { throw "no answer to $method in $timeoutSec s" }
            $line = $task.Result
            if ($null -eq $line) { throw "no answer to $method" }
            $msg = $line | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally { $pipe.Dispose() }
}

function Assert([bool]$Ok, [string]$Message) { if (-not $Ok) { throw $Message } }

function Wait-For([scriptblock]$Test, [int]$Seconds, [string]$What) {
    $until = (Get-Now).AddSeconds($Seconds)
    while ($true) {
        $v = & $Test
        if ($v) { return $v }
        if ((Get-Now) -gt $until) { throw "waited $Seconds s for $What" }
        Start-Sleep -Milliseconds 500
    }
}

# A picture of the whole screen, numbered, named after the step.
function Save-Screen([string]$Name) {
    try {
        $script:Shots++
        $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
        $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
        $file = Join-Path $script:OutDir ("{0:00} {1}.png" -f $script:Shots, ($Name -replace '[\\/:*?"<>|]', '-'))
        $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
    } catch { }
}

function Add-Result([string]$Id, [string]$Drive, [string]$Status, [double]$Seconds, [string]$Title, [string]$Reason, [string[]]$Context) {
    [void]$script:Results.Add(@{ Id = $Id; Drive = $Drive; Status = $Status; Seconds = $Seconds; Title = $Title; Reason = $Reason; Context = @($Context) })
    Say ("{0}  {1,-4} {2,-26} {3,6:0.0}s  {4}" -f $Status, $Id, $Drive, $Seconds, $Title)
    if ($Status -ne 'PASS' -and $Reason) { Write-Host "             $Reason" }
}

# What Arborclone's own log said since a moment: its warnings, shortened.
function Get-LogWarnings([datetime]$Since, [int]$Max = 4) {
    try {
        # The day's file since the service batch (daemon-YYYY-MM-DD.log);
        # daemon.log before it.
        $logs = Join-Path "$((Ask 'settings.get' @{}).state_dir)" 'logs'
        $log = (Get-ChildItem -LiteralPath $logs -Filter 'daemon*.log' -File | Sort-Object LastWriteTimeUtc | Select-Object -Last 1).FullName
        $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite,Delete')
        try {
            if ($fs.Length -gt 400KB) { [void]$fs.Seek(-400KB, 'End') }
            $text = (New-Object IO.StreamReader($fs)).ReadToEnd()
        } finally { $fs.Dispose() }
        $from = $Since.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss')
        $lines = @($text -split "`r?`n" | ForEach-Object { $_ -replace "$([char]27)\[[0-9;]*m", '' } | Where-Object { $_ -match '^\d{4}-\d\d-\d\dT' -and $_.Substring(0, 19) -ge $from -and $_ -match '\s(WARN|ERROR)\s' })
        $seen = @{}; $out = @()
        foreach ($l in $lines) {
            $body = ($l -replace '^\S+\s+', '')
            if ($body.Length -gt 260) { $body = $body.Substring(0, 260) + '...' }
            if (-not $seen.ContainsKey($body)) { $seen[$body] = $true; $out += "log: $body" }
        }
        return @($out | Select-Object -Last $Max)
    } catch { return @() }
}

function Test-Wanted([string]$Id) { return (-not $Only) -or ($Only -contains $Id) -or ($Only -contains ($Id -replace '[a-z]+$', '')) }

# A throw whose text starts with one of these is not a failure.
function Invoke-Check([string]$Id, [string]$Drive, [string]$Title, [scriptblock]$Body) {
    if (-not (Test-Wanted $Id)) { return }
    $t = Get-Now
    try {
        & $Body
        Add-Result $Id $Drive 'PASS' ((Get-Now) - $t).TotalSeconds $Title ''
    } catch {
        $m = "$($_.Exception.Message)"
        Save-Screen "$Id $Drive stopped"
        if ($m -like 'SKIP: *') { Add-Result $Id $Drive 'SKIP' ((Get-Now) - $t).TotalSeconds $Title $m.Substring(6) }
        elseif ($m -like 'INCONCLUSIVE: *') { Add-Result $Id $Drive 'INCONCLUSIVE' ((Get-Now) - $t).TotalSeconds $Title $m.Substring(14) }
        else { Add-Result $Id $Drive 'FAIL' ((Get-Now) - $t).TotalSeconds $Title $m (Get-LogWarnings $t) }
    } finally { Close-Leftovers }
}

# ----------------------------------------------------------------- files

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

# The rclone Arborclone ships, with the account's sign-ins. Returns its exit
# code; what it prints is dropped (an error line must not stop the script).
function Invoke-Cloud([string[]]$Arguments) {
    $exe = Join-Path (Split-Path (Get-Process Arborclone | Select-Object -First 1).Path -Parent) 'rclone.exe'
    $old = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $null = $null | & $exe @(Get-KitConfigArgs) @Arguments --retries 1 --timeout 60s 2>&1; return $LASTEXITCODE } finally { $ErrorActionPreference = $old }
}

function Test-CloudOnly([string]$Path) { return (([int][IO.File]::GetAttributes($Path)) -band 0x400000) -ne 0 }

function Get-Icon([string]$Path) {
    try {
        $sh = New-Object -ComObject Shell.Application
        $v = $sh.NameSpace((Split-Path $Path -Parent)).ParseName((Split-Path $Path -Leaf)).ExtendedProperty('System.StorageProviderState')
        if ($null -eq $v -or "$v" -eq '') { return 0 }
        return [int]$v
    } catch { return -1 }
}

function Get-IconName([int]$i) {
    switch ($i) { 0 { 'no icon' } 1 { 'the cloud icon' } 2 { 'the outlined check' } 3 { 'the solid check' } { $_ -in 4, 5, 6 } { 'the sync arrows' } 7 { 'the error icon' } default { "state $i" } }
}

function Set-CloudOnly([string]$Path) {
    if (Test-CloudOnly $Path) { return }
    $o = & (Join-Path $env:SystemRoot 'System32\attrib.exe') +U -P $Path 2>&1 | Out-String
    if ($o.Trim()) { throw "Free up space on $(Split-Path $Path -Leaf) was refused: $($o.Trim())" }
    [void](Wait-For { Test-CloudOnly $Path } 30 "$(Split-Path $Path -Leaf) to be cloud-only again")
}

# Recent activity lines that say this file was downloaded.
function Get-Downloads([string]$Name) {
    $items = @(Ask 'activity' @{ limit = 400 })
    return @($items | Where-Object { "$($_.message)" -like "Downloaded*$Name*" })
}

# What rclone prints for a call (a listing, a file's text); $null when it fails.
function Read-Cloud([string[]]$Arguments) {
    $exe = Join-Path (Split-Path (Get-Process Arborclone | Select-Object -First 1).Path -Parent) 'rclone.exe'
    $old = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = $null | & $exe @(Get-KitConfigArgs) @Arguments --retries 1 --timeout 60s 2>$null | Out-String; if ($LASTEXITCODE -ne 0) { return $null }; return $o } finally { $ErrorActionPreference = $old }
}

# -------------------------------------------------------------- windows

function Get-ExplorerWindows {
    $sh = New-Object -ComObject Shell.Application
    return @($sh.Windows() | Where-Object { $_ -and "$($_.FullName)" -like '*\explorer.exe' })
}

function Close-ExplorerWindows {
    foreach ($w in Get-ExplorerWindows) { try { $w.Quit() } catch { } }
    Start-Sleep -Milliseconds 800
}

# Keys go in as a keyboard's would (SendKeys is refused in a session
# started by a scheduled task). Names: SHIFT+F10, APPS, ESC, ENTER.
function Send-Key([string]$Key) {
    $codes = @{ 'WIN' = 0x5B; 'N' = 0x4E; 'ESC' = 0x1B; 'ENTER' = 0x0D; 'RIGHT' = 0x27; 'DOWN' = 0x28; 'APPS' = 0x5D; 'F10' = 0x79; 'SHIFT' = 0x10; 'ALT' = 0x12; 'CTRL' = 0x11; 'END' = 0x23; 'BACK' = 8; 'S' = 0x53; 'W' = 0x57 }
    $parts = @($Key -split '\+')
    foreach ($k in $parts) { [ArborcloneDesk.Win]::keybd_event([byte]$codes[$k], 0, 0, [UIntPtr]::Zero) }
    [array]::Reverse($parts)
    foreach ($k in $parts) { [ArborcloneDesk.Win]::keybd_event([byte]$codes[$k], 0, 2, [UIntPtr]::Zero) }
    Start-Sleep -Milliseconds 300
}

# Letters, as typed.
function Send-Text([string]$Text) {
    foreach ($c in $Text.ToCharArray()) {
        $v = [ArborcloneDesk.Win]::VkKeyScan($c); $vk = [byte]($v -band 0xFF); $shift = ($v -band 0x100) -ne 0
        if ($shift) { [ArborcloneDesk.Win]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero) }
        [ArborcloneDesk.Win]::keybd_event($vk, 0, 0, [UIntPtr]::Zero); [ArborcloneDesk.Win]::keybd_event($vk, 0, 2, [UIntPtr]::Zero)
        if ($shift) { [ArborcloneDesk.Win]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero) }
        Start-Sleep -Milliseconds 50
    }
}

function Set-Foreground([IntPtr]$Handle, [switch]$NoKeys) {
    [void][ArborcloneDesk.Win]::ShowWindow($Handle, 9)
    if ($NoKeys) { [void][ArborcloneDesk.Win]::SetForegroundWindow($Handle); Start-Sleep -Milliseconds 400; return }
    # Windows lets a program take the foreground only right after input:
    # a tap on Alt is that input.
    Send-Key 'ALT'
    [void][ArborcloneDesk.Win]::SetForegroundWindow($Handle)
    Send-Key 'ALT'  # once more: it closes the menu bar the first tap may have opened
    Start-Sleep -Milliseconds 400
}

# An Explorer window on a folder, with these files selected and the
# keyboard in its list.
function Open-Folder([string]$Folder, [string[]]$Select) {
    Close-ExplorerWindows
    Start-Process explorer.exe -ArgumentList "`"$Folder`""
    $w = Wait-For {
        @(Get-ExplorerWindows | Where-Object { try { $_.Document.Folder.Self.Path -eq $Folder } catch { $false } }) | Select-Object -First 1
    } 30 "an Explorer window on $Folder"
    Start-Sleep -Seconds 2
    Set-Foreground ([IntPtr]$w.HWND)
    $first = $true
    foreach ($n in $Select) {
        $item = Wait-For { $w.Document.Folder.ParseName($n) } 20 "$n in the Explorer window"
        # 1 select, 4 clear the others, 8 scroll to it, 16 give it the focus
        $w.Document.SelectItem($item, $(if ($first) { 1 + 4 + 8 + 16 } else { 1 }))
        $first = $false
    }
    Start-Sleep -Milliseconds 700
    Assert (@($w.Document.SelectedItems()).Count -eq @($Select).Count) "Explorer selected $(@($w.Document.SelectedItems()).Count) of $(@($Select).Count) files"
    return $w
}

function Find-Menu([string[]]$Names, [int]$Seconds = 12) {
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    # Menu entries only, and by their exact letters: a file named
    # "compress to" in the window is not the menu's "Compress to...".
    $kinds = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::MenuItem)
    $until = (Get-Now).AddSeconds($Seconds)
    while ($true) {
        # Menus are windows of their own at the top of the desktop, or
        # live inside the Explorer window (Windows 11's own menu).
        foreach ($top in @($root.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition))) {
            try {
                $class = $top.Current.ClassName
                if ($class -ne '#32768' -and $class -notlike '*Popup*' -and $class -ne 'CabinetWClass' -and $class -notlike 'Xaml*' -and $class -notlike 'Microsoft.UI*') { continue }
                foreach ($e in @($top.FindAll([System.Windows.Automation.TreeScope]::Descendants, $kinds))) {
                    $n = "$($e.Current.Name)"
                    foreach ($want in $Names) { if ($n -clike $want) { return $e } }
                }
            } catch { }
        }
        if ((Get-Now) -gt $until) { return $null }
        Start-Sleep -Milliseconds 400
    }
}

function Invoke-Element($e) {
    $p = $null
    if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $p.Invoke(); return }
    if ($e.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) { $p.Expand(); return }
    if ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) { $p.Select(); return }
    throw "the menu entry '$($e.Current.Name)' cannot be pressed"
}

function Open-Submenu($e) {
    $p = $null
    if ($e.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) { $p.Expand() } else { Invoke-Element $e }
    Start-Sleep -Milliseconds 900
}

# Error boxes Explorer put up (the zip folder's "0x8007018B" box, for one).
# A box counts as an error only when Test-ErrorBox says so at two looks, two
# seconds apart. Windows' own "Compressing..." box has, for a moment while it
# opens, neither its title nor its bar: looked at once, it was taken for
# an error (D3 on OneDrive, 10 Dec; the picture shows the box at work).
function Get-ErrorBoxes {
    $first = @(Get-ErrorBoxesOnce)
    if (-not $first.Count) { return @() }
    Start-Sleep -Seconds 2
    $again = @(Get-ErrorBoxesOnce)
    return @($again | Where-Object { $h = $_.Handle; @($first | Where-Object { $_.Handle -eq $h }).Count -gt 0 })
}

function Get-ErrorBoxesOnce {
    $A = [System.Windows.Automation.AutomationElement]
    $children = [System.Windows.Automation.TreeScope]::Children
    $class = { param($c) New-Object System.Windows.Automation.PropertyCondition($A::ClassNameProperty, $c) }
    # On the desktop, or a folder window's own.
    $from = @($A::RootElement) + @($A::RootElement.FindAll($children, (& $class 'CabinetWClass')))
    $out = @()
    foreach ($top in @($from | ForEach-Object { $f = $_; foreach ($c in '#32770', 'OperationStatusWindow') { try { $f.FindAll($children, (& $class $c)) } catch { } } })) {
        try {
            $text = @($top.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Text))) | ForEach-Object { $_.Current.Name }) -join ' '
            $bar = $top.FindFirst([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::ProgressBar)))
            if (-not (Test-ErrorBox "$($top.Current.ClassName)" "$($top.Current.Name)" $text ($null -ne $bar))) { continue }
            $out += @{ Title = "$($top.Current.Name)"; Text = $text; Handle = [IntPtr]$top.Current.NativeWindowHandle }
        } catch { }
    }
    return $out
}

function Close-Leftovers {
    # A program a wrong press opened (Notepad, on a text file).
    foreach ($p in @(Get-Process notepad, Notepad -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -gt $script:StartedAt })) { try { $p.Kill() } catch { } }
    Send-Key 'ESC'; Send-Key 'ESC'
    foreach ($b in @(Get-ErrorBoxes)) { [void][ArborcloneDesk.Win]::PostMessage($b.Handle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) }
    Close-ExplorerWindows
}

function Read-ZipEntry([string]$Zip, [string]$Name) {
    $z = [System.IO.Compression.ZipFile]::OpenRead($Zip)
    try {
        $e = @($z.Entries | Where-Object { $_.Name -eq $Name })
        if (-not $e.Count) { return $null }
        $ms = New-Object IO.MemoryStream
        $s = $e[0].Open(); $s.CopyTo($ms); $s.Dispose()
        return , $ms.ToArray()
    } finally { $z.Dispose() }
}

# Works one of Explorer's two zip commands on the files and checks the zip.
function Test-Zip([string]$Folder, [string[]]$Files, [string]$Way, [string]$Id, [string]$Drive) {
    foreach ($f in $Files) { Set-CloudOnly (Join-Path $Folder $f) }
    $before = @(Get-ChildItem -LiteralPath $Folder -Filter *.zip | ForEach-Object Name)
    $want = @{}
    foreach ($f in $Files) { $want[$f] = $null }
    $w = Open-Folder $Folder $Files
    Save-Screen "$Id $Drive selected"
    if ($Way -eq 'SendTo') {
        # Shift+F10: the full menu ("Show more options").
        Send-Key 'SHIFT+F10'
        $send = Find-Menu @('Send to') 4
        if ($null -eq $send) {
            # This Windows opens its own short menu first.
            $more = Find-Menu @('Show more options') 8
            Assert ($null -ne $more) 'no menu opened on Shift+F10'
            Invoke-Element $more
            $send = Find-Menu @('Send to')
        }
        Assert ($null -ne $send) 'the menu has no "Send to" (the menu did not open, or Windows names it differently here)'
        Open-Submenu $send
        $zipIt = Find-Menu @('Compressed (zipped) folder')
        Save-Screen "$Id $Drive menu"
        Assert ($null -ne $zipIt) '"Send to" has no "Compressed (zipped) folder"'
        Invoke-Element $zipIt
    } else {
        # The Menu key: Windows 11's own menu.
        Send-Key 'APPS'
        $c = Find-Menu @('Compress to ZIP file', 'Compress to*')
        Save-Screen "$Id $Drive menu"
        if ($null -eq $c) { throw 'SKIP: this Windows has no "Compress to" in its menu' }
        if ("$($c.Current.Name)" -eq 'Compress to ZIP file') { Invoke-Element $c }
        else {
            # Asked to open by a program, this menu closes instead (seen
            # on Windows 11 build 26300): the arrow keys, as a person
            # without a mouse would.
            $at = ''
            for ($i = 0; $i -lt 40 -and $at -cnotlike 'Compress to*'; $i++) {
                Send-Key 'DOWN'
                try { $at = "$([System.Windows.Automation.AutomationElement]::FocusedElement.Current.Name)" } catch { $at = '' }
            }
            Assert ($at -clike 'Compress to*') "the arrow keys did not reach ""Compress to"" in the menu (they stopped at '$at')"
            Send-Key 'RIGHT'
            $zipIt = Find-Menu @('ZIP File', 'ZIP file', 'ZIP*')
            Save-Screen "$Id $Drive submenu"
            Assert ($null -ne $zipIt) '"Compress to" has no "ZIP File"'
            Invoke-Element $zipIt
        }
    }
    # The zip, or an error box, whichever comes.
    $zip = $null; $box = $null
    $until = (Get-Now).AddSeconds(90)
    while (-not $zip -and -not $box -and (Get-Now) -lt $until) {
        Start-Sleep -Seconds 1
        $box = @(Get-ErrorBoxes | Where-Object { $_.Text -or $_.Title }) | Select-Object -First 1
        $new = @(Get-ChildItem -LiteralPath $Folder -Filter *.zip | Where-Object { $before -notcontains $_.Name -and $_.Length -gt 22 })
        if ($new.Count) { $zip = $new[0].FullName }
    }
    Save-Screen "$Id $Drive after"
    if ($box) { throw "Explorer showed an error: '$($box.Title)': $($box.Text)" }
    Assert ($null -ne $zip) 'no zip file appeared in 90 s, and no error either'
    # Explorer leaves the new zip's name open for typing. Escape closes
    # that; Enter would open the selected file when no name is open.
    Send-Key 'ESC'
    Start-Sleep -Seconds 3
    $late = @(Get-ErrorBoxes | Where-Object { $_.Text -or $_.Title }) | Select-Object -First 1
    if ($late) { throw "Explorer showed an error: '$($late.Title)': $($late.Text)" }
    # The zip may still be written.
    $ok = Wait-For { try { $z = [System.IO.Compression.ZipFile]::OpenRead($zip); $n = $z.Entries.Count; $z.Dispose(); $n -ge @($Files).Count } catch { $false } } 60 'the zip to hold every file'
    foreach ($f in $Files) {
        $inZip = Read-ZipEntry $zip $f
        Assert ($null -ne $inZip) "the zip does not hold $f"
        $real = [IO.File]::ReadAllBytes((Join-Path $Folder $f))
        Assert ([Convert]::ToBase64String($inZip) -eq [Convert]::ToBase64String($real)) "$f inside the zip is not the file's content ($($inZip.Length) bytes, the file has $($real.Length))"
        Assert (-not (Test-CloudOnly (Join-Path $Folder $f))) "$f is in the zip and still shows as cloud-only"
    }
    try { [void](Wait-For { @(Get-Downloads $Files[0]).Count -gt 0 } 30 'x') } catch { throw "Recent activity has no 'Downloaded' line for $($Files[0])" }
    Remove-Item -LiteralPath $zip -Force -ErrorAction SilentlyContinue
}

# --------------------------------------------------------------- checks

# D1, once for all drives (D-106): Home is one window that shows the recent
# files of every drive. Each cloud has a picture with a name of its own, and
# a result of its own; the pictures are looked at in the same three rounds
# of 60 seconds. The time is shared among the results.
function Invoke-HomeCheck([object[]]$Ds) {
    if (-not (Test-Wanted 'D1')) { return }
    $t = Get-Now
    $all = @(foreach ($d in $Ds) {
        $file = "home picture $($d.name).png"
        @{ Name = "$($d.name)"; File = $file; Pic = (Join-Path (Join-Path "$($d.folder)" $script:Folder) $file); Before = 0; Why = $null; Listed = $false }
    })
    try {
        foreach ($p in $all) {
            try {
                # Opened once, so that it is a recent file, the kind Home lists.
                [void][IO.File]::ReadAllBytes($p.Pic)
                [ArborcloneDesk.Win]::SHAddToRecentDocs(3, $p.Pic)
            } catch { $p.Why = "$($_.Exception.Message)" }
        }
        Start-Sleep -Seconds 3
        foreach ($p in @($all | Where-Object { -not $_.Why })) {
            try { Set-CloudOnly $p.Pic; $p.Before = @(Get-Downloads $p.File).Count } catch { $p.Why = "$($_.Exception.Message)" }
        }
        foreach ($round in 1..3) {
            if (-not @($all | Where-Object { -not $_.Why }).Count) { break }
            Close-ExplorerWindows
            Start-Process explorer.exe -ArgumentList 'shell:::{f874310e-b6b7-47dc-bc84-b9e6b38f5903}'
            $w = Wait-For { @(Get-ExplorerWindows) | Select-Object -First 1 } 30 'an Explorer window on Home'
            Set-Foreground ([IntPtr]$w.HWND)
            if ($round -eq 3) { try { $w.Document.CurrentViewMode = 1; $w.Document.IconSize = 96 } catch { } }
            Start-Sleep -Seconds 60
            Save-Screen "D1 Home round $round"
            foreach ($p in @($all | Where-Object { -not $_.Why })) {
                try {
                    Assert (Test-CloudOnly $p.Pic) "round ${round}: $($p.File) was downloaded while Home was open"
                    $now = @(Get-Downloads $p.File).Count
                    Assert ($now -eq $p.Before) "round ${round}: Recent activity has a new 'Downloaded' line for $($p.File)"
                } catch { $p.Why = "$($_.Exception.Message)" }
            }
        }
        $names = @()
        try { $names = @((New-Object -ComObject Shell.Application).NameSpace('shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}').Items() | ForEach-Object { "$($_.Name)" }) } catch { }
        # (Without .png where Windows hides the endings of names.)
        foreach ($p in $all) { $p.Listed = $names -contains $p.File -or $names -contains ($p.File -replace '\.png$', '') }
    } catch {
        # Home itself did not open: that is every drive's result.
        foreach ($p in @($all | Where-Object { -not $_.Why })) { $p.Why = "$($_.Exception.Message)" }
    } finally {
        if (@($all | Where-Object { $_.Why }).Count) { Save-Screen 'D1 stopped' }
        Close-Leftovers
    }
    $each = ((Get-Now) - $t).TotalSeconds / [Math]::Max(1, $all.Count)
    $title = 'Explorer''s Home downloads nothing'
    foreach ($p in $all) {
        if ($p.Why) { Add-Result 'D1' $p.Name 'FAIL' $each $title $p.Why (Get-LogWarnings $t) }
        elseif (-not $p.Listed) { Add-Result 'D1' $p.Name 'INCONCLUSIVE' $each $title "nothing was downloaded, but Home did not list $($p.File) among its recent files, so it had no reason to" }
        else { Add-Result 'D1' $p.Name 'PASS' $each $title '' }
    }
}

function Invoke-DriveChecks($D) {
    $folder = Join-Path "$($D.folder)" $script:Folder
    $name = "$($D.name)"

    Invoke-Check 'D2' $name 'Send to > Compressed (zipped) folder on a cloud-only file' {
        Test-Zip $folder @('zip one.txt') 'SendTo' 'D2' $name
        $line = @(Get-Downloads 'zip one.txt' | Select-Object -First 1)
        $text = "$($line[0].message) $($line[0].details)"
        if ($text -notlike '*selected in a File Explorer window*') { throw "INCONCLUSIVE: the zip is right; the 'Downloaded' line does not say 'for the file selected in a File Explorer window' (it says: $($text.Trim()))" }
    }
    Invoke-Check 'D3' $name 'Send to > Compressed (zipped) folder on two files and a picture' {
        Test-Zip $folder @('zip two.txt', 'zip picture.png') 'SendTo' 'D3' $name
    }
    Invoke-Check 'D4' $name 'Windows 11''s Compress to > ZIP file on a cloud-only file' {
        Test-Zip $folder @('compress to.txt') 'CompressTo' 'D4' $name
    }
    Invoke-Check 'D5' $name 'The status icons: cloud, outlined check, solid check; a new file shows arrows, then the check' {
        $w = Open-Folder $folder @('look cloud only.txt')
        try { $w.Document.CurrentViewMode = 4 } catch { }
        Start-Sleep -Seconds 2
        Save-Screen "D5 $name details"
        foreach ($p in @(@('look cloud only.txt', 1), @('look on this device.txt', 2), @('look always kept.txt', 3))) {
            $i = Get-Icon (Join-Path $folder $p[0])
            Assert ($i -eq $p[1]) "$($p[0]) shows $(Get-IconName $i), not $(Get-IconName $p[1])"
        }
        try { $w.Document.CurrentViewMode = 1; $w.Document.IconSize = 96 } catch { }
        Start-Sleep -Seconds 2
        Save-Screen "D5 $name large icons"
        $new = Join-Path $folder "copied in $($script:Stamp).bin"
        $bytes = New-Object byte[] (3MB); (New-Object Random 7).NextBytes($bytes)
        [IO.File]::WriteAllBytes($new, $bytes)
        $seen = @{}
        $until = (Get-Now).AddSeconds(120)
        while ((Get-Now) -lt $until) {
            $i = Get-Icon $new; $seen[$i] = $true
            if ($i -eq 2 -and $seen.Count -gt 1) { break }
            if ($i -eq 2 -and ((Get-Now) -gt $until.AddSeconds(-100))) { break }
            Start-Sleep -Milliseconds 150
        }
        Save-Screen "D5 $name new file"
        Assert ((Get-Icon $new) -eq 2) "the new file ends with $(Get-IconName (Get-Icon $new)), not the outlined check"
        if (-not ($seen.ContainsKey(4) -or $seen.ContainsKey(5) -or $seen.ContainsKey(6))) { throw "INCONCLUSIVE: the new file ended with the outlined check; the sync arrows were not caught on the way (seen: $((@($seen.Keys | Sort-Object | ForEach-Object { Get-IconName $_ })) -join ', '))" }
    }
    Invoke-Check 'D6' $name 'Needs attention in the tray panel with two items shows them, its Back button and the bell' {
        # Two files whose names Windows cannot hold, made in the cloud.
        $tmp = Join-Path ([IO.Path]::GetTempPath()) "arborclone-attn-$($script:Stamp).txt"
        [IO.File]::WriteAllText($tmp, 'a name Windows cannot hold')
        $base = "$($D.remote):$(if ("$($D.cloud_folder)".Trim('/')) { "$("$($D.cloud_folder)".Trim('/'))/" })$($script:Folder)"
        # Names Windows reserves first. OneDrive refuses those (the 10 Dec
        # round skipped D6 there). Since D-071 a name with ? is shown with
        # the look-alike ？, so the second pair is two cloud names that
        # would be one name here: what?.txt and what？.txt.
        $names = $null
        foreach ($pair in @(@('nul.txt', 'aux.txt'), @('what?.txt', "what$([char]0xFF1F).txt"))) {
            $made = 0
            foreach ($n in $pair) { if ((Invoke-Cloud @('copyto', $tmp, "$base/$n")) -eq 0) { $made++ } }
            if ($made -eq 2) { $names = $pair; break }
            foreach ($n in $pair) { [void](Invoke-Cloud @('deletefile', "$base/$n")) }
        }
        Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        if (-not $names) { throw "SKIP: this cloud takes neither nul.txt and aux.txt nor what?.txt and what$([char]0xFF1F).txt, so the kit has nothing here that needs attention" }
        # Whatever happens next, the two files go again: left behind, they
        # are two items needing attention in every later check (Drime's D6
        # failed for Google Drive's leftovers, 10 Dec).
        try {
        [void](Ask 'sync' @{ drive_id = $D.id } 300)
        $items = $null
        try { $items = Wait-For { $a = @((Ask 'attention' @{}).items); if ($a.Count -ge 2) { , $a } } 120 'two items in What needs attention' } catch { }
        if (-not $items) { throw "INCONCLUSIVE: the two files are in the cloud and Arborclone lists $(@((Ask 'attention' @{}).items).Count) item(s) needing attention, so the window was not looked at" }
        $own = @(Get-NamedItems $names).Count
        Assert ($own -eq 2) "What needs attention lists $own of the check's own two files"
        $state = "$((Ask 'status' @{}).state)"
        Assert ($state -like '*ttention*') "with $($items.Count) items needing attention the tray says '$state'"
        # The window is looked at by a program of its own that can be
        # stopped: asked about its page, a window of this kind has kept
        # the asker waiting without end (seen 10 Dec).
        $look = Join-Path $script:OutDir 'look-at-window.ps1'
        $answer = Join-Path $script:OutDir 'look-at-window.json'
        [IO.File]::WriteAllText($look, @'
param([string]$Out, [string]$Exe)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
# Real clicks, in physical pixels (per-monitor aware, as UI Automation
# gives them): the panel is opened and its bell pressed as a person does.
Add-Type -Namespace D6 -Name Input -MemberDefinition @"
[DllImport("user32.dll")] public static extern System.IntPtr SetThreadDpiAwarenessContext(System.IntPtr ctx);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr h);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint data, System.UIntPtr extra);
public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(80); mouse_event(2, 0, 0, 0, System.UIntPtr.Zero); mouse_event(4, 0, 0, 0, System.UIntPtr.Zero); }
"@
[void][D6.Input]::SetThreadDpiAwarenessContext([IntPtr](-4))
# A trace of what was done and seen, with a picture of the screen after
# each click, beside the answer: a failure then says what happened.
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$r_trace = New-Object System.Collections.Generic.List[string]; $lastSeen = ''; $shots = 0
function Trace([string]$t) { $r_trace.Add("$((Get-Now).ToString('HH:mm:ss.f')) $t") }
function Shot([string]$tag) {
    try {
        $script:shots++
        $sc = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $bm = New-Object System.Drawing.Bitmap $sc.Width, $sc.Height
        $g = [System.Drawing.Graphics]::FromImage($bm); $g.CopyFromScreen($sc.X, $sc.Y, 0, 0, $bm.Size); $g.Dispose()
        $f = Join-Path (Split-Path $Out) ("D6 look {0:00} {1}.png" -f $script:shots, $tag)
        $bm.Save($f, [System.Drawing.Imaging.ImageFormat]::Png); $bm.Dispose(); Trace "picture: $(Split-Path $f -Leaf)"
    } catch { Trace "picture failed: $($_.Exception.Message)" }
}
function Click-Element($e, [string]$what) {
    $q = $e.Current.BoundingRectangle; $x = [int]($q.X + $q.Width / 2); $y = [int]($q.Y + $q.Height / 2)
    Trace "click $what at $x,$y (its rect $q)"
    [D6.Input]::Click($x, $y); Start-Sleep -Milliseconds 1500; Shot "after clicking $what"
}
# The app's icon in the taskbar's notification area, kept in view.
foreach ($k in Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue) {
    $p0 = Get-ItemProperty $k.PSPath
    if ("$($p0.ExecutablePath)" -like '*\Arborclone.exe') { Set-ItemProperty -Path $k.PSPath -Name IsPromoted -Value 1 -Type DWord }
}
function Find-TrayIcon {
    $bar = $A::RootElement.FindFirst($T::Children, (New-Object System.Windows.Automation.PropertyCondition($A::ClassNameProperty, 'Shell_TrayWnd')))
    if (-not $bar) { return $null }
    foreach ($e in $bar.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) {
        if ("$($e.Current.Name)" -like 'Arborclone*' -and -not $e.Current.IsOffscreen -and $e.Current.BoundingRectangle.Width -gt 0) { return $e }
    }
    return $null
}
$nowBase = [DateTime]::Now; $nowClock = [Diagnostics.Stopwatch]::StartNew(); function Get-Now { $nowBase + $nowClock.Elapsed }
$A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]; $C = [System.Windows.Automation.ControlType]
$until = (Get-Now).AddSeconds(60); $win = $null; $close = $null; $pressed = $false; $pressedAt = [DateTime]::MinValue; $r_presses = 0; $r_opened_by = ''; $r_errors = 0; $r_bell = @(); $r_bell_offscreen = $true; $r_bell_panel = @(); $r_bell_name = $null; $r_windows = ''

$me = @(Get-Process Arborclone -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
# Found by the page's element ids, which WebView2 gives UI Automation:
# the bell's name carries the count ("Needs attention · 2").
$button = { param($in, $id) $in.FindFirst($T::Descendants, (New-Object System.Windows.Automation.AndCondition(
            (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Button)),
            (New-Object System.Windows.Automation.PropertyCondition($A::AutomationIdProperty, $id))))) }
# The tray panel (UI batch 2): the app's top-level window named
# "Arborclone"; its bell, "Needs attention", opens the page, whose pinned
# head holds Back, the way out of the page (the old window's Close).
# Dismiss all is shown only when an item can be dismissed: not these.
# The panel hides when it loses focus, and a hidden window is not in the
# UI Automation tree. Opened by `--open panel` from this hidden program it
# is shown without focus, and pressing its bell through UI Automation then
# hides it (found on 19 Dec): so it is opened by a left click on the
# app's tray icon and the bell pressed by a click, as a person does
# (`--open panel` only if the icon cannot be found).
$opened = [DateTime]::MinValue
while ((Get-Now) -lt $until -and -not $close) {
    try {
        # Every top-level window of the app: the panel is the one that
        # holds the bell (another window can carry the same name).
        $mine = @($A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $me -contains $_.Current.ProcessId })
        $r_windows = @($mine | ForEach-Object { "'$($_.Current.Name)'" }) -join ', '
        # The panel: the app's shown window named "Arborclone" (shown or
        # not is Windows' word). On its Needs attention page the top bar,
        # bell included, is hidden by design: the panel is not found by
        # its bell.
        $win = $null; $bell = $null
        foreach ($w0 in $mine) {
            if ("$($w0.Current.Name)" -eq 'Arborclone' -and [D6.Input]::IsWindowVisible([IntPtr]$w0.Current.NativeWindowHandle)) { $win = $w0; break }
        }
        if ($win) {
            try {
                $close = & $button $win 'back'
                if ($close -and ("$($close.Current.Name)" -ne 'Back' -or $close.Current.IsOffscreen)) { $close = $null }
                if (-not $close) { $bell = & $button $win 'bell' }
            } catch { $r_errors++ }
        }
        $now = "windows [$r_windows] panel shown=$([bool]$win) page open=$([bool]$close) bell found=$([bool]$bell)"
        if ($now -ne $lastSeen) { Trace $now; $lastSeen = $now }
        if ($close) { break }
        # Hidden (or not yet shown): open it from the tray icon, at most
        # every 5 s; it opens on its home page.
        if (-not $win) {
            if (((Get-Now) - $opened).TotalSeconds -ge 5) {
                $icon = Find-TrayIcon
                if ($icon) { Click-Element $icon 'the tray icon'; $r_opened_by = 'tray icon' } else { Start-Process $Exe -ArgumentList '--open', 'panel'; $r_opened_by = '--open panel (no tray icon found)' }
                $opened = Get-Now; $pressed = $false; Start-Sleep -Seconds 2
            }
            Start-Sleep -Milliseconds 500
            continue
        }
        if ($bell -and "$($bell.Current.Name)" -notlike 'Needs attention*') { $r_bell_name = "$($bell.Current.Name)"; $bell = $null }
        # Pressed, and the page not shown 5 s later: pressed again.
        if ($pressed -and ((Get-Now) - $pressedAt).TotalSeconds -ge 5) { $pressed = $false }
        if ($bell -and -not $pressed) {
            # The bell in view in the panel, measured where it is pressed
            # (the home page; the page it opens hides the top bar).
            $g = $bell.Current.BoundingRectangle; $pw = $win.Current.BoundingRectangle
            $r_bell = @([int]$g.Left, [int]$g.Top, [int]$g.Right, [int]$g.Bottom); $r_bell_offscreen = [bool]$bell.Current.IsOffscreen
            $r_bell_panel = @([int]$pw.Left, [int]$pw.Top, [int]$pw.Right, [int]$pw.Bottom)
            Click-Element $bell 'the bell'; $pressed = $true; $pressedAt = Get-Now; $r_presses++; Start-Sleep -Seconds 1
        }
    } catch { }
    if (-not $close) { Start-Sleep -Seconds 1 }
}
# Not found: what each window of the app offers UI Automation, so a
# failure can say why (hidden, empty, or the buttons under other ids).
$r_seen = ''
if (-not $close) {
    try {
        $all = @($A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $me -contains $_.Current.ProcessId })
        $r_seen = @($all | ForEach-Object {
            $w1 = $_; $bs = @($w1.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Button))))
            "'$($w1.Current.Name)' offscreen=$($w1.Current.IsOffscreen) rect=$($w1.Current.BoundingRectangle) buttons=$($bs.Count) [" + (@($bs | Select-Object -First 12 | ForEach-Object { "$($_.Current.AutomationId)=$($_.Current.Name)" }) -join '; ') + ']'
        }) -join ' | '
    } catch { $r_seen = "(could not list: $($_.Exception.Message))" }
}
$r = @{ window = [bool]$win; close = [bool]$close; pressed = $pressed; presses = $r_presses; opened_by = $r_opened_by; errors = $r_errors; trace = @($r_trace); bell_name = $r_bell_name; windows = $r_windows; seen = $r_seen }
if ($close) {
    # What the window says at the moment it is found, and again later:
    # an empty list at first that fills is the page still asking; an
    # empty list that stays while the service lists items is a fault.
    $r.texts_at_first = @($win.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Text))) | ForEach-Object { "$($_.Current.Name)" })
    # In front of whatever else is open, so the picture taken next shows it.
    Add-Type -Namespace ArborcloneLook -Name Win -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);'
    [ArborcloneLook.Win]::keybd_event(0xE8, 0, 0, [UIntPtr]::Zero); [ArborcloneLook.Win]::keybd_event(0xE8, 0, 2, [UIntPtr]::Zero)
    [void][ArborcloneLook.Win]::SetForegroundWindow([IntPtr]$win.Current.NativeWindowHandle)
    Start-Sleep -Seconds 7   # the page asks the service every five seconds
    $w = $win.Current.BoundingRectangle; $b = $close.Current.BoundingRectangle
    $r.win = @([int]$w.Left, [int]$w.Top, [int]$w.Right, [int]$w.Bottom)
    $r.button = @([int]$b.Left, [int]$b.Top, [int]$b.Right, [int]$b.Bottom)
    # The bell, as measured when it was pressed, with the panel then.
    $r.bell = $r_bell; $r.bell_offscreen = $r_bell_offscreen; $r.bell_panel = $r_bell_panel
    $r.offscreen = [bool]$close.Current.IsOffscreen
    $r.handle = [int]$win.Current.NativeWindowHandle
    # The page puts its list in anew every five seconds: texts found just
    # before that are no longer part of the page when their words are
    # asked for, and answer with nothing (10 Dec, Google Drive: a heading
    # and four empty texts, two items of two texts each). Read again
    # until no text is empty.
    foreach ($try in 1..6) {
        $r.texts = @($win.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Text))) | ForEach-Object { "$($_.Current.Name)" })
        $r.reads = $try
        if (@($r.texts | Where-Object { -not $_ }).Count -eq 0) { break }
        Start-Sleep -Milliseconds 700
    }
}
[IO.File]::WriteAllText($Out, ($r | ConvertTo-Json -Compress -Depth 4))
'@)
        Remove-Item -LiteralPath $answer -Force -ErrorAction SilentlyContinue
        $exe = (Get-Process Arborclone | Select-Object -First 1).Path
        $p = Start-Process powershell.exe -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$look`"", '-Out', "`"$answer`"", '-Exe', "`"$exe`"") -WindowStyle Hidden -PassThru
        if (-not $p.WaitForExit(150000)) { try { $p.Kill() } catch { }; Save-Screen "D6 $name no answer"; throw 'INCONCLUSIVE: the tray panel did not answer a program asking for its Needs attention page, in 150 s; the picture of the screen shows it' }
        Save-Screen "D6 $name attention"
        Assert (Test-Path -LiteralPath $answer) 'the look at the window ended without an answer'
        $seen = Get-Content -LiteralPath $answer -Raw | ConvertFrom-Json
        Remove-Item -LiteralPath $look, $answer -Force -ErrorAction SilentlyContinue
        Assert ($seen.window) "no window of the app holds the panel's bell (what D6 did: $((@($seen.trace) | Select-Object -First 25) -join ' / '); panel opened by $($seen.opened_by); UI Automation errors $($seen.errors); its windows: $($seen.windows); what they offer: $($seen.seen))"
        Assert ($seen.close) "the Needs attention page shows no Back button a program can find (what D6 did: $((@($seen.trace) | Select-Object -First 25) -join ' / '); panel opened by $($seen.opened_by); bell pressed $($seen.presses) time(s); the bell's name: '$($seen.bell_name)'; the app's windows: $($seen.seen))"
        $w = @($seen.win); $b = @($seen.button)
        Assert (-not $seen.offscreen -and ($b[3] - $b[1]) -gt 0 -and $b[1] -ge $w[1] -and $b[3] -le $w[3] -and $b[0] -ge $w[0] -and $b[2] -le $w[2]) "the Back button is not inside the panel (button $($b -join ','); window $($w -join ','))"
        # The bell, measured on the home page where it was pressed (the
        # Needs attention page hides the top bar by design).
        $g = @($seen.bell); $gp = @($seen.bell_panel)
        Assert ($g.Count -eq 4 -and $gp.Count -eq 4 -and -not $seen.bell_offscreen -and ($g[3] - $g[1]) -gt 0 -and $g[1] -ge $gp[1] -and $g[3] -le $gp[3] -and $g[0] -ge $gp[0] -and $g[2] -le $gp[2]) "the Needs attention bell was not inside the panel when pressed (bell $($g -join ','); panel $($gp -join ','))"
        $shown = @($seen.texts)
        $listed = @((Ask 'attention' @{}).items).Count
        Assert (@($shown | Where-Object { $t = "$_"; @($names | Where-Object { $t.Contains($_) }).Count -gt 0 }).Count -ge 2) "the panel does not name both files while the service lists $listed item(s). At first sight it showed: $((@($seen.texts_at_first) | Select-Object -First 8) -join ' | '); seven seconds later: $(($shown | Select-Object -First 8) -join ' | ')"
        } finally {
            # The panel hides when it loses focus, or on Esc.
            Send-Key 'ESC'
            Start-Sleep -Seconds 1
            # Away again, so the drive ends with nothing needing attention.
            foreach ($n in $names) { [void](Invoke-Cloud @('deletefile', "$base/$n")) }
            try { [void](Ask 'sync' @{ drive_id = $D.id } 300) } catch { }
        }
        Wait-NamesGone $names
    }
}

# Where on the screen the page in Edge shows this text (the lowest place,
# which is the file list and not the "Recents" tiles above it), or $null.
# Asked by a program of its own with a time limit: a page can keep the
# asker waiting.
function Find-OnPage([string]$Text, [int]$Seconds = 60) {
    $look = Join-Path $script:OutDir 'look-at-page.ps1'
    $answer = Join-Path $script:OutDir 'look-at-page.txt'
    if (-not (Test-Path -LiteralPath $look)) {
        [IO.File]::WriteAllText($look, @'
param([string]$Name, [string]$Out)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]
$ids = @(Get-Process msedge -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
$best = $null
foreach ($w in @($A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition))) {
    try {
        if ($ids -notcontains $w.Current.ProcessId) { continue }
        $wr = $w.Current.BoundingRectangle
        foreach ($e in @($w.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::NameProperty, $Name))))) {
            $r = $e.Current.BoundingRectangle
            if ($r.Width -le 0 -or $r.Height -le 0 -or $e.Current.IsOffscreen) { continue }
            $x = [int]($r.Left + [Math]::Min($r.Width / 2, 40)); $y = [int]($r.Top + $r.Height / 2)
            if ($y -le ($wr.Top + 90) -or $y -ge ($wr.Bottom - 5)) { continue }   # not the tab strip or the address bar
            if (-not $best -or $y -gt $best[1]) { $best = @($x, $y) }
        }
    } catch { }
}
if ($best) { [IO.File]::WriteAllText($Out, "$($best[0]),$($best[1])") }
'@)
    }
    Remove-Item -LiteralPath $answer -Force -ErrorAction SilentlyContinue
    $p = Start-Process powershell.exe -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$look`"", '-Name', "`"$Text`"", '-Out', "`"$answer`"") -WindowStyle Hidden -PassThru
    if (-not $p.WaitForExit($Seconds * 1000)) { try { $p.Kill() } catch { }; return $null }
    if (-not (Test-Path -LiteralPath $answer)) { return $null }
    $xy = @((Get-Content -LiteralPath $answer -Raw).Trim() -split ',')
    return @([int]$xy[0], [int]$xy[1])
}

function Send-Click([int]$X, [int]$Y, [switch]$Twice) {
    [void][ArborcloneDesk.Win]::SetCursorPos($X, $Y)
    Start-Sleep -Milliseconds 250
    foreach ($i in 1..$(if ($Twice) { 2 } else { 1 })) {
        [ArborcloneDesk.Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [ArborcloneDesk.Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 120
    }
}

# Drime's website offers "Invite friends" in a pop-up over the file list (it
# hid the row to click in the round of 28 Dec: D9a and D9b, inconclusive).
# "Later" closes it, as a person would; nothing is pressed when it is not
# there.
function Close-DrimeInvitation {
    foreach ($i in 1..3) {
        if (-not (Find-OnPage 'Invite friends')) { return }
        $later = Find-OnPage 'Later'
        if (-not $later) { return }
        Send-Click $later[0] $later[1]
        Start-Sleep -Seconds 2
    }
}

# Drime's website, in Edge as tester left it signed in: walks to the file
# through the website's own folders, opens it in the website's editor with
# a double click, turns the last four letters into HERE and saves with
# Ctrl+S, as a person would. (Opened by a link to the file, the editor
# says "Editing is disabled": seen 10 Dec.) Returns when the cloud holds
# the new text.
function Edit-OnDrimeWebsite($D, [string]$Name, [string]$Id) {
    $inside = @(@("$($D.cloud_folder)".Trim('/') -split '/') + @($script:Folder) | Where-Object { $_ })
    $cloud = "$($D.remote):$($inside -join '/')/$Name"
    # One window with one page, so the keys can only go to this page.
    foreach ($e in @(Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero })) { try { [void]$e.CloseMainWindow() } catch { } }
    Start-Sleep -Seconds 3
    Start-Process msedge.exe -ArgumentList '--new-window', 'https://app.drime.cloud/drive'
    $edge = Wait-For { @(Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero }) | Select-Object -First 1 } 40 'an Edge window'
    Start-Sleep -Seconds 12
    $h = $edge.MainWindowHandle
    [void][ArborcloneDesk.Win]::ShowWindow($h, 3)
    # A key that means nothing, so that Windows lets this program bring
    # the window forward (Alt, the usual one, opens Edge's menu).
    [ArborcloneDesk.Win]::keybd_event(0xE8, 0, 0, [UIntPtr]::Zero); [ArborcloneDesk.Win]::keybd_event(0xE8, 0, 2, [UIntPtr]::Zero)
    [void][ArborcloneDesk.Win]::SetForegroundWindow($h)
    Start-Sleep -Seconds 1
    foreach ($step in @($inside + @($Name))) {
        $at = $null
        foreach ($i in 1..3) {
            Close-DrimeInvitation
            $at = Find-OnPage $step
            if ($at) { break }
            Start-Sleep -Seconds 5
        }
        if (-not $at) { Save-Screen "$Id $($D.name) website, no $step"; Send-Key 'CTRL+W'; throw "INCONCLUSIVE: Drime's website did not show '$step' (signed out, or the page changed); the picture shows what it showed" }
        Send-Click $at[0] $at[1] -Twice
        Start-Sleep -Seconds 7
    }
    Save-Screen "$Id $($D.name) website editor"
    $r = New-Object ArborcloneDesk.Win+RECT
    [void][ArborcloneDesk.Win]::GetWindowRect($h, [ref]$r)
    # A click in the text puts the keyboard in the editor. The first of the
    # two (too far apart for a double click) closes Edge's small menu, should
    # the double click above have marked a word.
    $in = Get-EditorPoint $r.Left $r.Top $r.Right $r.Bottom $at[0] $at[1]
    foreach ($i in 1..2) { Send-Click $in[0] $in[1]; Start-Sleep -Milliseconds 1200 }
    Send-Key 'CTRL+END'
    foreach ($i in 1..4) { Send-Key 'BACK' }
    Send-Text 'HERE'
    Start-Sleep -Seconds 1
    Send-Key 'CTRL+S'
    $saved = $false
    try { [void](Wait-For { "$(Read-Cloud @('cat', $cloud))".Trim() -ceq 'cloud edit HERE' } 45 'x'); $saved = $true } catch { }
    Save-Screen "$Id $($D.name) website after"
    foreach ($b in @(Get-ErrorBoxes)) { [void][ArborcloneDesk.Win]::PostMessage($b.Handle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) }
    Send-Key 'CTRL+W'
    if (-not $saved) {
        $inCloud = "$(Read-Cloud @('cat', $cloud))".Trim()
        throw "INCONCLUSIVE: the website's editor did not save the edit (the cloud reads '$inCloud'); the pictures show what the website did"
    }
}

# Both editor files read 'cloud edit here', here and in the cloud.
function Reset-EditorFile($D, [string]$Folder, [string]$Name) {
    $path = Join-Path $Folder $Name
    $cloud = "$($D.remote):$(if ("$($D.cloud_folder)".Trim('/')) { "$("$($D.cloud_folder)".Trim('/'))/" })$($script:Folder)/$Name"
    if (-not (Test-Path -LiteralPath $path) -or [IO.File]::ReadAllText($path) -cne 'cloud edit here') { [IO.File]::WriteAllText($path, 'cloud edit here') }
    [void](Wait-For { "$(Read-Cloud @('cat', $cloud))".Trim() -ceq 'cloud edit here' } 120 "$Name to read 'cloud edit here' in the cloud")
    Start-Sleep -Seconds 3
    return $cloud
}

function Invoke-DrimeChecks($D) {
    $folder = Join-Path "$($D.folder)" $script:Folder
    $name = "$($D.name)"
    Invoke-Check 'D9a' $name 'Drime''s website editor: a same-size edit saved there arrives, with one download and no conflict' {
        $f = 'editor same size.txt'
        [void](Reset-EditorFile $D $folder $f)
        $before = @(Get-Downloads $f).Count
        Edit-OnDrimeWebsite $D $f 'D9a'
        [void](Ask 'sync' @{ drive_id = $D.id } 300)
        [void](Wait-For { [IO.File]::ReadAllText((Join-Path $folder $f)) -ceq 'cloud edit HERE' } 120 "the website's edit to arrive in $f on this PC")
        Start-Sleep -Seconds 5
        $now = @(Get-Downloads $f).Count
        Assert (($now - $before) -eq 1) "Recent activity has $($now - $before) new 'Downloaded' lines for $f, not one"
        $c = @(Ask 'conflicts.list' @{} | Where-Object { "$($_ | ConvertTo-Json -Compress -Depth 4)" -like "*$f*" })
        Assert ($c.Count -eq 0) "a conflict is listed for $f"
        Assert (@(Get-ChildItem -LiteralPath $folder -Filter 'editor same size (conflict*').Count -eq 0) 'a conflict copy was made'
    }
    Invoke-Check 'D9b' $name 'Drime''s website editor against an edit waiting here: a conflict copy, and the website keeps its own text' {
        $f = 'editor conflict.txt'
        $cloud = Reset-EditorFile $D $folder $f
        [void](Ask 'drive.pause' @{ drive_id = $D.id })
        try {
            [IO.File]::WriteAllText((Join-Path $folder $f), 'local edit here')
            Edit-OnDrimeWebsite $D $f 'D9b'
        } finally { [void](Ask 'drive.resume' @{ drive_id = $D.id }) }
        [void](Ask 'sync' @{ drive_id = $D.id } 300)
        $copy = Wait-For { @(Get-ChildItem -LiteralPath $folder -Filter 'editor conflict (conflict*') | Select-Object -First 1 } 120 'a conflict copy beside editor conflict.txt'
        [void](Wait-For { [IO.File]::ReadAllText((Join-Path $folder $f)) -ceq 'cloud edit HERE' } 120 "$f to read the website's text")
        Assert ([IO.File]::ReadAllText($copy.FullName) -ceq 'local edit here') "the conflict copy reads '$([IO.File]::ReadAllText($copy.FullName))', not this PC's edit"
        Start-Sleep -Seconds 15
        $inCloud = "$(Read-Cloud @('cat', $cloud))".Trim()
        Assert ($inCloud -ceq 'cloud edit HERE') "the website's text was replaced: the cloud now reads '$inCloud'"
        Assert ([int](Ask 'status' @{}).conflicts -ge 1) 'the tray counts no conflict'
        $copies = @(Get-ChildItem -LiteralPath $folder -Filter 'editor conflict (conflict*').Count
        Assert ($copies -eq 1) "there are $copies conflict copies, not one"
        Remove-Item -LiteralPath $copy.FullName -Force
        [void](Wait-For { [int](Ask 'status' @{}).conflicts -eq 0 } 120 'Conflicts to go back to 0 after the copy was deleted')
        Start-Sleep -Seconds 20
        Assert (@(Get-ChildItem -LiteralPath $folder -Filter 'editor conflict (conflict*').Count -eq 0) 'the deleted conflict copy came back'
    }
}

# D10: a click on the notification that something needs attention opens
# the tray panel on its Needs attention page (the owner's request of
# 19 Dec; before the fix it was not known what the click does, and a
# failure says what opened instead). Once, on the first drive.
function Invoke-NotificationCheck($D) {
    $name = "$($D.name)"
    Invoke-Check 'D10' $name 'A click on the "needs attention" notification opens the tray panel on its Needs attention page' {
        $tmp = Join-Path ([IO.Path]::GetTempPath()) "arborclone-note-$($script:Stamp).txt"
        [IO.File]::WriteAllText($tmp, 'a name Windows cannot hold')
        $base = "$($D.remote):$(if ("$($D.cloud_folder)".Trim('/')) { "$("$($D.cloud_folder)".Trim('/'))/" })$($script:Folder)"
        $names = $null
        foreach ($pair in @(@('con.txt', 'prn.txt'), @('note?.txt', "note$([char]0xFF1F).txt"))) {
            $made = 0
            foreach ($n in $pair) { if ((Invoke-Cloud @('copyto', $tmp, "$base/$n")) -eq 0) { $made++ } }
            if ($made -eq 2) { $names = $pair; break }
            foreach ($n in $pair) { [void](Invoke-Cloud @('deletefile', "$base/$n")) }
        }
        Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        if (-not $names) { throw 'SKIP: this cloud takes none of the names that need attention here' }
        $A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]
        $settingsTitle = "Settings $([char]0x2014) Arborclone"
        try {
            Send-Key 'ESC'
            [void](Ask 'sync' @{ drive_id = $D.id } 300)
            # The notification: Windows shows it in a window named "New
            # notification"; its text names the app.
            # What came and went meanwhile: every top-level window's name and
            # pictures in the first seconds, for a notification missed.
            $toast = $null; $start = Get-Now; $until = $start.AddSeconds(90); $names_seen = @{}; $pics = @(2, 5, 9, 14, 20)
            while (-not $toast -and (Get-Now) -lt $until) {
                if ($pics.Count -and ((Get-Now) - $start).TotalSeconds -ge $pics[0]) { Save-Screen "D10 $name after $($pics[0]) s"; $pics = @($pics | Select-Object -Skip 1) }
                try {
                    foreach ($w in $A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition)) {
                        $names_seen["$($w.Current.Name) [$($w.Current.ClassName)]"] = 1
                    }
                    # Windows 11 shows a notification in a window of its own
                    # that UI Automation does not list among the desktop's
                    # children (run 20261219-230318: the pictures show it,
                    # the list did not): found through Windows' window list.
                    $h = [IntPtr]::Zero
                    while (-not $toast) {
                        $h = [ArborcloneDesk.Win]::FindWindowEx([IntPtr]::Zero, $h, 'Windows.UI.Core.CoreWindow', 'New notification')
                        if ($h -eq [IntPtr]::Zero) { break }
                        if (-not [ArborcloneDesk.Win]::IsWindowVisible($h)) { continue }
                        $w = $A::FromHandle($h)
                        $names_seen["$($w.Current.Name) [$($w.Current.ClassName)] (window list)"] = 1
                        $hit = @($w.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { "$($_.Current.Name)" -like '*Arborclone*' -and $_.Current.BoundingRectangle.Width -gt 0 }) | Select-Object -First 1
                        # Clicked in its middle, on its text, away from its buttons.
                        if ($hit) { $toast = $w }
                    }
                } catch { }
                if (-not $toast) { Start-Sleep -Milliseconds 500 }
            }
            if (-not $toast) { Save-Screen "D10 $name no notification"; throw "INCONCLUSIVE: no notification from Arborclone was seen in 90 s ($(@((Ask 'attention' @{}).items).Count) item(s) need attention); the pictures show the screen. Top-level windows seen meanwhile: $(@($names_seen.Keys | Sort-Object) -join ' | ')" }
            Save-Screen "D10 $name notification"
            # It slides in: clicked once it holds still (round
            # 20261222-021824 clicked it on its way in, and nothing took it).
            $q = $toast.Current.BoundingRectangle; $still = 0
            for ($i = 0; $i -lt 20 -and $still -lt 3; $i++) {
                Start-Sleep -Milliseconds 200
                $now = $toast.Current.BoundingRectangle
                if ($now -eq $q) { $still++ } else { $still = 0; $q = $now }
            }
            [ArborcloneDesk.Win]::SetCursorPos([int]($q.X + $q.Width / 2), [int]($q.Y + $q.Height / 2)); Start-Sleep -Milliseconds 100
            [ArborcloneDesk.Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [ArborcloneDesk.Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
            Start-Sleep -Seconds 5
            Save-Screen "D10 $name after the click"
            # What is shown now: the app's windows and, in the panel, the
            # Needs attention page's Back button.
            $me = @(Get-Process Arborclone -ErrorAction SilentlyContinue | ForEach-Object Id)
            $shown = @($A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $me -contains $_.Current.ProcessId -and [ArborcloneDesk.Win]::IsWindowVisible([IntPtr]$_.Current.NativeWindowHandle) })
            $what = @($shown | ForEach-Object { "'$($_.Current.Name)'" }) -join ', '
            $panel = $shown | Where-Object { "$($_.Current.Name)" -eq 'Arborclone' } | Select-Object -First 1
            $back = $null
            if ($panel) { $back = $panel.FindFirst($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::AutomationIdProperty, 'back'))) }
            Assert ($panel -and $back -and "$($back.Current.Name)" -eq 'Back' -and -not $back.Current.IsOffscreen) "the click did not open the tray panel on its Needs attention page; the app's windows shown after it: $(if ($what) { $what } else { 'none' })"
        } finally {
            Send-Key 'ESC'
            $me = @(Get-Process Arborclone -ErrorAction SilentlyContinue | ForEach-Object Id)
            foreach ($w in @($A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $me -contains $_.Current.ProcessId -and "$($_.Current.Name)" -eq $settingsTitle })) {
                [void][ArborcloneDesk.Win]::PostMessage([IntPtr]$w.Current.NativeWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
            }
            foreach ($n in $names) { [void](Invoke-Cloud @('deletefile', "$base/$n")) }
            try { [void](Ask 'sync' @{ drive_id = $D.id } 300) } catch { }
        }
        Wait-NamesGone $names
    }
}

# D10b and D10c (SERVICE-BATCH 3.3): the "needs attention" notification,
# gone from the screen to the notification centre, clicked there. Windows
# hands the click to Arborclone's notification class: the running app
# (b), or Arborclone started for it after it was quit through the panel
# (c). Either way the tray panel must open on its Needs attention page.
function New-AttentionNames($D) {
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "arborclone-note-$($script:Stamp).txt"
    [IO.File]::WriteAllText($tmp, 'a name Windows cannot hold')
    $base = "$($D.remote):$(if ("$($D.cloud_folder)".Trim('/')) { "$("$($D.cloud_folder)".Trim('/'))/" })$($script:Folder)"
    $names = $null
    foreach ($pair in @(@('con.txt', 'prn.txt'), @('note?.txt', "note$([char]0xFF1F).txt"))) {
        $made = 0
        foreach ($n in $pair) { if ((Invoke-Cloud @('copyto', $tmp, "$base/$n")) -eq 0) { $made++ } }
        if ($made -eq 2) { $names = $pair; break }
        foreach ($n in $pair) { [void](Invoke-Cloud @('deletefile', "$base/$n")) }
    }
    Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
    if (-not $names) { throw 'SKIP: this cloud takes none of the names that need attention here' }
    return @{ base = $base; names = $names }
}

# The items a check made itself, by their files' names. Others may stay: a
# conflict that Drime's website made by saving late (D9b, round
# 20261222-021824) stays until a person marks it as done, and waiting for
# an empty list then failed every check after it.
function Get-NamedItems($Names) {
    return @((Ask 'attention' @{}).items | Where-Object { $_.kind -eq 'unsyncable' -and $Names -ccontains ("$($_.path)" -split '/')[-1] })
}
function Wait-NamesGone($Names) {
    [void](Wait-For { @(Get-NamedItems $Names).Count -eq 0 } 120 "$($Names -join ' and ') to be gone from What needs attention")
}

function Remove-AttentionNames($D, $made) {
    if (-not $made) { return }
    foreach ($n in $made.names) { [void](Invoke-Cloud @('deletefile', "$($made.base)/$n")) }
    try { [void](Ask 'sync' @{ drive_id = $D.id } 300) } catch { }
    Wait-NamesGone $made.names
}

# Arborclone's notification on the screen: found, then waited out until
# Windows has moved it to the notification centre. Windows keeps a
# notification on the screen while nobody uses the computer (round
# 20261221-130705: still there after 90 s), so the mouse moves a little
# meanwhile, as a hand on it would; nothing is clicked. Moved as input
# (mouse_event): a pointer only put elsewhere (SetCursorPos) is not use of
# the computer to Windows (round 20261221-144158). Windows still kept it
# on the test machine's screen for 120 s (round 20261221-150408), so one
# shown for 20 s is closed with its own x, as a person does with a
# notification that stays; Windows then keeps it in the notification
# centre. Two items need attention, so two notifications come one after
# the other: gone means none of Arborclone's on the screen for 8 s.
function Wait-ToastGone([string]$Tag) {
    $A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]; $C = [System.Windows.Automation.ControlType]
    $seen = $false; $until = (Get-Now).AddSeconds(120); $nudge = 0; $offSince = $null; $onSince = $null; $had = ''
    while ((Get-Now) -lt $until) {
        $nudge++
        $dx = if ($nudge % 2) { [uint32]4 } else { [uint32]::MaxValue - 3 }   # +4, then -4
        [ArborcloneDesk.Win]::mouse_event(1, $dx, 0, 0, [UIntPtr]::Zero)
        $on = $false; $h = [IntPtr]::Zero
        try {
            while ($true) {
                $h = [ArborcloneDesk.Win]::FindWindowEx([IntPtr]::Zero, $h, 'Windows.UI.Core.CoreWindow', 'New notification')
                if ($h -eq [IntPtr]::Zero) { break }
                if (-not [ArborcloneDesk.Win]::IsWindowVisible($h)) { continue }
                $w = $A::FromHandle($h)
                if (@($w.FindAll($T::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { "$($_.Current.Name)" -like '*Arborclone*' }).Count) {
                    $on = $true
                    if (-not $onSince) { $onSince = Get-Now }
                    if (((Get-Now) - $onSince).TotalSeconds -ge 20) {
                        # Its x. Windows 11 names it for what it does, "Move
                        # this notification to Notification Center"; looked
                        # for as Dismiss or Close only, it was never found
                        # (round 20261222-145513).
                        $buttons = @($w.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::Button))) | Where-Object { $_.Current.BoundingRectangle.Width -gt 0 })
                        $x = $buttons | Where-Object { "$($_.Current.Name)" -match '^(Dismiss|Close|Move this notification)' -or "$($_.Current.AutomationId)" -eq 'DismissButton' } | Select-Object -First 1
                        if (-not $x) { $had = @($buttons | ForEach-Object { "'$($_.Current.Name)' ($($_.Current.AutomationId))" }) -join ', ' }
                        if ($x) {
                            Say "  $Tag`: the notification stayed 20 s; closed with its x"
                            $q = $x.Current.BoundingRectangle
                            [ArborcloneDesk.Win]::SetCursorPos([int]($q.X + $q.Width / 2), [int]($q.Y + $q.Height / 2)); Start-Sleep -Milliseconds 100
                            [ArborcloneDesk.Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [ArborcloneDesk.Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
                            [ArborcloneDesk.Win]::SetCursorPos(300, 400)
                            $onSince = $null; Start-Sleep -Seconds 1
                        }
                    }
                }
            }
        } catch { }
        if ($on -and -not $seen) { $seen = $true; Save-Screen "$Tag notification" }
        if ($on) { $offSince = $null } elseif ($seen -and -not $offSince) { $offSince = Get-Now }
        if ($offSince -and ((Get-Now) - $offSince).TotalSeconds -ge 8) { return }
        Start-Sleep -Milliseconds 500
    }
    # Not seen: it may have come and gone while the sync was asked for;
    # the notification centre then holds it, or says it is not there.
    if (-not $seen) { Save-Screen "$Tag no notification seen"; return }
    Save-Screen "$Tag notification still shown"
    throw "INCONCLUSIVE: Arborclone's notification was still on the screen after 120 s, the mouse moved every half second$(if ($had) { "; its buttons: $had" })"
}

# Open the notification centre (Windows key + N) and click Arborclone's
# newest notification in it, on its text.
function Invoke-FromNotificationCentre([string]$Tag) {
    $A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]; $C = [System.Windows.Automation.ControlType]
    Send-Key 'WIN+N'
    $hit = $null; $until = (Get-Now).AddSeconds(20); $names = @{}
    while (-not $hit -and (Get-Now) -lt $until) {
        Start-Sleep -Milliseconds 700
        try {
            $h = [IntPtr]::Zero
            while (-not $hit) {
                # Any title: PowerShell would pass $null as an empty title.
                $h = [ArborcloneDesk.Win]::FindWindowEx([IntPtr]::Zero, $h, 'Windows.UI.Core.CoreWindow', [NullString]::Value)
                if ($h -eq [IntPtr]::Zero) { break }
                if (-not [ArborcloneDesk.Win]::IsWindowVisible($h)) { continue }
                $w = $A::FromHandle($h)
                $names["$($w.Current.Name)"] = 1
                # A notification is a list item that names the app and says
                # more than its name (the app's group heading says only it).
                $hit = @($w.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $C::ListItem))) | Where-Object {
                        "$($_.Current.Name)" -like '*Arborclone*' -and "$($_.Current.Name)" -ne 'Arborclone' -and $_.Current.BoundingRectangle.Width -gt 0 -and -not $_.Current.IsOffscreen }) | Select-Object -First 1
            }
        } catch { }
    }
    if (-not $hit) {
        Save-Screen "$Tag notification centre"
        Send-Key 'ESC'
        throw "INCONCLUSIVE: no notification from Arborclone in the notification centre; windows seen: $(@($names.Keys | Sort-Object) -join ' | ')"
    }
    Save-Screen "$Tag notification centre"
    $q = $hit.Current.BoundingRectangle
    [ArborcloneDesk.Win]::SetCursorPos([int]($q.X + $q.Width / 2), [int]($q.Y + $q.Height / 2)); Start-Sleep -Milliseconds 100
    [ArborcloneDesk.Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [ArborcloneDesk.Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}

# The tray panel open on its Needs attention page (its Back button shown),
# within $Seconds: what is shown instead, if not.
function Assert-PanelOnAttention([string]$Tag, [int]$Seconds) {
    $A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]
    $until = (Get-Now).AddSeconds($Seconds); $what = ''
    while ((Get-Now) -lt $until) {
        Start-Sleep -Seconds 1
        try {
            $me = @(Get-Process Arborclone -ErrorAction SilentlyContinue | ForEach-Object Id)
            $shown = @($A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $me -contains $_.Current.ProcessId -and [ArborcloneDesk.Win]::IsWindowVisible([IntPtr]$_.Current.NativeWindowHandle) })
            $what = @($shown | ForEach-Object { "'$($_.Current.Name)'" }) -join ', '
            $panel = $shown | Where-Object { "$($_.Current.Name)" -eq 'Arborclone' } | Select-Object -First 1
            if ($panel) {
                $back = $panel.FindFirst($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($A::AutomationIdProperty, 'back')))
                if ($back -and "$($back.Current.Name)" -eq 'Back' -and -not $back.Current.IsOffscreen) { Save-Screen "$Tag after the click"; return }
            }
        } catch { }
    }
    Save-Screen "$Tag after the click"
    throw "the click did not open the tray panel on its Needs attention page in $Seconds s; the app's windows shown: $(if ($what) { $what } else { 'none' })"
}

# Quit Arborclone as a person does: its tray panel, More, Quit Arborclone…,
# then the question's Quit Arborclone. Waits for the app and its service
# to end.
function Invoke-QuitThroughPanel([string]$Tag) {
    $A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]
    $exe = (Get-Process Arborclone | Select-Object -First 1).Path
    $click = { param($e) $q = $e.Current.BoundingRectangle
        [ArborcloneDesk.Win]::SetCursorPos([int]($q.X + $q.Width / 2), [int]($q.Y + $q.Height / 2)); Start-Sleep -Milliseconds 100
        [ArborcloneDesk.Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [ArborcloneDesk.Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700 }
    $find = { param([string]$by, [string]$value)
        $me = @(Get-Process Arborclone -ErrorAction SilentlyContinue | ForEach-Object Id)
        $panel = @($A::RootElement.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $me -contains $_.Current.ProcessId -and "$($_.Current.Name)" -eq 'Arborclone' -and [ArborcloneDesk.Win]::IsWindowVisible([IntPtr]$_.Current.NativeWindowHandle) }) | Select-Object -First 1
        if (-not $panel) { return $null }
        $prop = if ($by -eq 'id') { $A::AutomationIdProperty } else { $A::NameProperty }
        @($panel.FindAll($T::Descendants, (New-Object System.Windows.Automation.PropertyCondition($prop, $value))) | Where-Object { -not $_.Current.IsOffscreen }) | Select-Object -First 1 }
    Start-Process $exe -ArgumentList '--open', 'panel'
    $more = $null; $until = (Get-Now).AddSeconds(20)
    while (-not $more -and (Get-Now) -lt $until) { Start-Sleep -Milliseconds 500; try { $more = & $find 'id' 'more' } catch { } }
    if (-not $more) { Save-Screen "$Tag no panel"; throw 'INCONCLUSIVE: the tray panel did not open to quit Arborclone' }
    & $click $more
    $item = $null; $until = (Get-Now).AddSeconds(10)
    while (-not $item -and (Get-Now) -lt $until) { try { $item = & $find 'name' "Quit Arborclone$([char]0x2026)" } catch { }; if (-not $item) { Start-Sleep -Milliseconds 300 } }
    if (-not $item) { Save-Screen "$Tag no quit"; throw 'INCONCLUSIVE: the panel''s More menu has no Quit Arborclone…' }
    & $click $item
    $yes = $null; $until = (Get-Now).AddSeconds(10)
    while (-not $yes -and (Get-Now) -lt $until) { try { $yes = & $find 'name' 'Quit Arborclone' } catch { }; if (-not $yes) { Start-Sleep -Milliseconds 300 } }
    if (-not $yes) { Save-Screen "$Tag no question"; throw 'INCONCLUSIVE: the panel did not ask before quitting' }
    Save-Screen "$Tag quit question"
    & $click $yes
    [void](Wait-For { -not (Get-Process Arborclone -ErrorAction SilentlyContinue) } 60 'Arborclone and its service to end after Quit')
}

function Invoke-NotificationCentreChecks($D) {
    $name = "$($D.name)"
    Invoke-Check 'D10b' $name 'A click on the "needs attention" notification in the notification centre opens the tray panel on its Needs attention page (Arborclone running)' {
        $made = $null
        try {
            Send-Key 'ESC'
            $made = New-AttentionNames $D
            [void](Ask 'sync' @{ drive_id = $D.id } 300)
            Wait-ToastGone "D10b $name"
            Invoke-FromNotificationCentre "D10b $name"
            Assert-PanelOnAttention "D10b $name" 15
        } finally {
            Send-Key 'ESC'
            Remove-AttentionNames $D $made
        }
    }
    Invoke-Check 'D10c' $name 'A click on the "needs attention" notification in the notification centre starts Arborclone on its Needs attention page (Arborclone quit)' {
        $made = $null
        try {
            Send-Key 'ESC'
            $made = New-AttentionNames $D
            [void](Ask 'sync' @{ drive_id = $D.id } 300)
            Wait-ToastGone "D10c $name"
            $script:AppExe = (Get-Process Arborclone | Select-Object -First 1).Path
            Invoke-QuitThroughPanel "D10c $name"
            Invoke-FromNotificationCentre "D10c $name"
            # Windows starts Arborclone for the click; it starts its service.
            Assert-PanelOnAttention "D10c $name" 60
        } finally {
            Send-Key 'ESC'
            if (-not (Get-Process Arborclone -ErrorAction SilentlyContinue) -and $script:AppExe) { Start-Process $script:AppExe -ArgumentList '--background' }
            [void](Wait-For { try { [void](Ask 'status' @{} 10); $true } catch { $false } } 120 'the service to answer again')
            Remove-AttentionNames $D $made
        }
    }
}

function Invoke-MachineChecks {
    Invoke-Check 'D7' '' 'Windows Security''s protection history has nothing about Arborclone' {
        $found = @()
        try { $found = @(Get-MpThreatDetection -ErrorAction Stop) } catch { throw "SKIP: this account cannot read Defender's history ($($_.Exception.Message)); the runner reads it from outside the desktop session instead" }
        $ours = @($found | Where-Object { ("$($_.Resources) $($_.ProcessName)") -match '(?i)arborclone|rclone' })
        Assert ($ours.Count -eq 0) "Defender's history names Arborclone or rclone $($ours.Count) time(s): $((@($ours | Select-Object -First 3 | ForEach-Object { "$($_.InitialDetectionTime) $(@($_.Resources) -join ' ')" })) -join '; ')"
    }
    Invoke-Check 'D8' '' 'The navigation pane has one Arborclone entry' {
        $n = 0
        foreach ($k in @(Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace' -ErrorAction SilentlyContinue)) {
            $clsid = Split-Path $k.Name -Leaf
            $c = Get-ItemProperty "HKCU:\Software\Classes\CLSID\$clsid" -ErrorAction SilentlyContinue
            if ($c -and "$($c.'(default)')" -like 'Arborclone*' -and $c.'System.IsPinnedToNameSpaceTree' -eq 1) { $n++ }
        }
        Assert ($n -eq 1) "Explorer's navigation pane has $n Arborclone entries"
        Start-Process explorer.exe -ArgumentList "`"$((Ask 'status' @{}).sync_root)`""
        Start-Sleep -Seconds 4
        Save-Screen 'D8 navigation pane'
    }
}

# ------------------------------------------------------------------ run

$exit = 2
try {
    $all = @(Ask 'drive.list' @{})
    $want = if ($WholeCloud) { '' } else { '_synclone-test' }
    $mine = @($all | Where-Object { $_.state -eq 'connected' -and "$($_.cloud_folder)".Trim('/') -eq $want })
    if ($Drives) { $mine = @($mine | Where-Object { $Drives -contains $_.name }) }
    if (-not $mine.Count) { throw "no test drive found (drives: $((@($all | ForEach-Object { "$($_.name) [$($_.cloud_folder)]" })) -join ', '))" }
    $s = Ask 'status' @{}
    Say "Desktop checks, $($s.app) $($s.version) commit $($s.commit), on: $((@($mine | ForEach-Object { $_.name })) -join ', ')"
    $callsBefore = $null; try { $callsBefore = Ask 'cloud.calls' @{} } catch { }

    # The files, each with the icon its step starts from: the kit makes them.
    $prep = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $kit 'retest.ps1'), '-PrepareManual', '-Drives', ((@($mine | ForEach-Object { $_.name })) -join ','))
    if ($WholeCloud) { $prep += '-WholeCloud' }
    $prepLines = @(& powershell.exe @prep | ForEach-Object { Write-Host "    $_"; "$_" })
    if ($LASTEXITCODE -ne 0) {
        # A drive whose files could not be made fails by itself; the
        # checks go on with the others (10 Dec: OneDrive not ready stopped
        # Google Drive's and Drime's checks too).
        $ready = @()
        foreach ($d in $mine) {
            $why = @($prepLines | Where-Object { $_ -match ('^\s*(\[[0-9:]+\]\s*)?' + [regex]::Escape("$($d.name)") + ': (NOT ready|not prepared): (.*)$') } | ForEach-Object { $Matches[3] }) | Select-Object -First 1
            if ($why) { Add-Result '-' "$($d.name)" 'FAIL' 0 'The files this drive''s checks start from could not be made, so its checks did not run' "$why" }
            else { $ready += $d }
        }
        if ($ready.Count -eq $mine.Count) { throw 'retest.ps1 -PrepareManual could not make the files these checks start from' }
        $checked = $ready
    } else { $checked = $mine }

    if (@($checked).Count) { Invoke-HomeCheck @($checked) }
    foreach ($d in $checked) { Invoke-DriveChecks $d; if ("$($d.type)" -eq 'drime') { Invoke-DrimeChecks $d } }
    if (@($checked).Count) { Invoke-NotificationCheck @($checked)[0]; Invoke-NotificationCentreChecks @($checked)[0] }
    Invoke-MachineChecks
} catch {
    Add-Result '' '' 'FAIL' 0 'The desktop checks could not run' "$($_.Exception.Message)"
} finally {
    Close-Leftovers
    if (-not $KeepFiles) {
        try {
            # One drive at a time: a cloud that stopped answering must not
            # keep the others from being cleaned (OneDrive, 10 Dec).
            foreach ($d in @($mine)) {
                $rm = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $kit 'retest.ps1'), '-RemoveManual', '-Drives', "$($d.name)")
                if ($WholeCloud) { $rm += '-WholeCloud' }
                & powershell.exe @rm | ForEach-Object { Write-Host "    $_" }
            }
        } catch { Say "could not remove $($script:Folder): $($_.Exception.Message)" }
    }
    Remove-Item -LiteralPath (Join-Path $script:OutDir 'look-at-page.ps1'), (Join-Path $script:OutDir 'look-at-page.txt') -Force -ErrorAction SilentlyContinue
    $out = New-Object System.Collections.ArrayList
    $s = $null; try { $s = Ask 'status' @{} } catch { }
    [void]$out.Add("Arborclone desktop checks, $((Get-Date).ToString('yyyy-MM-dd HH:mm'))")
    if ($s) { [void]$out.Add("Build: $($s.app) $($s.version), commit $($s.commit)") }
    # Requests to each cloud during these checks (D-055), Arborclone's own.
    $callLines = @()
    try {
        $callsNow = Ask 'cloud.calls' @{}
        foreach ($d in @($mine)) {
            $n = "$($d.remote)"
            if (-not $callsNow.$n) { continue }
            $b = if ($callsBefore -and $callsBefore.$n -and [int64]$callsBefore.$n.calls -le [int64]$callsNow.$n.calls) { $callsBefore.$n } else { @{ calls = 0; told_to_slow_down = 0; refused = 0 } }
            $callLines += "CALLS  $n ($($d.type)): Arborclone $([int64]$callsNow.$n.calls - [int64]$b.calls), told to slow down $([int64]$callsNow.$n.told_to_slow_down - [int64]$b.told_to_slow_down), refused $([int64]$callsNow.$n.refused - [int64]$b.refused)"
        }
    } catch { }
    $pass = @($script:Results | Where-Object { $_.Status -eq 'PASS' }).Count
    $fail = @($script:Results | Where-Object { $_.Status -eq 'FAIL' }).Count
    $inc = @($script:Results | Where-Object { $_.Status -eq 'INCONCLUSIVE' }).Count
    $skip = @($script:Results | Where-Object { $_.Status -eq 'SKIP' }).Count
    [void]$out.Add("RESULT: $(if ($fail) { 'FAILED' } elseif ($inc) { 'PASSED, WITH CHECKS THAT SHOWED NOTHING' } else { 'PASSED' }): $pass passed, $fail failed, $inc inconclusive, $skip skipped")
    [void]$out.Add('')
    foreach ($r in $script:Results) {
        [void]$out.Add(("{0}  {1,-3} {2,-24} {3,6:0.0}s  {4}" -f $r.Status, $(if ($r.Id) { $r.Id } else { '-' }), $(if ($r.Drive) { $r.Drive } else { '(the machine)' }), $r.Seconds, $r.Title))
        if ($r.Reason) { [void]$out.Add("      $(if ($r.Status -eq 'FAIL') { 'WHY: ' } elseif ($r.Status -eq 'INCONCLUSIVE') { 'DID NOT HAPPEN: ' } else { '' })$($r.Reason)") }
        foreach ($c in @($r.Context)) { if ($c) { [void]$out.Add("        $c") } }
    }
    if ($callLines.Count) { [void]$out.Add(''); [void]$out.Add('Requests to each cloud during these checks:'); foreach ($l in $callLines) { [void]$out.Add($l) } }
    [void]$out.Add('')
    [void]$out.Add("Pictures of the screen at each step are beside this file.")
    [IO.File]::WriteAllLines((Join-Path $script:OutDir 'report.txt'), [string[]]@($out), (New-Object Text.UTF8Encoding $true))
    foreach ($l in $out) { Write-Host $l }
    $exit = [int]($fail -gt 0)
    Remove-KitConfig
}
exit $exit
