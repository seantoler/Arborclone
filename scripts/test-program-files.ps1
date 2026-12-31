<#
.SYNOPSIS
  Tests crates/arborclone-app/windows/program-files.nsh: closing Arborclone's
  own programs and naming the others that have a file open (D-102).

.DESCRIPTION
  Not an installer: it builds a small silent NSIS program around that file,
  which looks at, closes or checks one file it is given and writes what it
  found. Everything it works on is a stand-in in a folder of its own under
  the temp folder; it knows Arborclone only as a file name there, so it is
  safe on a computer with Arborclone installed. NSIS is the one `cargo tauri`
  fetched, or -MakeNsis.
#>
param([string]$MakeNsis)
$ErrorActionPreference = 'Stop'
if (-not $MakeNsis) { $MakeNsis = Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA 'tauri\NSIS*\makensis.exe') -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName }
if (-not $MakeNsis) { throw 'no makensis (cargo tauri build fetches it; or name it with -MakeNsis)' }
$repo = Split-Path $PSScriptRoot -Parent
$dir = Join-Path ([IO.Path]::GetTempPath()) "program files test $PID"
$app = Join-Path $dir 'Some long folder name\Arborclone'
$else = Join-Path $dir 'elsewhere'
[void](New-Item -ItemType Directory -Force $app, $else)
$started = New-Object Collections.ArrayList
$bad = 0
function Check([bool]$Ok, [string]$What) { if ($Ok) { Write-Host "ok: $What" } else { Write-Host "FAILED: $What"; $script:bad++ } }
function New-Program([string]$To, [string]$Title) {
    # Keeps the files it is given open (sharing reading), or just runs.
    $src = @'
using System; using System.IO; using System.Threading; using System.Reflection; using System.Collections.Generic;
[assembly: AssemblyTitle("TITLE")]
public static class P { public static void Main(string[] a) {
    var l = new List<FileStream>(); foreach (var f in a) if (f.Length > 0 && f != "-") l.Add(new FileStream(f, FileMode.Open, FileAccess.Read, FileShare.Read));
    File.WriteAllText(Assembly.GetExecutingAssembly().Location + "." + System.Diagnostics.Process.GetCurrentProcess().Id + ".ready", "");
    Thread.Sleep(300000); GC.KeepAlive(l); } }
'@
    Add-Type -OutputAssembly $To -OutputType WindowsApplication -TypeDefinition $src.Replace('TITLE', $Title)
}
function Start-It([string]$Exe, [string]$Hold = '-') {
    $p = Start-Process -FilePath $Exe -ArgumentList "`"$Hold`"" -PassThru
    [void]$started.Add($p)
    $t = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Path -LiteralPath "$Exe.$($p.Id).ready")) { if ($p.HasExited -or $t.Elapsed.TotalSeconds -gt 20) { throw "$Exe did not start" }; Start-Sleep -Milliseconds 50 }
    return $p
}
try {
    $nsi = @'
Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SilentInstall silent
Name "program files test"
OutFile "@DIR@\tool.exe"
!define PRODUCTNAME "Stand-in"
VIProductVersion "1.0.0.0"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "FileDescription" "${PRODUCTNAME}"
VIAddVersionKey "FileVersion" "1.0.0.0"
VIAddVersionKey "LegalCopyright" "none"
!include LogicLib.nsh
!include FileFunc.nsh
!include x64.nsh
!macro WriteErrorToConsole text
  StrCpy $R9 "said: ${text}"
!macroend
Var MultiUser.InstallMode
!include "@REPO@\crates\arborclone-app\windows\program-files.nsh"
Section
  ${GetParameters} $0
  ${GetOptions} $0 "/FILE=" $1
  ${GetOptions} $0 "/OUT=" $2
  ${GetOptions} $0 "/DO=" $3
  StrCpy $4 four ; registers of the caller's stay as they are
  StrCpy $R4 rfour
  StrCpy $AppBlockedFile ""
  ${If} $3 == look
    Push $1
    Call AppLookAtFile
  ${ElseIf} $3 == close
    Push $1
    Call AppCloseOurs
  ${ElseIf} $3 == replace
    Push $1
    Call AppCheckReplaceable
  ${ElseIf} $3 == theirs
    Push $1
    Call AppCheckNotTheirs
  ${ElseIf} $3 == swap
    ; Three files, as the installer does it: the file, then two beside it.
    StrCpy $AppAddedBits 0
    StrCpy $AppNotPutBack 0
    !macro TEST_EACH function
      StrCpy $AppFileBit 1
      !insertmacro APP_PROGRAM_FILE ${function} "$1\a.txt"
      !insertmacro APP_PROGRAM_FILE ${function} "$1\b.txt"
      !insertmacro APP_PROGRAM_FILE ${function} "$1\c.txt"
    !macroend
    !insertmacro TEST_EACH AppSwapIn
    ${If} $AppBlockedFile != ""
      !insertmacro TEST_EACH AppSwapBack
    ${EndIf}
    !insertmacro TEST_EACH AppDropBeside
  ${ElseIf} $3 == window
    ; As the installer does it, with leftovers of a stopped one. What its
    ; window lists comes back (control 1016 of the page).
    StrCpy $AppAddedBits 0
    StrCpy $AppNotPutBack 0
    SetOutPath $1
    !insertmacro TEST_EACH AppDropBeside
    !insertmacro APP_WRITE_BESIDE "" "a.txt" "@DIR@\source.txt"
    !insertmacro APP_WRITE_BESIDE "/a" "b.txt" "@DIR@\source.txt"
    !insertmacro APP_WRITE_BESIDE "/a" "c.txt" "@DIR@\source.txt"
    !insertmacro TEST_EACH AppSwapIn
    !insertmacro TEST_EACH AppDropBeside
    SetOutPath $EXEDIR
    FileOpen $5 $2 w
    FileWriteUTF16LE /BOM $5 ""
    FindWindow $R0 "#32770" "" $HWNDPARENT
    GetDlgItem $R0 $R0 1016
    SendMessage $R0 0x1004 0 0 $R1
    System::Call '*(&w1024) p .R2'
    System::Call '*(i 0, i 0, i 0, i 0, i 0, p R2, i 1024, i 0, i 0) p .R3'
    StrCpy $R5 0
    ${DoWhile} $R5 < $R1
      System::Call 'user32::SendMessageW(p R0, i 0x1073, p R5, p R3)'
      System::Call '*$R2(&w1024 .R6)'
      FileWriteUTF16LE $5 "line$R5=$R6$\r$\n"
      IntOp $R5 $R5 + 1
    ${Loop}
    FileClose $5
    Quit
  ${ElseIf} $3 == uninstaller
    WriteUninstaller $1
  ${EndIf}
  FileOpen $5 $2 w
  FileWriteUTF16LE /BOM $5 "ours=$AppOursCount$\r$\nothers=$AppOthers$\r$\nblocked=$AppBlockedFile$\r$\nwasopen=$AppWasOpen$\r$\nregisters=$4$R4$\r$\nnotputback=$AppNotPutBack$\r$\n"
  FileClose $5
SectionEnd
Section Uninstall
  ; Only so that the uninstaller's half is compiled too.
  Push "x"
  Call un.AppCloseOurs
  Push "x"
  Call un.AppDeleteFile
  Push "x"
  Call un.AppDeleteLeftFile
  Push "x"
  Call un.AppDropBeside
SectionEnd
Section
  Goto over
  WriteUninstaller "$EXEDIR\never.exe"
  over:
SectionEnd
'@
    [IO.File]::WriteAllText("$dir\tool.nsi", ($nsi.Replace('@DIR@', $dir).Replace('@REPO@', $repo).Replace('!define PRODUCTNAME "Stand-in"', "!define PRODUCTNAME `"Stand-in`"`r`n!define MAINBINARYNAME `"Arborclone`"")), (New-Object Text.UTF8Encoding $true))
    # The same with its window, which stays outside the screen.
    $tool = [IO.File]::ReadAllText("$dir\tool.nsi")
    $window = @'
