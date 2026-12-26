<#
.SYNOPSIS
  The test machine's network, for vm-run.ps1 (DECISIONS.md D-109). Not for
  use by hand: vm-run.ps1 runs it in its own session in the machine, right
  after a snapshot was restored and before anything is copied in.

.DESCRIPTION
  One part per call:
    Address   gives back the network address the snapshot came with, asks
              for a new one, and says which it is
    Clouds    per cloud: whether its top folder can be listed with the
              sign-ins this account has. Nothing is written to a cloud. The
              rclone used is the one installed, with a throwaway copy of
              its sign-ins, deleted at the end; no sign-in is printed.
#>
param([Parameter(Mandatory = $true)][ValidateSet('Address', 'Clouds')][string]$Part)
$ErrorActionPreference = 'Stop'
# (test-machine-only.ps1's check; that file is not in the machine yet.)
if ("$((Get-CimInstance Win32_ComputerSystem).Model)" -ne 'Virtual Machine') { throw 'this is not the test machine' }

if ($Part -eq 'Address') {
    function Get-Address {
        @(Get-NetIPConfiguration -ErrorAction SilentlyContinue | Where-Object { $_.IPv4DefaultGateway -and $_.IPv4Address } |
            ForEach-Object { $_.IPv4Address } | ForEach-Object { "$($_.IPAddress)" } | Where-Object { $_ -and $_ -notlike '169.254.*' })
    }
    $was = @(Get-Address)
    # Each with a limit: "ipconfig /renew" waits long when nobody answers.
    foreach ($a in '/release', '/flushdns', '/renew') {
        $p = Start-Process ipconfig.exe -ArgumentList $a -WindowStyle Hidden -PassThru
        if (-not $p.WaitForExit(60000)) { try { $p.Kill() } catch { } }
    }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not ($now = @(Get-Address)).Count) {
        if ($clock.Elapsed.TotalSeconds -gt 20) { throw "the machine was given no network address (before: $(if ($was) { $was -join ', ' } else { 'none' }))" }
        Start-Sleep -Seconds 1
    }
    return "The machine's network address: $($now -join ', ') (before: $(if ($was) { $was -join ', ' } else { 'none' }))"
}

$exe = @('Programs\Arborclone', 'Programs\Synclone' | ForEach-Object { Join-Path $env:LOCALAPPDATA "$_\rclone.exe" }) +
    @('Arborclone', 'Synclone' | ForEach-Object { Join-Path $env:ProgramFiles "$_\rclone.exe" }) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $exe) { throw 'no Arborclone is installed in this snapshot, so its clouds cannot be looked at' }
# Arborclone's own sign-ins (D-090), or before that rclone's own file.
$from = @((Join-Path $env:LOCALAPPDATA 'Arborclone\rclone.conf'), (Join-Path $env:APPDATA 'rclone\rclone.conf')) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $from) { throw 'there are no cloud sign-ins in this snapshot' }
$copy = Join-Path ([IO.Path]::GetTempPath()) "arborclone-clouds-$PID.conf"

function Start-Rclone([string]$Arguments) {
    $psi = New-Object Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.Arguments = "--config `"$copy`" $Arguments"
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardInput = $true
    $p = [Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    @{ P = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
}

$jobs = @()
try {
    Copy-Item -LiteralPath $from -Destination $copy -Force
    $l = Start-Rclone 'listremotes --long'
    if (-not $l.P.WaitForExit(20000)) { $l.P.Kill(); throw 'the sign-ins could not be listed in 20 s' }
    if ($l.P.ExitCode -ne 0) { throw 'the sign-ins could not be listed' }
    # All at once, 60 s for all of them together.
    $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($line in ($l.Out.Result -split "`r?`n")) {
        if ($line -notmatch '^\s*([^:]+):\s*(\S+)\s*$') { continue }
        $name = $Matches[1]; $kind = $Matches[2]
        $j = Start-Rclone "lsf --dirs-only --max-depth 1 --retries 1 --low-level-retries 2 --contimeout 15s --timeout 30s `"${name}:`""
        $j.Kind = $kind
        $jobs += $j
    }
    foreach ($j in $jobs) {
        $left = [int][Math]::Max(0, 60000 - $clock.ElapsedMilliseconds)
        $why = ''
        if (-not $j.P.WaitForExit($left)) { $why = 'no answer in 60 s' }
        elseif ($j.P.ExitCode -ne 0) {
            $why = "$(@($j.Err.Result -split "`r?`n" | Where-Object { $_ })[-1])" -replace '^\S+ \S+ [A-Z]+\s*: ', ''
            if ($why.Length -gt 300) { $why = $why.Substring(0, 120) + ' ... ' + $why.Substring($why.Length - 170) }
            if (-not $why) { $why = "rclone ended with code $($j.P.ExitCode)" }
        }
        [pscustomobject]@{ Kind = $j.Kind; Reached = (-not $why); Why = $why }
    }
} finally {
    foreach ($j in $jobs) { if (-not $j.P.HasExited) { try { $j.P.Kill(); [void]$j.P.WaitForExit(5000) } catch { } } }
    Remove-Item -LiteralPath $copy -Force -ErrorAction SilentlyContinue
}
