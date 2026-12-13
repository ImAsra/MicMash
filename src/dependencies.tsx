import { useEffect, useRef, useState } from 'react'

export type DependencyReport = { system: string; missing: string[]; optional: string[]; command: string | null }

export function DependencyDialog({ report, close, recheck }: {
  report: DependencyReport; close: () => void; recheck: () => Promise<void>
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const field = useRef<HTMLTextAreaElement>(null)
  const [message, setMessage] = useState('')
  const [checking, setChecking] = useState(false)
  useEffect(() => { ref.current?.showModal() }, [])
  async function copy() {
    if (!report.command) return
    try {
      await navigator.clipboard.writeText(report.command)
      setMessage('Copied.')
    } catch {
      field.current?.focus()
      field.current?.select()
      setMessage(document.execCommand('copy') ? 'Copied.' : 'Press Ctrl+C to copy the selected command.')
    }
  }
  async function retry() {
    setChecking(true)
    setMessage('')
    try { await recheck() } catch (e) { setMessage(String(e)) } finally { setChecking(false) }
  }
  return <dialog ref={ref} aria-labelledby="dependency-title" onCancel={close}>
    <div className="dialog-heading"><h2 id="dependency-title">Runtime dependencies</h2>
      <button className="secondary" onClick={close} aria-label="Close dependency check">×</button></div>
    <p>{report.system}</p>
    {report.missing.length ? <>
      <p>Missing tools: <strong>{report.missing.join(', ')}</strong></p>
      {report.command ? <>
        <label htmlFor="install-command">Run in your terminal, then check again.</label>
        <textarea id="install-command" className="install-command" ref={field} readOnly value={report.command} />
        <button className="secondary" onClick={() => void copy()}>Copy command</button>
      </> : <p>Use your system’s package manager to install the missing tools.</p>}
    </> : <p>All required runtime tools are installed.</p>}
    {report.optional.length > 0 && <details><summary>Optional features with missing dependencies</summary>
      <ul>{report.optional.map(item => <li key={item}>{item}</li>)}</ul></details>}
    {message && <p role="status">{message}</p>}
    <div className="dialog-actions"><button className="secondary" disabled={checking} onClick={() => void retry()}>{checking ? 'Checking…' : 'Check again'}</button>
      <button className="primary" onClick={close}>Continue</button></div>
  </dialog>
}
