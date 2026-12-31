<#
.SYNOPSIS
  Runs a retest round in the Hyper-V test machine from this PC, with no
  clicks: restores a snapshot, installs a build, connects the test drives,
  runs the kit on tester's own desktop and brings the reports back
  (DECISIONS.md D-054).

.DESCRIPTION
  Run it on the PC that hosts the machine, in Windows PowerShell 5.1, as a
  member of Hyper-V Administrators (no administrator window is needed):

    powershell -ExecutionPolicy Bypass -File scripts\retest\vm-run.ps1 `
        -Snapshot "<name>" -Installer <path to a setup.exe>

  What it does:
  1. Restores the snapshot and waits until tester's desktop is there. The
     snapshots are taken with tester signed in, so the desktop comes back
     with the snapshot; no password is kept anywhere for that.
  2. Copies the installer and the kit (this folder) into the machine.
  3. On tester's desktop (a scheduled task that runs in the signed-in
     session, with a standard user's rights): installs, connects the test
     drives with the sign-ins the machine already has, runs
     installer-check.ps1, retest.ps1 and desktop-checks.ps1.
  4. Copies report.txt and the logs to target\vm-runs\<time> and prints a
     summary: per drive, how many checks passed, failed and showed
     nothing, and why each failure failed.

  The installer may be a signed one from a Windows release run or one
  built on this PC from a branch; which it is, is read from the file.

  It needs the tester account's credential at
  %USERPROFILE%\.arborclone-vm-tester.xml (Export-Clixml; the older name
  .synclone-vm-tester.xml is read when only that exists). It never prints
  it. Nothing is copied out of the machine's own files (D:\VM).

.PARAMETER Snapshot
  The snapshot to restore first. Left out: the machine is used as it is
  (it must be running, with tester signed in). Rounds start from
  "Agent - Arborclone alpha.5 installed, Drime website signed in (29 Dec)";
  "Agent - Arborclone alpha.4 installed, Drime website signed in (25 Dec)"
  is kept for the upgrade over alpha.4, "Agent - Arborclone alpha.3
  installed (15 Dec)" for the one over alpha.3, and the alpha.2 snapshots
  for the one over Synclone alpha.2.

.PARAMETER Installer
  The installer to test. Left out: what is installed in the machine is
  tested, and the installer check is skipped.

.PARAMETER Mode
  Folder (default): one-folder drives on _synclone-test for every
  signed-in cloud. WholeCloud: whole-cloud drives, for accounts that carry
  the mark of an account made for testing. Both: WholeCloud, then Folder.

.PARAMETER MarkThrowawayAccounts
  Only when every cloud account signed in inside the machine was made for
  testing: writes the mark (synclone-throwaway-account.txt) at the top of
  each, which is what lets retest.ps1 -WholeCloud run there. Once per
  account; the snapshot taken afterwards does not need it again.

.PARAMETER Only
  Passed to retest.ps1: run only these checks.

.PARAMETER Drives
  Passed to retest.ps1: run only on these drives (names as the kit lists
  them, for example Drime_synclone-test).

.PARAMETER LargeFile
  Passed to retest.ps1: also check 12, a large file there and back.

.PARAMETER BothModes
  With -Mode Both, for the last round before a release: the large files
  and the desktop checks run on both kinds of drives. Without it each of
  the two runs on one kind and they take turns, round by round (D-106):
  large files on whole clouds and desktop checks on one-folder drives,
  the next round the other way round. Whose turn it is stands in
  target\vm-runs\turns.json; a part that did not run to its end keeps its
  turn. A round narrowed by -Only, -DesktopOnly or -Drives takes no turns.

.PARAMETER MissingFolderCheck
  Last, missing-folder-check.ps1 (D-092): the Arborclone folder gone at a
  start, an empty one in its place, a new one started with on another
  (virtual) disk, folder.txt lost, and that disk gone while running. It ends with Arborclone on another folder.

.PARAMETER UpgradeCheck
  upgrade-check.ps1, with -Installer: before the install, work that waits
  is made in the older version (files not uploaded, Trash entries, a folder
  kept on this device); right after it, before any drive is connected
  again, the folder, drives, sign-ins and that work must all be there. At
  the very end Arborclone is uninstalled with its settings, installed again
  as on a computer that never had it, set up, and one file goes up and one
  comes down on every drive. Never with -SaveSnapshot.

.PARAMETER UninstallCheck
  Last, uninstall-check.ps1 (D-102): uninstalling and installing over a
  copy while another program has Arborclone.exe open, in folders of the
  person's choice, "Just for me" and for everyone; then the machine is
  restarted once to see that what was left is gone. With the installer of
  -Installer, or of -UninstallSetup alone (to try an older release). Uses no
  cloud. It ends with Arborclone uninstalled, so never with -SaveSnapshot.

.PARAMETER CloudCheckOnly
  Only the start of a round: restore the snapshot, get a new network
  address and look whether the machine reaches the three clouds (D-109).
  Every round begins with that and stops there when one is not reached.
  With -SkipDrives, which uses no cloud, the clouds are not looked at.

.PARAMETER DrimeTrial
  The Drime trial's own script (drime-trial.ps1, D-110) once in the machine,
  on Drime only, with the Drime sign-in the snapshot has. First the folders
  that rounds left on Drime (_retest-...) are listed, and moved to Drime's
  trash only when all of them are the kit's own; if not, the run stops
  there. Then the look, the
  checks with -Installer, the public report with its privacy check, and the
  clean-up, each as GitHub's machine runs it. Needs -Snapshot and
  -Installer, and runs nothing else. The public reports come back in
  drime-trial-public, the kit's own beside them. It ends with Arborclone
  uninstalled with its settings, so never with -SaveSnapshot.

.PARAMETER SkipDrives
  No test drives are connected and nothing that needs them is run.

.PARAMETER TrayIconCheck
  Last, tray-icon-check.ps1 (D-083): in each tray state, at 100, 125, 150
  and 200 % scaling (-TrayIconScales for others, such as 175), the icon
  Windows shows must be the drawn PNG of that size, pixel for pixel. It ends with every drive removed from Arborclone
  ("not set up"), so never with -SaveSnapshot. 200 % needs a machine whose
  screen can be 3840 x 2160 (Set-VMVideo while it is off).

.PARAMETER TrayPanelCheck
  After the desktop checks, tray-panel-check.ps1 (D-087): at 100, 125 and
  150 % scaling (-TrayPanelScales for others) the tray panel opens on a
  left click above the clock, closes on a second click, a click elsewhere
  and Esc; the right-click menu has the owner's items; Open Arborclone
  opens the panel and Quit asks first (answered Cancel). Changes no file
  or drive. -TrayPanelDarkPictures adds pictures of the panel in its dark
  theme, one drive open, over the wallpaper and over a plain white desktop.

.PARAMETER AppIconCheck
  Last, app-icon-check.ps1 (D-085): the app icon where Windows shows it
  (the shell's pictures of the .exe, the Start menu shortcut, the Apps
  list entry, the uninstaller and the setup file; on the screen the
  Settings window's title bar and taskbar button, the Arborclone folder in
  Explorer's navigation pane, the Start menu's search, the installer's and
  the uninstaller's windows) must be one of the drawn
  arborclone-app-<px>.png, pixel for pixel, at 100, 125, 150 and 175 %;
  also Start's pinned icon (pinned through Start's menu) and list, a
  desktop shortcut and Explorer's medium icons. Where Windows scales, it
  says the size drawn and which drawing it is most like. Nothing is
  installed or removed by it.

.PARAMETER SaveSnapshot
  After the run, take a snapshot with this name.

.PARAMETER TestAccountsPath
  The record of the test accounts, kept outside the repository beside the
  tester's credential: per service, the SHA-256 of the test account's
  email address, and the snapshots that hold only test accounts. Passed
  to retest.ps1 with -Snapshot; the kit empties a service's own trash
  only when the snapshot is listed there and the signed-in account is the
  one recorded (test-accounts.ps1, D-064).

.PARAMETER RecordTestAccounts
  Only on a snapshot known to hold nothing but the test accounts: adds the
  snapshot (-Snapshot is needed) and the signed-in accounts' hashes to the
  record. A service that already has a different account recorded is
  refused, and nothing is written.

.PARAMETER MemoryMarginGB
  Before the snapshot is restored, this PC must have the machine's memory
  (8 GB now) plus this margin free (default 5, so 13 GB); otherwise the
  round says how much is free and needed and waits, checking every 30 s
  (D-084). A machine already running needs only the margin.

.PARAMETER MemoryWaitMinutes
  How long to wait for that memory before giving up without starting;
  0 (the default) waits until there is enough.
#>
param(
    [string]$Snapshot,
    [string]$Installer,
    [ValidateSet('Folder', 'WholeCloud', 'Both')][string]$Mode = 'Folder',
    [switch]$MarkThrowawayAccounts,
    [string[]]$Only,
    [string[]]$Drives,
    [switch]$LargeFile,
    [switch]$BothModes,
    [switch]$AlsoUninstall,
    [switch]$SkipInstallerCheck,
    [switch]$SkipRetest,
    [switch]$SkipDesktopChecks,
    # Only these desktop checks (D1 to D9), for a check being worked on.
    [string[]]$DesktopOnly,
    [switch]$TrayIconCheck,
    [switch]$MissingFolderCheck,
    [switch]$UpgradeCheck,
    [switch]$UninstallCheck,
    [string]$UninstallSetup,
    # Only these of its checks (H1 to H20).
    [string[]]$UninstallOnly,
    [switch]$SkipDrives,
    [switch]$CloudCheckOnly,
    [switch]$DrimeTrial,
    [switch]$AppIconCheck,
    [switch]$TrayPanelCheck,
    # The scalings the tray panel check looks at (its default: 100, 125, 150).
    [int[]]$TrayPanelScales,
    # With -TrayPanelCheck: also the dark-theme pictures (tray-panel-check.ps1 -DarkPictures).
    [switch]$TrayPanelDarkPictures,
    # The scalings the app icon check looks at (its default: 100 to 175).
    [int[]]$AppIconScales,
    # The scalings the tray icon check looks at (its default: 100, 125, 150, 200).
    [int[]]$TrayIconScales,
    [double]$TimeoutScale = 1,
    [string]$SaveSnapshot,
    # The machine; until it is renamed, its name from before the product
    # was renamed (D-078, D-082).
    [string]$VmName = $(& { try { if (-not (Get-VM -Name 'Arborclone-Test' -ErrorAction SilentlyContinue) -and (Get-VM -Name 'Synclone-Test' -ErrorAction SilentlyContinue)) { 'Synclone-Test' } else { 'Arborclone-Test' } } catch { 'Arborclone-Test' } }),
    # Keep the machine running after the round (it is shut down by
    # default: the owner's rule of 10 Dec, D-057).
    [switch]$LeaveRunning,
    # The host files under this product's name, or under the name it had
    # until 0.1.0-alpha.2 when only those exist (D-078).
    [string]$CredentialPath = $(& { $new = Join-Path $env:USERPROFILE '.arborclone-vm-tester.xml'; $old = Join-Path $env:USERPROFILE '.synclone-vm-tester.xml'; if ((-not (Test-Path -LiteralPath $new)) -and (Test-Path -LiteralPath $old)) { $old } else { $new } }),
    [string]$TestAccountsPath = $(& { $new = Join-Path $env:USERPROFILE '.arborclone-vm-test-accounts.json'; $old = Join-Path $env:USERPROFILE '.synclone-vm-test-accounts.json'; if ((-not (Test-Path -LiteralPath $new)) -and (Test-Path -LiteralPath $old)) { $old } else { $new } }),
    [switch]$RecordTestAccounts,
    [string]$OutRoot,
    # Free memory before the round (D-084): the machine's memory plus this
    # margin must be free on this PC, or the round waits (no limit by
    # default; -MemoryWaitMinutes gives up after that long).
    [double]$MemoryMarginGB = 5,
    [double]$MemoryWaitMinutes = 0
)
$ErrorActionPreference = 'Stop'
if ($MissingFolderCheck -and $SaveSnapshot) { throw '-MissingFolderCheck leaves Arborclone on another folder: it cannot be followed by -SaveSnapshot' }
if ($MissingFolderCheck -and $TrayIconCheck) { throw '-MissingFolderCheck and -TrayIconCheck both have to be the last check: run them in two rounds' }
if ($UpgradeCheck -and $SaveSnapshot) { throw '-UpgradeCheck ends with a fresh install: it cannot be followed by -SaveSnapshot' }
if ($UpgradeCheck -and -not $Installer) { throw '-UpgradeCheck needs -Installer' }
if ($UninstallCheck -and $SaveSnapshot) { throw '-UninstallCheck ends with Arborclone uninstalled: it cannot be followed by -SaveSnapshot' }
if ($UninstallCheck -and -not ($Installer -or $UninstallSetup)) { throw '-UninstallCheck needs -Installer or -UninstallSetup' }
if ($TrayIconCheck -and $SaveSnapshot) { throw '-TrayIconCheck removes every drive at its end: it cannot be followed by -SaveSnapshot' }
if ($BothModes -and ($Mode -ne 'Both' -or -not $LargeFile -or $SkipDrives -or $SkipRetest -or $SkipDesktopChecks -or $Only -or $DesktopOnly -or $Drives)) { throw '-BothModes is for a whole round: with -Mode Both and -LargeFile, and nothing left out' }
if ($CloudCheckOnly) {
    if (-not $Snapshot) { throw '-CloudCheckOnly needs -Snapshot' }
    if ($Installer -or $SaveSnapshot -or $RecordTestAccounts -or $MarkThrowawayAccounts -or $TrayIconCheck -or $TrayPanelCheck -or $AppIconCheck -or $MissingFolderCheck -or $UninstallCheck) { throw '-CloudCheckOnly goes with no installer and no other check' }
    $SkipDrives = $true; $SkipRetest = $true; $SkipDesktopChecks = $true
}
if ($DrimeTrial) {
    if (-not $Snapshot -or -not $Installer) { throw '-DrimeTrial needs -Snapshot and -Installer' }
    if ($CloudCheckOnly -or $SaveSnapshot -or $RecordTestAccounts -or $MarkThrowawayAccounts -or $UpgradeCheck -or $TrayIconCheck -or $TrayPanelCheck -or $AppIconCheck -or $MissingFolderCheck -or $UninstallCheck -or $Only -or $Drives -or $LargeFile) { throw '-DrimeTrial goes with no other check, and leaves no snapshot' }
    $SkipDrives = $true; $SkipRetest = $true; $SkipDesktopChecks = $true
}
$repo = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
if (-not $OutRoot) { $OutRoot = Join-Path $repo 'target\vm-runs' }
. (Join-Path $PSScriptRoot 'round-helpers.ps1')
. (Join-Path $PSScriptRoot 'round-sheet.ps1')
# Leftovers of earlier rounds (D-082): a round still running stops this
# one; a watcher, tail, grep and the like still reading the runs folder
# are stopped; anything else with it open is listed.
$leftovers = @(Clear-RoundLeftovers -RunsRoot $OutRoot)
$stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
$outDir = Join-Path $OutRoot $stamp
[void](New-Item -ItemType Directory -Path $outDir -Force)
# Who runs this round, for watch-round.ps1 and the next round's check.
[IO.File]::WriteAllText((Join-Path $outDir 'round.json'), (@{ pid = $PID; vm = $VmName; started = (Get-Date).ToString('o') } | ConvertTo-Json))
$script:RunLog = Join-Path $outDir 'run.txt'
$guestDir = 'C:\Users\Public\arborclone-agent'
$guestKit = 'C:\Users\Public\arborclone-retest-kit'
$guestRun = "$guestDir\run-$stamp"
$script:Transcript = New-Object System.Collections.ArrayList
$script:Steps = New-Object System.Collections.ArrayList

function Say([string]$Text) {
    Write-Host $Text
    $l = "$((Get-Date).ToString('HH:mm:ss'))  $Text"
    [void]$script:Transcript.Add($l)
    # As it is said, so the round can be followed (watch-round.ps1).
    [IO.File]::AppendAllText($script:RunLog, "$l`r`n", (New-Object Text.UTF8Encoding $false))
}
foreach ($l in $leftovers) { Say $l }

function Get-Credential-OfTester {
    if (-not (Test-Path -LiteralPath $CredentialPath)) { throw "the tester account's credential is not at $CredentialPath (see scripts/retest/README.md, 'The test machine')" }
    return Import-Clixml -LiteralPath $CredentialPath
}

function New-GuestSession([int]$Seconds = 300) {
    $cred = Get-Credential-OfTester
    $until = (Get-Date).AddSeconds($Seconds); $last = $null
    while ((Get-Date) -lt $until) {
        try { return New-PSSession -VMName $VmName -Credential $cred -ErrorAction Stop } catch { $last = $_; Start-Sleep -Seconds 4 }
    }
    throw "could not open a session in the machine in $Seconds s: $($last.Exception.Message)"
}

# Tester's desktop: an Explorer of tester's in a session that is not the
# services' own. That is what a scheduled task with an interactive sign-in
# runs in.
function Wait-Desktop($Session, [int]$Seconds = 300) {
    $until = (Get-Date).AddSeconds($Seconds)
    while ($true) {
        $n = Invoke-Command -Session $Session -ScriptBlock {
            @(Get-Process explorer -IncludeUserName -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -ne 0 -and $_.UserName -like "*\$env:USERNAME" }).Count
        }
        if ($n -gt 0) { break }
        if ((Get-Date) -gt $until) {
            throw "tester is not signed in on the machine's desktop. The snapshot was probably taken with the machine off or tester signed out: sign in as tester in the machine's window once, take the snapshot again, and use that one (scripts/retest/README.md, 'Refreshing the snapshots')"
        }
        Start-Sleep -Seconds 4
    }
    # A snapshot taken through Hyper-V's enhanced session wakes with that
    # session cut off: its desktop is locked, is not drawn and takes no
    # keys, so Explorer's menus cannot be worked and no picture of the
    # screen can be taken. Windows' own tscon puts the session on the
    # machine's screen, unlocked. No password is involved; it needs the
    # administrator's rights tester has in a session opened from the host.
    # Looked at again for up to 90 s if it could not be put there.
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
    $how = Invoke-Command -Session $Session -ScriptBlock {
        $line = @(quser 2>&1 | ForEach-Object { "$_" } | Where-Object { $_ -match "^\s*>?$([regex]::Escape($env:USERNAME))\s" }) | Select-Object -First 1
        if ("$line" -notmatch '\s(\d+)\s+(Active|Disc)') { return "could not read tester's session from: $line" }
        $id = $Matches[1]
        $state = $Matches[2]
        # (Read before the next -match, which replaces $Matches: until 10 Dec
        # this test never held, which went unseen while every snapshot woke
        # with the session cut off.)
        $onScreen = "$line" -match '\sconsole\s'
        if ($onScreen -and $state -eq 'Active' -and -not (Get-Process LogonUI -ErrorAction SilentlyContinue)) { return 'on the screen already' }
        # tscon refuses a session that is on the screen already (7045):
        # cut it off first, then put it back.
        if ($onScreen) { [void](& tsdiscon.exe $id 2>&1 | Out-String); Start-Sleep -Seconds 3 }
        $o = & tscon.exe $id /dest:console 2>&1 | Out-String
        if ($LASTEXITCODE -ne 0) { return "tscon failed ($LASTEXITCODE): $($o.Trim())" }
        Start-Sleep -Seconds 5
        return 'moved to the screen'
    }
    if ($how -like 'on the screen*' -or $how -like 'moved*') { break }
    if ($clock.Elapsed.TotalSeconds -gt 90) { throw "tester's desktop could not be put on the machine's screen: $how" }
    Start-Sleep -Seconds 5
    }
    return $how
}

# Runs a script on tester's desktop and waits for it. Lines it prints are
# shown as they come. Returns its exit code (as text; 'TIMEOUT' when it did
# not end) and all it printed.
function Invoke-OnDesktop {
    param($Session, [string]$Script, [int]$TimeoutSec = 600, [string]$Name = 'job', [switch]$Quiet, [switch]$Elevated)
    $id = "$Name-$([Guid]::NewGuid().ToString('N').Substring(0, 8))"
    $r = Invoke-Command -Session $Session -ArgumentList $guestDir, $id, $Script, $(if ($Elevated) { 'Highest' } else { 'Limited' }) -ScriptBlock {
        param($dir, $id, $body, $level)
        [void](New-Item -ItemType Directory -Force $dir)
        $job = Join-Path $dir "$id.ps1"; $out = Join-Path $dir "$id.out.txt"; $done = Join-Path $dir "$id.done"; $wrap = Join-Path $dir "$id.wrap.ps1"
        $utf8 = New-Object Text.UTF8Encoding $true
        [IO.File]::WriteAllText($job, $body, $utf8)
        [IO.File]::WriteAllText($wrap, "& { & '$job' } *> '$out'; `$c = `$LASTEXITCODE; if (`$null -eq `$c) { `$c = 0 }; [IO.File]::WriteAllText('$done', [string]`$c)", $utf8)
        $act = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$wrap`""
        $who = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\$env:USERNAME" -LogonType Interactive -RunLevel $level
        $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 8)
        [void](Register-ScheduledTask -TaskName "ArborcloneAgent-$id" -Action $act -Principal $who -Settings $set -Force)
        Start-ScheduledTask -TaskName "ArborcloneAgent-$id"
        @{ out = $out; done = $done; task = "ArborcloneAgent-$id"; files = @($job, $wrap, $done) }
    }
    $until = (Get-Date).AddSeconds($TimeoutSec); $seen = 0; $code = $null; $all = New-Object System.Collections.ArrayList
    $booted = $null
    while ($true) {
        try {
            $p = Invoke-Command -Session $Session -ArgumentList $r.out, $r.done, $seen -ScriptBlock {
                param($o, $d, $seen)
                $code = if (Test-Path $d) { Get-Content $d -Raw } else { $null }
                $lines = @(); if (Test-Path $o) { try { $lines = @(Get-Content $o -ErrorAction Stop | Select-Object -Skip $seen) } catch { } }
                @{ code = $code; lines = $lines; boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToUniversalTime().ToString('o') }
            }
        } catch {
            # The session can drop while the machine is busy (an installer
            # restarting Explorer, for one); the job goes on regardless.
            Start-Sleep -Seconds 5
            try { Remove-PSSession $Session -ErrorAction SilentlyContinue } catch { }
            $Session = New-GuestSession 120; $script:Session = $Session
            continue
        }
        foreach ($l in @($p.lines)) { [void]$all.Add("$l"); if (-not $Quiet) { Say "    $l" } }
        $seen += @($p.lines).Count
        if ($null -ne $p.code) { $code = "$($p.code)".Trim(); break }
        # The machine restarted under the step (Windows Update did, in the
        # round of 12 Dec): the step and the desktop session are gone, and
        # waiting for its end would wait for hours.
        if ($null -eq $booted) { $booted = $p.boot }
        elseif ($p.boot -ne $booted) { $code = 'RESTARTED'; break }
        if ((Get-Date) -gt $until) { $code = 'TIMEOUT'; break }
        Start-Sleep -Seconds 5
    }
    Invoke-Command -Session $Session -ArgumentList $r.task, $r.files, ($code -eq 'TIMEOUT') -ScriptBlock {
        param($t, $files, $stop)
        if ($stop) { Stop-ScheduledTask -TaskName $t -ErrorAction SilentlyContinue }
        Unregister-ScheduledTask -TaskName $t -Confirm:$false -ErrorAction SilentlyContinue
        foreach ($f in $files) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
    }
    return [pscustomobject]@{ Exit = $code; Lines = @($all) }
}

