Unicode true
!include "MUI2.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "1.0.0"
!endif
!ifndef OUTPUT_FILE
  !define OUTPUT_FILE "${__FILEDIR__}\..\target\release\DNS-Jumper-Setup.exe"
!endif

Name "DNS Jumper"
OutFile "${OUTPUT_FILE}"
InstallDir "$PROGRAMFILES64\DNS Jumper"
InstallDirRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "InstallLocation"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "${__FILEDIR__}\..\resources\dnsjumper.ico"
!define MUI_UNICON "${__FILEDIR__}\..\resources\dnsjumper.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\dnsjumper.exe"
!define MUI_FINISHPAGE_RUN_TEXT "启动 DNS Jumper"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

VIProductVersion "${APP_VERSION}.0"
VIFileVersion "${APP_VERSION}.0"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "ProductName" "DNS Jumper"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "FileDescription" "DNS Jumper Windows 安装程序"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "FileVersion" "${APP_VERSION}.0"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=${LANG_SIMPCHINESE} "LegalCopyright" "Copyright (c) DNS Jumper contributors"

Section "DNS Jumper" SEC_MAIN
  SetShellVarContext all
  SetOutPath "$INSTDIR"
  File "${__FILEDIR__}\..\target\release\dnsjumper.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$SMPROGRAMS\DNS Jumper"
  CreateShortcut "$SMPROGRAMS\DNS Jumper\DNS Jumper.lnk" "$INSTDIR\dnsjumper.exe"
  CreateShortcut "$SMPROGRAMS\DNS Jumper\卸载 DNS Jumper.lnk" "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\DNS Jumper.lnk" "$INSTDIR\dnsjumper.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "DisplayName" "DNS Jumper"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "DisplayIcon" "$INSTDIR\dnsjumper.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "Publisher" "DNS Jumper contributors"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper" "NoRepair" 1
SectionEnd

Section "卸载 DNS Jumper"
  SetShellVarContext all
  Delete "$DESKTOP\DNS Jumper.lnk"
  Delete "$SMPROGRAMS\DNS Jumper\DNS Jumper.lnk"
  Delete "$SMPROGRAMS\DNS Jumper\卸载 DNS Jumper.lnk"
  RMDir "$SMPROGRAMS\DNS Jumper"
  Delete "$INSTDIR\dnsjumper.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\DNS Jumper"
SectionEnd
