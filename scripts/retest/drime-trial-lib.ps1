# The parts of the Drime trial (drime-trial.ps1, DECISIONS.md D-110) that can
# be checked without a cloud: which checks must run, what Drime's answers
# mean, which paths may be written, what the public may see, and the check
# that looks through it. Dot-sourced by drime-trial.ps1 and by
# test-round-helpers.ps1, which runs all of it with stand-ins.
#
# What a cloud or the web is asked goes through script blocks ($T.Web,
# $T.Rclone, $T.Runs, $T.FixTop), so the stand-ins take their place.

$script:TrialApi = 'https://app.drime.cloud/api/v1'
$script:TrialTop = '_synclone-test'
$script:TrialMark = 'synclone-throwaway-account.txt'
# The sign-in under two names: "look" sees the whole account and is only
# ever read; "trial" is fixed to the ID of _synclone-test.
$script:TrialLookRemote = 'drime-look'
$script:TrialRemote = 'drime-trial'
# github-<run number>-<try>. Run number 0 is the test machine's.
$script:TrialRunPattern = '^github-\d{1,9}-\d{1,9}$'
$script:TrialRoundPattern = '^_retest-'
# The two forms the kit gives such a folder. They stand in its scripts, so a
# name of this form may be shown; of any other only that there is one.
$script:TrialKitRound = '\A_retest-(manual|\d{8}-\d{6})\z'

# ---------------------------------------------------------------------
# Which checks must run and pass. "all": the result for all drives together.

$script:TrialExpected = @(
    '0', '1a', '1b', '1c', '1d', '2a', '2b', '2c', '2d', '2e', '2f', '2g all', '3a', '3b', '4', '5', '6a', '7a', '7b',
    '8b', '8c', '8d', '10a', '10b', '13', '14 all', '15', '17 all', '18 all',
    '19d all', '19d', '19e all', '19e', '19f all', '19f', '19g', '9a', '9b all', '9c'
)
# Checks the kit has a result for on GitHub that are not part of the trial.
$script:TrialNotPart = [ordered]@{
    '6b' = 'needs Drime to move a file''s time by itself'
    '8a' = 'needs a second drive'
    '11' = 'takes the sign-in out and brings it back; only in the test machine'
    '12' = 'the 4 GB file; only in the test machine'
    '16' = 'runs during the 4 GB file; only in the test machine'
    '19a to 19c' = 'need a second disk'
    '20' = 'needs the drive check 11 brings in; only in the test machine and with -Local'
}

function Get-TrialKey([string]$Id, [string]$Drive) { if ($Drive -like '(*') { "$Id all" } else { $Id } }

# What came out of it: one row per expected check, and the whole. Green only
# when every expected check ran and passed. A check that showed nothing, was
# left out or never came is "not complete", by name; it is never a pass.
# $Results: objects with id, drive, status, seconds, title, reason.
function Get-TrialOutcome {
    param([object[]]$Results, [string[]]$Expected = $script:TrialExpected)
    $rows = New-Object System.Collections.ArrayList
    $missing = @()
    foreach ($e in $Expected) {
        $of = @($Results | Where-Object { $_ -and (Get-TrialKey "$($_.id)" "$($_.drive)") -ceq $e })
        $status = 'DID NOT RUN'; $one = $null
        if ($of.Count) {
            $one = @(@($of | Where-Object { $_.status -eq 'FAIL' }) + @($of | Where-Object { $_.status -ne 'FAIL' -and $_.status -ne 'PASS' }) + $of)[0]
            $status = switch ("$($one.status)") { 'PASS' { 'PASS' } 'FAIL' { 'FAIL' } 'INCONCLUSIVE' { 'SHOWED NOTHING' } default { 'NOT RUN' } }
        }
        [void]$rows.Add([pscustomobject]@{ Key = $e; Id = ($e -replace ' all$', ''); All = $e -like '* all'; Status = $status; Result = $one })
        if ($status -ne 'PASS' -and $status -ne 'FAIL') { $missing += "$($e -replace ' all$', '')" }
    }
    # A failure of anything else counts too (the kit itself, a check of no list).
    $known = @($Expected)
    $other = @($Results | Where-Object { $_ -and $_.status -eq 'FAIL' -and $known -cnotcontains (Get-TrialKey "$($_.id)" "$($_.drive)") })
    $failed = @($rows | Where-Object { $_.Status -eq 'FAIL' })
    $missing = @($missing | Select-Object -Unique)
    [pscustomobject]@{
        Rows = @($rows); Other = $other; Missing = $missing
        Passed = @($rows | Where-Object { $_.Status -eq 'PASS' }).Count; Failed = $failed.Count + $other.Count; Expected = @($Expected).Count
        Green = -not $failed.Count -and -not $other.Count -and -not $missing.Count -and @($rows).Count -gt 0
    }
}

function Get-TrialResultLine($O) {
    $n = "$($O.Passed) of $($O.Expected) expected checks passed"
    if ($O.Green) { return "PASSED: $n" }
    $not = if ($O.Missing.Count) { "not complete, no result from: $($O.Missing -join ', ')" } else { '' }
    if ($O.Failed) { return "FAILED: $n, $($O.Failed) failed$(if ($not) { "; $not" })" }
    return "NOT COMPLETE: $n; no result from: $($O.Missing -join ', '). Not counted as passed."
}

# ---------------------------------------------------------------------
# What an answer means. Drime is behind Cloudflare, which answers with a web
# page of its own when it turns a visitor away; Drime itself answers in JSON.

# $A: Status (0: no answer at all), Type (content type), Body.
function Get-DrimeAnswer($A) {
    $s = [int]$A.Status
    if ($s -eq 0) { return 'no answer' }
    $page = "$($A.Type)" -match 'html' -or "$($A.Body)" -match '^\s*<'
    if ($s -eq 429) { return 'slow' }
    if ($s -eq 401 -and -not $page) { return 'token' }
    if ($s -eq 403 -and -not $page -and "$($A.Body)" -match 'missing the required scope|restricted API key') { return 'scope' }
    if ($s -eq 403 -or $s -eq 401 -or $page) { return 'turned away' }
    if ($s -ge 200 -and $s -lt 300) { return 'answers' }
    return 'fault'
}

