/**
 * Casualty action helpers (no WASM). Run:
 *   npx --yes tsx src/game/combat/casualties.test.ts
 */
import type { LayeredUnitStacks } from '../api/types'
import {
  applyDecisionOrderKind,
  applyDecisionRetreatDest,
  applyDecisionTerritoryClick,
  buildCasualtyAction,
  buildCasualtyStacks,
  chosenDecisionOrder,
  decisionOrderReady,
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

const dests = [10, 11, 12] as const
assert(
  applyDecisionOrderKind('Press', 10, dests).retreatTerritory === null,
  'press clears retreat dest',
)
assert(
  applyDecisionOrderKind('Retreat', null, dests).retreatTerritory === null,
  'retreat with many dests does not auto-pick',
)
assert(
  applyDecisionOrderKind('Retreat', null, [10]).retreatTerritory === 10,
  'single retreat dest auto-picks',
)
assert(
  applyDecisionOrderKind('Retreat', 11, dests).retreatTerritory === 11,
  'retreat keeps a still-legal dest',
)
assert(
  applyDecisionOrderKind('Retreat', 99, dests).retreatTerritory === null,
  'retreat drops an illegal dest',
)

assert(
  applyDecisionRetreatDest(11, dests)?.orderKind === 'Retreat' &&
    applyDecisionRetreatDest(11, dests)?.retreatTerritory === 11,
  'dest chip arms retreat',
)
assert(applyDecisionRetreatDest(99, dests) === null, 'illegal dest chip is ignored')

assert(
  applyDecisionTerritoryClick(5, 5, dests)?.orderKind === 'Press',
  'battle hex returns to press',
)
assert(
  applyDecisionTerritoryClick(12, 5, dests)?.retreatTerritory === 12,
  'board hex arms retreat dest',
)
assert(applyDecisionTerritoryClick(99, 5, dests) === null, 'unrelated hex is ignored')

assert(decisionOrderReady('Press', null, dests), 'press is always ready')
assert(!decisionOrderReady('Retreat', null, dests), 'retreat without dest is not ready')
assert(decisionOrderReady('Retreat', 10, dests), 'retreat with legal dest is ready')
assert(!decisionOrderReady('Retreat', 99, dests), 'retreat with illegal dest is not ready')

assert(chosenDecisionOrder('Press', 10).kind === 'Press', 'chosen press ignores leftover dest')
const chosenRetreat = chosenDecisionOrder('Retreat', 12)
assert(
  chosenRetreat.kind === 'Retreat' && chosenRetreat.territory === 12,
  'chosen retreat carries dest',
)

console.log('casualties.test.ts: ok')
