<#
.SYNOPSIS
  Uninstalling, and installing over a copy, while another program has
  Arborclone.exe open; and a copy in a folder of the person's choice, also
  one that holds other files (D-102). Runs only in the test machine
  (vm-run.ps1 -UninstallCheck).

.DESCRIPTION
  Someone on 0.1.0-alpha.3 could not uninstall: "Arborclone is still open and
  could not be closed", with no Arborclone running. The installer took every
  program that had Arborclone.exe open for Arborclone.

  The other program is a small one of this check's own, "Backup Helper". It
  opens a file and keeps it open, as an ordinary program of the tester's or
  as a program of the system's (as a virus scanner or a backup service is),
  until it is told to stop.

  -Part User, with a standard user's rights, "Just for me":
  H1  The installed copy is uninstalled, box not ticked: settings stay.
  H2  In <disk>\Program Files\Arborclone, held by an ordinary program:
      that program is still running, everything else is gone, the window says
      which program and that the file goes at the next restart, and it does.
  H3  The same, held by a program of the system's.
  H4  Straight into a folder with other files, held, box ticked: the other
      files are as they were.
  H5  Install over a copy that is held: the program is named; Cancel leaves
      the old copy as it was and running; Retry after the program let go
      installs.
  H6  Install over a held copy, silently: ends with an error, old copy whole.
  H7  A folder with another program's rclone.exe is refused; nothing in it
      changes.
  H8  Held, uninstalled, installed again before a restart: what was to be
      removed at the restart stays.
  H9  Uninstalled silently while held.
  H11 With nothing holding it, box ticked: nothing left.
  H11a Only our own uninstall.exe left in the folder: installs again.
  H10 Held by a program that lets nobody read the file, so that Arborclone
      cannot release its folder: the program is named, with Retry and Cancel.
  -Part Admin, as administrator, for everyone: H12 to H21, the same.
  -Part AfterRestart: what Windows was to remove at the restart is gone.

  It uses no cloud. Files only in its own folders.
#>
param(
    [Parameter(Mandatory = $true)][ValidateSet('Prepare', 'User', 'Admin', 'AfterRestart')][string]$Part,
    [string]$Setup,
    [string]$OutRoot = $env:PUBLIC,
    [string]$Disk = 'T:',
    [string[]]$Only
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
Assert-TestMachine
. (Join-Path $PSScriptRoot 'installer-gui.ps1')
$utf8 = New-Object Text.UTF8Encoding $false
$kitDir = 'C:\Users\Public\arborclone-kit-holder'
$holderExe = Join-Path $kitDir 'Backup Helper.exe'
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value

if ($Part -eq 'Prepare') {
    # From the host, as administrator: the program that holds the file, and
    # the tasks that start it as the system.
    [void](New-Item -ItemType Directory -Force $kitDir)
    Remove-Item -LiteralPath $holderExe -Force -ErrorAction SilentlyContinue
    Add-Type -OutputAssembly $holderExe -OutputType WindowsApplication -TypeDefinition @'
using System; using System.IO; using System.Threading; using System.Reflection;
[assembly: AssemblyTitle("Backup Helper")]
[assembly: AssemblyProduct("Backup Helper")]
public static class P {
    public static int Main(string[] a) {
        string dir = Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location);
        string[] what = File.ReadAllLines(Path.Combine(dir, "what.txt")); // file, sharing
        try {
            using (var f = new FileStream(what[0], FileMode.Open, FileAccess.Read, (FileShare)Enum.Parse(typeof(FileShare), what[1]))) {
                File.WriteAllText(Path.Combine(dir, "holding.txt"), System.Diagnostics.Process.GetCurrentProcess().Id.ToString());
                while (!File.Exists(Path.Combine(dir, "stop.txt"))) Thread.Sleep(100);
            }
            File.WriteAllText(Path.Combine(dir, "ended.txt"), "asked to stop");
            return 0;
        } catch (Exception e) { File.WriteAllText(Path.Combine(dir, "failed.txt"), e.ToString()); return 1; }
    }
}
'@
    & icacls.exe $kitDir /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
    $sys = New-ScheduledTaskPrincipal -UserId 'S-1-5-18' -RunLevel Highest
    [void](Register-ScheduledTask -TaskName 'arborclone-kit-hold-system' -Action (New-ScheduledTaskAction -Execute $holderExe) -Principal $sys -Force)
    $me = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\$env:USERNAME" -LogonType Interactive -RunLevel Highest
    [void](Register-ScheduledTask -TaskName 'arborclone-kit-hold' -Action (New-ScheduledTaskAction -Execute 'schtasks.exe' -Argument '/run /tn arborclone-kit-hold-system') -Principal $me -Force)
    'the program that keeps a file open is ready'
    exit 0
}

