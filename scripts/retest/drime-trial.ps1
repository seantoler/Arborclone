<#
.SYNOPSIS
  The Drime trial (DECISIONS.md D-110, docs/plans/drime-trial.md): the retest
  kit against the real Drime on GitHub's Windows machine. Started by
  .github/workflows/drime-trial.yml, and once before a change of it by
  vm-run.ps1 -DrimeTrial in the test machine. Not for use by hand.

.DESCRIPTION
  One part per call:
    Look     does Drime answer this machine? A plain request, then rclone by
             itself. A small file is written, read back and deleted.
    Checks   the look, then Arborclone is installed from -Setup, connected to
             this run's own folder, and the kit runs on it. Then the public
             report. At the end Arborclone is uninstalled with its settings
             and every copy of the token on this machine is deleted.
    CleanUp  this run's folder, and those of runs that are over, are deleted
             from _synclone-test, and it is looked that they are gone.

  The token comes in DRIME_TRIAL_TOKEN and is taken out of the environment
  first of all, so that no program started here inherits it. It is written
  to one rclone file in this script's own temp folder. It never stands on a
  command line.

  GitHub's logs are open to everyone. So nothing a program prints goes to
  the log: every line this script prints is one of its own sentences, or was
  made by ConvertTo-PublicText, and is looked through before it is printed.
  The report is uploaded only when the privacy check says so (step output
  "report=yes"); everything else stays here and is deleted.
#>
param(
    [Parameter(Mandatory = $true)][ValidateSet('Look', 'Checks', 'CleanUp')][string]$Part,
    # rclone.exe for the look and the clean-up (scripts/fetch-rclone).
    [Parameter(Mandatory = $true)][string]$Rclone,
    # Checks: the installer.
    [string]$Setup,
    # Where the public report is put, once it may be uploaded.
    [string]$PublicDir,
    # This run's folder; by default from GitHub's run number and try.
    [string]$RunName = "github-$($env:GITHUB_RUN_NUMBER)-$($env:GITHUB_RUN_ATTEMPT)",
    [string]$Commit = $env:GITHUB_SHA,
    # Test machine only: the kit's own report stays there, as in a round.
    [string]$KitOutRoot,
    # The kit is stopped after this long, so that there is time for a report
    # and for cleaning up before GitHub ends the job. Drime can be slow: 40
    # were not enough in the test machine on 27 Dec 2026.
    [int]$KitMinutes = 60
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$token = "$($env:DRIME_TRIAL_TOKEN)".Trim()
$gitHubToken = "$($env:GITHUB_TOKEN)".Trim()
Remove-Item Env:DRIME_TRIAL_TOKEN, Env:GITHUB_TOKEN -ErrorAction SilentlyContinue
$onGitHub = [bool]$env:GITHUB_ACTIONS
. (Join-Path $PSScriptRoot 'test-machine-only.ps1')
Assert-TestMachine
. (Join-Path $PSScriptRoot 'drime-trial-lib.ps1')
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$dir = Join-Path $(if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }) "drime-trial-$PID"
$conf = Join-Path $dir 'rclone.conf'
$words = Get-TrialWords @((Join-Path $PSScriptRoot 'retest.ps1'), (Join-Path $PSScriptRoot 'kit-helpers.ps1'))
$allowed = @("$Commit", "$Commit".Substring(0, [Math]::Min(12, "$Commit".Length))) | Where-Object { $_ }
$script:Secrets = $null
$script:HeldBack = 0
$script:Step = 'starting'
$script:Kit = $null
# What held the token before the trial began ($null: not looked yet), and
# whether the installer was started: only then is anything uninstalled.
$script:Before = $null
$script:Touched = $false

