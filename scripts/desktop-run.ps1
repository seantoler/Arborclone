<#
.SYNOPSIS
  Runs tests that touch the desktop on a person's own PC, and puts the
  account back as it was (the owner's rule of 22 Dec 2026).

.DESCRIPTION
  Before and after, it records: the folders registered with Windows,
  startup entries, notification handlers, Arborclone's data folders,
  registry traces of installers, and running programs of this repository.
  Anything new that carries a test's own mark is removed, also when a
  command fails or the run is stopped, and report.txt says so. Everything
  else is only reported. The person's rclone file is only watched (time and
  size, never what is in it).

  An installed Arborclone is the person's (D-097): nothing of it is ever
  removed, changed or connected to, also when it was installed or updated
  during the run. While it is running, no run and no clean-up is started,
  and this script says so; it never closes it.

  Everything runs with a test name for the folder it registers
  (test-<process>-run), so that a program started without a name of its own
  never registers as "default", the real app's name.

  If this script itself is killed, its record of before stays; -Leftovers
  finds it and names what is new since then, -Leftovers -Clean removes it.

.EXAMPLE
  # Several commands run at the same time, each with its own log.
  scripts\desktop-run.ps1 -Commands 'cargo test -p a','cargo test -p b' -Names a,b
.EXAMPLE
  # At the start of a session.
  scripts\desktop-run.ps1 -Leftovers
#>
param(
    [string[]]$Commands,
    [string[]]$Names,
    [string]$OutRoot,
    [switch]$Leftovers,
    [switch]$Clean
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
if (-not $OutRoot) { $OutRoot = Join-Path $repo 'target\desktop-runs' }
. (Join-Path $PSScriptRoot 'desktop-run-lib.ps1')

if ($Leftovers) {
    foreach ($i in Get-InstalledCopy) { "The person's installed Arborclone, never touched: $i" }
    foreach ($l in Get-Record) {
        $a = $l -split "`t"
        if ($a[0] -in 'registered folder', 'registry trace', 'data', 'program' -or ($a[0] -eq 'startup entry' -and $l -match $ours) -or ($a[0] -eq 'handler' -and $a[1] -match $ours)) {
            "$($a[0]): $($a[1]) $($a[2])"
        }
    }
    foreach ($d in @(Get-ChildItem $OutRoot -Directory -ErrorAction SilentlyContinue)) {
        if ((Test-Path (Join-Path $d.FullName 'after.txt')) -or -not (Test-Path (Join-Path $d.FullName 'before.txt'))) { continue }
        $owner = [int]($d.Name -split '-')[-1]
        if (Get-Process -Id $owner -ErrorAction SilentlyContinue) { "Still running: $($d.Name)"; continue }
        "Stopped without its clean-up: $($d.Name)"
        if ($Clean) { Assert-InstalledNotRunning; Complete-Run $d.FullName }
        else { Compare-Record ([IO.File]::ReadAllLines((Join-Path $d.FullName 'before.txt'))) (Get-Record) | ForEach-Object { "  new since: $($_.Kind) $($_.Id) $($_.Detail)" } }
    }
    return
}

if (-not $Commands) { throw 'Give -Commands, or -Leftovers.' }
Assert-InstalledNotRunning
$dir = Join-Path $OutRoot ('{0:yyyyMMdd-HHmmss}-{1}' -f (Get-Date), $PID)
[void](New-Item -ItemType Directory -Force $dir)
[IO.File]::WriteAllLines((Join-Path $dir 'before.txt'), [string[]]@(Get-Record))
"Record and logs: $dir"
$env:ARBORCLONE_SYNC_ROOT_ACCOUNT = "test-$PID-run"
$run = @()
$failed = 0
try {
    for ($i = 0; $i -lt $Commands.Count; $i++) {
        $name = if ($Names -and $i -lt $Names.Count) { $Names[$i] } else { "$($i + 1)" }
        $log = Join-Path $dir "$name.log"
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $env:ComSpec
        $psi.Arguments = '/d /s /c "' + $Commands[$i] + ' >"' + $log + '" 2>&1"'
        $psi.WorkingDirectory = $repo
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $run += [pscustomobject]@{ Name = $name; Process = [System.Diagnostics.Process]::Start($psi); Said = $false }
    }
    while ($run | Where-Object { -not $_.Said }) {
        foreach ($x in $run) {
            if (-not $x.Said -and $x.Process.HasExited) {
                $x.Said = $true
                if ($x.Process.ExitCode) { $failed++ }
                $line = "$($x.Name): ended with $($x.Process.ExitCode) at $(Get-Date -Format HH:mm:ss)"
                $line; [IO.File]::AppendAllText((Join-Path $dir 'report.txt'), "$line`r`n")
            }
        }
        Start-Sleep -Milliseconds 300
    }
} finally {
    foreach ($x in $run) {
        if (-not $x.Process.HasExited) { & "$env:SystemRoot\System32\taskkill.exe" /PID $x.Process.Id /T /F 2>$null | Out-Null }
    }
    Complete-Run $dir
}
# What passed, failed and was skipped, over all the logs of this run.
$py = Get-Command python, python3 -ErrorAction SilentlyContinue | Where-Object { $_.Source -notmatch 'WindowsApps' } | Select-Object -First 1
if ($py) {
    $env:GITHUB_STEP_SUMMARY = ''
    $t = @(& $py.Source (Join-Path $PSScriptRoot 'test-totals.py') (Join-Path $dir '*.log') | Where-Object { $_ })
    $t; [IO.File]::AppendAllText((Join-Path $dir 'report.txt'), "$($t -join "`r`n")`r`n")
} else { 'No Python here, so no totals: scripts/test-totals.py makes them.' }
exit $failed
