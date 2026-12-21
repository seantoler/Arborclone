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
