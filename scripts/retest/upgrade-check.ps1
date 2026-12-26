<#
.SYNOPSIS
  The upgrade over an older version, and a completely fresh install, seen
  from the desktop of the account that uses it (vm-run.ps1 -UpgradeCheck).

.DESCRIPTION
  -Step Before, with the older version running and its one-folder test
  drives connected. In a run folder (_retest-<time>) on every drive it makes
  a folder kept on this device, a file deleted here (in Arborclone's Trash,
  still in the cloud) and then, with syncing paused, a new file and a changed
  one that are not uploaded. What it made is written to -StateFile.

  -Step After, with the new version running:
  U1  The Arborclone folder is found: the same one, not called missing.
  U2  The same drives, connected, none asking to sign in again.
  U3  The files not uploaded yet are still here as they were, and wait.
  U4  The Trash entries are the same, and the files are still in the cloud.
  U5  The folder "Always keep on this device" still has its mark, and its
      file is on this computer.
  U6  After Resume all, the waiting files reach every cloud.
  U7  A file made in the cloud, in the kept folder, comes down by itself.
  U8  Restore brings the deleted file back.

  -Step Fresh, last of all (it ends the test setup; the snapshot restored
  next undoes it):
  F1  Uninstalled with "Also delete settings and sync history" ticked:
      program, settings and sign-ins, and the entry in Explorer are gone.
  F2  Installed again: "Not set up yet", no drive, the "Set up Arborclone"
      window is open, although the tester's own rclone file has sign-ins.
  F3  A new folder is chosen and every sign-in of the tester's own rclone
      file (as it was before the upgrade: where the move took some out,
      from the backup beside it) is brought in as a cloud drive.
  F4  On every drive a file goes up and one comes down.
  This is a fresh install for Arborclone, not a new Windows.

  Files only in its own run folders, which the kit's cleanup (retest.ps1
  -CleanUpEarlierRuns) removes afterwards. It writes to the clouds only
  inside them, and deletes nothing there. Sign-ins are never read or shown.
#>
param(
    [Parameter(Mandatory = $true)][ValidateSet('Before', 'After', 'Fresh')][string]$Step,
    [string]$StateFile,
    [string]$OutRoot,
    [string]$Setup,
    # To try it against a developer build of the service, with no real cloud.
    [string]$PipeName = "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')",
    [string]$Rclone,
    [string]$RcloneConfig
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
# A developer build with a pipe of its own may be tried anywhere.
if ($PipeName -eq "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')" -or $Step -eq 'Fresh') { Assert-TestMachine }
$utf8 = New-Object Text.UTF8Encoding $false
$data = Join-Path $env:LOCALAPPDATA 'Arborclone'
$program = Join-Path $env:LOCALAPPDATA 'Programs\Arborclone'
$personFile = Join-Path $env:APPDATA 'rclone\rclone.conf'
$uninstKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Arborclone'
$script:Bad = 0
$script:Report = $null
if ($Step -ne 'Before') {
    if (-not $OutRoot) { $OutRoot = $env:PUBLIC }
    $dir = Join-Path $OutRoot "arborclone-$(if ($Step -eq 'After') { 'upgrade' } else { 'fresh-install' })-check-$((Get-Date).ToString('yyyyMMdd-HHmmss'))"
    [void](New-Item -ItemType Directory -Force $dir)
    $script:Report = Join-Path $dir 'report.txt'
}

function Add-Line([string]$t) {
    if ($script:Report) { [IO.File]::AppendAllText($script:Report, "$t`r`n", $utf8) }
    Write-Host "$((Get-Date).ToString('HH:mm:ss'))  $t"
}
function Need([bool]$Ok, [string]$Why) { if (-not $Ok) { throw $Why } }
function Invoke-Check([string]$Id, [string]$Title, [scriptblock]$Body) {
    try { $d = & $Body; Add-Line "PASS $Id $Title$(if ($d) { ": $d" })"; return }
    catch { Add-Line "FAIL $Id $Title`r`n    WHY: $($_.Exception.Message)"; $script:Bad++ }
}

$script:Allowed = @('status', 'drive.list', 'settings.get', 'ops', 'trash.list', 'trash.restore', 'attention', 'pause_all', 'resume_all', 'sync', 'download', 'location.set', 'drive.bring_in_candidates', 'drive.bring_in')
function Ask([string]$method, $params = @{}, [int]$timeoutSec = 120) {
    if ($script:Allowed -notcontains $method) { throw "this check does not call $method" }
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', $PipeName, [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(5000)
        $bytes = [Text.Encoding]::UTF8.GetBytes((@{ jsonrpc = '2.0'; id = 1; method = $method; params = $params } | ConvertTo-Json -Compress -Depth 8) + "`n")
        $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, $utf8)
        while ($true) {
            $task = $reader.ReadLineAsync()
            if (-not $task.Wait($timeoutSec * 1000)) { throw "no answer to $method in $timeoutSec s" }
            if ($null -eq $task.Result) { throw "no answer to $method" }
            $msg = $task.Result | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally { $pipe.Dispose() }
}
# A list the service answers, one item at a time.
function AskAll([string]$method, $params = @{}, [int]$timeoutSec = 120) { Ask $method $params $timeoutSec | ForEach-Object { $_ } }

function Wait-For([scriptblock]$Test, [int]$Seconds, [string]$What) {
    $clock = [Diagnostics.Stopwatch]::StartNew(); $last = ''
    while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
        try { if (& $Test) { return }; $last = '' } catch { $last = " ($($_.Exception.Message))" }
        Start-Sleep -Seconds 2
    }
    throw "waited $Seconds s for $What$last"
}

