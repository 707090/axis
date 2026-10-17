/**
 * Stack chip grouping (fuel-split aircraft → one map chip). Run:
 *   npx --yes tsx src/game/board/stackChipGroups.test.ts
 */
import type { UnitStackIds } from '../api/types'
import {
  compareStackChipMembers,
  groupStackChips,
  stackChipGroupKey,
  stackChipMemberNote,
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
  layer: StackChipMember['layer'] = 'default',
): StackChipMember {
  return { stack, layer, stackIndex }
}

assert(
  stackChipGroupKey('default', fighter(3)) === stackChipGroupKey('default', fighter(1)),
  'fuel does not split the group key',
)
assert(
  stackChipGroupKey('default', fighter(3)) !== stackChipGroupKey('beaches', fighter(3)),
  'layer splits the group key',
)
assert(
  stackChipGroupKey('default', fighter(3, 1, 1)) !== stackChipGroupKey('default', fighter(3, 1, 2)),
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
  stackChipGroupKey('default', damaged) !== stackChipGroupKey('default', undamaged),
  'damage marker keeps damaged ships in their own group',
)

const fuelSplit = groupStackChips([
  member(fighter(3, 1), 0),
  member(fighter(2, 2), 1),
  member(fighter(1, 2), 2),
  member(infantry(3), 3),
])
assert(fuelSplit.length === 2, `fuel fighters collapse, got ${fuelSplit.length} groups`)
const air = fuelSplit.find((g) => g.unit === 4)!
assert(air.members.length === 3, 'three fuel rows share one group')
assert(
  air.members.map((m) => m.stack.abilities?.fuel).join(',') === '1,2,3',
  `popover order is fuel ascending, got ${air.members.map((m) => m.stack.abilities?.fuel).join(',')}`,
)
assert(
  air.members.reduce((sum, m) => sum + m.stack.count, 0) === 5,
  'group count is the sum of member counts',
)
const land = fuelSplit.find((g) => g.unit === 0)!
assert(land.members.length === 1, 'singleton infantry stays a singleton group')

const a = member(fighter(2), 5)
const b = member(fighter(1), 1)
assert(compareStackChipMembers(b, a) < 0, 'lower fuel sorts first')
assert(compareStackChipMembers(a, a) === 0, 'same member compares equal')
assert(stackChipMemberNote(fighter(3)) === 'f3', 'fuel note for expand panel')
assert(stackChipMemberNote(infantry()) === '', 'no note when abilities are empty')

console.log('stackChipGroups.test.ts: ok')
