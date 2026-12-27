<#
.SYNOPSIS
  The part of the test-machine runner that runs inside the machine, on the
  tester account's own desktop (vm-run.ps1 starts it there; DECISIONS.md
  D-054). Not for use by hand.

.DESCRIPTION
  One step per call:
    install   installs the given installer silently and waits for Arborclone
    mark      writes the mark of an account made for testing at the top of
              every signed-in cloud, and makes the folder _synclone-test
    connect   makes the test drives for the mode asked for, with the
              sign-ins the machine already has (no browser)
    state     prints the build and the drives
    accounts  prints, per signed-in cloud, the SHA-256 of the email address
              the service names for it (never the address): for
              vm-run.ps1 -RecordTestAccounts (test-accounts.ps1, D-064)
    leftovers lists the folders that rounds left on Drime (_retest-...) and
              what is in them; moves them to Drime's trash only when every
              one is the kit's own, in an account marked as made for testing
    trial     the Drime trial (drime-trial.ps1, D-110) as GitHub runs it: the
              look, the checks with -Setup, the clean-up; with the Drime
              sign-in this account already has. Ends with Arborclone
              uninstalled with its settings.

  It talks to Arborclone through the service's own interface and to the
  clouds through the rclone Arborclone ships. It never reads or prints a
  sign-in.
