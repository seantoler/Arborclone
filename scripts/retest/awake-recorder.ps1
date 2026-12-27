# Check 16 of the retest kit asks by name what keeps the computer awake.
# Windows tells that to an administrator only, so vm-run.ps1 starts this with
# those rights in the test machine, for as long as the kit runs. It asks only
# while the kit's own file "<Record>.ask" is there, every 3 seconds, and
# writes Windows' answer with the time to <Record>. It changes nothing.
param([Parameter(Mandatory = $true)][string]$Record, [int]$MaxMinutes = 480)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
Assert-TestMachine
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalMinutes -lt $MaxMinutes -and -not (Test-Path -LiteralPath "$Record.stop")) {
    if (Test-Path -LiteralPath "$Record.ask") {
        $text = (& (Join-Path $env:SystemRoot 'System32\powercfg.exe') /requests 2>&1 | Out-String)
        $json = @{ at = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ'); text = $text } | ConvertTo-Json -Compress
        # Written beside it and then put in its place: never half a file.
        try {
            [IO.File]::WriteAllText("$Record.new", $json, (New-Object Text.UTF8Encoding $false))
            Move-Item -LiteralPath "$Record.new" -Destination $Record -Force
        } catch { }
    }
    Start-Sleep -Seconds 3
}
