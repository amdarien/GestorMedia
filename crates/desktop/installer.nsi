Unicode True
RequestExecutionLevel user
!include "MUI2.nsh"
!include "FileFunc.nsh"
!define VERSION "2.2.7"
SetCompressor /SOLID lzma
VIProductVersion "2.2.7.0"
VIAddVersionKey "ProductName" "GestorMedia"
VIAddVersionKey "FileDescription" "Instalador de GestorMedia"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GestorMedia"
Var testing
!include "Win\COM.nsh"
Var desktopLink
; Only remove a shortcut that still points to this installation.
!macro RemoveOwnLink
  IfFileExists "$desktopLink" 0 linkDone
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r3 ""
  ${If} $3 P<> 0
    ${IUnknown::QueryInterface} $3 '("${IID_IPersistFile}",.r4)'
    ${If} $4 P<> 0
      ${IPersistFile::Load} $4 '("$desktopLink",0).r5'
      ${If} $5 = 0
        ${IShellLink::GetPath} $3 '(.r6,${NSIS_MAX_STRLEN},0,0).r5'
        ${If} $5 = 0
        ${AndIf} $6 == "$INSTDIR\GestorMedia.exe"
          Delete "$desktopLink"
        ${EndIf}
      ${EndIf}
      ${IUnknown::Release} $4 ""
    ${EndIf}
    ${IUnknown::Release} $3 ""
  ${EndIf}
linkDone:
!macroend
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
!define MUI_WELCOMEPAGE_TEXT "Se retirarán la aplicación y sus accesos directos del escritorio y del menú Inicio.$\r$\n$\r$\nTus vídeos, la carpeta Biblioteca y los datos del programa se conservarán. Cierra GestorMedia antes de continuar."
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
  ClearErrors
  ${GetOptions} $0 "/UPDATEPID=" $1
  IfErrors regular
  ReadRegStr $2 HKCU "${KEY}" "InstallLocation"
  IfFileExists "$2\GestorMedia.exe" 0 stopUpdate
  System::Call 'kernel32::OpenProcess(i 0x100000,i 0,i r1)p.r3'
  StrCmp $3 0 regular
  System::Call 'kernel32::WaitForSingleObject(p r3,i 60000)i.r4'
  System::Call 'kernel32::CloseHandle(p r3)'
  StrCmp $4 0 regular
stopUpdate:
  SetErrorLevel 1
  Quit
regular:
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
  StrCpy $desktopLink "$DESKTOP\GestorMedia.lnk"
  StrCmp $testing "1" 0 +2
  StrCpy $desktopLink "$INSTDIR\GestorMedia.lnk"
  IfFileExists "$desktopLink" keepLink
  CreateShortcut "$desktopLink" "$INSTDIR\GestorMedia.exe" "" "$INSTDIR\GestorMedia.exe" 0
keepLink:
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
  StrCpy $desktopLink "$INSTDIR\GestorMedia.lnk"
  Goto checkLink
normal:
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" 0 files
  Delete "$SMPROGRAMS\GestorMedia.lnk"
  DeleteRegKey HKCU "${KEY}"
  StrCpy $desktopLink "$DESKTOP\GestorMedia.lnk"
checkLink:
  !insertmacro RemoveOwnLink
files:

  Delete "$INSTDIR\GestorMedia.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
