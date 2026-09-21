/**
 * Casualty action helpers (no WASM). Run:
 *   npx --yes tsx src/game/combat/casualties.test.ts
 */
import type { LayeredUnitStacks } from '../api/types'
import { buildCasualtyAction, pressOrder, retreatOrder } from './casualties'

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

console.log('casualties.test.ts: ok')
