import {isCable} from './cable-wizard'
import { useEffect, useState, type ReactNode } from 'react'
import { invoke } from './debug'
import { listen } from '@tauri-apps/api/event'

import { WindowsRack, PluginRack, type Slot } from './plugin-rack'
import { VoiceEditor } from './voice-editor'
import { neutral, type Voice } from './voice-presets'

type Band = { hz: number; gain: number; q: number }
export type Effects = {
  rack: Slot[]
  voice: Voice
  bypass: boolean
  gain: number
  cleanup: { sensitivity: number; grace: number; retro: number; dry: number }
  lowCut: { enabled: boolean; hz: number; q: number }
  eq: { enabled: boolean; bands: [Band, Band, Band] }
  gate: { enabled: boolean; threshold: number; attack: number; hold: number; release: number; reduction: number; hysteresis: number }
  compressor: { enabled: boolean; threshold: number; ratio: number; attack: number; release: number; knee: number; makeup: number; mix: number }
  deesser: { enabled: boolean; hz: number; threshold: number; ratio: number; attack: number; release: number }
  limiter: { enabled: boolean; ceiling: number; attack: number; release: number; lookahead: number }
}
export const defaultEffects: Effects = {
  rack: [],
  voice: neutral,
  bypass: false,
  gain: 0,
  cleanup: { sensitivity: 35, grace: 250, retro: 40, dry: 0 },
  lowCut: { enabled: false, hz: 80, q: .707 },
  eq: { enabled: false, bands: [{ hz: 160, gain: 0, q: .8 }, { hz: 1000, gain: 0, q: .8 }, { hz: 4200, gain: 0, q: .8 }] },
  gate: { enabled: false, threshold: -50, attack: 5, hold: 100, release: 150, reduction: -60, hysteresis: 4 },
  compressor: { enabled: false, threshold: -18, ratio: 3, attack: 10, release: 120, knee: 6, makeup: 0, mix: 100 },
  deesser: { enabled: false, hz: 5500, threshold: -24, ratio: 4, attack: 5, release: 60 },
  limiter: { enabled: false, ceiling: -2, attack: 1, release: 10, lookahead: 5 },
}
export type MicSettings = { input: string; passthrough: boolean; noise: boolean; effects: Effects }
type Device = { id: string; label: string }
type Range = { label: string; min: number; max: number; step?: number; unit?: string }

function Slider({ label, min, max, step = 1, unit = '', value, set }: Range & {
  value: number; set: (value: number) => void
}) {
  return <label className="mic-slider">
    <span>{label}</span><output>{value}{unit && ` ${unit}`}</output>
    <input type="range" min={min} max={max} step={step} value={value}
      onChange={event => set(Number(event.target.value))} aria-label={label} />
  </label>
}

function Effect({ name, description, enabled, toggle, children }: {
  name: string; description: string; enabled: boolean; toggle: (enabled: boolean) => void; children: ReactNode
}) {
  return <section className="effect">
    <div className="effect-heading"><div><h2>{name}</h2><p>{description}</p></div>
      <label className="toggle"><input type="checkbox" checked={enabled} onChange={event => toggle(event.target.checked)} aria-label={`Enable ${name}`} /><span /></label>
    </div>
    {enabled && <div className="effect-controls">{children}</div>}
  </section>
}

const scale = (db: number) => Math.min(100, Math.max(0, (db + 80) * 1.25))

