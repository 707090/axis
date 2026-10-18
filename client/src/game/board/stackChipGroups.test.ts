/**
 * Stack chip grouping (fuel-split aircraft → one map chip). Run:
 *   npx --yes tsx src/game/board/stackChipGroups.test.ts
 */
import type { BoardLayer, UnitStackIds } from '../api/types'
import {
  fuelSplitGroupKey,
  groupIdenticalExceptFuel,
  groupStackChips,
  type StackChipMember,
} from './stackChipGroups'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

function fighter(fuel: number, count = 1, power = 1): UnitStackIds {
  return {
    power,
    unit: 4,
    count,
    moved: false,
    abilities: { fuel },
  }
}

function infantry(count = 1, power = 0): UnitStackIds {
  return {
    power,
    unit: 0,
    count,
    moved: false,
    abilities: {},
  }
}

function member(
  stack: UnitStackIds,
  stackIndex: number,
  layer: BoardLayer = 'default',
): StackChipMember {
  return { layer, stackIndex, stack }
}

assert(
  fuelSplitGroupKey('default', fighter(3)) === fuelSplitGroupKey('default', fighter(1)),
  'fuel does not split the group key',
)
assert(
  fuelSplitGroupKey('default', fighter(3)) !== fuelSplitGroupKey('beaches', fighter(3)),
  'layer splits the group key',
)
assert(
  fuelSplitGroupKey('default', fighter(3, 1, 1)) !== fuelSplitGroupKey('default', fighter(3, 1, 2)),
  'power splits the group key',
)

const damaged: UnitStackIds = {
  power: 0,
  unit: 8,
  count: 1,
  moved: false,
  abilities: { sustain_damage: true },
}
const undamaged: UnitStackIds = {
  power: 0,
  unit: 8,
  count: 1,
  moved: false,
  abilities: {},
}
assert(
  fuelSplitGroupKey('default', damaged) !== fuelSplitGroupKey('default', undamaged),
  'non-fuel abilities keep stacks in separate groups',
)

const movedFighter: UnitStackIds = {
  ...fighter(2),
  moved: true,
}
assert(
  fuelSplitGroupKey('default', fighter(2)) !== fuelSplitGroupKey('default', movedFighter),
  'moved flag keeps stacks in separate groups',
)

const fuelSplit = groupStackChips([
  member(fighter(3, 1), 0),
  member(fighter(2, 2), 1),
  member(fighter(1, 2), 2),
  member(infantry(3), 3),
])
assert(fuelSplit.length === 2, `fuel fighters collapse, got ${fuelSplit.length} groups`)
const air = fuelSplit.find((g) => g.face.kind === 'unit' && g.face.unit === 4)!
assert(air.face.kind === 'unit', 'fuel policy uses unit face')
assert(air.face.power === 1, 'face carries shared power')
assert(air.members.length === 3, 'three fuel rows share one group')
assert(
  air.members.every((m) => m.layer === 'default'),
  'members carry layer',
)
assert(
  air.members.map((m) => m.stack.abilities?.fuel).join(',') === '1,2,3',
  `expand order is fuel ascending, got ${air.members.map((m) => m.stack.abilities?.fuel).join(',')}`,
)
assert(
  air.members.reduce((sum, m) => sum + m.stack.count, 0) === 5,
  'group count is the sum of member counts',
)
const land = fuelSplit.find((g) => g.face.kind === 'unit' && g.face.unit === 0)!
assert(land.members.length === 1, 'singleton infantry stays a singleton group')

const viaPolicy = groupIdenticalExceptFuel([
  member(fighter(3), 0),
  member(fighter(1), 1),
])
assert(viaPolicy.length === 1 && viaPolicy[0]!.members.length === 2, 'fuel policy export merges')

const crossLayer = groupStackChips([
  member(fighter(2), 0, 'default'),
  member(fighter(1), 0, 'beaches'),
])
assert(crossLayer.length === 2, 'same unit on different layers does not merge')

console.log('stackChipGroups.test.ts: ok')
