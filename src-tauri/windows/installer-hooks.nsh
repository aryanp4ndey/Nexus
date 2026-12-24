; Check before the maintenance page can run the previous uninstaller, then
; again before changing files. Tauri's single-instance plugin names its mutex
; <identifier>-sim without the optional semver feature.
!define MUI_CUSTOMFUNCTION_GUIINIT NexusPreflight
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.NexusPreflight

!macro NexusStop reason
  IfSilent +2
  MessageBox MB_OK|MB_ICONSTOP "${reason}"
  SetErrorLevel 2
  Quit
!macroend

!macro NexusCheckInstance mutex
  Push $0
  Push $1
  System::Call 'kernel32::OpenMutexW(i 0x100000, i 0, w "${mutex}") p .r0 ?e'
  Pop $1
  ${If} $0 != 0
    System::Call 'kernel32::CloseHandle(p r0)'
    !insertmacro NexusStop "NEXUS is running. Choose Quit NEXUS from the tray or title-bar menu, then run setup again."
  ${ElseIf} $1 != 2
    ; Only ERROR_FILE_NOT_FOUND indicates an absent mutex.
    !insertmacro NexusStop "Setup could not verify whether NEXUS is running. Close NEXUS and retry."
  ${EndIf}
  Pop $1
  Pop $0
!macroend

!macro NexusCheckRuntime appGuid
  Push $0
  ; EdgeUpdate registers the machine runtime in the 32-bit registry view.
  SetRegView 32
  ReadRegStr $0 HKLM "Software\Microsoft\EdgeUpdate\Clients\${appGuid}" "pv"
  SetRegView lastused
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${appGuid}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    !insertmacro NexusStop "Microsoft Edge WebView2 Runtime is required. Install or repair the Evergreen Runtime through Microsoft or your administrator, then retry."
  ${EndIf}
  Pop $0
!macroend

Function NexusPreflight
  !insertmacro NexusCheckInstance "dev.nexus.workspace-sim"
  !insertmacro NexusCheckRuntime "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
FunctionEnd

Function un.NexusPreflight
  !insertmacro NexusCheckInstance "dev.nexus.workspace-sim"
FunctionEnd

!macro NSIS_HOOK_PREINSTALL
  Call NexusPreflight
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Call un.NexusPreflight
!macroend
