import type {
  GameState,
  LayeredUnitStacks,
  PhaseAction,
  TurnPhase,
} from '../../api/types'
import { submergeSelection } from '../../engine'
import {
  buildShipCountStacks,
  flattenEligibleStacks,
  type EligibleCasualtyStack,
} from './casualties'

export function isSubmergePhase(phase: TurnPhase): boolean {
  return phase === 'CombatAttackerSubmerge' || phase === 'CombatDefenderSubmerge'
}

export function submergePhaseLabel(phase: TurnPhase): string {
  switch (phase) {
    case 'CombatAttackerSubmerge':
      return 'Attacker submerge'
    case 'CombatDefenderSubmerge':
      return 'Defender submerge'
    default:
      return 'Submerge'
  }
}

export function eligibleSubmergeStacks(state: GameState): EligibleCasualtyStack[] {
  if (!isSubmergePhase(state.phase)) return []
  return flattenEligibleStacks(submergeSelection(state))
}

export function buildSubmergeAction(
  phase: TurnPhase,
  stacks: LayeredUnitStacks,
): PhaseAction | null {
  switch (phase) {
    case 'CombatAttackerSubmerge':
      return { kind: 'SelectAttackerSubmerge', SelectAttackerSubmerge: stacks }
    case 'CombatDefenderSubmerge':
      return { kind: 'SelectDefenderSubmerge', SelectDefenderSubmerge: stacks }
    default:
      return null
  }
}

export function buildSubmergeStacks(
  eligible: EligibleCasualtyStack[],
  counts: Record<string, number>,
): LayeredUnitStacks {
  return buildShipCountStacks(eligible, counts)
}
