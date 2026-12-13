import { releases } from '../src/changelog.ts'

const [current, previous] = releases
const tag = process.argv[2]
if (tag !== `v${current.version}` || !current.changes.length || current.changes.some(line => !line.trim())) {
  throw new Error(`Add changelog entries for ${tag} before publishing.`)
}

const comparison = `https://github.com/ImAsra/MicMash/compare/v${previous.version}...${tag}`
console.log([`## What's changed in ${tag}`, '', ...current.changes.map(line => `- ${line}`), '', `[Full changelog](${comparison})`].join('\n'))
