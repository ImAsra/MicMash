import {CableWizard,isCable} from './cable-wizard'
import { ReleaseStatus, UpdateSettings, automaticUpdatesEnabled, saveAutomaticUpdates } from './release-status'
import { Signal } from './signal'
import { DependencyDialog, type DependencyReport } from './dependencies'
import { ArtworkEditor, Picture, readArtwork, writeArtwork, type Art } from './artwork'
import { StrictMode, useEffect, useMemo, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke, debug } from './debug'
import { listen } from '@tauri-apps/api/event'
import { type Clip, clipFormat, filterClips } from './library'
import { bindingFrom, bindingLabel, findBoundClip, type Bindings } from './shortcuts'
import { Microphone, defaultEffects, type MicSettings } from './mic'
import { themes, storedTheme, type Theme } from './themes'
import './styles.css'

type IconName = 'wave' | 'send' | 'headphones' | 'search' | 'settings' | 'folder' | 'close' | 'refresh' | 'stop' | 'keys'
const paths: Record<IconName, React.ReactNode> = {
  wave: <path d="M3 11v2m4-6v10m5-13v16m5-13v10m4-6v2" />,
  send: <path d="m8 5 12 7-12 7V5Z" />,
  headphones: <path d="M3 14v-2a9 9 0 0 1 18 0v2M3 14v3a2 2 0 0 0 2 2h2v-6H5a2 2 0 0 0-2 1Zm18 0v3a2 2 0 0 1-2 2h-2v-6h2a2 2 0 0 1 2 1Z" />,
  search: <><circle cx="10.5" cy="10.5" r="6.5" /><path d="m16 16 4 4" /></>,
  settings: <><circle cx="12" cy="12" r="3" /><path d="M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2m0-14-2 2M7 17l-2 2" /></>,
  folder: <path d="M3 6h7l2 2h9v12H3z" />,
  close: <path d="m6 6 12 12M18 6 6 18" />,
  refresh: <path d="M20 11a8 8 0 1 0-2 6m2-11v5h-5" />,
  keys: <><rect x="3" y="6" width="18" height="12" rx="2" /><path d="M7 10h1m3 0h1m3 0h1m-8 4h8" /></>,
  stop: <rect x="7" y="7" width="10" height="10" rx="1" />,
}
function Icon({ name }: { name: IconName }) {
  return <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{paths[name]}</svg>
}

type Settings = MicSettings & { folder: string; joinClip: string; outputRate: number; resampleQuality: number; output: string; sendOutput: string; monitor: boolean; startup: boolean; startInTray: boolean | null; closeToTray: boolean; volume: number; shortcuts: Bindings; clipVolumes: Record<string, number>; micProfiles: Record<string, MicSettings> }
type Device = { id: string; label: string }
type Board = { platform: string; clips: Clip[]; route: string; settings: Settings }
type Devices = { inputs: Device[]; outputs: Device[]; routes?: Device[] }
type Mode = 'send' | 'preview'
const initial: Board = { platform: 'linux', clips: [], route: 'Starting audio…', settings: {
  folder: '', joinClip: '', outputRate: 48000, resampleQuality: 4, input: '', output: '', sendOutput: '', passthrough: true, noise: false, monitor: true, startup: false, startInTray: null, closeToTray: true, volume: 100, shortcuts: {}, clipVolumes: {}, micProfiles: {}, effects: defaultEffects,
} }
const demo = !('__TAURI_INTERNALS__' in window) && new URLSearchParams(location.search).has('preview')
const demoBoard: Board = {
  ...initial, route: 'Mic cleanup on', settings: { ...initial.settings, folder: '/Music/Sound effects', noise: true },
  clips: ['Air horn', 'Applause', 'Bonk', 'Door chime', 'Dramatic sting', 'Game over', 'Record scratch', 'Rimshot']
    .map(title => ({ title, path: `/demo/${title}.wav` })),
}