#>
param(
    [Parameter(Mandatory = $true)][ValidateSet('install', 'mark', 'connect', 'state', 'accounts', 'person-before', 'signins', 'signins-end', 'leftovers', 'manual-leftovers', 'trial')][string]$Step,
    [string]$Setup,
    [ValidateSet('Folder', 'WholeCloud')][string]$Mode = 'Folder',
    # trial: where the public report and the kit's own go, and the commit.
    [string]$OutRoot,
    [string]$Commit
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
Assert-TestMachine
# Time for deadlines and durations: a start time plus a stopwatch, which a
# change of the machine's clock cannot move (after a snapshot was restored
# the test machine's clock jumped between two times 21 hours apart, and a
# wait computed from Get-Date slept for the difference; round of 10 Dec,
# D-063). Times written for people stay on the clock.
if (-not (Get-Command Get-Now -ErrorAction SilentlyContinue)) {
    $script:NowBase = [DateTime]::Now
    $script:NowClock = [Diagnostics.Stopwatch]::StartNew()
    function Get-Now { return $script:NowBase + $script:NowClock.Elapsed }
}
$script:TestFolder = '_synclone-test'
$script:ThrowawayMark = 'synclone-throwaway-account.txt'

function Ask([string]$method, $params, [int]$timeoutSec = 120) {
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')", [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(5000)
        if ($null -eq $params) { $params = @{} }
        $bytes = [Text.Encoding]::UTF8.GetBytes((@{ jsonrpc = '2.0'; id = 1; method = $method; params = $params } | ConvertTo-Json -Compress -Depth 8) + "`n")
        $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, [Text.Encoding]::UTF8)
        while ($true) {
            $task = $reader.ReadLineAsync()
            if (-not $task.Wait($timeoutSec * 1000)) { throw "no answer to $method in $timeoutSec s" }
            $line = $task.Result
            if ($null -eq $line) { throw "no answer to $method" }
            $msg = $line | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally { $pipe.Dispose() }
}

function Get-ProgramFolder {
    foreach ($p in @((Join-Path $env:LOCALAPPDATA 'Programs\Arborclone'), (Join-Path $env:ProgramFiles 'Arborclone'))) {
        if (Test-Path -LiteralPath (Join-Path $p 'Arborclone.exe')) { return $p }
    }
    # Before the upgrade from the name it had until 0.1.0-alpha.2 (D-078):
    # its rclone, for reading the sign-ins.
    foreach ($p in @((Join-Path $env:LOCALAPPDATA 'Programs\Synclone'), (Join-Path $env:ProgramFiles 'Synclone'))) {
        if (Test-Path -LiteralPath (Join-Path $p 'rclone.exe')) { return $p }
    }
    return $null
}

function Wait-Service([int]$Seconds = 150) {
    $until = (Get-Now).AddSeconds($Seconds)
    while ($true) {
        try { return (Ask 'status' @{} 20) } catch {
            if ((Get-Now) -gt $until) { throw "Arborclone did not answer in $Seconds s: $($_.Exception.Message)" }
            Start-Sleep -Seconds 2
        }
    }
}

# rclone, with a limit it cannot outstay: a cloud that refuses every call
# kept "mkdir" busy for a quarter of an hour (OneDrive, 10 Dec).
# Arborclone keeps its sign-ins in its own rclone file (D-090): this
# script's rclone uses a throwaway copy of it, deleted when the step ends,
# so that it never writes Arborclone's file nor the tester's own. Before
# D-090 there is none, and rclone's own file is used as before.
function Get-KitConfigArgs {
    if ($null -eq $script:KitConfig) {
        $script:KitConfig = ''
        $ours = Join-Path $env:LOCALAPPDATA 'Arborclone\rclone.conf'
        if (Test-Path -LiteralPath $ours) {
            $script:KitConfig = Join-Path ([IO.Path]::GetTempPath()) "arborclone-guest-$PID.conf"
            Copy-Item -LiteralPath $ours -Destination $script:KitConfig -Force
        }
    }
    if ($script:KitConfig) { return @('--config', $script:KitConfig) }
    return @()
}

# The tester's own rclone file and what the sign-ins move (D-090) must do
# to it. The copy taken before the install stays in this machine, in the
# tester's temp folder, and is deleted at the end of the round.
function Get-PersonFile { Join-Path $env:APPDATA 'rclone\rclone.conf' }
$script:PersonBefore = Join-Path ([IO.Path]::GetTempPath()) 'arborclone-round-person-before.conf'
$script:PersonAfter = Join-Path ([IO.Path]::GetTempPath()) 'arborclone-round-person-after.txt'

# Sections of an rclone file by name, each with its exact text.
function Get-Sections([string]$Text) {
    $out = [ordered]@{}
    $name = $null
    foreach ($line in [regex]::Split($Text, '(?<=\n)')) {
        if ($line -match '^\s*\[(.+)\]\s*$') { $name = $Matches[1].Trim(); $out[$name] = '' }
        if ($null -ne $name) { $out[$name] += $line }
    }
    return $out
}

# The person's rclone folder: every file with its size and time.
function Get-PersonListing {
    $dir = Split-Path (Get-PersonFile) -Parent
    if (-not (Test-Path -LiteralPath $dir)) { return 'no folder' }
    $rows = @(Get-ChildItem -LiteralPath $dir -Force | Sort-Object Name | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" })
    $hash = if (Test-Path -LiteralPath (Get-PersonFile)) { (Get-FileHash -LiteralPath (Get-PersonFile) -Algorithm SHA256).Hash } else { 'none' }
    return (@("rclone.conf SHA-256 $hash") + $rows) -join "`n"
}

function Invoke-Cloud([string[]]$Arguments, [int]$Seconds = 120) {
    $exe = Join-Path (Get-ProgramFolder) 'rclone.exe'
    $all = @(Get-KitConfigArgs) + $Arguments + @('--retries', '2', '--low-level-retries', '3', '--contimeout', '20s', '--timeout', '60s')
    $line = ($all | ForEach-Object { if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }) -join ' '
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exe; $psi.Arguments = $line
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardInput = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $p = [System.Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    $so = $p.StandardOutput.ReadToEndAsync(); $se = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($Seconds * 1000)) {
        try { $p.Kill() } catch { }
        return @{ Code = -1; Out = @("no answer from the cloud in $Seconds s") }
    }
    [void]$so.Wait(5000); [void]$se.Wait(5000)
    $text = @("$($so.Result)" -split "`r?`n") + @("$($se.Result)" -split "`r?`n")
    return @{ Code = $p.ExitCode; Out = @($text | Where-Object { $_ }) }
}

# The sign-ins this account has: rclone's name and kind for each. No more
# than that is read.
function Get-SignIns {
    $r = Invoke-Cloud @('listremotes', '--long')
    if ($r.Code -ne 0) { throw "could not list the sign-ins: $($r.Out -join ' ')" }
    $script:Kinds = @{}
    $names = @()
    foreach ($l in $r.Out) {
        if ($l -match '^\s*([^:]+):\s*(\S+)\s*$') { $names += $Matches[1]; $script:Kinds[$Matches[1]] = $Matches[2] }
    }
    return $names
}

function Show-State {
    $s = Ask 'status' @{}
    "Build: $($s.app) $($s.version), commit $($s.commit); status: $($s.state)"
    foreach ($d in @(Ask 'drive.list' @{})) { "Drive: $($d.name) [$($d.type), sign-in $($d.remote), cloud folder '$($d.cloud_folder)'] $($d.state)$(if ($d.attention) { ", attention: $($d.attention)" })" }
}

try {
switch ($Step) {
    'accounts' {
        . (Join-Path $PSScriptRoot 'test-accounts.ps1')
        foreach ($r in Get-SignIns) {
            $e = Get-SignInEmail $r $script:Kinds[$r] { param([string[]]$A) Invoke-Cloud $A 120 }
            if ($e) { "ACCOUNT $($script:Kinds[$r]) $(Get-AccountHash $e)" } else { "${r}: the service named no email address" }
        }
    }
    'install' {
        if (-not (Test-Path -LiteralPath $Setup)) { throw "no installer at $Setup" }
        $sig = Get-AuthenticodeSignature -LiteralPath $Setup
        "Installer: $(Split-Path $Setup -Leaf), $((Get-Item -LiteralPath $Setup).Length) bytes, SHA-256 $((Get-FileHash -LiteralPath $Setup -Algorithm SHA256).Hash.ToLower())"
        "Signature: $(if ($sig.Status -eq 'Valid') { "signed by $($sig.SignerCertificate.Subject)" } else { "not signed ($($sig.Status))" })"
        $p = Start-Process -FilePath $Setup -ArgumentList '/S' -Wait -PassThru
        if ($p.ExitCode -ne 0) { throw "the installer ended with code $($p.ExitCode)" }
        $prog = Get-ProgramFolder
        if (-not $prog) { throw 'the installer ended well, and Arborclone.exe is nowhere it installs to' }
        Start-Sleep -Seconds 3
        if (-not (Get-Process Arborclone -ErrorAction SilentlyContinue)) { Start-Process (Join-Path $prog 'Arborclone.exe') }
        [void](Wait-Service)
        Show-State
    }
    'mark' {
        [void](Wait-Service)
        # Copied from a file: text piped into rclone was never taken by
        # Drime (the step hung, 10 Dec).
        $file = Join-Path ([IO.Path]::GetTempPath()) $script:ThrowawayMark
        [IO.File]::WriteAllText($file, "This account was made only for testing Arborclone. Everything in it may be created, changed and deleted by the test kit (retest.ps1 -WholeCloud).`r`n")
        foreach ($r in Get-SignIns) {
            $a = Invoke-Cloud @('copyto', $file, "${r}:$($script:ThrowawayMark)")
            $b = Invoke-Cloud @('mkdir', "${r}:$($script:TestFolder)")
            "${r}: mark $(if ($a.Code -eq 0) { 'written' } else { "NOT written: $($a.Out -join ' ')" }); folder $($script:TestFolder) $(if ($b.Code -eq 0) { 'there' } else { "NOT made: $($b.Out -join ' ')" })"
            if ($a.Code -ne 0 -or $b.Code -ne 0) { $script:Bad = $true }
        }
        Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
        if ($script:Bad) { exit 1 }
    }
    'connect' {
        [void](Wait-Service)
        $signIns = @(Get-SignIns)
        if (-not $signIns.Count) { throw 'this account has no cloud sign-ins; a browser sign-in is needed first (see scripts/retest/README.md, "Refreshing the snapshots")' }
        $want = if ($Mode -eq 'WholeCloud') { '' } else { $script:TestFolder }
        foreach ($r in $signIns) {
            $mine = @(Ask 'drive.list' @{} | Where-Object { $_.remote -eq $r })
            $have = @($mine | Where-Object { "$($_.cloud_folder)".Trim('/') -eq $want -and $_.state -eq 'connected' })
            if ($have.Count) { "${r}: '$($have[0].name)' is already connected"; continue }
            # Two drives may not show the same part of a cloud: what is in
            # the way goes first. Disconnecting changes nothing in the cloud.
            foreach ($d in $mine) {
                [void](Ask 'drive.remove' @{ drive_id = $d.id; forget = $true } 300)
                "${r}: removed the drive '$($d.name)' (cloud folder '$($d.cloud_folder)') from Arborclone"
            }
            if ($want) {
                $m = Invoke-Cloud @('mkdir', "${r}:$want")
                if ($m.Code -ne 0) { "${r}: could NOT make the folder $want in the cloud: $($m.Out -join ' ')"; $script:Bad = $true; continue }
            }
            $service = "$((Ask 'drive.suggest_name' @{ type = $script:Kinds[$r] }).name)"
            if (-not $service) { $service = $r }
            # "OneDrive_synclone-test": the folder's name brings its own underscore.
            $name = "$service$want"
            try {
                $d = Ask 'drive.connect' @{ remote = "${r}:$want"; name = $name } 300
                "${r}: connected '$($d.name)' on $(if ($want) { "the cloud folder $want" } else { 'the whole cloud' })"
            } catch { "${r}: could NOT connect: $($_.Exception.Message)"; $script:Bad = $true }
        }
        Start-Sleep -Seconds 5
        Show-State
        if ($script:Bad) { exit 1 }
    }
    'state' {
        [void](Wait-Service)
        Show-State
    }
    'leftovers' {
        [void](Wait-Service)
        . (Join-Path $PSScriptRoot 'drime-trial-lib.ps1')
        $r = @(Get-SignIns | Where-Object { $script:Kinds[$_] -eq 'drime' })
        if ($r.Count -ne 1) { throw "this account has $($r.Count) Drime sign-ins; one is needed" }
        # Only whether deleting goes to Drime's trash is looked at in there.
        $dump = @((Invoke-Cloud @('config', 'dump')).Out) -join "`n"
        $hard = "$(($dump.Substring($dump.IndexOf('{'), $dump.LastIndexOf('}') - $dump.IndexOf('{') + 1) | ConvertFrom-Json).($r[0]).hard_delete)"
        $dump = $null
        if ($hard -and $hard -ne 'false') { throw 'this sign-in deletes for good instead of moving to Drime''s trash; nothing was deleted' }
        $kit = @('retest.ps1', 'kit-helpers.ps1', 'desktop-checks.ps1', 'upgrade-check.ps1', 'missing-folder-check.ps1', 'tray-icon-check.ps1' | ForEach-Object { [IO.File]::ReadAllText((Join-Path $PSScriptRoot $_)) }) -join "`n"
        $x = Invoke-Leftovers -Remote $r[0] -KitText $kit -Ask { param([string[]]$A, [int]$Sec) $c = Invoke-Cloud $A $Sec; @{ Code = $c.Code; Out = $c.Out -join "`n" } }
        $x.Lines
        $to = Join-Path $OutRoot 'drime-leftovers'
        [void](New-Item -ItemType Directory -Force $to)
        [IO.File]::WriteAllLines((Join-Path $to 'list.txt'), [string[]]@($x.Lines), (New-Object Text.UTF8Encoding $true))
        if (-not $x.Ok) { exit 1 }
    }
    'manual-leftovers' {
        # _retest-manual, which a round that was stopped left on a cloud, on
        # each of the three: into that cloud's trash, by Invoke-Leftovers'
        # rules, or not at all (D-116).
        [void](Wait-Service)
        . (Join-Path $PSScriptRoot 'drime-trial-lib.ps1')
        $kit = @('retest.ps1', 'kit-helpers.ps1', 'desktop-checks.ps1', 'upgrade-check.ps1', 'missing-folder-check.ps1', 'tray-icon-check.ps1' | ForEach-Object { [IO.File]::ReadAllText((Join-Path $PSScriptRoot $_)) }) -join "`n"
        $names = @{ drive = 'Google Drive'; onedrive = 'OneDrive'; drime = 'Drime' }
        foreach ($s in @(Get-SignIns | Where-Object { $names[$script:Kinds[$_]] })) {
            $name = $names[$script:Kinds[$s]]
            ''
            "${name}:"
            $dump = @((Invoke-Cloud @('config', 'dump')).Out) -join "`n"
            $why = Get-NoTrashReason (($dump.Substring($dump.IndexOf('{'), $dump.LastIndexOf('}') - $dump.IndexOf('{') + 1) | ConvertFrom-Json).$s)
            $dump = $null
            if ($why) { "  $why; nothing was looked at or deleted"; $script:Bad = $true; continue }
            $x = Invoke-Leftovers -ManualOnly -Service $name -Remote $s -KitText $kit -Ask { param([string[]]$A, [int]$Sec) $c = Invoke-Cloud $A $Sec; Start-Sleep -Milliseconds 1500; @{ Code = $c.Code; Out = $c.Out -join "`n" } }
            $x.Lines | ForEach-Object { "  $_" }
            if (-not $x.Ok) { $script:Bad = $true }
        }
        if ($script:Bad) { exit 1 }
    }
    'trial' {
        [void](Wait-Service)
        $r = @(Get-SignIns | Where-Object { $script:Kinds[$_] -eq 'drime' })
        if ($r.Count -ne 1) { throw "this account has $($r.Count) Drime sign-ins; the trial needs one" }
        # Given on in the environment only, as GitHub does it; never printed.
        $dump = @((Invoke-Cloud @('config', 'dump')).Out) -join "`n"
        $env:DRIME_TRIAL_TOKEN = "$(($dump.Substring($dump.IndexOf('{'), $dump.LastIndexOf('}') - $dump.IndexOf('{') + 1) | ConvertFrom-Json).($r[0]).access_token)"
        $dump = $null
        # Arborclone is gone after the checks, and the clean-up needs rclone.
        $rc = Join-Path ([IO.Path]::GetTempPath()) 'drime-trial-rclone.exe'
        Copy-Item -LiteralPath (Join-Path (Get-ProgramFolder) 'rclone.exe') -Destination $rc -Force
        # What an earlier run would have left: the trial has to delete it.
        $old = Invoke-Cloud @('mkdir', "$($r[0]):$($script:TestFolder)/github-0-1/$($script:TestFolder)")
        "A folder as an earlier run would leave it: $(if ($old.Code -eq 0) { 'made' } else { 'NOT made' })"
        if ($old.Code -ne 0) { $script:Bad = $true }
        $run = "github-0-$((Get-Date).ToString('MMddHHmm').TrimStart('0'))"
        $public = Join-Path $OutRoot 'drime-trial-public'
        $all = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'drime-trial.ps1'), '-Rclone', $rc, '-RunName', $run, '-Commit', $Commit)
        try {
            foreach ($p in @(
                    @('Look', @('-PublicDir', (Join-Path $public 'look'))),
                    @('Checks', @('-PublicDir', (Join-Path $public 'checks'), '-Setup', $Setup, '-KitOutRoot', $OutRoot)),
                    @('CleanUp', @()))) {
                ''
                "-- The trial's own script, $($p[0]): what follows is what GitHub's public log would show"
                & powershell.exe @all -Part $p[0] @($p[1])
                "-- ended with code $LASTEXITCODE"
                if ($LASTEXITCODE -ne 0) { $script:Bad = $true }
            }
        } finally {
            Remove-Item Env:DRIME_TRIAL_TOKEN -ErrorAction SilentlyContinue
            Remove-Item -LiteralPath $rc -Force -ErrorAction SilentlyContinue
        }
        if ($script:Bad) { exit 1 }
    }
    'person-before' {
        $p = Get-PersonFile
        if (Test-Path -LiteralPath $p) {
            Copy-Item -LiteralPath $p -Destination $script:PersonBefore -Force
            "The tester's rclone file before the install: SHA-256 $((Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash), sections: $(@((Get-Sections ([IO.File]::ReadAllText($p))).Keys) -join ', ')"
        } else {
            Remove-Item -LiteralPath $script:PersonBefore -Force -ErrorAction SilentlyContinue
            "The tester has no rclone file before the install."
        }
    }
    'signins' {
        # What the move did (D-090), checked from what the person sees.
        [void](Wait-Service)
        $fails = 0
        function Check([bool]$Ok, [string]$What) { if ($Ok) { "PASS $What" } else { "FAIL $What"; $script:SigninFails++ } }
        $script:SigninFails = 0
        $ours = Join-Path $env:LOCALAPPDATA 'Arborclone\rclone.conf'
        Check (Test-Path -LiteralPath $ours) "Arborclone has its own rclone file ($ours)"
        $oursS = if (Test-Path -LiteralPath $ours) { Get-Sections ([IO.File]::ReadAllText($ours)) } else { [ordered]@{} }
        $items = @((Ask 'attention' @{}).items)
        $waiting = @($items | Where-Object { $_.kind -eq 'sign_in' -and "$($_.text)" -match 'one program at a time|encrypted' } | ForEach-Object { "$($_.remote)" })
        foreach ($d in @(Ask 'drive.list' @{})) {
            if ($waiting -contains "$($d.remote)") { "NOTE $($d.name): its sign-in was not copied ($($d.remote)); it asks to sign in again"; continue }
            Check ($oursS.Contains("$($d.remote)")) "the drive $($d.name)'s sign-in ($($d.remote)) is in Arborclone's own file"
        }
        $p = Get-PersonFile
        if (Test-Path -LiteralPath $script:PersonBefore) {
            $beforeText = [IO.File]::ReadAllText($script:PersonBefore)
            $before = Get-Sections $beforeText
            $now = if (Test-Path -LiteralPath $p) { Get-Sections ([IO.File]::ReadAllText($p)) } else { [ordered]@{} }
            $gone = @($before.Keys | Where-Object { -not $now.Contains($_) })
            $new = @($now.Keys | Where-Object { -not $before.Contains($_) })
            Check (-not $new.Count) "nothing was added to the tester's rclone file$(if ($new.Count) { ": $($new -join ', ')" })"
            foreach ($k in $now.Keys) { Check ($now[$k] -ceq $before[$k]) "the tester's own sign-in $k is unchanged, byte for byte" }
            "Taken out of the tester's rclone file: $(if ($gone.Count) { $gone -join ', ' } else { 'nothing' })"
            foreach ($k in $gone) { Check ($oursS.Contains($k)) "$k, taken out, is in Arborclone's own file" }
            $backups = @(Get-ChildItem -LiteralPath (Split-Path $p -Parent) -Filter 'rclone.conf.arborclone-backup-*' -ErrorAction SilentlyContinue)
            if ($gone.Count) {
                $same = @($backups | Where-Object { [IO.File]::ReadAllText($_.FullName) -ceq $beforeText })
                Check ($same.Count -ge 1) "a backup of the tester's rclone file as it was is next to it ($(@($backups | ForEach-Object { $_.Name }) -join ', '))"
            } else {
                Check (-not $backups.Count) 'no backup is written when nothing is taken out'
            }
        } else {
            "No rclone file of the tester's before the install: nothing to compare."
        }
        [IO.File]::WriteAllText($script:PersonAfter, (Get-PersonListing))
        "Recorded for the end of the round:"
        Get-PersonListing
        if ($script:SigninFails) { exit 1 }
    }
    'signins-end' {
        # After the move, nothing in the tester's rclone folder changes.
        $was = if (Test-Path -LiteralPath $script:PersonAfter) { [IO.File]::ReadAllText($script:PersonAfter) } else { $null }
        $now = Get-PersonListing
        Remove-Item -LiteralPath $script:PersonBefore, $script:PersonAfter -Force -ErrorAction SilentlyContinue
        if ($null -eq $was) { 'NOTE nothing was recorded after the install'; return }
        if ($now -ceq $was) { "PASS the tester's rclone folder is as it was after the install:"; $now }
        else { "FAIL the tester's rclone folder changed during the round"; 'After the install:'; $was; 'Now:'; $now; exit 1 }
    }
}
} finally {
    if ($script:KitConfig) { Remove-Item -LiteralPath $script:KitConfig -Force -ErrorAction SilentlyContinue }
}
