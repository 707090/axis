/**
 * Stack chip grouping (fuel-split aircraft → one map chip). Run:
 *   npx --yes tsx src/game/board/stackChipGroups.test.ts
 */
import type { BoardLayer, UnitStackIds } from '../api/types'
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

function member(stack: UnitStackIds, stackIndex: number): StackChipMember {
  return { stack, stackIndex }
}

function groups(layer: BoardLayer, ...members: StackChipMember[]) {
  return groupStackChips(layer, members)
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
  'non-fuel abilities keep stacks in separate groups',
)

const movedFighter: UnitStackIds = {
  ...fighter(2),
  moved: true,
}
assert(
  stackChipGroupKey('default', fighter(2)) !== stackChipGroupKey('default', movedFighter),
  'moved flag keeps stacks in separate groups',
)

const fuelSplit = groups(
  'default',
  member(fighter(3, 1), 0),
  member(fighter(2, 2), 1),
  member(fighter(1, 2), 2),
  member(infantry(3), 3),
)
assert(fuelSplit.length === 2, `fuel fighters collapse, got ${fuelSplit.length} groups`)
const air = fuelSplit.find((g) => g.unit === 4)!
assert(air.layer === 'default', 'layer lives on the group')
assert(air.members.length === 3, 'three fuel rows share one group')
assert(
  air.members.map((m) => m.stack.abilities?.fuel).join(',') === '1,2,3',
  `expand order is fuel ascending, got ${air.members.map((m) => m.stack.abilities?.fuel).join(',')}`,
)
assert(
  air.members.reduce((sum, m) => sum + m.stack.count, 0) === 5,
  'group count is the sum of member counts',
)
assert(
  !('layer' in air.members[0]!),
  'members do not carry layer',
)
const land = fuelSplit.find((g) => g.unit === 0)!
assert(land.members.length === 1, 'singleton infantry stays a singleton group')

const a = member(fighter(2), 5)
const b = member(fighter(1), 1)
assert(compareStackChipMembers(b, a) < 0, 'lower fuel sorts first')
assert(compareStackChipMembers(a, a) === 0, 'same member compares equal')
assert(stackChipMemberNote(fighter(3)) === 'f3', 'fuel note for expand panel')
assert(stackChipMemberNote(infantry()) === '', 'no note when fuel is absent')

console.log('stackChipGroups.test.ts: ok')
