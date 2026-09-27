/**
 * Draft path helpers (no WASM). Run:
 *   npx --yes tsx src/game/movement/movePath.draft.test.ts
 */
import type { UnitMove, UnitStack } from '../api/types'
import { loadTestGameConfig } from '../board/testGameConfig'
import {
  appendUnloadToMove,
  canSelectStackAfterDraft,
  carrierAfterPath,
  emptyUnitMove,
  pathHasTransportStep,
  pathSeaTip,
  popLastMoveStep,
  truncateMovePathAt,
  moveTravelBudget,
  stackDraftDisplayCount,
  travelHopCount,
} from './movePath'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const gameConfig = loadTestGameConfig()

const transport: UnitStack = {
  power: 0,
  unit: 11,
  count: 1,
  moved: false,
  abilities: { cargo: [] },
}

const infantry: UnitStack = {
  power: 0,
  unit: 0,
  count: 1,
  moved: false,
  abilities: {},
}

let move: UnitMove = emptyUnitMove(10, transport)
assert(pathSeaTip(move) === 10, 'tip at origin')
assert(travelHopCount(move) === 0, 'no hops')

move = {
  ...move,
  path: [
    { kind: 'Travel', territory: 11 },
    { kind: 'Load', territory: 5, cargo: infantry },
    { kind: 'Unload', territory: 7 },
  ],
}
assert(pathSeaTip(move) === 11, 'tip stays at sea after load/unload')
assert(pathHasTransportStep(move), 'has transport steps')
assert(travelHopCount(move) === 1, 'one travel hop')

const afterLoad: UnitMove = {
  origin: 10,
  stack: transport,
  path: [{ kind: 'Load', territory: 5, cargo: infantry }],
}
const loaded = carrierAfterPath(afterLoad)
assert(loaded.abilities.cargo?.length === 1, 'cargo after load')
assert(loaded.abilities.cargo?.[0]?.unit === 0, 'infantry aboard')

const unloaded = carrierAfterPath(appendUnloadToMove(afterLoad, 7))
assert((unloaded.abilities.cargo?.length ?? 0) === 0, 'cargo cleared after unload')

const tank: UnitStack = {
  power: 0,
  unit: 2,
  count: 1,
  moved: false,
  abilities: {},
}
const tankMove: UnitMove = {
  origin: 0,
  stack: tank,
  path: [{ kind: 'Travel', territory: 1 }],
}
const tankAfter = carrierAfterPath(tankMove)
assert(tankAfter.abilities.cargo === undefined, 'non-carrier must not gain cargo')

const popped = popLastMoveStep(move)
assert(popped && popped.path.length === 2, 'pop last step')
assert(popLastMoveStep({ origin: 10, stack: transport, path: [{ kind: 'Travel', territory: 11 }] }) === null, 'pop sole step clears')

const mid = truncateMovePathAt(move, 1)
assert(mid && mid.path.length === 1 && mid.path[0]?.kind === 'Travel', 'truncate keeps prefix')
assert(truncateMovePathAt(move, 0) === null, 'truncate at 0 clears move')
assert(truncateMovePathAt(move, 2) && truncateMovePathAt(move, 2)!.path.length === 2, 'truncate at last index drops final step')
assert(
  truncateMovePathAt(move, move.path.length) === move,
  'truncate past end is a no-op',
)

const budget = moveTravelBudget(gameConfig, move)
assert(budget.used === 1 && budget.max >= budget.used, 'travel budget counts travel hops only')
assert(budget.left === budget.max - budget.used, 'left = max - used')

assert(canSelectStackAfterDraft(tank, 1, 0), 'land leftover selectable')
assert(!canSelectStackAfterDraft(tank, 0, 1), 'fully queued land not selectable')
assert(stackDraftDisplayCount(tank, 0, 1) === 0, 'queued land shows empty')
assert(canSelectStackAfterDraft(transport, 1, 0), 'undrafted transport selectable')
assert(
  canSelectStackAfterDraft(transport, 0, 1),
  'fully queued transport stays selectable for more load/travel/unload',
)
assert(stackDraftDisplayCount(transport, 0, 1) === 1, 'queued transport still shows its count')

console.log('movePath.draft.test.ts: ok')
