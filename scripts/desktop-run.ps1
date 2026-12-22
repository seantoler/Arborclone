<#
.SYNOPSIS
  Runs tests that touch the desktop on a person's own PC, and puts the
  account back as it was (the owner's rule of 22 Dec 2026).

.DESCRIPTION
  Before and after, it records: the folders registered with Windows,
  startup entries, notification handlers, Arborclone's data folders,
  registry traces of installers, and running programs of this repository.
  Anything new that is Arborclone's is removed, also when a command fails or
  the run is stopped, and report.txt says so. Something new that it cannot
  tell to be Arborclone's is only reported. The person's sync folder and
  rclone file are only watched (time and size, never what is in them).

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
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$ours = 'arborclone|synclone'
$rootsKey = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager'
$cv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion'

function Get-Names($key) { if (Test-Path -LiteralPath $key) { @((Get-Item -LiteralPath $key).GetSubKeyNames()) } }

# One line for each thing: kind, id, detail, with tabs between.
function Get-Record {
    $r = New-Object System.Collections.Generic.List[string]
    foreach ($id in Get-Names $rootsKey) {
        if ($id -notmatch "^(Arborclone|Synclone)!$sid!") { continue }
        $p = (Get-ItemProperty -LiteralPath "$rootsKey\$id\UserSyncRoots" -ErrorAction SilentlyContinue).$sid
        $r.Add("registered folder`t$id`t$p")
    }
    foreach ($id in Get-Names "$cv\Explorer\Desktop\NameSpace") { $r.Add("side entry`t$id`t") }
    foreach ($k in "$cv\Run", "$cv\RunOnce", "$cv\Explorer\StartupApproved\Run", "$cv\Explorer\StartupApproved\StartupFolder") {
        if (-not (Test-Path -LiteralPath $k)) { continue }
        $i = Get-Item -LiteralPath $k
        foreach ($n in $i.GetValueNames()) {
            $v = $i.GetValue($n); if ($v -is [byte[]]) { $v = '(bytes)' }
            $r.Add("startup entry`t$k::$n`t$v")
        }
    }
    foreach ($f in [IO.Directory]::GetFiles([Environment]::GetFolderPath('Startup'))) { $r.Add("startup file`t$f`t") }
    foreach ($k in 'HKCU:\Software\Classes\AppUserModelId', "$cv\Notifications\Settings", 'HKCU:\Software\Classes\CLSID') {
        foreach ($n in Get-Names $k) { $r.Add("handler`t$k\$n`t") }
    }
    foreach ($k in 'HKCU:\Software', "$cv\Uninstall") {
        foreach ($n in Get-Names $k) { if ($n -match $ours) { $r.Add("registry trace`t$k\$n`t") } }
    }
    foreach ($d in $env:LOCALAPPDATA, $env:APPDATA, $env:USERPROFILE, $env:TEMP) {
        foreach ($e in [IO.Directory]::GetFileSystemEntries($d)) {
            $n = Split-Path $e -Leaf
            if ($n -match $ours) { $r.Add("data`t$e`t") }
            # Test programs' own temporary folders (Rust's tempfile).
            elseif ($d -eq $env:TEMP -and $n -clike '.tmp??????') { $r.Add("test folder`t$e`t") }
        }
    }
    foreach ($f in (Join-Path $env:APPDATA 'rclone\rclone.conf'), (Join-Path $env:USERPROFILE '.config\rclone\rclone.conf')) {
        if (Test-Path -LiteralPath $f) { $i = Get-Item -LiteralPath $f; $r.Add("watched`t$f`t$($i.Length) bytes, $($i.LastWriteTimeUtc.ToString('o'))") }
    }
    foreach ($p in Get-Process) {
        $path = $null; try { $path = $p.Path } catch { }
        if ($path -and ($path.StartsWith("$repo\target\", 'OrdinalIgnoreCase') -or $path.StartsWith("$repo\vendor\", 'OrdinalIgnoreCase'))) {
            $s = ''; try { $s = $p.StartTime.ToString('o') } catch { }
            $r.Add("program`t$($p.Id) $s`t$path")
        }
    }
    $r
}

function Compare-Record($before, $after) {
    $old = @{}
    foreach ($l in $before) { $a = $l -split "`t"; $old["$($a[0])`t$($a[1])"] = $a[2] }
    foreach ($l in $after) {
        $a = $l -split "`t"; $k = "$($a[0])`t$($a[1])"
        if (-not $old.ContainsKey($k)) { [pscustomobject]@{ Kind = $a[0]; Id = $a[1]; Detail = $a[2]; New = $true } }
        elseif ($old[$k] -ne $a[2]) { [pscustomobject]@{ Kind = $a[0]; Id = $a[1]; Detail = "$($old[$k]) -> $($a[2])"; New = $false } }
    }
}

# Removes one new thing if it is Arborclone's; returns what it did.
function Remove-New($x) {
    try {
        switch ($x.Kind) {
            'program' {
                Stop-Process -Id ([int]($x.Id -split ' ')[0]) -Force -ErrorAction Stop
                return 'stopped'
            }
            'registered folder' {
                if ($x.Id -like '*!default') { return 'KEPT: it has the real app''s name; look at it by hand' }
                $mgr = [Windows.Storage.Provider.StorageProviderSyncRootManager, Windows.Storage.Provider, ContentType = WindowsRuntime]
                $mgr::Unregister($x.Id)
                return 'unregistered'
            }
            { $_ -in 'side entry', 'handler' } {
                $key = if ($x.Kind -eq 'side entry') { "$cv\Explorer\Desktop\NameSpace\$($x.Id)" } else { $x.Id }
                if (-not (Test-Path -LiteralPath $key)) { return 'gone with its folder' }
                $text = $key
                foreach ($k in $key, "$key\LocalServer32", "HKCU:\Software\Classes\CLSID\$(Split-Path $key -Leaf)") {
                    if (Test-Path -LiteralPath $k) { $text += ' ' + (Get-Item -LiteralPath $k).GetValue('') }
                }
                if ($text -notmatch $ours) { return 'not Arborclone''s as far as seen; left alone' }
                Remove-Item -LiteralPath $key -Recurse -Force; return 'removed'
            }
            'startup entry' {
                if ("$($x.Id) $($x.Detail)" -notmatch $ours) { return 'not Arborclone''s as far as seen; left alone' }
                $k, $n = $x.Id -split '::', 2
                Remove-ItemProperty -LiteralPath $k -Name $n -Force; return 'removed'
            }
            'startup file' {
                if ($x.Id -notmatch $ours) { return 'not Arborclone''s as far as seen; left alone' }
                Remove-Item -LiteralPath $x.Id -Force; return 'removed'
            }
            'registry trace' { Remove-Item -LiteralPath $x.Id -Recurse -Force; return 'removed' }
            'data' {
                # The person's own sync folder is never deleted by a script.
                if ($x.Id -eq (Join-Path $env:USERPROFILE 'Arborclone')) { return 'KEPT: the default Arborclone folder; look at it by hand' }
                Remove-Item -LiteralPath $x.Id -Recurse -Force; return 'removed'
            }
            'test folder' {
                $inside = @([IO.Directory]::GetFileSystemEntries($x.Id) | ForEach-Object { Split-Path $_ -Leaf })
                if (-not ($inside | Where-Object { $_ -in 'state', 'state.db', 'rclone.conf', 'Arborclone' })) { return 'not known to be a test''s; left alone' }
                Remove-Item -LiteralPath $x.Id -Recurse -Force; return 'removed'
            }
            default { return 'left alone' }
        }
    } catch { return "NOT removed: $($_.Exception.Message)" }
}

# Programs first, then registrations, then what lay around them.
$order = 'program', 'registered folder', 'side entry', 'startup entry', 'startup file', 'handler', 'registry trace', 'data', 'test folder', 'watched'

function Complete-Run($dir) {
    $before = [IO.File]::ReadAllLines((Join-Path $dir 'before.txt'))
    $out = New-Object System.Collections.Generic.List[string]
    $tests = @{ removed = 0 }
    $diff = @(Compare-Record $before (Get-Record))
    foreach ($kind in $order) {
        foreach ($x in @($diff | Where-Object { $_.Kind -eq $kind })) {
            if ($x.Kind -eq 'test folder') {
                # Hundreds in a whole test run: counted, and named only if one stays.
                $did = Remove-New $x
                $tests[$did]++
                if ($did -ne 'removed') { $out.Add("NEW test folder: $($x.Id): $did") }
            }
            elseif ($x.New -and $x.Kind -ne 'watched') { $out.Add("NEW $($x.Kind): $($x.Id) $($x.Detail): $(Remove-New $x)") }
            else { $out.Add("CHANGED $($x.Kind): $($x.Id): $($x.Detail)") }
        }
    }
    if ($tests.removed) { $out.Add("Tests' own temporary folders: $($tests.removed) new, removed.") }
    Start-Sleep -Milliseconds 500
    $after = [string[]]@(Get-Record)
    [IO.File]::WriteAllLines((Join-Path $dir 'after.txt'), $after)
    $still = @(Compare-Record $before $after)
    if (-not $out.Count) { $out.Add('Nothing new was found.') }
    $out.Add("After the clean-up: $($still.Count) new or changed.")
    foreach ($x in $still) { $out.Add("STILL THERE $($x.Kind): $($x.Id) $($x.Detail)") }
    [IO.File]::AppendAllLines((Join-Path $dir 'report.txt'), $out)
    $out
}

if ($Leftovers) {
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
        if ($Clean) { Complete-Run $d.FullName }
        else { Compare-Record ([IO.File]::ReadAllLines((Join-Path $d.FullName 'before.txt'))) (Get-Record) | ForEach-Object { "  new since: $($_.Kind) $($_.Id) $($_.Detail)" } }
    }
    return
}

if (-not $Commands) { throw 'Give -Commands, or -Leftovers.' }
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
exit $failed
