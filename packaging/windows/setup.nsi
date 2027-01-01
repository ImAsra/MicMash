Unicode true
!include "FileFunc.nsh"
Var Updating
!include "MUI2.nsh"
!include "nsDialogs.nsh"
Var QuitStatus
Var QuitButton
!include "x64.nsh"
!include "WinVer.nsh"
!define PRODUCT "MicMash"
!define REMOVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\MicMash"
!define DRIVER "SYSTEM\CurrentControlSet\Services\VBAudioVACMME"
!define RUNTIME "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Name "MicMash ${VERSION} (Windows preview)"
OutFile "${ROOT}/target-windows/MicMash-Setup-x64.exe"
InstallDir "$PROGRAMFILES64\MicMash"
RequestExecutionLevel admin
SetCompressor zlib
!define MUI_ICON "${ROOT}/src-tauri/icons/icon.ico"
!define MUI_UNICON "${ROOT}/src-tauri/icons/icon.ico"
!define MUI_WELCOMEPAGE_TEXT "Install MicMash for Windows x64. All components are included offline. Quit MicMash before upgrading.$\r$\n$\r$\nVoice chat uses VB-CABLE, a separate driver by VB-Audio. Setup always offers the VB-Audio installer. Skip it if your cable already works. You may need to restart Windows. Keep your usual speakers and microphone selected in Windows.$\r$\n$\r$\nVB-CABLE is donationware. Contributions are welcome at www.vb-cable.com."
!insertmacro MUI_PAGE_WELCOME
Page custom CheckMicMash ConfirmClosed
!insertmacro MUI_PAGE_LICENSE "${ROOT}/LICENSE"
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "MicMash is installed"
!define MUI_FINISHPAGE_TEXT_LARGE
!define MUI_FINISHPAGE_TEXT "Click Finish to close setup.$\r$\n$\r$\nThanks to VB-Audio for creating VB-CABLE. If it helps you use MicMash, please consider supporting their work."
!define MUI_FINISHPAGE_LINK "Donate to VB-Audio for VB-CABLE"
!define MUI_FINISHPAGE_LINK_LOCATION "https://shop.vb-audio.com/en/win-apps/11-vb-cable.html"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Open MicMash"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchMicMash
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  IfErrors manual
    StrCpy $Updating 1
    SetSilent silent
manual:
  ReadEnvStr $0 "PROCESSOR_ARCHITEW6432"
  StrCmp $0 "" 0 +2
    ReadEnvStr $0 "PROCESSOR_ARCHITECTURE"
  ${If} $0 != "AMD64"
    MessageBox MB_ICONSTOP "MicMash requires x64 Windows."
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "Windows 10 or later is required."
    Abort
  ${EndIf}
FunctionEnd


; Probe the actual installed files without truncating them. Allow the updater
; and any remaining clip playback processes time to finish releasing images.
!macro CheckWritable filename
  ${If} ${FileExists} "$INSTDIR\${filename}"
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\${filename}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r1'
    StrCmp $1 -1 busy
    System::Call 'kernel32::CloseHandle(p r1)'
  ${EndIf}
!macroend

!macro WaitForMicMash
  StrCpy $0 24
probe:
  !insertmacro CheckWritable "MicMash.exe"
  !insertmacro CheckWritable "WebView2Loader.dll"
  Goto ready
busy:
  Sleep 250
  IntOp $0 $0 - 1
  IntCmp $0 0 prompt prompt probe
prompt:
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Setup cannot access the installed MicMash files.$\r$\n$\r$\nRight-click MicMash in the system tray and choose Quit. Closing the window may leave it running. Wait for any clips to finish, then choose Retry.$\r$\n$\r$\nIf MicMash is already closed, check file permissions or restart Windows." IDRETRY retryProbe
  SetErrorLevel 1
  Abort
retryProbe:
  StrCpy $0 24
  Goto probe
ready:
  ClearErrors
!macroend

Function CheckRuntime
  SetRegView 32
  ReadRegStr $0 HKLM "${RUNTIME}" "pv"
  SetRegView 64
  StrCmp $0 "0.0.0.0" 0 +2
    StrCpy $0 ""
FunctionEnd