function DiscordGuide({ windows, close }: { windows: boolean; close: () => void }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => { ref.current?.showModal() }, [])
  return <dialog ref={ref} aria-labelledby="discord-guide-title" onCancel={close}>
    <div className="dialog-heading"><h2 id="discord-guide-title">Set up Discord</h2>
      <button className="icon-button" aria-label="Close Discord setup" onClick={close}><Icon name="close" /></button></div>
    <p>Open Discord’s Voice settings and choose these devices.</p>
    <ul className="guide-list"><li><strong>Microphone</strong> — {windows ? 'Choose the recording end of your selected cable (normally CABLE Output). To include your voice, enable microphone passthrough in MicMash Settings.' : 'Choose MicMash. This carries your voice, clips, and any audio you share.'}</li>
      <li><strong>Input Profile</strong> — Choose Studio so Discord passes the mix through without voice processing.</li>
      <li><strong>Speaker</strong> — Choose your usual headphones or speakers.</li></ul>
    {windows && <p>Keep your usual Windows default devices. When you stop using MicMash, switch Discord back to your physical microphone.</p>}
    {!windows && <p><strong>Why is MicMash Mix listed as an output?</strong> MicMash sends audio into this virtual output to combine your mic, clips, and shared apps. Discord receives the result through the MicMash microphone.</p>}
    <div className="dialog-actions"><label className="check"><input type="checkbox" defaultChecked={!!localStorage.getItem('micmash-hide-guide')} onChange={e => {
      if (e.target.checked) localStorage.setItem('micmash-hide-guide', '1')
      else localStorage.removeItem('micmash-hide-guide')
    }} />Don’t show again</label><button className="primary" onClick={close}>Got it</button></div>
  </dialog>
}

