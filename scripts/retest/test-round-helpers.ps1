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
[IO.File]::WriteAllText((Join-Path $Dir 'round.json'), (@{ pid = $PID; vm = $Vm } | ConvertTo-Json))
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
} finally {
    foreach ($p in $started) { try { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } } catch { } }
    Start-Sleep -Seconds 1
    Remove-Item -LiteralPath $base -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failed.Count) { Write-Host "FAILED: $($failed.Count) check(s): $($failed -join '; ')"; exit 1 }
Write-Host 'PASSED: every check'
exit 0
