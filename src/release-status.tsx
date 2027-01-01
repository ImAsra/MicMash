import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { useEffect, useSyncExternalStore } from 'react'
import { invoke } from './debug'
import { releases } from './changelog'
import metadata from '../package.json'

type Result = { status: 'current' | 'unsupported' | 'unpublished' } | { status: 'available'; version: string; notes?: string | null }
type State = Result | { status: 'idle' | 'checking' | 'installing' | 'restarting' } | { status: 'failed'; error: string }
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
  if (state.status === 'checking' || state.status === 'installing' || state.status === 'restarting') return
  publish({ status: 'checking' })
  try {
    publish('__TAURI_INTERNALS__' in window ? await invoke<Result>('check_update') : { status: 'unsupported' })
  } catch (error) {
    publish({ status: 'failed', error: 'Update check failed. ' + String(error) })
  }
}
async function install() {
  if (state.status !== 'available') return
  const { version } = state
  publish({ status: 'installing' })
  try {
    await invoke('install_update', { version })
    publish({ status: 'restarting' })
  } catch (error) {
    publish({ status: 'failed', error: 'Update failed. ' + String(error) })
  }
}
function message(result: State) {
  switch (result.status) {
    case 'current': return `MicMash v${metadata.version} is up to date.`
    case 'available': return `MicMash v${result.version} is available.`
    case 'installing': return 'Downloading and installing the signed update…'
    case 'restarting': return 'Restarting MicMash…'
    case 'failed': return result.error
    case 'unpublished': return 'The latest GitHub release has no Windows x64 installer yet.'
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
    <label className="check"><input id="automatic-updates" type="checkbox" checked={automatic} onChange={event => onChange(event.target.checked)} />Check for updates on startup</label>
    <button type="button" className="secondary" disabled={['checking', 'installing', 'restarting'].includes(result.status)} onClick={() => void check()}>Check for updates</button>
    <span role="status">{message(result)}</span>
    {result.status === 'available' && <details className="update-preview" key={result.version}>
      <summary>What’s new in v{result.version}</summary>
      <article tabIndex={0}>
        {result.notes?.trim() ? <Markdown skipHtml remarkPlugins={[remarkGfm]} disallowedElements={['img', 'a', 'input']} unwrapDisallowed>{result.notes}</Markdown>
          : <p>No release notes were provided for this version.</p>}
      </article>
    </details>}
    {result.status === 'available' && <button type="button" className="primary" onClick={() => void install()}>Update &amp; restart</button>}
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
    {result.status === 'available' && <span role="status">v{result.version} available · Settings</span>}</small>
}