# The same from what rclone says when it fails.
function Get-RcloneAnswer([int]$Code, [string]$Err) {
    if ($Code -eq 0) { return 'answers' }
    if ($Err -match '(?i)\b429\b|too many requests') { return 'slow' }
    if ($Err -match '(?i)missing the required scope|restricted API key') { return 'scope' }
    if ($Err -match '(?i)unauthenticated|\b401\b') { return 'token' }
    if ($Err -match "(?i)\b403\b|<html|<!doctype|invalid character '<'") { return 'turned away' }
    if ($Err -match '(?i)no such host|dial tcp|timeout|deadline exceeded|connection (reset|refused)|\bEOF\b|did not finish') { return 'no answer' }
    return 'fault'
}

# In words. Fixed sentences: nothing of the answer itself is in them.
function Get-AnswerWords([string]$Kind) {
    switch ($Kind) {
        'answers' { 'answers' }
        'slow' { 'told us to slow down (429)' }
        'token' { 'doesn''t accept the token' }
        'scope' { 'the token may not do this' }
        'turned away' { 'turned this machine away' }
        'no answer' { 'could not be reached' }
        'not asked' { 'not asked' }
        default { 'answered with an error of its own' }
    }
}

# Why the trial stops at its start, or nothing.
function Get-StartStop([string]$Kind) {
    switch ($Kind) {
        'answers' { $null }
        'turned away' { 'Drime turned this machine away. No check was run. This is no fault in Arborclone.' }
        'token' { 'Drime doesn''t accept the token. No check was run.' }
        'scope' { 'The token may not do what the trial needs. No check was run.' }
        'no answer' { 'Drime could not be reached. No check was run.' }
        'slow' { 'Drime told this machine to slow down at once. No check was run.' }
        default { 'Drime answered with an error of its own. No check was run.' }
    }
}

# What a probe right after a failed check says about it. $P: Plain, Rclone
# (kinds), PlainMs, RcloneMs; $Base: the probe of the start, for the times.
function Get-FailureWords($P, $Base) {
    if (-not $P) { return 'Failed; whether Drime was answering was not looked at.' }
    foreach ($k in 'turned away', 'token', 'scope', 'no answer', 'slow', 'fault') {
        if ($P.Plain -eq $k) { return "Failed, while Drime $(if ($k -eq 'scope') { 'said the token may not do this' } else { Get-AnswerWords $k })." }
    }
    if ($P.Rclone -ne 'answers') { return "Failed, and rclone by itself failed too right then (Drime $(if ($P.Rclone -eq 'scope') { 'said the token may not do this' } else { Get-AnswerWords $P.Rclone }))." }
    if (Test-ProbeSlow $P $Base) { return 'Failed, while Drime was much slower than at the start.' }
    return 'Failed, and Drime was answering: possibly a fault in Arborclone or the kit. To be repeated in the test machine.'
}

function Test-ProbeSlow($P, $Base) {
    if (-not $P -or -not $Base) { return $false }
    foreach ($m in 'PlainMs', 'RcloneMs') { if ([double]$P.$m -gt 5000 -and [double]$P.$m -gt 5 * [Math]::Max(1, [double]$Base.$m)) { return $true } }
    return $false
}

# ---------------------------------------------------------------------
# What rclone may be asked to do. Every rclone command of the trial goes
# through here first: $null, or why not.

function Test-TrialRunName([string]$Name) { return $Name -cmatch $script:TrialRunPattern }

# $Run: this run's folder. $Over: folders of runs that are over, which may
# be removed whole and nothing else.
function Get-TrialRefusal([string[]]$Arguments, [string]$Run, [string[]]$Over = @()) {
    $verb = "$($Arguments[0])"
    $places = @($Arguments | Select-Object -Skip 1 | Where-Object { "$_" -match '^[A-Za-z0-9_\-]{2,}:' })
    if (@($Arguments | Where-Object { "$_" -match '^--(config|drime-|hard)' }).Count) { return 'the trial gives rclone no other settings' }
    if (@('lsjson', 'mkdir', 'copyto', 'deletefile', 'purge') -cnotcontains $verb) { return "the trial does not call '$verb'" }
    if ($places.Count -ne 1) { return 'the trial names one place in the cloud at a time' }
    $remote, $path = "$($places[0])" -split ':', 2
    if ($path -match '\\' -or $path -match '^/' -or @($path -split '/' | Where-Object { $_ -eq '..' -or $_ -eq '.' }).Count) { return 'not a path inside the folder' }
    if ($remote -ceq $script:TrialLookRemote) {
        if ($verb -ceq 'lsjson' -and @('', $script:TrialTop) -ccontains $path) { return $null }
        return 'the whole account is only looked at, and only its top and the test folder'
    }
    if ($remote -cne $script:TrialRemote) { return 'the trial uses its own sign-in only' }
    if ($verb -ceq 'lsjson') { return $null }
    if (-not (Test-TrialRunName $Run)) { return 'this run has no folder of its own' }
    if ($verb -ceq 'purge') {
        if ((Test-TrialRunName $path) -and ($path -ceq $Run -or @($Over) -ccontains $path)) { return $null }
        return 'only the folder of this run, or of a run that is over, is removed'
    }
    # Reading a file back names the cloud first and this machine second.
    if ($path.StartsWith("$Run/", [StringComparison]::Ordinal) -and $path.Length -gt $Run.Length + 1) { return $null }
    if ($verb -ceq 'mkdir' -and $path -ceq $Run) { return $null }
    return 'only the folder of this run is written to'
}

# $T.Rclone, behind the guard.
function Invoke-TrialRclone($T, [string[]]$Arguments, [int]$TimeoutSec = 120) {
    $no = Get-TrialRefusal $Arguments $T.Run $T.Over
    if ($no) { throw "refused: $no" }
    return (& $T.Rclone $Arguments $TimeoutSec)
}

# A listing: Name, ID, IsDir. Windows PowerShell 5.1 hands a JSON list on as
# one object, so it is unrolled.
function Read-TrialListing([string]$Text) {
    $l = $Text | ConvertFrom-Json
    return @($l | ForEach-Object { $_ } | Where-Object { $_ -and $_.Name } | ForEach-Object { [pscustomobject]@{ Name = "$($_.Name)"; Id = "$($_.ID)"; IsDir = [bool]$_.IsDir } })
}

# ---------------------------------------------------------------------
# Folders of earlier runs.

