; Crochets de l'installeur NSIS de pooka (bundle.windows.nsis.installerHooks, tauri.conf.json).

; Avant la copie : un exe encore ouvert (pooka-mcp d'une session Claude Code, un plugin) ne peut
; pas être remplacé, mais Windows permet de le renommer. Chaque exe du dossier devient
; `<nom>.exe.old` ; pooka-app fait le ménage à son lancement suivant (setup.rs). Sauf l'avatar :
; juste après ce crochet, Tauri le cherche par son chemin pour le fermer (CheckIfAppIsRunning),
; et ses plugins s'arrêtent avec lui. Et sauf le désinstalleur, que Tauri réécrit.
!macro NSIS_HOOK_PREINSTALL
  Push $R8
  Push $R9
  FindFirst $R8 $R9 "$INSTDIR\*.exe"
  pooka_rename_next:
    StrCmp $R9 "" pooka_rename_done
    StrCmp $R9 "pooka-app.exe" pooka_rename_skip
    StrCmp $R9 "uninstall.exe" pooka_rename_skip
    Delete "$INSTDIR\$R9.old"
    Rename "$INSTDIR\$R9" "$INSTDIR\$R9.old"
  pooka_rename_skip:
    FindNext $R8 $R9
    Goto pooka_rename_next
  pooka_rename_done:
  FindClose $R8
  Pop $R9
  Pop $R8
!macroend

; Après la copie : le dossier de pooka dans le PATH de l'utilisateur.
!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\pooka-app.exe" setup install'
!macroend

; Avant la désinstallation : le PATH sans le dossier de pooka.
!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\pooka-app.exe" setup uninstall'
!macroend

; Après : les exe renommés par une mise à jour, que Tauri ne connaît pas, puis le dossier s'il est
; vide.
!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\*.exe.old"
  RMDir "$INSTDIR"
!macroend
