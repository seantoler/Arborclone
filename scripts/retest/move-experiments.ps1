<#
.SYNOPSIS
  Runs crates/arborclone-provider-windows/examples/move_experiments.rs in
  the Hyper-V test machine: E2 (with a second disk), E7 (another parent
  folder, with things open), E8 (the power cut right after a rename) and E9
  (another disk) of docs/design/MOVE-FOLDER.md.

.DESCRIPTION
  Throwaway folders only, no cloud. The snapshot is restored first and
  again at the end, since E8 really cuts the machine's power: allowed for
  this test only (the owner's decision 6). What a power cut in Hyper-V
  shows: what NTFS had handed to its disk when the machine stopped. This
  PC's own disk cache is not lost, so a real disk could lose more of the
  last moment.

  Build first:
    cargo build -p arborclone-provider-windows --example move_experiments
#>
param(
    [string]$Snapshot = 'Agent - Arborclone alpha.4 installed',
    [string]$VmName = 'Arborclone-Test',
    [int]$PowerCuts = 4,
    [string[]]$What = @('e2', 'e7', 'e9', 'e8'),
    [string]$OutRoot
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
if (-not $OutRoot) { $OutRoot = Join-Path $repo 'target\vm-runs' }
. (Join-Path $PSScriptRoot 'round-helpers.ps1')
$exe = Join-Path $repo 'target\debug\examples\move_experiments.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw 'build the example first (see the top of this script)' }
$out = Join-Path $OutRoot "move-experiments-$((Get-Date).ToString('yyyyMMdd-HHmmss'))"
[void](New-Item -ItemType Directory -Force $out)
function Say([string]$T) { $l = "$((Get-Date).ToString('HH:mm:ss'))  $T"; Write-Host $l; [IO.File]::AppendAllText("$out\run.txt", "$l`r`n") }
$cred = Import-Clixml -LiteralPath (Join-Path $env:USERPROFILE '.arborclone-vm-tester.xml')
function New-Guest([int]$Seconds = 300) {
    $until = (Get-Date).AddSeconds($Seconds); $last = $null
    while ((Get-Date) -lt $until) { try { return New-PSSession -VMName $VmName -Credential $cred -ErrorAction Stop } catch { $last = $_; Start-Sleep -Seconds 3 } }
    throw "no session in the machine in $Seconds s: $($last.Exception.Message)"
}
$dir = 'C:\Users\Public\move-experiments'

# On tester's desktop when there is one (an Explorer window needs it), else
# in the session from the host, as after a power cut.
function Invoke-Experiment($Session, [string]$Arguments, [string]$Name, [int]$Seconds = 600, [switch]$Desktop) {
    $lines = Invoke-Command -Session $Session -ArgumentList $dir, $Arguments, $Name, $Seconds, ([bool]$Desktop) -ScriptBlock {
        param($dir, $a, $name, $seconds, $desktop)
        if (-not $desktop) { $ErrorActionPreference = 'Continue'; & cmd /c "$dir\move_experiments.exe $a 2>&1"; "exit $LASTEXITCODE"; return }
        [IO.File]::WriteAllText("$dir\$name.cmd", "@`"$dir\move_experiments.exe`" $a > `"$dir\$name.txt`" 2>&1`r`n@echo exit %ERRORLEVEL%> `"$dir\$name.done`"`r`n")
        $act = New-ScheduledTaskAction -Execute "$dir\$name.cmd"
        $who = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\$env:USERNAME" -LogonType Interactive -RunLevel Limited
        [void](Register-ScheduledTask -TaskName "move-$name" -Action $act -Principal $who -Force)
        Start-ScheduledTask -TaskName "move-$name"
        $until = (Get-Date).AddSeconds($seconds)
        while (-not (Test-Path "$dir\$name.done") -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 500 }
        Get-Content "$dir\$name.txt"
        if (Test-Path "$dir\$name.done") { Get-Content "$dir\$name.done" } else { 'DID NOT END' }
    }
    [IO.File]::WriteAllLines("$out\$Name.txt", [string[]]@($lines | ForEach-Object { "$_" }))
    Say "$Name ended: $(@($lines)[-1])"
}

# The snapshot restored and started, with the program and a second disk in it.
function Start-Fresh {
    Say "Restoring '$Snapshot'"
    Restore-VMSnapshot -VMName $VmName -Name $Snapshot -Confirm:$false
    if ((Get-VM -Name $VmName).State -ne 'Running') { Start-VM -Name $VmName }
    $g = New-Guest
    Invoke-Command -Session $g -ArgumentList $dir -ScriptBlock {
        param($dir)
        [void](New-Item -ItemType Directory -Force $dir)
        # The second disk, as in the missing-folder check.
        [IO.File]::WriteAllText("$dir\make.txt", "create vdisk file=$dir\other.vhdx maximum=2048 type=expandable`r`nattach vdisk`r`ncreate partition primary`r`nformat fs=ntfs quick label=Other`r`nassign letter=T`r`n")
        $o = & diskpart.exe /s "$dir\make.txt" | Out-String
        if (-not (Test-Path 'T:\')) { throw "the disk was not made: $o" }
        & icacls.exe 'T:\' /grant "${env:USERNAME}:(OI)(CI)F" | Out-Null
    }
    # A clean machine has no Visual C++ runtime: put beside the program.
    $files = @($exe) + @('vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll' | ForEach-Object { Join-Path $env:SystemRoot "System32\$_" } | Where-Object { Test-Path $_ })
    foreach ($f in $files) { Copy-Item -ToSession $g -Path $f -Destination $dir -Force }
    return $g
}

if ((Get-VM -Name $VmName).State -ne 'Off') { throw 'the test machine is not off: something else may be using it' }
if (@(Get-Process cargo, rustc, link -ErrorAction SilentlyContinue).Count) { throw 'something is being built or tested on this PC' }
$need = Get-RoundMemoryNeed -MachineGB 8 -MachineRunning $false
if ((Get-HostFreeGB) -lt $need) { throw "not enough free memory on this PC: $([int](Get-HostFreeGB)) GB free, $need GB needed" }
$s = $null
try {
    $s = Start-Fresh
    if ('e2' -in $What) { Invoke-Experiment $s "e2 $dir\e2 T:\e2" 'e2' -Desktop }
    if ('e9' -in $What) { Invoke-Experiment $s "e9 $dir\e9 T:\e9" 'e9' -Desktop }
    if ('e7' -in $What) { Invoke-Experiment $s "e7 $dir\e7" 'e7' -Desktop }
    if ('e8' -in $What) {
        # 0 is the control: the power cut with no rename ever begun.
        foreach ($n in 0..$PowerCuts) {
            # Each cut on its own: after several in a row Windows starts its
            # repair instead of the desktop.
            Remove-PSSession $s -ErrorAction SilentlyContinue
            Stop-VM -Name $VmName -TurnOff -Force -ErrorAction SilentlyContinue
            $s = Start-Fresh
            $b = "$dir\e8-$n"
            $wait = 700 + 611 * $n
            Invoke-Command -Session $s -ArgumentList $dir, $b, ($n -gt 0) -ScriptBlock {
                param($dir, $b, $go)
                $script:p = Start-Process -FilePath "$dir\move_experiments.exe" -ArgumentList "e8run $b" -PassThru -RedirectStandardOutput "$b.out.txt" -RedirectStandardError "$b.err.txt" -WindowStyle Hidden
                $until = (Get-Date).AddSeconds(90)
                while (-not (Test-Path "$b\ready")) {
                    if ($script:p.HasExited -or (Get-Date) -gt $until) { throw "e8run did not get ready: $(Get-Content "$b.out.txt", "$b.err.txt" | Out-String)" }
                    Start-Sleep -Milliseconds 200
                }
                # What was made before the renames is on the disk for sure.
                Write-VolumeCache -DriveLetter C
                if ($go) { [IO.File]::WriteAllText("$b\go", '') }
            }
            Start-Sleep -Milliseconds $wait
            Stop-VM -Name $VmName -TurnOff -Force
            Say "Power cut $n, $(if ($n) { "about $wait ms into the renames" } else { 'the control, no renames' })"
            Remove-PSSession $s -ErrorAction SilentlyContinue
            Start-VM -Name $VmName
            $s = New-Guest
            Invoke-Experiment $s "e8check $b" "e8-$n"
            Say "   $((Get-Content "$out\e8-$n.txt" | Where-Object { $_ -match 'RESULT|LOOK|written down|the folder is in' }) -join ' |')"
        }
    }
} catch { Say "STOPPED: $($_.Exception.Message)"; throw }
finally {
    if ($s) { Remove-PSSession $s -ErrorAction SilentlyContinue }
    Stop-VM -Name $VmName -TurnOff -Force -ErrorAction SilentlyContinue
    # Nothing a power cut may have harmed is kept.
    Restore-VMSnapshot -VMName $VmName -Name $Snapshot -Confirm:$false
    if ((Get-VM -Name $VmName).State -ne 'Off') { Stop-VM -Name $VmName -TurnOff -Force }
    Say "The machine is off and back at '$Snapshot'. Results: $out"
}