# The one way to the log.
function Say([string]$Text) {
    foreach ($l in ($Text -split "`r?`n")) {
        $bad = @(Find-Private $l $script:Secrets $allowed)
        if ($token -and $l.IndexOf($token, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $bad += 'the token' }
        if ($bad.Count) { $script:HeldBack++; Write-Host "(a line was held back: $(@($bad | Select-Object -Unique) -join ', '))" }
        else { Write-Host $l }
    }
}

# GitHub blanks a secret where it stands whole. Its parts, its other forms and
# what Drime said about the account are named to it too.
function Hide-FromLog([string[]]$Values) {
    if (-not $onGitHub) { return }
    foreach ($v in @($Values | Where-Object { "$_".Length -ge 5 } | Select-Object -Unique)) { Write-Host "::add-mask::$("$v".Replace('%', '%25'))" }
}

function Start-TrialTool([string]$Exe, [string[]]$Arguments, [int]$TimeoutSec) {
    $psi = New-Object Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = (@($Arguments | ForEach-Object { if ($_ -match '^[A-Za-z0-9_\-\.:/\\=,]+$') { $_ } else { '"' + $_ + '"' } }) -join ' ')
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardInput = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    $so = $p.StandardOutput.ReadToEndAsync(); $se = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($TimeoutSec * 1000)) {
        try { $p.Kill() } catch { }
        return @{ Code = -1; Out = ''; Err = 'did not finish'; Ms = $clock.ElapsedMilliseconds }
    }
    $p.WaitForExit()
    return @{ Code = $p.ExitCode; Out = $so.Result; Err = $se.Result; Ms = $clock.ElapsedMilliseconds }
}

# One plain request to Drime with the token. Never throws.
function Invoke-Plain([string]$Path) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $q = [Net.HttpWebRequest]::Create("$($script:TrialApi)/$Path")
    $q.Method = 'GET'; $q.Accept = 'application/json'; $q.Timeout = 30000; $q.ReadWriteTimeout = 30000
    # Not on to another address with the token in hand.
    $q.AllowAutoRedirect = $false
    $q.Headers['Authorization'] = "Bearer $token"
    $a = $null
    try { $a = $q.GetResponse() } catch {
        $e = $_.Exception
        while ($e -and $e -isnot [Net.WebException]) { $e = $e.InnerException }
        if ($e) { $a = $e.Response }
    }
    if (-not $a) { return @{ Status = 0; Type = ''; Body = ''; Ms = $clock.ElapsedMilliseconds } }
    try {
        $body = ''
        try { $body = (New-Object IO.StreamReader($a.GetResponseStream(), [Text.Encoding]::UTF8)).ReadToEnd() } catch { }
        return @{ Status = [int]$a.StatusCode; Type = "$($a.ContentType)"; Body = $body; Ms = $clock.ElapsedMilliseconds }
    } finally { $a.Close() }
}

# The rclone file: the whole account, only until its test folder is found;
# then only the sign-in fixed to that folder.
function Write-Sign([string]$FolderId) {
    $t = if ($FolderId) { "[$($script:TrialRemote)]`ntype = drime`naccess_token = $token`nroot_folder_id = $FolderId`n" } else { "[$($script:TrialLookRemote)]`ntype = drime`naccess_token = $token`n" }
    [IO.File]::WriteAllText($conf, $t, (New-Object Text.UTF8Encoding $false))
}

# GitHub's runs of this workflow: run number to status.
function Get-GitHubRuns {
    $h = @{ Accept = 'application/vnd.github+json' }
    if ($gitHubToken) { $h.Authorization = "Bearer $gitHubToken" }
    $a = Invoke-RestMethod -Headers $h -Uri 'https://api.github.com/repos/seantoler/Arborclone/actions/workflows/drime-trial.yml/runs?per_page=100' -TimeoutSec 30
    $m = @{}
    foreach ($r in @($a.workflow_runs)) { if ($r) { $m["$([int]$r.run_number)"] = "$($r.status)" } }
    return $m
}

# ---------------------------------------------------------------------
# Arborclone: installed, on this run's folder, and gone again.

function Ask([string]$Method, $Params = @{}, [int]$TimeoutSec = 120) {
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', "arborclone-$($env:USERNAME -replace '[^A-Za-z0-9_\-]', '')", [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(5000)
        $bytes = [Text.Encoding]::UTF8.GetBytes((@{ jsonrpc = '2.0'; id = 1; method = $Method; params = $Params } | ConvertTo-Json -Compress -Depth 8) + "`n")
        $pipe.Write($bytes, 0, $bytes.Length); $pipe.Flush()
        $reader = New-Object System.IO.StreamReader($pipe, [Text.Encoding]::UTF8)
        while ($true) {
            $task = $reader.ReadLineAsync()
            if (-not $task.Wait($TimeoutSec * 1000)) { throw "no answer to $Method" }
            if ($null -eq $task.Result) { throw "no answer to $Method" }
            $msg = $task.Result | ConvertFrom-Json
            if ($msg.method -eq 'event') { continue }
            if ($msg.error) { throw "${Method}: $($msg.error.message)" }
            return $msg.result
        }
    } finally { $pipe.Dispose() }
}

