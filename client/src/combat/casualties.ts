import type {
  CombatHits,
  GameState,
  PhaseAction,
  PowerId,
  TurnPhase,
  UnitStack,
  UnitStacks,
} from '../api/types'
import { powerAlliance, ruleset, unitName } from '../board/catalog'

export type CasualtySide = 'Attacker' | 'Defender'

export type RequiredCasualtySelection = {
  side: CasualtySide
  hits: CombatHits
  total: number
}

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

/** Mirrors server `required_casualty_selection`. */
export function requiredCasualtySelection(
  state: GameState,
): RequiredCasualtySelection | null {
  const battle = state.active_battle
  if (!battle) return null

  switch (state.phase) {
    case 'CombatAaaCasualties':
      return selection('Attacker', battle.defender_hits)
    case 'CombatDefenderFirstStrikeCasualties':
      return selection('Defender', battle.attacker_hits)
    case 'CombatAttackerFirstStrikeCasualties':
      return selection('Attacker', battle.defender_hits)
    case 'CombatDefenderCasualties':
      return selection('Defender', battle.attacker_hits)
    case 'CombatAttackerDecision':
      if (combatHitsTotal(battle.defender_hits) === 0) return null
      return selection('Attacker', battle.defender_hits)
    default:
      return null
  }
}

function selection(side: CasualtySide, hits: CombatHits): RequiredCasualtySelection {
  return { side, hits, total: combatHitsTotal(hits) }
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

function stackOnSide(
  stack: UnitStack,
  attacker: PowerId,
  side: CasualtySide,
): boolean {
  const attackerAlliance = powerAlliance(attacker)
  const stackAlliance = powerAlliance(stack.power)
  if (side === 'Attacker') {
    return stack.power === attacker
  }
  return stackAlliance !== attackerAlliance
}

function unitDomain(unitId: UnitStack['unit']): string {
  return ruleset.catalogs.units[unitId]?.domain ?? 'Land'
}

/** Eligible stacks in the battle territory for the side taking casualties. */
export function eligibleCasualtyStacks(
  state: GameState,
  side: CasualtySide,
): EligibleCasualtyStack[] {
  const battle = state.active_battle
  if (!battle) return []

  const territoryStacks = state.stacks[String(battle.territory)] ?? []
  const attacker = state.current_power
  const airOnly = state.phase === 'CombatAaaCasualties'

  const totals = new Map<string, EligibleCasualtyStack>()
  for (const stack of territoryStacks) {
    if (!stackOnSide(stack, attacker, side)) continue
    if (airOnly && unitDomain(stack.unit) !== 'Air') continue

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
