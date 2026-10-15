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
  casualtyStacksFromAction,
  countsFromCasualtyStacks,
  decisionFromAction,
  chosenDecisionOrder,
  combatStackIdentityKey,
  decisionOrderReady,
  eligibleCasualtyCapacity,
  eligibleCasualtyStacks,
  flattenEligibleStacks,
  hitSlotsPerShip,
  lastCasualtyBlockedTooltip,
  maxCountsForEligible,
  nonLastCasualtyFullyAssigned,
  pressOrder,
  requiredAssignableCasualties,
  RETREAT_IN_PLACE,
  retreatOrder,
  sanitizeLastCasualtyCounts,
  type EligibleCasualtyStack,
} from './casualties'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const stacks: LayeredUnitStacks = {
  default: [{ power: 0, unit: 0, count: 2, abilities: {} }],
}

const bombard = buildCasualtyAction({ kind: 'Combat', step: { kind: 'BombardCasualties' } }, stacks)
assert(bombard?.kind === 'SelectStacks', 'bombard phase maps to SelectStacks')
assert(
  bombard?.kind === 'SelectStacks' && bombard.SelectStacks.default?.[0]?.count === 2,
  'bombard payload is the assigned stacks',
)

const aaa = buildCasualtyAction({ kind: 'Combat', step: { kind: 'AaaCasualties' } }, stacks)
assert(aaa?.kind === 'SelectStacks', 'AAA phase maps to SelectStacks')

const defender = buildCasualtyAction(
  { kind: 'Combat', step: { kind: 'Casualties', battleside: 'Defender', firststrike: false } },
  stacks,
)
assert(defender?.kind === 'SelectStacks', 'defender casualties mapping')

assert(
  buildCasualtyAction({ kind: 'CombatSelectBattle' }, stacks) === null,
  'non-casualty combat phases do not build a casualty action',
)
assert(buildCasualtyAction({ kind: 'Purchase' }, stacks) === null, 'purchase is not a casualty action')

const press = buildCasualtyAction({ kind: 'Combat', step: { kind: 'AttackerDecision' } }, {}, pressOrder())
assert(press?.kind === 'AttackerCombatDecision' && press.order.kind === 'Press', 'press order')

const retreat = buildCasualtyAction({ kind: 'Combat', step: { kind: 'AttackerDecision' } }, {}, retreatOrder(12))
assert(
  retreat?.kind === 'AttackerCombatDecision' &&
    retreat.order.kind === 'Retreat' &&
    retreat.order.territory === 12,
  'retreat order carries destination',
)

const retreatInPlace = buildCasualtyAction(
  { kind: 'Combat', step: { kind: 'AttackerDecision' } },
  {},
  retreatOrder(RETREAT_IN_PLACE),
)
assert(
  retreatInPlace?.kind === 'AttackerCombatDecision' &&
    retreatInPlace.order.kind === 'Retreat' &&
    retreatInPlace.order.territory === null,
  'in-place retreat maps to wire territory null',
)

assert(hitSlotsPerShip({}) === 1, 'ordinary units take 1 hit slot')
assert(hitSlotsPerShip({ sustain_damage: false }) === 2, 'undamaged capital ships take 2')
assert(hitSlotsPerShip({ sustain_damage: true }) === 1, 'damaged capital ships take 1')

const infantryKey = combatStackIdentityKey('default', 0, 0, {})
const bbKey = combatStackIdentityKey('default', 1, 10, { sustain_damage: false })
const eligible: EligibleCasualtyStack[] = [
  {
    key: infantryKey,
    layer: 'default',
    power: 0,
    unit: 0,
    shipCount: 3,
    max: 3,
    abilities: {},
  },
  {
    key: bbKey,
    layer: 'default',
    power: 1,
    unit: 10,
    shipCount: 1,
    max: 2,
    abilities: { sustain_damage: false },
  },
]
assert(eligibleCasualtyCapacity(eligible) === 5, 'capacity sums hit slots')
assert(requiredAssignableCasualties(7, eligible) === 5, 'overkill caps at capacity')
assert(requiredAssignableCasualties(2, eligible) === 2, 'under-budget assigns all hits')

const maxed = maxCountsForEligible(eligible)
assert(maxed[infantryKey] === 3 && maxed[bbKey] === 2, 'max counts')

