/**
 * Dock subview routing (no WASM). Run:
 *   npx --yes tsx src/game/dock/subviewForPhase.test.ts
 */
import { subviewForPhase } from './subviewForPhase'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

assert(subviewForPhase({ kind: 'Purchase' }) === 'purchase', 'purchase phase routes to purchase')
assert(subviewForPhase({ kind: 'Mobilization' }) === 'mobilize', 'mobilization phase routes to mobilize')
assert(
  subviewForPhase({ kind: 'SelectRocketTarget' }) === 'select-rocket-target',
  'select rocket target routes to select-rocket-target',
)
assert(
  subviewForPhase({ kind: 'CombatSelectBattle' }) === 'combat-select-battle',
  'select battle routes to combat-select-battle',
)
assert(
  subviewForPhase({ kind: 'Combat', step: { kind: 'SelectBombardment' } }) === 'combat-bombard',
  'shore bombardment routes to combat-bombard',
)
for (const kind of ['BombardCasualties', 'AaaCasualties', 'AttackerDecision'] as const) {
  assert(
    subviewForPhase({ kind: 'Combat', step: { kind } }) === 'combat-casualties',
    `Combat ${kind} routes to combat-casualties`,
  )
}
for (const battleside of ['Attacker', 'Defender'] as const) {
  for (const firststrike of [true, false] as const) {
    assert(
      subviewForPhase({
        kind: 'Combat',
        step: { kind: 'Casualties', battleside, firststrike },
      }) === 'combat-casualties',
      `Combat Casualties ${battleside} firststrike=${firststrike} routes to combat-casualties`,
    )
  }
  assert(
    subviewForPhase({ kind: 'Combat', step: { kind: 'Submerge', battleside } }) ===
      'combat-submerge',
    `Combat Submerge ${battleside} routes to combat-submerge`,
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
assert(subviewForPhase({ kind: 'CombatMove' }) === 'move', 'combat move routes to move')
assert(
  subviewForPhase({ kind: 'StrandedAircraftLanding', power: 1 }) === 'move',
  'stranded landing routes to move',
)
assert(subviewForPhase({ kind: 'NoncombatMove' }) === 'move', 'noncombat move routes to move')
assert(
  subviewForPhase({ kind: 'GameOver', reason: { kind: 'Victory', alliance: 0 } }) === null,
  'game over has no dock subview',
)

console.log('subviewForPhase: ok')
