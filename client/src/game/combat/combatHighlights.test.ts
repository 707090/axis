/**
 * Combat highlight helpers (no WASM). Run:
 *   npx --yes tsx src/game/combat/combatHighlights.test.ts
 */
import type { PendingBattle, UnitMoves } from '../api/types'
import {
  CHOOSABLE_HIGHLIGHT,
  QUEUED_HIGHLIGHT,
  RETREAT_HIGHLIGHT,
  SELECTED_HIGHLIGHT,
} from '../board/boardHighlights'
import {
  combatHighlights,
  isCombatFamilyPhase,
  relatedSeaIdsForLand,
} from './combatHighlights'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

function battle(
  territory: number,
  kind: PendingBattle['kind'],
  trivial = false,
): PendingBattle {
  return { territory, kind, trivial }
}

assert(isCombatFamilyPhase({ kind: 'CombatSelectBattle' }), 'select battle is combat family')
assert(isCombatFamilyPhase({ kind: 'Combat', step: { kind: 'AttackerDecision' } }), 'decision is combat family')
assert(
  isCombatFamilyPhase({ kind: 'Combat', step: { kind: 'Submerge', battleside: 'Attacker' } }),
  'submerge is combat family',
)
assert(
  isCombatFamilyPhase({ kind: 'Combat', step: { kind: 'Casualties', battleside: 'Defender', firststrike: false } }),
  'casualties is combat family',
)
assert(
  isCombatFamilyPhase({ kind: 'CommitInterceptors', power: 1 }),
  'commit interceptors is combat family',
)
assert(
  isCombatFamilyPhase({ kind: 'StrategicBombing', step: 'FacilityAaaCasualties' }),
  'SBR AA casualties is combat family',
)
assert(
  isCombatFamilyPhase({ kind: 'StrategicBombing', step: 'DefenderCasualties' }),
  'SBR defender casualties is combat family',
)
assert(!isCombatFamilyPhase({ kind: 'CombatMove' }), 'combat move is not combat family')
assert(!isCombatFamilyPhase({ kind: 'Purchase' }), 'purchase is not combat family')
assert(!isCombatFamilyPhase({ kind: 'GameOver', reason: { kind: 'Victory', alliance: 0 } }), 'game over is not combat family')

/** Build a tail unload move fixture: `stack` content is irrelevant to `relatedSeaIdsForLand`. */
function unloadMove(sea: number, land: number): UnitMoves['moves'][number] {
  return {
    origin: sea,
    path: [{ kind: 'Unload', territory: land }],
    stack: { power: 0, unit: 0, count: 1, abilities: {} },
  }
}

assert(
  relatedSeaIdsForLand(
    { moves: [unloadMove(5, 20), unloadMove(6, 20), unloadMove(5, 20), unloadMove(3, 21)] },
    20,
  ).join(',') === '5,6',
  'unique unload seas for the land; ignore other lands',
)
assert(relatedSeaIdsForLand({ moves: [unloadMove(6, 20)] }, 99).length === 0, 'no seas when land does not match')

const pending = [
  battle(1, 'StrategicBombing'),
  battle(2, 'Amphibious'),
  battle(3, 'Regular'),
]
const sbrOnly = [pending[0]!]

const selectSbr = combatHighlights({
  phase: { kind: 'CombatSelectBattle' },
  pending,
  resolvable: sbrOnly,
  selectedTerritoryId: 1,
  activeTerritoryId: null,
  retreatDestinationIds: [],
  relatedSeaIds: [50, 51],
})
assert(selectSbr.get(1) === SELECTED_HIGHLIGHT, 'resolvable selected SBR is selected paint')
assert(selectSbr.get(2) === QUEUED_HIGHLIGHT, 'later amphib is queued paint')
assert(selectSbr.get(3) === QUEUED_HIGHLIGHT, 'later regular is queued paint')
assert(!selectSbr.has(50) && !selectSbr.has(51), 'related seas only attach to a selected amphibious battle')

const amphibResolvable = [pending[1]!]
const selectAmphib = combatHighlights({
  phase: { kind: 'CombatSelectBattle' },
  pending,
  resolvable: amphibResolvable,
  selectedTerritoryId: 2,
  activeTerritoryId: null,
  retreatDestinationIds: [],
  relatedSeaIds: [50, 51],
})
assert(selectAmphib.get(2) === SELECTED_HIGHLIGHT, 'selected amphib is selected paint')
assert(selectAmphib.get(50) === SELECTED_HIGHLIGHT, 'assault sea is selected paint')
assert(selectAmphib.get(51) === SELECTED_HIGHLIGHT, 'second assault sea is selected paint')
assert(selectAmphib.get(1) === QUEUED_HIGHLIGHT, 'earlier leftover SBR is queued')
assert(selectAmphib.get(3) === QUEUED_HIGHLIGHT, 'later regular stays queued')