const destroyFirst = buildCasualtyStacks(eligible, {
  [bbKey]: 2,
})
assert(
  destroyFirst.default?.length === 1 &&
    destroyFirst.default[0]?.count === 1 &&
    destroyFirst.default[0]?.abilities?.sustain_damage === true,
  '2 hits on undamaged capital ship encode as destroy',
)
assert(countsFromCasualtyStacks(eligible, destroyFirst)[bbKey] === 2, 'hydrate destroy hits')

const damageOnly = buildCasualtyStacks(eligible, {
  [bbKey]: 1,
})
assert(
  damageOnly.default?.length === 1 &&
    damageOnly.default[0]?.count === 1 &&
    damageOnly.default[0]?.abilities?.sustain_damage === false,
  '1 hit on undamaged capital ship encodes as damage',
)
assert(countsFromCasualtyStacks(eligible, damageOnly)[bbKey] === 1, 'hydrate damage hits')

const retreatWire = buildCasualtyAction({ kind: 'Combat', step: { kind: 'AttackerDecision' } }, {}, retreatOrder(12))
assert(retreatWire !== null, 'retreat decision action')
assert(
  retreatWire !== null &&
    decisionFromAction(retreatWire)?.orderKind === 'Retreat' &&
    decisionFromAction(retreatWire)?.retreatTerritory === 12,
  'hydrate retreat decision',
)
const bombardWire = buildCasualtyAction({ kind: 'Combat', step: { kind: 'BombardCasualties' } }, destroyFirst)
assert(
  bombardWire !== null && casualtyStacksFromAction(bombardWire) === destroyFirst,
  'casualtyStacksFromAction bombard',
)

const mixed = flattenEligibleStacks({
  default: [
    { power: 0, unit: 11, count: 1, abilities: {} },
    { power: 0, unit: 3, count: 1, abilities: {} },
    { power: 0, unit: 4, count: 1, abilities: {} },
    { power: 0, unit: 0, count: 2, abilities: {} },
    { power: 0, unit: 6, count: 1, abilities: {} },
  ],
})
assert(
  mixed.map((row) => row.unit).join(',') === '0,3,4,6,11',
  `casualty chips follow catalog id order, got ${mixed.map((row) => row.unit).join(',')}`,
)

// West Russia dump regression: fuel-split fighters must not collapse into one chip.
const fuelSplit = flattenEligibleStacks({
  default: [
    { power: 1, unit: 4, count: 1, abilities: { fuel: 3 } },
    { power: 1, unit: 4, count: 2, abilities: { fuel: 2 } },
    { power: 1, unit: 4, count: 2, abilities: { fuel: 1 } },
  ],
})
assert(fuelSplit.length === 3, `fuel-split fighters stay separate rows, got ${fuelSplit.length}`)
assert(
  fuelSplit.map((row) => row.abilities.fuel).join(',') === '1,2,3',
  `fuel rows sort ascending, got ${fuelSplit.map((row) => row.abilities.fuel).join(',')}`,
)
assert(
  fuelSplit.map((row) => row.shipCount).join(',') === '2,2,1',
  `fuel row ship counts preserved, got ${fuelSplit.map((row) => row.shipCount).join(',')}`,
)
assert(
  new Set(fuelSplit.map((row) => row.key)).size === 3,
  'each fuel group gets a distinct combat identity key',
)

const fuelEligible = eligibleCasualtyStacks({
  default: [
    { power: 1, unit: 4, count: 1, abilities: { fuel: 3 } },
    { power: 1, unit: 4, count: 2, abilities: { fuel: 2 } },
    { power: 1, unit: 4, count: 2, abilities: { fuel: 1 } },
  ],
})
const fuel2 = fuelEligible.find((row) => row.abilities.fuel === 2)!
const fuel1 = fuelEligible.find((row) => row.abilities.fuel === 1)!
const assignedFuel = buildCasualtyStacks(fuelEligible, {
  [fuel2.key]: 1,
  [fuel1.key]: 1,
})
assert(assignedFuel.default?.length === 2, 'two assigned fuel groups emit two wire stacks')
assert(
  assignedFuel.default?.every((stack) => stack.count === 1) === true,
  'each assigned fighter is count 1',
)
assert(
  assignedFuel.default?.some((stack) => stack.abilities?.fuel === 2) === true &&
    assignedFuel.default?.some((stack) => stack.abilities?.fuel === 1) === true,
  'wire stacks preserve fuel identity (never merge into fuel:3 count:2)',
)
assert(
  assignedFuel.default?.every((stack) => stack.abilities?.fuel !== 3) === true,
  'unselected fuel:3 fighter is not in the payload',
)

