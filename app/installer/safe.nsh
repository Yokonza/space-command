; Install that never leaves a mess (r34a). Included by hooks.nsh and by the test program checks/installer_safe.nsi
; (run by checks/installer_safe.py).
; Over an old install the old folder is renamed to "<folder>.sc-old" before any file is copied and is renamed back
; if the install fails, is stopped or the PC went off (the next run repairs it). A new install marks its folder with
; ".sc-new" and removes it with its Apps entry, shortcuts and start entry when it does not finish.
; The person's own files are never renamed away or deleted (22 Dec: any folder that was not empty was taken for an old
; install and deleted at the end). A folder with other files gets a folder of ours inside it; what they put into ours
; goes over to the new version.
; The person's data lives in %LOCALAPPDATA%\SpaceCommand, never in the install folder, so it is never touched here.
; Needs: PRODUCTNAME, MAINBINARYNAME, UNINSTKEY, MANUPRODUCTKEY. The test program defines SC_TEST (its folder) and PID.

!include LogicLib.nsh
!include FileFunc.nsh

Var ScState ; "" nothing changed yet, "old" the old folder is put aside, "new" a new folder is being filled
Var ScFreeMB ; set by the test program to fake a nearly full drive
Var ScRoot ; set by the test program to fake a drive root

; One plain sentence: a box in a window, the console in silent mode (no window that waits), and the log.
!macro SC_SAY MSG
  DetailPrint "${MSG}"
  ${If} ${Silent}
    ; The handle the caller gave (a pipe or file), else the console the installer was started from.
    System::Call 'kernel32::GetStdHandle(i -11)p.s'
    Pop $R9
    ${If} $R9 = 0
      System::Call 'kernel32::AttachConsole(i -1)'
      System::Call 'kernel32::GetStdHandle(i -11)p.s'
      Pop $R9
    ${EndIf}
    ${If} $R9 <> 0
    ${AndIf} $R9 <> -1
      FileWrite $R9 "${MSG}$\r$\n"
    ${EndIf}
  ${Else}
    MessageBox MB_OK|MB_ICONSTOP "${MSG}"
  ${EndIf}
!macroend

; Drops the old version, once what the person put into its folder is in the new one. Is one of those in use, all stays.
; shortcut: whole entries of the folder itself; a file put inside one of our own subfolders goes with the old version.
; A file only the old version had stays too, which does no harm.
!macro SC_DROP_DONE
  ; Only a folder we put aside (it carries our mark): never one the person named so.
  ${If} ${FileExists} "$INSTDIR.sc-done\.sc-version"
    StrCpy $R9 ""
    FindFirst $R7 $R8 "$INSTDIR.sc-done\*.*"
    ${DoWhile} $R8 != ""
      ${If} $R8 != "."
      ${AndIf} $R8 != ".."
      ${AndIf} $R8 != ".sc-version"
      ${AndIfNot} ${FileExists} "$INSTDIR\$R8"
        ClearErrors
        Rename "$INSTDIR.sc-done\$R8" "$INSTDIR\$R8"
        ${IfThen} ${Errors} ${|} StrCpy $R9 "stays" ${|}
      ${EndIf}
      FindNext $R7 $R8
    ${Loop}
    FindClose $R7
    ClearErrors
    ${IfThen} $R9 == "" ${|} RMDir /r "$INSTDIR.sc-done" ${|}
  ${EndIf}
!macroend

; $R8: "" when the install folder is empty or not there, else something in it. $R9: "ours" when it is an install of ours.
!macro SC_LOOK
  FindFirst $R7 $R8 "$INSTDIR\*.*"
  ${DoWhile} $R8 != ""
    ${If} $R8 != "."
    ${AndIf} $R8 != ".."
      ${Break}
    ${EndIf}
    FindNext $R7 $R8
  ${Loop}
  FindClose $R7
  StrCpy $R9 ""
  ; Our program, the mark of a new install that was cut off, or the saved folder with our uninstaller (a virus
  ; scanner may have taken the program). The saved folder alone is not: an uninstall leaves that key.
  ReadRegStr $R0 SHCTX "${MANUPRODUCTKEY}" ""
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
  ${OrIf} ${FileExists} "$INSTDIR\.sc-new"
    StrCpy $R9 "ours"
  ${ElseIf} $R0 == $INSTDIR
  ${AndIf} ${FileExists} "$INSTDIR\uninstall.exe"
    StrCpy $R9 "ours"
  ${EndIf}
  ClearErrors
