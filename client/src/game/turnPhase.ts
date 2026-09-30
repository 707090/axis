import type { TurnPhase } from './api/types'

/** Concluded game: live phases stay JSON strings; game over is `{ kind: 'GameOver', victor }`. */
export function isGameOverPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'GameOver' }> {
  return typeof phase !== 'string' && phase.kind === 'GameOver'
}

export function isCommitInterceptorsPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'CommitInterceptors' }> {
  return typeof phase !== 'string' && phase.kind === 'CommitInterceptors'
}

export function isStrategicBombingPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'StrategicBombing' }> {
  return typeof phase !== 'string' && phase.kind === 'StrategicBombing'
}

export function isCombatSubmergePhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'CombatSubmerge' }> {
  return typeof phase !== 'string' && phase.kind === 'CombatSubmerge'
}

export function isCombatCasualtiesPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'CombatCasualties' }> {
  return typeof phase !== 'string' && phase.kind === 'CombatCasualties'
}

const PHASE_LABELS: Record<string, string> = {
  Purchase: 'Purchase',
  CombatMove: 'Combat Move',
  CombatSelectBattle: 'Select Battle',
  CombatSelectBombardment: 'Select Bombardment',
  CombatBombardCasualties: 'Bombard Casualties',
  CombatAaaCasualties: 'AAA Casualties',
  CombatAttackerDecision: 'Attacker Decision',
  StrandedAircraftLanding: 'Stranded Aircraft',
  NoncombatMove: 'Noncombat Move',
  Mobilization: 'Mobilization',
}

const SBR_STEP_LABELS: Record<string, string> = {
  DefenderCasualties: 'SBR Interceptor Casualties',
  AttackerCasualties: 'SBR Raider Casualties',
  FacilityAaaCasualties: 'SBR AA Casualties',
}

/** Human-readable turn phase for header chrome, dock titles, and similar UI. */
export function formatTurnPhase(phase: TurnPhase): string {
  if (isGameOverPhase(phase)) return 'Game over'
  if (isCommitInterceptorsPhase(phase)) return 'Commit Interceptors'
  if (isStrategicBombingPhase(phase)) return SBR_STEP_LABELS[phase.step] ?? 'Strategic Bombing'
  if (isCombatSubmergePhase(phase)) {
    return phase.battleside === 'Attacker' ? 'Attacker Submerge' : 'Defender Submerge'
  }
  if (isCombatCasualtiesPhase(phase)) {
    const side = phase.battleside === 'Attacker' ? 'Attacker' : 'Defender'
    return phase.firststrike ? `${side} First Strike` : `${side} Casualties`
  }
  return PHASE_LABELS[phase] ?? String(phase)
}
