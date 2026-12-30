; Before the program is removed it takes back its links with the programs of the AIs, or they would
; go on calling a program that is no longer there. A newer version keeps them: an update says so,
; and an installer started by hand runs the uninstaller in its own folder, while who removes the
; program runs a copy of it among the temporary files.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} $EXEDIR != $INSTDIR
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" unlink'
  ${EndIf}
!macroend
