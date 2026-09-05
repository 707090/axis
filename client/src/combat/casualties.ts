import type {
  CombatHits,
  GameState,
  PhaseAction,
  PowerId,
  RequiredCasualtySelection,
  TurnPhase,
  UnitStack,
  UnitStacks,
} from '../api/types'
import { unitName } from '../board/catalog'
import { casualtySelection } from '../engine'

export type CasualtySide = RequiredCasualtySelection['side']

export type EligibleCasualtyStack = {
  key: string
  power: PowerId
  unit: UnitStack['unit']
  max: number
}

export function combatHitsTotal(hits: CombatHits): number {
  return Object.values(hits.by_constraint).reduce<number>(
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
    case 'CombatAttackerDecision':
      return 'Attacker casualties'
    default:
      return 'Casualties'
  }
}

/** Eligible stacks for the current required casualty selection (engine query). */
export function eligibleCasualtyStacks(state: GameState): EligibleCasualtyStack[] {
  const selection = casualtySelection(state)
  if (!selection.required) return []

  const totals = new Map<string, EligibleCasualtyStack>()
  for (const stack of selection.eligible) {
    const key = `${stack.power}:${stack.unit}`
    const existing = totals.get(key)
    if (existing) {
      existing.max += stack.count
    } else {
      totals.set(key, {
        key,
        power: stack.power,
        unit: stack.unit,
        max: stack.count,
      })
    }
  }

  return [...totals.values()].sort((left, right) => {
    const nameCompare = unitName(left.unit).localeCompare(unitName(right.unit))
    if (nameCompare !== 0) return nameCompare
    return left.power - right.power
  })
}

export function buildCasualtyStacks(
  eligible: EligibleCasualtyStack[],
  counts: Record<string, number>,
): UnitStacks {
  return eligible.flatMap((stack) => {
    const count = counts[stack.key] ?? 0
    if (count === 0) return []
    return [
      {
        power: stack.power,
        unit: stack.unit,
        count,
        abilities: {},
      },
    ]
  })
}

export function buildCasualtyAction(
  phase: TurnPhase,
  stacks: UnitStacks,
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
    case 'CombatAttackerDecision':
      return {
        kind: 'AttackerCombatDecision',
        casualties: stacks,
        order: { kind: 'Press' },
      }
    default:
      return null
  }
}
