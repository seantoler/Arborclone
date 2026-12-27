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
        [pscustomobject]@{ Id = [int]$_.ProcessId; Parent = [int]$_.ParentProcessId; Name = "$($_.Name)"; CommandLine = "$($_.CommandLine)"; Started = $_.CreationDate }
    })
}

# Whether the process a round.json names is still that round. Windows gives
# the number of a process that has ended to another program (on 24 Dec a
# round of the day before had the number of a graphics service), so the process
# must be there since before the round wrote its file. A file without the
# time (rounds before D-082's last change): by its command line.
function Test-RoundProcess($Info, [object[]]$All) {
    if (-not $Info -or -not $Info.pid) { return $false }
    if ($All) { $p = $All | Where-Object { $_.Id -eq [int]$Info.pid } | Select-Object -First 1 }
    else { $p = Get-CimInstance Win32_Process -Filter "ProcessId=$([int]$Info.pid)" -ErrorAction SilentlyContinue | ForEach-Object { [pscustomobject]@{ CommandLine = "$($_.CommandLine)"; Started = $_.CreationDate } } }
    if (-not $p) { return $false }
    if (-not $Info.started) { return $p.CommandLine -match 'vm-run\.ps1' }
    $at = if ($Info.started -is [datetime]) { $Info.started } else { [datetime]::Parse("$($Info.started)", [Globalization.CultureInfo]::InvariantCulture, 'RoundtripKind') }
    return [bool]($p.Started -and $p.Started.ToUniversalTime() -le $at.ToUniversalTime().AddSeconds(1))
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
            try { $info = Get-Content -LiteralPath $j -Raw | ConvertFrom-Json; $id = [int]$info.pid } catch { continue }
            $p = $byId[$id]
            if ($p -and (Test-RoundProcess $info @($p)) -and $seen.Add($id)) { $r.Rounds += $p }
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

# Free memory before a round (D-084). A round needs the test machine's
# memory (Hyper-V takes all of it when the machine starts) plus a margin
# for this PC's own programs during the round. A machine already running
# has its memory taken already, so only the margin is needed then.
$script:RoundMemoryMarginGB = 5
function Get-RoundMemoryNeed([double]$MachineGB, [bool]$MachineRunning, [double]$MarginGB = $script:RoundMemoryMarginGB) {
    if ($MachineRunning) { return [double]$MarginGB }
    return [double]($MachineGB + $MarginGB)
}

# This PC's free memory now, in GB.
function Get-HostFreeGB { (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB }

# Waits until GetFreeGB reports at least NeedGB. Says nothing when there is
# enough at once; otherwise says how much is free and needed, again every
# SayEveryMinutes while it waits, and once more when it starts. With
# MaxWaitMinutes above 0 it gives up after that long. Returns Ok and the
# last reading.
function Wait-RoundMemory {
    param([double]$NeedGB, [scriptblock]$GetFreeGB = { Get-HostFreeGB }, [scriptblock]$Say = { param($t) Write-Host $t },
        [double]$PollSeconds = 30, [double]$MaxWaitMinutes = 0, [double]$SayEveryMinutes = 5)
    $clock = [Diagnostics.Stopwatch]::StartNew(); $waited = $false; $lastSaid = $null
    while ($true) {
        $free = [double](& $GetFreeGB)
        if ($free -ge $NeedGB) {
            if ($waited) { & $Say ("{0:N1} GB free now (the round needs {1:N1} GB): starting after {2:N0} min" -f $free, $NeedGB, $clock.Elapsed.TotalMinutes) }
            return [pscustomobject]@{ Ok = $true; FreeGB = $free }
        }
        if ($MaxWaitMinutes -gt 0 -and $clock.Elapsed.TotalMinutes -ge $MaxWaitMinutes) {
            & $Say ("Not started: {0:N1} GB free, the round needs {1:N1} GB, and {2:N0} min of waiting have passed" -f $free, $NeedGB, $clock.Elapsed.TotalMinutes)
            return [pscustomobject]@{ Ok = $false; FreeGB = $free }
        }
        if (-not $waited -or $lastSaid.Elapsed.TotalMinutes -ge $SayEveryMinutes) {
            & $Say ("Waiting for memory: {0:N1} GB free on this PC, the round needs {1:N1} GB; checking again every {2:N0} s (close programs to free some)" -f $free, $NeedGB, $PollSeconds)
            $lastSaid = [Diagnostics.Stopwatch]::StartNew(); $waited = $true
        }
        if ($PollSeconds -gt 0) { Start-Sleep -Milliseconds ([int]($PollSeconds * 1000)) }
    }
}

# The last line of a round's summary, and whether the round failed. A Drime
# trial (D-110) has only its exit code to say so ('' when it never ran): a
# look that stopped leaves no report of the kit.
function Get-RoundResult([bool]$Stopped, [bool]$AnyFail, [bool]$CloudCheckOnly, [int]$Reports, [bool]$DrimeTrial, [string]$TrialExit) {
    $trialBad = $DrimeTrial -and $TrialExit -ne '0'
    $text = if ($Stopped) { 'THE RUN STOPPED EARLY' } elseif ($trialBad) { 'FAILED: the Drime trial failed, stopped or did not run' } elseif ($AnyFail) { 'FAILED' } elseif ($CloudCheckOnly) { 'PASSED (only the way to the clouds was looked at)' } elseif (-not $Reports) { 'NOTHING WAS CHECKED' } else { 'PASSED' }
    return @{ Text = $text; Failed = $Stopped -or $AnyFail -or $trialBad }
}

# What the trial's public reports say came out, for the summary.
function Get-TrialSummaryLines([string]$OutDir) {
    foreach ($p in 'look', 'checks') {
        $f = Join-Path $OutDir "drime-trial-public\$p\drime-trial.txt"
        $l = if (Test-Path -LiteralPath $f) { @([IO.File]::ReadAllLines($f) | Where-Object { $_ -match '^RESULT: ' })[0] }
        "Drime trial, ${p}: $(if ($l) { $l -replace '^RESULT: ', '' } else { 'no public report' })"
    }
}

# The Drime trial on GitHub (D-110) uses the same Drime account, and a round
# would see its folder. Ask: { } returns the statuses of the trial's latest
# runs. Waits while one is not over, at most MaxWaitMinutes (the trial's jobs
# end by themselves long before), and then throws. When GitHub can't be asked
# the round goes on, and says so.
function Wait-DrimeTrialOver {
    param([scriptblock]$Ask, [scriptblock]$Say = { param($t) Write-Host $t }, [double]$PollSeconds = 120, [double]$MaxWaitMinutes = 180)
    $clock = [Diagnostics.Stopwatch]::StartNew(); $waited = $false; $tries = 0
    while ($true) {
        try { $open = @(& $Ask | Where-Object { $_ -and $_ -ne 'completed' }); $tries = 0 }
        catch {
            $tries++
            if ($tries -ge 3) { & $Say "NOTE: GitHub could not be asked whether a Drime trial is running ($($_.Exception.Message)); going on"; return }
            if ($PollSeconds -gt 0) { Start-Sleep -Seconds 5 }
            continue
        }
        if (-not $open.Count) { if ($waited) { & $Say 'The Drime trial on GitHub is over: starting' }; return }
        if ($clock.Elapsed.TotalMinutes -ge $MaxWaitMinutes) { throw "a Drime trial is still running or waiting on GitHub after $([int]$clock.Elapsed.TotalMinutes) min; it uses the same Drime account" }
        if (-not $waited) { & $Say 'A Drime trial is running or waiting on GitHub, on the same Drime account: waiting until it is over'; $waited = $true }
        if ($PollSeconds -gt 0) { Start-Sleep -Milliseconds ([int]($PollSeconds * 1000)) }
    }
}

# The statuses of the trial's latest runs, from GitHub's public list; none
# when the workflow is not on main (GitHub answers 404).
function Get-DrimeTrialStatuses {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    try { $a = Invoke-RestMethod -Uri 'https://api.github.com/repos/seantoler/Arborclone/actions/workflows/drime-trial.yml/runs?per_page=20' -Headers @{ Accept = 'application/vnd.github+json' } -TimeoutSec 30 }
    catch { if ($_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 404) { return @() }; throw }
    return @($a.workflow_runs | ForEach-Object { "$($_.status)" })
}

# The test machine's way to the clouds after a snapshot was restored
# (D-109). A snapshot comes back with the network address it had, and
# Windows gives the machine's network other addresses when this PC restarts.
# rclone's kinds, and the services' names for people.
$script:RoundClouds = [ordered]@{ drive = 'Google Drive'; onedrive = 'OneDrive'; drime = 'Drime' }

# Asks for a new address (NewAddress, which returns a line to show), then
# looks at the clouds (Look: per sign-in its Kind, whether it was Reached,
# and Why not). When one of the three was not reached, or nothing was said
# about it, both once more; then it throws, naming the cloud. Nothing else
# has been done in the machine by then.
function Confirm-CloudsReached {
    param([Parameter(Mandatory)][scriptblock]$NewAddress, [Parameter(Mandatory)][scriptblock]$Look, [scriptblock]$Say = { param($t) Write-Host $t })
    foreach ($try in 1, 2) {
        try { & $Say "$(& $NewAddress)" } catch { & $Say "No new network address: $($_.Exception.Message)" }
        $seen = @(); $noLook = 'no sign-in for it in this snapshot'
        try { $seen = @(& $Look) } catch { $noLook = $_.Exception.Message }
        $missing = [ordered]@{}
        foreach ($k in $script:RoundClouds.Keys) {
            $of = @($seen | Where-Object { $_.Kind -eq $k })
            $bad = @($of | Where-Object { $_.Reached -ne $true })
            if (-not $of.Count) { $missing[$script:RoundClouds[$k]] = $noLook } elseif ($bad.Count) { $missing[$script:RoundClouds[$k]] = "$($bad[0].Why)" }
        }
        if (-not $missing.Count) { & $Say "The machine reaches $(@($script:RoundClouds.Values) -join ', ')$(if ($try -gt 1) { ', on the second try' })."; return }
        foreach ($c in $missing.Keys) { & $Say "Not reached: $c ($($missing[$c]))" }
        if ($try -eq 1) { & $Say 'Trying once more with a new network address' }
    }
    throw "the test machine can't reach $(@($missing.Keys) -join ', '), also after a second new network address. Nothing was installed or checked."
}
