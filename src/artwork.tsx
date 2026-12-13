import { useEffect, useRef, useState } from 'react'

export type Art = { src: string; ratio: number; zoom: number; x: number; y: number; color: string }
const defaults: Art = { src: '/soundboard.svg', ratio: 1, zoom: 1, x: 0, y: 0, color: '#202125' }
const db = () => new Promise<IDBDatabase>((resolve, reject) => {
  const request = indexedDB.open('clip-artwork', 1)
  request.onupgradeneeded = () => request.result.createObjectStore('images', { keyPath: 'path' })
  request.onsuccess = () => resolve(request.result)
  request.onerror = () => reject(request.error)
})

export async function readArtwork(): Promise<Record<string, Art>> {
  const database = await db()
  try {
    return await new Promise((resolve, reject) => {
      const request = database.transaction('images').objectStore('images').getAll()
      request.onsuccess = () => resolve(Object.fromEntries(request.result.map(row => [row.path, row.art])))
      request.onerror = () => reject(request.error)
    })
  } finally { database.close() }
}

export async function writeArtwork(path: string, art?: Art) {
  const database = await db()
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = database.transaction('images', 'readwrite')
      const store = tx.objectStore('images')
      if (art) store.put({ path, art })
      else store.delete(path)
      tx.oncomplete = () => resolve()
      tx.onabort = () => reject(tx.error)
    })
  } finally { database.close() }
}

export function Picture({ art, thumbnail = false }: { art?: Art; thumbnail?: boolean }) {
  const value = art ?? defaults
  return <span className="art-frame" style={{ backgroundColor: value.color }}>
    {thumbnail || !art ? <img className="art-fit" src={value.src === "/logo.jpg" ? defaults.src : value.src} alt="" /> :
      <img className="art-crop" src={value.src === "/logo.jpg" ? defaults.src : value.src} alt="" draggable={false} style={{
        width: `max(${100 * value.zoom}cqw, ${100 * value.zoom * value.ratio}cqh)`,
        left: `${50 + value.x}%`, top: `${50 + value.y}%`
      }} />}
  </span>
}

async function importImage(file: File): Promise<Art> {
  const url = URL.createObjectURL(file)
  try {
    const image = new Image()
    image.src = url
    await image.decode()
    const scale = Math.min(1, 1200 / Math.max(image.naturalWidth, image.naturalHeight))
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.round(image.naturalWidth * scale))
    canvas.height = Math.max(1, Math.round(image.naturalHeight * scale))
    const ctx = canvas.getContext('2d')
    if (!ctx) throw Error('Could not read the image.')
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height)
    return { ...defaults, src: canvas.toDataURL('image/webp', 0.9), ratio: canvas.width / canvas.height }
  } finally { URL.revokeObjectURL(url) }
}

export function ArtworkEditor({ title, aspect, initial, save, close }: {
  title: string; aspect: number; initial?: Art; save: (art?: Art) => Promise<void>; close: () => void
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [art, setArt] = useState(initial ?? defaults)
  const picker = useRef<HTMLInputElement>(null)
  const [color, setColor] = useState(art.color)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  useEffect(() => { dialog.current?.showModal() }, [])
  function updateColor(value: string) {
    setColor(value)
    if (/^#[0-9a-f]{6}$/i.test(value)) setArt(previous => ({ ...previous, color: value }))
  }
  async function run(action: () => Promise<void>) {
    setBusy(true); setError('')
    try { await action() } catch (e) { setError(String(e)) } finally { setBusy(false) }
  }
  return <dialog ref={dialog} onCancel={close} aria-label="Edit card image"><form onSubmit={e => { e.preventDefault(); void run(() => save(art)) }}>
    <div className="dialog-heading"><h2>Card image</h2><span>{title}</span></div>
    <div className="art-preview" style={{ aspectRatio: aspect }}><Picture art={art} /></div>
    <label>Choose image<input disabled={busy} type="file" accept="image/png,image/jpeg,image/webp,image/gif,image/avif" onChange={e => {
      const file = e.target.files?.[0]
      if (file) void run(async () => { const imported = await importImage(file); setArt(imported); setColor(imported.color) })
    }} /></label>
    {(['zoom', 'x', 'y'] as const).map(key => <label key={key}>{ { zoom: 'Zoom', x: 'Horizontal position', y: 'Vertical position' }[key] } <output>{Math.round(key === 'zoom' ? art.zoom * 100 : art[key])}%</output>
      <input type="range" min={key === 'zoom' ? 10 : -100} max={key === 'zoom' ? 400 : 100} value={key === 'zoom' ? art.zoom * 100 : art[key]} onChange={e => setArt({ ...art, [key]: Number(e.target.value) / (key === 'zoom' ? 100 : 1) })} /></label>)}
    <div>
      <label htmlFor="background-hex">Background color</label>
      <div className="art-color-row">
        <input ref={picker} type="color" aria-label="Choose background color" value={art.color}
          onInput={e => updateColor(e.currentTarget.value)} />
        <input id="background-hex" aria-label="Background hex" value={color} pattern="#[0-9a-fA-F]{6}" required
          onClick={() => picker.current?.click()} onChange={e => updateColor(e.target.value)} />
      </div>
    </div>
    {error && <span role="alert">{error}</span>}
    <div className="dialog-actions">{initial && <button type="button" className="secondary" disabled={busy} onClick={() => void run(() => save())}>Remove image</button>}
      <button type="button" className="secondary" onClick={close}>Cancel</button><button className="primary" disabled={busy}>Save image</button></div>
  </form></dialog>
}
