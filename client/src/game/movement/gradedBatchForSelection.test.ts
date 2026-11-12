/**
 * gradedBatchForSelection (no WASM). Run:
 *   npx --yes tsx src/game/movement/gradedBatchForSelection.test.ts
 */
import type { GameState, UnitMove, UnitStack } from '../api/types'
import {
  draftSlotKey,
  gradedBatchForSelection,
  type SelectedStack,
} from './moveQueue'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const fighter: UnitStack = {
  power: 2,
  unit: 4,
  count: 2,
  moved: false,
  abilities: { fuel: 4 },
}

const UK = 150
const SZ7 = 6
const stackIndex = 0

const state = {
  board: {
    default: {
      [String(UK)]: [fighter],
    },
  },
} as unknown as GameState

const peelToSz7: UnitMove = {
  origin: UK,
  stack: { ...fighter, count: 1 },
  path: [{ kind: 'Travel', territory: SZ7 }],
}

const action = {
  kind: 'CombatMove' as const,
  moves: [peelToSz7],
  disengaged_territories: [],
}

const slots = {
  [draftSlotKey(UK, stackIndex, SZ7, 'default')]: 0,
}

// Remaining fighter selected after a 1-of-2 peel: seed a fresh origin peel, not the tip.
{
  const selected: SelectedStack = {
    territoryId: UK,
    layer: 'default',
    stackIndex,
    selectedCount: 1,
  }
  const batch = gradedBatchForSelection(state, action, slots, selected, 'default')
  assert(batch.moves.length === 1, 'no other-stack siblings')
  assert(batch.selectedIndex === 0, 'selected is sole seed')
  const seed = batch.moves[0]!
  assert(seed.path.length === 0, 'remaining peel seeds empty path from origin')
  assert(seed.origin === UK, 'seed origin is UK')
  assert(seed.stack.count === 1, 'seed count matches remaining peel')
}

// All units drafted: grade extensions of the primary tip.
{
  const allDrafted: UnitMove = {
    origin: UK,
    stack: { ...fighter, count: 2 },
    path: [{ kind: 'Travel', territory: SZ7 }],
  }
  const fullAction = {
    kind: 'CombatMove' as const,
    moves: [allDrafted],
    disengaged_territories: [],
  }
  const fullSlots = {
    [draftSlotKey(UK, stackIndex, SZ7, 'default')]: 0,
  }
  const selected: SelectedStack = {
    territoryId: UK,
    layer: 'default',
    stackIndex,
    selectedCount: 2,
  }
  const batch = gradedBatchForSelection(state, fullAction, fullSlots, selected, 'default')
  assert(batch.moves.length === 1, 'tip-extension batch has one move')
  const seed = batch.moves[0]!
  assert(seed.path.length === 1, 'exhausted remaining uses primary tip path')
  assert(seed.path[0]?.kind === 'Travel' && seed.path[0].territory === SZ7, 'tip at SZ7')
  assert(seed.stack.count === 2, 'tip seed keeps drafted count')
}

// Peel count clamps to selectedCount when remaining is larger.
{
  const emptyAction = {
    kind: 'CombatMove' as const,
    moves: [] as UnitMove[],
    disengaged_territories: [],
  }
  const selected: SelectedStack = {
    territoryId: UK,
    layer: 'default',
    stackIndex,
    selectedCount: 1,
  }
  const batch = gradedBatchForSelection(state, emptyAction, {}, selected, 'default')
  assert(batch.moves[0]?.stack.count === 1, 'peel uses selectedCount when pool is full')
  assert(batch.moves[0]?.path.length === 0, 'fresh selection has empty path')
}

console.log('gradedBatchForSelection.test.ts: ok')
