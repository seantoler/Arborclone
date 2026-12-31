; Arborclone's copy of Tauri's NSIS template (tauri-bundler 2.11.0, the one
; tauri-cli 2.13.0 uses), set as bundle.windows.nsis.template (D-039).
;
; One change: who it installs for. Tauri's "both" mode uses NSIS's
; MultiUser.nsh, which asks for administrator rights as soon as the
; installer starts (for any administrator account) and then offers "for
; all users" first. Arborclone's own page below offers:
;   - Just for me (always the choice to begin with): %LOCALAPPDATA%\Programs\Arborclone, apart
;     from Arborclone's data in %LOCALAPPDATA%\Arborclone (D-044), with no
;     administrator prompt (D-035);
;   - Anyone who uses this computer: Program Files. The installer starts
;     itself again with administrator rights (one UAC prompt) and /ALLUSERS.
; The uninstaller of an all-users copy asks for administrator rights itself.
; Installing over a copy of Arborclone asks nothing: same place, same mode,
; no "Already Installed" page (F1 of the 5 Dec retest; D-045).
; Also: Arborclone's own copies of pages\reinstall.nsh and
; pages\uninstall-confirm.nsh (in windows\, D-044).
; Everything else is Tauri's template unchanged; when tauri-cli is updated,
; copy the new template and apply the parts marked "Arborclone:" again.

Target {{installer_target}}
Unicode {{unicode}}
ManifestDPIAware true
; Add in `dpiAwareness` `PerMonitorV2` to manifest for Windows 10 1607+ (note this should not affect lower versions since they should be able to ignore this and pick up `dpiAware` `true` set by `ManifestDPIAware true`)
; Currently undocumented on NSIS's website but is in the Docs folder of source tree, see
; https://github.com/kichik/nsis/blob/5fc0b87b819a9eec006df4967d08e522ddd651c9/Docs/src/attributes.but#L286-L300
; https://github.com/tauri-apps/tauri/pull/10106
ManifestDPIAwareness PerMonitorV2

!if "{{compression}}" == "none"
  SetCompress off
!else
  ; Set the compression algorithm. We default to LZMA.
  SetCompressor /SOLID "{{compression}}"
!endif

