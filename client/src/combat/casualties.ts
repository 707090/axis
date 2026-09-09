import type {
  AttackOrder,
  BoardLayer,
  CombatHits,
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

export type CasualtySide = RequiredCasualtySelection['side']

export type EligibleCasualtyStack = {
  key: string
  layer: BoardLayer
  power: PowerId
  unit: UnitStack['unit']
  max: number
}

export function combatHitsTotal(hits: CombatHits): number {
  return Object.values(hits.by_unit).reduce<number>(
    (sum, count) => sum + Number(count),
    0,
  )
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
    case 'CombatAaaCasualties':
      return 'Anti-aircraft casualties'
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
      const key = `${layer}:${stack.power}:${stack.unit}`
      const existing = totals.get(key)
      if (existing) {
        existing.max += stack.count
      } else {
        totals.set(key, {
          key,
          layer,
          power: stack.power,
          unit: stack.unit,
          max: stack.count,
        })
      }
    }
  }

  return [...totals.values()].sort((left, right) => {
    const layerCompare = left.layer.localeCompare(right.layer)
    if (layerCompare !== 0) return layerCompare
    const nameCompare = unitName(left.unit).localeCompare(unitName(right.unit))
    if (nameCompare !== 0) return nameCompare
    return left.power - right.power
  })
}

/** Eligible stacks for the current required casualty selection (engine query). */
export function eligibleCasualtyStacks(state: GameState): EligibleCasualtyStack[] {
  const selection = casualtySelection(state)
  if (!selection.required) return []
  return flattenEligibleStacks(selection.eligible)
}

export function buildCasualtyStacks(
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
      abilities: {},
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
