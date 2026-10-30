/**
 * Turn-phase helpers (no WASM). Run:
 *   npx --yes tsx src/game/turnPhase.test.ts
 */
import { formatTurnPhase, isGameOverPhase } from './turnPhase'
import type { TurnPhase } from './api/types'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const purchase = { kind: 'Purchase' } as TurnPhase
assert(!isGameOverPhase(purchase), 'kind-only purchase phase is not game over')

const over = { kind: 'GameOver', reason: { kind: 'Victory', alliance: 0 } } as TurnPhase
assert(isGameOverPhase(over), 'kind-tagged GameOver is concluded')
assert(over.reason.kind === 'Victory' && over.reason.alliance === 0, 'narrows to reason')

assert(formatTurnPhase({ kind: 'CombatMove' }) === 'Combat Move', 'combat move label')
assert(formatTurnPhase({ kind: 'NoncombatMove' }) === 'Noncombat Move', 'noncombat label')
assert(formatTurnPhase({ kind: 'CombatSelectBattle' }) === 'Select Battle', 'select battle label')
assert(formatTurnPhase(over) === 'Game over', 'game over label')
assert(
  formatTurnPhase({ kind: 'CommitInterceptors', power: 1 }) === 'Commit Interceptors',
  'commit interceptors label',
)
assert(
  formatTurnPhase({ kind: 'StrandedAircraftLanding', power: 1 }) === 'Stranded Aircraft',
  'stranded label',
)
assert(
  formatTurnPhase({ kind: 'StrategicBombing', step: 'FacilityAaaCasualties' }) === 'SBR AA Casualties',
  'SBR AA step label',
)
assert(
  formatTurnPhase({ kind: 'Combat', step: { kind: 'SelectBombardment' } }) === 'Select Bombardment',
  'combat select bombardment label',
)
assert(
  formatTurnPhase({ kind: 'Combat', step: { kind: 'Submerge', battleside: 'Attacker' } }) ===
    'Attacker Submerge',
  'combat submerge label',
)
assert(
  formatTurnPhase({
    kind: 'Combat',
    step: { kind: 'Casualties', battleside: 'Defender', firststrike: true },
  }) === 'Defender First Strike',
  'combat first-strike casualties label',
)

console.log('turnPhase tests passed')
