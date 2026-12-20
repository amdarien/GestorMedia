Unicode True
RequestExecutionLevel user
!include "MUI2.nsh"
!include "FileFunc.nsh"
!define VERSION "2.2.2"
SetCompressor /SOLID lzma
VIProductVersion "2.2.2.0"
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
Caption "GestorMedia ${VERSION} · Instalación"
UninstallCaption "GestorMedia · Desinstalación"
BrandingText "GestorMedia   /   Desktop   ${VERSION}"
!define MUI_BGCOLOR "0E1513"
!define MUI_TEXTCOLOR "DDE4E1"
!define MUI_INSTFILESPAGE_COLORS "4FDBC8 161D1B"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "welcome.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "welcome.bmp"
!define MUI_ABORTWARNING
!define MUI_UNABORTWARNING
OutFile "${BUILD}\GestorMedia-${VERSION}-Instalador.exe"
InstallDir "$LOCALAPPDATA\GestorMedia"
!define MUI_ICON "obsidian.ico"
!define MUI_UNICON "obsidian.ico"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GestorMedia"
!define MUI_WELCOMEPAGE_TITLE "GestorMedia ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Organiza películas y series desde tu equipo.$\r$\n$\r$\nCierra GestorMedia antes de continuar. Si ya la tienes instalada, se conservarán tu biblioteca, historial y preferencias.$\r$\n$\r$\nEn el siguiente paso podrás revisar la carpeta de instalación."
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_HEADER_TEXT "Carpeta de GestorMedia"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\GestorMedia.exe"
!define MUI_FINISHPAGE_TITLE "GestorMedia está lista"
!define MUI_FINISHPAGE_TEXT "La versión ${VERSION} se instaló correctamente. Puedes abrir GestorMedia ahora o desde el menú Inicio."
!define MUI_FINISHPAGE_RUN_TEXT "Abrir GestorMedia"
!insertmacro MUI_PAGE_FINISH
!define MUI_WELCOMEPAGE_TITLE "Desinstalar GestorMedia"
!define MUI_WELCOMEPAGE_TEXT "Se retirarán la aplicación y el acceso directo.$\r$\n$\r$\nTus vídeos, la carpeta Biblioteca y los datos del programa se conservarán. Cierra GestorMedia antes de continuar."
!insertmacro MUI_UNPAGE_WELCOME
!define MUI_UNCONFIRMPAGE_TEXT_TOP "Revisa la carpeta antes de continuar. Puedes cancelar para mantener la aplicación instalada."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "Desinstalación finalizada"
!define MUI_FINISHPAGE_TEXT "Se retiró GestorMedia. Las carpetas Datos y Biblioteca se han conservado en su ubicación original."
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "Spanish"
!macro CheckSandbox
  ReadRegStr $2 HKCU "${KEY}" "InstallLocation"
  StrCmp "$INSTDIR" "$LOCALAPPDATA\GestorMedia" unsafe
  StrCmp "$INSTDIR" "$2" unsafe
  IfFileExists "$INSTDIR\.gm-test-sandbox" safe unsafe
unsafe:
  SetErrorLevel 87
  Quit
safe:
!macroend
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
  StrCmp $testing "1" 0 install
  !insertmacro CheckSandbox
install:
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "${BUILD}\GestorMedia.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  StrCmp $testing "1" done
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  CreateShortcut "$SMPROGRAMS\GestorMedia.lnk" "$INSTDIR\GestorMedia.exe" "" "$INSTDIR\GestorMedia.exe" 0
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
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
  !insertmacro CheckSandbox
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
