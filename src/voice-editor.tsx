import { useState } from 'react'
import { controls, decodePreset, encodePreset, factory, type Preset, type Voice } from './voice-presets'

type Parameter = typeof controls[number][0]
const groups: { title: string; keys: Parameter[] }[] = [
  { title: 'Pitch', keys: ['pitch','cents'] },
  { title: 'Auto-tune', keys: ['tune','speed','reference'] },
  { title: 'Robot & tremolo', keys: ['robot','carrier','tremolo','pulse'] },
  { title: 'Tone', keys: ['highpass','lowpass','emphasis','resonance'] },
  { title: 'Chorus', keys: ['chorus','rate','depth'] },
  { title: 'Echo', keys: ['echo','delay','feedback'] },
  { title: 'Reverb', keys: ['reverb','room','decay','damping'] },
]
const requires: Partial<Record<Parameter, Parameter>> = {
  carrier: 'robot', pulse: 'tremolo', speed: 'tune', reference: 'tune', resonance: 'emphasis',
  rate: 'chorus', depth: 'chorus', delay: 'echo', feedback: 'echo', room: 'reverb', decay: 'reverb', damping: 'reverb',
}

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
      {groups.map(({ title, keys }) => <fieldset className="voice-section" key={title}>
        <legend>{title}</legend>
        <div className="voice-controls">{keys.map(key => {
          const control = controls.find(entry => entry[0] === key)!
          const [,label,min,max,step,unit] = control
          const parent = requires[key]
          const inactive = parent && !voice[parent]
          return <label className="mic-slider" key={key}><span>{label}</span><output>{voice[key]} {unit}</output>
            <input disabled={!!inactive} aria-label={label} type="range" min={min} max={max} step={step} value={voice[key]} onChange={e => change({ ...voice, [key]: Number(e.target.value) })}/>
          </label>
        })}</div>
        {title === 'Pitch' && <div className="voice-options">
          <label className="check"><input type="checkbox" checked={voice.preserve} onChange={e => change({ ...voice, preserve: e.target.checked })}/>Preserve vocal formants</label>
          <label className="check"><input type="checkbox" checked={voice.hq} onChange={e => change({ ...voice, hq: e.target.checked })}/>High quality (R3, adds latency)</label>
        </div>}
        {title === 'Auto-tune' && <div className="voice-options">
          <label>Scale <select disabled={!voice.tune} value={voice.scale} onChange={e => change({ ...voice, scale: Number(e.target.value) })}>
            {['Chromatic','Major','Natural minor'].map((scale,i) => <option key={scale} value={i}>{scale}</option>)}
          </select></label>
          <label>Key <select disabled={!voice.tune || !voice.scale} value={voice.root} onChange={e => change({ ...voice, root: Number(e.target.value) })}>
            {['C','C♯','D','D♯','E','F','F♯','G','G♯','A','A♯','B'].map((note,i) => <option key={note} value={i}>{note}</option>)}
          </select></label>
        </div>}
      </fieldset>)}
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