# rclone reads a throwaway copy of the sign-ins: Arborclone's own file, or
# before D-090 the tester's. Deleted when the script ends.
$script:KitConfig = $null
function Set-KitConfig([string]$From) {
    if (-not $script:KitConfig) { $script:KitConfig = Join-Path ([IO.Path]::GetTempPath()) "arborclone-upgrade-$PID.conf" }
    Copy-Item -LiteralPath $From -Destination $script:KitConfig -Force
}
function Invoke-Rclone([string[]]$Arguments) {
    $exe = if ($Rclone) { $Rclone } else { Join-Path $program 'rclone.exe' }
    $err = Join-Path ([IO.Path]::GetTempPath()) "arborclone-upgrade-$PID.err"
    $prev = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $out = & $exe @Arguments --config $script:KitConfig --contimeout 20s --timeout 60s 2>$err; $code = $LASTEXITCODE } finally { $ErrorActionPreference = $prev }
    $why = "$(Get-Content -LiteralPath $err -Tail 1 -ErrorAction SilentlyContinue)"
    Remove-Item -LiteralPath $err -Force -ErrorAction SilentlyContinue
    return @{ Code = $code; Out = @($out); Why = $why }
}
function Get-CloudPath($D, [string]$Path) { return "$($D.remote):" + ((@("$($D.cloud_folder)".Trim('/'), $Path) | Where-Object { $_ }) -join '/') }
# The files of the run folder in a drive's cloud.
function Get-CloudFiles($D, [string]$Run) {
    $r = Invoke-Rclone @('lsf', '-R', '--files-only', (Get-CloudPath $D $Run))
    if ($r.Code -eq 3) { return @() }
    if ($r.Code -ne 0) { throw "could not list the cloud of $($D.name): $($r.Why)" }
    return @($r.Out | Sort-Object)
}
function Get-CloudText($D, [string]$Path) {
    $r = Invoke-Rclone @('cat', (Get-CloudPath $D $Path))
    if ($r.Code -ne 0) { throw "could not read $Path in the cloud of $($D.name): $($r.Why)" }
    return ($r.Out -join "`n")
}
function Set-CloudText($D, [string]$Path, [string]$Text) {
    $f = Join-Path ([IO.Path]::GetTempPath()) "arborclone-upgrade-$PID.txt"
    [IO.File]::WriteAllText($f, $Text, $utf8)
    $r = Invoke-Rclone @('copyto', $f, (Get-CloudPath $D $Path))
    Remove-Item -LiteralPath $f -Force
    if ($r.Code -ne 0) { throw "could not write $Path in the cloud of $($D.name): $($r.Why)" }
}
# Whether a file is on this computer (reading this downloads nothing), and
# the mark of "Always keep on this device".
function Test-Here([string]$Path) {
    return (Test-Path -LiteralPath $Path) -and -not ([int](Get-Item -LiteralPath $Path -Force).Attributes -band (0x400000 -bor 0x1000))
}
function Test-Kept([string]$Path) { return [bool]([int](Get-Item -LiteralPath $Path -Force).Attributes -band 0x80000) }
function Get-Waiting { return @(AskAll 'ops' | Where-Object { $_.state -ne 'done' }) }

