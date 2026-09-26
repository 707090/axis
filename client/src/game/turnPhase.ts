import type { TurnPhase } from './api/types'

/** Concluded game: live phases stay JSON strings; game over is `{ kind: 'GameOver', victor }`. */
export function isGameOverPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'GameOver' }> {
  return typeof phase !== 'string' && phase.kind === 'GameOver'
}

const PHASE_LABELS: Record<string, string> = {
  Purchase: 'Purchase',
  CombatMove: 'Combat Move',
  CommitInterceptors: 'Commit Interceptors',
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
  StrategicBombingDefenderCasualties: 'SBR Interceptor Casualties',
  StrategicBombingAttackerCasualties: 'SBR Raider Casualties',
  StrategicBombingAaaCasualties: 'SBR AA Casualties',
  StrandedAircraftLanding: 'Stranded Aircraft',
  NoncombatMove: 'Noncombat Move',
  Mobilization: 'Mobilization',
}

/** Human-readable turn phase for header chrome, dock titles, and similar UI. */
export function formatTurnPhase(phase: TurnPhase): string {
  if (isGameOverPhase(phase)) return 'Game over'
  return PHASE_LABELS[phase] ?? String(phase)
}
