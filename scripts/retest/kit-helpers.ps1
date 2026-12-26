# Small pieces of retest.ps1 that test-round-helpers.ps1 checks on their
# own (run by CI on Windows), with no machine and no cloud.

# The service's count of its requests to one cloud, added up over its
# restarts, where it begins again from nothing. $Total: the sum so far
# ($null: this is the first look, from which the run counts); $Last: what the
# service said then; $Now: what it says now ($null: it has asked nothing
# yet). Any count lower than the last one means it began anew.
function Add-CallCount($Total, $Last, $Now) {
    $n = @{ calls = [int64]$Now.calls; told_to_slow_down = [int64]$Now.told_to_slow_down; refused = [int64]$Now.refused }
    if ($null -eq $Last) { return @{ Total = @{ calls = [int64]0; told_to_slow_down = [int64]0; refused = [int64]0 }; Last = $n; Restarted = $false } }
    $anew = $n.calls -lt $Last.calls -or $n.told_to_slow_down -lt $Last.told_to_slow_down -or $n.refused -lt $Last.refused
    $sum = @{}
    foreach ($k in 'calls', 'told_to_slow_down', 'refused') { $sum[$k] = [int64]$Total[$k] + $n[$k] - $(if ($anew) { 0 } else { [int64]$Last[$k] }) }
    return @{ Total = $sum; Last = $n; Restarted = $anew }
}

# The ID of the entry named $Name in `rclone lsjson` output ($Out: its
# lines, or one string). Windows PowerShell 5.1's ConvertFrom-Json passes
# a JSON array on as one object, so it is unrolled here first (round
# 20261221-144158: every root folder's ID came back joined).
function Get-ListedId($Out, [string]$Name) {
    $list = ((@($Out) -join "`n") | ConvertFrom-Json)
    $hit = @($list | ForEach-Object { $_ } | Where-Object { "$($_.Name)" -ceq $Name }) | Select-Object -First 1
    if ($hit) { return "$($hit.ID)" }
    return ''
}

