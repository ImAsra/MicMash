import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { releases } from '../src/changelog.ts'

test('Windows, Linux, npm, Rust and release notes share one version', () => {
  const read = path => readFileSync(new URL('../' + path, import.meta.url), 'utf8')
  const json = path => JSON.parse(read(path))
  const version = json('package.json').version
  const lock = json('package-lock.json')
  assert.equal(lock.version,version)
  assert.equal(lock.packages[''].version,version)
  assert.equal(json('src-tauri/tauri.conf.json').version,version)
  assert.equal(json('src-tauri/tauri.windows.conf.json').version ?? version,version)
  for(const file of ['Cargo.toml','Cargo.lock'])
    assert.equal(read('src-tauri/'+file).match(/name = "linux-soundboard"\s+version = "([^"]+)"/)?.[1],version)
  assert.equal(releases[0].version,version)
  assert.ok(releases.length >= 3 && releases[0].changes.length)
})