; Keep above !include to stay ahead of any plugin command
; see https://github.com/tauri-apps/tauri/pull/15422#discussion_r3289239624
{{#if signed_plugins_path}}
!addplugindir "{{signed_plugins_path}}"
{{else}}
{{#each additional_plugins_paths}}
!addplugindir "{{this}}"
{{/each}}
{{/if}}

!include MUI2.nsh
!include FileFunc.nsh
!include x64.nsh
!include WordFunc.nsh
!include "FileAssociation.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"
!include "Win\RestartManager.nsh"
!include "StrFunc.nsh"
${StrCase}
${StrLoc}

; The tauri directory, i.e. the one holding `tauri.conf.json`. Defined here
; rather than with the other defines below because the installer hooks are
; included on the next line and a hook can only use what is already defined,
; and pointing at a file kept next to the config is what a hook needs it for:
;   !define MUI_UNICON "${TAURIDIR}\nsis\uninstall.ico"
{{#if tauri_dir}}
!define TAURIDIR "{{tauri_dir}}"
{{/if}}

{{#if installer_hooks}}
!include "{{installer_hooks}}"
{{/if}}

!define MANUFACTURER "{{manufacturer}}"
!define PRODUCTNAME "{{product_name}}"
!define VERSION "{{version}}"
!define VERSIONWITHBUILD "{{version_with_build}}"
!define HOMEPAGE "{{homepage}}"
!define INSTALLMODE "{{install_mode}}"
!define LICENSE "{{license}}"
!define INSTALLERICON "{{installer_icon}}"
!define SIDEBARIMAGE "{{sidebar_image}}"
!define HEADERIMAGE "{{header_image}}"
!define UNINSTALLERICON "{{uninstaller_icon}}"
!define UNINSTALLERHEADERIMAGE "{{uninstaller_header_image}}"
!define MAINBINARYNAME "{{main_binary_name}}"
!define MAINBINARYSRCPATH "{{main_binary_path}}"
!define BUNDLEID "{{bundle_id}}"
!define COPYRIGHT "{{copyright}}"
!define OUTFILE "{{out_file}}"
!define ARCH "{{arch}}"
!define ALLOWDOWNGRADES "{{allow_downgrades}}"
!define DISPLAYLANGUAGESELECTOR "{{display_language_selector}}"
!define INSTALLWEBVIEW2MODE "{{install_webview2_mode}}"
!define WEBVIEW2INSTALLERARGS "{{webview2_installer_args}}"
!define WEBVIEW2BOOTSTRAPPERPATH "{{webview2_bootstrapper_path}}"
!define WEBVIEW2INSTALLERPATH "{{webview2_installer_path}}"
!define MINIMUMWEBVIEW2VERSION "{{minimum_webview2_version}}"
!define WINDOWSUNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define UNINSTKEY "${WINDOWSUNINSTKEY}\${PRODUCTNAME}"
!define MANUKEY "Software\${MANUFACTURER}"
!define MANUPRODUCTKEY "${MANUKEY}\${PRODUCTNAME}"
!define UNINSTALLERSIGNCOMMAND "{{uninstaller_sign_cmd}}"
!define ESTIMATEDSIZE "{{estimated_size}}"
!define STARTMENUFOLDER "{{start_menu_folder}}"
; Ours: the name this product had up to 0.1.0-alpha.2 (D-078), to find and
; take over that install. Never shown as this product's name.
!define PREVIOUSNAME "Synclone"
!define PREVIOUSUNINSTKEY "${WINDOWSUNINSTKEY}\${PREVIOUSNAME}"

# additional plugins
;
; Keep above the includes below, they use plugin commands
!addplugindir "${ADDITIONALPLUGINSPATH}"

; Command line flags, set to 1 when the flag was passed to the installer
Var PassiveMode    ; /P
Var UpdateMode     ; /UPDATE
Var NoShortcutMode ; /NS

; Start menu folder picked in the start menu page,
; also used by the uninstaller to find the shortcut to delete
Var AppStartMenuFolder

; Uninstall registry key of a previous WiX installation,
; empty when we are not migrating away from WiX
Var WixUninstallKey

; Install directory of a previous installation, read from the registry
Var PreviousInstallDir

; Main binary name of a previous installation, read from the registry.
; We used to use the product name as main binary name,
; so this is not necessarily `${MAINBINARYNAME}.exe`
Var OldMainBinaryName

; Install directory passed with `/D=`, empty if there is none.
; Kept because `MULTIUSER_INIT` overwrites $INSTDIR when install mode is `both`
Var CmdLineInstallDir

; Version of a previous installation, empty if there is none
Var ExistingVersion

; How ${VERSION} compares to the version of a previous installation,
; 0 if equal, 1 if we are upgrading and -1 if we are downgrading
Var VersionCompareResult

; Ours: how the copy already on this computer was installed, "AllUsers"
; or "CurrentUser"; empty when there is none (F1 and F12 of the 5 Dec retest).
Var AppExistingMode
; Ours: 1 when what is installed is the previous name's copy (D-078).
Var AppFromPrevious

; Macros and variables only, with no instructions and no dependency on installer
; state, so that they stay safe to include from anywhere in a template
!include "console.nsh"
!include "context.nsh"
!include "dpi.nsh"
!include "process.nsh"
!include "shell.nsh"

; Functions built on top of the macros above
!include "shortcuts.nsh"

; Ours: who installs for whom, needed by the next file.
Var MultiUser.InstallMode ; "AllUsers" or "CurrentUser", as MultiUser.nsh names them
; Ours: closing the running app without asking, in place of Tauri's
; CheckIfAppIsRunning and its message "Arborclone is running! Click OK to
; kill it" (N1 of the 6 Dec retest; D-046), and removing or replacing the
; program's files while another program has one open (D-102).
!include "${TAURIDIR}\windows\program-files.nsh"

; Ours: every file of the program, in one order, through a function of
; program-files.nsh. The uninstaller itself is not among them.
!macro APP_EACH_PROGRAM_FILE function
  StrCpy $AppFileBit 1
  !insertmacro APP_PROGRAM_FILE ${function} "$INSTDIR\${MAINBINARYNAME}.exe"
  {{#each resources}}
    !insertmacro APP_PROGRAM_FILE ${function} "$INSTDIR\\{{this.[1]}}"
  {{/each}}
  {{#each binaries}}
    !insertmacro APP_PROGRAM_FILE ${function} "$INSTDIR\\{{this}}"
  {{/each}}
!macroend

; The same and the uninstaller, in the order the new ones take their places:
; the program itself last, so its version says whether all of them did.
!macro APP_EACH_SWAPPED_FILE function
  StrCpy $AppFileBit 1
  {{#each resources}}
    !insertmacro APP_PROGRAM_FILE ${function} "$INSTDIR\\{{this.[1]}}"
  {{/each}}
  {{#each binaries}}
    !insertmacro APP_PROGRAM_FILE ${function} "$INSTDIR\\{{this}}"
  {{/each}}
  !insertmacro APP_PROGRAM_FILE ${function} "$INSTDIR\uninstall.exe"
  !insertmacro APP_PROGRAM_FILE ${function} "$INSTDIR\${MAINBINARYNAME}.exe"
!macroend

Name "${PRODUCTNAME}"
BrandingText "${COPYRIGHT}"
OutFile "${OUTFILE}"

; We don't actually use this value as default install path,
; it's just for nsis to append the product name folder in the directory selector
; https://nsis.sourceforge.io/Reference/InstallDir
!define PLACEHOLDER_INSTALL_DIR "placeholder\${PRODUCTNAME}"
InstallDir "${PLACEHOLDER_INSTALL_DIR}"

VIProductVersion "${VERSIONWITHBUILD}"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "FileDescription" "${PRODUCTNAME}"
VIAddVersionKey "LegalCopyright" "${COPYRIGHT}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

; Uninstaller signing command
!if "${UNINSTALLERSIGNCOMMAND}" != ""
  !uninstfinalize '${UNINSTALLERSIGNCOMMAND}'
!endif

; Handle install mode, `perUser`, `perMachine` or `both`
!if "${INSTALLMODE}" == "perMachine"
  RequestExecutionLevel admin
!endif

!if "${INSTALLMODE}" == "currentUser"
  RequestExecutionLevel user
!endif

!if "${INSTALLMODE}" == "both"
  ; Ours: no MultiUser.nsh (see the top of this file). The installer
  ; starts without administrator rights; the all-users choice relaunches it.
  RequestExecutionLevel user
  !include nsDialogs.nsh
  !include LogicLib.nsh
  Var AppIsAdmin
  Var AppRadioMe
  Var AppRadioAll

  ; Whether this process has administrator rights now (an elevated token).
  !macro APP_CHECK_ADMIN
    UserInfo::GetAccountType
    Pop $AppIsAdmin
  !macroend

  !macro APP_SET_ALLUSERS
    StrCpy $MultiUser.InstallMode "AllUsers"
    SetShellVarContext all
  !macroend

  !macro APP_SET_CURRENTUSER
    StrCpy $MultiUser.InstallMode "CurrentUser"
    SetShellVarContext current
  !macroend

  ; The default folder for the chosen mode, unless /D= gave one.
  !macro APP_DEFAULT_INSTDIR
    ${If} $CmdLineInstallDir == ""
      ${If} $MultiUser.InstallMode == "AllUsers"
        StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
      ${Else}
        ; Ours: programs apart from Arborclone's data, which stays in
        ; %LOCALAPPDATA%\Arborclone (finding 1 of the 4 Dec retest; D-044).
        StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCTNAME}"
      ${EndIf}
      Call RestorePreviousInstallLocation
    ${EndIf}
  !macroend

  ; The copy of Arborclone already installed, by its entry in "Installed
  ; apps": this person's own copy first, then one for everyone. (Not the
  ; "Software\<publisher>" key: that one stays after an uninstall that keeps
  ; settings, and made the installer offer "Anyone who uses this computer"
  ; on a computer that once had such a copy; F12 of the 5 Dec retest.)
  ; A copy of the previous name (D-078) counts the same way: this product
  ; takes its place, installed as it was.
  !macro APP_FIND_EXISTING
    StrCpy $AppExistingMode ""
    StrCpy $AppFromPrevious 0
    ReadRegStr $R9 HKCU "${UNINSTKEY}" "UninstallString"
    ${If} $R9 != ""
      StrCpy $AppExistingMode "CurrentUser"
    ${Else}
      ReadRegStr $R9 HKLM "${UNINSTKEY}" "UninstallString"
      ${If} $R9 != ""
        StrCpy $AppExistingMode "AllUsers"
      ${Else}
        ReadRegStr $R9 HKCU "${PREVIOUSUNINSTKEY}" "UninstallString"
        ${If} $R9 != ""
          StrCpy $AppExistingMode "CurrentUser"
          StrCpy $AppFromPrevious 1
        ${Else}
          ReadRegStr $R9 HKLM "${PREVIOUSUNINSTKEY}" "UninstallString"
          ${If} $R9 != ""
            StrCpy $AppExistingMode "AllUsers"
            StrCpy $AppFromPrevious 1
          ${EndIf}
        ${EndIf}
      ${EndIf}
    ${EndIf}
  !macroend

  ; Installer start. Installing over a copy keeps how it was installed (F1):
  ; a copy for everyone is upgraded for everyone, which needs administrator
  ; rights, so the installer starts itself again with them (one UAC prompt)
  ; before it shows anything. Otherwise all users only when started with
  ; /ALLUSERS and administrator rights (the relaunch from the page below),
  ; and just this user in every other case.
  !macro MULTIUSER_INIT
    !insertmacro APP_CHECK_ADMIN
    !insertmacro APP_FIND_EXISTING
    ${GetOptions} $CMDLINE "/ALLUSERS" $R9
    ${IfNot} ${Errors}
    ${AndIf} $AppIsAdmin == "Admin"
      !insertmacro APP_SET_ALLUSERS
    ${ElseIf} $AppExistingMode == "AllUsers"
    ${AndIf} $AppIsAdmin == "Admin"
      !insertmacro APP_SET_ALLUSERS
    ${ElseIf} $AppExistingMode == "AllUsers"
    ${AndIfNot} ${Silent}
      ${GetParameters} $R7
      ClearErrors
      ExecShell "runas" "$EXEPATH" "/ALLUSERS $R7"
      ${If} ${Errors}
        MessageBox MB_ICONEXCLAMATION "${PRODUCTNAME} is installed for everyone who uses this computer, so updating it needs administrator rights. Nothing was changed."
      ${EndIf}
      Quit
    ${Else}
      !insertmacro APP_SET_CURRENTUSER
    ${EndIf}
    !insertmacro APP_DEFAULT_INSTDIR
  !macroend

  ; Uninstaller start: an all-users copy (its entry is in HKLM, pointing
  ; here) needs administrator rights; ask once, by starting again.
  !macro MULTIUSER_UNINIT
    !insertmacro APP_CHECK_ADMIN
    ReadRegStr $R8 HKLM "${MANUPRODUCTKEY}" ""
    ${If} $R8 == $INSTDIR
      ${If} $AppIsAdmin != "Admin"
        ; The folder is passed on (_?=, which must come last): this is
        ; usually the copy of the uninstaller that Windows runs from the
        ; temp folder, which would otherwise take the temp folder for the
        ; place Arborclone is installed in. If the rights are refused, say
        ; so; do not just close (D-045).
        ${GetParameters} $R7
        ClearErrors
        ExecShell "runas" "$EXEPATH" "$R7 _?=$INSTDIR"
        ${If} ${Errors}
        ${AndIfNot} ${Silent}
          MessageBox MB_ICONEXCLAMATION "${PRODUCTNAME} is installed for everyone who uses this computer, so removing it needs administrator rights. Nothing was removed."
        ${EndIf}
        Quit
      ${EndIf}
      !insertmacro APP_SET_ALLUSERS
    ${Else}
      !insertmacro APP_SET_CURRENTUSER
    ${EndIf}
  !macroend
!endif

; Installer icon, unless an installer hook already defined one
!if "${INSTALLERICON}" != ""
  !ifndef MUI_ICON
    !define MUI_ICON "${INSTALLERICON}"
  !endif
!endif

; Installer sidebar image
!if "${SIDEBARIMAGE}" != ""
  !define MUI_WELCOMEFINISHPAGE_BITMAP "${SIDEBARIMAGE}"
!endif

; Enable header images for installer and uninstaller pages when either image is configured.
!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!else if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE
!endif

; Installer header image
!if "${HEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_BITMAP "${HEADERIMAGE}"
!endif

; Uninstaller header image
!if "${UNINSTALLERHEADERIMAGE}" != ""
  !define MUI_HEADERIMAGE_UNBITMAP "${UNINSTALLERHEADERIMAGE}"
!endif

; Uninstaller icon, unless an installer hook already defined one
!if "${UNINSTALLERICON}" != ""
  !ifndef MUI_UNICON
    !define MUI_UNICON "${UNINSTALLERICON}"
  !endif
!endif

; Define registry key to store installer language
!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "${MANUPRODUCTKEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Installer Language"

; Installer pages, must be ordered as they appear
; 1. Welcome Page
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_WELCOME

; 2. License Page (if defined)
!if "${LICENSE}" != ""
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !insertmacro MUI_PAGE_LICENSE "${LICENSE}"
!endif

; 3. Install mode (if it is set to `both`). Arborclone: its own page.
!if "${INSTALLMODE}" == "both"
  Page custom AppInstallModePage AppInstallModeLeave
!endif

; 4. Custom page to ask user if he wants to reinstall/uninstall
;    only if a previous installation was detected
; Ours: its own copy (always /UPDATE; a copy in the data folder goes).
!include "${TAURIDIR}\windows\reinstall.nsh"
Page custom PageReinstall PageLeaveReinstall

; 5. Choose install directory page
; Ours: not when installing over a copy, which stays where it is (F1).
; Ours: a folder with files Arborclone would replace is not taken (D-102).
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassiveOrUpgrade
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE AppDirectoryLeave
!insertmacro MUI_PAGE_DIRECTORY

; 6. Start menu shortcut page
!if "${STARTMENUFOLDER}" != ""
  !define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
  !define MUI_STARTMENUPAGE_DEFAULTFOLDER "${STARTMENUFOLDER}"
!else
  !define MUI_PAGE_CUSTOMFUNCTION_PRE Skip
!endif
!insertmacro MUI_PAGE_STARTMENU Application $AppStartMenuFolder

; 7. Installation page
!insertmacro MUI_PAGE_INSTFILES

; 8. Finish page
;
; Don't auto jump to finish page after installation page,
; because the installation page has useful info that can be used debug any issues with the installer.
!define MUI_FINISHPAGE_NOAUTOCLOSE
; Use show readme button in the finish page as a button create a desktop shortcut
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(createDesktop)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateOrUpdateDesktopShortcut
; Show run app after installation.
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION RunMainBinary
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
; Ours: no "Create desktop shortcut" box when installing over a copy (N2).
!define MUI_PAGE_CUSTOMFUNCTION_SHOW AppFinishShow
; Allow hooks to `!undef` or redefine the finish page defines above
!ifmacrodef NSIS_HOOK_PREFINISHPAGE
  !insertmacro NSIS_HOOK_PREFINISHPAGE
!endif
!insertmacro MUI_PAGE_FINISH

; Ours: installing over a copy is not the moment to offer a desktop
; shortcut again: the person chose the first time, and a shortcut they
; have stays as it is (N2 of the 6 Dec retest). The box is unticked and
; hidden; a new install shows it as before.
Function AppFinishShow
  ${If} $AppExistingMode != ""
    SendMessage $mui.FinishPage.ShowReadme ${BM_SETCHECK} ${BST_UNCHECKED} 0
    ShowWindow $mui.FinishPage.ShowReadme ${SW_HIDE}
  ${EndIf}
FunctionEnd

Function RunMainBinary
  nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" ""
FunctionEnd

; Uninstaller Pages
; 1. Confirm uninstall page
; Ours: its own copy (the checkbox text, finding 9).
!include "${TAURIDIR}\windows\uninstall-confirm.nsh"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW un.ConfirmShow
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE un.ConfirmLeave
!define MUI_PAGE_CUSTOMFUNCTION_PRE un.SkipIfPassive
!insertmacro MUI_UNPAGE_CONFIRM

; 2. Uninstalling Page
!insertmacro MUI_UNPAGE_INSTFILES

;Languages
; PageReinstall reads the misspelled `choowHowToInstall` as a fallback, and makensis warns
; about a language string that is read but never set, so default it to an empty string for
; every language. This runs before the language files are included, so a custom language
; file that only defines the old spelling overrides the default and the fallback shows its
; text. `0` as the language id means the language inserted right above.
; TODO: remove the `choowHowToInstall` fallback in a future major version
{{#each languages}}
!insertmacro MUI_LANGUAGE "{{this}}"
LangString choowHowToInstall 0 ""
{{/each}}
!insertmacro MUI_RESERVEFILE_LANGDLL
{{#each language_files}}
  !include "{{this}}"
{{/each}}

Function .onInit
  ${GetOptions} $CMDLINE "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/NS" $NoShortcutMode
  ${IfNot} ${Errors}
    StrCpy $NoShortcutMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  !if "${DISPLAYLANGUAGESELECTOR}" == "true"
    !insertmacro MUI_LANGDLL_DISPLAY
  !endif

  !insertmacro SetContext

  ${If} $INSTDIR != "${PLACEHOLDER_INSTALL_DIR}"
    ; Remember the install dir passed with `/D=`,
    ; `MULTIUSER_INIT` overwrites $INSTDIR when install mode is `both`
    StrCpy $CmdLineInstallDir $INSTDIR
  ${Else}
    ; Set default install location
    !if "${INSTALLMODE}" == "perMachine"
      ${If} ${RunningX64}
        !if "${ARCH}" == "x64"
          StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
        !else if "${ARCH}" == "arm64"
          StrCpy $INSTDIR "$PROGRAMFILES64\${PRODUCTNAME}"
        !else
          StrCpy $INSTDIR "$PROGRAMFILES32\${PRODUCTNAME}"
        !endif
      ${Else}
        StrCpy $INSTDIR "$PROGRAMFILES\${PRODUCTNAME}"
      ${EndIf}
    !else if "${INSTALLMODE}" == "currentUser"
      StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${PRODUCTNAME}"
    !endif

    Call RestorePreviousInstallLocation
  ${EndIf}


  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_INIT
  !endif

  ; Abort downgrades if they are disabled, in the modes that skip the reinstall page choice:
  ; silent, passive and update
  !if "${ALLOWDOWNGRADES}" == "false"
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    ; Compare with the same installation the reinstall page would: a WiX one first
    Call FindWixInstall
    ${If} $WixSearchResult != ""
      ReadRegStr $ExistingVersion HKLM "$WixSearchResult" "DisplayVersion"
    ${Else}
      ReadRegStr $ExistingVersion SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${EndIf}
    nsis_tauri_utils::SemverCompare "${VERSION}" $ExistingVersion
    Pop $VersionCompareResult
    ; If downgrading
    ${If} $VersionCompareResult = -1
      ${If} ${Silent}
        !insertmacro WriteErrorToConsole "$(silentDowngrades)"
      ${Else}
        MessageBox MB_ICONSTOP "$(silentDowngrades)"
      ${EndIf}
      Abort
    ${EndIf}
  ${EndIf}
  !endif
FunctionEnd

; Sections run in the order they are declared,
; so this has to stay above `Section Install`
!include "webview2.nsh"

; Size of the installation in KB and the amount of files and directories
; it contains, only the size is used but `${GetSize}` needs all three
Var InstalledSize
Var InstalledFileCount
Var InstalledDirCount

; Ours: the folder chosen for a new install must not hold a file of
; another program's that Arborclone would overwrite (its own rclone.exe,
; say). Fills $AppBlockedFile.
Function AppLookAtFolder
  StrCpy $AppBlockedFile ""
  ReadRegStr $0 HKCU "${UNINSTKEY}" "UninstallString"
  ReadRegStr $1 HKLM "${UNINSTKEY}" "UninstallString"
  ReadRegStr $2 HKCU "${APP_ONCE_KEY}" "${PRODUCTNAME} cleanup $INSTDIR"
  ${If} $0 != "$\"$INSTDIR\uninstall.exe$\""
  ${AndIf} $1 != "$\"$INSTDIR\uninstall.exe$\""
  ${AndIf} $2 == ""
  ${AndIfNot} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro APP_EACH_PROGRAM_FILE AppCheckNotTheirs
    Push "$INSTDIR\uninstall.exe"
    Call AppCheckNotTheirs
  ${EndIf}
FunctionEnd

Function AppDirectoryLeave
  Call AppLookAtFolder
  ${If} $AppBlockedFile != ""
    MessageBox MB_ICONEXCLAMATION "This folder already has a file that ${PRODUCTNAME} would replace:$\r$\n$AppBlockedFile$\r$\n$\r$\nChoose another folder, so that your file stays as it is."
    Abort
  ${EndIf}
FunctionEnd

; Ours: the install stops here, with a text for the window. The window of an
; update closes by itself: its helper waits for the end and Arborclone's own
; panel says what happened.
!macro APP_STOP_INSTALL text
  SetErrorLevel 2
  ${If} $UpdateMode = 1
  ${AndIf} $PassiveMode = 1
    Call AppGiveUpInstall
    Quit
  ${EndIf}
  Abort "${text}"
!macroend

; Ours: an install over a copy that is given up leaves that copy as it was,
; running again if it was running.
Function AppGiveUpInstall
  SetOutPath $TEMP
  !insertmacro APP_EACH_SWAPPED_FILE AppDropBeside
  {{#each resources_ancestors}}
  RMDir "$INSTDIR\\{{this}}"
  {{/each}}
  RMDir "$INSTDIR"
  ${If} $AppWasOpen = 1
    StrCpy $AppWasOpen 0
    nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "--background"
  ${EndIf}
FunctionEnd

; However it failed (a full disk, say).
Function .onInstFailed
  Call AppGiveUpInstall
FunctionEnd

Section Install
  ; Ours: nothing is written before it is known that all of it can be
  ; (D-102). A folder with another program's files (a silent install; the
  ; folder page has asked already):
  Call AppLookAtFolder
  ${If} $AppBlockedFile != ""
    !insertmacro WriteErrorToConsole "$AppBlockedFile is not ${PRODUCTNAME}'s and would be replaced. Choose another folder.$\n"
    !insertmacro APP_STOP_INSTALL "This folder already has a file that ${PRODUCTNAME} would replace: $AppBlockedFile"
  ${EndIf}
  ; Everything new is written beside the old files, while a copy that is
  ; here still runs; nothing of it is replaced yet (D-137).
  StrCpy $AppWasOpen 0
  StrCpy $AppNotPutBack 0
  SetOutPath $INSTDIR
  !insertmacro APP_EACH_SWAPPED_FILE AppDropBeside
  !insertmacro APP_WRITE_BESIDE "" "${MAINBINARYNAME}.exe" "${MAINBINARYSRCPATH}"

  ; Resources
  {{#each resources_dirs}}
    CreateDirectory "$INSTDIR\\{{this}}"
  {{/each}}
  {{#each resources}}
    !insertmacro APP_WRITE_BESIDE "/a" "{{this.[1]}}" "{{no-escape @key}}"
  {{/each}}

  ; External binaries
  {{#each binaries}}
    !insertmacro APP_WRITE_BESIDE "/a" "{{this}}" "{{no-escape @key}}"
  {{/each}}

  ; The uninstaller
  ClearErrors
  SetDetailsPrint none
  WriteUninstaller "$INSTDIR\uninstall.exe${APP_NEW}"
  SetDetailsPrint both
  ${If} ${Errors}
    !insertmacro APP_STOP_INSTALL "The new files could not be written. Nothing was changed."
  ${EndIf}

  ; A copy that is here already: closed without asking (N1), and each of
  ; its files must be free to be replaced.
  ${Do}
    ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro AppCloseApp "$INSTDIR\${MAINBINARYNAME}.exe"
      Push "$INSTDIR\rclone.exe"
      Call AppCloseOurs
    ${EndIf}
    StrCpy $AppBlockedFile ""
    !insertmacro APP_EACH_PROGRAM_FILE AppCheckReplaceable
    Push "$INSTDIR\uninstall.exe"
    Call AppCheckReplaceable
    ${If} $AppBlockedFile == ""
      ${ExitDo}
    ${EndIf}
    ${If} $AppOthers == ""
      StrCpy $AppOthers "Another program"
    ${EndIf}
    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      Call AppGiveUpInstall
      !insertmacro WriteErrorToConsole "$AppBlockedFile cannot be replaced. It is open in: $AppOthers. Nothing was changed.$\n"
      !insertmacro APP_STOP_INSTALL "$AppBlockedFile cannot be replaced. It is open in: $AppOthers. Nothing was changed."
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "This file cannot be replaced, because another program has it open:$\r$\n$AppBlockedFile$\r$\n$\r$\nOpen in: $AppOthers$\r$\n$\r$\nClose that program, then choose Retry. If you choose Cancel, ${PRODUCTNAME} stays as it was." IDRETRY app_try_again
    Call AppGiveUpInstall
    SetErrorLevel 2
    Abort "Nothing was changed. ${PRODUCTNAME} stays as it was."
    app_try_again:
  ${Loop}

  !ifmacrodef NSIS_HOOK_PREINSTALL
    !insertmacro NSIS_HOOK_PREINSTALL
  !endif

  ; Each new file takes its place; one that can't takes the others back.
  StrCpy $AppBlockedFile ""
  StrCpy $AppAddedBits 0
  !insertmacro APP_EACH_SWAPPED_FILE AppSwapIn
  ${If} $AppBlockedFile != ""
    ${If} $AppOthers == ""
      StrCpy $AppOthers "Another program"
    ${EndIf}
    !insertmacro APP_EACH_SWAPPED_FILE AppSwapBack
    StrCpy $0 "Nothing was changed."
    ${If} $AppNotPutBack = 1
      StrCpy $0 "Some files are new already: install ${PRODUCTNAME} again when that program is closed."
    ${EndIf}
    Call AppGiveUpInstall
    !insertmacro WriteErrorToConsole "$AppBlockedFile cannot be replaced. It is open in: $AppOthers. $0$\n"
    !insertmacro APP_STOP_INSTALL "$AppBlockedFile cannot be replaced. It is open in: $AppOthers. $0"
  ${EndIf}
  !insertmacro APP_EACH_SWAPPED_FILE AppDropBeside

  ; Create file associations
  {{#each file_associations as |association| ~}}
    {{#each association.ext as |ext| ~}}
       !insertmacro APP_ASSOCIATE "{{ext}}" "{{or association.name ext}}" "{{association-description association.description ext}}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0" "Open with ${PRODUCTNAME}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
    {{/each}}
  {{/each}}

  ; Register deep links
  {{#each deep_link_protocols as |protocol| ~}}
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "URL Protocol" ""
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}" "" "URL:${BUNDLEID} protocol"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
    WriteRegStr SHCTX "Software\Classes\\{{protocol}}\shell\open\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  {{/each}}

  ; Save $INSTDIR in registry for future installations
  WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR

  !if "${INSTALLMODE}" == "both"
    ; Save install mode to be selected by default for the next installation such as updating
    ; or when uninstalling
    WriteRegStr SHCTX "${UNINSTKEY}" $MultiUser.InstallMode 1
  !endif

  ; Remove old main binary if it doesn't match new main binary name
  ReadRegStr $OldMainBinaryName SHCTX "${UNINSTKEY}" "MainBinaryName"
  ${If} $OldMainBinaryName != ""
  ${AndIf} $OldMainBinaryName != "${MAINBINARYNAME}.exe"
    Delete "$INSTDIR\$OldMainBinaryName"
  ${EndIf}

  ; Save current MAINBINARYNAME for future updates
  WriteRegStr SHCTX "${UNINSTKEY}" "MainBinaryName" "${MAINBINARYNAME}.exe"

  ; Registry information for add/remove programs
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINSTKEY}" "Publisher" "${MANUFACTURER}"
  WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoModify" "1"
  WriteRegDWORD SHCTX "${UNINSTKEY}" "NoRepair" "1"

  ${GetSize} "$INSTDIR" "/M=uninstall.exe /S=0K /G=0" $InstalledSize $InstalledFileCount $InstalledDirCount
  IntOp $InstalledSize $InstalledSize + ${ESTIMATEDSIZE}
  IntFmt $InstalledSize "0x%08X" $InstalledSize
  WriteRegDWORD SHCTX "${UNINSTKEY}" "EstimatedSize" "$InstalledSize"

  !if "${HOMEPAGE}" != ""
    WriteRegStr SHCTX "${UNINSTKEY}" "URLInfoAbout" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "URLUpdateInfo" "${HOMEPAGE}"
    WriteRegStr SHCTX "${UNINSTKEY}" "HelpLink" "${HOMEPAGE}"
  !endif

  ; Ours: files of a copy uninstalled from here were to go at the next
  ; sign-in; this is the new copy (for everyone: NSIS_HOOK_POSTINSTALL).
  DeleteRegValue HKCU "${APP_ONCE_KEY}" "${PRODUCTNAME} cleanup $INSTDIR"

  ; Create start menu shortcut
  !insertmacro MUI_STARTMENU_WRITE_BEGIN Application
    Call CreateOrUpdateStartMenuShortcut
  !insertmacro MUI_STARTMENU_WRITE_END

  ; Create desktop shortcut for silent and passive installers
  ; because finish page will be skipped
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}

  !ifmacrodef NSIS_HOOK_POSTINSTALL
    !insertmacro NSIS_HOOK_POSTINSTALL
  !endif

  ; Auto close this page for passive mode
  ${If} $PassiveMode = 1
    SetAutoClose true
  ${EndIf}
SectionEnd

; Arguments passed with the `/ARGS` flag,
; forwarded to the app when it is started by the installer
Var LaunchArgs

Function .onInstSuccess
  ; Check for `/R` flag only in silent and passive installers because
  ; GUI installer has a toggle for the user to (re)start the app
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    ${GetOptions} $CMDLINE "/R" $LaunchArgs
    ${IfNot} ${Errors}
      ${GetOptions} $CMDLINE "/ARGS" $LaunchArgs
      nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "$LaunchArgs"
    ${EndIf}
  ${EndIf}
FunctionEnd

; Ours: `uninstall.exe /S /LEFT=<bits>`, at the sign-in after an uninstall
; that had to leave files another program had open (D-102). Never when
; Arborclone was installed there again. Up to 10 minutes: the program that
; had it open may open it again as it starts. If it still has it then, the
; next sign-in tries again.
Function un.AppRemoveLeft
  ReadRegStr $0 HKCU "${UNINSTKEY}" "UninstallString"
  ReadRegStr $1 HKLM "${UNINSTKEY}" "UninstallString"
  ${If} $0 == "$\"$INSTDIR\uninstall.exe$\""
  ${OrIf} $1 == "$\"$INSTDIR\uninstall.exe$\""
    Return
  ${EndIf}
  StrCpy $2 0
  ${Do}
    StrCpy $AppBlockedFile ""
    !insertmacro APP_EACH_PROGRAM_FILE un.AppDeleteLeftFile
    ${If} $AppBlockedFile == ""
      Delete "$INSTDIR\uninstall.exe"
      {{#each resources_ancestors}}
      RMDir "$INSTDIR\\{{this}}"
      {{/each}}
      RMDir "$INSTDIR"
      Return
    ${EndIf}
    IntOp $2 $2 + 1
    ${If} $2 > 120
      WriteRegStr HKCU "${APP_ONCE_KEY}" "${PRODUCTNAME} cleanup $INSTDIR" "$\"$INSTDIR\uninstall.exe$\" /S /LEFT=$AppLeftBits"
      Return
    ${EndIf}
    Sleep 5000
  ${Loop}
FunctionEnd

Function un.onInit
  !insertmacro SetContext

  ${GetOptions} $CMDLINE "/LEFT=" $AppLeftBits
  ${IfNot} ${Errors}
    Call un.AppRemoveLeft
    Quit
  ${EndIf}
  ClearErrors
  StrCpy $AppLeftBits 0

  !if "${INSTALLMODE}" == "both"
    !insertmacro MULTIUSER_UNINIT
  !endif

  !insertmacro MUI_UNGETLANGUAGE

  ${GetOptions} $CMDLINE "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  ; Delete app data without user interaction (e.g. in silent or passive mode),
  ; also pre-checks the `Delete app data` check box in interactive mode
  ${GetOptions} $CMDLINE "/DELETEAPPDATA" $DeleteAppDataCheckboxState
  ${IfNot} ${Errors}
    StrCpy $DeleteAppDataCheckboxState 1
  ${EndIf}
FunctionEnd

{{#if deep_link_protocols}}
; Command a deep link protocol is registered to open,
; used to check whether the protocol belongs to this app
Var DeepLinkCommand
{{/if}}

Section Uninstall

  !ifmacrodef NSIS_HOOK_PREUNINSTALL
    !insertmacro NSIS_HOOK_PREUNINSTALL
  !endif

  ; Ours: closed without asking (N1). `Arborclone.exe --uninstall` (the
  ; hook above) has stopped the service and rclone for everyone already;
  ; an update does not run it. Only Arborclone's own programs are closed; a
  ; file another program has open stays until the restart, and everything
  ; else goes now (D-102).
  !insertmacro AppCloseApp "$INSTDIR\${MAINBINARYNAME}.exe"
  Push "$INSTDIR\rclone.exe"
  Call un.AppCloseOurs

  ; Delete the app's files
  StrCpy $AppBlockedFile ""
  StrCpy $AppLeftBy ""
  !insertmacro APP_EACH_PROGRAM_FILE un.AppDeleteFile
  ; What an install that was stopped halfway left beside them.
  !insertmacro APP_EACH_SWAPPED_FILE un.AppDropBeside

  ; Delete app associations
  {{#each file_associations as |association| ~}}
    {{#each association.ext as |ext| ~}}
      !insertmacro APP_UNASSOCIATE "{{ext}}" "{{or association.name ext}}"
    {{/each}}
  {{/each}}

  ; Delete deep links
  {{#each deep_link_protocols as |protocol| ~}}
    ReadRegStr $DeepLinkCommand SHCTX "Software\Classes\\{{protocol}}\shell\open\command" ""
    ${If} $DeepLinkCommand == "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
      DeleteRegKey SHCTX "Software\Classes\\{{protocol}}"
    ${EndIf}
  {{/each}}


  ; Delete uninstaller
  ; Ours: unless it has to remove the rest at the next sign-in.
  ${If} $AppBlockedFile == ""
  ${OrIf} $MultiUser.InstallMode == "AllUsers"
    Delete "$INSTDIR\uninstall.exe"
  ${EndIf}

  ; Only ever empty folders: other files in them stay, and so do they.
  {{#each resources_ancestors}}
  RMDir "$INSTDIR\\{{this}}"
  {{/each}}
  RMDir "$INSTDIR"
  ${If} $AppBlockedFile != ""
    ${If} $MultiUser.InstallMode == "AllUsers"
      {{#each resources_ancestors}}
      ${If} ${FileExists} "$INSTDIR\\{{this}}\*.*"
        RMDir /REBOOTOK "$INSTDIR\\{{this}}"
      ${EndIf}
      {{/each}}
      RMDir /REBOOTOK "$INSTDIR"
    ${Else}
      WriteRegStr HKCU "${APP_ONCE_KEY}" "${PRODUCTNAME} cleanup $INSTDIR" "$\"$INSTDIR\uninstall.exe$\" /S /LEFT=$AppLeftBits"
    ${EndIf}
  ${EndIf}

  ; Remove shortcuts if not updating
  ${If} $UpdateMode <> 1
    !insertmacro DeleteAppUserModelId

    ; Remove start menu shortcut
    !insertmacro MUI_STARTMENU_GETFOLDER Application $AppStartMenuFolder
    !insertmacro IsShortcutTarget "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
      RMDir "$SMPROGRAMS\$AppStartMenuFolder"
    ${EndIf}
    !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}

    ; Remove desktop shortcuts
    !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    Pop $ShortcutTargetMatches
    ${If} $ShortcutTargetMatches = 1
      !insertmacro UnpinShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}

  ; Remove registry information for add/remove programs
  !if "${INSTALLMODE}" == "both"
    DeleteRegKey SHCTX "${UNINSTKEY}"
  !else if "${INSTALLMODE}" == "perMachine"
    DeleteRegKey HKLM "${UNINSTKEY}"
  !else
    DeleteRegKey HKCU "${UNINSTKEY}"
  !endif

  ; Removes the Autostart entry for ${PRODUCTNAME} from the HKCU Run key if it exists.
  ; This ensures the program does not launch automatically after uninstallation if it exists.
  ; If it doesn't exist, it does nothing.
  ; We do this when not updating (to preserve the registry value on updates)
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
  ${EndIf}

  ; Delete app data if the checkbox is selected
  ; and if not updating
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; Clear the install location $INSTDIR from registry
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"

    ; Clear the install language from registry
    DeleteRegValue HKCU "${MANUPRODUCTKEY}" "Installer Language"
    DeleteRegKey /ifempty HKCU "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty HKCU "${MANUKEY}"

    SetShellVarContext current
    RmDir /r "$APPDATA\${BUNDLEID}"
    RmDir /r "$LOCALAPPDATA\${BUNDLEID}"
  ${EndIf}

  !ifmacrodef NSIS_HOOK_POSTUNINSTALL
    !insertmacro NSIS_HOOK_POSTUNINSTALL
  !endif

  ; Ours: what is left, who has it, and when it goes.
  ${If} $AppBlockedFile != ""
    ${If} $AppLeftBy == ""
      StrCpy $AppLeftBy "Another program"
    ${EndIf}
    StrCpy $0 "Windows removes it the next time you restart the computer."
    ${If} $MultiUser.InstallMode != "AllUsers"
      StrCpy $0 "It is removed the next time you restart the computer and sign in."
    ${EndIf}
    DetailPrint "$AppBlockedFile is still open in: $AppLeftBy. $0"
    ${If} ${Silent}
      !insertmacro WriteErrorToConsole "${PRODUCTNAME} was uninstalled. $AppBlockedFile is still open in: $AppLeftBy. $0$\n"
      ; Windows' own number for "done, and a restart is needed".
      SetErrorLevel 3010
    ${ElseIf} $PassiveMode <> 1
      MessageBox MB_OK|MB_ICONINFORMATION "${PRODUCTNAME} was uninstalled.$\r$\n$\r$\nOne file is still there, because another program has it open:$\r$\n$AppBlockedFile$\r$\n$\r$\nOpen in: $AppLeftBy$\r$\n$\r$\n$0"
    ${EndIf}
  ${EndIf}

  ; Auto close if passive mode or updating
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    SetAutoClose true
  ${EndIf}
SectionEnd

!if "${INSTALLMODE}" == "both"
; Ours: "Who should Arborclone be installed for?"
Function AppInstallModePage
  ; Not asked when installing without questions, when updating, when this
  ; is already the relaunch for all users, or when installing over a copy
  ; (which keeps how it was installed; F1 of the 5 Dec retest).
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
  ${OrIf} $MultiUser.InstallMode == "AllUsers"
  ${OrIf} $AppExistingMode != ""
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "Who should ${PRODUCTNAME} be installed for?" "You can change this only by uninstalling and installing again."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateRadioButton} 0 10u 100% 12u "Just for me (recommended)"
  Pop $AppRadioMe
  ${NSD_CreateLabel} 12u 24u -12u 20u "Installs in your own user folder. No administrator rights are needed."
  Pop $0
  ${NSD_CreateRadioButton} 0 50u 100% 12u "Anyone who uses this computer"
  Pop $AppRadioAll
  ${NSD_CreateLabel} 12u 64u -12u 30u "Installs in Program Files and needs administrator rights. Each person still adds their own cloud storage and has their own ${PRODUCTNAME} folder."
  Pop $0
  ; Always "Just for me" to begin with (F12 of the 5 Dec retest). A copy
  ; already installed for everyone never gets here: it is upgraded as it is.
  ${NSD_Check} $AppRadioMe
  nsDialogs::Show
FunctionEnd

Function AppInstallModeLeave
  ${NSD_GetState} $AppRadioAll $0
  ${If} $0 == ${BST_CHECKED}
    ${If} $AppIsAdmin == "Admin"
      !insertmacro APP_SET_ALLUSERS
      !insertmacro APP_DEFAULT_INSTDIR
    ${Else}
      ; Start again with administrator rights, for all users.
      ExecShell "runas" "$EXEPATH" "/ALLUSERS"
      Quit
    ${EndIf}
  ${Else}
    !insertmacro APP_SET_CURRENTUSER
    !insertmacro APP_DEFAULT_INSTDIR
  ${EndIf}
FunctionEnd
!endif

Function RestorePreviousInstallLocation
  ; Install dir passed with `/D=` takes precedence
  ${If} $CmdLineInstallDir != ""
    StrCpy $INSTDIR $CmdLineInstallDir
    Return
  ${EndIf}

  ReadRegStr $PreviousInstallDir SHCTX "${MANUPRODUCTKEY}" ""
  ; Ours: a copy in the data folder (before 0.1.0-alpha.2) moves to the
  ; new place; the reinstall page uninstalls the old one first.
  ${If} $PreviousInstallDir == "$LOCALAPPDATA\${PRODUCTNAME}"
    Return
  ${EndIf}
  StrCmp $PreviousInstallDir "" +2 0
    StrCpy $INSTDIR $PreviousInstallDir
FunctionEnd

Function Skip
  Abort
FunctionEnd

Function SkipIfPassive
  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}
FunctionEnd
; Ours: the location page, skipped when installing over a copy (F1).
Function SkipIfPassiveOrUpgrade
  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}
  ${IfThen} $AppExistingMode != ""  ${|} Abort ${|}
FunctionEnd
Function un.SkipIfPassive
  ${IfThen} $PassiveMode = 1  ${|} Abort ${|}
FunctionEnd
