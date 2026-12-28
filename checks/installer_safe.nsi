; r34a test program: the same hooks as the real installer (app/installer/hooks.nsh and safe.nsh), its own name,
; folder (/D=), and registry root HKCU\Software\sc-nsis-test-<pid>. Built and run only by checks/installer_safe.py.
; Defines from the driver: PID, SC_TEST (its Temp folder), PAYLOAD, OUT, VERSION.
Unicode true
RequestExecutionLevel user
SilentInstall silent
!define PRODUCTNAME "SC NSIS Test"
!define MAINBINARYNAME "sc-nsis-test"
!define UNINSTKEY "Software\sc-nsis-test-${PID}\Uninstall"
!define MANUPRODUCTKEY "Software\sc-nsis-test-${PID}\Product"
Name "${PRODUCTNAME}"
OutFile "${OUT}"
InstallDir "${SC_TEST}\default"
!include WordFunc.nsh
!include "${__FILEDIR__}\..\app\installer\hooks.nsh"

Var PassiveMode ; Tauri's own: 1 skips its questions
Var CrashAt
Var CancelAt
Var LimitKB
Var Ticks
Var Written

!insertmacro NSIS_HOOK_PREFINISHPAGE

; After each write: a power cut, a cancel, or a drive that is full past LimitKB.
!macro TICK KB
  IntOp $Ticks $Ticks + 1
  IntOp $Written $Written + ${KB}
  ${If} $Ticks = $CrashAt
    System::Call 'kernel32::ExitProcess(i 9)'
  ${EndIf}
  ${If} $Ticks = $CancelAt
    Abort
  ${EndIf}
  ${If} $LimitKB != ""
  ${AndIf} $Written > $LimitKB
    DetailPrint "The drive is full."
    Abort
  ${EndIf}
!macroend

Function .onInit
  SetShellVarContext current
  ${GetParameters} $R0
  ${GetOptions} $R0 "/CRASHAT=" $CrashAt
  ${GetOptions} $R0 "/CANCELAT=" $CancelAt
  ${GetOptions} $R0 "/LIMITKB=" $LimitKB
  ${GetOptions} $R0 "/FREEMB=" $ScFreeMB
  ${GetOptions} $R0 "/ROOT=" $ScRoot
  ClearErrors
  ${GetOptions} $R0 "/WELCOME=" $R3
  ${IfNot} ${Errors}
    ; Only what leaving the Welcome page decides.
    Call ScWelcomeLeave
    FileOpen $R2 $R3 w
    FileWrite $R2 "$PassiveMode|$R0|$R1"
    FileClose $R2
    Quit
  ${EndIf}
FunctionEnd

Section Install
  SetOutPath $INSTDIR
  !insertmacro NSIS_HOOK_PREINSTALL
  File "/oname=${MAINBINARYNAME}.exe" "${PAYLOAD}\main.bin"
  !insertmacro TICK 400
  File "${PAYLOAD}\a.dll"
  !insertmacro TICK 400
  File "${PAYLOAD}\b.dll"
  !insertmacro TICK 400
  File "${PAYLOAD}\c.dll"
  !insertmacro TICK 400
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" "$INSTDIR"
  CreateDirectory "${SC_TEST}\start"
  CreateDirectory "${SC_TEST}\desk"
  CreateShortcut "${SC_TEST}\start\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  CreateShortcut "${SC_TEST}\desk\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
  ; The app writes its start entry itself; a rollback must still take a new one away.
  WriteRegStr HKCU "Software\sc-nsis-test-${PID}\Run" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --tray'
  !insertmacro TICK 1
  !insertmacro NSIS_HOOK_POSTINSTALL
SectionEnd
