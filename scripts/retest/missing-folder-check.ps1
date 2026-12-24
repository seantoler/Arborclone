<#
.SYNOPSIS
  The missing-folder check (D-092): with the Arborclone folder gone, at a
  start and while running, or an empty one in its place, nothing changes in
  a cloud or in Arborclone's records, and syncing goes on when it is back.

.DESCRIPTION
  Runs on tester's desktop in the test machine (vm-run.ps1
  -MissingFolderCheck), with Arborclone installed and its one-folder test
  drives connected. Files only in its own run folder (_retest-<time>) on
  each drive, which the kit's own cleanup (retest.ps1 -CleanUpEarlierRuns)
  removes at the end. It asks the clouds only to list.

  On every drive a file not uploaded, a rename and a delete are waiting.
  M1  The folder is away at a start.
  M2  An empty folder is in its place at a start; it stays empty.
  M3  The folder comes back: the waiting work is done, nothing else.
  M4  Start with a new folder, on another disk: refused while the folder is
      there; asked first; then the drives are disconnected, the clouds are
      unchanged and the old folder is left as it was.
  M5  folder.txt lost, then empty, with the folder on that other disk: it
      is used, not the default one.
  M6  That disk goes away while Arborclone runs, with work waiting again.
      (Windows lets nobody rename the folder of a running Arborclone, E1.)
  M7  The disk comes back: the waiting work is done.

  M8  The disk goes away while folders are being deleted: only what was
      really deleted is in Arborclone's Trash.

  First of all, real deletes, with everything in place:
  R1  One file, and a folder with 40 files (to the Recycle Bin, as Explorer
      does): all of it in Arborclone's Trash, nothing deleted in a cloud.
  The cleanup at the end empties the Trash and looks that it is gone.

  The other disk is a virtual one that vm-run.ps1 makes in the machine,
  with a task each to detach and attach it (they need administrator rights,
  which this script does not have). Arborclone ends on that disk, so this
  check comes last; the snapshot restored next undoes it.
#>
param([string]$OutRoot, [string]$TestAccounts, [string]$Snapshot, [string]$OtherDisk = 'T:\')
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
Assert-TestMachine
$script:Stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
if (-not $OutRoot) { $OutRoot = $env:PUBLIC }
$script:OutDir = Join-Path $OutRoot "arborclone-missing-folder-check-$($script:Stamp)"
[void](New-Item -ItemType Directory -Force $script:OutDir)
$script:Report = Join-Path $script:OutDir 'report.txt'
$script:Bad = 0
$runName = "_retest-$($script:Stamp)"
# The real deletes have a run folder of their own, so that the M cases also
# show that nothing of it changes in a cloud before Empty Trash.
$realName = "_retest-$((Get-Date).AddSeconds(1).ToString('yyyyMMdd-HHmmss'))"
$program = Join-Path $env:LOCALAPPDATA 'Programs\Arborclone'
$state = Join-Path $env:LOCALAPPDATA 'Arborclone'

function Say([string]$t) { Write-Host "$((Get-Date).ToString('HH:mm:ss'))  $t" }
function Add-Line([string]$t) { [IO.File]::AppendAllText($script:Report, "$t`r`n", (New-Object Text.UTF8Encoding $false)); Say $t }
function Need([bool]$Ok, [string]$Why) { if (-not $Ok) { throw $Why } }

# The calls this check makes. None of them deletes or signs out.
$script:Allowed = @('status', 'drive.list', 'drive.connect', 'ops', 'trash.list', 'attention', 'pause_all', 'resume_all', 'sync', 'folder.retry', 'folder.start_new', 'shutdown')
function Ask([string]$method, $params = @{}, [int]$timeoutSec = 120) {
    if ($script:Allowed -notcontains $method) { throw "this check does not call $method" }
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')", [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(5000)
        $bytes = [Text.Encoding]::UTF8.GetBytes((@{ jsonrpc = '2.0'; id = 1; method = $method; params = $params } | ConvertTo-Json -Compress -Depth 8) + "`n")
        $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, (New-Object Text.UTF8Encoding $false))
        while ($true) {
            $task = $reader.ReadLineAsync()
            if (-not $task.Wait($timeoutSec * 1000)) { throw "no answer to $method in $timeoutSec s" }
            if ($null -eq $task.Result) { throw "no answer to $method" }
            $msg = $task.Result | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally { $pipe.Dispose() }
}

function Wait-For([scriptblock]$Test, [int]$Seconds, [string]$What) {
    $clock = [Diagnostics.Stopwatch]::StartNew(); $last = ''
    while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
        try { if (& $Test) { return } } catch { $last = " ($($_.Exception.Message))" }
        Start-Sleep -Seconds 2
    }
    throw "waited $Seconds s for $What$last"
}

