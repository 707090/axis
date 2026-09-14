/**
 * Catalog trait helpers (no WASM). Run:
 *   npx --yes tsx src/game/board/catalog.traits.test.ts
 */
import { describeTerritory, hasTrait } from './catalog'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

assert(hasTrait(90, 'VictoryCity'), 'Eastern United States is a victory city')
assert(hasTrait(101, 'VictoryCity'), 'Germany is a victory city')
assert(hasTrait(96, 'VictoryCity'), 'France is a victory city')
assert(!hasTrait(81, 'VictoryCity'), 'Caucasus is not tagged VictoryCity')
assert(!hasTrait(0, 'VictoryCity'), 'Sea Zone 1 is not a victory city')

const easternUs = describeTerritory(90)
assert(easternUs.traits.includes('VictoryCity'), 'Eastern US describeTerritory includes VictoryCity')
assert(easternUs.traits.includes('Capital'), 'Eastern US describeTerritory includes Capital')

console.log('catalog.traits.test.ts: ok')