function Wait-For([scriptblock]$Cond, [int]$Seconds, [string]$What) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        try { $v = & $Cond; if ($v) { return $v } } catch { }
        if ($clock.Elapsed.TotalSeconds -gt $Seconds) { throw "timed out waiting for: $What" }
        Start-Sleep -Milliseconds 700
    }
}

function Get-Program {
    foreach ($p in (Join-Path $env:LOCALAPPDATA 'Programs\Arborclone'), (Join-Path $env:ProgramFiles 'Arborclone')) {
        if (Test-Path -LiteralPath (Join-Path $p 'Arborclone.exe')) { return (Join-Path $p 'Arborclone.exe') }
    }
    return $null
}

function Stop-Arborclone {
    try { [void](Ask 'shutdown' @{} 20) } catch { }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (@(Get-Process Arborclone -ErrorAction SilentlyContinue).Count) {
        if ($clock.Elapsed.TotalSeconds -gt 30) { Get-Process Arborclone -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }
        if ($clock.Elapsed.TotalSeconds -gt 45) { break }
        Start-Sleep -Milliseconds 500
    }
}

function Connect-Trial($T) {
    $script:Step = 'installing Arborclone'
    $script:Touched = $true
    $p = Start-Process $Setup -ArgumentList '/S' -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "the installer ended with code $($p.ExitCode)" }
    $exe = Get-Program
    if (-not $exe) { throw 'Arborclone.exe is not where the installer puts it' }
    $R.Installed = $true
    # Started by this script, so that the rclone file it may bring a sign-in in
    # from is the trial's own, here and when check 19 starts it again.
    $script:Step = 'starting Arborclone'
    Start-Sleep -Seconds 3
    Stop-Arborclone
    $env:RCLONE_CONFIG = $conf
    Start-Process $exe -ArgumentList '--background'
    $set = Wait-For { Ask 'settings.get' @{} 20 } 180 'Arborclone to answer'
    if ($set.first_run) {
        $folder = Join-Path $env:SystemDrive 'arborclone-trial\Arborclone'
        [void](New-Item -ItemType Directory -Force (Split-Path $folder -Parent))
        $r = Ask 'location.set' @{ path = $folder } 60
        if (-not $r.ok) { throw 'the Arborclone folder was refused' }
        [void](Wait-For { $s = Ask 'settings.get' @{} 20; if (-not $s.first_run) { $s } } 300 'Arborclone to start again on its folder')
    }
    $script:Step = 'connecting the drive'
    # In the test machine there are drives already: only this one stays.
    # Disconnecting asks nothing of a cloud.
    foreach ($d in @(Ask 'drive.list')) { if ($d) { [void](Ask 'drive.remove' @{ drive_id = $d.id; forget = $true } 300) } }
    foreach ($b in @(Ask 'drive.bring_in' @{ names = @($script:TrialRemote) } 180)) {
        if ($b.error) { throw 'Arborclone did not take the sign-in' }
        # Bringing in makes a drive of the whole test folder; the trial wants
        # this run's folder only.
        if ($b.drive) { [void](Ask 'drive.remove' @{ drive_id = $b.drive.id; forget = $true } 300) }
    }
    # The kit works only on a folder of this name.
    $place = "$($T.Run)/$($script:TrialTop)"
    $m = Invoke-TrialRclone $T @('mkdir', "$($script:TrialRemote):$place")
    if ($m.Code -ne 0) { throw 'this run''s folder could not be made' }
    $d = Ask 'drive.connect' @{ remote = "$($script:TrialRemote):$place"; name = 'Drime trial' } 300
    if ("$($d.cloud_folder)".Trim('/') -cne $place) { throw 'the drive is not on this run''s folder' }
    [void](Wait-For { "$((Ask 'status').state)" -eq 'Up to date' } 120 'Arborclone to be up to date')
    return $exe
}

