; comp installer (NSIS 3, Modern UI 2). Built by tools\make-release.ps1 -Installer:
;   makensis /DVERSION=<v> /DSTAGE=<staged release folder> /DOUTFILE=<exe> tools\installer\comp.nsi
; The staged folder is the same one the release zip is made from. make-release.ps1
; also writes files.nsh next to it: one Delete per installed file and one RMDir per
; folder, so the uninstaller removes exactly what was installed and keeps everything
; the player made (Save, Songs, own noteskins and skin copies).

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel admin
ManifestDPIAware true

!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"

!define APP "comp"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\comp"
!define REDIST "vc_redist.x64.exe"

Name "${APP}"
Caption "${APP} ${VERSION} setup"
OutFile "${OUTFILE}"
InstallDir "C:\Games\comp"
InstallDirRegKey HKLM "${UNINST_KEY}" "InstallLocation"
BrandingText "${APP} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "LegalCopyright" "comp and Etterna contributors"

!define MUI_ICON "${__FILEDIR__}\..\..\src\archutils\Win32\comp.ico"
!define MUI_UNICON "${__FILEDIR__}\..\..\src\archutils\Win32\comp.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "${__FILEDIR__}\header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "${__FILEDIR__}\header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${__FILEDIR__}\welcome.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${__FILEDIR__}\welcome.bmp"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TEXT "This will install ${APP} ${VERSION}, an offline 4K rhythm game built on Etterna.$\r$\n$\r$\nIf ${APP} is already installed in the folder you pick, it is updated: your profile, scores, settings and songs are kept.$\r$\n$\r$\nClick Next to continue."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${STAGE}\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Program\comp.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Play ${APP} now"
; the "readme" checkbox is used for the desktop shortcut
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Create a desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION DesktopShortcut
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "${APP} needs 64-bit Windows."
        Abort
    ${EndIf}
    SetRegView 64
    SetShellVarContext all
FunctionEnd

Function un.onInit
    SetRegView 64
    SetShellVarContext all
FunctionEnd

Function DesktopShortcut
    SetOutPath "$INSTDIR\Program"
    CreateShortCut "$DESKTOP\${APP}.lnk" "$INSTDIR\Program\comp.exe"
FunctionEnd

Section "comp" SecMain
    SectionIn RO

    ; an older install here: remove its files first (keeps the player's own files)
    ReadRegStr $0 HKLM "${UNINST_KEY}" "InstallLocation"
    ${If} $0 == $INSTDIR
    ${AndIf} ${FileExists} "$INSTDIR\Uninstall.exe"
        DetailPrint "Removing the previous version..."
        CopyFiles /SILENT "$INSTDIR\Uninstall.exe" "$PLUGINSDIR\old-uninstall.exe"
        ExecWait '"$PLUGINSDIR\old-uninstall.exe" /S _?=$INSTDIR'
    ${EndIf}

    SetOutPath "$INSTDIR"
    File /r "${STAGE}\*.*"
    CreateDirectory "$INSTDIR\Songs"
    CreateDirectory "$INSTDIR\Save"

    ; Visual C++ runtime (does nothing when a same or newer one is installed)
    SetOutPath "$PLUGINSDIR"
    File "${STAGE}\..\${REDIST}"
    DetailPrint "Installing the Visual C++ runtime..."
    ExecWait '"$PLUGINSDIR\${REDIST}" /install /quiet /norestart'

    ; DirectX 9 extensions (d3dx9_43.dll): not part of Windows, comp cannot start without it
    ${DisableX64FSRedirection}
    ${IfNot} ${FileExists} "$SYSDIR\d3dx9_43.dll"
        MessageBox MB_YESNO|MB_ICONINFORMATION "${APP} needs the DirectX End-User Runtime (d3dx9), which is not installed on this PC.$\r$\n$\r$\nOpen Microsoft's download page for it now?" IDNO +2
        ExecShell "open" "https://www.microsoft.com/en-us/download/details.aspx?id=35"
    ${EndIf}
    ${EnableX64FSRedirection}

    ; shortcuts: start menu and one in the install folder, like Etterna's installer
    SetOutPath "$INSTDIR\Program"
    CreateDirectory "$SMPROGRAMS\${APP}"
    CreateShortCut "$SMPROGRAMS\${APP}\${APP}.lnk" "$INSTDIR\Program\comp.exe"
    CreateShortCut "$SMPROGRAMS\${APP}\Uninstall ${APP}.lnk" "$INSTDIR\Uninstall.exe"
    CreateShortCut "$INSTDIR\${APP}.lnk" "$INSTDIR\Program\comp.exe"

    WriteUninstaller "$INSTDIR\Uninstall.exe"
    WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP}"
    WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "comp"
    WriteRegStr HKLM "${UNINST_KEY}" "URLInfoAbout" "https://github.com/wikipoetic/comp"
    WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\Program\comp.exe"
    WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    !include "${STAGE}\..\files.nsh"
    RMDir /r "$INSTDIR\Cache"
    RMDir /r "$INSTDIR\Logs"
    Delete "$INSTDIR\${APP}.lnk"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\${APP}\${APP}.lnk"
    Delete "$SMPROGRAMS\${APP}\Uninstall ${APP}.lnk"
    RMDir "$SMPROGRAMS\${APP}"
    Delete "$DESKTOP\${APP}.lnk"
    DeleteRegKey HKLM "${UNINST_KEY}"
SectionEnd
