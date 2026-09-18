/**
 * Game-over phase helper (no WASM). Run:
 *   npx --yes tsx src/game/turnPhase.test.ts
 */
import { isGameOverPhase } from './turnPhase'
import type { TurnPhase } from './api/types'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const purchase = 'Purchase' as TurnPhase
assert(!isGameOverPhase(purchase), 'live string phase is not game over')

const over = { kind: 'GameOver', victor: 0 } as TurnPhase
assert(isGameOverPhase(over), 'kind-tagged GameOver is concluded')
assert(over.victor === 0, 'narrows to victor')

console.log('turnPhase tests passed')
