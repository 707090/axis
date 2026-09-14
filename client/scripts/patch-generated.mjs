import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const trees = [join(root, 'src/game/api/generated'), join(root, 'src/lobby/api/generated')]

function walk(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) {
      walk(path)
      continue
    }
    if (!entry.name.endsWith('.ts')) continue
    let source = readFileSync(path, 'utf8')
    // openapi-ts maps LayeredUnitStacks propertyNames enum to `string` values; fix to UnitStacks.
    source = source.replace(
      /export type LayeredUnitStacks = \{\n    \[key in BoardLayer\]\?: string;\n\};/,
      'export type LayeredUnitStacks = {\n    [key in BoardLayer]?: UnitStacks;\n};',
    )
    if (!source.startsWith('// @ts-nocheck')) {
      source = `// @ts-nocheck\n${source}`
    }
    writeFileSync(path, source)
  }
}

for (const generated of trees) {
  if (existsSync(generated)) walk(generated)
}
