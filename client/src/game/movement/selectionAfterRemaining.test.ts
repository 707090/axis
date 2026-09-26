/**
 * selectionAfterRemainingExhausted (no WASM). Run:
 *   npx --yes tsx src/game/movement/selectionAfterRemaining.test.ts
 */
import type { UnitMove, UnitStack } from '../api/types'
import {
  selectionAfterRemainingExhausted,
  type SelectedStack,
} from './moveQueue'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const tank: UnitStack = {
  power: 0,
  unit: 2,
  count: 1,
  moved: false,
  abilities: {},
}

const bomber: UnitStack = {
  power: 0,
  unit: 8,
  count: 1,
  moved: false,
  abilities: { fuel: 6 },
}

const transport: UnitStack = {
  power: 0,
  unit: 11,
  count: 1,
  moved: false,
  abilities: { cargo: [] },
}

const tankMove: UnitMove = {
  origin: 10,
  stack: { ...tank, count: 1 },
  path: [{ kind: 'Travel', territory: 11 }],
}

const bomberMove: UnitMove = {
  origin: 10,
  stack: { ...bomber, count: 1 },
  path: [{ kind: 'Travel', territory: 12 }],
}

const transportMove: UnitMove = {
  origin: 20,
  stack: transport,
  path: [{ kind: 'Travel', territory: 21 }],
}

// Land fully-queued WITH primary → KEEP (dock-row select must not flash-clear)
{
  const selected: SelectedStack = {
    territoryId: 10,
    layer: 'default',
    stackIndex: 0,
    selectedCount: 1,
  }
  const after = selectionAfterRemainingExhausted(selected, { move: tankMove })
  assert(after !== null, 'land fully-queued with primary must KEEP')
  assert(after.selectedCount === 1, 'land keep uses draft count')
}

// Land fully-queued WITHOUT primary → CLEAR
{
  const selected: SelectedStack = {
    territoryId: 10,
    layer: 'default',
    stackIndex: 0,
    selectedCount: 1,
  }
  const after = selectionAfterRemainingExhausted(selected, undefined)
  assert(after === null, 'land fully-queued with no draft must CLEAR')
}

// SBR bomber fully-queued WITH primary → KEEP
{
  const selected: SelectedStack = {
    territoryId: 10,
    layer: 'default',
    stackIndex: 0,
    selectedCount: 1,
  }
  const after = selectionAfterRemainingExhausted(selected, { move: bomberMove })
  assert(after !== null, 'SBR bomber fully-queued with primary must KEEP')
}

// Carrier fully-queued WITH primary → KEEP
{
  const selected: SelectedStack = {
    territoryId: 20,
    layer: 'default',
    stackIndex: 0,
    selectedCount: 1,
  }
  const after = selectionAfterRemainingExhausted(selected, { move: transportMove })
  assert(after !== null, 'carrier fully-queued with primary must KEEP')
}

// Clamp selectedCount to draft count when mismatched
{
  const selected: SelectedStack = {
    territoryId: 10,
    layer: 'default',
    stackIndex: 0,
    selectedCount: 3,
  }
  const after = selectionAfterRemainingExhausted(selected, {
    move: { ...tankMove, stack: { ...tank, count: 2 } },
  })
  assert(after !== null && after.selectedCount === 2, 'clamps selectedCount to draft count')
}

console.log('selectionAfterRemaining.test.ts: ok')