$newText = 'only here, not uploaded'
$changedText = 'changed here, not uploaded'

try {
switch ($Step) {
    'Before' {
        Set-KitConfig $(if ($RcloneConfig) { $RcloneConfig } elseif (Test-Path -LiteralPath (Join-Path $data 'rclone.conf')) { Join-Path $data 'rclone.conf' } else { $personFile })
        $run = "_retest-$((Get-Date).ToString('yyyyMMdd-HHmmss'))"
        $s = Ask 'status'
        $drives = @(AskAll 'drive.list' | Where-Object { $_.state -eq 'connected' -and "$($_.cloud_folder)".Trim('/') -eq '_synclone-test' })
        Need ($drives.Count -gt 0) 'no test drive on a folder named _synclone-test'
        $root = "$($s.sync_root)"
        if (-not $root) { $root = "$((Ask 'settings.get').sync_root)" }
        Add-Line "Version $($s.version); folder $root; drives: $(@($drives | ForEach-Object { $_.name }) -join ', ')"
        foreach ($d in $drives) {
            $r = Join-Path $root "$($d.name)\$run"
            [void](New-Item -ItemType Directory "$r\always")
            [IO.File]::WriteAllText("$r\always\one.txt", 'always kept', $utf8)
            [IO.File]::WriteAllText("$r\to change.txt", 'as uploaded', $utf8)
            [IO.File]::WriteAllText("$r\deleted.txt", 'deleted here', $utf8)
        }
        Wait-For { -not @($drives | Where-Object { @(Get-CloudFiles $_ $run).Count -ne 3 }).Count } 300 'the first files to reach every cloud'
        Wait-For { -not (Get-Waiting).Count } 120 'the first steps to end'
        foreach ($d in $drives) { [void](Ask 'download' @{ drive_id = $d.id; path = "$run/always" } 180) }
        Wait-For { -not @($drives | Where-Object { -not (Test-Kept (Join-Path $root "$($_.name)\$run\always")) }).Count } 60 'the mark of Always keep'
        foreach ($d in $drives) { Remove-Item -LiteralPath (Join-Path $root "$($d.name)\$run\deleted.txt") }
        Wait-For { @(AskAll 'trash.list' | Where-Object { $_.path -eq "$run/deleted.txt" }).Count -eq $drives.Count } 120 'the deleted files to be in the Trash'
        Wait-For { -not (Get-Waiting).Count } 120 'the steps to end'
        [void](Ask 'pause_all')
        foreach ($d in $drives) {
            $r = Join-Path $root "$($d.name)\$run"
            [IO.File]::WriteAllText("$r\new.txt", $newText, $utf8)
            [IO.File]::WriteAllText("$r\to change.txt", $changedText, $utf8)
        }
        Start-Sleep -Seconds 10
        foreach ($d in $drives) {
            $c = @(Get-CloudFiles $d $run)
            Need (($c -join '|') -eq 'always/one.txt|deleted.txt|to change.txt') "the cloud of $($d.name) holds $($c -join ', ')"
            Need ((Get-CloudText $d "$run/to change.txt") -eq 'as uploaded') "the changed file was uploaded on $($d.name)"
        }
        $trash = @(AskAll 'trash.list' | ForEach-Object { "$($_.id) $($_.drive_id) $($_.path) $($_.size)" } | Sort-Object)
        $kept = @{ run = $run; root = $root; version = "$($s.version)"; trash = $trash
            drives = @($drives | ForEach-Object { @{ id = $_.id; name = "$($_.name)"; remote = "$($_.remote)"; cloud_folder = "$($_.cloud_folder)" } }) }
        [IO.File]::WriteAllText($StateFile, ($kept | ConvertTo-Json -Depth 5), $utf8)
        Add-Line "Ready for the upgrade: on each of $($drives.Count) drives a folder kept, one file in the Trash, and two files not uploaded, with syncing paused; $((Get-Waiting).Count) step(s) waiting, $($trash.Count) Trash entries"
    }
    'After' {
        if (-not (Test-Path -LiteralPath $StateFile)) { Add-Line "FAIL U0 the work before the upgrade`r`n    WHY: it was not made (see the step before the install)"; $script:Bad++; break }
        $b = [IO.File]::ReadAllText($StateFile) | ConvertFrom-Json
        $run = $b.run; $root = $b.root; $drives = @($b.drives)
        Set-KitConfig $(if ($RcloneConfig) { $RcloneConfig } else { Join-Path $data 'rclone.conf' })
        $s = Ask 'status'
        Add-Line "Build: Arborclone $($s.version), commit $($s.commit); before: $($b.version)"
        $local = { param($d, $n) Join-Path $root "$($d.name)\$run\$n" }
        Invoke-Check 'U1' 'the Arborclone folder is found, not called missing' {
            Need ($null -eq $s.folder_missing) "it is called missing: $($s.folder_missing.path)"
            Need ("$($s.sync_root)" -eq $root) "it is $($s.sync_root) now; it was $root"
            Need (-not @((Ask 'attention').items | Where-Object { $_.kind -eq 'folder' }).Count) 'there is a message about the folder'
            $root
        }
        Invoke-Check 'U2' 'the same drives, connected, none asks to sign in again' {
            $now = @(AskAll 'drive.list')
            foreach ($d in $drives) {
                $n = @($now | Where-Object { $_.name -eq $d.name -and $_.id -eq $d.id })[0]
                Need ($null -ne $n) "$($d.name) is gone"
                Need ($n.state -eq 'connected') "$($d.name) is $($n.state)"
            }
            $ask = @((Ask 'attention').items | Where-Object { $_.kind -eq 'sign_in' })
            Need (-not $ask.Count) "asked to sign in again: $(@($ask | ForEach-Object { $_.drive }) -join ', ')"
            @($drives | ForEach-Object { $_.name }) -join ', '
        }
        Invoke-Check 'U3' 'the files not uploaded are here as they were, and still wait' {
            foreach ($d in $drives) {
                foreach ($f in @(@('new.txt', $newText), @('to change.txt', $changedText))) {
                    $p = & $local $d $f[0]
                    Need (Test-Here $p) "$($f[0]) is not on this computer on $($d.name)"
                    Need ([IO.File]::ReadAllText($p) -ceq $f[1]) "$($f[0]) on $($d.name) has other text"
                }
                Need (-not @(Get-CloudFiles $d $run | Where-Object { $_ -eq 'new.txt' }).Count) "syncing was paused, and new.txt was uploaded on $($d.name)"
            }
            "$($drives.Count * 2) files"
        }
        Invoke-Check 'U4' 'the same Trash entries, and the files are still in the cloud' {
            $now = @(AskAll 'trash.list' | ForEach-Object { "$($_.id) $($_.drive_id) $($_.path) $($_.size)" } | Sort-Object)
            Need (($now -join '|') -ceq (@($b.trash) -join '|')) "now: $($now -join '; '). Before: $(@($b.trash) -join '; ')"
            foreach ($d in $drives) { Need (@(Get-CloudFiles $d $run) -contains 'deleted.txt') "deleted.txt is gone from the cloud of $($d.name)" }
            "$($now.Count) entries"
        }
        Invoke-Check 'U5' '"Always keep on this device" is kept' {
            foreach ($d in $drives) {
                Need (Test-Kept (& $local $d 'always')) "the folder on $($d.name) has lost its mark"
                Need (Test-Here (& $local $d 'always\one.txt')) "its file is not on this computer on $($d.name)"
            }
        }
        [void](Ask 'resume_all')
        Invoke-Check 'U6' 'after Resume all, the files not uploaded reach every cloud' {
            foreach ($d in $drives) {
                Wait-For { (Get-CloudText $d "$run/new.txt") -ceq $newText -and (Get-CloudText $d "$run/to change.txt") -ceq $changedText } 300 "the files of $($d.name)"
            }
        }
        Invoke-Check 'U7' 'a file made in the cloud in the kept folder comes down by itself' {
            foreach ($d in $drives) { Set-CloudText $d "$run/always/from the cloud.txt" "made in the cloud of $($d.name)" }
            foreach ($d in $drives) { [void](Ask 'sync' @{ drive_id = $d.id } 300) }
            foreach ($d in $drives) {
                $p = & $local $d 'always\from the cloud.txt'
                Wait-For { Test-Here $p } 420 "it to be on this computer on $($d.name)"
                Need ([IO.File]::ReadAllText($p) -ceq "made in the cloud of $($d.name)") "it has other text on $($d.name)"
            }
        }
        Invoke-Check 'U8' 'Restore brings the deleted file back' {
            foreach ($t in @(AskAll 'trash.list' | Where-Object { $_.path -eq "$run/deleted.txt" })) { [void](Ask 'trash.restore' @{ id = $t.id }) }
            foreach ($d in $drives) {
                $p = & $local $d 'deleted.txt'
                Wait-For { Test-Path -LiteralPath $p } 120 "it on $($d.name)"
                Need ([IO.File]::ReadAllText($p) -ceq 'deleted here') "it has other text on $($d.name)"
            }
        }
    }
    'Fresh' {
        . (Join-Path $PSScriptRoot 'installer-gui.ps1')
        $backup = @(Get-ChildItem -LiteralPath (Split-Path $personFile -Parent) -Filter 'rclone.conf.arborclone-backup-*' -ErrorAction SilentlyContinue | Sort-Object Name)[0]
        $script:Go = $true
        Invoke-Check 'F1' 'uninstalled with the box ticked: program, settings, sign-ins and Explorer entry are gone' {
            $script:Go = $false
            Need ("$((Get-ItemProperty $uninstKey).UninstallString)" -match '^"([^"]+uninstall\.exe)"$') 'no uninstall entry'
            $u = Start-Uninstaller $Matches[1] $null
            $box = Find-Control $u.Window 'Also delete settings and sync history'
            Need ($box -ne [IntPtr]::Zero) 'the page has no box to delete the settings'
            Set-Checked $box $true
            Need (Test-Checked $box) 'the box could not be ticked'
            [void](Push-Button $u.Window 1)
            $clock = [Diagnostics.Stopwatch]::StartNew(); $closed = $false
            while (-not $u.Process.HasExited) {
                Need ($clock.Elapsed.TotalSeconds -lt 180) "the uninstaller did not finish: $((Get-PageText $u.Window) -join ' | ')"
                $said = Get-OtherWindowText $u.Process.Id $u.Window
                Need (-not $said) "the uninstaller asked something: $said"
                $button = [ArborcloneGui.Win]::GetDlgItem($u.Window, 1)
                if (-not $closed -and [ArborcloneGui.Win]::IsWindowEnabled($button) -and [ArborcloneGui.Win]::Text($button) -like '*Close*') { [void](Push-Button $u.Window 1); $closed = $true }
                Start-Sleep -Milliseconds 300
            }
            Need (-not (Test-Path -LiteralPath (Join-Path $program 'Arborclone.exe'))) 'the program is still there'
            foreach ($f in 'state.db', 'rclone.conf', 'folder.txt') { Need (-not (Test-Path -LiteralPath (Join-Path $data $f))) "$f is still in $data" }
            $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
            $left = @(Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager' | Where-Object { $_.PSChildName -like "Arborclone!$sid!*" -or $_.PSChildName -like "Synclone!$sid!*" })
            Need (-not $left.Count) "Explorer still has $(@($left | ForEach-Object { $_.PSChildName }) -join ', ')"
            $script:Go = $true
        }
        # The tester's rclone file as it was before the upgrade: a person
        # who uses rclone and has never had Arborclone. (Without a backup
        # nothing was taken out of it, D-090.)
        if ($backup) { Copy-Item -LiteralPath $backup.FullName -Destination $personFile -Force }
        Invoke-Check 'F2' 'installed again: not set up, no drive, the setup window is open' {
            Need $script:Go 'not run: the uninstall did not end well'
            $script:Go = $false
            $p = Start-Process -FilePath $Setup -ArgumentList '/S' -Wait -PassThru
            Need ($p.ExitCode -eq 0) "the installer ended with code $($p.ExitCode)"
            Start-Sleep -Seconds 3
            if (-not (Get-Process Arborclone -ErrorAction SilentlyContinue)) { Start-Process (Join-Path $program 'Arborclone.exe') }
            Wait-For { [bool](Ask 'status' @{} 10) } 120 'Arborclone to answer'
            $s = Ask 'status'
            Add-Line "Build: Arborclone $($s.version), commit $($s.commit)"
            Need ($s.state -eq 'Not set up yet' -and $s.drives -eq 0) "it says '$($s.state)', with $($s.drives) drive(s)"
            Need ([bool](Ask 'settings.get').first_run) 'it does not take this for a first run'
            Wait-For { @(Get-Process Arborclone -ErrorAction SilentlyContinue | ForEach-Object { [ArborcloneGui.Win]::Top($_.Id) } | Where-Object { [ArborcloneGui.Win]::Text($_) -eq 'Set up Arborclone' }).Count } 60 'the "Set up Arborclone" window'
            $script:Go = $true
        }
        $newRoot = Join-Path $env:USERPROFILE "Arborclone fresh $((Get-Date).ToString('yyyyMMdd-HHmmss'))"
        $drives = @()
        Invoke-Check 'F3' "a folder is chosen, and the sign-ins of the tester's rclone file become cloud drives" {
            Need $script:Go 'not run: the install did not end well'
            $script:Go = $false
            Need (Test-Path -LiteralPath $personFile) 'the tester has no rclone file to take the sign-ins from'
            $a = Ask 'location.set' @{ path = $newRoot }
            Need ([bool]$a.ok) "the folder was refused: $($a.reason)"
            Wait-For { $x = Ask 'settings.get' @{} 10; -not $x.first_run -and "$($x.sync_root)" -eq "$($a.path)" } 90 'the new folder to be in use'
            Set-KitConfig $personFile
            $names = @((Invoke-Rclone @('listremotes')).Out | ForEach-Object { "$_".TrimEnd(':') } | Where-Object { $_ })
            $r = @(AskAll 'drive.bring_in' @{ names = $names } 300)
            $wrong = @($r | Where-Object { $_.error -or -not $_.drive })
            Need (-not $wrong.Count) "not brought in: $(@($wrong | ForEach-Object { "$($_.name) ($($_.error))" }) -join '; ')"
            $script:FreshDrives = @(AskAll 'drive.list' | Where-Object { $_.state -eq 'connected' })
            Need ($script:FreshDrives.Count -eq $names.Count -and $names.Count -gt 0) "$($script:FreshDrives.Count) drives for $($names.Count) sign-ins"
            $script:Go = $true
            @($script:FreshDrives | ForEach-Object { "$($_.name) ($($_.service))" }) -join ', '
        }
        $run = "_retest-$((Get-Date).ToString('yyyyMMdd-HHmmss'))"
        Invoke-Check 'F4' 'on every drive a file goes up and one comes down' {
            Need $script:Go 'not run: there are no drives'
            Set-KitConfig (Join-Path $data 'rclone.conf')
            foreach ($d in $script:FreshDrives) {
                $r = Join-Path $d.folder $run
                [void](New-Item -ItemType Directory $r)
                [IO.File]::WriteAllText("$r\up.txt", "up to $($d.name)", $utf8)
            }
            foreach ($d in $script:FreshDrives) { Wait-For { (Get-CloudText $d "$run/up.txt") -ceq "up to $($d.name)" } 300 "the file to reach the cloud of $($d.name)" }
            foreach ($d in $script:FreshDrives) { Set-CloudText $d "$run/down.txt" "down from $($d.name)" }
            foreach ($d in $script:FreshDrives) { [void](Ask 'sync' @{ drive_id = $d.id } 300) }
            foreach ($d in $script:FreshDrives) {
                $p = Join-Path $d.folder "$run\down.txt"
                Wait-For { Test-Path -LiteralPath $p } 420 "the file to show on $($d.name)"
                Need ([IO.File]::ReadAllText($p) -ceq "down from $($d.name)") "it has other text on $($d.name)"
            }
        }
    }
}
} catch {
    Add-Line "FAIL $Step`r`n    WHY: $($_.Exception.Message)"
    $script:Bad++
} finally {
    if ($script:KitConfig) { Remove-Item -LiteralPath $script:KitConfig -Force -ErrorAction SilentlyContinue }
}
Add-Line "RESULT: $(if ($script:Bad) { "FAILED: $($script:Bad) failed" } else { 'PASSED' })"
exit $(if ($script:Bad) { 1 } else { 0 })
