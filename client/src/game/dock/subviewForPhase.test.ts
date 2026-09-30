/**
 * Dock subview routing (no WASM). Run:
 *   npx --yes tsx src/game/dock/subviewForPhase.test.ts
 */
import { subviewForPhase } from './subviewForPhase'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

assert(subviewForPhase('Purchase') === 'purchase', 'purchase phase routes to purchase')
assert(subviewForPhase('Mobilization') === 'mobilize', 'mobilization phase routes to mobilize')
assert(
  subviewForPhase('CombatSelectBattle') === 'combat-select-battle',
  'select battle routes to combat-select-battle',
)
assert(
  subviewForPhase('CombatSelectBombardment') === 'combat-bombard',
  'shore bombardment routes to combat-bombard',
)
for (const phase of [
  'CombatBombardCasualties',
  'CombatAaaCasualties',
  'CombatAttackerDecision',
] as const) {
  assert(subviewForPhase(phase) === 'combat-casualties', `${phase} routes to combat-casualties`)
}
for (const battleside of ['Attacker', 'Defender'] as const) {
  for (const firststrike of [true, false] as const) {
    assert(
      subviewForPhase({ kind: 'CombatCasualties', battleside, firststrike }) === 'combat-casualties',
      `CombatCasualties ${battleside} firststrike=${firststrike} routes to combat-casualties`,
    )
  }
  assert(
    subviewForPhase({ kind: 'CombatSubmerge', battleside }) === 'combat-submerge',
    `CombatSubmerge ${battleside} routes to combat-submerge`,
  )
}
for (const step of ['FacilityAaaCasualties', 'DefenderCasualties', 'AttackerCasualties'] as const) {
  assert(
    subviewForPhase({ kind: 'StrategicBombing', step }) === 'combat-casualties',
    `StrategicBombing ${step} routes to combat-casualties`,
  )
}
assert(
  subviewForPhase({ kind: 'CommitInterceptors', power: 1 }) === 'commit-interceptors',
  'commit interceptors routes to commit-interceptors',
)
assert(subviewForPhase('CombatMove') === 'move', 'combat move routes to move')
assert(subviewForPhase('StrandedAircraftLanding') === 'move', 'stranded landing routes to move')
assert(subviewForPhase('NoncombatMove') === 'move', 'noncombat move routes to move')
assert(
  subviewForPhase({ kind: 'GameOver', victor: 0 }) === null,
  'game over has no dock subview',
)

console.log('subviewForPhase: ok')
