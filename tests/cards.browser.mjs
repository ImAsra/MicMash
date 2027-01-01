import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { preview } from 'vite'

const server = await preview({ preview: { host: '127.0.0.1', port: 0 } })
const profile = await mkdtemp(join(tmpdir(), 'soundboard-browser-'))
const browser = spawn('firefox', ['--headless', '--no-remote', '--profile', profile, '--remote-debugging-port', '0', '--width', '1060', '--height', '700'], {
  stdio: ['ignore', 'pipe', 'pipe'],
})
const exited = once(browser, 'exit')
let socket
try {
  const url = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('Firefox BiDi does not respond')), 10000)
    function output(chunk) {
      const match = chunk.toString().match(/WebDriver BiDi listening on (ws:\/\/[^\s]+)/)
      if (match) { clearTimeout(timer); resolve(match[1]) }
    }
    browser.stderr.on('data', output)
    browser.stdout.on('data', output)
  })
  socket = new WebSocket(`${url}/session`)
  await once(socket, 'open')
  let id = 0
  async function command(method, params = {}) {
    const request = ++id
    const response = new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        socket.removeEventListener('message', received)
        reject(new Error(`Timed out: ${method}`))
      }, 10000)
      function received({ data }) {
        const reply = JSON.parse(data)
        if (reply.id !== request) return
        clearTimeout(timer)
        socket.removeEventListener('message', received)
        if (reply.type === 'error') reject(new Error(`${method}: ${reply.message}`))
        else resolve(reply.result)
      }
      socket.addEventListener('message', received)
    })
    socket.send(JSON.stringify({ id: request, method, params }))
    return response
  }
  await command('session.new', { capabilities: {} })
  const { contexts } = await command('browsingContext.getTree')
  const context = contexts[0].context
  await command('browsingContext.navigate', {
    context, url: `http://127.0.0.1:${server.httpServer.address().port}/?preview`, wait: 'complete',
  })
  async function evaluate(expression) {
    const result = await command('script.evaluate', { expression, target: { context }, awaitPromise: false })
    if (result.type === 'exception') throw new Error(result.exceptionDetails.text)
    return result.result.value
  }
  for (let attempt = 0; attempt < 30 && !(await evaluate('document.querySelectorAll(".clip").length')); attempt++) {
    await delay(50)
  }
  assert.ok(await evaluate('document.querySelector("dialog[open]").textContent.includes("MicMash Mix")'))
  await evaluate('document.querySelector("dialog input[type=checkbox]").click()')
  await evaluate('document.querySelector("dialog .icon-button").click()')
  assert.equal(await evaluate('localStorage.getItem("micmash-hide-guide")'), '1')
  assert.equal(await evaluate('document.querySelectorAll(".clip").length'), 8)
  await evaluate('[...document.querySelectorAll("nav button")].find(b => b.textContent === "Audio sharing").click()')
  assert.equal(await evaluate('document.querySelector("#share-volume").value'), '100')
  assert.deepEqual(JSON.parse(await evaluate('JSON.stringify([...document.querySelector("#audio-share").options].map(option => option.textContent))')), ['Off', 'Entire system'])
  await evaluate('document.querySelector(".share-controls button").click()')
  assert.equal(await evaluate('document.querySelector(".share-controls button").getAttribute("aria-pressed")'), 'true')
  await evaluate('[...document.querySelectorAll("nav button")].find(b => b.textContent === "Library").click()')
  for (const width of [1060, 1920, 2560]) {
    await command('browsingContext.setViewport', { context, viewport: { width, height: 900 } })
    const gridWidth = await evaluate('document.querySelector(".grid").getBoundingClientRect().width')
    assert.ok(gridWidth >= width - 90, `Library uses available width at ${width}px`)
    assert.ok(await evaluate('document.documentElement.scrollWidth <= innerWidth'))
  }
  await command('browsingContext.setViewport', { context, viewport: { width: 1060, height: 700 } })
  await evaluate('[...document.querySelectorAll("nav button")].find(b => b.textContent === "Microphone").click()')
  assert.match(await evaluate('document.querySelector(".release-status").textContent'), /^v\d+\.\d+\.\d+/)
  const bypassButton = 'document.querySelector(".signal-card button[aria-pressed]")'
  const previous = await evaluate(bypassButton + '.getAttribute("aria-pressed")')
  await evaluate(bypassButton + '.click()')
  assert.notEqual(await evaluate(bypassButton + '.getAttribute("aria-pressed")'), previous)
  await evaluate(bypassButton + '.click()')
  assert.equal(await evaluate(bypassButton + '.getAttribute("aria-pressed")'), previous)
  assert.equal(await evaluate('document.querySelector(".signal-card input").value'), '48000')
  await evaluate(`(() => {const e=document.querySelector(".signal-card input"); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(e,"96000"); e.dispatchEvent(new Event("input",{bubbles:true}))})()`)
  await evaluate('document.querySelector(".signal-card .primary").click()')
  await evaluate('[...document.querySelectorAll("nav button")].find(b => b.textContent === "Library").click()')
  await evaluate('[...document.querySelectorAll("nav button")].find(b => b.textContent === "Microphone").click()')
  assert.equal(await evaluate('document.querySelector(".signal-card input").value'), '96000')
  await evaluate('[...document.querySelectorAll("nav button")].find(b => b.textContent === "Library").click()')
  const firstCardSize = await evaluate('JSON.stringify([document.querySelector(".clip").offsetWidth, document.querySelector(".clip").offsetHeight])')
  await evaluate('document.querySelector(".clip").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }))')
  await evaluate('[...document.querySelectorAll("[role=menuitem]")].find(b => b.textContent === "Edit card image").click()')
  await evaluate(`(() => {
    const file = new File([Uint8Array.from(atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII="), c => c.charCodeAt(0))], "test.png", {type:"image/png"})
    const dt = new DataTransfer(); dt.items.add(file)
    const input = document.querySelector('input[type=file]'); input.files = dt.files; input.dispatchEvent(new Event('change', {bubbles:true}))
  })()`)
  for (let i=0; i<50 && !(await evaluate('document.querySelector(".art-preview img").src.startsWith("data:")')); i++) await delay(50)
  assert.equal(await evaluate('document.querySelector(".art-preview img").src.startsWith("data:")'), true)
  await evaluate(`(() => {
    const picker = document.querySelector('input[type=color]')
    picker.addEventListener('click', e => { e.preventDefault(); picker.dataset.opened = 'yes' }, {once:true})
    document.querySelector('#background-hex').click()
    picker.value = '#3579ac'
    picker.dispatchEvent(new Event('input', {bubbles:true}))
  })()`)
  assert.equal(await evaluate('document.querySelector("input[type=color]").dataset.opened'), 'yes')
  assert.equal(await evaluate('document.querySelector("#background-hex").value'), '#3579ac')
  assert.equal(await evaluate('document.querySelector(".art-preview .art-frame").style.backgroundColor'), 'rgb(53, 121, 172)')
  await evaluate('document.querySelector("dialog .primary").click()')
  for (let i=0; i<50 && await evaluate('!!document.querySelector("dialog")'); i++) await delay(50)
  assert.equal(await evaluate('document.querySelector(".clip-icon img").className'), 'art-fit')
  const changeView = mode => evaluate(`document.querySelector('[data-view="${mode}"]').click()`)
  await changeView('image')
  assert.equal(await evaluate('document.querySelector(".card-cover img").className'), 'art-crop')
  assert.equal(await evaluate('JSON.stringify([document.querySelector(".clip").offsetWidth, document.querySelector(".clip").offsetHeight])'), firstCardSize)
  await evaluate('document.querySelector(".clip").click()')
  await evaluate('document.querySelectorAll(".clip")[1].click()')
  assert.equal(await evaluate('document.querySelectorAll(".clip-active").length'), 2)
  await evaluate('document.querySelector(".transport button").click()')
  assert.equal(await evaluate('document.querySelector("[role=status]").textContent'), 'Ready')
  await changeView('detailed')
  const { data } = await command('browsingContext.captureScreenshot', { context })
  await writeFile('docs/preview.png', Buffer.from(data, 'base64'))

  await evaluate('document.querySelector(".clip").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }))')
  assert.equal(await evaluate('document.querySelector("[role=menuitem]").textContent'), 'Preview privately')
  assert.equal(await evaluate('document.querySelector("[role=status]").textContent'), 'Ready')
  await evaluate('document.querySelector("[role=menuitem]").click()')
  assert.match(await evaluate('document.querySelector("[role=status]").textContent'), /^Previewing privately/)
  assert.equal(await evaluate('document.querySelectorAll("[role=menu]").length'), 0)
  await evaluate('document.querySelector(".clip").click()')
  assert.match(await evaluate('document.querySelector("[role=status]").textContent'), /^Sending/)
  console.log('Browser passed: right-click opens Preview without sending, Preview is private, and clicking the card sends.')
  assert.equal(await evaluate('document.querySelectorAll("kbd").length'), 0)
  await evaluate('[...document.querySelectorAll("button")].find(button => button.textContent === "Shortcuts").click()')
  await evaluate('[...document.querySelectorAll("dialog button")].find(button => button.getAttribute("aria-label") === "Assign shortcut for Bonk").click()')
  await evaluate('document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyJ", key: "j", ctrlKey: true, bubbles: true }))')
  await evaluate('[...document.querySelectorAll("dialog button")].find(button => button.textContent === "Save shortcuts").click()')
  assert.equal(await evaluate('document.querySelector("kbd").textContent'), 'Ctrl+J')
  await evaluate('document.body.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyJ", key: "j", ctrlKey: true, bubbles: true }))')
  assert.match(await evaluate('document.querySelector("[role=status]").textContent'), /Sending.*Bonk/)
  console.log('Browser passed: no default shortcuts, and a custom shortcut sends its assigned clip.')
  await evaluate('document.querySelector(".clip").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }))')
  assert.equal(await evaluate('document.querySelector(".clip-volume input").value'), '100')
  await evaluate(`(() => {
    const input = document.querySelector(".clip-volume input")
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, "36")
    input.dispatchEvent(new Event("input", { bubbles: true }))
  })()`)
  assert.equal(await evaluate('document.querySelector(".clip-volume output").textContent'), '36%')
  await evaluate('[...document.querySelectorAll("nav button")].find(button => button.textContent === "Microphone").click()')
  assert.equal(await evaluate('document.querySelector("[role=meter]").getAttribute("aria-label")'), 'Microphone output after processing')
  assert.equal(await evaluate('document.querySelector(".gate-threshold input").value'), '-50')
  await evaluate('[...document.querySelectorAll(".effect input")].find(input => input.getAttribute("aria-label") === "Enable Compressor").click()')
  assert.equal(await evaluate('[...document.querySelectorAll("input")].some(input => input.getAttribute("aria-label") === "Compressor ratio")'), true)
  await evaluate('[...document.querySelectorAll("button")].find(button => button.textContent === "Apply changes").click()')
  assert.equal(await evaluate('document.querySelector(".mic-message").textContent'), 'Mic settings applied.')
  await evaluate(`(() => {
    const input = document.querySelector(".profile-name input")
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, "Night chat")
    input.dispatchEvent(new Event("input", { bubbles: true }))
  })()`)
  await evaluate('[...document.querySelectorAll("button")].find(button => button.textContent === "Save profile").click()')
  assert.equal(await evaluate('document.querySelector(".mic-profiles select").value'), 'Night chat')
  await evaluate('[...document.querySelectorAll(".effect input")].find(input => input.getAttribute("aria-label") === "Enable Compressor").click()')
  await evaluate('[...document.querySelectorAll("button")].find(button => button.textContent === "Load").click()')
  assert.equal(await evaluate('[...document.querySelectorAll(".effect input")].find(input => input.getAttribute("aria-label") === "Enable Compressor").checked'), true)
  console.log('Browser passed: save and reload a named microphone profile.')
  await evaluate('document.querySelector(".mic-bypass input").click()')
  assert.match(await evaluate('document.querySelector(".bypass-info").textContent'), /Output gain still applies/)
  assert.equal(await evaluate('[...document.querySelectorAll(".effect input")].find(input => input.getAttribute("aria-label") === "Enable Compressor").checked'), true)
  console.log('Browser passed: dry mic bypass preserves the individual effect controls.')
  assert.equal(await evaluate('document.querySelector(".voice-editor") === null'), true)
  assert.ok(await evaluate('!!document.querySelector(".signal-page")'))
  await evaluate('[...document.querySelectorAll("nav button")].find(b => b.textContent === "Voice changer").click()')
  assert.equal(await evaluate('document.querySelector(".signal-page") === null'), true)
  for (const index of [0,1]) {
    await evaluate('document.querySelector(".rack .primary").click()')
    await evaluate(`document.querySelectorAll(".rack-results button")[${index}].click()`)
  }
  assert.equal(await evaluate('document.querySelectorAll(".rack-slot").length'), 2)
  await evaluate('document.querySelectorAll(".rack-slot")[1].querySelector("[aria-label^=Move]").click()')
  assert.match(await evaluate('document.querySelector(".rack-slot strong").textContent'), /Room/)
  await evaluate('document.querySelector(".rack-slot input[type=checkbox]").click()')
  assert.equal(await evaluate('document.querySelector(".rack-slot input[type=checkbox]").checked'), true)
  const pickVoice = value => evaluate(`(() => {const e=document.querySelector(".voice-editor select");e.value="${value}";e.dispatchEvent(new Event("change",{bubbles:true}))})()`)
  await pickVoice('1')
  assert.equal(await evaluate('document.querySelector("[aria-label=\\\"Robot mix\\\"]").value'), '86')
  await pickVoice('normal')
  assert.equal(await evaluate(`document.querySelector('[aria-label="Enable voice changer"]').checked`), true)
  assert.equal(await evaluate('Array.from(document.querySelectorAll(".rack-slot input[type=checkbox]"), e => e.checked).join(",")'), "true,false")
  assert.equal(await evaluate('document.querySelector("[aria-label=\\\"Robot mix\\\"]").value'), '0')
  assert.equal(await evaluate('document.querySelector("[aria-label=\\\"Carrier frequency\\\"]").value'), '80')
  await pickVoice('0')
  assert.equal(await evaluate('document.querySelector(".voice-editor [aria-label=Pitch]").value'), '-4')
  await evaluate('document.querySelector(".voice-editor summary").click()')
  await evaluate('[...document.querySelectorAll(".voice-editor button")].find(b => b.textContent === "Save voice").click()')
  assert.equal(await evaluate('document.querySelectorAll(".voice-editor optgroup")[1].querySelector("option").textContent'), 'Deep narrator')
  for (let i=0; i<2; i++) await evaluate('document.querySelector(".rack-slot button:last-child").click()')
  await pickVoice('1')
  await evaluate('[...document.querySelectorAll(".voice-editor button")].find(b => b.textContent === "Save voice").click()')
  const savedVoice = index => evaluate(`document.querySelectorAll(".voice-editor optgroup")[1].querySelectorAll("option")[${index}].value`)
  await pickVoice(await savedVoice(0))
  assert.equal(await evaluate('document.querySelectorAll(".rack-slot").length'), 2)
  assert.match(await evaluate('document.querySelector(".rack-slot strong").textContent'), /Room/)
  assert.equal(await evaluate('document.querySelector(".rack-slot input[type=checkbox]").checked'), true)
  await evaluate('document.querySelector(".rack-slot input[type=checkbox]").click()')
  await pickVoice(await savedVoice(1))
  assert.equal(await evaluate('document.querySelectorAll(".rack-slot").length'), 0)
  await pickVoice(await savedVoice(0))
  assert.equal(await evaluate('document.querySelector(".rack-slot input[type=checkbox]").checked'), true)
  console.log('Browser passed: saved voices restore independent racks, including an empty chain.')
  await evaluate('[...document.querySelectorAll(".voice-editor button")].find(b => b.textContent === "Copy voice preset").click()')
  assert.equal(await evaluate('JSON.parse(document.querySelector(".voice-editor textarea").value).voice.pitch'), -4)
  await evaluate('[...document.querySelectorAll(".voice-editor button")].find(b => b.textContent === "Import voice").click()')
  await evaluate('document.querySelector(".voice-editor summary").click()')
  await evaluate('document.querySelector(".mic-title button[aria-pressed]").click()')
  assert.ok(await evaluate('document.querySelector(".microphone").textContent.includes("chat mic muted")'))
  assert.equal(await evaluate('document.querySelector("[aria-label^=Carrier]").disabled'), true)
  await evaluate(`(() => {const e=document.querySelector(".voice-editor select");e.value="1";e.dispatchEvent(new Event("change",{bubbles:true}))})()`)
  assert.equal(await evaluate('document.querySelector("[aria-label^=Carrier]").disabled'), false)
  await evaluate('document.querySelector(".mic-title button[aria-pressed]").click()')
  await evaluate('[...document.querySelectorAll("nav button")].find(b => b.textContent === "Microphone").click()')
  const micShot = await command('browsingContext.captureScreenshot', { context })
  await writeFile('docs/microphone.png', Buffer.from(micShot.data, 'base64'))
  await evaluate('[...document.querySelectorAll(".appbar button")].find(button => button.textContent === "Settings").click()')
  assert.equal(await evaluate('document.querySelector("#automatic-updates").checked'), false)
  await evaluate('document.querySelector("#automatic-updates").click()')
  await evaluate('document.querySelector(".release-notes summary").click()')
  assert.equal(await evaluate('document.querySelector(".release-notes[open] h3").textContent'), await evaluate('document.querySelector(".release-status").textContent.trim()'))
  await evaluate('document.querySelector(".release-notes summary").click()')
  await evaluate('[...document.querySelectorAll("dialog button")].find(b => b.textContent === "Check for updates").click()')
  assert.ok(await evaluate('document.querySelector("dialog").textContent.includes("In-app updates require the Linux AppImage.")'))
  await evaluate(`window.__TAURI_INTERNALS__ = { invoke: async (cmd, args) => {
    if (cmd === "devices") return {inputs:[],outputs:[],routes:[{id:"spare_sink",label:"Spare sink"}]}
    if (cmd === "check_update") return { status:"available", version:"9.9.9", notes:"## Changes\\n- **New feature**" }
    if (cmd === "install_update") {
      window.installs = (window.installs || 0) + 1
      window.requestedVersion = args.version
      throw Error("Test download failed")
    }
  }}`)
  await evaluate('[...document.querySelectorAll("dialog button")].find(b => b.textContent === "Check for updates").click()')
  assert.equal(await evaluate('window.installs || 0'), 0)
  assert.ok(await evaluate('document.querySelector("dialog").textContent.includes("v9.9.9 is available")'))
  await evaluate('document.querySelector(".update-preview summary").click()')
  assert.equal(await evaluate('document.querySelector(".update-preview[open] strong").textContent'), 'New feature')
  assert.equal(await evaluate('window.installs || 0'), 0)
  await evaluate('[...document.querySelectorAll("dialog button")].find(b => b.textContent === "Update & restart").click()')
  assert.equal(await evaluate('window.installs'), 1)
  assert.equal(await evaluate('window.requestedVersion'), '9.9.9')
  assert.ok(await evaluate('document.querySelector("dialog").textContent.includes("Test download failed")'))
  await evaluate('document.querySelector(".linux-route summary").click()')
  await evaluate('document.querySelector(".linux-route button").click()')
  await delay(80)
  assert.equal(await evaluate('document.querySelector("#mix-route").value'), '')
  await evaluate('(()=>{const e=document.querySelector("#mix-route");e.value="spare_sink";e.dispatchEvent(new Event("change",{bubbles:true}))})()')
  assert.equal(await evaluate('document.querySelector("#mix-route").value'),'spare_sink')
  await evaluate('delete window.__TAURI_INTERNALS__')
  await evaluate('[...document.querySelectorAll("dialog button")].find(b => b.textContent === "Discord setup guide").click()')
  assert.equal(await evaluate('document.querySelector("#discord-guide-title").textContent'), 'Set up Discord')
  await evaluate('document.querySelector("[aria-labelledby=discord-guide-title] .icon-button").click()')
  assert.equal(await evaluate('document.querySelector("#join-clip").value'), '')
  await evaluate(`(() => {const e=document.querySelector('#join-clip'); e.value='/demo/Bonk.wav'; e.dispatchEvent(new Event('change',{bubbles:true}))})()`)
  assert.equal(await evaluate('document.querySelector("#startup-window").value'), 'auto')
  await evaluate(`(() => {const e=document.querySelector('#startup-window'); e.value='window'; e.dispatchEvent(new Event('change',{bubbles:true}))})()`)
  await evaluate('document.querySelector("dialog .primary").click()')
  await evaluate('document.querySelector(".settings-button").click()')
  assert.equal(await evaluate('document.querySelector("#mix-route").value'),'spare_sink')
  assert.equal(await evaluate('document.querySelector("#join-clip").value'), '/demo/Bonk.wav')
  assert.equal(await evaluate('document.querySelector("#startup-window").value'), 'window')
  assert.equal(await evaluate('document.querySelector("#automatic-updates").checked'), true)
  assert.equal(await evaluate('document.querySelector("#theme").options.length'), 10)
  assert.equal(await evaluate('[...document.querySelectorAll("button")].filter(button => button.getAttribute("aria-label") === "Hide to tray").length'), 0)
  assert.equal(await evaluate('[...document.querySelectorAll("dialog label")].find(label => label.textContent.includes("Close button hides to tray")).querySelector("input").checked'), true)
  await evaluate(`(() => {
    const select = document.querySelector("#theme")
    select.value = "nord"
    select.dispatchEvent(new Event("change", { bubbles: true }))
  })()`)
  assert.equal(await evaluate('document.documentElement.dataset.theme'), 'nord')
  assert.equal(await evaluate('localStorage.getItem("soundboard-theme")'), 'nord')
  console.log('Browser passed: clip volume, mic output meter and gate controls, compressor setup, and ten selectable themes.')
  await command('script.addPreloadScript', { functionDeclaration: `() => {
    const windows = localStorage.getItem('mock-windows') === 'yes'
    window.testToolsInstalled = windows
    window.__TAURI_INTERNALS__ = {
      transformCallback: () => 1,
      invoke: async (command,args) => {
        if (windows && command === 'audio_share_sources') return [{id:'system',label:'Entire system'}, {id:'app:player.exe',label:'Player'}]
        if (windows && command === 'set_audio_share') {window.shared=args;return}
        if (windows && command === 'pick_vst3') return {name:'Test effect',path:'mock.vst3',mix:100,bypass:false,params:[{id:1,name:'Depth',value:0.5,steps:0}]}
        if (windows && command === 'choose_test_audio') return 'voice.wav'
        if (windows && command === 'preview_voice') window.previewArgs = args
        if (command === 'check_update') { window.updateChecks = (window.updateChecks || 0) + 1; return { status: 'available', version: '9.9.9' } }
        if (command === 'install_update') window.installs = (window.installs || 0) + 1
        if (command === 'check_dependencies') return {
          system: 'Ubuntu', optional: [], missing: window.testToolsInstalled ? [] : ['ffmpeg'],
          command: window.testToolsInstalled ? null : 'sudo apt install ffmpeg'
        }
        if (windows && command === 'board') return {
          platform: 'windows', clips: [], route: 'VB-CABLE · Clips only',
          settings: {folder:'Music', passthrough:false, input:'', output:'', sendOutput:'', monitor:true,
            shortcuts:{}, clipVolumes:{}, volume:100, closeToTray:true, startup:false, startInTray:null}
        }
        if (windows && command === 'devices') return {
          inputs: [{id:'mic',label:'USB microphone'}],
          outputs: [{id:'hp',label:'Headphones'}, {id:'vb',label:'CABLE Input (VB-Audio Virtual Cable)'},{id:'hi',label:'Hi-Fi Cable Input'}, {id:'paid',label:'CABLE-A Input'}]
        }
        if (command === 'board') throw Error('Empty test library')
        return null
      }
    }
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: async value => { window.copiedCommand = value } } })
  }` })
  await command('browsingContext.reload', { context, wait: 'complete' })
  for (let i=0; i<50 && !(await evaluate('!!document.querySelector("#install-command")')); i++) await delay(50)
  assert.equal(await evaluate('document.querySelector("#install-command").value'), 'sudo apt install ffmpeg')
  await evaluate('[...document.querySelectorAll("dialog button")].find(b => b.textContent === "Copy command").click()')
  assert.equal(await evaluate('window.copiedCommand'), 'sudo apt install ffmpeg')
  await evaluate('window.testToolsInstalled = true; [...document.querySelectorAll("dialog button")].find(b => b.textContent === "Check again").click()')
  for (let i=0; i<50 && await evaluate('!!document.querySelector("#install-command")'); i++) await delay(50)
  assert.ok(await evaluate('document.querySelector("dialog[open]").textContent.includes("All required runtime tools are installed.")'))
  assert.equal(await evaluate('window.updateChecks'), 1)
  assert.equal(await evaluate('window.installs || 0'), 0)
  assert.ok(await evaluate('document.querySelector(".release-status").textContent.includes("9.9.9 available")'))
  for (const preference of ['false', null]) {
    await evaluate(preference === null ? 'localStorage.removeItem("micmash-automatic-updates")' : 'localStorage.setItem("micmash-automatic-updates","false")')
    await command('browsingContext.reload', { context, wait: 'complete' })
    for (let i=0; i<50 && !(await evaluate('!!document.querySelector("#install-command")')); i++) await delay(50)
    assert.equal(await evaluate('window.updateChecks || 0'), 0)
  }
  await evaluate('localStorage.setItem("mock-windows", "yes"); localStorage.setItem("micmash-hide-guide", "1")')
  await command('browsingContext.reload', { context, wait: 'complete' })
  for (let i=0; i<50 && !(await evaluate('document.querySelector(".route")?.textContent.includes("VB-CABLE")')); i++) await delay(50)
  const winTab = label => evaluate(`[...document.querySelectorAll("nav button")].find(b => b.textContent === "${label}").click()`)
  await winTab('Audio sharing')
  await delay(150)
  await evaluate('(() => {const e=document.querySelector("#audio-share");e.value="app:player.exe";e.dispatchEvent(new Event("change",{bubbles:true}))})()')
  await delay(150)
  assert.equal(await evaluate('window.shared.selection'), 'app:player.exe')
  await evaluate('document.querySelector(".share-controls button[aria-pressed]").click()')
  await delay(150)
  assert.equal(await evaluate('window.shared.volume'), 0)
  await evaluate('document.querySelector(".share-controls button").click()')
  await delay(150)
  assert.equal(await evaluate('window.shared.selection'), '')
  await winTab('Microphone')
  for (let i=0; i<50 && !(await evaluate('document.querySelector(".monitor-output select")?.options.length===2')); i++) await delay(50)
  assert.equal(await evaluate('document.querySelector(".monitor-output select").value'), 'hp')
  assert.equal(await evaluate('document.querySelector(".microphone").textContent.includes("Noise cleanup")'), true)
  assert.equal(await evaluate('document.querySelector(".microphone").textContent.includes("Parametric EQ")'), true)
  const pickTest = value => evaluate(`(() => {const e=document.querySelector(".test-input select");e.value="${value}";e.dispatchEvent(new Event("change",{bubbles:true}))})()`)
  const toggleTest = () => evaluate('document.querySelector(".mic-title button[aria-pressed]").click()')
  await pickTest('tone')
  assert.equal(await evaluate('document.querySelector(".test-input input").value'), '440')
  await toggleTest()
  assert.equal(await evaluate('window.previewArgs.test.cable'), false)
  assert.equal(await evaluate('window.previewArgs.destination'), 'hp')
  await toggleTest()
  assert.equal(await evaluate('window.previewArgs.draft === null'), true)
  await pickTest('file')
  assert.equal(await evaluate('document.querySelector(".mic-title button[aria-pressed]").disabled'), true)
  await evaluate('document.querySelector(".test-input button").click()')
  await evaluate('(()=>{const e=document.querySelectorAll(".test-input select")[1]; e.value="cable";e.dispatchEvent(new Event("change",{bubbles:true}))})()')
  await toggleTest()
  assert.equal(await evaluate('window.previewArgs.test.file && window.previewArgs.test.cable'), true)
  await toggleTest()
  assert.equal(await evaluate('document.querySelectorAll(".test-input select")[1].value'), 'private')
  console.log('Browser passed: tone, file selection, cable opt-in and reset.')
  await winTab('Voice changer')
  assert.equal(await evaluate('!!document.querySelector(".voice-editor")'), true)
  assert.equal(await evaluate('document.querySelector(".microphone").textContent.includes("Add plugin")'), false)
  const clickWindows = label => evaluate(`[...document.querySelectorAll("button")].find(b=>b.textContent==="${label}").click()`)
  await clickWindows('Add VST3 file')
  await delay(100)
  assert.equal(await evaluate('document.querySelector(".vst-parameters input").value'),'0.5')
  await clickWindows('Bypass')
  assert.equal(await evaluate('document.querySelector(".rack-slot button").textContent'),'Enable')
  await clickWindows('Remove')
  await winTab('Library')
  await evaluate('document.querySelector(".settings-button").click()')
  for (let i=0; i<50 && !(await evaluate('document.querySelector("#cable")?.options.length===4')); i++) await delay(50)
  await clickWindows('Cable wizard')
  await clickWindows('Buy A+B')
  assert.equal(await evaluate('document.querySelector(".cable-wizard aside").textContent.includes("Settings → Cable wizard")'),true)
  await clickWindows('Hi-Fi Cable · free')
  assert.equal(await evaluate('document.querySelector(".cable-wizard aside").textContent.includes("48 kHz")'),true)
  await evaluate('(()=>{const e=document.querySelector("#cable");e.value="hi";e.dispatchEvent(new Event("change",{bubbles:true}))})()')
  await clickWindows('Use cable')
  assert.equal(await evaluate('document.body.textContent.includes("Voice-chat output · Hi-Fi Cable Input")'),true)
  assert.equal(await evaluate('document.querySelector("#output").options.length'), 2)
  assert.equal(await evaluate('document.querySelector("#output").options[1].value'), 'hp')
  assert.equal(await evaluate('document.querySelector("#win-input") === null'), true)
  await evaluate('[...document.querySelectorAll("label")].find(l=>l.textContent.includes("Send microphone")).click()')
  assert.equal(await evaluate('document.querySelector("#win-input").options[1].value'), 'mic')
  assert.equal(await evaluate('document.querySelector("#automatic-updates").checked'), false)
  assert.equal(await evaluate('window.updateChecks || 0'), 0)
  await evaluate('[...document.querySelectorAll("button")].find(b=>b.textContent==="Check for updates").click()')
  await delay(120)
  assert.equal(await evaluate('window.updateChecks'), 1)
  await evaluate('document.querySelector(".update-preview summary").click()')
  assert.equal(await evaluate('window.installs || 0'), 0)
  await evaluate('[...document.querySelectorAll("button")].find(b=>b.textContent==="Update & restart").click()')
  await delay(100)
  assert.equal(await evaluate('window.installs'), 1)
  console.log('Windows update check and preview wait for explicit installation.')
  console.log('Browser passed: Windows splits cable and headphones and requires explicit mic opt-in.')
  await command('session.end')
} finally {
  socket?.close()
  browser.kill()
  await exited.catch(() => {})
  await new Promise(resolve => server.httpServer.close(resolve))
  await rm(profile, { recursive: true, force: true })
}
