# Whose turn it is in a round, and the time sheet after it, for vm-run.ps1
# and test-round-helpers.ps1 (DECISIONS.md D-106). Files on the host only:
# nothing here touches the test machine or a cloud.

# ---------------------------------------------------------------- turns

# The two slow parts of a round with both kinds of drives run on one kind
# per round and take turns: the large files (checks 12 and 16) and the
# desktop checks. The first round has them on different kinds.
$script:FirstTurns = [ordered]@{ LargeFiles = 'WholeCloud'; Desktop = 'Folder' }
$script:PartNames = @{ LargeFiles = 'the large files (12, 16)'; Desktop = 'the desktop checks' }

function Get-ModeName([string]$Mode) { if ($Mode -eq 'WholeCloud') { 'whole clouds' } else { 'one-folder drives' } }

# On which kind of drives each part runs next: <RunsRoot>\turns.json. A
# file that is not there or cannot be read starts from the beginning.
function Read-RoundTurns([string]$RunsRoot) {
    $t = [ordered]@{}
    foreach ($k in $script:FirstTurns.Keys) { $t[$k] = $script:FirstTurns[$k] }
    try {
        $j = [IO.File]::ReadAllText((Join-Path $RunsRoot 'turns.json')) | ConvertFrom-Json
        foreach ($k in $script:FirstTurns.Keys) { if (@('WholeCloud', 'Folder') -ccontains "$($j.$k)") { $t[$k] = "$($j.$k)" } }
    } catch { }
    return $t
}

# After a round: a part's turn passes on only when it ran to its end on the
# kind of drives whose turn it was. $Ran: per part, the kinds it did that on.
function Update-RoundTurns([string]$RunsRoot, $Turns, [hashtable]$Ran) {
    $next = [ordered]@{}
    foreach ($k in $script:FirstTurns.Keys) {
        $next[$k] = if (@($Ran[$k]) -contains $Turns[$k]) { if ($Turns[$k] -eq 'WholeCloud') { 'Folder' } else { 'WholeCloud' } } else { $Turns[$k] }
    }
    [IO.File]::WriteAllText((Join-Path $RunsRoot 'turns.json'), ($next | ConvertTo-Json))
    return $next
}

# -------------------------------------------------------------- reports

# One report.txt of the kit: its results, each with the reason of a failure.
function Read-Report([string]$Path) {
    $rows = @(); $last = $null
    foreach ($l in [IO.File]::ReadAllLines($Path)) {
        if ($l -match '^(PASS|FAIL|INCONCLUSIVE|SKIP|N/A)\s+(\S+)\s+(.*?)\s+(\d+[.,]\d)s\s+(.*)$') {
            $last = @{ Status = $Matches[1]; Id = $Matches[2]; Drive = $Matches[3].Trim(); Title = $Matches[5]; Reason = ''; Seconds = [double]::Parse($Matches[4].Replace(',', '.'), [Globalization.CultureInfo]::InvariantCulture) }
            $rows += $last
        } elseif ($l -match '^(PASS|FAIL)\s+(.*)$' -and $l -notmatch '^(PASS|FAIL)ED') {
            # The scripts that write no drive and no time.
            $last = @{ Status = $Matches[1]; Id = ''; Drive = ''; Title = $Matches[2].Trim(); Reason = ''; Seconds = $null }
            $rows += $last
        } elseif ($last -and -not $last.Reason -and $l -match '^\s+(WHY: |DID NOT HAPPEN: )?(\S.*)$' -and $last.Status -ne 'PASS') {
            $last.Reason = $Matches[2]
        } elseif ($l -notmatch '^\s') { $last = $null }
    }
    return $rows
}

function Get-RunReports([string]$RunDir) {
    @(Get-ChildItem -LiteralPath $RunDir -Directory | Where-Object { $_.Name -ne 'kit' } | ForEach-Object { Join-Path $_.FullName 'report.txt' } | Where-Object { Test-Path -LiteralPath $_ } | Sort-Object)
}