Function .onGUIInit
  System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i -20000, i -20000, i 0, i 0, i 0x15)'
FunctionEnd
AutoCloseWindow true
Page instfiles
'@
    [IO.File]::WriteAllText("$dir\window.nsi", $tool.Replace('SilentInstall silent', $window).Replace("$dir\tool.exe", "$dir\window.exe"), (New-Object Text.UTF8Encoding $true))
    [IO.File]::WriteAllText("$dir\source.txt", 'new')
    foreach ($n in 'tool', 'window') {
        $o = & $MakeNsis /V2 "$dir\$n.nsi" 2>&1 | Out-String
        if ($LASTEXITCODE -ne 0) { throw "makensis: $o" }
        if ($o.Trim()) { Write-Host $o.Trim() }
    }
    function Run([string]$Do, [string]$File, [string]$With = 'tool') {
        $out = "$dir\out.txt"; Remove-Item $out -Force -ErrorAction SilentlyContinue
        $p = Start-Process "$dir\$With.exe" -ArgumentList "/DO=$Do /FILE=`"$File`" /OUT=`"$out`"" -PassThru
        [void]$p.Handle
        if (-not $p.WaitForExit(90000)) { $p | Stop-Process -Force; throw "$Do did not end" }
        $h = @{ exit = $p.ExitCode }
        foreach ($l in [IO.File]::ReadAllLines($out)) { $k, $v = $l -split '=', 2; $h[$k] = $v }
        return $h
    }
    $exe = "$app\Arborclone.exe"
    New-Program $exe 'Arborclone'
    New-Program "$else\Backup Helper.exe" 'Backup Helper'
    New-Program "$else\Other.exe" 'Scanner'
    Copy-Item $exe "$else\Arborclone.exe"

    $r = Run look $exe
    Check ($r.ours -eq '0' -and $r.others -eq '') "nobody has the file open (ours $($r.ours), others '$($r.others)')"
    Check ($r.registers -eq 'fourrfour') "registers are kept ($($r.registers))"
    $r = Run look "$app\not there.exe"
    Check ($r.ours -eq '0' -and $r.others -eq '' -and $r.exit -eq 0) 'a file that is not there'

    # A folder without Arborclone.exe: which files are another program's.
    $left = "$else\uninstall.exe"
    [void](Run uninstaller $left)
    Check ((Get-Item $left).VersionInfo.ProductName -eq 'Stand-in') 'an uninstaller of ours says whose it is'
    $r = Run theirs $left
    Check ($r.blocked -eq '' -and $r.registers -eq 'fourrfour') "an uninstaller of ours, left alone, is ours ('$($r.blocked)')"
    $r = Run theirs "$else\Other.exe"
    Check ($r.blocked -eq "$else\Other.exe") "another program's file is theirs ('$($r.blocked)')"
    [IO.File]::WriteAllText("$else\plain.exe", 'no program at all')
    $r = Run theirs "$else\plain.exe"
    Check ($r.blocked -eq "$else\plain.exe") "a file that says nothing is theirs ('$($r.blocked)')"
    $r = Run theirs "$else\not there.exe"
    Check ($r.blocked -eq '') 'a file that is not there belongs to nobody'

    # New files take the places of the old ones, all or none (D-137).
    $swap = Join-Path $dir 'swap'
    function Reset-Swap([string[]]$Old) {
        Remove-Item -LiteralPath $swap -Recurse -Force -ErrorAction SilentlyContinue
        [void](New-Item -ItemType Directory $swap)
        foreach ($n in $Old) { [IO.File]::WriteAllText("$swap\$n.txt", "old $n") }
        foreach ($n in 'a', 'b', 'c') { [IO.File]::WriteAllText("$swap\$n.txt.update-new", "new $n") }
    }
    function Get-Swap { @(Get-ChildItem -LiteralPath $swap | Sort-Object Name | ForEach-Object { "$($_.Name)=$([IO.File]::ReadAllText($_.FullName))" }) -join '; ' }
    Reset-Swap 'a', 'b', 'c'
    [IO.File]::WriteAllText("$swap\b.txt.update-old", 'of an earlier, stopped install')
    $r = Run swap $swap
    Check ($r.blocked -eq '' -and $r.registers -eq 'fourrfour' -and (Get-Swap) -eq 'a.txt=new a; b.txt=new b; c.txt=new c') "all three are new ($(Get-Swap))"
    Reset-Swap 'a', 'c'
    $r = Run swap $swap
    Check ($r.blocked -eq '' -and (Get-Swap) -eq 'a.txt=new a; b.txt=new b; c.txt=new c') "also one that was not there before ($(Get-Swap))"
    Reset-Swap 'a', 'c'
    $h = [IO.File]::Open("$swap\c.txt", 'Open', 'Read', 'Read')
    try { $r = Run swap $swap } finally { $h.Close() }
    Check ($r.blocked -eq "$swap\c.txt" -and $r.notputback -eq '0' -and (Get-Swap) -eq 'a.txt=old a; c.txt=old c') "one that is held takes the others back ($(Get-Swap))"
    # The power fails between two swaps: each file is a whole one.
    Reset-Swap 'a', 'b', 'c'
    Remove-Item "$swap\c.txt.update-new"
    $r = Run swap $swap
    Check ($r.blocked -eq "$swap\c.txt" -and (Get-Swap) -eq 'a.txt=old a; b.txt=old b; c.txt=old c') "one that is missing takes the others back ($(Get-Swap))"

    # The window names the files as the person knows them.
    Reset-Swap 'a', 'b'
    [IO.File]::WriteAllText("$swap\b.txt.update-old", 'of an earlier, stopped install')
    $r = Run window $swap window
    $said = @($r.Keys | Where-Object { $_ -like 'line*' } | Sort-Object { [int]($_ -replace 'line') } | ForEach-Object { $r[$_] })
    Check ((Get-Swap) -eq 'a.txt=new; b.txt=new; c.txt=new') "written and swapped with the window open ($(Get-Swap))"
    Check (-not @($said -like '*.update-*').Count) "the window shows no working name ($($said -join '; '))"
    Check (@('a.txt', 'b.txt', 'c.txt' | Where-Object { $said -contains "Extract: $_" }).Count -eq 3) 'and names each file it writes'

    $a = Start-It $exe; $b = Start-It $exe
    $other = Start-It "$else\Backup Helper.exe" $exe
    $scan = Start-It "$else\Other.exe" $exe
    # The same name, from another folder: another copy, not this one.
    $copy = Start-It "$else\Arborclone.exe" $exe
    $r = Run look $exe
    Check ($r.ours -eq '2') "both of ours are found (found $($r.ours))"
    Check ($r.others -like '*Backup Helper*' -and $r.others -like '*Scanner*' -and $r.others -like '*Arborclone*') "the others are named: $($r.others)"
    Check (-not $a.HasExited -and -not $b.HasExited) 'looking closes nothing'
    # The same file by its short name, and through a junction.
    $short = (New-Object -ComObject Scripting.FileSystemObject).GetFile($exe).ShortPath
    $r = Run look $short
    Check ($r.ours -eq '2') "found by the short name $short (found $($r.ours))"
    [void](New-Item -ItemType Junction -Path "$dir\junction" -Target $app)
    $r = Run look "$dir\junction\Arborclone.exe"
    Check ($r.ours -eq '2') "found through a junction (found $($r.ours))"

    $t = [Diagnostics.Stopwatch]::StartNew()
    $r = Run close $exe
    Check ($a.HasExited -and $b.HasExited -and $r.ours -eq '0' -and $r.wasopen -eq '1') "ours are closed (left $($r.ours); $([int]$t.Elapsed.TotalSeconds) s)"
    Check (-not $other.HasExited -and -not $scan.HasExited -and -not $copy.HasExited) 'the others still run'
    $r = Run replace $exe
    Check ($r.blocked -eq $exe -and $r.others -like '*Backup Helper*') "held, so not to be replaced; by $($r.others)"
    foreach ($p in $other, $scan, $copy) { $p | Stop-Process -Force; [void]$p.WaitForExit(5000) }
    $r = Run replace $exe
    Check ($r.blocked -eq '') "free again ('$($r.blocked)')"
    Check ((Get-Item $exe).Length -gt 0) 'and still whole'
    # Many at once: more than the first list has room for.
    $many = @(1..12 | ForEach-Object { Start-It $exe })
    $r = Run close $exe
    Check ($r.ours -eq '0' -and -not @($many | Where-Object { -not $_.HasExited }).Count) 'twelve at once are closed'
} finally {
    foreach ($p in $started) { if (-not $p.HasExited) { $p | Stop-Process -Force -ErrorAction SilentlyContinue; [void]$p.WaitForExit(5000) } }
    if (Test-Path "$dir\junction") { [IO.Directory]::Delete("$dir\junction") }
    Start-Sleep -Milliseconds 300
    Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
}
if ($bad) { throw "$bad check(s) failed" }
Write-Host 'program-files.nsh: all checks passed'