# Which of the folders $Names may be removed: those of runs that are over.
# $Runs: run number to status, as GitHub gives them. An earlier try of this
# very run is over too. A folder of a run GitHub does not know stays.
# The test machine (run number 0) has one round at a time, so a folder of
# its own that is not this run's was left behind.
function Get-RunsOver([string[]]$Names, [string]$Run, [hashtable]$Runs) {
    if (-not (Test-TrialRunName $Run)) { throw 'this run has no name' }
    $null, $n, $try = $Run -split '-'
    $over = @()
    foreach ($x in $Names) {
        if (-not (Test-TrialRunName $x) -or $x -ceq $Run) { continue }
        $null, $xn, $xt = $x -split '-'
        if ([int]$xn -eq [int]$n) { if ([int]$n -eq 0 -or [int]$xt -lt [int]$try) { $over += $x } }
        elseif ([int]$xn -ne 0 -and "$($Runs["$([int]$xn)"])" -ceq 'completed') { $over += $x }
    }
    return $over
}

function Remove-TrialFolders($T, [string[]]$Names) {
    $gone = 0
    foreach ($n in $Names) {
        $r = Invoke-TrialRclone $T @('purge', "$($script:TrialRemote):$n") 300
        # 3: it was not there any more.
        if ($r.Code -eq 0 -or $r.Code -eq 3) { $gone++ }
    }
    return $gone
}

# ---------------------------------------------------------------------
# Folders that rounds of the test machine left.

# Which there are, in words the public may read; '' for none.
function Get-RoundFolderWords($Top, $Inside) {
    $w = @(); $other = 0
    foreach ($x in @(@($Top | ForEach-Object { , @($_, 'at the top') }) + @($Inside | ForEach-Object { , @($_, 'in the test folder') }))) {
        if (-not $x[0].IsDir -or $x[0].Name -notmatch $script:TrialRoundPattern) { continue }
        if ($x[0].Name -cmatch $script:TrialKitRound) { $w += "$($x[0].Name) ($($x[1]))" } else { $other++ }
    }
    if ($other) { $w += "$other folder$(if ($other -gt 1) { 's' }) whose name isn't one of the kit's" }
    return $w -join ', '
}

# The files retest.ps1 -PrepareManual puts in _retest-manual, read from its
# own source: name to size (-1: a picture).
function Get-ManualFiles([string]$KitText) {
    $m = @{}
    foreach ($x in [regex]::Matches($KitText, '@\{ Name = ''([^'']+)''; Bytes = \((?:Text (?:"([^"]*)"|''([^'']*)'')|(New-Picture) ''[^'']*''|(New-Picture) "[^"]*")\)')) {
        $m[$x.Groups[1].Value] = if ($x.Groups[4].Success -or $x.Groups[5].Success) { -1 } else { ("$($x.Groups[2].Value)$($x.Groups[3].Value)" -replace '`r', "`r" -replace '`n', "`n").Length }
    }
    return $m
}

# Is this entry (its path below the folder, its size) something the kit makes?
# _retest-manual: the files of -PrepareManual, and what desktop-checks.ps1
# adds (zips of them, names Windows can't hold, a conflict copy). A folder of
# a round: every part of the path stands as a name in the kit's scripts.
# Anything not recognised is not the kit's: better one question too many.
function Test-KitMade([string]$Folder, [string]$Path, [bool]$IsDir, [int64]$Size, [string]$KitText, [hashtable]$Manual) {
    if ($Folder -cne '_retest-manual') {
        foreach ($p in ($Path -split '/')) { if ($KitText -cnotmatch "['""/\\]$([regex]::Escape($p))['""/\\]") { return $false } }
        return $true
    }
    if ($IsDir) { return $false }
    $picture = $Size -gt 1000 -and $Size -lt 10MB
    if ($Manual.ContainsKey($Path)) { if ($Manual[$Path] -lt 0) { return $picture } return $Size -eq $Manual[$Path] }
    if ($Path -cmatch '\Ahome picture (Google Drive|Drime|OneDrive)(_synclone-test)?\.png\z') { return $picture }
    if ($Path -cmatch '\A(zip one|zip two|zip picture|compress to)\.zip\z') { return $Size -lt 10MB }
    if ($Path -cmatch '\A(nul|aux|con|prn|(what|note)[?\uFF1F])\.txt\z') { return $Size -eq 26 }
    if ($Path -cmatch '\Aeditor (same size|conflict) \(conflict[^/]*\)\.txt\z') { return $Size -eq 15 }
    return $false
}

# Why deleting with this sign-in would not go to the cloud's own trash, from
# its entry in rclone's settings; '' when it does (rclone's standard).
function Get-NoTrashReason($Entry) {
    if ($null -eq $Entry) { return 'its sign-in could not be read' }
    if ("$($Entry.hard_delete)" -and "$($Entry.hard_delete)" -ne 'false') { return 'this sign-in deletes for good instead of into the trash' }
    if ("$($Entry.use_trash)" -and "$($Entry.use_trash)" -ne 'true') { return 'this sign-in deletes for good instead of into the trash' }
    return ''
}

