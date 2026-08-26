; SysMon Installer (NSIS)
!include "MUI2.nsh"
!include "LogicLib.nsh"

!define APP_NAME "SysMon"
; Version can be overridden from CI: makensis -DAPP_VERSION=v0.7.0 installer.nsi
!ifndef APP_VERSION
  !define APP_VERSION "0.7.0"
!endif
; Override exe path from CI: makensis -DEXE_PATH=target\release\sysmon.exe
!ifndef EXE_PATH
  !define EXE_PATH "..\target\x86_64-pc-windows-msvc\release\sysmon.exe"
!endif
!define APP_PUBLISHER "SysMon"
!define SVC_NAME "SysMon"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "SysMon-Setup-${APP_VERSION}.exe"
InstallDir "$LOCALAPPDATA\${APP_NAME}"
InstallDirRegKey HKCU "Software\${APP_NAME}" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "${NSISDIR}\Contrib\Graphics\Icons\modern-install.ico"
!define MUI_UNICON "${NSISDIR}\Contrib\Graphics\Icons\modern-uninstall.ico"

; Installer pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_PAGE_CUSTOMFUNCTION_PRE ComponentsPre
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\sysmon.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"
!insertmacro MUI_PAGE_FINISH

; Uninstaller pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "TradChinese"

Function ComponentsPre
  ; nothing custom yet; hook reserved for future dynamic sections
FunctionEnd

Section "!SysMon Application" SEC_APP
    SectionIn RO
    SetOutPath "$INSTDIR"
    File "${EXE_PATH}"

    WriteUninstaller "$INSTDIR\Uninstall.exe"
    WriteRegStr HKCU "Software\${APP_NAME}" "InstallDir" "$INSTDIR"

    ; Start Menu shortcuts
    CreateDirectory "$SMPROGRAMS\${APP_NAME}"
    CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\sysmon.exe"
    CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall.lnk" "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Background Service (auto-start with Windows)" SEC_SERVICE
    ; Stop and remove any existing service first
    ExecWait 'sc stop ${SVC_NAME}'
    Sleep 1500
    ExecWait 'sc delete ${SVC_NAME}'

    DetailPrint "Installing ${SVC_NAME} service..."
    ExecWait 'sc create ${SVC_NAME} binPath= "\"$INSTDIR\sysmon.exe\" --service" start= auto DisplayName= "${APP_NAME}"' $0
    ${If} $0 != 0
        DetailPrint "Service creation failed (code $0). Continuing without service."
    ${Else}
        ExecWait 'sc description ${SVC_NAME} "${APP_NAME} system monitor background service"'
        ExecWait 'sc failure ${SVC_NAME} reset= 86400 actions= restart/5000/restart/10000/restart/30000'
        ExecWait 'sc start ${SVC_NAME}'
        WriteRegDWORD HKCU "Software\${APP_NAME}" "ServiceInstalled" 1
        DetailPrint "Service installed and started."
    ${EndIf}
SectionEnd

Section -Post
    ; GUI autostart only makes sense when the service is NOT installed.
    ReadRegDWORD $0 HKCU "Software\${APP_NAME}" "ServiceInstalled"
    ${If} $0 == 1
        DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APP_NAME}"
    ${Else}
        WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APP_NAME}" "$INSTDIR\sysmon.exe"
    ${EndIf}
SectionEnd

Function .onInit
  StrCpy $1 ${SEC_SERVICE}
FunctionEnd

Function .onSelChange
  ; Service and app are both selected by default; no exclusivity enforced.
FunctionEnd

Section "Uninstall"
    ; Stop and remove service
    ExecWait 'sc stop ${SVC_NAME}'
    Sleep 1500
    ExecWait 'sc delete ${SVC_NAME}'

    ; Kill GUI process if running
    nsExec::ExecToLog 'taskkill /IM sysmon.exe /F'

    ; Remove autostart entries
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APP_NAME}"
    DeleteRegKey /ifempty HKCU "Software\${APP_NAME}"

    ; Remove files (keep config.toml + data/ so user data survives reinstalls;
    ; users can delete them manually from %LOCALAPPDATA%\SysMon)
    Delete "$INSTDIR\sysmon.exe"
    Delete "$INSTDIR\Uninstall.exe"

    Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
    Delete "$SMPROGRAMS\${APP_NAME}\Uninstall.lnk"
    RMDir "$SMPROGRAMS\${APP_NAME}"

    MessageBox MB_YESNO|MB_ICONQUESTION "Do you also want to delete settings and traffic history data?" IDNO SkipData
        Delete "$INSTDIR\config.toml"
        RMDir /r "$INSTDIR\data"
SkipData:
    RMDir "$INSTDIR"
SectionEnd
