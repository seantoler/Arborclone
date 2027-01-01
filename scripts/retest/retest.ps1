<#
.SYNOPSIS
  Arborclone's retest kit: does the file work of a retest round in the test
  drives, checks the results itself and writes one report (DECISIONS.md
  D-049).

.DESCRIPTION
  Run it in the test account, as a standard user, in Windows PowerShell 5.1,
  with Arborclone installed and running and the test drives connected by hand
  (each on a cloud folder named _synclone-test):

    powershell -ExecutionPolicy Bypass -File retest.ps1

  What it does, and only this:
  - ordinary file operations inside a per-run subfolder (_retest-<time>) of
    each test drive's folder, and the attributes Explorer's "Always keep on
    this device" and "Free up space" set;
  - reads Arborclone's state through the service's own interface (the one the
    tray and the windows use), and takes only actions a person can take
    from the tray: Refresh, Pause, Resume, Disconnect, connect again, the
    Trash's Restore selected and Delete selected, marking a conflict done,
    and renaming a test drive's folder in the Arborclone folder (and back);
  - lists and changes the cloud side with the rclone that Arborclone ships,
    using the account's existing sign-ins, only inside that subfolder. It
    never reads, prints or copies the sign-ins themselves.

  It never empties the whole Trash and needs no administrator rights. A
  failed check does not stop the run. Output: a folder
  C:\Users\Public\arborclone-retest-<time>\ with report.txt (paste it into a
  chat) and logs.zip (logs and database copies, taken before any cleanup).
  Exit code 0 only if no check failed. A check that ran without a fault
  while the thing it is about did not happen (an upload that was over
  before the file could be renamed, Drime not moving a file's time) is
  reported INCONCLUSIVE and counted on its own, never as passed.

.PARAMETER Drives
  Names of the drives to test. Default: every connected drive whose cloud
  folder is _synclone-test.

.PARAMETER WholeCloud
  Run on drives that hold a whole cloud, for accounts made only for
  testing. A drive is accepted only when the top folder of its cloud holds
  a file named synclone-throwaway-account.txt: the mark that everything in
  that account may be created, changed and deleted. The kit still works
  inside its own _retest-<time> folder (at the top of the cloud), but
  disconnecting, connecting and renaming the drive are about the whole
  cloud. Without this switch, and for every drive without the mark, only
  drives on a folder named _synclone-test are accepted, as before.

.PARAMETER LargeFile
  Also check 12: a large file there and back (sizes per service: Drime and
  Google Drive 4097 MB, OneDrive 1024 MB, -Local 64 MB), with free space
  looked at first, progress, File Explorer's copy dialog, and the hash.

.PARAMETER LargeFileMB
  Check 12 with this size for every drive instead.

.PARAMETER KeepRunFolder
  Leave the run's subfolders (here and in the cloud) for inspection.

.PARAMETER Local
  Prove the kit itself: start a developer build of Arborclone's service on
  two drives backed by rclone's local backend, in a folder of its own, and
  run the same checks there. No cloud account, no real Arborclone folder and
  no real rclone settings are used. Needs -ServiceExe.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File retest.ps1
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File retest.ps1 -Drives Drime_synclone-test -LargeFile
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\retest\retest.ps1 -Local -ServiceExe target\debug\arborclonectl.exe
#>
[CmdletBinding()]
param(
    [string[]]$Drives,
    [int]$LargeFileMB = 0,
    [switch]$LargeFile,
    [switch]$KeepRunFolder,
    # Make (or remove) the folder _retest-manual in each test drive, with the
    # files the manual checks start from, each showing the icon its step needs.
    [switch]$PrepareManual,
    [switch]$RemoveManual,
    # Remove the run folders an earlier run left behind (it was stopped
    # before its cleanup: the machine restarted under it), as that run's
    # own cleanup would have, through the same guards. No checks are run.
    [switch]$CleanUpEarlierRuns,
    # How long the Drime check waits after its rename before it looks.
    [int]$DrimeWaitMinutes = 4,
    # Where the report folder is made.
    [string]$OutRoot,
    # Every timeout is multiplied by this (a slow connection: 2).
    [double]$TimeoutScale = 1,
    [switch]$Local,
    # -Local: a developer build of the service (arborclonectl.exe or Arborclone.exe).
    [string]$ServiceExe,
    # -Local: the rclone to use (default: the repository's pinned copy).
    [string]$Rclone,
    # -Local: where the test drives live (default: target\tmp of the repository).
    [string]$LocalBase,
    # -Local, CI only: -ServiceExe is an installed Arborclone.exe (a build
    # for users). Its own data folder and Explorer entry are used.
    [switch]$InstalledCopy,
    # Run only these checks (1 to 8), for working on the kit; the cleanup
    # and the final status check always run.
    [string[]]$Only,
    # Whole-cloud drives of accounts marked as made for testing.
    [switch]$WholeCloud,
    # A pause before each check, and the least time between two of the
    # kit's own questions to one cloud: a round should not look like an
    # attack to the service (D-055). Not used with -Local.
    [int]$PauseBetweenChecksSec = 3,
    [int]$CloudQuestionEveryMs = 2000,
    # The record of the test accounts and the snapshot the test machine
    # was restored from (vm-run.ps1 passes both). Without them, or when
    # they do not match the signed-in account, no service's own trash is
    # ever emptied (test-accounts.ps1, D-064).
    [string]$TestAccounts,
    [string]$Snapshot,
    # Check 19: the top of a second disk (vm-run.ps1 makes one inside the
    # test machine). Without it, and without -Local, only the move on the
    # same disk is checked.
    [string]$OtherDisk,
    # Check 16: the file of the recorder that vm-run.ps1 started with an
    # administrator's rights (awake-recorder.ps1). With it, the check asks by
    # name who keeps the computer awake; without it, only whether anything does.
    [string]$AwakeRecord,
    # Check 2e: the size of the file renamed while it uploads. 0: 96 MB with
    # -Local, 16 MB otherwise. The Drime trial gives 96 (D-110).
    [int]$RenameUploadMB = 0,
    # A line of JSON for each finished check, as it finishes, and the counts
    # of requests, for drime-trial.ps1 (D-110). It holds what report.txt
    # holds, so it is not for anyone else either.
    [string]$ResultsFile
)

$ErrorActionPreference = 'Stop'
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
# Which kit this is: the commit it was packed from, when it came from a
# build (VERSION.txt beside it); otherwise it is run from the repository.
$script:KitVersion = 'from the repository'
$versionFile = Join-Path $PSScriptRoot 'VERSION.txt'
if (Test-Path -LiteralPath $versionFile) { $script:KitVersion = (Get-Content -LiteralPath $versionFile -TotalCount 1).Trim() }
# At the top of a cloud, this file says the account was made for testing.
$script:ThrowawayMark = 'synclone-throwaway-account.txt'
$script:Stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
$script:RunName = if ($PrepareManual -or $RemoveManual) { '_retest-manual' } else { "_retest-$($script:Stamp)" }
# The name of a run's folder: what -CleanUpEarlierRuns may remove, and only
# that; also the folder the OneDrive-app benchmark of 12 Dec wrote at the
# top of the test OneDrive (D-069), removed by a whole-cloud run.
$script:RunNamePattern = '^(_retest-\d{8}-\d{6}|_arborclone-benchmark)$'
$script:Started = Get-Now
$script:Results = New-Object System.Collections.ArrayList
$script:StatusLog = New-Object System.Collections.ArrayList
$script:LastStatusAt = [datetime]::MinValue
$script:Paused = @{}
$script:Disconnected = @{}
$script:Renamed = @{}
$script:Notes = New-Object System.Collections.ArrayList
# Drives check 12 wrote its large file on, passed or failed: the cleanup
# empties their service's trash of it (through the guard).
$script:LargeWritten = New-Object System.Collections.ArrayList
$script:Scale = [Math]::Max(0.2, $TimeoutScale)
# Split here too: through powershell -File (the runner, Bash) the list
# arrives as one text, '11,12,9', and nothing matched it (10 Dec).
$script:Only = @(@($Only) | ForEach-Object { "$_" -split '[,\s]+' } | Where-Object { $_ })
if (-not $script:Only.Count) { $script:Only = $null }
$script:LocalMode = [bool]$Local
$script:RcloneConfigArgs = @()
$script:LocalService = $null
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
# -Local starts a service of its own, under names of its own.
if (-not $Local -or $InstalledCopy) { Assert-TestMachine }
. (Join-Path $PSScriptRoot 'test-accounts.ps1')
. (Join-Path $PSScriptRoot 'kit-helpers.ps1')
$script:TestAccountRecord = Read-TestAccountRecord $TestAccounts

# The service's calls this kit makes: reading, and what the tray and its
# windows let a person do. Nothing else is ever sent.
$script:AllowedMethods = @(
    'status', 'drive.list', 'settings.get', 'activity', 'ops', 'attention', 'trash.list', 'conflicts.list',
    'sync', 'drive.pause', 'drive.resume', 'drive.remove', 'drive.connect', 'trash.restore', 'trash.empty',
    'conflicts.resolve', 'cloud.calls', 'drive.remove_preview', 'drive.remove_for_good', 'drive.emptied_ok', 'transfers',
    'unsyncable', 'update.check', 'report.save', 'drive.web_url', 'settings.set', 'drive.bring_in',
    'location.move_check', 'location.move', 'location.move_seen'
)
# Where check 19 may move the Arborclone folder: its own places, and home.
$script:MovePlaces = @()

function Say([string]$text) {
    Write-Host ("[{0}] {1}" -f (Get-Date).ToString('HH:mm:ss'), $text)
}

# ---------------------------------------------------------------------
# The service's interface: JSON-RPC, one object per line, on its pipe.

function Invoke-Rpc {
    param([string]$Method, $Params = @{}, [int]$TimeoutSec = 180, [switch]$Setup)
    if (-not $Setup) {
        if ($script:AllowedMethods -notcontains $Method) { throw "the kit does not call '$Method'" }
        # Of the settings, only Keep this computer awake (check 16) and
        # Detailed logging (check 14), each put back as it was afterwards.
        if ($Method -eq 'settings.set') {
            $keys = @($Params.Keys)
            if ($keys.Count -ne 1 -or @('keep_awake', 'detailed_logging') -notcontains $keys[0]) { throw "the kit sets no setting but keep_awake and detailed_logging (asked: $($keys -join ', '))" }
        }
        if ($Method -eq 'trash.empty') {
            # Never the whole Trash: only entries of this run, by ID.
            $ids = @($Params['ids'])
            if ($ids.Count -eq 0) { throw 'the kit never empties the whole Trash' }
            $own = @(Get-OwnTrash | ForEach-Object { [int64]$_.id })
            foreach ($i in $ids) { if ($own -notcontains [int64]$i) { throw "Trash entry $i is not this run's" } }
        }
        if ($Method -eq 'drive.connect' -and -not $Params.ContainsKey('drive_id')) {
            # Or adds back a drive check 11 removed, exactly as it was.
            $back = @($script:Removed | Where-Object { $_.Remote -eq $Params['remote'] -and $_.Root -eq $Params['root_path'] -and $_.Name -eq $Params['name'] })
            if (-not $back.Count) { throw 'the kit only connects a drive again' }
        }
        if ($Method -eq 'drive.remove_for_good') {
            # Only a drive of this run on a folder named _synclone-test, and
            # never one with files not uploaded.
            $d = @($script:AllDrives | Where-Object { $_.Id -eq $Params['drive_id'] })
            if (-not $d.Count) { throw 'the kit removes only a drive of this run' }
            if (-not $script:LocalMode -and -not (@($d[0].CloudFolder -split '/') -contains '_synclone-test')) { throw 'the kit removes only a drive on a folder named _synclone-test' }
            if ($Params['keep_unsynced']) { throw 'the kit never removes a drive with files not uploaded' }
        }
        if ($Method -eq 'drive.remove') {
            $no = Get-DisconnectRefusal $Params $script:Brought
            if ($no) { throw $no }
        }
        if ($Method -eq 'location.move_check' -or $Method -eq 'location.move') {
            $no = Get-MoveRefusal $Params $script:MovePlaces
            if ($no) { throw $no }
        }
        if ($Method -eq 'drive.bring_in') {
            $no = Get-BringInRefusal $Params['names'] $script:Removed
            if ($no) { throw $no }
        }
    }
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', $script:PipeName, [System.IO.Pipes.PipeDirection]::InOut)
    try {
        try { $pipe.Connect(5000) } catch { throw "Arborclone's service does not answer (is Arborclone running?)" }
        $req = @{ jsonrpc = '2.0'; id = 1; method = $Method; params = $Params } | ConvertTo-Json -Compress -Depth 8
        $bytes = [Text.Encoding]::UTF8.GetBytes($req + "`n")
        $pipe.Write($bytes, 0, $bytes.Length)
        $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, (New-Object System.Text.UTF8Encoding($false)))
        $until = (Get-Now).AddSeconds($TimeoutSec * $script:Scale)
        while ($true) {
            $task = $reader.ReadLineAsync()
            $left = [int][Math]::Max(1, ($until - (Get-Now)).TotalMilliseconds)
            if (-not $task.Wait($left)) { throw "Arborclone's service did not answer '$Method' in $([int]($TimeoutSec * $script:Scale)) s" }
            $line = $task.Result
            if ($null -eq $line) { throw "Arborclone's service closed the connection during '$Method'" }
            $msg = $line | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${Method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally {
        $pipe.Dispose()
    }
}

function Get-Status { Invoke-Rpc 'status' }

# The tray's headline, sampled while the kit waits: a check can ask later
# whether it ever said "Attention needed".
function Watch-Status {
    if (((Get-Now) - $script:LastStatusAt).TotalSeconds -lt 2) { return }
    $script:LastStatusAt = Get-Now
    try {
        $s = Get-Status
        $key = "$($s.state)|$($s.failed)|$($s.conflicts)|$($s.unsyncable)|$($s.drives_needing_attention)"
        $last = if ($script:StatusLog.Count) { $script:StatusLog[$script:StatusLog.Count - 1] } else { $null }
        if (-not $last -or $last.Key -ne $key) {
            [void]$script:StatusLog.Add(@{ At = Get-Now; Key = $key; State = "$($s.state)"; Failed = [int]$s.failed; Conflicts = [int]$s.conflicts; Unsyncable = [int]$s.unsyncable; Held = [int]$s.drives_needing_attention })
        }
    } catch { }
}

# Poll until the condition holds; never a fixed sleep.
function Wait-Until {
    param([scriptblock]$__Cond, [int]$TimeoutSec = 90, [string]$What = 'a condition', [scriptblock]$Detail, [int]$EveryMs = 500)
    $__secs = [int]($TimeoutSec * $script:Scale)
    $__deadline = (Get-Now).AddSeconds($__secs)
    while ($true) {
        $__v = & $__Cond
        if ($__v) { return }
        if ((Get-Now) -gt $__deadline) {
            $__more = ''
            if ($Detail) { try { $__more = ' (' + ((& $Detail) -join '; ') + ')' } catch { } }
            throw "timed out after $__secs s waiting for: $What$__more"
        }
        Watch-Status
        Start-Sleep -Milliseconds $EveryMs
    }
}

# "Nothing happens" can only be shown by letting time pass: wait until
# $Seconds have gone by since $Since (less if they already have).
function Wait-Quiet([datetime]$Since, [int]$Seconds) {
    while (((Get-Now) - $Since).TotalSeconds -lt $Seconds) {
        Watch-Status
        Start-Sleep -Milliseconds 500
    }
}

function Assert([bool]$Ok, [string]$Message) { if (-not $Ok) { throw $Message } }

# A check's own "throw" is its reason as written; anything else is a fault
# in the kit or the system, and says where.
function Get-ErrorText($Err) {
    $m = "$($Err.Exception.Message)"
    $own = ($Err.Exception -is [System.Management.Automation.RuntimeException]) -and $Err.Exception.WasThrownFromThrowStatement
    if (-not $own -and $Err.InvocationInfo) { $m += " (kit line $($Err.InvocationInfo.ScriptLineNumber))" }
    return $m
}

# ---------------------------------------------------------------------
# Paths. Everything the kit touches is addressed relative to the run's own
# subfolder, here and in the cloud; nothing outside it can be named.

function Test-RunRel([string]$Rel) {
    if ($null -eq $Rel) { throw 'no path' }
    $parts = @($Rel -split '[\\/]' | Where-Object { $_ -ne '' })
    if ($Rel -match '^[\\/]' -or $Rel -match ':' -or ($parts -contains '..') -or ($parts -contains '.')) {
        throw "the kit refuses the path '$Rel': it must stay inside the run's own folder"
    }
    return ($parts -join '/')
}

# A local path inside the drive's run folder.
function Get-LocalPath($D, [string]$Rel) {
    $r = Test-RunRel $Rel
    if ($r -eq '') { return $D.RunLocal }
    return (Join-Path $D.RunLocal ($r -replace '/', '\'))
}

# The same file as Arborclone names it: relative to the drive.
function Get-DrivePath([string]$Rel) {
    $r = Test-RunRel $Rel
    if ($r -eq '') { return $script:RunName }
    return "$($script:RunName)/$r"
}

# The same file for rclone: inside the run folder of the drive's cloud folder.
function Get-CloudPath($D, [string]$Rel) {
    $r = Test-RunRel $Rel
    $base = "$($D.Remote):"
    if ($D.CloudFolder) { $base += "$($D.CloudFolder)/" }
    $p = $base + $script:RunName
    if ($r -ne '') { $p += "/$r" }
    return $p
}

function Test-InRunLocal([string]$Path) {
    foreach ($d in $script:AllDrives) {
        $root = $d.RunLocal.TrimEnd('\') + '\'
        if (($Path.TrimEnd('\') + '\').StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    return $false
}

# ---------------------------------------------------------------------
# Programs (rclone, attrib): started without a shell, output captured.

function Join-Arguments([string[]]$List) {
    $out = foreach ($a in $List) {
        if ($a -match '^[A-Za-z0-9_\-\.:/\\=,+@]+$') { $a }
        else { '"' + (($a -replace '(\\*)"', '$1$1\"') -replace '(\\+)$', '$1$1') + '"' }
    }
    return ($out -join ' ')
}

function Start-Tool([string]$Exe, [string[]]$Arguments, [int]$TimeoutSec = 300) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = Join-Arguments $Arguments
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $p = New-Object System.Diagnostics.Process
    $p.StartInfo = $psi
    [void]$p.Start()
    $out = $p.StandardOutput.ReadToEndAsync()
    $err = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit([int]($TimeoutSec * 1000 * $script:Scale))) {
        try { $p.Kill() } catch { }
        throw "$(Split-Path $Exe -Leaf) did not finish in $([int]($TimeoutSec * $script:Scale)) s"
    }
    $p.WaitForExit()
    return @{ Code = $p.ExitCode; Out = $out.Result; Err = (Protect-Text $err.Result) }
}

# Whatever a tool printed goes through this before it is kept: nothing that
# looks like a sign-in is ever written down.
function Protect-Text([string]$Text) {
    if (-not $Text) { return '' }
    $t = $Text -replace '(?i)("?(access_token|refresh_token|token|password|pass|client_secret|bearer)"?\s*[:=]\s*)("[^"]*"|\{[^}]*\}|\S+)', '$1<hidden>'
    $t = $t -replace '(?i)(Authorization:\s*)(\S+\s+)?\S+', '$1<hidden>'
    return $t.Trim()
}

function Invoke-Rclone([string[]]$Arguments, [int]$TimeoutSec = 300) {
    $all = @($script:RcloneConfigArgs) + $Arguments + @('--retries', '2', '--low-level-retries', '3', '--contimeout', '20s')
    # The cloud sign-ins this command names ("name:" or "name:folder"):
    # counted for the report, and spaced, so that a wait which asks the
    # cloud again and again does not ask it twice a second.
    $names = @($Arguments | ForEach-Object { if ("$_" -match '^([A-Za-z0-9][A-Za-z0-9 _\-]+):') { $Matches[1] } } | Select-Object -Unique)
    if (-not $script:KitCalls) { $script:KitCalls = @{}; $script:KitLast = @{} }
    foreach ($n in $names) {
        if (-not $script:LocalMode -and $script:KitLast[$n]) {
            $wait = $CloudQuestionEveryMs - ((Get-Now) - $script:KitLast[$n]).TotalMilliseconds
            # Never longer than the spacing itself, whatever the clock did.
            if ($wait -gt 0) { Start-Sleep -Milliseconds ([int][Math]::Min($wait, $CloudQuestionEveryMs)) }
        }
    }
    if (-not $script:KitSlowed) { $script:KitSlowed = @{} }
    # Told to slow down ("429 Too Many Requests", Drime in round
    # 20261209-232213): counted, and asked again after a pause, three
    # times at most. The cloud's answer is not a fault of what is checked.
    $waits = @(15, 30, 60)
    for ($try = 0; ; $try++) {
        foreach ($n in $names) { $script:KitCalls[$n] = 1 + [int]$script:KitCalls[$n]; $script:KitLast[$n] = Get-Now }
        $r = Start-Tool $script:RcloneExe $all $TimeoutSec
        $slowed = $r.Code -ne 0 -and "$($r.Err)" -match '429|Too Many Requests|rateLimitExceeded|userRateLimitExceeded|activityLimitReached'
        if (-not $slowed) { return $r }
        foreach ($n in $names) { $script:KitSlowed[$n] = 1 + [int]$script:KitSlowed[$n] }
        if ($try -ge $waits.Count -or $script:LocalMode) { return $r }
        Say "  $($names -join ', ') asked the kit to slow down; asking again in $($waits[$try]) s"
        Start-Sleep -Seconds $waits[$try]
    }
}

# Requests to each cloud sign-in: Arborclone's own (asked of the service,
# which counts them since it started) and the kit's rclone commands.
function Get-ServiceCalls {
    try { return (Invoke-Rpc 'cloud.calls' @{} 30) } catch { return $null }
}

# Its count begins anew when the service starts again (check 19 stops it, and
# every move restarts it), so it is added up here: what came since the last
# look. Looked at before every check and right before and after each such
# restart; only requests between two such looks can be missing, so it is
# "at least".
function Update-CallTotals {
    $now = Get-ServiceCalls
    if (-not $now) { return }
    # The first look is where the run's own count begins.
    if (-not $script:CallTotals) { $script:CallTotals = @{}; $script:CallLast = @{}; $script:CallRestarts = 0 }
    $anew = $false
    foreach ($n in @($script:AllDrives | ForEach-Object { $_.Remote } | Select-Object -Unique)) {
        $r = Add-CallCount $script:CallTotals[$n] $script:CallLast[$n] $now.$n
        $script:CallTotals[$n] = $r.Total; $script:CallLast[$n] = $r.Last
        if ($r.Restarted) { $anew = $true }
    }
    if ($anew) { $script:CallRestarts++ }
}

function Write-CallsFile {
    if (-not $ResultsFile -or -not $script:CallTotals -or -not $script:KitCalls) { return }
    foreach ($n in @($script:CallTotals.Keys)) {
        $t = $script:CallTotals[$n]
        Write-ResultsLine @{ calls = @{ remote = $n; arborclone = $t.calls; slowed = $t.told_to_slow_down; refused = $t.refused; kit = [int]$script:KitCalls[$n]; kit_slowed = [int]$script:KitSlowed[$n] } }
    }
}

function Write-ResultsLine($Row) {
    if (-not $ResultsFile) { return }
    [IO.File]::AppendAllText($ResultsFile, ($Row | ConvertTo-Json -Compress -Depth 4) + "`n", (New-Object Text.UTF8Encoding $false))
}

function Get-CallLines {
    $out = @()
    Update-CallTotals
    Write-CallsFile
    $names = @($script:AllDrives | ForEach-Object { $_.Remote } | Select-Object -Unique)
    foreach ($n in $names) {
        $kit = [int]$script:KitCalls[$n]
        $kind = "$((@($script:AllDrives | Where-Object { $_.Remote -eq $n }) | Select-Object -First 1).Type)"
        $t = if ($script:CallTotals) { $script:CallTotals[$n] }
        if ($t) {
            $out += "CALLS  $n ($kind): Arborclone $($t.calls), the kit $kit, told to slow down $($t.told_to_slow_down), refused $($t.refused), the kit told to slow down $([int]$script:KitSlowed[$n])$(if ($script:CallRestarts) { " (the service started again $($script:CallRestarts) time(s) during the run; added up)" })"
        } else {
            $out += "CALLS  $n ($kind): Arborclone not counted (a build before the count), the kit $kit, the kit told to slow down $([int]$script:KitSlowed[$n])"
        }
    }
    return $out
}

function Get-LastLine([string]$Text) {
    $l = @($Text -split "`r?`n" | Where-Object { $_.Trim() })
    if ($l.Count) { return $l[$l.Count - 1].Trim() }
    return ''
}

# Files in the cloud under a folder of the run: name (with / inside) to size.
function Get-CloudFiles($D, [string]$Rel = '') {
    $r = Invoke-Rclone @('lsjson', '-R', '--files-only', '--no-mimetype', (Get-CloudPath $D $Rel))
    $map = @{}
    if ($r.Code -eq 3) { return $map }     # no such folder
    if ($r.Code -ne 0) { throw "could not list the cloud folder of $($D.Name): $(Get-LastLine $r.Err)" }
    # Windows PowerShell 5.1 hands a JSON list on as one object when it is
    # piped on; a variable in between makes it a list again.
    $list = $r.Out | ConvertFrom-Json
    foreach ($f in @($list)) {
        if ($f -and $f.Path) { $map["$($f.Path)"] = [int64]$f.Size }
    }
    return $map
}

function Show-Cloud($D, [string]$Rel = '') {
    $m = Get-CloudFiles $D $Rel
    if ($m.Count -eq 0) { return 'the cloud folder is empty' }
    return 'in the cloud: ' + ((@($m.Keys | Sort-Object) | ForEach-Object { "$_ ($($m[$_]))" }) -join ', ')
}

function Get-TempFile {
    $dir = Join-Path $script:OutDir 'tmp'
    if (-not (Test-Path -LiteralPath $dir)) { [void](New-Item -ItemType Directory -Path $dir) }
    return (Join-Path $dir ([Guid]::NewGuid().ToString('N')))
}

# Put content at a path in the cloud, as an edit on the service's side.
function Set-CloudFile($D, [string]$Rel, [byte[]]$Bytes) {
    $tmp = Get-TempFile
    [IO.File]::WriteAllBytes($tmp, $Bytes)
    try {
        # --ignore-times: a service without times or hashes would otherwise
        # take a same-size file for unchanged and send nothing.
        $r = Invoke-Rclone @('copyto', '--ignore-times', $tmp, (Get-CloudPath $D $Rel))
        if ($r.Code -ne 0) { throw "could not change $Rel in the cloud of $($D.Name): $(Get-LastLine $r.Err)" }
    } finally { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
}

function Get-CloudSha($D, [string]$Rel) {
    $tmp = Get-TempFile
    try {
        $r = Invoke-Rclone @('copyto', '--ignore-times', (Get-CloudPath $D $Rel), $tmp)
        if ($r.Code -ne 0) { throw "could not read $Rel from the cloud of $($D.Name): $(Get-LastLine $r.Err)" }
        if (-not (Test-Path -LiteralPath $tmp)) { return (Get-Sha (New-Object byte[] 0)) }
        return (Get-FileHash -LiteralPath $tmp -Algorithm SHA256).Hash
    } finally { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
}

function Remove-CloudFile($D, [string]$Rel) {
    if ((Test-RunRel $Rel) -eq '') { throw 'not a file' }
    $r = Invoke-Rclone @('deletefile', (Get-CloudPath $D $Rel))
    if ($r.Code -ne 0) { throw "could not delete $Rel in the cloud of $($D.Name): $(Get-LastLine $r.Err)" }
}

# ---------------------------------------------------------------------
# Files, as a person's programs make them.

function Get-Sha([byte[]]$Bytes) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return (([BitConverter]::ToString($sha.ComputeHash($Bytes))) -replace '-', '') } finally { $sha.Dispose() }
}

function New-Bytes([int]$Count, [int]$Seed) {
    $b = New-Object byte[] $Count
    (New-Object System.Random($Seed)).NextBytes($b)
    return , $b
}

function Text([string]$s) { return , [Text.Encoding]::UTF8.GetBytes($s) }

function New-RunFolder($D, [string]$Rel) {
    $p = Get-LocalPath $D $Rel
    if (-not (Test-Path -LiteralPath $p)) { [void](New-Item -ItemType Directory -Path $p -Force) }
}

function Write-RunFile($D, [string]$Rel, [byte[]]$Bytes) {
    $p = Get-LocalPath $D $Rel
    $dir = Split-Path $p -Parent
    if (-not (Test-Path -LiteralPath $dir)) { [void](New-Item -ItemType Directory -Path $dir -Force) }
    [IO.File]::WriteAllBytes($p, $Bytes)
}

# New > Text Document: the file exists empty first.
function New-EmptyRunFile($D, [string]$Rel) {
    $p = Get-LocalPath $D $Rel
    $dir = Split-Path $p -Parent
    if (-not (Test-Path -LiteralPath $dir)) { [void](New-Item -ItemType Directory -Path $dir -Force) }
    [IO.File]::Create($p).Dispose()
}

function Rename-RunFile($D, [string]$From, [string]$To) { [IO.File]::Move((Get-LocalPath $D $From), (Get-LocalPath $D $To)) }
function Remove-RunFile($D, [string]$Rel) {
    if ((Test-RunRel $Rel) -eq '') { throw 'not a file' }
    [IO.File]::Delete((Get-LocalPath $D $Rel))
}
function Test-RunFile($D, [string]$Rel) { return [IO.File]::Exists((Get-LocalPath $D $Rel)) }
function Read-RunFile($D, [string]$Rel) { return , [IO.File]::ReadAllBytes((Get-LocalPath $D $Rel)) }
function Get-LocalNames($D, [string]$Rel) {
    $p = Get-LocalPath $D $Rel
    if (-not (Test-Path -LiteralPath $p)) { return @() }
    return @(Get-ChildItem -LiteralPath $p -Force | ForEach-Object { $_.Name } | Sort-Object)
}

# What Explorer's "Free up space" sets, and "Always keep on this device".
function Set-FreeUpSpace($D, [string]$Rel) {
    $r = Start-Tool (Join-Path $env:SystemRoot 'System32\attrib.exe') @('+U', '-P', (Get-LocalPath $D $Rel)) 60
    if ($r.Code -ne 0 -or $r.Out.Trim()) { throw "Free up space on $Rel was refused: $($r.Out.Trim())" }
}

# FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: the content is in the cloud only.
function Test-CloudOnly($D, [string]$Rel) {
    $a = [int][IO.File]::GetAttributes((Get-LocalPath $D $Rel))
    return (($a -band 0x400000) -ne 0)
}

# The status icon Explorer draws (System.StorageProviderState): 1 cloud,
# 2 available on this device, 3 always kept, 4 to 6 sync arrows, 7 error.
function Get-Icon($D, [string]$Rel) {
    $p = Get-LocalPath $D $Rel
    try {
        $sh = New-Object -ComObject Shell.Application
        $item = $sh.NameSpace((Split-Path $p -Parent)).ParseName((Split-Path $p -Leaf))
        $v = $item.ExtendedProperty('System.StorageProviderState')
        if ($null -eq $v -or "$v" -eq '') { return 0 }
        return [int]$v
    } catch { return -1 }
}

function Get-IconName([int]$i) {
    switch ($i) {
        0 { 'no icon' } 1 { 'cloud' } 2 { 'outlined check' } 3 { 'solid check' }
        { $_ -in 4, 5, 6 } { 'sync arrows' } 7 { 'error' } default { "state $i" }
    }
}

function Wait-Icon($D, [string]$Rel, [int[]]$Want, [string]$When) {
    Wait-Until { $Want -contains (Get-Icon $D $Rel) } -TimeoutSec 45 -What "$Rel to show $((@($Want) | ForEach-Object { Get-IconName $_ }) -join ' or ') $When" -Detail { "it shows $(Get-IconName (Get-Icon $D $Rel))" }
}

# ---------------------------------------------------------------------
# Arborclone's own account of what it did.

function Get-ActivityMark {
    $a = @(Invoke-Rpc 'activity' @{ limit = 1 })
    if ($a.Count -and $a[0]) { return [int64]$a[0].id }
    return [int64]0
}

# Recent activity of a drive since a mark; $Rel: one file of the run, or
# with -Under everything below a folder of it.
function Get-Act {
    param($D, [string]$Rel, [string[]]$Kind, [int64]$Mark = 0, [switch]$Under, [switch]$WholeDrive)
    $all = @(Invoke-Rpc 'activity' @{ limit = 1000 })
    $want = if ($WholeDrive) { '' } else { Get-DrivePath $Rel }
    $out = foreach ($a in $all) {
        if (-not $a -or [int64]$a.id -le $Mark -or $a.drive_id -ne $D.Id) { continue }
        if ($Kind -and ($Kind -notcontains "$($a.kind)")) { continue }
        if (-not $WholeDrive) {
            $p = "$($a.path)"
            if ($Under) { if (-not ($p -eq $want -or $p.StartsWith("$want/"))) { continue } }
            elseif ($p -ne $want) { continue }
        }
        $a
    }
    return @($out | Sort-Object { [int64]$_.id })
}

function Get-RunOps($D, [string]$Rel = '', [string[]]$State = @('pending', 'running')) {
    $want = Get-DrivePath $Rel
    return @(@(Invoke-Rpc 'ops') | Where-Object {
            $_ -and $_.drive_id -eq $D.Id -and ($State -contains "$($_.state)") -and ("$($_.path)" -eq $want -or "$($_.path)".StartsWith("$want/"))
        })
}

function Get-OwnTrash($D = $null, [string]$Rel = '') {
    $want = Get-DrivePath $Rel
    $ids = @($script:AllDrives | ForEach-Object { $_.Id })
    return @(@(Invoke-Rpc 'trash.list') | Where-Object {
            $_ -and ($ids -contains $_.drive_id) -and (-not $D -or $_.drive_id -eq $D.Id) -and ("$($_.path)" -eq $want -or "$($_.path)".StartsWith("$want/"))
        })
}

function Get-OwnConflicts($D = $null, [string]$Rel = '') {
    $want = Get-DrivePath $Rel
    $ids = @($script:AllDrives | ForEach-Object { $_.Id })
    return @(@(Invoke-Rpc 'conflicts.list') | Where-Object {
            $_ -and ($ids -contains $_.drive_id) -and (-not $D -or $_.drive_id -eq $D.Id) -and ("$($_.path)" -eq $want -or "$($_.path)".StartsWith("$want/"))
        })
}

function Get-DriveNow($D) {
    return @(@(Invoke-Rpc 'drive.list') | Where-Object { $_.id -eq $D.Id })[0]
}

# Refresh in the drive's tray menu.
function Invoke-Refresh($D) { [void](Invoke-Rpc 'sync' @{ drive_id = $D.Id } 300) }

function Suspend-Drive($D) {
    $script:Paused[$D.Id] = $true
    [void](Invoke-Rpc 'drive.pause' @{ drive_id = $D.Id })
    Assert ([bool](Get-DriveNow $D).paused) "$($D.Name) did not pause"
}

function Resume-Drive($D) {
    [void](Invoke-Rpc 'drive.resume' @{ drive_id = $D.Id })
    $script:Paused.Remove($D.Id)
}

# Wait for an "Uploaded" entry and for the cloud to hold the file.
function Wait-Uploaded {
    param($D, [string]$Rel, [int64]$Size, [int64]$Mark, [int]$TimeoutSec = 120)
    Wait-Until { @(Get-Act $D $Rel 'upload' $Mark).Count -ge 1 } -TimeoutSec $TimeoutSec -What "an ""Uploaded"" entry for $Rel" -Detail { Show-Stuck $D $Rel }
    $folder = Split-Path $Rel -Parent
    $leaf = Split-Path $Rel -Leaf
    Wait-Until { $c = Get-CloudFiles $D $folder; $c.ContainsKey($leaf) -and $c[$leaf] -eq $Size } -TimeoutSec 60 -What "$Rel in the cloud with $Size bytes" -Detail { Show-Cloud $D $folder } -EveryMs 1000
}

# What Arborclone says about a file that is not getting anywhere.
function Show-Stuck($D, [string]$Rel) {
    $out = @()
    foreach ($o in @(Get-RunOps $D $Rel @('pending', 'running', 'failed'))) {
        $out += "step '$($o.kind)' is $($o.state), tried $($o.attempts) time(s)" + $(if ($o.last_error) { ": $($o.last_error)" } else { '' })
    }
    $d = Get-DriveNow $D
    if ($d.paused) { $out += 'the drive is paused' }
    if ($d.attention) { $out += "the drive needs attention: $($d.attention)" }
    if (-not $out.Count) { $out += 'Arborclone has no step waiting for it' }
    return $out
}

# ---------------------------------------------------------------------
# The service's log, for the lines a failure quotes.

# Since the service batch the service writes a file a day
# (daemon-YYYY-MM-DD.log, by this computer's date) and daemon.log only
# holds what it said before that file was open; earlier versions wrote
# everything to daemon.log. So: today's file, else the newest one.
function Get-LogPath {
    $logs = Join-Path $script:StateDir 'logs'
    $today = Join-Path $logs "daemon-$((Get-Date).ToString('yyyy-MM-dd')).log"
    if (Test-Path -LiteralPath $today) { return $today }
    $newest = Get-ChildItem -LiteralPath $logs -Filter 'daemon*.log' -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTimeUtc | Select-Object -Last 1
    if ($newest) { return $newest.FullName }
    return (Join-Path $logs 'daemon.log')
}

function Get-LogLength {
    $p = Get-LogPath
    if (Test-Path -LiteralPath $p) { return (Get-Item -LiteralPath $p).Length }
    return [int64]0
}

function Get-LogLines([int64]$From, [string[]]$Needles, [int]$Max = 12) {
    $p = Get-LogPath
    if (-not (Test-Path -LiteralPath $p)) { return @() }
    $fs = New-Object System.IO.FileStream($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
    try {
        if ($From -gt 0 -and $From -le $fs.Length) { [void]$fs.Seek($From, [IO.SeekOrigin]::Begin) }
        $sr = New-Object System.IO.StreamReader($fs, [Text.Encoding]::UTF8)
        $hits = New-Object System.Collections.ArrayList
        while ($null -ne ($line = $sr.ReadLine())) {
            foreach ($n in $Needles) {
                if ($n -and $line.IndexOf($n, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                    [void]$hits.Add((Protect-Text ($line -replace ([string][char]27 + '\[[0-9;]*m'), '')))
                    break
                }
            }
        }
    } finally { $fs.Dispose() }
    if ($Max -gt 0 -and $hits.Count -gt $Max) { return @($hits[($hits.Count - $Max)..($hits.Count - 1)]) }
    return @($hits)
}

# ---------------------------------------------------------------------
# Results.

function Add-Result {
    param([string]$Id, [string]$Drive, [string]$Status, [double]$Seconds, [string]$Title, [string]$Reason, [string[]]$Context)
    [void]$script:Results.Add(@{ Id = $Id; Drive = $Drive; Status = $Status; Seconds = $Seconds; Title = $Title; Reason = $Reason; Context = @($Context) })
    Write-ResultsLine @{ id = $Id; drive = $Drive; status = $Status; seconds = [Math]::Round($Seconds, 1); title = $Title; reason = $Reason }
    $line = "{0,-4}  {1,-4} {2,-26} {3,6:0.0}s  {4}" -f $Status, $Id, $Drive, $Seconds, $Title
    Say $line
    if ($Status -ne 'PASS' -and $Reason) { Write-Host "             $Reason" }
}

function Test-Wanted([string]$Id) {
    if (-not $script:Only) { return $true }
    return ($script:Only -contains $Id) -or ($script:Only -contains ($Id -replace '[a-z]+$', ''))
}

# Lines for a failed check: what Arborclone's Recent activity and log say
# about the files it used.
function Get-FailureContext($D, [int64]$Mark, [int64]$LogFrom, [string]$Folder) {
    $out = @()
    try {
        foreach ($a in @(Get-Act $D $Folder -Mark $Mark -Under) | Select-Object -Last 12) {
            $out += "activity: $($a.line)" + $(if ($a.details) { " [$(($a.details -split "`n")[0])]" } else { '' })
        }
        foreach ($l in @(Get-LogLines $LogFrom @((Get-DrivePath $Folder)) 10)) { $out += "log: $l" }
    } catch { $out += "(could not read Arborclone's activity or log: $($_.Exception.Message))" }
    return $out
}

# One check: every stage runs for every drive (and variant) before the next
# stage starts, so the waits of one drive pass while the other works.
# A service that holds an account, or keeps telling Arborclone or the kit to
# slow down, is not pushed through (owner, 10 Dec): its drives are left
# out of the checks still to come, with the reason, and the other services
# go on. Looked at before every check. Limits, counted since the run began:
# Arborclone held by the service (the drive says "waiting for ..."), refused
# 3 times, told to slow down 30 times, or the kit told to slow down 3 times
# (each of those already waited 15, 30 and 60 s).
function Test-ServiceHolds {
    Update-CallTotals
    Write-CallsFile
    if ($script:LocalMode) { return }
    $waiting = @{}
    try { foreach ($x in @(Invoke-Rpc 'drive.list')) { if ($x -and $x.waiting) { $waiting[[int64]$x.id] = $true } } } catch { }
    foreach ($d in $script:AllDrives) {
        if ($d.Broken) { continue }
        $n = $d.Remote
        $why = $null
        if ($waiting[[int64]$d.Id]) { $why = 'the service is holding the account (Arborclone says it is waiting for it)' }
        elseif ($script:CallTotals -and $script:CallTotals[$n]) {
            # Over the whole run, also across a restart of the service.
            $refused = $script:CallTotals[$n].refused
            $slowed = $script:CallTotals[$n].told_to_slow_down
            if ($refused -ge 3) { $why = "the service refused Arborclone $refused times" }
            elseif ($slowed -ge 30) { $why = "the service told Arborclone to slow down $slowed times" }
        }
        if (-not $why -and [int]$script:KitSlowed[$n] -ge 3) { $why = "the service told the kit to slow down $([int]$script:KitSlowed[$n]) times" }
        if ($why) {
            $d.Broken = "stopped for this service: $why"
            Say "  $($d.Name): $($d.Broken); the other services go on"
            [void]$script:Notes.Add("$($d.Name): the checks after this point were not run, $why.")
        }
    }
}

function Invoke-Check {
    param(
        [string]$Id, [string]$Title, [object[]]$Variants, [scriptblock[]]$Stages,
        [string]$OnlyType, [string]$SkipLocal, [object[]]$On
    )
    if (-not (Test-Wanted $Id)) { return }
    if (-not $script:LocalMode -and $PauseBetweenChecksSec -gt 0) { Start-Sleep -Seconds $PauseBetweenChecksSec }
    Test-ServiceHolds
    if (-not $Variants) { $Variants = @(@{ Key = ''; Name = $Title }) }
    $units = New-Object System.Collections.ArrayList
    $drives = if ($On) { $On } else { $script:AllDrives }
    $logFrom = Get-LogLength
    foreach ($d in $drives) {
        foreach ($v in $Variants) {
            $u = @{ D = $d; V = $v; S = @{ Folder = "c$Id"; Note = '' }; Fail = $null; Skip = $null; T0 = Get-Now; T1 = Get-Now; Mark = [int64]0 }
            if ($script:LocalMode -and $SkipLocal) { $u.Skip = $SkipLocal }
            elseif ($OnlyType -and $d.Type -ne $OnlyType) { $u.Skip = "only for $OnlyType drives" }
            elseif ($d.Broken) { $u.Skip = "not run: $($d.Broken)" }
            [void]$units.Add($u)
        }
    }
    $mark = Get-ActivityMark
    foreach ($u in $units) { $u.Mark = $mark; $u.S.Mark = $mark }
    foreach ($stage in $Stages) {
        foreach ($u in $units) {
            if ($u.Fail -or $u.Skip) { continue }
            try { & $stage $u.D $u.S $u.V }
            catch { $u.Fail = Get-ErrorText $_ }
            $u.T1 = Get-Now
        }
    }
    foreach ($u in $units) {
        $name = if ($u.V.Name) { $u.V.Name } else { $Title }
        $rid = "$Id$($u.V.Key)"
        $secs = ($u.T1 - $u.T0).TotalSeconds
        if ($u.Skip) { Add-Result $rid $u.D.Name 'SKIP' 0 $name $u.Skip }
        elseif ($u.Fail) { Add-Result $rid $u.D.Name 'FAIL' $secs $name $u.Fail (Get-FailureContext $u.D $u.Mark $logFrom $(if ($u.S.Rel) { $u.S.Rel } else { $u.S.Folder })) }
        # The check ran and nothing went wrong, but what it is about did
        # not happen in this run: that proves nothing, and is not a PASS.
        # Cannot be done on this drive, for a reason of its own (N/A).
        elseif ($u.S.NotApplicable) { Add-Result $rid $u.D.Name 'N/A' $secs $name $u.S.NotApplicable }
        elseif ($u.S.Inconclusive) { Add-Result $rid $u.D.Name 'INCONCLUSIVE' $secs $name $u.S.Inconclusive }
        else { Add-Result $rid $u.D.Name 'PASS' $secs $name $u.S.Note }
    }
}

# ---------------------------------------------------------------------
# -Local: a service of its own on two drives backed by rclone's local
# backend. Its folder, settings, pipe and Explorer entry are its own.

function Start-LocalProcess {
    $s = $script:LocalService
    # Through cmd only so that the service's log goes to a file; no window.
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $env:ComSpec
    $psi.Arguments = '/d /s /c ""' + $s.Exe + '" ' + $s.Arg + ' 2>>"' + $s.Log + '""'
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    foreach ($k in $s.Vars.Keys) { $psi.EnvironmentVariables[$k] = "$($s.Vars[$k])" }
    $s.Process = [System.Diagnostics.Process]::Start($psi)
    return $s.Process
}

function Start-LocalService {
    if (-not $ServiceExe) { throw '-Local needs -ServiceExe (a developer build: target\debug\arborclonectl.exe or Arborclone.exe)' }
    $exe = (Resolve-Path -LiteralPath $ServiceExe).Path
    $repo = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
    if ($InstalledCopy -and -not $env:GITHUB_ACTIONS) {
        throw '-InstalledCopy runs only in CI: an installed copy keeps its settings and its Explorer entry in the account''s own places, which a test run on a person''s account must never use.'
    }
    $rc = $Rclone
    if (-not $rc -and $InstalledCopy) { $rc = Join-Path (Split-Path $exe -Parent) 'rclone.exe' }
    if (-not $rc) { $rc = Join-Path $repo 'vendor\rclone\windows-amd64\rclone.exe' }
    if (-not (Test-Path -LiteralPath $rc)) { throw "rclone was not found at $rc (run scripts/fetch-rclone, or give -Rclone)" }
    $script:RcloneExe = (Resolve-Path -LiteralPath $rc).Path
    $baseRoot = $LocalBase
    if (-not $baseRoot) {
        # Windows refuses an Arborclone folder under %TEMP%; the repository's
        # own temp folder is the place.
        if (-not (Test-Path -LiteralPath (Join-Path $repo 'Cargo.toml'))) { throw '-Local outside the repository needs -LocalBase (a folder for the test drives, not under %TEMP%)' }
        $baseRoot = Join-Path $repo 'target\tmp'
    }
    if (-not (Test-Path -LiteralPath $baseRoot)) { [void](New-Item -ItemType Directory -Path $baseRoot -Force) }
    $base = Join-Path (Resolve-Path -LiteralPath $baseRoot).Path "retest-local-$PID"
    if (Test-Path -LiteralPath $base) { throw "$base exists already" }
    $account = "test-$PID-retest"
    $conf = Join-Path $base 'rclone.conf'
    $root = Join-Path $base 'Arborclone'
    $state = if ($InstalledCopy) { Join-Path $env:LOCALAPPDATA 'Arborclone' } else { Join-Path $base 'state' }
    foreach ($p in $base, $state, (Join-Path $state 'logs')) { [void](New-Item -ItemType Directory -Path $p -Force) }
    $other = Join-Path $base 'other disk'
    if (-not $InstalledCopy) { [void](New-Item -ItemType Directory -Path $root, $other -Force) }
    # Each "cloud" is a folder, reached through an rclone alias. The alias
    # points below a folder named _synclone-test, which Arborclone never
    # takes over by itself as a drive (the live-test rule, D-034); the
    # drives are connected below, each on its own _synclone-test folder,
    # as a person does in the wizard.
    $text = ''
    # The third is for check 20 only: it is connected there, and never opened.
    foreach ($n in 'a', 'b', 'c') {
        $cloud = Join-Path $base "_synclone-test\cloud-$n"
        [void](New-Item -ItemType Directory -Path (Join-Path $cloud '_synclone-test') -Force)
        $text += "[retest-$n]`ntype = alias`nremote = $cloud`n`n"
    }
    [IO.File]::WriteAllText($conf, $text, (New-Object System.Text.UTF8Encoding($false)))
    $script:RcloneConfigArgs = @('--config', $conf)
    if ($InstalledCopy) {
        # A distribution build ignores every developer setting; rclone's
        # own RCLONE_CONFIG is the one thing it honours.
        $script:PipeName = Get-PipeName
        $vars = @{ RCLONE_CONFIG = $conf }
    } else {
        $script:PipeName = "arborclone-retest-$PID"
        $vars = @{
            ARBORCLONE_STATE_DIR = $state; ARBORCLONE_SOCKET = "\\.\pipe\$($script:PipeName)"
            ARBORCLONE_RCLONE_CONFIG = $conf; ARBORCLONE_RCLONE = $script:RcloneExe; ARBORCLONE_SYNC_ROOT_ACCOUNT = $account
            RCLONE_CONFIG = $conf
            # A folder on this disk is copied in no time; a limit makes an
            # upload last long enough to be renamed while it runs.
            ARBORCLONE_RCLONE_ARGS = '--bwlimit 3M'
            # For check 19 this folder counts as another disk.
            ARBORCLONE_MOVE_OTHER_DISK = $other
        }
        # Its folder is written down as a chosen one is: a folder given by
        # ARBORCLONE_ROOT is not Arborclone's to move (check 19).
        [IO.File]::WriteAllText((Join-Path $state 'folder.txt'), $root, (New-Object System.Text.UTF8Encoding($false)))
    }
    $arg = if ((Split-Path $exe -Leaf) -like 'arborclonectl*') { 'daemon' } else { '--service' }
    $script:LocalService = @{ Base = $base; BaseRoot = (Resolve-Path -LiteralPath $baseRoot).Path; Account = $account; Exe = $exe; Process = $null; Installed = [bool]$InstalledCopy; Other = $other; Arg = $arg; Vars = $vars; Log = (Join-Path $state 'logs\daemon.log') }
    $proc = Start-LocalProcess
    $script:StateDir = $state
    Say "Local mode: started $(Split-Path $exe -Leaf) (process $($proc.Id)) on $base"
    # The first registration of an Arborclone folder can be refused for a
    # while on some machines ("do not attach the filter"); the service
    # retries, and so does this wait.
    $answers = {
        if ($proc.HasExited) { throw "the service stopped while starting (exit code $($proc.ExitCode)): $((Get-LogLines 0 @('error', 'Error') 4) -join ' | ')" }
        try { [void](Invoke-Rpc 'status'); $true } catch { $false }
    }
    Wait-Until $answers -TimeoutSec 120 -What 'the local service to answer'
    if ($InstalledCopy) {
        # A new install asks first where its folder goes (the wizard's
        # first step); the service then starts again on that folder.
        if ((Invoke-Rpc 'settings.get').first_run) {
            $r = Invoke-Rpc 'location.set' @{ path = $root } 60 -Setup
            if (-not $r.ok) { throw "the Arborclone folder $root was refused: $($r.reason)" }
            $moved = {
                if ($proc.HasExited) { throw "the service stopped while moving to its folder (exit code $($proc.ExitCode))" }
                try { $st = Invoke-Rpc 'settings.get'; (-not $st.first_run) -and ("$($st.sync_root)".TrimEnd('\') -eq $root) } catch { $false }
            }
            Wait-Until $moved -TimeoutSec 120 -What "the service to start again on $root" -Detail { try { "$((Invoke-Rpc 'settings.get').location_error)" } catch { 'it does not answer' } }
        }
        $script:StateDir = "$((Invoke-Rpc 'settings.get').state_dir)"
        # An installed copy keeps its sign-ins in its own rclone file
        # (D-090); RCLONE_CONFIG names the person's own, which it only
        # reads. The two test clouds are brought in from it, as a person
        # does in Settings > Advanced.
        $brought = @(Invoke-Rpc 'drive.bring_in' @{ names = @('retest-a', 'retest-b') } 120 -Setup)
        foreach ($b in $brought) { if ($b.error) { throw "$($b.name) was not brought in: $($b.error)" } }
        # Bringing in makes a drive of the whole cloud, and Arborclone never
        # syncs the same files from two drives: the kit's folder drives
        # below were refused (PR #68's first CI run). As a person who wants
        # one folder does, the whole-cloud drives are disconnected without
        # signing out; the sign-ins stay in Arborclone's own file. Nothing
        # is asked of the cloud.
        foreach ($b in $brought) { [void](Invoke-Rpc 'drive.remove' @{ drive_id = $b.drive.id; forget = $true } 120 -Setup) }
    }
    foreach ($n in 'a', 'b') {
        # What a person does once in the wizard: one folder of a cloud.
        [void](Invoke-Rpc 'drive.connect' @{ remote = "retest-${n}:_synclone-test"; name = "Local-${n}_synclone-test" } -Setup)
    }
}

function Stop-LocalService {
    $s = $script:LocalService
    if (-not $s) { return }
    try { [void](Invoke-Rpc 'shutdown' @{} 20 -Setup) } catch { }
    if ($s.Process -and -not $s.Process.WaitForExit(30000)) {
        try { [void](Start-Tool (Join-Path $env:SystemRoot 'System32\taskkill.exe') @('/PID', "$($s.Process.Id)", '/T', '/F') 30) } catch { }
    }
    if ($s.Installed) {
        # The installed copy's folder is released by its own uninstaller.
        Say "Left for the uninstaller: $($s.Base)"
        return
    }
    # Its Explorer entry goes before its folder does: a folder deleted
    # while registered leaves a record only an administrator can remove.
    try {
        $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $mgr = [Windows.Storage.Provider.StorageProviderSyncRootManager, Windows.Storage.Provider, ContentType = WindowsRuntime]
        $mgr::Unregister("Synclone!$sid!$($s.Account)")
    } catch { Say "The local run's Explorer entry could not be removed: $($_.Exception.Message)" }
    if ($KeepRunFolder) { Say "Kept: $($s.Base)"; return }
    # Only the folder this run made, inside the base it was given.
    if ((Split-Path $s.Base -Leaf) -eq "retest-local-$PID" -and (Split-Path $s.Base -Parent) -eq $s.BaseRoot) {
        for ($i = 0; $i -lt 10 -and (Test-Path -LiteralPath $s.Base); $i++) {
            Remove-Item -LiteralPath $s.Base -Recurse -Force -ErrorAction SilentlyContinue
            if (Test-Path -LiteralPath $s.Base) { Start-Sleep -Milliseconds 500 }
        }
        if (Test-Path -LiteralPath $s.Base) { Say "Could not delete $($s.Base)" }
    }
}

# ---------------------------------------------------------------------
# Start: where Arborclone is, which drives, where the report goes.

function Get-PipeName {
    $user = ($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')
    if (-not $user) { $user = 'user' }
    return "arborclone-$user"
}

function Initialize-Run {
    if ($script:LocalMode) {
        if (-not $OutRoot) {
            $repo = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
            $script:OutRootUsed = Join-Path $repo 'target\retest-reports'
        } else { $script:OutRootUsed = $OutRoot }
    } else {
        $script:OutRootUsed = if ($OutRoot) { $OutRoot } else { Join-Path $env:PUBLIC '' }
    }
    $script:OutRootUsed = $script:OutRootUsed.TrimEnd('\')
    $script:OutDir = Join-Path $script:OutRootUsed "arborclone-retest-$($script:Stamp)"
    [void](New-Item -ItemType Directory -Path $script:OutDir -Force)

    if ($script:LocalMode) {
        Start-LocalService
        $script:ArborcloneExe = $script:LocalService.Exe
    } else {
        $script:PipeName = Get-PipeName
        try { [void](Get-Status) } catch { throw "Arborclone is not running in this account (its service does not answer). Start Arborclone, wait for its icon next to the clock, and run this again." }
        $proc = @(Get-Process -Name Arborclone -ErrorAction SilentlyContinue | Where-Object { $_.Path }) | Select-Object -First 1
        if (-not $proc) { throw 'Arborclone.exe is not running in this account.' }
        $script:ArborcloneExe = $proc.Path
        $script:RcloneExe = Join-Path (Split-Path $proc.Path -Parent) 'rclone.exe'
        if (-not (Test-Path -LiteralPath $script:RcloneExe)) { throw "the rclone that Arborclone ships was not found next to $($proc.Path)" }
        $script:StateDir = "$((Invoke-Rpc 'settings.get').state_dir)"
        # Arborclone keeps its sign-ins in its own rclone file (D-090). The
        # kit's rclone uses a throwaway copy of it, deleted when the run
        # ends: the kit never writes Arborclone's file, nor the person's own
        # (a copy renews its tokens by itself). Before D-090 there is no such
        # file, and the kit's rclone uses rclone's own as before.
        $ours = Join-Path $script:StateDir 'rclone.conf'
        if (Test-Path -LiteralPath $ours) {
            $script:KitConfig = Join-Path ([IO.Path]::GetTempPath()) "arborclone-kit-$PID.conf"
            Copy-Item -LiteralPath $ours -Destination $script:KitConfig -Force
            $script:RcloneConfigArgs = @('--config', $script:KitConfig)
        }
    }

    $all = @(Invoke-Rpc 'drive.list')
    $script:AllDrives = New-Object System.Collections.ArrayList
    $chosen = @()
    if ($Drives) {
        $names = @($Drives | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
        foreach ($n in $names) {
            $d = @($all | Where-Object { $_.name -eq $n })
            if (-not $d.Count) { throw "there is no drive named '$n' (drives: $((@($all | ForEach-Object { $_.name })) -join ', '))" }
            $chosen += $d[0]
        }
    } elseif ($WholeCloud) {
        $chosen = @($all | Where-Object { $_.state -eq 'connected' -and "$($_.cloud_folder)".Trim('/') -eq '' })
    } else {
        $chosen = @($all | Where-Object { $_.state -eq 'connected' -and (@("$($_.cloud_folder)" -split '/') -contains '_synclone-test') })
    }
    if (-not $chosen.Count) {
        $have = (@($all | ForEach-Object { "$($_.name) [$($_.cloud_folder)]" })) -join ', '
        if ($WholeCloud) { throw "no whole-cloud drive found (drives: $have)" }
        throw "no test drive found: connect a drive on a cloud folder named _synclone-test first (drives: $have)"
    }
    foreach ($d in $chosen) {
        # The safety this kit rests on: it works only in drives made on a
        # folder named _synclone-test, never in a whole cloud; unless the
        # whole cloud is an account made for testing and says so itself
        # (-WholeCloud and the mark at the top of the cloud).
        $onTestFolder = @("$($d.cloud_folder)" -split '/') -contains '_synclone-test'
        if (-not $onTestFolder) {
            if (-not $WholeCloud) { throw "'$($d.name)' is not on a cloud folder named _synclone-test (it shows '$($d.cloud_folder)'); the kit does not run there" }
            if ("$($d.cloud_folder)".Trim('/') -ne '') { throw "'$($d.name)' is on the cloud folder '$($d.cloud_folder)': neither a whole cloud nor a folder named _synclone-test; the kit does not run there" }
            $mark = Invoke-Rclone @('lsf', '--files-only', '--max-depth', '1', '--include', "/$($script:ThrowawayMark)", "$($d.remote):") 120
            if ($mark.Code -ne 0) {
                # Not looked at, so not worked in: the drive is left out,
                # with a failure of its own, and the others go on (a cloud
                # that withdrew its sign-in stopped a whole round, 10 Dec).
                Add-Result '-' "$($d.name)" 'FAIL' 0 'This cloud could not be read, so the drive is left out of the run' "could not look for the mark of a test account: $(Get-LastLine $mark.Err)"
                continue
            }
            if (@($mark.Out -split "`r?`n" | Where-Object { $_.Trim() -eq $script:ThrowawayMark }).Count -ne 1) {
                throw "'$($d.name)' is a whole cloud without the file '$($script:ThrowawayMark)' at its top: it is not marked as an account made for testing, and the kit does not run there"
            }
        }
        if ($d.state -ne 'connected') { throw "'$($d.name)' is disconnected; connect it again first" }
        if ($d.paused) { throw "'$($d.name)' is paused; resume it first" }
        [void]$script:AllDrives.Add(@{
                Id = [int64]$d.id; Name = "$($d.name)"; Type = "$($d.type)"; Remote = "$($d.remote)"; CloudFolder = "$($d.cloud_folder)".Trim('/')
                Folder = "$($d.folder)"; RunLocal = (Join-Path "$($d.folder)" $script:RunName); Broken = $null; Store = @{}
            })
    }
    if (-not $script:AllDrives.Count) { throw 'none of the drives could be used (see the lines above)' }
}

function Get-BuildLines {
    $out = @()
    $s = Get-Status
    $commit = if ($s.commit) { ", commit $($s.commit)" } else { '' }
    $out += "Build: $($s.app) $($s.version)$commit"
    try {
        $exe = $script:ArborcloneExe
        $hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLower()
        $sig = Get-AuthenticodeSignature -LiteralPath $exe
        $signed = if ($sig.Status -eq 'Valid') { "signed by $($sig.SignerCertificate.Subject)" } else { "not signed ($($sig.Status))" }
        $out += "  $exe"
        $out += "  SHA-256 $hash, built $((Get-Item -LiteralPath $exe).LastWriteTime.ToString('yyyy-MM-dd HH:mm')), $signed"
    } catch { $out += "  (could not read the program file: $($_.Exception.Message))" }
    try {
        $v = Start-Tool $script:RcloneExe @('version') 30
        $out += "  rclone: $((@($v.Out -split "`r?`n"))[0])"
    } catch { }
    $os = [Environment]::OSVersion.Version
    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    $out += "Windows $os, PowerShell $($PSVersionTable.PSVersion), account $env:USERNAME ($(if ($admin) { 'running as administrator' } else { 'standard rights' }))"
    $out += "Arborclone folder: $($s.sync_root)"
    foreach ($d in $script:AllDrives) { $out += "Drive: $($d.Name) ($($d.Type), $(if ($d.CloudFolder) { "cloud folder $($d.CloudFolder)" } else { 'the whole cloud of an account marked as made for testing' }))" }
    return $out
}

# ---------------------------------------------------------------------
# The checks. Numbers follow the retest list.

function Invoke-Preflight {
    $t = Get-Now
    foreach ($d in $script:AllDrives) {
        try {
            $r = Invoke-Rclone @('lsjson', '--max-depth', '1', "$($d.Remote):$($d.CloudFolder)") 120
            if ($r.Code -ne 0) { throw "rclone cannot list its cloud folder with this account's sign-in: $(Get-LastLine $r.Err)" }
            if (-not (Test-Path -LiteralPath $d.Folder)) { throw "its folder $($d.Folder) is not there" }
            [void](New-Item -ItemType Directory -Path $d.RunLocal -Force)
            Add-Result '0' $d.Name 'PASS' ((Get-Now) - $t).TotalSeconds 'Ready: the drive answers here and in the cloud' ''
        } catch {
            $d.Broken = "$($_.Exception.Message)"
            Add-Result '0' $d.Name 'FAIL' ((Get-Now) - $t).TotalSeconds 'Ready: the drive answers here and in the cloud' $d.Broken
        }
    }
    $s = Get-Status
    if ($s.state -eq 'Attention needed') {
        [void]$script:Notes.Add("Before the run Arborclone already said ""Attention needed"" (failed: $($s.failed), conflicts: $($s.conflicts), not synced: $($s.unsyncable)); checks that look at the status are affected.")
    }
    $script:TrashBefore = @(@(Invoke-Rpc 'trash.list') | ForEach-Object { [int64]$_.id })
}

# The file of check 1 that stays empty. Check 14 looks for its name in a
# saved report, so it is no word Arborclone uses: "empty" was found in the
# setting "trash_auto_empty_days" (CI, 21 Dec).
$script:EmptyFile = 'qzx-nothing-written.txt'

# 1. New > Text Document, sync, free, read back.
function Invoke-Check1 {
    $big = New-Bytes (3 * 1024 * 1024 + 517) 11
    $variants = @(
        @{ Key = 'a'; Name = 'New file left empty: synced, freed, read back'; File = $script:EmptyFile; Bytes = (New-Object byte[] 0); Late = $false }
        @{ Key = 'b'; Name = 'New text file, empty then written: freed and read back, bytes identical'; File = 'New Text Document.txt'; Bytes = (Text "A small file made the way New > Text Document does.`r`n"); Late = $false }
        @{ Key = 'c'; Name = 'New file of 3 MB, empty then written: freed and read back, bytes identical'; File = 'three-megabytes.bin'; Bytes = $big; Late = $false }
        @{ Key = 'd'; Name = 'File first synced while empty, then written: freed and read back, bytes identical'; File = 'synced-empty-first.txt'; Bytes = (Text "Written after the empty file had already been synced.`r`n"); Late = $true }
    )
    Invoke-Check -Id '1' -Title 'New files' -Variants $variants -Stages @(
        {
            param($D, $S, $V)
            $S.Rel = "c1/$($V.File)"
            New-EmptyRunFile $D $S.Rel
            if (-not $V.Late -and $V.Bytes.Length) {
                Start-Sleep -Milliseconds 400
                Write-RunFile $D $S.Rel $V.Bytes
            }
        },
        {
            param($D, $S, $V)
            $size = if ($V.Late) { 0 } else { $V.Bytes.Length }
            Wait-Uploaded $D $S.Rel $size $S.Mark 180
            if ($V.Late) {
                $S.Mark2 = Get-ActivityMark
                Write-RunFile $D $S.Rel $V.Bytes
            }
        },
        {
            param($D, $S, $V)
            if ($V.Late) { Wait-Uploaded $D $S.Rel $V.Bytes.Length $S.Mark2 120 }
            Wait-Icon $D $S.Rel @(2, 3) 'after its upload'
            $S.Uploads = @(Get-Act $D $S.Rel 'upload' $S.Mark).Count
            Set-FreeUpSpace $D $S.Rel
        },
        {
            param($D, $S, $V)
            if ($V.Bytes.Length) {
                Wait-Until { Test-CloudOnly $D $S.Rel } -TimeoutSec 60 -What "$($S.Rel) to be cloud-only after Free up space" -Detail { "it shows $(Get-IconName (Get-Icon $D $S.Rel))" }
                Wait-Icon $D $S.Rel @(1) 'after Free up space'
            }
            $S.Mark3 = Get-ActivityMark
            $got = Read-RunFile $D $S.Rel
            $S.ReadAt = Get-Now
            Assert ($got.Length -eq $V.Bytes.Length) "read back $($got.Length) bytes, expected $($V.Bytes.Length)"
            Assert ((Get-Sha $got) -eq (Get-Sha $V.Bytes)) "the bytes read back are not the bytes written ($($got.Length) bytes; zeros: $(@($got | Where-Object { $_ -ne 0 }).Count -eq 0))"
        },
        {
            param($D, $S, $V)
            if ($V.Bytes.Length) {
                Wait-Until { @(Get-Act $D $S.Rel 'download' $S.Mark3).Count -ge 1 } -TimeoutSec 30 -What "a ""Downloaded"" entry for $($S.Rel) after reading it"
            }
            Wait-Quiet $S.ReadAt 12
            $up = @(Get-Act $D $S.Rel 'upload' $S.Mark3)
            Assert ($up.Count -eq 0) "uploaded again after being read back: $(($up | ForEach-Object { $_.line }) -join ' / ')"
            $c = Get-CloudFiles $D 'c1'
            Assert ($c[$V.File] -eq $V.Bytes.Length) "the cloud copy has $($c[$V.File]) bytes, expected $($V.Bytes.Length)"
            $dl = @(Get-Act $D $S.Rel 'download' $S.Mark3).Count
            $S.Note = "$($V.Bytes.Length) bytes; uploads before freeing: $($S.Uploads); after reading back: $dl download, no upload"
        }
    )
}

# 2. Renames and deletes around the first upload.
function Invoke-Check2 {
    $t0 = Get-Now
    # Big enough that its upload takes a while to watch: against a folder
    # on this PC (-Local) a copy is over in a moment, so it is bigger there.
    # A fast line needs the bigger one too (-RenameUploadMB, D-110).
    $bigMB = if ($RenameUploadMB -gt 0) { $RenameUploadMB } elseif ($script:LocalMode) { 96 } else { 16 }
    $big = New-Bytes ($bigMB * 1024 * 1024 + 33) 12
    $variants = @(
        @{ Key = 'a'; Name = 'Renamed before the first upload: one copy, final name only'; Body = (Text 'renamed before its first upload'); FinalName = 'report final.txt' }
        @{ Key = 'b'; Name = 'Deleted before the first upload: nothing in the cloud, nothing in the Trash'; Body = (Text 'deleted before its first upload'); FinalName = $null }
        @{ Key = 'c'; Name = 'Six quick renames of a new file: one copy, final name only'; Body = (Text 'renamed six times quickly'); FinalName = 'quick 6.txt' }
        @{ Key = 'd'; Name = 'Three quick renames of a synced file: one copy, final name only'; Body = (Text 'renamed three times, synced'); FinalName = 'synced 3.txt' }
        @{ Key = 'e'; Name = "Renamed while its upload runs ($bigMB MB): one copy, final name only"; Body = $big; FinalName = 'movie final.bin' }
        @{ Key = 'f'; Name = 'Copied, then the original deleted: one copy under the new name'; Body = (Text 'copied, the original deleted.'); FinalName = 'copy of notes.txt' }
    )
    foreach ($v in $variants) { $v.Final = @{}; if ($v.FinalName) { $v.Final[$v.FinalName] = [int64]$v.Body.Length } }
    Invoke-Check -Id '2' -Title 'Renames and deletes' -Variants $variants -Stages @(
        {
            param($D, $S, $V)
            $S.Folder = "c2/$($V.Key)"
            $f = $S.Folder
            New-RunFolder $D $f
            switch ($V.Key) {
                'a' { Write-RunFile $D "$f/report draft.txt" $V.Body; Start-Sleep -Milliseconds 250; Rename-RunFile $D "$f/report draft.txt" "$f/report final.txt" }
                'b' { Write-RunFile $D "$f/not wanted.txt" $V.Body; Start-Sleep -Milliseconds 250; Remove-RunFile $D "$f/not wanted.txt" }
                'c' {
                    Write-RunFile $D "$f/quick 0.txt" $V.Body
                    for ($i = 1; $i -le 6; $i++) { Start-Sleep -Milliseconds 250; Rename-RunFile $D "$f/quick $($i - 1).txt" "$f/quick $i.txt" }
                }
                'd' { Write-RunFile $D "$f/synced 0.txt" $V.Body }
                'e' { }
                'f' { Write-RunFile $D "$f/notes.txt" $V.Body }
            }
        },
        {
            param($D, $S, $V)
            $f = $S.Folder
            switch ($V.Key) {
                'd' {
                    Wait-Uploaded $D "$f/synced 0.txt" $V.Body.Length $S.Mark
                    Wait-Icon $D "$f/synced 0.txt" @(2, 3) 'after its upload'
                    for ($i = 1; $i -le 3; $i++) { Rename-RunFile $D "$f/synced $($i - 1).txt" "$f/synced $i.txt"; Start-Sleep -Milliseconds 250 }
                }
                'e' {
                    # Written here, not with the other files: in the 8 Dec
                    # run its upload was long over when this stage came
                    # round, and the check passed having shown nothing.
                    # Renamed once Arborclone has been sending it for a
                    # moment (its step runs, past the first look at the
                    # cloud, and no "Uploaded" yet).
                    Write-RunFile $D "$f/movie.bin" $V.Body
                    $S.Wrote = Get-Now
                    $S.SawUpload = $false
                    $need = if ($script:LocalMode) { 120 } else { 400 }
                    $runningSince = $null
                    $until = $S.Wrote.AddSeconds(60 * $script:Scale)
                    while ((Get-Now) -lt $until) {
                        if (@(Get-Act $D "$f/movie.bin" 'upload' $S.Mark).Count) { break }
                        if (@(Get-RunOps $D "$f/movie.bin" @('running')).Count) {
                            if (-not $runningSince) { $runningSince = Get-Now }
                            if (((Get-Now) - $runningSince).TotalMilliseconds -ge $need) { $S.SawUpload = $true; break }
                        } else { $runningSince = $null }
                        Start-Sleep -Milliseconds 20
                    }
                    Rename-RunFile $D "$f/movie.bin" "$f/movie final.bin"
                    # Still not uploaded right after the rename: it was renamed mid-upload.
                    if ($S.SawUpload -and @(Get-Act $D "$f/movie.bin" 'upload' $S.Mark).Count) { $S.SawUpload = $false }
                }
                'f' {
                    Wait-Uploaded $D "$f/notes.txt" $V.Body.Length $S.Mark
                    Copy-Item -LiteralPath (Get-LocalPath $D "$f/notes.txt") -Destination (Get-LocalPath $D "$f/copy of notes.txt")
                    Remove-RunFile $D "$f/notes.txt"
                }
            }
            $S.ActedAt = Get-Now
        },
        {
            param($D, $S, $V)
            $f = $S.Folder
            $want = $V.Final
            $same = {
                $c = Get-CloudFiles $D $f
                if ($c.Count -ne $want.Count) { return $false }
                foreach ($k in $want.Keys) { if (-not $c.ContainsKey($k) -or $c[$k] -ne $want[$k]) { return $false } }
                return $true
            }
            Wait-Until { (& $same) -and (@(Get-RunOps $D $f).Count -eq 0) } -TimeoutSec 240 -What "the cloud to hold exactly: $(if ($want.Count) { (@($want.Keys) -join ', ') } else { 'nothing' })" -Detail { @(Show-Cloud $D $f) + @(Show-Stuck $D $f) } -EveryMs 1000
            $S.SettledAt = Get-Now
        },
        {
            param($D, $S, $V)
            $f = $S.Folder
            # Still so a while later: a second copy under an old name has
            # arrived late before.
            Wait-Quiet $S.SettledAt 15
            $c = Get-CloudFiles $D $f
            $names = @($c.Keys | Sort-Object)
            Assert ($names.Count -eq $V.Final.Count -and -not (@($names | Where-Object { -not $V.Final.ContainsKey($_) }).Count)) "the cloud holds: $(if ($names.Count) { $names -join ', ' } else { 'nothing' }); expected only: $((@($V.Final.Keys)) -join ', ')"
            $here = @(Get-LocalNames $D $f)
            Assert (($here -join '|') -eq ((@($V.Final.Keys | Sort-Object)) -join '|')) "this PC holds: $($here -join ', '); expected only: $((@($V.Final.Keys)) -join ', ')"
            $tr = @(Get-OwnTrash $D $f)
            Assert ($tr.Count -eq 0) "Arborclone's Trash holds: $((@($tr | ForEach-Object { $_.path })) -join ', ')"
            $failed = @(Get-RunOps $D $f @('failed'))
            Assert ($failed.Count -eq 0) "a ""Could not sync"" item: $((@($failed | ForEach-Object { "$($_.kind) $($_.path): $($_.last_error)" })) -join ' / ')"
            $errs = @(Get-Act $D $f -Mark $S.Mark -Under | Where-Object { $_.is_error })
            Assert ($errs.Count -eq 0) "Recent activity has an error: $((@($errs | ForEach-Object { $_.line })) -join ' / ')"
            foreach ($k in $V.Final.Keys) { Wait-Icon $D "$f/$k" @(2, 3) 'at the end' }
            $up = @(Get-Act $D $f 'upload' $S.Mark -Under).Count
            $S.Note = "uploads: $up"
            if ($V.Key -eq 'e') {
                if ($S.SawUpload) { $S.Note += '; renamed while its upload was running: yes' }
                else { $S.Inconclusive = "renamed while its upload was running: NO. The upload was over, or had not started, when the file was renamed, so this run does not show what a rename during an upload does. (The rest held: one copy under the final name, uploads: $up.)" }
            }
        }
    )
    if (-not (Test-Wanted '2')) { return }
    # The tray's headline during all of the above.
    $bad = @($script:StatusLog | Where-Object { $_.At -ge $t0 -and $_.State -eq 'Attention needed' })
    $secs = ((Get-Now) - $t0).TotalSeconds
    if ($bad.Count) {
        $b = $bad[0]
        Add-Result '2g' '(all drives)' 'FAIL' $secs 'The status never said "Attention needed" during the renames' "at $($b.At.ToString('HH:mm:ss')): failed $($b.Failed), conflicts $($b.Conflicts), not synced $($b.Unsyncable), drives on hold $($b.Held)"
    } else {
        Add-Result '2g' '(all drives)' 'PASS' $secs 'The status never said "Attention needed" during the renames' ''
    }
}

# 3. A same-size edit; one save, one upload.
function Invoke-Check3 {
    $variants = @(
        @{ Key = 'a'; Name = 'Same-size edit saved in place: reaches the cloud, one upload'; File = 'same-size.txt'; V1 = (Text "version AAAA of this file`r`n"); V2 = (Text "version BBBB of this file`r`n"); Replace = $false }
        @{ Key = 'b'; Name = 'Edit saved by replacing the file (as Office does): reaches the cloud, one upload'; File = 'replaced-on-save.txt'; V1 = (Text "first version`r`n"); V2 = (Text "second version, saved through a temporary file`r`n"); Replace = $true }
    )
    Invoke-Check -Id '3' -Title 'Edits' -Variants $variants -Stages @(
        { param($D, $S, $V) $S.Rel = "c3/$($V.File)"; Write-RunFile $D $S.Rel $V.V1 },
        {
            param($D, $S, $V)
            Wait-Uploaded $D $S.Rel $V.V1.Length $S.Mark
            Wait-Icon $D $S.Rel @(2, 3) 'after its upload'
            $S.Mark2 = Get-ActivityMark
            if ($V.Replace) {
                $tmp = "c3/~$($V.File).tmp"
                Write-RunFile $D $tmp $V.V2
                [IO.File]::Replace((Get-LocalPath $D $tmp), (Get-LocalPath $D $S.Rel), [NullString]::Value)
            } else {
                Write-RunFile $D $S.Rel $V.V2
            }
        },
        {
            param($D, $S, $V)
            Wait-Uploaded $D $S.Rel $V.V2.Length $S.Mark2
            $S.UploadedAt = Get-Now
            Assert ((Get-CloudSha $D $S.Rel) -eq (Get-Sha $V.V2)) 'the cloud copy does not have the edited content'
        },
        {
            param($D, $S, $V)
            Wait-Quiet $S.UploadedAt 12
            $up = @(Get-Act $D $S.Rel 'upload' $S.Mark2)
            Assert ($up.Count -eq 1) "one save gave $($up.Count) uploads"
            $extra = @((Get-CloudFiles $D 'c3').Keys | Where-Object { $_ -like '*.tmp' })
            Assert ($extra.Count -eq 0) "a temporary file reached the cloud: $($extra -join ', ')"
            Wait-Icon $D $S.Rel @(2, 3) 'at the end'
            $S.Note = "$($V.V1.Length) to $($V.V2.Length) bytes; 1 upload"
        }
    )
}

# 4. A conflict: edited here while paused, changed in the cloud, resumed.
function Invoke-Check4 {
    $v1 = Text "the version both sides start from`r`n"
    $here = Text "edited on this PC while the drive was paused, and longer than before`r`n"
    $there = Text "changed in the cloud`r`n"
    Invoke-Check -Id '4' -Title 'Conflict: the cloud keeps the name, this PC''s edit is in a conflict copy; a deleted copy stays gone' -Stages @(
        { param($D, $S, $V) $S.Folder = 'c4'; $S.Rel = 'c4/both changed.txt'; Write-RunFile $D $S.Rel $v1 },
        {
            param($D, $S, $V)
            Wait-Uploaded $D $S.Rel $v1.Length $S.Mark
            Suspend-Drive $D
            Write-RunFile $D $S.Rel $here
            Set-CloudFile $D $S.Rel $there
            $S.Mark2 = Get-ActivityMark
            Resume-Drive $D
            Invoke-Refresh $D
        },
        {
            param($D, $S, $V)
            $copies = { @(Get-LocalNames $D 'c4' | Where-Object { $_ -like 'both changed (conflict - *).txt' }) }
            Wait-Until { @(& $copies).Count -ge 1 -and @(Get-OwnConflicts $D 'c4').Count -ge 1 } -TimeoutSec 120 -What 'a conflict copy and an entry in Conflicts' -Detail { @("here: $((Get-LocalNames $D 'c4') -join ', ')") + @(Show-Stuck $D $S.Rel) }
            $list = @(& $copies)
            Assert ($list.Count -eq 1) "expected one conflict copy, found: $($list -join ', ')"
            $S.Copy = "c4/$($list[0])"
            Wait-Until { $c = Get-CloudFiles $D 'c4'; $c['both changed.txt'] -eq $there.Length -and $c[$list[0]] -eq $here.Length } -TimeoutSec 120 -What "the cloud to hold its own version under the name and this PC's edit as the copy" -Detail { Show-Cloud $D 'c4' } -EveryMs 1000
            Assert ((Get-CloudSha $D $S.Rel) -eq (Get-Sha $there)) "the cloud's version was overwritten"
            Assert ((Get-Sha (Read-RunFile $D $S.Rel)) -eq (Get-Sha $there)) "the file here does not have the cloud's content"
            Assert ((Get-Sha (Read-RunFile $D $S.Copy)) -eq (Get-Sha $here)) "the conflict copy does not have this PC's edit"
            $n = @(Get-OwnConflicts $D 'c4').Count
            Assert ($n -eq 1) "Conflicts shows $n for this file, expected 1"
            Remove-RunFile $D $S.Copy
            $S.DeletedAt = Get-Now
        },
        {
            param($D, $S, $V)
            Wait-Quiet $S.DeletedAt 12
            Invoke-Refresh $D
            Wait-Quiet $S.DeletedAt 20
            Assert (-not (Test-RunFile $D $S.Copy)) 'the deleted conflict copy came back'
            $n = @(Get-OwnConflicts $D 'c4').Count
            Assert ($n -eq 0) "Conflicts still shows $n after its copy was deleted"
            Assert ((Get-Sha (Read-RunFile $D $S.Rel)) -eq (Get-Sha $there)) "the file no longer has the cloud's content"
            $S.Note = "copy: $(Split-Path $S.Copy -Leaf); Conflicts 1, then 0 after the copy was deleted"
        }
    )
}

# 5. Replaced in the cloud, same size, other content.
function Invoke-Check5 {
    $v1 = Text "same size, content ONE`r`n"
    $v2 = Text "same size, content TWO`r`n"
    Invoke-Check -Id '5' -Title 'Replaced in the cloud with the same size and other content: noticed and downloaded' -Stages @(
        { param($D, $S, $V) $S.Rel = 'c5/replaced there.txt'; Write-RunFile $D $S.Rel $v1 },
        {
            param($D, $S, $V)
            Wait-Uploaded $D $S.Rel $v1.Length $S.Mark
            Wait-Icon $D $S.Rel @(2, 3) 'after its upload'
            $S.Mark2 = Get-ActivityMark
            Set-CloudFile $D $S.Rel $v2
            Invoke-Refresh $D
        },
        {
            param($D, $S, $V)
            # First that Arborclone noticed by itself; only then is it read.
            Wait-Until { @(Get-Act $D $S.Rel 'download' $S.Mark2).Count -ge 1 } -TimeoutSec 120 -What "a ""Downloaded"" entry for $($S.Rel)" -Detail { Show-Stuck $D $S.Rel }
            Assert ((Get-Sha (Read-RunFile $D $S.Rel)) -eq (Get-Sha $v2)) 'the file here still has the old content'
            $up = @(Get-Act $D $S.Rel 'upload' $S.Mark2)
            Assert ($up.Count -eq 0) 'the old content was uploaded over the replacement'
            $S.Note = "$($v2.Length) bytes both times"
        }
    )
}

# 13. Names Windows does not allow (D-071): made in the cloud with ? and *,
# shown here with the look-alikes ？ and ＊, edited, renamed and made here,
# and the cloud names keep the real characters. Two cloud names that would
# have one name here (a?.txt and a？.txt) stay on the "can't sync" list,
# and when one goes from the cloud the other is shown (D-088).
function Invoke-Check13 {
    $q = [string][char]0xFF1F; $st = [string][char]0xFF0A; $bar = [string][char]0xFF5C
    $a = Text "made in the cloud with a question mark`r`n"
    $b = Text "edited on this PC, under its look-alike name`r`n"
    $n = Text "made on this PC with a look-alike`r`n"
    Invoke-Check -Id '13' -Title 'Names Windows does not allow: shown with look-alikes, edited, renamed and made here; the cloud names keep ? * |; two that would be one name here are not synced, and the one left is shown when the other goes' -Stages @(
        {
            param($D, $S, $V)
            $S.Rel = 'c13'
            Set-CloudFile $D 'c13/what?.txt' $a
            Set-CloudFile $D 'c13/star*.txt' $a
            Set-CloudFile $D 'c13/a?.txt' $a
            Set-CloudFile $D "c13/a$q.txt" $a
            Invoke-Refresh $D
        },
        {
            param($D, $S, $V)
            Wait-Until { (Test-Path -LiteralPath (Get-LocalPath $D "c13/what$q.txt")) -and (Test-Path -LiteralPath (Get-LocalPath $D "c13/star$st.txt")) } -TimeoutSec 120 -What "what$q.txt and star$st.txt here" -Detail { "here: $((Get-LocalNames $D 'c13') -join ', ')" }
            $want = @((Get-DrivePath 'c13/a?.txt'), (Get-DrivePath "c13/a$q.txt"))
            Wait-Until { $u = @(@(Invoke-Rpc 'unsyncable') | Where-Object { $_.drive -eq $D.Name -and $want -contains "$($_.path)" }); $u.Count -eq 2 } -TimeoutSec 60 -What 'a?.txt and a?.txt (full width) on the "can''t sync" list' -Detail { @(Invoke-Rpc 'unsyncable') | ForEach-Object { "$($_.drive): $($_.path): $($_.reason)" } }
            $here = @(Get-LocalNames $D 'c13')
            Assert (-not ($here | Where-Object { $_ -like 'a*.txt' })) "a name that would be one of two is shown here: $($here -join ', ')"
            Assert ((Get-Sha (Read-RunFile $D "c13/what$q.txt")) -eq (Get-Sha $a)) "what$q.txt does not open with the cloud's content"
            $S.Mark2 = Get-ActivityMark
            Write-RunFile $D "c13/what$q.txt" $b
            Rename-Item -LiteralPath (Get-LocalPath $D "c13/star$st.txt") -NewName "why$st.txt"
            Write-RunFile $D "c13/new$bar.txt" $n
        },
        {
            param($D, $S, $V)
            Wait-Until { $c = Get-CloudFiles $D 'c13'; $c['what?.txt'] -eq $b.Length -and $c.ContainsKey('why*.txt') -and -not $c.ContainsKey('star*.txt') -and $c['new|.txt'] -eq $n.Length } -TimeoutSec 180 -What 'the edit, the rename and the new file in the cloud under ? * |' -Detail { Show-Cloud $D 'c13' } -EveryMs 2000
            Assert ((Get-CloudSha $D 'c13/what?.txt') -eq (Get-Sha $b)) 'the cloud''s what?.txt does not have the edit'
            $names = @((Get-CloudFiles $D 'c13').Keys | Sort-Object)
            $odd = @($names | Where-Object { $_ -match "[$st$bar]" -or ($_ -match $q -and $_ -ne "a$q.txt") })
            Assert ($odd.Count -eq 0) "a cloud name took a look-alike: $($odd -join ', ')"
            Assert ($names.Count -eq 5) "the cloud folder holds $($names -join ', ')"
            # The other of the pair goes from the cloud: a?.txt is no longer
            # one of two (bug list, 15 Dec; D-088).
            Remove-CloudFile $D "c13/a$q.txt"
            Invoke-Refresh $D
        },
        {
            param($D, $S, $V)
            $want = @((Get-DrivePath 'c13/a?.txt'), (Get-DrivePath "c13/a$q.txt"))
            Wait-Until { Test-Path -LiteralPath (Get-LocalPath $D "c13/a$q.txt") } -TimeoutSec 120 -What "a?.txt here as a$q.txt once the other of the pair is gone" -Detail { "here: $((Get-LocalNames $D 'c13') -join ', '); can't sync: $((@(Invoke-Rpc 'unsyncable') | Where-Object { $want -contains "$($_.path)" } | ForEach-Object { "$($_.drive): $($_.path)" }) -join ', ')" }
            $u = @(@(Invoke-Rpc 'unsyncable') | Where-Object { $_.drive -eq $D.Name -and $want -contains "$($_.path)" })
            Assert ($u.Count -eq 0) "still on the ""can't sync"" list: $(($u | ForEach-Object { $_.path }) -join ', ')"
            Assert ((Get-Sha (Read-RunFile $D "c13/a$q.txt")) -eq (Get-Sha $a)) "a$q.txt does not open with the cloud's a?.txt"
            # A later look at the folder must not take it for a delete made here.
            Invoke-Refresh $D
            Wait-Until { @(Get-RunOps $D 'c13').Count -eq 0 } -TimeoutSec 120 -What 'Arborclone to finish in c13' -Detail { Show-Stuck $D 'c13' }
            $t = @(Get-OwnTrash $D 'c13')
            Assert ($t.Count -eq 0) "put in the Trash: $(($t | ForEach-Object { $_.path }) -join ', ')"
            Assert (Test-Path -LiteralPath (Get-LocalPath $D "c13/a$q.txt")) "a$q.txt went from this PC after a later look"
            $names = @((Get-CloudFiles $D 'c13').Keys | Sort-Object)
            Assert ($names -contains 'a?.txt' -and $names.Count -eq 4) "the cloud folder holds $($names -join ', ')"
            $S.Note = "here: $((Get-LocalNames $D 'c13') -join ', '); in the cloud: $($names -join ', ')"
        }
    )
}

# 6. Drime: nothing is read back after an upload or a rename. Started
# early and looked at last, so the minutes in between are not spent waiting.
function Start-Check6 {
    if (-not (Test-Wanted '6')) { return }
    foreach ($d in $script:AllDrives) {
        $d.Store.C6 = @{ Fail = $null; T0 = Get-Now }
        $c = $d.Store.C6
        if ($d.Broken) { continue }
        try {
            $c.LogFrom = Get-LogLength
            $c.Mark = Get-ActivityMark
            if ($d.Type -eq 'drime' -and -not $script:LocalMode) {
                $c.Bytes = New-Bytes (5 * 1024 * 1024 + 91) 16
                Write-RunFile $d 'c6/picture.bin' $c.Bytes
            }
        } catch { $c.Fail = "$($_.Exception.Message)" }
    }
    foreach ($d in $script:AllDrives) {
        $c = $d.Store.C6
        if ($d.Broken -or $c.Fail -or -not $c.Bytes) { continue }
        try {
            Wait-Uploaded $d 'c6/picture.bin' $c.Bytes.Length $c.Mark 300
            Wait-Icon $d 'c6/picture.bin' @(2, 3) 'after its upload'
            $c.Modified = [IO.File]::GetLastWriteTimeUtc((Get-LocalPath $d 'c6/picture.bin'))
            Rename-RunFile $d 'c6/picture.bin' 'c6/picture renamed.bin'
            $c.RenamedAt = Get-Now
        } catch { $c.Fail = "$($_.Exception.Message)" }
    }
}

function Complete-Check6 {
    if (-not (Test-Wanted '6')) { return }
    $title = 'Drime: an uploaded and renamed file is not downloaded or compared, its time unchanged'
    # 6b is the part that needs Drime to move the file's time by itself
    # (it did on 6 Dec, D-046; not in any round since). When Drime does not,
    # there is nothing for Arborclone to answer: not applicable, with the
    # reason, rather than a permanent INCONCLUSIVE on 6a (owner, 10 Dec).
    $titleB = 'Drime: when Drime moves a renamed file''s time by itself, Arborclone asks Drime for its content''s name and downloads nothing'
    foreach ($d in $script:AllDrives) {
        $c = $d.Store.C6
        if ($script:LocalMode) { foreach ($i in '6a', '6b') { Add-Result $i $d.Name 'SKIP' 0 $(if ($i -eq '6a') { $title } else { $titleB }) 'the local backend does not move a file''s time by itself as Drime does' }; continue }
        if ($d.Type -ne 'drime') { foreach ($i in '6a', '6b') { Add-Result $i $d.Name 'SKIP' 0 $(if ($i -eq '6a') { $title } else { $titleB }) 'only for drime drives' }; continue }
        if ($d.Broken) { foreach ($i in '6a', '6b') { Add-Result $i $d.Name 'SKIP' 0 $(if ($i -eq '6a') { $title } else { $titleB }) "not run: $($d.Broken)" }; continue }
        try {
            if ($c.Fail) { throw $c.Fail }
            $left = [int]($DrimeWaitMinutes * 60 - ((Get-Now) - $c.RenamedAt).TotalSeconds)
            if ($left -gt 0) { Say "Drime: waiting $left s more, so that $DrimeWaitMinutes minutes have passed since the rename" }
            Wait-Quiet $c.RenamedAt ($DrimeWaitMinutes * 60)
            Invoke-Refresh $d
            Wait-Until { @(Get-RunOps $d 'c6').Count -eq 0 } -TimeoutSec 120 -What 'Arborclone to finish with the renamed file' -Detail { Show-Stuck $d 'c6' }
            $cl = Get-CloudFiles $d 'c6'
            Assert ($cl['picture renamed.bin'] -eq $c.Bytes.Length -and -not $cl.ContainsKey('picture.bin')) "the rename did not arrive: $(Show-Cloud $d 'c6')"
            $dl = @(Get-Act $d 'c6' 'download' $c.Mark -Under | Where-Object { "$($_.path)" -like '*picture*' })
            Assert ($dl.Count -eq 0) "downloaded again: $((@($dl | ForEach-Object { $_.line })) -join ' / ')"
            $lines = @(Get-LogLines $c.LogFrom @("$(Get-DrivePath 'c6')/picture") 0)
            $compared = @($lines | Where-Object { $_ -like '*its content was compared with what was synced*' })
            Assert ($compared.Count -eq 0) "its content was read back and compared: $($compared[0])"
            $asked = @($lines | Where-Object { $_ -like '*the service says its content is*' }).Count
            $now = [IO.File]::GetLastWriteTimeUtc((Get-LocalPath $d 'c6/picture renamed.bin'))
            Assert ($now -eq $c.Modified) "its Modified time changed from $($c.Modified.ToString('o')) to $($now.ToString('o'))"
            Wait-Icon $d 'c6/picture renamed.bin' @(2, 3) 'at the end'
            $after = [int]((Get-Now) - $c.RenamedAt).TotalSeconds
            $secs = ((Get-Now) - $c.T0).TotalSeconds
            Add-Result '6a' $d.Name 'PASS' $secs $title "$after s after the rename: no download, nothing read back, Modified unchanged"
            if ($asked -gt 0) {
                Add-Result '6b' $d.Name 'PASS' $secs $titleB "Drime moved the file's time by itself $asked time(s) in the $after s after the rename; Arborclone asked Drime for its content's name, downloaded nothing and read nothing back"
            } else {
                Add-Result '6b' $d.Name 'N/A' $secs $titleB "Drime did not move the file's time in the $after s after the rename (it did on 6 Dec, not in any round since), so there was nothing for Arborclone to answer. The engine's answer to it is covered by the tests of D-046 and D-048 against a stand-in that does move it."
            }
        } catch {
            Add-Result '6a' $d.Name 'FAIL' ((Get-Now) - $c.T0).TotalSeconds $title "$($_.Exception.Message)" (Get-FailureContext $d $c.Mark $c.LogFrom 'c6')
            Add-Result '6b' $d.Name 'SKIP' 0 $titleB 'not looked at: 6a failed'
        }
    }
}

# 12. A large file there and back (D-062): free space looked at first;
# written here with its SHA-256; uploaded (timed, with the percentages
# Arborclone's service reports); freed up; copied back by File Explorer's
# own copy (the copy dialog's remaining-size figure read through UI
# Automation; not in -Local, which never opens windows); the hash
# compared. Sizes per service, and why: Drime and Google Drive 4097 MB,
# past 4 GiB, where 32-bit byte counts wrap (the owner's 3.9 GB audiobook
# is just under it; both accounts have 10 GB or more free); OneDrive
# 1024 MB, as the account has 5 GB in all, both modes run, and deleted
# files count against it until its recycle bin is emptied; -Local 64 MB.
# -LargeFileMB sets one size for all. Off unless -LargeFile is given.
function Get-LargeFileMB($D) {
    if ($LargeFileMB -gt 0) { return $LargeFileMB }
    if ($script:LocalMode) { return 64 }
    switch ($D.Type) { 'onedrive' { return 1024 } default { return 4097 } }
}

# Free bytes in the drive's cloud, or $null where the service does not say.
function Get-CloudFree($D) {
    $r = Invoke-Rclone @('about', '--json', "$($D.Remote):") 120
    if ($r.Code -ne 0) { return $null }
    try { $j = $r.Out | ConvertFrom-Json; if ($null -ne $j.free) { return [int64]$j.free } } catch { }
    return $null
}

# The figures in File Explorer's copy dialog: every text of its window.
function Get-CopyDialogTexts {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $root = [Windows.Automation.AutomationElement]::RootElement
    $cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ClassNameProperty, 'OperationStatusWindow')
    $out = @()
    # It closes by itself when the copy is done, also in the middle of a look
    # (round 20261231-164426): what was read until then counts.
    try {
        foreach ($w in @($root.FindAll([Windows.Automation.TreeScope]::Children, $cond))) {
            # The dialog opens in its short view, which shows only a percentage
            # (the 10 Dec round): "More details" shows the remaining size.
            foreach ($e in @($w.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition))) {
                if ("$($e.Current.Name)".Trim() -ne 'More details') { continue }
                try {
                    $pat = $null
                    if ($e.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$pat)) { $pat.Expand() }
                    elseif ($e.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$pat)) { $pat.Invoke() }
                } catch { }
            }
            foreach ($e in @($w.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition))) {
                $n = "$($e.Current.Name)".Trim()
                if ($n) { $out += $n }
            }
        }
    } catch { if (-not (Test-WindowGone $_)) { throw } }
    return $out
}

# Explorer's "Items remaining" line ("1 (8.00 GB)", in the dialog's
# More details): the count, the size left in bytes, and the text; $null for
# any other text.
function ConvertFrom-ItemsRemaining([string]$Text) {
    if ($Text -notmatch '^\s*(\d+)\s*\(\s*([\d.,]+)\s*([KMGT]?B)\s*\)\s*$') { return $null }
    $n = [double]::Parse(($Matches[2] -replace ',', '.'), [Globalization.CultureInfo]::InvariantCulture)
    $unit = @{ 'B' = 1; 'KB' = 1KB; 'MB' = 1MB; 'GB' = 1GB; 'TB' = 1TB }[$Matches[3].ToUpper()]
    return [pscustomobject]@{ Items = [int]$Matches[1]; Bytes = [int64]($n * $unit); Text = "$($Matches[1]) ($($Matches[2]) $($Matches[3]))" }
}

# Check 12's demand on the copy back (D-069). Explorer's own copy dialog
# cannot be made to move while Arborclone downloads a cloud-only file for it
# (it sits at 0 % until the file is here, then copies in seconds), so what
# is demanded is what can be achieved, and the dialog's readings are kept
# in the report as they were:
# - Arborclone's own progress for the download was shown, rose (a reading
#   strictly between 0 and 100 %), never went back, and reached 100 %;
# - Explorer finished the copy promptly once the download was complete:
#   within $MaxAfter seconds of Arborclone reaching 100 %.
# (The SHA-256 of the copy is compared apart.)
function Assert-CopyBack($Percents, $EndedAt, $CopiedAt, [int]$MaxAfter = 30) {
    $p = @($Percents | Where-Object { $null -ne $_ })
    if ($p.Count -eq 0) { throw "Arborclone showed no progress for the download" }
    $shown = ($p | ForEach-Object { "$_%" }) -join ', '
    for ($i = 1; $i -lt $p.Count; $i++) {
        if ($p[$i] -lt $p[$i - 1]) { throw "Arborclone's progress for the download went backwards: $shown" }
    }
    if (@($p | Where-Object { $_ -gt 100 }).Count) { throw "Arborclone's progress for the download passed 100: $shown" }
    if (@($p | Where-Object { $_ -gt 0 -and $_ -lt 100 }).Count -eq 0) { throw "Arborclone's progress for the download did not rise: $shown (no reading between 0 and 100 %)" }
    if ($p[$p.Count - 1] -ne 100) { throw "Arborclone's progress for the download stopped at $($p[$p.Count - 1])%: $shown" }
    if ($null -eq $EndedAt) { throw "when the download was complete was not seen ($shown)" }
    $after = [double]$CopiedAt - [double]$EndedAt
    if ($after -gt $MaxAfter) {
        throw ("Explorer finished the copy {0:0} s after the download was complete (at {1:0} s, the download at {2:0} s); at most {3} s" -f $after, [double]$CopiedAt, [double]$EndedAt, $MaxAfter)
    }
}

# The percentages Arborclone's service reports for a file now.
function Get-TransferPercent($D, [string]$Name, [string]$Direction) {
    try {
        foreach ($t in @(Invoke-Rpc 'transfers')) {
            if ($t -and "$($t.name)" -eq $Name -and "$($t.direction)" -eq $Direction -and [int64]$t.drive_id -eq $D.Id) { return [int]$t.percent }
        }
    } catch { }
    return $null
}

# Check 16 (SERVICE-BATCH 1.3): Keep this computer awake, during check 12's
# large upload. Two readings, neither needing an administrator: the
# service's own (`keep_awake_held` in status, Windows' record of its
# thread's request) and the system's state from CallNtPowerInformation,
# which shows it unless another program already holds the same request. With
# -AwakeRecord a third one: Windows' own list by name, which another program
# can't hide anything in.
$script:AwakePrograms = @('Arborclone.exe', 'arborclonectl.exe')
function Get-SystemAwake {
    if (-not ('ArborcloneKit.Power' -as [type])) {
        Add-Type -Namespace ArborcloneKit -Name Power -MemberDefinition '[DllImport("powrprof.dll")] public static extern uint CallNtPowerInformation(int level, System.IntPtr inBuf, uint inLen, out uint outBuf, uint outLen);'
    }
    $v = [uint32]0
    [void][ArborcloneKit.Power]::CallNtPowerInformation(16, [IntPtr]::Zero, 0, [ref]$v, 4)
    return (($v -band 1) -ne 0)
}

function Start-AwakeWatch {
    $w = @{ Prev = $false; Others = (Get-SystemAwake); Held = $false; System = $false; Readings = 0; Started = $false; Looks = New-Object System.Collections.ArrayList }
    if ($AwakeRecord) { [IO.File]::WriteAllText("$AwakeRecord.ask", '') }
    try {
        $w.Prev = [bool](Invoke-Rpc 'settings.get').keep_awake
        [void](Invoke-Rpc 'settings.set' @{ keep_awake = $true })
        $w.Started = $true
    } catch { $w.Error = "could not turn the switch on: $($_.Exception.Message)" }
    return $w
}

function Update-AwakeWatch($W) {
    if (-not $W.Started) { return }
    try {
        $W.Readings++
        if ([bool](Invoke-Rpc 'status').keep_awake_held) { $W.Held = $true }
        if (Get-SystemAwake) { $W.System = $true }
        if ($AwakeRecord) { [void]$W.Looks.Add((Read-AwakeRecord $AwakeRecord $script:AwakePrograms ([DateTime]::UtcNow))) }
    } catch { }
}

function Complete-AwakeWatch($D, $W, [double]$UploadSecs) {
    if (-not (Test-Wanted '16')) { Stop-AwakeWatch $W; return }
    $title = 'Keep this computer awake: held while the large upload runs, let go within a minute after'
    $t = Get-Now
    try {
        if ($W.Error) { throw $W.Error }
        Assert $W.Held "the service did not hold the request during the upload ($($W.Readings) readings over $([int]$UploadSecs) s)"
        Assert $W.System "Windows' system state did not show the request during the upload"
        $at = Get-Now
        Wait-Until { -not [bool](Invoke-Rpc 'status').keep_awake_held } -TimeoutSec 60 -What 'the service to let go of the request after the upload'
        $let = [int]((Get-Now) - $at).TotalSeconds
        $sys = if ($AwakeRecord) {
            # Only answers Windows gave after the service let go.
            $from = [DateTime]::UtcNow; $after = New-Object System.Collections.ArrayList
            $until = (Get-Now).AddSeconds(45)
            do {
                Start-Sleep -Seconds 2
                $r = Read-AwakeRecord $AwakeRecord $script:AwakePrograms ([DateTime]::UtcNow)
                if ($r.Status -eq 'NONE' -or $r.At -gt $from) { [void]$after.Add($r) }
            } until (($after.Count -and $after[$after.Count - 1].Status -eq 'FREE') -or (Get-Now) -gt $until)
            $wrong = Get-AwakeVerdict @($W.Looks) @($after)
            Assert (-not $wrong) $wrong
            $n = @($W.Looks | Where-Object { $_.Status -eq 'HELD' }).Count
            "Windows' own list named Arborclone in $n looks during it, and not after$(if (@($after[$after.Count - 1].Names).Count) { " (still in it: $(@($after[$after.Count - 1].Names) -join ', '))" })"
        } elseif ($W.Others) { 'another program held the same request before the check, so the system state cannot show it going' } else {
            Wait-Until { -not (Get-SystemAwake) } -TimeoutSec 10 -What "Windows' system state to show the request gone"
            'the system state too'
        }
        Add-Result '16' $D.Name 'PASS' ((Get-Now) - $t).TotalSeconds $title "held in $($W.Readings) readings; let go $let s after the upload; $sys"
    } catch {
        Add-Result '16' $D.Name 'FAIL' ((Get-Now) - $t).TotalSeconds $title (Get-ErrorText $_)
    } finally { Stop-AwakeWatch $W }
}

function Stop-AwakeWatch($W) {
    if ($AwakeRecord) { Remove-Item -LiteralPath "$AwakeRecord.ask" -Force -ErrorAction SilentlyContinue }
    if ($W.Started) {
        try { [void](Invoke-Rpc 'settings.set' @{ keep_awake = $W.Prev }) } catch { }
        $W.Started = $false
    }
}

function Invoke-Check12 {
    if (-not $LargeFile -and $LargeFileMB -le 0) { return }
    if (-not (Test-Wanted '12')) { return }
    foreach ($d in $script:AllDrives) {
        $mb = Get-LargeFileMB $d
        $size = [int64]$mb * 1024 * 1024
        $title = "A file of $mb MB there and back: upload, free up space, copy back; progress and hash"
        if ($d.Broken) { Add-Result '12' $d.Name 'SKIP' 0 $title "not run: $($d.Broken)"; continue }
        $t0 = Get-Now
        $mark = Get-ActivityMark
        $logFrom = Get-LogLength
        $rel = 'c12/large.bin'
        $back = Join-Path $script:OutDir "large copied back $($d.Id).bin"
        # This drive's own: never the readings of the drive before.
        $readings = $null
        $awake = $null
        try {
            # Free space first: here, the file, its copy back and room to spare.
            $vol = New-Object IO.DriveInfo ([IO.Path]::GetPathRoot($d.Folder))
            $needHere = 2 * $size + 2GB
            if ($vol.AvailableFreeSpace -lt $needHere) {
                Add-Result '12' $d.Name 'N/A' 0 $title ("this PC has {0:0.0} GB free; the check needs {1:0.0} GB" -f ($vol.AvailableFreeSpace / 1GB), ($needHere / 1GB)); continue
            }
            $free = if ($script:LocalMode) { $null } else { Get-CloudFree $d }
            if ($null -ne $free -and $free -lt ($size + 512MB)) {
                Add-Result '12' $d.Name 'N/A' 0 $title ("the cloud has {0:0.0} GB free; the check needs {1:0.0} GB" -f ($free / 1GB), (($size + 512MB) / 1GB)); continue
            }
            $freeText = if ($null -eq $free) { 'the service does not say its free space' } else { "{0:0.0} GB free in the cloud" -f ($free / 1GB) }
            # Written here, hashed as it is written.
            New-RunFolder $d 'c12'
            $p = Get-LocalPath $d $rel
            $sha = [Security.Cryptography.IncrementalHash]::CreateHash([Security.Cryptography.HashAlgorithmName]::SHA256)
            $fs = [IO.File]::Create($p)
            try {
                $rng = New-Object System.Random(12)
                $block = New-Object byte[] (1024 * 1024)
                for ($i = 0; $i -lt $mb; $i++) { $rng.NextBytes($block); $fs.Write($block, 0, $block.Length); $sha.AppendData($block) }
            } finally { $fs.Dispose() }
            $want = ([BitConverter]::ToString($sha.GetHashAndReset())).Replace('-', '')
            # From here the large file exists: whatever happens next, the
            # cleanup also empties the service's trash of it (through the
            # guard), so a failed run leaves no gigabytes behind.
            if (-not $script:LargeWritten.Contains($d)) { [void]$script:LargeWritten.Add($d) }
            $savedAt = Get-Now
            # Uploaded: timed, with what the service says on the way.
            $upSeen = New-Object System.Collections.ArrayList
            $awake = Start-AwakeWatch
            $until = (Get-Now).AddSeconds([Math]::Max(900, $mb * 3) * $script:Scale)
            while (@(Get-Act $d $rel 'upload' $mark).Count -lt 1) {
                if ((Get-Now) -gt $until) { throw "no ""Uploaded"" entry for $rel after $([int]((Get-Now) - $savedAt).TotalSeconds) s" }
                $pc = Get-TransferPercent $d 'large.bin' 'upload'
                if ($null -ne $pc -and ($upSeen.Count -eq 0 -or $upSeen[$upSeen.Count - 1] -ne $pc)) { [void]$upSeen.Add($pc) }
                Update-AwakeWatch $awake
                Start-Sleep -Seconds 2
            }
            $up = @(Get-Act $d $rel 'upload' $mark)[0]
            $upSecs = [Math]::Max(0.1, ([DateTimeOffset]::FromUnixTimeMilliseconds([int64]$up.at).LocalDateTime - $savedAt).TotalSeconds)
            Complete-AwakeWatch $d $awake $upSecs
            Wait-Until { (Get-CloudFiles $d 'c12')['large.bin'] -eq $size } -TimeoutSec 120 -What "$rel in the cloud with $size bytes" -Detail { Show-Cloud $d 'c12' } -EveryMs 2000
            for ($i = 1; $i -lt $upSeen.Count; $i++) { Assert ($upSeen[$i] -ge $upSeen[$i - 1]) "the upload's progress went backwards: $($upSeen -join ', ')" }
            Assert (@($upSeen | Where-Object { $_ -gt 100 }).Count -eq 0) "the upload's progress passed 100: $($upSeen -join ', ')"
            # Freed up, then copied back.
            Wait-Icon $d $rel @(2, 3) 'after its upload'
            Set-FreeUpSpace $d $rel
            Wait-Until { Test-CloudOnly $d $rel } -TimeoutSec 120 -What 'the file to be cloud-only after Free up space'
            Remove-Item -LiteralPath $back -Force -ErrorAction SilentlyContinue
            $downSeen = New-Object System.Collections.ArrayList
            $dialog = New-Object System.Collections.ArrayList
            # Explorer's "Items remaining" line, e.g. "1 (8.00 GB)": the
            # number of items, then the size still to copy. Each reading
            # that differs from the one before, with the seconds since
            # the copy began.
            $readings = New-Object System.Collections.ArrayList
            # Whether Arborclone's own download has ended (reached 100 %, or
            # gone from its list after showing): readings after that are not
            # "during the download". When it reached 100 %, in seconds
            # since the copy began.
            $ended = $false
            $endedAt = $null
            $copyAt = Get-Now
            if ($script:LocalMode) {
                # No windows in -Local: the same download, by a plain read.
                $job = Start-Job -ScriptBlock { param($a, $b) [IO.File]::Copy($a, $b) } -ArgumentList $p, $back
            } else {
                # File Explorer's own copy, with its dialog.
                $back = Join-Path (Join-Path $script:OutDir 'c12 copy') 'large.bin'
                [void](New-Item -ItemType Directory -Path (Split-Path $back -Parent) -Force)
                Remove-Item -LiteralPath $back -Force -ErrorAction SilentlyContinue
                $job = Start-Job -ScriptBlock {
                    param($a, $dir)
                    $sh = New-Object -ComObject Shell.Application
                    $sh.NameSpace($dir).CopyHere($a, 0)
                    $leaf = Split-Path $a -Leaf
                    # A job has none of the kit's functions: its own stopwatch.
                    $clock = [Diagnostics.Stopwatch]::StartNew()
                    while ($clock.Elapsed.TotalHours -lt 3) {
                        Start-Sleep -Seconds 1
                        $f = Join-Path $dir $leaf
                        if ((Test-Path -LiteralPath $f) -and (Get-Item -LiteralPath $f).Length -eq (Get-Item -LiteralPath $a).Length) {
                            try { $s = [IO.File]::Open($f, 'Open', 'Read', 'None'); $s.Dispose(); break } catch { }
                        }
                    }
                } -ArgumentList $p, (Split-Path $back -Parent)
            }
            $until = (Get-Now).AddSeconds([Math]::Max(900, $mb * 3) * $script:Scale)
            while ($job.State -eq 'Running') {
                if ((Get-Now) -gt $until) { Stop-Job $job; throw "the copy back did not finish in $([int]((Get-Now) - $copyAt).TotalSeconds) s" }
                $pc = Get-TransferPercent $d 'large.bin' 'download'
                if ($null -ne $pc -and ($downSeen.Count -eq 0 -or $downSeen[$downSeen.Count - 1] -ne $pc)) { [void]$downSeen.Add($pc) }
                if ($pc -eq 100 -or ($null -eq $pc -and $downSeen.Count -gt 0)) { $ended = $true }
                if ($pc -eq 100 -and $null -eq $endedAt) { $endedAt = ((Get-Now) - $copyAt).TotalSeconds }
                if (-not $script:LocalMode) {
                    $texts = @(Get-CopyDialogTexts)
                    # Asked again after the dialog was read: a reading counts
                    # as during the download only if the download had not
                    # ended on either side of it.
                    $pc2 = Get-TransferPercent $d 'large.bin' 'download'
                    if ($pc2 -eq 100 -or ($null -eq $pc2 -and $downSeen.Count -gt 0)) { $ended = $true }
                    if ($null -ne $pc2 -and ($downSeen.Count -eq 0 -or $downSeen[$downSeen.Count - 1] -ne $pc2)) { [void]$downSeen.Add($pc2) }
                    if ($pc2 -eq 100 -and $null -eq $endedAt) { $endedAt = ((Get-Now) - $copyAt).TotalSeconds }
                    foreach ($x in $texts) {
                        if ($x -match '\d' -and -not $dialog.Contains($x)) { [void]$dialog.Add($x) }
                        $r = ConvertFrom-ItemsRemaining $x
                        if ($r -and ($readings.Count -eq 0 -or $readings[$readings.Count - 1].Text -ne $r.Text)) {
                            $r | Add-Member At ((Get-Now) - $copyAt).TotalSeconds
                            $r | Add-Member Service $(if ($null -ne $pc2) { $pc2 } else { $pc })
                            $r | Add-Member During (-not $ended)
                            [void]$readings.Add($r)
                        }
                    }
                }
                Start-Sleep -Milliseconds 1500
            }
            Receive-Job $job -ErrorAction Stop | Out-Null
            Remove-Job $job
            $downSecs = [Math]::Max(0.1, ((Get-Now) - $copyAt).TotalSeconds)
            $got = (Get-FileHash -LiteralPath $back -Algorithm SHA256).Hash
            Assert ($got -eq $want) "the copy back differs: SHA-256 $got, written $want"
            # Arborclone's progress rose to 100 %, and the copy ended promptly
            # after the download (Assert-CopyBack, D-069).
            Assert-CopyBack $downSeen $endedAt $downSecs
            $doneText = "download complete at {0:0} s, copy finished at {1:0} s" -f $endedAt, $downSecs
            if ($script:LocalMode) {
                $explorer = "$doneText; Explorer's dialog not looked at in -Local"
            } else {
                # The dialog's readings, for the record (D-062, D-069).
                $shown = ($readings | ForEach-Object {
                        '{0} at {1:0} s (Arborclone {2}{3})' -f $_.Text, $_.At, $(if ($null -ne $_.Service) { "$($_.Service)%" } else { 'not shown' }), $(if ($_.During) { '' } else { ', download ended' })
                    }) -join ', '
                $explorer = "$doneText; Explorer's dialog, items remaining (size left): $(if ($shown) { $shown } else { 'not read' })"
            }
            $note = ("{0}; up {1:0} s, {2:0.0} MB/s, service said {3}%; back {4:0} s, {5:0.0} MB/s, service said {6}%; {7}; SHA-256 matches" -f $freeText, $upSecs, ($mb / $upSecs), ($(if ($upSeen.Count) { $upSeen -join ', ' } else { 'nothing (too quick)' })), $downSecs, ($mb / $downSecs), ($(if ($downSeen.Count) { $downSeen -join ', ' } else { 'nothing (too quick)' })), $explorer)
            Add-Result '12' $d.Name 'PASS' ((Get-Now) - $t0).TotalSeconds $title $note
        } catch {
            # Every Explorer reading is kept in the report, failed or not.
            $seenText = if ($readings -and $readings.Count) {
                '; Explorer read: ' + (($readings | ForEach-Object {
                            '{0} at {1:0} s (Arborclone {2}{3})' -f $_.Text, $_.At, $(if ($null -ne $_.Service) { "$($_.Service)%" } else { 'not shown' }), $(if ($_.During) { '' } else { ', download ended' })
                        }) -join ', ')
            } else { '' }
            Add-Result '12' $d.Name 'FAIL' ((Get-Now) - $t0).TotalSeconds $title "$($_.Exception.Message)$seenText" (Get-FailureContext $d $mark $logFrom 'c12')
        } finally {
            Remove-Item -LiteralPath $back -Force -ErrorAction SilentlyContinue
            # The switch back as it was, whatever happened.
            if ($awake) { Stop-AwakeWatch $awake }
        }
    }
}

# After the cleanup: the large files also leave each service's own trash,
# only where the guard allows it (Get-ServiceTrashRefusal: the mark, a
# snapshot recorded as holding only test accounts, and the signed-in
# account recorded for that service; D-064). Elsewhere it is left, and said.
# rclone cannot empty Drime's trash ("doesn't support cleanup"; the 10 Dec
# rounds left 16 GB there). Drime's own API can: only the entries named as
# this run's folder are deleted for good, with the token of the drive's
# sign-in, which is never printed.
function Clear-DrimeTrash($D) {
    try {
        $cfg = Invoke-Rclone @('config', 'dump') 60
        $tok = (($cfg.Out | Out-String) | ConvertFrom-Json).($D.Remote).access_token
        if (-not $tok) { [void]$script:Notes.Add("$($D.Name): no Drime token found; the large file is still in Drime's trash"); return }
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        $h = @{ Authorization = "Bearer $tok"; Accept = 'application/json' }
        $api = 'https://app.drime.cloud/api/v1'
        $list = Invoke-RestMethod -Headers $h -Method Get -Uri "$api/drive/file-entries?deletedOnly=true&perPage=200" -TimeoutSec 60
        $ids = @(@($list.data) | Where-Object { "$($_.name)" -eq $script:RunName } | ForEach-Object { [int64]$_.id })
        if (-not $ids.Count) { [void]$script:Notes.Add("$($D.Name): nothing of this run in Drime's trash"); return }
        $body = @{ entryIds = $ids; deleteForever = $true } | ConvertTo-Json
        $x = Invoke-RestMethod -Headers $h -Method Post -Uri "$api/file-entries/delete" -ContentType 'application/json' -Body $body -TimeoutSec 120
        [void]$script:Notes.Add("$($D.Name): this run's folder deleted for good from Drime's trash ($($x.status); a test account)")
    } catch { [void]$script:Notes.Add("$($D.Name): could not empty this run's folder from Drime's trash: $($_.Exception.Message)") }
}

function Clear-LargeFromServiceTrash {
    foreach ($d in @($script:LargeWritten)) {
        if ($script:LocalMode) { continue }
        # The hard guard (test-accounts.ps1, D-064), asked just before:
        # the mark, the recorded snapshot, and the signed-in account.
        $why = Get-ServiceTrashRefusal $d
        if ($why) { [void]$script:Notes.Add("$($d.Name): the large file is in the service's own trash; the kit did not empty it: $why"); continue }
        if ($d.Type -eq 'drime') { Clear-DrimeTrash $d; continue }
        $r = Invoke-Rclone @('cleanup', "$($d.Remote):") 600
        if ($r.Code -eq 0) { [void]$script:Notes.Add("$($d.Name): the service's own trash emptied after the large file (a test account)") }
        else { [void]$script:Notes.Add("$($d.Name): could not empty the service's own trash: $(Get-LastLine $r.Err)") }
    }
}

# Whether this drive's service trash may be emptied for good: $null, or
# the reason not (test-accounts.ps1, D-064). Every call to empty a
# service's trash asks this first, just before it.
function Get-ServiceTrashRefusal($D) {
    if ($script:LocalMode) { return 'a run with -Local has no service trash' }
    try {
        $m = Invoke-Rclone @('lsf', '--files-only', '--max-depth', '1', '--include', "/$($script:ThrowawayMark)", "$($D.Remote):") 120
        $marked = $m.Code -eq 0 -and @($m.Out -split "`r?`n" | Where-Object { $_.Trim() -eq $script:ThrowawayMark }).Count -eq 1
        $email = $null
        if ($marked -and $script:TestAccountRecord) { $email = Get-SignInEmail $D.Remote $D.Type { param([string[]]$A) Invoke-Rclone $A 120 } }
        return (Get-TrashRefusal -Record $script:TestAccountRecord -Snapshot $Snapshot -Type $D.Type -Email $email -Marked $marked -Local $false)
    } catch { return "the account could not be checked: $($_.Exception.Message)" }
}

# 7. Deletes, there and here, and the Trash's two "selected" buttons.
function Invoke-Check7 {
    $body = Text "a file to delete`r`n"
    Invoke-Check -Id '7a' -Title 'Deleted in the cloud: the copy here goes too' -Stages @(
        { param($D, $S, $V) $S.Folder = 'c7'; $S.Rel = 'c7/deleted there.txt'; Write-RunFile $D $S.Rel $body },
        {
            param($D, $S, $V)
            Wait-Uploaded $D $S.Rel $body.Length $S.Mark
            Wait-Icon $D $S.Rel @(2, 3) 'after its upload'
            Remove-CloudFile $D $S.Rel
            Invoke-Refresh $D
        },
        {
            param($D, $S, $V)
            Wait-Until { -not (Test-RunFile $D $S.Rel) } -TimeoutSec 120 -What 'the file to go from this PC' -Detail { Show-Stuck $D $S.Rel }
            Assert (@(Get-OwnTrash $D $S.Rel).Count -eq 0) "it went into Arborclone's Trash, though it was deleted in the cloud"
            $S.Note = "its copy here went to the Windows Recycle Bin"
        }
    )
    Invoke-Check -Id '7b' -Title 'Deleted here: into Arborclone''s Trash and still in the cloud; Restore selected; Delete selected removes only that one' -Stages @(
        {
            param($D, $S, $V)
            $S.Folder = 'c7t'
            foreach ($n in 'restore me.txt', 'delete me.txt', 'leave me.txt') { Write-RunFile $D "c7t/$n" $body }
        },
        {
            param($D, $S, $V)
            foreach ($n in 'restore me.txt', 'delete me.txt', 'leave me.txt') { Wait-Uploaded $D "c7t/$n" $body.Length $S.Mark }
            foreach ($n in 'restore me.txt', 'delete me.txt', 'leave me.txt') { Remove-RunFile $D "c7t/$n" }
            $S.DeletedAt = Get-Now
        },
        {
            param($D, $S, $V)
            Wait-Until { @(Get-OwnTrash $D 'c7t').Count -eq 3 } -TimeoutSec 60 -What "three entries in Arborclone's Trash" -Detail { "it holds: $((@(Get-OwnTrash $D 'c7t' | ForEach-Object { $_.path })) -join ', ')" }
            Wait-Quiet $S.DeletedAt 10
            $c = Get-CloudFiles $D 'c7t'
            Assert ($c.Count -eq 3) "a local delete changed the cloud: $(Show-Cloud $D 'c7t')"
            $id = { param($n) [int64](@(Get-OwnTrash $D "c7t/$n")[0].id) }
            [void](Invoke-Rpc 'trash.restore' @{ id = (& $id 'restore me.txt') })
            Wait-Until { Test-RunFile $D 'c7t/restore me.txt' } -TimeoutSec 60 -What 'the restored file to be back here'
            $r = Invoke-Rpc 'trash.empty' @{ confirm = $true; ids = @((& $id 'delete me.txt')) } 300
            Assert ([int]$r.deleted -eq 1) "Delete selected reported $($r.deleted) deleted, expected 1"
        },
        {
            param($D, $S, $V)
            Wait-Until { $c = Get-CloudFiles $D 'c7t'; -not $c.ContainsKey('delete me.txt') } -TimeoutSec 90 -What 'the selected file to go from the cloud' -Detail { Show-Cloud $D 'c7t' } -EveryMs 1000
            $c = Get-CloudFiles $D 'c7t'
            Assert ($c.ContainsKey('restore me.txt') -and $c.ContainsKey('leave me.txt')) "more than the selected file went from the cloud: $(Show-Cloud $D 'c7t')"
            $left = @(Get-OwnTrash $D 'c7t' | ForEach-Object { Split-Path "$($_.path)" -Leaf })
            Assert (($left -join '|') -eq 'leave me.txt') "Arborclone's Trash should hold only 'leave me.txt' of these; it holds: $($left -join ', ')"
            Assert ((Get-Sha (Read-RunFile $D 'c7t/restore me.txt')) -eq (Get-Sha $body)) 'the restored file does not have its content'
            $S.Note = 'restored 1, deleted 1 from the cloud, 1 left in the Trash'
        }
    )
}

# 10. Issue #31: a file renamed onto the name of a file just deleted, then
# renamed on, all within a second, as a person does it in Explorer.
function Invoke-Check10 {
    $variants = @(
        @{ Key = 'a'; Name = 'Two new files, one deleted, the other renamed onto its name and on: uploaded at its last name' }
        @{ Key = 'b'; Name = 'Two synced files, the same steps, then Empty Trash: one rename in the cloud, the deleted file kept until Empty Trash' }
    )
    Invoke-Check -Id '10' -Title 'A rename onto a name just deleted (#31)' -Variants $variants -Stages @(
        {
            param($D, $S, $V)
            $S.Folder = "c10/$($V.Key)"
            $f = $S.Folder
            $S.Deleted = Text "deleted here ($($V.Key))`r`n"
            $S.Kept = Text "renamed twice ($($V.Key))`r`n"
            New-RunFolder $D "$f/sub"
            # 'a' writes its files in the next stage, right before the
            # renames: written here, they were uploaded while the other
            # drives took their turn, and were no longer new.
            if ($V.Key -eq 'b') {
                Write-RunFile $D "$f/c.txt" $S.Deleted
                Write-RunFile $D "$f/sub/f.txt" $S.Kept
            }
        },
        {
            param($D, $S, $V)
            $f = $S.Folder
            if ($V.Key -eq 'a') {
                Write-RunFile $D "$f/c.txt" $S.Deleted
                Write-RunFile $D "$f/sub/f.txt" $S.Kept
            } else {
                Wait-Uploaded $D "$f/c.txt" $S.Deleted.Length $S.Mark
                Wait-Uploaded $D "$f/sub/f.txt" $S.Kept.Length $S.Mark
                Wait-Icon $D "$f/sub/f.txt" @(2, 3) 'after its upload'
            }
            Remove-RunFile $D "$f/c.txt"
            Rename-RunFile $D "$f/sub/f.txt" "$f/c.txt"
            Rename-RunFile $D "$f/c.txt" "$f/a.txt"
            $S.ActedAt = Get-Now
        },
        {
            param($D, $S, $V)
            $f = $S.Folder
            $kept = Get-Sha $S.Kept
            Wait-Until { $c = Get-CloudFiles $D $f; $c.ContainsKey('a.txt') -and $c['a.txt'] -eq $S.Kept.Length } -TimeoutSec 120 -What "a.txt in the cloud" -Detail { @(Show-Cloud $D $f) + @(Show-Stuck $D "$f/a.txt") } -EveryMs 1000
            Wait-Until { @(Get-RunOps $D $f).Count -eq 0 } -TimeoutSec 60 -What 'no step waiting in the folder' -Detail { Show-Stuck $D $f }
            Wait-Quiet $S.ActedAt 10
            Assert ((Get-CloudSha $D "$f/a.txt") -eq $kept) 'a.txt in the cloud does not hold the renamed file'
            $sub = Get-CloudFiles $D "$f/sub"
            Assert (-not $sub.ContainsKey('f.txt')) "the first name stayed in the cloud: $(Show-Cloud $D "$f/sub")"
            Assert ((Get-Sha (Read-RunFile $D "$f/a.txt")) -eq $kept) 'a.txt here does not hold the renamed file'
            $c = Get-CloudFiles $D $f
            if ($V.Key -eq 'a') {
                Assert (-not $c.ContainsKey('c.txt')) "the deleted new file reached the cloud: $(Show-Cloud $D $f)"
                Assert (@(Get-OwnTrash $D $f).Count -eq 0) "Arborclone's Trash holds an entry for a file never uploaded"
                $S.Note = 'a.txt uploaded, nothing else'
                return
            }
            Assert ($c.ContainsKey('c.txt')) "the deleted file left the cloud before Empty Trash: $(Show-Cloud $D $f)"
            $own = @(Get-OwnTrash $D "$f/c.txt")
            Assert ($own.Count -eq 1) "Arborclone's Trash should hold c.txt; it holds: $((@(Get-OwnTrash $D $f | ForEach-Object { $_.path })) -join ', ')"
            $r = Invoke-Rpc 'trash.empty' @{ confirm = $true; ids = @([int64]$own[0].id) } 300
            Assert ([int]$r.deleted -eq 1) "Delete selected reported $($r.deleted) deleted, expected 1"
            Wait-Until { -not (Get-CloudFiles $D $f).ContainsKey('c.txt') } -TimeoutSec 90 -What 'c.txt to go from the cloud' -Detail { Show-Cloud $D $f } -EveryMs 1000
            Assert ((Get-CloudSha $D "$f/a.txt") -eq $kept) 'after Empty Trash, a.txt in the cloud does not hold the renamed file'
            $S.Note = 'renamed once in the cloud; c.txt kept until Empty Trash, then only it went'
        }
    )
}

# 8. Between drives; pause; disconnect and connect again.
# 11. Remove a drive and add it again with the same name (D-061). Last,
# as the drive comes back with a new number. Nothing in the cloud may
# change; its folder goes; the same name comes back, with the same account.
$script:Removed = New-Object System.Collections.ArrayList
# The whole-cloud drives check 11 brought in, to disconnect at once.
$script:Brought = New-Object System.Collections.ArrayList

# Arborclone's own rclone settings file and the tester's own, which Arborclone
# only reads. Never the person's own with -Local (Get-ReportSecretFiles).
function Get-RunRcloneFiles {
    return @(Get-ReportSecretFiles $script:LocalMode $script:StateDir "$($script:RcloneConfigArgs[1])" $env:APPDATA)
}
function Get-TesterRcloneFile { return @(Get-RunRcloneFiles)[1] }

function Invoke-Check11 {
    Invoke-Check -Id '11' -Title 'Remove the drive and add it again: nothing in the cloud changes, the same name and account come back' -Stages @(
        {
            param($D, $S, $V)
            $S.Rel = 'c11/kept in the cloud.txt'
            $S.Body = Text "kept in the cloud when the drive is removed`r`n"
            Write-RunFile $D $S.Rel $S.Body
        },
        {
            param($D, $S, $V)
            Wait-Uploaded $D $S.Rel $S.Body.Length $S.Mark
            Wait-Until { @(Get-RunOps $D '').Count -eq 0 } -TimeoutSec 180 -What 'the drive to be idle before removing it' -Detail { Show-Stuck $D '' }
            $now = Get-DriveNow $D
            $S.Account = "$($now.account)"
            if (-not $script:LocalMode) { Assert ($S.Account -ne '') "no account is shown for $($D.Name)" }
            # The kit removes only a drive on a folder named _synclone-test
            # (Invoke-Rpc's guard): a whole-cloud drive is checked in the
            # one-folder round.
            if (-not $script:LocalMode -and -not (@($D.CloudFolder -split '/') -contains '_synclone-test')) { $S.NotApplicable = 'a whole-cloud drive: the kit removes only a drive on a folder named _synclone-test (checked in the one-folder round)'; return }
            $p = Invoke-Rpc 'drive.remove_preview' @{ drive_id = $D.Id }
            # A copy of a sign-in in the tester's own rclone file can be
            # brought in again (D-090). That shows the whole cloud for a
            # moment, so only in an account recorded as made for testing.
            $S.Copy = [bool]($p.deletes_sign_in -and $p.sign_in_copy)
            if ($S.Copy -and -not $script:LocalMode) {
                $why = Get-ServiceTrashRefusal $D
                if ($why) { $S.NotApplicable = "Remove takes out Arborclone's copy of the sign-in, and the kit brings it in again only on a recorded test account: $why"; return }
            }
            if ($p.deletes_sign_in -and -not $S.Copy) { $S.NotApplicable = 'Remove would delete the sign-in Arborclone made, and the kit cannot sign in again (covered by remove_drive.rs against a stand-in)'; return }
            Assert (@($p.unsynced).Count -eq 0) "files not uploaded: $(@($p.unsynced) -join ', ')"
            $S.Cloud = Get-CloudFiles $D ''
            if ($S.Copy) {
                $tester = Get-TesterRcloneFile
                $stamp = Get-FileStamp $tester
                Assert ([bool]$stamp) "the tester's own rclone settings file was not found"
                Assert (Test-SignInNamed $tester $D.Remote) "the tester's own rclone settings file has no sign-in of that name"
            }
            [void]$script:Removed.Add(@{ Remote = $D.Remote; Root = $D.CloudFolder; Name = $D.Name; Copy = $S.Copy })
            $r = Invoke-Rpc 'drive.remove_for_good' @{ drive_id = $D.Id; keep_unsynced = $false } 600
            $S.Recycled = [int]$r.recycled
            Assert (-not [IO.Directory]::Exists($D.Folder)) "the drive's folder is still there: $($D.Folder)"
            Assert (@(@(Invoke-Rpc 'drive.list') | Where-Object { $_.id -eq $D.Id -or $_.name -eq $D.Name }).Count -eq 0) 'the drive is still in the list'
            $after = Get-CloudFiles $D ''
            $diff = @(Compare-Object @($S.Cloud.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) @($after.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }))
            Assert ($diff.Count -eq 0) "the cloud changed: $(@($diff | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }) -join '; ')"
            if ($S.Copy) {
                Assert (-not (Test-SignInNamed (Join-Path $script:StateDir 'rclone.conf') $D.Remote)) "Arborclone's copy of the sign-in is still in its own file"
                Assert ((Get-FileStamp $tester) -eq $stamp) "Remove changed the tester's own rclone settings file"
                $in = @(Invoke-Rpc 'drive.bring_in' @{ names = @($D.Remote) } 180)
                foreach ($b in $in) {
                    # A drive of the whole cloud: paused at once, then
                    # disconnected without signing out.
                    if ($b.drive) {
                        [void]$script:Brought.Add([int64]$b.drive.id)
                        [void](Invoke-Rpc 'drive.pause' @{ drive_id = $b.drive.id })
                        [void](Invoke-Rpc 'drive.remove' @{ drive_id = $b.drive.id; forget = $true } 300)
                    }
                }
                Assert ($in.Count -eq 1 -and -not $in[0].error) "the sign-in was not brought in again: $(@($in | ForEach-Object { $_.error }) -join '; ')"
                Assert ([bool]$in[0].drive) 'bringing the sign-in in made no drive'
                Assert (Test-SignInNamed (Join-Path $script:StateDir 'rclone.conf') $D.Remote) "the sign-in is not in Arborclone's own file again"
            }
            $back = Invoke-Rpc 'drive.connect' @{ remote = $D.Remote; root_path = $D.CloudFolder; name = $D.Name } 300
            Assert ("$($back.name)" -eq $D.Name) "added again as '$($back.name)', not '$($D.Name)'"
            $D.Id = [int64]$back.id
            if ($S.Copy) {
                $S.Stamp = $stamp
                $after = Get-CloudFiles $D ''
                $diff = @(Compare-Object @($S.Cloud.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) @($after.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }))
                Assert ($diff.Count -eq 0) "the cloud changed while the sign-in was brought in: $(@($diff | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }) -join '; ')"
            }
        },
        {
            param($D, $S, $V)
            if ($S.NotApplicable) { return }
            Invoke-Refresh $D
            Wait-Until { Test-RunFile $D $S.Rel } -TimeoutSec 180 -What 'the file to show again after adding the drive back' -Detail { Show-Stuck $D '' }
            Assert ((Get-Sha (Read-RunFile $D $S.Rel)) -eq (Get-Sha $S.Body)) 'the file does not have its content after adding the drive back'
            # Kept in $S: a variable set inside Wait-Until's block is gone
            # after it (the 10 Dec round read '' here, the account was shown).
            $S.AccountAfter = ''
            Wait-Until { $S.AccountAfter = "$((Get-DriveNow $D).account)"; $script:LocalMode -or $S.AccountAfter -ne '' } -TimeoutSec 60 -What 'the account to be shown again'
            Assert ($S.AccountAfter -eq $S.Account) "the account shown changed: '$($S.Account)' before, '$($S.AccountAfter)' after"
            $shown = if ($S.Account) { "signed in as $($S.Account)" } else { 'no account (rclone''s own disk)' }
            if ($S.Copy) {
                Assert ((Get-FileStamp (Get-TesterRcloneFile)) -eq $S.Stamp) "the tester's own rclone settings file changed"
                $shown += "; the sign-in's copy went and was brought in again, the tester's own rclone file unchanged"
            }
            $S.Note = "$($S.Recycled) downloaded file(s) to the Recycle Bin; cloud unchanged; back as '$($D.Name)', $shown"
        }
    )
}

# ---------------------------------------------------------------------
# Check 20 (D-116): a drive nobody has opened is disconnected. Its folder has
# to be an ordinary one afterwards: left as a cloud folder in no drive, it
# opened for nobody and stopped check 19b (round of 25 Dec). With -Local the
# kit connects a cloud of its own for this. In the test machine check 11
# brings in a drive that nobody opens and disconnects it, and its folder is
# looked at here. It stays where it is, so check 19 moves it too.

# The folders at the top of the Arborclone folder that are no connected
# drive's: name = attributes. Read without opening any.
function Get-LooseFolders {
    $root = "$((Get-Status).sync_root)".TrimEnd('\')
    $of = @(Invoke-Rpc 'drive.list' | Where-Object { "$($_.state)" -ne 'disconnected' } | ForEach-Object { "$($_.folder)".TrimEnd('\') })
    $out = @{}
    foreach ($p in [IO.Directory]::GetDirectories($root)) { if ($of -notcontains $p) { $out[(Split-Path $p -Leaf)] = [int][IO.File]::GetAttributes($p) } }
    return $out
}

function Start-Check20 {
    $script:LooseBefore = $null
    if (-not (Test-Wanted '20')) { return }
    try { $script:LooseBefore = Get-LooseFolders } catch { [void]$script:Notes.Add("The folders in no drive could not be looked at before check 11: $(Get-ErrorText $_)") }
}

function Invoke-Check20 {
    if (-not (Test-Wanted '20')) { return }
    $t = Get-Now
    $logFrom = Get-LogLength
    $title = 'A drive nobody opened is disconnected: its folder is an ordinary one'
    $done = { param($Status, $Why) Add-Result '20' '(all drives)' $Status ((Get-Now) - $t).TotalSeconds $title $Why $(if ($Status -eq 'FAIL') { @(Get-LogLines $logFrom @('disconnect') 8) } else { @() }) }
    try {
        if ($null -eq $script:LooseBefore) { throw 'the folders in no drive were not looked at before check 11' }
        $made = $null
        if ($script:LocalMode) {
            $cloud = Join-Path $script:LocalService.Base '_synclone-test\cloud-c\_synclone-test'
            [void](New-Item -ItemType Directory -Path (Join-Path $cloud 'never opened') -Force)
            [IO.File]::WriteAllText((Join-Path $cloud 'never opened\deep.txt'), 'deep')
            # The time from the item itself: Windows brings a folder's time
            # in a listing up to date late, so a listing can differ from the
            # next one with nothing changed (27 Dec, 2 ms).
            $there = { @(Get-ChildItem -LiteralPath $cloud -Recurse -Force | ForEach-Object { "$($_.FullName)|$($_.Length)|$([IO.File]::GetLastWriteTimeUtc($_.FullName).Ticks)" } | Sort-Object) }
            $before = & $there
            if ($InstalledCopy) {
                # As for the two others: an installed copy gets the sign-in
                # by bringing it in, which makes a drive of the whole cloud.
                $b = @(Invoke-Rpc 'drive.bring_in' @{ names = @('retest-c') } 120 -Setup)
                Assert ($b.Count -eq 1 -and -not $b[0].error -and $b[0].drive) "the third cloud was not brought in: $(@($b | ForEach-Object { $_.error }) -join '; ')"
                $made = $b[0].drive
            } else {
                $made = Invoke-Rpc 'drive.connect' @{ remote = 'retest-c:_synclone-test'; name = 'Local-c never opened' } 300 -Setup
            }
            $dir = "$(@(@(Invoke-Rpc 'drive.list') | Where-Object { $_.id -eq $made.id })[0].folder)".TrimEnd('\')
            Assert ([IO.Directory]::Exists($dir)) "the drive has no folder ($dir)"
            $was = [int][IO.File]::GetAttributes($dir)
            [void](Invoke-Rpc 'drive.remove' @{ drive_id = $made.id; forget = $true } 300 -Setup)
            Assert ([IO.Directory]::Exists($dir)) 'the folder did not keep its place'
            $diff = @(Compare-Lines $before (& $there))
            Assert ($diff.Count -eq 0) "the cloud changed: $($diff -join '; ')"
            # Opened by some other program meanwhile: that is another case.
            if (-not (Test-UnopenedCloudFolder $was)) { & $done 'INCONCLUSIVE' ('the folder had been opened already before it was disconnected (attributes 0x{0:X})' -f $was); return }
        } elseif (-not $script:Brought.Count) {
            & $done 'N/A' 'check 11 brought no drive in, so there is none that nobody opened'
            return
        }
        $now = Get-LooseFolders
        Assert ($now.Count -gt 0) 'the disconnected drive''s folder is not there'
        $bad = @(Get-NewCloudFolders $script:LooseBefore $now)
        Assert ($bad.Count -eq 0) "still a cloud folder, in no drive: $(@($bad | ForEach-Object { '{0} (0x{1:X})' -f $_, $now[$_] }) -join ', ')"
        & $done 'PASS' "$($now.Count) folder(s) in no drive, all ordinary; check 19 moves them with the rest"
    } catch { & $done 'FAIL' (Get-ErrorText $_) }
}

# ---------------------------------------------------------------------
# Check 19 (D-101): the Arborclone folder is moved to another disk and
# back, and to another folder on its disk and back. Before and after each:
# every file and folder of the run with its size, time, state and (with
# content here) SHA-256, the cloud, and what Arborclone has on record.
# In the middle of the first of each kind Arborclone is stopped from
# outside, as by a power cut: the move must be undone, whole, at its start.
# One file is held open by the kit meanwhile, so that the stop always
# falls inside the move.

function Get-MoveLocal($D) {
    # On the long form of the path: the run has names over 260 characters.
    $top = '\\?\' + $D.RunLocal.TrimEnd('\') + '\'
    $out = New-Object System.Collections.ArrayList
    foreach ($p in [IO.Directory]::GetDirectories($top, '*', 'AllDirectories')) {
        $a = [int][IO.File]::GetAttributes($p)
        [void]$out.Add("$($p.Substring($top.Length))\|kept=$([bool]($a -band 0x80000))")
    }
    foreach ($p in [IO.Directory]::GetFiles($top, '*', 'AllDirectories')) {
        $a = [int][IO.File]::GetAttributes($p)
        $f = New-Object IO.FileInfo $p
        # Reading a file that is only in the cloud would download it.
        $sha = 'cloud only'
        if (-not ($a -band 0x400000)) {
            $s = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite, Delete')
            $h = [Security.Cryptography.SHA256]::Create()
            try { $sha = ([BitConverter]::ToString($h.ComputeHash($s))) -replace '-', '' } finally { $h.Dispose(); $s.Dispose() }
        }
        [void]$out.Add("$($p.Substring($top.Length))|$($f.Length)|$($f.LastWriteTimeUtc.ToString('yyyy-MM-dd HH:mm:ss'))|kept=$([bool]($a -band 0x80000))|freed=$([bool]($a -band 0x100000))|$($a -band 7)|$sha")
    }
    return @($out | Sort-Object)
}

# Path, size, ID and time of everything in the cloud: the whole folder of a
# one-folder drive; of a whole cloud the run's folder and what is at its top.
function Get-MoveCloud($D) {
    # Filled one by one: PowerShell takes a list of one list apart.
    $asked = New-Object System.Collections.ArrayList
    if ($D.CloudFolder) { [void]$asked.Add(@('-R', "$($D.Remote):$($D.CloudFolder)")) }
    else { [void]$asked.Add(@('-R', (Get-CloudPath $D ''))); [void]$asked.Add(@('--max-depth=1', "$($D.Remote):")) }
    $out = @()
    foreach ($a in $asked) {
        $r = Invoke-Rclone (@('lsf', '--format', 'psit') + $a) 600
        if ($r.Code -ne 0) { throw "could not list the cloud of $($D.Name): $(Get-LastLine $r.Err)" }
        # A folder's own time is the service's business, not a file's.
        $out += @($r.Out -split "`r?`n" | Where-Object { $_ } | ForEach-Object { if ($_ -match '^[^;]*/;') { ($_ -split ';')[0, 2] -join ';' } else { $_ } })
    }
    return @($out | Sort-Object)
}

# Of the steps only those that failed for good. A step that waits is done by
# the time of the second look (it is waited for), and a look at the cloud can
# queue one at the very moment of the first: such a step is no difference
# (24 Dec). That waiting steps come through a move, also one cut off anywhere,
# is what cut_off_anywhere_* in move_folder.rs checks.
function Get-MoveRecords($D) {
    $out = @()
    $out += @(Get-RunOps $D '' @('failed') | ForEach-Object { "step $($_.kind) $($_.path)" })
    $out += @(Get-OwnTrash $D '' | ForEach-Object { "trash $($_.id) $($_.path)" })
    $out += @(Get-OwnConflicts $D '' | ForEach-Object { "conflict $($_.id) $($_.path)" })
    return @($out | Sort-Object)
}

# How many files in the Arborclone folder are in no connected drive: those of
# drives that were disconnected, and what someone put at the top. No cloud
# has them, so after a move to another disk their old copies must be in the
# Recycle Bin, and nothing else (round of 25 Dec: 16 of them).
function Get-LooseFileCount([string]$Root) {
    $of = @(Invoke-Rpc 'drive.list' | ForEach-Object { '\\?\' + "$($_.folder)".TrimEnd('\') + '\' })
    $n = 0
    foreach ($p in [IO.Directory]::GetFiles('\\?\' + $Root.TrimEnd('\'), '*', 'AllDirectories')) {
        if (-not @($of | Where-Object { $p.StartsWith($_, [StringComparison]::OrdinalIgnoreCase) }).Count) { $n++ }
    }
    return $n
}

# Where each drive's folder is now.
function Update-DriveFolders {
    foreach ($d in $script:AllDrives) {
        $now = Get-DriveNow $d
        if ($now) { $d.Folder = "$($now.folder)"; $d.RunLocal = Join-Path $d.Folder $script:RunName }
    }
}

# Stopped as by a power cut: no word to it, its rclone goes with it.
function Stop-ServiceHard {
    if ($script:LocalMode) {
        [void](Start-Tool (Join-Path $env:SystemRoot 'System32\taskkill.exe') @('/PID', "$($script:LocalService.Process.Id)", '/T', '/F') 30)
        Assert ($script:LocalService.Process.WaitForExit(20000)) 'the service did not stop'
    } else {
        Get-Process -Name Arborclone -ErrorAction SilentlyContinue | Stop-Process -Force
        Wait-Until { -not (Get-Process -Name Arborclone -ErrorAction SilentlyContinue) } -TimeoutSec 20 -What 'Arborclone to be stopped'
    }
}

function Start-ServiceAgain {
    if ($script:LocalMode) { [void](Start-LocalProcess) } else { Start-Process $script:ArborcloneExe -ArgumentList '--background' }
    Wait-Until { try { [void](Get-Status); $true } catch { $false } } -TimeoutSec 180 -What 'Arborclone to answer after it was started again'
}

# The uninstaller while a move is on (D-101): it says no and touches nothing.
function Assert-UninstallRefused {
    $dir = Split-Path $script:ArborcloneExe -Parent
    $u = Join-Path $dir 'uninstall.exe'
    Assert (Test-Path -LiteralPath $u) "no uninstaller beside $($script:ArborcloneExe)"
    $before = @(Get-ChildItem -LiteralPath $dir -Recurse -File | ForEach-Object { "$($_.FullName)|$($_.Length)" })
    # With _?= it runs from its place, so its exit code is its own.
    $p = Start-Process $u -ArgumentList '/S', "_?=$dir" -PassThru
    [void]$p.Handle
    Assert ($p.WaitForExit(120000)) 'the uninstaller did not end'
    Assert ($p.ExitCode -eq 3) "the uninstaller ended with $($p.ExitCode) during a move, expected 3 (refused)"
    $diff = @(Compare-Lines $before @(Get-ChildItem -LiteralPath $dir -Recurse -File | ForEach-Object { "$($_.FullName)|$($_.Length)" }))
    Assert ($diff.Count -eq 0) "the refused uninstall changed the program folder: $($diff -join '; ')"
    Assert ([bool](Get-Status).move) 'the move is not on any more after the refused uninstall'
}

# One move. -Stop: Arborclone is stopped in the middle and must be back
# where it was. Otherwise it must be at $To. Then everything is compared.
function Invoke-MoveCase {
    param([string]$Id, [string]$Title, [string]$To, [bool]$SameDisk, [switch]$Stop, [switch]$Uninstall)
    $t = Get-Now
    $held = $null
    $mark = Get-ActivityMark
    $logFrom = Get-LogLength
    try {
        $from = "$((Get-Status).sync_root)".TrimEnd('\')
        # A look at a cloud queues steps for a few seconds later: nothing may
        # be waiting for twice that long, or it is done meanwhile and missed.
        $idle = @{ Since = Get-Now }
        Wait-Until {
            foreach ($d in $script:MoveDrives) { if (@(Get-RunOps $d '').Count) { $idle.Since = Get-Now } }
            ((Get-Now) - $idle.Since).TotalSeconds -ge 7
        } -TimeoutSec 300 -What 'nothing to be waiting before the move' -Detail { foreach ($d in $script:MoveDrives) { Show-Stuck $d '' } }
        $before = @{}
        foreach ($d in $script:MoveDrives) { $before[$d.Id] = @{ Local = Get-MoveLocal $d; Cloud = Get-MoveCloud $d; Records = Get-MoveRecords $d } }
        $loose = if ($SameDisk) { 0 } else { Get-LooseFileCount $from }
        $check = Invoke-Rpc 'location.move_check' @{ path = $To } 300
        Assert ([bool]$check.ok) "refused: $($check.title) $($check.reason)"
        Assert ([bool]$check.same_disk -eq $SameDisk) "Arborclone says same disk: $($check.same_disk)"
        Assert ("$($check.path)".TrimEnd('\') -eq $To) "the new place would be $($check.path), expected $To"
        Assert ([int]$check.recycles -eq $loose) "$($check.recycles) old copies would go to the Recycle Bin, expected the $loose file(s) that are in no drive"
        $was = "$((Get-Status).move_result.id)"
        $how = ''
        if ($Stop) {
            $held = [IO.File]::Open((Get-LocalPath $script:MoveDrives[0] 'c19/zz held open.txt'), 'Open', 'ReadWrite', 'None')
            [void](Invoke-Rpc 'location.move' @{ path = $To } 300)
            Wait-Until { "$((Get-Status).move.stage)" -eq 'open' } -TimeoutSec 600 -What 'the move to wait for the file the kit holds open' -Detail { (Get-Status).move | ConvertTo-Json -Compress } -EveryMs 200
            $m = (Get-Status).move
            Assert (@($m.files).Count -eq 1 -and "$($m.files)" -like '*zz held open.txt') "the move names '$(@($m.files) -join "', '")' as the open file"
            if ($Uninstall) { Assert-UninstallRefused; $how = 'the uninstaller refused (exit code 3) and removed nothing; ' }
            $how += "stopped with $($m.done) of $($m.total) bytes copied"
            Update-CallTotals
            Stop-ServiceHard
            $held.Dispose(); $held = $null
            Start-ServiceAgain
        } else {
            Update-CallTotals
            [void](Invoke-Rpc 'location.move' @{ path = $To } 300)
        }
        $over = { try { $s = Get-Status; $s -and -not $s.move -and "$($s.move_result.id)" -ne $was } catch { $false } }
        Wait-Until $over -TimeoutSec 1800 -What 'the move to be over' -Detail { (Get-Status).move | ConvertTo-Json -Compress }
        $took = ((Get-Now) - $t).TotalSeconds
        Update-CallTotals
        $s = Get-Status
        $r = $s.move_result
        $want = if ($Stop) { $from } else { $To }
        $gone = if ($Stop) { $To } else { $from }
        Assert ("$($s.sync_root)".TrimEnd('\') -eq $want) "the Arborclone folder is $($s.sync_root), expected $want ($($r.why))"
        Assert ([bool]$r.ok -eq (-not $Stop)) "the result says ok: $($r.ok) $($r.why)"
        if ($Stop) { Assert ("$($r.why)" -like '*restarted during the move*') "the reason given: $($r.why)" }
        else { Assert (@($r.left).Count -eq 0 -and -not $r.not_cleared -and [int]$r.recycled -eq $loose) "left behind, or not the $loose file(s) in no drive to the Recycle Bin: $($r | ConvertTo-Json -Compress -Depth 5)" }
        Assert (-not (Test-Path -LiteralPath $gone)) "$gone is still there"
        $half = @(Get-ChildItem -LiteralPath (Split-Path $To -Parent) -Force -ErrorAction SilentlyContinue | Where-Object { $_.FullName -ne $want -and $_.Name -notlike '$*' -and $_.Name -ne 'System Volume Information' })
        if ($SameDisk -eq $false -and $To -like "$($script:MoveOther)*") { Assert ($half.Count -eq 0) "left on the other disk: $(@($half | ForEach-Object Name) -join ', ')" }
        [void](Invoke-Rpc 'location.move_seen')
        Update-DriveFolders
        $root = Get-Acl -LiteralPath $want
        $mine = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $others = @($root.Access | ForEach-Object { try { $_.IdentityReference.Translate([Security.Principal.SecurityIdentifier]).Value } catch { "$($_.IdentityReference)" } } | Where-Object { $_ -notin $mine, 'S-1-5-18', 'S-1-5-32-544', 'S-1-3-0', 'S-1-3-4' } | Sort-Object -Unique)
        if (-not $Stop) { Assert ($others.Count -eq 0) "others can open the moved folder: $($others -join ', ')" }
        Add-Result $Id '(all drives)' 'PASS' ((Get-Now) - $t).TotalSeconds $Title ("{0}{1:0} s; {2:0.0} MB with content" -f $(if ($how) { "$how; " } else { '' }), $took, ([int64]$check.bytes / 1MB))
    } catch {
        $why = Get-ErrorText $_
        if ($held) { $held.Dispose() }
        try { Update-DriveFolders } catch { }
        Add-Result $Id '(all drives)' 'FAIL' ((Get-Now) - $t).TotalSeconds $Title $why @(Get-LogLines $logFrom @('move', 'moving') 12)
        return $false
    }
    foreach ($d in $script:MoveDrives) {
        $t = Get-Now
        $what = 'Every file, the cloud and the records are as before'
        try {
            # Nothing may still be on its way when it is compared.
            Wait-Until { try { @(Get-RunOps $d '').Count -eq 0 -and [IO.Directory]::Exists($d.RunLocal) } catch { $false } } -TimeoutSec 180 -What 'the drive to be idle after the move' -Detail { Show-Stuck $d '' }
            Invoke-Refresh $d
            $b = $before[$d.Id]
            $now = Get-MoveLocal $d
            $diff = @(Compare-Lines $b.Local $now)
            Assert ($diff.Count -eq 0) "files on this PC differ: $($diff -join '; ')"
            $diff = @(Compare-Lines $b.Cloud (Get-MoveCloud $d))
            Assert ($diff.Count -eq 0) "the cloud differs: $($diff -join '; ')"
            $diff = @(Compare-Lines $b.Records (Get-MoveRecords $d))
            Assert ($diff.Count -eq 0) "Arborclone's records differ: $($diff -join '; ')"
            $acts = @(Get-Act $d '' -Kind @('upload', 'download', 'trash', 'delete', 'rename', 'move', 'conflict') -Mark $mark -Under)
            Assert ($acts.Count -eq 0) "Arborclone did something with the files: $(@($acts | Select-Object -First 5 | ForEach-Object { $_.line }) -join '; ')"
            foreach ($f in $script:MoveFiles.Keys) { Wait-Icon $d $f @($script:MoveFiles[$f]) 'after the move' }
            $n = @($now | Where-Object { $_ -notmatch '\\\|kept=' })
            Add-Result $Id $d.Name 'PASS' ((Get-Now) - $t).TotalSeconds $what "$($n.Count) file(s), $(@($n | Where-Object { $_ -like '*|cloud only' }).Count) of them only in the cloud; $($b.Cloud.Count) in the cloud"
        } catch {
            Add-Result $Id $d.Name 'FAIL' ((Get-Now) - $t).TotalSeconds $what (Get-ErrorText $_) (Get-FailureContext $d $mark $logFrom 'c19')
        }
    }
    # The folder is where it should be: the next move can be tried too.
    return $true
}

function Invoke-Check19 {
    if (-not (Test-Wanted '19')) { return }
    if (-not $script:LocalMode -and $PauseBetweenChecksSec -gt 0) { Start-Sleep -Seconds $PauseBetweenChecksSec }
    Test-ServiceHolds
    $script:MoveDrives = @($script:AllDrives | Where-Object { -not $_.Broken })
    if (-not $script:MoveDrives.Count) { Add-Result '19' '(all drives)' 'SKIP' 0 'The Arborclone folder is moved and back' 'not run: no drive to use'; return }
    $t = Get-Now
    $home19 = $null
    # 1 cloud, 2 on this device, 3 always kept.
    $script:MoveFiles = [ordered]@{ 'c19/only in the cloud.txt' = 1; 'c19/here.txt' = 2; 'c19/always here.txt' = 3; 'c19/one/two/three/deep.txt' = 2; 'c19/one/in the cloud too.txt' = 1; 'c19/zz held open.txt' = 2 }
    try {
        $home19 = "$((Get-Status).sync_root)".TrimEnd('\')
        # Back home: a folder with another name (the test machine's is from
        # before the rename, C:\Synclone) gets an Arborclone folder in it.
        $back19 = if ((Split-Path $home19 -Leaf) -eq 'Arborclone') { $home19 } else { Join-Path $home19 'Arborclone' }
        $aside = Join-Path (Split-Path $home19 -Parent) "Arborclone kit $($script:Stamp)"
        $sameTo = Join-Path $aside 'Arborclone'
        $script:MoveOther = if ($OtherDisk) { $OtherDisk } elseif ($script:LocalMode -and -not $InstalledCopy) { $script:LocalService.Other } else { $null }
        $otherTo = if ($script:MoveOther) { Join-Path $script:MoveOther 'Arborclone' } else { $null }
        foreach ($p in @($sameTo, $otherTo)) { if ($p) { Assert (-not (Test-Path -LiteralPath $p)) "$p is there already" } }
        $script:MovePlaces = @(@($home19, $back19, $sameTo, $otherTo) | Where-Object { $_ } | Select-Object -Unique)
        # On this PC (-Local) no file is made that ends in its Recycle Bin.
        if (-not $script:LocalMode) { [IO.File]::WriteAllText((Join-Path $home19 "in no drive $($script:Stamp).txt"), 'in no drive') }
        $mark = Get-ActivityMark
        foreach ($d in $script:MoveDrives) {
            foreach ($f in $script:MoveFiles.Keys) { New-RunFolder $d (Split-Path $f -Parent).Replace('\', '/'); Write-RunFile $d $f (Text "for the move: $f`r`n") }
            # Enough to be copied for a moment.
            Write-RunFile $d 'c19/bigger.bin' (New-Bytes (12 * 1024 * 1024) 19)
        }
        foreach ($d in $script:MoveDrives) {
            Wait-Uploaded $d 'c19/bigger.bin' (12 * 1024 * 1024) $mark 600
            Wait-Until { @(Get-RunOps $d '').Count -eq 0 } -TimeoutSec 300 -What 'the drive to be idle before the move' -Detail { Show-Stuck $d '' }
            foreach ($f in $script:MoveFiles.Keys) {
                Wait-Icon $d $f @(2, 3) 'after its upload'
                if ($script:MoveFiles[$f] -eq 1) { Set-FreeUpSpace $d $f }
                if ($script:MoveFiles[$f] -eq 3) {
                    $r = Start-Tool (Join-Path $env:SystemRoot 'System32\attrib.exe') @('+P', '-U', (Get-LocalPath $d $f)) 60
                    Assert ($r.Code -eq 0 -and -not $r.Out.Trim()) "Always keep on this device was refused: $($r.Out.Trim())"
                }
            }
            # Check 12's gigabytes stay in the cloud during the moves. Not
            # asked of a file that is only there already: Windows then keeps
            # the asking's own mark on it, which no move to another disk
            # takes along, and 19b found it missing (round 20261228-094012).
            if ((Test-RunFile $d 'c12/large.bin') -and -not (Test-CloudOnly $d 'c12/large.bin')) { Set-FreeUpSpace $d 'c12/large.bin'; Wait-Until { Test-CloudOnly $d 'c12/large.bin' } -TimeoutSec 120 -What 'the large file to be cloud-only' }
            foreach ($f in $script:MoveFiles.Keys) { Wait-Icon $d $f @($script:MoveFiles[$f]) 'before the move' }
        }
        # A last look at each cloud, so that no time or size is still new.
        foreach ($d in $script:MoveDrives) { Invoke-Refresh $d; Wait-Until { @(Get-RunOps $d '').Count -eq 0 } -TimeoutSec 180 -What 'the drive to be idle' }
    } catch {
        Add-Result '19' '(all drives)' 'FAIL' ((Get-Now) - $t).TotalSeconds 'The files for the moves' (Get-ErrorText $_)
        return
    }
    $installed = -not $script:LocalMode -or $InstalledCopy
    try {
        if ($otherTo) {
            if (-not (Invoke-MoveCase '19a' 'To another disk, stopped in the middle: undone, everything where it was' $otherTo $false -Stop)) { return }
            if (-not (Invoke-MoveCase '19b' 'To another disk' $otherTo $false)) { return }
            if (-not (Invoke-MoveCase '19c' 'And back' $back19 $false)) { return }
        } else {
            foreach ($i in '19a', '19b', '19c') { Add-Result $i '(all drives)' 'N/A' 0 'To another disk and back' 'no second disk was named (-OtherDisk)' }
        }
        if (-not (Invoke-MoveCase '19d' "To another folder on the same disk, stopped in the middle: undone$(if ($installed) { '; no uninstall meanwhile' })" $sameTo $true -Stop -Uninstall:$installed)) { return }
        if (-not (Invoke-MoveCase '19e' 'To another folder on the same disk' $sameTo $true)) { return }
        if (-not (Invoke-MoveCase '19f' 'And back' $back19 $true)) { return }
        # What was only in the cloud still opens, now from its new registration.
        foreach ($d in $script:MoveDrives) {
            $t = Get-Now
            try {
                $f = 'c19/only in the cloud.txt'
                Assert ((Get-Sha (Read-RunFile $d $f)) -eq (Get-Sha (Text "for the move: $f`r`n"))) 'the content is not what was written'
                Add-Result '19g' $d.Name 'PASS' ((Get-Now) - $t).TotalSeconds 'A file that was only in the cloud opens after the moves' ''
            } catch { Add-Result '19g' $d.Name 'FAIL' ((Get-Now) - $t).TotalSeconds 'A file that was only in the cloud opens after the moves' (Get-ErrorText $_) }
        }
    } finally {
        # Home again, also after a failed case.
        try {
            $s = Get-Status
            if (-not $s.move -and "$($s.sync_root)".TrimEnd('\') -notin $home19, $back19 -and -not (Test-Path -LiteralPath $back19)) {
                $was = "$($s.move_result.id)"
                [void](Invoke-Rpc 'location.move' @{ path = $back19 } 300)
                Wait-Until { try { $x = Get-Status; -not $x.move -and "$($x.move_result.id)" -ne $was } catch { $false } } -TimeoutSec 1800 -What 'the move back to be over'
            }
            Update-DriveFolders
            $now = "$((Get-Status).sync_root)".TrimEnd('\')
            Remove-Item -LiteralPath (Join-Path $now "in no drive $($script:Stamp).txt") -Force -ErrorAction SilentlyContinue
            if ($now -notin $home19, $back19) { [void]$script:Notes.Add("WARNING: the Arborclone folder is at $now, not back at $back19.") }
            elseif ((Test-Path -LiteralPath $aside) -and -not @(Get-ChildItem -LiteralPath $aside -Force).Count) { [IO.Directory]::Delete($aside) }
        } catch { [void]$script:Notes.Add("WARNING: after check 19 the Arborclone folder may not be back at ${home19}: $(Get-ErrorText $_)") }
    }
}

function Invoke-Check8 {
    if ((Test-Wanted '8a')) {
        $ok = @($script:AllDrives | Where-Object { -not $_.Broken })
        $title = 'Moved to the other drive: arrives there, and stays in the first cloud'
        if ($ok.Count -lt 2) {
            foreach ($d in $script:AllDrives) { Add-Result '8a' $d.Name 'SKIP' 0 $title 'needs two drives' }
        } else {
            # Every drive to every other, both ways (with three: Google and
            # Drime as before, and OneDrive in and out, asked 14 Dec). Each
            # file is named for both ends, so no two moves share a name.
            $pairs = @(foreach ($f in $ok) { foreach ($t in $ok) { if ($f -ne $t) { @{ From = $f; To = $t } } } })
            $body = Text "moved from one cloud drive to the other`r`n"
            foreach ($p in $pairs) { $p.T0 = Get-Now; $p.Fail = $null; $p.Mark = Get-ActivityMark; $p.LogFrom = Get-LogLength; $p.Name = "from $($p.From.Name) to $($p.To.Name).txt" }
            foreach ($p in $pairs) { try { New-RunFolder $p.To 'c8'; Write-RunFile $p.From "c8/$($p.Name)" $body } catch { $p.Fail = "$($_.Exception.Message)" } }
            foreach ($p in $pairs) {
                if ($p.Fail) { continue }
                try {
                    Wait-Uploaded $p.From "c8/$($p.Name)" $body.Length $p.Mark
                    Wait-Icon $p.From "c8/$($p.Name)" @(2, 3) 'after its upload'
                    [IO.File]::Move((Get-LocalPath $p.From "c8/$($p.Name)"), (Get-LocalPath $p.To "c8/$($p.Name)"))
                    $p.MovedAt = Get-Now
                } catch { $p.Fail = "$($_.Exception.Message)" }
            }
            foreach ($p in $pairs) {
                if (-not $p.Fail) {
                    try {
                        $n = $p.Name
                        Wait-Until { (Get-CloudFiles $p.To 'c8')[$n] -eq $body.Length } -TimeoutSec 120 -What "the file in the cloud of $($p.To.Name)" -Detail { @(Show-Cloud $p.To 'c8') + @(Show-Stuck $p.To "c8/$n") } -EveryMs 1000
                        Wait-Quiet $p.MovedAt 10
                        Assert ((Get-CloudFiles $p.From 'c8')[$n] -eq $body.Length) "it is gone from the cloud of $($p.From.Name)"
                        Assert (@(Get-OwnTrash $p.From "c8/$n").Count -eq 0) "it went into Arborclone's Trash on $($p.From.Name)"
                        Wait-Until { Test-RunFile $p.From "c8/$n" } -TimeoutSec 60 -What "the file to show again in $($p.From.Name), as a cloud-only file"
                        Assert ((Get-Sha (Read-RunFile $p.To "c8/$n")) -eq (Get-Sha $body)) 'the moved file does not have its content'
                    } catch { $p.Fail = "$($_.Exception.Message)" }
                }
                $secs = ((Get-Now) - $p.T0).TotalSeconds
                if ($p.Fail) { Add-Result '8a' "$($p.From.Name) > $($p.To.Name)" 'FAIL' $secs $title $p.Fail (@(Get-FailureContext $p.From $p.Mark $p.LogFrom 'c8') + @(Get-FailureContext $p.To $p.Mark $p.LogFrom 'c8')) }
                else { Add-Result '8a' "$($p.From.Name) > $($p.To.Name)" 'PASS' $secs $title "to $($p.To.Name); in both clouds afterwards" }
            }
        }
    }
    $v1 = Text "before the pause`r`n"
    $v2 = Text "edited while the drive was paused`r`n"
    Invoke-Check -Id '8b' -Title 'Pause holds an edit back; Resume sends it' -Stages @(
        { param($D, $S, $V) $S.Folder = 'c8p'; $S.Rel = 'c8p/held back.txt'; Write-RunFile $D $S.Rel $v1 },
        {
            param($D, $S, $V)
            Wait-Uploaded $D $S.Rel $v1.Length $S.Mark
            Suspend-Drive $D
            $S.Mark2 = Get-ActivityMark
            Write-RunFile $D $S.Rel $v2
            $S.EditedAt = Get-Now
        },
        {
            param($D, $S, $V)
            Wait-Quiet $S.EditedAt 20
            $up = @(Get-Act $D $S.Rel 'upload' $S.Mark2)
            Assert ($up.Count -eq 0) 'the edit was uploaded while the drive was paused'
            Assert ((Get-CloudFiles $D 'c8p')['held back.txt'] -eq $v1.Length) "the cloud copy changed while the drive was paused: $(Show-Cloud $D 'c8p')"
            Resume-Drive $D
        },
        {
            param($D, $S, $V)
            Wait-Uploaded $D $S.Rel $v2.Length $S.Mark2
            Assert ((Get-CloudSha $D $S.Rel) -eq (Get-Sha $v2)) 'the cloud copy does not have the edit'
            $S.Note = 'held for 20 s while paused; uploaded after Resume'
        }
    )
    Invoke-Check -Id '8c' -Title 'Disconnect and connect again: resumes with no uploads, downloads or conflicts' -Stages @(
        {
            param($D, $S, $V)
            $S.Folder = 'c8p'
            $S.Rel = 'c8p/held back.txt'
            Assert (Test-RunFile $D $S.Rel) "the file this check uses ($($S.Rel)) is not there"
            Wait-Until { @(Get-RunOps $D '').Count -eq 0 } -TimeoutSec 120 -What 'the drive to be idle before disconnecting' -Detail { Show-Stuck $D '' }
            $S.Before = Get-Sha (Read-RunFile $D $S.Rel)
            $S.Mark2 = Get-ActivityMark
            $script:Disconnected[$D.Id] = $true
            [void](Invoke-Rpc 'drive.remove' @{ drive_id = $D.Id } 300)
            Wait-Until { "$((Get-DriveNow $D).state)" -eq 'disconnected' } -TimeoutSec 60 -What 'the drive to be disconnected'
            Assert (Test-RunFile $D $S.Rel) 'a downloaded file did not stay in the folder after Disconnect'
            Assert ((Get-Sha (Read-RunFile $D $S.Rel)) -eq $S.Before) 'a downloaded file changed at Disconnect'
            [void](Invoke-Rpc 'drive.connect' @{ drive_id = $D.Id } 300)
            $script:Disconnected.Remove($D.Id)
        },
        {
            param($D, $S, $V)
            Wait-Until { "$((Get-DriveNow $D).state)" -eq 'connected' } -TimeoutSec 60 -What 'the drive to be connected again'
            Invoke-Refresh $D
            Wait-Until { @(Get-RunOps $D '').Count -eq 0 } -TimeoutSec 180 -What 'the drive to be idle after connecting again' -Detail { Show-Stuck $D '' }
            $S.BackAt = Get-Now
        },
        {
            param($D, $S, $V)
            Wait-Quiet $S.BackAt 15
            $moved = @(Get-Act $D '' @('upload', 'download', 'conflict') $S.Mark2 -WholeDrive)
            Assert ($moved.Count -eq 0) "after connecting again: $((@($moved | Select-Object -First 4 | ForEach-Object { $_.line })) -join ' / ')"
            Assert (@(Get-OwnConflicts $D '').Count -eq 0) 'a conflict appeared after connecting again'
            Assert ((Get-Sha (Read-RunFile $D $S.Rel)) -eq $S.Before) 'the file changed over the disconnect'
            $c = Get-CloudFiles $D 'c8p'
            Assert ($c.ContainsKey('held back.txt')) "the cloud copy is gone: $(Show-Cloud $D 'c8p')"
            Wait-Icon $D $S.Rel @(2, 3) 'after connecting again'
            $S.Note = 'no uploads, downloads or conflicts on the whole drive'
        }
    )
    # Renaming a drive: its folder in the Arborclone folder is renamed, as in
    # Explorer. The drive takes the folder's name (D-022); the cloud is not
    # touched. Renamed back before the check ends.
    Invoke-Check -Id '8d' -Title 'The drive''s folder renamed: the drive takes the new name, nothing uploaded, downloaded or lost; and back' -Stages @(
        {
            param($D, $S, $V)
            $S.Folder = 'c8p'
            $S.Rel = 'c8p/held back.txt'
            Assert (Test-RunFile $D $S.Rel) "the file this check uses ($($S.Rel)) is not there"
            Wait-Until { @(Get-RunOps $D '').Count -eq 0 } -TimeoutSec 120 -What 'the drive to be idle before its folder is renamed' -Detail { Show-Stuck $D '' }
            $S.Before = Get-Sha (Read-RunFile $D $S.Rel)
            $S.Mark2 = Get-ActivityMark
            # What earlier checks left in the Trash is not this check's.
            $S.TrashBefore = @(Get-OwnTrash $D '' | ForEach-Object { [int64]$_.id })
            $S.OldName = $D.Name
            $S.NewName = "$($D.Name) renamed"
            $S.NewFolder = Join-Path (Split-Path $D.Folder -Parent) $S.NewName
            Assert (-not (Test-Path -LiteralPath $S.NewFolder)) "$($S.NewFolder) exists already"
            $script:Renamed[$D.Id] = @{ From = $S.NewFolder; Back = (Split-Path $D.Folder -Leaf) }
            Rename-Item -LiteralPath $D.Folder -NewName $S.NewName
        },
        {
            param($D, $S, $V)
            Wait-Until { $n = Get-DriveNow $D; "$($n.name)" -eq $S.NewName -and "$($n.folder)".TrimEnd('\') -eq $S.NewFolder } -TimeoutSec 60 -What "the drive to be named '$($S.NewName)' with the folder $($S.NewFolder)" -Detail { $n = Get-DriveNow $D; "now: name '$($n.name)', folder $($n.folder), $($n.state)" }
            $n = Get-DriveNow $D
            Assert ("$($n.state)" -eq 'connected') "the drive is $($n.state) after its folder was renamed"
            Assert ("$($n.cloud_folder)".Trim('/') -eq $D.CloudFolder) "its cloud folder changed from '$($D.CloudFolder)' to '$($n.cloud_folder)'"
            $moved = Join-Path (Join-Path $S.NewFolder $script:RunName) 'c8p\held back.txt'
            Assert (Test-Path -LiteralPath $moved) "the file is not in the renamed folder ($moved)"
            Assert ((Get-Sha ([IO.File]::ReadAllBytes($moved))) -eq $S.Before) 'the file changed when the drive folder was renamed'
            Assert ((Get-CloudFiles $D 'c8p').ContainsKey('held back.txt')) "the cloud copy is gone: $(Show-Cloud $D 'c8p')"
            $S.RenamedAt = Get-Now
        },
        {
            param($D, $S, $V)
            Wait-Quiet $S.RenamedAt 10
            Rename-Item -LiteralPath $S.NewFolder -NewName $script:Renamed[$D.Id].Back
            Wait-Until { $n = Get-DriveNow $D; "$($n.name)" -eq $S.OldName -and "$($n.folder)".TrimEnd('\') -eq $D.Folder.TrimEnd('\') } -TimeoutSec 60 -What "the drive to be named '$($S.OldName)' again" -Detail { $n = Get-DriveNow $D; "now: name '$($n.name)', folder $($n.folder), $($n.state)" }
            $script:Renamed.Remove($D.Id)
            $S.BackAt = Get-Now
        },
        {
            param($D, $S, $V)
            Wait-Until { @(Get-RunOps $D '').Count -eq 0 } -TimeoutSec 120 -What 'the drive to be idle after the renames' -Detail { Show-Stuck $D '' }
            Wait-Quiet $S.BackAt 12
            $n = Get-DriveNow $D
            Assert ("$($n.state)" -eq 'connected') "the drive is $($n.state) after its folder was renamed back"
            $moved = @(Get-Act $D '' @('upload', 'download', 'conflict') $S.Mark2 -WholeDrive)
            Assert ($moved.Count -eq 0) "after the renames: $((@($moved | Select-Object -First 4 | ForEach-Object { $_.line })) -join ' / ')"
            Assert ((Get-Sha (Read-RunFile $D $S.Rel)) -eq $S.Before) 'the file changed over the renames'
            Assert ((Get-CloudFiles $D 'c8p').ContainsKey('held back.txt')) "the cloud copy is gone: $(Show-Cloud $D 'c8p')"
            $new = @(Get-OwnTrash $D '' | Where-Object { $S.TrashBefore -notcontains [int64]$_.id })
            Assert ($new.Count -eq 0) "went to the Trash over the renames: $((@($new | Select-Object -First 4 | ForEach-Object { $_.path })) -join ', ')"
            Wait-Icon $D $S.Rel @(2, 3) 'after the renames'
            $S.Note = "named '$($S.NewName)' and back; no uploads, downloads or conflicts on the whole drive"
        }
    )
}

# ---------------------------------------------------------------------
# After the checks: copies for the report, then cleanup, then check 9.

function Save-Evidence {
    $dir = Join-Path $script:OutDir 'logs'
    [void](New-Item -ItemType Directory -Path $dir -Force)
    try {
        $src = Join-Path $script:StateDir 'logs'
        if (Test-Path -LiteralPath $src) { Copy-Item -Path (Join-Path $src '*') -Destination $dir -Recurse -Force -ErrorAction SilentlyContinue }
        Get-ChildItem -LiteralPath $script:StateDir -Filter 'state.db*' -ErrorAction SilentlyContinue | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $dir -Force -ErrorAction SilentlyContinue }
        $enc = New-Object System.Text.UTF8Encoding($false)
        foreach ($m in 'status', 'drive.list', 'activity', 'ops', 'trash.list', 'conflicts.list', 'attention') {
            try {
                $p = if ($m -eq 'activity') { @{ limit = 1000 } } elseif ($m -eq 'conflicts.list') { @{ all = $true } } else { @{} }
                [IO.File]::WriteAllText((Join-Path $dir "$m.json"), (ConvertTo-Json @(Invoke-Rpc $m $p) -Depth 8), $enc)
            } catch { }
        }
        $lines = foreach ($e in $script:StatusLog) { "$($e.At.ToString('HH:mm:ss'))  $($e.State)  failed=$($e.Failed) conflicts=$($e.Conflicts) not-synced=$($e.Unsyncable) on-hold=$($e.Held)" }
        [IO.File]::WriteAllLines((Join-Path $dir 'status-during-the-run.txt'), [string[]]@($lines), $enc)
    } catch { [void]$script:Notes.Add("Copying the logs failed: $($_.Exception.Message)") }
}

# What this run sent to the Windows Recycle Bin (files Arborclone removed
# here because they were deleted in the cloud): only entries that came from
# a run folder are removed.
function Clear-OwnRecycleBin {
    $removed = 0
    try {
        $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $vols = @($script:AllDrives | ForEach-Object { [IO.Path]::GetPathRoot($_.Folder) } | Sort-Object -Unique)
        foreach ($v in $vols) {
            $bin = Join-Path $v ('$Recycle.Bin\' + $sid)
            if (-not (Test-Path -LiteralPath $bin)) { continue }
            foreach ($i in @(Get-ChildItem -LiteralPath $bin -Force -Filter '$I*' -ErrorAction SilentlyContinue)) {
                try {
                    $b = [IO.File]::ReadAllBytes($i.FullName)
                    if ($b.Length -lt 28) { continue }
                    $ver = [BitConverter]::ToInt64($b, 0)
                    if ($ver -eq 2) { $n = [BitConverter]::ToInt32($b, 24); $orig = [Text.Encoding]::Unicode.GetString($b, 28, [Math]::Max(0, [Math]::Min($b.Length - 28, $n * 2))) }
                    else { $orig = [Text.Encoding]::Unicode.GetString($b, 24, $b.Length - 24) }
                    $orig = $orig.Trim([char]0)
                    if (-not (Test-InRunLocal $orig)) { continue }
                    $data = Join-Path $bin ('$R' + $i.Name.Substring(2))
                    if (Test-Path -LiteralPath $data) { Remove-Item -LiteralPath $data -Force -Recurse }
                    Remove-Item -LiteralPath $i.FullName -Force
                    $removed++
                } catch { }
            }
        }
    } catch { }
    return $removed
}

function Restore-Drives {
    foreach ($d in $script:AllDrives) {
        # A drive folder check 8d renamed and could not rename back.
        try {
            $r = $script:Renamed[$d.Id]
            if ($r) {
                if ((Test-Path -LiteralPath $r.From) -and -not (Test-Path -LiteralPath $d.Folder)) {
                    Rename-Item -LiteralPath $r.From -NewName $r.Back
                    Wait-Until { "$((Get-DriveNow $d).name)" -eq $d.Name } -TimeoutSec 60 -What 'the drive to have its own name again'
                }
                $script:Renamed.Remove($d.Id)
            }
        } catch { [void]$script:Notes.Add("$($d.Name): its folder may still be named '$(Split-Path $r.From -Leaf)'; rename it back to '$($r.Back)' in the Arborclone folder: $($_.Exception.Message)") }
        try { if ($script:Paused[$d.Id]) { Resume-Drive $d } } catch { [void]$script:Notes.Add("$($d.Name) may still be paused: $($_.Exception.Message)") }
        try {
            if ($script:Disconnected[$d.Id]) { [void](Invoke-Rpc 'drive.connect' @{ drive_id = $d.Id } 300); $script:Disconnected.Remove($d.Id) }
        } catch { [void]$script:Notes.Add("$($d.Name) may still be disconnected (connect it again from the tray): $($_.Exception.Message)") }
    }
}

# Whether the run's folder is on this PC. (Asked of .NET as well: Windows
# PowerShell 5.1 does not see every path longer than 260 characters.)
function Test-RunLocalThere($D) {
    return (Test-Path -LiteralPath $D.RunLocal) -or [IO.Directory]::Exists('\\?\' + $D.RunLocal)
}

# Remove the run's folder here. Paths longer than 260 characters, which
# Remove-Item in Windows PowerShell 5.1 leaves behind (as in the 8 Dec
# run), go with cmd's rd on the long form of the path.
function Remove-RunLocal($D) {
    if (-not (Test-RunLocalThere $D)) { return }
    if (-not (Test-InRunLocal $D.RunLocal)) { throw 'not a run folder' }
    for ($i = 0; $i -lt 5 -and (Test-RunLocalThere $D); $i++) {
        Remove-Item -LiteralPath $D.RunLocal -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-RunLocalThere $D) {
            [void](Start-Tool (Join-Path $env:SystemRoot 'System32\cmd.exe') @('/d', '/c', 'rd', '/s', '/q', ('\\?\' + $D.RunLocal)) 120)
        }
        if (Test-RunLocalThere $D) { Start-Sleep -Milliseconds 800 }
    }
}

# 9. Remove what the run made, then: Up to date, nothing needing attention.
function Invoke-Cleanup {
    $title = 'The run''s folder is gone from this PC, the cloud and the Trash'
    foreach ($d in $script:AllDrives) {
        $t = Get-Now
        if ($KeepRunFolder) { Add-Result '9a' $d.Name 'SKIP' 0 $title "kept for inspection: $($d.RunLocal) and $($script:RunName) in the cloud folder"; continue }
        $left = @()
        try {
            # Conflicts of this run that are still open are marked done, as
            # the Conflicts window's button does.
            foreach ($c in @(Get-OwnConflicts $d '')) { [void](Invoke-Rpc 'conflicts.resolve' @{ id = [int64]$c.id }) }
            Wait-Until { @(Get-RunOps $d '').Count -eq 0 } -TimeoutSec 120 -What 'the drive to be idle before cleaning up' -Detail { Show-Stuck $d '' }
            $wasHere = Test-RunLocalThere $d
            Remove-RunLocal $d
            # The deletes arrive in Arborclone's Trash; "Delete selected from
            # the cloud" on exactly those entries, for as long as any of it
            # is still going on.
            $e = Wait-TrashEmptied -Trash { Watch-Status; Get-OwnTrash $d '' } -Ops { Get-RunOps $d '' } -Empty {
                param($Own)
                Invoke-Rpc 'trash.empty' @{ confirm = $true; ids = @($Own | ForEach-Object { [int64]$_.id }) } 600
            } -Again { if (Test-RunLocalThere $d) { Remove-RunLocal $d; $true } else { $false } }
            # Recorded before the kit removes anything itself.
            $probe = Invoke-Rclone @('lsjson', '--max-depth', '1', (Get-CloudPath $d '')) 120
            $took = if ($null -eq $e.FirstSec) { 'nothing of it came into the Trash' } else { "in the Trash after {0:0.0} s, emptied in {1:0.0} s ({2} entries)" -f $e.FirstSec, $e.EmptySec, $e.Entries }
            [void]$script:Notes.Add("$($d.Name): Empty Trash: $took.")
            $done = 'Empty Trash removes the run''s folder from the cloud'
            if (-not $e.Done) { Add-Result '9c' $d.Name 'FAIL' ((Get-Now) - $t).TotalSeconds $done "$($e.Why); $took" }
            elseif ($probe.Code -eq 3) { Add-Result '9c' $d.Name $(if ($null -eq $e.FirstSec) { 'SKIP' } else { 'PASS' }) ((Get-Now) - $t).TotalSeconds $done $took }
            elseif ($probe.Code -ne 0) { Add-Result '9c' $d.Name 'FAIL' ((Get-Now) - $t).TotalSeconds $done "could not ask the cloud: $(Get-LastLine $probe.Err)" }
            elseif (-not $wasHere) { Add-Result '9c' $d.Name 'SKIP' ((Get-Now) - $t).TotalSeconds $done 'the folder was not on this PC, so nothing was deleted here' }
            else { Add-Result '9c' $d.Name 'FAIL' ((Get-Now) - $t).TotalSeconds $done "Arborclone has nothing left to do, and the folder is still in the cloud; $took" }
            # What Arborclone did not remove (it never knew it, or kept it
            # because it changed): the run's own cloud folder is removed
            # with rclone, and Arborclone is told to look.
            $purged = $false
            if ($probe.Code -eq 0) {
                $was = @(try { @($probe.Out | ConvertFrom-Json) | ForEach-Object { $_.Name } } catch { })
                [void]$script:Notes.Add("$($d.Name): after Arborclone's Trash was emptied, the run's cloud folder still held $(if ($was.Count) { $was -join ', ' } else { 'nothing listed' }); the kit removed it with rclone.")
                $r = Invoke-Rclone @('purge', (Get-CloudPath $d '')) 300
                if ($r.Code -ne 0 -and $r.Code -ne 3) { $left += "the cloud folder $($script:RunName) could not be removed: $(Get-LastLine $r.Err)" }
                else { $purged = $true }
                Invoke-Refresh $d
            }
            Wait-Until { @(Get-RunOps $d '').Count -eq 0 } -TimeoutSec 120 -What 'the drive to be idle after cleaning up' -Detail { Show-Stuck $d '' }
            # Removing it outside Arborclone can leave a one-folder drive's
            # cloud folder empty: Arborclone then says the drive shows nothing
            # (D-061), rightly, since files it knew went from the cloud
            # without it. The kit emptied it on purpose and answers as a
            # person would, with "I emptied it".
            # (Answered in Invoke-FinalStatus, which waits for it.)
            if ($purged) { $script:KitEmptied[[int64]$d.Id] = $d.Name }
        } catch { $left += "$($_.Exception.Message)" }
        # Looked at whatever happened above (in the 8 Dec run a step before
        # this failed, the folder stayed on both sides and the report did
        # not say so): the run's folder must be gone here and in the cloud.
        try { Remove-RunLocal $d } catch { $left += "$($_.Exception.Message)" }
        try {
            if (Test-RunLocalThere $d) { $left += "NOT CLEANED UP: the folder $($d.RunLocal) is still on this PC" }
            $probe = Invoke-Rclone @('lsjson', '--max-depth', '1', (Get-CloudPath $d '')) 120
            if ($probe.Code -eq 0) { $left += "NOT CLEANED UP: the folder $($script:RunName) is still in the cloud folder of $($d.Name)" }
            elseif ($probe.Code -ne 3) { $left += "could not ask the cloud whether $($script:RunName) is gone from $($d.Name): $(Get-LastLine $probe.Err)" }
            $own = @(Get-OwnTrash $d '')
            if ($own.Count) { $left += "$($own.Count) of this run's items are still in Arborclone's Trash (delete or restore them there): $((@($own | Select-Object -First 3 | ForEach-Object { $_.path })) -join ', ')" }
        } catch { $left += "$($_.Exception.Message)" }
        if ($left.Count) { Add-Result '9a' $d.Name 'FAIL' ((Get-Now) - $t).TotalSeconds $title ($left -join '; ') }
        else { Add-Result '9a' $d.Name 'PASS' ((Get-Now) - $t).TotalSeconds $title 'looked: not on this PC, not in the cloud folder, not in Arborclone''s Trash (deleted items are in the service''s own trash, where it has one)' }
    }
    $n = Clear-OwnRecycleBin
    if ($n) { [void]$script:Notes.Add("Removed $n of this run's files from the Windows Recycle Bin (files Arborclone put there when they were deleted in the cloud).") }
    # Entries in the Trash that were there before the run are untouched.
    $now = @(@(Invoke-Rpc 'trash.list') | ForEach-Object { [int64]$_.id })
    $gone = @($script:TrashBefore | Where-Object { $now -notcontains $_ })
    if ($gone.Count) { [void]$script:Notes.Add("WARNING: $($gone.Count) Trash entries from before the run are no longer listed.") }
}

# A drive whose cloud folder the kit emptied with rclone (Invoke-Cleanup):
# Arborclone's "shows nothing in the cloud" for it is answered with "I emptied
# it", once, and said in the report's notes.
$script:KitEmptied = @{}
function Confirm-KitEmptied {
    if (-not $script:KitEmptied.Count) { return }
    foreach ($it in @(@((Invoke-Rpc 'attention').items) | Where-Object { $_.kind -eq 'empty' })) {
        $id = [int64]$it.drive_id
        if (-not $script:KitEmptied.ContainsKey($id)) { continue }
        [void](Invoke-Rpc 'drive.emptied_ok' @{ drive_id = $id })
        [void]$script:Notes.Add("$($script:KitEmptied[$id]): Arborclone said ""$($it.title)"" after the kit removed the run's folder outside it; the kit answered ""I emptied it"".")
        $script:KitEmptied.Remove($id)
    }
}

# Check 14 (SERVICE-BATCH 1.7): Save a report, then look through it for
# what must never be in one: the run folder's names and the names of the
# files the run made (those renamed or deleted since too, and every name in
# rclone's logs), the tester's and the computer's names and the clouds'
# accounts, and every
# token, key and password in Arborclone's rclone file and the tester's own.
# The secrets are read only to compare, and none is ever printed: a find is
# told by where it was found, not what it was.
function Invoke-Check14 {
    if (-not (Test-Wanted '14')) { return }
    $t = Get-Now
    $title = 'Save a report: the run''s names, the accounts and the tokens are not in it'
    $tmp = Join-Path $script:OutDir 'tmp'
    $zip = Join-Path $tmp 'report-check.zip'
    $open = Join-Path $tmp 'report-check'
    $detailed = $false
    try {
        New-Item -ItemType Directory -Force -Path $tmp | Out-Null
        # With detailed logging rclone writes everything it is asked: a file
        # made, renamed and deleted meanwhile must not show either.
        $made = @()
        $D = @($script:AllDrives | Where-Object { -not $_.Broken })[0]
        if ($D) {
            $before = [bool](Invoke-Rpc 'settings.get').detailed_logging
            [void](Invoke-Rpc 'settings.set' @{ detailed_logging = $true })
            $detailed = -not $before
            $one = "c14/qzxfolder in brackets (2)/qzxfirst's, one $($script:Stamp).txt"
            $two = "c14/qzxfolder in brackets (2)/qzxsecond & last $($script:Stamp).txt"
            $made = @('qzxfolder', 'qzxfirst', 'qzxsecond')
            $bytes = Text 'For the report.'
            $mark = Get-ActivityMark
            Write-RunFile $D $one $bytes
            Wait-Uploaded $D $one $bytes.Length $mark 120
            Rename-RunFile $D $one $two
            Wait-Until { (Get-CloudFiles $D (Split-Path $two -Parent)).ContainsKey((Split-Path $two -Leaf)) } -TimeoutSec 90 -What 'the renamed file in the cloud' -EveryMs 1000
            Remove-RunFile $D $two
            Start-Sleep -Seconds 3
        }
        $r = Invoke-Rpc 'report.save' @{ path = $zip }
        Assert (Test-Path -LiteralPath $zip) "no report at $zip ($r)"
        Expand-Archive -LiteralPath $zip -DestinationPath $open -Force
        $entries = @(Get-ChildItem -LiteralPath $open -Recurse -File)
        Assert (@($entries | Where-Object { $_.Name -eq 'summary.json' }).Count -eq 1) 'no summary.json in the report'
        Assert (@($entries | Where-Object { $_.Name -like 'daemon-*.log' }).Count -ge 1) 'no log of the service in the report'
        Assert (@($entries | Where-Object { $_.Name -like '*.conf' }).Count -eq 0) 'an rclone file is in the report'
        $texts = @{}
        foreach ($e in $entries) { $texts[$e.FullName.Substring($open.Length + 1)] = [IO.File]::ReadAllText($e.FullName) }
        # What to look for: label (printed) and text (never printed).
        $look = New-Object System.Collections.ArrayList
        [void]$look.Add(@{ Label = "the run folder's name $($script:RunName)"; Text = $script:RunName })
        $words = @{}
        foreach ($d in $script:AllDrives) {
            if (-not (Test-Path -LiteralPath $d.RunLocal)) { continue }
            foreach ($i in @(Get-ChildItem -LiteralPath $d.RunLocal -Recurse -Force -ErrorAction SilentlyContinue)) {
                $stem = [IO.Path]::GetFileNameWithoutExtension($i.Name)
                # Long enough, and not something a code could be.
                if ($stem.Length -ge 5 -and $stem -notmatch '^[0-9a-f-]+$') { $words[$stem] = $true }
            }
        }
        foreach ($w in $made) { $words[$w] = $true }
        foreach ($w in $words.Keys) { [void]$look.Add(@{ Label = "the name ""$w"" made by this run"; Text = $w; Name = $true }) }
        # Every name in the logs the report was made from, whole, and without
        # its ending when that is not one plain word (a word of a message).
        $logged = @{}
        foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $script:StateDir 'logs') -Filter 'rclone*.log' -File)) {
            $fs = New-Object System.IO.FileStream($f.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
            try { $lines = (New-Object System.IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n" } finally { $fs.Dispose() }
            foreach ($n in (Get-RcloneLogNames $lines)) {
                if ($n.Length -ge 5 -and $n -match '[^A-Za-z]' -and $n -notmatch '^[0-9a-f-]+$') { $logged[$n] = $true }
                # Not .NET's own: it refuses names only a cloud can hold (new|.txt).
                $stem = $n -replace '(?<=.)\.[^.]*$', ''
                if ($stem.Length -ge 5 -and $stem -match '[^A-Za-z]' -and $stem -notmatch '^[0-9a-f-]+$') { $logged[$stem] = $true }
            }
        }
        # "from the cloud.txt": without its ending these are also the
        # service's own words ("deleted the file ... from the cloud").
        $logged.Remove('from the cloud')
        foreach ($w in $logged.Keys) { if (-not $words.ContainsKey($w)) { [void]$look.Add(@{ Label = "the name ""$w"" in rclone's log"; Text = $w; Name = $true }) } }
        foreach ($d in @(Invoke-Rpc 'drive.list')) {
            if ("$($d.account)".Length -ge 3) { [void]$look.Add(@{ Label = "the account of $($d.name)"; Text = "$($d.account)" }) }
        }
        [void]$look.Add(@{ Label = 'the tester''s Windows user name'; Text = $env:USERNAME })
        [void]$look.Add(@{ Label = 'the computer''s name'; Text = $env:COMPUTERNAME })
        $files = @(Get-RunRcloneFiles)
        $secrets = 0
        foreach ($f in $files) {
            if (-not (Test-Path -LiteralPath $f)) { continue }
            $section = ''
            foreach ($line in [IO.File]::ReadAllLines($f)) {
                if ($line -match '^\s*\[(.+)\]\s*$') { $section = $Matches[1]; continue }
                if ($line -notmatch '^\s*([A-Za-z_]+)\s*=\s*(.+?)\s*$') { continue }
                $key = $Matches[1]; $value = $Matches[2]
                if ($key -notmatch '(?i)token|pass|secret|key|client_id') { continue }
                $parts = @($value)
                if ($value.StartsWith('{')) {
                    $parts = @([regex]::Matches($value, '"(access_token|refresh_token|id_token)"\s*:\s*"([^"]+)"') | ForEach-Object { $_.Groups[2].Value })
                }
                foreach ($v in $parts) {
                    if ($v.Length -lt 12) { continue }
                    $secrets++
                    [void]$look.Add(@{ Label = "a $key of [$section] in $(Split-Path (Split-Path $f -Parent) -Leaf)\rclone.conf"; Text = $v })
                    # Its first 16 characters too: a token cut short in a log.
                    if ($v.Length -gt 24) { [void]$look.Add(@{ Label = "the start of a $key of [$section]"; Text = $v.Substring(0, 16) }) }
                }
            }
        }
        # Every place, not the first only.
        $found = Find-InReport $texts $look
        Assert ($found.Count -eq 0) ($found -join '; ')
        # Nothing private in it: kept with the run's own report.
        Copy-Item -LiteralPath $zip -Destination (Join-Path $script:OutDir 'saved-report.zip') -Force
        $emptyOne = if ($words.ContainsKey([IO.Path]::GetFileNameWithoutExtension($script:EmptyFile))) { 'the empty file''s among them' } else { 'the empty file was not made in this run' }
        Add-Result '14' '(all drives)' 'PASS' ((Get-Now) - $t).TotalSeconds $title "$($entries.Count) file(s); looked for $($look.Count) things, $($words.Count) of them names this run made ($emptyOne), $($logged.Count) names in rclone's logs, $secrets of them secrets; none found"
    } catch {
        Add-Result '14' '(all drives)' 'FAIL' ((Get-Now) - $t).TotalSeconds $title (Get-ErrorText $_)
    } finally {
        if ($detailed) { try { [void](Invoke-Rpc 'settings.set' @{ detailed_logging = $false }) } catch { Say "Detailed logging could not be turned off: $(Get-ErrorText $_)" } }
        Remove-Item -LiteralPath $zip -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $open -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# Check 15 (SERVICE-BATCH 1.1): Open on the web. The address Arborclone
# gives for each drive has the form checked on 21 Dec (D-091), and for a
# one-folder drive it names the folder's own ID, read here through the
# kit's rclone. No browser is opened.
# Check 17 (SERVICE-BATCH 3.2): with the default, Never, the Trash never
# empties itself: the setting is Never and no activity row of the round
# says it emptied by itself. Deleting is the kit's own Empty Trash, by ID.
function Invoke-Check17 {
    if (-not (Test-Wanted '17')) { return }
    $title = 'Empty the Trash by itself: Never by default, and nothing emptied by itself in the round'
    $t = Get-Now
    try {
        $days = (Invoke-Rpc 'settings.get').trash_auto_empty_days
        Assert ($null -eq $days) "the Trash empties itself after $days days, not Never"
        $rows = @(@(Invoke-Rpc 'activity' @{ limit = 5000 }) | Where-Object { $_ -and [int64]$_.id -gt $script:ActivityAtStart -and "$($_.message) $($_.line)" -match 'by itself' })
        Assert ($rows.Count -eq 0) "the Trash emptied itself: $((@($rows | ForEach-Object { $_.message })) -join ' / ')"
        Add-Result '17' '(all drives)' 'PASS' ((Get-Now) - $t).TotalSeconds $title 'Never; no row of the round says the Trash emptied itself'
    } catch {
        Add-Result '17' '(all drives)' 'FAIL' ((Get-Now) - $t).TotalSeconds $title (Get-ErrorText $_)
    }
}

# Check 18 (SERVICE-BATCH 3.4): Check for updates against the real GitHub
# (one read of its public list of releases, no account). The switch is on
# by default; the answer names this build as the latest or a newer one by
# its release page on GitHub.
function Invoke-Check18 {
    if (-not (Test-Wanted '18')) { return }
    $title = 'Check for updates asks GitHub and gets an answer'
    $t = Get-Now
    try {
        $answer = Get-UpdateAnswer (Invoke-Rpc 'settings.get').update_check { Invoke-Rpc 'update.check' @{} 60 } $script:LocalMode ([bool]$InstalledCopy)
        if ($answer.Status -eq 'N/A') {
            Add-Result '18' '(all drives)' 'N/A' ((Get-Now) - $t).TotalSeconds $title $answer.Why
            return
        }
        $r = $answer.Reply
        if ($r.latest) {
            Add-Result '18' '(all drives)' 'PASS' ((Get-Now) - $t).TotalSeconds $title 'GitHub answered: this is the latest version'
        } else {
            Assert ("$($r.url)" -like 'https://github.com/seantoler/Arborclone/releases/tag/*') "a newer version without its release page: $($r | ConvertTo-Json -Compress)"
            Add-Result '18' '(all drives)' 'PASS' ((Get-Now) - $t).TotalSeconds $title "GitHub answered: $($r.version) is newer ($($r.url))"
        }
    } catch {
        Add-Result '18' '(all drives)' 'FAIL' ((Get-Now) - $t).TotalSeconds $title (Get-ErrorText $_)
    }
}

function Invoke-Check15 {
    if (-not (Test-Wanted '15')) { return }
    $title = 'Open on the web: the address names the drive''s own folder (or the service''s page)'
    foreach ($d in $script:AllDrives) {
        $t = Get-Now
        try {
            $url = "$((Invoke-Rpc 'drive.web_url' @{ drive_id = $d.Id }).url)"
            $pages = @{ drive = 'https://drive.google.com/drive/my-drive'; onedrive = 'https://onedrive.live.com/'; drime = 'https://app.drime.cloud/drive' }
            if (-not $d.CloudFolder -or $d.Type -eq 'drime') {
                $want = $pages[$d.Type]
                $how = if ($d.CloudFolder) { 'Drime gives no folder address: its drive page' } else { 'the whole cloud: the service''s page' }
            } else {
                $parent = if ($d.CloudFolder.Contains('/')) { $d.CloudFolder.Substring(0, $d.CloudFolder.LastIndexOf('/')) } else { '' }
                $leaf = Split-Path $d.CloudFolder -Leaf
                $r = Invoke-Rclone @('lsjson', '--dirs-only', '--max-depth', '1', "$($d.Remote):$parent") 120
                Assert ($r.Code -eq 0) "could not list the folder around $($d.CloudFolder): $(Get-LastLine $r.Err)"
                $answer = Get-FolderIdAnswer $r.Out $leaf $script:LocalMode
                if ($answer.Status -eq 'N/A') {
                    Assert (-not $url) "it gave '$url' for a local test folder, which has no page"
                    Add-Result '15' $d.Name 'N/A' ((Get-Now) - $t).TotalSeconds $title $answer.Why
                    continue
                }
                Assert ($answer.Status -eq 'ID') $answer.Why
                $id = $answer.Id
                $want = switch ($d.Type) {
                    'drive' { "https://drive.google.com/drive/folders/$id" }
                    'onedrive' { $dr, $it = $id -split '#', 2; "https://onedrive.live.com?cid=$($dr.ToLowerInvariant())&id=$it" }
                    default { $null }
                }
                $how = "the folder's ID $id"
            }
            Assert ($url -ceq "$want") "it gave '$url', expected '$want'"
            Add-Result '15' $d.Name 'PASS' ((Get-Now) - $t).TotalSeconds $title "$url ($how)"
        } catch {
            Add-Result '15' $d.Name 'FAIL' ((Get-Now) - $t).TotalSeconds $title (Get-ErrorText $_)
        }
    }
}

function Invoke-FinalStatus {
    $t = Get-Now
    $title = 'At the end: "Up to date", nothing needing attention'
    try {
        Wait-Until {
            Confirm-KitEmptied
            "$((Get-Status).state)" -eq 'Up to date'
        } -TimeoutSec 120 -What 'the status to be "Up to date"' -Detail {
            $s = Get-Status
            $a = @((Invoke-Rpc 'attention').items | ForEach-Object { "$($_.title)" })
            @("it says ""$($s.state)"" (waiting: $($s.pending), failed: $($s.failed), conflicts: $($s.conflicts), not synced: $($s.unsyncable))") + $a
        }
        $s = Get-Status
        $items = @((Invoke-Rpc 'attention').items)
        Assert ($items.Count -eq 0) "something needs attention: $((@($items | ForEach-Object { $_.title })) -join ' / ')"
        Add-Result '9b' '(all drives)' 'PASS' ((Get-Now) - $t).TotalSeconds $title "Trash ($($s.trash.count)), Conflicts ($($s.conflicts))"
    } catch {
        Add-Result '9b' '(all drives)' 'FAIL' ((Get-Now) - $t).TotalSeconds $title "$($_.Exception.Message)"
    }
}

# -CleanUpEarlierRuns: the run folders at the top of each test drive's
# cloud folder that an earlier run left (named as the kit names a run's
# folder, and only those), each removed by Invoke-Cleanup as if it were
# this run's, then the service's own trash emptied of it through the guard
# (Clear-LargeFromServiceTrash, D-064). Returns how many could not be removed.
function Invoke-CleanupEarlier {
    $left = 0
    $drives = @($script:AllDrives)
    $script:TrashBefore = @(@(Invoke-Rpc 'trash.list') | ForEach-Object { [int64]$_.id })
    foreach ($d in $drives) {
        $base = "$($d.Remote):"
        if ($d.CloudFolder) { $base += "$($d.CloudFolder)/" }
        $r = Invoke-Rclone @('lsf', '--dirs-only', '--max-depth', '1', $base) 120
        if ($r.Code -ne 0) { Say "$($d.Name): could not list the cloud folder: $(Get-LastLine $r.Err)"; $left++; continue }
        $names = @($r.Out -split "`r?`n" | ForEach-Object { $_.Trim().TrimEnd('/') } | Where-Object { $_ -match $script:RunNamePattern })
        if (-not $names.Count) { Say "$($d.Name): no run folder left by an earlier run"; continue }
        foreach ($n in $names) {
            Say "$($d.Name): $n was left by an earlier run; removing it"
            $script:RunName = $n
            $d.RunLocal = Join-Path $d.Folder $n
            $script:AllDrives = New-Object System.Collections.ArrayList
            [void]$script:AllDrives.Add($d)
            $script:LargeWritten = New-Object System.Collections.ArrayList
            [void]$script:LargeWritten.Add($d)
            $before = $script:Results.Count
            Invoke-Cleanup
            Clear-LargeFromServiceTrash
            $left += @($script:Results | Select-Object -Skip $before | Where-Object { $_.Status -ne 'PASS' }).Count
        }
    }
    $script:AllDrives = New-Object System.Collections.ArrayList
    foreach ($d in $drives) { [void]$script:AllDrives.Add($d) }
    if ($script:KitEmptied.Count) { Invoke-FinalStatus }
    foreach ($n in $script:Notes) { Say "  - $n" }
    return $left
}

# ---------------------------------------------------------------------
# -PrepareManual / -RemoveManual: the files the manual checks start from
# (docs/RETEST_MANUAL.md), each in the state its step needs.

function New-Picture([string]$Label) {
    Add-Type -AssemblyName System.Drawing
    $bmp = New-Object System.Drawing.Bitmap 1280, 800
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $g.Clear([System.Drawing.Color]::FromArgb(40, 90, 160))
        $rng = New-Object System.Random(5)
        for ($i = 0; $i -lt 60; $i++) {
            $brush = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb($rng.Next(256), $rng.Next(256), $rng.Next(256)))
            $g.FillEllipse($brush, $rng.Next(1280), $rng.Next(800), 80 + $rng.Next(200), 80 + $rng.Next(200))
            $brush.Dispose()
        }
        $font = New-Object System.Drawing.Font 'Segoe UI', 44
        $g.DrawString($Label, $font, [System.Drawing.Brushes]::White, 40, 40)
        $font.Dispose()
        $ms = New-Object System.IO.MemoryStream
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
        return , $ms.ToArray()
    } finally { $g.Dispose(); $bmp.Dispose() }
}

function Invoke-PrepareManual {
    $files = @(
        @{ Name = 'home picture.png'; Bytes = (New-Picture 'Arborclone manual check: Home'); State = 'cloud' }
        @{ Name = 'zip one.txt'; Bytes = (Text "The first file to zip. If you can read this inside the zip, it worked.`r`n"); State = 'cloud' }
        @{ Name = 'zip two.txt'; Bytes = (Text "The second file to zip.`r`n"); State = 'cloud' }
        @{ Name = 'zip picture.png'; Bytes = (New-Picture 'Arborclone manual check: zip'); State = 'cloud' }
        @{ Name = 'compress to.txt'; Bytes = (Text "For Windows 11's own Compress to > ZIP file.`r`n"); State = 'cloud' }
        @{ Name = 'look cloud only.txt'; Bytes = (Text "This one should show the cloud icon.`r`n"); State = 'cloud' }
        @{ Name = 'look on this device.txt'; Bytes = (Text "This one should show the outlined check.`r`n"); State = 'device' }
        @{ Name = 'look always kept.txt'; Bytes = (Text "This one should show the solid check.`r`n"); State = 'kept' }
        @{ Name = 'editor same size.txt'; Bytes = (Text 'cloud edit here'); State = 'device'; Drime = $true }
        @{ Name = 'editor conflict.txt'; Bytes = (Text 'cloud edit here'); State = 'device'; Drime = $true }
    )
    $bad = 0
    foreach ($d in $script:AllDrives) {
        if ($d.Broken) { Say "$($d.Name): not prepared: $($d.Broken)"; $bad++; continue }
        try {
            $mine = @($files | Where-Object { -not $_.Drime -or $d.Type -eq 'drime' -or $script:LocalMode })
            # Home lists the pictures of all drives at once: a name each (D-106).
            $mine = @(foreach ($f in $mine) { if ($f.Name -eq 'home picture.png') { $h = $f.Clone(); $h.Name = "home picture $($d.Name).png"; $h } else { $f } })
            $mark = Get-ActivityMark
            foreach ($f in $mine) { if (-not (Test-RunFile $d $f.Name)) { Write-RunFile $d $f.Name $f.Bytes } }
            foreach ($f in $mine) {
                Wait-Until { (Get-CloudFiles $d '')[$f.Name] -eq $f.Bytes.Length -and @(Get-RunOps $d $f.Name).Count -eq 0 } -TimeoutSec 180 -What "$($f.Name) in the cloud" -Detail { Show-Stuck $d $f.Name } -EveryMs 1000
                Wait-Icon $d $f.Name @(1, 2, 3) 'after its upload'
            }
            foreach ($f in $mine) {
                if ($f.State -eq 'cloud') { Set-FreeUpSpace $d $f.Name }
                elseif ($f.State -eq 'device') {
                    # A file an earlier run left in the cloud is here as
                    # cloud-only and was not written again above: opening
                    # it brings it to this device, as a person would
                    # (OneDrive's whole cloud, 10 Dec: the step waited 45 s
                    # for an outlined check nothing was going to give).
                    if ((Get-Icon $d $f.Name) -eq 1) { [void](Read-RunFile $d $f.Name) }
                }
                elseif ($f.State -eq 'kept') {
                    $r = Start-Tool (Join-Path $env:SystemRoot 'System32\attrib.exe') @('+P', '-U', (Get-LocalPath $d $f.Name)) 60
                    if ($r.Code -ne 0 -or $r.Out.Trim()) { throw "Always keep on this device on $($f.Name) was refused: $($r.Out.Trim())" }
                }
            }
            foreach ($f in $mine) {
                $want = switch ($f.State) { 'cloud' { 1 } 'kept' { 3 } default { 2 } }
                Wait-Icon $d $f.Name @($want) 'for the manual checks'
            }
            Write-Host ''
            Write-Host "$($d.Name): ready in $($d.RunLocal)"
            Write-Host "  cloud icon:      $((@($mine | Where-Object { $_.State -eq 'cloud' } | ForEach-Object { $_.Name })) -join ', ')"
            Write-Host "  outlined check:  $((@($mine | Where-Object { $_.State -eq 'device' } | ForEach-Object { $_.Name })) -join ', ')"
            Write-Host "  solid check:     $((@($mine | Where-Object { $_.State -eq 'kept' } | ForEach-Object { $_.Name })) -join ', ')"
        } catch { Say "$($d.Name): NOT ready: $(Get-ErrorText $_)"; $bad++ }
    }
    Write-Host ''
    Write-Host 'Now follow the manual page (MANUAL-CHECKS.md). When you are done: retest.ps1 -RemoveManual'
    return $bad
}

# The machine's offset from UTC, as "+01:00": its clock and this PC's
# differ by the time zone only (the runner checks the two in UTC).
function Get-UtcOffset([datetime]$At) {
    $o = [TimeZoneInfo]::Local.GetUtcOffset($At)
    return "$(if ($o -lt [TimeSpan]::Zero) { '-' } else { '+' })$($o.Duration().ToString('hh\:mm'))"
}

function Write-Report {
    $pass = @($script:Results | Where-Object { $_.Status -eq 'PASS' }).Count
    $fail = @($script:Results | Where-Object { $_.Status -eq 'FAIL' }).Count
    $skip = @($script:Results | Where-Object { $_.Status -eq 'SKIP' }).Count
    $inc = @($script:Results | Where-Object { $_.Status -eq 'INCONCLUSIVE' }).Count
    $na = @($script:Results | Where-Object { $_.Status -eq 'N/A' }).Count
    $took = (Get-Now) - $script:Started
    $out = New-Object System.Collections.ArrayList
    [void]$out.Add("Arborclone retest report (kit $($script:KitVersion))")
    [void]$out.Add("Run $($script:RunName), started $($script:Started.ToString('yyyy-MM-dd HH:mm:ss')) this computer's time (UTC$(Get-UtcOffset $script:Started)), took $([int]$took.TotalMinutes) min $($took.Seconds) s")
    [void]$out.Add($(if ($script:LocalMode) { 'Mode: LOCAL TEST DRIVES (rclone''s local backend, a developer build; no cloud account)' } else { 'Mode: the installed Arborclone and its connected test drives' }))
    foreach ($l in $script:BuildLines) { [void]$out.Add($l) }
    $opts = @()
    if ($LargeFileMB -gt 0) { $opts += "large file $LargeFileMB MB" } elseif ($LargeFile) { $opts += 'large file (sizes per service)' }
    if ($KeepRunFolder) { $opts += 'run folder kept' }
    if ($script:Only) { $opts += "only checks $($script:Only -join ', ')" }
    if ($opts.Count) { [void]$out.Add("Options: $($opts -join '; ')") }
    [void]$out.Add('')
    [void]$out.Add("RESULT: $(if ($fail) { 'FAILED' } elseif ($inc) { 'PASSED, WITH CHECKS THAT SHOWED NOTHING' } else { 'PASSED' }): $pass passed, $fail failed, $inc inconclusive, $skip skipped, $na not applicable")
    if ($na) { [void]$out.Add('N/A (not applicable): what the check is about is something the service does by itself, and it did not do it in this run; the reason says why that is not a fault.') }
    if ($inc) { [void]$out.Add('INCONCLUSIVE: the check ran without a fault, but what it is about did not happen in this run, so it shows nothing either way. Not counted as passed.') }
    [void]$out.Add('')
    foreach ($r in $script:Results) {
        [void]$out.Add(("{0,-4}  {1,-3} {2,-24} {3,6:0.0}s  {4}" -f $r.Status, $r.Id, $r.Drive, $r.Seconds, $r.Title))
        if ($r.Reason) { [void]$out.Add("      $(if ($r.Status -eq 'FAIL') { 'WHY: ' } elseif ($r.Status -eq 'INCONCLUSIVE') { 'DID NOT HAPPEN: ' } else { '' })$($r.Reason)") }
        foreach ($c in @($r.Context)) { if ($c) { [void]$out.Add("        $c") } }
    }
    if (-not $PrepareManual -and -not $RemoveManual -and $script:AllDrives) {
        [void]$out.Add('')
        [void]$out.Add('Requests to each cloud during this run (one request to rclone may be several to the service):')
        foreach ($l in @(Get-CallLines)) { [void]$out.Add($l) }
    }
    if ($script:Notes.Count) {
        [void]$out.Add('')
        [void]$out.Add('Notes:')
        foreach ($n in $script:Notes) { [void]$out.Add("- $n") }
    }
    [void]$out.Add('')
    [void]$out.Add("Logs and database copies: $(Join-Path $script:OutDir 'logs.zip')")
    $path = Join-Path $script:OutDir 'report.txt'
    [IO.File]::WriteAllLines($path, [string[]]@($out), (New-Object System.Text.UTF8Encoding($true)))
    return @{ Path = $path; Fail = $fail; Lines = $out }
}

# ---------------------------------------------------------------------

$exit = 2
if ($CleanUpEarlierRuns) {
    try {
        Initialize-Run
        $exit = [int]((Invoke-CleanupEarlier) -gt 0)
    } catch {
        Write-Host "Stopped: $(Get-ErrorText $_)"
        $exit = 1
    } finally {
        if ($script:OutDir -and (Test-Path -LiteralPath $script:OutDir)) { Remove-Item -LiteralPath $script:OutDir -Recurse -Force -ErrorAction SilentlyContinue }
    }
    exit $exit
}
if ($PrepareManual -or $RemoveManual) {
    # Not a retest run: no checks, no report.
    try {
        Initialize-Run
        if ($PrepareManual) {
            foreach ($d in $script:AllDrives) { [void](New-Item -ItemType Directory -Path $d.RunLocal -Force) }
            $exit = [int]((Invoke-PrepareManual) -gt 0)
        } else {
            Invoke-Cleanup
            Clear-LargeFromServiceTrash
            $exit = [int](@($script:Results | Where-Object { $_.Status -eq 'FAIL' }).Count -gt 0)
        }
    } catch {
        Write-Host "Stopped: $(Get-ErrorText $_)"
        $exit = 1
    } finally {
        if ($script:OutDir -and (Test-Path -LiteralPath $script:OutDir)) { Remove-Item -LiteralPath $script:OutDir -Recurse -Force -ErrorAction SilentlyContinue }
        if ($script:LocalMode) { Stop-LocalService }
    }
    exit $exit
}
try {
    Initialize-Run
    $script:BuildLines = @(Get-BuildLines)
    foreach ($l in $script:BuildLines) { Say $l }
    Say "Run folder: $($script:RunName) in each drive. Report: $($script:OutDir)"
    Invoke-Preflight
    Update-CallTotals
    $script:ActivityAtStart = Get-ActivityMark
    Start-Check6
    Invoke-Check1
    Invoke-Check2
    Invoke-Check3
    Invoke-Check4
    Invoke-Check5
    Invoke-Check7
    Invoke-Check8
    Invoke-Check10
    Invoke-Check13
    Invoke-Check12
    Complete-Check6
    # After 6a: check 11 removes the drive and adds it back, which puts the
    # downloaded files (6a's among them) in the Recycle Bin, and 6a would
    # then read a new placeholder showing Drime's own time (D-073).
    Start-Check20
    Invoke-Check11
    # Before 19, which then moves the folder left by it.
    Invoke-Check20
    # Before 14, so that what a move writes in the log is looked through too.
    Invoke-Check19
    # With the run's files still there to look for.
    Invoke-Check14
    Invoke-Check15
    Invoke-Check17
    Invoke-Check18
} catch {
    Add-Result '-' '(the kit)' 'FAIL' 0 'The run stopped early' (Get-ErrorText $_)
} finally {
    try {
        if ($script:AllDrives) {
            Restore-Drives
            Save-Evidence
            try { Invoke-Cleanup; Clear-LargeFromServiceTrash; Invoke-FinalStatus } catch { Add-Result '9' '(the kit)' 'FAIL' 0 'Cleanup' (Get-ErrorText $_) }
        }
        if ($script:OutDir -and (Test-Path -LiteralPath $script:OutDir)) {
            if (-not $script:BuildLines) { $script:BuildLines = @() }
            $tmp = Join-Path $script:OutDir 'tmp'
            if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }
            $logs = Join-Path $script:OutDir 'logs'
            if (Test-Path -LiteralPath $logs) {
                try {
                    Compress-Archive -Path (Join-Path $logs '*') -DestinationPath (Join-Path $script:OutDir 'logs.zip') -Force
                    Remove-Item -LiteralPath $logs -Recurse -Force -ErrorAction SilentlyContinue
                } catch { [void]$script:Notes.Add("Could not zip the logs; they are in $logs ($($_.Exception.Message))") }
            }
            $rep = Write-Report
            Write-Host ''
            foreach ($l in $rep.Lines) { Write-Host $l }
            Write-Host ''
            Write-Host "Report: $($rep.Path)"
            $exit = if ($rep.Fail -eq 0 -and $script:Results.Count -gt 0) { 0 } else { 1 }
        }
    } finally {
        if ($script:LocalMode) { Stop-LocalService }
        # Last: the cleanup and the final checks above still use it.
        if ($script:KitConfig) { Remove-Item -LiteralPath $script:KitConfig -Force -ErrorAction SilentlyContinue }
    }
}
exit $exit
