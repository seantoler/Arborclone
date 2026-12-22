<#
.SYNOPSIS
  The missing-folder check (D-092): with the Arborclone folder gone, while
  running and at a start, or an empty one in its place, nothing changes in
  a cloud or in Arborclone's records, and syncing goes on when it is back.

.DESCRIPTION
  Runs on tester's desktop in the test machine (vm-run.ps1
  -MissingFolderCheck), with Arborclone installed and its one-folder test
  drives connected. Files only in its own run folder (_retest-<time>) on
  each drive, which the kit's own cleanup (retest.ps1 -CleanUpEarlierRuns)
  removes at the end. It asks the clouds only to list.

  M1  The folder goes away while Arborclone runs, with a file not uploaded,
      a rename and a delete waiting on every drive.
  M2  The folder is away at a start.
  M3  An empty folder is in its place at a start; it stays empty.
  M4  The folder comes back: the waiting work is done, nothing else.
  M5  Start with a new folder: refused while the folder is there; asked
      first; then the drives are disconnected, the clouds are unchanged and
      the old folder is left as it was.
  M6  folder.txt lost, then empty, with the folder in that other place: it
      is used, not the default one.

  M5 and M6 leave Arborclone on another folder, so this check comes last;
  the snapshot restored next undoes it.
#>
param([string]$OutRoot, [string]$TestAccounts, [string]$Snapshot)
$ErrorActionPreference = 'Stop'
$script:Stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
if (-not $OutRoot) { $OutRoot = $env:PUBLIC }
$script:OutDir = Join-Path $OutRoot "arborclone-missing-folder-check-$($script:Stamp)"
[void](New-Item -ItemType Directory -Force $script:OutDir)
$script:Report = Join-Path $script:OutDir 'report.txt'
$script:Bad = 0
$runName = "_retest-$($script:Stamp)"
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
    $other = Join-Path (Split-Path $root -Parent) 'Other place'
    Need (-not (Test-Path -LiteralPath $away) -and -not (Test-Path -LiteralPath $other)) 'a folder of an earlier run is in the way'
    Say "Drives: $(@($script:Drives | ForEach-Object { $_.name }) -join ', '); folder $root"
    foreach ($d in $script:Drives) {
        $r = Join-Path $root "$($d.name)\$runName"
        [void](New-Item -ItemType Directory $r)
        foreach ($n in 'kept', 'to rename', 'to delete') { [IO.File]::WriteAllText((Join-Path $r "$n.txt"), "$n on $($d.name)") }
    }
    Wait-For { $c = Get-Clouds; -not @($script:Drives | Where-Object { @($c[$_.name] -split "`n" | Where-Object { $_ -like "$runName/*.txt;*" }).Count -ne 3 }).Count } 240 'the first files to reach every cloud'
    Wait-For { -not @(Ask 'ops' | ForEach-Object { $_ } | Where-Object { $_.state -ne 'done' }).Count } 120 'the first steps to end'

    # Work that waits on every drive.
    [void](Ask 'pause_all')
    foreach ($d in $script:Drives) {
        $r = Join-Path $root "$($d.name)\$runName"
        [IO.File]::WriteAllText((Join-Path $r 'not uploaded.txt'), "only here, for $($d.name)")
        Rename-Item -LiteralPath (Join-Path $r 'to rename.txt') -NewName 'renamed.txt'
        Remove-Item -LiteralPath (Join-Path $r 'to delete.txt')
    }
    Wait-For { @(Ask 'trash.list' | ForEach-Object { $_ } | Where-Object { $_.path -like "$runName/*" }).Count -eq $script:Drives.Count } 60 'the deleted files to be in the Trash'
    Start-Sleep -Seconds 5
    $clouds = Get-Clouds
    $records = $null
    $defaultPath = $root

    Invoke-Check 'M1' 'the folder goes away while Arborclone runs: told, nothing changes' {
        Move-Folder $root $away
        Assert-Message $root
        $script:records = Get-Records
        Say ($script:records -replace "`n", ' | ')
        [void](Ask 'resume_all')
        foreach ($d in $script:Drives) { try { [void](Ask 'sync' @{ drive_id = $d.id }) } catch { } }
        Start-Sleep -Seconds 20
        Need (-not (Ask 'folder.retry').found) 'Try again found a folder that is not there'
        Assert-SameRecords $script:records 'with the folder away'
        Assert-SameClouds $clouds 'with the folder away'
        Need (-not (Test-Path -LiteralPath $root)) 'the folder was made again'
    }
    Invoke-Check 'M2' 'the folder is away at a start: told, nothing changes, no folder is made' {
        Stop-Arborclone; Start-Arborclone
        Assert-Message $root
        Start-Sleep -Seconds 20
        Assert-SameRecords $script:records 'after a start with the folder away'
        Assert-SameClouds $clouds 'after a start with the folder away'
        Need (-not (Test-Path -LiteralPath $root)) 'the folder was made again'
        $named = @((Ask 'status').folder_missing.unsynced | Where-Object { $_.path -like '*not uploaded.txt' })
        Need ($named.Count -eq $script:Drives.Count) "$($named.Count) of $($script:Drives.Count) files not uploaded are named"
    }
    Invoke-Check 'M3' 'an empty folder in its place at a start: told, nothing changes, it stays empty' {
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
    Invoke-Check 'M4' 'the folder comes back: the waiting work is done, and nothing else' {
        Move-Folder $away $root
        Wait-For { $null -eq (Ask 'status').folder_missing } 90 'the folder to be found'
        Wait-For {
            $c = Get-Clouds
            -not @($script:Drives | Where-Object {
                $n = @($c[$_.name] -split "`n" | Where-Object { $_ -like "$runName/*.txt;*" } | ForEach-Object { ($_ -split ';')[0].Substring($runName.Length + 1) } | Sort-Object)
                ($n -join '|') -cne 'kept.txt|not uploaded.txt|renamed.txt' -and ($n -join '|') -cne 'kept.txt|not uploaded.txt|renamed.txt|to delete.txt'
            }).Count
        } 240 'the waiting work to reach every cloud'
        $c = Get-Clouds
        foreach ($d in $script:Drives) {
            # Nothing outside this run's folder, and "to rename" kept its ID.
            $out = { param($t) (@($t -split "`n" | Where-Object { $_ -notlike "$runName/*" }) -join "`n") }
            Need ((& $out $c[$d.name]) -ceq (& $out $clouds[$d.name])) "something else changed in the cloud of $($d.name)"
            foreach ($n in 'kept.txt', 'not uploaded.txt', 'renamed.txt') { Need (Test-Path -LiteralPath (Join-Path $root "$($d.name)\$runName\$n")) "$n is not in the folder of $($d.name)" }
        }
        Need (@(Ask 'trash.list' | ForEach-Object { $_ } | Where-Object { $_.path -like "$runName/*" }).Count -eq $script:Drives.Count) 'the Trash entries are not all there'
    }
    Invoke-Check 'M5' 'Start with a new folder: only when it is missing and after the question; clouds unchanged' {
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
    Invoke-Check 'M6' 'folder.txt lost, then empty: the folder in the other place is used, not the default one' {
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