!macroend

; Puts the old folder back, or removes a new one this run made from an empty folder. Safe to call when nothing
; was changed. RMDir /r only on a folder this run found empty, or on a marked one once all that is not ours left it.
!macro SC_UNDO
  SetOutPath $TEMP
  !insertmacro SC_DROP_DONE
  ${If} ${FileExists} "$INSTDIR.sc-old\.sc-version"
    ; The half new folder may hold their files by now: it is put aside, marked, and they come along below.
    ClearErrors
    ${If} ${FileExists} "$INSTDIR\*.*"
      FileOpen $R0 "$INSTDIR\.sc-version" w
      FileClose $R0
      Rename "$INSTDIR" "$INSTDIR.sc-done"
    ${EndIf}
    ${If} ${Errors}
      Delete "$INSTDIR\.sc-version"
    ${Else}
      Rename "$INSTDIR.sc-old" "$INSTDIR"
      ; The Apps entry names the old version again.
      FileOpen $R0 "$INSTDIR\.sc-version" r
      FileRead $R0 $R1
      FileClose $R0
      Delete "$INSTDIR\.sc-version"
      ${IfThen} $R1 != "" ${|} WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" $R1 ${|}
    ${EndIf}
  ${ElseIf} $ScState == "new"
  ${AndIf} ${FileExists} "$INSTDIR\.sc-new"
    RMDir /r "$INSTDIR"
    ; The Apps entry and shortcuts are written after the files: still another copy's when they name another folder.
    ReadRegStr $R0 SHCTX "${MANUPRODUCTKEY}" ""
    ${If} $R0 == $INSTDIR
      DeleteRegKey SHCTX "${UNINSTKEY}"
      DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
      !ifdef SC_TEST
        Delete "${SC_TEST}\start\${PRODUCTNAME}.lnk"
        Delete "${SC_TEST}\desk\${PRODUCTNAME}.lnk"
      !else
        Delete "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
        Delete "$DESKTOP\${PRODUCTNAME}.lnk"
      !endif
    ${EndIf}
    !ifdef SC_TEST
      !define /redef SC_RUNKEY "Software\sc-nsis-test-${PID}\Run"
    !else
      !define /redef SC_RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"
    !endif
    ; The start entry goes only when it starts this copy.
    ReadRegStr $R0 HKCU "${SC_RUNKEY}" "${PRODUCTNAME}"
    ${If} $R0 == '"$INSTDIR\${MAINBINARYNAME}.exe" --tray'
      DeleteRegValue HKCU "${SC_RUNKEY}" "${PRODUCTNAME}"
    ${EndIf}
  ${EndIf}
  !insertmacro SC_DROP_DONE
  StrCpy $ScState ""
!macroend

