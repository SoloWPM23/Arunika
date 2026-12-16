; Hook installer NSIS Arunika: membersihkan folder sidecar lama sebelum file versi baru disalin dan asosiasi .arunika yang tertinggal saat uninstall.

; Menutup Arunika lalu menghapus folder sidecar lama milik Arunika saja, dengan percobaan ulang selama proses sidecar masih berhenti.
!macro NSIS_HOOK_PREINSTALL
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  IfFileExists "$INSTDIR\sidecar\arunikaSidecar.exe" 0 arunikaSidecarRemoved
  StrCpy $R9 0
  arunikaRemoveSidecar:
    RMDir /r "$INSTDIR\sidecar"
    IfFileExists "$INSTDIR\sidecar\*.*" 0 arunikaSidecarRemoved
    IntOp $R9 $R9 + 1
    IntCmp $R9 20 arunikaSidecarRemoved
    Sleep 500
    Goto arunikaRemoveSidecar
  arunikaSidecarRemoved:
!macroend

; Menghapus asosiasi .arunika yang masih menunjuk ke Arunika, karena cadangan asosiasi berisi Arunika sendiri setelah update.
!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $R9 HKCU "Software\Classes\.arunika" ""
  StrCmp $R9 "Arunika notebook" 0 arunikaAssociationKept
    DeleteRegKey HKCU "Software\Classes\.arunika"
  arunikaAssociationKept:
!macroend
