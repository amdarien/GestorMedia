Unicode True
RequestExecutionLevel user
!include "MUI2.nsh"
!ifndef BUILD
  !error "Indica la carpeta de entrega con /DBUILD"
!endif
Name "GestorMedia Beta"
OutFile "${BUILD}\GestorMedia-2.0.0-beta.1-Instalador.exe"
InstallDir "$LOCALAPPDATA\Programs\GestorMedia Beta"
!define MUI_ICON "..\..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\..\src-tauri\icons\icon.ico"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GestorMediaNativeBeta"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\GestorMedia.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"
Section
  SetOutPath "$INSTDIR"
  File "${BUILD}\GestorMedia.exe"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\GestorMedia Beta.lnk" "$INSTDIR\GestorMedia.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "GestorMedia Beta"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "2.0.0-beta.1"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\GestorMedia.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
SectionEnd
Section "Uninstall"
  Delete "$SMPROGRAMS\GestorMedia Beta.lnk"
  Delete "$INSTDIR\GestorMedia.exe"
  Delete "$INSTDIR\Desinstalar.exe"
  DeleteRegKey HKCU "${KEY}"
  RMDir "$INSTDIR"
SectionEnd
