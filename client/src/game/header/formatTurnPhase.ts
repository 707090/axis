import type { TurnPhase } from '../api/types'
import { isGameOverPhase } from '../turnPhase'

const PHASE_LABELS: Record<string, string> = {
  Purchase: 'Purchase',
  CombatMove: 'Combat Move',
  CombatSelectBattle: 'Select Battle',
  CombatSelectBombardment: 'Select Bombardment',
  CombatBombardCasualties: 'Bombard Casualties',
  CombatAaaCasualties: 'AAA Casualties',
  CombatAttackerSubmerge: 'Attacker Submerge',
  CombatDefenderSubmerge: 'Defender Submerge',
  CombatDefenderFirstStrikeCasualties: 'Defender First Strike',
  CombatAttackerFirstStrikeCasualties: 'Attacker First Strike',
  CombatDefenderCasualties: 'Defender Casualties',
  CombatAttackerCasualties: 'Attacker Casualties',
  CombatAttackerDecision: 'Attacker Decision',
  StrandedAircraftLanding: 'Stranded Aircraft',
  NoncombatMove: 'Noncombat Move',
  Mobilization: 'Mobilization',
}

/** Human-readable turn phase for header chrome. */
export function formatTurnPhase(phase: TurnPhase): string {
  if (isGameOverPhase(phase)) return 'Game over'
  return PHASE_LABELS[phase] ?? String(phase)
}
