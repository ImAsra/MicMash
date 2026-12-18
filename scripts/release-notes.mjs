import { existsSync, readFileSync } from 'node:fs'
import { releases } from '../src/changelog.ts'

const [current, previous] = releases
const tag = process.argv[2]
if (tag !== `v${current.version}` || !current.changes.length || current.changes.some(line => !line.trim())) {
  throw new Error(`Add changelog entries for ${tag} before publishing.`)
}

const comparison = `https://github.com/ImAsra/MicMash/compare/v${previous.version}...${tag}`
const file = new URL(`../docs/releases/${tag}.md`, import.meta.url)
const notes = existsSync(file) ? readFileSync(file, 'utf8').trim() : current.changes.map(line => `- ${line}`).join('\n')
console.log([`## What's changed in ${tag}`, '', notes, '', `[Full changelog](${comparison})`].join('\n'))
