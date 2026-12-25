; Installatore per il solo utente: niente amministratore. Lo compila windows/pacchetto.sh, che definisce VERSIONE, DA e FUORI.
Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!define ELENCO "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kalulu"

Name "Kalulu"
OutFile "${FUORI}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Kalulu"
InstallDirRegKey HKCU "${ELENCO}" "InstallLocation"
SetCompressor /SOLID lzma
ManifestDPIAware true
VIProductVersion "${VERSIONE}.0"
VIAddVersionKey "ProductName" "Kalulu"
VIAddVersionKey "FileDescription" "Kalulu setup"
VIAddVersionKey "FileVersion" "${VERSIONE}"
VIAddVersionKey "ProductVersion" "${VERSIONE}"
VIAddVersionKey "LegalCopyright" "GPL-3.0"

!define MUI_ICON "${DA}\..\kalulu.ico"
!define MUI_UNICON "${DA}\..\kalulu.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\kalulu.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; La prima vale per chi ha Windows in un'altra lingua.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Italian"
LangString APERTO ${LANG_ENGLISH} "Kalulu is open. Close it, from the icon next to the clock too, and try again."
LangString APERTO ${LANG_ITALIAN} "Kalulu è aperto. Chiudilo, anche dall'icona vicino all'orologio, e riprova."
LangString TUTTO ${LANG_ENGLISH} "Delete your settings, sign-ins, history and the songs downloaded in Kalulu too?"
LangString TUTTO ${LANG_ITALIAN} "Cancellare anche impostazioni, accessi, cronologia e brani scaricati dentro Kalulu?"

; Un programma aperto non si può sostituire: si aspetta che venga chiuso.
!macro ASPETTA dove
Function ${dove}Libero
  ${Do}
    ClearErrors
    ${IfNot} ${FileExists} "$INSTDIR\kalulu.exe"
      Return
    ${EndIf}
    FileOpen $0 "$INSTDIR\kalulu.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      Return
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(APERTO)" /SD IDCANCEL IDRETRY +3
    SetErrorLevel 2
    Quit
  ${Loop}
FunctionEnd
!macroend
!insertmacro ASPETTA ""
!insertmacro ASPETTA "un."

Section
  Call Libero
  SetOutPath "$INSTDIR"
  File /r "${DA}\*"
  WriteUninstaller "$INSTDIR\Disinstalla.exe"
  CreateShortcut "$SMPROGRAMS\Kalulu.lnk" "$INSTDIR\kalulu.exe"
  WriteRegStr HKCU "Software\Classes\kalulu" "" "URL:Kalulu"
  WriteRegStr HKCU "Software\Classes\kalulu" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\kalulu\DefaultIcon" "" "$INSTDIR\kalulu.exe,0"
  WriteRegStr HKCU "Software\Classes\kalulu\shell\open\command" "" '"$INSTDIR\kalulu.exe" "%1"'
  WriteRegStr HKCU "${ELENCO}" "DisplayName" "Kalulu"
  WriteRegStr HKCU "${ELENCO}" "DisplayVersion" "${VERSIONE}"
  WriteRegStr HKCU "${ELENCO}" "DisplayIcon" "$INSTDIR\kalulu.exe,0"
  WriteRegStr HKCU "${ELENCO}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ELENCO}" "UninstallString" '"$INSTDIR\Disinstalla.exe"'
  WriteRegStr HKCU "${ELENCO}" "QuietUninstallString" '"$INSTDIR\Disinstalla.exe" /S'
  WriteRegDWORD HKCU "${ELENCO}" "NoModify" 1
  WriteRegDWORD HKCU "${ELENCO}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${ELENCO}" "EstimatedSize" $0
SectionEnd

Section "Uninstall"
  Call un.Libero
  ; Solo i file messi da qui: la cartella può averla scelta l'utente.
  !include "${DA}\..\togli.nsh"
  Delete "$INSTDIR\Disinstalla.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Kalulu.lnk"
  DeleteRegKey HKCU "Software\Classes\kalulu"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\Kalulu"
  DeleteRegKey HKCU "${ELENCO}"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(TUTTO)" /SD IDNO IDNO fine
  RMDir /r "$APPDATA\Kalulu"
  RMDir /r "$LOCALAPPDATA\Kalulu"
  fine:
SectionEnd
