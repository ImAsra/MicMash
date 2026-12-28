import {useState} from 'react'
import {invoke} from './debug'

type Device = {id:string;label:string}
export const isCable = (d:Device) => /vb-audio|virtual audio cable|cable input|cable output|cable[- ]?[abcd] (input|output)/i.test(d.label)
export function CableWizard({outputs,current,apply,refresh}:{outputs:Device[];current:string;apply:(id:string)=>void;refresh:()=>Promise<void>}) {
  const [open,setOpen]=useState(false)
  const [choice,choose]=useState(current)
  const [notice,setNotice]=useState('')
  const cables=outputs.filter(isCable)
  const label=(id:string)=>id ? cables.find(d=>d.id===id)?.label : 'Automatic · VB-CABLE'
  const pages = [['hifi','Hi-Fi Cable · free'],['ab','Buy A+B'],['cd','Buy C+D']]
  return <>
    <small>Voice-chat output · {label(current) || 'Saved cable unavailable'}</small>
    <button type="button" className="secondary" aria-expanded={open} onClick={()=>{choose(current);setNotice('');setOpen(!open)}}>Cable wizard</button>
    <section className="cable-wizard" hidden={!open}>
      <strong>1 · Choose a separate cable</strong>
      <p>Other apps listening to the same cable can hear your mix. If you already use VB-CABLE, choose a spare cable below or get one from VB-Audio.</p>
      <div>{pages.map(([page,title])=><button type="button" className="secondary" key={page} onClick={()=>setNotice(page)}>{title}</button>)}</div>
      {notice && <aside>
        <p>{notice==='hifi'?'Install Hi-Fi Cable manually. Set both ends to the same sample rate in Windows Sound, preferably 48 kHz.':'After purchase, download and install the drivers yourself. Restart Windows, then return to Settings → Cable wizard to select your new cable.'}</p>
        <button type="button" className="secondary" onClick={()=>void invoke('cable_page',{page:notice}).catch(e=>alert(String(e)))}>Open VB-Audio ↗</button>
      </aside>}
      <label htmlFor="cable">2 · Select the installed playback device</label>
      <select id="cable" value={choice} onChange={event=>choose(event.target.value)}>
        <option value="">Automatic · VB-CABLE</option>
        {choice && !label(choice) && <option value={choice} disabled>Unavailable</option>}
        {cables.map(d=><option key={d.id} value={d.id}>{d.label}</option>)}
      </select>
      <button type="button" className="secondary" onClick={()=>void refresh()}>Refresh devices</button>
      <strong>3 · Match Discord’s microphone</strong>
      <p>Choose the recording end of the same cable in Discord (e.g. CABLE-A Output for CABLE-A Input). Keep your headphones as speakers. Windows defaults stay unchanged by MicMash.</p>
      <button type="button" className="primary" disabled={!label(choice)} onClick={()=>{apply(choice);setOpen(false)}}>Use cable</button>
      <small>Click Save settings to apply.</small>
    </section>
  </>
}
