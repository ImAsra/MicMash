import { invoke as nativeInvoke } from '@tauri-apps/api/core'

export function debug(message: string, level = 'debug') {
  if ('__TAURI_INTERNALS__' in window) void nativeInvoke('frontend_log', { level, message }).catch(() => {})
}

export async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const started = performance.now()
  debug(command + ' requested')
  try {
    const value = await nativeInvoke<T>(command, args)
    debug(command + ' succeeded in ' + Math.round(performance.now() - started) + ' ms')
    return value
  } catch (error) {
    debug(command + ' failed: ' + String(error), 'error')
    throw error
  }
}

window.addEventListener('error', event => debug(String(event.error?.stack || event.message), 'error'))
window.addEventListener('unhandledrejection', event => debug(String(event.reason?.stack || event.reason), 'error'))
