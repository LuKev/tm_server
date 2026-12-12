#!/usr/bin/env node
// Repeated windows of normalized source lines are candidates for review.
import { createHash } from 'node:crypto'
import { scan } from './sources.mjs'

const { files, values } = scan(
  '.js,.jsx,.mjs,.ts,.tsx,.rs,.py,.java,.rb,.php,.cs',
  '.git,node_modules,dist,build,coverage,vendor,__pycache__',
  { window: '8', 'min-chars': '120', top: '50' },
)
const [size, minimum, top] = [values.window, values['min-chars'], values.top].map(Number)
if (![size, minimum, top].every(Number.isSafeInteger) || size < 1 || minimum < 0 || top < 0) {
  throw new Error('Use positive window size and non-negative integer limits.')
}

const groups = new Map()
for (const { path, text } of files) {
  const lines = text.split(/\r?\n/).map(line => line.replace(/\/\/.*|#.*|\s+/g, ''))
  for (let i = 0; i + size <= lines.length; i++) {
    const block = lines.slice(i, i + size)
    if (block.includes('')) continue
    const joined = block.join('\n')
    if (joined.length < minimum) continue
    const key = createHash('sha1').update(joined).digest('hex')
    if (!groups.has(key)) groups.set(key, [])
    groups.get(key).push({ path, line: i + 1 })
  }
}

const duplicates = [...groups.values()].filter(hits => hits.length > 1)
duplicates.sort((a, b) => b.length - a.length)
console.log(`Duplicate groups: ${duplicates.length}`)
for (const hits of duplicates.slice(0, top)) {
  console.log(`\nGroup size: ${hits.length}`)
  hits.sort((a, b) => a.path === b.path ? a.line - b.line : a.path < b.path ? -1 : 1)
  for (const { path, line } of hits) console.log(`- ${path}:${line}`)
}