# Lists the folders named _retest-... at the top of the account and in
# _synclone-test, with all that is in them. Only when the account is marked,
# every such name is one of the kit's and everything in them is something the
# kit makes, they are deleted, which moves them to Drime's trash; then it is
# looked that they, and nothing else, are gone. Otherwise nothing is deleted.
#   -Ask { param($Arguments, $Sec) }   rclone: Code, Out
#   -ManualOnly   only the folder named exactly _retest-manual, by the same
#                 rules; other names are left to the kit's own clean-up
#   -Service      the cloud's name, for the lines
# The caller makes sure that no round is running. Lines are not for the public.
function Invoke-Leftovers([scriptblock]$Ask, [string]$Remote, [string]$KitText, [switch]$ManualOnly, [string]$Service = 'Drime') {
    $names = if ($ManualOnly) { '\A_retest-manual\z' } else { $script:TrialRoundPattern }
    $R = [pscustomobject]@{ Ok = $false; Deleted = 0; Lines = New-Object System.Collections.ArrayList }
    $say = { param($t) [void]$R.Lines.Add("$t") }
    $list = {
        param($path, [switch]$All)
        $a = & $Ask (@('lsjson', '--no-mimetype') + @(if ($All) { '-R' }) + @("${Remote}:$path")) 180
        if ($a.Code -ne 0) { throw "a listing failed (code $($a.Code))" }
        $t = "$($a.Out)"
        $t.Substring($t.IndexOf('['), $t.LastIndexOf(']') - $t.IndexOf('[') + 1) | ConvertFrom-Json | ForEach-Object { $_ } | Where-Object { $_ -and $_.Path }
    }
    $places = @('', $script:TrialTop)
    $look = {
        foreach ($p in $places) { foreach ($e in @(& $list $p)) { if ($e) { [pscustomobject]@{ Place = $p; Name = "$($e.Name)"; Path = "$(if ($p) { "$p/" })$($e.Name)"; IsDir = [bool]$e.IsDir; Id = "$($e.ID)"; Time = "$($e.ModTime)" } } } }
    }
    try {
        $was = @(& $look)
        if (@($was | Where-Object { -not $_.Place -and -not $_.IsDir -and $_.Name -ceq $script:TrialMark }).Count -ne 1) { & $say 'The account does not have the mark of a throwaway account. Nothing was deleted.'; return $R }
        & $say 'The account has the mark of a throwaway account.'
        $found = @($was | Where-Object { $_.Name -cmatch $names })
        & $say "Named $(if ($ManualOnly) { '_retest-manual' } else { '_retest-...' }): $($found.Count)"
        $bad = 0
        $manual = Get-ManualFiles $KitText
        foreach ($f in $found) {
            & $say ''
            & $say "$(if ($f.Place) { "In $($f.Place)" } else { 'At the top' }): $($f.Name)  ($($f.Time))"
            if (-not $f.IsDir) { & $say '  NOT THE KIT''S: a file, not a folder'; $bad++ }
            elseif ($f.Name -cnotmatch $script:TrialKitRound) { & $say '  NOT THE KIT''S: the name'; $bad++ }
            if (@($found | Where-Object { $_.Path -eq $f.Path }).Count -gt 1) { & $say '  more than one of this name'; $bad++ }
            if (-not $f.IsDir) { continue }
            $in = @(& $list $f.Path -All)
            foreach ($e in $in) {
                $ok = Test-KitMade $f.Name "$($e.Path)" ([bool]$e.IsDir) ([int64]$e.Size) $KitText $manual
                if (-not $ok) { $bad++ }
                & $say ("  {0,-14} {1,10}  {2}  {3}" -f $(if ($ok) { 'the kit''s' } else { 'NOT THE KIT''S' }), $(if ($e.IsDir) { 'folder' } else { "$($e.Size)" }), "$($e.ModTime)", "$($e.Path)")
            }
            & $say "  $($in.Count) in it"
        }
        & $say ''
        if ($bad) { & $say "$bad thing(s) in there are not known as the kit's. Nothing was deleted."; return $R }
        foreach ($f in $found) {
            # Once more at the last moment: only such a folder, nothing above it.
            if ($f.Path -cnotmatch "\A($($script:TrialTop)/)?_retest-(manual|\d{8}-\d{6})\z") { throw 'refused: not a folder of a round' }
            $a = & $Ask @('purge', "${Remote}:$($f.Path)") 300
            if ($a.Code -ne 0) { throw "deleting $($f.Path) failed (code $($a.Code))" }
            $R.Deleted++
            & $say "Moved to $Service's trash: $($f.Path)"
        }
        if ($found.Count) {
            $now = @(& $look)
            $as = { param($l) @($l | ForEach-Object { "$($_.Id) $($_.Path)" } | Sort-Object) -join "`n" }
            if (@($now | Where-Object { $_.Name -cmatch $names }).Count) { throw 'such a folder is still there' }
            if ((& $as $now) -cne (& $as @($was | Where-Object { $_.Name -cnotmatch $names }))) { throw 'something else changed at the top or in the test folder meanwhile' }
            & $say 'Looked again: they are gone, everything else at the top and in the test folder is as before.'
            & $say "$Service's trash was not emptied."
        }
        $R.Ok = $true
    } catch { & $say "STOPPED: $($_.Exception.Message). Deleted before that: $($R.Deleted)." }
    return $R
}

# ---------------------------------------------------------------------
# Copies of the token on this machine.

