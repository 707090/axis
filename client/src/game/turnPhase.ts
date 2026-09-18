import type { TurnPhase } from './api/types'

/** Concluded game: live phases stay JSON strings; game over is `{ kind: 'GameOver', victor }`. */
export function isGameOverPhase(
  phase: TurnPhase,
): phase is Extract<TurnPhase, { kind: 'GameOver' }> {
  return typeof phase !== 'string' && phase.kind === 'GameOver'
}
