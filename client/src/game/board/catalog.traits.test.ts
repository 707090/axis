/**
 * Catalog trait helpers (no WASM). Run:
 *   npx --yes tsx src/game/board/catalog.traits.test.ts
 */
import { loadTestGameConfig } from './testGameConfig'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const gameConfig = loadTestGameConfig()

assert(gameConfig.hasTrait(90, 'VictoryCity'), 'Eastern United States is a victory city')
assert(gameConfig.hasTrait(101, 'VictoryCity'), 'Germany is a victory city')
assert(gameConfig.hasTrait(96, 'VictoryCity'), 'France is a victory city')
assert(!gameConfig.hasTrait(81, 'VictoryCity'), 'Caucasus is not tagged VictoryCity')
assert(!gameConfig.hasTrait(0, 'VictoryCity'), 'Sea Zone 1 is not a victory city')

const easternUs = gameConfig.describeTerritory(90)
assert(easternUs.traits.includes('VictoryCity'), 'Eastern US describeTerritory includes VictoryCity')
assert(easternUs.traits.includes('Capital'), 'Eastern US describeTerritory includes Capital')

console.log('catalog.traits.test.ts: ok')
