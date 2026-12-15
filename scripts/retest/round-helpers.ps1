# Helpers for a round's processes on the host, shared by vm-run.ps1,
# watch-round.ps1 and test-round-helpers.ps1 (DECISIONS.md D-082).
#
# A round leaves files in <RunsRoot>\<time>: round.json (the round's own
# process and the machine's name), run.txt (what it prints, as it prints
# it) and, last, summary.txt. A watcher (watch-round.ps1) records itself
# in <RunsRoot>\.watchers\<process id> while it runs.

# Every process once, with what the checks below need.
function Get-HostProcesses {
    @(Get-CimInstance Win32_Process | ForEach-Object {
        [pscustomobject]@{ Id = [int]$_.ProcessId; Parent = [int]$_.ParentProcessId; Name = "$($_.Name)"; CommandLine = "$($_.CommandLine)" }
    })
}

# This process and the ones that started it: never counted as leftovers.
function Get-OwnLine([object[]]$All, [int]$Id = $PID) {
    $byId = @{}; foreach ($p in $All) { $byId[$p.Id] = $p }
    $line = New-Object System.Collections.Generic.List[int]
    while ($byId.ContainsKey($Id) -and -not $line.Contains($Id)) { $line.Add($Id); $Id = $byId[$Id].Parent }
    return @($line)
}

# The names of programs that only read or follow a file: started to watch a
# round, never needed once it has ended.
$script:ReadOnlyHelpers = @('tail', 'grep', 'egrep', 'fgrep', 'head', 'iconv', 'cat', 'sed', 'awk', 'gawk', 'less', 'more', 'wc', 'cut', 'sort', 'uniq', 'tr')

# What is running for rounds under RunsRoot, other than this process and
# the ones that started it:
#   Rounds:   vm-run.ps1 processes of a run folder still running;
#   Watchers: watch-round.ps1 processes recorded under RunsRoot;
#   Helpers:  tail, grep and the like whose command line names RunsRoot;
#   Others:   anything else whose command line names RunsRoot (an editor,
#             a shell): listed, never stopped by the kit.
function Find-RoundLeftovers {
    param([Parameter(Mandatory)][string]$RunsRoot)
    $all = Get-HostProcesses
    $mine = Get-OwnLine $all
    $byId = @{}; foreach ($p in $all) { $byId[$p.Id] = $p }
    $r = [pscustomobject]@{ Rounds = @(); Watchers = @(); Helpers = @(); Others = @() }
    $seen = New-Object System.Collections.Generic.HashSet[int]
    foreach ($id in $mine) { [void]$seen.Add($id) }
    if (Test-Path -LiteralPath $RunsRoot) {
        foreach ($j in @(Get-ChildItem -LiteralPath $RunsRoot -Directory -ErrorAction SilentlyContinue | ForEach-Object { Join-Path $_.FullName 'round.json' } | Where-Object { Test-Path -LiteralPath $_ })) {
            try { $id = [int]((Get-Content -LiteralPath $j -Raw | ConvertFrom-Json).pid) } catch { continue }
            $p = $byId[$id]
            if ($p -and $p.CommandLine -match 'vm-run\.ps1' -and $seen.Add($id)) { $r.Rounds += $p }
        }
        $wd = Join-Path $RunsRoot '.watchers'
        foreach ($f in @(Get-ChildItem -LiteralPath $wd -File -ErrorAction SilentlyContinue)) {
            $id = 0
            if (-not [int]::TryParse($f.Name, [ref]$id)) { continue }
            $p = $byId[$id]
            if ($p -and $p.CommandLine -match 'watch-round\.ps1') { if ($seen.Add($id)) { $r.Watchers += $p } }
            elseif (-not $p -or $p.CommandLine -notmatch 'watch-round\.ps1') { Remove-Item -LiteralPath $f.FullName -Force -ErrorAction SilentlyContinue }
        }
    }
    # The folder's own name is what a command line names, whichever slashes
    # or drive spelling it uses (C:\...\vm-runs or /c/.../vm-runs).
    $leaf = Split-Path $RunsRoot -Leaf
    $pat = '(^|[\\/"'' =])' + [regex]::Escape($leaf) + '([\\/"'' ]|$)'
    foreach ($p in $all) {
        if ($seen.Contains($p.Id) -or -not $p.CommandLine -or $p.CommandLine -notmatch $pat) { continue }
        [void]$seen.Add($p.Id)
        $n = [IO.Path]::GetFileNameWithoutExtension($p.Name).ToLowerInvariant()
        if ($script:ReadOnlyHelpers -contains $n) { $r.Helpers += $p } else { $r.Others += $p }
    }
    return $r
}

function Format-HostProcess($P) {
    $c = $P.CommandLine -replace '\s+', ' '
    if ($c.Length -gt 160) { $c = $c.Substring(0, 160) + '...' }
    "process $($P.Id) ($($P.Name)): $c"
}

# Before a round: another round still running stops it; watchers and
# helpers left by earlier rounds are stopped; anything else that has the
# runs folder open is listed. Returns the lines to show, and throws when a
# round is running.
function Clear-RoundLeftovers {
    param([Parameter(Mandatory)][string]$RunsRoot)
    $l = Find-RoundLeftovers -RunsRoot $RunsRoot
    if ($l.Rounds.Count) { throw "another round is still running: $((@($l.Rounds | ForEach-Object { Format-HostProcess $_ })) -join '; ')" }
    $out = @()
    foreach ($p in @($l.Watchers) + @($l.Helpers)) {
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        $out += "Stopped a leftover of an earlier round: $(Format-HostProcess $p)"
    }
    foreach ($p in $l.Others) { $out += "NOTE: still open on the runs folder, not the kit's, so left running: $(Format-HostProcess $p)" }
    return $out
}

# After a round: watchers get GraceSeconds to see the end and stop by
# themselves; then they and any helper still running are stopped.
function Stop-RoundWatchers {
    param([Parameter(Mandatory)][string]$RunsRoot, [int]$GraceSeconds = 20)
    $until = (Get-Date).AddSeconds($GraceSeconds)
    do {
        $l = Find-RoundLeftovers -RunsRoot $RunsRoot
        if (-not $l.Watchers.Count) { break }
        Start-Sleep -Seconds 1
    } while ((Get-Date) -lt $until)
    $out = @()
    foreach ($p in @($l.Watchers) + @($l.Helpers)) {
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        $out += "Stopped at the end of the round: $(Format-HostProcess $p)"
    }
    return $out
}