# rclone reads a throwaway copy of Arborclone's own sign-ins (D-090).
$script:KitConfig = Join-Path ([IO.Path]::GetTempPath()) "arborclone-missing-$PID.conf"
Copy-Item -LiteralPath (Join-Path $state 'rclone.conf') -Destination $script:KitConfig -Force
# Every file and folder of a test drive in its cloud: path, size, ID.
function Get-Cloud($D) {
    $err = Join-Path $script:OutDir 'rclone-error.txt'
    $out = & (Join-Path $program 'rclone.exe') lsf -R --format pis --config $script:KitConfig --contimeout 20s --timeout 60s "$($D.remote):$($D.cloud_folder)" 2>$err
    if ($LASTEXITCODE -ne 0) { throw "could not list the cloud of $($D.name): $((Get-Content -LiteralPath $err -Tail 1))" }
    return ((@($out) | Sort-Object) -join "`n")
}
function Get-Clouds { $h = @{}; foreach ($d in $script:Drives) { $h[$d.name] = Get-Cloud $d }; return $h }
function Assert-SameClouds($Before, [string]$When) {
    $now = Get-Clouds
    foreach ($k in $Before.Keys) { Need ($now[$k] -ceq $Before[$k]) "$When, the cloud of $k changed: $(@(Compare-Object @($Before[$k] -split "`n") @($now[$k] -split "`n") | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }) -join '; ')" }
}
# What waits and what is in Arborclone's Trash, as they are on record.
function Get-Records {
    $ops = @(Ask 'ops' | ForEach-Object { $_ } | Where-Object { $_.state -ne 'done' } | ForEach-Object { "$($_.id) $($_.drive_id) $($_.kind) $($_.path) $($_.state) $($_.attempts)" } | Sort-Object)
    $trash = @(Ask 'trash.list' | ForEach-Object { $_ } | ForEach-Object { "$($_.id) $($_.drive_id) $($_.path)" } | Sort-Object)
    return "steps:`n$($ops -join "`n")`ntrash:`n$($trash -join "`n")"
}
function Assert-SameRecords([string]$Before, [string]$When) {
    $now = Get-Records
    Need ($now -ceq $Before) "$When, the records changed: $(@(Compare-Object @($Before -split "`n") @($now -split "`n") | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }) -join '; ')"
}

function Stop-Arborclone {
    try { [void](Ask 'shutdown' @{} 20) } catch { }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 20 -and (Get-Process -Name Arborclone -ErrorAction SilentlyContinue)) { Start-Sleep -Seconds 1 }
    Get-Process -Name Arborclone -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2
}
function Start-Arborclone {
    Start-Process (Join-Path $program 'Arborclone.exe') -ArgumentList '--background'
    Wait-For { [bool](Ask 'status' @{} 10) } 120 'Arborclone to answer'
}
function Move-Folder([string]$From, [string]$To) {
    for ($i = 0; ; $i++) {
        try { [IO.Directory]::Move($From, $To); return } catch { if ($i -ge 20) { throw "could not move ${From}: $($_.Exception.Message)" }; Start-Sleep -Seconds 2 }
    }
}
function Assert-Message([string]$Path) {
    Wait-For { "$((Ask 'status').folder_missing.path)" -eq $Path } 60 'the missing folder to be told'
    $i = @((Ask 'attention').items | Where-Object { $_.kind -eq 'folder' })
    Need ($i.Count -eq 1) "$($i.Count) messages about the folder"
    $t = $i[0] | ConvertTo-Json -Compress
    Need ($t -like '*Syncing is paused, and nothing has been deleted.*') "the message reads: $t"
}

