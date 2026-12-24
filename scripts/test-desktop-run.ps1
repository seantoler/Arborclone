<#
.SYNOPSIS
  Tests of desktop-run.ps1 (D-097): an installed Arborclone and everything
  of it stays as it is, whatever happens during a run, and what tests left
  behind goes. With stand-in folders and registry keys only: nothing of a
  real install is looked for, changed or removed here.
#>
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'desktop-run-lib.ps1')
$script:Failed = 0
$script:Base = Join-Path ([IO.Path]::GetTempPath()) "desktop-run-standin-$PID"
$script:Key = "HKCU:\Software\DesktopRunStandIn-$PID"
$script:Started = New-Object System.Collections.ArrayList

function Need([bool]$ok, [string]$why) { if (-not $ok) { throw $why } }
function Check([string]$what, [scriptblock]$body) {
    New-Places
    try { & $body; "PASS  $what" } catch { $script:Failed++; "FAIL  $what`n      $($_.Exception.Message)" } finally { Remove-Places }
}

# Folders and keys laid out as Windows has them, all inside the stand-in.
function New-Places {
    $b = $script:Base; $k = $script:Key
    foreach ($d in 'Local\Programs', 'Roaming', 'Profile', 'Temp', 'Startup', 'D', 'run') { [void](New-Item -ItemType Directory -Force "$b\$d") }
    foreach ($n in 'Roots', 'NameSpace', 'Run', 'Approved', 'Aumid', 'Clsid', 'Software', 'Uninstall') { [void](New-Item -Force "$k\$n") }
    $script:Places = @{
        Roots = "$k\Roots"; NameSpace = "$k\NameSpace"; Startup = @("$k\Run", "$k\Approved"); StartupFolder = "$b\Startup"
        Handlers = @("$k\Aumid", "$k\Clsid"); Classes = "$k\Clsid"; Traces = @("$k\Software", "$k\Uninstall")
        Uninstall = @("$k\Uninstall\Arborclone"); Programs = @("$b\Local\Programs\Arborclone")
        LocalAppData = "$b\Local"; AppData = "$b\Roaming"; Profile = "$b\Profile"; Temp = "$b\Temp"
        # As Windows does: the registration goes, and what hangs on it.
        Unregister = {
            param($id)
            $class = (Get-Item -LiteralPath "$($Places.Roots)\$id").GetValue('NamespaceCLSID')
            Remove-Item -LiteralPath "$($Places.Roots)\$id" -Recurse -Force
            Remove-Item -LiteralPath "$($Places.NameSpace)\$class" -Recurse -Force
        }
    }
}
function Remove-Places {
    foreach ($p in @($script:Started)) { try { $p.Kill(); [void]$p.WaitForExit(5000) } catch { } }
    $script:Started.Clear()
    Remove-Item -LiteralPath $script:Key -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $script:Base -Recurse -Force -ErrorAction SilentlyContinue
}

function Set-Default($key, $text) { [void](New-Item -Force $key); Set-Item -LiteralPath $key -Value $text }
function Add-Root([string]$account, [string]$class, [string]$path) {
    $id = "Synclone!$sid!$account"
    [void](New-Item -ItemType Directory -Force $path)
    [void](New-Item -Force "$($Places.Roots)\$id\UserSyncRoots")
    [void](New-ItemProperty -Force "$($Places.Roots)\$id" -Name NamespaceCLSID -Value $class)
    [void](New-ItemProperty -Force "$($Places.Roots)\$id\UserSyncRoots" -Name $sid -Value $path)
    Set-Default "$($Places.NameSpace)\$class" $id
    Set-Default "$($Places.Classes)\$class" 'Arborclone'
}