# Check 15: what rclone's listing says about the ID of the folder $Name.
# Status 'ID' (and the ID), 'N/A' or 'FAIL' (and why). Only the kit's own
# local drives (-Local) may have a folder without an ID, because a folder
# on a disk has none: the check is then not applicable, never passed. For
# a real cloud a missing ID fails, and so does a folder that is not
# listed, in either mode.
function Get-FolderIdAnswer($Out, [string]$Name, [bool]$LocalMode) {
    $id = Get-ListedId $Out $Name
    if ($id) { return @{ Status = 'ID'; Id = $id; Why = '' } }
    $listed = @(((@($Out) -join "`n") | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object { "$($_.Name)" -ceq $Name }).Count -gt 0
    if (-not $listed) { return @{ Status = 'FAIL'; Id = ''; Why = "$Name is not in the listing" } }
    if ($LocalMode) { return @{ Status = 'N/A'; Id = ''; Why = "a local test folder has no ID ($Name in the listing), so there is no address to compare" } }
    return @{ Status = 'FAIL'; Id = ''; Why = "no ID for $Name in the listing" }
}

# Check 14: the names of files and folders in rclone's own log lines
# (`<object>: Copied (new) to: <object>` and the like), each one without
# its folders: also of files the run has renamed or deleted since.
function Get-RcloneLogNames([string[]]$Lines) {
    $names = @{}
    foreach ($l in $Lines) {
        if ($l -notmatch '^\d{4}/\d\d/\d\d \d\d:\d\d:\d\d [A-Z]+\s*: (.+)$') { continue }
        $rest = $Matches[1]
        $said = 'Copied \(|Moved \(|Multi-thread Copied|Deleted$|Making directory$|Removing |Failed to |error listing|corrupted on transfer|Need to transfer|size = |renamed to: '
        if ($rest -cnotmatch "^(?<what>.+?): (?<how>$said)") { continue }
        $found = @($Matches['what'])
        if ($rest -cmatch '(?:Copied|Moved) \([^)]*\) to: (.+)$' -or $rest -cmatch ': renamed to: (.+)$') { $found += $Matches[1] }
        foreach ($f in $found) { foreach ($n in ($f -split '[\\/]')) { if ($n) { $names[$n] = $true } } }
    }
    return , @($names.Keys | Sort-Object)
}

# Check 14: every place in the report's files ($Texts: file name to text)
# where one of $Look (Label, Text, and Name for a name the kit made) is
# found, one line per thing and file: the count and each line number. The
# text itself is never told. For a name the kit made, the summary's own
# field it is part of is told too ("trash_auto_empty_days"), when it is one.
function Find-InReport([hashtable]$Texts, $Look) {
    $found = @()
    foreach ($l in $Look) {
        foreach ($k in @($Texts.Keys | Sort-Object)) {
            # The report's own codes do not count: f.txt is not in f-85b9cf.txt.
            $text = [regex]::Replace($Texts[$k], '(?<![A-Za-z0-9])f-[0-9a-f]{6}(?![A-Za-z0-9])', '~~~~~~~~')
            $at = New-Object System.Collections.ArrayList
            $line = 1; $from = 0
            $i = $text.IndexOf($l.Text, [StringComparison]::OrdinalIgnoreCase)
            while ($i -ge 0) {
                for ($n = $text.IndexOf([char]10, $from, $i - $from); $n -ge 0; $n = $text.IndexOf([char]10, $from, $i - $from)) { $line++; $from = $n + 1 }
                $where = "line $line"
                if ($l.Name -and $k -like '*.json') {
                    $a = $i; while ($a -gt 0 -and "$($text[$a - 1])" -match '[A-Za-z_]') { $a-- }
                    $b = $i + $l.Text.Length; while ($b -lt $text.Length -and "$($text[$b])" -match '[A-Za-z_]') { $b++ }
                    if ($a -gt 0 -and $text[$a - 1] -eq '"' -and $text.Substring($b) -match '\A"\s*:') { $where += " (the field ""$($text.Substring($a, $b - $a))"")" }
                }
                [void]$at.Add($where)
                $i = $text.IndexOf($l.Text, $i + $l.Text.Length, [StringComparison]::OrdinalIgnoreCase)
            }
            if ($at.Count) { $found += "$($l.Label) is in $k, $($at.Count) place(s): $($at -join ', ')" }
        }
    }
    return , $found
}

# Check 14: the rclone files whose sign-ins are looked for in the report:
# Arborclone's own, and the person's (in the test machine, the tester's).
# -Local runs on a person's own PC too, so there their file is never
# opened: the run's own throwaway file ($RunConfig) takes its place.
function Get-ReportSecretFiles([bool]$LocalMode, [string]$StateDir, [string]$RunConfig, [string]$AppData) {
    $ours = Join-Path $StateDir 'rclone.conf'
    if (-not $LocalMode) { return @($ours, (Join-Path $AppData 'rclone\rclone.conf')) }
    if (-not $RunConfig) { throw 'a -Local run without its own rclone file' }
    return @($ours, $RunConfig)
}

# Check 18: the switch first (off by default is a fault, and nothing is
# asked), then the answer of $Ask. Only a build for users asks GitHub: a
# developer build under -Local says it does not, in exactly these words,
# and the check is then not applicable, never passed. That answer from an
# installed copy or a real round, and any other error, is thrown on.
$script:NoUpdateCheckHere = 'update.check: checking for a new version is not part of this build'
function Get-UpdateAnswer($SwitchOn, [scriptblock]$Ask, [bool]$LocalMode, [bool]$InstalledCopy) {
    if ($SwitchOn -isnot [bool] -or -not $SwitchOn) { throw 'the new-version switch is not on by default' }
    try { return @{ Status = 'ANSWER'; Reply = (& $Ask); Why = '' } }
    catch {
        if ($LocalMode -and -not $InstalledCopy -and "$($_.Exception.Message)" -ceq $script:NoUpdateCheckHere) {
            return @{ Status = 'N/A'; Reply = $null; Why = 'a developer build does not ask GitHub; the switch is on by default' }
        }
        throw
    }
}

# ---------------------------------------------------------------------
# Check 11 on a drive whose sign-in is a copy of the tester's own (D-090,
# D-092): Remove takes the copy out, and the check brings it in again.

# Why the kit must not call drive.bring_in with these names, or $null. Only
# sign-ins this run removed, as copies of the tester's, and one at a time
# (it makes a drive of the whole cloud for a moment).
function Get-BringInRefusal {
    param([string[]]$Names, $Removed)
    $n = @($Names | Where-Object { $_ })
    if ($n.Count -ne 1) { return 'the kit brings in one sign-in at a time' }
    if (-not @($Removed | Where-Object { $_.Remote -ceq $n[0] -and $_.Copy }).Count) { return "the kit brings in only a sign-in this run removed (asked: $($n[0]))" }
    return $null
}

# Why the kit must not disconnect a drive with these parameters, or $null.
# It never signs out, and forgets only the whole-cloud drive that bringing
# the sign-in in has just made.
# Why the kit may not move the Arborclone folder there, or nothing: only
# to the places check 19 made its own, never one a person chose.
function Get-MoveRefusal($Params, $Places) {
    $to = "$($Params['path'])".TrimEnd('\')
    if (-not $to) { return 'the kit moves the Arborclone folder only to a place it names' }
    if (@($Places | Where-Object { $_ -and "$_".TrimEnd('\') -eq $to }).Count) { return $null }
    return "the kit does not move the Arborclone folder to $to"
}

# What differs between two lists of "name|...": lines that went and came.
function Compare-Lines([string[]]$Before, [string[]]$After, [int]$Max = 8) {
    $d = @(Compare-Object @($Before | Where-Object { $_ }) @($After | Where-Object { $_ }) -CaseSensitive | ForEach-Object { "$(if ($_.SideIndicator -eq '<=') { 'before:' } else { 'after:' }) $($_.InputObject)" })
    if ($d.Count -gt $Max) { return @($d | Select-Object -First $Max) + "and $($d.Count - $Max) more" }
    return $d
}

function Get-DisconnectRefusal {
    param($Params, $Brought)
    if ($Params['sign_out']) { return 'the kit never signs out' }
    if ($Params['forget'] -and @($Brought) -notcontains [int64]$Params['drive_id']) { return 'the kit forgets only the whole-cloud drive it has just brought in' }
    return $null
}

# What tells whether a file was touched: its SHA-256, size and time. The
# content is never shown.
function Get-FileStamp([string]$Path) {
    if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return $null }
    $i = Get-Item -LiteralPath $Path -Force
    return "$((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash)|$($i.Length)|$($i.LastWriteTimeUtc.Ticks)"
}

# Whether an rclone settings file has a sign-in of this name. Reads the
# section names only.
function Test-SignInNamed([string]$Path, [string]$Name) {
    return [bool]@(Select-String -LiteralPath $Path -Pattern '^\s*\[(.+)\]\s*$' | Where-Object { $_.Matches[0].Groups[1].Value -ceq $Name }).Count
}

# Empty Trash on a run's own entries, and wait for as long as Arborclone is
# still at it. A folder deleted here reaches the Trash only once the steps
# before it are done, and that takes longer on a slower cloud: a fixed wait
# of 8 seconds ended before the entry was there, and the kit then removed
# the cloud folder itself (round 20261222-131720, on Drime and OneDrive).
# So steps still open, entries still listed and things put back all count
# as work; quiet starts only when there is none of it.
#   -Trash   the run's entries now        -Ops    its open steps now
#   -Empty   empties the entries given    -Again  removes what was put back
#            here (it changed meanwhile); returns whether there was anything
# Returns Done, Why (when not Done), Entries, FirstSec (until the first
# entry was in the Trash), EmptySec (from each Empty Trash until its entries
# were gone) and Rounds.
function Wait-TrashEmptied {
    param(
        [scriptblock]$Trash, [scriptblock]$Ops, [scriptblock]$Empty, [scriptblock]$Again = { $false },
        [double]$LimitSec = 900, [double]$QuietSec = 8,
        [scriptblock]$Now = { (Get-Date).ToUniversalTime() }, [scriptblock]$Pause = { Start-Sleep -Milliseconds 700 }
    )
    $start = & $Now
    $quiet = $start
    $r = [pscustomobject]@{ Done = $false; Why = ''; Entries = 0; FirstSec = $null; EmptySec = 0.0; Rounds = 0 }
    $asked = $null; $seen = @{}; $tries = @{}; $said = ''
    while ($true) {
        $t = & $Now
        $own = @(& $Trash); $open = @(& $Ops)
        if ($own.Count -and $null -eq $r.FirstSec) { $r.FirstSec = ($t - $start).TotalSeconds }
        if ($asked -and -not $own.Count -and -not $open.Count) { $r.EmptySec += ($t - $asked).TotalSeconds; $asked = $null }
        if ($own.Count -and -not $open.Count) {
            $stuck = @($own | Where-Object { $tries["$($_.id)"] -ge 5 })
            if ($stuck.Count) { $r.Why = "$($stuck.Count) of its entries are still in the Trash after Empty Trash was asked 5 times$(if ($said) { ": $said" })"; return $r }
            foreach ($e in $own) { $seen["$($e.id)"] = $true; $tries["$($e.id)"] = 1 + [int]$tries["$($e.id)"] }
            $r.Entries = $seen.Count
            $r.Rounds++
            if (-not $asked) { $asked = $t }
            # Its answer can take longer than the kit waits for one: what
            # counts is what the Trash and the steps say afterwards.
            try { [void](& $Empty $own) } catch { $said = "$($_.Exception.Message)" }
            $quiet = & $Now
        }
        elseif ($own.Count -or $open.Count) { $quiet = $t }
        elseif (& $Again) { $quiet = & $Now }
        elseif (($t - $quiet).TotalSeconds -ge $QuietSec) { $r.Done = $true; return $r }
        if (((& $Now) - $start).TotalSeconds -ge $LimitSec) {
            $r.Why = "still not done after $([int]$LimitSec) s: $($own.Count) entries in the Trash, $($open.Count) steps open$(if ($said) { "; $said" })"
            return $r
        }
        & $Pause
    }
}
