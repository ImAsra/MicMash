export const neutral = { enabled: false, pitch: 0, cents: 0, preserve: true, highpass: 20, lowpass: 18000, resonance: 1200, emphasis: 0, chorus: 0, rate: 0.8, depth: 5 }
export type Voice = typeof neutral
export const controls = [
  ['pitch', 'Pitch', -12, 12, 1, 'st'], ['cents', 'Fine tuning', -100, 100, 1, 'ct'],
  ['highpass', 'Low cut', 20, 2000, 1, 'Hz'], ['lowpass', 'High cut', 300, 18000, 1, 'Hz'],
  ['resonance', 'Resonance frequency', 100, 5000, 1, 'Hz'], ['emphasis', 'Resonance gain', -15, 15, 1, 'dB'],
  ['chorus', 'Chorus mix', 0, 100, 1, '%'], ['rate', 'Chorus speed', 0.1, 10, 0.1, 'Hz'],
  ['depth', 'Chorus depth', 0.1, 15, 0.1, 'ms'],
] as const
const preset = (values: Partial<Voice>): Voice => ({ ...neutral, enabled: true, ...values })
export const factory = [
  { name: 'Deep narrator', voice: preset({ pitch: -4, emphasis: 3, resonance: 240 }) },
  { name: 'Tiny creature', voice: preset({ pitch: 8, preserve: false, highpass: 250 }) },
  { name: 'Space transmission', voice: preset({ highpass: 440, lowpass: 2600, emphasis: 8, chorus: 20, rate: 6 }) },
  { name: 'Spectral choir', voice: preset({ pitch: 3, cents: -9, chorus: 55, depth: 9, rate: 0.4 }) },
  { name: 'Old telephone', voice: preset({ highpass: 360, lowpass: 3100, emphasis: 5, resonance: 1600 }) },
  { name: 'Cavern giant', voice: preset({ pitch: -9, preserve: false, lowpass: 2800, chorus: 25 }) },
]
export type Preset = { name: string; voice: Voice }
export function encodePreset(p: Preset) {
  return JSON.stringify({ format: 'micmash-voice', version: 1, name: p.name, voice: p.voice }, null, 2)
}
export function decodePreset(text: string): Preset {
  if (text.length > 8192) throw Error('Preset is too large.')
  const p = JSON.parse(text)
  if (p?.format !== 'micmash-voice' || p.version !== 1 || typeof p.name !== 'string' || !p.name.trim() || p.name.length > 64 ||
    typeof p.voice?.preserve !== 'boolean' || typeof p.voice?.enabled !== 'boolean') throw Error('Invalid MicMash voice preset.')
  const voice = { ...neutral, preserve: p.voice.preserve, enabled: p.voice.enabled }
  for (const [key,label,min,max,step] of controls) {
    const n = p.voice[key]
    if (!Number.isFinite(n) || n < min || n > max || (step === 1 && !Number.isInteger(n))) throw Error('Invalid setting: ' + label)
    voice[key] = n
  }
  return { name: p.name.trim(), voice }
}
