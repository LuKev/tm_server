#!/usr/bin/env node
// A named export is a candidate if its identifier occurs only in its own file.
import { scan } from './sources.mjs'

const { files } = scan('.js,.jsx,.ts,.tsx', '.git,node_modules,dist,build,coverage')
const declarations = []
const usage = new Map()
for (const { path, text } of files) {
  for (const token of text.match(/\b[A-Za-z_]\w*\b/g) ?? []) {
    if (!usage.has(token)) usage.set(token, new Set())
    usage.get(token).add(path)
  }
  text.split(/\r?\n/).forEach((line, index) => {
    const name = line.match(/\bexport\s+(?:const|let|var|function|class|type|interface|enum)\s+([A-Za-z_]\w*)/)?.[1]
    const list = line.match(/\bexport\s*\{\s*([^}]+)\s*\}/)?.[1]
    const symbols = list?.split(',').map(s => s.trim().split(/\s+as\s+/).at(-1)) ?? []
    if (name && name !== 'default') symbols.push(name)
    for (const symbol of symbols) {
      if (/^[A-Za-z_]\w*$/.test(symbol)) declarations.push({ path, line: index + 1, symbol })
    }
  })
}

const unused = declarations.filter(({ symbol }) => usage.get(symbol).size === 1)
unused.sort((a, b) => a.path === b.path
  ? a.line - b.line || a.symbol.localeCompare(b.symbol)
  : a.path < b.path ? -1 : 1)
console.log(`Export declarations: ${declarations.length}`)
console.log(`Candidate unused exports: ${unused.length}`)
for (const { path, line, symbol } of unused) console.log(`- ${path}:${line} export ${symbol}`)