# Work that waits on every drive: a deleted file, in the Trash, and then,
# with the drives paused, a new file and a rename. (A paused drive takes no
# step, so a file deleted during the pause reaches the Trash after it.)
function New-WaitingWork([string]$In, [string]$New, [string]$From, [string]$To, [string]$Delete) {
    foreach ($d in $script:Drives) {
        $r = Join-Path $In "$($d.name)\$runName"
        Wait-For { @(Get-ChildItem -LiteralPath $r -Force | Where-Object { $_.Name -in $From, $Delete }).Count -eq 2 } 60 "the files of $($d.name) to show"
        Remove-Item -LiteralPath (Join-Path $r $Delete)
    }
    Wait-For { @(Ask 'trash.list' | ForEach-Object { $_ } | Where-Object { $_.path -eq "$runName/$Delete" }).Count -eq $script:Drives.Count } 60 'the deleted files to be in the Trash'
    [void](Ask 'pause_all')
    foreach ($d in $script:Drives) {
        $r = Join-Path $In "$($d.name)\$runName"
        [IO.File]::WriteAllText((Join-Path $r $New), "only here, for $($d.name)")
        Rename-Item -LiteralPath (Join-Path $r $From) -NewName $To
    }
    Start-Sleep -Seconds 5
}
# The waiting work reached every cloud, and nothing else changed there: the
# files are these, the renamed one is still the same file, and a deleted one
# stays in the cloud until Empty Trash.
function Assert-WorkDone($Before, [string]$From, [string]$To, [string[]]$Names) {
    $want = (@($Names | Sort-Object) -join '|')
    $mine = { param($t) @($t -split "`n" | Where-Object { $_ -like "$runName/*.txt;*" } | ForEach-Object { $_.Substring($runName.Length + 1) }) }
    $script:LastSeen = ''
    Wait-For {
        $c = Get-Clouds; $script:Now = $c
        $script:LastSeen = @($script:Drives | ForEach-Object { "$($_.name): $((& $mine $c[$_.name]) -join ' ')" }) -join '; '
        -not @($script:Drives | Where-Object { (@(& $mine $c[$_.name] | ForEach-Object { ($_ -split ';')[0] } | Sort-Object) -join '|') -cne $want }).Count
    } 240 'the waiting work to reach every cloud'
    $rest = { param($t) (@($t -split "`n" | Where-Object { $_ -notlike "$runName/*" }) -join "`n") }
    $id = { param($t, $n) @(& $mine $t | Where-Object { ($_ -split ';')[0] -ceq $n } | ForEach-Object { ($_ -split ';')[1] })[0] }
    foreach ($d in $script:Drives) {
        Need ((& $rest $script:Now[$d.name]) -ceq (& $rest $Before[$d.name])) "something else changed in the cloud of $($d.name)"
        $was = & $id $Before[$d.name] $From
        Need ($was -and $was -ceq (& $id $script:Now[$d.name] $To)) "$To is not the file that was $From in the cloud of $($d.name)"
    }
}
# The paths in Arborclone's Trash of one drive, and whether they cover one.
function Get-TrashPaths($D) { return @(Ask 'trash.list' | ForEach-Object { $_ } | Where-Object { $_.drive_id -eq $D.id } | ForEach-Object { "$($_.path)" }) }
function Test-Covered([string[]]$Trash, [string]$Path) { return [bool]@($Trash | Where-Object { $Path -ceq $_ -or $Path.StartsWith("$_/", [StringComparison]::Ordinal) }).Count }
function Set-OtherDisk([string]$What) {
    & schtasks.exe /run /tn "arborclone-kit-disk-$What" | Out-Null
    Need ($LASTEXITCODE -eq 0) "the task that should $What the disk did not start"
    Wait-For { (Test-Path -LiteralPath $OtherDisk) -eq ($What -eq 'attach') } 60 "the disk to $What"
}

function Invoke-Check([string]$Id, [string]$Title, [scriptblock]$Body) {
    if ($script:Stopped) { Add-Line "FAIL $Id $Title`r`n    WHY: not run, an earlier case failed"; $script:Bad++; return }
    try { & $Body; Add-Line "PASS $Id $Title" }
    catch { Add-Line "FAIL $Id $Title`r`n    WHY: $($_.Exception.Message)"; $script:Bad++; $script:Stopped = $true }
}

