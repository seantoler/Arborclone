# Small pieces of retest.ps1 that test-round-helpers.ps1 checks on their
# own (run by CI on Windows), with no machine and no cloud.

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

# Check 14: every place in the report's files ($Texts: file name to text)
# where one of $Look (Label, Text, and Name for a name the kit made) is
# found, one line per thing and file: the count and each line number. The
# text itself is never told. For a name the kit made, the summary's own
# field it is part of is told too ("trash_auto_empty_days"), when it is one.
function Find-InReport([hashtable]$Texts, $Look) {
    $found = @()
    foreach ($l in $Look) {
        foreach ($k in @($Texts.Keys | Sort-Object)) {
            $text = $Texts[$k]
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
