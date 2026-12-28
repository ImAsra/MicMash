import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

test('release includes all three targets and fails closed on a missing Windows signature', () => {
  const cwd = mkdtempSync(join(tmpdir(), 'micmash-release-'))
  try {
    const put = (path, data) => writeFileSync(join(cwd, 'bundles', path), data)
    for (const dir of ['windows','x86_64','aarch64','changelog']) mkdirSync(join(cwd, 'bundles', dir), {recursive:true})
    put('changelog/release-notes.md', 'New release')
    for (const arch of ['x86_64','aarch64']) {
      put(arch+'/MicMash.AppImage', 'linux')
      put(arch+'/MicMash.AppImage.sig', arch)
    }
    put('windows/MicMash-Setup-x64.exe', 'windows')
    const run = () => spawnSync(process.platform==='win32'?'python':'python3',[resolve('scripts/update-manifest.py')],{cwd,env:{...process.env,GITHUB_REF_NAME:'v1.2.3',GITHUB_REPOSITORY:'ImAsra/MicMash'}})
    assert.notEqual(run().status,0)
    put('windows/MicMash-Setup-x64.exe.sig','win-sig\n')
    assert.equal(run().status,0)
    const result = JSON.parse(readFileSync(join(cwd,'latest.json')))
    assert.equal(result.notes,'New release')
    assert.equal(result.version,'1.2.3')
    assert.deepEqual(Object.keys(result.platforms).sort(),['linux-aarch64','linux-x86_64','windows-x86_64'])
    assert.deepEqual(result.platforms['windows-x86_64'],{signature:'win-sig',url:'https://github.com/ImAsra/MicMash/releases/download/v1.2.3/MicMash-Setup-x64.exe'})
  } finally { rmSync(cwd, {recursive:true,force:true}) }
})
