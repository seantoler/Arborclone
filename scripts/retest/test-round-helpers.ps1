<#
.SYNOPSIS
  Checks watch-round.ps1 and round-helpers.ps1 (DECISIONS.md D-082) with
  stand-in rounds in a temp folder: no test machine, no cloud. Run by CI
  on Windows; also on this PC:

    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\retest\test-round-helpers.ps1

  Every process it starts is its own and is stopped at the end, also when a
  check fails. It never names a real machine: the stand-in rounds name
  'no-such-machine-arborclone-test'.
#>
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
function Check([string]$Name, [scriptblock]$Body) {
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
            $look = { New-Answers $rest @($one[0]) }.GetNewClosure()
            # A cloud nothing is said about has not been reached either.
            $silent = { New-Answers $rest }.GetNewClosure()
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
Write-Host 'PASSED: every check'
exit 0
