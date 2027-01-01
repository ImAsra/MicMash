import {meterLevel, signalIntervalMs} from './signal-meter'
import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'

type Endpoint = {
  role: string; name: string; spec: string; map: string; state: string; gain: string; muted: boolean
  hardware: string | null; driver: string | null; error: string | null
  level: { peak: number | null; rms: number | null; full_scale: boolean } | null
}
const rates = [8000,16000,22050,24000,32000,44100,48000,88200,96000,176400,192000]
const formatDb = (value: number | null | undefined) => value === undefined ? '—' : value === null ? '−∞' : value.toFixed(1)

export function Signal({ windows, rate, quality, dry, route, demo, applyRate, applyDry }: {
  windows: boolean; rate: number; quality: number; dry: boolean; route: string; demo: boolean; applyRate: (rate: number, quality: number) => Promise<void>; applyDry: () => Promise<void>
}) {
  const [resampler,setResampler] = useState(quality)
  useEffect(() => {setResampler(quality)}, [quality])
  const [picked, setPicked] = useState(String(rate))
  const [devices, setDevices] = useState<Endpoint[]>([])
  const [error,setError] = useState('')
  const [busy,setBusy] = useState(false)
  const [visible,setVisible] = useState(!document.hidden)
  useEffect(() => { setPicked(String(rate)) }, [rate])
  useEffect(() => {
    const changed = () => setVisible(!document.hidden)
    document.addEventListener('visibilitychange',changed)
    return () => document.removeEventListener('visibilitychange',changed)
  }, [])
  useEffect(() => {
    if (demo || !visible) return
    let cancelled = false
    let timer: ReturnType<typeof setTimeout>
    async function read() {
      try {
        const report = await invoke<Endpoint[]>('signal_levels')
        if (!cancelled) {setDevices(report ?? []); setError('')}
      } catch (e) { if (!cancelled) setError(String(e)) }
      if (!cancelled) timer = setTimeout(read, signalIntervalMs)
    }
    void read()
    return () => { cancelled=true; clearTimeout(timer); void invoke('stop_signal_levels').catch(() => {}) }
  }, [demo, visible])
  const [saveError,setSaveError] = useState('')
  async function apply(action: () => Promise<void>) {
    setBusy(true);setSaveError('')
    try { await action() } catch (e) {setSaveError(String(e))} finally {setBusy(false)}
  }
  const valid = Number.isInteger(Number(picked)) && Number(picked)>=8000 && Number(picked)<=192000
  return <section className="signal-page"><h2>Signal</h2>
    <div className="signal-settings"><section className="signal-card"><h2>Mic path</h2><p>{route}</p>
      <button className="secondary" aria-pressed={dry} disabled={busy} onClick={() => void apply(applyDry)}>{dry ? 'Disable unity bypass' : 'Use unity bypass'}</button>
      <small>Bypasses mic effects and sets gain to 0 dB. Your filter settings are preserved.</small></section>
      {windows ? <section className="signal-card"><h2>Windows audio formats</h2><p>Choose the format under Windows Sound → More sound settings → device Properties → Advanced. Use 48 kHz on both cable endpoints for voice chat.</p><small>Noise cleanup, simulated inputs and app capture run at 48 kHz. Windows mixes streams into the selected device format.</small></section> :
      <section className="signal-card"><h2>Virtual mix sample rate</h2>
      <form onSubmit={e => {e.preventDefault(); if(valid) void apply(() => applyRate(Number(picked),resampler))}}>
        <label>Hz <input aria-label="Virtual mix sample rate in Hz" type="number" step="1" min="8000" max="192000" list="mix-rates" value={picked} onChange={e => setPicked(e.target.value)} /></label>
        <datalist id="mix-rates">{rates.map(r => <option key={r} value={r} />)}</datalist>
        <label>Mic resampler <select value={resampler} aria-label="Mic resampler quality" onChange={e => setResampler(Number(e.target.value))}>
          {Array.from({length:15},(_,q) => <option key={q} value={q}>{q}{q===4 ? ' (default)' : ''}</option>)}</select></label>
        <button className="primary" disabled={!valid || busy || (Number(picked)===rate && quality===resampler)}>Apply</button>
      </form><small>Applying a rate recreates the virtual mic and interrupts its stream. PipeWire and voice apps can negotiate a different rate. Noise cleanup runs at 48 kHz. Higher mic resampler quality uses more CPU during conversion.</small></section>}</div>
    {saveError && <p role="alert">{saveError}</p>}
    <h2>Live signal levels</h2><p>{windows ? 'Windows device peaks are in dBFS. The mic meter above shows the processed voice separately.' : 'Peak and RMS are measured in dBFS across all channels.'} Headroom is the distance from the sample peak to digital full scale.</p>
    {error && <p role="alert">{error}</p>}
    <div className="signal-grid">{devices.map(d => <section key={d.role} className="signal-card">
      <h3>{d.role}</h3><p>{d.name || 'Unavailable'}</p>
      <meter aria-label={d.role + ' sample peak'} min="-80" max="0" value={meterLevel(d.level?.peak)} />
      <dl>{Object.entries({
        'Sample peak': formatDb(d.level?.peak)+' dBFS', ...(!windows ? {'RMS': formatDb(d.level?.rms)+' dBFS'} : {}),
        'Headroom': d.level?.peak == null ? '—' : (-d.level.peak).toFixed(1)+' dB',
        [windows ? 'Device format' : 'Server format']: d.spec || '—', 'Channels': d.map || '—',
        'Device volume': d.muted ? 'Muted' : d.gain || '—', 'State': d.state || '—',
        ...(d.hardware ? {'ALSA hardware':d.hardware} : {}), ...(d.driver ? {'Driver':d.driver} : {})
      }).map(([label,v]) => <div key={label}><dt>{label}</dt><dd>{v}</dd></div>)}</dl>
      {d.level?.full_scale && <strong>Sample peak reached full scale</strong>}{d.error && <small>{d.error}</small>}
    </section>)}</div></section>
}