# "retest" for ...\arborclone-retest-20261225-012845\report.txt.
function Get-ReportKind([string]$Path) { (Split-Path (Split-Path $Path -Parent) -Leaf) -replace '-\d{8}-\d{6}$', '' -replace '^(arborclone|synclone)-', '' }

# The kind of drives a report is about; '' for one that is about neither.
function Get-ReportMode([string]$Kind, [object[]]$Rows) {
    if (@('retest', 'desktop-checks') -notcontains $Kind) { return '' }
    if (@($Rows | Where-Object { $_.Drive -like '*_synclone-test*' }).Count) { return 'Folder' }
    return 'WholeCloud'
}

# On which kinds of drives each part ran to its end: a result, passed or
# failed, of every check that belongs to it. A part that broke off, timed
# out or showed nothing has not had its turn.
function Get-PartsRun([string]$RunDir) {
    $ran = @{ LargeFiles = @(); Desktop = @() }
    foreach ($f in @(Get-RunReports $RunDir)) {
        $kind = Get-ReportKind $f
        $rows = @(Read-Report $f)
        $mode = Get-ReportMode $kind $rows
        $ended = @($rows | Where-Object { $_.Status -eq 'PASS' -or $_.Status -eq 'FAIL' })
        if ($kind -eq 'retest') {
            # Check 0 is there once for every drive of the round.
            $drives = @($rows | Where-Object { $_.Id -eq '0' } | ForEach-Object { $_.Drive })
            $left = @(foreach ($d in $drives) { foreach ($id in '12', '16') { if (-not @($ended | Where-Object { $_.Id -eq $id -and $_.Drive -eq $d }).Count) { "$id $d" } } })
            if ($drives.Count -and -not $left.Count) { $ran.LargeFiles += $mode }
        } elseif ($kind -eq 'desktop-checks') {
            # D8 is the last one.
            $broke = @($rows | Where-Object { $_.Title -like 'The desktop checks could not run*' }).Count
            if (-not $broke -and @($ended | Where-Object { $_.Id -eq 'D1' }).Count -and @($ended | Where-Object { $_.Id -eq 'D8' }).Count) { $ran.Desktop += $mode }
        }
    }
    return $ran
}

# ----------------------------------------------------------- time sheet

# From run.txt: how long each step took, and how much longer each check
# made the round: the time from the result before it to its own. The
# seconds the kit writes are no measure of that: the clouds are checked side
# by side, and some checks wait in the background while others run. (To
# about 5 s: the round reads the machine's lines that often.)
function Read-RunTimes([string]$RunLog) {
    $steps = New-Object System.Collections.ArrayList; $checks = @{}
    $open = $null; $before = 0; $first = $null; $last = $null; $day = 0
    foreach ($l in [IO.File]::ReadAllLines($RunLog)) {
        if ($l -notmatch '^(\d\d):(\d\d):(\d\d)  (.*)$') { continue }
        $at = $day + 3600 * [int]$Matches[1] + 60 * [int]$Matches[2] + [int]$Matches[3]; $text = $Matches[4]
        # Past midnight (a clock set back by a second or two is not that).
        if ($null -ne $last -and $at -lt $last - 43200) { $day += 86400; $at += 86400 }
        if ($null -eq $first) { $first = $at }
        $last = $at
        if ($text -match '^== (.*)$') {
            $title = $Matches[1]
            if ($null -ne $open -and $title.StartsWith("$($open.Title): ")) { [void]$steps.Add(@{ Title = $open.Title; Seconds = $at - $open.At }); $open = $null }
            else { $open = @{ Title = $title; At = $at }; $before = $at }
        } elseif ($null -ne $open -and $text -match '^\s+(?:\[?\d\d:\d\d:\d\d\]?\s+)?((?:PASS|FAIL|INCONCLUSIVE|SKIP|N/A)\s+(\S+)\s.*)$') {
            $id = $Matches[2]
            # A number, or a script that numbers nothing: "Tray panel check".
            if ($Matches[1] -cnotmatch '\s\d+[.,]\ds\s' -and $id -cnotmatch '^[A-Z]\d+[a-z]?$') { $id = $open.Title.ToLowerInvariant() -replace '\s+', '-' }
            $mode = if ($open.Title -like '*(whole-cloud drives)*') { 'WholeCloud' } elseif ($open.Title -like '*(one-folder drives*') { 'Folder' } else { 'Other' }
            if (-not $checks.ContainsKey($id)) { $checks[$id] = @{ WholeCloud = 0; Folder = 0; Other = 0 } }
            $checks[$id][$mode] += $at - $before
            $before = $at
        }
    }
    return @{ Steps = @($steps); Checks = $checks; Total = $(if ($null -ne $first) { $last - $first } else { 0 }) }
}