$script:Bad = 0
$dir = Join-Path $OutRoot "arborclone-uninstall-check-$($Part.ToLower())-$((Get-Date).ToString('yyyyMMdd-HHmmss'))"
[void](New-Item -ItemType Directory -Force $dir)
$script:Report = Join-Path $dir 'report.txt'
function Add-Line([string]$t) {
    [IO.File]::AppendAllText($script:Report, "$t`r`n", $utf8)
    Write-Host "$((Get-Date).ToString('HH:mm:ss'))  $t"
}
function Need([bool]$Ok, [string]$Why) { if (-not $Ok) { throw $Why } }
function Invoke-Check([string]$Id, [string]$Title, [scriptblock]$Body) {
    if ($Only -and (($Only -join ',') -split '[,\s]+') -notcontains $Id) { return }
    try { $d = & $Body; Add-Line "PASS $Id $Title$(if ($d) { ": $(@($d) -join '; ')" })" }
    catch { Add-Line "FAIL $Id $Title`r`n    WHY: $($_.Exception.Message)"; $script:Bad++ }
    finally { Stop-Holding; Close-Leftovers }
}

$pendingFile = 'C:\Users\Public\arborclone-kit-holder\pending.json'
if ($Part -eq 'AfterRestart') {
    foreach ($p in @(Get-Content -LiteralPath $pendingFile -Raw | ConvertFrom-Json | ForEach-Object { $_ })) {
        $there = Test-Path -LiteralPath $p.path
        if ($there -eq [bool]$p.stays) { Add-Line "PASS H30 after the restart $($p.path) is $(if ($there) { 'still there' } else { 'gone' })" }
        else { Add-Line "FAIL H30 after the restart $($p.path) is $(if ($there) { 'still there' } else { 'gone' })"; $script:Bad++ }
    }
    exit $(if ($script:Bad) { 1 } else { 0 })
}

# ---------------------------------------------------------------------
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$everyone = $Part -eq 'Admin'
$n0 = if ($everyone) { 10 } else { 0 }
$hive = if ($everyone) { 'HKLM' } else { 'HKCU' }
$key = "${hive}:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Arborclone"
$once = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce'
$data = Join-Path $env:LOCALAPPDATA 'Arborclone'
$who = if ($everyone) { 'for everyone' } else { 'just for me' }
$names = 'Arborclone.exe', 'rclone.exe', 'uninstall.exe', 'licenses'

function Get-Ours { @(Get-Process -Name Arborclone, rclone -ErrorAction SilentlyContinue) }
function Close-Leftovers { foreach ($p in @(Get-Process -Name Un -ErrorAction SilentlyContinue)) { if ($p.StartTime -gt $script:Began) { $p | Stop-Process -Force -ErrorAction SilentlyContinue } } }
$script:Began = Get-Date