# The files that hold it: anywhere below $Places, and in $Temp itself.
function Find-TokenFiles([string]$Token, [string[]]$Places, [string]$Temp) {
    if (-not $Token) { return }
    $files = @($Places | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | ForEach-Object { Get-ChildItem -LiteralPath $_ -Recurse -File -Force -ErrorAction SilentlyContinue })
    if ($Temp) { $files += @(Get-ChildItem -LiteralPath $Temp -File -Force -ErrorAction SilentlyContinue) }
    foreach ($f in $files) {
        if ($f.Length -gt 200MB) { continue }
        try {
            $s = [IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite, Delete')
            try { $b = New-Object byte[] $s.Length; $n = 0; while ($n -lt $b.Length) { $m = $s.Read($b, $n, $b.Length - $n); if ($m -le 0) { break }; $n += $m } } finally { $s.Dispose() }
            if ([Text.Encoding]::GetEncoding(28591).GetString($b).IndexOf($Token, [StringComparison]::Ordinal) -ge 0) { $f.FullName }
        } catch { }
    }
}

# The last line about the token's copies. $Looked: the look at what held it
# before had run; only after that is any copy made.
function Get-CopiesWords([string]$Token, [bool]$Looked) {
    if (-not $Token) { return 'There was no token, so no copy of it was made.' }
    if (-not $Looked) { return 'This part stopped before it made any copy of the token.' }
    return 'Every copy of the token that this part made on this machine is deleted; looked for, none left.'
}

# At the end: those files are deleted, but for the ones that held it $Before
# the trial began: they are not the trial's. How many were deleted.
function Remove-TokenFiles([string]$Token, [string[]]$Places, [string]$Temp, [string[]]$Before = @()) {
    $left = @(Find-TokenFiles $Token $Places $Temp | Select-Object -Unique | Where-Object { $Before -notcontains $_ })
    foreach ($f in $left) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
    return $left.Count
}

# ---------------------------------------------------------------------
# The look: may the trial run here, and does Drime answer? Nothing is
# written before the account is known to be the throwaway one and the
# sign-in is fixed to _synclone-test.
#   $T.Web    { param($Path) }              one plain request; Status, Type, Body, Ms
#   $T.Rclone { param($Arguments, $Sec) }   Code, Out, Err, Ms
#   $T.Wait   { param($Sec) }               before the first request is made again
#   $T.FixTop { param($Id) }                the sign-in fixed to that folder
#   $T.Runs   { }                           GitHub's runs: number to status
#   $T.Know   { param($Secrets) }           told what is private, once known
# Returns Stop (why the trial ends here, or $null), Lines, Base (the first
# probe) and Secrets.
$script:TrialFirstTries = 3
function Invoke-TrialLook($T, [switch]$CleanUp) {
    $L = [pscustomobject]@{ Stop = $null; Lines = New-Object System.Collections.ArrayList; Base = $null; Secrets = $null; Wrote = $false }
    # Only this first request, and only when nothing answered at all, is
    # made again: a minute later, and once more. Whatever Drime does say, a
    # refusal, a bad token or a 429, counts at once.
    $tries = 0
    do {
        if ($tries) { & $T.Wait 60 }
        $tries++
        $a = & $T.Web 'users/me'
        $kind = Get-DrimeAnswer $a
    } while ($kind -eq 'no answer' -and $tries -lt $script:TrialFirstTries)
    [void]$L.Lines.Add("A plain request: Drime $(Get-AnswerWords $kind) (tries: $tries of up to $($script:TrialFirstTries))")
    if ($kind -ne 'answers') { $L.Stop = Get-StartStop $kind; return $L }
    # Who this is, for the privacy check. Not known: nothing is written and
    # nothing is uploaded.
    $user = $null
    try { $user = ($a.Body | ConvertFrom-Json).user } catch { }
    $has = if ($user) { @($user.PSObject.Properties | ForEach-Object Name) } else { @() }
    $fields = @('id', 'email', 'display_name', 'first_name', 'last_name' | Where-Object { $has -ccontains $_ })
    if ($fields.Count -ne 5 -or "$($user.id)" -notmatch '^\d+$' -or "$($user.email)" -notmatch '^[^@\s]+@[^@\s]+$') {
        $L.Stop = 'Drime did not name the account''s email address, names and number, which the privacy check needs. Nothing was written and nothing is uploaded.'
        return $L
    }
    $L.Secrets = New-TrialSecrets -Token $T.Token -User $user -Ordinary $T.Ordinary
    & $T.Know $L.Secrets
    if (-not $CleanUp) {
        # Arborclone asks for the account's name at the same address (D-115),
        # and by now it has answered with an email address.
        [void]$L.Lines.Add("The address Arborclone asks for the account's name (users/me): answers")
    }
    # The whole account: read, twice, and never again.
    $r = Invoke-TrialRclone $T @('lsjson', '--no-mimetype', '--no-modtime', "$($script:TrialLookRemote):")
    $kind = Get-RcloneAnswer $r.Code $r.Err
    [void]$L.Lines.Add("rclone by itself: Drime $(Get-AnswerWords $kind)")
    if ($kind -ne 'answers') { $L.Stop = Get-StartStop $kind; return $L }
    $top = @(Read-TrialListing $r.Out)
    if (-not @($top | Where-Object { -not $_.IsDir -and $_.Name -ceq $script:TrialMark }).Count) {
        $L.Stop = 'This account isn''t marked as made for testing. Nothing was written.'; return $L
    }
    [void]$L.Lines.Add('The account is marked as made for testing')
    $home1 = @($top | Where-Object { $_.IsDir -and $_.Name -ceq $script:TrialTop })
    if ($home1.Count -ne 1 -or $home1[0].Id -notmatch '^\d+$') { $L.Stop = 'The test folder was not found in this account. Nothing was written.'; return $L }
    $id = $home1[0].Id
    Add-TrialSecretFolder $L.Secrets $id
    & $T.Know $L.Secrets
    $r = Invoke-TrialRclone $T @('lsjson', '--no-mimetype', '--no-modtime', "$($script:TrialLookRemote):$($script:TrialTop)")
    if ($r.Code -ne 0) { $L.Stop = Get-StartStop (Get-RcloneAnswer $r.Code $r.Err); return $L }
    $before = @(Read-TrialListing $r.Out)
    # From here on that folder is the top of the cloud. Shown, not taken for
    # granted: what is at the top now is what was in the folder, by ID.
    & $T.FixTop $id
    $r = Invoke-TrialRclone $T @('lsjson', '--no-mimetype', '--no-modtime', "$($script:TrialRemote):")
    if ($r.Code -ne 0) { $L.Stop = Get-StartStop (Get-RcloneAnswer $r.Code $r.Err); return $L }
    $now = @(Read-TrialListing $r.Out)
    $as = { param($x) (@($x | ForEach-Object { "$($_.Id) $($_.Name)" } | Sort-Object) -join "`n") }
    if ((& $as $before) -cne (& $as $now) -or @($now | Where-Object { $_.Name -ceq $script:TrialMark -or $_.Name -ceq $script:TrialTop }).Count) {
        $L.Stop = 'The sign-in could not be fixed to the test folder. Nothing was written.'; return $L
    }
    [void]$L.Lines.Add('The sign-in is fixed to the test folder: nothing above it can be seen')
    foreach ($x in $now) { if (Test-TrialRunName $x.Name) { Add-TrialSecretFolder $L.Secrets $x.Id } }
    $rounds = Get-RoundFolderWords $top $now
    if ($rounds -and -not $CleanUp) { $L.Stop = "A round of the test machine has its folder in this account now, or left it there: $rounds. Nothing was written."; return $L }
    # What runs before this one left.
    $runs = @{}; $names = @($now | Where-Object { $_.IsDir -and (Test-TrialRunName $_.Name) } | ForEach-Object Name)
    if (@($names | Where-Object { $_ -cne $T.Run }).Count) { try { $runs = & $T.Runs } catch { $runs = @{} } }
    $T.Over = @(Get-RunsOver $names $T.Run $runs)
    $stay = @($names | Where-Object { $_ -cne $T.Run -and $T.Over -cnotcontains $_ })
    if ($T.Over.Count) {
        $L.Wrote = $true
        [void]$L.Lines.Add("Folders of runs that are over: $($T.Over.Count) found, $(Remove-TrialFolders $T $T.Over) deleted")
    }
    if ($stay.Count) { [void]$L.Lines.Add("Folders of runs that may not be over, left alone: $($stay.Count)") }
    if ($CleanUp) { return $L }
    $L.Wrote = $true
    $m = Invoke-TrialRclone $T @('mkdir', "$($script:TrialRemote):$($T.Run)")
    if ($m.Code -ne 0) { $L.Stop = Get-StartStop (Get-RcloneAnswer $m.Code $m.Err); return $L }
    $L.Base = Invoke-TrialProbe $T -Model
    [void]$L.Lines.Add("rclone wrote, read back and deleted a small file: $(if ($L.Base.Rclone -eq 'answers') { 'yes' } else { "no, Drime $(Get-AnswerWords $L.Base.Rclone)" })")
    [void]$L.Lines.Add("The address Arborclone asks for a file's content name (file-entries): $(Get-AnswerWords $L.Base.Model)")
    if ($L.Base.Rclone -ne 'answers') { $L.Stop = Get-StartStop $L.Base.Rclone }
    return $L
}

# The first two of the three ways to ask: a plain request, and rclone alone
# writing, reading and deleting one small file in this run's folder, beside
# the folder the drive shows.
function Invoke-TrialProbe($T, [switch]$Model) {
    $a = & $T.Web 'users/me'
    $p = [pscustomobject]@{ Plain = (Get-DrimeAnswer $a); PlainMs = [int]$a.Ms; Rclone = 'answers'; RcloneMs = 0; Model = 'not asked' }
    $T.Probes = 1 + [int]$T.Probes
    $rel = "$($script:TrialRemote):$($T.Run)/look/$($T.Probes).txt"
    $body = "Arborclone's Drime trial, look $($T.Probes)"
    $up = Join-Path $T.Dir "look-up-$($T.Probes).txt"; $down = Join-Path $T.Dir "look-down-$($T.Probes).txt"
    [IO.File]::WriteAllText($up, $body)
    try {
        foreach ($c in @(@('copyto', $up, $rel), @('copyto', $rel, $down), @('deletefile', $rel))) {
            if ($c[0] -eq 'deletefile' -and $Model) {
                $r = Invoke-TrialRclone $T @('lsjson', '--no-mimetype', '--no-modtime', "$($script:TrialRemote):$($T.Run)/look")
                $f = if ($r.Code -eq 0) { @(Read-TrialListing $r.Out | Where-Object { $_.Name -ceq "$($T.Probes).txt" })[0] }
                if ($f -and $f.Id -match '^\d+$') { $p.Model = Get-DrimeAnswer (& $T.Web "file-entries/$($f.Id)/model") }
            }
            $r = Invoke-TrialRclone $T $c
            $p.RcloneMs += [int]$r.Ms
            if ($r.Code -ne 0) { $p.Rclone = Get-RcloneAnswer $r.Code $r.Err; break }
        }
        if ($p.Rclone -eq 'answers' -and (-not (Test-Path -LiteralPath $down) -or [IO.File]::ReadAllText($down) -cne $body)) { $p.Rclone = 'fault' }
    } finally { Remove-Item -LiteralPath $up, $down -Force -ErrorAction SilentlyContinue }
    return $p
}

# ---------------------------------------------------------------------
# The clean-up of the last job: this run's folder (every try of it) and
# those of runs that are over, then a look that they are gone.
function Invoke-TrialCleanUp($T) {
    $L = Invoke-TrialLook $T -CleanUp
    if ($L.Stop) { return $L }
    $list = {
        $r = Invoke-TrialRclone $T @('lsjson', '--no-mimetype', '--no-modtime', "$($script:TrialRemote):")
        if ($r.Code -ne 0) { return $null }
        , @(Read-TrialListing $r.Out | Where-Object { $_.IsDir -and (Test-TrialRunName $_.Name) } | ForEach-Object Name)
    }
    $was = & $list
    if ($null -eq $was) { $L.Stop = 'The test folder could not be listed, so whether this run''s folder is gone isn''t known.'; return $L }
    if ($was -ccontains $T.Run) { [void](Remove-TrialFolders $T @($T.Run)) }
    $now = & $list
    if ($null -eq $now) { $L.Stop = 'The test folder could not be listed, so whether this run''s folder is gone isn''t known.' }
    elseif ($now -ccontains $T.Run) { $L.Stop = 'This run''s folder is STILL in the cloud. The next run tries again.' }
    else { [void]$L.Lines.Add("This run's folder: $(if ($was -ccontains $T.Run) { 'deleted' } else { 'there was none' }); looked again, it is not in the cloud") }
    $left = @($T.Over | Where-Object { $now -ccontains $_ })
    if ($left.Count -and -not $L.Stop) { $L.Stop = "$($left.Count) folder(s) of runs that are over could not be deleted." }
    return $L
}

# ---------------------------------------------------------------------
# What the public may see: only words that stand in the kit's own script,
# which is public. Everything else becomes [...]: names, paths, IDs, and
# whatever a service or Windows says in words of its own.

$script:TrialTrim = [char[]]@([char]34, [char]39, [char]40, [char]41, [char]91, [char]93, [char]123, [char]125, [char]44, [char]59, [char]58, [char]46, [char]33, [char]63)

function Get-TrialWords([string[]]$Paths) {
    $set = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    foreach ($p in $Paths) {
        foreach ($w in ([IO.File]::ReadAllText($p) -split '\s+')) {
            $c = $w.Trim($script:TrialTrim)
            if ($c -match '^[\x21-\x7e]{1,40}$' -and $c -notmatch '[@\\$%]') { [void]$set.Add($c) }
        }
    }
    return , $set
}

function ConvertTo-PublicText([string]$Text, $Words, [int]$Max = 500) {
    $out = New-Object System.Collections.ArrayList
    $long = 0
    foreach ($w in ($Text -split '\s+')) {
        if (-not $w) { continue }
        $c = $w.Trim($script:TrialTrim)
        # Numbers up to three digits: seconds, counts, exit codes. Longer
        # ones could be an ID.
        $ok = $w -match '^[\x21-\x7e]+$' -and (-not $c -or $Words.Contains($c) -or $c -match '^\d{1,3}([.,]\d{1,2})?$')
        $x = if ($ok) { $w } else { '[...]' }
        if ($x -eq '[...]' -and $out.Count -and $out[$out.Count - 1] -eq '[...]') { continue }
        $long += $x.Length + 1
        if ($long -gt $Max) { [void]$out.Add('(cut)'); break }
        [void]$out.Add($x)
    }
    return ($out -join ' ')
}

# A value with a fixed shape (a version, a commit), or [...].
function Get-Shaped([string]$Value, [string]$Pattern) { if ($Value -cmatch "\A(?:$Pattern)\z") { return $Value } return '[...]' }

# One finished check, for the log and the report.
function Format-TrialRow([string]$Status, [string]$Id, [bool]$All, [double]$Seconds, [string]$Title, $Words) {
    return ("{0,-14} {1,-4} {2,5:0} s  {3}{4}" -f $Status, (Get-Shaped $Id '\d{1,2}[a-g]?|-'), $Seconds, (ConvertTo-PublicText $Title $Words 200), $(if ($All) { ' (all drives)' } else { '' }))
}

# The public report, written new. $R: When, Commit, Choice, Checksum,
# Versions (Arborclone, rclone, Windows), Machine, Look (lines, the trial's
# own sentences), Stop, Outcome, Probes (key to words), Calls, End (the last
# probe), Extra (sentences). The last line is true only when the check below
# says so; without that nothing is uploaded.
function New-TrialReport($R, $Words, [int]$Planted, [int]$Ordinary) {
    $o = New-Object System.Collections.ArrayList
    $add = { param($t) [void]$o.Add("$t") }
    & $add "Arborclone's Drime trial: $(if ($R.Choice -eq 'Look') { 'look only' } else { 'look and run the checks' })"
    & $add ''
    $result = if ($R.Stop) { "STOPPED: $($R.Stop)" } elseif ($R.Choice -eq 'Look') { 'PASSED: Drime answers this machine' } elseif ($R.Outcome) { Get-TrialResultLine $R.Outcome } else { 'NOT COMPLETE: no check has a result' }
    & $add "RESULT: $result"
    if ($R.Privacy) { & $add $R.Privacy }
    & $add ''
    & $add "Started: $(Get-Shaped $R.When '\d{4}-\d\d-\d\d \d\d:\d\d UTC')"
    & $add "Where: $(if ($R.Machine -eq 'GitHub') { "GitHub's Windows machine" } else { 'the test machine' })"
    & $add "Commit: $(Get-Shaped $R.Commit '[0-9a-f]{12}|[0-9a-f]{40}')"
    & $add "Windows: $(Get-Shaped $R.Windows '\d+(\.\d+){1,3}')"
    & $add "rclone: $(Get-Shaped $R.Rclone 'v?\d+(\.\d+){1,3}')"
    if ($R.Choice -ne 'Look') {
        & $add "Arborclone: $(if (-not $R.Installed) { 'not installed' } elseif (-not $R.Arborclone) { 'not known' } else { Get-Shaped $R.Arborclone '\d+(\.\d+){1,3}(-[a-z]{1,6}(\.\d{1,3})?)?' })"
        & $add "The installer's SHA-256: $(if ($R.Installed) { Get-Shaped $R.Checksum '[0-9a-f]{64}' } else { 'not installed' })"
    }
    & $add ''
    & $add 'Does Drime answer?'
    foreach ($l in @($R.Look)) { & $add "- $l" }
    if ($R.End) { & $add "- At the end: a plain request: Drime $(Get-AnswerWords $R.End.Plain); rclone by itself: Drime $(Get-AnswerWords $R.End.Rclone)" }
    if ($R.Outcome) {
        & $add ''
        & $add 'The checks:'
        foreach ($x in $R.Outcome.Rows) {
            if (-not $x.Result) { & $add ("{0,-14} {1,-4}" -f 'DID NOT RUN', $x.Id); continue }
            & $add (Format-TrialRow $x.Status $x.Id $x.All ([double]$x.Result.seconds) "$($x.Result.title)" $Words)
            if ($x.Status -ne 'PASS') {
                if ($x.Result.reason) { & $add "               why: $(ConvertTo-PublicText "$($x.Result.reason)" $Words)" }
                if ($x.Status -eq 'FAIL') { & $add "               $(if ($R.Probes[$x.Key]) { $R.Probes[$x.Key] } else { Get-FailureWords $null $null })" }
            }
        }
        foreach ($x in $R.Outcome.Other) {
            & $add (Format-TrialRow 'FAIL' "$($x.id)" $true ([double]$x.seconds) "$($x.title)" $Words)
            & $add "               why: $(ConvertTo-PublicText "$($x.reason)" $Words)"
        }
        & $add ''
        & $add "Not part of the trial: $(@($script:TrialNotPart.Keys | ForEach-Object { "$_ ($($script:TrialNotPart[$_]))" }) -join '; ')"
        & $add ''
        if ($R.Calls) {
            $n = @('arborclone', 'kit', 'slowed', 'refused', 'kit_slowed' | ForEach-Object { [int64]$R.Calls.$_ })
            & $add "Requests to Drime: Arborclone at least $($n[0]), the kit $($n[1]). Told to slow down: Arborclone $($n[2]) times, the kit $($n[4]) times. Refused: $($n[3])."
            & $add 'Counted is what goes through rclone. Arborclone''s own question for the account''s name (check 11) is not in these numbers, and neither is a refusal of it.'
        } else { & $add 'Requests to Drime: not counted, the kit did not get that far.' }
    }
    foreach ($l in @($R.Extra)) { if ($l) { & $add $l } }
    & $add ''
    & $add '[...] stands for words that aren''t in the kit''s own script: they aren''t shown, whatever they were.'
    & $add "Privacy check: $Planted of $Planted planted examples found; 0 in this report.$(if ($Ordinary) { " Not looked for by itself: $Ordinary name(s) of the account that are ordinary words of the kit." })"
    return (@($o) -join "`r`n") + "`r`n"
}

# ---------------------------------------------------------------------
# The privacy check: what is private, in every form it could show.

function Get-Encoded([string]$Text) {
    $out = @()
    foreach ($e in (New-Object Text.UTF8Encoding $false), (New-Object Text.UnicodeEncoding $false, $false)) {
        $b = $e.GetBytes($Text)
        $out += -join @($b | ForEach-Object { $_.ToString('x2') })
        # base64 looks different by where the text begins in it: all three.
        foreach ($pad in 0, 1, 2) {
            $c = New-Object byte[] ($b.Length + $pad)
            [Array]::Copy($b, 0, $c, $pad, $b.Length)
            $s = [Convert]::ToBase64String($c).TrimEnd('=')
            # The first characters hold the padding's bits, the last ones what follows.
            $cut = @(0, 2, 3)[$pad]
            if ($s.Length - $cut -gt 9) { $m = $s.Substring($cut, $s.Length - $cut - 1); $out += $m; $out += $m.Replace('+', '-').Replace('/', '_') }
        }
    }
    $out += [Uri]::EscapeDataString($Text)
    $r = $Text.ToCharArray(); [Array]::Reverse($r); $out += -join $r
    return @($out | Where-Object { $_ -cne $Text } | Select-Object -Unique)
}

# $Ordinary: the public scripts' own words. One of the account's names that
# is such a word ("test") would be found in every report; it is not looked
# for by itself, and the report says that there is one. Whole names are
# looked for always.
function New-TrialSecrets([string]$Token, $User, $Ordinary) {
    if ("$Token".Length -lt 16) { throw 'the token is too short to be one' }
    $s = [pscustomobject]@{ Token = $Token; Email = "$($User.email)".Trim(); Number = "$($User.id)"; Names = @(); Folders = New-Object System.Collections.ArrayList; Ordinary = 0 }
    $first = "$($User.first_name)".Trim(); $last = "$($User.last_name)".Trim(); $shown = "$($User.display_name)".Trim()
    $names = @("$first $last".Trim(), "$last $first".Trim(), $shown, $first, $last) + @($shown -split '\s+')
    foreach ($n in @($names | Where-Object { $_ } | Select-Object -Unique)) {
        if ($n -notmatch '\s' -and $Ordinary -and @($n, $n.ToLowerInvariant() | Where-Object { $Ordinary.Contains($_) }).Count) { $s.Ordinary++; continue }
        $s.Names += $n
    }
    return $s
}

function Add-TrialSecretFolder($Secrets, [string]$Id) { if ($Id -and -not $Secrets.Folders.Contains($Id)) { [void]$Secrets.Folders.Add($Id) } }

# Kind to the texts looked for. Whole: only where no letter or digit is next to it.
function Get-TrialNeedles($S) {
    $k = [ordered]@{}
    $t = $S.Token
    $k['the token'] = @{ Texts = @($t) }
    $k['the start of the token'] = @{ Texts = @($t.Substring(0, [Math]::Min(16, $t.Length))) }
    # Every stretch of 10 characters, and each piece between signs.
    $parts = @(for ($i = 0; $i + 10 -le $t.Length; $i++) { $t.Substring($i, 10) }) + @($t -split '[^A-Za-z0-9]+' | Where-Object { $_.Length -ge 5 })
    $k['a part of the token'] = @{ Texts = $parts }
    $k['an encoded form of the token'] = @{ Texts = @(Get-Encoded $t) }
    if ($S.Email) {
        $k['the email address'] = @{ Texts = @($S.Email, $S.Email.Replace('@', '%40')) + @(Get-Encoded $S.Email) }
        $k['the email address before the @'] = @{ Texts = @($S.Email.Substring(0, $S.Email.IndexOf('@'))); Whole = $S.Email.IndexOf('@') -lt 5 }
    }
    if ($S.Names.Count) { $k['a name of the account'] = @{ Texts = @($S.Names); Whole = $true } }
    if ($S.Number) { $k['the number of the account'] = @{ Texts = @($S.Number); Whole = $true } }
    # Drime also writes an ID as base64 of "<ID>|".
    if ($S.Folders.Count) { $k['the ID of a folder'] = @{ Texts = @($S.Folders | ForEach-Object { $_; $b = [Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes("$_")).TrimEnd('='); $b.Substring(0, $b.Length - 1) }) } }
    return $k
}

# Which kinds of private things are in a text. Never the thing itself.
# $Allowed: the commit and the installer's checksum.
function Find-Private([string]$Text, $Secrets, [string[]]$Allowed = @()) {
    $found = @()
    if ($Secrets) {
        $n = Get-TrialNeedles $Secrets
        foreach ($kind in $n.Keys) {
            foreach ($x in $n[$kind].Texts) {
                if (-not $x) { continue }
                $hit = if ($n[$kind].Whole) { $Text -match "(?i)(?<![A-Za-z0-9])$([regex]::Escape($x))(?![A-Za-z0-9])" } else { $Text.IndexOf($x, [StringComparison]::OrdinalIgnoreCase) -ge 0 }
                if ($hit) { $found += $kind; break }
            }
        }
    }
    if ($Text.IndexOf('@') -ge 0) { $found += 'something with an @' }
    foreach ($m in [regex]::Matches($Text, '[A-Za-z0-9]{9,}')) {
        $v = $m.Value
        if (@($Allowed) -ccontains $v) { continue }
        if ($v -match '^\d+$' -or $v.Length -ge 25 -or ($v.Length -ge 16 -and $v -match '\d')) { $found += 'a long run of letters or digits'; break }
    }
    if ($Text -match '[^\x20-\x7e\r\n]') { $found += 'something that is not plain text' }
    return $found
}

# A made-up account, and one example of each kind to plant.
function New-TrialPlants {
    $s = New-TrialSecrets '48213|Zq7mXw2LkR9vBt4HsNc6PyGd1JfUa8Ee' ([pscustomobject]@{ id = 7718231; email = 'planted.person9@example.invalid'; display_name = 'Quillon Vexley'; first_name = 'Quillon'; last_name = 'Vexley' }) $null
    Add-TrialSecretFolder $s '1399000417'
    $p = [ordered]@{
        'the token' = $s.Token
        'the start of the token' = $s.Token.Substring(0, 16)
        'a part of the token' = $s.Token.Substring(20, 12)
        'an encoded form of the token' = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes("Bearer $($s.Token)"))
        'the email address' = $s.Email
        'the email address before the @' = 'planted.person9'
        'a name of the account' = 'vexley'
        'the number of the account' = '7718231'
        'the ID of a folder' = '1399000417'
        'something with an @' = 'x@y'
        'a long run of letters or digits' = 'k3f9a0c2d4e6b8a1f7'
        'something that is not plain text' = "caf$([char]0xE9)"
    }
    return @{ Secrets = $s; Plants = $p }
}

