import type {
  AbilityState,
  AttackOrder,
  BoardLayer,
  GameState,
  LayeredUnitStacks,
  PhaseAction,
  PowerId,
  RequiredCasualtySelection,
  TerritoryId,
  TurnPhase,
  UnitStack,
  UnitStacks,
} from '../api/types'
import { unitName } from '../board/catalog'
import { casualtySelection } from '../engine'

export type EligibleCasualtyStack = {
  key: string
  layer: BoardLayer
  power: PowerId
  unit: UnitStack['unit']
  /** Ships of this identity on the board. */
  shipCount: number
  /**
   * Stepper maximum: ship count for submerge; hit-absorb slots for casualties
   * (undamaged SustainDamage ships contribute 2 slots each).
   */
  max: number
  abilities: AbilityState
}

/** Units available to assign; excess hits beyond this are wasted (overkill). */
export function eligibleCasualtyCapacity(eligible: EligibleCasualtyStack[]): number {
  return eligible.reduce((sum, stack) => sum + stack.max, 0)
}

/** Hits the player must assign: min(reported hits, eligible capacity). */
export function requiredAssignableCasualties(
  hitTotal: number,
  eligible: EligibleCasualtyStack[],
): number {
  return Math.min(hitTotal, eligibleCasualtyCapacity(eligible))
}

export function maxCountsForEligible(
  eligible: EligibleCasualtyStack[],
): Record<string, number> {
  return Object.fromEntries(eligible.map((stack) => [stack.key, stack.max]))
}

/** Engine-derived required casualty selection for the current phase. */
export function requiredCasualtySelection(
  state: GameState,
): RequiredCasualtySelection | null {
  return casualtySelection(state).required ?? null
}

export function casualtyPhaseLabel(phase: TurnPhase): string {
  switch (phase) {
    case 'CombatBombardCasualties':
      return 'Shore bombardment casualties'
    case 'CombatAaaCasualties':
      return 'Anti-aircraft casualties'
    case 'CombatAttackerSubmerge':
      return 'Attacker submerge'
    case 'CombatDefenderSubmerge':
      return 'Defender submerge'
    case 'CombatDefenderFirstStrikeCasualties':
      return 'Defender first-strike casualties'
    case 'CombatAttackerFirstStrikeCasualties':
      return 'Attacker first-strike casualties'
    case 'CombatDefenderCasualties':
      return 'Defender casualties'
    case 'CombatAttackerCasualties':
      return 'Attacker casualties'
    case 'CombatAttackerDecision':
      return 'Attacker decision'
    default:
      return 'Casualties'
  }
}

function sustainKey(abilities: AbilityState): string {
  if (abilities.sustain_damage === true) return 'damaged'
  if (abilities.sustain_damage === false) return 'undamaged'
  return 'none'
}

export function cloneAbilities(abilities: AbilityState | undefined): AbilityState {
  if (!abilities) return {}
  const out: AbilityState = {}
  if (abilities.cargo !== undefined) out.cargo = abilities.cargo
  if (abilities.fuel !== undefined) out.fuel = abilities.fuel
  if (abilities.sustain_damage !== undefined) out.sustain_damage = abilities.sustain_damage
  if (abilities.bombarded !== undefined) out.bombarded = abilities.bombarded
  return out
}

/** Hit slots one ship contributes when assigning casualties. */
export function hitSlotsPerShip(abilities: AbilityState): number {
  return abilities.sustain_damage === false ? 2 : 1
}

/** Flatten layered stacks into stepper rows (shared by casualties and submerge). */
export function flattenEligibleStacks(
  eligible: LayeredUnitStacks,
): EligibleCasualtyStack[] {
  const totals = new Map<string, EligibleCasualtyStack>()
  for (const [layer, stacks] of Object.entries(eligible) as Array<
    [BoardLayer, UnitStacks | undefined]
  >) {
    if (!stacks) continue
    for (const stack of stacks) {
      const abilities = cloneAbilities(stack.abilities)
      const key = `${layer}:${stack.power}:${stack.unit}:${sustainKey(abilities)}`
      const existing = totals.get(key)
      if (existing) {
        existing.shipCount += stack.count
        existing.max += stack.count
      } else {
        totals.set(key, {
          key,
          layer,
          power: stack.power,
          unit: stack.unit,
          shipCount: stack.count,
          max: stack.count,
          abilities,
        })
      }
    }
  }

  return [...totals.values()].sort((left, right) => {
    const layerCompare = left.layer.localeCompare(right.layer)
    if (layerCompare !== 0) return layerCompare
    const nameCompare = unitName(left.unit).localeCompare(unitName(right.unit))
    if (nameCompare !== 0) return nameCompare
    if (left.power !== right.power) return left.power - right.power
    return sustainKey(left.abilities).localeCompare(sustainKey(right.abilities))
  })
}

