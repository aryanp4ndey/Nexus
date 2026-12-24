; No installation, registry writes or process control. Exercise the same
; preflight macros as the release bundle using isolated names.
Unicode true
RequestExecutionLevel user
SilentInstall silent
Name "NEXUS preflight test"
OutFile "${OUTPUT}"
!include LogicLib.nsh
!include "..\..\src-tauri\windows\installer-hooks.nsh"

Section
  !insertmacro NexusCheckInstance "${TEST_MUTEX}"
  !insertmacro NexusCheckRuntime "${TEST_GUID}"
  SetErrorLevel 0
SectionEnd
