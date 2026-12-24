<#
.SYNOPSIS
  The upgrade from Synclone to Arborclone (D-078), seen from the desktop of
  the account that uses it: what is recorded before, and what must be the
  same, or different, after.

.DESCRIPTION
  -Step Before, with Synclone running: records its drives, folder, every
  file's state in Explorer under -Within (relative folders of the drives,
  for example _synclone-test\rename-state), Trash, conflicts, What needs
  attention, the last activity, the cloud's listing of the same folders,
  the startup and uninstall entries, the shortcuts, the data folders and the
  folder's entry in Explorer. Writes before.json in -Out.

  -Step After, with Arborclone running: records the same and compares.
  Prints one PASS or FAIL line per check, and exits with the number failed.

  It only reads. It asks the service read-only questions, lists the cloud
  with the rclone that comes with the app, and reads file attributes (which
  never downloads anything).
#>
param(
    [Parameter(Mandatory)][ValidateSet('Before', 'After')][string]$Step,
    [Parameter(Mandatory)][string]$Out,
    [string[]]$Within = @('rename-state')
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
Assert-TestMachine
$PrevName = 'Synclone'
$NewName = 'Arborclone'
[void](New-Item -ItemType Directory -Force $Out)

function Get-PipeName([string]$id) { "$id-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')" }

$ReadOnly = 'status', 'drive.list', 'settings.get', 'activity', 'ops', 'attention', 'trash.list', 'conflicts.list', 'cloud.calls', 'unsyncable'
function Ask([string]$pipeName, [string]$method, $params = @{}) {
    if ($ReadOnly -notcontains $method) { throw "this script does not call '$method'" }
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', $pipeName, [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(5000)
        $bytes = [Text.Encoding]::UTF8.GetBytes((@{ jsonrpc = '2.0'; id = 1; method = $method; params = $params } | ConvertTo-Json -Compress -Depth 8) + "`n")
        $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, (New-Object System.Text.UTF8Encoding($false)))
        while ($true) {
            $task = $reader.ReadLineAsync()
            if (-not $task.Wait(120000)) { throw "no answer to $method" }
            $msg = $task.Result | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally { $pipe.Dispose() }
}

function Get-RegValues([string]$key) {
    $o = [ordered]@{}
    if (Test-Path $key) {
        $k = Get-Item $key
        foreach ($n in $k.GetValueNames()) {
            $v = $k.GetValue($n, $null, 'DoNotExpandEnvironmentNames')
            $o[$n] = if ($v -is [byte[]]) { ($v | ForEach-Object { $_.ToString('x2') }) -join '' } else { "$v" }
        }
    }
    $o
}

# File states: attributes Explorer shows them by. Reading them never
# downloads anything.
$Offline = 0x1000; $Recall = 0x400000; $Pinned = 0x80000; $Unpinned = 0x100000
function Get-FileStates([string]$root) {
    $o = [ordered]@{}
    if (-not (Test-Path -LiteralPath $root)) { return $o }
    foreach ($f in @(Get-ChildItem -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue | Sort-Object FullName)) {
        $a = [int]$f.Attributes
        $state = if ($f.PSIsContainer) { 'folder' } elseif ($a -band ($Offline -bor $Recall)) { 'cloud only' } else { 'on this PC' }
        if ($a -band $Pinned) { $state += ', always keep' }
        if ($a -band $Unpinned) { $state += ', free up' }
        $rel = $f.FullName.Substring($root.Length).TrimStart('\')
        $o[$rel] = "$state$(if (-not $f.PSIsContainer) { ", $($f.Length) bytes, modified $($f.LastWriteTimeUtc.ToString('o'))" })"
    }
    $o
}

function Get-Rclone {
    foreach ($p in @("$env:LOCALAPPDATA\Programs\$NewName", "$env:LOCALAPPDATA\Programs\$PrevName", "$env:ProgramFiles\$NewName", "$env:ProgramFiles\$PrevName")) {
        if (Test-Path -LiteralPath "$p\rclone.exe") { return "$p\rclone.exe" }
    }
    throw 'no rclone.exe of the app was found'
}

# Arborclone keeps its sign-ins in its own rclone file (D-090): this
# script's rclone uses a throwaway copy of it, deleted when the script
# ends, so that it never writes Arborclone's file nor the tester's own.
# Before D-090 there is none, and rclone's own file is used as before.
function Get-KitConfigArgs {
    if ($null -eq $script:KitConfig) {
        $script:KitConfig = ''
        $ours = Join-Path $env:LOCALAPPDATA 'Arborclone\rclone.conf'
        if (Test-Path -LiteralPath $ours) {
            $script:KitConfig = Join-Path ([IO.Path]::GetTempPath()) "arborclone-kit-$PID.conf"
            Copy-Item -LiteralPath $ours -Destination $script:KitConfig -Force
        }
    }
    if ($script:KitConfig) { return @('--config', $script:KitConfig) }
    return @()
}
function Remove-KitConfig { if ($script:KitConfig) { Remove-Item -LiteralPath $script:KitConfig -Force -ErrorAction SilentlyContinue; $script:KitConfig = $null } }

function Get-CloudListing([string]$remote, [string]$path) {
    $exe = Get-Rclone
    $json = & $exe @(Get-KitConfigArgs) lsjson -R --no-mimetype "${remote}:$path" 2>$null
    if ($LASTEXITCODE -ne 0) { return @("could not list ${remote}:$path ($LASTEXITCODE)") }
    @(($json | Out-String | ConvertFrom-Json) | Sort-Object Path | ForEach-Object { "$($_.Path) | $(if ($_.IsDir) { 'folder' } else { "$($_.Size) bytes, $($_.ModTime), id $($_.ID)" })" })
}

function Get-State([string]$appId, [string]$appName) {
    $pipe = Get-PipeName $appId
    $s = Ask $pipe 'status'
    $set = Ask $pipe 'settings.get'
    $drives = @(Ask $pipe 'drive.list')
    $root = "$($set.sync_root)"
    $files = [ordered]@{}
    $cloud = [ordered]@{}
    foreach ($d in $drives) {
        foreach ($w in $Within) {
            $files["$($d.name)\$w"] = Get-FileStates (Join-Path (Join-Path $root $d.name) $w)
            $cloudPath = (@("$($d.cloud_folder)".Trim('/'), ($w -replace '\\', '/')) | Where-Object { $_ }) -join '/'
            $cloud["$($d.name)\$w"] = Get-CloudListing $d.remote $cloudPath
        }
    }
    $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $roots = [ordered]@{}
    foreach ($k in @(Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager' -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -like "*!$sid!*" })) {
        $v = Get-RegValues $k.PSPath
        $roots[$k.PSChildName] = "display name $($v['DisplayNameResource']); icon $($v['IconResource'])"
    }
    $uninst = [ordered]@{}
    foreach ($h in 'HKCU', 'HKLM') {
        foreach ($n in $PrevName, $NewName) {
            $k = "${h}:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$n"
            if (Test-Path $k) { $v = Get-RegValues $k; $uninst["$h\$n"] = "$($v['DisplayName']) $($v['DisplayVersion']) in $($v['InstallLocation'])" }
        }
    }
    $links = @()
    foreach ($dir in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('CommonPrograms'), [Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('CommonDesktopDirectory'))) {
        foreach ($n in $PrevName, $NewName) { if (Test-Path -LiteralPath "$dir\$n.lnk") { $links += "$dir\$n.lnk" } }
    }
    $data = @(Get-ChildItem -LiteralPath $env:LOCALAPPDATA -Directory | Where-Object { $_.Name -like "$PrevName*" -or $_.Name -like "$NewName*" } | ForEach-Object {
            "$($_.Name)$(if (Test-Path -LiteralPath "$($_.FullName)\state.db") { ' (with state.db)' })"
        })
    $procs = @(Get-Process -Name $PrevName, $NewName, rclone -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name) $($_.Path)" } | Sort-Object)
    $activity = @(Ask $pipe 'activity' @{ limit = 400 })
    [ordered]@{
        At = (Get-Date).ToUniversalTime().ToString('o')
        App = "$($s.app) $($s.version) $($s.commit)"
        State = "$($s.state)"
        Root = $root
        Drives = @($drives | ForEach-Object { "$($_.name) [$($_.type), $($_.remote), '$($_.cloud_folder)'$(if ($_.paused) { ', paused' })]" } | Sort-Object)
        DriveRemotes = @($drives | ForEach-Object { "$($_.remote)" } | Sort-Object -Unique)
        Files = $files
        Cloud = $cloud
        Trash = @(@(Ask $pipe 'trash.list') | ForEach-Object { "$($_.path) | $($_.cloud_path) | $($_.size)" } | Sort-Object)
        Conflicts = @(@(Ask $pipe 'conflicts.list') | ForEach-Object { "$($_.path) | $($_.copy_path)" } | Sort-Object)
        Attention = @(@(Ask $pipe 'attention') | ForEach-Object { ($_ | ConvertTo-Json -Compress -Depth 4) } | Sort-Object)
        Pending = @(@(Ask $pipe 'ops') | ForEach-Object { "$($_.kind) $($_.path) $($_.state)" } | Sort-Object)
        LastActivityId = [int64](@($activity | ForEach-Object { [int64]$_.id } | Measure-Object -Maximum).Maximum)
        Activity = @($activity | ForEach-Object { "$($_.id) $($_.kind) $($_.line)" })
        ExplorerRoots = $roots
        Run = Get-RegValues 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
        StartupApproved = Get-RegValues 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
        Uninstall = $uninst
        Shortcuts = $links
        DataFolders = $data
        Processes = $procs
    }
}

if ($Step -eq 'Before') {
    $b = Get-State 'synclone' $PrevName
    [IO.File]::WriteAllText((Join-Path $Out 'before.json'), ($b | ConvertTo-Json -Depth 8), (New-Object Text.UTF8Encoding $true))
    "Recorded under $($b.App): $($b.Drives.Count) drives, folder $($b.Root)"
    foreach ($k in $b.Files.Keys) { "  $k`: $(@($b.Files[$k].Keys).Count) items" }
    "  Trash $($b.Trash.Count), conflicts $($b.Conflicts.Count), attention $($b.Attention.Count), waiting steps $($b.Pending.Count)"
    "  Run: $(($b.Run.Keys | Where-Object { $_ -in $PrevName, $NewName }) -join ', '); uninstall: $($b.Uninstall.Keys -join ', '); shortcuts: $($b.Shortcuts -join ', ')"
    exit 0
}

$b = Get-Content -LiteralPath (Join-Path $Out 'before.json') -Raw | ConvertFrom-Json
$a = Get-State 'arborclone' $NewName
[IO.File]::WriteAllText((Join-Path $Out 'after.json'), ($a | ConvertTo-Json -Depth 8), (New-Object Text.UTF8Encoding $true))
$failed = 0
function Check([string]$title, [scriptblock]$body) {
    try {
        $d = & $body
        "PASS  $title$(if ($d) { ": $d" })"
    } catch {
        $script:failed++
        "FAIL  $title"
        "      WHY: $($_.Exception.Message)"
    }
}
function Need([bool]$ok, [string]$why) { if (-not $ok) { throw $why } }
function Same($x, $y) { ($x | ConvertTo-Json -Depth 8 -Compress) -eq ($y | ConvertTo-Json -Depth 8 -Compress) }
function Diff($x, $y) {
    $l = @($x.PSObject.Properties | ForEach-Object { "$($_.Name) = $($_.Value)" })
    $r = @(if ($y -is [System.Collections.IDictionary]) { $y.Keys | ForEach-Object { "$_ = $($y[$_])" } } else { $y.PSObject.Properties | ForEach-Object { "$($_.Name) = $($_.Value)" } })
    @(Compare-Object $l $r | ForEach-Object { "$(if ($_.SideIndicator -eq '<=') { 'before' } else { 'after' }): $($_.InputObject)" }) -join '; '
}

"Before: $($b.App), recorded $($b.At)"
"After:  $($a.App), recorded $($a.At)"

Check 'Arborclone answers; Synclone is not running' {
    Need ($a.App -like "$NewName *") "the service says $($a.App)"
    $old = @($a.Processes | Where-Object { $_ -like "$PrevName *" -or $_ -like "*\$PrevName\*" })
    Need ($old.Count -eq 0) "still running: $($old -join '; ')"
    "$($a.App); processes: $($a.Processes -join '; ')"
}
Check 'The folder has not moved' {
    Need ($a.Root -eq $b.Root) "it is $($a.Root); it was $($b.Root)"
    $a.Root
}
Check 'The same drives' {
    Need ((Same $a.Drives $b.Drives)) "after: $($a.Drives -join '; '). Before: $($b.Drives -join '; ')"
    "$($a.Drives.Count): $($a.Drives -join '; ')"
}
Check 'Explorer: the same entry, now named Arborclone' {
    $bk = @($b.ExplorerRoots.PSObject.Properties.Name); $ak = @($a.ExplorerRoots.Keys)
    Need ((Same ($ak | Sort-Object) ($bk | Sort-Object))) "entries after: $($ak -join ', '); before: $($bk -join ', ')"
    foreach ($k in $ak) { Need ($a.ExplorerRoots[$k] -like "display name $NewName;*") "$k shows $($a.ExplorerRoots[$k])" }
    ($ak | ForEach-Object { "$_ ($($a.ExplorerRoots[$_]))" }) -join '; '
}
Check 'Every file in the same state in Explorer (cloud only, on this PC, always keep), same size and time' {
    $bad = @()
    foreach ($k in $b.Files.PSObject.Properties.Name) {
        if (-not (Same $b.Files.$k $a.Files[$k])) { $bad += "${k}: $(Diff $b.Files.$k $a.Files[$k])" }
    }
    Need ($bad.Count -eq 0) ($bad -join ' || ')
    "$((@($b.Files.PSObject.Properties | ForEach-Object { @($_.Value.PSObject.Properties).Count }) | Measure-Object -Sum).Sum) items unchanged"
}
Check 'The cloud unchanged (nothing uploaded, renamed or deleted)' {
    $bad = @()
    foreach ($k in $b.Cloud.PSObject.Properties.Name) {
        if (-not (Same @($b.Cloud.$k) @($a.Cloud[$k]))) { $bad += "${k}: $(@(Compare-Object @($b.Cloud.$k) @($a.Cloud[$k]) | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }) -join '; ')" }
    }
    Need ($bad.Count -eq 0) ($bad -join ' || ')
    "$((@($b.Cloud.PSObject.Properties | ForEach-Object { @($_.Value).Count }) | Measure-Object -Sum).Sum) cloud entries unchanged"
}
Check 'No upload and no download since the upgrade' {
    $new = @($a.Activity | Where-Object { [int64](($_ -split ' ')[0]) -gt $b.LastActivityId })
    $moved = @($new | Where-Object { $_ -match '^\d+ \S+ .*\b(Uploaded|Downloaded)\b' })
    Need ($moved.Count -eq 0) "$($moved -join '; ')"
    "$($new.Count) new activity lines, none a transfer$(if ($new.Count) { ": $($new -join '; ')" })"
}
Check 'The same Trash' { Need (Same $a.Trash $b.Trash) "after: $($a.Trash -join '; '). Before: $($b.Trash -join '; ')"; "$($a.Trash.Count) entries" }
Check 'The same conflicts' { Need (Same $a.Conflicts $b.Conflicts) "after: $($a.Conflicts -join '; '). Before: $($b.Conflicts -join '; ')"; "$($a.Conflicts.Count)" }
Check 'The same steps still waiting' { Need (Same $a.Pending $b.Pending) "after: $($a.Pending -join '; '). Before: $($b.Pending -join '; ')"; "$($a.Pending.Count): $($a.Pending -join '; ')" }
Check 'What needs attention: the same items' {
    Need (Same $a.Attention $b.Attention) "after: $($a.Attention -join '; '). Before: $($b.Attention -join '; ')"
    "$($a.Attention.Count)"
}
Check 'Exactly one startup entry, Arborclone''s, as on or off as Synclone''s was' {
    $ours = @($a.Run.Keys | Where-Object { $_ -in $PrevName, $NewName })
    $had = $b.Run.PSObject.Properties.Name -contains $PrevName
    if ($had) {
        Need ($ours.Count -eq 1 -and $ours[0] -eq $NewName) "startup entries: $($ours -join ', ')"
        Need ($a.Run[$NewName] -like "*\$NewName.exe*--background*") "it runs $($a.Run[$NewName])"
        $wasOff = $b.StartupApproved.PSObject.Properties.Name -contains $PrevName -and $b.StartupApproved.$PrevName -notmatch '0000000000000000$'
        $isOff = $a.StartupApproved.Keys -contains $NewName -and $a.StartupApproved[$NewName] -notmatch '0000000000000000$'
        Need ($wasOff -eq $isOff) "on/off changed: was off $wasOff, is off $isOff"
        Need (-not ($a.StartupApproved.Keys -contains $PrevName)) 'Synclone is still listed in Task Manager''s startup apps'
        "$NewName = $($a.Run[$NewName])$(if ($isOff) { ' (off, as it was)' })"
    } else {
        Need ($ours.Count -le 1) "startup entries: $($ours -join ', ')"
        "Synclone had none; now: $($ours -join ', ')"
    }
}
Check 'Exactly one entry in Installed apps, Arborclone''s' {
    $k = @($a.Uninstall.Keys)
    Need ($k.Count -eq 1 -and $k[0] -like "*\$NewName") "entries: $(($a.Uninstall.Keys | ForEach-Object { "$_ = $($a.Uninstall[$_])" }) -join '; ')"
    "$($k[0]): $($a.Uninstall[$k[0]])"
}
Check 'Shortcuts: Synclone''s gone, Arborclone''s in the Start menu' {
    Need (@($a.Shortcuts | Where-Object { $_ -like "*\$PrevName.lnk" }).Count -eq 0) "left: $($a.Shortcuts -join '; ')"
    Need (@($a.Shortcuts | Where-Object { $_ -like "*\Programs\$NewName.lnk" }).Count -ge 1) "no Start menu shortcut: $($a.Shortcuts -join '; ')"
    $hadDesk = @($b.Shortcuts | Where-Object { $_ -like "*\Desktop\$PrevName.lnk" }).Count -gt 0
    $hasDesk = @($a.Shortcuts | Where-Object { $_ -like "*\Desktop\$NewName.lnk" }).Count -gt 0
    Need ($hadDesk -eq $hasDesk) "desktop shortcut before: $hadDesk, after: $hasDesk"
    $a.Shortcuts -join '; '
}
Check 'Settings moved; the old folder kept as a backup' {
    Need ($a.DataFolders -contains "$NewName (with state.db)") "data folders: $($a.DataFolders -join '; ')"
    Need ($a.DataFolders -contains "$PrevName (kept after the move to $NewName) (with state.db)") "data folders: $($a.DataFolders -join '; ')"
    Need (-not ($a.DataFolders -contains "$PrevName (with state.db)")) 'Synclone''s data folder is still in use'
    $log = "$env:LOCALAPPDATA\$NewName\logs\take-over.log"
    Need (Test-Path -LiteralPath $log) 'no take-over.log'
    "$($a.DataFolders -join '; '); log: $((Get-Content -LiteralPath $log) -join ' / ')"
}
Check 'Sign-ins work: each drive''s cloud lists' {
    $bad = @()
    foreach ($r in $a.DriveRemotes) {
        $exe = Get-Rclone
        & $exe @(Get-KitConfigArgs) lsf --max-depth 1 "${r}:" 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { $bad += "$r ($LASTEXITCODE)" }
    }
    Need ($bad.Count -eq 0) "could not list: $($bad -join ', ')"
    "$($a.DriveRemotes -join ', ') answer"
}
""
"RESULT: $(if ($failed) { "FAILED: $failed failed" } else { 'PASSED' })"
Remove-KitConfig
exit $failed
