!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ClearErrors
    ExecWait '"$INSTDIR\routesmith-worker.exe" --unregister' $0
    ${If} ${Errors}
    ${OrIf} $0 <> 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "Could not verify daily task removal. Close Routesmith, check Automation, then retry." /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
!macroend
