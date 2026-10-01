/**
 * List-filter helpers (no WASM). Run:
 *   npx --yes tsx src/game/movement/listFilter.test.ts
 */
import type { UnitMove, UnitStack } from '../api/types'
import { loadTestGameConfig } from '../board/testGameConfig'
import {
  draftPathKey,
  filterDraftEntries,
  groupDraftEntriesByPath,
  listFilterActive,
  listFilterLabel,
  NO_LIST_FILTER,
  travelEdgesInMove,
  type DraftEntry,
} from './listFilter'
import type { DraftSlotKey } from './types'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const gameConfig = loadTestGameConfig()

const tank: UnitStack = {
  power: 1,
  unit: 2,
  count: 3,
  moved: false,
  abilities: {},
}

const moveA: UnitMove = {
  origin: 10,
  stack: tank,
  path: [
    { kind: 'Travel', territory: 11 },
    { kind: 'Travel', territory: 12 },
  ],
}

const moveB: UnitMove = {
  origin: 20,
  stack: tank,
  path: [{ kind: 'Travel', territory: 11 }],
}

const entries: DraftEntry[] = [
  { key: '10:0:12:default' as DraftSlotKey, move: moveA },
  { key: '20:1:11:default' as DraftSlotKey, move: moveB },
]

assert(!listFilterActive(NO_LIST_FILTER), 'none inactive')
assert(listFilterActive({ kind: 'territory', territoryId: 11 }), 'territory active')

const edges = travelEdgesInMove(moveA)
assert(edges.length === 2, 'two travel edges')
assert(edges[0]!.from === 10 && edges[0]!.to === 11, 'first edge')
assert(edges[1]!.from === 11 && edges[1]!.to === 12, 'second edge')

assert(
  filterDraftEntries(entries, { kind: 'territory', territoryId: 11 }).length === 2,
  'both touch 11',
)
assert(
  filterDraftEntries(entries, { kind: 'territory', territoryId: 12 }).length === 1,
  'only A touches 12',
)
assert(
  filterDraftEntries(entries, { kind: 'stack', origin: 10, stackIndex: 0 }).length === 1,
  'stack filter',
)
assert(
  filterDraftEntries(entries, { kind: 'edge', from: 10, to: 11 }).length === 1,
  'edge 10→11',
)
assert(
  filterDraftEntries(entries, { kind: 'edge', from: 11, to: 12 }).length === 1,
  'edge 11→12',
)

assert(listFilterLabel(gameConfig, NO_LIST_FILTER) === 'All moves', 'none label')

const infantry: UnitStack = {
  power: 1,
  unit: 1,
  count: 2,
  moved: false,
  abilities: {},
}

const samePathInfantry: UnitMove = {
  origin: 10,
  stack: infantry,
  path: [
    { kind: 'Travel', territory: 11 },
    { kind: 'Travel', territory: 12 },
  ],
}

const samePathEntries: DraftEntry[] = [
  { key: '10:0:12:default' as DraftSlotKey, move: moveA },
  { key: '10:1:12:default' as DraftSlotKey, move: samePathInfantry },
  { key: '20:1:11:default' as DraftSlotKey, move: moveB },
]

assert(
  draftPathKey(moveA) === draftPathKey(samePathInfantry),
  'same travel path collapses regardless of unit',
)
assert(draftPathKey(moveA) !== draftPathKey(moveB), 'different paths stay separate')

const groups = groupDraftEntriesByPath(samePathEntries)
assert(groups.length === 2, 'two path groups')
assert(groups[0]!.entries.length === 2, 'first path has tank + infantry')
assert(groups[0]!.entries[0]!.key === '10:0:12:default', 'preserves first-seen order')
assert(groups[0]!.entries[1]!.key === '10:1:12:default', 'keeps second chip entry')
assert(groups[1]!.entries.length === 1, 'second path is alone')

const sbrMove: UnitMove = {
  ...moveA,
  destination_layer: 'structure_airspace',
}
assert(draftPathKey(moveA) !== draftPathKey(sbrMove), 'SBR layer is a distinct path')

console.log('listFilter.test.ts: ok')