; Before any file is copied: repair an earlier run that did not finish, check the room, put the old folder aside.
!macro SC_BEFORE_COPY
  ; A second installer at the same time would put back or delete what the first is writing.
  !ifdef SC_TEST
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "SpaceCommandSetup-${PID}") p .R0 ?e'
  !else
    System::Call 'kernel32::CreateMutexW(p 0, i 0, w "SpaceCommandSetup") p .R0 ?e'
  !endif
  Pop $R1
  ${If} $R1 = 183
    !insertmacro SC_SAY "The Space Command installer is already running. Let it finish first."
    SetErrorLevel 6
    Quit
  ${EndIf}
  ; A drive root is never filled or cleaned up as our folder (an empty USB drive looks empty).
  ${GetRoot} "$INSTDIR" $R5
  ${IfThen} $ScRoot != "" ${|} StrCpy $R5 $ScRoot ${|}
  ${If} $INSTDIR == $R5
  ${OrIf} $INSTDIR == "$R5\"
    StrCpy $INSTDIR "$R5\${PRODUCTNAME}"
  ${EndIf}
  !insertmacro SC_UNDO
  !insertmacro SC_LOOK
  ${If} $R8 != ""
  ${AndIf} $R9 != "ours"
    StrCpy $R9 $INSTDIR 1 -1
    ${IfThen} $R9 == "\" ${|} StrCpy $INSTDIR $INSTDIR -1 ${|}
    StrCpy $INSTDIR "$INSTDIR\${PRODUCTNAME}"
    !insertmacro SC_UNDO
    !insertmacro SC_LOOK
    ${If} $R8 != ""
    ${AndIf} $R9 != "ours"
      !insertmacro SC_SAY "$INSTDIR has other files in it, so nothing was changed. Pick another folder."
      SetErrorLevel 5
      Quit
    ${EndIf}
  ${EndIf}
  ; Room for the new files plus 200 MB, and over an old install for the old files too.
  SectionGetSize 0 $R1
  ${GetSize} "$INSTDIR" "/S=0K" $R2 $R3 $R4
  ${IfThen} $R2 == "" ${|} StrCpy $R2 0 ${|}
  IntOp $R1 $R1 + $R2
  IntOp $R1 $R1 + 1023
  IntOp $R1 $R1 / 1024
  IntOp $R1 $R1 + 200
  ${GetRoot} "$INSTDIR" $R5
  ${If} $ScFreeMB != ""
    StrCpy $R6 $ScFreeMB
  ${Else}
    System::Call 'kernel32::GetDiskFreeSpaceExW(w "$R5\", *l .R6, p 0, p 0)'
    System::Int64Op $R6 / 1048576
    Pop $R6
  ${EndIf}
  ${If} $R6 < $R1
    RMDir "$INSTDIR"
    !insertmacro SC_SAY "Space Command needs $R1 MB free on drive $R5, but only $R6 MB is free. Free up some space or pick another folder."
    SetErrorLevel 3
    Quit
  ${EndIf}
  !insertmacro SC_LOOK
  ${If} $R8 != ""
    ; Our mark goes in first: a power cut right after the rename still leaves a folder we know is ours.
    ReadRegStr $R1 SHCTX "${UNINSTKEY}" "DisplayVersion"
    FileOpen $R0 "$INSTDIR\.sc-version" w
    FileWrite $R0 $R1
    FileClose $R0
    ; Rename fails while any file inside is in use, and then nothing was changed.
    ClearErrors
    Rename "$INSTDIR" "$INSTDIR.sc-old"
    ${If} ${Errors}
      Delete "$INSTDIR\.sc-version"
      !insertmacro SC_SAY "A file in $INSTDIR is in use, so nothing was changed. Close Space Command and any program using that folder, then run the installer again."
      SetErrorLevel 4
      Quit
    ${EndIf}
    StrCpy $ScState "old"
  ${Else}
    StrCpy $ScState "new"
  ${EndIf}
  CreateDirectory "$INSTDIR"
  ${If} $ScState == "new"
    FileOpen $R0 "$INSTDIR\.sc-new" w
    FileClose $R0
  ${EndIf}
  SetOutPath "$INSTDIR"
!macroend

; Everything was written: drop the old folder (renamed first, so a stop here never brings it back).
!macro SC_AFTER_COPY
  SetOutPath $TEMP
  Rename "$INSTDIR.sc-old" "$INSTDIR.sc-done"
  !insertmacro SC_DROP_DONE
  Delete "$INSTDIR\.sc-new"
  StrCpy $ScState ""
  SetOutPath "$INSTDIR"
!macroend

; A failed or stopped install puts everything back.
!macro SC_FUNCTIONS
  Function .onInstFailed
    ${If} $ScState != ""
      !insertmacro SC_UNDO
    ${EndIf}
  FunctionEnd
!macroend

; A file that cannot be written offers Retry or Cancel, never Ignore (Ignore would finish a broken install).
AllowSkipFiles off
FileErrorText "Space Command could not write $\r$\n$0$\r$\nThe drive may be full or the file in use. Retry, or Cancel to put everything back as it was."
