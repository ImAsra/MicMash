import { useEffect, useRef, useState } from 'react'
import { invoke } from './debug'

type Plugin = { path: string; name: string; label: string; maker: string; uid: number }
export type Slot = Plugin & { id: string; mix: number; bypass: boolean; params?: {id:number;name:string;value:number;steps:number}[] }
const folderKey = 'micmash-plugin-folders'
const format = (path: string) => path.endsWith('.vst3') ? 'VST3' : 'LV2'
const base = (path: string) => path.split('/').pop() ?? path

export function PluginRack({ slots, change, demo }: { slots: Slot[]; change: (slots: Slot[]) => void; demo: boolean }) {
  const [folders, setFolders] = useState<string[]>(() => JSON.parse(localStorage.getItem(folderKey) ?? '[]'))
  const [bundles, setBundles] = useState<string[]>([])
  const [query, setQuery] = useState('')
  const [filter, setFilter] = useState('All')
  const [effects, setEffects] = useState<Plugin[]>([])
  const [message,setMessage] = useState('')
  const [busy,setBusy] = useState(false)
  const dialog = useRef<HTMLDialogElement>(null)
  const drag = useRef<number | undefined>(undefined)
  async function refresh(paths: string[]) {
    setMessage('')
    try {
      setBundles(demo ? ['/demo/Studio.vst3','/demo/Room.lv2'] : await invoke<string[]>('plugin_bundles',{folders:paths}))
    } catch (e) {setMessage(String(e))}
  }
  useEffect(() => {void refresh(folders)}, [folders])
  async function addFolder() {
    try {
      const path = await invoke<string | null>('plugin_folder')
      if (!path) return
      const next = [...new Set([...folders,path])]
      localStorage.setItem(folderKey,JSON.stringify(next))
      setFolders(next)
      setFilter('All')
      setQuery('')
      setEffects([])
    } catch (e) {setMessage(String(e))}
  }
  function add(plugin:Plugin) {
    change([...slots,{...plugin,id:crypto.randomUUID(),mix:100,bypass:false}])
    setMessage('Apply changes or monitor your voice to load this plugin.')
    dialog.current?.close()
  }
  async function scan(path:string) {
    setBusy(true)
    setMessage('')
    try {
      const found = demo ? [{path,name:base(path),label:'Demo',maker:'Demo',uid:1}] : await invoke<Plugin[]>('scan_bundle',{path})
      if (found.length === 1) add(found[0])
      else {setEffects(found);setQuery('')}
    } catch (e) {setMessage(String(e))}
    finally {setBusy(false)}
  }
  function move(from:number,to:number) {
    if (to < 0 || to >= slots.length || from === to) return
    const next = [...slots]
    next.splice(to,0,...next.splice(from,1))
    change(next)
  }
  async function action(command:string,args:Record<string,unknown> = {}) {
    try {
      await invoke(command,args)
      setMessage(command === 'save_rack_state' ? 'Plugin settings saved.' : '')
    } catch (e) {setMessage(String(e))}
  }
  const matches = (text:string) => text.toLowerCase().includes(query.trim().toLowerCase())
  const visible = bundles.filter(path => (filter === 'All' || format(path) === filter) && matches(base(path)))
  return <section className="effect rack">
    <div className="effect-heading"><div><h2>Plugin rack</h2><p>Mic only · processed from top to bottom before the limiter</p></div>
      <button className="primary" disabled={slots.length >= 16} onClick={() => {setEffects([]);setQuery('');dialog.current?.showModal()}}>Add plugin</button></div>
    {slots.map((slot,i) => {
      const update = (patch:Partial<Slot>) => change(slots.map((item,j) => i===j ? {...item,...patch} : item))
      return <div key={slot.id} className="rack-slot" draggable onDragStart={() => {drag.current=i}} onDragEnd={() => {drag.current=undefined}}
        onDragOver={e => e.preventDefault()} onDrop={e => {e.preventDefault();if(drag.current!==undefined) move(drag.current,i)}}>
        <div title={slot.path}><strong>{slot.name}</strong><p>{format(slot.path)} · {slot.maker}</p></div>
        <label className="mic-slider" draggable={false} onMouseDown={e => e.stopPropagation()}>Mix<output>{slot.mix}%</output>
          <input type="range" min="0" max="100" value={slot.mix} onChange={e => update({mix:Number(e.target.value)})}/></label>
        <label className="check"><input type="checkbox" checked={slot.bypass} onChange={e => update({bypass:e.target.checked})}/>Bypass</label>
        <button className="secondary" onClick={() => void action('rack_editor',{id:slot.id,native:true})}>Editor</button>
        <button className="secondary" onClick={() => void action('rack_editor',{id:slot.id,native:false})}>Parameters</button>
        <button className="secondary" aria-label="Move up" disabled={!i} onClick={() => move(i,i-1)}>↑</button>
        <button className="secondary" aria-label="Move down" disabled={i===slots.length-1} onClick={() => move(i,i+1)}>↓</button>
        <button className="secondary" onClick={() => change(slots.filter(item => item.id!==slot.id))}>Remove</button>
      </div>
    })}
    {slots.length>0 && <button className="secondary" onClick={() => void action('save_rack_state')}>Save editor settings</button>}
    {message && <p role="status">{message}</p>}
    <dialog ref={dialog} aria-label="Add plugin">
      <div className="dialog-heading"><h2>Add plugin</h2><button className="secondary" onClick={() => dialog.current?.close()}>Close</button></div>
      <div className="rack-tools"><input placeholder="Search plugins" value={query} onChange={e => setQuery(e.target.value)}/>
        {effects.length ? <button className="secondary" onClick={() => {setEffects([]);setQuery('')}}>All bundles</button> :
          <select aria-label="Plugin format" value={filter} onChange={e => setFilter(e.target.value)}>{['All','VST3','LV2'].map(f => <option key={f}>{f}</option>)}</select>}
        <button className="secondary" disabled={busy} onClick={() => void addFolder()}>Add folder</button>
        <button className="secondary" disabled={busy} onClick={() => {setEffects([]);void refresh(folders)}}>Rescan</button></div>
      {folders.map(path => <p key={path}>{path} <button className="secondary" onClick={() => {
        const next=folders.filter(item => item!==path)
        localStorage.setItem(folderKey,JSON.stringify(next));setFolders(next)
      }}>Forget folder</button></p>)}
      <p role="status">{busy ? 'Reading plugin…' : message || 'Choose a trusted Linux plugin to load it.'}</p>
      <div className="rack-results">
        {effects.length ? effects.filter(p => matches(p.name)).map(p => <button className="secondary" key={p.label} onClick={() => add(p)}>{p.name} · {p.maker}</button>) :
          visible.map(path => <button className="secondary" key={path} disabled={busy} title={path} onClick={() => void scan(path)}>{base(path)}<small>{format(path)}</small></button>)}
      </div>
    </dialog>
  </section>
}