export function Microphone({ windows = false, voicePage, monitoring, setMonitoring, value, save, profiles, writeProfile, demo = false, active = true }: {
  windows?: boolean; voicePage: boolean; monitoring: boolean; setMonitoring: (on: boolean) => void
  value: MicSettings; save: (value: MicSettings) => Promise<void>
  profiles: Record<string, MicSettings>; writeProfile: (name: string, value: MicSettings | null) => Promise<void>
  demo?: boolean; active?: boolean
}) {
  const [form, setForm] = useState(value)
  useEffect(() => {
    setForm(previous => previous.effects.bypass === value.effects.bypass && previous.effects.gain === value.effects.gain
      ? previous : { ...previous, effects: { ...previous.effects, bypass: value.effects.bypass, gain: value.effects.gain } })
  }, [value.effects.bypass, value.effects.gain])
  const [devices, setDevices] = useState<Device[]>([])
  const [outputs, setOutputs] = useState<Device[]>([])
  const [destination, setDestination] = useState('')
  const [peak, setPeak] = useState(-80)
  const [message, setMessage] = useState('')
  const [saving, setSaving] = useState(false)
  const [profile, setProfile] = useState('')
  const [profileName, setProfileName] = useState('')
  const fx = form.effects
  const dirty = JSON.stringify(form) !== JSON.stringify(value)

  useEffect(() => {
    if (demo) return
    invoke<{ inputs: Device[]; outputs: Device[] }>('devices').then(result => {
      setDevices(result.inputs)
      const outputs = windows ? result.outputs.filter(d => !isCable(d)) : result.outputs
      setOutputs(outputs)
      if (windows && outputs.length === 1) setDestination(outputs[0].id)
    }).catch(error => setMessage(String(error)))
  }, [demo, windows])

  useEffect(() => {
    if (demo || !active) return
    const off = listen<number>('mic-peak', event => setPeak(event.payload))
    void invoke('monitor_mic', { enabled: true }).catch(error => setMessage(String(error)))
    return () => {
      void off.then(dispose => dispose())
      void invoke('monitor_mic', { enabled: false })
    }
  }, [demo, active])

  function update<K extends keyof Effects>(key: K, next: Effects[K]) {
    setForm(previous => ({ ...previous, effects: { ...previous.effects, [key]: next } }))
    setMessage('')
  }

  function range<K extends Exclude<keyof Effects, 'gain' | 'bypass'>, F extends keyof Effects[K]>(section: K, field: F, definition: Range) {
    return <Slider key={String(field)} {...definition} value={Number(fx[section][field])}
      set={next => update(section, { ...fx[section], [field]: next })} />
  }

  const [switching, setSwitching] = useState(false)
  const [source, setSource] = useState<'mic' | 'tone' | 'file'>('mic')
  const [hz, setHz] = useState(440)
  const [fileName, setFileName] = useState('')
  const [sendTest, setSendTest] = useState(false)
  const testing = windows && source !== 'mic'
  const liveTest = testing && sendTest
  const test = testing ? { file: source === 'file', hz, cable: liveTest } : null
  async function chooseTest() {
    setSwitching(true)
    try {
      const name = await invoke<string | null>('choose_test_audio')
      if (name) { setFileName(name); setMessage('') }
    } catch (error) { setMessage(String(error)) }
    finally { setSwitching(false) }
  }
  async function toggleMonitor() {
    setSwitching(true)
    try {
      if (!demo) await invoke('preview_voice', { draft: monitoring ? null : form, start: !monitoring, destination, test: monitoring ? null : test })
      if (monitoring) setSendTest(false)
      setMonitoring(!monitoring)
      setMessage('')
    } catch (error) { setMessage(String(error)) }
    finally { setSwitching(false) }
  }
  useEffect(() => {
    if (!monitoring || demo || switching) return
    const timer = setTimeout(() => {
      void invoke('preview_voice', { draft: form, start: false, test }).catch(error => setMessage(String(error)))
    }, testing ? 70 : 220)
    return () => clearTimeout(timer)
  }, [monitoring, form, switching, demo, hz, testing, source, liveTest])

  async function apply() {
    setSaving(true)
    setMessage('')
    try { await save(form); setMessage('Mic settings applied.') }
    catch (error) { setMessage(String(error)) }
    finally { setSaving(false) }
  }

  async function saveProfile() {
    const name = profileName.trim()
    if (!name) return
    try {
      await writeProfile(name, form)
      setProfile(name)
      setMessage(`Saved profile “${name}”.`)
    } catch (error) { setMessage(String(error)) }
  }

  async function removeProfile() {
    if (!profile) return
    try {
      await writeProfile(profile, null)
      setProfile('')
      setProfileName('')
      setMessage(`Removed profile “${profile}”.`)
    } catch (error) { setMessage(String(error)) }
  }

  return <div className="microphone">
    <div className="library-heading mic-title"><div><h1>{voicePage ? 'Voice changer' : 'Microphone'}</h1><p>{voicePage ? 'Monitor edits privately before applying them.' : 'These controls apply to your voice before it mixes with clips.'}</p></div>
      <label className="monitor-output">Headphones<select disabled={monitoring || switching || liveTest} value={destination} onChange={event => setDestination(event.target.value)}>
        <option value="">Select output</option>
        {outputs.map(device => <option value={device.id} key={device.id}>{device.label}</option>)}
      </select></label>
      <button className="secondary" aria-pressed={monitoring} disabled={switching || (!monitoring && ((!liveTest && !destination && !demo) || (source === 'file' && !fileName)))} onClick={() => void toggleMonitor()}>{testing ? monitoring ? 'Stop test' : liveTest ? 'Send test to cable' : 'Start test' : monitoring ? 'Stop monitoring' : 'Monitor voice'}</button>
      <button className="primary" onClick={() => void apply()} disabled={saving || !dirty}>Apply changes</button>
    </div>
    {windows && <section className="mic-profiles test-input" aria-label="Microphone simulation">
      <label>Monitor source<select aria-label="Monitor source" disabled={monitoring || switching} value={source}
        onChange={event => { setSource(event.target.value as typeof source); setSendTest(false); setMessage('') }}>
        <option value="mic">Microphone</option>
        <option value="tone">Test tone</option>
        <option value="file">Loop audio file</option>
      </select></label>
      {source === 'tone' && <Slider label="Tone pitch" min={50} max={2000} unit="Hz" value={hz} set={setHz} />}
      {source === 'file' && <>
        <button className="secondary" disabled={monitoring || switching} onClick={() => void chooseTest()}>Choose audio file</button>
        <span title={fileName}>{fileName || 'Up to 5 minutes'}</span>
      </>}
      {testing && <label>Test output<select aria-label="Test output" disabled={monitoring || switching} value={liveTest ? 'cable' : 'private'} onChange={e => setSendTest(e.target.value === 'cable')}>
        <option value="private">Headphones only</option>
        <option value="cable">VB-CABLE · voice chat</option>
      </select></label>}
      {testing && <p>{liveTest ? 'Anyone listening to VB-CABLE can hear the test.' : 'Only your selected headphones receive the test.'} The test replaces your microphone until stopped. Adjust effects live. Apply changes saves mic settings without the test source.</p>}
    </section>}
    {windows && !testing && !form.passthrough && !monitoring && <p className="bypass-info">Clips only. Enable Mic passthrough in Microphone and apply changes to send your voice. You can monitor privately with passthrough off.</p>}
    {monitoring && liveTest && <p className="bypass-info" role="status">Test live on VB-CABLE · physical mic muted in MicMash. Stop test to restore the saved route.</p>}
    {monitoring && !liveTest && <p className="bypass-info" role="status">Private monitor · MicMash chat mic muted. Edits play through your selected output. Apply to save, then stop monitoring to restore chat.</p>}
    <section className="mic-profiles" aria-label="Microphone profiles">
      <label>Mic profiles<select value={profile} onChange={event => {
        setProfile(event.target.value)
        setProfileName(event.target.value)
      }} aria-label="Saved profiles">
        <option value="">Select a profile</option>
        {Object.keys(profiles).sort((a, b) => a.localeCompare(b)).map(name => <option value={name} key={name}>{name}</option>)}
      </select></label>
      <button className="secondary" disabled={!profile} onClick={() => {
        if (Object.hasOwn(profiles, profile)) {
          setForm(profiles[profile])
          setMessage(`Loaded “${profile}”. Apply changes to use it.`)
        }
      }}>Load</button>
      <label className="profile-name">Profile name<input value={profileName} maxLength={48} onChange={event => setProfileName(event.target.value)} placeholder="e.g. Voice chat" /></label>
      <button className="secondary" disabled={!profileName.trim()} onClick={() => void saveProfile()}>{Object.hasOwn(profiles, profileName.trim()) ? 'Update profile' : 'Save profile'}</button>
      {profile && <button className="secondary" onClick={() => void removeProfile()}>Delete profile</button>}
    </section>
    {!voicePage && <section className="mic-overview">
      <div className="mic-overview-top">
        <label className="mic-device">Input device<select value={form.input} onChange={event => setForm({ ...form, input: event.target.value })}>
          <option value="">System default</option>
          {form.input && !devices.some(device => device.id === form.input) && <option value={form.input}>Previously selected input</option>}
          {devices.map(device => <option value={device.id} key={device.id}>{device.label}</option>)}
        </select></label>
        <label className="check"><input type="checkbox" checked={form.passthrough} onChange={event => setForm({ ...form, passthrough: event.target.checked })} />Mic passthrough</label>
      </div>
      <label className="check mic-bypass">
        <input type="checkbox" checked={fx.bypass} onChange={event => update('bypass', event.target.checked)} />
        Bypass mic filters
      </label>
      {fx.bypass && <p className="bypass-info">Mic filters are bypassed. Output gain still applies. At 0 dB it leaves the level unchanged.</p>}
      <div className="level-header"><strong>Input sensitivity</strong><output>{peak <= -80 ? '−∞' : Math.round(peak)} dBFS</output></div>
      <div className="sensitivity gate-threshold">
        <div className="sensitivity-track" role="meter" aria-label="Microphone output after processing" aria-valuemin={-80} aria-valuemax={0} aria-valuenow={Math.round(peak)}>
          <span className="sensitivity-below" style={{ width: `${scale(fx.gate.threshold)}%` }} />
          <span className="sensitivity-fill" style={{ width: `${scale(peak)}%` }} />
        </div>
        <input aria-label="Gate threshold" aria-valuetext={`${fx.gate.threshold} dBFS`} type="range" min="-80" max="0" value={fx.gate.threshold}
          onChange={event => update('gate', { ...fx.gate, enabled: true, threshold: Number(event.target.value) })} />
      </div>
      <div className="sensitivity-labels"><span>Below cutoff</span><strong>{fx.bypass ? 'Gate bypassed' : fx.gate.enabled ? `Cutoff ${fx.gate.threshold} dBFS` : 'Gate off'}</strong><span>Above cutoff</span></div>
      <p>Speak to watch the processed mic level. Drag the cutoff, then apply changes to quiet sounds below it.</p>
    </section>}
    {message && <p className="mic-message" role="status">{message}</p>}
    {voicePage && fx.bypass && <p className="bypass-info">Mic filters are bypassed. <button className="secondary" onClick={() => update('bypass', false)}>Enable processing</button></p>}
    {voicePage ? <>{windows ? <WindowsRack slots={fx.rack ?? []} change={rack => update('rack',rack)} /> : <PluginRack slots={fx.rack ?? []} change={rack => update('rack',rack)} demo={demo} />}<VoiceEditor windows={windows} demo={demo} rack={fx.rack ?? []} voice={fx.voice ?? neutral} change={(voice, slots) => {
      update('voice', voice)
      if (slots) update('rack', slots)
    }} /></> : <>
    <div className="effect-grid">
      <Effect name="Noise cleanup" description="Reduce room and keyboard noise with RNNoise." enabled={form.noise} toggle={noise => setForm({ ...form, noise })}>
        {range('cleanup', 'sensitivity', { label: 'Voice detection', min: 0, max: 99, unit: '%' })}
        {range('cleanup', 'grace', { label: 'Grace period', min: 0, max: 1000, step: 10, unit: 'ms' })}
        {range('cleanup', 'retro', { label: 'Lookback', min: 0, max: 200, step: 5, unit: 'ms' })}
        {range('cleanup', 'dry', { label: 'Dry signal', min: 0, max: 100, unit: '%' })}
      </Effect>
      <Effect name="Low cut" description="Reduce rumble and desk noise below the cutoff." enabled={fx.lowCut.enabled} toggle={enabled => update('lowCut', { ...fx.lowCut, enabled })}>
        {range('lowCut', 'hz', { label: 'Cutoff', min: 20, max: 350, unit: 'Hz' })}
        {range('lowCut', 'q', { label: 'Q', min: .3, max: 3, step: .01 })}
      </Effect>
      <Effect name="Parametric EQ" description="Adjust frequency, gain, and width for three bands." enabled={fx.eq.enabled} toggle={enabled => update('eq', { ...fx.eq, enabled })}>
        {fx.eq.bands.map((band, index) => {
          const label = ['Low', 'Mid', 'High'][index]
          const set = (key: keyof Band, next: number) => {
            const bands = [...fx.eq.bands] as Effects['eq']['bands']
            bands[index] = { ...band, [key]: next }
            update('eq', { ...fx.eq, bands })
          }
          return <div className="eq-band" key={label}><h3>{label} band</h3>
            <Slider label={`${label} frequency`} min={40} max={16000} step={10} unit="Hz" value={band.hz} set={next => set('hz', next)} />
            <Slider label={`${label} gain`} min={-18} max={18} unit="dB" value={band.gain} set={next => set('gain', next)} />
            <Slider label={`${label} Q`} min={.2} max={8} step={.1} value={band.q} set={next => set('q', next)} />
          </div>
        })}
      </Effect>
      <Effect name="Noise gate" description="Use the threshold above to set when the gate opens." enabled={fx.gate.enabled} toggle={enabled => update('gate', { ...fx.gate, enabled })}>
        {range('gate', 'attack', { label: 'Gate attack', min: 0, max: 200, unit: 'ms' })}
        {range('gate', 'hold', { label: 'Hold', min: 0, max: 1000, step: 5, unit: 'ms' })}
        {range('gate', 'release', { label: 'Gate release', min: 0, max: 2000, step: 5, unit: 'ms' })}
        {range('gate', 'reduction', { label: 'Closed attenuation', min: -70, max: -6, unit: 'dB' })}
        {range('gate', 'hysteresis', { label: 'Hysteresis', min: 0, max: 15, unit: 'dB' })}
      </Effect>
      <Effect name="De-esser" description="Tame sharp S and SH sounds." enabled={fx.deesser.enabled} toggle={enabled => update('deesser', { ...fx.deesser, enabled })}>
        {range('deesser', 'hz', { label: 'Detection frequency', min: 2000, max: 8000, step: 50, unit: 'Hz' })}
        {range('deesser', 'threshold', { label: 'De-esser threshold', min: -60, max: 0, unit: 'dBFS' })}
        {range('deesser', 'ratio', { label: 'De-esser ratio', min: 1, max: 20, step: .1, unit: ':1' })}
        {range('deesser', 'attack', { label: 'De-esser attack', min: 0, max: 200, unit: 'ms' })}
        {range('deesser', 'release', { label: 'De-esser release', min: 0, max: 400, unit: 'ms' })}
      </Effect>
      <Effect name="Compressor" description="Even out differences between quiet and loud speech." enabled={fx.compressor.enabled} toggle={enabled => update('compressor', { ...fx.compressor, enabled })}>
        {range('compressor', 'threshold', { label: 'Compressor threshold', min: -60, max: 0, unit: 'dBFS' })}
        {range('compressor', 'ratio', { label: 'Compressor ratio', min: 1, max: 20, step: .1, unit: ':1' })}
        {range('compressor', 'attack', { label: 'Compressor attack', min: 0, max: 200, unit: 'ms' })}
        {range('compressor', 'release', { label: 'Compressor release', min: 0, max: 2000, step: 5, unit: 'ms' })}
        {range('compressor', 'knee', { label: 'Knee', min: 0, max: 24, unit: 'dB' })}
        {range('compressor', 'makeup', { label: 'Makeup gain', min: -12, max: 18, unit: 'dB' })}
        {range('compressor', 'mix', { label: 'Wet mix', min: 0, max: 100, unit: '%' })}
      </Effect>
      <Effect name="Limiter" description="Limit peaks at the end of the mic chain." enabled={fx.limiter.enabled} toggle={enabled => update('limiter', { ...fx.limiter, enabled })}>
        {range('limiter', 'ceiling', { label: 'Ceiling', min: -24, max: 0, unit: 'dBFS' })}
        {range('limiter', 'lookahead', { label: 'Lookahead', min: .1, max: 20, step: .1, unit: 'ms' })}
        {range('limiter', 'attack', { label: 'Limiter attack', min: .25, max: 20, step: .25, unit: 'ms' })}
        {range('limiter', 'release', { label: 'Limiter release', min: .25, max: 20, step: .25, unit: 'ms' })}
      </Effect>
      <section className="effect"><div className="effect-heading"><div><h2>Mic gain</h2><p>Adjust the mic level independently of the filters. Leave at 0 dB for unity gain.</p></div></div>
        <div className="effect-controls"><Slider label="Output gain" min={-24} max={18} unit="dB" value={fx.gain} set={value => update('gain', value)} /></div>
      </section>
    </div>
    <button className="secondary reset-effects" onClick={() => setForm({ ...form, effects: defaultEffects, noise: false })}>Reset mic effects</button></>}
  </div>
}
