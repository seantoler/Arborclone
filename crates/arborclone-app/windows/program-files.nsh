; Arborclone's own: closing Arborclone, and removing or replacing its files
; while another program has one of them open (D-102). Included by
; installer.nsi, for the installer and the uninstaller.
;
; Up to 0.1.0-alpha.4 every program that had Arborclone.exe open was taken
; for Arborclone: Windows' Restart Manager was asked who uses the file and
; told to close them all. A virus scanner or a backup program that holds the
; file was closed by force, and one that cannot be closed (a service of the
; system's) stopped the uninstall for good with "Arborclone is still open".
;
; Now: "ours" is a process whose program file is that very file. Only
; those are closed, by process, never by file. Everyone else is only named.
;
; Checked by scripts\retest\uninstall-check.ps1 in the test machine and
; scripts\test-program-files.ps1.

; The other programs that have the file open, by the names Windows gives
; them ("Backup Helper, File Explorer"); empty when there are none.
Var AppOthers
; How many processes of ours run from the file.
Var AppOursCount
; Their RM_UNIQUE_PROCESS records, for the Restart Manager.
Var AppOursList
; 1 once a process of ours was found running (to start it again when an
; install over it is given up).
Var AppWasOpen
; The file that cannot be replaced, or that stays until the restart.
Var AppBlockedFile
; Who has the files open that stay until the restart.
Var AppLeftBy
; Which of the program files stay until the restart: a bit for each, in
; the order of APP_EACH_PROGRAM_FILE, and the bit of the next file.
Var AppLeftBits
Var AppFileBit

!define /ifndef APP_ERROR_MORE_DATA 234
!define APP_RM_PROCESS_INFO_SIZE 668
!define APP_RM_UNIQUE_PROCESS_SIZE 12
!define APP_ONCE_KEY "Software\Microsoft\Windows\CurrentVersion\RunOnce"

!macro APP_PROGRAM_FILE_FUNCTIONS un
; The path Windows itself uses for a file, whichever way it was written
; (short names, junctions). Path on the stack, answer on the stack; an
; unreachable file's path stays as it is.
Function ${un}AppFinalPath
  Exch $0
  Push $1
  Push $2
  Push $3
  StrCpy $2 ""
  ; No access asked for: this works on a file someone holds, too.
  System::Call 'kernel32::CreateFileW(w r0, i 0, i 7, p 0, i 3, i 0x02000000, p 0) p .r1'
  ${If} $1 <> -1
    System::Call 'kernel32::GetFinalPathNameByHandleW(p r1, w .r2, i ${NSIS_MAX_STRLEN}, i 0) i .r3'
    System::Call 'kernel32::CloseHandle(p r1)'
    ${If} $3 > 0
    ${AndIf} $3 < ${NSIS_MAX_STRLEN}
      StrCpy $0 $2
    ${EndIf}
  ${EndIf}
  Pop $3
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; The name of a process's program file, without its folder; this can be
; asked about every process. Process id on the stack, answer on the stack.
Function ${un}AppExeName
  Exch $0
  Push $1
  Push $2
  Push $3
  Push $4
  StrCpy $4 ""
  System::Call 'kernel32::CreateToolhelp32Snapshot(i 2, i 0) p .r1'
  ${If} $1 <> -1
    ; PROCESSENTRY32W of a 32-bit program: 556 bytes, the id at 8, the
    ; name at 36.
    System::Alloc 556
    Pop $2
    System::Call '*$2(i 556)'
    System::Call 'kernel32::Process32FirstW(p r1, p r2) i .r3'
    ${DoWhile} $3 <> 0
      System::Call '*$2(i, i, i .r3)'
      ${If} $3 = $0
        IntOp $3 $2 + 36
        System::Call '*$3(&w260 .r4)'
        ${ExitDo}
      ${EndIf}
      System::Call 'kernel32::Process32NextW(p r1, p r2) i .r3'
    ${Loop}
    System::Free $2
    System::Call 'kernel32::CloseHandle(p r1)'
  ${EndIf}
  StrCpy $0 $4
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; Who has the file on the stack open: fills $AppOursCount, $AppOursList
; and $AppOthers. Closes nothing.
Function ${un}AppLookAtFile
  Exch $0
  Push $1 ; the session
  Push $2 ; how many there are
  Push $3 ; how many the list has room for, then holds
  Push $4 ; the list
  Push $5 ; the entry looked at, by number
  Push $6 ; and where it is
  Push $7 ; its process id
  Push $8 ; its name
  Push $9 ; the file, as Windows writes it
  Push $R0 ; this process
  Push $R1 ; answers
  Push $R2 ; its program file
  Push $R3
  Push $R4
  Push $R5
  StrCpy $AppOthers ""
  StrCpy $AppOursCount 0
  ${If} $AppOursList <> 0
    System::Free $AppOursList
  ${EndIf}
  StrCpy $AppOursList 0
  StrCpy $4 0
  StrCpy $3 0
  Push $0
  Call ${un}AppFinalPath
  Pop $9
  System::Call 'kernel32::GetCurrentProcessId() i .R0'
  System::Call 'RSTRTMGR::RmStartSession(*i .r1, i 0, w .r8) i .R1'
  ${If} $R1 = 0
    System::Call 'RSTRTMGR::RmRegisterResources(i r1, i 1, *w r0, i 0, p 0, i 0, p 0) i .R1'
    ${If} $R1 = 0
      StrCpy $5 0
      ${Do}
        System::Call 'RSTRTMGR::RmGetList(i r1, *i .r2, *i r3 .r3, p r4, *i .r8) i .R1'
        ; More programs than there is room for (at first: any at all).
        ${If} $R1 <> ${APP_ERROR_MORE_DATA}
        ${OrIf} $5 > 5
          ${ExitDo}
        ${EndIf}
        ${If} $4 <> 0
          System::Free $4
        ${EndIf}
        IntOp $3 $2 + 8
        IntOp $R2 $3 * ${APP_RM_PROCESS_INFO_SIZE}
        System::Alloc $R2
        Pop $4
        IntOp $5 $5 + 1
      ${Loop}
      ${If} $R1 <> 0
        StrCpy $3 0
      ${EndIf}
      ${If} $3 > 0
        IntOp $R2 $3 * ${APP_RM_UNIQUE_PROCESS_SIZE}
        System::Alloc $R2
        Pop $AppOursList
      ${EndIf}
      StrCpy $5 0
      ${DoWhile} $5 < $3
        IntOp $6 $5 * ${APP_RM_PROCESS_INFO_SIZE}
        IntOp $6 $6 + $4
        System::Call '*$6(i .r7, l, &w256 .r8)'
        IntOp $5 $5 + 1
        ${If} $7 = $R0
        ${OrIf} $7 = 0
          ${Continue}
        ${EndIf}
        ; Its program file (PROCESS_QUERY_LIMITED_INFORMATION is enough).
        StrCpy $R2 ""
        System::Call 'kernel32::OpenProcess(i 0x1000, i 0, i r7) p .R3'
        ${If} $R3 <> 0
          System::Call 'kernel32::QueryFullProcessImageNameW(p R3, i 0, w .R2, *i ${NSIS_MAX_STRLEN}) i .R4'
          System::Call 'kernel32::CloseHandle(p R3)'
          ${If} $R4 = 0
            StrCpy $R2 ""
          ${EndIf}
        ${EndIf}
        StrCpy $R5 0
        ${If} $R2 != ""
          Push $R2
          Call ${un}AppFinalPath
          Pop $R3
          ${If} $R3 == $9
            StrCpy $R5 1
          ${EndIf}
        ${Else}
          ; Another person's, and this has no rights to look at it: it is
          ; ours if it is a program of the file's name that has the file
          ; open.
          Push $7
          Call ${un}AppExeName
          Pop $R2
          StrLen $R3 $R2
          ${If} $R3 > 0
            IntOp $R3 $R3 + 1
            StrCpy $R3 $9 "" -$R3
            ${If} $R3 == "\$R2"
              StrCpy $R5 1
            ${EndIf}
          ${EndIf}
        ${EndIf}
        ${If} $R5 = 1
          System::Call '*$6(i .R2, i .R3, i .R4)'
          IntOp $R5 $AppOursCount * ${APP_RM_UNIQUE_PROCESS_SIZE}
          IntOp $R5 $R5 + $AppOursList
          System::Call '*$R5(i R2, i R3, i R4)'
          IntOp $AppOursCount $AppOursCount + 1
        ${Else}
          ${If} $8 == ""
            Push $7
            Call ${un}AppExeName
            Pop $8
          ${EndIf}
          ${If} $8 == ""
            StrCpy $8 "a program without a name (process $7)"
          ${EndIf}
          ; Each name once, and no more than fit on a line.
          Push "$8"
          Push "$AppOthers"
          Call ${un}AppAddName
          Pop $AppOthers
        ${EndIf}
      ${Loop}
    ${EndIf}
    System::Call 'RSTRTMGR::RmEndSession(i r1)'
  ${EndIf}
  ${If} $4 <> 0
    System::Free $4
  ${EndIf}
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
  Pop $R1
  Pop $R0
  Pop $9
  Pop $8
  Pop $7
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; Adds a name to a list "A, B" if it is not in it. List on top of the
; stack, the name under it; the new list is the answer.
Function ${un}AppAddName
  Exch $0 ; the list
  Exch
  Exch $1 ; the name
  Push $2
  Push $3
  Push $4
  ${If} $0 == ""
    StrCpy $0 $1
  ${ElseIf} $1 != ""
    StrLen $2 ", $1, "
    StrCpy $3 0
    ${Do}
      StrCpy $4 ", $0, " $2 $3
      ${If} $4 == ", $1, "
        ${ExitDo}
      ${EndIf}
      StrLen $4 $4
      ${If} $4 < $2
        StrLen $4 $0
        ${If} $4 < 200
          StrCpy $0 "$0, $1"
        ${EndIf}
        ${ExitDo}
      ${EndIf}
      IntOp $3 $3 + 1
    ${Loop}
  ${EndIf}
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; Closes our own programs that run from the file on the stack, and waits up
; to 20 seconds until they have ended. $AppOursCount is what is left.
Function ${un}AppCloseOurs
  Exch $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  StrCpy $5 0
  ${Do}
    Push $0
    Call ${un}AppLookAtFile
    ${If} $AppOursCount = 0
    ${OrIf} $5 > 60
      ${ExitDo}
    ${EndIf}
    StrCpy $AppWasOpen 1
    ${If} $5 = 0
      ; As Windows does when it shuts down: asked first, then ended.
      System::Call 'RSTRTMGR::RmStartSession(*i .r1, i 0, w .r2) i .r3'
      ${If} $3 = 0
        System::Call 'RSTRTMGR::RmRegisterResources(i r1, i 0, p 0, i $AppOursCount, p $AppOursList, i 0, p 0) i .r3'
        ${If} $3 = 0
          System::Call 'RSTRTMGR::RmShutdown(i r1, i 1, p 0) i .r3'
        ${EndIf}
        System::Call 'RSTRTMGR::RmEndSession(i r1)'
      ${EndIf}
    ${ElseIf} $5 = 10
      ; Not closed that way (another person's session, say): ended.
      StrCpy $4 0
      ${DoWhile} $4 < $AppOursCount
        IntOp $1 $4 * ${APP_RM_UNIQUE_PROCESS_SIZE}
        IntOp $1 $1 + $AppOursList
        System::Call '*$1(i .r2)'
        System::Call 'kernel32::OpenProcess(i 1, i 0, i r2) p .r3'
        ${If} $3 <> 0
          System::Call 'kernel32::TerminateProcess(p r3, i 1)'
          System::Call 'kernel32::CloseHandle(p r3)'
        ${EndIf}
        IntOp $4 $4 + 1
      ${Loop}
    ${EndIf}
    Sleep 250
    IntOp $5 $5 + 1
  ${Loop}
  ClearErrors
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd
!macroend

!insertmacro APP_PROGRAM_FILE_FUNCTIONS ""
!insertmacro APP_PROGRAM_FILE_FUNCTIONS "un."

; Close a program called `name` that runs from `executablePath`, without
; asking (N1 of the 6 Dec retest; D-046): the person has pressed Install or
; Uninstall already, and nothing is lost, the sync state is kept in a
; database that survives being stopped at any moment. "Still open" is said
; only when a process of that very file is still running.
!macro AppCloseNamed executablePath name
  DetailPrint "Closing ${name}."
  Push "${executablePath}"
  !ifdef __UNINSTALL__
    Call un.AppCloseOurs
  !else
    Call AppCloseOurs
  !endif
  ${If} $AppOursCount > 0
    ${If} ${Silent}
      !insertmacro WriteErrorToConsole "${name} is still open and could not be closed.$\n"
      Abort
    ${EndIf}
    !ifdef __UNINSTALL__
      Abort "${name} is still open and could not be closed. Choose Quit from its icon next to the clock, then try again."
    !else
      !insertmacro APP_STOP_INSTALL "${name} is still open and could not be closed. Choose Quit from its icon next to the clock, then try again."
    !endif
  ${EndIf}
!macroend

!macro AppCloseApp executablePath
  !insertmacro AppCloseNamed "${executablePath}" "${PRODUCTNAME}"
!macroend

; Wait until a program file is no longer in use (up to 15 seconds). rclone
; ends a moment after the app that started it, and a file deleted or
; replaced before then stays behind (N6 of the 6 Dec retest).
!macro AppWaitUntilFree file
  Push $R8
  Push $R9
  StrCpy $R8 0
  ${DoWhile} ${FileExists} "${file}"
    ClearErrors
    FileOpen $R9 "${file}" a
    ${IfNot} ${Errors}
      FileClose $R9
      ${ExitDo}
    ${EndIf}
    IntOp $R8 $R8 + 1
    ${IfThen} $R8 > 60 ${|} ${ExitDo} ${|}
    Sleep 250
  ${Loop}
  ClearErrors
  Pop $R9
  Pop $R8
!macroend

; ---------------------------------------------------------------------
; Installing

; Whether the file on the stack can be replaced; if not, $AppBlockedFile is
; its path and $AppOthers who has it open. A file is often held for a
; moment (Windows looks at a new program, Explorer reads its icon), so
; this looks for 5 seconds. A file found before stays.
Function AppCheckReplaceable
  Exch $0
  Push $1
  Push $2
  ${If} $AppBlockedFile == ""
  ${AndIf} ${FileExists} "$0"
    StrCpy $2 0
    ${Do}
      SetFileAttributes "$0" NORMAL
      ClearErrors
      FileOpen $1 "$0" a
      ${IfNot} ${Errors}
        FileClose $1
        ${ExitDo}
      ${EndIf}
      ${If} $2 > 20
        Push "$0"
        Call AppLookAtFile
        StrCpy $AppBlockedFile "$0"
        ${ExitDo}
      ${EndIf}
      IntOp $2 $2 + 1
      Sleep 250
    ${Loop}
  ${EndIf}
  ClearErrors
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; The new files are written beside the old ones first, while Arborclone
; still runs, and then take their places one by one, each in a single step
; of Windows (D-137). Until the last has its place, the old ones are kept
; beside them, so that a swap that is refused takes back those before it.
; Stopped at any moment, every program file is a whole one, and the helper
; of an update (update\job.rs) puts the old ones back. The endings are
; also in job.rs.
!define APP_NEW ".update-new"
!define APP_OLD ".update-old"
; Files that had no old one: a bit for each, in the order they are swapped.
Var AppAddedBits
; 1 when an old file could not be put back.
Var AppNotPutBack

; Writes the new file `name` beside the old one. The window names it as the
; person knows it, not by the ending it has until it takes its place.
; `flags`: /a, or nothing.
!macro APP_WRITE_BESIDE flags name source
  DetailPrint "$(^Extract)${name}"
  SetDetailsPrint none
  File ${flags} "/oname=${name}${APP_NEW}" "${source}"
  SetDetailsPrint both
!macroend

; The new file of the program file on the stack takes its place.
; $AppBlockedFile is the first that can't; none is touched after it.
Function AppSwapIn
  Exch $0
  Push $1
  Push $2
  Push $3
  ${If} $AppBlockedFile == ""
    SetDetailsPrint none
    Delete "$0${APP_OLD}"
    SetDetailsPrint both
    StrCpy $1 1
    ${If} ${FileExists} "$0"
      ; A second name of the same file costs no time and no room; where the
      ; disk has no such names, a copy.
      System::Call 'kernel32::CreateHardLinkW(w "$0${APP_OLD}", w r0, p 0) i .r1'
      ${If} $1 = 0
        System::Call 'kernel32::CopyFileW(w r0, w "$0${APP_OLD}", i 0) i .r1'
      ${EndIf}
    ${Else}
      IntOp $AppAddedBits $AppAddedBits | $AppFileBit
    ${EndIf}
    ${If} $1 <> 0
      StrCpy $2 0
      ${Do}
        ; Replaces what is there, and is done only when it is on the disk.
        System::Call 'kernel32::MoveFileExW(w "$0${APP_NEW}", w r0, i 9) i .r1'
        ${If} $1 <> 0
        ${OrIf} $2 > 20
          ${ExitDo}
        ${EndIf}
        IntOp $2 $2 + 1
        Sleep 250
      ${Loop}
    ${EndIf}
    ${If} $1 = 0
      Push "$0"
      Call AppLookAtFile
      StrCpy $AppBlockedFile "$0"
    ${EndIf}
  ${EndIf}
  ClearErrors
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; The old file of the program file on the stack has its place again. Only
; for one that was swapped: a new file that still waits was not.
Function AppSwapBack
  Exch $0
  Push $1
  Push $2
  ${IfNot} ${FileExists} "$0${APP_NEW}"
    StrCpy $2 0
    ${Do}
      StrCpy $1 1
      ${If} ${FileExists} "$0${APP_OLD}"
        System::Call 'kernel32::MoveFileExW(w "$0${APP_OLD}", w r0, i 9) i .r1'
      ${Else}
        IntOp $1 $AppAddedBits & $AppFileBit
        ${If} $1 <> 0
          Delete "$0"
        ${EndIf}
        StrCpy $1 1
        ${If} ${FileExists} "$0"
          IntOp $1 $AppAddedBits & $AppFileBit
          IntOp $1 $1 !
        ${EndIf}
      ${EndIf}
      ${If} $1 <> 0
        ${ExitDo}
      ${EndIf}
      ${If} $2 > 20
        StrCpy $AppNotPutBack 1
        ${ExitDo}
      ${EndIf}
      IntOp $2 $2 + 1
      Sleep 250
    ${Loop}
  ${EndIf}
  ClearErrors
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

!macro APP_DROP_FUNCTION un
; What lies beside the program file on the stack goes: a new one that was
; not used, and the old one.
Function ${un}AppDropBeside
  Exch $0
  ; Nobody knows these files, so the window doesn't name them.
  SetDetailsPrint none
  ; An old file that could not be put back stays, for the helper.
  !if "${un}" == ""
    ${If} $AppNotPutBack <> 1
      Delete "$0${APP_OLD}"
    ${EndIf}
  !else
    Delete "$0${APP_OLD}"
  !endif
  Delete "$0${APP_NEW}"
  SetDetailsPrint both
  ClearErrors
  Pop $0
FunctionEnd
!macroend
!insertmacro APP_DROP_FUNCTION ""
!insertmacro APP_DROP_FUNCTION "un."

; Before a new install: a file in the chosen folder that would be
; overwritten now and deleted by an uninstall later. Only for a folder
; that Arborclone is not in: with an Arborclone.exe in it, or with a file of
; ours waiting there for a restart, it is ours. So is an uninstaller of ours
; that was left alone there: one run in its own place cannot delete itself.
Function AppCheckNotTheirs
  Exch $0
  Push $1
  ${If} $AppBlockedFile == ""
  ${AndIf} ${FileExists} "$0"
    Push "$0"
    Call AppProductOf
    Pop $1
    ${If} $1 != "${PRODUCTNAME}"
      StrCpy $AppBlockedFile "$0"
    ${EndIf}
  ${EndIf}
  Pop $1
  Pop $0
FunctionEnd

; The product a program file says it belongs to; empty if it does not say.
; Path on the stack, answer on the stack.
Function AppProductOf
  Exch $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  StrCpy $5 ""
  System::Call 'version::GetFileVersionInfoSizeW(w r0, p 0) i .r1'
  ${If} $1 > 0
    System::Alloc $1
    Pop $2
    System::Call 'version::GetFileVersionInfoW(w r0, i 0, i r1, p r2) i .r3'
    ${If} $3 <> 0
      ; The language and code page of its texts come first.
      System::Call 'version::VerQueryValueW(p r2, w "\VarFileInfo\Translation", *p .r3, *i .r4) i .r1'
      ${If} $1 <> 0
      ${AndIf} $4 >= 4
        System::Call '*$3(&i2 .r1, &i2 .r4)'
        IntFmt $1 "%04x" $1
        IntFmt $4 "%04x" $4
        System::Call 'version::VerQueryValueW(p r2, w "\StringFileInfo\$1$4\ProductName", *p .r3, *i .r4) i .r1'
        ${If} $1 <> 0
        ${AndIf} $4 > 0
          System::Call '*$3(&w${NSIS_MAX_STRLEN} .r5)'
        ${EndIf}
      ${EndIf}
    ${EndIf}
    System::Free $2
  ${EndIf}
  StrCpy $0 $5
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; ---------------------------------------------------------------------
; Uninstalling

; Deletes the program file on the stack. Held by another program, it is
; tried for 5 seconds; then it stays until the restart, and who has it is
; remembered for what the uninstaller says at its end.
Function un.AppDeleteFile
  Exch $0
  Push $1
  StrCpy $1 0
  ${DoWhile} ${FileExists} "$0"
    SetFileAttributes "$0" NORMAL
    Delete "$0"
    ${IfNot} ${FileExists} "$0"
      ${ExitDo}
    ${EndIf}
    ${If} $1 > 20
      Push "$0"
      Call un.AppLookAtFile
      Push "$AppOthers"
      Push "$AppLeftBy"
      Call un.AppAddName
      Pop $AppLeftBy
      ${If} $AppBlockedFile == ""
        StrCpy $AppBlockedFile "$0"
      ${EndIf}
      IntOp $AppLeftBits $AppLeftBits | $AppFileBit
      ${If} $MultiUser.InstallMode == "AllUsers"
        ; Windows removes it at the restart, before anything can open it.
        Delete /REBOOTOK "$0"
      ${EndIf}
      ${ExitDo}
    ${EndIf}
    IntOp $1 $1 + 1
    Sleep 250
  ${Loop}
  ClearErrors
  Pop $1
  Pop $0
FunctionEnd

; Before anything is removed: whether the program can be started, which it
; must be to release the Arborclone folder. Another program that lets no one
; read the file keeps it from starting. $AppBlockedFile is then the file
; and $AppOthers who has it.
Function un.AppCheckStartable
  Push $0
  Push $1
  StrCpy $AppBlockedFile ""
  StrCpy $1 0
  ${DoWhile} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ClearErrors
    FileOpen $0 "$INSTDIR\${MAINBINARYNAME}.exe" r
    ${IfNot} ${Errors}
      FileClose $0
      ${ExitDo}
    ${EndIf}
    ${If} $1 > 20
      Push "$INSTDIR\${MAINBINARYNAME}.exe"
      Call un.AppLookAtFile
      StrCpy $AppBlockedFile "$INSTDIR\${MAINBINARYNAME}.exe"
      ${ExitDo}
    ${EndIf}
    IntOp $1 $1 + 1
    Sleep 250
  ${Loop}
  ClearErrors
  Pop $1
  Pop $0
FunctionEnd

; At the next sign-in after such an uninstall (just for this person, whom
; Windows does not let leave a file to be removed at the restart):
; `uninstall.exe /S /LEFT=<bits>`. Deletes a file that was left, by its
; bit, and nothing else in that folder.
Function un.AppDeleteLeftFile
  Exch $0
  Push $1
  IntOp $1 $AppLeftBits & $AppFileBit
  ${If} $1 <> 0
  ${AndIf} ${FileExists} "$0"
    Delete "$0"
    ${If} ${FileExists} "$0"
      StrCpy $AppBlockedFile "$0"
    ${EndIf}
  ${EndIf}
  ClearErrors
  Pop $1
  Pop $0
FunctionEnd

; One program file, through `function`, with its bit.
!macro APP_PROGRAM_FILE function file
  Push "${file}"
  Call ${function}
  IntOp $AppFileBit $AppFileBit << 1
!macroend
