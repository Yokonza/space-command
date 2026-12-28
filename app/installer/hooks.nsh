; Space Command installer hooks. This file is included before the pages are defined.
; Our own welcome words: the stock text tells people to close all other applications, which is not needed.
!define MUI_WELCOMEPAGE_TEXT "This will install Space Command for you only. It does not need administrator rights.$\r$\n$\r$\nClick Next to continue."
; What "Delete the application data" removes, and what stays (review 17 #3).
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Space Command will be removed from your PC. Tick Delete the application data to also remove your settings, history and the API keys Space Command saved in Windows. Models you got through Ollama are Ollama's and are kept."

; r34a: an install that never leaves a mess (safe.nsh).
!include "${__FILEDIR__}\safe.nsh"

; r39e: an upgrade in the window asks nothing after Welcome: Tauri's passive mode skips its "uninstall first?" question
; (the old version stays until the new one is whole) and the folder and Start menu pages, which keep the old choices.
; A downgrade or the same version keeps Tauri's own question. The first page added after this line is Welcome.
Var ScUpgrade ; 1: over an older version, from the window
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE ScWelcomeLeave

!macro NSIS_HOOK_PREINSTALL
  ; Passive mode ends here: a running app is still asked about, and the Finish page comes.
  ${If} $ScUpgrade = 1
    StrCpy $PassiveMode 0
    SetAutoClose true
  ${EndIf}
  ; The app is closed first: its open files would stop the old folder from being put aside.
  !ifmacrodef CheckIfAppIsRunning
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !endif
  !insertmacro SC_BEFORE_COPY
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro SC_AFTER_COPY
!macroend

!macro NSIS_HOOK_PREFINISHPAGE
  !insertmacro SC_FUNCTIONS
  Function ScWelcomeLeave
    ReadRegStr $R0 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $R0 != ""
      ${VersionCompare} "${VERSION}" $R0 $R1
      ${IfThen} $R1 = 1 ${|} StrCpy $ScUpgrade 1 ${|}
      ${IfThen} $R1 = 1 ${|} StrCpy $PassiveMode 1 ${|}
    ${EndIf}
  FunctionEnd
!macroend

; Uninstall asks about data once: the "Delete the application data" box on the confirm page.
; An update runs this uninstaller with /UPDATE: then the data, keys and start entry always stay.
!macro NSIS_HOOK_PREUNINSTALL
  ; The app is still here: it removes exactly the keys it saved in Windows Credential Manager.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; A key Windows would not remove is shown, not hidden (review 19, 2 #3).
    nsExec::ExecToStack '"$INSTDIR\space-command.exe" --forget-keys'
    Pop $R0
    Pop $R1
    ${If} $R0 != 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "Some saved API keys were not removed.$\r$\n$R1" /SD IDOK
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ; Remove the start entry only when it starts this copy (review 17 #8: an update keeps it).
    ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Space Command"
    StrCmp $R0 '"$INSTDIR\space-command.exe" --tray' 0 +2
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Space Command"
  ${EndIf}
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$LOCALAPPDATA\SpaceCommand"
  ${EndIf}
!macroend
