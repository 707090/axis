/**
 * Bake path math: multi-subpath normalize + exact bbox.
 *   node ./scripts/bake-territory-outlines.test.mjs
 */
import { normalizePathD, pathBBox, splitSubpaths } from './bake-territory-outlines.mjs'

function assert(cond, msg) {
  if (!cond) throw new Error(msg)
}

const compound = 'M 0 0 L 10 0 L 10 10 Z M 20 20 L 30 20 L 30 30 Z'
const parts = splitSubpaths(compound)
assert(parts.length === 2, `expected 2 subpaths, got ${parts.length}`)
assert(parts[0].endsWith('Z'), 'first subpath closed')
assert(parts[1].endsWith('Z'), 'second subpath closed')

const normalized = normalizePathD(compound, 0, 0, 2)
assert(
  normalized === 'M 0.00 0.00 L 20.00 0.00 L 20.00 20.00 Z M 40.00 40.00 L 60.00 40.00 L 60.00 60.00 Z',
  `unexpected normalize: ${normalized}`,
)

const bbox = pathBBox(normalized)
assert(
  bbox[0] === 0 && bbox[1] === 0 && bbox[2] === 60 && bbox[3] === 60,
  `unexpected bbox: ${bbox}`,
)

const cubic = 'M 0 0 C 0 10, 10 10, 10 0 Z'
const cubicBox = pathBBox(cubic)
assert(
  cubicBox[0] === 0 && cubicBox[1] === 0 && cubicBox[2] === 10 && cubicBox[3] === 10,
  `cubic bbox should include controls: ${cubicBox}`,
)

console.log('bake-territory-outlines.test.mjs: ok')
