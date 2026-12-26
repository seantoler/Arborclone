# What desktop-run.ps1 looks at, what it removes and what it never touches.
# Dot-sourced by it, and by test-desktop-run.ps1 with stand-in places.
#
# The rule (the owner, 24 Dec 2026; D-097): an installed Arborclone and
# everything of it is the person's. It can be installed or updated during a
# run, or after a run that was cut short, so "new since the run began" does
# not make a thing a test's. Only what carries a test's own mark is removed:
#   - a program run from this repository;
#   - a folder registered under an account name that starts "test-";
#   - a registry entry or file that names such an account, a test's or a
#     developer build's name, or a program in this repository.
# All else of Arborclone's is reported as kept, whether or not an installed
# copy is found.
$repo = Split-Path $PSScriptRoot -Parent
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$ours = 'arborclone|synclone'
$cv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion'

# Where things are. The test replaces these with folders and keys of its own.
$script:Places = @{
    Roots = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager'
    NameSpace = "$cv\Explorer\Desktop\NameSpace"
    Startup = @("$cv\Run", "$cv\RunOnce", "$cv\Explorer\StartupApproved\Run", "$cv\Explorer\StartupApproved\StartupFolder")
    StartupFolder = [Environment]::GetFolderPath('Startup')
    Handlers = @('HKCU:\Software\Classes\AppUserModelId', "$cv\Notifications\Settings", 'HKCU:\Software\Classes\CLSID')
    Classes = 'HKCU:\Software\Classes\CLSID'
    Traces = @('HKCU:\Software', "$cv\Uninstall")
    Uninstall = @("$cv\Uninstall\Arborclone", 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Arborclone')
    Programs = @((Join-Path $env:LOCALAPPDATA 'Programs\Arborclone'), (Join-Path $env:ProgramFiles 'Arborclone'))
    LocalAppData = $env:LOCALAPPDATA
    AppData = $env:APPDATA
    Profile = $env:USERPROFILE
    Temp = $env:TEMP
    Unregister = {
        param($id)
        $mgr = [Windows.Storage.Provider.StorageProviderSyncRootManager, Windows.Storage.Provider, ContentType = WindowsRuntime]
        $mgr::Unregister($id)
    }
}

function Get-Names($key) { if (Test-Path -LiteralPath $key) { @((Get-Item -LiteralPath $key).GetSubKeyNames()) } }
function Get-Default($key) { if (Test-Path -LiteralPath $key) { "$((Get-Item -LiteralPath $key).GetValue(''))" } }

# What says whose a class or a side entry is: its own text, and the program
# it starts.
function Get-Says([string]$key, [string]$name) {
    $class = Join-Path $Places.Classes $name
    (@((Get-Default $key), (Get-Default "$key\LocalServer32"), (Get-Default $class), (Get-Default "$class\LocalServer32")) |
        Where-Object { $_ } | Select-Object -Unique) -join ' | ' -replace "[\t\r\n]", ' '
}

# One line for each thing: kind, id, detail, with tabs between.
function Get-Record {
    $r = New-Object System.Collections.Generic.List[string]
    foreach ($id in Get-Names $Places.Roots) {
        if ($id -notmatch "^(Arborclone|Synclone)!$sid!") { continue }
        $p = (Get-ItemProperty -LiteralPath "$($Places.Roots)\$id\UserSyncRoots" -ErrorAction SilentlyContinue).$sid
        $r.Add("registered folder`t$id`t$p")
    }
    foreach ($id in Get-Names $Places.NameSpace) { $r.Add("side entry`t$id`t$(Get-Says "$($Places.NameSpace)\$id" $id)") }
    foreach ($k in $Places.Startup) {
        if (-not (Test-Path -LiteralPath $k)) { continue }
        $i = Get-Item -LiteralPath $k
        foreach ($n in $i.GetValueNames()) {
            $v = $i.GetValue($n); if ($v -is [byte[]]) { $v = '(bytes)' }
            $r.Add("startup entry`t$k::$n`t$v")
        }
    }
    foreach ($f in [IO.Directory]::GetFiles($Places.StartupFolder)) { $r.Add("startup file`t$f`t") }
    foreach ($k in $Places.Handlers) {
        foreach ($n in Get-Names $k) { $r.Add("handler`t$k\$n`t$(Get-Says "$k\$n" $n)") }
    }
    foreach ($k in $Places.Traces) {
        foreach ($n in Get-Names $k) { if ($n -match $ours) { $r.Add("registry trace`t$k\$n`t") } }
    }
    foreach ($d in $Places.LocalAppData, $Places.AppData, $Places.Profile, $Places.Temp) {
        foreach ($e in [IO.Directory]::GetFileSystemEntries($d)) {
            $n = Split-Path $e -Leaf
            if ($n -match $ours) { $r.Add("data`t$e`t") }
            # Test programs' own temporary folders (Rust's tempfile).
            elseif ($d -eq $Places.Temp -and $n -clike '.tmp??????') { $r.Add("test folder`t$e`t") }
        }
    }
    foreach ($f in (Join-Path $Places.AppData 'rclone\rclone.conf'), (Join-Path $Places.Profile '.config\rclone\rclone.conf')) {
        if (Test-Path -LiteralPath $f) { $i = Get-Item -LiteralPath $f; $r.Add("watched`t$f`t$($i.Length) bytes, $($i.LastWriteTimeUtc.ToString('o'))") }
    }
    foreach ($p in Get-Process) {
        $path = $null; try { $path = $p.Path } catch { }
        if ($path -and (Test-RepoProgram $path)) {
            $s = ''; try { $s = $p.StartTime.ToString('o') } catch { }
            $r.Add("program`t$($p.Id) $s`t$path")
        }
    }
    $r
}

function Test-RepoProgram([string]$path) {
    $path.StartsWith("$repo\target\", 'OrdinalIgnoreCase') -or $path.StartsWith("$repo\vendor\", 'OrdinalIgnoreCase')
}

function Compare-Record($before, $after) {
    $old = @{}
    foreach ($l in $before) { $a = $l -split "`t"; $old["$($a[0])`t$($a[1])"] = $a[2] }
    foreach ($l in $after) {
        $a = $l -split "`t"; $k = "$($a[0])`t$($a[1])"
        if (-not $old.ContainsKey($k)) { [pscustomobject]@{ Kind = $a[0]; Id = $a[1]; Detail = $a[2]; New = $true } }
        elseif ($a[0] -in 'side entry', 'handler' -and $old[$k] -eq '') { }  # a record from before 24 Dec has no text for these
        elseif ($old[$k] -ne $a[2]) { [pscustomobject]@{ Kind = $a[0]; Id = $a[1]; Detail = "$($old[$k]) -> $($a[2])"; New = $false } }
    }
}

# The installed copy, as far as it is seen: for the report only. What is
# kept does not depend on it.
function Get-InstalledCopy {
    foreach ($k in $Places.Uninstall) { if (Test-Path -LiteralPath $k) { "its uninstall entry ($k)" } }
    foreach ($d in $Places.Programs) { if (Test-Path -LiteralPath (Join-Path $d 'Arborclone.exe')) { "its program ($d)" } }
    $d = "$($Places.Roots)\Synclone!$sid!default\UserSyncRoots"
    if (Test-Path -LiteralPath $d) { "its folder ($((Get-ItemProperty -LiteralPath $d).$sid))" }
}

# Whether the installed copy is running, told without connecting to it: a
# program called Arborclone from anywhere but this repository, anything from
# its program folder, or its service's pipe in the list of pipes.
function Get-InstalledRunning {
    foreach ($p in Get-Process) {
        $path = $null; try { $path = $p.Path } catch { }
        $its = $path -and ($Places.Programs | Where-Object { $path.StartsWith("$_\", 'OrdinalIgnoreCase') })
        # A path that cannot be read (another account's, an elevated one's)
        # is not taken for a test's.
        $named = $p.ProcessName -in 'Arborclone', 'Synclone' -and -not ($path -and (Test-RepoProgram $path))
        if ($its -or $named) { "$($p.ProcessName) (process $($p.Id)$(if ($path) { ", $path" }))" }
    }
    $pipe = "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')"
    if ([IO.Directory]::GetFiles('\\.\pipe\') -contains "\\.\pipe\$pipe") { "its background service (it answers to the name $pipe)" }
}

function Assert-InstalledNotRunning {
    $running = @(Get-InstalledRunning)
    if ($running.Count) {
        throw "The installed Arborclone is running: $($running -join '; '). Nothing was started and nothing was touched. Quit it from its icon next to the clock (its menu, Quit), then run this again. This script never closes it."
    }
}

# A test's or a developer build's own mark in a name or a text.
$script:TestMark = '!test-|app\.arborclone\.test\.|app\.arborclone\.desktop\.dev\b|\(developer build\)|\\ArborcloneTest-\d+$'
function Test-OwnMark([string]$text) {
    $text -match $script:TestMark -or $text.IndexOf("$repo\target\", [StringComparison]::OrdinalIgnoreCase) -ge 0
}
$script:Kept = 'KEPT: nothing says it is a test''s, so it is taken for the installed Arborclone''s'

# Removes one new thing if it is a test's; returns what it did.
# $testClasses: the classes of folders that tests registered, noted before
# any of them was unregistered.
function Remove-New($x, $testClasses) {
    try {
        switch ($x.Kind) {
            'program' {
                Stop-Process -Id ([int]($x.Id -split ' ')[0]) -Force -ErrorAction Stop
                return 'stopped'
            }
            'registered folder' {
                if ($x.Id -notlike "*!$sid!test-*") { return $script:Kept }
                & $Places.Unregister $x.Id
                return 'unregistered'
            }
            { $_ -in 'side entry', 'handler' } {
                $key = if ($x.Kind -eq 'side entry') { "$($Places.NameSpace)\$($x.Id)" } else { $x.Id }
                $own = (Test-OwnMark "$key $($x.Detail)") -or $testClasses -contains (Split-Path $key -Leaf)
                if (-not $own) {
                    if ("$key $($x.Detail)" -match $ours) { return $script:Kept }
                    return 'not Arborclone''s as far as seen; left alone'
                }
                if (-not (Test-Path -LiteralPath $key)) { return 'gone with its folder' }
                Remove-Item -LiteralPath $key -Recurse -Force; return 'removed'
            }
            'startup entry' {
                $k, $n = $x.Id -split '::', 2
                if (-not (Test-OwnMark "$n $($x.Detail)")) {
                    if ("$n $($x.Detail)" -match $ours) { return $script:Kept }
                    return 'not Arborclone''s as far as seen; left alone'
                }
                Remove-ItemProperty -LiteralPath $k -Name $n -Force; return 'removed'
            }
            'startup file' {
                $n = Split-Path $x.Id -Leaf
                if (-not (Test-OwnMark $n)) {
                    if ($n -match $ours) { return $script:Kept }
                    return 'not Arborclone''s as far as seen; left alone'
                }
                Remove-Item -LiteralPath $x.Id -Force; return 'removed'
            }
            'registry trace' {
                if (-not (Test-OwnMark $x.Id)) { return $script:Kept }
                Remove-Item -LiteralPath $x.Id -Recurse -Force; return 'removed'
            }
            'data' {
                # Tests and scripts write lower-case names with a hyphen in
                # %TEMP%; the installed copy and its installer do not.
                $n = Split-Path $x.Id -Leaf
                $temp = (Split-Path $x.Id -Parent) -eq $Places.Temp -and $n -cmatch '^(arborclone|synclone)-' -and $n -notlike '*setup*.exe'
                if (-not $temp -and -not (Test-OwnMark $n)) { return $script:Kept }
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
    $installed = @(Get-InstalledCopy)
    if ($installed.Count) { $out.Add("An installed Arborclone is on this PC: $($installed -join '; '). Nothing of it is removed or changed.") }
    $testClasses = @(foreach ($id in Get-Names $Places.Roots) {
        if ($id -like "*!$sid!test-*") { "$((Get-Item -LiteralPath "$($Places.Roots)\$id").GetValue('NamespaceCLSID'))" }
    }) | Where-Object { $_ }
    $diff = @(Compare-Record $before (Get-Record))
    $kept = @{}
    foreach ($kind in $order) {
        foreach ($x in @($diff | Where-Object { $_.Kind -eq $kind })) {
            if ($x.Kind -eq 'test folder') {
                # Hundreds in a whole test run: counted, and named only if one stays.
                $did = Remove-New $x $testClasses
                $tests[$did]++
                if ($did -ne 'removed') { $out.Add("NEW test folder: $($x.Id): $did") }
            }
            elseif ($x.New -and $x.Kind -ne 'watched') {
                $did = Remove-New $x $testClasses
                if ($did -eq $script:Kept) { $kept["$($x.Kind)`t$($x.Id)"] = $true }
                $out.Add("NEW $($x.Kind): $($x.Id) $($x.Detail): $did")
            }
            else { $out.Add("CHANGED $($x.Kind): $($x.Id): $($x.Detail)") }
        }
    }
    if ($tests.removed) { $out.Add("Tests' own temporary folders: $($tests.removed) new, removed.") }
    Start-Sleep -Milliseconds 500
    $after = [string[]]@(Get-Record)
    [IO.File]::WriteAllLines((Join-Path $dir 'after.txt'), $after)
    $still = @(Compare-Record $before $after)
    $mine = @($still | Where-Object { $kept["$($_.Kind)`t$($_.Id)"] })
    $still = @($still | Where-Object { -not $kept["$($_.Kind)`t$($_.Id)"] })
    if (-not $diff.Count) { $out.Add('Nothing new was found.') }
    if ($mine.Count) { $out.Add("Kept as the installed Arborclone's: $($mine.Count) new since the run began.") }
    $out.Add("After the clean-up: $($still.Count) new or changed.")
    foreach ($x in $still) { $out.Add("STILL THERE $($x.Kind): $($x.Id) $($x.Detail)") }
    [IO.File]::AppendAllLines((Join-Path $dir 'report.txt'), $out)
    $out
}
