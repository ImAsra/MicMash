import { useEffect, useState } from 'react'
import { invoke } from './debug'
import metadata from '../package.json'

let check: Promise<string | null> | undefined

export function ReleaseStatus() {
  const [message, setMessage] = useState('')
  useEffect(() => {
    if (!('__TAURI_INTERNALS__' in window)) return
    check ??= invoke<string | null>('auto_update')
    void check.then(version => {
      if (version) setMessage(`v${version} installed. Quit and reopen to use it.`)
    }).catch(() => setMessage('Update check failed. MicMash will retry next launch.'))
  }, [])
  return <small className="release-status" title={message || 'Installed version'}>v{metadata.version}{message && <span role="status">{message}</span>}</small>
}
