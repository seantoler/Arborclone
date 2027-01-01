<#
.SYNOPSIS
  Checks watch-round.ps1 and round-helpers.ps1 (DECISIONS.md D-082) with
  stand-in rounds in a temp folder, and the Drime trial (D-110) with a
  stand-in Drime: no test machine, no cloud, no token. Run by CI
  on Windows; also on this PC:

    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\retest\test-round-helpers.ps1

  Every process it starts is its own and is stopped at the end, also when a
  check fails. It never names a real machine: the stand-in rounds name
  'no-such-machine-arborclone-test'.

  -Only and -Except (patterns for a check's name) run a part, so that parts
  can run side by side. Leave the checks of watch-round.ps1 in one part:
  they stop each other's watchers. CI runs all of it.
#>
param([string]$Only, [string]$Except)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'round-helpers.ps1')
. (Join-Path $PSScriptRoot 'round-sheet.ps1')
$watch = Join-Path $PSScriptRoot 'watch-round.ps1'
$base = Join-Path ([IO.Path]::GetTempPath()) "arborclone-round-test-$([Guid]::NewGuid().ToString('N').Substring(0, 8))"
$root = Join-Path $base 'vm-runs-under-test'
[void](New-Item -ItemType Directory -Path $root -Force)
$started = New-Object System.Collections.ArrayList
$failed = New-Object System.Collections.ArrayList
$fake = 'no-such-machine-arborclone-test'

# Each check starts with none of the earlier checks' processes running.
function Stop-Started { foreach ($p in $started) { try { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; [void]$p.WaitForExit(5000) } } catch { } } }
$ran = @{ N = 0 }
function Check([string]$Name, [scriptblock]$Body) {
    if (($Only -and $Name -notmatch $Only) -or ($Except -and $Name -match $Except)) { return }
    $ran.N++
    Stop-Started
    try { & $Body; Write-Host "PASS  $Name" } catch { Write-Host "FAIL  $Name`n      $($_.Exception.Message)"; [void]$failed.Add($Name) }
}
function Need([bool]$Ok, [string]$Why) { if (-not $Ok) { throw $Why } }

function Start-Own([string]$File, [string[]]$Arguments, [string]$Out) {
    $a = @{ FilePath = $File; ArgumentList = $Arguments; PassThru = $true; WindowStyle = 'Hidden' }
    if ($Out) { $a.RedirectStandardOutput = $Out; $a.RedirectStandardError = "$Out.err" }
    $p = Start-Process @a
    [void]$started.Add($p)
    return $p
}

