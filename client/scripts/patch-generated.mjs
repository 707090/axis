import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const generated = join(root, 'src/api/generated')

function walk(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) {
      walk(path)
      continue
    }
    if (!entry.name.endsWith('.ts')) continue
    const source = readFileSync(path, 'utf8')
    if (source.startsWith('// @ts-nocheck')) continue
    writeFileSync(path, `// @ts-nocheck\n${source}`)
  }
}

walk(generated)