# The kit, as a program of its own; what it prints goes to a file. Each result
# is told as it comes, and after a failed one Drime is asked at once.
function Invoke-Kit($T, $Base) {
    $script:Step = 'the kit'
    $res = Join-Path $dir 'results.jsonl'
    $outRoot = if ($KitOutRoot) { $KitOutRoot } else { Join-Path $dir 'kit' }
    [void](New-Item -ItemType Directory -Force $outRoot)
    $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $PSScriptRoot 'retest.ps1')`"", '-Drives', '"Drime trial"',
        '-OutRoot', "`"$outRoot`"", '-ResultsFile', "`"$res`"", '-RenameUploadMB', '96')
    $script:Kit = Start-Process powershell.exe -ArgumentList $a -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $dir 'kit-out.txt') -RedirectStandardError (Join-Path $dir 'kit-err.txt')
    [void]$script:Kit.Handle
    $k = @{ Results = New-Object System.Collections.ArrayList; Probes = @{}; Calls = $null; Ended = ''; Last = 'the start' }
    $clock = [Diagnostics.Stopwatch]::StartNew(); $at = 0; $away = 0
    while ($true) {
        $done = $script:Kit.HasExited
        $lines = @()
        if (Test-Path -LiteralPath $res) {
            $fs = New-Object IO.FileStream($res, 'Open', 'Read', 'ReadWrite')
            try { $text = (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Dispose() }
            # Whole lines only: the last one may still be on its way.
            $whole = $text.LastIndexOf("`n") + 1
            if ($whole -gt $at) { $lines = @($text.Substring($at, $whole - $at) -split "`n" | Where-Object { $_ }); $at = $whole }
        }
        foreach ($l in $lines) {
            $r = $l | ConvertFrom-Json
            if ($r.calls) { $k.Calls = $r.calls; continue }
            [void]$k.Results.Add($r)
            $key = Get-TrialKey "$($r.id)" "$($r.drive)"
            Say (Format-TrialRow (Get-Shaped "$($r.status)" 'PASS|FAIL|SKIP|N/A|INCONCLUSIVE') "$($r.id)" ("$($r.drive)" -like '(*') ([double]$r.seconds) "$($r.title)" $words)
            if ($r.status -ne 'FAIL') { $k.Last = $key; continue }
            Say "               why: $(ConvertTo-PublicText "$($r.reason)" $words)"
            $p = Invoke-TrialProbe $T
            $k.Probes[$key] = Get-FailureWords $p $Base
            Say "               $($k.Probes[$key])"
            # Turned away: once more half a minute later, and if it stays so
            # the kit is stopped. A service that says no is not pushed.
            if ($p.Plain -eq 'turned away' -or $p.Rclone -eq 'turned away') {
                Start-Sleep -Seconds 30
                $p = Invoke-TrialProbe $T
                if ($p.Plain -eq 'turned away' -or $p.Rclone -eq 'turned away') { $k.Ended = "Drime stopped answering this machine after check $($k.Last -replace ' all$', ''). What came after it counts as not run."; break }
            }
        }
        if ($k.Ended) { break }
        if ($done -and -not $lines.Count) { break }
        if ($clock.Elapsed.TotalMinutes -gt $KitMinutes) { $k.Ended = "The kit was stopped after $KitMinutes minutes. What came after check $($k.Last -replace ' all$', '') counts as not run."; break }
        if (-not $done) { Start-Sleep -Milliseconds 700 }
    }
    Stop-Kit
    return $k
}

function Stop-Kit {
    if ($script:Kit -and -not $script:Kit.HasExited) {
        [void](Start-TrialTool (Join-Path $env:SystemRoot 'System32\taskkill.exe') @('/PID', "$($script:Kit.Id)", '/T', '/F') 30)
        [void]$script:Kit.WaitForExit(20000)
    }
}

