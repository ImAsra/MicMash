import { test } from 'node:test'
import assert from 'node:assert/strict'
import { filterClips, clipFormat } from '../src/library.ts'

const clips = [
  { path: '/library/bass-drop.MP3', title: 'Bass Drop' },
  { path: '/library/door-chime.wav', title: 'Door Chime' },
]

test('search matches multiple case-insensitive terms', () => {
  assert.deepEqual(filterClips(clips, ' DROP bass '), [clips[0]])
  assert.deepEqual(filterClips(clips, ''), clips)
  assert.deepEqual(filterClips(clips, 'potato'), [])
})

test('clip formats render uppercase', () => {
  assert.equal(clipFormat(clips[0].path), 'MP3')
})
