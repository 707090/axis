/**
 * Remote draft overlay helpers (no WASM). Run:
 *   npx --yes tsx src/game/movement/draftOverlay.test.ts
 */
import type { GameState, UnitMove, UnitStack } from '../api/types'
import {
  draftEntriesFromMoves,
  draftedByStackFromMoves,
  isMoveDraftAction,
  movesFromPhaseAction,
  trailMovesFromPhaseAction,
} from './draftOverlay'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const infantry: UnitStack = {
  power: 0,
  unit: 0,
  count: 3,
  moved: false,
  abilities: {},
}

const tank: UnitStack = {
  power: 0,
  unit: 1,
  count: 1,
  moved: false,
  abilities: {},
}

const state = {
  board: {
    default: {
      '10': [infantry, tank],
    },
    beaches: {},
    structure_airspace: {},
    retreated: {},
  },
} as unknown as GameState

const twoInfantry: UnitMove = {
  origin: 10,
  stack: { ...infantry, count: 2 },
  path: [{ kind: 'Travel', territory: 11 }],
}

const tankMove: UnitMove = {
  origin: 10,
  stack: tank,
  path: [{ kind: 'Travel', territory: 12 }],
}

const drafted = draftedByStackFromMoves(state, [twoInfantry, tankMove])
assert(drafted.get('10:0') === 2, 'peel two infantry from first stack')
assert(drafted.get('10:1') === 1, 'queue the tank stack')

const unmatched = draftedByStackFromMoves(state, [
  {
    origin: 10,
    stack: { power: 1, unit: 0, count: 1, moved: false, abilities: {} },
    path: [{ kind: 'Travel', territory: 11 }],
  },
])
assert(unmatched.size === 0, 'foreign stack does not match origin chips')

const entries = draftEntriesFromMoves([{ move: twoInfantry }])
assert(entries.length === 1, 'one draft entry')
assert(entries[0]?.move.origin === 10, 'entry keeps origin')
assert(entries[0]?.key.endsWith(':default'), 'default destination layer key')

assert(
  isMoveDraftAction({
    kind: 'CombatMove',
    moves: [],
    disengaged_territories: [],
  }),
  'combat move',
)
assert(
  !isMoveDraftAction({ kind: 'Purchase', orders: { units: [], structures: [], repairs: {} } }),
  'purchase is not a move draft',
)
assert(
  movesFromPhaseAction({ kind: 'NoncombatMove', moves: [twoInfantry] }).length === 1,
  'noncombat moves',
)
assert(
  movesFromPhaseAction({ kind: 'Purchase', orders: { units: [], structures: [], repairs: {} } }).length === 0,
  'non-move has no moves',
)

const combatWithSbr = {
  kind: 'CombatMove' as const,
  moves: [twoInfantry, { ...tankMove, destination_layer: 'structure_airspace' as const }],
  disengaged_territories: [] as number[],
}
assert(movesFromPhaseAction(combatWithSbr).length === 2, 'includes SBR moves')
const trails = trailMovesFromPhaseAction(combatWithSbr)
assert(trails.length === 2, 'two trail moves')
assert(trails[0]?.move.destination_layer !== 'structure_airspace', 'first assault')
assert(trails[1]?.move.destination_layer === 'structure_airspace', 'second sbr')
assert(
  draftedByStackFromMoves(state, movesFromPhaseAction(combatWithSbr)).get('10:0') === 2,
  'SBR+assault count both layers',
)

const sbrEntries = draftEntriesFromMoves(trails)
assert(sbrEntries[1]?.key.endsWith(':structure_airspace'), 'SBR entry key suffix')
assert(sbrEntries[0]?.key.endsWith(':default'), 'assault entry key suffix')

console.log('draftOverlay.test.ts: ok')