function SettingsDialog({ clips, value, close, save, theme, setTheme, windows, openGuide, checkDeps }: {
  clips: Clip[]; value: Settings; close: () => void; save: (settings: Settings) => Promise<void>; theme: Theme; setTheme: (theme: Theme) => void; windows: boolean; openGuide: () => void; checkDeps: () => Promise<void>
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [automatic, setAutomatic] = useState(automaticUpdatesEnabled)
  const [form, setForm] = useState(value)
  const [devices, setDevices] = useState<Devices>({ inputs: [], outputs: [] })
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const update = <K extends keyof Settings>(key: K, value: Settings[K]) => setForm(form => ({ ...form, [key]: value }))
  useEffect(() => {
    dialog.current?.showModal()
    if (!demo) invoke<Devices>('devices').then(setDevices).catch(error => setError(String(error)))
  }, [])

  async function pick() {
    try {
      const folder = await invoke<string | null>('choose_folder')
      if (folder) update('folder', folder)
    } catch (error) { setError(String(error)) }
  }
  async function apply(event: React.FormEvent) {
    event.preventDefault()
    setSaving(true)
    setError('')
    try { await save(form); saveAutomaticUpdates(automatic); close() }
    catch (error) { setError(String(error)); setSaving(false) }
  }
  function options(entries: Device[], current: string) {
    return <>
      <option value="">System default</option>
      {current && !entries.some(device => device.id === current) && <option value={current}>Previously selected device</option>}
      {entries.map(device => <option key={device.id} value={device.id}>{device.label}</option>)}
    </>
  }

  return <dialog ref={dialog} onCancel={event => { event.preventDefault(); close() }}>
    <form onSubmit={apply}>
      <div className="dialog-heading">
        <h2>Settings</h2><button className="icon-button" type="button" onClick={close} aria-label="Close settings"><Icon name="close" /></button>
      </div>
      <fieldset className="settings-group"><legend>Library &amp; appearance</legend>
      <label htmlFor="folder">Clip folder</label>
      <div className="folder-input"><input id="folder" value={form.folder} onChange={event => update('folder', event.target.value)} />
        <button type="button" className="secondary" onClick={() => void pick()}><Icon name="folder" />Browse</button>
      </div>
      <label htmlFor="theme">Theme</label>
      <select id="theme" value={theme} onChange={event => setTheme(storedTheme(event.target.value))}>
        {themes.map(([id, name]) => <option value={id} key={id}>{name}</option>)}
      </select>
      </fieldset>
      <fieldset className="settings-group"><legend>Playback</legend>
        <button type="button" className="secondary" onClick={openGuide}>Discord setup guide</button>
      <>
        <label htmlFor="join-clip">Discord join sound</label>
        <select id="join-clip" value={form.joinClip} onChange={event => update('joinClip', event.target.value)}>
          <option value="">Off</option>
          {form.joinClip && !clips.some(clip => clip.path === form.joinClip) && <option value={form.joinClip}>Clip unavailable</option>}
          {clips.map(clip => <option key={clip.path} value={clip.path}>{clip.title}</option>)}
        </select>
        <small>Plays when Discord starts using the MicMash microphone. Quick reconnects are ignored. A mic test can trigger it too.{windows && ' Requires desktop Discord using your virtual cable. Browser calls cannot be identified reliably.'}</small>
      </>
      {!windows && <details className="linux-route" open={!!form.sendOutput}>
        <summary>Manual audio routing</summary>
        <p>Send a copy of the complete MicMash mix to an existing PipeWire virtual sink. Use its monitor in your recording app. Discord can keep using MicMash.</p>
        <label htmlFor="mix-route">Additional mix destination</label>
        <select id="mix-route" value={form.sendOutput || ''} onChange={event=>update('sendOutput',event.target.value)}>
          <option value="">Off · MicMash microphone only</option>
          {form.sendOutput && !devices.routes?.some(d=>d.id===form.sendOutput) && <option value={form.sendOutput} disabled>Saved sink unavailable</option>}
          {devices.routes?.map(d=><option key={d.id} value={d.id} disabled={d.id===form.output}>{d.label}</option>)}
        </select>
        <small>Keep this separate from headphones and system playback. Avoid routing the sink back into your mic. Apps listening to the sink can hear the mix.</small>
        <button type="button" className="secondary" onClick={()=>void invoke<Devices>('devices').then(setDevices).catch(e=>setError(String(e)))}>Refresh devices</button>
      </details>}
      <label htmlFor="output">Headphones</label>
      <select id="output" value={form.output} onChange={event => update('output', event.target.value)}>{options(windows ? devices.outputs.filter(d => !isCable(d)) : devices.outputs, form.output)}</select>
      {windows && <>
        <CableWizard current={form.sendOutput} outputs={devices.outputs} apply={id=>update('sendOutput',id)} refresh={async()=>{try{setDevices(await invoke<Devices>('devices'))}catch(e){setError(String(e))}}}/>
        <label className="check"><input type="checkbox" checked={form.passthrough} onChange={event => update('passthrough', event.target.checked)} />Send microphone to voice chat</label>
        {form.passthrough && <><label htmlFor="win-input">Microphone</label>
          <select id="win-input" value={form.input} onChange={event => update('input', event.target.value)}>{options(devices.inputs, form.input)}</select></>}
        <small>Choose your cable’s recording end in Discord and your normal headphones for playback. VB-CABLE is donationware from www.vb-cable.com. Contributions are welcome.</small>
        {!devices.outputs.some(isCable) && <p role="status">No cable detected. Run the bundled VB-CABLE setup and restart Windows. Private previews still work.</p>}
      </>}
      </fieldset>
      <fieldset className="settings-group"><legend>Startup &amp; tray</legend>
        <label className="check"><input type="checkbox" checked={form.startup} onChange={event => update('startup', event.target.checked)} />Start at login</label>
        <label htmlFor="startup-window">On launch</label>
        <select id="startup-window" value={form.startInTray == null ? 'auto' : form.startInTray ? 'tray' : 'window'}
          onChange={event => update('startInTray', event.target.value === 'auto' ? null : event.target.value === 'tray')}>
          <option value="auto">Show window except at login</option><option value="tray">Start in tray</option><option value="window">Show window</option>
        </select>
        <label className="check"><input type="checkbox" checked={form.closeToTray} onChange={event => update('closeToTray', event.target.checked)} />Close button hides to tray</label>
      </fieldset>
      <UpdateSettings automatic={automatic} onChange={setAutomatic} />
      <fieldset className="settings-group"><legend>Diagnostics</legend>
        {!windows && <button type="button" className="secondary" onClick={() => void checkDeps().catch(error => setError(String(error)))}>Check dependencies</button>}
        <button type="button" className="secondary" onClick={() => void invoke('open_debug_log').catch(e => setError(String(e)))}>Open debug log</button>
      </fieldset>
      {error && <p className="error" role="alert">{error}</p>}
      <div className="dialog-actions"><button type="button" className="secondary" onClick={close}>Cancel</button><button className="primary" disabled={saving}>Save settings</button></div>
    </form>
  </dialog>
}

function ShortcutsDialog({ clips, value, close, save, desktopStatus }: {
  clips: Clip[]; value: Bindings; desktopStatus: string; close: () => void; save: (bindings: Bindings) => Promise<void>
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [bindings, setBindings] = useState(value)
  const [capture, setCapture] = useState<string>()
  const [query, setQuery] = useState('')
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const visible = filterClips(clips, query)
  useEffect(() => { dialog.current?.showModal() }, [])

  function keydown(event: React.KeyboardEvent) {
    if (!capture) return
    if (event.key === 'Escape') {
      event.preventDefault()
      setCapture(undefined)
      return
    }
    const binding = bindingFrom(event.nativeEvent)
    if (!binding) return
    event.preventDefault()
    const conflict = findBoundClip(bindings, binding)
    if (conflict && conflict !== capture) {
      setError(`${bindingLabel(binding)} is already assigned to ${clips.find(clip => clip.path === conflict)?.title ?? 'another clip'}.`)
      return
    }
    setBindings(previous => ({ ...previous, [capture]: binding }))
    setError('')
    setCapture(undefined)
  }

  async function apply(event: React.FormEvent) {
    event.preventDefault()
    setSaving(true)
    try { await save(bindings); close() }
    catch (error) { setError(String(error)); setSaving(false) }
  }

  return <dialog className="shortcuts-dialog" ref={dialog} onKeyDown={keydown}
    onCancel={event => { event.preventDefault(); if (capture) setCapture(undefined); else close() }}>
    <form onSubmit={apply}>
      <div className="dialog-heading"><h2>Shortcuts</h2><button className="icon-button" type="button" onClick={close} aria-label="Close shortcuts"><Icon name="close" /></button></div>
      <p>Choose Assign, press a key combination, then save.</p>
      <p role="status">{desktopStatus}</p>
      <input value={query} onChange={event => setQuery(event.target.value)} aria-label="Find a clip to assign" placeholder="Find a clip" />
      <div className="shortcut-list">
        {visible.length === 0 && <p>No clips found.</p>}
        {visible.map(clip => <div className="shortcut-row" key={clip.path}>
          <span title={clip.title}>{clip.title}</span>
          <button type="button" className="secondary shortcut-capture" aria-label={`Assign shortcut for ${clip.title}`}
            aria-pressed={capture === clip.path} onClick={() => { setError(''); setCapture(clip.path) }}>
            {capture === clip.path ? 'Press a key…' : bindings[clip.path] ? bindingLabel(bindings[clip.path]) : 'Assign'}
          </button>
          {bindings[clip.path] && <button type="button" className="icon-button" aria-label={`Clear shortcut for ${clip.title}`} onClick={() => {
            const updated = { ...bindings }
            delete updated[clip.path]
            setBindings(updated)
            if (capture === clip.path) setCapture(undefined)
          }}><Icon name="close" /></button>}
        </div>)}
      </div>
      {error && <p className="error" role="alert">{error}</p>}
      <div className="dialog-actions"><button type="button" className="secondary" onClick={close}>Cancel</button><button className="primary" disabled={saving}>Save shortcuts</button></div>
    </form>
  </dialog>
}

function AudioShare({ windows, visible }: { windows: boolean; visible: boolean }) {
  const [selection, setSelection] = useState('')
  const [sources, setSources] = useState<Device[]>([{ id: 'system', label: 'Entire system' }])
  const [error, setError] = useState('')
  async function refresh() {
    try {
      if (!demo) setSources(await invoke<Device[]>('audio_share_sources') ?? [])
    } catch (error) { setError(String(error)) }
  }
  const [volume, setVolume] = useState(100)
  const [muted, setMuted] = useState(false)
  useEffect(() => {
    if (!windows || !visible) return
    void refresh()
    const timer = setInterval(refresh, 3000)
    return () => clearInterval(timer)
  }, [windows, visible])
  useEffect(() => {
    if (!windows || demo) return
    const off = listen<string>('share-error', event => {setError(event.payload); setSelection('')})
    return () => {void off.then(stop => stop())}
  }, [windows])
  const pending = useRef(Promise.resolve())
  useEffect(() => {
    let current = true
    const timer = setTimeout(() => {
      pending.current = pending.current.then(async () => {
        if (!current) return
        try {
          if (!demo) await invoke('set_audio_share', { selection, volume: muted ? 0 : volume })
          if (current && selection) setError('')
        } catch (error) { if (current) {setError(String(error)); if(windows) setSelection("")} }
      })
    }, 40)
    return () => { current = false; clearTimeout(timer) }
  }, [selection, volume, muted])
  return <section className="share-page">
    <h1>Audio sharing</h1>
    <p>Send app audio to your virtual microphone. Your mic effects and listening volume stay separate.</p>
    <div className="share-panel">
    <label htmlFor="audio-share">Audio source</label>
    <select id="audio-share" value={selection} onFocus={() => void refresh()}
      onChange={event => { setError(''); setSelection(event.target.value) }}>
      <option value="">Off</option>
      {selection && !sources.some(source => source.id === selection) && <option value={selection}>Waiting for app audio</option>}
      {sources.map(source => <option value={source.id} key={source.id}>{source.label}</option>)}
    </select>
    <small>Play audio in an app to list it here. {windows ? 'Windows 11 app capture includes all tabs of the selected browser. Entire system shares active apps except MicMash, desktop Discord and apps recording VB-CABLE. For Discord Web, share a separate player or a different browser to avoid sending the call back.' : 'Entire system excludes Discord and soundboard playback.'}</small>
    <label htmlFor="share-volume">Output volume <output>{volume}%</output></label>
    <input id="share-volume" type="range" min="0" max="200" value={volume}
      onChange={event => setVolume(Number(event.target.value))} />
    {windows && selection && <p role="status">{muted || !volume ? 'Audio sharing muted' : selection === 'system' ? 'Sharing enabled for eligible apps' : !sources.some(s => s.id === selection) ? 'Waiting for playback' : 'Sharing to VB-CABLE'}</p>}
    <div className="share-controls">
      {windows && <button className="secondary" disabled={!selection} onClick={() => setSelection('')}>Stop sharing</button>}
      <button className="secondary" aria-pressed={muted} onClick={() => setMuted(!muted)}>{muted ? 'Unmute shared audio' : 'Mute shared audio'}</button>
      <button className="secondary" onClick={() => void refresh()}>Refresh apps</button>
    </div>
    {error && <p className="error" role="alert">{error}</p>}
    </div>
  </section>
}

function App() {
  const [data, setData] = useState(demo ? demoBoard : initial)
  const [query, setQuery] = useState('')
  const [monitoring, setMonitoring] = useState(false)
  const [tab, setTab] = useState<'library' | 'microphone' | 'sharing' | 'voice'>('library')
  useEffect(() => { debug('Opened tab: ' + tab) }, [tab])
  const [theme, setTheme] = useState<Theme>(() => storedTheme(localStorage.getItem('soundboard-theme')))
  useEffect(() => {
    document.documentElement.dataset.theme = theme
    localStorage.setItem('soundboard-theme', theme)
  }, [theme])
  const [dependencies, setDependencies] = useState<DependencyReport>()
  const [startupChecked, setStartupChecked] = useState(demo)
  async function checkDependencies() {
    const report = demo ? { system: 'Linux', missing: [], optional: [], command: null } : await invoke<DependencyReport>('check_dependencies')
    setDependencies(report)
  }
  useEffect(() => {
    if (demo) return
    let current = true
    invoke<DependencyReport>('check_dependencies').then(report => {
      if (current && report.missing.length) setDependencies(report)
    }).catch(error => debug('Startup dependency check failed: ' + String(error), 'error'))
      .finally(() => { if (current) setStartupChecked(true) })
    return () => { current = false }
  }, [])
  const [guide, setGuide] = useState(!localStorage.getItem('micmash-hide-guide'))
  const freeVolume = useRef(false)
  const [settings, setSettings] = useState(false)
  const [desktopStatus, setDesktopStatus] = useState('Shortcuts work while MicMash is focused.')
  const lastTrigger = useRef({ path: '', time: 0, desktop: false })
  const [shortcuts, setShortcuts] = useState(false)
  const [status, setStatus] = useState('Ready')
  const [artwork, setArtwork] = useState<Record<string, Art>>({})
  const [editor, setEditor] = useState<{ clip: Clip; aspect: number }>()
  const [imageMode, setImageMode] = useState(() => localStorage.getItem('card-view') === 'image')
  useEffect(() => { readArtwork().then(setArtwork).catch(e => setStatus(String(e))) }, [])
  const [menuPath, setMenuPath] = useState<string>()
  const menuRef = useRef<HTMLDivElement>(null)
  const [active, setActive] = useState<Record<string, Mode>>({})
  const [volume, setVolume] = useState(initial.settings.volume)
  const [monitor, setMonitor] = useState(initial.settings.monitor)
  const visible = useMemo(() => filterClips(data.clips, query), [data.clips, query])

  async function refresh(syncControls = false) {
    try {
      const updated = demo ? demoBoard : await invoke<Board>('board')
      if (updated.platform === 'windows') updated.settings = { ...initial.settings, ...updated.settings, passthrough: updated.settings.passthrough ?? false }
      setData(updated)
      if (syncControls) { setVolume(updated.settings.volume); setMonitor(updated.settings.monitor) }
    } catch (error) { setStatus(String(error)) }
  }

  useEffect(() => {
    void refresh(true)
    if (demo) return
    const unsubscribe = [
      listen<string>('audio-route', event => setData(previous => ({ ...previous, route: event.payload }))),
      listen<Record<string, Mode>>('active-clips', event => setActive(event.payload)),
      listen<string>('playback-status', event => {
        setStatus(event.payload)
      }),
    ]
    return () => { unsubscribe.forEach(unlisten => void unlisten.then(dispose => dispose())) }
  }, [])

  useEffect(() => {
    if (!menuPath) return
    menuRef.current?.querySelector('button')?.focus()
    function dismiss(event: PointerEvent) {
      if (event.target instanceof Node && !menuRef.current?.contains(event.target)) setMenuPath(undefined)
    }
    window.addEventListener('pointerdown', dismiss, true)
    return () => window.removeEventListener('pointerdown', dismiss, true)
  }, [menuPath])

  async function play(clip: Clip, mode: Mode) {
    setMenuPath(undefined)
    if (demo) setActive(previous => ({...previous, [clip.path]:mode}))
    try {
      if (demo) {
        setStatus(mode === 'preview' ? `Previewing privately · ${clip.title}` : `Sending · ${clip.title}`)
        return
      }
      await invoke('play', { path: clip.path, mode, volume, monitor })
    } catch (error) { setStatus(String(error)) }
  }
  function stop() {
    if (!demo) void invoke('stop').catch(error => setStatus(String(error)))
    setActive({})
    setStatus('Ready')
  }
  async function save(form: Settings) {
    if (!demo) await invoke('save_settings', { settings: { ...form, volume, monitor } })
    setData(previous => ({ ...previous, settings: { ...form, volume, monitor } }))
    if (!demo) await refresh()
  }
  function triggerClip(clip: Clip, desktop: boolean) {
    const now = performance.now()
    const previous = lastTrigger.current
    if (previous.path === clip.path && previous.desktop !== desktop && now - previous.time < 180) return
    lastTrigger.current = { path: clip.path, time: now, desktop }
    void play(clip, 'send')
  }
  const receiveShortcut = useRef((path: string) => {})
  receiveShortcut.current = path => {
    if (document.hasFocus() && (dependencies || guide || settings || shortcuts || editor || document.querySelector(".rack dialog[open]"))) return
    const clip = data.clips.find(item => item.path === path && data.settings.shortcuts[path])
    if (clip) triggerClip(clip, true)
  }
  useEffect(() => {
    if (demo || !['linux','windows'].includes(data.platform)) return
    let disposed = false
    const listening = listen<{ clip?: string; status?: string }>('desktop-shortcut', ({ payload }) => {
      if (disposed) return
      if (payload.status) setDesktopStatus(payload.status)
      if (payload.clip) receiveShortcut.current(payload.clip)
    })
    listening.then(async () => {
      if (!disposed) await invoke('connect_shortcuts')
    }).catch(error => setDesktopStatus('Focused shortcuts only. ' + String(error)))
    return () => { disposed = true; void listening.then(off => off()) }
  }, [data.platform])
  function shortcut(event: KeyboardEvent) {
    if (dependencies || guide || settings || shortcuts || editor || document.querySelector(".rack dialog[open]")) return
    if (event.key === 'Escape') {
      if (menuPath) {
        menuRef.current?.previousElementSibling instanceof HTMLElement && menuRef.current.previousElementSibling.focus()
        setMenuPath(undefined)
        return
      }
      stop()
    }
    if (menuPath || event.repeat || event.defaultPrevented ||
        (event.target instanceof HTMLElement && event.target.closest('input, textarea, select, [contenteditable=true]'))) return
    const pressed = bindingFrom(event)
    const path = pressed && findBoundClip(data.settings.shortcuts, pressed)
    const clip = data.clips.find(clip => clip.path === path)
    if (clip) { event.preventDefault(); triggerClip(clip, false) }
  }
  useEffect(() => {
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  })
  async function saveShortcuts(bindings: Bindings) {
    if (!demo) {
      await invoke('save_shortcuts', { shortcuts: bindings })
      if (['windows','linux'].includes(data.platform)) {
        setDesktopStatus(Object.keys(bindings).length ? 'Waiting for desktop shortcut registration…' : 'No shortcuts assigned.')
        await invoke('connect_shortcuts').catch(error => setDesktopStatus('Focused shortcuts only. ' + String(error)))
      }
    }
    setData(previous => ({ ...previous, settings: { ...previous.settings, shortcuts: bindings } }))
  }
  async function saveClipVolume(path: string, value: number) {
    setData(previous => ({ ...previous, settings: { ...previous.settings, clipVolumes: { ...previous.settings.clipVolumes, [path]: value } } }))
    try { if (!demo) await invoke('save_clip_volume', { path, volume: value }) }
    catch (error) { setStatus(String(error)) }
  }
  async function writeProfile(name: string, profile: MicSettings | null) {
    if (!demo) await invoke('save_mic_profile', { name, profile })
    setData(previous => {
      const micProfiles = { ...previous.settings.micProfiles, ...(profile ? { [name]: profile } : {}) }
      if (!profile) delete micProfiles[name]
      return { ...previous, settings: { ...previous.settings, micProfiles } }
    })
  }
  async function saveMic(value: MicSettings) {
    await save({ ...data.settings, ...value })
  }
  const micPage = tab === 'microphone' || tab === 'voice'
  const routeReady = data.route.startsWith('VB-CABLE ·') || data.route.startsWith('Private monitor ·') || data.route === 'Mic + clips' || data.route === 'Dry mic + clips' || (data.route === 'Mic cleanup on' || data.route === 'Mic effects on') || data.route === 'Clips only'
  const folder = data.settings.folder.split('/').filter(Boolean).at(-1)

  return <div className="shell">
    <header className="appbar">
      <div className="brand"><img className="brand-icon" src="/soundboard.svg" alt="" /><span>MicMash</span><ReleaseStatus /></div>
      <nav className="app-nav" aria-label="MicMash pages">
        <button aria-current={tab === 'library' ? 'page' : undefined} onClick={() => setTab('library')}>Library</button>
        {['linux','windows'].includes(data.platform) && <button aria-current={tab === 'microphone' ? 'page' : undefined} onClick={() => { setMenuPath(undefined); setTab('microphone') }}>Microphone</button>}
        {['linux','windows'].includes(data.platform) && <button aria-current={tab === 'voice' ? 'page' : undefined} onClick={() => { setMenuPath(undefined); setTab('voice') }}>Voice changer</button>}
        {['windows','linux'].includes(data.platform) && <button aria-current={tab === 'sharing' ? 'page' : undefined} onClick={() => { setMenuPath(undefined); setTab('sharing') }}>Audio sharing</button>}

      </nav>
      <div className="app-actions">
        {monitoring && tab !== 'microphone' && tab !== 'voice' && <button className="secondary" onClick={() => setTab('microphone')}>{data.platform === 'windows' ? 'Return to monitor' : 'Monitoring · chat mic muted'}</button>}
        <span className={`route ${routeReady ? 'route-ready' : ''}`} title={data.route}><i />{data.route.startsWith('Audio unavailable') ? 'Audio unavailable' : data.route}</span>
        <button className="secondary" onClick={() => setShortcuts(true)}><Icon name="keys" />Shortcuts</button>
        <button className="secondary settings-button" onClick={() => setSettings(true)}><Icon name="settings" />Settings</button>
      </div>
    </header>
    <main>
      {['windows','linux'].includes(data.platform) && <div hidden={tab !== 'sharing'}><AudioShare windows={data.platform === 'windows'} visible={tab === 'sharing'} /></div>}
      {['linux','windows'].includes(data.platform) && (micPage || monitoring) && <div hidden={!micPage}><Microphone windows={data.platform === 'windows'} voicePage={tab === 'voice'} active={micPage} monitoring={monitoring} setMonitoring={setMonitoring} value={{ input: data.settings.input, passthrough: data.settings.passthrough, noise: data.settings.noise, effects: data.settings.effects }} save={saveMic} profiles={data.settings.micProfiles} writeProfile={writeProfile} demo={demo} /></div>}
      {tab === 'microphone' && <Signal windows={data.platform === 'windows'} rate={data.settings.outputRate} quality={data.settings.resampleQuality} route={data.route} dry={data.settings.effects.bypass && data.settings.effects.gain === 0} demo={demo}
        applyRate={(outputRate,resampleQuality) => save({...data.settings, outputRate, resampleQuality})}
        applyDry={() => save({...data.settings, effects:{...data.settings.effects,bypass:!(data.settings.effects.bypass && data.settings.effects.gain === 0),gain:0}})} />}
      {tab === 'library' && <>
      <div className="library-heading">
        <div><h1>Sound library</h1><p>{folder ? `${folder} · ${data.clips.length} clips` : 'Choose a folder to load your clips.'}</p></div>
        <div className="library-actions">
          <div className="view-picker" role="group" aria-label="Card view">
            {(['detailed', 'image'] as const).map(mode => <button key={mode} type="button" data-view={mode}
              aria-pressed={imageMode === (mode === 'image')} onClick={() => {
                setImageMode(mode === 'image')
                localStorage.setItem('card-view', mode)
              }}>{mode === 'image' ? 'Images' : 'Detailed'}</button>)}
          </div>
          <label className="search"><Icon name="search" /><input value={query} onChange={event => { setMenuPath(undefined); setQuery(event.target.value) }} aria-label="Search clips" placeholder="Search clips" /></label>
          <button className="icon-button refresh" aria-label="Refresh clips" title="Refresh clips" onClick={() => void refresh()}><Icon name="refresh" /></button>
        </div>
      </div>
      {visible.length > 0 ? <div className="grid">
        {visible.map(clip => {
          const key = data.settings.shortcuts[clip.path]
          const state = active[clip.path]
          const menuOpen = menuPath === clip.path
          return <div className="clip-slot" key={clip.path}>
            <button type="button" className={`clip ${state ? 'clip-active' : ''}`}
              aria-label={`Send ${clip.title} to voice chat`} aria-haspopup="menu" aria-expanded={menuOpen}
              title={clip.title + ' · Click to send · Right-click for options'}
              onClick={() => void play(clip, 'send')}
              onContextMenu={event => { event.preventDefault(); setMenuPath(clip.path) }}
              onKeyDown={event => {
                if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
                  event.preventDefault()
                  setMenuPath(clip.path)
                }
              }}>
              {imageMode && <span className="card-cover"><Picture art={artwork[clip.path]} /></span>}
              <span className="clip-top" style={{ visibility: imageMode ? 'hidden' : undefined }}><span className="clip-icon">{artwork[clip.path] ? <Picture art={artwork[clip.path]} thumbnail /> : <img className="art-fit" src="/soundboard.svg" alt="" />}</span>{key && <kbd>{bindingLabel(key)}</kbd>}</span>
              <span className="clip-title" style={{ visibility: imageMode ? 'hidden' : undefined }} title={clip.title}>{clip.title}</span>
              <span className="clip-bottom" style={{ visibility: imageMode ? 'hidden' : undefined }}><span className="format">{clipFormat(clip.path)}</span><span className="send"><Icon name="send" />Send</span></span>
            </button>
            {menuOpen && <div className="clip-menu" role="menu" aria-label={`Actions for ${clip.title}`} ref={menuRef}>
              <button type="button" role="menuitem" onClick={() => void play(clip, 'preview')}><Icon name="headphones" />Preview privately</button>
              <button type="button" role="menuitem" onClick={() => {
                const card = menuRef.current?.previousElementSibling?.getBoundingClientRect()
                setEditor({ clip, aspect: card?.height ? card.width / card.height : 2 })
                setMenuPath(undefined)
              }}>Edit card image</button>
              <label className="mic-slider clip-volume"><span>Clip volume</span><output>{data.settings.clipVolumes[clip.path] ?? 100}%</output>
                <input type="range" min="0" max="200" aria-label={`Volume for ${clip.title}`} value={data.settings.clipVolumes[clip.path] ?? 100}
                  onChange={event => void saveClipVolume(clip.path, Number(event.target.value))} />
              </label>
            </div>}
          </div>
        })}
      </div> : <div className="empty"><Icon name={query ? 'search' : 'folder'} /><h2>{query ? 'No matching clips' : 'No clips yet'}</h2>
        <p>{query ? 'Try another search.' : 'Select a folder with audio files in Settings.'}</p>
        {!query && <button className="primary" onClick={() => setSettings(true)}>Open settings</button>}
      </div>}
      </>}
    </main>
    <footer>
      <div className="transport"><button className="secondary" title="Stop sent clips and private previews" onClick={stop}>Stop all clips</button><span className="now-playing" role="status">{status}</span></div>
      <div className="playback-settings">
        <span className="preview-hint">Right-click a clip to preview</span>
        <button className="secondary monitor" aria-pressed={monitor} onClick={() => setMonitor(!monitor)} title="Hear the clips you send to voice chat"><Icon name="headphones" />Hear sent clips</button>
        <label className="volume"><span>Clip volume</span><input aria-label="Clip volume" type="range" min="0" max="200" value={volume} title="Snaps to 100% while dragging. Hold Shift for fine adjustment."
          onPointerDown={e => { freeVolume.current = e.shiftKey }}
          onPointerMove={e => { freeVolume.current = e.shiftKey }}
          onKeyDown={() => { freeVolume.current = true }}
          onChange={event => { const next = Number(event.target.value); setVolume(!freeVolume.current && Math.abs(next - 100) <= 4 ? 100 : next) }} /><output>{volume}%</output></label>
      </div>
    </footer>
    {editor && <ArtworkEditor title={editor.clip.title} aspect={editor.aspect} initial={artwork[editor.clip.path]} close={() => setEditor(undefined)} save={async art => {
      const path = editor.clip.path
      await writeArtwork(path, art)
      debug(art ? "Saved clip artwork" : "Removed clip artwork")
      setArtwork(previous => {
        const updated = { ...previous }
        if (art) updated[path] = art
        else delete updated[path]
        return updated
      })
      setEditor(undefined)
    }} />}
    {shortcuts && <ShortcutsDialog desktopStatus={desktopStatus} clips={data.clips} value={data.settings.shortcuts} close={() => setShortcuts(false)} save={saveShortcuts} />}
    {guide && startupChecked && !dependencies && <DiscordGuide windows={data.platform === 'windows'} close={() => setGuide(false)} />}
    {settings && <SettingsDialog checkDeps={checkDependencies} clips={data.clips} openGuide={() => setGuide(true)} value={data.settings} close={() => setSettings(false)} save={save} theme={theme} setTheme={setTheme} windows={data.platform === 'windows'} />}
    {dependencies && <DependencyDialog report={dependencies} recheck={checkDependencies} close={() => setDependencies(undefined)} />}
  </div>
}

createRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>)
