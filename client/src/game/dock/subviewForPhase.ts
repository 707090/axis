import type { TurnPhase } from '../api/types'
import {
  isCombatAaaCasualtiesPhase,
  isCombatAttackerDecisionPhase,
  isCombatBombardCasualtiesPhase,
  isCombatCasualtiesPhase,
  isCombatSelectBombardmentPhase,
  isCombatSubmergePhase,
  isCommitInterceptorsPhase,
  isGameOverPhase,
  isSelectRocketTargetPhase,
  isStrandedAircraftLandingPhase,
  isStrategicBombingPhase,
} from '../turnPhase'

export type DockSubviewId =
  | 'purchase'
  | 'mobilize'
  | 'move'
  | 'combat-select-battle'
  | 'select-rocket-target'
  | 'combat-bombard'
  | 'combat-casualties'
  | 'combat-submerge'
  | 'commit-interceptors'

/**
 * Which bottom-dock subview (if any) is active for a turn phase.
 */
export function subviewForPhase(phase: TurnPhase): DockSubviewId | null {
  if (isGameOverPhase(phase)) return null
  if (isCommitInterceptorsPhase(phase)) return 'commit-interceptors'
  if (isStrandedAircraftLandingPhase(phase)) return 'move'
  if (isStrategicBombingPhase(phase) || isCombatCasualtiesPhase(phase)) return 'combat-casualties'
  if (isCombatSubmergePhase(phase)) return 'combat-submerge'
  if (isCombatSelectBombardmentPhase(phase)) return 'combat-bombard'
  if (isSelectRocketTargetPhase(phase)) return 'select-rocket-target'
  if (
    isCombatBombardCasualtiesPhase(phase) ||
    isCombatAaaCasualtiesPhase(phase) ||
    isCombatAttackerDecisionPhase(phase)
  ) {
    return 'combat-casualties'
  }
  switch (phase.kind) {
    case 'Purchase':
      return 'purchase'
    case 'Mobilization':
      return 'mobilize'
    case 'CombatMove':
    case 'NoncombatMove':
      return 'move'
    case 'CombatSelectBattle':
      return 'combat-select-battle'
    default:
      return null
  }
}