# The check a result belongs to: its number, or the script's name for the
# scripts that number nothing.
function Get-CheckOf($Row, [string]$Kind) {
    if ($Row.Id -and $Row.Id -ne '-') { return $Row.Id }
    if ($Row.Title -cmatch '^([A-Z]\d+[a-z]?)\s') { return $Matches[1] }
    return $Kind
}

# Per check, the newest round of <RunsRoot> up to $Until in which it failed.
function Get-LastFailures([string]$RunsRoot, [string]$Until) {
    $seen = @{}
    foreach ($d in @(Get-ChildItem -LiteralPath $RunsRoot -Directory | Where-Object { $_.Name -match '^\d{8}-\d{6}$' -and $_.Name -le $Until } | Sort-Object Name)) {
        foreach ($f in @(Get-RunReports $d.FullName)) {
            $kind = Get-ReportKind $f
            foreach ($r in @(Read-Report $f)) { if ($r.Status -eq 'FAIL') { $seen[(Get-CheckOf $r $kind)] = $d.Name } }
        }
    }
    return $seen
}

# caught.csv: what a check's failure in a round turned out to be. Cause:
# program (a real fault in Arborclone), kit, cloud or unknown. A run is
# named by its folder, or by its day alone when it has none.
function Read-Caught([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return @() }
    return @(Import-Csv -LiteralPath $Path -Encoding UTF8)
}

function Format-RunDay([string]$Run) { if ($Run -match '^(\d{4})(\d\d)(\d\d)') { "$($Matches[1])-$($Matches[2])-$($Matches[3])" } else { $Run } }

# The sheet's rows: one per check, longest first.
function Get-TimeSheetRows([string]$RunDir, [string]$RunsRoot, [string]$CaughtPath) {
    $run = Split-Path $RunDir -Leaf
    $times = Read-RunTimes (Join-Path $RunDir 'run.txt')
    $failures = Get-LastFailures $RunsRoot $run
    $caught = @(Read-Caught $CaughtPath)
    $sheet = [ordered]@{}
    foreach ($f in @(Get-RunReports $RunDir)) {
        $kind = Get-ReportKind $f
        foreach ($r in @(Read-Report $f)) {
            $id = Get-CheckOf $r $kind
            if (-not $sheet.Contains($id)) {
                $title = if ($id -eq $kind) { '(all of this script''s checks)' } else { $r.Title -creplace '^[A-Z]\d+[a-z]?\s+', '' }
                $sheet[$id] = @{ Check = $id; Title = $title; Statuses = @() }
            }
            $sheet[$id].Statuses += $r.Status
        }
    }
    foreach ($x in $sheet.Values) {
        $m = $times.Checks[$x.Check]
        foreach ($k in 'WholeCloud', 'Folder', 'Other') { $x[$k] = if ($m) { $m[$k] } else { 0 } }
        $x.Total = $x.WholeCloud + $x.Folder + $x.Other
        $st = $x.Statuses
        $x.Result = if ($st -contains 'FAIL') { "$(@($st | Where-Object { $_ -eq 'FAIL' }).Count) failed" } elseif ($st -contains 'INCONCLUSIVE') { 'showed nothing' } elseif ($st -contains 'PASS') { 'passed' } else { 'not run' }
        $mine = @($caught | Where-Object { $_.check -ceq $x.Check })
        $x.LastFailed = $failures[$x.Check]
        # The list knows of rounds whose files are gone.
        foreach ($c in $mine) { if ("$($c.run)" -gt "$($x.LastFailed)" -and "$($c.run)" -le $run) { $x.LastFailed = $c.run } }
        $x.Cause = ''
        if ($x.LastFailed) {
            $why = @($mine | Where-Object { $_.run -eq $x.LastFailed }) | Select-Object -First 1
            $x.Cause = if ($why) { "$($why.cause)" } else { 'not recorded' }
        }
        $real = @($mine | Where-Object { $_.cause -eq 'program' } | Sort-Object { $_.run }) | Select-Object -Last 1
        $x.LastCaught = if ($real) { $real.run } else { $null }
        $x.Caught = if ($real) { "$($real.what)" } else { '' }
    }
    return @($sheet.Values | Sort-Object @{ Expression = { $_.Total }; Descending = $true }, @{ Expression = { $_.Check } })
}

