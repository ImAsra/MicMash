import { useState } from 'react'
import { controls, decodePreset, encodePreset, factory, type Preset, type Voice } from './voice-presets'

const storage = 'micmash-voice-library-v1'
function readLibrary(): Preset[] {
  try {
    const records: string[] = JSON.parse(localStorage.getItem(storage) ?? '[]')
    return records.map(decodePreset)
  } catch { return [] }
}

export function VoiceEditor({ voice, change }: { voice: Voice; change: (voice: Voice) => void }) {
  const [library, setLibrary] = useState(readLibrary)
  const [name, setName] = useState('')
  const [code, setCode] = useState('')
  const [message, setMessage] = useState('')
  const all = [...factory, ...library]

  function save() {
    try {
      const current = decodePreset(encodePreset({ name: name.trim(), voice }))
      const next = [...library.filter(p => p.name !== current.name), current]
      localStorage.setItem(storage, JSON.stringify(next.map(encodePreset)))
      setLibrary(next)
      setMessage('Saved to My voices.')
    } catch (error) { setMessage(String(error)) }
  }
  function load(preset: Preset) {
    change(preset.voice)
    setName(preset.name)
    setMessage('Voice loaded. Apply changes to hear it.')
  }
  return <section className="effect voice-editor">
    <div className="effect-heading"><div><h2>Voice changer</h2><p>Shape your microphone sound. Apply changes to send it into the mix.</p></div>
      <label className="toggle"><input aria-label="Enable voice changer" type="checkbox" checked={voice.enabled} onChange={e => change({ ...voice, enabled: e.target.checked })}/><span /></label>
    </div>
    <label>Load voice <select value="" onChange={e => load(all[Number(e.target.value)])}>
      <option value="" disabled>Choose a preset</option>
      <optgroup label="Factory voices">{factory.map((p,i) => <option value={i} key={p.name}>{p.name}</option>)}</optgroup>
      <optgroup label="My voices">{library.map((p,i) => <option value={factory.length+i} key={p.name}>{p.name}</option>)}</optgroup>
    </select></label>
    {voice.enabled && <>
      <div className="voice-controls">{controls.map(([key,label,min,max,step,unit]) =>
        <label className="mic-slider" key={key}><span>{label}</span><output>{voice[key]} {unit}</output>
          <input aria-label={label} type="range" min={min} max={max} step={step} value={voice[key]} onChange={e => change({ ...voice, [key]: Number(e.target.value) })}/>
        </label>)}</div>
      <label className="check"><input type="checkbox" checked={voice.preserve} onChange={e => change({ ...voice, preserve: e.target.checked })}/>Preserve vocal formants when shifting pitch</label>
    </>}
    <details><summary>Save or share a voice</summary>
      <label>Preset name <input maxLength={64} value={name} onChange={e => setName(e.target.value)}/></label>
      <button className="secondary" disabled={!name.trim()} onClick={save}>{library.some(p => p.name === name.trim()) ? 'Update saved voice' : 'Save voice'}</button>
      <label>Share code <textarea maxLength={8192} rows={4} value={code} placeholder="Paste a MicMash voice preset here" onChange={e => setCode(e.target.value)}/></label>
      <button className="secondary" onClick={async () => {
        const text = encodePreset({ name: name.trim() || 'Custom voice', voice })
        setCode(text)
        try { await navigator.clipboard.writeText(text); setMessage('Preset copied.') }
        catch { setMessage('Select and copy the share code.') }
      }}>Copy voice preset</button>
      <button className="secondary" disabled={!code.trim()} onClick={() => {
        try { load(decodePreset(code)) } catch (error) { setMessage(String(error)) }
      }}>Import voice</button>
    </details>
    {message && <p role="status">{message}</p>}
  </section>
}