# Looks through every byte that would be uploaded. First it has to find each
# planted example in a copy of it, and each real thing planted the same way
# (in memory only). Ok only when all of that was found and nothing is in the
# report itself.
function Test-TrialPrivacy([byte[]]$Bytes, $Secrets, [string[]]$Allowed = @(), [scriptblock]$Finder = ${function:Find-Private}) {
    $text = [Text.Encoding]::GetEncoding(28591).GetString($Bytes)
    $r = [pscustomobject]@{ Ok = $false; Planted = 0; Of = 0; Missed = @(); Found = @() }
    $mid = $text.IndexOf("`n", [int]($text.Length / 2)) + 1
    $with = { param($x) $text.Substring(0, $mid) + "planted $x here`r`n" + $text.Substring($mid) }
    $made = New-TrialPlants
    foreach ($kind in $made.Plants.Keys) {
        $r.Of++
        if (@(& $Finder (& $with $made.Plants[$kind]) $made.Secrets $Allowed) -ccontains $kind) { $r.Planted++ } else { $r.Missed += $kind }
    }
    if (-not $Secrets) { $r.Missed += 'the account''s own details'; return $r }
    $real = Get-TrialNeedles $Secrets
    foreach ($must in 'the token', 'the email address', 'the number of the account', 'the ID of a folder') { if (-not $real.Contains($must)) { $r.Missed += $must } }
    foreach ($kind in $real.Keys) {
        foreach ($x in @($real[$kind].Texts | Where-Object { $_ })) {
            if (@(& $Finder (& $with $x) $Secrets $Allowed) -cnotcontains $kind) { $r.Missed += $kind; break }
        }
    }
    $r.Found = @(& $Finder $text $Secrets $Allowed)
    $r.Ok = $r.Planted -eq $r.Of -and -not $r.Missed.Count -and -not $r.Found.Count
    return $r
}
