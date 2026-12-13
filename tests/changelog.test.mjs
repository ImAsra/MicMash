import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { releases } from '../src/changelog.ts'

test('changelog includes the running version and at least two distinct earlier releases', () => {
  const { version } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url)))
  assert.equal(releases[0].version, version)
  assert.ok(releases.length >= 3)
  for (const [index, release] of releases.entries()) {
    assert.match(release.version, /^\d+\.\d+\.\d+$/)
    assert.ok(release.changes.some(change => change.trim()))
    if (index) assert.ok(releases[index - 1].version.localeCompare(release.version, 'en', { numeric: true }) > 0)
  }
})
