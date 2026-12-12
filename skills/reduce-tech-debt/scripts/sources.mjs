import { readdirSync, readFileSync } from 'node:fs'
import { extname, join, resolve } from 'node:path'
import { parseArgs } from 'node:util'

export function scan(extensions, excluded, defaults = {}) {
  const options = { help: { type: 'boolean', short: 'h' } }
  for (const [name, value] of Object.entries({
    root: '.', extensions, 'exclude-dirs': excluded, ...defaults,
  })) {
    options[name] = { type: 'string', default: value }
  }
  const { values } = parseArgs({ options })
  if (values.help) {
    for (const [name, value] of Object.entries(values)) {
      if (name !== 'help') console.log(`--${name} (default: ${value})`)
    }
    process.exit(0)
  }
  const split = value => new Set(value.split(',').map(s => s.trim()).filter(Boolean))
  const include = split(values.extensions)
  const exclude = split(values['exclude-dirs'])
  const root = resolve(values.root)

  function* files(dir = '') {
    const entries = readdirSync(join(root, dir), { withFileTypes: true })
    for (const entry of entries) {
      const path = join(dir, entry.name)
      if (entry.isDirectory()) {
        if (!exclude.has(entry.name)) yield* files(path)
      } else if (entry.isFile() && include.has(extname(path).toLowerCase())) {
        yield { path, text: readFileSync(join(root, path), 'utf8') }
      }
    }
  }
  console.log(`Scanned root: ${root}`)
  return { files: files(), values }
}