# Another disk inside the machine only, on T:, a virtual one, for the kit's
# check 19 (moving the Arborclone folder) and for M4 to M7 of the missing-
# folder check, with two tasks for tester to take it away and put it back.
# Made once in a round.
function Add-OtherDisk {
    if ($script:OtherDiskMade) { return }
    $disk = Invoke-Command -Session $script:Session -ScriptBlock {
        $dir = 'C:\Users\Public\arborclone-kit-disk'; $vhd = "$dir\other.vhdx"
        if (Test-Path 'T:\') { throw 'T: is taken' }
        [void](New-Item -ItemType Directory -Force $dir)
        [IO.File]::WriteAllText("$dir\make.txt", "create vdisk file=$vhd maximum=8192 type=expandable`r`nattach vdisk`r`ncreate partition primary`r`nformat fs=ntfs quick label=Other`r`nassign letter=T`r`n")
        [IO.File]::WriteAllText("$dir\detach.txt", "select vdisk file=$vhd`r`ndetach vdisk`r`n")
        [IO.File]::WriteAllText("$dir\attach.txt", "select vdisk file=$vhd`r`nattach vdisk`r`n")
        $o = & diskpart.exe /s "$dir\make.txt" | Out-String
        if (-not (Test-Path 'T:\')) { throw "the disk was not made: $o" }
        foreach ($w in 'detach', 'attach') {
            $a = New-ScheduledTaskAction -Execute diskpart.exe -Argument "/s $dir\$w.txt"
            $who = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\$env:USERNAME" -LogonType Interactive -RunLevel Highest
            [void](Register-ScheduledTask -TaskName "arborclone-kit-disk-$w" -Action $a -Principal $who -Force)
        }
        'T: made (an 8 GB virtual disk that grows as it is used)'
    }
    $script:OtherDiskMade = $true
    Say $disk
}

# awake-recorder.ps1 beside the kit's checks, with an administrator's rights
# and no window, and its end.
function Start-AwakeRecorder {
    $script:AwakeTask = Invoke-Command -Session $script:Session -ArgumentList $guestKit, $guestDir -ScriptBlock {
        param($kit, $dir)
        $record = Join-Path $dir 'awake.json'
        foreach ($x in '', '.ask', '.stop', '.new') { Remove-Item -LiteralPath "$record$x" -Force -ErrorAction SilentlyContinue }
        $act = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$kit\awake-recorder.ps1`" -Record `"$record`""
        $who = New-ScheduledTaskPrincipal -UserId 'S-1-5-18' -RunLevel Highest
        $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 8)
        [void](Register-ScheduledTask -TaskName 'ArborcloneAgent-awake' -Action $act -Principal $who -Settings $set -Force)
        Start-ScheduledTask -TaskName 'ArborcloneAgent-awake'
        $record
    }
    return $script:AwakeTask
}
function Stop-AwakeRecorder {
    if (-not $script:AwakeTask) { return }
    $record = $script:AwakeTask; $script:AwakeTask = $null
    try {
        Invoke-Command -Session $script:Session -ArgumentList $record -ScriptBlock {
            param($record)
            [IO.File]::WriteAllText("$record.stop", '')
            Start-Sleep -Seconds 5
            Stop-ScheduledTask -TaskName 'ArborcloneAgent-awake' -ErrorAction SilentlyContinue
            Unregister-ScheduledTask -TaskName 'ArborcloneAgent-awake' -Confirm:$false -ErrorAction SilentlyContinue
        }
    } catch { Say "NOTE: the recorder of check 16 could not be stopped: $($_.Exception.Message)" }
}

function Invoke-Step([string]$Title, [string]$Script, [int]$TimeoutSec, [string]$Name, [switch]$Elevated) {
    Say ''
    Say "== $Title"
    $t = Get-Date
    $r = Invoke-OnDesktop -Session $script:Session -Script $Script -TimeoutSec ([int]($TimeoutSec * $TimeoutScale)) -Name $Name -Elevated:$Elevated
    $how = if ($r.Exit -eq '0') { 'done' } elseif ($r.Exit -eq 'TIMEOUT') { "DID NOT END in $([int]($TimeoutSec * $TimeoutScale)) s" } elseif ($r.Exit -eq 'RESTARTED') { 'STOPPED: the machine restarted during the step' } else { "ended with code $($r.Exit)" }
    Say "== ${Title}: $how ($([int]((Get-Date) - $t).TotalMinutes) min)"
    [void]$script:Steps.Add(@{ Title = $Title; Exit = $r.Exit; How = $how })
    if ($r.Exit -eq 'RESTARTED') {
        $why = Invoke-Command -Session $script:Session -ScriptBlock {
            $e = Get-WinEvent -FilterHashtable @{ LogName = 'System'; Id = 1074 } -MaxEvents 1 -ErrorAction SilentlyContinue
            if ($e) { "$($e.TimeCreated): " + ($e.Message -replace '\s+', ' ') } else { 'no restart reason logged' }
        }
        throw "the machine restarted during '$Title' ($why); nothing after it ran"
    }
    return $r
}

$failedRun = $false
$trialStep = 'The Drime trial, as on GitHub'
try {
    Say "Test machine run $stamp (machine '$VmName')"
    $vm = Get-VM -Name $VmName
    if ($Snapshot) {
        $snap = Get-VMSnapshot -VMName $VmName -Name $Snapshot -ErrorAction SilentlyContinue
        if (-not $snap) { throw "the machine has no snapshot named '$Snapshot' (it has: $((Get-VMSnapshot -VMName $VmName | ForEach-Object { "'$($_.Name)'" }) -join ', '))" }
    }
    # Never beside the Drime trial on GitHub (D-110).
    if (-not $SkipDrives -or $DrimeTrial -or $UpgradeCheck -or $MarkThrowawayAccounts) { Wait-DrimeTrialOver -Ask { Get-DrimeTrialStatuses } -Say { param($t) Say $t } }
    # Enough free memory on this PC before the machine takes its share
    # (D-084): its memory as restored (the snapshot's, or as it is now),
    # plus the margin; a machine already running has taken its share.
    $machineGB = [double](@(if ($Snapshot) { $snap | Get-VMMemory } else { Get-VMMemory -VMName $VmName })[0].Startup) / 1GB
    $running = (Get-VM -Name $VmName).State -eq 'Running'
    $needGB = Get-RoundMemoryNeed -MachineGB $machineGB -MachineRunning $running -MarginGB $MemoryMarginGB
    $mem = Wait-RoundMemory -NeedGB $needGB -Say { param($t) Say $t } -MaxWaitMinutes $MemoryWaitMinutes
    if (-not $mem.Ok) { throw ("not enough free memory on this PC: {0:N1} GB free, {1:N1} GB needed (the machine's {2:N1} GB and a {3:N1} GB margin)" -f $mem.FreeGB, $needGB, $(if ($running) { 0 } else { $machineGB }), $MemoryMarginGB) }
    Say ("Memory: {0:N1} GB free on this PC; the round needs {1:N1} GB (the machine's {2:N1} GB{3} and a {4:N1} GB margin)" -f $mem.FreeGB, $needGB, $machineGB, $(if ($running) { ', already taken: it is running' } else { '' }), $MemoryMarginGB)
    if ($Snapshot) {
        Say "Restoring the snapshot '$Snapshot'"
        Restore-VMSnapshot -VMName $VmName -Name $Snapshot -Confirm:$false
    } else { Say 'No snapshot named: the machine is used as it is' }
    # Never a round while something is built or tested on this PC (D-057).
    $busy = @(Get-Process -Name cargo, rustc, link, clippy-driver -ErrorAction SilentlyContinue)
    if ($busy.Count) { throw "a build or test run is going on on this PC ($(@($busy | ForEach-Object Name | Select-Object -Unique) -join ', ')); start the round when it has ended" }
    if ((Get-VM -Name $VmName).State -ne 'Running') { Say 'Starting the machine'; Start-VM -Name $VmName }
    $script:Session = New-GuestSession
    $desk = Wait-Desktop $script:Session
    $clock = Invoke-Command -Session $script:Session -ScriptBlock { [DateTime]::UtcNow }
    $off = [int]($clock - [DateTime]::UtcNow).TotalSeconds
    Say "Tester's desktop is ready ($desk). The machine's clock is $([Math]::Abs($off)) s $(if ($off -lt 0) { 'behind' } else { 'ahead of' }) this PC's (time zones aside)."
    if ([Math]::Abs($off) -gt 120) {
        # A restored snapshot wakes with the clock of the day it was taken;
        # sign-ins and secure connections fail on a wrong clock.
        Say 'Waiting for the machine to take the time from this PC'
        $until = (Get-Date).AddSeconds(180)
        do { Start-Sleep -Seconds 5; $off = [int]((Invoke-Command -Session $script:Session -ScriptBlock { [DateTime]::UtcNow }) - [DateTime]::UtcNow).TotalSeconds } while ([Math]::Abs($off) -gt 120 -and (Get-Date) -lt $until)
        if ([Math]::Abs($off) -gt 120) { throw "the machine's clock stays $off s off this PC's; is Time Synchronization on for the machine (Hyper-V settings, Integration Services)?" }
    }
    # After a restore the machine's clock has jumped back to the snapshot's
    # time and forward again, every two minutes, for six minutes (round of
    # 10 Dec, D-063). Nothing starts until it has kept within 60 s of this
    # PC's for 150 s running (at most 10 minutes).
    $steadySince = Get-Date; $jumps = 0; $giveUp = (Get-Date).AddMinutes(10)
    while (((Get-Date) - $steadySince).TotalSeconds -lt 150 -and (Get-Date) -lt $giveUp) {
        Start-Sleep -Seconds 5
        $off = [int]((Invoke-Command -Session $script:Session -ScriptBlock { [DateTime]::UtcNow }) - [DateTime]::UtcNow).TotalSeconds
        if ([Math]::Abs($off) -gt 60) { $jumps++; $steadySince = Get-Date }
    }
    if ($jumps) { Say "The machine's clock was off by more than a minute $jumps time(s) after the restore; it has kept time for $([int]((Get-Date) - $steadySince).TotalSeconds) s now." }
    else { Say "The machine's clock kept time for 150 s." }

    # A new network address, then the clouds, before anything is put into
    # the machine (D-109): the round of 26 Dec ran without the internet.
    if ($Snapshot) {
        $network = Join-Path $PSScriptRoot 'guest-network.ps1'
        $newAddress = { Invoke-Command -Session $script:Session -FilePath $network -ArgumentList 'Address' }
        if ($SkipDrives -and -not ($UpgradeCheck -or $RecordTestAccounts -or $MarkThrowawayAccounts -or $CloudCheckOnly -or $DrimeTrial)) {
            try { Say "$(& $newAddress)" } catch { Say "No new network address: $($_.Exception.Message)" }
            Say 'This run uses no cloud (-SkipDrives): the clouds are not looked at.'
        } else {
            Confirm-CloudsReached -NewAddress $newAddress -Look { Invoke-Command -Session $script:Session -FilePath $network -ArgumentList 'Clouds' } -Say { param($t) Say $t }
        }
    }

    # Windows Update restarted the machine in the middle of the round of
    # 12 Dec, 1.5 hours in (MoUsoCoreWorker, "Service pack (Planned)"),
    # taking the desktop session, Arborclone and the kit with it. For the
    # round: updates paused for a day, no automatic restart while tester
    # is signed in, and active hours around now. The session is tester's
    # with administrator rights; the snapshot restored next undoes it.
    $wu = Invoke-Command -Session $script:Session -ScriptBlock {
        $ux = 'HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings'
        $au = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'
        foreach ($k in @($ux, $au)) { if (-not (Test-Path $k)) { [void](New-Item -Path $k -Force) } }
        $from = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ'); $to = [DateTime]::UtcNow.AddDays(1).ToString('yyyy-MM-ddTHH:mm:ssZ')
        foreach ($n in 'PauseUpdatesStartTime', 'PauseFeatureUpdatesStartTime', 'PauseQualityUpdatesStartTime') { Set-ItemProperty -Path $ux -Name $n -Value $from -Type String }
        foreach ($n in 'PauseUpdatesExpiryTime', 'PauseFeatureUpdatesEndTime', 'PauseQualityUpdatesEndTime') { Set-ItemProperty -Path $ux -Name $n -Value $to -Type String }
        $h = (Get-Date).Hour
        Set-ItemProperty -Path $ux -Name ActiveHoursStart -Value (($h + 23) % 24) -Type DWord
        Set-ItemProperty -Path $ux -Name ActiveHoursEnd -Value (($h + 17) % 24) -Type DWord
        Set-ItemProperty -Path $au -Name NoAutoRebootWithLoggedOnUsers -Value 1 -Type DWord
        $pending = Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired'
        @{ to = $to; pending = $pending }
    }
    Say "Windows Update held for the round: paused until $($wu.to), no automatic restart while tester is signed in$(if ($wu.pending) { '; NOTE: a restart for updates was already pending in the snapshot' })."

    # The kit: this folder, as the release workflow packs it.
    $commit = ''
    try { $commit = (& git -C $repo rev-parse --short=12 HEAD 2>$null) } catch { }
    $dirty = ''
    try { if (& git -C $repo status --porcelain -- scripts docs/RETEST_MANUAL.md 2>$null) { $dirty = ', with changes not committed' } } catch { }
    $kitLocal = Join-Path $outDir 'kit'
    [void](New-Item -ItemType Directory -Path $kitLocal -Force)
    Copy-Item -Path (Join-Path $PSScriptRoot '*') -Destination $kitLocal -Recurse
    Copy-Item -LiteralPath (Join-Path $repo 'scripts\installer-gui.ps1') -Destination $kitLocal
    Copy-Item -LiteralPath (Join-Path $repo 'docs\RETEST_MANUAL.md') -Destination (Join-Path $kitLocal 'MANUAL-CHECKS.md')
    # The tray's drawn pictures, for tray-icon-check.ps1 (D-083).
    [void](New-Item -ItemType Directory -Path (Join-Path $kitLocal 'tray-icons') -Force)
    Copy-Item -Path (Join-Path $repo 'crates\arborclone-app\icons\tray\*.png') -Destination (Join-Path $kitLocal 'tray-icons')
    # The app icon's drawings, for app-icon-check.ps1 (D-085).
    [void](New-Item -ItemType Directory -Path (Join-Path $kitLocal 'app-icons') -Force)
    # Named drawn-<px>.png: Windows search lists files named after the app,
    # with their pictures, beside the app itself.
    Get-ChildItem -Path (Join-Path $repo 'crates\arborclone-app\icons\app') -Filter 'arborclone-app-*.png' | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $kitLocal ('app-icons\' + ($_.Name -replace '^arborclone-app-', 'drawn-'))) }
    [IO.File]::WriteAllText((Join-Path $kitLocal 'VERSION.txt'), "$commit (from this PC's repository$dirty)`n")
    Invoke-Command -Session $script:Session -ArgumentList $guestKit, $guestDir, $guestRun -ScriptBlock {
        param($kit, $dir, $run)
        if (Test-Path -LiteralPath $kit) { Remove-Item -LiteralPath $kit -Recurse -Force }
        foreach ($d in @($kit, $dir, "$dir\in", $run)) { [void](New-Item -ItemType Directory -Force $d) }
    }
    Copy-Item -ToSession $script:Session -Path (Join-Path $kitLocal '*') -Destination $guestKit -Recurse -Force
    Say "Kit copied in: $commit$dirty"

    $guest = "$guestKit\vm-guest.ps1"
    $unsigned = $false
    $guestSetup = $null
    if ($Installer) {
        $Installer = (Resolve-Path -LiteralPath $Installer).Path
        $sig = Get-AuthenticodeSignature -LiteralPath $Installer
        $unsigned = $sig.Status -ne 'Valid'
        # The name the installer check looks for.
        $guestSetup = "$guestDir\in\Arborclone-0.1.0-windows-x64-setup.exe"
        Copy-Item -ToSession $script:Session -Path $Installer -Destination $guestSetup -Force
        Say "Installer copied in: $Installer ($(if ($unsigned) { "not signed: $($sig.Status)" } else { "signed by $($sig.SignerCertificate.Subject)" }))"
    }
    # (The trial's own script does the installing.)
    if ($Installer -and -not $DrimeTrial) {
        [void](Invoke-Step "The tester's rclone file before the install" "& '$guest' -Step person-before; exit `$LASTEXITCODE" 120 'person-before')
        $upgrade = "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\upgrade-check.ps1' -StateFile '$guestDir\upgrade.json' -OutRoot '$guestRun'"
        if ($UpgradeCheck) { [void](Invoke-Step 'Work waiting in the older version, before the upgrade' "$upgrade -Step Before; exit `$LASTEXITCODE" 1500 'upgrade-before') }
        $r = Invoke-Step 'Install' "& '$guest' -Step install -Setup '$guestSetup'; exit `$LASTEXITCODE" 600 'install'
        if ($r.Exit -ne '0') { throw 'the install did not end well; nothing else was run' }
        [void](Invoke-Step 'The sign-ins move (D-090)' "& '$guest' -Step signins; exit `$LASTEXITCODE" 300 'signins')
        if ($UpgradeCheck) { [void](Invoke-Step 'After the upgrade: folder, drives, waiting work' "$upgrade -Step After; exit `$LASTEXITCODE" 3600 'upgrade-after') }
    }
    if ($DrimeTrial) {
        # No other round is running: this one would not have started (above),
        # and a trial on GitHub was waited for.
        $r = Invoke-Step 'Folders that rounds left on Drime' "& '$guest' -Step leftovers -OutRoot '$guestRun'; exit `$LASTEXITCODE" 900 'drime-leftovers'
        if ($r.Exit -ne '0') { throw 'what rounds left on Drime is not cleared (the list is in drime-leftovers); the trial was not run' }
        [void](Invoke-Step $trialStep "& '$guest' -Step trial -Setup '$guestSetup' -OutRoot '$guestRun' -Commit '$(if ($commit) { & git -C $repo rev-parse HEAD })'; exit `$LASTEXITCODE" 5700 'drime-trial')
    }
    if ($RecordTestAccounts) {
        if (-not $Snapshot) { throw '-RecordTestAccounts needs -Snapshot: the snapshot that holds only the test accounts' }
        $r = Invoke-Step 'Record the test accounts (hashes of their email addresses)' "& '$guest' -Step accounts; exit `$LASTEXITCODE" 300 'accounts'
        if ($r.Exit -ne '0') { throw 'the accounts could not be read; nothing was recorded' }
        . (Join-Path $PSScriptRoot 'test-accounts.ps1')
        $rec = Add-TestAccountRecord -Old (Read-TestAccountRecord $TestAccountsPath) -Lines @($r.Lines) -Snapshot $Snapshot
        [IO.File]::WriteAllText($TestAccountsPath, ($rec | ConvertTo-Json -Depth 4))
        Say "Recorded: the snapshot '$Snapshot' and the accounts of $((@($rec.accounts.Keys)) -join ', ') in $TestAccountsPath"
    }
    $guestRecord = $null
    if (Test-Path -LiteralPath $TestAccountsPath) {
        $guestRecord = "$guestDir\test-accounts.json"
        Copy-Item -ToSession $script:Session -Path $TestAccountsPath -Destination $guestRecord -Force
    }
    if ($MarkThrowawayAccounts) {
        $r = Invoke-Step 'Mark the cloud accounts as made for testing' "& '$guest' -Step mark; exit `$LASTEXITCODE" 600 'mark'
        if ($r.Exit -ne '0') { throw 'the accounts could not be marked; nothing else was run' }
    }

    # Only where a round uses the clouds anyway, and before its drives are
    # connected: what an interrupted round left in _retest-manual.
    if (-not $SkipDrives -and -not $DrimeTrial) { [void](Invoke-Step 'Folders _retest-manual left by earlier rounds' "& '$guest' -Step manual-leftovers; exit `$LASTEXITCODE" 900 'manual-leftovers') }

    $modes = if ($SkipDrives) { @() } elseif ($Mode -eq 'Both') { @('WholeCloud', 'Folder') } else { @($Mode) }
    # The large files and the desktop checks: one kind of drives each, by turns.
    $script:Turns = Read-RoundTurns $OutRoot
    $script:TakeTurns = @($modes).Count -gt 1 -and -not ($BothModes -or $Only -or $DesktopOnly -or $Drives)
    $largeModes = if ($script:TakeTurns) { @($script:Turns.LargeFiles) } else { @($modes) }
    $deskModes = if ($script:TakeTurns) { @($script:Turns.Desktop) } else { @($modes) }
    if ($script:TakeTurns) {
        if ($LargeFile) { Say "This round: $($script:PartNames.LargeFiles) on $(Get-ModeName $script:Turns.LargeFiles) only (they take turns; -BothModes runs both)" }
        if (-not $SkipDesktopChecks) { Say "This round: $($script:PartNames.Desktop) on $(Get-ModeName $script:Turns.Desktop) only (they take turns; -BothModes runs both)" }
    } elseif ($BothModes) { Say 'This round: the large files and the desktop checks on both kinds of drives (-BothModes)' }
    $first = $true
    foreach ($m in $modes) {
        $what = if ($m -eq 'WholeCloud') { 'whole-cloud drives' } else { 'one-folder drives on _synclone-test' }
        $r = Invoke-Step "Connect the test drives ($what)" "& '$guest' -Step connect -Mode $m; exit `$LASTEXITCODE" 900 'connect'
        if ($r.Exit -ne '0') { Say '   Not every drive could be connected; the kit runs on those that were.' }

        if ($first -and $guestSetup -and -not $SkipInstallerCheck) {
            $a = "-Setup '$guestSetup' -OutRoot '$guestRun'"
            if ($unsigned) { $a += ' -AllowUnsigned' }
            if ($AlsoUninstall) { $a += ' -AlsoUninstall' }
            [void](Invoke-Step 'Installer check' "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\installer-check.ps1' $a; exit `$LASTEXITCODE" 1800 'installer-check')
        }
        if (-not $SkipRetest) {
            # Run folders an earlier, interrupted round left in the clouds
            # (with their large files): removed first, through the kit's guards.
            $a = '-CleanUpEarlierRuns'
            if ($m -eq 'WholeCloud') { $a += ' -WholeCloud' }
            if ($guestRecord) { $a += " -TestAccounts '$guestRecord'" }
            if ($guestRecord -and $Snapshot) { $a += " -Snapshot '$($Snapshot -replace "'", "''")'" }
            if ($Drives) { $a += " -Drives $(($Drives | ForEach-Object { "'$($_ -replace "'", "''")'" }) -join ',')" }
            [void](Invoke-Step "Clean up what earlier runs left ($what)" "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\retest.ps1' $a; exit `$LASTEXITCODE" 3600 "cleanup-$m")
            $a = "-OutRoot '$guestRun' -TimeoutScale $TimeoutScale"
            if ($m -eq 'WholeCloud') { $a += ' -WholeCloud' }
            if ($guestRecord) { $a += " -TestAccounts '$guestRecord'" }
            if ($guestRecord -and $Snapshot) { $a += " -Snapshot '$($Snapshot -replace "'", "''")'" }
            if ($Drives) { $a += " -Drives $(($Drives | ForEach-Object { "'$($_ -replace "'", "''")'" }) -join ',')" }
            if ($Only) { $a += " -Only $(($Only | ForEach-Object { "'$_'" }) -join ',')" }
            if ($LargeFile -and $largeModes -contains $m) { $a += ' -LargeFile' }
            if (-not $Only -or (($Only -join ',') -split '[,\s]+') -contains '19') { Add-OtherDisk; $a += " -OtherDisk 'T:\'" }
            # Check 16 comes with the large files: who keeps the computer
            # awake, by name, is asked with an administrator's rights.
            if ($a -match ' -LargeFile') { $a += " -AwakeRecord '$(Start-AwakeRecorder)'" }
            try { [void](Invoke-Step "Retest kit ($what)" "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\retest.ps1' $a; exit `$LASTEXITCODE" 14400 "retest-$m") }
            finally { Stop-AwakeRecorder }
        }
        if (-not $SkipDesktopChecks -and $deskModes -contains $m -and (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'desktop-checks.ps1'))) {
            $a = "-OutRoot '$guestRun'"
            if ($m -eq 'WholeCloud') { $a += ' -WholeCloud' }
            if ($DesktopOnly) { $a += " -Only $(($DesktopOnly | ForEach-Object { "'$_'" }) -join ',')" }
            [void](Invoke-Step "Desktop checks ($what)" "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\desktop-checks.ps1' $a; exit `$LASTEXITCODE" 3600 "desktop-$m")
        }
        $first = $false
    }
    if ($TrayPanelCheck) {
        $a = "-OutRoot '$guestRun'"
        if ($TrayPanelScales) { $a += " -Scales $($TrayPanelScales -join ',')" }
        if ($TrayPanelDarkPictures) { $a += ' -DarkPictures' }
        [void](Invoke-Step 'Tray panel check' "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\tray-panel-check.ps1' $a; exit `$LASTEXITCODE" 1800 'tray-panel')
    }
    if ($TrayIconCheck) {
        $a = "-OutRoot '$guestRun'"
        if ($guestRecord) { $a += " -TestAccounts '$guestRecord'" }
        if ($guestRecord -and $Snapshot) { $a += " -Snapshot '$($Snapshot -replace "'", "''")'" }
        if ($TrayIconScales) { $a += " -Scales $($TrayIconScales -join ',')" }
        [void](Invoke-Step 'Tray icon check' "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\tray-icon-check.ps1' $a; exit `$LASTEXITCODE" 3600 'tray-icons')
    }
    if ($AppIconCheck) {
        $a = "-OutRoot '$guestRun'"
        if ($guestSetup) { $a += " -Setup '$guestSetup'" }
        if ($AppIconScales) { $a += " -Scales $($AppIconScales -join ',')" }
        [void](Invoke-Step 'App icon check' "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\app-icon-check.ps1' $a; exit `$LASTEXITCODE" 3600 'app-icon')
    }
    if ($MissingFolderCheck) {
        Add-OtherDisk
        $a = "-OutRoot '$guestRun'"
        if ($guestRecord) { $a += " -TestAccounts '$guestRecord'" }
        if ($guestRecord -and $Snapshot) { $a += " -Snapshot '$($Snapshot -replace "'", "''")'" }
        [void](Invoke-Step 'Missing-folder check' "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\missing-folder-check.ps1' $a; exit `$LASTEXITCODE" 3600 'missing-folder')
    }
    if (-not $UninstallSetup -and -not $DrimeTrial) { [void](Invoke-Step 'State at the end' "& '$guest' -Step state" 200 'state') }
    if ($Installer -and -not $DrimeTrial) {
        [void](Invoke-Step "The tester's rclone folder at the end (D-090)" "& '$guest' -Step signins-end; exit `$LASTEXITCODE" 120 'signins-end')
        if ($UpgradeCheck) {
            [void](Invoke-Step 'A fresh install' "$upgrade -Step Fresh -Setup '$guestSetup'; exit `$LASTEXITCODE" 3600 'fresh-install')
            # Its files are in run folders at the top of each cloud.
            $a = '-CleanUpEarlierRuns -WholeCloud'
            if ($guestRecord) { $a += " -TestAccounts '$guestRecord'" }
            if ($guestRecord -and $Snapshot) { $a += " -Snapshot '$($Snapshot -replace "'", "''")'" }
            [void](Invoke-Step 'Clean up after the fresh install' "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$guestKit\retest.ps1' $a; exit `$LASTEXITCODE" 3600 'cleanup-fresh')
        }
    }
    if ($UninstallCheck) {
        Add-OtherDisk
        $setupThere = $guestSetup
        if ($UninstallSetup) {
            $setupThere = "$guestDir\in\Arborclone-other-setup.exe"
            Copy-Item -ToSession $script:Session -Path (Resolve-Path -LiteralPath $UninstallSetup).Path -Destination $setupThere -Force
            Say "Installer for the uninstall check: $UninstallSetup"
        }
        $check = "$guestKit\uninstall-check.ps1"
        # For everyone in a folder of the machine's own disk: what Windows
        # removes at a restart it removes before the virtual disk is there.
        Invoke-Command -Session $script:Session -ArgumentList $check -ScriptBlock { param($c) & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $c -Part Prepare } | ForEach-Object { Say "    $_" }
        $a = "-Setup '$setupThere' -OutRoot '$guestRun'"
        if ($UninstallOnly) { $a += " -Only $(($UninstallOnly | ForEach-Object { "'$_'" }) -join ',')" }
        [void](Invoke-Step 'Uninstall check, just for me' "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$check' -Part User $a; exit `$LASTEXITCODE" 3600 'uninstall-user')
        [void](Invoke-Step 'Uninstall check, for everyone' "& powershell.exe -NoProfile -ExecutionPolicy Bypass -File '$check' -Part Admin -Disk 'C:\Other disk' $a; exit `$LASTEXITCODE" 3600 'uninstall-admin' -Elevated)
        Say ''
        Say '== The restart after the uninstall check'
        $was = Invoke-Command -Session $script:Session -ScriptBlock { (Get-CimInstance Win32_OperatingSystem).LastBootUpTime }
        try { Invoke-Command -Session $script:Session -ScriptBlock { Restart-Computer -Force } } catch { }
        Remove-PSSession $script:Session -ErrorAction SilentlyContinue
        $clock = [Diagnostics.Stopwatch]::StartNew(); $back = $null
        while (-not $back) {
            if ($clock.Elapsed.TotalSeconds -gt 600) { throw 'the machine did not come back in 600 s after the restart' }
            Start-Sleep -Seconds 5
            try {
                $script:Session = New-GuestSession 60
                $now = Invoke-Command -Session $script:Session -ScriptBlock { (Get-CimInstance Win32_OperatingSystem).LastBootUpTime }
                if ($now -gt $was.AddSeconds(5)) { $back = $now }
            } catch { }
        }
        $code = Invoke-Command -Session $script:Session -ArgumentList $check, $guestRun -ScriptBlock {
            param($c, $out)
            & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $c -Part AfterRestart -OutRoot $out
            "EXIT $LASTEXITCODE"
        }
        $code | ForEach-Object { Say "    $_" }
        $ok = @($code)[-1] -eq 'EXIT 0'
        [void]$script:Steps.Add(@{ Title = 'After the restart'; Exit = $(if ($ok) { '0' } else { '1' }); How = $(if ($ok) { 'done' } else { 'ended with failures' }) })
    }
} catch {
    $failedRun = $true
    Say ''
    Say "STOPPED: $($_.Exception.Message)"
} finally {
    # Whatever was written comes back, also after a stop.
    try {
        if (-not $script:Session -or $script:Session.State -ne 'Opened') { $script:Session = New-GuestSession 60 }
        $there = Invoke-Command -Session $script:Session -ArgumentList $guestRun -ScriptBlock { param($r) if (Test-Path $r) { @(Get-ChildItem -LiteralPath $r -Directory | ForEach-Object Name) } else { @() } }
        foreach ($d in @($there)) { Copy-Item -FromSession $script:Session -Path "$guestRun\$d" -Destination $outDir -Recurse -Force }
    } catch { Say "Could not copy the reports out of the machine: $($_.Exception.Message)" }
    if ($SaveSnapshot -and -not $failedRun) {
        try { Checkpoint-VM -Name $VmName -SnapshotName $SaveSnapshot; Say "Snapshot taken: '$SaveSnapshot'" } catch { Say "Could not take the snapshot: $($_.Exception.Message)" }
    }
    if ($script:Session) { Remove-PSSession $script:Session -ErrorAction SilentlyContinue }
    # The machine runs only for a round: its 8 GB are needed for builds
    # and test runs on this PC (D-057).
    if (-not $LeaveRunning) {
        try { Stop-VM -Name $VmName -Force -ErrorAction Stop; Say 'The machine is shut down.' } catch { Say "Could not shut the machine down: $($_.Exception.Message)" }
    }
}

# The summary: one screen.
$sum = New-Object System.Collections.ArrayList
$script:Counted = $false; $script:Throttled = @()
[void]$sum.Add('')
[void]$sum.Add("SUMMARY  run $stamp, machine '$VmName'$(if ($Snapshot) { ", snapshot '$Snapshot'" })")
$anyFail = $failedRun
$reports = @(Get-ChildItem -LiteralPath $outDir -Recurse -Filter report.txt | Where-Object { $_.FullName -notlike '*\kit\*' } | Sort-Object FullName)
foreach ($rep in $reports) {
    $rows = @(Read-Report $rep.FullName)
    $kind = $rep.Directory.Name -replace '-\d{8}-\d{6}$', '' -replace '^arborclone-', ''
    $build = @([IO.File]::ReadAllLines($rep.FullName) | Where-Object { $_ -match '^Build: ' } | Select-Object -First 1)
    [void]$sum.Add('')
    [void]$sum.Add("$kind  ($($rep.Directory.Name))$(if ($build) { "  $($build[0])" })")
    foreach ($g in @($rows | Group-Object { $_.Drive } | Sort-Object Name)) {
        $c = @{ PASS = 0; FAIL = 0; INCONCLUSIVE = 0; SKIP = 0; 'N/A' = 0 }
        foreach ($x in $g.Group) { $c[$x.Status]++ }
        $name = if ($g.Name) { $g.Name } else { '(no drive)' }
        [void]$sum.Add(("  {0,-28} {1,3} passed  {2,3} failed  {3,3} inconclusive  {4,3} skipped  {5,3} not applicable" -f $name, $c.PASS, $c.FAIL, $c.INCONCLUSIVE, $c.SKIP, $c['N/A']))
        foreach ($x in @($g.Group | Where-Object { $_.Status -eq 'FAIL' })) {
            $anyFail = $true
            $t = "$($x.Id) $($x.Title)".Trim()
            [void]$sum.Add("      FAIL $t")
            if ($x.Reason) { [void]$sum.Add("           $(if ($x.Reason.Length -gt 230) { $x.Reason.Substring(0, 230) + '...' } else { $x.Reason })") }
        }
        foreach ($x in @($g.Group | Where-Object { $_.Status -eq 'INCONCLUSIVE' })) { [void]$sum.Add("      inconclusive: $("$($x.Id) $($x.Title)".Trim())") }
        foreach ($x in @($g.Group | Where-Object { $_.Status -eq 'N/A' })) { [void]$sum.Add("      not applicable: $("$($x.Id) $($x.Title)".Trim())$(if ($x.Reason) { ': ' + $(if ($x.Reason.Length -gt 200) { $x.Reason.Substring(0, 200) + '...' } else { $x.Reason }) })") }
    }
    # Requests to each cloud during that part of the round (D-055).
    foreach ($l in @([IO.File]::ReadAllLines($rep.FullName) | Where-Object { $_ -match '^CALLS  ' })) {
        [void]$sum.Add("  $($l -replace '^CALLS  ', 'requests to ')")
        if ($l -match 'told to slow down (\d+), refused (\d+)') {
            $script:Counted = $true
            $kitSlowed = if ($l -match 'the kit told to slow down (\d+)') { [int]$Matches[1] } else { 0 }
            $null = $l -match 'told to slow down (\d+), refused (\d+)'
            if ([int]$Matches[1] -gt 0 -or [int]$Matches[2] -gt 0 -or $kitSlowed -gt 0) { $script:Throttled += @("$($l -replace '^CALLS  ', '') [$($rep.Directory.Name)]") }
        }
    }
}
if ($script:Counted) {
    [void]$sum.Add('')
    if ($script:Throttled.Count) {
        [void]$sum.Add('A SERVICE ASKED FOR A SLOWER PACE OR REFUSED during this round:')
        foreach ($t in $script:Throttled) { [void]$sum.Add("  $t") }
    } else {
        [void]$sum.Add('No service asked Arborclone or the kit for a slower pace, or refused, during this round (a pause rclone took by itself inside one request is not counted).')
    }
}
if (-not $reports.Count) { [void]$sum.Add('  No report came back.') }
$bad = @($script:Steps | Where-Object { $_.Exit -ne '0' })
if ($bad.Count) {
    [void]$sum.Add('')
    [void]$sum.Add('Steps that did not end with code 0 (a kit ends with 1 when a check failed):')
    foreach ($b in $bad) { [void]$sum.Add("  $($b.Title): $($b.How)"); if ($b.Exit -eq 'TIMEOUT') { $anyFail = $true } }
}
# Whose turn it is next, and the time sheet (D-106). Neither can fail a round.
$turnLines = @(); $sheetLine = $null
try {
    if ($script:TakeTurns -or $BothModes) {
        $ran = Get-PartsRun $outDir
        if ($script:TakeTurns) {
            $next = Update-RoundTurns $OutRoot $script:Turns $ran
            foreach ($k in $next.Keys) {
                if (($k -eq 'LargeFiles' -and -not $LargeFile) -or ($k -eq 'Desktop' -and $SkipDesktopChecks)) { continue }
                $turnLines += "Turns: $($script:PartNames[$k]) $(if (@($ran[$k]) -contains $script:Turns[$k]) { 'ran' } else { 'DID NOT RUN TO THE END' }) on $(Get-ModeName $script:Turns[$k]); next round: $(Get-ModeName $next[$k])."
            }
        } else {
            foreach ($k in $script:FirstTurns.Keys) { $turnLines += "Both kinds of drives: $($script:PartNames[$k]) ran to the end on $(if (@($ran[$k]).Count) { @($ran[$k] | ForEach-Object { Get-ModeName $_ }) -join ' and ' } else { 'neither' })." }
        }
    }
} catch { $turnLines += "The turns could not be worked out: $($_.Exception.Message)" }
if ($reports.Count) {
    try {
        $sheet = @(Get-TimeSheetRows $outDir $OutRoot (Join-Path $PSScriptRoot 'caught.csv'))
        [IO.File]::WriteAllLines((Join-Path $outDir 'time-sheet.txt'), [string[]]@(Format-TimeSheet $outDir $sheet $turnLines), (New-Object Text.UTF8Encoding $true))
        $sheetLine = "Longest checks, in minutes: $(@($sheet | Select-Object -First 6 | ForEach-Object { "$($_.Check) $(Format-Minutes $_.Total)" }) -join ', '). All of them, and when each last caught something: time-sheet.txt"
    } catch { $sheetLine = "The time sheet could not be made: $($_.Exception.Message)" }
}
if ($turnLines.Count -or $sheetLine) { [void]$sum.Add(''); foreach ($l in @($turnLines) + @($sheetLine)) { if ($l) { [void]$sum.Add($l) } } }
if ($DrimeTrial) { [void]$sum.Add(''); foreach ($l in @(Get-TrialSummaryLines $outDir)) { [void]$sum.Add($l) } }
[void]$sum.Add('')
$result = Get-RoundResult -Stopped $failedRun -AnyFail $anyFail -CloudCheckOnly ([bool]$CloudCheckOnly) -Reports $reports.Count -DrimeTrial ([bool]$DrimeTrial) -TrialExit "$(@($script:Steps | Where-Object { $_.Title -eq $trialStep } | ForEach-Object { $_.Exit }) | Select-Object -Last 1)"
[void]$sum.Add("RESULT: $($result.Text).  Everything is in $outDir")
foreach ($l in $sum) { Say $l }
[IO.File]::WriteAllLines((Join-Path $outDir 'summary.txt'), [string[]]@($sum), (New-Object Text.UTF8Encoding $true))
# Nothing started to watch this round outlives it (D-082).
foreach ($l in @(Stop-RoundWatchers -RunsRoot $OutRoot)) { Say $l }
exit $(if ($result.Failed) { 1 } else { 0 })