# What the published installer and the running app leave in an account.
$click = '{41C1EDE5-8DFE-4557-99A1-E00E8055A33C}'
$side = '{5F6393BE-0000-4000-8000-000000000001}'
function Add-Install([string]$version = '0.1.0-alpha.4') {
    $b = $script:Base; $k = $script:Key
    foreach ($d in 'Local\Programs\Arborclone', 'Local\Arborclone\logs', 'Local\app.arborclone.desktop\EBWebView') { [void](New-Item -ItemType Directory -Force "$b\$d") }
    [IO.File]::WriteAllText("$b\Local\Programs\Arborclone\Arborclone.exe", $version)
    [IO.File]::WriteAllText("$b\Local\Arborclone\state.db", 'the records')
    [IO.File]::WriteAllText("$b\Local\Arborclone\rclone.conf", 'the sign-ins')
    [IO.File]::WriteAllText("$b\Temp\Arborclone-0.1.0-alpha.5-windows-x64-setup.exe", 'a download')
    [IO.File]::WriteAllText("$b\Temp\Arborclone uninstall.log", 'log')
    [IO.File]::WriteAllText("$b\Startup\Arborclone.lnk", 'x')
    Add-Root 'default' $side "$b\D\Arborclone"
    [IO.File]::WriteAllText("$b\D\Arborclone\my file.txt", 'mine')
    [void](New-ItemProperty -Force "$k\Run" -Name Arborclone -Value "`"$b\Local\Programs\Arborclone\Arborclone.exe`" --background")
    [void](New-ItemProperty -Force "$k\Approved" -Name Arborclone -PropertyType Binary -Value ([byte[]](2, 0, 0, 0)))
    [void](New-Item -Force "$k\Uninstall\Arborclone"); [void](New-ItemProperty -Force "$k\Uninstall\Arborclone" -Name DisplayVersion -Value $version)
    [void](New-Item -Force "$k\Software\Arborclone contributors\Arborclone")
    [void](New-Item -Force "$k\Aumid\app.arborclone.desktop"); [void](New-ItemProperty -Force "$k\Aumid\app.arborclone.desktop" -Name CustomActivator -Value $click)
    Set-Default "$k\Clsid\$click" 'Arborclone notifications'
    Set-Default "$k\Clsid\$click\LocalServer32" "`"$b\Local\Programs\Arborclone\Arborclone.exe`""
}
# Everything there, with its contents, as one text.
function Get-All {
    $t = @(Get-ChildItem -LiteralPath $script:Base -Recurse -Force | Where-Object { $_.FullName -notlike "$($script:Base)\run*" } |
            ForEach-Object { "$($_.FullName) $(if (-not $_.PSIsContainer) { [IO.File]::ReadAllText($_.FullName) })" } | Sort-Object)
    $t += @(Get-ChildItem -LiteralPath $script:Key -Recurse | ForEach-Object { $i = $_; "$($i.Name) $(($i.GetValueNames() | Sort-Object | ForEach-Object { "$_=$($i.GetValue($_))" }) -join ';')" } | Sort-Object)
    $t -join "`n"
}
# What tests leave when they are killed.
function Add-TestLeftovers {
    $b = $script:Base; $k = $script:Key
    Add-Root "test-4242-run" '{AAAAAAAA-0000-4000-8000-000000000002}' "$b\D\test-root"
    foreach ($d in 'Local\app.arborclone.desktop.dev', 'Temp\arborclone-uninstaller-check-1', 'Temp\.tmpAbCdEf\state') { [void](New-Item -ItemType Directory -Force "$b\$d") }
    [IO.File]::WriteAllText("$b\Temp\Arborclone (developer build) uninstall.log", 'log')
    [void](New-ItemProperty -Force "$k\Run" -Name 'Arborclone (developer build)' -Value "`"$repo\target\debug\Arborclone.exe`" --background")
    [void](New-Item -Force "$k\Software\ArborcloneTest-4242\Run")
    [void](New-Item -Force "$k\Aumid\app.arborclone.test.toast-registration")
    Set-Default "$k\Clsid\{C4E7A9D2-6B18-4F35-8D90-2E5B7A13F6C8}" 'Arborclone notifications'
    Set-Default "$k\Clsid\{C4E7A9D2-6B18-4F35-8D90-2E5B7A13F6C8}\LocalServer32" "`"$repo\target\debug\deps\toast.exe`""
}
function Save-Before { [IO.File]::WriteAllLines("$($script:Base)\run\before.txt", [string[]]@(Get-Record)) }
function Get-Lines($report, [string]$pattern) { @($report | Where-Object { $_ -match $pattern }) }

# A harmless program (ping, waiting) under the name Arborclone.exe.
function Start-StandIn([string]$dir) {
    [void](New-Item -ItemType Directory -Force $dir)
    Copy-Item "$env:SystemRoot\System32\PING.EXE" "$dir\Arborclone.exe"
    $p = Start-Process "$dir\Arborclone.exe" -ArgumentList '-n 120 127.0.0.1' -WindowStyle Hidden -PassThru
    [void]$script:Started.Add($p)
    return $p
}

Check 'installed during a run: nothing of it is removed, what the tests left is' {
    Save-Before
    Add-Install
    $install = Get-All
    Add-TestLeftovers
    $report = @(Complete-Run "$($script:Base)\run")
    $now = Get-All
    # The place tests leave their folders in is not a sync folder's own.
    Remove-Item -LiteralPath "$($script:Base)\D\test-root" -Recurse -Force
    $now = Get-All
    Need ($now -eq $install) "not as installed. Report:`n$($report -join "`n")"
    foreach ($w in 'registered folder: .*!default', 'side entry', 'startup entry', 'startup file', 'handler: .*desktop ', 'handler: .*41C1EDE5', 'registry trace: .*contributors', 'registry trace: .*Uninstall', 'data: .*Local\\Arborclone ', 'data: .*app\.arborclone\.desktop ') {
        Need (@(Get-Lines $report "^NEW $w.*KEPT").Count -ge 1) "not reported as kept: $w. Report:`n$($report -join "`n")"
    }
    Need (@(Get-Lines $report 'An installed Arborclone is on this PC').Count -eq 1) 'the installed copy is not named'
    Need (@(Get-Lines $report 'After the clean-up: 0 new').Count -eq 1) "something of the tests is left:`n$($report -join "`n")"
}

Check 'cleaning up after a run recorded before the install, by a version without texts' {
    # As before.txt was written until 24 Dec: no text for handlers.
    [void](New-Item -Force "$($script:Key)\Aumid\Some.Other.App")
    Save-Before
    Add-Install
    $install = Get-All
    $report = @(Complete-Run "$($script:Base)\run")
    Need ((Get-All) -eq $install) "not as installed. Report:`n$($report -join "`n")"
}

Check 'updated during a run: the changed entries are reported and left' {
    Add-Install
    Save-Before
    Add-Install '0.1.0-alpha.5'
    Set-ItemProperty "$($script:Key)\Run" -Name Arborclone -Value 'elsewhere'
    $updated = Get-All
    $report = @(Complete-Run "$($script:Base)\run")
    Need ((Get-All) -eq $updated) "changed. Report:`n$($report -join "`n")"
    Need (@(Get-Lines $report '^CHANGED startup entry').Count -eq 1) "the change is not reported:`n$($report -join "`n")"
}

Check 'uninstalled meanwhile, a folder that kept the real name is kept all the same' {
    Save-Before
    [void](New-Item -ItemType Directory -Force "$($script:Base)\Local\Arborclone")
    Add-Root 'default' $side "$($script:Base)\D\Arborclone"
    $there = Get-All
    [void](Complete-Run "$($script:Base)\run")
    Need ((Get-All) -eq $there) 'something was removed'
}

Check 'only the tests'' things: all gone' {
    Save-Before
    Add-TestLeftovers
    $report = @(Complete-Run "$($script:Base)\run")
    Need (@(Get-Lines $report 'KEPT').Count -eq 0 -and @(Get-Lines $report 'After the clean-up: 0 new').Count -eq 1) "left:`n$($report -join "`n")"
}

Check 'a program of that name from anywhere else counts as the installed one' {
    $p = Start-StandIn "$($script:Base)\Local\Programs\Arborclone"
    Need (@(Get-InstalledRunning | Where-Object { $_ -match "process $($p.Id)\b" }).Count -eq 1) 'not seen'
    $q = Start-StandIn (Join-Path $repo "target\tmp\desktop-run-standin-$PID")
    Need (@(Get-InstalledRunning | Where-Object { $_ -match "process $($q.Id)\b" }).Count -eq 0) 'a program of this repository was taken for it'
    $q.Kill(); [void]$q.WaitForExit(5000)
    Remove-Item -LiteralPath (Join-Path $repo "target\tmp\desktop-run-standin-$PID") -Recurse -Force
}

Check 'while it runs, the script starts nothing, cleans nothing, says so and leaves it running' {
    $p = Start-StandIn "$($script:Base)\Local\Programs\Arborclone"
    $marker = "$($script:Base)\marker.txt"
    # A run cut short, recorded as this account is now: nothing to clean.
    $cut = "$($script:Base)\out\20990101-000000-999999"
    [void](New-Item -ItemType Directory -Force $cut)
    [IO.File]::WriteAllText("$cut\before.txt", '')
    $script = Join-Path $PSScriptRoot 'desktop-run.ps1'
    $ErrorActionPreference = 'Continue'
    $said = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $script -OutRoot "$($script:Base)\out" -Commands "echo x> `"$marker`"" 2>&1 | Out-String
    $code = $LASTEXITCODE
    $clean = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $script -OutRoot "$($script:Base)\out" -Leftovers -Clean 2>&1 | Out-String
    $code2 = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    Need ($code -ne 0 -and ($said -replace '\s+', ' ') -match 'The installed Arborclone is running') "it did not refuse ($code): $said"
    Need ($code2 -ne 0 -and ($clean -replace '\s+', ' ') -match 'The installed Arborclone is running') "it did not refuse to clean ($code2): $clean"
    Need (-not (Test-Path -LiteralPath $marker)) 'the command was run'
    Need (-not (Test-Path -LiteralPath "$cut\after.txt")) 'the clean-up was run'
    $p.Refresh(); Need (-not $p.HasExited) 'the running program was stopped'
}

if ($script:Failed) { "RESULT: $($script:Failed) FAILED"; exit 1 }
'RESULT: PASSED'
# Its last case ends in a refusal on purpose, and CI reads the last exit code.
exit 0
