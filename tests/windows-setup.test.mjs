import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const script = readFileSync(new URL('../packaging/windows/setup.nsi', import.meta.url), 'utf8')
const [install, uninstall] = script.split('Section "Uninstall"')

test('a leftover driver entry still offers vendor setup, defaulting to No', () => {
  const branch = install.slice(install.indexOf('ReadRegStr $2 HKLM'), install.indexOf('fresh:'))
  assert.match(branch, /StrCmp \$2 "" fresh\s+MessageBox MB_YESNO\|MB_DEFBUTTON2/)
  assert.match(branch, /IDNO done\s+Goto launchCable/)
  assert.match(install, /fresh:\s+MessageBox MB_YESNO.*IDNO done\s+launchCable:/)
  assert.match(install, /launchCable:\s+ClearErrors\s+ExecWait .*VBCABLE_Setup_x64.exe/)
})

test('setup preserves pre-existing cable ownership and cleans up the retry shortcut', () => {
  assert.match(install, /StrCmp \$2 "" 0 checked\s+ReadRegStr .*ImagePath.*\s+StrCmp \$0 "" skipped\s+WriteRegDWORD .*AddedCable.* 1\s+checked:/)
  assert.match(uninstall, /ReadRegDWORD .*AddedCable.*\s+StrCmp \$0 1 0 keep/)
  const shortcut = '"$SMPROGRAMS\\MicMash - VB-CABLE Setup.lnk"'
  assert.ok(install.includes('CreateShortcut ' + shortcut))
  assert.ok(uninstall.includes('Delete ' + shortcut))
})

test('locked files are checked before replacement or driver removal', () => {
  assert.match(install, /CheckWritable "MicMash.exe"/)
  assert.match(install, /CheckWritable "WebView2Loader.dll"/)
  assert.match(install, /MB_RETRYCANCEL.*system tray.*IDRETRY retryProbe/)
  assert.match(install, /runtimeReady:\s+!insertmacro WaitForMicMash\s+SetOutPath/)
  assert.match(uninstall, /^\s+!insertmacro WaitForMicMash/)
})

test('Finish offers an opt-out launch and only silent updates auto-restart', () => {
  assert.match(install, /!define MUI_FINISHPAGE_RUN_TEXT "Open MicMash"\s+!define MUI_FINISHPAGE_RUN_FUNCTION LaunchMicMash\s+!insertmacro MUI_PAGE_FINISH/)
  assert.doesNotMatch(install, /MUI_FINISHPAGE_RUN_NOTCHECKED/)
  assert.match(install, /Function \.onInstSuccess\s+\$\{If\} \$Updating == 1\s+Call LaunchMicMash\s+\$\{EndIf\}\s+FunctionEnd/)
})

test('interactive setup checks the installed app before copying files and requires confirmation for a forced exit', () => {
  assert.match(script, /Page custom CheckMicMash ConfirmClosed[\s\S]*!insertmacro MUI_PAGE_INSTFILES/)
  assert.match(script, /NSD_CreateButton.*"Quit MicMash"/)
  assert.match(script, /preflight.exe" quit[\s\S]*MB_DEFBUTTON2.*IDNO stillOpen\s+ExecWait .*preflight.exe" end/)
  const helper = readFileSync(new URL('../packaging/windows/preflight.c',import.meta.url),'utf8')
  assert.match(helper,/other != session/)
  assert.match(helper,/!_wcsicmp\(file, path\)[\s\S]*TerminateProcess\(proc, 1\)/)
  const app = readFileSync(new URL('../src-tauri/src/windows_audio.rs',import.meta.url),'utf8')
  assert.ok(app.includes('MicMash.Setup.Quit.v1') && helper.includes('MicMash.Setup.Quit.v1'))
})

test('Finish credits VB-Audio and offers an optional official donation link', () => {
  const page = install.split('!insertmacro MUI_PAGE_FINISH')[0]
  assert.ok(page.includes('Thanks to VB-Audio for creating VB-CABLE'))
  assert.ok(page.includes('!define MUI_FINISHPAGE_LINK_LOCATION "https://shop.vb-audio.com/en/win-apps/11-vb-cable.html"'))
})
