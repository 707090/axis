/**
 * Remote draft overlay helpers (no WASM). Run:
 *   npx --yes tsx src/game/movement/draftOverlay.test.ts
 */
import type { GameState, UnitMove, UnitStack } from '../api/types'
import {
  clampLoadCandidatesToDraftPool,
  draftEntriesFromMoves,
  draftedByStackFromMoves,
  isMoveDraftAction,
  movesFromPhaseAction,
  undraftedCountForIdentity,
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

const transport: UnitStack = {
  power: 0,
  unit: 2,
  count: 1,
  moved: false,
  abilities: { cargo: [] },
}

const state = {
  board: {
    default: {
      '10': [infantry, tank],
      '20': [transport],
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

const entries = draftEntriesFromMoves([twoInfantry])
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
  movesFromPhaseAction({ kind: 'Move', moves: [twoInfantry] }).length === 1,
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
const moves = movesFromPhaseAction(combatWithSbr)
assert(moves[0]?.destination_layer !== 'structure_airspace', 'first assault')
assert(moves[1]?.destination_layer === 'structure_airspace', 'second sbr')
assert(
  draftedByStackFromMoves(state, moves).get('10:0') === 2,
  'SBR+assault count both layers',
)

const sbrEntries = draftEntriesFromMoves(moves)
assert(sbrEntries[1]?.key.endsWith(':structure_airspace'), 'SBR entry key suffix')
assert(sbrEntries[0]?.key.endsWith(':default'), 'assault entry key suffix')

// Load cargo claims the same land pool as origin peels.
const loadTwo: UnitMove = {
  origin: 20,
  stack: transport,
  path: [{ kind: 'Load', territory: 10, cargo: { ...infantry, count: 2 } }],
}
const afterLoad = draftedByStackFromMoves(state, [loadTwo])
assert(afterLoad.get('10:0') === 2, 'load claims two infantry from land')
assert(afterLoad.get('20:0') === 1, 'carrier itself is still an origin draft claim')

const landThenLoad = draftedByStackFromMoves(state, [twoInfantry, loadTwo])
assert(landThenLoad.get('10:0') === 3, 'land move + load share the infantry pool')
assert(
  undraftedCountForIdentity(state, 10, infantry, landThenLoad) === 0,
  'no infantry left after 2 moved + 2 loaded (capped at 3)',
)

const allMoved: UnitMove = {
  origin: 10,
  stack: { ...infantry, count: 3 },
  path: [{ kind: 'Travel', territory: 11 }],
}
const afterAllMoved = draftedByStackFromMoves(state, [allMoved])
const engineCandidates = [{ ...infantry, count: 2 }]
const clamped = clampLoadCandidatesToDraftPool(state, 10, engineCandidates, afterAllMoved)
assert(clamped.length === 0, 'load menu empty when all infantry are pending land moves')

const oneMoved = draftedByStackFromMoves(state, [twoInfantry])
const clampedPartial = clampLoadCandidatesToDraftPool(state, 10, engineCandidates, oneMoved)
assert(clampedPartial.length === 1, 'one load candidate remains')
assert(clampedPartial[0]?.count === 1, 'load max is undrafted leftover (3-2=1)')

console.log('draftOverlay.test.ts: ok')
