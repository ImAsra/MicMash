import assert from 'node:assert/strict'
import test from 'node:test'
import { factory, decodePreset, encodePreset } from '../src/voice-presets.ts'

test('all factory voices round-trip without device or routing information', () => {
  for (const voice of factory) assert.deepEqual(decodePreset(encodePreset(voice)), voice)
})
test('untrusted presets reject unknown formats and invalid pitch values', () => {
  const preset = JSON.parse(encodePreset(factory[0]))
  assert.throws(() => decodePreset(JSON.stringify({ ...preset, version: 2 })))
  for (const pitch of [13, -13, '2', 2.5]) {
    assert.throws(() => decodePreset(JSON.stringify({ ...preset, voice: { ...preset.voice, pitch } })))
  }
})
