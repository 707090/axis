/**
 * Live BOARD_* bindings (no WASM). Run:
 *   npx --yes tsx src/game/board/catalog.scale.test.ts
 *
 * Game-chunk modules used to snapshot `BOARD_SPACE_SCALE` at import time (before
 * FeatureBoot calls `ensureGeometry`). Layout must read the live export.
 */
import { BOARD_HEIGHT, BOARD_SPACE_SCALE, BOARD_WIDTH, ensureGeometry } from './catalog'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const snapScale = BOARD_SPACE_SCALE
const snapWidth = BOARD_WIDTH
assert(snapScale === 1, `pre-bake default scale is 1, got ${snapScale}`)
assert(snapWidth === 100, `pre-bake default width is 100, got ${snapWidth}`)

const originalFetch = globalThis.fetch
globalThis.fetch = async () =>
  ({
    ok: true,
    async json() {
      return {
        width: 1234,
        height: 567,
        normalize: { scale: 0.16 },
        labels: [],
        paths: [],
      }
    },
  }) as Response

try {
  await ensureGeometry()
} finally {
  globalThis.fetch = originalFetch
}

assert(snapScale === 1, 'a module-load snapshot stays at the pre-bake default')
assert(BOARD_SPACE_SCALE === 0.16, `live scale after bake, got ${BOARD_SPACE_SCALE}`)
assert(BOARD_WIDTH === 1234, `live width after bake, got ${BOARD_WIDTH}`)
assert(BOARD_HEIGHT === 567, `live height after bake, got ${BOARD_HEIGHT}`)

console.log('catalog.scale.test.ts: ok')
