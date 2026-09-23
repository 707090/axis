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
  'CombatDefenderFirstStrikeCasualties',
  'CombatAttackerFirstStrikeCasualties',
  'CombatDefenderCasualties',
  'CombatAttackerCasualties',
  'CombatAttackerDecision',
] as const) {
  assert(subviewForPhase(phase) === 'combat-casualties', `${phase} routes to combat-casualties`)
}
assert(
  subviewForPhase('CombatAttackerSubmerge') === 'combat-submerge',
  'attacker submerge routes to combat-submerge',
)
assert(
  subviewForPhase('CombatDefenderSubmerge') === 'combat-submerge',
  'defender submerge routes to combat-submerge',
)
assert(subviewForPhase('CombatMove') === null, 'combat move has no dock subview')
assert(subviewForPhase('StrandedAircraftLanding') === null, 'stranded landing has no dock subview')
assert(subviewForPhase('NoncombatMove') === null, 'noncombat move has no dock subview')
assert(
  subviewForPhase({ kind: 'GameOver', victor: 0 }) === null,
  'game over has no dock subview',
)

console.log('subviewForPhase: ok')