Section "MicMash"
  SetShellVarContext all
  Call CheckRuntime
  StrCmp $0 "" 0 runtimeReady
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File /oname=WebView2.exe "${ROOT}/target-windows/offline/webview.exe"
  DetailPrint "Installing the bundled Microsoft WebView2 Runtime..."
  ExecWait '"$PLUGINSDIR\WebView2.exe" /silent /install' $1
  Call CheckRuntime
  StrCmp $0 "" 0 runtimeReady
  MessageBox MB_ICONSTOP "WebView2 setup failed ($1). Restart Windows and retry this installer."
  Abort
runtimeReady:
  !insertmacro WaitForMicMash
  SetOutPath "$INSTDIR"
  File /oname=MicMash.exe "${BIN}/linux-soundboard.exe"
  File "${BIN}/WebView2Loader.dll"
  File /oname=LICENSE.txt "${ROOT}/LICENSE"
  File "${ROOT}/packaging/windows/ReadMe.txt"
  File "${ROOT}/packaging/windows/Notices.txt"
  SetOutPath "$INSTDIR\VB-CABLE"
  File "${ROOT}/target-windows/offline/cable/*"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKLM "${REMOVE}" "DisplayName" "MicMash (Windows preview)"
  WriteRegStr HKLM "${REMOVE}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${REMOVE}" "DisplayIcon" "$INSTDIR\MicMash.exe"
  WriteRegStr HKLM "${REMOVE}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  CreateShortcut "$SMPROGRAMS\MicMash.lnk" "$INSTDIR\MicMash.exe"
  SetOutPath "$INSTDIR\VB-CABLE"
  CreateShortcut "$SMPROGRAMS\MicMash - VB-CABLE Setup.lnk" "$INSTDIR\VB-CABLE\VBCABLE_Setup_x64.exe"
  StrCmp $Updating 1 done
  ; A service entry can outlive removal. Never suppress the vendor setup.
  ReadRegStr $2 HKLM "${DRIVER}" "ImagePath"
  StrCmp $2 "" fresh
  MessageBox MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION "Windows has a VB-CABLE driver entry. Open VB-Audio setup to check or reinstall it?$\r$\n$\r$\nChoose No if your cable works. To use a separate free Hi-Fi Cable or paid A+B / C+D, open Settings > Cable wizard after setup. If you just removed it, restart Windows first. If setup offers Remove Driver, cancel unless you want to remove the existing cable.$\r$\n$\r$\nYou can reopen MicMash - VB-CABLE Setup from Start." /SD IDNO IDNO done
  Goto launchCable
fresh:
  MessageBox MB_YESNO|MB_ICONQUESTION "Open the included VB-CABLE installer for voice chat? Choose Install Driver in the next window. Select No for private playback only.$\r$\n$\r$\nVB-CABLE is donationware by VB-Audio. Contributions are welcome at www.vb-cable.com." /SD IDNO IDNO done
launchCable:
  ClearErrors
  ExecWait '"$INSTDIR\VB-CABLE\VBCABLE_Setup_x64.exe"' $1
  IfErrors launchFailed
  ; Only claim a newly created service. Preserve existing ownership on upgrade.
  StrCmp $2 "" 0 checked
  ReadRegStr $0 HKLM "${DRIVER}" "ImagePath"
  StrCmp $0 "" skipped
  WriteRegDWORD HKLM "${REMOVE}" "AddedCable" 1
checked:
  MessageBox MB_OK "If you installed or removed the driver, restart Windows. Check your default microphone and speakers in Windows Sound settings."
  Goto done
launchFailed:
  MessageBox MB_ICONEXCLAMATION "Could not open VB-Audio setup. Restart Windows and open MicMash - VB-CABLE Setup from Start."
  Goto done
skipped:
  MessageBox MB_OK "The driver was not detected. To retry, open MicMash - VB-CABLE Setup from Start."
done:
SectionEnd

Function .onInstSuccess
  ${If} $Updating == 1
    Call LaunchMicMash
  ${EndIf}
FunctionEnd

Function LaunchMicMash
  ClearErrors
  ; Delegate launch to the signed-in desktop instead of inheriting setup elevation.
  SetOutPath "$INSTDIR"
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\MicMash.exe"'
  IfErrors 0 finished
  MessageBox MB_OK "MicMash is installed. Open it from Start."