# Everywhere the token was put: gone, and looked for.
function Remove-Copies {
    Stop-Kit
    # Not looked yet what was there before: then nothing was written either.
    if ($null -eq $script:Before) { return 0 }
    if ($script:Touched) {
        Stop-Arborclone
        $exe = Get-Program
        if ($exe) {
            $prog = Split-Path $exe -Parent
            $u = Join-Path $prog 'uninstall.exe'
            if (Test-Path -LiteralPath $u) { try { Start-Process $u -ArgumentList '/S', '/DELETEAPPDATA', "_?=$prog" -Wait } catch { } }
        }
        # Whatever the uninstaller did: the file with the sign-ins goes.
        $f = Join-Path $env:LOCALAPPDATA 'Arborclone\rclone.conf'
        if ($script:Before -notcontains $f) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
    }
    $temp = [IO.Path]::GetTempPath()
    Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    Get-ChildItem -LiteralPath $temp -Filter 'arborclone-kit-*.conf' -File -ErrorAction SilentlyContinue | Where-Object { $script:Before -notcontains $_.FullName } | Remove-Item -Force -ErrorAction SilentlyContinue
    return (Remove-TokenFiles $token (Get-TokenPlaces) $temp $script:Before)
}

function Get-TokenPlaces { @($dir, (Join-Path $env:LOCALAPPDATA 'Arborclone'), (Join-Path $env:LOCALAPPDATA 'app.arborclone.desktop'), $KitOutRoot, $PublicDir | Where-Object { $_ }) }

# ---------------------------------------------------------------------