function Format-Minutes([double]$Seconds) { if ($Seconds -le 0) { '-' } else { ($Seconds / 60).ToString('0.0', [Globalization.CultureInfo]::InvariantCulture) } }

function Format-TimeSheet([string]$RunDir, [object[]]$Rows, [string[]]$TurnLines) {
    $times = Read-RunTimes (Join-Path $RunDir 'run.txt')
    $out = New-Object System.Collections.ArrayList
    [void]$out.Add("TIME SHEET  round $(Split-Path $RunDir -Leaf): $(Format-Minutes $times.Total) minutes in all, $(Format-Minutes (($Rows | ForEach-Object { $_.Total } | Measure-Object -Sum).Sum)) of them in checks")
    foreach ($l in $TurnLines) { [void]$out.Add($l) }
    [void]$out.Add('')
    [void]$out.Add('Minutes by which each check made the round longer, longest first. Checks done together (1a to 1d, 2a to 2f) share')
    [void]$out.Add('their time: most of it is at the first to end. "Last failed" is any failure in a saved round, with its cause;')
    [void]$out.Add('"last caught" is the last real fault in Arborclone (scripts/retest/caught.csv: add a line when a failure is explained).')
    [void]$out.Add('')
    [void]$out.Add(('{0,-16} {1,7} {2,7} {3,7} {4,7}  {5,-15} {6,-26} {7}' -f 'Check', 'whole', 'folder', 'other', 'total', 'this round', 'last failed', 'last caught'))
    foreach ($r in $Rows) {
        $failed = if ($r.LastFailed) { "$(Format-RunDay $r.LastFailed) ($($r.Cause))" } else { 'never' }
        $real = if ($r.LastCaught) { "$(Format-RunDay $r.LastCaught): $($r.Caught)" } else { 'nothing recorded' }
        [void]$out.Add(('{0,-16} {1,7} {2,7} {3,7} {4,7}  {5,-15} {6,-26} {7}' -f $r.Check, (Format-Minutes $r.WholeCloud), (Format-Minutes $r.Folder), (Format-Minutes $r.Other), (Format-Minutes $r.Total), $r.Result, $failed, $real))
        [void]$out.Add("                   $($r.Title)")
    }
    [void]$out.Add('')
    [void]$out.Add('Minutes per step of the round, longest first (its checks are in these too):')
    foreach ($s in @($times.Steps | Sort-Object @{ Expression = { $_.Seconds }; Descending = $true })) { [void]$out.Add(('{0,7}  {1}' -f (Format-Minutes $s.Seconds), $s.Title)) }
    return @($out)
}