finished:
FunctionEnd

Section "Uninstall"
  !insertmacro WaitForMicMash
  SetShellVarContext all
  SetRegView 64
  ReadRegDWORD $0 HKLM "${REMOVE}" "AddedCable"
  StrCmp $0 1 0 keep
  ReadRegStr $1 HKLM "${DRIVER}" "ImagePath"
  StrCmp $1 "" keep
  MessageBox MB_YESNO|MB_DEFBUTTON2 "Open VB-CABLE setup to remove its driver? Keep it if another app uses it. Switch Discord back to your physical microphone first." /SD IDNO IDNO keep
  SetOutPath "$INSTDIR\VB-CABLE"
  ExecWait '"$INSTDIR\VB-CABLE\VBCABLE_Setup_x64.exe"' $1
keep:
  SetOutPath "$TEMP"
  Delete "$SMPROGRAMS\MicMash.lnk"
  Delete "$SMPROGRAMS\MicMash - VB-CABLE Setup.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MicMash"
  DeleteRegKey HKLM "${REMOVE}"
  Delete "$INSTDIR\MicMash.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\ReadMe.txt"
  Delete "$INSTDIR\Notices.txt"
  !include "${ROOT}/target-windows/offline/remove-cable-files.nsh"
  RMDir "$INSTDIR\VB-CABLE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd

Function CheckMicMash
  IfFileExists "$INSTDIR\MicMash.exe" 0 skipCheck
  InitPluginsDir
  File /oname=$PLUGINSDIR\preflight.exe "${ROOT}/target-windows/offline/preflight.exe"
  ExecWait '"$PLUGINSDIR\preflight.exe" check "$INSTDIR\MicMash.exe"' $0
  IfErrors skipCheck
  StrCmp $0 1 0 skipCheck
  !insertmacro MUI_HEADER_TEXT "Close MicMash" "MicMash needs to exit before installation."
  nsDialogs::Create 1018
  Pop $0
  StrCmp $0 error skipCheck
  ${NSD_CreateLabel} 0 5u 100% 44u "MicMash is running, possibly in the system tray. Save your changes first. Quitting will stop microphone passthrough, clips and shared audio."
  Pop $0
  ${NSD_CreateButton} 0 54u 110u 20u "Quit MicMash"
  Pop $QuitButton
  ${NSD_OnClick} $QuitButton QuitRunningApp
  ${NSD_CreateLabel} 0 85u 100% 42u "You can also right-click the tray icon, choose Quit, then click Next."
  Pop $QuitStatus
  nsDialogs::Show
  Return
skipCheck:
  Abort
FunctionEnd

Function QuitRunningApp
  Pop $0
  SendMessage $QuitStatus 0xC 0 "STR:Waiting for MicMash to exit..."
  ExecWait '"$PLUGINSDIR\preflight.exe" quit "$INSTDIR\MicMash.exe"' $0
  IfErrors stillOpen
  StrCmp $0 1 0 verify
  MessageBox MB_YESNO|MB_DEFBUTTON2|MB_ICONEXCLAMATION "This version did not exit. End the installed MicMash process now? Unsaved edits will be lost.$\r$\n$\r$\nChoose No to quit manually from the tray." IDNO stillOpen
  ExecWait '"$PLUGINSDIR\preflight.exe" end "$INSTDIR\MicMash.exe"' $0
verify:
  ExecWait '"$PLUGINSDIR\preflight.exe" check "$INSTDIR\MicMash.exe"' $0
  IfErrors stillOpen
  StrCmp $0 0 0 stillOpen
  EnableWindow $QuitButton 0
  SendMessage $QuitStatus 0xC 0 "STR:MicMash has exited. Click Next to continue."
  Return
stillOpen:
  SendMessage $QuitStatus 0xC 0 "STR:Right-click MicMash in the system tray and choose Quit, then click Next."
FunctionEnd

Function ConfirmClosed
  ExecWait '"$PLUGINSDIR\preflight.exe" check "$INSTDIR\MicMash.exe"' $0
  IfErrors blocked
  StrCmp $0 0 confirmed
blocked:
  MessageBox MB_ICONEXCLAMATION "Setup could not confirm that MicMash exited. Quit it from the tray before continuing."
  Abort
confirmed:
FunctionEnd