$exit = 1
$R = @{ Choice = $Part; Machine = $(if ($onGitHub) { 'GitHub' } else { 'test machine' }); When = [DateTime]::UtcNow.ToString('yyyy-MM-dd HH:mm') + ' UTC'; Commit = "$Commit"; Look = @(); Probes = @{}; Extra = @(); Installed = $false }
try {
    if ($token.Length -lt 16 -or $token -match '\s') { throw 'TOLD: There is no token in the secret DRIME_TRIAL_TOKEN, or it has a space or a line break in it.' }
    if (-not (Test-TrialRunName $RunName)) { throw 'TOLD: This run has no number, so it has no folder of its own.' }
    Hide-FromLog (@($token, $token.Substring(0, 16)) + @($token -split '[^A-Za-z0-9]+' | Where-Object { $_.Length -ge 5 }) + @(Get-Encoded $token))
    # What holds the token already is not the trial's, and stays. On GitHub's
    # fresh machine there can be nothing of the kind.
    $script:Step = 'looking for copies of the token'
    $temp = [IO.Path]::GetTempPath()
    $script:Before = @(@(Find-TokenFiles $token (Get-TokenPlaces) $temp) + @(Get-ChildItem -LiteralPath $temp -Filter 'arborclone-kit-*.conf' -File -ErrorAction SilentlyContinue | ForEach-Object FullName) | Select-Object -Unique)
    if ($onGitHub -and $script:Before.Count) { throw "TOLD: $($script:Before.Count) file(s) of this machine held the token before the trial began. Nothing was sent to Drime." }
    [void](New-Item -ItemType Directory -Force $dir)
    Write-Sign ''
    $T = @{
        Token = $token; Run = $RunName; Over = @(); Probes = 0; Dir = $dir; Ordinary = $words
        Web = { param([string]$Path) Invoke-Plain $Path }
        Wait = { param([int]$Sec) Start-Sleep -Seconds $Sec }
        Rclone = { param([string[]]$Arguments, [int]$Sec) Start-TrialTool $Rclone (@('--config', $conf) + $Arguments + @('--retries', '2', '--low-level-retries', '3', '--contimeout', '20s', '--timeout', '60s')) $Sec }
        FixTop = { param([string]$Id) Write-Sign $Id }
        Runs = { Get-GitHubRuns }
        Know = { param($S) $script:Secrets = $S; Hide-FromLog (@($S.Email, $S.Email.Replace('@', '%40'), $S.Email.Substring(0, $S.Email.IndexOf('@')), $S.Number) + @($S.Names) + @($S.Folders)) }
    }
    if ($Part -eq 'CleanUp') {
        $script:Step = 'cleaning up'
        $L = Invoke-TrialCleanUp $T
        foreach ($x in $L.Lines) { Say "- $x" }
        if ($L.Stop) { Say "CLEAN-UP NOT DONE: $($L.Stop)" } else { Say 'CLEAN-UP DONE'; $exit = 0 }
    } else {
        $script:Step = 'looking at Drime'
        $R.Windows = "$([Environment]::OSVersion.Version)"
        $v = Start-TrialTool $Rclone @('version') 30
        if ($v.Out -match 'rclone (v[\d.]+)') { $R.Rclone = $Matches[1] }
        $L = Invoke-TrialLook $T
        $R.Look = @($L.Lines); $R.Stop = $L.Stop
        foreach ($x in $L.Lines) { Say "- $x" }
        if (-not $L.Stop -and $Part -eq 'Checks') {
            $R.Checksum = (Get-FileHash -LiteralPath $Setup -Algorithm SHA256).Hash.ToLowerInvariant()
            $allowed = @($allowed) + $R.Checksum
            $k = $null
            try {
                $exe = Connect-Trial $T
                $s = Ask 'status'
                $R.Arborclone = "$($s.version)"
                Say '- Arborclone is installed and connected to this run''s folder'
                $k = Invoke-Kit $T $L.Base
            } catch {
                $R.Extra += "The trial stopped while $($script:Step): $(ConvertTo-PublicText "$($_.Exception.Message)" $words)"
                Say $R.Extra[-1]
            }
            $R.End = Invoke-TrialProbe $T
            $R.Outcome = Get-TrialOutcome $(if ($k) { @($k.Results) } else { @() })
            if ($k) { $R.Probes = $k.Probes; $R.Calls = $k.Calls; if ($k.Ended) { $R.Extra += $k.Ended; Say $k.Ended } }
        }
        $green = -not $R.Stop -and -not $R.Extra.Count -and ($Part -eq 'Look' -or $R.Outcome.Green)
        if ($R.Stop) { Say "STOPPED: $($R.Stop)" } elseif ($R.Outcome) { Say (Get-TrialResultLine $R.Outcome) } else { Say 'PASSED: Drime answers this machine' }
        # The report, and the look through it. Without the account's own
        # details there is no such look, and so no report.
        $script:Step = 'making the report'
        if ($script:Secrets -and $script:Secrets.Folders.Count) {
            $text = New-TrialReport $R $words (New-TrialPlants).Plants.Count $script:Secrets.Ordinary
            $bytes = [Text.Encoding]::UTF8.GetBytes($text)
            $c = Test-TrialPrivacy $bytes $script:Secrets $allowed
            Say "Privacy check: $($c.Planted) of $($c.Of) planted examples found; $($c.Found.Count) kinds of private things in the report."
            if ($c.Ok -and $PublicDir) {
                [void](New-Item -ItemType Directory -Force $PublicDir)
                [IO.File]::WriteAllBytes((Join-Path $PublicDir 'drime-trial.txt'), $bytes)
                if ($env:GITHUB_OUTPUT) { [IO.File]::AppendAllText($env:GITHUB_OUTPUT, "report=yes`n") }
                if ($env:GITHUB_STEP_SUMMARY) { [IO.File]::AppendAllText($env:GITHUB_STEP_SUMMARY, "``````text`n$text`n```````n") }
                Say 'The report may be uploaded.'
            } else {
                $green = $false
                Say "NO REPORT: nothing is uploaded.$(if ($c.Missed.Count) { " Not found although planted: $(@($c.Missed | Select-Object -Unique) -join ', ')." })$(if ($c.Found.Count) { " In the report: $(@($c.Found | Select-Object -Unique) -join ', ')." })"
            }
        } else { $green = $false; Say 'NO REPORT: what to look for in it isn''t known, so nothing is uploaded.' }
        if ($script:HeldBack) { $green = $false; Say "$($script:HeldBack) line(s) were held back from this log." }
        if ($green) { $exit = 0 }
    }
} catch {
    $m = "$($_.Exception.Message)"
    Say $(if ($m.StartsWith('TOLD: ')) { "STOPPED: $($m.Substring(6))" } else { "STOPPED while $($script:Step): $(ConvertTo-PublicText $m $words)" })
    $exit = 1
} finally {
    try {
        $left = Remove-Copies
        if ($left) { $exit = 1; Say "The token was still in $left file(s) after the clean-up; they are deleted now." }
        else {
            Say (Get-CopiesWords $token ($null -ne $script:Before))
            $stay = @($script:Before | Where-Object { $_ -and (Test-Path -LiteralPath $_) }).Count
            if ($stay) { Say "$stay file(s) that held it before this part began were left alone." }
        }
    } catch { $exit = 1; Say 'Whether every copy of the token on this machine is gone could not be looked at.' }
}
exit $exit
