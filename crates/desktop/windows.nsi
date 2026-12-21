Unicode true
Name "Routesmith"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Routesmith"
RequestExecutionLevel user
Icon "assets\icon.ico"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Routesmith"
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section
  SetOutPath "$INSTDIR"
  File "..\..\target\release\routesmith-native.exe"
  File "..\..\target\release\routesmith-worker.exe"
  File "..\..\LICENSE"
  File "assets\OFL.txt"
  File "assets\LICENSE-LUCIDE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Routesmith"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  CreateShortcut "$SMPROGRAMS\Routesmith.lnk" "$INSTDIR\routesmith-native.exe"
SectionEnd

Section "Uninstall"
  ClearErrors
  ExecWait '"$INSTDIR\routesmith-worker.exe" --unregister' $0
  IfErrors failed
  StrCmp $0 0 clean
  failed:
    MessageBox MB_OK|MB_ICONEXCLAMATION "Could not verify daily task removal. Turn off daily sync in Routesmith and retry." /SD IDOK
    SetErrorLevel 1
    Abort
  clean:
    Delete "$SMPROGRAMS\Routesmith.lnk"
    Delete "$INSTDIR\routesmith-native.exe"
    Delete "$INSTDIR\routesmith-worker.exe"
    Delete "$INSTDIR\OFL.txt"
    Delete "$INSTDIR\LICENSE-LUCIDE"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\Uninstall.exe"
    DeleteRegKey HKCU "${KEY}"
    RMDir "$INSTDIR"
SectionEnd
