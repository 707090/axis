import type { TurnPhase } from '../api/types'
import { isGameOverPhase } from '../turnPhase'

export type DockSubviewId =
  | 'purchase'
  | 'mobilize'
  | 'move'
  | 'combat-select-battle'
  | 'combat-bombard'
  | 'combat-casualties'
  | 'combat-submerge'
  | 'commit-interceptors'

/**
 * Which bottom-dock subview (if any) is active for a turn phase.
 */
export function subviewForPhase(phase: TurnPhase): DockSubviewId | null {
  if (isGameOverPhase(phase)) return null
  switch (phase) {
    case 'Purchase':
      return 'purchase'
    case 'Mobilization':
      return 'mobilize'
    case 'CombatMove':
    case 'StrandedAircraftLanding':
    case 'NoncombatMove':
      return 'move'
    case 'CombatSelectBattle':
      return 'combat-select-battle'
    case 'CombatSelectBombardment':
      return 'combat-bombard'
    case 'CombatBombardCasualties':
    case 'CombatAaaCasualties':
    case 'StrategicBombingAaaCasualties':
    case 'StrategicBombingDefenderCasualties':
    case 'StrategicBombingAttackerCasualties':
    case 'CombatDefenderFirstStrikeCasualties':
    case 'CombatAttackerFirstStrikeCasualties':
    case 'CombatDefenderCasualties':
    case 'CombatAttackerCasualties':
    case 'CombatAttackerDecision':
      return 'combat-casualties'
    case 'CommitInterceptors':
      return 'commit-interceptors'
    case 'CombatAttackerSubmerge':
    case 'CombatDefenderSubmerge':
      return 'combat-submerge'
  }
}