function Install-To([string]$To, [int]$Want = 0) {
    $a = @('/S'); if ($everyone) { $a += '/ALLUSERS' }
    if ($To) { $a += "/D=$To" }
    $p = Start-Process $Setup -ArgumentList ($a -join ' ') -PassThru
    [void]$p.Handle
    if (-not $p.WaitForExit(240000)) { $p | Stop-Process -Force; throw 'the silent install did not end in 4 minutes' }
    if ($Want -ge 0) { Need ($p.ExitCode -eq $Want) "the silent install ended with $($p.ExitCode), not $Want" }
    return $p.ExitCode
}
function Start-Holding([string]$File, [string]$As, [string]$Share = 'Read') {
    foreach ($f in 'stop.txt', 'holding.txt', 'ended.txt', 'failed.txt') { Remove-Item -LiteralPath (Join-Path $kitDir $f) -Force -ErrorAction SilentlyContinue }
    [IO.File]::WriteAllLines((Join-Path $kitDir 'what.txt'), @($File, $Share))
    if ($As -eq 'system') { Start-ScheduledTask -TaskName $(if ($admin) { 'arborclone-kit-hold-system' } else { 'arborclone-kit-hold' }) } else { [void](Start-Process $holderExe -PassThru) }
    $t = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Path (Join-Path $kitDir 'holding.txt'))) {
        if (Test-Path (Join-Path $kitDir 'failed.txt')) { throw "the stand-in could not open the file: $(Get-Content (Join-Path $kitDir 'failed.txt') -TotalCount 1)" }
        if ($t.Elapsed.TotalSeconds -gt 30) { throw 'the stand-in did not start in 30 s' }
        Start-Sleep -Milliseconds 100
    }
}
function Test-Holding { return [bool](Get-Process -Name 'Backup Helper' -ErrorAction SilentlyContinue) -and -not (Test-Path (Join-Path $kitDir 'ended.txt')) }
function Stop-Holding {
    [IO.File]::WriteAllText((Join-Path $kitDir 'stop.txt'), 'x')
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Get-Process -Name 'Backup Helper' -ErrorAction SilentlyContinue) -and $t.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 100 }
}
# Other files of the person's, some with names near ours.
function Add-OtherFiles([string]$In) {
    [void](New-Item -ItemType Directory -Force "$In\photos", "$In\licenses")
    [IO.File]::WriteAllText("$In\letter.txt", 'a letter')
    [IO.File]::WriteAllText("$In\photos\a.jpg", 'a picture')
    [IO.File]::WriteAllText("$In\licenses\my own.txt", 'a licence of another program')
    [IO.File]::WriteAllText("$In\rclone.conf", 'not ours')
    [IO.File]::WriteAllText("$In\Arborclone notes.txt", 'mine')
}
function Get-Others([string]$In) {
    @(Get-ChildItem -LiteralPath $In -Recurse -File -Force | Where-Object {
            $r = $_.FullName.Substring($In.Length + 1)
            $r -notin 'Arborclone.exe', 'rclone.exe', 'uninstall.exe' -and $r -notmatch '^licenses\\(rclone-COPYING|OpenCfDrive-LICENSE|LICENSE-MIT|LICENSE-APACHE|THIRD-PARTY)'
        } | ForEach-Object { "$($_.FullName.Substring($In.Length + 1)) $((Get-FileHash -LiteralPath $_.FullName).Hash)" } | Sort-Object) -join "`n"
}
function Get-Ours-In([string]$In) {
    @(Get-ChildItem -LiteralPath $In -Recurse -File -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName.Substring($In.Length + 1) } |
        Where-Object { $_ -in 'Arborclone.exe', 'rclone.exe', 'uninstall.exe' -or $_ -match '^licenses\\(rclone-COPYING|OpenCfDrive-LICENSE|LICENSE-MIT|LICENSE-APACHE|THIRD-PARTY)' })
}
# Presses a button of a message box by its text; answers its words.
function Push-BoxButton([int]$ProcessId, [IntPtr]$Main, [string]$Text) {
    foreach ($h in [ArborcloneGui.Win]::Top($ProcessId)) {
        if ($h -eq $Main) { continue }
        $b = Find-Control $h $Text
        if ($b -eq [IntPtr]::Zero) { throw "the message has no button '$Text': $(Get-OtherWindowText $ProcessId $Main)" }
        [void][ArborcloneGui.Win]::PostMessage($b, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) # BM_CLICK
        $t = [Diagnostics.Stopwatch]::StartNew()
        while ([ArborcloneGui.Win]::IsWindowVisible($h) -and $t.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 100 }
        return
    }
}
# The lines of the log list on the installing page. The text of a list's line
# has to be asked for with memory of the program that owns it (32-bit, as every
# NSIS program); accessibility shows the list without its lines in some
# PowerShell processes (found 24 Dec).
if (-not ('ArborcloneGui.LogList' -as [type])) {
    Add-Type -Namespace ArborcloneGui -Name LogList -MemberDefinition @'
    [DllImport("kernel32.dll", SetLastError = true)] static extern System.IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(System.IntPtr h);
    [DllImport("kernel32.dll", SetLastError = true)] static extern System.IntPtr VirtualAllocEx(System.IntPtr p, System.IntPtr a, System.IntPtr size, uint type, uint protect);
    [DllImport("kernel32.dll")] static extern bool VirtualFreeEx(System.IntPtr p, System.IntPtr a, System.IntPtr size, uint type);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool WriteProcessMemory(System.IntPtr p, System.IntPtr a, byte[] b, System.IntPtr n, out System.IntPtr done);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool ReadProcessMemory(System.IntPtr p, System.IntPtr a, byte[] b, System.IntPtr n, out System.IntPtr done);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern System.IntPtr SendMessageTimeout(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l, uint flags, uint ms, out System.IntPtr r);
    static long Ask(System.IntPtr h, uint m, long w, System.IntPtr l) {
        System.IntPtr r; if (SendMessageTimeout(h, m, (System.IntPtr)w, l, 2, 5000, out r) == System.IntPtr.Zero) throw new System.Exception("the list did not answer"); return r.ToInt64();
    }
    public static string[] Lines(System.IntPtr list) {
        const int chars = 1024, head = 64;
        uint pid; GetWindowThreadProcessId(list, out pid);
        System.IntPtr p = OpenProcess(0x0438, false, pid); // query, memory: operation, read, write
        if (p == System.IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
        System.IntPtr a = System.IntPtr.Zero;
        try {
            a = VirtualAllocEx(p, System.IntPtr.Zero, (System.IntPtr)(head + chars * 2), 0x3000, 4);
            if (a == System.IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
            var lines = new string[Ask(list, 0x1004, 0, System.IntPtr.Zero)]; // LVM_GETITEMCOUNT
            for (int i = 0; i < lines.Length; i++) {
                var item = new byte[head]; System.IntPtr done; // LVITEMW of a 32-bit program
                System.BitConverter.GetBytes((int)(a.ToInt64() + head)).CopyTo(item, 20); // pszText
                System.BitConverter.GetBytes(chars).CopyTo(item, 24); // cchTextMax
                if (!WriteProcessMemory(p, a, item, (System.IntPtr)head, out done)) throw new System.ComponentModel.Win32Exception();
                int n = (int)Ask(list, 0x1073, i, a); // LVM_GETITEMTEXTW
                var text = new byte[n * 2];
                if (n > 0 && !ReadProcessMemory(p, (System.IntPtr)(a.ToInt64() + head), text, (System.IntPtr)text.Length, out done)) throw new System.ComponentModel.Win32Exception();
                lines[i] = System.Text.Encoding.Unicode.GetString(text);
            }
            return lines;
        } finally { if (a != System.IntPtr.Zero) VirtualFreeEx(p, a, System.IntPtr.Zero, 0x8000); CloseHandle(p); }
    }
'@
}
function Get-LogLines([IntPtr]$Window) {
    try {
        $list = @([ArborcloneGui.Win]::Children($Window) | Where-Object { [ArborcloneGui.Win]::Class($_) -eq 'SysListView32' })
        if (-not $list.Count) { return @('(the window has no log)') }
        return @([ArborcloneGui.LogList]::Lines($list[0]) | Where-Object { $_ })
    } catch { return @("(the log could not be read: $($_.Exception.Message))") }
}
# Uninstalls from its window as a person does; answers the messages it
# showed and its log. Every message gets OK.
function Uninstall-FromWindow([bool]$DeleteData = $false) {
    $cmd = (Get-ItemProperty $key).UninstallString
    Need ($cmd -match '^"([^"]+uninstall\.exe)"$') "the uninstall entry: $cmd"
    $u = Start-Uninstaller $Matches[1] $null
    $w = $u.Window; $id = $u.Process.Id
    if ($DeleteData) { Set-Checked (Find-Control $w 'Also delete settings*') $true }
    [void](Push-Button $w 1)
    $said = @(); $log = @(); $page = ''
    $t = [Diagnostics.Stopwatch]::StartNew()
    while (-not $u.Process.HasExited) {
        if ($t.Elapsed.TotalSeconds -gt 240) { $page = (Get-PageText $w) -join ' | '; $u.Process | Stop-Process -Force; throw "the uninstaller did not finish in 4 minutes: $page" }
        $m = Get-OtherWindowText $id $w
        if ($m) { $said += $m; Write-Host "  message: $m"; Push-BoxButton $id $w 'OK'; continue }
        $b = [ArborcloneGui.Win]::GetDlgItem($w, 1); $c = [ArborcloneGui.Win]::GetDlgItem($w, 2)
        $now = (Get-PageText $w) -join ' | '
        if ($now) { $page = $now }
        # "Close" is enabled when it is done; stopped, only Cancel is.
        $done = [ArborcloneGui.Win]::IsWindowEnabled($b) -and [ArborcloneGui.Win]::Text($b) -like '*Close*'
        $stopped = -not $done -and [ArborcloneGui.Win]::IsWindowEnabled($c) -and $now -match 'abort|still open|could not be closed'
        if ($done -or $stopped) {
            Start-Sleep -Milliseconds 800
            $m = Get-OtherWindowText $id $w
            if ($m) { continue }
            $log = Get-LogLines $w
            [void](Push-Button $w $(if ($done) { 1 } else { 2 }))
            [void]$u.Process.WaitForExit(15000)
            return @{ Done = $done; Page = $page; Said = $said; Log = $log }
        }
        Start-Sleep -Milliseconds 250
    }
    return @{ Done = $false; Page = $page; Said = $said; Log = $log }
}
function Show-Run($R) {
    Add-Line "      window: $($R.Page)"
    foreach ($m in $R.Said) { Add-Line "      message: $($m -replace '\s+', ' ')" }
    foreach ($l in $R.Log) { Add-Line "      log: $($l -replace [char]27, '<ESC>')" }
}
# What Windows is to remove at the next restart (for everyone). Newer versions
# of Windows write "*1" and the like in front of the path.
function Get-PendingFiles { @((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations -ErrorAction SilentlyContinue).PendingFileRenameOperations | Where-Object { $_ } | ForEach-Object { $_ -replace '^(\*\d+)?\\\?\?\\', '' }) }
function Add-Pending([string]$Path, [bool]$Stays) {
    $l = @(); if (Test-Path $pendingFile) { $l = @(Get-Content $pendingFile -Raw | ConvertFrom-Json | ForEach-Object { $_ }) }
    $l += [pscustomobject]@{ path = $Path; stays = $Stays }
    [IO.File]::WriteAllText($pendingFile, (ConvertTo-Json @($l)))
}
# What is left goes at the next restart: for one person at the next
# sign-in, which is tried here by running what Windows would run.
function Test-GoesAtRestart([string]$Program, [bool]$FolderToo) {
    if ($everyone) {
        $p = Get-PendingFiles
        Need ($p -contains (Join-Path $Program 'Arborclone.exe')) "Windows was not told to remove Arborclone.exe at the restart (it has: $($p -join ', '))"
        Add-Pending (Join-Path $Program 'Arborclone.exe') $false
        if ($FolderToo) { Add-Pending $Program $false }
        return 'Windows removes it at the restart (looked at after one)'
    }
    $v = Get-ItemProperty $once -ErrorAction SilentlyContinue
    $run = @($v.PSObject.Properties | Where-Object { "$($_.Value)" -like "*$Program*" })
    Need ($run.Count -eq 1) "nothing is set to remove it at the next sign-in (found $($run.Count))"
    Need ("$($run[0].Value)".Length -le 260) 'the command is longer than Windows allows there'
    $cmd = "$($run[0].Value)"
    Stop-Holding
    Remove-ItemProperty $once -Name $run[0].Name
    Need ($cmd -match '^"([^"]+)"\s*(.*)$') "an odd command: $cmd"
    $p = Start-Process $Matches[1] -ArgumentList $Matches[2] -PassThru; [void]$p.WaitForExit(60000)
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.Elapsed.TotalSeconds -lt 60 -and $(if ($FolderToo) { Test-Path -LiteralPath $Program } else { (Get-Ours-In $Program).Count })) { Start-Sleep -Milliseconds 300 }
    if ($FolderToo) { Need (-not (Test-Path -LiteralPath $Program)) "still there after the sign-in command: $((Get-ChildItem -LiteralPath $Program -Recurse -Force -ErrorAction SilentlyContinue).Name -join ', ')" }
    else { Need (-not (Get-Ours-In $Program).Count) "still there after the sign-in command: $((Get-Ours-In $Program) -join ', ')" }
    return 'the command for the next sign-in removed the rest'
}
function Test-UninstalledWhileHeld($R, [string]$Program) {
    Show-Run $R
    $alive = Test-Holding
    $left = Get-Ours-In $Program
    Need $alive "the other program was closed (window: $($R.Page))"
    Need $R.Done "the uninstaller stopped (window: $($R.Page)); left: $($left -join ', ')"
    Need (-not (Test-Path $key)) 'the entry in Installed apps is still there'
    $allowed = if ($everyone) { @('Arborclone.exe') } else { @('Arborclone.exe', 'uninstall.exe') }
    Need (-not @($left | Where-Object { $_ -notin $allowed }).Count) "more than the held file is left: $($left -join ', ')"
    Need (-not (Get-Ours).Count) 'Arborclone or its rclone is still running'
    $m = $R.Said -join ' '
    Need ($m -like '*Backup Helper*') "no message names the other program: $m"
    Need ($m -match 'restart') "no message says when the file goes: $m"
    Need ($m -notlike '*still open and could not be closed*') "it says Arborclone is still open: $m"
    Need (@($R.Log | Where-Object { $_ -like '*uninstall: *' }).Count -ge 1) "the log window could not be read: $($R.Log -join ' / ')"
    Need (-not @($R.Log | Where-Object { $_ -match '\x1b|\[(2|0|32|33|31)m' }).Count) 'the log window shows color codes'
}

$plain = "$Disk\Program Files\Arborclone"
$mixed = "$Disk\Tools"
if ($Disk -like '*\*') { [void](New-Item -ItemType Directory -Force $Disk) }
if (-not (Test-Path "$Disk\")) { throw "there is no disk $Disk" }
if ($everyone) { Remove-Item $pendingFile -Force -ErrorAction SilentlyContinue }

if (-not $everyone) {
    Invoke-Check 'H1' 'the installed copy, uninstalled with the box not ticked' {
        Need (Test-Path $key) 'Arborclone is not installed'
        $folder = Split-Path ((Get-ItemProperty $key).UninstallString.Trim('"')) -Parent
        $r = Uninstall-FromWindow
        Show-Run $r
        Need $r.Done "it stopped: $($r.Page)"
        Need (-not $r.Said.Count) "it showed a message: $($r.Said -join ' ')"
        Need (-not (Test-Path -LiteralPath $folder)) "$folder is still there: $((Get-Ours-In $folder) -join ', ')"
        Need (Test-Path (Join-Path $data 'state.db')) 'the settings are gone'
        Need (@($r.Log | Where-Object { $_ -like '*uninstall: *' }).Count -ge 1) "the log window could not be read: $($r.Log -join ' / ')"
        Need (-not @($r.Log | Where-Object { $_ -match '\x1b|\[(2|0|32|33|31)m' }).Count) 'the log window shows color codes'
    }
}
Invoke-Check "H$($n0 + 2)" "uninstalled $who from $plain while an ordinary program has Arborclone.exe open" {
    [void](Install-To $plain)
    Start-Holding "$plain\Arborclone.exe" 'person'
    Test-UninstalledWhileHeld (Uninstall-FromWindow) $plain
    Test-GoesAtRestart $plain $true
}
if ($everyone) { $plain = "$Disk\Program Files\Arborclone 2" }
Invoke-Check "H$($n0 + 3)" "uninstalled $who from $plain while a program of the system's has it open" {
    [void](Install-To $plain)
    Start-Holding "$plain\Arborclone.exe" 'system'
    Test-UninstalledWhileHeld (Uninstall-FromWindow) $plain
    Test-GoesAtRestart $plain $true
}
Invoke-Check "H$($n0 + 4)" "straight into a folder with other files, $who, held, box ticked" {
    if ($everyone) { $script:mixed = "$Disk\Tools 2" }
    Add-OtherFiles $mixed
    $before = Get-Others $mixed
    [void](Install-To $mixed)
    Need ((Get-Others $mixed) -eq $before) 'the install changed other files'
    Start-Holding "$mixed\Arborclone.exe" 'system'
    Test-UninstalledWhileHeld (Uninstall-FromWindow $true) $mixed
    Need ((Get-Others $mixed) -eq $before) "other files were touched. Before:`n$before`nNow:`n$(Get-Others $mixed)"
    $d = Test-GoesAtRestart $mixed $false
    Need ((Get-Others $mixed) -eq $before) 'other files were touched by what runs at the sign-in'
    if ($everyone) { Add-Pending "$mixed\letter.txt" $true; Add-Pending "$mixed\licenses\my own.txt" $true }
    $d
}
$over = "$Disk\Program Files\Arborclone over $Part"
Invoke-Check "H$($n0 + 5)" "installed over a copy $who that another program holds: named, Cancel, Retry" {
    [void](Install-To $over)
    $hash = (Get-FileHash "$over\Arborclone.exe").Hash; $rhash = (Get-FileHash "$over\rclone.exe").Hash
    Start-Process "$over\Arborclone.exe" -ArgumentList '--background'
    $t = [Diagnostics.Stopwatch]::StartNew(); while ((Get-Ours).Count -lt 3 -and $t.Elapsed.TotalSeconds -lt 90) { Start-Sleep -Milliseconds 300 }
    Start-Holding "$over\Arborclone.exe" 'system'
    foreach ($answer in 'Cancel', 'Retry') {
        $p = Start-Process $Setup -PassThru
        $w = Wait-SetupWindow $p '*Setup*' 'the installer'
        $t = [Diagnostics.Stopwatch]::StartNew(); $m = $null; $pressed = $false
        while (-not $m) {
            if ($t.Elapsed.TotalSeconds -gt 180 -or $p.HasExited) { $x = (Get-PageText $w) -join ' | '; $p | Stop-Process -Force -ErrorAction SilentlyContinue; throw "no message about the held file; the window: $x" }
            $m = Get-OtherWindowText $p.Id $w
            if ($m) { break }
            $txt = (Get-PageText $w) -join ' | '
            if ($txt -match 'still open and could not be closed') { $p | Stop-Process -Force; throw "it says Arborclone is still open: $txt" }
            $b = [ArborcloneGui.Win]::GetDlgItem($w, 1)
            if (-not $pressed -and [ArborcloneGui.Win]::IsWindowEnabled($b)) { Start-Sleep -Milliseconds 700; [void](Push-Button $w 1); $pressed = $true }
            Start-Sleep -Milliseconds 250
        }
        Add-Line "      message: $($m -replace '\s+', ' ')"
        Need ($m -like '*Backup Helper*') "the message does not name the program: $m"
        Need (Test-Holding) 'the other program was closed'
        if ($answer -eq 'Cancel') {
            Push-BoxButton $p.Id $w '*Cancel*'
            $t.Restart(); while ((Get-Ours).Count -lt 3 -and $t.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 300 }
            Need ((Get-Ours).Count -ge 3) 'the old copy was not started again'
            Need ((Get-FileHash "$over\Arborclone.exe").Hash -eq $hash -and (Get-FileHash "$over\rclone.exe").Hash -eq $rhash) 'the old files changed'
            Need (Test-Path $key) 'the old copy is no longer in Installed apps'
            $x = (Get-PageText $w) -join ' | '; Add-Line "      after Cancel: $x"
            [void](Push-Button $w 2)
            if (-not $p.WaitForExit(15000)) { $p | Stop-Process -Force }
        } else {
            Stop-Holding
            Push-BoxButton $p.Id $w '*Retry*'
            $t.Restart()
            while (-not $p.HasExited) {
                if ($t.Elapsed.TotalSeconds -gt 180) { $x = (Get-PageText $w) -join ' | '; $p | Stop-Process -Force; throw "it did not finish after Retry: $x" }
                $m = Get-OtherWindowText $p.Id $w; if ($m) { $p | Stop-Process -Force; throw "another message after Retry: $m" }
                $b = [ArborcloneGui.Win]::GetDlgItem($w, 1)
                if ([ArborcloneGui.Win]::IsWindowEnabled($b)) {
                    Start-Sleep -Milliseconds 700
                    $run = Find-Control $w '*Run Arborclone*'; if ($run -ne [IntPtr]::Zero) { Set-Checked $run $false }
                    [void](Push-Button $w 1)
                }
                Start-Sleep -Milliseconds 400
            }
            Need ($p.ExitCode -eq 0) "the installer ended with $($p.ExitCode)"
        }
    }
}
Invoke-Check "H$($n0 + 6)" "installed silently over a held copy ${who}: an error, and the old copy whole" {
    if (-not (Test-Path "$over\Arborclone.exe")) { [void](Install-To $over) }
    $h = @(Get-ChildItem $over -Recurse -File | ForEach-Object { (Get-FileHash $_.FullName).Hash }) -join ','
    Start-Holding "$over\Arborclone.exe" 'system'
    $code = Install-To '' -1
    Need ($code -ne 0) 'it ended with 0, as if it had installed'
    Need (Test-Holding) 'the other program was closed'
    Need ((@(Get-ChildItem $over -Recurse -File | ForEach-Object { (Get-FileHash $_.FullName).Hash }) -join ',') -eq $h) 'the old files changed'
    "ended with $code"
}
if (-not $everyone) {
    Invoke-Check 'H10' 'a program that lets nobody read Arborclone.exe: named, and nothing is removed until it lets go' {
        if (-not (Test-Path $key)) { [void](Install-To $over) }
        Start-Holding "$over\Arborclone.exe" 'person' 'None'
        foreach ($answer in 'Cancel', 'Retry') {
            [void]((Get-ItemProperty $key).UninstallString -match '^"([^"]+uninstall\.exe)"$')
            $u = Start-Uninstaller $Matches[1] $null; $w = $u.Window; $id = $u.Process.Id
            [void](Push-Button $w 1)
            $t = [Diagnostics.Stopwatch]::StartNew(); $m = $null
            while (-not $m) {
                if ($t.Elapsed.TotalSeconds -gt 90 -or $u.Process.HasExited) { throw "no message; the window: $((Get-PageText $w) -join ' | ')" }
                Start-Sleep -Milliseconds 250; $m = Get-OtherWindowText $id $w
            }
            Add-Line "      message: $($m -replace '\s+', ' ')"
            Need ($m -like '*Backup Helper*') "the message does not name the program: $m"
            if ($answer -eq 'Cancel') {
                Push-BoxButton $id $w '*Cancel*'; Start-Sleep -Seconds 1
                Need (Test-Holding) 'the other program was closed'
                Need ((Test-Path $key) -and (Get-Ours-In $over).Count -ge 8) "something was removed; there: $((Get-Ours-In $over) -join ', ')"
                [void](Push-Button $w 2); [void]$u.Process.WaitForExit(15000)
            } else {
                Stop-Holding
                Push-BoxButton $id $w '*Retry*'
                $t.Restart()
                $b = [ArborcloneGui.Win]::GetDlgItem($w, 1)
                while (-not ([ArborcloneGui.Win]::IsWindowEnabled($b) -and [ArborcloneGui.Win]::Text($b) -like '*Close*')) {
                    if ($t.Elapsed.TotalSeconds -gt 180 -or $u.Process.HasExited) { throw "it did not finish: $((Get-PageText $w) -join ' | ')" }
                    Start-Sleep -Milliseconds 250
                }
                [void](Push-Button $w 1); [void]$u.Process.WaitForExit(15000)
                Need (-not (Test-Path -LiteralPath $over)) "$over is still there"
                Need (-not (Test-Path $key)) 'the entry in Installed apps is still there'
            }
        }
        [void](Install-To $over)
    }
}
Invoke-Check "H$($n0 + 9)" "uninstalled silently while held, $who" {
    if (-not (Test-Path $key)) { [void](Install-To $over) }
    Start-Holding "$over\Arborclone.exe" 'system'
    $p = Start-Process "$over\uninstall.exe" -ArgumentList "/S _?=$over" -PassThru; [void]$p.Handle
    if (-not $p.WaitForExit(240000)) { $p | Stop-Process -Force; throw 'it did not end in 4 minutes' }
    Need (Test-Holding) 'the other program was closed'
    Need (-not (Test-Path $key)) "the entry in Installed apps is still there (it ended with $($p.ExitCode))"
    Need ($p.ExitCode -eq 3010) "it ended with $($p.ExitCode), not 3010 (done, and a restart is needed)"
}
Invoke-Check "H$($n0 + 8)" "$who, installed again before the restart: nothing of the new copy goes" {
    if ($everyone) { Need (@(Get-PendingFiles) -contains "$over\Arborclone.exe") "before: Windows was not told to remove $over\Arborclone.exe" }
    [void](Install-To $over)
    if ($everyone) {
        $p = @(Get-PendingFiles | Where-Object { $_ -like "$over*" })
        Need (-not $p.Count) "Windows still removes at the restart: $($p -join ', ')"
        foreach ($f in 'Arborclone.exe', 'rclone.exe', 'uninstall.exe') { Add-Pending "$over\$f" $true }
        # Those of the other copies are still to go.
        Need (@(Get-PendingFiles | Where-Object { $_ -like "*\Arborclone.exe" }).Count -ge 1) 'the entries of other folders went too'
    } else {
        $v = Get-ItemProperty $once -ErrorAction SilentlyContinue
        Need (-not @($v.PSObject.Properties | Where-Object { "$($_.Value)" -like "*$over*" }).Count) 'the command for the next sign-in is still there'
        foreach ($f in 'Arborclone.exe', 'rclone.exe', 'uninstall.exe') { Need (Test-Path "$over\$f") "$f is missing" }
    }
}
Invoke-Check "H$($n0 + 7)" "a folder with another program's rclone.exe is refused, $who" {
    $foreign = "$Disk\Other rclone $Part"
    [void](New-Item -ItemType Directory -Force "$foreign\licenses")
    [IO.File]::WriteAllText("$foreign\rclone.exe", 'the rclone of the person')
    [IO.File]::WriteAllText("$foreign\licenses\LICENSE-MIT.txt", 'the licence of another program')
    $h = @(Get-ChildItem $foreign -Recurse -File | ForEach-Object { "$($_.FullName) $((Get-FileHash $_.FullName).Hash)" }) -join "`n"
    $code = Install-To $foreign -1
    $now = @(Get-ChildItem $foreign -Recurse -File | ForEach-Object { "$($_.FullName) $((Get-FileHash $_.FullName).Hash)" }) -join "`n"
    Need ($now -eq $h) "the folder changed:`n$now"
    Need ($code -ne 0) 'it ended with 0, as if it had installed'
    "ended with $code"
}
Invoke-Check "H$($n0 + 11)a" "an uninstaller of ours, left alone in the folder, does not stop a new install, $who" {
    $again = "$Disk\Program Files\Arborclone again"
    [void](Install-To $again)
    # Run in its own place, as scripts do: it cannot delete itself.
    $a = @('/S'); if ($everyone) { $a += '/ALLUSERS' }
    $p = Start-Process "$again\uninstall.exe" -ArgumentList (($a -join ' ') + " _?=$again") -PassThru
    [void]$p.Handle
    Need ($p.WaitForExit(240000)) 'the uninstaller did not end in 4 minutes'
    Need ($p.ExitCode -eq 0) "the uninstaller ended with $($p.ExitCode)"
    $left = Get-Ours-In $again
    Need (($left -join ',') -eq 'uninstall.exe') "left: $($left -join ', ')"
    [void](Install-To $again)
    Need (Test-Path -LiteralPath "$again\Arborclone.exe") 'Arborclone.exe is not there after the new install'
    [void](Start-Process "$again\uninstall.exe" -ArgumentList $a -PassThru)
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-Path -LiteralPath $again) -and $t.Elapsed.TotalSeconds -lt 120) { Start-Sleep -Milliseconds 300 }
    Need (-not (Test-Path -LiteralPath $again)) "$again is still there: $((Get-Ours-In $again) -join ', ')"
}
Invoke-Check "H$($n0 + 11)" "uninstalled $who with nothing holding it, box ticked: nothing left" {
    $last = "$Disk\Program Files\Arborclone last"
    [void](Install-To $last)
    $r = Uninstall-FromWindow $true
    Show-Run $r
    Need ($r.Done -and -not $r.Said.Count) "it did not end quietly: $($r.Page) $($r.Said -join ' ')"
    Need (-not (Test-Path -LiteralPath $last)) "$last is still there: $((Get-Ours-In $last) -join ', ')"
    Need (-not (Test-Path $key)) 'the entry in Installed apps is still there'
    Need (-not (Test-Path (Join-Path $data 'state.db'))) 'the settings are still there'
}
Add-Line "RESULT: $(if ($script:Bad) { "FAILED: $($script:Bad) failed" } else { 'PASSED' })"
exit $(if ($script:Bad) { 1 } else { 0 })