export function WindowsRack({slots,change}:{slots:Slot[];change:(slots:Slot[])=>void}) {
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  async function add(bundle:boolean) {
    setBusy(true);setError('')
    try {
      const slot=await invoke<Slot|null>('pick_vst3',{bundle})
      if(slot) change([...slots,{...slot,id:crypto.randomUUID()}])
    } catch(e){setError(String(e))}
    finally{setBusy(false)}
  }
  return <section className="effect rack">
    <div className="effect-heading"><div><h2>VST3 effects</h2><p>Microphone only · before the limiter</p></div></div>
    <p>Choose trusted Windows x64 effects. Look in C:\Program Files\Common Files\VST3 or browse your own folders. Use Bundle for a folder ending in .vst3.</p>
    <div className="rack-tools">
      <button type="button" className="secondary" disabled={busy} onClick={()=>void add(false)}>Add VST3 file</button>
      <button type="button" className="secondary" disabled={busy} onClick={()=>void add(true)}>Add VST3 bundle</button>
      {busy && <span role="status">Reading plugin…</span>}
    </div>
    {error && <p role="alert">{error}</p>}
    {slots.map((slot,i)=>{
      const edit=(patch:Partial<Slot>)=>change(slots.map((s,j)=>i===j?{...s,...patch}:s))
      function move(to:number){const next=[...slots];next.splice(i,1);next.splice(to,0,slot);change(next)}
      return <div key={slot.id} className="rack-slot">
        <div title={slot.path}><strong>{slot.name}</strong></div>
        <button type="button" className="secondary" aria-pressed={slot.bypass} onClick={()=>edit({bypass:!slot.bypass})}>{slot.bypass?'Enable':'Bypass'}</button>
        <button type="button" className="secondary" disabled={!i} onClick={()=>move(i-1)}>Up</button>
        <button type="button" className="secondary" disabled={i===slots.length-1} onClick={()=>move(i+1)}>Down</button>
        <button type="button" className="secondary" onClick={()=>change(slots.filter((_,j)=>j!==i))}>Remove</button>
        <label>Mix {slot.mix}% <input type="range" min="0" max="100" value={slot.mix} onChange={e=>edit({mix:+e.target.value})}/></label>
        <details className="vst-parameters"><summary>Parameters ({slot.params?.length ?? 0})</summary>
          {slot.params?.map((param,j)=><label key={param.id}>{param.name} · {(param.value*100).toFixed(1)}%
            <input type="range" min="0" max="1" step={param.steps>0?1/param.steps:0.001} value={param.value}
              onChange={e=>edit({params:slot.params?.map((p,k)=>j===k?{...p,value:+e.target.value}:p)})}/>
          </label>)}
        </details>
      </div>
    })}
  </section>
}
