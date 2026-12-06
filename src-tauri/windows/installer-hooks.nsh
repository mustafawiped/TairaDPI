; TairaDPI kurulum kancaları. UTF-8 BOM ile kaydedilir.
!include LogicLib.nsh

; Makrolar eklendikleri yerde açıldığı için klasör burada sabitlenir.
!define TAIRA_HOOKS_DIR "${__FILEDIR__}"
Var TairaExit
Var TairaPowerShell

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

; Stop ve Uninstall eylemleri kullanımdaki WinDivert64.sys dosyasını aynı
; klasörde WinDivert64.sys.N.old adıyla yana alır. Bu kopyalar hemen, hâlâ
; kullanımdaysa yeniden başlatmada silinir. Asıl WinDivert64.sys yolu hiçbir
; zaman yeniden başlatmaya bırakılmaz: araya giren bir kurulumun yeni dosyası
; silinirdi. Bitiş sayfası yeniden başlatma sormasın diye bayrak temizlenir.
!macro TAIRA_DELETE_OLD_DRIVER
  ${If} ${FileExists} "$INSTDIR\WinDivert64.sys.*.old"
    Delete /REBOOTOK "$INSTDIR\WinDivert64.sys.*.old"
    ${If} ${RebootFlag}
      SetRebootFlag false
      DetailPrint "Kullanımdaki eski WinDivert64.sys kopyası bilgisayar yeniden başlatılınca silinecek."
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ${If} "$INSTDIR" != "$PROGRAMFILES64\TairaDPI"
    MessageBox MB_ICONSTOP|MB_OK "TairaDPI yalnızca $PROGRAMFILES64\TairaDPI klasörüne kurulabilir. Klasörü değiştirmeden yeniden deneyin." /SD IDOK
    SetOutPath "$TEMP"
    RMDir "$INSTDIR"
    Abort
  ${EndIf}
  !insertmacro CheckIfAppIsRunning "${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro TAIRA_RUN_SETUP Stop
  ${If} $TairaExit != 0
    MessageBox MB_ICONSTOP|MB_OK "TairaDPI kuruluma hazırlanamadı. Kurulum dosyalara dokunmadan durdu; ayrıntılar listede." /SD IDOK
    Abort
  ${EndIf}
  SetOutPath "$INSTDIR"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro TAIRA_RUN_SETUP Install
  ${If} $TairaExit != 0
    MessageBox MB_ICONSTOP|MB_OK "TairaDPI hizmeti kurulamadı; ayrıntılar listede. Ayarlar > Uygulamalar'dan TairaDPI'yi kaldırıp kurulumu yeniden çalıştırın." /SD IDOK
    Abort
  ${EndIf}
  !insertmacro TAIRA_DELETE_OLD_DRIVER
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CheckIfAppIsRunning "${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro TAIRA_RUN_SETUP Uninstall
  ${If} $TairaExit != 0
    MessageBox MB_ICONSTOP|MB_OK "TairaDPI hizmeti kaldırılamadı; dosyalar silinmedi. Ayrıntılar listede." /SD IDOK
    Abort
  ${EndIf}
!macroend

; Şablon boş klasörü zaten siler. Yana alınmış bir kopya kaldıysa klasör
; yeniden başlatmada, boşalmışsa kaldırılır; içinde başka dosya varsa kalır.
!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro TAIRA_DELETE_OLD_DRIVER
  ${If} ${FileExists} "$INSTDIR\*.*"
    RMDir /REBOOTOK "$INSTDIR"
    SetRebootFlag false
  ${EndIf}
!macroend
