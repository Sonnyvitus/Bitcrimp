; Bitcrimp Windows NSIS Installer (Per-User, LZMA, Silent-Update-faehig)
Unicode True

!ifndef VERSION
  !define VERSION "1.2.1"
!endif

!define APP_NAME "Bitcrimp"
!define EXE_NAME "bitcrimp.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Bitcrimp"

Name "${APP_NAME} ${VERSION}"
OutFile "Bitcrimp_${VERSION}_x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show

!include "MUI2.nsh"
!include "FileFunc.nsh"

!define MUI_ICON "..\assets\icons\icon.ico"
!define MUI_UNICON "..\assets\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "English"

Section "Bitcrimp" SecMain
  SectionIn RO

  ; Laufende Instanz schliessen. WICHTIG: kein /T - beim Auto-Update ist dieser Installer selbst
  ; ein Kindprozess von bitcrimp.exe und wuerde sich mit /T mitbeenden (Update dann nie installiert).
  ; Bitcrimp bricht beim Beenden laufende Encodes ab, das kann dauern: bis zu 60 s warten.
  nsExec::ExecToLog 'taskkill /IM ${EXE_NAME}'
  StrCpy $R2 0
  wait_for_exit:
    nsExec::ExecToStack 'cmd /c tasklist /FI "IMAGENAME eq ${EXE_NAME}" /NH | find /I "${EXE_NAME}"'
    Pop $R3
    Pop $R4
    StrCmp $R3 "0" 0 app_closed
    IntOp $R2 $R2 + 1
    IntCmp $R2 120 force_close 0 force_close
    Sleep 500
    Goto wait_for_exit
  force_close:
    nsExec::ExecToLog 'taskkill /F /IM ${EXE_NAME}'
    Sleep 1500
  app_closed:

  SetOutPath "$INSTDIR"
  File "..\target\release\${EXE_NAME}"

  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${EXE_NAME}" "" "$INSTDIR\${EXE_NAME}" 0
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\uninstall.exe"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Sonnyvitus"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXE_NAME}"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"

  ; Nach Silent-Auto-Update automatisch wieder starten, falls /AUTOSTART uebergeben wurde
  ClearErrors
  ${GetParameters} $R0
  ${GetOptions} $R0 "/AUTOSTART" $R1
  IfErrors +2 0
    Exec '"$INSTDIR\${EXE_NAME}"'
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'taskkill /F /IM ${EXE_NAME} /T'
  Sleep 300

  Delete "$INSTDIR\${EXE_NAME}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
