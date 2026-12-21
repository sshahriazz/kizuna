; Windows installer for the desktop app (NSIS 3, zlib licence). Installs for
; the current user only (no administrator prompt) into
; %LOCALAPPDATA%\Programs\<name>, adds Start menu and optional desktop
; shortcuts, and registers an uninstaller in Settings → Apps.
;
; deploy/desktop/package-windows.sh calls it:
;   makensis /DNAME=... /DID=... /DVERSION=... /DBINARY=... /DICON=... /DOUTFILE=... kizuna.nsi

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include "MUI2.nsh"

Name "${NAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "Software\${ID}" "InstallDir"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${ID}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\kizuna-desktop.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open ${NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "${NAME}" SecApp
  SectionIn RO
  ; A running copy holds the .exe open.
  nsExec::Exec 'taskkill /IM kizuna-desktop.exe /F'
  SetOutPath "$INSTDIR"
  File "/oname=kizuna-desktop.exe" "${BINARY}"
  File "/oname=kizuna.ico" "${ICON}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\kizuna-desktop.exe" "" "$INSTDIR\kizuna.ico"

  WriteRegStr HKCU "Software\${ID}" "InstallDir" "$INSTDIR"
  ; Invite links (kizuna://<server>/invite/<code>) open the app with the link (G78).
  WriteRegStr HKCU "Software\Classes\kizuna" "" "URL:Kizuna invite"
  WriteRegStr HKCU "Software\Classes\kizuna" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\kizuna\DefaultIcon" "" "$INSTDIR\kizuna.ico"
  WriteRegStr HKCU "Software\Classes\kizuna\shell\open\command" "" '"$INSTDIR\kizuna-desktop.exe" "%1"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Kizuna"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\kizuna.ico"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\kizuna-desktop.exe" "" "$INSTDIR\kizuna.ico"
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM kizuna-desktop.exe /F'
  Delete "$INSTDIR\kizuna-desktop.exe"
  Delete "$INSTDIR\kizuna.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\${ID}"
  DeleteRegKey HKCU "Software\Classes\kizuna"
  ; Settings and pane sizes (%APPDATA%\<name>) stay, as on the other systems.
SectionEnd
