; Arborclone's additions to Tauri's NSIS installer (DECISIONS.md D-036).
;
; Before the program files are removed, `Arborclone.exe --uninstall` stops the
; service and releases the Arborclone folder: files with content on this
; computer stay as ordinary files, cloud-only placeholders go, and the
; folder's registration with Windows is removed. It never starts rclone, so
; nothing in any cloud is written or deleted. The person's own rclone file
; is left alone; Arborclone's sign-ins are in its data (D-090).
;
; Not when updating: an update keeps the folder and its registration. An
; install over an existing copy always uninstalls it with /UPDATE (see
; windows\reinstall.nsh), and Arborclone's settings and sync history are
; deleted only when the uninstaller's box is ticked (D-044).

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ; The program has to be able to start, or its folder would stay
    ; registered with Windows and nothing could release it any more (D-102).
    ${Do}
      Call un.AppCheckStartable
      ${If} $AppBlockedFile == ""
        ${ExitDo}
      ${EndIf}
      ${If} $AppOthers == ""
        StrCpy $AppOthers "Another program"
      ${EndIf}
      ${If} ${Silent}
      ${OrIf} $PassiveMode = 1
        !insertmacro WriteErrorToConsole "$AppBlockedFile cannot be opened. It is open in: $AppOthers. Nothing was removed.$\n"
        SetErrorLevel 2
        Abort "$AppBlockedFile cannot be opened. It is open in: $AppOthers. Nothing was removed."
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${PRODUCTNAME} cannot be uninstalled yet, because another program lets nobody else open this file:$\r$\n$AppBlockedFile$\r$\n$\r$\nOpen in: $AppOthers$\r$\n$\r$\nClose that program, then choose Retry. If you choose Cancel, nothing is removed." IDRETRY app_try_again
      SetErrorLevel 2
      Abort "Nothing was removed."
      app_try_again:
    ${Loop}
    DetailPrint "Releasing the ${PRODUCTNAME} folder. Files you downloaded stay on this computer."
    ; --delete-data only when the box is ticked (finding 1 of the 4 Dec
    ; retest); --all-users for the copy installed for everyone, which runs
    ; as administrator and releases every person's folder (finding 3).
    StrCpy $R1 ""
    ${If} $DeleteAppDataCheckboxState = 1
      StrCpy $R1 "$R1 --delete-data"
    ${EndIf}
    ${If} $MultiUser.InstallMode == "AllUsers"
      StrCpy $R1 "$R1 --all-users"
    ${EndIf}
    ${If} ${Silent}
      StrCpy $R1 "$R1 --quiet"
    ${EndIf}
    nsExec::ExecToLog '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall$R1'
    Pop $0
    ; The ${PRODUCTNAME} folder is being moved (D-101): it has said so, and
    ; nothing was removed.
    ${If} $0 == 3
      ${If} ${Silent}
        SetErrorLevel 3
        Quit
      ${EndIf}
      Abort "The ${PRODUCTNAME} folder is being moved. Uninstall ${PRODUCTNAME} when that is done."
    ${EndIf}
  ${EndIf}
!macroend

; The previous name, Synclone (D-078). Before anything is installed, a
; running Synclone closes, wherever it is installed (its own folder, Program
; Files, or its data folder before 0.1.0-alpha.2), and its rclone ends.
; Once the program files are in place, `Arborclone.exe --take-over` does
; the rest, in this order: its service and programs stopped, its startup
; entry made this product's, its data folder moved (the original kept),
; its install removed (never by its own uninstaller, which would release the
; sync folder). The sync folder stays where it is; its registration with
; Windows keeps its id and shows the new name at the next start.
Var AppHadPreviousDesktopShortcut

