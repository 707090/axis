import type { TurnPhase } from '../api/types'
import { isGameOverPhase } from '../turnPhase'

export type DockSubviewId =
  | 'purchase'
  | 'mobilize'
  | 'combat-select-battle'
  | 'combat-casualties'
  | 'combat-submerge'

/**
 * Which bottom-dock subview (if any) is active for a turn phase. Combat phases
 * without a dedicated subview (currently just shore bombardment target selection)
 * fall back to the select-battle subview's title-bar-only rendering.
 */
export function subviewForPhase(phase: TurnPhase): DockSubviewId | null {
  if (isGameOverPhase(phase)) return null
  switch (phase) {
    case 'Purchase':
      return 'purchase'
    case 'Mobilization':
      return 'mobilize'
    case 'CombatSelectBattle':
    case 'CombatSelectBombardment':
      return 'combat-select-battle'
    case 'CombatBombardCasualties':
    case 'CombatAaaCasualties':
    case 'CombatDefenderFirstStrikeCasualties':
    case 'CombatAttackerFirstStrikeCasualties':
    case 'CombatDefenderCasualties':
    case 'CombatAttackerCasualties':
    case 'CombatAttackerDecision':
      return 'combat-casualties'
    case 'CombatAttackerSubmerge':
    case 'CombatDefenderSubmerge':
      return 'combat-submerge'
    case 'CombatMove':
    case 'NoncombatMove':
      return null
  }
}
