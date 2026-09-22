/**
 * Casualty action helpers (no WASM). Run:
 *   npx --yes tsx src/game/combat/casualties.test.ts
 */
import type { LayeredUnitStacks } from '../api/types'
import {
  buildCasualtyAction,
  buildCasualtyStacks,
  eligibleCasualtyCapacity,
  flattenEligibleStacks,
  hitSlotsPerShip,
  maxCountsForEligible,
  pressOrder,
  requiredAssignableCasualties,
  retreatOrder,
  type EligibleCasualtyStack,
} from './casualties'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const stacks: LayeredUnitStacks = {
  default: [{ power: 0, unit: 0, count: 2, abilities: {} }],
}

const bombard = buildCasualtyAction('CombatBombardCasualties', stacks)
assert(bombard?.kind === 'SelectBombardCasualties', 'bombard phase maps to SelectBombardCasualties')
assert(
  bombard?.kind === 'SelectBombardCasualties' &&
    bombard.SelectBombardCasualties.default?.[0]?.count === 2,
  'bombard payload is the assigned stacks',
)

const aaa = buildCasualtyAction('CombatAaaCasualties', stacks)
assert(aaa?.kind === 'SelectAaaCasualties', 'AAA phase maps to SelectAaaCasualties')

const defender = buildCasualtyAction('CombatDefenderCasualties', stacks)
assert(defender?.kind === 'SelectDefenderCasualties', 'defender casualties mapping')

assert(
  buildCasualtyAction('CombatSelectBattle', stacks) === null,
  'non-casualty combat phases do not build a casualty action',
)
assert(buildCasualtyAction('Purchase', stacks) === null, 'purchase is not a casualty action')

const press = buildCasualtyAction('CombatAttackerDecision', {}, pressOrder())
assert(press?.kind === 'AttackerCombatDecision' && press.order.kind === 'Press', 'press order')

const retreat = buildCasualtyAction('CombatAttackerDecision', {}, retreatOrder(12))
assert(
  retreat?.kind === 'AttackerCombatDecision' &&
    retreat.order.kind === 'Retreat' &&
    retreat.order.territory === 12,
  'retreat order carries destination',
)

assert(hitSlotsPerShip({}) === 1, 'ordinary units take 1 hit slot')
assert(hitSlotsPerShip({ sustain_damage: false }) === 2, 'undamaged capital ships take 2')
assert(hitSlotsPerShip({ sustain_damage: true }) === 1, 'damaged capital ships take 1')

const eligible: EligibleCasualtyStack[] = [
  {
    key: 'default:0:0:none',
    layer: 'default',
    power: 0,
    unit: 0,
    shipCount: 3,
    max: 3,
    abilities: {},
  },
  {
    key: 'default:1:8:undamaged',
    layer: 'default',
    power: 1,
    unit: 8,
    shipCount: 1,
    max: 2,
    abilities: { sustain_damage: false },
  },
]
assert(eligibleCasualtyCapacity(eligible) === 5, 'capacity sums hit slots')
assert(requiredAssignableCasualties(7, eligible) === 5, 'overkill caps at capacity')
assert(requiredAssignableCasualties(2, eligible) === 2, 'under-budget assigns all hits')

const maxed = maxCountsForEligible(eligible)
assert(maxed['default:0:0:none'] === 3 && maxed['default:1:8:undamaged'] === 2, 'max counts')

const destroyFirst = buildCasualtyStacks(eligible, {
  'default:1:8:undamaged': 2,
})
assert(
  destroyFirst.default?.length === 1 &&
    destroyFirst.default[0]?.count === 1 &&
    destroyFirst.default[0]?.abilities?.sustain_damage === true,
  '2 hits on undamaged capital ship encode as destroy',
)

const damageOnly = buildCasualtyStacks(eligible, {
  'default:1:8:undamaged': 1,
})
assert(
  damageOnly.default?.length === 1 &&
    damageOnly.default[0]?.count === 1 &&
    damageOnly.default[0]?.abilities?.sustain_damage === false,
  '1 hit on undamaged capital ship encodes as damage',
)

const mixed = flattenEligibleStacks({
  default: [
    { power: 0, unit: 6, count: 1, abilities: {} },
    { power: 0, unit: 3, count: 1, abilities: {} },
    { power: 0, unit: 4, count: 1, abilities: {} },
    { power: 0, unit: 0, count: 2, abilities: {} },
    { power: 0, unit: 7, count: 1, abilities: {} },
  ],
})
assert(
  mixed.map((row) => row.unit).join(',') === '0,3,4,7,6',
  `casualty chips follow purchase order, got ${mixed.map((row) => row.unit).join(',')}`,
)

console.log('casualties.test.ts: ok')