!macro AppClosePreviousIn dir
  ${If} ${FileExists} "${dir}\${PREVIOUSNAME}.exe"
    !insertmacro AppCloseNamed "${dir}\${PREVIOUSNAME}.exe" "${PREVIOUSNAME}"
    !insertmacro AppWaitUntilFree "${dir}\${PREVIOUSNAME}.exe"
    !insertmacro AppWaitUntilFree "${dir}\rclone.exe"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; A copy installed in its own data folder (before 0.1.0-alpha.2, D-044)
  ; moves out of it; its data stays.
  ${If} $MultiUser.InstallMode == "CurrentUser"
  ${AndIf} $INSTDIR != "$LOCALAPPDATA\${PRODUCTNAME}"
  ${AndIf} ${FileExists} "$LOCALAPPDATA\${PRODUCTNAME}\${MAINBINARYNAME}.exe"
    DetailPrint "Moving ${PRODUCTNAME} out of its data folder."
    !insertmacro AppCloseApp "$LOCALAPPDATA\${PRODUCTNAME}\${MAINBINARYNAME}.exe"
    !insertmacro AppWaitUntilFree "$LOCALAPPDATA\${PRODUCTNAME}\${MAINBINARYNAME}.exe"
    !insertmacro AppWaitUntilFree "$LOCALAPPDATA\${PRODUCTNAME}\rclone.exe"
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\${MAINBINARYNAME}.exe"
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\rclone.exe"
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\uninstall.exe"
    RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}\licenses"
  ${EndIf}
  ; The previous name (D-078).
  StrCpy $AppHadPreviousDesktopShortcut 0
  ${If} ${FileExists} "$DESKTOP\${PREVIOUSNAME}.lnk"
    StrCpy $AppHadPreviousDesktopShortcut 1
  ${EndIf}
  !insertmacro AppClosePreviousIn "$LOCALAPPDATA\Programs\${PREVIOUSNAME}"
  !insertmacro AppClosePreviousIn "$PROGRAMFILES64\${PREVIOUSNAME}"
  !insertmacro AppClosePreviousIn "$LOCALAPPDATA\${PREVIOUSNAME}"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $AppFromPrevious = 1
  ${OrIf} ${FileExists} "$LOCALAPPDATA\${PREVIOUSNAME}\state.db"
    DetailPrint "Moving ${PREVIOUSNAME}'s settings and sync history to ${PRODUCTNAME}. Your folder stays where it is."
  ${EndIf}
  nsExec::ExecToLog '"$INSTDIR\${MAINBINARYNAME}.exe" --take-over'
  Pop $0
  ${If} $0 != 0
    DetailPrint "${PRODUCTNAME} will finish moving ${PREVIOUSNAME}'s settings when it starts."
  ${EndIf}
  ; For everyone, into a folder a copy was uninstalled from while another
  ; program had a file of it open: Windows was told to remove that file at
  ; the next restart, and it is the new copy's now (D-102).
  ${If} $MultiUser.InstallMode == "AllUsers"
    nsExec::ExecToLog '"$INSTDIR\${MAINBINARYNAME}.exe" --keep-program-files'
    Pop $0
    ${If} $0 != 0
      DetailPrint "Windows may still remove files of ${PRODUCTNAME} at the next restart. If ${PRODUCTNAME} is gone then, install it again."
    ${EndIf}
  ${EndIf}
  ; Its desktop shortcut was removed with it: this product's takes its place.
  ${If} $AppHadPreviousDesktopShortcut = 1
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}
  ; A click on a notification reaches Arborclone, running or not
  ; (SERVICE-BATCH 3.3): its notification class, registered for the person
  ; installing (the app writes the same at each start; the uninstaller's
  ; `--uninstall` removes it). Kept in step with toast.rs by its test.
  WriteRegStr HKCU "Software\Classes\CLSID\{41C1EDE5-8DFE-4557-99A1-E00E8055A33C}" "" "${PRODUCTNAME} notifications"
  WriteRegStr HKCU "Software\Classes\CLSID\{41C1EDE5-8DFE-4557-99A1-E00E8055A33C}\LocalServer32" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
  WriteRegStr HKCU "Software\Classes\AppUserModelId\app.arborclone.desktop" "CustomActivator" "{41C1EDE5-8DFE-4557-99A1-E00E8055A33C}"
  WriteRegStr HKCU "Software\Classes\AppUserModelId\app.arborclone.desktop" "DisplayName" "${PRODUCTNAME}"
!macroend
