<#
.SYNOPSIS
  Follows a round of vm-run.ps1 on this PC: prints its results as they
  come, watches this PC's free memory, and ends by itself when the round
  ends or stops (DECISIONS.md D-082).

.DESCRIPTION
  One PowerShell process, nothing else started: it reads the round's
  run.txt itself, so no tail or grep is left reading the runs folder
  afterwards. At most one watcher runs: a new one stops the one before it.
  It records itself in <RunsRoot>\.watchers while it runs; vm-run.ps1
  stops any watcher still there when a round ends, and before the next.

    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\retest\watch-round.ps1

  With no -Run it follows the round that is running, waiting up to
  -WaitStartSeconds for one to start. Free memory below -WarnGB is
  reported once (again after it recovers); below -StopGB the round is
  stopped (its process and the processes it started) and the machine it
  named in round.json is shut down, so this PC does not run out.

.PARAMETER SkipExisting
  Print only what the round prints from now on (for a watcher started
  again during a round).

.PARAMETER All
  Print every line of the round, not only results and steps.
#>
param(
    [string]$RunsRoot = (Join-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) 'target\vm-runs'),
    [string]$Run,
    [switch]$SkipExisting,
    [switch]$All,
    [double]$WarnGB = 3,
    [double]$StopGB = 1.5,
    [int]$WaitStartSeconds = 600,
    [int]$PollSeconds = 5
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'round-helpers.ps1')

function Out-Line([string]$Text) { [Console]::Out.WriteLine($Text); [Console]::Out.Flush() }

# One watcher at a time.
$wd = Join-Path $RunsRoot '.watchers'
[void](New-Item -ItemType Directory -Path $wd -Force)
foreach ($p in @((Find-RoundLeftovers -RunsRoot $RunsRoot).Watchers)) {
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
    Out-Line "Stopped the watcher before this one (process $($p.Id))."
}
$me = Join-Path $wd "$PID"
[IO.File]::WriteAllText($me, (Get-Date).ToString('o'))

try {
    # The round: the one named, or the newest whose process still runs.
    $dir = $null; $info = $null
    $until = (Get-Date).AddSeconds($WaitStartSeconds)
    while (-not $dir) {
        $cands = if ($Run) { @(Get-Item -LiteralPath (Join-Path $RunsRoot $Run) -ErrorAction SilentlyContinue) } else { @(Get-ChildItem -LiteralPath $RunsRoot -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne '.watchers' } | Sort-Object Name -Descending) }
        foreach ($c in $cands) {
            $j = Join-Path $c.FullName 'round.json'
            if (-not (Test-Path -LiteralPath $j)) { continue }
            try { $i = Get-Content -LiteralPath $j -Raw | ConvertFrom-Json } catch { continue }
            if ($Run -or (Get-Process -Id ([int]$i.pid) -ErrorAction SilentlyContinue)) { $dir = $c.FullName; $info = $i; break }
        }
        if ($dir) { break }
        if ((Get-Date) -gt $until) { Out-Line "WATCH ENDED: no round started within $WaitStartSeconds s under $RunsRoot"; exit 2 }
        Start-Sleep -Seconds $PollSeconds
    }
    $roundPid = [int]$info.pid
    Out-Line "Watching the round $(Split-Path $dir -Leaf) (process $roundPid, machine '$($info.vm)')"
    $log = Join-Path $dir 'run.txt'; $sum = Join-Path $dir 'summary.txt'
    $keep = '(PASS|FAIL|INCONCLUSIVE|RESULT|STOPPED|SUMMARY|requests to|No service|A SERVICE|Snapshot taken|shut down|^\S+\s+== |^== )'
    $seen = 0
    if ($SkipExisting -and (Test-Path -LiteralPath $log)) { $seen = @(Get-Content -LiteralPath $log -Encoding UTF8).Count }
    $warned = $false

    function Read-New {
        if (-not (Test-Path -LiteralPath $log)) { return }
        $lines = @()
        try {
            $fs = New-Object IO.FileStream($log, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
            try { $lines = @((New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $fs.Dispose() }
        } catch { return }
        # The last piece may be a line still being written.
        $complete = $lines.Count - 1
        for ($k = $script:seen; $k -lt $complete; $k++) {
            if ($All -or $lines[$k] -cmatch $keep) { Out-Line $lines[$k] }
        }
        if ($complete -gt $script:seen) { $script:seen = $complete }
    }

    while ($true) {
        Read-New
        if (Test-Path -LiteralPath $sum) { Read-New; Out-Line 'WATCH ENDED: the round has ended (its summary is written).'; break }
        if (-not (Get-Process -Id $roundPid -ErrorAction SilentlyContinue)) { Read-New; Out-Line "WATCH ENDED: the round's process $roundPid is gone$(if (-not (Test-Path -LiteralPath $sum)) { ', with no summary written (it was stopped)' })."; break }
        $free = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB
        if ($free -lt $StopGB) {
            Out-Line ("LOW MEMORY: {0:N1} GB free at {1:HH:mm:ss}; stopping the round" -f $free, (Get-Date))
            foreach ($c in @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$roundPid" -ErrorAction SilentlyContinue)) { Stop-Process -Id $c.ProcessId -Force -ErrorAction SilentlyContinue }
            Stop-Process -Id $roundPid -Force -ErrorAction SilentlyContinue
            $state = 'unknown'
            if ($info.vm) {
                try { Stop-VM -Name $info.vm -Force -ErrorAction Stop; $state = (Get-VM -Name $info.vm -ErrorAction Stop).State } catch { $state = "not shut down: $($_.Exception.Message)" }
            }
            Out-Line "STOPPED: the round's process is stopped; the machine '$($info.vm)': $state"
            Out-Line 'WATCH ENDED: stopped for low memory.'
            break
        }
        if ($free -lt $WarnGB -and -not $warned) { Out-Line ("MEMORY WARNING: {0:N1} GB free at {1:HH:mm:ss}" -f $free, (Get-Date)); $warned = $true }
        if ($free -ge ($WarnGB + 1)) { $warned = $false }
        Start-Sleep -Seconds $PollSeconds
    }
} finally {
    Remove-Item -LiteralPath $me -Force -ErrorAction SilentlyContinue
}
