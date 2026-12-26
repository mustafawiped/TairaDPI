; TairaDPI installer hooks. Saved as UTF-8 with BOM.
!include LogicLib.nsh

; Macros expand where they are inserted, so the folder is fixed here.
!define TAIRA_HOOKS_DIR "${__FILEDIR__}"
; An update keeps the settings unless the user chooses otherwise; the function is in English.nsh.
!define MUI_CUSTOMFUNCTION_GUIINIT TairaKeepSettings
Var TairaExit
Var TairaPowerShell

; Tauri includes this file before it inserts the installer languages, so the
; texts are chosen at run time instead of with LangString: Turkish when the
; installer runs in Turkish (1055), English otherwise. Show every text through
; one of these two macros; scripts/test-setup-service.ps1 checks this.
!macro TAIRA_STOP_MESSAGE TURKISH ENGLISH
  ${If} $LANGUAGE == 1055
    MessageBox MB_ICONSTOP|MB_OK "${TURKISH}" /SD IDOK
  ${Else}
    MessageBox MB_ICONSTOP|MB_OK "${ENGLISH}" /SD IDOK
  ${EndIf}
!macroend

!macro TAIRA_DETAIL TURKISH ENGLISH
  ${If} $LANGUAGE == 1055
    DetailPrint "${TURKISH}"
  ${Else}
    DetailPrint "${ENGLISH}"
  ${EndIf}
!macroend

!macro TAIRA_RUN_SETUP ACTION
  InitPluginsDir
  File "/oname=$PLUGINSDIR\setup-service.ps1" "${TAIRA_HOOKS_DIR}\setup-service.ps1"
  StrCpy $TairaPowerShell "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
  ${IfNot} ${FileExists} "$TairaPowerShell"
    StrCpy $TairaPowerShell "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
  ${EndIf}
  nsExec::ExecToLog /OEM '"$TairaPowerShell" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\setup-service.ps1" -Action ${ACTION} -InstallDir "$INSTDIR"'
  Pop $TairaExit
!macroend

; The Stop and Uninstall actions set a WinDivert64.sys file in use aside in the
; same folder as WinDivert64.sys.N.old. Those copies are deleted right away, or
; at restart while still in use. The live WinDivert64.sys path is never left to
; a restart: that would delete the new file of an install made in between. The
; flag is cleared so that the finish page does not ask for a restart.
!macro TAIRA_DELETE_OLD_DRIVER
  ${If} ${FileExists} "$INSTDIR\WinDivert64.sys.*.old"
    Delete /REBOOTOK "$INSTDIR\WinDivert64.sys.*.old"
    ${If} ${RebootFlag}
      SetRebootFlag false
      !insertmacro TAIRA_DETAIL \
        "Kullanımdaki eski WinDivert64.sys kopyası bilgisayar yeniden başlatılınca silinecek." \
        "The old WinDivert64.sys copy in use will be deleted when the computer restarts."
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ${If} "$INSTDIR" != "$PROGRAMFILES64\TairaDPI"
    !insertmacro TAIRA_STOP_MESSAGE \
      "TairaDPI yalnızca $PROGRAMFILES64\TairaDPI klasörüne kurulabilir. Klasörü değiştirmeden yeniden deneyin." \
      "TairaDPI can only be installed in $PROGRAMFILES64\TairaDPI. Try again without changing the folder."
    SetOutPath "$TEMP"
    RMDir "$INSTDIR"
    Abort
  ${EndIf}
  !insertmacro CheckIfAppIsRunning "${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro TAIRA_RUN_SETUP Stop
  ${If} $TairaExit != 0
    !insertmacro TAIRA_STOP_MESSAGE \
      "TairaDPI kuruluma hazırlanamadı. Kurulum dosyalara dokunmadan durdu; ayrıntılar listede." \
      "Could not prepare TairaDPI for setup. Setup stopped without touching any files; see the list for details."
    Abort
  ${EndIf}
  SetOutPath "$INSTDIR"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro TAIRA_RUN_SETUP Install
  ${If} $TairaExit != 0
    !insertmacro TAIRA_STOP_MESSAGE \
      "TairaDPI hizmeti kurulamadı; ayrıntılar listede. Ayarlar > Uygulamalar'dan TairaDPI'yi kaldırıp kurulumu yeniden çalıştırın." \
      "Could not install the TairaDPI service; see the list for details. Remove TairaDPI in Settings > Apps, then run setup again."
    Abort
  ${EndIf}
  !insertmacro TAIRA_DELETE_OLD_DRIVER
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro TAIRA_RUN_SETUP Uninstall
  ${If} $TairaExit != 0
    !insertmacro TAIRA_STOP_MESSAGE \
      "TairaDPI hizmeti kaldırılamadı; dosyalar silinmedi. Ayrıntılar listede." \
      "Could not remove the TairaDPI service; no files were deleted. See the list for details."
    Abort
  ${EndIf}
!macroend

; The template already removes an empty folder. If a side copy is left, the
; folder is removed at restart once it is empty; with other files in it, it stays.
!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro TAIRA_DELETE_OLD_DRIVER
  ${If} ${FileExists} "$INSTDIR\*.*"
    RMDir /REBOOTOK "$INSTDIR"
    SetRebootFlag false
  ${EndIf}
!macroend