/** Eligible stacks for the current required casualty selection (hit-slot maxima). */
export function eligibleCasualtyStacks(state: GameState): EligibleCasualtyStack[] {
  const selection = casualtySelection(state)
  if (!selection.required) return []
  return flattenEligibleStacks(selection.eligible).map((stack) => {
    const perShip = hitSlotsPerShip(stack.abilities)
    return { ...stack, max: stack.shipCount * perShip }
  })
}

/**
 * Convert casualty stepper counts into wire stacks.
 *
 * Undamaged SustainDamage rows use hit slots (`max = 2 × ships`). Assigned hits are
 * encoded destroy-first: as many 2-hit sinks as possible, then 1-hit damage.
 */
export function buildCasualtyStacks(
  eligible: EligibleCasualtyStack[],
  counts: Record<string, number>,
): LayeredUnitStacks {
  const out: LayeredUnitStacks = {}
  for (const stack of eligible) {
    const assigned = counts[stack.key] ?? 0
    if (assigned === 0) continue
    const layerStacks = out[stack.layer] ?? []

    if (stack.abilities.sustain_damage === false) {
      const destroys = Math.min(stack.shipCount, Math.floor(assigned / 2))
      const damages = assigned - 2 * destroys
      if (destroys > 0) {
        layerStacks.push({
          power: stack.power,
          unit: stack.unit,
          count: destroys,
          abilities: { ...cloneAbilities(stack.abilities), sustain_damage: true },
        })
      }
      if (damages > 0) {
        layerStacks.push({
          power: stack.power,
          unit: stack.unit,
          count: damages,
          abilities: { ...cloneAbilities(stack.abilities), sustain_damage: false },
        })
      }
    } else {
      layerStacks.push({
        power: stack.power,
        unit: stack.unit,
        count: assigned,
        abilities: cloneAbilities(stack.abilities),
      })
    }

    out[stack.layer] = layerStacks
  }
  return out
}

/** Submerge / other ship-count steppers: pass abilities through unchanged. */
export function buildShipCountStacks(
  eligible: EligibleCasualtyStack[],
  counts: Record<string, number>,
): LayeredUnitStacks {
  const out: LayeredUnitStacks = {}
  for (const stack of eligible) {
    const count = counts[stack.key] ?? 0
    if (count === 0) continue
    const layerStacks = out[stack.layer] ?? []
    layerStacks.push({
      power: stack.power,
      unit: stack.unit,
      count,
      abilities: cloneAbilities(stack.abilities),
    })
    out[stack.layer] = layerStacks
  }
  return out
}

export function pressOrder(): AttackOrder {
  return { kind: 'Press' }
}

export function retreatOrder(territory: TerritoryId): AttackOrder {
  return { kind: 'Retreat', territory }
}

export function buildCasualtyAction(
  phase: TurnPhase,
  stacks: LayeredUnitStacks,
  order: AttackOrder = pressOrder(),
): PhaseAction | null {
  switch (phase) {
    case 'CombatAaaCasualties':
      return { kind: 'SelectAaaCasualties', SelectAaaCasualties: stacks }
    case 'CombatDefenderFirstStrikeCasualties':
      return {
        kind: 'SelectDefenderFirstStrikeCasualties',
        SelectDefenderFirstStrikeCasualties: stacks,
      }
    case 'CombatAttackerFirstStrikeCasualties':
      return {
        kind: 'SelectAttackerFirstStrikeCasualties',
        SelectAttackerFirstStrikeCasualties: stacks,
      }
    case 'CombatDefenderCasualties':
      return { kind: 'SelectDefenderCasualties', SelectDefenderCasualties: stacks }
    case 'CombatAttackerCasualties':
      return { kind: 'SelectAttackerCasualties', SelectAttackerCasualties: stacks }
    case 'CombatAttackerDecision':
      return {
        kind: 'AttackerCombatDecision',
        order,
      }
    default:
      return null
  }
}
