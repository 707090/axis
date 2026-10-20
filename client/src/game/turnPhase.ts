import type { CombatStep, TurnPhase } from './api/types'

/** Concluded game: `{ kind: 'GameOver', victor }`. */
export function isGameOverPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'GameOver' }> {
  return phase.kind === 'GameOver'
}

export function isCommitInterceptorsPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'CommitInterceptors' }> {
  return phase.kind === 'CommitInterceptors'
}

export function isStrandedAircraftLandingPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'StrandedAircraftLanding' }> {
  return phase.kind === 'StrandedAircraftLanding'
}

export function isStrategicBombingPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'StrategicBombing' }> {
  return phase.kind === 'StrategicBombing'
}

export function isSelectRocketTargetPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'SelectRocketTarget' }> {
  return phase.kind === 'SelectRocketTarget'
}

export function isCombatPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'Combat' }> {
  return phase.kind === 'Combat'
}

export function isCombatSubmergeStep(
  step: CombatStep,
): step is Extract<CombatStep, { kind: 'Submerge' }> {
  return step.kind === 'Submerge'
}

export function isCombatCasualtiesStep(
  step: CombatStep,
): step is Extract<CombatStep, { kind: 'Casualties' }> {
  return step.kind === 'Casualties'
}

/** Active Combat nest paused on a Submerge step. */
export function isCombatSubmergePhase(
  phase: TurnPhase,
): phase is { kind: 'Combat'; step: Extract<CombatStep, { kind: 'Submerge' }> } {
  return isCombatPhase(phase) && isCombatSubmergeStep(phase.step)
}

/** Active Combat nest paused on a Casualties step. */
export function isCombatCasualtiesPhase(
  phase: TurnPhase,
): phase is { kind: 'Combat'; step: Extract<CombatStep, { kind: 'Casualties' }> } {
  return isCombatPhase(phase) && isCombatCasualtiesStep(phase.step)
}

export function isCombatAttackerDecisionPhase(phase: TurnPhase): boolean {
  return isCombatPhase(phase) && phase.step.kind === 'AttackerDecision'
}

export function isCombatSelectBombardmentPhase(phase: TurnPhase): boolean {
  return isCombatPhase(phase) && phase.step.kind === 'SelectBombardment'
}

export function isCombatBombardCasualtiesPhase(phase: TurnPhase): boolean {
  return isCombatPhase(phase) && phase.step.kind === 'BombardCasualties'
}

export function isCombatAaaCasualtiesPhase(phase: TurnPhase): boolean {
  return isCombatPhase(phase) && phase.step.kind === 'AaaCasualties'
}

const PHASE_LABELS: Record<string, string> = {
  Purchase: 'Purchase',
  CombatMove: 'Combat Move',
  CombatSelectBattle: 'Select Battle',
  SelectRocketTarget: 'Select Rocket Target',
  NoncombatMove: 'Noncombat Move',
  Mobilization: 'Mobilization',
}

const SBR_STEP_LABELS: Record<string, string> = {
  DefenderCasualties: 'SBR Interceptor Casualties',
  AttackerCasualties: 'SBR Raider Casualties',
  FacilityAaaCasualties: 'SBR AA Casualties',
}

const COMBAT_LIVE_STEP_LABELS: Record<string, string> = {
  SelectBombardment: 'Select Bombardment',
  BombardCasualties: 'Bombard Casualties',
  AaaCasualties: 'AAA Casualties',
  AttackerDecision: 'Attacker Decision',
}

/** Human-readable turn phase for header chrome, dock titles, and similar UI. */
export function formatTurnPhase(phase: TurnPhase): string {
  if (isGameOverPhase(phase)) return 'Game over'
  if (isCommitInterceptorsPhase(phase)) return 'Commit Interceptors'
  if (isStrandedAircraftLandingPhase(phase)) return 'Stranded Aircraft'
  if (isStrategicBombingPhase(phase)) return SBR_STEP_LABELS[phase.step] ?? 'Strategic Bombing'
  if (isCombatPhase(phase)) {
    const step = phase.step
    if (isCombatSubmergeStep(step)) {
      return step.battleside === 'Attacker' ? 'Attacker Submerge' : 'Defender Submerge'
    }
    if (isCombatCasualtiesStep(step)) {
      const side = step.battleside === 'Attacker' ? 'Attacker' : 'Defender'
      return step.firststrike ? `${side} First Strike` : `${side} Casualties`
    }
    return COMBAT_LIVE_STEP_LABELS[step.kind] ?? 'Combat'
  }
  return PHASE_LABELS[phase.kind] ?? phase.kind
}
