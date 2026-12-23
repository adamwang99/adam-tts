; Installs over an earlier version without asking: the program files of the old
; version are removed first, the user's data stays. Voices, tasks and settings
; are in %LOCALAPPDATA%\ChickenTTS, which no uninstaller touches.
;
; This file is included before the template declares its variables, so code that
; needs them waits in a macro.

; The name of the app up to 3.1.1. To Windows that is another program.
!define FORMER_NAME "Chicken TTS"
!define FORMER_BINARY "chicken-tts.exe"
!define FORMER_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${FORMER_NAME}"

; 1 after the welcome page found an earlier version.
Var ReplacesOldVersion
Var FormerDir

; Taken by the first page, the welcome page.
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE LeaveWelcome

; Inserted outside any section, once every variable is known.
!macro NSIS_HOOK_PREFINISHPAGE
  Function LeaveWelcome
    ReadRegStr $0 SHCTX "${UNINSTKEY}" "UninstallString"
    ReadRegStr $1 SHCTX "${FORMER_KEY}" "UninstallString"
    ${If} "$0$1" != ""
      ; Passive mode skips the questions about the old version and the folder.
      StrCpy $ReplacesOldVersion 1
      StrCpy $PassiveMode 1
    ${EndIf}
  FunctionEnd
!macroend

; `_?=` makes an uninstaller run in place, so ExecWait really waits. If it
; fails, the new files are installed all the same.
!macro RemoveVersion DIR FLAGS
  DetailPrint "Removing the earlier version, keeping your voices and projects"
  ; Not from inside the folder that is about to go.
  SetOutPath $TEMP
  ExecWait '"${DIR}\uninstall.exe" /S ${FLAGS} _?=${DIR}'
  Delete "${DIR}\uninstall.exe"
  RMDir "${DIR}"
  SetOutPath $INSTDIR
!macroend

!macro NSIS_HOOK_PREINSTALL
  ${If} $ReplacesOldVersion = 1
    ; From here on as usual: ask before closing the app, show the last page.
    StrCpy $PassiveMode 0
  ${EndIf}

  ReadRegStr $0 SHCTX "${UNINSTKEY}" "UninstallString"
  ${If} $0 != ""
    Call GetPreviousInstallLocation
    ${If} ${FileExists} "$PreviousInstallDir\uninstall.exe"
      !insertmacro CheckIfAppIsRunning "$PreviousInstallDir\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
      ; /UPDATE keeps shortcuts, autostart and the window's own storage.
      !insertmacro RemoveVersion "$PreviousInstallDir" "/UPDATE"
    ${EndIf}
  ${EndIf}

  ReadRegStr $FormerDir SHCTX "${FORMER_KEY}" "UninstallString"
  ${If} $FormerDir != ""
    ; "C:\...\uninstall.exe" in quotes, like the template does for its own.
    StrCpy $FormerDir $FormerDir -1 1
    ${GetParent} $FormerDir $FormerDir
    ${If} ${FileExists} "$FormerDir\uninstall.exe"
      !insertmacro CheckIfAppIsRunning "$FormerDir\${FORMER_BINARY}" "${FORMER_NAME}"
      ; Its shortcuts go too: this version makes its own, under the new name.
      !insertmacro RemoveVersion "$FormerDir" ""
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; SHCNE_ASSOCCHANGED: Windows keeps showing the icon of the earlier version on
  ; the desktop and the taskbar until it is told to look again.
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
