import { test } from 'node:test'
import assert from 'node:assert/strict'
import { bindingFrom, bindingLabel, findBoundClip } from '../src/shortcuts.ts'

const key = (overrides = {}) => ({
  code: 'KeyJ', key: 'j', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...overrides,
})

test('there are no implicit shortcuts and a custom key resolves only its clip', () => {
  const chosen = bindingFrom(key({ ctrlKey: true }))
  assert.equal(findBoundClip({}, chosen), undefined)
  assert.equal(findBoundClip({ '/clips/bonk.wav': chosen }, chosen), '/clips/bonk.wav')
  assert.equal(findBoundClip({ '/clips/bonk.wav': chosen }, bindingFrom(key())), undefined)
  assert.equal(bindingLabel(chosen), 'Ctrl+J')
})

test('preserves dialog navigation and the clip context-menu key', () => {
  for (const [code, character] of [['Escape', 'Escape'], ['Tab', 'Tab'], ['Enter', 'Enter'], ['ShiftLeft', 'Shift']]) {
    assert.equal(bindingFrom(key({ code, key: character })), undefined)
  }
  assert.equal(bindingFrom(key({ code: 'F10', key: 'F10', shiftKey: true })), undefined)
})
