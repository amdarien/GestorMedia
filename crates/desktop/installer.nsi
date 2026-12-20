Unicode True
RequestExecutionLevel user
!include "MUI2.nsh"
!include "FileFunc.nsh"
!define VERSION "2.1.0"
SetCompressor /SOLID lzma
VIProductVersion "2.1.0.0"
VIAddVersionKey "ProductName" "GestorMedia"
VIAddVersionKey "FileDescription" "Instalador de GestorMedia"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GestorMedia"
Var testing
!ifndef BUILD
  !error "Indica la carpeta de entrega con /DBUILD"
!endif
Name "GestorMedia"
OutFile "${BUILD}\GestorMedia-${VERSION}-Instalador.exe"
InstallDir "$LOCALAPPDATA\GestorMedia"
!define MUI_ICON "..\..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\..\src-tauri\icons\icon.ico"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GestorMedia"
!define MUI_WELCOMEPAGE_TEXT "Cierra GestorMedia antes de continuar. El instalador conservará tus vídeos, la biblioteca y los datos de versiones anteriores. Si vienes de la versión 1, revisa la clave de TMDB y tus preferencias después de instalar."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\GestorMedia.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"
Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/TEST" $1
  IfErrors normal
  StrCpy $testing "1"
  Return
normal:
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  StrCmp $0 "" done
  StrCpy $2 $0 1
  StrCmp $2 '$\"' 0 +2
  StrCpy $0 $0 -1 1
  IfFileExists "$0\GestorMedia.exe" 0 done
  StrCpy $INSTDIR $0
done:
FunctionEnd
Section
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "${BUILD}\GestorMedia.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  StrCmp $testing "1" done
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  CreateShortcut "$SMPROGRAMS\GestorMedia.lnk" "$INSTDIR\GestorMedia.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "GestorMedia"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\GestorMedia.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
done:
SectionEnd
Section "Uninstall"
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/TEST" $1
  IfErrors normal
  Goto files
normal:
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" 0 files
  Delete "$SMPROGRAMS\GestorMedia.lnk"
  DeleteRegKey HKCU "${KEY}"
files:

  Delete "$INSTDIR\GestorMedia.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd