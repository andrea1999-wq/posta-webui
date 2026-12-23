; Installer per utente: niente permessi da amministratore. Lo compila scripts/windows.mjs.
Unicode true
!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!include FileFunc.nsh
!define CHIAVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\Posta"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
Name "Posta"
OutFile "${USCITA}"
InstallDir "$LOCALAPPDATA\Programs\Posta"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "Posta ${VERSIONE}"
VIProductVersion "${VERSIONE}.0"
VIAddVersionKey ProductName "Posta"
VIAddVersionKey FileDescription "Installazione di Posta"
VIAddVersionKey FileVersion "${VERSIONE}"
VIAddVersionKey ProductVersion "${VERSIONE}"
VIAddVersionKey LegalCopyright "AGPL-3.0"
!define MUI_ICON "icons/icon.ico"
!define MUI_UNICON "icons/icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Posta.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Apri Posta"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Italian"
!ifdef FIRMA
  !uninstfinalize '${FIRMA} "%1"' = 0
!endif

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "Posta richiede Windows 10 o 11 a 64 bit."
    Abort
  ${EndIf}
  ; WebView2 c'è già su Windows 11 e su quasi tutti i Windows 10.
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ReadRegStr $1 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} "$0$1" == ""
  ${OrIf} "$0$1" == "0.0.0.0"
    MessageBox MB_ICONEXCLAMATION|MB_YESNO "Manca WebView2, il componente di Microsoft che mostra le pagine. Apro la pagina da cui scaricarlo?$\r$\n$\r$\nDopo averlo installato, riapri questa installazione." IDNO +2
      ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/#download"
    Abort
  ${EndIf}
FunctionEnd

; Posta resta accesa vicino all'orologio: per sostituirla va chiusa.
!macro Chiudi
  ReadEnvStr $1 USERNAME
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM Posta.exe /FI "USERNAME eq $1"'
  Pop $0
  Sleep 800
!macroend

Section
  !insertmacro Chiudi
  ; Windows può tenere occupato il programma ancora un attimo: si aspetta che si possa togliere.
  StrCpy $2 0
  ${While} ${FileExists} "$INSTDIR\Posta.exe"
    Delete "$INSTDIR\Posta.exe"
    ${IfNot} ${FileExists} "$INSTDIR\Posta.exe"
      ${ExitWhile}
    ${EndIf}
    IntOp $2 $2 + 1
    ${If} $2 > 40
      SetErrorLevel 3
      ${If} ${Silent}
        Exec '"$INSTDIR\Posta.exe" --nascosta'
      ${EndIf}
      Abort "Posta è ancora aperta: chiudila e riprova."
    ${EndIf}
    Sleep 500
  ${EndWhile}
  SetOutPath "$INSTDIR"
  File "/oname=Posta.exe" "${PROGRAMMA}"
  File "/oname=WebView2Loader.dll" "${LOADER}"
  File "/oname=LICENZA.txt" "../LICENSE"
  WriteUninstaller "$INSTDIR\Disinstalla.exe"
  CreateShortcut "$SMPROGRAMS\Posta.lnk" "$INSTDIR\Posta.exe"
  WriteRegStr HKCU "${CHIAVE}" "DisplayName" "Posta"
  WriteRegStr HKCU "${CHIAVE}" "DisplayVersion" "${VERSIONE}"
  WriteRegStr HKCU "${CHIAVE}" "Publisher" "Posta"
  WriteRegStr HKCU "${CHIAVE}" "DisplayIcon" "$INSTDIR\Posta.exe"
  WriteRegStr HKCU "${CHIAVE}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${CHIAVE}" "UninstallString" '"$INSTDIR\Disinstalla.exe"'
  WriteRegStr HKCU "${CHIAVE}" "QuietUninstallString" '"$INSTDIR\Disinstalla.exe" /S'
  WriteRegDWORD HKCU "${CHIAVE}" "NoModify" 1
  WriteRegDWORD HKCU "${CHIAVE}" "NoRepair" 1
  ; Aggiornamento avviato da Posta: si riapre com'era.
  ${If} ${Silent}
    ${GetParameters} $3
    ClearErrors
    ${GetOptions} $3 "/MOSTRA" $4
    ${If} ${Errors}
      Exec '"$INSTDIR\Posta.exe" --nascosta'
    ${Else}
      Exec '"$INSTDIR\Posta.exe"'
    ${EndIf}
  ${EndIf}
SectionEnd

Section Uninstall
  !insertmacro Chiudi
  Delete "$INSTDIR\Posta.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENZA.txt"
  Delete "$INSTDIR\Disinstalla.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Posta.lnk"
  DeleteRegValue HKCU "${RUN}" "Posta"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\it.posta.app"
  DeleteRegKey HKCU "${CHIAVE}"
  ; L'accesso resta sul computer solo se lo si vuole; la posta è comunque sul server.
  MessageBox MB_ICONQUESTION|MB_YESNO "Cancello anche l'accesso salvato su questo computer? La posta resta sul tuo server." /SD IDNO IDNO fine
    RMDir /r "$LOCALAPPDATA\it.posta.app"
    RMDir /r "$APPDATA\it.posta.app"
  fine:
SectionEnd