const allResolvable = combatHighlights({
  phase: { kind: 'CombatSelectBattle' },
  pending,
  resolvable: pending,
  selectedTerritoryId: null,
  activeTerritoryId: null,
  retreatDestinationIds: [],
  relatedSeaIds: [],
})
assert(allResolvable.get(1) === CHOOSABLE_HIGHLIGHT, 'resolvable SBR is choosable')
assert(allResolvable.get(2) === CHOOSABLE_HIGHLIGHT, 'resolvable amphib is choosable')
assert(allResolvable.get(3) === CHOOSABLE_HIGHLIGHT, 'resolvable regular is choosable')

const queuedSelected = combatHighlights({
  phase: { kind: 'CombatSelectBattle' },
  pending,
  resolvable: sbrOnly,
  selectedTerritoryId: 3,
  activeTerritoryId: null,
  retreatDestinationIds: [],
  relatedSeaIds: [],
})
assert(
  queuedSelected.get(3) === QUEUED_HIGHLIGHT,
  'clicking a queued battle does not promote it to selected paint',
)

const trivial = combatHighlights({
  phase: { kind: 'CombatSelectBattle' },
  pending: [battle(8, 'Regular', true)],
  resolvable: [battle(8, 'Regular', true)],
  selectedTerritoryId: 8,
  activeTerritoryId: null,
  retreatDestinationIds: [],
  relatedSeaIds: [],
})
assert(!trivial.has(8), 'trivial resolvable battles are not player-selectable highlights')

const inBattle = combatHighlights({
  phase: { kind: 'Combat', step: { kind: 'Casualties', battleside: 'Defender', firststrike: false } },
  pending: [],
  resolvable: [],
  selectedTerritoryId: null,
  activeTerritoryId: 2,
  retreatDestinationIds: [10, 11],
  relatedSeaIds: [50],
})
assert(inBattle.get(2) === SELECTED_HIGHLIGHT, 'active battle is selected paint')
assert(inBattle.get(50) === SELECTED_HIGHLIGHT, 'active amphib seas stay highlighted')
assert(!inBattle.has(10), 'retreat dests are not highlighted outside the decision phase')

const rockets = combatHighlights({
  phase: { kind: 'SelectRocketTarget' },
  pending: [],
  resolvable: [],
  selectedTerritoryId: 20,
  activeTerritoryId: 9,
  retreatDestinationIds: [],
  relatedSeaIds: [],
  rocketTargetIds: [20, 21],
})
assert(rockets.get(9) === SELECTED_HIGHLIGHT, 'rocket airbase is selected paint')
assert(rockets.get(20) === SELECTED_HIGHLIGHT, 'selected rocket target is selected paint')
assert(rockets.get(21) === CHOOSABLE_HIGHLIGHT, 'other rocket targets are choosable')
assert(!rockets.has(99), 'ineligible territories are not highlighted')

const decision = combatHighlights({
  phase: { kind: 'Combat', step: { kind: 'AttackerDecision' } },
  pending: [],
  resolvable: [],
  selectedTerritoryId: null,
  activeTerritoryId: 3,
  retreatDestinationIds: [10, 3],
  relatedSeaIds: [],
})
assert(decision.get(3) === SELECTED_HIGHLIGHT, 'battle hex wins over retreat on the same id')
assert(decision.get(10) === RETREAT_HIGHLIGHT, 'retreat dest is highlighted')

assert(
  combatHighlights({
    phase: { kind: 'CombatMove' },
    pending,
    resolvable: sbrOnly,
    selectedTerritoryId: 1,
    activeTerritoryId: null,
    retreatDestinationIds: [],
    relatedSeaIds: [],
  }).size === 0,
  'combat move yields no combat-family highlights',
)

assert(
  combatHighlights({
    phase: { kind: 'Purchase' },
    pending: [],
    resolvable: [],
    selectedTerritoryId: null,
    activeTerritoryId: null,
    retreatDestinationIds: [10],
    relatedSeaIds: [50],
  }).size === 0,
  'non-combat phases yield empty highlights so merge can fall through',
)

console.log('combatHighlights.test.ts: ok')