$root = $null; $away = $null
try {
    $script:Drives = @(Ask 'drive.list' | ForEach-Object { $_ } | Where-Object { $_.state -eq 'connected' -and "$($_.cloud_folder)".Trim('/') -eq '_synclone-test' })
    Need ($script:Drives.Count -gt 0) 'no test drive on a folder named _synclone-test'
    $root = "$((Ask 'status').sync_root)"
    $away = "$root-away"
    $other = Join-Path $OtherDisk 'Other place'
    Need (Test-Path -LiteralPath $OtherDisk) "there is no disk at $OtherDisk"
    Need (-not (Test-Path -LiteralPath $away) -and -not (Test-Path -LiteralPath $other)) 'a folder of an earlier run is in the way'
    Say "Drives: $(@($script:Drives | ForEach-Object { $_.name }) -join ', '); folder $root"
    foreach ($d in $script:Drives) {
        $r = Join-Path $root "$($d.name)\$runName"
        [void](New-Item -ItemType Directory $r)
        foreach ($n in 'kept', 'to rename', 'to delete') { [IO.File]::WriteAllText((Join-Path $r "$n.txt"), "$n on $($d.name)") }
    }
    Wait-For { $c = Get-Clouds; -not @($script:Drives | Where-Object { @($c[$_.name] -split "`n" | Where-Object { $_ -like "$runName/*.txt;*" }).Count -ne 3 }).Count } 240 'the first files to reach every cloud'
    Wait-For { -not @(Ask 'ops' | ForEach-Object { $_ } | Where-Object { $_.state -ne 'done' }).Count } 120 'the first steps to end'

    Invoke-Check 'R1' 'real deletes, one file and a folder with 40 files: in the Trash, nothing deleted in a cloud' {
        $many = @(1..40 | ForEach-Object { 'file {0:00}.txt' -f $_ })
        foreach ($d in $script:Drives) {
            $r = Join-Path $root "$($d.name)\$realName"
            foreach ($f in 'many', 'second') {
                [void](New-Item -ItemType Directory (Join-Path $r $f))
                foreach ($n in $many) { [IO.File]::WriteAllText((Join-Path $r "$f\$n"), "$f, $n on $($d.name)") }
            }
            [IO.File]::WriteAllText((Join-Path $r 'one.txt'), "one on $($d.name)")
        }
        $files = { param($c) @($c -split "`n" | Where-Object { $_ -like "$realName/*.txt;*" }).Count }
        Wait-For { $c = Get-Clouds; -not @($script:Drives | Where-Object { (& $files $c[$_.name]) -ne 81 }).Count } 900 'the 81 files to reach every cloud'
        Wait-For { -not @(Ask 'ops' | ForEach-Object { $_ } | Where-Object { $_.state -ne 'done' }).Count } 180 'the steps to end'
        $before = Get-Clouds
        Add-Type -AssemblyName Microsoft.VisualBasic
        # How long each deleted folder takes to reach the Trash.
        $deleted = @{}; $arrived = @{}
        foreach ($d in $script:Drives) {
            $r = Join-Path $root "$($d.name)\$realName"
            Remove-Item -LiteralPath (Join-Path $r 'one.txt')
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory((Join-Path $r 'many'), 'OnlyErrorDialogs', 'SendToRecycleBin')
            $deleted[$d.name] = [Diagnostics.Stopwatch]::StartNew()
        }
        $want = @('one.txt') + @($many | ForEach-Object { "many/$_" })
        try { Wait-For {
            foreach ($d in $script:Drives) { if (-not $arrived.ContainsKey($d.name) -and $($t = Get-TrashPaths $d; -not @($many | Where-Object { -not (Test-Covered $t "$realName/many/$_") }).Count)) { $arrived[$d.name] = $deleted[$d.name].Elapsed.TotalSeconds } }
            -not @($script:Drives | Where-Object { $t = Get-TrashPaths $_; @($want | Where-Object { -not (Test-Covered $t "$realName/$_") }).Count }).Count } 180 'every deleted file to be in the Trash'
        } finally {
            foreach ($d in $script:Drives) { Add-Line "Deleted folder on $($d.name): $(if ($arrived.ContainsKey($d.name)) { 'in the Trash after {0:0.0} s (looked every 2 s)' -f $arrived[$d.name] } else { 'NOT in the Trash' })" }
        }
        Wait-For { -not @(Ask 'ops' | ForEach-Object { $_ } | Where-Object { $_.state -ne 'done' }).Count } 180 'the steps after the deletes to end'
        foreach ($d in $script:Drives) {
            $r = Join-Path $root "$($d.name)\$realName"; $t = Get-TrashPaths $d
            Need (-not (Test-Path -LiteralPath (Join-Path $r 'many')) -and -not (Test-Path -LiteralPath (Join-Path $r 'one.txt'))) "something deleted came back on $($d.name)"
            Need (@(Get-ChildItem -LiteralPath (Join-Path $r 'second') -Force).Count -eq 40) "the folder next to it is not whole on $($d.name)"
            Need (-not @($many | Where-Object { Test-Covered $t "$realName/second/$_" }).Count) "a file that was not deleted is in the Trash of $($d.name)"
        }
        Assert-SameClouds $before 'after the real deletes'
    }

    New-WaitingWork $root 'not uploaded.txt' 'to rename.txt' 'renamed.txt' 'to delete.txt'
    $clouds = Get-Clouds
    $script:records = Get-Records
    Say ($script:records -replace "`n", ' | ')
    $defaultPath = $root

    Invoke-Check 'M1' 'the folder is away at a start: told, nothing changes, no folder is made' {
        Stop-Arborclone; Move-Folder $root $away; Start-Arborclone
        Assert-Message $root
        [void](Ask 'resume_all')
        foreach ($d in $script:Drives) { try { [void](Ask 'sync' @{ drive_id = $d.id }) } catch { } }
        Start-Sleep -Seconds 20
        Need (-not (Ask 'folder.retry').found) 'Try again found a folder that is not there'
        Assert-SameRecords $script:records 'after a start with the folder away'
        Assert-SameClouds $clouds 'after a start with the folder away'
        Need (-not (Test-Path -LiteralPath $root)) 'the folder was made again'
        $named = @((Ask 'status').folder_missing.unsynced | Where-Object { $_.path -like '*not uploaded.txt' })
        Need ($named.Count -eq $script:Drives.Count) "$($named.Count) of $($script:Drives.Count) files not uploaded are named"
    }
    Invoke-Check 'M2' 'an empty folder in its place at a start: told, nothing changes, it stays empty' {
        Stop-Arborclone
        [void](New-Item -ItemType Directory $root)
        Start-Arborclone
        Assert-Message $root
        Start-Sleep -Seconds 20
        Assert-SameRecords $script:records 'with an empty folder in its place'
        Assert-SameClouds $clouds 'with an empty folder in its place'
        Need (@(Get-ChildItem -LiteralPath $root -Force).Count -eq 0) 'something was written into the empty folder'
        # Empty: checked just above, and not removed with anything in it.
        [IO.Directory]::Delete($root, $false)
    }
    Invoke-Check 'M3' 'the folder comes back: the waiting work is done, and nothing else' {
        Move-Folder $away $root
        Wait-For { $null -eq (Ask 'status').folder_missing } 90 'the folder to be found'
        Assert-WorkDone $clouds 'to rename.txt' 'renamed.txt' @('kept.txt', 'not uploaded.txt', 'renamed.txt', 'to delete.txt')
        foreach ($d in $script:Drives) {
            foreach ($n in 'kept.txt', 'not uploaded.txt', 'renamed.txt') { Need (Test-Path -LiteralPath (Join-Path $root "$($d.name)\$runName\$n")) "$n is not in the folder of $($d.name)" }
        }
        Need (@(Ask 'trash.list' | ForEach-Object { $_ } | Where-Object { $_.path -like "$runName/*" }).Count -eq $script:Drives.Count) 'the Trash entries are not all there'
    }
    Invoke-Check 'M4' 'Start with a new folder, on another disk: only when it is missing and after the question; clouds unchanged' {
        $said = ''
        try { [void](Ask 'folder.start_new' @{ path = $other; confirm = $true }) } catch { $said = $_.Exception.Message }
        Need ($said -like '*Nothing was changed*') "with the folder there it answered: '$said'"
        $before = Get-Clouds
        Stop-Arborclone; Move-Folder $root $away; Start-Arborclone
        Assert-Message $root
        $a = Ask 'folder.start_new' @{ path = $other }
        Need ($a.ok -and -not $a.changed) 'the question itself changed something'
        Need ("$((Ask 'status').folder_missing.path)" -eq $root) 'the question ended the wait'
        $a = Ask 'folder.start_new' @{ path = $other; confirm = $true }
        Need ($a.ok -and $a.changed) "it was refused: $($a.reason)"
        $script:New = "$($a.path)"
        Wait-For { $s = Ask 'status' @{} 10; $null -eq $s.folder_missing -and "$($s.sync_root)" -eq $script:New } 90 'the new folder to be in use'
        Need (-not @(Ask 'drive.list' | ForEach-Object { $_ } | Where-Object { $_.state -eq 'connected' }).Count) 'a drive is still connected'
        Start-Sleep -Seconds 10
        Assert-SameClouds $before 'after starting with a new folder'
        foreach ($d in $script:Drives) { Need (Test-Path -LiteralPath (Join-Path $away "$($d.name)\$runName\not uploaded.txt")) 'a file is gone from the old folder' }
        foreach ($d in $script:Drives) { [void](Ask 'drive.connect' @{ remote = $d.remote; root_path = $d.cloud_folder; name = $d.name } 300) }
        Assert-SameClouds $before 'after connecting the drives in the new folder'
    }
    Invoke-Check 'M5' 'folder.txt lost, then empty: the folder in the other place is used, not the default one' {
        $txt = Join-Path $state 'folder.txt'
        Need (Test-Path -LiteralPath $txt) 'folder.txt is not where it was expected'
        $before = Get-Clouds
        foreach ($case in 'lost', 'empty') {
            Stop-Arborclone
            if ($case -eq 'lost') { Move-Item -LiteralPath $txt -Destination (Join-Path $script:OutDir 'folder.txt.was') } else { [IO.File]::WriteAllText($txt, '') }
            Start-Arborclone
            $s = Ask 'status'
            Need ("$($s.sync_root)" -eq $script:New) "with folder.txt $case it went to $($s.sync_root)"
            Need ($null -eq $s.folder_missing) "with folder.txt $case the folder is called missing"
            Need (-not (Test-Path -LiteralPath $defaultPath)) "with folder.txt $case the default folder was made"
        }
        Need (@(Ask 'drive.list' | ForEach-Object { $_ } | Where-Object { $_.state -eq 'connected' }).Count -eq $script:Drives.Count) 'the drives are not all connected'
        Assert-SameClouds $before 'after folder.txt was lost'
    }
    Invoke-Check 'M6' 'the disk with the folder goes away while Arborclone runs: told, nothing changes' {
        New-WaitingWork $script:New 'late.txt' 'renamed.txt' 'renamed again.txt' 'kept.txt'
        $script:late = Get-Clouds
        $script:records = Get-Records
        Set-OtherDisk 'detach'
        Assert-Message $script:New
        [void](Ask 'resume_all')
        foreach ($d in @(Ask 'drive.list' | ForEach-Object { $_ })) { try { [void](Ask 'sync' @{ drive_id = $d.id }) } catch { } }
        Start-Sleep -Seconds 20
        Need (-not (Ask 'folder.retry').found) 'Try again found a folder that is not there'
        Assert-SameRecords $script:records 'with the disk away'
        Assert-SameClouds $script:late 'with the disk away'
        Stop-Arborclone; Start-Arborclone
        Assert-Message $script:New
        Start-Sleep -Seconds 10
        Assert-SameRecords $script:records 'after a start with the disk away'
        Assert-SameClouds $script:late 'after a start with the disk away'
    }
    Invoke-Check 'M7' 'the disk comes back: the waiting work is done, and nothing else' {
        Set-OtherDisk 'attach'
        Wait-For { $null -eq (Ask 'status').folder_missing } 90 'the folder to be found'
        Assert-WorkDone $script:late 'renamed.txt' 'renamed again.txt' @('kept.txt', 'late.txt', 'not uploaded.txt', 'renamed again.txt', 'to delete.txt')
    }
    Invoke-Check 'M8' 'the disk goes away while folders are being deleted: only what was deleted is in the Trash' {
        $many = @(1..40 | ForEach-Object { 'file {0:00}.txt' -f $_ })
        $dir = { param($d) Join-Path $script:New "$($d.name)\$realName\second" }
        foreach ($d in $script:Drives) { $p = & $dir $d; Wait-For { @(Get-ChildItem -LiteralPath $p -Force).Count -eq 40 } 120 "the 40 files of $($d.name) to show" }
        $before = Get-Clouds
        & schtasks.exe /run /tn 'arborclone-kit-disk-detach' | Out-Null
        Need ($LASTEXITCODE -eq 0) 'the task that should detach the disk did not start'
        # One file at a time, a moment apart, until the disk is gone.
        $gone = 0
        :all foreach ($n in $many) {
            foreach ($d in $script:Drives) {
                try { [IO.File]::Delete((Join-Path (& $dir $d) $n)) } catch { break all }
                if (-not (Test-Path -LiteralPath $OtherDisk)) { break all }
                $gone++
            }
            Start-Sleep -Milliseconds 100
        }
        Wait-For { -not (Test-Path -LiteralPath $OtherDisk) } 60 'the disk to go away'
        Say "$gone of $(40 * $script:Drives.Count) files were deleted when the disk went away"
        Need ($gone -gt 0 -and $gone -lt 40 * $script:Drives.Count) "the disk did not go away in the middle ($gone files deleted)"
        Assert-Message $script:New
        Start-Sleep -Seconds 15
        Assert-SameClouds $before 'with the disk gone in the middle of a delete'
        Set-OtherDisk 'attach'
        Wait-For { $null -eq (Ask 'status').folder_missing } 90 'the folder to be found'
        $script:Wrong = ''
        try {
            Wait-For {
                $bad = @()
                foreach ($d in $script:Drives) {
                    $t = Get-TrashPaths $d; $p = & $dir $d
                    foreach ($n in $many) {
                        $here = Test-Path -LiteralPath (Join-Path $p $n); $in = Test-Covered $t "$realName/second/$n"
                        if ($here -eq $in) { $bad += "$($d.name) ${n}: here $here, in the Trash $in" }
                    }
                }
                $script:Wrong = "$($bad.Count) wrong, first: $($bad | Select-Object -First 3)"
                -not $bad.Count -and -not @(Ask 'ops' | ForEach-Object { $_ } | Where-Object { $_.state -ne 'done' }).Count
            } 180 'exactly the deleted files to be in the Trash'
        } catch { throw "$($_.Exception.Message); $($script:Wrong)" }
        Assert-SameClouds $before 'after the disk came back'
    }
    Say "Removing the run folders (retest.ps1 -CleanUpEarlierRuns)"
    $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'retest.ps1'), '-CleanUpEarlierRuns')
    if ($TestAccounts) { $a += @('-TestAccounts', $TestAccounts) }
    if ($TestAccounts -and $Snapshot) { $a += @('-Snapshot', $Snapshot) }
    & powershell.exe @a 2>&1 | ForEach-Object { Say "   $_" }
    if ($LASTEXITCODE -ne 0) { Add-Line "FAIL the check's run folders`r`n    WHY: the kit's cleanup ended with code $LASTEXITCODE"; $script:Bad++ }
} catch {
    Add-Line "FAIL missing-folder check`r`n    WHY: stopped: $($_.Exception.Message)"
    $script:Bad++
} finally {
    Remove-Item -LiteralPath $script:KitConfig -Force -ErrorAction SilentlyContinue
}
Add-Line ''
Add-Line "RESULT: $(if ($script:Bad) { "FAILED: $($script:Bad) failed" } else { 'PASSED' })"
exit $(if ($script:Bad) { 1 } else { 0 })