# A stand-in round: a file named vm-run.ps1 (what the checks look for),
# writing round.json, run.txt as vm-run.ps1 does, then summary.txt unless
# told not to, then living on for LingerSeconds.
$standIn = Join-Path $base 'vm-run.ps1'
[IO.File]::WriteAllText($standIn, @'
param([string]$Dir, [string]$Vm, [int]$Lines = 3, [switch]$NoSummary, [int]$LingerSeconds = 0, [int]$EverySeconds = 1)
[void](New-Item -ItemType Directory -Path $Dir -Force)
[IO.File]::WriteAllText((Join-Path $Dir 'round.json'), (@{ pid = $PID; vm = $Vm; started = (Get-Date).ToString('o') } | ConvertTo-Json))
$log = Join-Path $Dir 'run.txt'
function Say($t) { [IO.File]::AppendAllText($log, "$((Get-Date).ToString('HH:mm:ss'))  $t`r`n") }
Start-Sleep -Seconds 2
Say '== Retest kit (whole-cloud drives)'
for ($i = 1; $i -le $Lines; $i++) { Say "    [10:00:0$i] PASS  8a   Drive$i > Other   1.0s  Moved"; Say "    a line that is not a result $i"; Start-Sleep -Seconds $EverySeconds }
if (-not $NoSummary) {
    Say 'RESULT: PASSED.  Everything is in here'
    [IO.File]::WriteAllText((Join-Path $Dir 'summary.txt'), 'RESULT: PASSED')
}
Start-Sleep -Seconds $LingerSeconds
'@)

function Start-StandIn([string]$Name, [string[]]$More) {
    Start-Own 'powershell.exe' (@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$standIn`"", '-Dir', "`"$(Join-Path $root $Name)`"", '-Vm', $fake) + @($More | Where-Object { $_ }))
}
function Start-Watcher([string]$Out, [string[]]$More) {
    Start-Own 'powershell.exe' (@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$watch`"", '-RunsRoot', "`"$root`"", '-PollSeconds', '1', '-WarnGB', '0', '-StopGB', '0') + @($More | Where-Object { $_ })) $Out
}
function Wait-Gone($P, [int]$Seconds) { try { $P | Wait-Process -Timeout $Seconds -ErrorAction Stop } catch { }; $P.Refresh(); return $P.HasExited }
function Read-Out([string]$Out) { if (Test-Path -LiteralPath $Out) { Get-Content -LiteralPath $Out -Raw } else { '' } }

try {
    Check 'a watcher prints the results and ends by itself when the round writes its summary' {
        $r = Start-StandIn '20990101-000001' @('-LingerSeconds', '60')
        $out = Join-Path $base 'w1.txt'
        $w = Start-Watcher $out
        Need (Wait-Gone $w 45) "the watcher still runs 45 s after the round's summary: $(Read-Out $out)"
        $t = Read-Out $out
        Need ($t -match 'PASS  8a   Drive1' -and $t -match 'PASS  8a   Drive3') "the results are not all printed: $t"
        Need ($t -match 'RESULT: PASSED') "the result is not printed: $t"
        Need ($t -notmatch 'not a result') "a line that is not a result was printed: $t"
        Need ($t -match 'WATCH ENDED: the round has ended') "it did not say why it ended: $t"
        Need (-not $r.HasExited) 'the stand-in round should still be running (it outlives its summary)'
        Need (-not @(Get-ChildItem -LiteralPath (Join-Path $root '.watchers') -File -ErrorAction SilentlyContinue).Count) 'the watcher left its record behind'
        Stop-Process -Id $r.Id -Force
    }

    Check 'a watcher ends by itself when the round stops without a summary' {
        $r = Start-StandIn '20990101-000002' @('-NoSummary')
        $out = Join-Path $base 'w2.txt'
        $w = Start-Watcher $out
        Need (Wait-Gone $r 30) 'the stand-in round did not end'
        Need (Wait-Gone $w 30) "the watcher still runs 30 s after the round's process ended: $(Read-Out $out)"
        Need ((Read-Out $out) -match "WATCH ENDED: the round's process \d+ is gone, with no summary written") "it did not say the round stopped: $(Read-Out $out)"
    }

    Check 'a second watcher stops the first; only one runs' {
        $r = Start-StandIn '20990101-000003' @('-Lines', '60', '-NoSummary')
        $w1 = Start-Watcher (Join-Path $base 'w3a.txt')
        Start-Sleep -Seconds 6
        Need (-not $w1.HasExited) 'the first watcher ended too early'
        $out = Join-Path $base 'w3b.txt'
        $w2 = Start-Watcher $out @('-SkipExisting')
        Need (Wait-Gone $w1 20) 'the first watcher still runs after a second one started'
        Start-Sleep -Seconds 4
        Need (-not $w2.HasExited) "the second watcher ended: $(Read-Out $out)"
        Need ((Read-Out $out) -match 'Stopped the watcher before this one') "the second watcher did not say it stopped the first: $(Read-Out $out)"
        Stop-Process -Id $r.Id -Force
        Need (Wait-Gone $w2 20) 'the second watcher still runs after the round was stopped'
    }

    Check 'low memory: the watcher stops the round and ends' {
        $r = Start-StandIn '20990101-000004' @('-Lines', '60', '-NoSummary')
        $out = Join-Path $base 'w4.txt'
        # Any free memory counts as low with a limit of 1 PB.
        $w = Start-Own 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$watch`"", '-RunsRoot', "`"$root`"", '-PollSeconds', '1', '-WarnGB', '1000000', '-StopGB', '1000000') $out
        Need (Wait-Gone $w 45) "the watcher still runs: $(Read-Out $out)"
        Need (Wait-Gone $r 10) 'the round was not stopped'
        $t = Read-Out $out
        Need ($t -match 'LOW MEMORY' -and $t -match "STOPPED: the round's process is stopped; the machine '$fake': not shut down") "it did not say what it did: $t"
    }

    Check 'a process number of an earlier round, now another program''s, is no round: nothing is stopped' {
        $other = Start-Own 'powershell.exe' @('-NoProfile', '-Command', 'Start-Sleep -Seconds 120 # vm-run.ps1')
        $d = Join-Path $root '20990101-000006'
        [void](New-Item -ItemType Directory -Path $d -Force)
        [IO.File]::WriteAllText((Join-Path $d 'round.json'), (@{ pid = $other.Id; vm = $fake; started = (Get-Date).AddDays(-1).ToString('o') } | ConvertTo-Json))
        try {
            foreach ($more in @(), @('-Run', '20990101-000006')) {
                $out = Join-Path $base "w6-$($more.Count).txt"
                # Any free memory counts as low: a watcher that took it for a round would stop it.
                $w = Start-Own 'powershell.exe' (@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$watch`"", '-RunsRoot', "`"$root`"", '-PollSeconds', '1', '-WaitStartSeconds', '4', '-WarnGB', '1000000', '-StopGB', '1000000') + $more) $out
                Need (Wait-Gone $w 45) "the watcher still runs: $(Read-Out $out)"
                Need (-not $other.HasExited) "the other program was stopped: $(Read-Out $out)"
                Need ((Read-Out $out) -match 'WATCH ENDED' -and (Read-Out $out) -notmatch 'LOW MEMORY') "it followed the other program: $(Read-Out $out)"
            }
            [void](Clear-RoundLeftovers -RunsRoot $root)
            Need (-not $other.HasExited) 'the other program was stopped before a round'
        } finally { Remove-Item -LiteralPath $d -Recurse -Force }
    }

    Check 'before a round: a round still running stops it' {
        $r = Start-StandIn '20990101-000005' @('-Lines', '60', '-NoSummary')
        Start-Sleep -Seconds 4
        $threw = $null
        try { [void](Clear-RoundLeftovers -RunsRoot $root) } catch { $threw = $_.Exception.Message }
        Need ($threw -match 'another round is still running' -and $threw -match "process $($r.Id)") "no refusal: $threw"
        Stop-Process -Id $r.Id -Force
        [void](Wait-Gone $r 10)
    }

    Check 'before a round: a leftover watcher and a tail are stopped; another program is listed and left running' {
        # A run that ended long ago and a watcher told to follow it from
        # a round that never comes back.
        $w = Start-Own 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$watch`"", '-RunsRoot', "`"$root`"", '-Run', 'no-such-run', '-WaitStartSeconds', '600')
        $file = Join-Path $root 'old-run.txt'
        [IO.File]::WriteAllText($file, "old`r`n")
        $tailExe = @("$env:ProgramFiles\Git\usr\bin\tail.exe", (Get-Command tail.exe -ErrorAction SilentlyContinue | ForEach-Object Source)) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
        $tail = $null
        if ($tailExe) { $tail = Start-Own $tailExe @('-f', "`"$($file -replace '\\', '/')`"") }
        $other = Start-Own 'powershell.exe' @('-NoProfile', '-Command', "Start-Sleep -Seconds 120 # `"$file`"")
        Start-Sleep -Seconds 4
        Need (-not $w.HasExited) 'the leftover watcher ended by itself too early'
        $said = @(Clear-RoundLeftovers -RunsRoot $root)
        Need (Wait-Gone $w 10) "the leftover watcher was not stopped: $($said -join ' | ')"
        if ($tail) { Need (Wait-Gone $tail 10) "the tail was not stopped: $($said -join ' | ')" } else { Write-Host '      (no tail.exe on this computer: that part was not checked)' }
        Start-Sleep -Seconds 1
        Need (-not $other.HasExited) 'a program that is not the kit''s was stopped'
        Need (@($said | Where-Object { $_ -like 'NOTE: still open*' -and $_ -like "*process $($other.Id) *" }).Count -eq 1) "the other program was not listed: $($said -join ' | ')"
        Need (@($said | Where-Object { $_ -like 'Stopped a leftover*' }).Count -ge 1) "nothing said it was stopped: $($said -join ' | ')"
    }

    Check 'after a round: a watcher that does not end by itself is stopped' {
        $w = Start-Own 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$watch`"", '-RunsRoot', "`"$root`"", '-Run', 'no-such-run', '-WaitStartSeconds', '600')
        Start-Sleep -Seconds 4
        $said = @(Stop-RoundWatchers -RunsRoot $root -GraceSeconds 3)
        Need (Wait-Gone $w 10) "the watcher was not stopped: $($said -join ' | ')"
        Need (@($said | Where-Object { $_ -like "*process $($w.Id) *" }).Count -eq 1) "it was not said: $($said -join ' | ')"
    }

    # Free memory before a round: stand-in readings, no machine, no real wait.
    Check 'memory: a machine that is off needs its own memory and the margin' {
        Need ((Get-RoundMemoryNeed -MachineGB 8 -MachineRunning $false -MarginGB 5) -eq 13) 'an 8 GB machine that is off did not need 13 GB'
        Need ((Get-RoundMemoryNeed -MachineGB 8 -MachineRunning $true -MarginGB 5) -eq 5) 'a running 8 GB machine (its memory already taken) did not need just the margin'
    }

    Check 'memory: enough free starts at once, with nothing said' {
        $said = New-Object System.Collections.ArrayList
        $r = Wait-RoundMemory -NeedGB 13 -GetFreeGB { 17.0 } -Say { param($t) [void]$said.Add($t) } -PollSeconds 0
        Need $r.Ok 'it did not start with 17 GB free for 13 needed'
        Need ($said.Count -eq 0) "it said something: $($said -join ' | ')"
    }

    Check 'memory: too little free waits, says free and needed, and starts once there is enough' {
        $readings = [System.Collections.Queue]::new(@(9.2, 9.4, 11.0, 13.5))
        $said = New-Object System.Collections.ArrayList
        $r = Wait-RoundMemory -NeedGB 13 -GetFreeGB { $readings.Dequeue() } -Say { param($t) [void]$said.Add($t) } -PollSeconds 0
        Need $r.Ok 'it did not start once 13.5 GB were free'
        Need ($readings.Count -eq 0) "it started before the reading that was enough ($($readings.Count) left)"
        Need ($said.Count -ge 2) "it did not say it waited and then that it starts: $($said -join ' | ')"
        Need ($said[0] -like '*9.2 GB free*' -and $said[0] -like '*needs 13.0 GB*') "the first line does not say free and needed: $($said[0])"
        Need ($said[-1] -like '*13.5 GB free*') "the last line does not say what was free when it started: $($said[-1])"
    }

    Check 'memory: a limit on the wait ends it without starting' {
        $said = New-Object System.Collections.ArrayList
        $r = Wait-RoundMemory -NeedGB 13 -GetFreeGB { 6.0 } -Say { param($t) [void]$said.Add($t) } -PollSeconds 0 -MaxWaitMinutes 0.0001
        Need (-not $r.Ok) 'it said yes with 6 GB free for 13 needed'
        Need ($said[-1] -like '*6.0 GB free*' -and $said[-1] -like '*13.0 GB*') "the last line does not say free and needed: $($said[-1])"
    }

    # Check 15's folder ID from rclone's listing: the one entry named, not
    # every entry's (round 20261221-144158).
    Check 'kit: a folder''s ID is read from a listing of several' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $lines = @('[', '{"Path":"other","Name":"other","IsDir":true,"ID":"id-other"},', '{"Path":"_synclone-test","Name":"_synclone-test","IsDir":true,"ID":"id-wanted"},', '{"Path":"_Synclone-test","Name":"_Synclone-test","IsDir":true,"ID":"id-case"}', ']')
        $id = Get-ListedId $lines '_synclone-test'
        Need ($id -ceq 'id-wanted') "it read '$id'"
        $one = Get-ListedId '[{"Path":"a","Name":"a","IsDir":true,"ID":"id-a"}]' 'a'
        Need ($one -ceq 'id-a') "one entry: it read '$one'"
        $none = Get-ListedId '[]' 'a'
        Need ($none -eq '') "nothing listed: it read '$none'"
    }

    # Check D3: File Explorer said "Error 0x80070184" and the kit said there
    # was no error either (round 20261228-094012).
    Check 'kit: File Explorer''s failed copy is an error box, a copy that runs is none' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $why = 'An unexpected error is keeping you from copying the file. If you continue to receive this error, you can use the error code to search for help with this problem.'
        $said = "$why Error 0x80070184: The cloud sync provider failed to perform the operation due to network being unavailable. zip two"
        foreach ($c in '#32770', 'OperationStatusWindow') {
            foreach ($t in 'Copy File', '1 Interrupted Action') { foreach ($bar in $true, $false) { Need (Test-ErrorBox $c $t $said $bar) "not taken for an error: $c '$t' (bar: $bar)" } }
        }
        Need (Test-ErrorBox '#32770' 'Compressed (zipped) Folders Error' 'File not found or no read permission.' $false) 'the zip folder''s own box is not taken for an error'
        Need (-not (Test-ErrorBox 'OperationStatusWindow' '45% complete' 'Copying 1 item from a to b' $true)) 'a running copy is taken for an error'
        Need (-not (Test-ErrorBox 'OperationStatusWindow' '' '' $false)) 'a copy window that just opens is taken for an error'
        Need (-not (Test-ErrorBox '#32770' 'Compressing...' '' $false)) 'Compressing... is taken for an error'
        Need (-not (Test-ErrorBox '#32770' '' 'Compressing' $true)) 'a box with a progress bar is taken for an error'
        Need (-not (Test-ErrorBox 'CabinetWClass' 'Error 0x80070184' $said $false)) 'a folder window is taken for an error'
    }

    # Check 19b's preparation (round 20261228-094012).
    Check 'kit: check 19 frees the large file only when it is on this computer' {
        $text = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'retest.ps1'))
        $asks = @([regex]::Matches($text, "(?m)^.*Set-FreeUpSpace \`$d 'c12/large\.bin'.*`$") | ForEach-Object { $_.Value })
        Need ($asks.Count -eq 1) "asked in $($asks.Count) places"
        Need ($asks[0] -like "*-not (Test-CloudOnly `$d 'c12/large.bin'))*") "asked whatever it is: $($asks[0].Trim())"
    }

    Check 'kit: a folder without an ID is not applicable only for the kit''s local drives' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $noId = @('[', '{"Path":"_synclone-test","Name":"_synclone-test","IsDir":true},', '{"Path":"b","Name":"b","IsDir":true}', ']')
        $a = Get-FolderIdAnswer $noId '_synclone-test' $true
        Need ($a.Status -eq 'N/A') "local, no ID: $($a.Status)"
        $a = Get-FolderIdAnswer $noId '_synclone-test' $false
        Need ($a.Status -eq 'FAIL' -and $a.Why -like 'no ID for*') "a real cloud, no ID: $($a.Status) $($a.Why)"
        foreach ($local in $true, $false) {
            $a = Get-FolderIdAnswer $noId 'not there' $local
            Need ($a.Status -eq 'FAIL') "not listed (local: $local): $($a.Status)"
            $a = Get-FolderIdAnswer '[{"Path":"a","Name":"a","IsDir":true,"ID":"id-a"}]' 'a' $local
            Need ($a.Status -eq 'ID' -and $a.Id -ceq 'id-a') "an ID (local: $local): $($a.Status) '$($a.Id)'"
        }
    }

    Check 'kit: check 14 tells every place a name is in, and never a secret' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $texts = @{
            'summary.json' = "{`r`n  ""trash_auto_empty_days"": null,`r`n  ""note"": ""an Empty one, empty""`r`n}"
            'daemon-1.log' = "first`nempty`nlast SECRETabc"
            'daemon-2.log' = 'nothing here'
        }
        $f = Find-InReport $texts @(@{ Label = 'the name'; Text = 'empty'; Name = $true }, @{ Label = 'a token'; Text = 'SECRETabc' }, @{ Label = 'another'; Text = 'qzx-nothing-written'; Name = $true })
        Need ($f.Count -eq 3) "it told $($f.Count): $($f -join ' | ')"
        Need ($f[0] -ceq 'the name is in daemon-1.log, 1 place(s): line 2') "the log: $($f[0])"
        Need ($f[1] -ceq 'the name is in summary.json, 3 place(s): line 2 (the field "trash_auto_empty_days"), line 3, line 3') "the summary: $($f[1])"
        Need ($f[2] -ceq 'a token is in daemon-1.log, 1 place(s): line 3') "the token: $($f[2])"
        Need (($f -join ' ') -notlike '*SECRETabc*') 'it told the secret'
        $none = Find-InReport $texts @(@{ Label = 'x'; Text = 'qzx' })
        Need ($none.Count -eq 0) "nothing there: $($none -join ' | ')"
        $codes = Find-InReport @{ 'a.log' = "c1/f-85b9cf.txt`nf-85b9cf/f.txt" } @(@{ Label = 'the name'; Text = 'f.txt'; Name = $true })
        Need (($codes -join '|') -ceq 'the name is in a.log, 1 place(s): line 2') "a code's end is no name, a name beside a code is: $($codes -join '|')"
    }

    Check 'kit: check 14 reads the names of deleted and renamed files from rclone''s log' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $n = Get-RcloneLogNames @(
            '2026/12/23 10:00:00 INFO  : a one.txt: Copied (new) to: run/c1/a two.txt',
            '2026/12/23 10:00:00 DEBUG : run/b (2), c.txt.1a2b3c4d.partial: renamed to: run/b (2), c.txt',
            '2026/12/23 10:00:00 INFO  : New folder: Making directory',
            '2026/12/23 10:00:00 ERROR : rc: "operations/list": error: directory not found',
            '2026/12/23 10:00:00 NOTICE: Serving remote control on http://127.0.0.1:1/',
            '  "path": "x"')
        Need (($n -join '|') -eq (@('a one.txt', 'a two.txt', 'b (2), c.txt', 'b (2), c.txt.1a2b3c4d.partial', 'c1', 'New folder', 'run' | Sort-Object) -join '|')) ($n -join '|')
    }

    # A stand-in Arborclone with a clock of its own: $at says when the entry
    # comes into the Trash and how long emptying it takes.
    Check 'kit: Empty Trash is waited for while anything is still going on, up to a limit' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $run = {
            param([double]$EntryAt, [double]$EmptyTakes, [bool]$Stuck = $false, [double]$BackAt = -1)
            $w = @{ T = 0.0; Asked = $null; Gone = $false; Back = $BackAt; EntryAt = $EntryAt }
            $zero = [datetime]'2026-01-01'
            $entry = { $w.T -ge $w.EntryAt -and -not $w.Gone }.GetNewClosure()
            Wait-TrashEmptied -LimitSec 300 -Now { $zero.AddSeconds($w.T) }.GetNewClosure() -Pause { $w.T += 0.7 }.GetNewClosure() -Trash {
                if ($null -ne $w.Asked -and -not $Stuck -and $w.T - $w.Asked -ge $EmptyTakes) { $w.Gone = $true }
                if (& $entry) { [pscustomobject]@{ id = 7 } }
            }.GetNewClosure() -Ops {
                if ($w.T -lt $w.EntryAt) { 'a file before the folder' }
                elseif ($null -ne $w.Asked -and -not $w.Gone -and -not $Stuck) { 'deleting' }
            }.GetNewClosure() -Empty { param($Own) if (@($Own).Count -ne 1 -or $Own[0].id -ne 7) { throw 'not its entry' }; $w.Asked = $w.T }.GetNewClosure() -Again {
                if ($w.Back -ge 0 -and $w.T -ge $w.Back) { $w.Back = -1; $w.EntryAt = $w.T + 5; $w.Gone = $false; $w.Asked = $null; $true } else { $false }
            }.GetNewClosure()
        }
        $r = & $run 10 60
        Need ($r.Done -and $r.Entries -eq 1 -and $r.Rounds -eq 1) "an entry after 10 s, a minute to empty: $($r | ConvertTo-Json -Compress)"
        Need ($r.FirstSec -ge 10 -and $r.FirstSec -lt 11 -and $r.EmptySec -ge 60 -and $r.EmptySec -lt 62) "its times: $($r.FirstSec) and $($r.EmptySec)"
        $r = & $run 1 1 $false 3
        Need ($r.Done -and $r.Rounds -eq 2) "something put back is removed and emptied too: $($r | ConvertTo-Json -Compress)"
        $r = & $run 10 5000
        Need (-not $r.Done -and $r.Why -like 'still not done after 300 s: 1 entries*1 steps open*') "the limit: $($r.Why)"
        $r = & $run 1 1 $true
        Need (-not $r.Done -and $r.Why -like '1 of its entries are still in the Trash*5 times*') "an entry that stays: $($r.Why)"
    }

    Check 'kit: -Local reads only the run''s own rclone files; a round reads the tester''s own too' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $f = @(Get-ReportSecretFiles $true 'C:\run\state' 'C:\run\rclone.conf' 'C:\person\Roaming')
        Need (($f -join '|') -ceq 'C:\run\state\rclone.conf|C:\run\rclone.conf') "-Local: $($f -join '|')"
        $f = @(Get-ReportSecretFiles $false 'C:\app' 'C:\temp\kit.conf' 'C:\person\Roaming')
        Need (($f -join '|') -ceq 'C:\app\rclone.conf|C:\person\Roaming\rclone\rclone.conf') "a round: $($f -join '|')"
        $said = ''
        try { [void](Get-ReportSecretFiles $true 'C:\run\state' '' 'C:\person\Roaming') } catch { $said = "$($_.Exception.Message)" }
        Need ($said -like '*without its own rclone file*') "-Local without its file: '$said'"
        # The person's folder is named nowhere else in retest.ps1.
        $ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'retest.ps1'), [ref]$null, [ref]$null)
        $uses = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.VariablePath.UserPath -in 'env:APPDATA', 'env:USERPROFILE' }, $true))
        Need ($uses.Count -eq 1) "retest.ps1 names the person's folder $($uses.Count) times"
        Need ($uses[0].Parent -is [System.Management.Automation.Language.CommandAst] -and $uses[0].Parent.GetCommandName() -eq 'Get-ReportSecretFiles') 'retest.ps1 uses the person''s folder outside Get-ReportSecretFiles'
    }

    Check 'kit: check 18 is not applicable only for a developer build under -Local with that exact answer' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $exact = 'update.check: checking for a new version is not part of this build'
        $no = { throw $exact }
        $a = Get-UpdateAnswer $true $no $true $false
        Need ($a.Status -eq 'N/A') "a developer build under -Local: $($a.Status)"
        # What it says, or the answer it threw on.
        $try = { param($On, $Ask, $Local, $Installed) try { (Get-UpdateAnswer $On $Ask $Local $Installed).Status } catch { "threw: $($_.Exception.Message)" } }
        foreach ($c in @(@($true, $true), @($false, $false), @($false, $true))) {
            $s = & $try $true $no $c[0] $c[1]
            Need ($s -ceq "threw: $exact") "that answer, local $($c[0]), installed $($c[1]): $s"
        }
        foreach ($other in 'update.check: GitHub answered 403 Forbidden', "$exact.", 'checking for a new version is not part of this build') {
            $s = & $try $true { throw $other } $true $false
            Need ($s -ceq "threw: $other") "another error: $s"
        }
        # The switch comes first: off (or unknown), it fails and nothing is asked.
        foreach ($off in $false, $null) {
            $asked = @{ n = 0 }
            $s = & $try $off { $asked.n++; throw $exact } $true $false
            Need ($s -like 'threw: the new-version switch is not on*' -and $asked.n -eq 0) "the switch '$off': $s, asked $($asked.n)"
        }
        $a = Get-UpdateAnswer $true { @{ latest = $true } } $true $true
        Need ($a.Status -eq 'ANSWER' -and $a.Reply.latest) "an answer: $($a.Status)"
    }

    # Check 11 brings a sign-in in again (D-092): only one this run removed
    # as a copy, and only the drive that makes is forgotten.
    Check 'kit: brings in only a sign-in it removed, and forgets only the drive that makes' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $removed = @(@{ Remote = 'od'; Copy = $true }, @{ Remote = 'made-by-arborclone'; Copy = $false })
        Need ($null -eq (Get-BringInRefusal @('od') $removed)) 'the removed copy is refused'
        foreach ($bad in @('gd'), @('made-by-arborclone'), @('OD'), @('od', 'gd'), @(), @('')) {
            Need ([bool](Get-BringInRefusal $bad $removed)) "brought in: $($bad -join ', ')"
        }
        Need ([bool](Get-BringInRefusal @('od') @())) 'brought in with nothing removed'
        $brought = New-Object System.Collections.ArrayList; [void]$brought.Add([int64]7)
        Need ($null -eq (Get-DisconnectRefusal @{ drive_id = 3 } $brought)) 'an ordinary Disconnect is refused'
        Need ($null -eq (Get-DisconnectRefusal @{ drive_id = 7; forget = $true } $brought)) 'the brought-in drive cannot be forgotten'
        Need ([bool](Get-DisconnectRefusal @{ drive_id = 3; forget = $true } $brought)) 'another drive is forgotten'
        Need ([bool](Get-DisconnectRefusal @{ drive_id = 7; forget = $true; sign_out = $true } $brought)) 'it signs out'
        Need ([bool](Get-DisconnectRefusal @{ drive_id = 3; forget = $true } @())) 'a drive is forgotten with nothing brought in'
    }
    Check 'kit: a changed settings file is noticed, and only its names are read' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $f = Join-Path $base 'names.conf'
        [IO.File]::WriteAllText($f, "[od]`ntype = onedrive`ntoken = [gd]x`n`n[My Drive]`ntype = drive`n")
        Need ((Test-SignInNamed $f 'od') -and (Test-SignInNamed $f 'My Drive')) 'a name is not found'
        Need (-not (Test-SignInNamed $f 'gd') -and -not (Test-SignInNamed $f 'OD')) 'a name is found that is not there'
        $a = Get-FileStamp $f
        Need ($a -eq (Get-FileStamp $f)) 'the same file has two stamps'
        [IO.File]::AppendAllText($f, "`n")
        Need ($a -ne (Get-FileStamp $f)) 'a changed file has the same stamp'
        Need ($null -eq (Get-FileStamp (Join-Path $base 'none.conf'))) 'a missing file has a stamp'
    }

    Check 'kit: the Arborclone folder is moved only to check 19''s own places' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $own = @('C:\Users\t\Arborclone', 'T:\Arborclone kit\Arborclone')
        Need ($null -eq (Get-MoveRefusal @{ path = 'T:\Arborclone kit\Arborclone\' } $own)) 'its own place is refused'
        Need ([bool](Get-MoveRefusal @{ path = 'D:\Arborclone' } $own)) 'another place is allowed'
        Need ([bool](Get-MoveRefusal @{ path = '' } $own)) 'no place is allowed'
        Need ([bool](Get-MoveRefusal @{ path = 'C:\Users\t\Arborclone' } @())) 'allowed before check 19 named its places'
    }
    Check 'kit: a file that changed, went or came in a move is told' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        Need (@(Compare-Lines @('a|1', 'b|2') @('b|2', 'a|1')).Count -eq 0) 'the same files differ'
        Need (@(Compare-Lines @() @()).Count -eq 0) 'two empty lists differ'
        Need ((@(Compare-Lines @('a|1') @()) -join '') -eq 'before: a|1') 'an empty list is told as a line'
        Need (@(Compare-Lines @('A|1') @('a|1')).Count -eq 2) 'a changed letter is not told'
        Need ((@(Compare-Lines @('a|1', 'b|2') @('a|1')) -join '') -eq 'before: b|2') 'a file that went is not told'
        Need ((@(Compare-Lines @('a|1') @('a|1', 'c|3')) -join '') -eq 'after: c|3') 'a file that came is not told'
    }

    # Every service call retest.ps1 makes is in its own list of calls, which
    # refuses anything else (the first round of service batch PR 2, 21 Dec:
    # checks 14 and 15 were refused there, as 'the kit does not call ...').
    Check 'kit: every call retest.ps1 makes is in its list of allowed calls' {
        $errs = $null
        $ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'retest.ps1'), [ref]$null, [ref]$errs)
        Need ($errs.Count -eq 0) "retest.ps1 does not parse: $($errs[0])"
        $list = $ast.Find({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and "$($n.Left)" -eq '$script:AllowedMethods' }, $true)
        Need ([bool]$list) 'retest.ps1 has no $script:AllowedMethods'
        $allowed = @($list.Right.FindAll({ param($n) $n -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true) | ForEach-Object Value)
        # A call marked -Setup (making the kit's own local drives) is not
        # checked against the list, by design.
        $calls = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Invoke-Rpc' -and -not @($n.CommandElements | Where-Object { $_ -is [System.Management.Automation.Language.CommandParameterAst] -and $_.ParameterName -eq 'Setup' }).Count }, $true) |
                ForEach-Object { $_.CommandElements[1] } | Where-Object { $_ -is [System.Management.Automation.Language.StringConstantExpressionAst] } | ForEach-Object Value | Sort-Object -Unique)
        Need ($calls.Count -gt 10) "found only $($calls.Count) calls: the search is wrong"
        $missing = @($calls | Where-Object { $allowed -notcontains $_ })
        Need ($missing.Count -eq 0) "called but not allowed: $($missing -join ', ')"
    }

    # A stand-in round's files, as a round leaves them (D-106). $Parts: which
    # reports it has, "retest-WholeCloud" and so on; $No12 leaves one
    # drive's check 12 without a result, $Broke a desktop part that stopped.
    function New-RoundFiles([string]$RunsRoot, [string]$Run, [string[]]$Large, [string[]]$Desk, [switch]$No12, [switch]$Broke, [string[]]$Fails) {
        $dir = Join-Path $RunsRoot $Run
        $log = New-Object System.Collections.ArrayList
        [void]$log.Add('23:50:00  Test machine run')
        foreach ($m in 'WholeCloud', 'Folder') {
            $what = if ($m -eq 'WholeCloud') { 'whole-cloud drives' } else { 'one-folder drives on _synclone-test' }
            $x = if ($m -eq 'WholeCloud') { '' } else { '_synclone-test' }
            $h = if ($m -eq 'WholeCloud') { '23' } else { '00' }
            $r = @("PASS  0   Drime$x   0.5s  Ready", "PASS  0   OneDrive$x   0.5s  Ready", "$(if ($Fails -contains '8a') { 'FAIL' } else { 'PASS' })  8a  Drime$x   700.0s  Moved")
            if ($Large -contains $m) {
                $r += "PASS  12  Drime$x   600.0s  Large", "PASS  16  Drime$x   30.0s  Awake", "FAIL  16  OneDrive$x   30.0s  Awake"
                $r += $(if ($No12) { "INCONCLUSIVE  12  OneDrive$x   1.0s  Large" } else { "PASS  12  OneDrive$x   100.0s  Large" })
            }
            $d = Join-Path $dir "arborclone-retest-$(if ($x) { '20990101-000200' } else { '20990101-000100' })"
            [void](New-Item -ItemType Directory -Force $d)
            [IO.File]::WriteAllLines((Join-Path $d 'report.txt'), [string[]](@('RESULT: PASSED: 1 passed', '') + $r))
            [void]$log.Add("${h}:51:00  == Retest kit ($what)")
            $min = 51; foreach ($l in $r) { $min++; [void]$log.Add("${h}:${min}:00      [10:00:00] $l") }
            [void]$log.Add("${h}:59:30  == Retest kit ($what): done (8 min)")
            if ($Desk -contains $m) {
                $r = if ($Broke) { @("PASS  D1  Drime$x   60.0s  Home", 'FAIL  -   (the machine)   0.0s  The desktop checks could not run') } else { @("PASS  D1  Drime$x   60.0s  Home", 'PASS  D8  (the machine)   1.0s  One entry') }
                $d = Join-Path $dir "arborclone-desktop-checks-$(if ($x) { '20990101-000400' } else { '20990101-000300' })"
                [void](New-Item -ItemType Directory -Force $d)
                [IO.File]::WriteAllLines((Join-Path $d 'report.txt'), [string[]]$r)
            }
        }
        $d = Join-Path $dir 'arborclone-tray-panel-check-20990101-000500'
        [void](New-Item -ItemType Directory -Force $d)
        [IO.File]::WriteAllLines((Join-Path $d 'report.txt'), [string[]]@('PASS left click opens the panel at 100 %', '    the panel is shown'))
        foreach ($l in '01:00:00  == Tray panel check', '01:00:30      PASS left click opens the panel at 100 %', '01:01:00  == Tray panel check: done (1 min)') { [void]$log.Add($l) }
        [IO.File]::WriteAllLines((Join-Path $dir 'run.txt'), [string[]]@($log))
        return $dir
    }

    Check 'the large files and the desktop checks take turns, on different kinds of drives' {
        $rr = Join-Path $base 'turns'; [void](New-Item -ItemType Directory -Force $rr)
        $seen = @()
        foreach ($i in 1..4) {
            $t = Read-RoundTurns $rr
            $seen += "$($t.LargeFiles)/$($t.Desktop)"
            $dir = New-RoundFiles $rr "2099010$i-000000" @($t.LargeFiles) @($t.Desktop)
            [void](Update-RoundTurns $rr $t (Get-PartsRun $dir))
        }
        Need (($seen -join ' ') -eq 'WholeCloud/Folder Folder/WholeCloud WholeCloud/Folder Folder/WholeCloud') "the turns were: $($seen -join ' ')"
    }

    Check 'a part that did not run to its end keeps its turn; the other one passes on' {
        $rr = Join-Path $base 'turns-kept'; [void](New-Item -ItemType Directory -Force $rr)
        $t = Read-RoundTurns $rr
        $n = Update-RoundTurns $rr $t (Get-PartsRun (New-RoundFiles $rr '20990101-000000' @('WholeCloud') @('Folder') -No12))
        Need ($n.LargeFiles -eq 'WholeCloud' -and $n.Desktop -eq 'WholeCloud') "check 12 showed nothing on one drive: $($n | ConvertTo-Json -Compress)"
        $n = Update-RoundTurns $rr $t (Get-PartsRun (New-RoundFiles $rr '20990102-000000' @('WholeCloud') @('Folder') -Broke))
        Need ($n.LargeFiles -eq 'Folder' -and $n.Desktop -eq 'Folder') "the desktop checks broke off: $($n | ConvertTo-Json -Compress)"
        $n = Update-RoundTurns $rr $t (Get-PartsRun (New-RoundFiles $rr '20990103-000000' @() @()))
        Need ($n.LargeFiles -eq 'WholeCloud' -and $n.Desktop -eq 'Folder') "neither ran: $($n | ConvertTo-Json -Compress)"
        [IO.File]::WriteAllText((Join-Path $rr 'turns.json'), '{"LargeFiles":"Folder","Desktop":"nonsense"')
        $t = Read-RoundTurns $rr
        Need ($t.LargeFiles -eq 'WholeCloud' -and $t.Desktop -eq 'Folder') 'a broken file should start from the beginning'
    }

    Check 'the time sheet: minutes a check took, when it last failed, and the last real fault it caught' {
        $rr = Join-Path $base 'sheet'; [void](New-Item -ItemType Directory -Force $rr)
        [void](New-RoundFiles $rr '20981230-000000' @() @() -Fails @('8a'))
        [void](New-RoundFiles $rr '20981231-000000' @() @() -Fails @('8a'))
        $dir = New-RoundFiles $rr '20990101-000000' @('WholeCloud') @('Folder')
        [void](New-RoundFiles $rr '20990102-000000' @() @() -Fails @('0'))
        $csv = Join-Path $rr 'caught.csv'
        [IO.File]::WriteAllLines($csv, [string[]]@('check,run,cause,what', '8a,20981230-000000,program,"a real fault, once"', '8a,20981231-000000,kit,the kit''s own', '0,20981208,program,on its day alone'))
        $rows = @(Get-TimeSheetRows $dir $rr $csv)
        $of = { param($id) $rows | Where-Object { $_.Check -eq $id } }
        $a = & $of '8a'
        # 1 minute in each kind of drives, not the 700 seconds the kit wrote.
        Need ($a.WholeCloud -eq 60 -and $a.Folder -eq 60 -and $a.Total -eq 120) "8a: $($a.WholeCloud) + $($a.Folder) s"
        Need ($a.LastFailed -eq '20981231-000000' -and $a.Cause -eq 'kit') "8a last failed: $($a.LastFailed) ($($a.Cause))"
        Need ($a.LastCaught -eq '20981230-000000' -and $a.Caught -eq 'a real fault, once') "8a last caught: $($a.LastCaught)"
        $b = & $of '16'
        Need ($b.Result -eq '1 failed' -and $b.LastFailed -eq '20990101-000000' -and $b.Cause -eq 'not recorded' -and -not $b.LastCaught) "16: $($b.Result), $($b.LastFailed), $($b.Cause)"
        Need ((& $of '12').WholeCloud -eq 120 -and (& $of '12').Folder -eq 0) 'check 12 ran on whole clouds only'
        $z = & $of '0'
        Need ($z.LastCaught -eq '20981208' -and $z.LastFailed -eq '20981208') "a later round's failure is not this one's: $($z.LastFailed)"
        $p = & $of 'tray-panel-check'
        Need ($p.Other -eq 30) "the tray panel check, which writes no times: $($p.Other) s"
        $text = @(Format-TimeSheet $dir $rows @('Turns: x')) -join "`n"
        Need ($text -match '71\.0 minutes in all') "past midnight: $text"
        Need ($text -match '(?m)^8a .*2098-12-31 \(kit\) +2098-12-30: a real fault, once$') "the line of 8a: $text"
        Need ($text -match '(?m)^ +8\.5  Retest kit \(whole-cloud drives\)$') "the steps: $text"
    }

    Check 'caught.csv: every line has a check, a round, a cause and what it was' {
        $all = @(Read-Caught (Join-Path $PSScriptRoot 'caught.csv'))
        Need ($all.Count -gt 40) "only $($all.Count) lines"
        foreach ($c in $all) {
            Need ($c.check -and $c.what -and $c.run -match '^\d{8}(-\d{6})?$' -and @('program', 'kit', 'cloud', 'unknown') -ccontains $c.cause) "not right: $($c | ConvertTo-Json -Compress)"
        }
        $twice = @($all | Group-Object { "$($_.check) $($_.run)" } | Where-Object { $_.Count -gt 1 })
        Need (-not $twice.Count) "there twice: $(@($twice | ForEach-Object Name) -join ', ')"
    }

    # The way to the clouds at the start of a round (D-109). Each look is a
    # list of kinds that answer; the others do not.
    function Invoke-StandInClouds([object[]]$Looks) {
        $s = @{ Order = @(); Said = @(); Threw = $null; Looks = $Looks }
        try {
            Confirm-CloudsReached -Say { param($t) $s.Said += "$t" } -NewAddress { $s.Order += 'address'; 'a new address' } -Look {
                $n = @($s.Order | Where-Object { $_ -eq 'look' }).Count
                $s.Order += 'look'
                if ($n -ge $s.Looks.Count) { throw 'looked more often than it should' }
                & $s.Looks[$n]
            }
        } catch { $s.Threw = $_.Exception.Message }
        return $s
    }
    function New-Answers([string[]]$Reached, [string[]]$Not = @()) {
        foreach ($k in $Reached) { [pscustomobject]@{ Kind = $k; Reached = $true; Why = '' } }
        foreach ($k in $Not) { [pscustomobject]@{ Kind = $k; Reached = $false; Why = 'no such host' } }
    }

    Check 'the start of a round: all three clouds reached' {
        $s = Invoke-StandInClouds @({ New-Answers 'drive', 'onedrive', 'drime' })
        Need (-not $s.Threw) "it stopped: $($s.Threw)"
        Need (($s.Order -join ' ') -eq 'address look') "the order was: $($s.Order -join ' ')"
        Need (@($s.Said)[-1] -eq 'The machine reaches Google Drive, OneDrive, Drime.') "it said: $($s.Said -join ' / ')"
    }

    Check 'the start of a round: one cloud not reached stops it after two tries, by name' {
        foreach ($one in @(@('drive', 'Google Drive'), @('onedrive', 'OneDrive'), @('drime', 'Drime'))) {
            $rest = @('drive', 'onedrive', 'drime' | Where-Object { $_ -ne $one[0] })
            # (No GetNewClosure around a function of this script: it is found only
            # when the script was started with -File, not as GitHub starts it.)
            $look = { New-Answers $rest @($one[0]) }
            # A cloud nothing is said about has not been reached either.
            $silent = { New-Answers $rest }
            foreach ($l in $look, $silent) {
                $s = Invoke-StandInClouds @($l, $l)
                Need (($s.Order -join ' ') -eq 'address look address look') "$($one[1]): the order was: $($s.Order -join ' ')"
                Need ("$($s.Threw)" -like "the test machine can't reach $($one[1]), also after*") "$($one[1]): $($s.Threw)"
                Need (-not (@($s.Said) -like 'The machine reaches*').Count) "$($one[1]): it said the clouds were reached"
            }
        }
        # The look itself failing, and no address given.
        $s = Invoke-StandInClouds @({ throw 'no sign-ins' }, { throw 'no sign-ins' })
        Need ("$($s.Threw)" -like "*can't reach Google Drive, OneDrive, Drime, also*") "the look failed: $($s.Threw)"
        # Two sign-ins of one service: both must answer.
        $two = { New-Answers 'drive', 'onedrive', 'drime' 'onedrive' }
        Need ("$((Invoke-StandInClouds @($two, $two)).Threw)" -like "*can't reach OneDrive, also*") 'one of two OneDrives not reached was let through'
    }

    Check 'the start of a round: a cloud reached only on the second try is enough' {
        $s = Invoke-StandInClouds @({ New-Answers 'drive', 'drime' 'onedrive' }, { New-Answers 'drive', 'onedrive', 'drime' })
        Need (-not $s.Threw) "it stopped: $($s.Threw)"
        Need (($s.Order -join ' ') -eq 'address look address look') "the order was: $($s.Order -join ' ')"
        Need (@($s.Said) -contains 'Not reached: OneDrive (no such host)') "it said: $($s.Said -join ' / ')"
        Need (@($s.Said)[-1] -like '*on the second try.') "it said: $($s.Said -join ' / ')"
        # Another cloud missing the second time is not enough.
        $s = Invoke-StandInClouds @({ New-Answers 'drive', 'drime' 'onedrive' }, { New-Answers 'onedrive', 'drime' 'drive' })
        Need ("$($s.Threw)" -like "*can't reach Google Drive, also*") "the second try: $($s.Threw)"
    }

    Check 'vm-run.ps1 looks at the clouds after the restore and before it puts anything into the machine' {
        $t = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'vm-run.ps1'))
        $at = $t.IndexOf('Confirm-CloudsReached -NewAddress')
        Need ($at -gt $t.IndexOf('Restore-VMSnapshot -VMName') -and $t.IndexOf('Restore-VMSnapshot -VMName') -gt 0) 'not after the restore'
        foreach ($later in 'Copy-Item -ToSession', 'Windows Update held', "Invoke-Step 'Install'", '-Step Before') {
            Need ($t.IndexOf($later) -gt $at -and $at -gt 0) "'$later' comes before the look at the clouds"
        }
    }

    # -----------------------------------------------------------------
    # The Drime trial (D-110), with a stand-in for Drime, for rclone and for
    # GitHub. No token, no cloud, nothing installed.
    . (Join-Path $PSScriptRoot 'drime-trial-lib.ps1')
    . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
    $trialWords = Get-TrialWords @((Join-Path $PSScriptRoot 'retest.ps1'), (Join-Path $PSScriptRoot 'kit-helpers.ps1'))
    $trialToken = '90417|Hy5tRw8QzLm2Vb7NxKc4Jd9PfGs6TeUa1Yo3Ri'
    $trialUser = '{"user":{"id":6204417,"email":"some.body@example.invalid","display_name":"Orsolya Brandtner","first_name":"Orsolya","last_name":"Brandtner"},"status":"success"}'
    $trialCommit = '0123456789abcdef0123456789abcdef01234567'
    $trialSum = 'a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90'

    # A Drime account in memory: every path of the whole account, folders
    # ending in "/". rclone's two sign-ins see it from the top and from
    # _synclone-test. Writes counts what changed it.
    function New-StandInTrial([string[]]$Paths = @('synclone-throwaway-account.txt', '_synclone-test/', 'holiday plans.docx'), [string]$Run = 'github-7-1') {
        $c = @{ Files = [ordered]@{}; Next = 1300000100; Writes = 0; Log = New-Object System.Collections.ArrayList; Web = @{}; Fail = $null; Fixed = $null; BadFix = $false; Runs = @{}; Known = 0; First = New-Object System.Collections.ArrayList; Waits = New-Object System.Collections.ArrayList }
        foreach ($p in $Paths) { $c.Files[$p] = @{ Id = "$($c.Next)"; Body = '' }; $c.Next++ }
        $c.Web['users/me'] = @{ Status = 200; Type = 'application/json'; Body = $trialUser; Ms = 80 }
        $c.Asked = New-Object System.Collections.ArrayList
        $t = @{ Token = $trialToken; Run = $Run; Over = @(); Probes = 0; Dir = $base; Ordinary = $trialWords; Cloud = $c }
        $t.Wait = { param([int]$Sec) [void]$c.Waits.Add($Sec) }.GetNewClosure()
        $t.Web = { param([string]$Path) [void]$c.Asked.Add($Path); if ($c.First.Count) { $a = $c.First[0]; $c.First.RemoveAt(0); return $a }; if ($Path -like 'file-entries/*') { $Path = 'model' }; if ($c.Web[$Path]) { $c.Web[$Path] } else { @{ Status = 200; Type = 'application/json'; Body = '{}'; Ms = 50 } } }.GetNewClosure()
        $t.FixTop = { param([string]$Id) $c.Fixed = $Id }.GetNewClosure()
        $t.Runs = { $c.Runs }.GetNewClosure()
        $t.Know = { param($S) $c.Known++ }.GetNewClosure()
        $t.Rclone = {
            param([string[]]$A, [int]$Sec)
            [void]$c.Log.Add(($A -join ' '))
            if ($c.Fail) { $f = & $c.Fail $A; if ($f) { return $f } }
            $place = @($A | Where-Object { $_ -match '^drime-' })[0]
            $remote, $path = $place -split ':', 2
            $full = if ($remote -eq 'drime-trial' -and -not $c.BadFix) { "_synclone-test/$path" } else { $path }
            $full = $full.TrimEnd('/')
            $under = if ($full) { "$full/" } else { '' }
            $ok = @{ Code = 0; Out = ''; Err = ''; Ms = 300 }
            switch ($A[0]) {
                'lsjson' {
                    if ($under -and -not @($c.Files.Keys | Where-Object { $_.StartsWith($under) }).Count) { return @{ Code = 3; Out = ''; Err = 'directory not found'; Ms = 300 } }
                    $rows = @($c.Files.Keys | Where-Object { $_.StartsWith($under) -and $_ -ne $under } | ForEach-Object { $rel = $_.Substring($under.Length); if ($rel.TrimEnd('/') -notmatch '/') { @{ Path = $rel.TrimEnd('/'); Name = $rel.TrimEnd('/'); IsDir = $rel.EndsWith('/'); ID = $c.Files[$_].Id } } })
                    $ok.Out = '[' + (@($rows | ForEach-Object { $_ | ConvertTo-Json -Compress }) -join ',') + ']'
                }
                'mkdir' { $c.Writes++; if (-not $c.Files.Contains($under)) { $c.Files[$under] = @{ Id = "$($c.Next)"; Body = '' }; $c.Next++ } }
                'copyto' {
                    if ($A[1] -eq $place) { [IO.File]::WriteAllText($A[2], $c.Files[$full].Body) }
                    else { $c.Writes++; $dir = $full.Substring(0, $full.LastIndexOf('/') + 1); if (-not $c.Files.Contains($dir)) { $c.Files[$dir] = @{ Id = "$($c.Next)"; Body = '' }; $c.Next++ }; $c.Files[$full] = @{ Id = "$($c.Next)"; Body = [IO.File]::ReadAllText($A[1]) }; $c.Next++ }
                }
                'deletefile' { $c.Writes++; $c.Files.Remove($full) }
                'purge' { $c.Writes++; foreach ($k in @($c.Files.Keys | Where-Object { $_.StartsWith($under) })) { $c.Files.Remove($k) } }
            }
            return $ok
        }.GetNewClosure()
        return $t
    }

    Check 'Drime trial: a marked account that answers: looked at, written to in this run''s folder only' {
        $t = New-StandInTrial
        $l = Invoke-TrialLook $t
        Need (-not $l.Stop) "it stopped: $($l.Stop)"
        Need ($l.Base.Plain -eq 'answers' -and $l.Base.Rclone -eq 'answers' -and $l.Base.Model -eq 'answers') "the probe: $($l.Base | ConvertTo-Json -Compress)"
        Need ($t.Cloud.Fixed -eq '1300000101') "fixed to $($t.Cloud.Fixed), not to the test folder"
        $first = @($t.Cloud.Log | Where-Object { $_ -notmatch '^lsjson' })[0]
        Need ($first -eq 'mkdir drime-trial:github-7-1') "the first thing written: $first"
        Need (@($t.Cloud.Log | Where-Object { $_ -match 'drime-look:' -and $_ -notmatch '^lsjson ' }).Count -eq 0) 'the whole account was not only read'
        Need ($t.Cloud.Files.Contains('holiday plans.docx') -and -not @($t.Cloud.Files.Keys | Where-Object { $_ -like '*.txt' -and $_ -ne 'synclone-throwaway-account.txt' }).Count) "left in the account: $(@($t.Cloud.Files.Keys) -join ', ')"
        Need (-not (@($l.Lines) -match 'holiday|Brandtner|some\.body|1300').Count) "its lines name something of the account: $(@($l.Lines) -join ' / ')"
        # A limited token: refused at the old address, which nothing asks any
        # more; the one Arborclone asks has answered.
        $t = New-StandInTrial
        $t.Cloud.Web['cli/loggedUser'] = @{ Status = 403; Type = 'application/json'; Body = '{"message":"This endpoint cannot be accessed with a restricted API key."}'; Ms = 80 }
        $l = Invoke-TrialLook $t
        Need (-not $l.Stop -and @(@($l.Lines) -like "*account's name (users/me): answers").Count -eq 1) "the account's name: $($l.Stop) $(@($l.Lines) -join ' / ')"
        Need (@($t.Cloud.Asked) -contains 'users/me' -and @($t.Cloud.Asked) -notcontains 'cli/loggedUser') "asked: $(@($t.Cloud.Asked) -join ', ')"
    }

    Check 'Drime trial: turned away, no token, slowed down, no answer, no details, another account: stopped with nothing written' {
        $page = '<!DOCTYPE html><title>Just a moment...</title>'
        $cases = @(
            @('turned away, a web page', { param($t) $t.Cloud.Web['users/me'] = @{ Status = 403; Type = 'text/html'; Body = $page; Ms = 9 } }, 'Drime turned this machine away*'),
            @('a web page in place of an answer', { param($t) $t.Cloud.Web['users/me'] = @{ Status = 200; Type = 'text/html'; Body = $page; Ms = 9 } }, 'Drime turned this machine away*'),
            @('the token refused', { param($t) $t.Cloud.Web['users/me'] = @{ Status = 401; Type = 'application/json'; Body = '{"message":"Unauthenticated."}'; Ms = 9 } }, 'Drime doesn''t accept the token*'),
            @('slowed down', { param($t) $t.Cloud.Web['users/me'] = @{ Status = 429; Type = 'application/json'; Body = '{}'; Ms = 9 } }, 'Drime told this machine to slow down*'),
            @('no answer', { param($t) $t.Cloud.Web['users/me'] = @{ Status = 0; Type = ''; Body = ''; Ms = 9 } }, 'Drime could not be reached*'),
            @('no names in the answer', { param($t) $t.Cloud.Web['users/me'] = @{ Status = 200; Type = 'application/json'; Body = '{"user":{"id":6204417,"email":"some.body@example.invalid"}}'; Ms = 9 } }, 'Drime did not name the account''s*'),
            @('no email in the answer', { param($t) $t.Cloud.Web['users/me'] = @{ Status = 200; Type = 'application/json'; Body = '{"user":{"id":6204417,"email":"","display_name":"a","first_name":"","last_name":""}}'; Ms = 9 } }, 'Drime did not name the account''s*'),
            @('rclone turned away', { param($t) $t.Cloud.Fail = { @{ Code = 1; Out = ''; Err = 'Failed to lsjson: 403 Forbidden (403): <html>'; Ms = 9 } } }, 'Drime turned this machine away*'),
            @('rclone may not', { param($t) $t.Cloud.Fail = { @{ Code = 1; Out = ''; Err = 'This API key is missing the required scope: files.read'; Ms = 9 } } }, 'The token may not do*'),
            @('no mark', { param($t) $t.Cloud.Files.Remove('synclone-throwaway-account.txt') }, 'This account isn''t marked as made for testing*'),
            @('no test folder', { param($t) $t.Cloud.Files.Remove('_synclone-test/') }, 'The test folder was not found*'),
            @('the sign-in still sees the whole account', { param($t) $t.Cloud.BadFix = $true }, 'The sign-in could not be fixed*'),
            @('a round in the test folder', { param($t) $t.Cloud.Files['_synclone-test/_retest-20990101-000000/'] = @{ Id = '5'; Body = '' } }, 'A round of the test machine*'),
            @('a round at the top', { param($t) $t.Cloud.Files['_retest-20990101-000000/'] = @{ Id = '5'; Body = '' } }, 'A round of the test machine*')
        )
        foreach ($x in $cases) {
            $t = New-StandInTrial
            & $x[1] $t
            $l = Invoke-TrialLook $t
            Need ("$($l.Stop)" -like $x[2]) "$($x[0]): it said '$($l.Stop)'"
            Need ($t.Cloud.Writes -eq 0) "$($x[0]): $($t.Cloud.Writes) writes: $(@($t.Cloud.Log) -join ' / ')"
        }
        # Without the details nothing is known to look for, so there is no report.
        $t = New-StandInTrial; $t.Cloud.Web['users/me'] = @{ Status = 200; Type = 'application/json'; Body = '{}'; Ms = 9 }
        Need ($null -eq (Invoke-TrialLook $t).Secrets -and $t.Cloud.Known -eq 0 -and $t.Cloud.Log.Count -eq 0) 'without the account''s details it went on'
    }

    Check 'Drime trial: no answer at all to the first request: up to three tries, a minute apart; anything Drime says ends it at once' {
        $none = @{ Status = 0; Type = ''; Body = ''; Ms = 30000 }
        $json = { param($s, $b) @{ Status = $s; Type = 'application/json'; Body = $b; Ms = 9 } }
        $said = @(
            @('a refusal', (& $json 403 '{"message":"no"}'), 'Drime turned this machine away*'),
            @('a web page', @{ Status = 503; Type = 'text/html'; Body = '<html>'; Ms = 9 }, 'Drime turned this machine away*'),
            @('a bad token', (& $json 401 '{"message":"Unauthenticated."}'), 'Drime doesn''t accept the token*'),
            @('a 429', (& $json 429 '{}'), 'Drime told this machine to slow down*'),
            @('an error of its own', (& $json 500 '{}'), 'Drime answered with an error*'))
        # $n times no answer, then what comes: how many requests, the waits
        # between them, and what the report says.
        foreach ($n in 0, 1, 2) {
            $t = New-StandInTrial; for ($i = 0; $i -lt $n; $i++) { [void]$t.Cloud.First.Add($none) }
            $l = Invoke-TrialLook $t
            Need (-not $l.Stop) "answered on try $($n + 1): it stopped: $($l.Stop)"
            Need ((@($t.Cloud.Waits) -join ' ') -eq ((@(60) * $n) -join ' ')) "answered on try $($n + 1): it waited: $(@($t.Cloud.Waits) -join ' ')"
            Need (@($l.Lines)[0] -ceq "A plain request: Drime answers (tries: $($n + 1) of up to 3)") "it says: $(@($l.Lines)[0])"
            foreach ($x in $said) {
                $t = New-StandInTrial; for ($i = 0; $i -lt $n; $i++) { [void]$t.Cloud.First.Add($none) }; [void]$t.Cloud.First.Add($x[1])
                $l = Invoke-TrialLook $t
                Need ("$($l.Stop)" -like $x[2] -and $t.Cloud.Asked.Count -eq $n + 1 -and $t.Cloud.Waits.Count -eq $n) "$($x[0]) on try $($n + 1): $($t.Cloud.Asked.Count) requests, $($t.Cloud.Waits.Count) waits, '$($l.Stop)'"
                Need (@($l.Lines)[0] -like "*(tries: $($n + 1) of up to 3)") "$($x[0]): it says: $(@($l.Lines)[0])"
                Need ($t.Cloud.Writes -eq 0) "$($x[0]): written"
            }
        }
        $t = New-StandInTrial; $t.Cloud.Web['users/me'] = $none
        $l = Invoke-TrialLook $t
        Need ("$($l.Stop)" -like 'Drime could not be reached*' -and $t.Cloud.Asked.Count -eq 3 -and (@($t.Cloud.Waits) -join ' ') -eq '60 60') "never an answer: $($t.Cloud.Asked.Count) requests, waits: $(@($t.Cloud.Waits) -join ' '), '$($l.Stop)'"
        Need (@($l.Lines)[0] -ceq 'A plain request: Drime could not be reached (tries: 3 of up to 3)') "it says: $(@($l.Lines)[0])"
        # Only the first request: one without an answer later on is what it was.
        $t = New-StandInTrial; $web = $t.Web; $seen = @{ N = 0 }
        $t.Web = { param([string]$Path) $seen.N++; if ($seen.N -eq 2) { return $none }; & $web $Path }.GetNewClosure()
        $l = Invoke-TrialLook $t
        Need ($l.Base.Plain -eq 'no answer' -and $t.Cloud.Waits.Count -eq 0) "the second request: $($l.Base.Plain), $($t.Cloud.Waits.Count) waits"
        # The script itself really waits, and gives the clean-up's job time.
        $s = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'drime-trial.ps1'))
        Need ($s -match 'Wait = \{ param\(\[int\]\$Sec\) Start-Sleep -Seconds \$Sec \}') 'drime-trial.ps1 does not wait'
    }

    Check 'Drime trial: rclone may write in this run''s folder only, and remove only whole run folders that are its own or over' {
        $run = 'github-7-1'
        foreach ($a in @(@('lsjson', 'drime-look:'), @('lsjson', 'drime-look:_synclone-test'), @('lsjson', 'drime-trial:'), @('mkdir', 'drime-trial:github-7-1'), @('mkdir', 'drime-trial:github-7-1/_synclone-test'),
                @('copyto', 'C:\x\a.txt', 'drime-trial:github-7-1/look/1.txt'), @('copyto', 'drime-trial:github-7-1/look/1.txt', 'C:\x\a.txt'), @('deletefile', 'drime-trial:github-7-1/look/1.txt'),
                @('purge', 'drime-trial:github-7-1'), @('purge', 'drime-trial:github-6-1'))) {
            $no = Get-TrialRefusal $a $run @('github-6-1')
            Need ($null -eq $no) "refused: $($a -join ' '): $no"
        }
        foreach ($a in @(@('purge', 'drime-trial:'), @('purge', 'drime-trial:_synclone-test'), @('purge', 'drime-trial:github-5-1'), @('purge', 'drime-trial:github-7-1/look'), @('purge', 'drime-trial:github-7-1/../x'), @('purge', 'drime-look:github-7-1'),
                @('purge', 'drime-trial:_retest-20990101-000000'), @('purge', 'drime-trial:github-7-1', 'drime-trial:github-6-1'), @('mkdir', 'drime-trial:github-70-1'), @('mkdir', 'drime-look:x'), @('mkdir', 'drime-trial:'),
                @('copyto', 'C:\x\a.txt', 'drime-trial:github-6-1/a.txt'), @('copyto', 'C:\x\a.txt', 'drime-trial:a.txt'), @('copyto', 'C:\x\a.txt', 'drime-look:a.txt'), @('deletefile', 'drime-trial:github-7-1'), @('deletefile', 'drime-trial:github-7-1/'),
                @('deletefile', 'drime-trial:/github-7-1/a'), @('lsjson', 'drime-look:holiday'), @('lsjson', 'google-drive:'), @('delete', 'drime-trial:github-7-1'), @('sync', 'C:\x', 'drime-trial:github-7-1/a'), @('cleanup', 'drime-trial:'), @('config', 'dump'),
                @('purge', '--config', 'C:\y', 'drime-trial:github-7-1'), @('purge', '--drime-hard-delete', 'drime-trial:github-7-1'))) {
            Need ([bool](Get-TrialRefusal $a $run @('github-6-1'))) "let through: $($a -join ' ')"
        }
        foreach ($bad in '', 'github--', '_synclone-test', 'github-7-1/..') { Need ([bool](Get-TrialRefusal @('purge', "drime-trial:$bad") $bad)) "let through as a run: '$bad'" }
        # And nothing reaches rclone when refused.
        $t = New-StandInTrial
        try { [void](Invoke-TrialRclone $t @('purge', 'drime-trial:')); throw 'not refused' } catch { Need ("$($_.Exception.Message)" -like 'refused:*') "$($_.Exception.Message)" }
        Need ($t.Cloud.Log.Count -eq 0) 'rclone was called all the same'
    }

    Check 'Drime trial: folders of runs that are over go, the others stay' {
        $names = 'github-3-1', 'github-5-1', 'github-6-2', 'github-7-1', 'github-7-2', 'github-7-3', 'github-9-1', 'github-0-1', 'github-x-1', 'notes'
        $over = @(Get-RunsOver $names 'github-7-2' @{ '3' = 'completed'; '5' = 'in_progress'; '6' = 'queued' })
        Need (($over -join ' ') -eq 'github-3-1 github-7-1') "over: $($over -join ' ')"
        Need (@(Get-RunsOver $names 'github-7-2' @{}).Count -eq 1) 'GitHub said nothing, and folders of other runs count as over'
        Need ((@(Get-RunsOver $names 'github-0-226' @{}) -join ' ') -eq 'github-0-1') 'the test machine''s own'
        $t = New-StandInTrial @('synclone-throwaway-account.txt', '_synclone-test/', '_synclone-test/github-3-1/', '_synclone-test/github-3-1/a.txt', '_synclone-test/github-5-1/', '_synclone-test/keep/')
        $t.Cloud.Runs = @{ '3' = 'completed'; '5' = 'in_progress' }
        $l = Invoke-TrialLook $t
        Need (-not $l.Stop) "it stopped: $($l.Stop)"
        Need (-not $t.Cloud.Files.Contains('_synclone-test/github-3-1/') -and $t.Cloud.Files.Contains('_synclone-test/github-5-1/') -and $t.Cloud.Files.Contains('_synclone-test/keep/')) "there now: $(@($t.Cloud.Files.Keys) -join ', ')"
        Need (@(@($l.Lines) -like '*1 found, 1 deleted').Count -eq 1 -and @(@($l.Lines) -like '*left alone: 1').Count -eq 1) "its lines: $(@($l.Lines) -join ' / ')"
        # GitHub not reached: nothing of another run is removed.
        $t = New-StandInTrial @('synclone-throwaway-account.txt', '_synclone-test/', '_synclone-test/github-3-1/')
        $t.Runs = { throw 'no answer' }
        [void](Invoke-TrialLook $t)
        Need ($t.Cloud.Files.Contains('_synclone-test/github-3-1/')) 'removed without knowing'
    }

    Check 'Drime trial: the clean-up removes this run''s folder, looks that it is gone, and says when it is not' {
        $paths = 'synclone-throwaway-account.txt', '_synclone-test/', '_synclone-test/github-7-1/', '_synclone-test/github-7-1/_synclone-test/', '_synclone-test/github-7-1/_synclone-test/a.txt', '_synclone-test/other.txt'
        $t = New-StandInTrial $paths
        $l = Invoke-TrialCleanUp $t
        Need (-not $l.Stop -and $l.Lines[-1] -like '*deleted; looked again, it is not in the cloud') "$($l.Stop) $(@($l.Lines) -join ' / ')"
        Need ((@($t.Cloud.Files.Keys) -join ' ') -eq 'synclone-throwaway-account.txt _synclone-test/ _synclone-test/other.txt') "there now: $(@($t.Cloud.Files.Keys) -join ' ')"
        Need (@($t.Cloud.Log | Where-Object { $_ -notmatch '^(lsjson|purge) ' }).Count -eq 0) "it did more than look and delete: $(@($t.Cloud.Log) -join ' / ')"
        $t = New-StandInTrial
        $l = Invoke-TrialCleanUp $t
        Need (-not $l.Stop -and $l.Lines[-1] -like '*there was none*' -and $t.Cloud.Writes -eq 0) "nothing to clean: $($l.Stop) $($l.Lines[-1])"
        $t = New-StandInTrial $paths
        $t.Cloud.Fail = { param($a) if ($a[0] -eq 'purge') { @{ Code = 1; Out = ''; Err = 'HTTP 500'; Ms = 9 } } }
        Need ("$((Invoke-TrialCleanUp $t).Stop)" -like '*STILL in the cloud*') 'a folder that stayed was not told'
        # A round's folder in the account does not keep it from cleaning up.
        $t = New-StandInTrial ($paths + '_synclone-test/_retest-20990101-000000/')
        $l = Invoke-TrialCleanUp $t
        Need (-not $l.Stop -and -not $t.Cloud.Files.Contains('_synclone-test/github-7-1/') -and $t.Cloud.Files.Contains('_synclone-test/_retest-20990101-000000/')) "beside a round: $($l.Stop)"
        $t = New-StandInTrial $paths; $t.Cloud.Files.Remove('synclone-throwaway-account.txt')
        Need ([bool](Invoke-TrialCleanUp $t).Stop -and $t.Cloud.Writes -eq 0) 'it cleaned up in an account without the mark'
    }

    Check 'Drime trial: a failed check says whether Drime was answering' {
        $p0 = [pscustomobject]@{ Plain = 'answers'; PlainMs = 100; Rclone = 'answers'; RcloneMs = 900 }
        $of = { param($a, $b, $x = 100, $y = 900) Get-FailureWords ([pscustomobject]@{ Plain = $a; PlainMs = $x; Rclone = $b; RcloneMs = $y }) $p0 }
        Need ((& $of 'answers' 'answers') -like 'Failed, and Drime was answering*') 'answering'
        Need ((& $of 'turned away' 'turned away') -eq 'Failed, while Drime turned this machine away.') "turned away: $(& $of 'turned away' 'turned away')"
        Need ((& $of 'slow' 'answers') -like '*slow down (429).') 'slowed down'
        Need ((& $of 'answers' 'answers' 100 30000) -like '*much slower*') 'much slower'
        Need ((& $of 'answers' 'no answer') -like '*rclone by itself failed too*') 'rclone alone fails'
        # What rclone says, as seen.
        foreach ($x in @(@('failed to make directory: 429 Too Many Requests (429): ', 'slow'), @("couldn't list: invalid character '<' looking for beginning of value", 'turned away'), @('Unauthenticated.', 'token'),
                @('Get "https://x": dial tcp: lookup x: no such host', 'no answer'), @('something else', 'fault'))) { Need ((Get-RcloneAnswer 1 $x[0]) -eq $x[1]) "$($x[0]): $(Get-RcloneAnswer 1 $x[0])" }
        Need ((Get-DrimeAnswer @{ Status = 503; Type = 'application/json'; Body = '{}' }) -eq 'fault') 'a 503'
    }

    # Results as the kit gives them, all passed.
    function New-TrialResults {
        foreach ($e in $script:TrialExpected) { [pscustomobject]@{ id = ($e -replace ' all$', ''); drive = $(if ($e -like '* all') { '(all drives)' } else { 'Drime trial' }); status = 'PASS'; seconds = 12.3; title = 'New file left empty: synced, freed, read back'; reason = '' } }
        [pscustomobject]@{ id = '11'; drive = 'Drime trial'; status = 'N/A'; seconds = 1; title = 'Remove the drive and add it again'; reason = 'x' }
        [pscustomobject]@{ id = '6b'; drive = 'Drime trial'; status = 'N/A'; seconds = 1; title = 'x'; reason = 'x' }
        [pscustomobject]@{ id = '8a'; drive = '(two drives)'; status = 'SKIP'; seconds = 0; title = 'x'; reason = 'x' }
        foreach ($i in '19a', '19b', '19c') { [pscustomobject]@{ id = $i; drive = '(all drives)'; status = 'N/A'; seconds = 0; title = 'x'; reason = 'x' } }
    }

    Check 'Drime trial: green only when all 39 expected checks ran and passed' {
        Need (@($script:TrialExpected).Count -eq 39 -and @($script:TrialExpected | Select-Object -Unique).Count -eq 39) "$(@($script:TrialExpected).Count) expected"
        $o = Get-TrialOutcome @(New-TrialResults)
        Need ($o.Green -and (Get-TrialResultLine $o) -eq 'PASSED: 39 of 39 expected checks passed') "all passed: $(Get-TrialResultLine $o)"
        # 2e showed nothing: by name, not passed, not failed.
        $r = @(New-TrialResults); ($r | Where-Object { $_.id -eq '2e' }).status = 'INCONCLUSIVE'
        $o = Get-TrialOutcome $r
        Need (-not $o.Green -and (Get-TrialResultLine $o) -eq 'NOT COMPLETE: 38 of 39 expected checks passed; no result from: 2e. Not counted as passed.') "2e: $(Get-TrialResultLine $o)"
        foreach ($s in 'SKIP', 'N/A') { $r = @(New-TrialResults); ($r | Where-Object { $_.id -eq '7b' }).status = $s; $o = Get-TrialOutcome $r; Need (-not $o.Green -and "$($o.Missing)" -eq '7b') "${s}: $(Get-TrialResultLine $o)" }
        $o = Get-TrialOutcome @(New-TrialResults | Where-Object { $_.id -ne '19f' })
        Need (-not $o.Green -and "$($o.Missing)" -eq '19f') "19f missing: $(Get-TrialResultLine $o)"
        # One of the two results of 19d is not enough.
        $o = Get-TrialOutcome @(New-TrialResults | Where-Object { -not ($_.id -eq '19d' -and $_.drive -like '(*') })
        Need (-not $o.Green -and "$($o.Missing)" -eq '19d') "half of 19d: $(Get-TrialResultLine $o)"
        $r = @(New-TrialResults); ($r | Where-Object { $_.id -eq '4' }).status = 'FAIL'
        Need ((Get-TrialResultLine (Get-TrialOutcome $r)) -eq 'FAILED: 38 of 39 expected checks passed, 1 failed') "4 failed: $(Get-TrialResultLine (Get-TrialOutcome $r))"
        $o = Get-TrialOutcome (@(New-TrialResults) + [pscustomobject]@{ id = '-'; drive = '(the kit)'; status = 'FAIL'; seconds = 0; title = 'The run stopped early'; reason = 'x' })
        Need (-not $o.Green -and $o.Failed -eq 1) 'the kit''s own failure counts for nothing'
        Need (-not (Get-TrialOutcome @()).Green) 'no result at all is green'
        # Every expected check is one the kit has.
        $kit = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'retest.ps1'))
        foreach ($e in $script:TrialExpected) {
            $id = $e -replace ' all$', ''
            $there = $kit.Contains("'$id'") -or ($id -match '^(\d+)([a-z])$' -and $kit.Contains("-Id '$($Matches[1])'") -and $kit.Contains("Key = '$($Matches[2])'"))
            Need $there "the kit has no check $id"
        }
    }

    # What a report is made from, with private things wherever a cloud, Windows
    # or a person could put them.
    function New-TrialInput {
        $r = @(New-TrialResults)
        $x = $r | Where-Object { $_.id -eq '4' }
        $x.status = 'FAIL'; $x.title = 'Conflict: the cloud keeps the name'
        $x.reason = "the cloud holds: holiday plans.docx, C:\Users\brandtner\a.txt; expected only: report final.txt (some.body@example.invalid, $trialToken) id 1300000101 timed out after 90 s"
        return @{
            Choice = 'Checks'; Machine = 'GitHub'; When = '2099-01-01 10:00 UTC'; Commit = $trialCommit; Windows = '10.0.26100.0'; Rclone = 'v1.76.0'; Arborclone = '0.1.0-alpha.4'; Checksum = $trialSum
            Look = @('A plain request: Drime answers'); Stop = $null; Installed = $true; Outcome = (Get-TrialOutcome $r); Probes = @{ '4' = 'Failed, and Drime was answering: possibly a fault in Arborclone or the kit. To be repeated in the test machine.' }
            Calls = @{ arborclone = 75; kit = 114; slowed = 0; refused = 0; kit_slowed = 0 }; End = [pscustomobject]@{ Plain = 'answers'; Rclone = 'answers' }; Extra = @()
        }
    }
    function New-StandInSecrets { $s = New-TrialSecrets $trialToken ($trialUser | ConvertFrom-Json).user $trialWords; Add-TrialSecretFolder $s '1300000101'; return $s }
    $trialPlanted = (New-TrialPlants).Plants.Count

    Check 'Drime trial: the public report has the kit''s words and nothing else' {
        $t = New-TrialReport (New-TrialInput) $trialWords $trialPlanted 0
        Need ($t -match '(?m)^RESULT: FAILED: 38 of 39 expected checks passed, 1 failed\r?$') "its result: $t"
        Need ($t -match 'why: the cloud holds: \[\.\.\.\].*expected only: .*timed out after 90 s') "the reason: $(@($t -split "`r`n" | Where-Object { $_ -match 'why:' }) -join ' / ')"
        Need ($t -match '(?m)^PASS +1a +12 s  New file left empty: synced, freed, read back\r?$') 'a title is not there word by word'
        foreach ($no in 'holiday', 'brandtner', 'some.body', 'example.invalid', 'Users\', '90417', '1300000101', 'docx') { Need ($t.IndexOf($no, [StringComparison]::OrdinalIgnoreCase) -lt 0) "'$no' is in it" }
        # Values with a shape of their own.
        $i = New-TrialInput; $i.Rclone = 'some.body@example.invalid'; $i.Commit = 'Orsolya'; $i.Windows = "10.0`r`nbrandtner"
        $t = New-TrialReport $i $trialWords $trialPlanted 0
        Need ($t -match '(?m)^rclone: \[\.\.\.\]\r?$' -and $t -notmatch 'Orsolya|brandtner|some') 'a value of the wrong shape came through'
        Need ((ConvertTo-PublicText 'Brandtner 1234 12 @home caf\u00e9 waiting' $trialWords) -eq '[...] 12 [...] waiting') "words: $(ConvertTo-PublicText 'Brandtner 1234 12 @home caf\u00e9 waiting' $trialWords)"
        # The kit's own titles come through whole.
        foreach ($x in 'Renamed while its upload runs (96 MB): one copy, final name only', 'Conflict: the cloud keeps the name, this PC''s edit is in a conflict copy; a deleted copy stays gone', 'The status never said "Attention needed" during the renames', 'At the end: "Up to date", nothing needing attention',
            'Deleted here: into Arborclone''s Trash and still in the cloud; Restore selected; Delete selected removes only it', 'To another folder on the same disk, stopped in the middle: undone; no uninstall meanwhile') {
            Need ((ConvertTo-PublicText $x $trialWords) -ceq $x) "a title is cut: $(ConvertTo-PublicText $x $trialWords)"
        }
    }

    Check 'Drime trial: the privacy check finds every planted example, and a clean report may go out' {
        $s = New-StandInSecrets
        $bytes = [Text.Encoding]::UTF8.GetBytes((New-TrialReport (New-TrialInput) $trialWords $trialPlanted 0))
        $c = Test-TrialPrivacy $bytes $s @($trialCommit, $trialSum)
        Need ($c.Of -eq 12 -and $c.Planted -eq 12) "planted: $($c.Planted) of $($c.Of), missed: $($c.Missed -join ', ')"
        Need ($c.Ok) "a clean report was kept back: $($c.Found -join ', ') / $($c.Missed -join ', ')"
    }

    Check 'Drime trial: a report with anything private in it is kept back, and only the kind is told' {
        $s = New-StandInSecrets
        $clean = New-TrialReport (New-TrialInput) $trialWords $trialPlanted 0
        $b64 = { param($x) [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($x)) }
        $cases = [ordered]@{
            'the token' = @($trialToken, $trialToken.ToUpperInvariant())
            'the start of the token' = @($trialToken.Substring(0, 16))
            'a part of the token' = @($trialToken.Substring(9, 11), $trialToken.Substring(30, 10), '90417')
            'an encoded form of the token' = @((& $b64 $trialToken), (& $b64 "x$trialToken"), (& $b64 "xy$trialToken"), [Uri]::EscapeDataString($trialToken), (-join @([Text.Encoding]::UTF8.GetBytes($trialToken) | ForEach-Object { $_.ToString('x2') })))
            'the email address' = @('some.body@example.invalid', 'SOME.BODY@example.invalid', 'some.body%40example.invalid', (& $b64 'some.body@example.invalid'))
            'the email address before the @' = @('some.body')
            'a name of the account' = @('Orsolya', 'brandtner', 'Orsolya Brandtner')
            'the number of the account' = @('6204417')
            'the ID of a folder' = @('1300000101', (& $b64 '1300000101|'))
            'something with an @' = @('someone@else')
            'a long run of letters or digits' = @('9f8e7d6c5b4a39281706', '1234567890')
            'something that is not plain text' = @("Br$([char]0xE4)ndtner")
        }
        foreach ($kind in $cases.Keys) {
            foreach ($x in $cases[$kind]) {
                $c = Test-TrialPrivacy ([Text.Encoding]::UTF8.GetBytes($clean.Replace('PASS           5 ', "PASS $x 5 "))) $s @($trialCommit, $trialSum)
                Need (-not $c.Ok -and $c.Found -ccontains $kind) "$kind ('$x') went through: $($c.Found -join ', ')"
                Need (("$($c.Found) $($c.Missed)").IndexOf($x, [StringComparison]::OrdinalIgnoreCase) -lt 0) "the answer tells the thing itself: $kind"
            }
        }
        # Another commit than this run's is a long run like any other.
        Need (-not (Test-TrialPrivacy ([Text.Encoding]::UTF8.GetBytes($clean)) $s @($trialSum)).Ok) 'any commit goes through'
    }

    Check 'Drime trial: a privacy check that misses a planted example, or knows no details, lets nothing out' {
        $s = New-StandInSecrets
        $bytes = [Text.Encoding]::UTF8.GetBytes((New-TrialReport (New-TrialInput) $trialWords $trialPlanted 0))
        # ($blindTo and not $kind, which Test-TrialPrivacy has too.)
        foreach ($blindTo in (New-TrialPlants).Plants.Keys) {
            $blind = { param($Text, $Secrets, $Allowed) @(Find-Private $Text $Secrets $Allowed | Where-Object { $_ -cne $blindTo }) }
            $c = Test-TrialPrivacy $bytes $s @($trialCommit, $trialSum) $blind
            Need (-not $c.Ok -and $c.Planted -eq 11 -and $c.Missed -ccontains $blindTo) "blind for '$blindTo': ok $($c.Ok), $($c.Planted) found, missed: $($c.Missed -join ', ')"
        }
        Need (-not (Test-TrialPrivacy $bytes $null @($trialCommit, $trialSum)).Ok) 'without the account''s details'
        $s = New-TrialSecrets $trialToken ($trialUser | ConvertFrom-Json).user $trialWords
        Need (-not (Test-TrialPrivacy $bytes $s @($trialCommit, $trialSum)).Ok) 'without the folder''s ID'
        # A name that is an ordinary word is not looked for by itself; the whole name is.
        $s = New-TrialSecrets $trialToken ([pscustomobject]@{ id = 6204417; email = 'some.body@example.invalid'; display_name = 'Test Orsolya'; first_name = 'Test'; last_name = 'Orsolya' }) $trialWords
        Need ($s.Ordinary -eq 1 -and $s.Names -ccontains 'Test Orsolya' -and $s.Names -ccontains 'Orsolya' -and $s.Names -cnotcontains 'Test') "names: $($s.Names -join ', '); ordinary: $($s.Ordinary)"
    }

    Check 'Drime trial: the script prints and uploads only through its own gate' {
        $e = $null
        $ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'drime-trial.ps1'), [ref]$null, [ref]$e)
        $src = $ast.Extent.Text
        $calls = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.CommandAst] }, $true))
        # Write-Host stands in Say and Hide-FromLog only; nothing else prints.
        $say = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and @('Say', 'Hide-FromLog') -contains $n.Name }, $true))
        foreach ($c in @($calls | Where-Object { @('Write-Host', 'Write-Output', 'Write-Error', 'Write-Warning', 'Write-Verbose', 'Out-Host', 'Out-Default', 'echo') -contains $_.GetCommandName() })) {
            Need ([bool]@($say | Where-Object { $_.Extent.StartOffset -lt $c.Extent.StartOffset -and $_.Extent.EndOffset -gt $c.Extent.EndOffset }).Count) "line $($c.Extent.StartLineNumber) prints by itself: $($c.Extent.Text)"
        }
        # rclone is started through the guard: the script itself never runs it.
        Need (@($calls | Where-Object { $_.GetCommandName() -eq 'Start-TrialTool' -and $_.Extent.Text -match '\$Rclone' -and $_.Extent.Text -notmatch "@\('version'\)|\+ \`$Arguments \+" }).Count -eq 0) 'rclone is called past the guard'
        Need ($src.IndexOf('Remove-Item Env:DRIME_TRIAL_TOKEN') -gt 0 -and $src.IndexOf('Remove-Item Env:DRIME_TRIAL_TOKEN') -lt $src.IndexOf('Start-Process')) 'the token stays in the environment'
        # "report=yes" comes only after the check said so.
        $ok = $src.IndexOf('if ($c.Ok -and $PublicDir)'); $no = $src.IndexOf('NO REPORT: nothing is uploaded')
        foreach ($w in 'report=yes`n', 'WriteAllBytes((Join-Path $PublicDir', 'GITHUB_STEP_SUMMARY') { $at = $src.IndexOf($w); Need ($at -gt $ok -and $at -lt $no -and $src.IndexOf($w, $at + $w.Length + 40) -lt 0) "'$w' is not only behind the check" }
    }

    Check 'Drime trial: the workflow starts by hand on main only, and gives the token to one step in each of two jobs' {
        $y = [IO.File]::ReadAllText((Join-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) '.github\workflows\drime-trial.yml')) -replace "`r", ''
        $code = @($y -split "`n" | Where-Object { $_ -notmatch '^\s*#' }) -join "`n"
        $on = [regex]::Match($code, '(?ms)^on:\n(.*?)^\S').Groups[1].Value
        Need ((@([regex]::Matches($on, '(?m)^  (\w+):') | ForEach-Object { $_.Groups[1].Value }) -join ' ') -eq 'workflow_dispatch') "it starts on: $on"
        $jobs = @{}
        foreach ($m in [regex]::Matches($code, '(?m)^  (\w[\w-]*):\n((?:    [^\n]*\n|\n)+)')) { if ($m.Groups[2].Value -match 'runs-on:') { $jobs[$m.Groups[1].Value] = $m.Groups[2].Value } }
        Need ((@($jobs.Keys | Sort-Object) -join ' ') -eq 'build clean-up trial') "its jobs: $(@($jobs.Keys | Sort-Object) -join ' ')"
        foreach ($j in $jobs.Keys) { Need ($jobs[$j] -match "github\.ref == 'refs/heads/main' && github\.repository == 'seantoler/Arborclone'") "$j does not look at the branch and the repository" }
        Need ($jobs['build'] -cnotmatch 'DRIME|environment:') 'the build job knows the token or its environment'
        foreach ($j in 'trial', 'clean-up') {
            Need ($jobs[$j] -match '(?m)^    environment: drime-trial$') "$j is not in the environment"
            Need ([regex]::Matches($jobs[$j], 'secrets\.').Count -eq 1 -and $jobs[$j] -match '(?m)^          DRIME_TRIAL_TOKEN: \$\{\{ secrets\.DRIME_TRIAL_TOKEN \}\}$') "$j gives a secret to something else than one step's environment"
            foreach ($u in [regex]::Matches($jobs[$j], 'uses: (\S+)')) { Need ($u.Groups[1].Value -cmatch '^actions/[a-z-]+@[0-9a-f]{40}$') "$j uses $($u.Groups[1].Value)" }
            Need ($jobs[$j] -notmatch 'cargo|rust') "$j builds something"
        }
        Need ($jobs['clean-up'] -notmatch 'upload-artifact' -and $jobs['clean-up'] -match 'always\(\)') 'the clean-up uploads something, or does not always run'
        Need ([regex]::Matches($jobs['trial'], 'upload-artifact').Count -eq 1 -and $jobs['trial'] -match "steps\.trial\.outputs\.report == 'yes'") 'the upload does not wait for the privacy check'
        # Time for the look, the installer, the report and the clean-up
        # beside the kit's own.
        $kit = [int][regex]::Match([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'drime-trial.ps1')), '\[int\]\$KitMinutes = (\d+)').Groups[1].Value
        $job = [int][regex]::Match($jobs['trial'], '(?m)^    timeout-minutes: (\d+)$').Groups[1].Value
        Need ($kit -ge 60 -and $job -ge $kit + 30) "the kit has $kit minutes and its job $job"
        Need ($code -match '(?ms)^permissions:\n  contents: read\n  actions: read\n\n' -and $code -match 'cancel-in-progress: false') 'its rights or its one-at-a-time rule'
    }

    # A step of the workflow that gets the token, started as GitHub starts one
    # with "shell: powershell": the step's own lines, in a file that
    # powershell -Command dot-sources. No token, every folder its own, no
    # rclone in it, and a web request would come to this script's own port.
    function Start-TrialStep([string]$Job) {
        $repo = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
        $y = [IO.File]::ReadAllText((Join-Path $repo '.github\workflows\drime-trial.yml')) -replace "`r", ''
        $lines = [regex]::Match($y, "(?ms)^  ${Job}:\n.*?^        shell: powershell\n.*?^        run: \|\n((?:          [^\n]*\n)+)").Groups[1].Value -replace '(?m)^          ', ''
        if ($lines -notmatch '\A\./scripts/retest/drime-trial\.ps1 -Part ') { throw "the job $Job does not start the trial's script: $lines" }
        $own = Join-Path $base "step-$Job"; $temp = Join-Path $own 'temp'
        [void](New-Item -ItemType Directory -Force $temp)
        $out = Join-Path $own 'output.txt'; $sum = Join-Path $own 'summary.txt'; $file = Join-Path $own 'step.ps1'
        foreach ($f in $out, $sum) { [IO.File]::WriteAllText($f, '') }
        $port = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), 0
        $port.Start()
        try {
            [IO.File]::WriteAllText($file, "`$ErrorActionPreference = 'stop'`r`n[Net.WebRequest]::DefaultWebProxy = New-Object Net.WebProxy 'http://127.0.0.1:$($port.LocalEndpoint.Port)'`r`n$lines`r`nif ((Test-Path -LiteralPath variable:\LASTEXITCODE)) { exit `$LASTEXITCODE }")
            $psi = New-Object Diagnostics.ProcessStartInfo
            $psi.FileName = 'powershell.exe'; $psi.Arguments = "-NoProfile -ExecutionPolicy Bypass -Command `". '$file'`""
            $psi.WorkingDirectory = $repo; $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
            $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardInput = $true
            foreach ($n in 'DRIME_TRIAL_TOKEN', 'GITHUB_TOKEN') { $psi.EnvironmentVariables.Remove($n) }
            $of = @{ GITHUB_WORKSPACE = $own; RUNNER_TEMP = $temp; TEMP = $temp; TMP = $temp; GITHUB_OUTPUT = $out; GITHUB_STEP_SUMMARY = $sum; PART = 'Look' }
            foreach ($n in $of.Keys) { $psi.EnvironmentVariables[$n] = $of[$n] }
            $p = [Diagnostics.Process]::Start($psi)
            [void]$started.Add($p)
            $p.StandardInput.Close()
            $so = $p.StandardOutput.ReadToEndAsync(); $se = $p.StandardError.ReadToEndAsync()
            if (-not $p.WaitForExit(120000)) { throw "the step of $Job did not end in 2 minutes" }
            $p.WaitForExit()
            return @{
                Exit = $p.ExitCode; Out = @($so.Result -split "`r?`n" | Where-Object { $_ }); Err = $se.Result; Asked = $port.Pending()
                Told = [IO.File]::ReadAllText($out) + [IO.File]::ReadAllText($sum)
                Files = @(Get-ChildItem -LiteralPath $own -Recurse -File | Where-Object { @('output.txt', 'summary.txt', 'step.ps1') -notcontains $_.Name } | ForEach-Object Name)
            }
        } finally { $port.Stop() }
    }

    Check 'Drime trial: started as the workflow starts it, without a token: it stops before anything is sent to Drime' {
        . (Join-Path $PSScriptRoot 'test-machine-only.ps1')
        # GitHub's machine has to be let in; a person's own computer must not be.
        $goesIn = [bool]$env:GITHUB_ACTIONS -or -not (Get-NotTestMachine)
        $where = if ($env:GITHUB_ACTIONS) { "GitHub's machine" } elseif ($goesIn) { 'the test machine' } else { 'a computer that is not the test machine' }
        foreach ($x in @(@('trial', '-Part Look'), @('clean-up', '-Part CleanUp'))) {
            $r = Start-TrialStep $x[0]
            $all = "exit code $($r.Exit); it said: $($r.Out -join ' / '); errors: $("$($r.Err)" -replace '\s+', ' ')"
            # Windows PowerShell breaks an error's lines anywhere.
            $guard = ("$($r.Err)" -replace '\s', '').Contains('thisisnotthetestmachine')
            $noToken = @($r.Out | Where-Object { $_ -clike 'STOPPED: There is no token in the secret DRIME_TRIAL_TOKEN*' }).Count -eq 1
            Need ($r.Exit -eq 1) "$($x[1]): $all"
            Need ($(if ($goesIn) { $noToken -and -not $guard } else { $guard -and -not $noToken -and -not $r.Out.Count })) "$($x[1]) on ${where}: not the message that belongs there: $all"
            Need (-not $goesIn -or (@($r.Out | Where-Object { $_ -ceq 'There was no token, so no copy of it was made.' }).Count -eq 1 -and -not @($r.Out -match 'looked for').Count)) "$($x[1]): what it says about copies of the token: $all"
            Need (-not $r.Asked) "$($x[1]): it sent a request: $all"
            Need (-not @($r.Out -cmatch '^- |^PASSED|^CLEAN-UP|(?i)report').Count) "$($x[1]): it went on: $all"
            Need (-not $r.Told -and -not $r.Files.Count) "$($x[1]): it left a report or a file: $($r.Told) $($r.Files -join ', ')"
            Write-Host "      $($x[1]) on ${where}: exit code 1, $(if ($noToken) { "past the look at the machine, then '$(@($r.Out)[0])'" } else { "stopped with 'this is not the test machine'" }); no report, nothing sent"
        }
    }

    Check 'Drime trial: at the end only copies of the token made since the start are deleted' {
        $d = Join-Path $base 'token-files'; $tmp = Join-Path $d 'temp'; $app = Join-Path $d 'Arborclone'
        [void](New-Item -ItemType Directory -Force $tmp, $app)
        $theirs = (Join-Path $app 'rclone.conf'), (Join-Path $tmp 'arborclone-guest-1.conf')
        foreach ($f in $theirs) { [IO.File]::WriteAllText($f, "[drime]`naccess_token = $trialToken`n") }
        [IO.File]::WriteAllText((Join-Path $app 'other.txt'), 'nothing in here')
        $before = @(Find-TokenFiles $trialToken @($app, (Join-Path $d 'none')) $tmp)
        Need ((@($before | Sort-Object) -join '|') -eq (@($theirs | Sort-Object) -join '|')) "before: $($before -join ', ')"
        # What the trial and its programs left.
        foreach ($f in (Join-Path $app 'service.log'), (Join-Path $tmp 'arborclone-kit-2.conf')) { [IO.File]::WriteAllText($f, "x $trialToken y") }
        $n = Remove-TokenFiles $trialToken @($app) $tmp $before
        Need ($n -eq 2) "$n counted, not the 2 made since"
        foreach ($f in $theirs) { Need ([IO.File]::Exists($f)) "deleted although it was there before: $(Split-Path $f -Leaf)" }
        Need ((@(Find-TokenFiles $trialToken @($app) $tmp).Count) -eq 2 -and [IO.File]::Exists((Join-Path $app 'other.txt'))) 'something else than the copies made since is left or gone'
        # What the last line says of it: a look is named only when there was one.
        Need ((Get-CopiesWords '' $false) -ceq 'There was no token, so no copy of it was made.') "no token: $(Get-CopiesWords '' $false)"
        Need ((Get-CopiesWords 'x y' $false) -clike '*stopped before it made any copy*') "stopped early: $(Get-CopiesWords 'x y' $false)"
        Need ((Get-CopiesWords $trialToken $true) -clike '*looked for, none left.') "after a look: $(Get-CopiesWords $trialToken $true)"
        # None before, as on GitHub: all of them go.
        $n = Remove-TokenFiles $trialToken @($app) $tmp @()
        Need ($n -eq 2 -and -not @(Find-TokenFiles $trialToken @($app) $tmp).Count) "none before: $n"
    }

    Check 'Drime trial: a trial that failed, stopped or never ran is FAILED in the round''s summary' {
        $of = { param($exit, $reports) Get-RoundResult -Stopped $false -AnyFail $false -CloudCheckOnly $false -Reports $reports -DrimeTrial $true -TrialExit $exit }
        foreach ($x in @(@('1', 0), @('1', 1), @('TIMEOUT', 0), @('', 0), @('', 1))) {
            $r = & $of $x[0] $x[1]
            Need ($r.Failed -and $r.Text -like 'FAILED*') "the trial ended with '$($x[0])' and $($x[1]) reports: '$($r.Text)', failed: $($r.Failed)"
        }
        $r = & $of '0' 1
        Need (-not $r.Failed -and $r.Text -eq 'PASSED') "passed: $($r.Text)"
        # Other rounds as before.
        $r = Get-RoundResult -Stopped $false -AnyFail $false -CloudCheckOnly $false -Reports 0 -DrimeTrial $false -TrialExit ''
        Need (-not $r.Failed -and $r.Text -eq 'NOTHING WAS CHECKED') "no trial: $($r.Text)"
        Need ((Get-RoundResult -Stopped $true -AnyFail $true -CloudCheckOnly $false -Reports 1 -DrimeTrial $true -TrialExit '0').Failed) 'stopped early'
    }

    Check 'Drime trial: "not installed" where nothing was installed' {
        $i = New-TrialInput; $i.Stop = 'x'; $i.Outcome = $null; $i.Arborclone = $null; $i.Checksum = $trialSum; $i.Installed = $false
        $t = New-TrialReport $i $trialWords $trialPlanted 0
        Need ($t -match '(?m)^Arborclone: not installed\r?$' -and $t -match "(?m)^The installer's SHA-256: not installed\r?$") "nothing installed: $(@($t -split "`r`n" | Where-Object { $_ -match '^(Arborclone|The installer)' }) -join ' / ')"
        $i = New-TrialInput; $i.Installed = $true
        $t = New-TrialReport $i $trialWords $trialPlanted 0
        Need ($t -match '(?m)^Arborclone: 0\.1\.0-alpha\.4\r?$' -and $t.Contains("SHA-256: $trialSum")) 'installed, and not said'
        # Installed, but it never answered.
        $i.Arborclone = $null
        Need ((New-TrialReport $i $trialWords $trialPlanted 0) -match '(?m)^Arborclone: not known\r?$') 'installed without an answer'
    }

    Check 'Drime trial: a round''s left-over folder is named when its name is one of the kit''s, and only then' {
        $of = { param($paths) $t = New-StandInTrial (@('synclone-throwaway-account.txt', '_synclone-test/') + $paths); $l = Invoke-TrialLook $t; @{ L = $l; T = $t } }
        $r = & $of @('_retest-manual/', '_synclone-test/_retest-20261209-124801/')
        Need ($r.L.Stop -like 'A round of the test machine*' -and $r.L.Stop.Contains('_retest-manual (at the top)') -and $r.L.Stop.Contains('_retest-20261209-124801 (in the test folder)') -and $r.T.Cloud.Writes -eq 0) "the kit's names: $($r.L.Stop)"
        Need (-not @(Find-Private $r.L.Stop $r.L.Secrets @()).Count) "the line would be held back: $(@(Find-Private $r.L.Stop $r.L.Secrets @()) -join ', ')"
        foreach ($n in '_retest-Brandtner', '_retest-manual 2', '_retest-20261209-1248011', '_retest-20261209', '_Retest-manual', '_retest-manual-x') {
            $r = & $of @("$n/")
            Need ("$($r.L.Stop)" -like "*1 folder whose name isn't one of the kit's*" -and -not $r.L.Stop.Contains($n)) "'$n': $($r.L.Stop)"
        }
        $r = & $of @('_retest-manual/', '_retest-Brandtner/')
        Need ($r.L.Stop.Contains('_retest-manual') -and $r.L.Stop -like "*1 folder whose name isn't*" -and $r.L.Stop -notmatch 'Brandtner') "both: $($r.L.Stop)"
    }

    # A Drime account in memory for the left-over folders: path to size (-1: a
    # folder), and what was asked of it.
    function New-LeftoverCloud([hashtable]$More = @{}, [string[]]$Without = @()) {
        $c = @{ Files = @{ 'synclone-throwaway-account.txt' = 10; '_synclone-test' = -1; '_synclone-test/keep.txt' = 3; 'holiday plans.docx' = 5 }; Asked = New-Object System.Collections.ArrayList; Fail = '' }
        foreach ($k in $More.Keys) { $c.Files[$k] = $More[$k] }
        foreach ($k in $Without) { $c.Files.Remove($k) }
        $c.Ask = {
            param([string[]]$A, [int]$Sec)
            [void]$c.Asked.Add($A -join ' ')
            if ($c.Fail -and ($A -join ' ') -match $c.Fail) { return @{ Code = 1; Out = 'no' } }
            $p = "$($A[-1])".Substring('drime:'.Length); $u = if ($p) { "$p/" } else { '' }
            if ($A[0] -eq 'purge') { foreach ($k in @($c.Files.Keys | Where-Object { $_ -ceq $p -or $_.StartsWith($u) })) { $c.Files.Remove($k) }; return @{ Code = 0; Out = '' } }
            $rows = @(foreach ($k in @($c.Files.Keys | Sort-Object)) { if ($k.StartsWith($u) -and $k -ne $p) { $rel = $k.Substring($u.Length); if ($A -ccontains '-R' -or $rel -notmatch '/') { @{ Path = $rel; Name = ($rel -split '/')[-1]; Size = $c.Files[$k]; IsDir = $c.Files[$k] -eq -1; ID = "id-$k"; ModTime = '2026-12-09T14:00:00Z' } | ConvertTo-Json -Compress } } })
            return @{ Code = 0; Out = "[`n" + ($rows -join ",`n") + "`n]" }
        }.GetNewClosure()
        return $c
    }
    $kitText = @('retest.ps1', 'kit-helpers.ps1', 'desktop-checks.ps1', 'upgrade-check.ps1', 'missing-folder-check.ps1', 'tray-icon-check.ps1' | ForEach-Object { [IO.File]::ReadAllText((Join-Path $PSScriptRoot $_)) }) -join "`n"
    $manualIn = @{ '_retest-manual' = -1; '_retest-manual/zip one.txt' = 72; '_retest-manual/zip two.txt' = 25; '_retest-manual/home picture.png' = 90000; '_retest-manual/home picture Drime.png' = 90000; '_retest-manual/editor conflict.txt' = 15; '_retest-manual/what?.txt' = 26; '_retest-manual/compress to.zip' = 200 }

    Check 'left on Drime by rounds: the kit''s own folders are listed and moved to the trash, nothing else' {
        $m = Get-ManualFiles $kitText
        Need ($m.Count -eq 10 -and $m['editor conflict.txt'] -eq 15 -and $m['zip two.txt'] -eq 25 -and $m['zip picture.png'] -eq -1) "the kit's files: $($m | ConvertTo-Json -Compress)"
        $more = $manualIn.Clone(); $more['_synclone-test/_retest-20261209-124801'] = -1; $more['_synclone-test/_retest-20261209-124801/up.txt'] = 9
        $c = New-LeftoverCloud $more
        $r = Invoke-Leftovers -Ask $c.Ask -Remote 'drime' -KitText $kitText
        Need ($r.Ok -and $r.Deleted -eq 2) "$($r.Deleted) deleted: $(@($r.Lines) -join ' / ')"
        Need ((@($c.Files.Keys | Sort-Object) -join '|') -eq '_synclone-test|_synclone-test/keep.txt|holiday plans.docx|synclone-throwaway-account.txt') "there now: $(@($c.Files.Keys) -join '|')"
        Need ((@($c.Asked | Where-Object { $_ -notmatch '^lsjson ' }) -join '|') -eq 'purge drime:_retest-manual|purge drime:_synclone-test/_retest-20261209-124801') "asked: $(@($c.Asked) -join ' | ')"
        Need (@($r.Lines -match 'zip one\.txt').Count -eq 1 -and @($r.Lines -match 'up\.txt').Count -eq 1) 'what was in them is not in the list'
        $c = New-LeftoverCloud
        $r = Invoke-Leftovers -Ask $c.Ask -Remote 'drime' -KitText $kitText
        Need ($r.Ok -and -not $r.Deleted -and -not @($c.Asked -match '^purge').Count) 'none there'
    }

    Check 'left on Drime by rounds: anything unknown, no mark or a failed listing, and nothing at all is deleted' {
        $cases = @(
            @('no mark', @{}, @('synclone-throwaway-account.txt'), '', '*does not have the mark*'),
            @('another name', @{ '_retest-mine' = -1 }, @(), '', '*THE KIT''S: the name*'),
            @('a name that only begins like the kit''s', @{ '_synclone-test/_retest-manual 2' = -1 }, @(), '', '*THE KIT''S: the name*'),
            @('a file of the name', @{ '_retest-20261209-124801' = 5 }, @(), '', '*a file, not a folder*'),
            @('a file the kit does not make', @{ '_retest-manual/tax 2026.pdf' = 5000 }, @(), '', '*NOT THE KIT''S*tax 2026.pdf*'),
            @('a kit''s name with other content', @{ '_retest-manual/zip one.txt' = 73 }, @(), '', '*NOT THE KIT''S*zip one.txt*'),
            @('a folder in the manual folder', @{ '_retest-manual/sub' = -1 }, @(), '', '*NOT THE KIT''S*sub*'),
            @('an unknown file in a round''s folder', @{ '_retest-20261209-124801' = -1; '_retest-20261209-124801/holiday.jpg' = 9 }, @(), '', '*NOT THE KIT''S*holiday.jpg*'),
            @('a listing that fails', @{}, @(), '-R drime:_retest-manual', '*a listing failed*')
        )
        foreach ($x in $cases) {
            $more = $manualIn.Clone(); foreach ($k in $x[1].Keys) { $more[$k] = $x[1][$k] }
            $c = New-LeftoverCloud $more $x[2]; $c.Fail = $x[3]
            $n = $c.Files.Count
            $r = Invoke-Leftovers -Ask $c.Ask -Remote 'drime' -KitText $kitText
            Need (-not $r.Ok -and $r.Deleted -eq 0 -and $c.Files.Count -eq $n -and -not @($c.Asked -match '^purge').Count -and @(@($r.Lines) -like $x[4]).Count -ge 1) "$($x[0]): ok $($r.Ok), $($r.Deleted) deleted: $(@($r.Lines) -join ' / ')"
        }
        $c = New-LeftoverCloud $manualIn; $c.Fail = '^purge'
        Need (-not (Invoke-Leftovers -Ask $c.Ask -Remote 'drime' -KitText $kitText).Ok) 'a delete that failed is not told'
        # vm-run.ps1 runs the trial only after this step ended well.
        $v = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'vm-run.ps1')); $a = $v.IndexOf('-Step leftovers'); $b = $v.IndexOf("if (`$r.Exit -ne '0') { throw 'what rounds left on Drime", [Math]::Max($a, 0)); $d = $v.IndexOf('[void](Invoke-Step $trialStep')
        Need ($a -gt 0 -and $b -gt $a -and $d -gt $b) 'the trial does not wait for it'
    }

    # D-116: _retest-manual on each of the three clouds, at a round's start.
    Check 'left by rounds, _retest-manual only: it goes to the trash when all in it is the kit''s; other names are not touched' {
        $more = $manualIn.Clone(); $more['_synclone-test/_retest-manual'] = -1; $more['_synclone-test/_retest-manual/zip two.txt'] = 25
        foreach ($k in '_retest-manual 2', '_retest-20261209-124801', '_retest-mine') { $more[$k] = -1; $more["$k/zip one.txt"] = 72 }
        $c = New-LeftoverCloud $more
        $r = Invoke-Leftovers -ManualOnly -Service 'Google Drive' -Ask $c.Ask -Remote 'drime' -KitText $kitText
        Need ($r.Ok -and $r.Deleted -eq 2) "$($r.Deleted) deleted: $(@($r.Lines) -join ' / ')"
        Need ((@($c.Asked | Where-Object { $_ -notmatch '^lsjson ' }) -join '|') -ceq 'purge drime:_retest-manual|purge drime:_synclone-test/_retest-manual') "asked: $(@($c.Asked) -join ' | ')"
        foreach ($k in '_retest-manual 2', '_retest-20261209-124801', '_retest-mine', 'holiday plans.docx', '_synclone-test/keep.txt') { Need ($c.Files.ContainsKey($k)) "$k is gone" }
        Need (@($r.Lines -like "Moved to Google Drive's trash: *").Count -eq 2 -and @($r.Lines -like "Google Drive's trash was not emptied.").Count -eq 1) "its lines: $(@($r.Lines) -join ' / ')"
        # Without such a folder: nothing, and all is well. Each name in a
        # cloud of its own: this stand-in's list takes names that differ
        # only in case for one.
        foreach ($k in '_retest-manual 2', '_Retest-manual') {
            $c = New-LeftoverCloud @{ $k = -1; "$k/zip one.txt" = 72 }
            $r = Invoke-Leftovers -ManualOnly -Service 'OneDrive' -Ask $c.Ask -Remote 'drime' -KitText $kitText
            Need ($r.Ok -and -not $r.Deleted -and $c.Files.ContainsKey($k) -and -not @($c.Asked -match '^purge').Count) "only a similar name: $k"
        }
    }

    Check 'left by rounds, _retest-manual only: no mark, a stranger''s file, a failed listing, and nothing is deleted' {
        $cases = @(
            @('no mark', @{}, @('synclone-throwaway-account.txt'), '', '*does not have the mark*'),
            @('a stranger''s file', @{ '_retest-manual/tax 2026.pdf' = 5000 }, @(), '', '*NOT THE KIT''S*tax 2026.pdf*'),
            @('a kit''s name with other content', @{ '_retest-manual/zip one.txt' = 73 }, @(), '', '*NOT THE KIT''S*zip one.txt*'),
            @('a stranger''s file in the other one', @{ '_synclone-test/_retest-manual' = -1; '_synclone-test/_retest-manual/mine.txt' = 4 }, @(), '', '*NOT THE KIT''S*mine.txt*'),
            @('a folder in it', @{ '_retest-manual/sub' = -1 }, @(), '', '*NOT THE KIT''S*sub*'),
            @('a file of that name', @{ '_synclone-test/_retest-manual' = 12 }, @(), '', '*a file, not a folder*'),
            @('a listing that fails', @{}, @(), '-R drime:_retest-manual', '*a listing failed*')
        )
        foreach ($x in $cases) {
            $more = $manualIn.Clone(); foreach ($k in $x[1].Keys) { $more[$k] = $x[1][$k] }
            $c = New-LeftoverCloud $more $x[2]; $c.Fail = $x[3]; $n = $c.Files.Count
            $r = Invoke-Leftovers -ManualOnly -Service 'OneDrive' -Ask $c.Ask -Remote 'drime' -KitText $kitText
            Need (-not $r.Ok -and $r.Deleted -eq 0 -and $c.Files.Count -eq $n -and -not @($c.Asked -match '^purge').Count -and @(@($r.Lines) -like $x[4]).Count -ge 1) "$($x[0]): ok $($r.Ok), $($r.Deleted) deleted: $(@($r.Lines) -join ' / ')"
        }
        # A sign-in that would delete for good is not used.
        foreach ($x in @(@($null, 1), @([pscustomobject]@{ type = 'drive'; use_trash = 'false' }, 1), @([pscustomobject]@{ type = 'onedrive'; hard_delete = 'true' }, 1), @([pscustomobject]@{ type = 'drime'; hard_delete = 'false' }, 0), @([pscustomobject]@{ type = 'drive'; use_trash = 'true' }, 0), @([pscustomobject]@{ type = 'drive' }, 0))) {
            Need ([bool](Get-NoTrashReason $x[0]) -eq [bool]$x[1]) "to the trash or not: $($x[0] | ConvertTo-Json -Compress): '$(Get-NoTrashReason $x[0])'"
        }
        $g = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'vm-guest.ps1')); $s = $g.IndexOf("'manual-leftovers' {"); $w = $g.IndexOf('Get-NoTrashReason', $s); $i = $g.IndexOf('Invoke-Leftovers -ManualOnly', $s)
        Need ($s -gt 0 -and $w -gt $s -and $i -gt $w) 'the step does not look at the sign-in first'
    }

    # D-116: check 20. The numbers are what Windows gave for real folders.
    Check 'kit, check 20: a cloud folder in no drive is noticed, one that was there before is not this run''s' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        foreach ($x in @(@(0x10, $false), @(0x410, $false), @(0x180410, $false), @(0x400410, $true), @(0x401410, $true), @(0x40410, $true))) {
            Need ((Test-UnopenedCloudFolder $x[0]) -eq $x[1]) ('0x{0:X}' -f $x[0])
        }
        Need (@(Get-NewCloudFolders @{} @{ a = 0x400410; b = 0x10 }) -join '|' -eq 'a') 'a new one'
        Need (@(Get-NewCloudFolders @{ a = 0x400410 } @{ a = 0x400410; b = 0x10 }).Count -eq 0) 'one that was there before'
        Need (@(Get-NewCloudFolders @{ a = 0x10 } @{ a = 0x400410 }) -join '|' -eq 'a') 'an ordinary one that became one'
        Need (@(Get-NewCloudFolders @{} @{}).Count -eq 0) 'none at all'
    }

    # D-116: check 16 by name. The text is what powercfg /requests prints.
    Check 'kit, check 16: who keeps the computer awake is read by name, and only from a fresh answer of Windows' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        $f = Join-Path $base 'awake.json'; $now = [DateTime]::UtcNow; $of = @('Arborclone.exe', 'arborclonectl.exe')
        $mine = '\Device\HarddiskVolume3\Users\tester\AppData\Local\Programs\Arborclone\Arborclone.exe'
        $text = { param([string[]]$system, [string[]]$display) "DISPLAY:`r`n$(if ($display) { ($display | ForEach-Object { "[PROCESS] $_" }) -join "`r`n" } else { 'None.' })`r`n`r`nSYSTEM:`r`n$(if ($system) { ($system | ForEach-Object { "[PROCESS] $_`r`nsome reason" }) -join "`r`n" } else { 'None.' })`r`n`r`nAWAYMODE:`r`nNone.`r`n`r`nEXECUTION:`r`nNone.`r`n" }
        $put = { param($t, $ageSec) [IO.File]::WriteAllText($f, (@{ at = $now.AddSeconds(-$ageSec).ToString('yyyy-MM-ddTHH:mm:ssZ'); text = $t } | ConvertTo-Json -Compress)) }
        $look = { Read-AwakeRecord $f $of $now }
        $other = '\Device\HarddiskVolume3\Windows\System32\msiexec.exe'
        & $put (& $text @($other, $mine)) 3; $r = & $look; $held = $r
        Need ($r.Status -eq 'HELD' -and ($r.Names -join '|') -eq 'msiexec.exe|Arborclone.exe') "both: $($r.Status) $($r.Names -join '|') $($r.Why)"
        & $put (& $text @($other)) 3; $r = & $look; $others = $r
        Need ($r.Status -eq 'FREE' -and ($r.Names -join '|') -eq 'msiexec.exe') "another only: $($r.Status) $($r.Names -join '|')"
        & $put (& $text @()) 3; $r = & $look; $free = $r
        Need ($r.Status -eq 'FREE' -and -not $r.Names.Count) "nobody: $($r.Status) $($r.Names -join '|')"
        # Arborclone never keeps the screen on, and a name that only looks alike isn't it.
        & $put (& $text @() @($mine)) 3; Need ((& $look).Status -eq 'FREE') 'the screen''s list was taken for the computer''s'
        & $put (& $text @('\Device\HarddiskVolume3\x\NotArborclone.exe', '\Device\HarddiskVolume3\Arborclone.exe\other.exe')) 3; Need ((& $look).Status -eq 'FREE') 'a name that looks alike'
        # Nothing to go by.
        & $put (& $text @($mine)) 60; Need ((& $look).Status -eq 'NONE') 'an old answer was taken'
        & $put 'This command requires administrator privileges and must be executed from an elevated command prompt.' 1; $r = & $look; Need ($r.Status -eq 'NONE' -and $r.Why -like '*administrator*') "refused by Windows: $($r.Status) $($r.Why)"
        [IO.File]::WriteAllText($f, ''); Need ((& $look).Why -like '*empty*') 'an empty file'
        [IO.File]::WriteAllText($f, '{"at":"2026'); Need ((& $look).Status -eq 'NONE') 'half a file'
        Remove-Item -LiteralPath $f; $none = & $look; Need ($none.Why -like '*no file*') "no file: $($none.Why)"
        # The verdict. Another program that holds it all the time hides nothing.
        Need (-not (Get-AwakeVerdict @($others, $held, $held) @($others))) "another program all the time: $(Get-AwakeVerdict @($others, $held, $held) @($others))"
        Need (-not (Get-AwakeVerdict @($free, $held) @($held, $free))) 'let go a little later'
        foreach ($x in @(
                @('never held', @($others, $free), @($free), '*never named Arborclone*msiexec.exe*'),
                @('never let go', @($held), @($held, $held), '*still names Arborclone*'),
                @('no file all the time', @($none, $none), @($none), '*never named Arborclone*no file*'),
                @('no file after it', @($held), @($none), 'after the upload:*'),
                @('no look during it', @(), @($free), '*not looked at during*'),
                @('no look after it', @($held), @(), '*not looked at after*'))) {
            Need ((Get-AwakeVerdict $x[1] $x[2]) -like $x[3]) "$($x[0]): '$(Get-AwakeVerdict $x[1] $x[2])'"
        }
        # The round gives the kit the recorder with the large files, and ends it.
        $v = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'vm-run.ps1'))
        Need ($v -match "if \(\`$a -match ' -LargeFile'\) \{ \`$a \+= "" -AwakeRecord" -and $v -match 'finally \{ Stop-AwakeRecorder \}') 'vm-run.ps1 does not start or end the recorder'
    }

    Check 'a round waits while a Drime trial is running on GitHub, and goes on when GitHub does not answer' {
        $s = @{ N = 0; Said = @() }
        Wait-DrimeTrialOver -PollSeconds 0 -Say { param($t) $s.Said += "$t" } -Ask { $s.N++; if ($s.N -lt 3) { 'completed', 'in_progress' } else { 'completed', 'completed' } }
        Need ($s.N -eq 3 -and $s.Said.Count -eq 2 -and $s.Said[0] -like 'A Drime trial is running*' -and $s.Said[1] -like '*is over*') "asked $($s.N) times: $($s.Said -join ' / ')"
        $s = @{ N = 0; Said = @() }
        Wait-DrimeTrialOver -PollSeconds 0 -Say { param($t) $s.Said += "$t" } -Ask { $s.N++ }
        Need ($s.N -eq 1 -and -not $s.Said.Count) 'no runs at all'
        $s = @{ N = 0; Said = @() }
        Wait-DrimeTrialOver -PollSeconds 0 -Say { param($t) $s.Said += "$t" } -Ask { $s.N++; throw 'offline' }
        Need ($s.N -eq 3 -and $s.Said[0] -like 'NOTE: GitHub could not be asked*') "offline: $($s.N), $($s.Said -join ' / ')"
        $threw = $null
        try { Wait-DrimeTrialOver -PollSeconds 0 -MaxWaitMinutes 0 -Say { } -Ask { 'waiting' } } catch { $threw = "$_" }
        Need ($threw -like 'a Drime trial is still running*') "after the limit: $threw"
    }

    Check 'the requests to a cloud are added up over restarts of the service' {
        $of = { param($c, $s, $r) [pscustomobject]@{ calls = $c; told_to_slow_down = $s; refused = $r } }
        $x = Add-CallCount $null $null (& $of 40 1 0)
        $y = Add-CallCount $x.Total $x.Last (& $of 100 3 0)
        Need ($y.Total.calls -eq 60 -and $y.Total.told_to_slow_down -eq 2 -and -not $y.Restarted) "before: $($y | ConvertTo-Json -Compress)"
        $z = Add-CallCount $y.Total $y.Last (& $of 5 0 1)
        Need ($z.Total.calls -eq 65 -and $z.Total.told_to_slow_down -eq 2 -and $z.Total.refused -eq 1 -and $z.Restarted) "after a restart: $($z | ConvertTo-Json -Compress)"
        # Started again and nothing asked yet; then more requests than before, seen by the other counts.
        $n = Add-CallCount $z.Total $z.Last $null
        Need ($n.Total.calls -eq 65 -and $n.Restarted) "nothing asked yet: $($n | ConvertTo-Json -Compress)"
        $m = Add-CallCount $y.Total $y.Last (& $of 200 0 0)
        Need ($m.Total.calls -eq 260 -and $m.Total.told_to_slow_down -eq 2) "restarted with more than before: $($m | ConvertTo-Json -Compress)"
    }

    # Checks D2 and D3 saw no menu in a whole round (20261229-135412).
    Check 'kit: the desktop checks can read classic menus, whatever is asked first' {
        $file = Join-Path $base 'menu-readers.ps1'
        [IO.File]::WriteAllText($file, @'
param([string]$Kit, [switch]$Without)
$ErrorActionPreference = 'Stop'
. $Kit
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
if (-not $Without) { [void](Enable-MenuReaders) }
# The look for error boxes, which came first in that round.
$A = [System.Windows.Automation.AutomationElement]
$c = New-Object System.Windows.Automation.PropertyCondition($A::ClassNameProperty, '#32770')
foreach ($top in @($A::RootElement | ForEach-Object { try { $_.FindAll([System.Windows.Automation.TreeScope]::Children, $c) } catch { } })) { }
"READERS $(Get-MenuReaders)"
'@)
        $kitFile = Join-Path $PSScriptRoot 'kit-helpers.ps1'
        $with = "$(& powershell.exe -NoProfile -ExecutionPolicy Bypass -File $file -Kit $kitFile)"
        Need ($with -match 'READERS (\d+)' -and [int]$Matches[1] -gt 0) "with the kit's first question: '$with'"
        # The count is worth something only if it can also say none.
        $without = "$(& powershell.exe -NoProfile -ExecutionPolicy Bypass -File $file -Kit $kitFile -Without)"
        Need ($without -match 'READERS 0\b') "without it: '$without'"
        $t = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'desktop-checks.ps1'))
        $asks = $t.IndexOf('[void](Enable-MenuReaders)')
        $first = $t.IndexOf('[System.Windows.Automation.')
        Need ($asks -ge 0 -and $asks -lt $first) 'desktop-checks.ps1 asks the library something before it loads the readers'
    }

    # Check 12 failed on File Explorer's copy window closing while it was read
    # (round 20261231-164426), with the download done.
    Check 'kit: a window that closes while it is read is no failure, any other error is' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
        # Thrown inside a call, as the library's errors reach the kit.
        Add-Type -ReferencedAssemblies UIAutomationTypes -TypeDefinition 'public static class KitThrows { public static void Gone() { throw new System.Windows.Automation.ElementNotAvailableException(); } public static void Other() { throw new System.InvalidOperationException("The target element corresponds to UI that is no longer available"); } }'
        $said = @{}
        foreach ($k in 'Gone', 'Other') { try { [void][KitThrows]::$k() } catch { $said[$k] = Test-WindowGone $_ } }
        Need ($said.Gone -eq $true) 'a closed window counts as a failure'
        Need ($said.Other -eq $false) 'another error with the same words is let through'
        $one = $null; try { throw 'the copy back differs' } catch { $one = Test-WindowGone $_ }
        Need ($one -eq $false) 'the kit''s own failure is let through'
    }

    # Check D9a clicked on Edge's small menu (round 20261229-135412: a page of
    # 1024 x 768, the menu at 501 to 557 across and 225 to 393 down).
    Check 'kit: the click into Drime''s editor keeps clear of Edge''s small menu' {
        . (Join-Path $PSScriptRoot 'kit-helpers.ps1')
        foreach ($s in @(1024, 768), @(1920, 1080)) {
            $w = $s[0]; $h = $s[1]
            foreach ($lx in 0.1, 0.3, 0.5, 0.7, 0.9) { foreach ($ly in 0.2, 0.4, 0.5, 0.6, 0.9) {
                $p = Get-EditorPoint 0 0 $w $h ([int]($w * $lx)) ([int]($h * $ly))
                Need ([Math]::Abs($p[0] - $w * $lx) -ge $w * 0.25) "$w x ${h}: the click at $($p -join ',') is beside the last one, at $($w * $lx),$($h * $ly)"
                Need ([Math]::Abs($p[1] - $h * $ly) -ge $h * 0.2) "$w x ${h}: the click at $($p -join ',') is level with the last one, at $($w * $lx),$($h * $ly)"
                Need ($p[0] -gt 60 -and $p[0] -lt $w - 60 -and $p[1] -gt 150 -and $p[1] -lt $h - 100) "$w x ${h}: the click at $($p -join ',') is outside the text"
            } }
        }
        $p = Get-EditorPoint 0 0 1024 768 530 420
        Need (-not ($p[0] -ge 501 -and $p[0] -le 557 -and $p[1] -ge 225 -and $p[1] -le 393)) "the click at $($p -join ',') hits the menu of that round"
    }

    # An installed Arborclone on a person's own computer is theirs (D-097).
    Check 'every script that uses an installed Arborclone runs only in the test machine' {
        . (Join-Path $PSScriptRoot 'test-machine-only.ps1')
        Need ($null -eq (Get-NotTestMachine ([pscustomobject]@{ Model = 'Virtual Machine' }))) 'refused in a virtual machine'
        Need ("$(Get-NotTestMachine ([pscustomobject]@{ Model = 'System Product Name' }))" -match 'not the test machine') 'not refused on a real computer'
        Need ("$(Get-NotTestMachine ([pscustomobject]@{ Model = '' }))" -match 'not the test machine') 'not refused where Windows does not say'
        $all = @(Get-ChildItem -LiteralPath (Split-Path $PSScriptRoot -Parent) -Filter *.ps1 -Recurse)
        # Whatever opens a service's pipe.
        $users = @($all | Where-Object { [IO.File]::ReadAllText($_.FullName) -match 'New-Object System\.IO\.Pipes\.NamedPipeClientStream' })
        Need ($users.Count -ge 6) "found only $($users.Count) scripts: the search is wrong"
        foreach ($f in $users) {
            Need ([IO.File]::ReadAllText($f.FullName) -match '(?m)^\s*(if \(.*\) \{ )?Assert-TestMachine') "$($f.Name) connects to a service and does not check where it runs"
        }
    }
} finally {
    foreach ($p in $started) { try { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } } catch { } }
    Start-Sleep -Seconds 1
    Remove-Item -LiteralPath $base -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failed.Count) { Write-Host "FAILED: $($failed.Count) check(s): $($failed -join '; ')"; exit 1 }
if (-not $ran.N) { Write-Host 'FAILED: no check has such a name'; exit 1 }
Write-Host $(if ($Only -or $Except) { "PASSED: $($ran.N) check(s), a part of them" } else { "PASSED: every check ($($ran.N))" })
exit 0
