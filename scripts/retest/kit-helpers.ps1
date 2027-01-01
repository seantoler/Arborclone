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

# Check 16: which programs keep the computer awake, by name, from what
# `powercfg /requests` prints ($Text): the file names under SYSTEM. Windows
# tells this to an administrator only, so in the test machine a recorder with
# those rights (awake-recorder.ps1, started by vm-run.ps1) asks it and writes
# the answer to a file.
function Get-AwakePrograms([string]$Text) {
    $in = $false
    return , @(foreach ($l in ($Text -split "`r?`n")) {
        if ($l -match '^([A-Z]+):\s*$') { $in = $Matches[1] -eq 'SYSTEM'; continue }
        if ($in -and $l -match '^\[PROCESS\]\s+(.+?)\s*$') { ($Matches[1] -split '\\')[-1] }
    })
}

# One look at the recorder's file. Status: 'HELD' or 'FREE' (does one of
# $Programs keep the computer awake), or 'NONE' with why: no file, an empty
# or broken one, one that says nothing Windows says, or an old one.
function Read-AwakeRecord([string]$Path, [string[]]$Programs, [DateTime]$NowUtc, [int]$MaxAgeSec = 20) {
    $no = { param($why) return @{ Status = 'NONE'; Why = $why; At = $null; Names = @() } }
    $t = $null
    foreach ($i in 1..5) { try { $t = [IO.File]::ReadAllText($Path); break } catch { Start-Sleep -Milliseconds 100 } }
    if ($null -eq $t) { return (& $no 'the recorder left no file') }
    if (-not $t.Trim()) { return (& $no 'the recorder''s file is empty') }
    try { $r = $t | ConvertFrom-Json; $at = [DateTime]::ParseExact("$($r.at)", 'yyyy-MM-ddTHH:mm:ssZ', [Globalization.CultureInfo]::InvariantCulture, 'AssumeUniversal, AdjustToUniversal') } catch { return (& $no 'the recorder''s file can''t be read') }
    if ("$($r.text)" -notmatch '(?m)^SYSTEM:\s*$') { return (& $no "Windows did not answer the recorder: $("$($r.text)".Trim() -replace '\s+', ' ')") }
    $age = [int]($NowUtc - $at).TotalSeconds
    if ([Math]::Abs($age) -gt $MaxAgeSec) { return (& $no "the recorder's last answer is $age s old") }
    $names = Get-AwakePrograms "$($r.text)"
    $held = @($names | Where-Object { $Programs -contains $_ }).Count -gt 0
    return @{ Status = $(if ($held) { 'HELD' } else { 'FREE' }); Why = ''; At = $at; Names = $names }
}

