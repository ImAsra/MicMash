import { useEffect, useSyncExternalStore } from 'react'
import { invoke } from './debug'
import { releases } from './changelog'
import metadata from '../package.json'

type Result = { status: 'current' | 'unsupported' } | { status: 'installed'; version: string }
type State = Result | { status: 'idle' | 'checking' } | { status: 'failed'; error: string }
let state: State = { status: 'idle' }
const listeners = new Set<() => void>()
function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}
function publish(next: State) {
  state = next
  listeners.forEach(listener => listener())
}
async function check() {
  if (state.status === 'checking' || state.status === 'installed') return
  publish({ status: 'checking' })
  try {
    publish('__TAURI_INTERNALS__' in window ? await invoke<Result>('auto_update') : { status: 'unsupported' })
  } catch (error) {
    publish({ status: 'failed', error: String(error) })
  }
}
function message(result: State) {
  switch (result.status) {
    case 'current': return `MicMash v${metadata.version} is up to date.`
    case 'installed': return `v${result.version} installed. Quit and reopen to use it.`
    case 'failed': return `Update check failed. ${result.error}`
    case 'unsupported': return 'In-app updates require the Linux AppImage.'
    case 'checking': return 'Checking for updates…'
    default: return ''
  }
}
const preferenceKey = 'micmash-automatic-updates'
export function automaticUpdatesEnabled() {
  return localStorage.getItem(preferenceKey) === 'true'
}
export function saveAutomaticUpdates(enabled: boolean) {
  localStorage.setItem(preferenceKey, String(enabled))
}
export function UpdateSettings({ automatic, onChange }: { automatic: boolean; onChange: (enabled: boolean) => void }) {
  const result = useSyncExternalStore(subscribe, () => state)
  return <fieldset className="settings-group"><legend>Updates</legend>
    <label className="check"><input id="automatic-updates" type="checkbox" checked={automatic} onChange={event => onChange(event.target.checked)} />Automatically install updates on startup</label>
    <button type="button" className="secondary" disabled={result.status === 'checking' || result.status === 'installed'} onClick={() => void check()}>Check for updates</button>
    <span role="status">{message(result)}</span>
    <details className="release-notes"><summary>View changelog</summary>
      {releases.map(release => <section key={release.version}>
        <h3>v{release.version}</h3>
        <ul>{release.changes.map(change => <li key={change}>{change}</li>)}</ul>
      </section>)}
    </details>
  </fieldset>
}
export function ReleaseStatus() {
  const result = useSyncExternalStore(subscribe, () => state)
  useEffect(() => {
    if (automaticUpdatesEnabled() && state.status === 'idle' && '__TAURI_INTERNALS__' in window) void check()
  }, [])
  return <small className="release-status" title={message(result) || 'Installed version'}>v{metadata.version}
    {result.status === 'installed' && <span role="status">{message(result)}</span>}</small>
}
