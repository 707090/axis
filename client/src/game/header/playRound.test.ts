/**
 * Play-round derivation (no WASM). Run:
 *   npx --yes tsx src/game/header/playRound.test.ts
 */
import { playRound } from './playRound'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

assert(playRound(0, 5) === 0, 'empty history is round 0')
assert(playRound(4, 5) === 0, 'fewer actions than powers stays round 0')
assert(playRound(5, 5) === 1, 'one full power-count of actions is round 1')
assert(playRound(11, 5) === 2, 'integer division truncates')
assert(playRound(10, 0) === 0, 'no powers does not divide')

console.log('playRound.test.ts: ok')