const sameFuelMerged = flattenEligibleStacks({
  default: [
    { power: 1, unit: 4, count: 1, abilities: { fuel: 2 } },
    { power: 1, unit: 4, count: 1, abilities: { fuel: 2 } },
  ],
})
assert(
  sameFuelMerged.length === 1 && sameFuelMerged[0]?.shipCount === 2,
  'identical fuel identities still coalesce',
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
assert(
  decisionOrderReady('Retreat', RETREAT_IN_PLACE, [RETREAT_IN_PLACE]),
  'in-place sentinel is ready',
)
assert(!decisionOrderReady('Retreat', null, [RETREAT_IN_PLACE]), 'unselected is not ready')
assert(!decisionOrderReady('Retreat', null, []), 'empty dests is not ready')
assert(
  applyDecisionOrderKind('Retreat', null, [RETREAT_IN_PLACE]).retreatTerritory === RETREAT_IN_PLACE,
  'single in-place option auto-picks sentinel',
)

assert(chosenDecisionOrder('Press', 10).kind === 'Press', 'chosen press ignores leftover dest')
const chosenRetreat = chosenDecisionOrder('Retreat', 12)
assert(
  chosenRetreat.kind === 'Retreat' && chosenRetreat.territory === 12,
  'chosen retreat carries dest',
)
const chosenInPlace = chosenDecisionOrder('Retreat', RETREAT_IN_PLACE)
assert(
  chosenInPlace.kind === 'Retreat' && chosenInPlace.territory === null,
  'chosen in-place retreat maps to wire null',
)
assert(
  chosenDecisionOrder('Retreat', null).kind === 'Press',
  'unselected retreat falls back to press',
)

const destroyerKey = combatStackIdentityKey('default', 0, 7, {})
const transportKey = combatStackIdentityKey('default', 0, 8, {})
const seaEligible: EligibleCasualtyStack[] = [
  {
    key: destroyerKey,
    layer: 'default',
    power: 0,
    unit: 7,
    shipCount: 2,
    max: 2,
    abilities: {},
  },
  {
    key: transportKey,
    layer: 'default',
    power: 0,
    unit: 8,
    shipCount: 1,
    max: 1,
    abilities: {},
  },
]
const isTransport = (unit: number) => unit === 8
assert(
  !nonLastCasualtyFullyAssigned(seaEligible, { [destroyerKey]: 0, [transportKey]: 0 }, isTransport),
  'LastCasualty locked while warships remain',
)
assert(
  !nonLastCasualtyFullyAssigned(seaEligible, { [destroyerKey]: 1, [transportKey]: 0 }, isTransport),
  'LastCasualty locked until all warship hit slots are assigned',
)
assert(
  nonLastCasualtyFullyAssigned(seaEligible, { [destroyerKey]: 2, [transportKey]: 0 }, isTransport),
  'LastCasualty unlocks once non-LastCasualty stacks are exhausted',
)
assert(
  nonLastCasualtyFullyAssigned(
    seaEligible.filter((row) => row.unit === 8),
    { [transportKey]: 0 },
    isTransport,
  ),
  'LastCasualty-only eligible is unlocked immediately',
)
assert(
  lastCasualtyBlockedTooltip('Transport') ===
    'Transport must be among the last casualties selected for a battle',
  'blocked tooltip matches card copy',
)
const cleared = sanitizeLastCasualtyCounts(
  seaEligible,
  { [destroyerKey]: 1, [transportKey]: 1 },
  isTransport,
)
assert(cleared[transportKey] === 0, 'sanitize clears LastCasualty when warships remain')
assert(cleared[destroyerKey] === 1, 'sanitize leaves non-LastCasualty counts alone')
const kept = sanitizeLastCasualtyCounts(
  seaEligible,
  { [destroyerKey]: 2, [transportKey]: 1 },
  isTransport,
)
assert(kept[transportKey] === 1, 'sanitize keeps LastCasualty once warships are exhausted')

console.log('casualties.test.ts: ok')