# What the looks during the upload and those after the service let go say;
# '' when all is well, otherwise what is wrong. $After: the looks in order,
# only those the recorder took after that moment.
function Get-AwakeVerdict($During, $After) {
    $held = @($During | Where-Object { $_.Status -eq 'HELD' }).Count
    if (-not $held) {
        $bad = @($During | Where-Object { $_.Status -eq 'NONE' }) | Select-Object -Last 1
        if (-not @($During).Count) { return 'Windows'' list was not looked at during the upload' }
        if ($bad) { return "Windows' list never named Arborclone during the upload; $($bad.Why)" }
        return "Windows' list never named Arborclone during the upload ($(@($During).Count) looks; it named: $((@($During | ForEach-Object { $_.Names }) | Select-Object -Unique) -join ', '))"
    }
    $end = @($After) | Select-Object -Last 1
    if (-not $end) { return 'Windows'' list was not looked at after the upload' }
    if ($end.Status -eq 'NONE') { return "after the upload: $($end.Why)" }
    if ($end.Status -eq 'HELD') { return 'Windows'' list still names Arborclone after the service let go' }
    return ''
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

# Whether a folder with these attributes is still one Windows asks
# Arborclone about before it opens (check 20). Such a folder in no connected
# drive opens for nobody and stops every move to another disk.
function Test-UnopenedCloudFolder([int]$Attributes) {
    return ($Attributes -band (0x400000 -bor 0x40000 -bor 0x1000)) -ne 0
}

# Of the folders in no connected drive: those that are one now and were not
# one before. Each list: name = attributes.
function Get-NewCloudFolders([hashtable]$Before, [hashtable]$Now) {
    return @($Now.Keys | Where-Object { (Test-UnopenedCloudFolder $Now[$_]) -and -not ($Before.ContainsKey($_) -and (Test-UnopenedCloudFolder $Before[$_])) } | Sort-Object)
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

# Whether a window of Windows' own is an error box, by its class, title and
# text and whether it has a progress bar. File Explorer says that a copy
# failed in the window of the copy itself, titled "Copy File" or "1
# Interrupted Action": check D3 took that for nothing at all (round
# 20261228-094012).
function Test-ErrorBox([string]$Class, [string]$Title, [string]$Text, [bool]$Bar) {
    if ($Class -notin '#32770', 'OperationStatusWindow') { return $false }
    if ($Text -match '\bError 0x[0-9A-Fa-f]{8}\b') { return $true }
    # Without an error's number, the copy window is work going on, or asks.
    if ($Class -ne '#32770') { return $false }
    # "Compressing...", "Copying...": a box with a progress bar is work too.
    return -not $Bar -and $Title -notlike '*...'
}

# Loads what Windows' automation library needs to read classic windows and
# menus ("Send to" among them), and returns how many such readers it has. The
# library loads them once, at a program's first question, and finds them only
# when that question comes from compiled code that names the library: asked by
# PowerShell itself it can end with none, for good, without a word. Checks D2
# and D3 then saw no menu at all (round 20261229-135412). So the first
# question is asked here, and a program that has none stops.
function Enable-MenuReaders {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    if (-not ('ArborcloneDesk.FirstQuestion' -as [type])) {
        Add-Type -ReferencedAssemblies UIAutomationClient, UIAutomationTypes -TypeDefinition @'
namespace ArborcloneDesk {
    using System.Windows.Automation;
    public static class FirstQuestion {
        public static void Ask() {
            AutomationElement.RootElement.FindFirst(TreeScope.Children, new PropertyCondition(AutomationElement.ClassNameProperty, "#32768"));
        }
    }
}
'@
    }
    [ArborcloneDesk.FirstQuestion]::Ask()
    $n = Get-MenuReaders
    if ($n -lt 1) { throw 'Windows'' automation library has no readers for classic menus here: no check could see them' }
    return $n
}

# How many of those readers the library has now (it tells nobody but itself).
function Get-MenuReaders {
    $all = [System.Windows.Automation.AutomationElement].Assembly.GetType('MS.Internal.Automation.ProxyManager')
    if (-not $all) { return 0 }
    $field = $all.GetField('_classHandlers', [Reflection.BindingFlags]'NonPublic, Static')
    if (-not $field) { return 0 }
    return [int]$field.GetValue($null).Count
}

# Whether an error says only that the window being read has closed meanwhile.
# Nothing else: any other error of such a look stays one.
function Test-WindowGone($ErrorRecord) {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    for ($x = $ErrorRecord.Exception; $x; $x = $x.InnerException) {
        if ($x -is [System.Windows.Automation.ElementNotAvailableException]) { return $true }
    }
    return $false
}

# Where to click into Drime's editor after the double click at $LastX, $LastY
# that opened it. That double click can also mark a word of the page that has
# just opened ("Save"), and Edge then puts a small menu near it. A click in
# the middle of the page hit that menu's "Search", and the keys went to
# another page (check D9a, round 20261229-135412). So: in the text, and well
# away from where the mouse was, both ways.
function Get-EditorPoint([int]$Left, [int]$Top, [int]$Right, [int]$Bottom, [int]$LastX, [int]$LastY) {
    $w = $Right - $Left; $h = $Bottom - $Top
    $x = $Left + $w * $(if ($LastX -lt $Left + $w / 2) { 0.8 } else { 0.2 })
    $y = $Top + $h * $(if ($LastY -lt $Top + $h * 0.55) { 0.8 } else { 0.3 })
    return @([int]$x, [int]$y)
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
